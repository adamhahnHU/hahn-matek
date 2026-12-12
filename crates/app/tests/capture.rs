#![allow(clippy::unwrap_used)]
//! Capture commands (`telegram_*`, inbox) through `AppService::call` with a mocked Telegram client and OCR backend.

use std::io::Cursor;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use base64::Engine as _;
use hm_ai::AiError;
use hm_ai::ocr::{DetectedDiagram, OcrDraft, OcrMetaSuggestion};
use hm_app::{AppService, CommandError, EventSink, NoEvents};
use hm_capture::ingest::OcrEngine;
use hm_capture::telegram::{ApiError, BotInfo, FileInfo, TelegramApi, Update};
use hm_capture::worker::WorkerConfig;
use image::{DynamicImage, GrayImage, ImageFormat, Luma};
use serde_json::{Value, json};

// ------------------------------------------------------------------ mocks

#[derive(Default)]
struct MockApi {
    me: Mutex<Option<Result<BotInfo, ApiError>>>,
    updates: Mutex<Vec<Update>>,
    sent: Mutex<Vec<String>>,
}

#[async_trait]
impl TelegramApi for MockApi {
    async fn get_me(&self) -> Result<BotInfo, ApiError> {
        self.me.lock().unwrap().clone().unwrap_or(Ok(BotInfo {
            id: 1,
            username: Some("hm_bot".into()),
            first_name: "HM".into(),
        }))
    }
    async fn delete_webhook(&self) -> Result<(), ApiError> {
        Ok(())
    }
    async fn get_updates(&self, offset: Option<i64>, _t: u32) -> Result<Vec<Update>, ApiError> {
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
        Ok(FileInfo {
            file_path: file_id.to_string(),
            file_size: None,
        })
    }
    async fn download_file(&self, _p: &str) -> Result<Vec<u8>, ApiError> {
        Ok(photo(1))
    }
    async fn send_message(&self, _c: i64, text: &str) -> Result<(), ApiError> {
        self.sent.lock().unwrap().push(text.to_string());
        Ok(())
    }
}

struct MockOcr(Mutex<Result<OcrDraft, AiError>>);

#[async_trait]
impl OcrEngine for MockOcr {
    async fn recognize(
        &self,
        _png: Vec<u8>,
        _h: Option<String>,
        _s: Vec<String>,
    ) -> Result<OcrDraft, AiError> {
        self.0.lock().unwrap().clone()
    }
}

fn draft() -> OcrDraft {
    OcrDraft {
        statement_markdown_math: "Oldja meg: $x^2 - 5x + 6 = 0$.".into(),
        detected_diagrams: vec![DetectedDiagram {
            bbox_norm: [0.3, 0.3, 0.6, 0.7],
        }],
        suggested: OcrMetaSuggestion {
            evfolyam: Some(10),
            temakor_fo: Some("szamelmelet_algebra".into()),
            ..OcrMetaSuggestion::default()
        },
        confidence: 0.9,
    }
}

fn photo(seed: u8) -> Vec<u8> {
    let mut img = GrayImage::from_pixel(300, 200, Luma([230]));
    for x in 40..200 {
        img.put_pixel(x, 50 + u32::from(seed % 20), Luma([20]));
        img.put_pixel(x, 51 + u32::from(seed % 20), Luma([20]));
    }
    let mut out = Cursor::new(Vec::new());
    DynamicImage::ImageLuma8(img)
        .write_to(&mut out, ImageFormat::Jpeg)
        .unwrap();
    out.into_inner()
}

fn b64(bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

#[derive(Default)]
struct Rec(Mutex<Vec<(String, Value)>>);
impl EventSink for Rec {
    fn emit(&self, name: &str, payload: Value) {
        self.0.lock().unwrap().push((name.to_string(), payload));
    }
}
impl Rec {
    fn names(&self) -> Vec<String> {
        self.0.lock().unwrap().iter().map(|(n, _)| n.clone()).collect()
    }
}

struct Fixture {
    svc: Arc<AppService>,
    api: Arc<MockApi>,
    ocr: Arc<MockOcr>,
    _dir: tempfile::TempDir,
}

fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let svc = Arc::new(AppService::open_in_memory_for_tests(&dir.path().join("assets")).unwrap());
    let api = Arc::new(MockApi::default());
    let api2 = api.clone();
    svc.set_telegram_factory(move |_token| api2.clone());
    let ocr = Arc::new(MockOcr(Mutex::new(Ok(draft()))));
    svc.set_ocr_engine(ocr.clone());
    svc.set_capture_config(WorkerConfig {
        poll_timeout_secs: 1,
        retry_interval: Duration::from_secs(3600),
        ..WorkerConfig::default()
    });
    Fixture {
        svc,
        api,
        ocr,
        _dir: dir,
    }
}

async fn call(s: &AppService, cmd: &str, args: Value) -> Result<Value, CommandError> {
    s.call(cmd, args, &NoEvents).await
}

fn problem_input(text: &str) -> Value {
    json!({
        "id": 12345, "evfolyam": 10, "szint": "kozepszint", "temakor_fo": "szamelmelet_algebra",
        "temakor_al": null, "nehezseg": 2, "tipus": "gyakorlo", "source_id": null, "source_ref": "84/3",
        "chapter_hint": null, "ajanlott_pontszam": 4, "exam_part": null, "exam_number": null,
        "official_points": null, "cimkek": [],
        "content_doc": {"type": "doc", "content": [{"type": "paragraph", "content": [{"type": "text", "text": text}]}]},
        "solution_doc": null, "diagrams": []
    })
}

async fn drop_photo(f: &Fixture, seed: u8) -> Value {
    let job = call(
        &f.svc,
        "inbox_drop_photo",
        json!({"file_name": "feladat.jpg", "bytes_base64": b64(&photo(seed))}),
    )
    .await
    .unwrap();
    f.svc.drain_capture_tasks().await;
    job
}

async fn list(f: &Fixture, include_done: bool) -> Vec<Value> {
    call(&f.svc, "list_inbox", json!({"include_done": include_done}))
        .await
        .unwrap()
        .as_array()
        .unwrap()
        .clone()
}

// ------------------------------------------------------------------ token + pairing

#[tokio::test]
async fn token_validation_maps_telegram_failures_to_stable_codes() {
    let f = fixture();
    let status = call(&f.svc, "telegram_status", Value::Null).await.unwrap();
    assert_eq!(status["token_configured"], false);
    assert_eq!(status["polling"], "stopped");

    *f.api.me.lock().unwrap() = Some(Err(ApiError::Unauthorized));
    assert_eq!(
        call(&f.svc, "telegram_set_token", json!({"token": "bad"}))
            .await
            .unwrap_err(),
        CommandError::TelegramInvalidToken
    );
    *f.api.me.lock().unwrap() = Some(Err(ApiError::Network));
    assert_eq!(
        call(&f.svc, "telegram_set_token", json!({"token": "x"}))
            .await
            .unwrap_err(),
        CommandError::TelegramOffline
    );
    assert!(matches!(
        call(&f.svc, "telegram_set_token", json!({"token": "x", "extra": 1}))
            .await
            .unwrap_err(),
        CommandError::InvalidArgs
    ));
    assert_eq!(
        call(&f.svc, "telegram_status", Value::Null).await.unwrap()["token_configured"],
        false,
        "a rejected token is not stored"
    );
    assert_eq!(
        call(&f.svc, "telegram_start_pairing", Value::Null)
            .await
            .unwrap_err(),
        CommandError::TelegramNotConfigured
    );

    *f.api.me.lock().unwrap() = None;
    let status = call(&f.svc, "telegram_set_token", json!({"token": " 123:abc "}))
        .await
        .unwrap();
    assert_eq!(status["token_configured"], true);
    assert_eq!(status["bot_username"], "hm_bot");
    assert_eq!(status["paired_user_id"], Value::Null);
    // null forgets token and pairing.
    let status = call(&f.svc, "telegram_set_token", json!({"token": null}))
        .await
        .unwrap();
    assert_eq!(status["token_configured"], false);
    assert_eq!(status["bot_username"], Value::Null);
}

#[tokio::test]
async fn pairing_flow_through_the_background_worker_and_unpair() {
    let f = fixture();
    let rec = Arc::new(Rec::default());
    f.svc.start_capture_worker(rec.clone());
    call(&f.svc, "telegram_set_token", json!({"token": "123:abc"}))
        .await
        .unwrap();

    let info = call(&f.svc, "telegram_start_pairing", Value::Null).await.unwrap();
    let code = info["code"].as_str().unwrap().to_string();
    assert_eq!(code.len(), 6);
    assert_eq!(info["deep_link"], format!("https://t.me/hm_bot?start={code}"));
    assert_eq!(info["fallback_command"], format!("/parositas {code}"));
    assert!(info["qr_svg"].as_str().unwrap().starts_with("<svg"));
    assert!(info["expires_at"].as_str().unwrap().ends_with('Z'));
    assert_eq!(
        call(&f.svc, "telegram_status", Value::Null).await.unwrap()["pairing_pending"],
        true
    );

    f.api.updates.lock().unwrap().extend(
        serde_json::from_value::<Vec<Update>>(json!([{"update_id": 1, "message": {
            "message_id": 1, "from": {"id": 7, "first_name": "Éva"}, "chat": {"id": 7, "type": "private"},
            "text": format!("/start {code}")}}]))
        .unwrap(),
    );
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        let status = call(&f.svc, "telegram_status", Value::Null).await.unwrap();
        if status["paired_user_id"] == 7 {
            assert_eq!(status["paired_name"], "Éva");
            assert_eq!(status["pairing_pending"], false);
            assert_eq!(status["polling"], "running");
            break;
        }
        assert!(Instant::now() < deadline, "never paired");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(
        f.api.sent.lock().unwrap()[0],
        "Sikeresen összekapcsolva a Hahn-Matek asztali programmal!"
    );
    assert!(
        rec.names().contains(&"telegram_status".to_string()),
        "UI is told about the pairing"
    );

    let status = call(&f.svc, "telegram_unpair", Value::Null).await.unwrap();
    assert_eq!(status["paired_user_id"], Value::Null);
    assert_eq!(status["token_configured"], true);

    // Forgetting the token stops the worker.
    let status = call(&f.svc, "telegram_set_token", json!({"token": null}))
        .await
        .unwrap();
    assert_eq!(status["polling"], "stopped");
    f.svc.stop_capture_worker().await;
}

// ------------------------------------------------------------------ inbox

#[tokio::test]
async fn desktop_drop_runs_the_pipeline_and_lists_newest_first() {
    let f = fixture();
    let first = drop_photo(&f, 1).await;
    assert_eq!(first["source"], "desktop_file_drop");
    assert!(first["raw_image_path"].as_str().unwrap().starts_with("inbox/"));
    let second = drop_photo(&f, 2).await;
    assert_ne!(first["job_id"], second["job_id"]);

    let jobs = list(&f, false).await;
    assert_eq!(jobs.len(), 2);
    assert_eq!(jobs[0]["job_id"], second["job_id"], "newest first");
    let job = &jobs[1];
    assert_eq!(job["status"], "awaiting_review");
    assert!(
        job["enhanced_image_path"]
            .as_str()
            .unwrap()
            .ends_with("_enhanced.png")
    );
    let ocr = &job["ocr"];
    assert_eq!(ocr["suggested"]["evfolyam"], 10);
    assert_eq!(ocr["suggested"]["temakor_fo"], "szamelmelet_algebra");
    assert_eq!(ocr["figures"].as_array().unwrap().len(), 1);
    assert_eq!(ocr["figures"][0]["kind"], "asset");
    assert_eq!(ocr["statement_doc"]["type"], "doc");
    assert!((ocr["confidence"].as_f64().unwrap() - 0.9).abs() < 1e-6);

    // Same file again → same job, not a new one.
    let again = drop_photo(&f, 1).await;
    assert_eq!(again["job_id"], first["job_id"]);
    assert_eq!(list(&f, false).await.len(), 2);

    // Not an image.
    assert_eq!(
        call(
            &f.svc,
            "inbox_drop_photo",
            json!({"file_name": "a.txt", "bytes_base64": b64(b"hello")})
        )
        .await
        .unwrap_err(),
        CommandError::ImageUnreadable
    );
    assert_eq!(
        call(
            &f.svc,
            "inbox_drop_photo",
            json!({"file_name": "a.txt", "bytes_base64": "%%%"})
        )
        .await
        .unwrap_err(),
        CommandError::InvalidArgs
    );
    // The inbox counter in the status bar follows.
    assert_eq!(
        call(&f.svc, "app_status", Value::Null).await.unwrap()["counts"]["inbox_pending"],
        2
    );
}

#[tokio::test]
async fn missing_key_job_reports_a_key_waiting_reason() {
    let f = fixture();
    *f.ocr.0.lock().unwrap() = Err(AiError::KeyMissing);
    drop_photo(&f, 4).await;
    let jobs = list(&f, false).await;
    assert_eq!(jobs[0]["status"], "preprocessed");
    assert_eq!(jobs[0]["waiting_reason"], "key");
}

#[tokio::test]
async fn offline_job_waits_and_manual_retry_completes_it() {
    let f = fixture();
    *f.ocr.0.lock().unwrap() = Err(AiError::Offline);
    let job = drop_photo(&f, 3).await;
    let id = job["job_id"].as_str().unwrap().to_string();
    let jobs = list(&f, false).await;
    assert_eq!(jobs[0]["status"], "preprocessed");
    assert!(
        jobs[0]["error_message_hu"]
            .as_str()
            .unwrap()
            .contains("lesz internet")
    );
    assert_eq!(jobs[0]["waiting_reason"], "offline");

    *f.ocr.0.lock().unwrap() = Ok(draft());
    let rec = Rec::default();
    f.svc
        .call("inbox_retry", json!({"job_id": id}), &rec)
        .await
        .unwrap();
    f.svc.drain_capture_tasks().await;
    assert!(rec.names().contains(&"inbox_changed".to_string()));
    let jobs = list(&f, false).await;
    assert_eq!(jobs[0]["status"], "awaiting_review");
    assert_eq!(jobs[0]["error_message_hu"], Value::Null);
    assert_eq!(jobs[0]["waiting_reason"], Value::Null);

    *f.ocr.0.lock().unwrap() = Err(AiError::BadResponse);
    call(&f.svc, "inbox_retry", json!({"job_id": id})).await.unwrap();
    f.svc.drain_capture_tasks().await;
    let jobs = list(&f, false).await;
    assert_eq!(jobs[0]["status"], "failed");
    assert!(
        jobs[0]["error_message_hu"]
            .as_str()
            .unwrap()
            .contains("nem sikerült")
    );
    assert_eq!(
        call(&f.svc, "inbox_retry", json!({"job_id": "nope"}))
            .await
            .unwrap_err(),
        CommandError::NotFound
    );
}

#[tokio::test]
async fn commit_to_bank_creates_a_new_problem_and_returns_the_sheet_snapshot() {
    let f = fixture();
    let job = drop_photo(&f, 4).await;
    let id = job["job_id"].as_str().unwrap();
    let rec = Rec::default();
    let result = f
        .svc
        .call(
            "inbox_commit",
            json!({"job_id": id, "input": problem_input("Oldja meg: 0.5x = 3.5"), "save_to_bank": true}),
            &rec,
        )
        .await
        .unwrap();
    assert!(rec.names().contains(&"inbox_changed".to_string()));
    let pid = result["problem_id"].as_i64().unwrap();
    assert_ne!(
        pid, 12345,
        "an inbox photo never overwrites a problem id from the form"
    );
    let item = &result["item"];
    assert_eq!(item["origin_problem_id"], pid);
    assert_eq!(item["points"], 4);
    assert_eq!(item["meta"]["evfolyam"], 10);
    assert_eq!(item["meta"]["source_label"], "84/3");
    let problem = call(&f.svc, "get_problem", json!({"id": pid})).await.unwrap();
    assert!(problem["plain_text"].as_str().unwrap().contains("Oldja meg"));

    assert!(list(&f, false).await.is_empty(), "committed jobs leave the inbox");
    let done = list(&f, true).await;
    assert_eq!(done[0]["status"], "committed");
    // A second commit of the same job is refused.
    assert!(matches!(
        call(
            &f.svc,
            "inbox_commit",
            json!({"job_id": id, "input": problem_input("x"), "save_to_bank": true})
        )
        .await
        .unwrap_err(),
        CommandError::InvalidInput { .. }
    ));
}

#[tokio::test]
async fn commit_without_saving_only_returns_the_snapshot_and_discard_hides_the_job() {
    let f = fixture();
    let a = drop_photo(&f, 5).await;
    let b = drop_photo(&f, 6).await;
    let before = call(&f.svc, "app_status", Value::Null).await.unwrap()["counts"]["problems"]
        .as_i64()
        .unwrap();
    let result = call(
        &f.svc,
        "inbox_commit",
        json!({"job_id": a["job_id"], "input": problem_input("Egy feladat"), "save_to_bank": false}),
    )
    .await
    .unwrap();
    assert_eq!(result["problem_id"], Value::Null);
    assert_eq!(result["item"]["origin_problem_id"], Value::Null);
    assert_eq!(result["item"]["content_doc"]["type"], "doc");
    let after = call(&f.svc, "app_status", Value::Null).await.unwrap()["counts"]["problems"]
        .as_i64()
        .unwrap();
    assert_eq!(before, after, "nothing entered the bank");

    assert_eq!(
        call(&f.svc, "inbox_discard", json!({"job_id": b["job_id"]}))
            .await
            .unwrap(),
        Value::Null
    );
    assert!(list(&f, false).await.is_empty());
    let all = list(&f, true).await;
    assert_eq!(all.len(), 2);
    assert!(all.iter().any(|j| j["status"] == "discarded"));
    assert_eq!(
        call(&f.svc, "inbox_discard", json!({"job_id": "nope"}))
            .await
            .unwrap_err(),
        CommandError::NotFound
    );
}

// ------------------------------------------------------------------ „Ábra fotóról” placeholder

#[tokio::test]
async fn figure_placeholder_takes_a_local_photo_like_a_telegram_one() {
    let f = fixture();
    let claim = call(&f.svc, "figure_listen_start", Value::Null).await.unwrap()["claim_id"]
        .as_str()
        .unwrap()
        .to_string();
    let status = |c: &str| {
        let svc = f.svc.clone();
        let c = c.to_string();
        async move {
            call(&svc, "figure_listen_status", json!({"claim_id": c}))
                .await
                .unwrap()
        }
    };
    assert_eq!(status(&claim).await, json!({"state": "waiting"}));

    // Not an image, or not the waiting placeholder: refused, the placeholder keeps waiting.
    let photo_args =
        |c: &str, bytes: &[u8]| json!({"claim_id": c, "file_name": "abra.jpg", "bytes_base64": b64(bytes)});
    assert_eq!(
        call(&f.svc, "figure_listen_photo", photo_args(&claim, b"hello"))
            .await
            .unwrap_err(),
        CommandError::ImageUnreadable
    );
    assert!(matches!(
        call(&f.svc, "figure_listen_photo", photo_args("other", &photo(3)))
            .await
            .unwrap_err(),
        CommandError::InvalidInput { .. }
    ));

    let r = call(&f.svc, "figure_listen_photo", photo_args(&claim, &photo(3)))
        .await
        .unwrap();
    assert_eq!(r, json!({"state": "working"}));
    f.svc.drain_capture_tasks().await;
    // The mock engine cannot redraw: the cleaned photo is the figure, with the reason.
    let done = status(&claim).await;
    assert_eq!(done["state"], "ready");
    assert_eq!(done["fallback"], "not_drawable");
    assert_eq!(done["figure"]["kind"], "asset");
    assert!(done["figure"]["path"].as_str().unwrap().starts_with("photos/"));
    // No inbox job was made.
    assert!(list(&f, true).await.is_empty());

    call(&f.svc, "figure_listen_cancel", json!({"claim_id": claim}))
        .await
        .unwrap();
    assert_eq!(status(&claim).await, json!({"state": "closed"}));
}

#[tokio::test]
async fn a_new_placeholder_closes_the_older_one() {
    let f = fixture();
    let a = call(&f.svc, "figure_listen_start", Value::Null).await.unwrap()["claim_id"].clone();
    let _b = call(&f.svc, "figure_listen_start", Value::Null).await.unwrap();
    let s = call(&f.svc, "figure_listen_status", json!({"claim_id": a}))
        .await
        .unwrap();
    assert_eq!(s, json!({"state": "closed"}));
}

struct TriangleRedraw(Mutex<Vec<Vec<u8>>>);

#[async_trait]
impl OcrEngine for TriangleRedraw {
    async fn recognize(&self, _: Vec<u8>, _: Option<String>, _: Vec<String>) -> Result<OcrDraft, AiError> {
        Ok(draft())
    }
    async fn redraw(&self, png: Vec<u8>) -> Result<hm_ai::figure_redraw::Redraw, AiError> {
        self.0.lock().unwrap().push(png);
        Ok(hm_ai::figure_redraw::Redraw::Figure(Box::new(
            hm_diagrams::default_spec("triangle").unwrap(),
        )))
    }
}

#[tokio::test]
async fn a_picture_of_a_task_is_redrawn_as_an_editable_figure() {
    let f = fixture();
    // A Word-like vector picture and a small screenshot, both stored as task pictures.
    let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="120" height="60"><line x1="0" y1="30" x2="120" y2="10" stroke="red"/></svg>"#;
    let up_svg = call(
        &f.svc,
        "upload_image_bytes",
        json!({"file_name": "abra.svg", "bytes_base64": b64(svg)}),
    )
    .await
    .unwrap();
    let up_jpg = call(
        &f.svc,
        "upload_image_bytes",
        json!({"file_name": "kep.jpg", "bytes_base64": b64(&photo(2))}),
    )
    .await
    .unwrap();

    // The default test engine cannot redraw: a reason, no figure.
    let r = call(&f.svc, "redraw_image_figure", json!({"path": up_jpg["path"]}))
        .await
        .unwrap();
    assert_eq!(r, json!({"spec": null, "fallback": "not_drawable"}));

    let engine = Arc::new(TriangleRedraw(Mutex::default()));
    f.svc.set_ocr_engine(engine.clone());
    for up in [&up_svg, &up_jpg] {
        let r = call(&f.svc, "redraw_image_figure", json!({"path": up["path"]}))
            .await
            .unwrap();
        assert_eq!(r["spec"]["kind"], "triangle");
        assert_eq!(r["fallback"], Value::Null);
    }
    // The model saw raster pictures, enlarged to at least 1280 px.
    for png in engine.0.lock().unwrap().iter() {
        let img = image::load_from_memory(png).unwrap();
        assert!(img.width().max(img.height()) >= 1280);
    }

    for bad in ["../secret.png", "/etc/passwd", ""] {
        assert!(matches!(
            call(&f.svc, "redraw_image_figure", json!({"path": bad}))
                .await
                .unwrap_err(),
            CommandError::InvalidInput { .. }
        ));
    }
    assert_eq!(
        call(&f.svc, "redraw_image_figure", json!({"path": "uploads/none.png"}))
            .await
            .unwrap_err(),
        CommandError::NotFound
    );
}
