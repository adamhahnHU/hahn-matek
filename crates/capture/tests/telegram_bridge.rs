#![allow(clippy::unwrap_used)]
//! SPEC §10.2 gate 7 — Telegram → Inbox integration (ADR-010), with a mocked `TelegramApi` fed with recorded
//! `getUpdates` JSON, a mocked Vision OCR and a wiremock Gemini. No network.

use std::collections::{HashMap, VecDeque};
use std::io::Cursor;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use async_trait::async_trait;
use hm_ai::ocr::{DetectedDiagram, OcrDraft, OcrMetaSuggestion};
use hm_ai::settings::{AiSettings, TierConfig};
use hm_ai::{AiError, MemoryStore, ProviderKind, Router};
use hm_capture::ingest::{Ingestor, OcrEngine, OcrResult, WAITING_OFFLINE_HU};
use hm_capture::pairing::Pairing;
use hm_capture::telegram::{ApiError, BotInfo, FileInfo, TelegramApi, Update};
use hm_capture::worker::{PAIRED_HU, Worker, WorkerConfig, keys};
use hm_capture::{CaptureEvent, JobSource, JobStatus, PollingState};
use hm_store::Store;
use hm_store::inbox::TELEGRAM_OFFSET_KEY;
use hm_store::model::{Source, SourceCategory, SourceKind};
use image::{DynamicImage, GrayImage, ImageFormat, Luma};
use serde_json::{Value, json};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const USER: i64 = 42;

// ------------------------------------------------------------------ fixtures

/// A synthetic phone photo: shadow gradient, ruled lines, a drawn square and handwriting-like strokes.
fn photo_jpeg(seed: u8) -> Vec<u8> {
    let (w, h) = (640u32, 480u32);
    let mut img = GrayImage::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let mut v = 225.0 - 80.0 * (x as f32 / w as f32) - 30.0 * (y as f32 / h as f32);
            if y % 48 == 0 {
                v *= 0.9;
            }
            let figure = ((300..420).contains(&x) && (220..224).contains(&y))
                || ((300..420).contains(&x) && (340..344).contains(&y))
                || ((300..304).contains(&x) && (220..344).contains(&y))
                || ((416..420).contains(&x) && (220..344).contains(&y));
            let text =
                (40..260).contains(&x) && (60 + u32::from(seed) % 5..64 + u32::from(seed) % 5).contains(&y);
            if figure || text {
                v *= 0.2;
            }
            img.put_pixel(x, y, Luma([v.clamp(0.0, 255.0) as u8]));
        }
    }
    let mut out = Cursor::new(Vec::new());
    DynamicImage::ImageLuma8(img)
        .write_to(&mut out, ImageFormat::Jpeg)
        .unwrap();
    out.into_inner()
}

fn updates(v: Value) -> Vec<Update> {
    serde_json::from_value(v).unwrap()
}

fn photo_msg(update_id: i64, message_id: i64, from: i64, chat_kind: &str, file_id: &str) -> Value {
    json!({"update_id": update_id, "message": {
        "message_id": message_id, "from": {"id": from, "first_name": "Éva"},
        "chat": {"id": from, "type": chat_kind}, "date": 1,
        "photo": [{"file_id": format!("{file_id}-small"), "width": 90, "height": 67, "file_size": 900},
                  {"file_id": file_id, "width": 1280, "height": 960, "file_size": 90000}]}})
}

// ------------------------------------------------------------------ mocks

#[derive(Default)]
struct MockApi {
    updates: Mutex<Vec<Update>>,
    script: Mutex<VecDeque<Result<Vec<Update>, ApiError>>>,
    files: Mutex<HashMap<String, Vec<u8>>>,
    failing_downloads: Mutex<Vec<String>>,
    sent: Mutex<Vec<(i64, String)>>,
    get_updates_offsets: Mutex<Vec<Option<i64>>>,
    get_file_calls: Mutex<Vec<String>>,
    downloads: Mutex<Vec<String>>,
    webhook_deletes: Mutex<u32>,
}

#[async_trait]
impl TelegramApi for MockApi {
    async fn get_me(&self) -> Result<BotInfo, ApiError> {
        Ok(BotInfo {
            id: 1,
            username: Some("hm_bot".into()),
            first_name: "HM".into(),
        })
    }

    async fn delete_webhook(&self) -> Result<(), ApiError> {
        *self.webhook_deletes.lock().unwrap() += 1;
        Ok(())
    }

    async fn get_updates(&self, offset: Option<i64>, _timeout: u32) -> Result<Vec<Update>, ApiError> {
        self.get_updates_offsets.lock().unwrap().push(offset);
        if let Some(r) = self.script.lock().unwrap().pop_front() {
            return r;
        }
        // Telegram redelivers everything that has not been confirmed with a higher offset.
        let out: Vec<Update> = self
            .updates
            .lock()
            .unwrap()
            .iter()
            .filter(|u| u.update_id >= offset.unwrap_or(0))
            .cloned()
            .collect();
        if out.is_empty() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        Ok(out)
    }

    async fn get_file(&self, file_id: &str) -> Result<FileInfo, ApiError> {
        self.get_file_calls.lock().unwrap().push(file_id.to_string());
        Ok(FileInfo {
            file_path: format!("photos/{file_id}"),
            file_size: None,
        })
    }

    async fn download_file(&self, file_path: &str) -> Result<Vec<u8>, ApiError> {
        let id = file_path.trim_start_matches("photos/").to_string();
        if self.failing_downloads.lock().unwrap().contains(&id) {
            return Err(ApiError::Network);
        }
        self.downloads.lock().unwrap().push(id.clone());
        self.files
            .lock()
            .unwrap()
            .get(&id)
            .cloned()
            .ok_or(ApiError::Rejected)
    }

    async fn send_message(&self, chat_id: i64, text: &str) -> Result<(), ApiError> {
        self.sent.lock().unwrap().push((chat_id, text.to_string()));
        Ok(())
    }
}

impl MockApi {
    fn with_photos(updates_json: Value, files: &[&str]) -> Arc<Self> {
        let api = Arc::new(Self::default());
        *api.updates.lock().unwrap() = updates(updates_json);
        for (i, f) in files.iter().enumerate() {
            api.files
                .lock()
                .unwrap()
                .insert((*f).to_string(), photo_jpeg(i as u8));
        }
        api
    }

    fn sent_texts(&self) -> Vec<String> {
        self.sent.lock().unwrap().iter().map(|(_, t)| t.clone()).collect()
    }
}

struct MockOcr {
    result: Mutex<Result<OcrDraft, AiError>>,
    calls: Mutex<Vec<(Vec<u8>, Option<String>)>>,
}

impl MockOcr {
    fn ok() -> Arc<Self> {
        Arc::new(Self {
            result: Mutex::new(Ok(draft())),
            calls: Mutex::default(),
        })
    }
}

#[async_trait]
impl OcrEngine for MockOcr {
    async fn recognize(
        &self,
        png: Vec<u8>,
        hint: Option<String>,
        _sources: Vec<String>,
    ) -> Result<OcrDraft, AiError> {
        self.calls.lock().unwrap().push((png, hint));
        self.result.lock().unwrap().clone()
    }
}

fn draft() -> OcrDraft {
    OcrDraft {
        statement_markdown_math: "Oldja meg: $0.5x = 3.5$.\n\n![ábra](asset:fig1)".into(),
        detected_diagrams: vec![DetectedDiagram {
            bbox_norm: [0.43, 0.42, 0.67, 0.75],
        }],
        suggested: OcrMetaSuggestion {
            evfolyam: Some(11),
            szint: Some("középszint".into()),
            temakor_fo: Some("szamelmelet_algebra".into()),
            nehezseg: Some(2),
            tipus: Some("gyakorlo".into()),
            source_hint: Some("Sokszínű 11".into()),
            ..OcrMetaSuggestion::default()
        },
        confidence: 0.9,
    }
}

// ------------------------------------------------------------------ environment

struct Env {
    dir: tempfile::TempDir,
    store: Arc<Mutex<Store>>,
    ingest: Arc<Ingestor>,
    worker: Arc<Worker>,
    events: Arc<Mutex<Vec<CaptureEvent>>>,
    pairing: Arc<Pairing>,
}

fn test_cfg() -> WorkerConfig {
    WorkerConfig {
        poll_timeout_secs: 1,
        batch_poll_secs: 1,
        backoff_min: Duration::from_millis(10),
        backoff_max: Duration::from_millis(40),
        retry_interval: Duration::from_secs(3600),
        conflict_pause: Duration::from_millis(20),
        ..WorkerConfig::default()
    }
}

fn env_with(api: Arc<MockApi>, ocr: Arc<dyn OcrEngine>, paired: bool) -> Env {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open_in_memory().unwrap();
    store
        .save_source(&Source {
            id: "sokszinu-mat-11".into(),
            title: "Sokszínű matematika 11.".into(),
            short_label: "Sokszínű 11.".into(),
            category: SourceCategory::Tankonyv,
            kind: SourceKind::Textbook,
            authors: None,
            grade_hint: Some(11),
            edition_year: None,
            isbn: None,
            exam_year: None,
            exam_session: None,
            exam_level: None,
            exam_variant: None,
            exam_date: None,
            exam_variant_no: None,
            problem_count: 0,
        })
        .unwrap();
    if paired {
        store.set_setting(keys::USER_ID, &USER.to_string()).unwrap();
        store.set_setting(keys::CHAT_ID, &USER.to_string()).unwrap();
    }
    let store = Arc::new(Mutex::new(store));
    let events: Arc<Mutex<Vec<CaptureEvent>>> = Arc::default();
    let sink = events.clone();
    let ingest = Arc::new(Ingestor::new(
        store.clone(),
        dir.path().join("assets"),
        ocr,
        Arc::new(move |e| sink.lock().unwrap().push(e)),
    ));
    let pairing = Arc::new(Pairing::new());
    let worker = Worker::new(api.clone(), ingest.clone(), pairing.clone(), test_cfg());
    Env {
        dir,
        store,
        ingest,
        worker,
        events,
        pairing,
    }
}

fn env(api: Arc<MockApi>) -> (Env, Arc<MockOcr>) {
    let ocr = MockOcr::ok();
    (env_with(api, ocr.clone(), true), ocr)
}

impl Env {
    fn offset(&self) -> Option<String> {
        self.store
            .lock()
            .unwrap()
            .get_setting(TELEGRAM_OFFSET_KEY)
            .unwrap()
    }

    fn jobs(&self) -> Vec<hm_store::inbox::InboxRow> {
        let mut jobs = self.store.lock().unwrap().list_inbox_jobs(true).unwrap();
        jobs.reverse(); // oldest first
        jobs
    }

    fn asset(&self, rel: &str) -> std::path::PathBuf {
        self.dir.path().join("assets").join(rel)
    }

    fn close_albums(&self) {
        self.worker
            .close_due_batches(Instant::now() + Duration::from_secs(10));
    }
}

fn mean(img: &GrayImage) -> f64 {
    img.pixels().map(|p| f64::from(p.0[0])).sum::<f64>() / f64::from(img.width() * img.height())
}

// ------------------------------------------------------------------ tests

#[tokio::test]
async fn single_photo_becomes_a_reviewed_job_with_enhanced_image_and_figure_crop() {
    let mut msg = photo_msg(100, 7, USER, "private", "ph1");
    msg["message"]["caption"] = json!("Sokszínű 11. 84/3");
    let api = MockApi::with_photos(json!([msg]), &["ph1"]);
    let original = api.files.lock().unwrap()["ph1"].clone();
    let (env, ocr) = env(api.clone());

    env.worker.poll_once(1).await.unwrap();
    env.worker.drain().await;

    // Only the largest PhotoSize was fetched.
    assert_eq!(*api.get_file_calls.lock().unwrap(), ["ph1"]);
    let jobs = env.jobs();
    assert_eq!(jobs.len(), 1);
    let job = &jobs[0];
    assert_eq!(job.source, JobSource::TelegramBot);
    assert_eq!(job.idempotency_key, "telegram:42:7");
    assert_eq!(job.status, JobStatus::AwaitingReview);
    assert_eq!(job.teacher_hint.as_deref(), Some("Sokszínű 11. 84/3"));
    assert_eq!(env.offset().as_deref(), Some("100"));

    // The raw photo is kept untouched; the enhanced PNG exists and has a white background.
    assert_eq!(std::fs::read(env.asset(&job.raw_image_path)).unwrap(), original);
    let enhanced = std::fs::read(env.asset(job.enhanced_image_path.as_deref().unwrap())).unwrap();
    let page = image::load_from_memory(&enhanced).unwrap().to_luma8();
    let corner = image::imageops::crop_imm(&page, 520, 380, 100, 80).to_image();
    assert!(mean(&corner) > 245.0, "background mean {}", mean(&corner));
    // OCR got exactly that enhanced image and the caption.
    let calls = ocr.calls.lock().unwrap();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].0, enhanced);
    assert_eq!(calls[0].1.as_deref(), Some("Sokszínű 11. 84/3"));

    // OCR result: normalized document, Hungarian warning, figure crop file, matched source.
    let ocr_result: OcrResult = serde_json::from_value(job.ocr_result.clone().unwrap()).unwrap();
    let doc_json = ocr_result.statement_doc.to_string();
    assert!(doc_json.contains("3{,}5"), "decimal comma enforced: {doc_json}");
    assert!(!ocr_result.notation_warnings.is_empty());
    assert!(
        ocr_result
            .notation_warnings
            .iter()
            .all(|w| !w.to_lowercase().contains("latex"))
    );
    assert_eq!(ocr_result.suggested.source_id.as_deref(), Some("sokszinu-mat-11"));
    assert_eq!(ocr_result.suggested.source_ref.as_deref(), Some("84/3"));
    assert_eq!(ocr_result.suggested.evfolyam, Some(11));
    assert_eq!(ocr_result.figures.len(), 1);
    let hm_store::model::Figure::Asset { path, .. } = &ocr_result.figures[0] else {
        panic!("asset figure expected");
    };
    let fig = image::open(env.asset(path)).unwrap().to_luma8();
    assert!(fig.pixels().all(|p| p.0[0] == 0 || p.0[0] == 255), "binarized");
    assert!(
        fig.pixels().filter(|p| p.0[0] == 0).count() > 300,
        "figure outline kept"
    );
    assert!((185..=200).contains(&fig.width()), "crop width {}", fig.width());

    // One confirmation, one ready notification.
    assert_eq!(
        api.sent_texts(),
        ["Megérkezett és feldolgozva (1 fotó). Megtalálod a Beérkezett fotók között!"]
    );
    let events = env.events.lock().unwrap();
    assert!(events.contains(&CaptureEvent::Ready {
        count: 1,
        source: JobSource::TelegramBot
    }));
    assert!(events.contains(&CaptureEvent::InboxChanged));
}

#[tokio::test]
async fn album_shares_batch_id_and_caption_and_gets_one_confirmation_after_three_seconds() {
    let mut first = photo_msg(10, 1, USER, "private", "a1");
    first["message"]["media_group_id"] = json!("album-9");
    first["message"]["caption"] = json!("Témazáró 10.");
    let mut second = photo_msg(11, 2, USER, "private", "a2");
    second["message"]["media_group_id"] = json!("album-9");
    let mut third = photo_msg(12, 3, USER, "private", "a3");
    third["message"]["media_group_id"] = json!("album-9");
    let api = MockApi::with_photos(json!([first, second, third]), &["a1", "a2", "a3"]);
    let (env, ocr) = env(api.clone());

    env.worker.poll_once(1).await.unwrap();
    // Still inside the 3 s window: nothing processed, nothing sent.
    env.worker
        .close_due_batches(Instant::now() + Duration::from_secs(1));
    env.worker.drain().await;
    assert!(api.sent_texts().is_empty());
    assert_eq!(ocr.calls.lock().unwrap().len(), 0);
    assert_eq!(env.jobs().len(), 3);

    env.close_albums();
    env.worker.drain().await;
    assert_eq!(
        api.sent_texts(),
        ["3 fotó megérkezett a sorozatból. Megtalálod a Beérkezett fotók között!"]
    );
    let jobs = env.jobs();
    assert!(jobs.iter().all(|j| j.batch_id.as_deref() == Some("album-9")));
    assert!(
        jobs.iter()
            .all(|j| j.teacher_hint.as_deref() == Some("Témazáró 10.")),
        "caption applies to the album"
    );
    assert!(jobs.iter().all(|j| j.status == JobStatus::AwaitingReview));
    assert_eq!(env.offset().as_deref(), Some("12"));
    assert!(env.events.lock().unwrap().contains(&CaptureEvent::Ready {
        count: 3,
        source: JobSource::TelegramBot
    }));
}

#[tokio::test]
async fn stranger_and_non_private_chats_are_dropped_before_any_download_but_offset_advances() {
    let mut group = photo_msg(21, 2, USER, "group", "g1");
    group["message"]["chat"]["id"] = json!(-100);
    let api = MockApi::with_photos(
        json!([
            photo_msg(20, 1, 999, "private", "s1"),
            group,
            {"update_id": 22, "message": {"message_id": 3, "from": {"id": 999, "first_name": "X"},
                "chat": {"id": 999, "type": "private"}, "text": "/start 123456"}}
        ]),
        &["s1", "g1"],
    );
    let (env, ocr) = env(api.clone());
    env.worker.poll_once(1).await.unwrap();
    env.worker.drain().await;

    assert!(
        api.get_file_calls.lock().unwrap().is_empty(),
        "no getFile for strangers"
    );
    assert!(
        api.downloads.lock().unwrap().is_empty(),
        "no download for strangers"
    );
    assert!(env.jobs().is_empty());
    assert!(api.sent_texts().is_empty(), "strangers get no reply");
    assert_eq!(ocr.calls.lock().unwrap().len(), 0);
    assert_eq!(env.offset().as_deref(), Some("22"), "offset still advanced");
}

#[tokio::test]
async fn redelivery_after_a_crash_creates_no_duplicates_and_no_second_download() {
    let api = MockApi::with_photos(json!([photo_msg(50, 5, USER, "private", "r1")]), &["r1"]);
    let (env, _) = env(api.clone());
    env.worker.poll_once(1).await.unwrap();
    env.worker.drain().await;
    assert_eq!(env.jobs().len(), 1);
    assert_eq!(env.offset().as_deref(), Some("50"));

    // Simulated crash: the offset commit was lost, Telegram redelivers the update.
    env.store
        .lock()
        .unwrap()
        .set_setting(TELEGRAM_OFFSET_KEY, "")
        .unwrap();
    env.worker.poll_once(1).await.unwrap();
    env.worker.drain().await;

    assert_eq!(*api.get_updates_offsets.lock().unwrap(), vec![None, None]);
    assert_eq!(env.jobs().len(), 1, "idempotency key prevents a duplicate row");
    assert_eq!(api.downloads.lock().unwrap().len(), 1, "no second download");
    assert_eq!(env.offset().as_deref(), Some("50"));
    // The next poll continues after the acknowledged update.
    env.worker.poll_once(1).await.unwrap();
    assert_eq!(
        api.get_updates_offsets.lock().unwrap().last().copied().flatten(),
        Some(51)
    );
}

#[tokio::test]
async fn transient_download_failure_keeps_the_failed_update_unacknowledged() {
    let api = MockApi::with_photos(
        json!([
            photo_msg(60, 1, USER, "private", "ok1"),
            photo_msg(61, 2, USER, "private", "bad")
        ]),
        &["ok1", "bad"],
    );
    api.failing_downloads.lock().unwrap().push("bad".into());
    let (env, _) = env(api.clone());

    assert_eq!(env.worker.poll_once(1).await, Err(ApiError::Network));
    env.worker.drain().await;
    assert_eq!(env.jobs().len(), 1, "photo before the failure is stored");
    assert_eq!(
        env.offset().as_deref(),
        Some("60"),
        "offset stops before the failed update"
    );

    api.failing_downloads.lock().unwrap().clear();
    env.worker.poll_once(1).await.unwrap();
    env.worker.drain().await;
    assert_eq!(env.jobs().len(), 2);
    assert_eq!(env.offset().as_deref(), Some("61"));
}

#[tokio::test]
async fn documents_and_other_messages_follow_the_input_rules() {
    let api = MockApi::with_photos(
        json!([
            {"update_id": 70, "message": {"message_id": 1, "from": {"id": 42, "first_name": "Éva"},
                "chat": {"id": 42, "type": "private"},
                "document": {"file_id": "doc1", "mime_type": "image/png", "file_name": "t.png"}}},
            {"update_id": 71, "message": {"message_id": 2, "from": {"id": 42, "first_name": "Éva"},
                "chat": {"id": 42, "type": "private"},
                "document": {"file_id": "pdf1", "mime_type": "application/pdf"}}},
            {"update_id": 72, "message": {"message_id": 3, "from": {"id": 42, "first_name": "Éva"},
                "chat": {"id": 42, "type": "private"}, "text": "szia"}},
            {"update_id": 73, "edited_message": {"message_id": 3}}
        ]),
        &["doc1"],
    );
    let (env, _) = env(api.clone());
    env.worker.poll_once(1).await.unwrap();
    env.worker.drain().await;
    assert_eq!(env.jobs().len(), 1, "image document accepted");
    let sent = api.sent_texts();
    assert_eq!(sent.len(), 3, "{sent:?}");
    assert!(sent.iter().any(|t| t.contains("Megérkezett és feldolgozva")));
    assert_eq!(
        sent.iter().filter(|t| t.contains("fényképet")).count(),
        2,
        "help replies in Hungarian"
    );
    assert!(sent.iter().all(|t| !t.contains("JSON") && !t.contains("API")));
    assert_eq!(env.offset().as_deref(), Some("73"));
}

#[tokio::test]
async fn offline_ai_keeps_the_job_preprocessed_and_retries_when_it_is_back() {
    let api = MockApi::with_photos(json!([photo_msg(80, 1, USER, "private", "o1")]), &["o1"]);
    let ocr = MockOcr::ok();
    *ocr.result.lock().unwrap() = Err(AiError::Offline);
    let env = env_with(api.clone(), ocr.clone(), true);

    env.worker.poll_once(1).await.unwrap();
    env.worker.drain().await;
    let job = env.jobs().remove(0);
    assert_eq!(job.status, JobStatus::Preprocessed);
    assert_eq!(job.error_message_hu.as_deref(), Some(WAITING_OFFLINE_HU));
    assert!(job.enhanced_image_path.is_some());
    assert!(api.sent_texts()[0].contains("A feldolgozás megtörténik, amint lehet"));
    assert!(
        !env.events
            .lock()
            .unwrap()
            .iter()
            .any(|e| matches!(e, CaptureEvent::Ready { .. }))
    );

    // Connectivity returns.
    *ocr.result.lock().unwrap() = Ok(draft());
    assert_eq!(env.ingest.retry_pending().await.unwrap(), 1);
    let job = env.jobs().remove(0);
    assert_eq!(job.status, JobStatus::AwaitingReview);
    assert_eq!(job.error_message_hu, None);
    assert!(env.events.lock().unwrap().contains(&CaptureEvent::Ready {
        count: 1,
        source: JobSource::TelegramBot
    }));
    // Nothing is left to retry.
    assert_eq!(env.ingest.retry_pending().await.unwrap(), 0);
}

#[tokio::test]
async fn missing_key_waits_while_a_rejected_key_needs_the_teacher() {
    let api = MockApi::with_photos(json!([]), &[]);
    let ocr = MockOcr::ok();
    *ocr.result.lock().unwrap() = Err(AiError::KeyMissing);
    let env = env_with(api, ocr.clone(), true);
    let row = env.ingest.ingest_desktop(&photo_jpeg(1)).unwrap();
    env.ingest.process_job(&row.job_id).await.unwrap();
    let job = env.jobs().remove(0);
    assert_eq!(job.status, JobStatus::Preprocessed);
    assert!(job.error_message_hu.unwrap().contains("kulcs"));

    *ocr.result.lock().unwrap() = Err(AiError::InvalidKey);
    env.ingest.retry_job(&row.job_id).await.unwrap();
    let before = ocr.calls.lock().unwrap().len();
    assert_eq!(env.ingest.retry_pending().await.unwrap(), 0);
    assert_eq!(
        ocr.calls.lock().unwrap().len(),
        before,
        "no automatic retry with a rejected key"
    );

    *ocr.result.lock().unwrap() = Err(AiError::BadResponse);
    env.ingest.retry_job(&row.job_id).await.unwrap();
    assert_eq!(env.jobs().remove(0).status, JobStatus::Failed);
}

#[tokio::test]
async fn desktop_drop_is_idempotent_and_rejects_non_images() {
    let (env, _) = env(MockApi::with_photos(json!([]), &[]));
    let bytes = photo_jpeg(3);
    let a = env.ingest.ingest_desktop(&bytes).unwrap();
    let b = env.ingest.ingest_desktop(&bytes).unwrap();
    assert_eq!(a.job_id, b.job_id);
    assert!(a.idempotency_key.starts_with("sha256:"));
    assert_eq!(a.source, JobSource::DesktopFileDrop);
    assert!(env.ingest.ingest_desktop(b"hello").is_err());
    assert_eq!(env.jobs().len(), 1);
    // Discarded then dropped again → comes back.
    env.store
        .lock()
        .unwrap()
        .finish_inbox_job(&a.job_id, JobStatus::Discarded, None)
        .unwrap();
    let c = env.ingest.ingest_desktop(&bytes).unwrap();
    assert_eq!(c.job_id, a.job_id);
    assert_eq!(c.status, JobStatus::Received);
}

// ------------------------------------------------------------------ pairing through the worker

fn text_msg(update_id: i64, from: i64, text: &str) -> Value {
    json!({"update_id": update_id, "message": {"message_id": update_id, "from": {"id": from, "first_name": "Éva"},
        "chat": {"id": from, "type": "private"}, "text": text}})
}

#[tokio::test]
async fn pairing_with_deep_link_binds_the_account_and_confirms_in_hungarian() {
    let api = MockApi::with_photos(json!([]), &[]);
    let env = env_with(api.clone(), MockOcr::ok(), false);
    let code = env.pairing.start(SystemTime::now()).code;
    *api.updates.lock().unwrap() = updates(json!([
        // Before pairing, a photo from the same person is ignored (no download).
        photo_msg(1, 1, 7, "private", "early"),
        text_msg(2, 7, &format!("/start {code}"))
    ]));
    env.worker.poll_once(1).await.unwrap();
    {
        let s = env.store.lock().unwrap();
        assert_eq!(s.get_setting(keys::USER_ID).unwrap().as_deref(), Some("7"));
        assert_eq!(s.get_setting(keys::CHAT_ID).unwrap().as_deref(), Some("7"));
        assert_eq!(s.get_setting(keys::NAME).unwrap().as_deref(), Some("Éva"));
    }
    assert_eq!(api.sent_texts(), [PAIRED_HU]);
    assert!(api.get_file_calls.lock().unwrap().is_empty());
    // The code is single-use; after pairing only user 7 is accepted.
    assert!(!env.pairing.is_pending(SystemTime::now()));
    *api.updates.lock().unwrap() = updates(json!([
        photo_msg(3, 2, 8, "private", "x"),
        photo_msg(4, 3, 7, "private", "late")
    ]));
    api.files.lock().unwrap().insert("late".into(), photo_jpeg(9));
    env.worker.poll_once(1).await.unwrap();
    env.worker.drain().await;
    assert_eq!(env.jobs().len(), 1);
    assert_eq!(*api.get_file_calls.lock().unwrap(), ["late"]);
}

#[tokio::test]
async fn pairing_typed_fallback_wrong_code_and_expired_code() {
    let api = MockApi::with_photos(json!([]), &[]);
    let env = env_with(api.clone(), MockOcr::ok(), false);
    let code = env.pairing.start(SystemTime::now()).code;
    let wrong = if code == "000000" { "111111" } else { "000000" };
    *api.updates.lock().unwrap() = updates(json!([text_msg(1, 7, &format!("/parositas {wrong}"))]));
    env.worker.poll_once(1).await.unwrap();
    assert!(api.sent_texts()[0].contains("érvénytelen vagy lejárt"));
    assert_eq!(
        env.store.lock().unwrap().get_setting(keys::USER_ID).unwrap(),
        None
    );

    *api.updates.lock().unwrap() = updates(json!([text_msg(2, 7, &format!("/parositas {code}"))]));
    env.worker.poll_once(1).await.unwrap();
    assert_eq!(api.sent_texts().last().unwrap(), PAIRED_HU);
    assert_eq!(
        env.store
            .lock()
            .unwrap()
            .get_setting(keys::USER_ID)
            .unwrap()
            .as_deref(),
        Some("7")
    );

    // Expired (issued 11 minutes ago): silently not accepted.
    let api = MockApi::with_photos(json!([]), &[]);
    let env = env_with(api.clone(), MockOcr::ok(), false);
    let old = env
        .pairing
        .start(SystemTime::now() - Duration::from_secs(11 * 60))
        .code;
    *api.updates.lock().unwrap() = updates(json!([text_msg(1, 7, &format!("/start {old}"))]));
    env.worker.poll_once(1).await.unwrap();
    assert!(api.sent_texts().is_empty());
    assert_eq!(
        env.store.lock().unwrap().get_setting(keys::USER_ID).unwrap(),
        None
    );
}

// ------------------------------------------------------------------ the loop

#[tokio::test]
async fn loop_recovers_from_network_errors_ingests_and_stops_on_request() {
    let api = MockApi::with_photos(json!([photo_msg(90, 1, USER, "private", "l1")]), &["l1"]);
    api.script
        .lock()
        .unwrap()
        .extend([Err(ApiError::Network), Err(ApiError::Server)]);
    let (env, _) = env(api.clone());
    let handle = env.worker.spawn();
    let deadline = Instant::now() + Duration::from_secs(20);
    while env.jobs().iter().all(|j| j.status != JobStatus::AwaitingReview) {
        assert!(Instant::now() < deadline, "job never reached review");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(env.worker.state(), PollingState::Running);
    assert!(
        env.events
            .lock()
            .unwrap()
            .contains(&CaptureEvent::Status(PollingState::Offline))
    );
    handle.stop().await;
    assert_eq!(env.worker.state(), PollingState::Stopped);
    assert_eq!(env.jobs().len(), 1);

    // Restartable: a new loop on the same worker continues from the stored offset.
    let again = env.worker.spawn();
    tokio::time::sleep(Duration::from_millis(100)).await;
    again.stop().await;
    assert_eq!(env.jobs().len(), 1);
    assert_eq!(
        api.get_updates_offsets.lock().unwrap().last().copied().flatten(),
        Some(91)
    );
}

#[tokio::test]
async fn conflict_deletes_the_webhook_once_then_reports_conflict() {
    let api = MockApi::with_photos(json!([]), &[]);
    api.script
        .lock()
        .unwrap()
        .extend((0..50).map(|_| Err(ApiError::Conflict)));
    let (env, _) = env(api.clone());
    let handle = env.worker.spawn();
    let deadline = Instant::now() + Duration::from_secs(10);
    while env.worker.state() != PollingState::Conflict {
        assert!(Instant::now() < deadline, "never reported the conflict");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(*api.webhook_deletes.lock().unwrap(), 1);
    handle.stop().await;
    assert_eq!(*api.webhook_deletes.lock().unwrap(), 1, "deleteWebhook only once");
    assert_eq!(env.worker.state(), PollingState::Conflict);
}

#[tokio::test]
async fn invalid_token_ends_the_worker() {
    let api = MockApi::with_photos(json!([]), &[]);
    api.script.lock().unwrap().push_back(Err(ApiError::Unauthorized));
    let (env, _) = env(api);
    let handle = env.worker.spawn();
    let deadline = Instant::now() + Duration::from_secs(10);
    while !handle.is_finished() {
        assert!(
            Instant::now() < deadline,
            "worker kept running with a rejected token"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(env.worker.state(), PollingState::InvalidToken);
    handle.stop().await;
}

#[tokio::test]
async fn rate_limit_waits_for_retry_after() {
    let api = MockApi::with_photos(json!([photo_msg(95, 1, USER, "private", "rl")]), &["rl"]);
    api.script
        .lock()
        .unwrap()
        .push_back(Err(ApiError::RateLimited { retry_after: 1 }));
    let (env, _) = env(api.clone());
    let started = Instant::now();
    let handle = env.worker.spawn();
    while env.jobs().is_empty() {
        assert!(started.elapsed() < Duration::from_secs(15));
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(
        started.elapsed() >= Duration::from_millis(950),
        "honoured retry_after"
    );
    handle.stop().await;
}

// ------------------------------------------------------------------ real router against a wiremock Gemini

#[tokio::test]
async fn vision_ocr_through_the_router_with_a_mocked_gemini() {
    let server = MockServer::start().await;
    let answer = json!({
        "statement_markdown_math": "Oldja meg a $x^2 - 5x + 6 = 0$ egyenletet.\n\n![ábra](asset:fig1)",
        "detected_diagrams": [{"bbox_norm": [0.43, 0.42, 0.67, 0.75]}],
        "suggested": {"evfolyam": 10, "szint": "kozepszint", "temakor_fo": "szamelmelet_algebra",
                      "temakor_al": "Másodfokú egyenletek", "nehezseg": 2, "tipus": "gyakorlo",
                      "source_ref": null, "source_hint": null},
        "confidence": 0.93
    });
    Mock::given(method("POST"))
        .and(path("/v1beta/models/gemini-4-hydrogen:generateContent"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "candidates": [{"content": {"role": "model", "parts": [{"text": answer.to_string()}]}, "finishReason": "STOP"}],
            "usageMetadata": {"promptTokenCount": 10, "candidatesTokenCount": 5}
        })))
        .mount(&server)
        .await;
    let settings = AiSettings {
        fast: TierConfig {
            provider: ProviderKind::Gemini,
            base_url: server.uri(),
            model: "gemini-4-hydrogen".into(),
            timeout_secs: 5,
        },
        ..AiSettings::default()
    };
    let router = Router::new(
        settings,
        Arc::new(MemoryStore::with_keys(&[(ProviderKind::Gemini, "key")])),
    );

    let api = MockApi::with_photos(json!([photo_msg(110, 1, USER, "private", "v1")]), &["v1"]);
    let env = env_with(api, Arc::new(router), true);
    env.worker.poll_once(1).await.unwrap();
    env.worker.drain().await;

    let job = env.jobs().remove(0);
    assert_eq!(
        job.status,
        JobStatus::AwaitingReview,
        "{:?}",
        job.error_message_hu
    );
    let result: OcrResult = serde_json::from_value(job.ocr_result.unwrap()).unwrap();
    assert_eq!(result.suggested.evfolyam, Some(10));
    assert_eq!(
        result.suggested.temakor_al.as_deref(),
        Some("Másodfokú egyenletek és egyenlőtlenségek"),
        "abbreviated sub-topic maps onto the seeded vocabulary"
    );
    assert_eq!(result.figures.len(), 1);
    assert!(
        env.asset("inbox").read_dir().unwrap().any(|e| e
            .unwrap()
            .file_name()
            .to_string_lossy()
            .ends_with("_fig1.png"))
    );
    let requests = server.received_requests().await.unwrap();
    assert_eq!(requests.len(), 1, "one Vision call per photo");
    let body = String::from_utf8_lossy(&requests[0].body).to_string();
    assert!(body.contains("image/png"), "the cleaned image is sent as PNG");
    assert!(!body.contains("image/jpeg"), "never the raw photo");
}

// ------------------------------------------------------------------ „Ábra fotóról” (editor placeholder)

struct RedrawOcr {
    result: Mutex<Result<hm_ai::figure_redraw::Redraw, AiError>>,
    calls: Mutex<Vec<Vec<u8>>>,
}

#[async_trait]
impl OcrEngine for RedrawOcr {
    async fn recognize(&self, _: Vec<u8>, _: Option<String>, _: Vec<String>) -> Result<OcrDraft, AiError> {
        Ok(draft())
    }

    async fn redraw(&self, png: Vec<u8>) -> Result<hm_ai::figure_redraw::Redraw, AiError> {
        self.calls.lock().unwrap().push(png);
        self.result.lock().unwrap().clone()
    }
}

fn redraw_env(result: Result<hm_ai::figure_redraw::Redraw, AiError>) -> (Env, Arc<MockApi>, Arc<RedrawOcr>) {
    let api = MockApi::with_photos(
        json!([
            photo_msg(300, 30, USER, "private", "fig"),
            photo_msg(301, 31, USER, "private", "next")
        ]),
        &["fig", "next"],
    );
    let ocr = Arc::new(RedrawOcr {
        result: Mutex::new(result),
        calls: Mutex::default(),
    });
    (env_with(api.clone(), ocr.clone(), true), api, ocr)
}

#[tokio::test]
async fn a_waiting_placeholder_takes_the_next_photo_as_an_editable_figure() {
    use hm_capture::figure_claim::ClaimState;
    use hm_store::model::Figure;
    let spec = hm_diagrams::default_spec("triangle").unwrap();
    let (env, api, ocr) = redraw_env(Ok(hm_ai::figure_redraw::Redraw::Figure(Box::new(spec.clone()))));
    let claim = env.ingest.figure_claims().open();

    env.worker.poll_once(1).await.unwrap();
    env.worker.drain().await;

    // The first photo filled the placeholder; the second one went to the inbox as usual.
    let Some(ClaimState::Ready(fig, None)) = env.ingest.figure_claims().status(&claim) else {
        panic!("editable figure expected");
    };
    let Figure::Parametric { spec: got, .. } = *fig else {
        panic!("parametric figure expected");
    };
    assert_eq!(got, spec);
    let jobs = env.jobs();
    assert_eq!(jobs.len(), 1);
    assert_eq!(jobs[0].idempotency_key, "telegram:42:31");
    assert_eq!(env.offset().as_deref(), Some("301"));
    // The AI saw the original photo, enlarged (never the binarized one); the temporary picture is not kept.
    let calls = ocr.calls.lock().unwrap();
    assert_eq!(calls.len(), 1);
    let seen = image::load_from_memory(&calls[0]).unwrap().to_luma8();
    assert_eq!((seen.width(), seen.height()), (1280, 960));
    assert!(
        seen.pixels().any(|p| p.0[0] != 0 && p.0[0] != 255),
        "grey levels kept"
    );
    let photos = std::fs::read_dir(env.asset("photos"))
        .map(|d| d.count())
        .unwrap_or(0);
    assert_eq!(photos, 0);
    assert!(
        api.sent_texts()
            .contains(&"Megkaptam! Az ábra bekerült a feladatba a Hahn-Matek programban.".to_string())
    );
}

#[tokio::test]
async fn without_ai_the_placeholder_gets_the_cleaned_photo_and_the_reason() {
    use hm_capture::figure_claim::{ClaimState, RedrawFallback};
    use hm_store::model::Figure;
    for (result, want) in [
        (Err(AiError::Offline), RedrawFallback::Offline),
        (Err(AiError::KeyMissing), RedrawFallback::NoKey),
        (Err(AiError::BadResponse), RedrawFallback::Failed),
        (
            Ok(hm_ai::figure_redraw::Redraw::NotDrawable),
            RedrawFallback::NotDrawable,
        ),
    ] {
        let (env, _api, _ocr) = redraw_env(result);
        let claim = env.ingest.figure_claims().open();
        env.worker.poll_once(1).await.unwrap();
        env.worker.drain().await;
        let Some(ClaimState::Ready(fig, Some(reason))) = env.ingest.figure_claims().status(&claim) else {
            panic!("cleaned photo expected");
        };
        let Figure::Asset { path, mime, .. } = *fig else {
            panic!("picture expected");
        };
        assert_eq!(reason, want);
        assert_eq!(mime, "image/png");
        // A small picture is kept as it is (not binarized into a blurry mess).
        let img = image::open(env.asset(&path)).unwrap().to_luma8();
        assert_eq!((img.width(), img.height()), (640, 480));
    }
}

#[tokio::test]
async fn without_a_placeholder_photos_go_to_the_inbox() {
    let (env, _api, ocr) = redraw_env(Ok(hm_ai::figure_redraw::Redraw::NotDrawable));
    let claim = env.ingest.figure_claims().open();
    env.ingest.figure_claims().close(&claim);
    env.worker.poll_once(1).await.unwrap();
    env.worker.drain().await;
    assert_eq!(env.jobs().len(), 2);
    assert!(ocr.calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_placeholder_closed_while_the_figure_is_made_gets_nothing_and_the_phone_is_told() {
    let (env, api, _ocr) = redraw_env(Ok(hm_ai::figure_redraw::Redraw::NotDrawable));
    let claims = env.ingest.figure_claims().clone();
    let claim = claims.open();
    let taken = claims.take_waiting().unwrap();
    claims.close(&claim);
    assert_eq!(env.ingest.fill_figure_claim(&taken, photo_jpeg(1)).await, None);
    let photos = std::fs::read_dir(env.asset("photos"))
        .map(|d| d.count())
        .unwrap_or(0);
    assert_eq!(photos, 0, "the cleaned picture is not left behind");

    // Through the worker: the phone hears that the photo did not go in.
    let claim = claims.open();
    let worker = env.worker.clone();
    let poll = tokio::spawn(async move {
        worker.poll_once(1).await.unwrap();
        worker.drain().await;
    });
    claims.close(&claim); // races with the worker: either the photo goes to the inbox or the phone is told
    poll.await.unwrap();
    let texts = api.sent_texts();
    assert!(
        !texts.iter().any(|t| t.starts_with("Megkaptam! Az ábra bekerült")),
        "{texts:?}"
    );
}
