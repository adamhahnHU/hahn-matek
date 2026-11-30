#![allow(clippy::unwrap_used)]
//! AI Feladatsor Összeállító (Addendum C, §10 Phase 4 gate) against the real seeded store with a mocked
//! tool-calling model: filter relaxation, strict Érettségi filtering, fabricated ids, zero-network swap.

use std::sync::atomic::{AtomicUsize, Ordering};

use hm_ai::ProviderKind;
use hm_ai::settings::{AiSettings, TierConfig};
use hm_app::{AppService, CommandError, NoEvents};
use serde_json::{Value, json};
use wiremock::matchers::method;
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

fn svc() -> (AppService, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let s = AppService::open_in_memory_for_tests(&dir.path().join("assets")).unwrap();
    (s, dir)
}

async fn call(s: &AppService, cmd: &str, args: Value) -> Result<Value, CommandError> {
    s.call(cmd, args, &NoEvents).await
}

async fn ok(s: &AppService, cmd: &str, args: Value) -> Value {
    call(s, cmd, args).await.unwrap()
}

async fn ai_service(g: &MockServer) -> (AppService, tempfile::TempDir) {
    let (s, d) = svc();
    let tier = || TierConfig {
        provider: ProviderKind::Gemini,
        base_url: g.uri(),
        model: "gemini-4-hydrogen".into(),
        timeout_secs: 5,
    };
    let settings = AiSettings {
        fast: tier(),
        reasoning: tier(),
        fast_fallback: None,
        reasoning_fallback: None,
        allow_fallback: false,
        ..AiSettings::default()
    };
    ok(&s, "save_ai_settings", json!({"settings": settings})).await;
    ok(&s, "set_api_key", json!({"provider": "gemini", "key": "g-key"})).await;
    (s, d)
}

fn gemini_parts(parts: Value) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(json!({
        "candidates": [{"content": {"role": "model", "parts": parts}, "finishReason": "STOP"}],
        "usageMetadata": {"promptTokenCount": 10, "candidatesTokenCount": 5}
    }))
}

fn function_call(args: Value, sig: &str) -> ResponseTemplate {
    gemini_parts(json!([{"functionCall": {"name": "search_bank", "args": args}, "thoughtSignature": sig}]))
}

fn final_answer(v: Value) -> ResponseTemplate {
    gemini_parts(json!([{"text": v.to_string()}]))
}

/// All `functionResponse` payloads in the request, in order.
fn function_responses(r: &Request) -> Vec<Value> {
    let body: Value = serde_json::from_slice(&r.body).unwrap();
    let mut out = Vec::new();
    for c in body["contents"].as_array().unwrap() {
        for p in c["parts"].as_array().unwrap() {
            if let Some(fr) = p.get("functionResponse") {
                out.push(fr["response"].clone());
            }
        }
    }
    out
}

fn ids(resp: &Value) -> Vec<i64> {
    resp["problems"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["id"].as_i64().unwrap())
        .collect()
}

/// Model script: the n-th request gets `step(n, request)`.
async fn scripted<F>(step: F) -> MockServer
where
    F: Fn(usize, &Request) -> ResponseTemplate + Send + Sync + 'static,
{
    let g = MockServer::start().await;
    let n = AtomicUsize::new(0);
    Mock::given(method("POST"))
        .respond_with(move |r: &Request| step(n.fetch_add(1, Ordering::SeqCst), r))
        .mount(&g)
        .await;
    g
}

#[tokio::test]
async fn grade_9_geometry_is_empty_so_the_model_relaxes_to_grade_10() {
    let g = scripted(|n, r| match n {
        0 => function_call(json!({"evfolyam": 9, "temakor_fo": "geometria", "limit": 35}), "S1"),
        1 => {
            assert_eq!(function_responses(r)[0]["count"], 0, "seed bank has no grade 9 geometry");
            function_call(json!({"evfolyam": 10, "temakor_fo": "geometria", "limit": 35}), "S2")
        }
        _ => {
            let found = ids(&function_responses(r)[1]);
            assert!(!found.is_empty(), "grade 10 geometry exists in the seed bank");
            let (sel, backup) = found.split_at(found.len().min(2));
            final_answer(json!({
                "suggested_title": "Geometria – bevezető gyakorló",
                "document_type": "gyakorlo",
                "selected_ids": sel, "backup_pool_ids": backup,
                "note_hu": "9. évfolyamos geometria nincs a bankban, ezért 10. évfolyamos feladatokból válogattam."
            }))
        }
    })
    .await;
    let (s, _d) = ai_service(&g).await;
    let r = ok(
        &s,
        "compose_worksheet",
        json!({"request": {"request_hu": "Feladatsor 9-eseknek geometriából", "preset": "orai_gyakorlo"}}),
    )
    .await;
    assert_eq!(r["document_type"], "gyakorlo");
    assert!(r["note_hu"].as_str().unwrap().contains("10. évfolyamos"));
    let items = r["items"].as_array().unwrap();
    assert!(!items.is_empty());
    assert_eq!(items.len(), r["selected_ids"].as_array().unwrap().len());
    let mut last = 0;
    for (it, id) in items.iter().zip(r["selected_ids"].as_array().unwrap()) {
        assert_eq!(&it["origin_problem_id"], id, "bank → sheet snapshot");
        assert_eq!(it["meta"]["evfolyam"], 10);
        assert_eq!(it["meta"]["temakor_fo"], "geometria");
        assert!(it["verification"].is_null() && it["pair_id"].is_null());
        let p = ok(&s, "get_problem", json!({"id": id})).await;
        assert_eq!(
            it["content_doc"], p["content_doc"],
            "statement copied from the bank, never from the model"
        );
        let n = it["meta"]["nehezseg"].as_i64().unwrap();
        assert!(n >= last, "easiest → hardest");
        last = n;
    }
    let body: Value = serde_json::from_slice(&g.received_requests().await.unwrap()[2].body).unwrap();
    assert_eq!(
        body["generationConfig"]["thinkingConfig"]["thinkingLevel"],
        "MEDIUM"
    );
}

#[tokio::test]
async fn erettsegi_source_kind_returns_only_past_exam_problems() {
    let g = scripted(|n, r| match n {
        0 => function_call(json!({"source_kind": "erettsegi", "limit": 35}), "S1"),
        1 => function_call(json!({"source_kind": "erettsegi", "exam_part": "I.", "exam_year_min": 2020,
            "exam_year_max": 2030, "limit": 35}), "S2"),
        _ => {
            let all = ids(&function_responses(r)[0]);
            final_answer(json!({"suggested_title": "Érettségi gyakorló", "document_type": "gyakorlo",
                "selected_ids": all, "backup_pool_ids": [], "note_hu": "Korábbi érettségi feladatokból válogattam."}))
        }
    })
    .await;
    let (s, _d) = ai_service(&g).await;
    let r = ok(
        &s,
        "compose_worksheet",
        json!({"request": {"request_hu": "Érettségi gyakorló", "preset": "erettsegi_gyakorlo"}}),
    )
    .await;
    let requests = g.received_requests().await.unwrap();
    let responses = function_responses(&requests[2]);
    let all = &responses[0];
    // The seed bank has two Érettségi papers with 4 problems each, plus textbook/own problems.
    assert_eq!(all["count"], 8);
    for p in all["problems"].as_array().unwrap() {
        assert_eq!(p["source_kind"], "erettsegi", "{p}");
        assert!(p["source"].as_str().unwrap().contains("rettségi"));
        assert!(p["statement"].as_str().unwrap().chars().count() <= 200);
    }
    // exam_part + exam_year range filter strictly — and actually exclude something.
    let filtered = responses[1]["problems"].as_array().unwrap();
    assert!(
        !filtered.is_empty(),
        "the filter must still find the 2024 part I problems"
    );
    assert!(
        filtered.len() < all["problems"].as_array().unwrap().len(),
        "part + year filter must exclude other papers/parts"
    );
    assert_eq!(
        filtered.len(),
        2,
        "only part I of the 2024 paper matches: {filtered:?}"
    );
    for p in filtered {
        assert_eq!(p["exam_part"], "I.");
        assert!(p["exam_year"].as_u64().unwrap() >= 2020);
    }
    assert!(
        !filtered.iter().any(|p| p["exam_year"] == 2011),
        "the 2011 paper is filtered out"
    );
    for it in r["items"].as_array().unwrap() {
        assert!(it["meta"]["source_label"].as_str().unwrap().contains("rettségi"));
    }
    assert_eq!(r["items"].as_array().unwrap().len(), 8);
    // The preset reached the model.
    assert!(String::from_utf8_lossy(&requests[0].body).contains("exam_part"));
}

#[tokio::test]
async fn fabricated_ids_are_rejected_and_never_reach_the_sheet() {
    let g = scripted(|n, r| match n {
        0 => function_call(json!({"evfolyam": 10, "limit": 5}), "S1"),
        _ => {
            let found = ids(&function_responses(r)[0]);
            final_answer(json!({"suggested_title": "Gyakorló", "document_type": "temazaro",
                "selected_ids": [found[0], 987_654], "backup_pool_ids": [123_456], "note_hu": "Válogatás."}))
        }
    })
    .await;
    let (s, _d) = ai_service(&g).await;
    let r = ok(
        &s,
        "compose_worksheet",
        json!({"request": {"request_hu": "Témazáró 10.", "preset": null}}),
    )
    .await;
    assert_eq!(r["document_type"], "temazaro");
    assert_eq!(r["selected_ids"].as_array().unwrap().len(), 1);
    assert_eq!(r["items"].as_array().unwrap().len(), 1);
    assert_eq!(r["backup_pool_ids"], json!([]));
    let requests = g.received_requests().await.unwrap();
    assert_eq!(requests.len(), 3, "one corrective retry");
    assert!(String::from_utf8_lossy(&requests[2].body).contains("987654"));

    // Only invented ids → no match.
    let g = scripted(|n, _| match n {
        0 => function_call(json!({"evfolyam": 10, "limit": 5}), "S1"),
        _ => final_answer(json!({"suggested_title": "x", "document_type": "gyakorlo",
            "selected_ids": [987_654], "backup_pool_ids": [], "note_hu": "x"})),
    })
    .await;
    let (s, _d) = ai_service(&g).await;
    assert_eq!(
        call(
            &s,
            "compose_worksheet",
            json!({"request": {"request_hu": "x", "preset": null}})
        )
        .await,
        Err(CommandError::ComposerNoMatch)
    );
}

#[tokio::test]
async fn swap_is_local_and_issues_no_http_request() {
    let g = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(500))
        .expect(0)
        .mount(&g)
        .await;
    let (s, _d) = ai_service(&g).await;
    let page = ok(&s, "search_problems", json!({"query": {"limit": 4}})).await;
    let pool: Vec<i64> = page["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["id"].as_i64().unwrap())
        .collect();
    let started = std::time::Instant::now();
    let r = ok(
        &s,
        "composer_swap",
        json!({"used_ids": [pool[0]], "backup_pool_ids": [pool[0], 999_999, pool[1], pool[2]]}),
    )
    .await;
    assert!(started.elapsed().as_millis() < 500);
    assert_eq!(
        r["item"]["origin_problem_id"], pool[1],
        "used and deleted ids are skipped"
    );
    assert_eq!(r["backup_pool_ids"], json!([pool[2]]));
    let empty = ok(
        &s,
        "composer_swap",
        json!({"used_ids": [], "backup_pool_ids": []}),
    )
    .await;
    assert!(empty["item"].is_null());
    assert_eq!(g.received_requests().await.unwrap().len(), 0);
    g.verify().await;
}

#[tokio::test]
async fn composer_needs_a_request_and_maps_ai_errors() {
    let (s, _d) = svc();
    assert_eq!(
        call(
            &s,
            "compose_worksheet",
            json!({"request": {"request_hu": "  ", "preset": null}})
        )
        .await,
        Err(CommandError::InvalidInput {
            field: "request_hu".into()
        })
    );
    assert_eq!(
        call(
            &s,
            "compose_worksheet",
            json!({"request": {"request_hu": "Beugró", "preset": "beugro"}})
        )
        .await,
        Err(CommandError::AiKeyMissing)
    );
}
