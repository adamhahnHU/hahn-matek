#![allow(clippy::unwrap_used)]
//! Per-problem variants (Addendum B): `mutate_item` with the real deterministic verifier against a mocked model, and
//! the non-destructive `save_item_to_bank`.

use hm_ai::ProviderKind;
use hm_ai::settings::{AiSettings, TierConfig};
use hm_app::{AppService, CommandError, NoEvents};
use serde_json::{Value, json};
use wiremock::matchers::method;
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

const STATIC_COPY: &str = "Az ábra nem frissült automatikusan — ellenőrizze a számokat!";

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

fn gemini_json(v: &Value) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(json!({
        "candidates": [{"content": {"role": "model", "parts": [{"text": v.to_string()}]}, "finishReason": "STOP"}],
        "usageMetadata": {"promptTokenCount": 10, "candidatesTokenCount": 5, "thoughtsTokenCount": 3}
    }))
}

fn body_text(r: &Request) -> String {
    String::from_utf8_lossy(&r.body).into_owned()
}

/// Stage 1 → quadratic x²−5x+6; stage 2 → `b_params` / `b_roots`, echoing `diagram` for figure `fig1` when asked.
async fn mock(b_params: Value, b_roots: Value, diagram: Option<Value>) -> MockServer {
    let g = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(move |r: &Request| {
            let body = body_text(r);
            if body.contains("STRUCTURAL DIDACTIC") {
                return gemini_json(&json!({
                    "family": "quadratic_eq", "params": {"a": "1", "b": "-5", "c": "6"},
                    "skill": "másodfokú egyenlet", "solution_type": "two distinct integer roots",
                    "geometric_constraints": [],
                    "claimed_invariants": {"integer_roots": true, "rational_roots": true, "real_solution_count": 2,
                        "positive_integer_quantities": false, "special_angles": false}
                }));
            }
            let story = body.contains("Új szöveges keret");
            let diagrams = match (&diagram, body.contains("Parametric diagram id `fig1`")) {
                (Some(spec), true) => json!([{"id": "fig1", "spec": spec}]),
                _ => json!([]),
            };
            gemini_json(&json!({
                "statement_md": if story {
                    "Bence kertjében egy téglalap alakú ágyás területe $12\\text{ m}^2$. Oldja meg az $x^2 - 7x + 12 = 0$ egyenletet!"
                } else {
                    "Oldja meg az $x^2 - 7x + 12 = 0$ egyenletet!"
                },
                "solution_md": "$x_1 = 3$, $x_2 = 4$",
                "family": "quadratic_eq", "params": b_params, "claimed_solution": {"roots": b_roots},
                "diagram_params": diagrams
            }))
        })
        .mount(&g)
        .await;
    g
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

fn sheet_item(diagrams: Value) -> Value {
    json!({
        "id": "item-1", "origin_problem_id": 3, "points": 4,
        "content_doc": {"type": "doc", "content": [{"type": "paragraph", "content": [
            {"type": "text", "text": "Oldja meg az "},
            {"type": "mathInline", "attrs": {"latex": "x^2-5x+6=0"}},
            {"type": "text", "text": " egyenletet!"}]}]},
        "solution_doc": null, "diagrams": diagrams,
        "meta": {"evfolyam": 10, "szint": "kozepszint", "temakor_fo": "szamelmelet_algebra",
                 "temakor_al": "Másodfokú egyenletek és egyenlőtlenségek", "nehezseg": 2,
                 "source_label": "Példa tankönyv • 12/3"},
        "pair_id": null, "verification": null
    })
}

async fn stage2_bodies(g: &MockServer) -> Vec<String> {
    g.received_requests()
        .await
        .unwrap()
        .iter()
        .map(body_text)
        .filter(|b| b.contains("PARAMETER MUTATION"))
        .collect()
}

#[tokio::test]
async fn numbers_only_variant_keeps_identity_and_is_verified() {
    let g = mock(json!({"a": "1", "b": "-7", "c": "12"}), json!(["3", "4"]), None).await;
    let (s, _d) = ai_service(&g).await;
    let item = sheet_item(json!([]));
    let r = ok(&s, "mutate_item", json!({"item": item, "mode": "numbers_only"})).await;
    let it = &r["item"];
    assert_eq!(it["id"], "item-1");
    assert_eq!(it["origin_problem_id"], 3);
    assert_eq!(it["meta"], item["meta"]);
    assert_eq!(it["points"], 4);
    assert_ne!(it["content_doc"], item["content_doc"]);
    assert!(it["content_doc"].to_string().contains("x^2 - 7x + 12 = 0"));
    assert_eq!(it["verification"]["status"], "verified", "{}", it["verification"]);
    assert_eq!(it["verification"]["attempts"], 1);
    assert_eq!(r["diagrams_updated"], false);
    assert_eq!(r["static_figure_warning"], false);
    let s2 = stage2_bodies(&g).await;
    assert!(s2[0].contains("Számok cseréje"));
}

#[tokio::test]
async fn story_variant_uses_the_story_prompt_and_the_same_gate() {
    let g = mock(json!({"a": "1", "b": "-7", "c": "12"}), json!(["3", "4"]), None).await;
    let (s, _d) = ai_service(&g).await;
    let r = ok(
        &s,
        "mutate_item",
        json!({"item": sheet_item(json!([])), "mode": "story_and_numbers"}),
    )
    .await;
    assert!(r["item"]["content_doc"].to_string().contains("Bence kertjében"));
    assert_eq!(r["item"]["verification"]["status"], "verified");
    assert_eq!(r["item"]["verification"]["family"], "quadratic_eq");
    assert!(stage2_bodies(&g).await[0].contains("Új szöveges keret"));
}

#[tokio::test]
async fn failing_variant_is_retried_then_amber_with_hungarian_reasons() {
    // x² − 5x + 5: irrational roots — the integer-root invariant of A fails every time.
    let g = mock(json!({"a": "1", "b": "-5", "c": "5"}), json!(["1", "4"]), None).await;
    let (s, _d) = ai_service(&g).await;
    let r = ok(
        &s,
        "mutate_item",
        json!({"item": sheet_item(json!([])), "mode": "numbers_only"}),
    )
    .await;
    let v = &r["item"]["verification"];
    assert_eq!(v["status"], "manual_check");
    assert_eq!(v["attempts"], 3);
    let reasons = v["reasons_hu"].as_array().unwrap();
    assert!(!reasons.is_empty());
    for reason in reasons {
        let t = reason.as_str().unwrap();
        for jargon in ["JSON", "LaTeX", "API", "verifier"] {
            assert!(!t.contains(jargon), "{t}");
        }
    }
    assert_eq!(stage2_bodies(&g).await.len(), 3);
}

#[tokio::test]
async fn parametric_diagram_is_synced_in_lockstep() {
    let (s0, _d0) = svc();
    let spec = ok(&s0, "default_diagram", json!({"kind": "coordinate"})).await;
    let mut b_spec = spec.clone();
    b_spec["x_max"] = json!(8.0);
    let g = mock(
        json!({"a": "1", "b": "-7", "c": "12"}),
        json!(["3", "4"]),
        Some(b_spec),
    )
    .await;
    let (s, _d) = ai_service(&g).await;
    let item = sheet_item(json!([{"kind": "parametric", "id": "fig1", "spec": spec, "width_mm": 70.0}]));
    let r = ok(&s, "mutate_item", json!({"item": item, "mode": "numbers_only"})).await;
    assert_eq!(r["diagrams_updated"], true);
    let fig = &r["item"]["diagrams"][0];
    assert_eq!(fig["id"], "fig1");
    assert_eq!(fig["spec"]["x_max"], 8.0);
    assert_eq!(fig["width_mm"], 70.0);
    assert_eq!(r["item"]["verification"]["status"], "verified");
}

#[tokio::test]
async fn static_figure_gets_the_warning_and_is_never_green() {
    let g = mock(json!({"a": "1", "b": "-7", "c": "12"}), json!(["3", "4"]), None).await;
    let (s, _d) = ai_service(&g).await;
    let item = sheet_item(
        json!([{"kind": "asset", "id": "img1", "path": "seed/abra.png", "mime": "image/png",
        "alt_hu": null, "width_mm": null}]),
    );
    let r = ok(&s, "mutate_item", json!({"item": item, "mode": "numbers_only"})).await;
    assert_eq!(r["static_figure_warning"], true);
    assert_eq!(r["diagrams_updated"], false);
    let v = &r["item"]["verification"];
    assert_eq!(v["status"], "manual_check");
    let reasons: Vec<&str> = v["reasons_hu"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_str().unwrap())
        .collect();
    assert_eq!(
        reasons.iter().filter(|r| **r == STATIC_COPY).count(),
        1,
        "{reasons:?}"
    );
    assert_eq!(
        r["item"]["diagrams"][0]["path"], "seed/abra.png",
        "raster figure kept"
    );
}

#[tokio::test]
async fn ai_errors_map_to_stable_codes() {
    let (s, _d) = svc();
    let err = call(
        &s,
        "mutate_item",
        json!({"item": sheet_item(json!([])), "mode": "numbers_only"}),
    )
    .await
    .unwrap_err();
    assert_eq!(err, CommandError::AiKeyMissing);
    assert_eq!(
        call(
            &s,
            "mutate_item",
            json!({"item": sheet_item(json!([])), "mode": "x"})
        )
        .await,
        Err(CommandError::InvalidArgs)
    );
}

#[tokio::test]
async fn save_item_to_bank_creates_a_separate_problem_and_leaves_the_origin_unchanged() {
    let (s, _d) = svc();
    let page = ok(
        &s,
        "search_problems",
        json!({"query": {"scope": "library", "limit": 1}}),
    )
    .await;
    let origin_id = page["items"][0]["id"].as_i64().unwrap();
    let before = ok(&s, "get_problem", json!({"id": origin_id})).await;
    let count_before = ok(&s, "app_status", Value::Null).await["counts"]["problems"].clone();

    let mut item = sheet_item(json!([]));
    item["origin_problem_id"] = json!(origin_id);
    item["content_doc"] = json!({"type": "doc", "content": [{"type": "paragraph", "content": [
        {"type": "text", "text": "Új változat: oldja meg az "},
        {"type": "mathInline", "attrs": {"latex": "x^2-7x+12=0"}},
        {"type": "text", "text": " egyenletet!"}]}]});
    let saved = ok(&s, "save_item_to_bank", json!({"item": item})).await;
    let p = &saved["problem"];
    assert_ne!(p["id"].as_i64().unwrap(), origin_id);
    assert_eq!(p["tipus"], before["tipus"], "tipus taken from the origin problem");
    assert!(p["source_id"].is_null());
    assert_eq!(p["ajanlott_pontszam"], 4);
    assert_eq!(p["evfolyam"], 10);
    assert!(p["plain_text"].as_str().unwrap().contains("Új változat"));

    let after = ok(&s, "get_problem", json!({"id": origin_id})).await;
    assert_eq!(after, before, "origin record untouched");
    let count_after = ok(&s, "app_status", Value::Null).await["counts"]["problems"]
        .as_i64()
        .unwrap();
    assert_eq!(count_after, count_before.as_i64().unwrap() + 1);

    // Without an origin the variant is practice material; a non-own source is rejected.
    let mut orphan = sheet_item(json!([]));
    orphan["origin_problem_id"] = Value::Null;
    let saved = ok(
        &s,
        "save_item_to_bank",
        json!({"item": orphan.clone(), "source_id": null}),
    )
    .await;
    assert_eq!(saved["problem"]["tipus"], "gyakorlo");
    let sources = ok(&s, "list_sources", Value::Null).await;
    let erettsegi = sources
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["kind"] == "erettsegi")
        .unwrap()["id"]
        .clone();
    assert_eq!(
        call(
            &s,
            "save_item_to_bank",
            json!({"item": orphan.clone(), "source_id": erettsegi})
        )
        .await,
        Err(CommandError::InvalidInput {
            field: "source_id".into()
        })
    );
    let own = sources
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["kind"] == "own")
        .unwrap()["id"]
        .clone();
    let saved = ok(&s, "save_item_to_bank", json!({"item": orphan, "source_id": own})).await;
    assert_eq!(saved["problem"]["source"]["kind"], "own");
}
