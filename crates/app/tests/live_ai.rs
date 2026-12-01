#![allow(clippy::unwrap_used, clippy::expect_used)]
//! LIVE AI harness (never runs in CI): drives every AI feature through the `hm-app` service layer — the same path the
//! UI uses — against the real vendors, and writes one JSON line per call for the evaluation matrix.
//!
//! Run (keys are read from the environment or from the file named by `HM_KEYS_FILE`, `export NAME=value` lines; the
//! test is a silent no-op without a key):
//! ```text
//! HM_KEYS_FILE=/path/keys.env HM_LIVE_MODEL=gemini:gemini-4-hydrogen HM_LIVE_FEATURES=variant_numbers \
//!   HM_LIVE_ONLY=quadratic_eq,venn_sets HM_LIVE_OUT=/tmp/live.jsonl \
//!   cargo test -p hm-app --test live_ai -- --ignored --nocapture
//! ```
//! * `HM_LIVE_MODEL` — `<provider>:<model>` used for both tiers (`gemini:…`, `deepseek:…`); default Gemini hydrogen.
//! * `HM_LIVE_FEATURES` — comma list of `connection`, `variant_numbers`, `variant_story`, `group`, `model_solution`,
//!   `compose`, `ocr` (default: `variant_numbers`).
//! * `HM_LIVE_ONLY` — corpus item names (default: all of `tests/fixtures/live_corpus.json`).
//!
//! Keys are never written anywhere; the output file holds results, timings and token counts only.

use std::io::Write;
use std::time::Instant;

use hm_ai::ProviderKind;
use hm_ai::settings::{AiSettings, TierConfig};
use hm_app::{AppService, NoEvents};
use serde_json::{Value, json};

const CORPUS: &str = include_str!("fixtures/live_corpus.json");

/// Offline: every corpus statement/solution (and tricky shapes) survives document → Markdown-math → document, which
/// is how sheet content travels to the model and back (`convert::problem_for_ai` / `mutated_copy`).
#[test]
fn content_round_trips_through_markdown_math() {
    use hm_math_core::doc::{from_markdown_math, to_markdown_math};
    let all: Vec<Value> = serde_json::from_str(CORPUS).unwrap();
    let mut samples: Vec<String> = all
        .iter()
        .flat_map(|c| [c["statement_md"].as_str(), c["solution_md"].as_str()])
        .flatten()
        .map(str::to_string)
        .collect();
    samples.extend(
        [
            "Adott: **félkövér** és *dőlt* szöveg, $x^2$.\n\na) első $\\frac{1}{2}$\nb) második **rész**\nc) harmadik",
            "Oldd meg!\n\n$$\\frac{x + 3}{x - 1} = 3$$\n\nMajd ellenőrizd.",
            "Számítsd ki!\n\n![Ábra](diagram:fig-1)\n\na) $c = ?$\nb) $T = ?$",
            "1. első lépés\n2. második lépés\n\n- pont\n- másik pont",
        ]
        .map(str::to_string),
    );
    for md in samples {
        let doc = from_markdown_math(&md).doc;
        let back = from_markdown_math(&to_markdown_math(&doc)).doc;
        assert_eq!(
            back,
            doc,
            "round trip changed the document of:\n{md}\n→\n{}",
            to_markdown_math(&doc)
        );
    }
}

fn load_keys() {
    if let Ok(path) = std::env::var("HM_KEYS_FILE")
        && let Ok(text) = std::fs::read_to_string(path)
    {
        for line in text.lines() {
            let line = line.trim().trim_start_matches("export ").trim();
            if let Some((k, v)) = line.split_once('=')
                && std::env::var(k).is_err()
            {
                KEYS.lock().unwrap().push((
                    k.to_string(),
                    v.trim().trim_matches('"').trim_matches('\'').to_string(),
                ));
            }
        }
    }
}

static KEYS: std::sync::Mutex<Vec<(String, String)>> = std::sync::Mutex::new(Vec::new());

fn key(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .or_else(|| {
            KEYS.lock()
                .unwrap()
                .iter()
                .find(|(k, _)| k == name)
                .map(|(_, v)| v.clone())
        })
        .filter(|v| !v.is_empty())
}

fn env_list(name: &str, default: &str) -> Vec<String> {
    std::env::var(name)
        .unwrap_or_else(|_| default.to_string())
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

/// A corpus entry as a sheet item (content through the same Markdown-math → document converter the packs use).
pub fn corpus_item(c: &Value, idx: usize) -> Value {
    let md = |k: &str| {
        c[k].as_str()
            .map(|s| hm_math_core::doc::from_markdown_math(s).doc)
    };
    json!({
        "id": format!("live-{idx}"),
        "origin_problem_id": null,
        "points": c["points"],
        "content_doc": md("statement_md").unwrap(),
        "solution_doc": md("solution_md"),
        "diagrams": c.get("diagrams").cloned().unwrap_or(json!([])),
        "meta": {"evfolyam": c["evfolyam"], "szint": "kozepszint", "temakor_fo": c["temakor_fo"],
                 "temakor_al": c["temakor_al"], "nehezseg": c["nehezseg"], "source_label": null},
        "pair_id": null,
        "verification": null,
        "answers": c.get("answer").map_or(Value::Null, |a| json!([{"part": null, "space": a}]))
    })
}

struct Live {
    svc: AppService,
    _dir: tempfile::TempDir,
    model: String,
    out: Option<std::fs::File>,
}

impl Live {
    async fn call(&self, cmd: &str, args: Value) -> Result<Value, Value> {
        self.svc
            .call(cmd, args, &NoEvents)
            .await
            .map_err(|e| serde_json::to_value(e).unwrap())
    }

    /// Router records produced since the last call (cleared afterwards).
    async fn drain_debug(&self) -> Vec<Value> {
        let log = self.call("ai_debug_log", json!({})).await.unwrap_or(json!([]));
        let _ = self.call("ai_debug_clear", json!({})).await;
        log.as_array().cloned().unwrap_or_default()
    }

    fn record(&mut self, mut rec: Value, calls: &[Value]) {
        let sum = |k: &str| calls.iter().map(|c| c[k].as_u64().unwrap_or(0)).sum::<u64>();
        rec["model"] = json!(self.model);
        rec["calls"] = json!(calls.len());
        rec["input_tokens"] = json!(sum("input_tokens"));
        rec["output_tokens"] = json!(sum("output_tokens"));
        rec["thinking_tokens"] = json!(sum("thinking_tokens"));
        rec["call_errors"] = json!(
            calls
                .iter()
                .filter_map(|c| c.get("error").filter(|e| !e.is_null()).cloned())
                .collect::<Vec<_>>()
        );
        println!("{rec}");
        if let Some(f) = self.out.as_mut() {
            writeln!(f, "{rec}").unwrap();
        }
        // Full router records (answer texts, parsed JSON) for offline analysis — never committed.
        if let Ok(p) = std::env::var("HM_LIVE_DEBUG_OUT") {
            let mut f = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(p)
                .unwrap();
            for c in calls {
                writeln!(
                    f,
                    "{}",
                    json!({"problem": rec["problem"], "feature": rec["feature"], "call": c})
                )
                .unwrap();
            }
        }
    }
}

async fn setup() -> Option<Live> {
    load_keys();
    let spec = std::env::var("HM_LIVE_MODEL").unwrap_or_else(|_| "gemini:gemini-4-hydrogen".into());
    let (vendor, model) = spec.split_once(':').unwrap_or(("gemini", spec.as_str()));
    let (provider, base_url, key_name, provider_code) = match vendor {
        "deepseek" => (
            ProviderKind::OpenAiCompatible,
            "https://api.deepseek.com",
            "HM_DEEPSEEK_KEY",
            "open_ai_compatible",
        ),
        _ => (
            ProviderKind::Gemini,
            "https://generativelanguage.googleapis.com",
            "HM_GEMINI_KEY",
            "gemini",
        ),
    };
    let api_key = key(key_name)?;
    let dir = tempfile::tempdir().unwrap();
    let svc = AppService::open_in_memory_for_tests(&dir.path().join("assets")).unwrap();
    let tier = |timeout_secs| TierConfig {
        provider,
        base_url: base_url.into(),
        model: model.into(),
        timeout_secs,
    };
    // OCR needs vision: a text-only reasoning model keeps the default vision model for tier 1 when possible.
    let fast = if model == "deepseek-v4-pro" {
        TierConfig {
            model: "deepseek-flash".into(),
            ..tier(90)
        }
    } else {
        tier(90)
    };
    let settings = AiSettings {
        fast,
        reasoning: tier(300),
        allow_fallback: false,
        budget_mode: false,
        fast_fallback: None,
        reasoning_fallback: None,
        ..AiSettings::default()
    };
    svc.call("save_ai_settings", json!({"settings": settings}), &NoEvents)
        .await
        .unwrap();
    svc.call(
        "set_api_key",
        json!({"provider": provider_code, "key": api_key}),
        &NoEvents,
    )
    .await
    .unwrap();
    let out = std::env::var("HM_LIVE_OUT").ok().map(|p| {
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(p)
            .unwrap()
    });
    Some(Live {
        svc,
        _dir: dir,
        model: spec.clone(),
        out,
    })
}

fn corpus() -> Vec<(usize, Value)> {
    let all: Vec<Value> = serde_json::from_str(CORPUS).unwrap();
    let only = env_list("HM_LIVE_ONLY", "");
    all.into_iter()
        .enumerate()
        .filter(|(_, c)| only.is_empty() || only.iter().any(|o| c["name"] == o.as_str()))
        .collect()
}

fn summary_of_item(before: &Value, after: &Value) -> Value {
    let text = |v: &Value| hm_math_core::doc::to_markdown_math(v);
    json!({
        "statement": text(&after["content_doc"]),
        "solution": after["solution_doc"].as_object().map(|_| text(&after["solution_doc"])),
        "content_changed": before["content_doc"] != after["content_doc"],
        "figures_changed": before["diagrams"] != after["diagrams"],
        "answer_changed": before["answers"] != after["answers"],
        "answer": after["answers"],
        "diagrams": after["diagrams"],
        "points_kept": before["points"] == after["points"],
    })
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "live vendor calls; needs keys (see module docs)"]
async fn live_ai_matrix() {
    let Some(mut live) = setup().await else {
        eprintln!("live_ai: no key, skipped");
        return;
    };
    let features = env_list("HM_LIVE_FEATURES", "variant_numbers");
    live.drain_debug().await;

    if features.iter().any(|f| f == "connection") {
        for tier in ["fast", "reasoning"] {
            let t = Instant::now();
            let r = live.call("test_ai_connection", json!({"tier": tier})).await;
            let calls = live.drain_debug().await;
            live.record(
                json!({"feature": "connection", "tier": tier, "result": r.unwrap_or_else(|e| e),
                       "ms": t.elapsed().as_millis() as u64}),
                &calls,
            );
        }
    }

    for mode in ["variant_numbers", "variant_story"] {
        if !features.iter().any(|f| f == mode) {
            continue;
        }
        let wire_mode = if mode == "variant_numbers" {
            "numbers_only"
        } else {
            "story_and_numbers"
        };
        for (idx, c) in corpus() {
            let item = corpus_item(&c, idx);
            let t = Instant::now();
            let r = live
                .call("mutate_item", json!({"item": item, "mode": wire_mode}))
                .await;
            let ms = t.elapsed().as_millis() as u64;
            let calls = live.drain_debug().await;
            let rec = match r {
                Ok(v) => json!({
                    "feature": mode, "problem": c["name"], "ok": true, "ms": ms,
                    "status": v["item"]["verification"]["status"],
                    "attempts": v["item"]["verification"]["attempts"],
                    "family": v["item"]["verification"]["family"],
                    "reasons_hu": v["item"]["verification"]["reasons_hu"],
                    "diagrams_updated": v["diagrams_updated"],
                    "detail": summary_of_item(&item, &v["item"]),
                }),
                Err(e) => json!({"feature": mode, "problem": c["name"], "ok": false, "ms": ms, "error": e}),
            };
            live.record(rec, &calls);
        }
    }

    if features.iter().any(|f| f == "model_solution") {
        for (idx, c) in corpus() {
            let item = corpus_item(&c, idx);
            let t = Instant::now();
            let r = live.call("generate_model_solution", json!({"item": item})).await;
            let ms = t.elapsed().as_millis() as u64;
            let calls = live.drain_debug().await;
            let rec = match r {
                Ok(v) => json!({"feature": "model_solution", "problem": c["name"], "ok": true, "ms": ms,
                    "text": hm_math_core::doc::to_markdown_math(&v["solution_doc"])}),
                Err(e) => {
                    json!({"feature": "model_solution", "problem": c["name"], "ok": false, "ms": ms, "error": e})
                }
            };
            live.record(rec, &calls);
        }
    }

    if features.iter().any(|f| f == "group") {
        let items: Vec<Value> = corpus().iter().map(|(i, c)| corpus_item(c, *i)).collect();
        let t = Instant::now();
        let r = live.call("generate_group", json!({"items": items})).await;
        let ms = t.elapsed().as_millis() as u64;
        let calls = live.drain_debug().await;
        let rec = match r {
            Ok(v) => {
                let states: Vec<Value> = v["items"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|i| {
                        json!([
                            i["verification"]["status"],
                            i["verification"]["attempts"],
                            i["verification"]["reasons_hu"]
                        ])
                    })
                    .collect();
                json!({"feature": "group", "ok": true, "ms": ms, "items": states, "parity": v["parity"]})
            }
            Err(e) => json!({"feature": "group", "ok": false, "ms": ms, "error": e}),
        };
        live.record(rec, &calls);
    }

    if features.iter().any(|f| f == "compose") {
        for request in [
            "Csinálj egy 6 feladatos órai gyakorlót 10. évfolyamnak másodfokú egyenletekből és függvényekből!",
            "Készíts érettségi gyakorlót valószínűségszámításból és statisztikából!",
        ] {
            let t = Instant::now();
            let r = live
                .call(
                    "compose_worksheet",
                    json!({"request": {"request_hu": request, "preset": null}}),
                )
                .await;
            let ms = t.elapsed().as_millis() as u64;
            let calls = live.drain_debug().await;
            let rec = match r {
                Ok(v) => json!({"feature": "compose", "ok": true, "ms": ms, "title": v["suggested_title"],
                    "selected": v["selected_ids"], "note": v["note_hu"]}),
                Err(e) => json!({"feature": "compose", "ok": false, "ms": ms, "error": e}),
            };
            live.record(rec, &calls);
        }
    }

    if features.iter().any(|f| f == "ocr") {
        let path =
            std::env::var("HM_LIVE_OCR_IMAGE").expect("HM_LIVE_OCR_IMAGE = path of a PNG/JPEG problem photo");
        let bytes = std::fs::read(&path).unwrap();
        use base64::Engine;
        let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
        let t = Instant::now();
        let job = live
            .call(
                "inbox_drop_photo",
                json!({"file_name": "feladat.png", "bytes_base64": b64}),
            )
            .await
            .unwrap();
        let id = job["job_id"].as_str().unwrap().to_string();
        let mut last = Value::Null;
        for _ in 0..240 {
            let jobs = live
                .call("list_inbox", json!({"include_done": true}))
                .await
                .unwrap();
            last = jobs
                .as_array()
                .unwrap()
                .iter()
                .find(|j| j["job_id"] == id.as_str())
                .cloned()
                .unwrap_or(Value::Null);
            if !matches!(
                last["status"].as_str(),
                Some("received" | "preprocessed" | "ocr_running")
            ) {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        }
        let ms = t.elapsed().as_millis() as u64;
        let calls = live.drain_debug().await;
        live.record(
            json!({"feature": "ocr", "ok": last["ocr"].is_object(), "ms": ms, "status": last["status"],
                   "statement": last["ocr"]["statement_doc"].as_object().map(|_| hm_math_core::doc::to_markdown_math(&last["ocr"]["statement_doc"])),
                   "suggested": last["ocr"]["suggested"], "error": last["error_message_hu"]}),
            &calls,
        );
    }
}
