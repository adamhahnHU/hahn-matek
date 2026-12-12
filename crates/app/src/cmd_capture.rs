//! Telegram capture bridge + Capture Inbox (ADR-010, ADR-011). Command handlers for: `telegram_status`,
//! `telegram_set_token`, `telegram_start_pairing`, `telegram_unpair`, `list_inbox`, `inbox_drop_photo`, `inbox_retry`,
//! `inbox_commit`, `inbox_discard`, and the editor's „Ábra fotóról” placeholder: `figure_listen_start`,
//! `figure_listen_status`, `figure_listen_cancel`, `figure_listen_photo`.
//!
//! Contract types: [`crate::contracts`]. The background worker is started with
//! [`AppService::start_capture_worker`]; every command also works without it (no polling then).

use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::SystemTime;

use base64::Engine as _;
use hm_capture::figure_claim::{ClaimState, FigureClaims, RedrawFallback as CaptureFallback};
use hm_capture::ingest::{Ingestor, OcrEngine, WAITING_KEY_HU, WAITING_OFFLINE_HU};
use hm_capture::pairing;
use hm_capture::telegram::{ApiError, HttpTelegram, TelegramApi};
use hm_capture::token::{KeyringToken, MemoryToken, TokenStore};
use hm_capture::util::{rfc3339_from_unix, unix_secs};
use hm_capture::worker::{Worker, WorkerConfig, WorkerHandle, keys};
use hm_capture::{CaptureEvent, EventFn, PollingState as CapturePolling};
use hm_math_core::doc;
use hm_store::inbox::{InboxRow, JobSource, JobStatus, TELEGRAM_OFFSET_KEY};
use hm_store::model::{ItemMeta, ProblemInput, SheetItem};
use hm_store::{Store, StoreError};
use serde::Deserialize;
use serde_json::Value;
use tokio::task::JoinHandle;

use crate::contracts::{
    FigureListen, FigureListenStatus, FigureRedrawResult, INBOX_CHANGED_EVENT, INBOX_READY_EVENT,
    InboxCommitResult, InboxJob, InboxOcr, InboxReadyEvent, InboxSource, InboxStatus, PairingInfo,
    PollingState, RedrawFallback, TELEGRAM_STATUS_EVENT, TelegramStatus, WaitingReason,
};
use crate::service::{parse, to_json};
use crate::{AppService, CommandError, EventSink};

type TelegramFactory = Arc<dyn Fn(&str) -> Arc<dyn TelegramApi> + Send + Sync>;
type SinkCell = Arc<Mutex<Option<Arc<dyn EventSink>>>>;

/// Settings key of the bot's numeric id (to detect a token that belongs to another bot).
const BOT_ID_KEY: &str = "telegram.bot_id";

/// Per-service state owned by this module (held by [`AppService`]).
#[derive(Default)]
pub(crate) struct CaptureState {
    sink: SinkCell,
    me: Arc<Mutex<Weak<AppService>>>,
    pairing: Arc<pairing::Pairing>,
    tokens: OnceLock<Arc<dyn TokenStore>>,
    factory: Mutex<Option<TelegramFactory>>,
    ocr_override: Mutex<Option<Arc<dyn OcrEngine>>>,
    config: Mutex<Option<WorkerConfig>>,
    worker: Mutex<Option<WorkerHandle>>,
    tasks: Mutex<Vec<JoinHandle<()>>>,
    /// Editor placeholders waiting for the next Telegram photo (shared with every ingestor).
    figure_claims: Arc<FigureClaims>,
}

// ------------------------------------------------------------------ argument shapes

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TokenArgs {
    token: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ListArgs {
    include_done: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DropArgs {
    #[allow(dead_code)] // kept for the contract; the stored name is generated
    file_name: String,
    bytes_base64: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ClaimArgs {
    claim_id: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PictureArgs {
    /// Asset path of the picture (relative to `assets/`).
    path: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ClaimPhotoArgs {
    claim_id: String,
    /// A file on this computer (desktop app file dialog)…
    #[serde(default)]
    path: Option<String>,
    /// …or the file's bytes (browser file picker).
    #[serde(default)]
    bytes_base64: Option<String>,
    #[serde(default)]
    #[allow(dead_code)] // kept for the contract; the stored name is generated
    file_name: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct JobArgs {
    job_id: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CommitArgs {
    job_id: String,
    input: ProblemInput,
    save_to_bank: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NoArgs {}

// ------------------------------------------------------------------ DTO conversion

fn status_dto(s: JobStatus) -> InboxStatus {
    match s {
        JobStatus::Received => InboxStatus::Received,
        JobStatus::Preprocessed => InboxStatus::Preprocessed,
        JobStatus::OcrRunning => InboxStatus::OcrRunning,
        JobStatus::AwaitingReview => InboxStatus::AwaitingReview,
        JobStatus::Committed => InboxStatus::Committed,
        JobStatus::Discarded => InboxStatus::Discarded,
        JobStatus::Failed => InboxStatus::Failed,
    }
}

fn source_dto(s: JobSource) -> InboxSource {
    match s {
        JobSource::TelegramBot => InboxSource::TelegramBot,
        JobSource::DesktopFileDrop => InboxSource::DesktopFileDrop,
    }
}

fn polling_dto(s: CapturePolling) -> PollingState {
    match s {
        CapturePolling::Stopped => PollingState::Stopped,
        CapturePolling::Running => PollingState::Running,
        CapturePolling::Offline => PollingState::Offline,
        CapturePolling::Conflict => PollingState::Conflict,
        CapturePolling::InvalidToken => PollingState::InvalidToken,
    }
}

fn waiting_reason(row: &InboxRow) -> Option<WaitingReason> {
    if !matches!(row.status, JobStatus::Received | JobStatus::Preprocessed) {
        return None;
    }
    match row.error_message_hu.as_deref() {
        Some(WAITING_OFFLINE_HU) => Some(WaitingReason::Offline),
        Some(WAITING_KEY_HU) => Some(WaitingReason::Key),
        _ => None,
    }
}

fn job_dto(row: InboxRow) -> InboxJob {
    let waiting_reason = waiting_reason(&row);
    InboxJob {
        job_id: row.job_id,
        source: source_dto(row.source),
        batch_id: row.batch_id,
        received_at: row.received_at,
        teacher_hint: row.teacher_hint,
        raw_image_path: row.raw_image_path,
        enhanced_image_path: row.enhanced_image_path,
        status: status_dto(row.status),
        ocr: row
            .ocr_result
            .and_then(|v| serde_json::from_value::<InboxOcr>(v).ok()),
        error_message_hu: row.error_message_hu,
        waiting_reason,
    }
}

fn setting(store: &Store, key: &str) -> Option<String> {
    store.get_setting(key).ok().flatten().filter(|v| !v.is_empty())
}

// ------------------------------------------------------------------ OCR through the live router

/// OCR engine for the worker: always uses the *current* router (settings can change while the app runs).
struct LiveOcr(Weak<AppService>);

#[async_trait::async_trait]
impl OcrEngine for LiveOcr {
    async fn recognize(
        &self,
        png: Vec<u8>,
        teacher_hint: Option<String>,
        sources: Vec<String>,
    ) -> Result<hm_ai::ocr::OcrDraft, hm_ai::AiError> {
        let router = self
            .0
            .upgrade()
            .and_then(|s| s.router().ok())
            .ok_or(hm_ai::AiError::KeyMissing)?;
        router.recognize(png, teacher_hint, sources).await
    }

    async fn redraw(&self, png: Vec<u8>) -> Result<hm_ai::figure_redraw::Redraw, hm_ai::AiError> {
        let router = self
            .0
            .upgrade()
            .and_then(|s| s.router().ok())
            .ok_or(hm_ai::AiError::KeyMissing)?;
        router.redraw(png).await
    }
}

// ------------------------------------------------------------------ AppService wiring

impl CaptureState {
    fn tokens(&self, svc: &AppService) -> Arc<dyn TokenStore> {
        self.tokens
            .get_or_init(|| {
                if svc.secrets.is_persistent() {
                    Arc::new(KeyringToken)
                } else {
                    Arc::new(MemoryToken::new())
                }
            })
            .clone()
    }

    fn api(&self, token: &str) -> Arc<dyn TelegramApi> {
        let factory = self.factory.lock().ok().and_then(|f| f.clone());
        match factory {
            Some(f) => f(token),
            None => Arc::new(HttpTelegram::new(token)),
        }
    }

    fn config(&self) -> WorkerConfig {
        self.config
            .lock()
            .ok()
            .and_then(|c| c.clone())
            .unwrap_or_default()
    }

    /// Translates capture events into the UI events of the contract.
    fn event_fn(&self) -> EventFn {
        let sink = self.sink.clone();
        let me = self.me.clone();
        Arc::new(move |event: CaptureEvent| {
            let Some(sink) = sink.lock().ok().and_then(|s| s.clone()) else {
                return;
            };
            match event {
                CaptureEvent::InboxChanged => sink.emit(INBOX_CHANGED_EVENT, Value::Null),
                CaptureEvent::Ready { count, source } => {
                    if let Ok(payload) = serde_json::to_value(InboxReadyEvent {
                        count,
                        source: source_dto(source),
                    }) {
                        sink.emit(INBOX_READY_EVENT, payload);
                    }
                }
                CaptureEvent::Status(_) => {
                    let svc = me.lock().ok().and_then(|w| w.upgrade());
                    if let Some(status) = svc.and_then(|s| s.telegram_status().ok())
                        && let Ok(payload) = serde_json::to_value(status)
                    {
                        sink.emit(TELEGRAM_STATUS_EVENT, payload);
                    }
                }
            }
        })
    }

    fn spawn_tracked(&self, fut: impl std::future::Future<Output = ()> + Send + 'static) {
        let handle = tokio::spawn(fut);
        if let Ok(mut tasks) = self.tasks.lock() {
            tasks.retain(|t| !t.is_finished());
            tasks.push(handle);
        }
    }
}

impl AppService {
    /// Starts the Telegram worker (when a bot token is stored) and routes capture events to `events`
    /// (`inbox_changed`, `telegram_status`, `inbox_ready`). Call once after [`AppService::open`], from inside a
    /// tokio runtime. The worker is restarted automatically when the token changes.
    pub fn start_capture_worker(self: &Arc<Self>, events: Arc<dyn EventSink>) {
        self.set_capture_events(events);
        if let Ok(mut me) = self.capture.me.lock() {
            *me = Arc::downgrade(self);
        }
        self.start_worker_now();
    }

    /// Routes capture events (also those of background OCR after a desktop drop) without starting any polling.
    pub fn set_capture_events(&self, events: Arc<dyn EventSink>) {
        if let Ok(mut s) = self.capture.sink.lock() {
            *s = Some(events);
        }
    }

    /// Stops the worker and waits for background processing (app shutdown, tests).
    pub async fn stop_capture_worker(&self) {
        let handle = self.capture.worker.lock().ok().and_then(|mut w| w.take());
        if let Some(h) = handle {
            h.stop().await;
        }
        self.drain_capture_tasks().await;
    }

    /// Waits for background inbox processing started by commands (tests).
    pub async fn drain_capture_tasks(&self) {
        loop {
            let next = self.capture.tasks.lock().ok().and_then(|mut t| t.pop());
            match next {
                Some(h) => {
                    let _ = h.await;
                }
                None => break,
            }
        }
        let worker = self
            .capture
            .worker
            .lock()
            .ok()
            .and_then(|w| w.as_ref().map(|h| h.worker.clone()));
        if let Some(w) = worker {
            w.drain().await;
        }
    }

    /// Test hook: replaces the Telegram HTTP client factory (`token → client`).
    pub fn set_telegram_factory(&self, f: impl Fn(&str) -> Arc<dyn TelegramApi> + Send + Sync + 'static) {
        if let Ok(mut slot) = self.capture.factory.lock() {
            *slot = Some(Arc::new(f));
        }
    }

    /// Test hook: replaces the OCR backend (default: the configured Tier 1 model).
    pub fn set_ocr_engine(&self, engine: Arc<dyn OcrEngine>) {
        if let Ok(mut slot) = self.capture.ocr_override.lock() {
            *slot = Some(engine);
        }
    }

    /// Test hook: replaces the bot token store (default: OS keyring, session memory without one).
    pub fn set_token_store(&self, store: Arc<dyn TokenStore>) {
        let _ = self.capture.tokens.set(store);
    }

    /// Test hook: polling / batching timings.
    pub fn set_capture_config(&self, cfg: WorkerConfig) {
        if let Ok(mut slot) = self.capture.config.lock() {
            *slot = Some(cfg);
        }
    }

    fn ingestor(&self) -> Result<Arc<Ingestor>, CommandError> {
        let engine: Arc<dyn OcrEngine> = match self.capture.ocr_override.lock().ok().and_then(|o| o.clone()) {
            Some(e) => e,
            None => Arc::new(self.router()?),
        };
        Ok(Arc::new(
            Ingestor::new(
                self.store.clone(),
                self.assets_dir.clone(),
                engine,
                self.capture.event_fn(),
            )
            .with_figure_claims(self.capture.figure_claims.clone()),
        ))
    }

    /// (Re)starts the worker from the stored token; a no-op without token or without `start_capture_worker`.
    fn start_worker_now(&self) {
        let me = self.capture.me.lock().ok().map(|w| w.clone()).unwrap_or_default();
        let Some(svc) = me.upgrade() else {
            return;
        };
        let Ok(Some(token)) = self.capture.tokens(self).get() else {
            return;
        };
        let engine: Arc<dyn OcrEngine> = match self.capture.ocr_override.lock().ok().and_then(|o| o.clone()) {
            Some(e) => e,
            None => Arc::new(LiveOcr(Arc::downgrade(&svc))),
        };
        let ingest = Arc::new(
            Ingestor::new(
                self.store.clone(),
                self.assets_dir.clone(),
                engine,
                self.capture.event_fn(),
            )
            .with_figure_claims(self.capture.figure_claims.clone()),
        );
        let worker = Worker::new(
            self.capture.api(&token),
            ingest,
            self.capture.pairing.clone(),
            self.capture.config(),
        );
        let handle = worker.spawn();
        if let Ok(mut slot) = self.capture.worker.lock() {
            *slot = Some(handle);
        }
    }

    async fn restart_worker(&self) {
        let old = self.capture.worker.lock().ok().and_then(|mut w| w.take());
        if let Some(h) = old {
            h.stop().await;
        }
        self.start_worker_now();
    }

    fn worker_running(&self) -> bool {
        self.capture
            .worker
            .lock()
            .ok()
            .is_some_and(|w| w.as_ref().is_some_and(|h| !h.is_finished()))
    }

    fn polling_state(&self) -> CapturePolling {
        self.capture
            .worker
            .lock()
            .ok()
            .and_then(|w| w.as_ref().map(|h| h.worker.state()))
            .unwrap_or(CapturePolling::Stopped)
    }

    fn telegram_status(&self) -> Result<TelegramStatus, CommandError> {
        let token_configured = matches!(self.capture.tokens(self).get(), Ok(Some(_)));
        let store = self.store()?;
        Ok(TelegramStatus {
            token_configured,
            bot_username: token_configured
                .then(|| setting(&store, keys::BOT_USERNAME))
                .flatten(),
            paired_user_id: token_configured
                .then(|| setting(&store, keys::USER_ID).and_then(|v| v.parse().ok()))
                .flatten(),
            paired_name: token_configured.then(|| setting(&store, keys::NAME)).flatten(),
            polling: polling_dto(self.polling_state()),
            pairing_pending: self.capture.pairing.is_pending(SystemTime::now()),
        })
    }

    fn emit_status(&self, events: &dyn EventSink) -> Result<TelegramStatus, CommandError> {
        let status = self.telegram_status()?;
        events.emit(TELEGRAM_STATUS_EVENT, to_json(&status)?);
        Ok(status)
    }

    fn clear_binding(store: &mut Store, also_offset: bool) -> Result<(), StoreError> {
        for key in [keys::USER_ID, keys::CHAT_ID, keys::NAME] {
            store.set_setting(key, "")?;
        }
        if also_offset {
            store.set_setting(TELEGRAM_OFFSET_KEY, "")?;
        }
        Ok(())
    }

    async fn set_token(
        &self,
        token: Option<String>,
        events: &dyn EventSink,
    ) -> Result<TelegramStatus, CommandError> {
        let tokens = self.capture.tokens(self);
        let Some(token) = token.map(|t| t.trim().to_string()).filter(|t| !t.is_empty()) else {
            // Forget token and pairing.
            let old = self.capture.worker.lock().ok().and_then(|mut w| w.take());
            if let Some(h) = old {
                h.stop().await;
            }
            tokens.delete().map_err(|_| CommandError::Storage)?;
            self.capture.pairing.cancel();
            {
                let mut store = self.store()?;
                Self::clear_binding(&mut store, true)?;
                store.set_setting(keys::BOT_USERNAME, "")?;
                store.set_setting(BOT_ID_KEY, "")?;
            }
            return self.emit_status(events);
        };
        let api = self.capture.api(&token);
        let me = api.get_me().await.map_err(|e| match e {
            ApiError::Network | ApiError::Server | ApiError::RateLimited { .. } => {
                CommandError::TelegramOffline
            }
            _ => CommandError::TelegramInvalidToken,
        })?;
        let username = me.username.clone().ok_or(CommandError::TelegramInvalidToken)?;
        // A leftover webhook would make polling fail with a conflict; removing it is harmless.
        let _ = api.delete_webhook().await;
        tokens.set(&token).map_err(|_| CommandError::Storage)?;
        {
            let mut store = self.store()?;
            let same_bot = setting(&store, BOT_ID_KEY).as_deref() == Some(me.id.to_string().as_str());
            if !same_bot {
                // Another bot: its update ids and the old pairing mean nothing here.
                Self::clear_binding(&mut store, true)?;
                self.capture.pairing.cancel();
            }
            store.set_setting(BOT_ID_KEY, &me.id.to_string())?;
            store.set_setting(keys::BOT_USERNAME, &username)?;
        }
        self.restart_worker().await;
        self.emit_status(events)
    }

    async fn start_pairing(&self, events: &dyn EventSink) -> Result<PairingInfo, CommandError> {
        let tokens = self.capture.tokens(self);
        if !matches!(tokens.get(), Ok(Some(_))) {
            return Err(CommandError::TelegramNotConfigured);
        }
        let bot = {
            let store = self.store()?;
            setting(&store, keys::BOT_USERNAME)
        }
        .ok_or(CommandError::TelegramNotConfigured)?;
        if !self.worker_running() {
            self.restart_worker().await;
        }
        let code = self.capture.pairing.start(SystemTime::now());
        let deep_link = pairing::deep_link(&bot, &code.code);
        let qr_svg = pairing::qr_svg(&deep_link).ok_or(CommandError::Storage)?;
        self.emit_status(events)?;
        Ok(PairingInfo {
            fallback_command: pairing::fallback_command(&code.code),
            expires_at: rfc3339_from_unix(unix_secs(code.expires)),
            code: code.code,
            deep_link,
            qr_svg,
        })
    }

    fn drop_photo(&self, args: DropArgs) -> Result<(Arc<Ingestor>, InboxRow), CommandError> {
        let bytes = decode_b64(&args.bytes_base64)?;
        let ingest = self.ingestor()?;
        let row = ingest
            .ingest_desktop(&bytes)
            .map_err(|_| CommandError::ImageUnreadable)?;
        Ok((ingest, row))
    }

    fn sheet_item(
        &self,
        input: &ProblemInput,
        origin: Option<i32>,
        source_label: Option<String>,
    ) -> SheetItem {
        let norm = |d: &Value| doc::normalize_doc(d).doc;
        SheetItem {
            answers: None,
            id: uuid::Uuid::now_v7().to_string(),
            origin_problem_id: origin,
            points: input.official_points.or(input.ajanlott_pontszam),
            content_doc: norm(&input.content_doc),
            solution_doc: input.solution_doc.as_ref().map(norm),
            diagrams: input.diagrams.clone(),
            meta: ItemMeta {
                evfolyam: input.evfolyam,
                szint: input.szint,
                temakor_fo: input.temakor_fo,
                temakor_al: input.temakor_al.clone(),
                nehezseg: input.nehezseg,
                source_label,
            },
            pair_id: None,
            verification: None,
            scoring_guide: None,
            solution_origin: None,
            unreadable_answers: None,
        }
    }

    fn commit(&self, a: CommitArgs) -> Result<InboxCommitResult, CommandError> {
        let mut store = self.store()?;
        let job = store.get_inbox_job(&a.job_id)?;
        if matches!(job.status, JobStatus::Committed | JobStatus::Discarded) {
            return Err(CommandError::InvalidInput {
                field: "job_id".into(),
            });
        }
        let source_label = |store: &Store, source_id: &Option<String>, source_ref: &Option<String>| {
            let label = source_id
                .as_deref()
                .and_then(|id| store.get_source(id).ok())
                .map(|s| s.short_label);
            match (label, source_ref.as_deref().filter(|r| !r.trim().is_empty())) {
                (Some(l), Some(r)) => Some(format!("{l} • {r}")),
                (Some(l), None) => Some(l),
                (None, Some(r)) => Some(r.to_string()),
                (None, None) => None,
            }
        };
        let (problem_id, item) = if a.save_to_bank {
            let mut input = a.input;
            input.id = None; // an inbox photo always becomes a new problem
            let saved = store.save_problem(&input)?.problem;
            let label = source_label(&store, &saved.source_id, &saved.source_ref);
            let item = self.sheet_item(&input, Some(saved.id), label);
            (Some(saved.id), item)
        } else {
            let label = source_label(&store, &a.input.source_id, &a.input.source_ref);
            (None, self.sheet_item(&a.input, None, label))
        };
        store.finish_inbox_job(&a.job_id, JobStatus::Committed, problem_id)?;
        Ok(InboxCommitResult { problem_id, item })
    }
}

/// Returns `None` when `cmd` is not one of this module's commands.
pub(crate) async fn dispatch(
    svc: &AppService,
    cmd: &str,
    args: &Value,
    events: &dyn EventSink,
) -> Option<Result<Value, CommandError>> {
    const COMMANDS: [&str; 14] = [
        "telegram_status",
        "telegram_set_token",
        "telegram_start_pairing",
        "telegram_unpair",
        "list_inbox",
        "inbox_drop_photo",
        "inbox_retry",
        "inbox_commit",
        "inbox_discard",
        "figure_listen_start",
        "figure_listen_status",
        "figure_listen_cancel",
        "figure_listen_photo",
        "redraw_image_figure",
    ];
    if !COMMANDS.contains(&cmd) {
        return None;
    }
    Some(run(svc, cmd, args.clone(), events).await)
}

async fn run(
    svc: &AppService,
    cmd: &str,
    args: Value,
    events: &dyn EventSink,
) -> Result<Value, CommandError> {
    match cmd {
        "telegram_status" => {
            parse::<NoArgs>(args)?;
            to_json(svc.telegram_status()?)
        }
        "telegram_set_token" => {
            let a: TokenArgs = parse(args)?;
            to_json(svc.set_token(a.token, events).await?)
        }
        "telegram_start_pairing" => {
            parse::<NoArgs>(args)?;
            to_json(svc.start_pairing(events).await?)
        }
        "telegram_unpair" => {
            parse::<NoArgs>(args)?;
            // Pairing stays possible; the token and the worker are untouched.
            svc.capture.pairing.cancel();
            {
                let mut store = svc.store()?;
                AppService::clear_binding(&mut store, false)?;
            }
            to_json(svc.emit_status(events)?)
        }
        "list_inbox" => {
            let a: ListArgs = parse(args)?;
            let rows = svc.store()?.list_inbox_jobs(a.include_done)?;
            to_json(rows.into_iter().map(job_dto).collect::<Vec<_>>())
        }
        "inbox_drop_photo" => {
            let a: DropArgs = parse(args)?;
            let (ingest, row) = svc.drop_photo(a)?;
            let id = row.job_id.clone();
            if matches!(row.status, JobStatus::Received) {
                // Cleaning is quick and returned with the job; the AI part continues in the background.
                let ok = ingest.preprocess(&id).await.map_err(|_| CommandError::Storage)?;
                if ok {
                    let bg = ingest.clone();
                    svc.capture.spawn_tracked(async move {
                        let _ = bg.process_job(&id).await;
                    });
                }
            }
            events.emit(INBOX_CHANGED_EVENT, Value::Null);
            to_json(job_dto(svc.store()?.get_inbox_job(&row.job_id)?))
        }
        "inbox_retry" => {
            let a: JobArgs = parse(args)?;
            let ingest = svc.ingestor()?;
            let id = a.job_id;
            let row = svc.store()?.get_inbox_job(&id)?;
            if matches!(row.status, JobStatus::Committed | JobStatus::Discarded) {
                return Err(CommandError::InvalidInput {
                    field: "job_id".into(),
                });
            }
            let status = if row.enhanced_image_path.is_some() {
                JobStatus::Preprocessed
            } else {
                JobStatus::Received
            };
            svc.store()?.set_inbox_status(&id, status, None)?;
            let job = id.clone();
            svc.capture.spawn_tracked(async move {
                let _ = ingest.process_job(&job).await;
            });
            events.emit(INBOX_CHANGED_EVENT, Value::Null);
            to_json(job_dto(svc.store()?.get_inbox_job(&id)?))
        }
        "inbox_commit" => {
            let a: CommitArgs = parse(args)?;
            let result = svc.commit(a)?;
            events.emit(INBOX_CHANGED_EVENT, Value::Null);
            to_json(result)
        }
        "inbox_discard" => {
            let a: JobArgs = parse(args)?;
            svc.store()?
                .finish_inbox_job(&a.job_id, JobStatus::Discarded, None)?;
            events.emit(INBOX_CHANGED_EVENT, Value::Null);
            Ok(Value::Null)
        }
        "figure_listen_start" => {
            parse::<NoArgs>(args)?;
            to_json(FigureListen {
                claim_id: svc.capture.figure_claims.open(),
            })
        }
        "figure_listen_status" => {
            let a: ClaimArgs = parse(args)?;
            to_json(match svc.capture.figure_claims.status(&a.claim_id) {
                Some(ClaimState::Waiting) => FigureListenStatus::Waiting,
                Some(ClaimState::Working) => FigureListenStatus::Working,
                Some(ClaimState::Ready(figure, fallback)) => FigureListenStatus::Ready {
                    figure,
                    fallback: fallback.map(fallback_dto),
                },
                Some(ClaimState::Failed) => FigureListenStatus::Failed,
                None => FigureListenStatus::Closed,
            })
        }
        "figure_listen_cancel" => {
            let a: ClaimArgs = parse(args)?;
            svc.capture.figure_claims.close(&a.claim_id);
            Ok(Value::Null)
        }
        "figure_listen_photo" => {
            // A photo picked on this computer goes through exactly what a Telegram photo goes through.
            let a: ClaimPhotoArgs = parse(args)?;
            let bytes = match (a.path, a.bytes_base64) {
                (Some(path), None) => tokio::task::spawn_blocking(move || std::fs::read(path))
                    .await
                    .map_err(|_| CommandError::Storage)?
                    .map_err(|e| match e.kind() {
                        std::io::ErrorKind::NotFound => CommandError::NotFound,
                        _ => CommandError::Storage,
                    })?,
                (None, Some(b64)) => decode_b64(&b64)?,
                _ => return Err(CommandError::InvalidArgs),
            };
            let too_large = bytes.len() as u64 > hm_capture::worker::MAX_DOWNLOAD_BYTES;
            if too_large || !hm_capture::enhance::is_decodable(&bytes) {
                return Err(CommandError::ImageUnreadable);
            }
            if !svc.capture.figure_claims.take(&a.claim_id) {
                return Err(CommandError::InvalidInput {
                    field: "claim_id".into(),
                });
            }
            let ingest = svc.ingestor()?;
            let claim = a.claim_id;
            svc.capture.spawn_tracked(async move {
                let _ = ingest.fill_figure_claim(&claim, bytes).await;
            });
            to_json(FigureListenStatus::Working)
        }
        "redraw_image_figure" => {
            // Any picture of a task (Word import, photo fallback, upload) → an editable figure.
            let a: PictureArgs = parse(args)?;
            let rel = crate::service::safe_asset_path(&a.path)
                .ok_or_else(|| CommandError::InvalidInput { field: "path".into() })?
                .to_path_buf();
            let full = svc.assets_dir.join(rel);
            let view = tokio::task::spawn_blocking(move || -> Result<Vec<u8>, CommandError> {
                let bytes = std::fs::read(full).map_err(|e| match e.kind() {
                    std::io::ErrorKind::NotFound => CommandError::NotFound,
                    _ => CommandError::Storage,
                })?;
                let raster = hm_export::picture_for_vision(&bytes).ok_or(CommandError::ImageUnreadable)?;
                hm_capture::enhance::ai_view(&raster).map_err(|_| CommandError::ImageUnreadable)
            })
            .await
            .map_err(|_| CommandError::Storage)??;
            let result = match svc.ingestor()?.redraw(view).await {
                Ok(hm_ai::figure_redraw::Redraw::Figure(spec)) => FigureRedrawResult {
                    spec: Some(*spec),
                    fallback: None,
                },
                Ok(hm_ai::figure_redraw::Redraw::NotDrawable) => FigureRedrawResult {
                    spec: None,
                    fallback: Some(RedrawFallback::NotDrawable),
                },
                Err(e) => FigureRedrawResult {
                    spec: None,
                    fallback: Some(fallback_dto(hm_capture::ingest::fallback_for(&e))),
                },
            };
            to_json(result)
        }
        _ => Err(CommandError::UnknownCommand),
    }
}

fn fallback_dto(f: CaptureFallback) -> RedrawFallback {
    match f {
        CaptureFallback::NotDrawable => RedrawFallback::NotDrawable,
        CaptureFallback::NoKey => RedrawFallback::NoKey,
        CaptureFallback::Offline => RedrawFallback::Offline,
        CaptureFallback::Failed => RedrawFallback::Failed,
    }
}

/// Bytes of a base64 upload (a `data:` URL prefix is accepted).
fn decode_b64(b64: &str) -> Result<Vec<u8>, CommandError> {
    let b64 = b64.rsplit_once("base64,").map_or(b64, |(_, rest)| rest);
    base64::engine::general_purpose::STANDARD
        .decode(b64.trim())
        .map_err(|_| CommandError::InvalidArgs)
}
