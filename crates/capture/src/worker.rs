//! Telegram long-polling worker (ADR-010).
//!
//! * `getUpdates?timeout=50&allowed_updates=["message"]&offset=last+1`; while an album is still collecting members the
//!   poll is shortened to one second so the 3 s batch window can close on time.
//! * **Exactly-once:** photos are downloaded first, then the inbox rows and `telegram.last_update_id` are written in one
//!   SQLite transaction ([`hm_store::Store::ingest_inbox_batch`]); `idempotency_key` is the second guard and is checked
//!   *before* a redelivered photo is downloaded again.
//! * **Allowlist:** with a bound account only `from.id == telegram.user_id` in a private chat is processed; everything
//!   else is dropped before any download (its offset is still advanced). Unpaired, only a valid pairing code is
//!   answered.
//! * Backoff 1 s → 60 s with jitter, `retry_after` for 429, 409 → `deleteWebhook` once, then `Conflict`, 401 →
//!   `InvalidToken` (the worker ends).

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use hm_store::inbox::{JobSource, NewInboxJob, TELEGRAM_OFFSET_KEY};
use tokio::sync::watch;
use tokio::task::JoinHandle;

use crate::enhance;
use crate::figure_claim::ClaimState;
use crate::ingest::{Ingestor, Outcome};
use crate::pairing::{Pairing, parse_pairing_command};
use crate::telegram::{ApiError, Message, TelegramApi};
use crate::util::{now_rfc3339, random_u48};
use crate::{CaptureEvent, PollingState, telegram_idempotency_key};

/// Settings keys of the bound account (plain settings: identifiers, not secrets).
pub mod keys {
    pub const USER_ID: &str = "telegram.user_id";
    pub const CHAT_ID: &str = "telegram.chat_id";
    pub const NAME: &str = "telegram.name";
    pub const BOT_USERNAME: &str = "telegram.bot_username";
}

pub const PAIRED_HU: &str = "Sikeresen összekapcsolva a Hahn-Matek asztali programmal!";
const PAIRING_FAILED_HU: &str =
    "Ez a kód érvénytelen vagy lejárt. Kérj újat a Hahn-Matek asztali programban.";
const ALREADY_PAIRED_HU: &str = "Ez a telefon már össze van kapcsolva a Hahn-Matek programmal.";
const HELP_HU: &str = "Küldj egy fényképet (vagy képfájlt) a feladatról, és a Hahn-Matek beolvassa. \
    A képhez írt megjegyzést is felhasználom. Más üzenetet nem tudok feldolgozni.";
const DOWNLOAD_FAILED_HU: &str = "Nem sikerült letölteni a képet. Küldd el újra.";
const TOO_LARGE_HU: &str = "Ez a kép túl nagy (legfeljebb 20 MB lehet). Küldj kisebbet.";
const NOT_IMAGE_HU: &str = "Ezt a fájlt nem tudtam képként megnyitni. Küldj fényképet vagy képfájlt.";
const SINGLE_DONE_HU: &str = "Megérkezett és feldolgozva (1 fotó). Megtalálod a Beérkezett fotók között!";
const SINGLE_WAITING_HU: &str =
    "Megérkezett (1 fotó). A feldolgozás megtörténik, amint lehet. Megtalálod a Beérkezett fotók között!";
const FIGURE_DONE_HU: &str = "Megkaptam! Az ábra bekerült a feladatba a Hahn-Matek programban.";
const FIGURE_FAILED_HU: &str =
    "Ebből a képből nem sikerült ábrát készíteni. Próbáld újra egy élesebb fotóval, jobb fényben.";
const FIGURE_CLOSED_HU: &str = "Közben bezártad a várakozó ábrahelyet, ezért ez a fotó nem került be. Nyisd meg újra, és küldd el még egyszer.";
pub const MAX_DOWNLOAD_BYTES: u64 = 20 * 1024 * 1024;

fn album_text(n: usize) -> String {
    format!("{n} fotó megérkezett a sorozatból. Megtalálod a Beérkezett fotók között!")
}

#[derive(Debug, Clone)]
pub struct WorkerConfig {
    /// Long-poll timeout when nothing is pending.
    pub poll_timeout_secs: u32,
    /// Short poll while an album batch is open.
    pub batch_poll_secs: u32,
    /// An album closes after this long without a new member.
    pub batch_close: Duration,
    pub backoff_min: Duration,
    pub backoff_max: Duration,
    /// How often jobs waiting for the AI are retried.
    pub retry_interval: Duration,
    /// Pause after the second 409.
    pub conflict_pause: Duration,
}

impl Default for WorkerConfig {
    fn default() -> Self {
        Self {
            poll_timeout_secs: 50,
            batch_poll_secs: 1,
            batch_close: Duration::from_secs(3),
            backoff_min: Duration::from_secs(1),
            backoff_max: Duration::from_secs(60),
            retry_interval: Duration::from_secs(60),
            conflict_pause: Duration::from_secs(30),
        }
    }
}

/// Exponential backoff with jitter: `min · 2^n` (+ up to 25 %), capped at `max`.
#[derive(Debug, Clone)]
pub struct Backoff {
    min: Duration,
    max: Duration,
    attempt: u32,
}

impl Backoff {
    pub fn new(min: Duration, max: Duration) -> Self {
        Self { min, max, attempt: 0 }
    }

    pub fn reset(&mut self) {
        self.attempt = 0;
    }

    pub fn next_delay(&mut self) -> Duration {
        let base = self
            .min
            .saturating_mul(2u32.saturating_pow(self.attempt.min(16)))
            .min(self.max);
        self.attempt = self.attempt.saturating_add(1);
        let jitter = base.mul_f64((random_u48() % 1000) as f64 / 1000.0 * 0.25);
        (base + jitter).min(self.max)
    }
}

struct Batch {
    chat_id: i64,
    job_ids: Vec<String>,
    last_seen: Instant,
}

pub struct Worker {
    api: Arc<dyn TelegramApi>,
    ingest: Arc<Ingestor>,
    pairing: Arc<Pairing>,
    cfg: WorkerConfig,
    state: Mutex<PollingState>,
    batches: Mutex<HashMap<String, Batch>>,
    tasks: Mutex<Vec<JoinHandle<()>>>,
    webhook_deleted: AtomicBool,
    retrying: AtomicBool,
}

impl std::fmt::Debug for Worker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Worker").finish_non_exhaustive()
    }
}

/// Running worker; dropping it does not stop it, call [`WorkerHandle::stop`].
pub struct WorkerHandle {
    stop: watch::Sender<bool>,
    join: JoinHandle<()>,
    pub worker: Arc<Worker>,
}

impl WorkerHandle {
    /// Signals the loop and waits until it has ended (in-flight album processing is awaited too).
    pub async fn stop(self) {
        let _ = self.stop.send(true);
        let _ = self.join.await;
        self.worker.drain().await;
    }

    pub fn is_finished(&self) -> bool {
        self.join.is_finished()
    }
}

/// Outcome of handling one `getUpdates` answer.
enum Step {
    Done,
    /// A transient failure (download) stopped the batch; updates before it were committed.
    Retry(ApiError),
}

impl Worker {
    pub fn new(
        api: Arc<dyn TelegramApi>,
        ingest: Arc<Ingestor>,
        pairing: Arc<Pairing>,
        cfg: WorkerConfig,
    ) -> Arc<Self> {
        Arc::new(Self {
            api,
            ingest,
            pairing,
            cfg,
            state: Mutex::new(PollingState::Stopped),
            batches: Mutex::new(HashMap::new()),
            tasks: Mutex::new(Vec::new()),
            webhook_deleted: AtomicBool::new(false),
            retrying: AtomicBool::new(false),
        })
    }

    pub fn state(&self) -> PollingState {
        self.state.lock().map(|s| *s).unwrap_or(PollingState::Stopped)
    }

    fn set_state(&self, new: PollingState) {
        let changed = match self.state.lock() {
            Ok(mut s) => std::mem::replace(&mut *s, new) != new,
            Err(_) => false,
        };
        if changed {
            self.ingest.emit(CaptureEvent::Status(new));
        }
    }

    /// Starts the polling loop on the current tokio runtime.
    pub fn spawn(self: &Arc<Self>) -> WorkerHandle {
        let (tx, rx) = watch::channel(false);
        let worker = self.clone();
        let join = tokio::spawn(async move { worker.run(rx).await });
        WorkerHandle {
            stop: tx,
            join,
            worker: self.clone(),
        }
    }

    // ------------------------------------------------------------------ loop

    async fn run(self: Arc<Self>, mut stop: watch::Receiver<bool>) {
        if self.ingest.recover_interrupted().is_err() {
            tracing::warn!("capture inbox recovery failed");
        }
        self.set_state(PollingState::Running);
        let mut backoff = Backoff::new(self.cfg.backoff_min, self.cfg.backoff_max);
        let mut last_retry: Option<Instant> = None;
        loop {
            if *stop.borrow() {
                break;
            }
            if last_retry.is_none_or(|t| t.elapsed() >= self.cfg.retry_interval) {
                last_retry = Some(Instant::now());
                self.spawn_retry();
            }
            self.close_due_batches(Instant::now());
            let timeout = if self.has_open_batches() {
                self.cfg.batch_poll_secs
            } else {
                self.cfg.poll_timeout_secs
            };
            let result = tokio::select! {
                _ = stop.changed() => break,
                r = self.poll_once(timeout) => r,
            };
            let pause = match result {
                Ok(()) => {
                    self.set_state(PollingState::Running);
                    backoff.reset();
                    None
                }
                Err(ApiError::Unauthorized) => {
                    self.set_state(PollingState::InvalidToken);
                    break;
                }
                Err(ApiError::Conflict) => {
                    if self.webhook_deleted.swap(true, Ordering::SeqCst) {
                        self.set_state(PollingState::Conflict);
                        Some(self.cfg.conflict_pause)
                    } else {
                        // Most likely a leftover webhook: remove it once and poll again immediately.
                        let _ = self.api.delete_webhook().await;
                        None
                    }
                }
                Err(ApiError::RateLimited { retry_after }) => Some(Duration::from_secs(retry_after.max(1))),
                Err(ApiError::Network | ApiError::Server) => {
                    self.set_state(PollingState::Offline);
                    Some(backoff.next_delay())
                }
                Err(ApiError::Rejected) => Some(backoff.next_delay()),
            };
            if let Some(pause) = pause {
                tokio::select! {
                    _ = stop.changed() => break,
                    () = tokio::time::sleep(pause) => {}
                }
            }
        }
        if !matches!(self.state(), PollingState::InvalidToken | PollingState::Conflict) {
            self.set_state(PollingState::Stopped);
        }
    }

    fn spawn_retry(self: &Arc<Self>) {
        if self.retrying.swap(true, Ordering::SeqCst) {
            return;
        }
        let w = self.clone();
        self.track(tokio::spawn(async move {
            if let Err(e) = w.ingest.retry_pending().await {
                tracing::warn!("retrying waiting capture jobs failed: {e}");
            }
            w.retrying.store(false, Ordering::SeqCst);
        }));
    }

    fn track(&self, handle: JoinHandle<()>) {
        if let Ok(mut tasks) = self.tasks.lock() {
            tasks.retain(|t| !t.is_finished());
            tasks.push(handle);
        }
    }

    /// Waits for all background processing (album closing, retries) started so far.
    pub async fn drain(&self) {
        loop {
            let next = self.tasks.lock().ok().and_then(|mut t| t.pop());
            match next {
                Some(h) => {
                    let _ = h.await;
                }
                None => break,
            }
        }
    }

    // ------------------------------------------------------------------ one poll

    /// One `getUpdates` call and the handling of everything it returned (public for the gate-7 tests).
    pub async fn poll_once(self: &Arc<Self>, timeout_secs: u32) -> Result<(), ApiError> {
        let last = self
            .ingest
            .with_store(|s| s.get_setting(TELEGRAM_OFFSET_KEY))
            .ok()
            .flatten()
            .and_then(|v| v.parse::<i64>().ok());
        let updates = self.api.get_updates(last.map(|l| l + 1), timeout_secs).await?;
        match self.handle_updates(updates).await {
            Step::Done => Ok(()),
            Step::Retry(e) => Err(e),
        }
    }

    fn bound_user(&self) -> Option<i64> {
        self.ingest
            .with_store(|s| s.get_setting(keys::USER_ID))
            .ok()
            .flatten()
            .and_then(|v| v.parse().ok())
    }

    async fn reply(&self, chat_id: i64, text: &str) {
        let _ = self.api.send_message(chat_id, text).await;
    }

    async fn handle_updates(self: &Arc<Self>, updates: Vec<crate::telegram::Update>) -> Step {
        let mut bound = self.bound_user();
        let mut jobs: Vec<NewInboxJob> = Vec::new();
        let mut origin: Vec<(Option<String>, i64)> = Vec::new(); // per job: (media_group_id, chat_id)
        let mut captions: Vec<(String, String)> = Vec::new(); // (media_group_id, caption)
        let mut commit_upto: Option<i64> = None;
        let mut failure = None;

        for update in updates {
            if let Some(msg) = &update.message {
                match self.handle_message(msg, &mut bound).await {
                    Ok(Some(job)) => {
                        if let (Some(group), Some(c)) = (&msg.media_group_id, job.teacher_hint.clone()) {
                            captions.push((group.clone(), c));
                        }
                        origin.push((msg.media_group_id.clone(), msg.chat.id));
                        jobs.push(job);
                    }
                    Ok(None) => {}
                    Err(e) => {
                        failure = Some(e);
                        break;
                    }
                }
            }
            commit_upto = Some(update.update_id);
        }

        // Rows and offset in ONE transaction.
        let offset = commit_upto.map(|o| (TELEGRAM_OFFSET_KEY, o));
        let inserted = match self.ingest.with_store(|s| s.ingest_inbox_batch(&jobs, offset)) {
            Ok(v) => v,
            Err(e) => {
                tracing::warn!("storing capture jobs failed: {e}");
                return Step::Retry(ApiError::Rejected);
            }
        };
        for (group, caption) in &captions {
            let _ = self.ingest.with_store(|s| s.set_inbox_batch_hint(group, caption));
        }
        if inserted.iter().any(|i| *i) {
            self.ingest.emit(CaptureEvent::InboxChanged);
        }
        for ((job, (group, chat_id)), is_new) in jobs.iter().zip(origin).zip(inserted) {
            if !is_new {
                continue;
            }
            match group {
                Some(g) => {
                    if let Ok(mut batches) = self.batches.lock() {
                        let b = batches.entry(g).or_insert_with(|| Batch {
                            chat_id,
                            job_ids: Vec::new(),
                            last_seen: Instant::now(),
                        });
                        b.job_ids.push(job.job_id.clone());
                        b.last_seen = Instant::now();
                    }
                }
                None => self.spawn_finish(chat_id, vec![job.job_id.clone()]),
            }
        }
        match failure {
            Some(e) => Step::Retry(e),
            None => Step::Done,
        }
    }

    /// `Ok(Some(job))` for a new photo (already downloaded and stored), `Ok(None)` when nothing is to be inserted,
    /// `Err` for a transient failure that must be retried without acknowledging this update.
    async fn handle_message(
        &self,
        msg: &Message,
        bound: &mut Option<i64>,
    ) -> Result<Option<NewInboxJob>, ApiError> {
        let Some(from) = &msg.from else {
            return Ok(None);
        };
        if msg.chat.kind != "private" {
            return Ok(None);
        }
        let chat_id = msg.chat.id;
        let code = msg.text.as_deref().and_then(parse_pairing_command);

        match *bound {
            None => {
                // Unpaired: only a pairing attempt is answered, and only while a code is pending.
                if let Some(code) = code
                    && self.pairing.is_pending(SystemTime::now())
                {
                    {
                        if self.pairing.try_consume(&code, SystemTime::now()) {
                            let name = if from.first_name.trim().is_empty() {
                                from.username.clone().unwrap_or_default()
                            } else {
                                from.first_name.clone()
                            };
                            let saved = self.ingest.with_store(|s| {
                                s.set_setting(keys::USER_ID, &from.id.to_string())?;
                                s.set_setting(keys::CHAT_ID, &chat_id.to_string())?;
                                s.set_setting(keys::NAME, &name)
                            });
                            if saved.is_ok() {
                                *bound = Some(from.id);
                                self.reply(chat_id, PAIRED_HU).await;
                                self.ingest.emit(CaptureEvent::Status(self.state()));
                            }
                        } else {
                            self.reply(chat_id, PAIRING_FAILED_HU).await;
                        }
                    }
                }
                Ok(None)
            }
            Some(user) if user != from.id => Ok(None), // stranger: silent, before any download
            Some(_) => {
                if code.is_some() {
                    self.reply(chat_id, ALREADY_PAIRED_HU).await;
                    return Ok(None);
                }
                let Some((file_id, size)) = pick_image(msg) else {
                    self.reply(chat_id, HELP_HU).await;
                    return Ok(None);
                };
                let key = telegram_idempotency_key(chat_id, msg.message_id);
                if self.ingest.with_store(|s| s.inbox_has_key(&key)).unwrap_or(false) {
                    return Ok(None); // redelivery after a crash: already stored, do not download again
                }
                if size.is_some_and(|s| s > MAX_DOWNLOAD_BYTES) {
                    self.reply(chat_id, TOO_LARGE_HU).await;
                    return Ok(None);
                }
                let path = match self.api.get_file(&file_id).await {
                    Ok(f) => f.file_path,
                    Err(e @ (ApiError::Network | ApiError::Server | ApiError::RateLimited { .. })) => {
                        return Err(e);
                    }
                    Err(_) => {
                        self.reply(chat_id, DOWNLOAD_FAILED_HU).await;
                        return Ok(None);
                    }
                };
                let bytes = match self.api.download_file(&path).await {
                    Ok(b) => b,
                    Err(e @ (ApiError::Network | ApiError::Server | ApiError::RateLimited { .. })) => {
                        return Err(e);
                    }
                    Err(_) => {
                        self.reply(chat_id, DOWNLOAD_FAILED_HU).await;
                        return Ok(None);
                    }
                };
                if !enhance::is_decodable(&bytes) {
                    self.reply(chat_id, NOT_IMAGE_HU).await;
                    return Ok(None);
                }
                if let Some(claim) = self.ingest.figure_claims().take_waiting() {
                    // An editor placeholder waits for this photo: it becomes a figure, not an inbox job.
                    self.spawn_figure_claim(chat_id, claim, bytes);
                    return Ok(None);
                }
                let job_id = uuid::Uuid::now_v7().to_string();
                let Ok(raw) = self.ingest.store_raw(&job_id, &bytes) else {
                    return Err(ApiError::Rejected);
                };
                let hint = msg
                    .caption
                    .as_deref()
                    .map(str::trim)
                    .filter(|c| !c.is_empty())
                    .map(str::to_string);
                Ok(Some(NewInboxJob {
                    job_id,
                    idempotency_key: key,
                    source: JobSource::TelegramBot,
                    batch_id: msg.media_group_id.clone(),
                    received_at: now_rfc3339(),
                    teacher_hint: hint,
                    raw_image_path: raw,
                }))
            }
        }
    }

    /// Turns a claimed photo into a figure for the editor placeholder (in the background: the AI redraw takes a
    /// while and polling goes on), then tells the phone how it went.
    fn spawn_figure_claim(&self, chat_id: i64, claim: String, bytes: Vec<u8>) {
        let (ingest, api) = (self.ingest.clone(), self.api.clone());
        self.track(tokio::spawn(async move {
            let text = match ingest.fill_figure_claim(&claim, bytes).await {
                Some(ClaimState::Ready(..)) => FIGURE_DONE_HU,
                Some(_) => FIGURE_FAILED_HU,
                None => FIGURE_CLOSED_HU,
            };
            let _ = api.send_message(chat_id, text).await;
        }));
    }

    // ------------------------------------------------------------------ batches

    fn has_open_batches(&self) -> bool {
        self.batches.lock().map(|b| !b.is_empty()).unwrap_or(false)
    }

    /// Closes every album that has had no new member for `batch_close` (relative to `now`).
    pub fn close_due_batches(self: &Arc<Self>, now: Instant) {
        let due: Vec<Batch> = match self.batches.lock() {
            Ok(mut batches) => {
                let keys: Vec<String> = batches
                    .iter()
                    .filter(|(_, b)| now.saturating_duration_since(b.last_seen) >= self.cfg.batch_close)
                    .map(|(k, _)| k.clone())
                    .collect();
                keys.iter().filter_map(|k| batches.remove(k)).collect()
            }
            Err(_) => Vec::new(),
        };
        for b in due {
            self.spawn_finish(b.chat_id, b.job_ids);
        }
    }

    /// Processes the jobs of one finished message/album, then sends the single confirmation.
    fn spawn_finish(self: &Arc<Self>, chat_id: i64, job_ids: Vec<String>) {
        let w = self.clone();
        self.track(tokio::spawn(async move {
            let mut reviewed = 0u32;
            for id in &job_ids {
                if matches!(w.ingest.process_job(id).await, Ok(Outcome::Reviewed)) {
                    reviewed += 1;
                }
            }
            let text = match (job_ids.len(), reviewed) {
                (1, 1) => SINGLE_DONE_HU.to_string(),
                (1, _) => SINGLE_WAITING_HU.to_string(),
                (n, _) => album_text(n),
            };
            w.reply(chat_id, &text).await;
            if reviewed > 0 {
                w.ingest.emit(CaptureEvent::Ready {
                    count: reviewed,
                    source: JobSource::TelegramBot,
                });
            }
        }));
    }
}

/// The largest `PhotoSize`, or an `image/*` document (sent uncompressed as a file).
fn pick_image(msg: &Message) -> Option<(String, Option<u64>)> {
    if let Some(sizes) = &msg.photo {
        let best = sizes
            .iter()
            .max_by_key(|p| (u64::from(p.width) * u64::from(p.height), p.file_size.unwrap_or(0)))?;
        return Some((best.file_id.clone(), best.file_size));
    }
    let doc = msg.document.as_ref()?;
    doc.mime_type
        .as_deref()
        .is_some_and(|m| m.starts_with("image/"))
        .then(|| (doc.file_id.clone(), doc.file_size))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::telegram::{Chat, Document, PhotoSize};

    fn msg() -> Message {
        Message {
            message_id: 1,
            from: None,
            chat: Chat {
                id: 1,
                kind: "private".into(),
            },
            text: None,
            caption: None,
            photo: None,
            document: None,
            media_group_id: None,
        }
    }

    #[test]
    fn picks_largest_photo_or_image_document() {
        let mut m = msg();
        m.photo = Some(vec![
            PhotoSize {
                file_id: "s".into(),
                width: 90,
                height: 60,
                file_size: Some(1),
            },
            PhotoSize {
                file_id: "l".into(),
                width: 1280,
                height: 960,
                file_size: Some(9),
            },
            PhotoSize {
                file_id: "m".into(),
                width: 320,
                height: 240,
                file_size: Some(5),
            },
        ]);
        assert_eq!(pick_image(&m).unwrap().0, "l");
        let mut d = msg();
        d.document = Some(Document {
            file_id: "d".into(),
            mime_type: Some("image/png".into()),
            file_name: None,
            file_size: None,
        });
        assert_eq!(pick_image(&d).unwrap().0, "d");
        d.document = Some(Document {
            file_id: "d".into(),
            mime_type: Some("application/pdf".into()),
            file_name: None,
            file_size: None,
        });
        assert!(pick_image(&d).is_none());
        assert!(pick_image(&msg()).is_none());
    }

    #[test]
    fn backoff_grows_with_jitter_and_caps() {
        let mut b = Backoff::new(Duration::from_secs(1), Duration::from_secs(60));
        let delays: Vec<_> = (0..10).map(|_| b.next_delay()).collect();
        assert!(delays[0] >= Duration::from_secs(1) && delays[0] <= Duration::from_millis(1250));
        assert!(delays[1] >= Duration::from_secs(2) && delays[1] <= Duration::from_millis(2500));
        assert!(delays[2] >= Duration::from_secs(4));
        assert!(delays.iter().all(|d| *d <= Duration::from_secs(60)));
        assert_eq!(*delays.last().unwrap(), Duration::from_secs(60));
        b.reset();
        assert!(b.next_delay() <= Duration::from_millis(1250));
    }
}
