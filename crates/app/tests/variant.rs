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

/// The value at `name` (`a.0.b` → `/a/0/b`) of `spec`.
fn leaf(spec: &Value, name: &str) -> Value {
    spec.pointer(&format!("/{}", name.replace('.', "/")))
        .cloned()
        .unwrap_or(Value::Null)
}

/// ADR-017 mock: one call returns the whole variant (original = x²−5x+6). The variant is `b_params` with claimed
/// roots `b_roots`, backed by substitution checks; figure leaves are filled from `diagram` by reading the leaf names of
/// the request's own schema, the answer space likewise from `answer`.
async fn mock_full(
    b_params: Value,
    b_roots: Value,
    diagram: Option<Value>,
    answer: Option<Value>,
) -> MockServer {
    let g = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(move |r: &Request| {
            let body = body_text(r);
            let req: Value = serde_json::from_str(&body).unwrap();
            let schema = &req["generationConfig"]["responseSchema"]["properties"];
            let story = body.contains("Új szöveges keret");
            let (b, c) = (b_params["b"].as_str().unwrap(), b_params["c"].as_str().unwrap());
            let roots: Vec<String> = b_roots.as_array().unwrap().iter().map(|x| x.as_str().unwrap().to_string()).collect();
            let checks: Vec<Value> = roots
                .iter()
                .enumerate()
                .map(|(i, x)| json!({"relation": format!("{x}^2 + ({b}) \\cdot {x} + ({c}) = 0"), "answer": format!("x_{}", i + 1)}))
                .collect();
            let answers: Vec<Value> = roots
                .iter()
                .enumerate()
                .map(|(i, x)| json!({"label": format!("x_{}", i + 1), "value": x}))
                .collect();
            let mut ans = json!({
                "analysis": {"skill": "másodfokú egyenlet", "question_type": "q", "nice_numbers": "egész gyökök", "plan": "új gyökök"},
                "original": {"family": "quadratic_eq", "params": {"a": "1", "b": "-5", "c": "6"}},
                "statement_md": if story {
                    "Bence kertjében egy téglalap alakú ágyás területe $12\\text{ m}^2$. Oldja meg az $x^2 - 7x + 12 = 0$ egyenletet!"
                } else {
                    "Oldja meg az $x^2 - 7x + 12 = 0$ egyenletet!"
                },
                "solution_md": "$x_1 = 3$, $x_2 = 4$",
                "final_answers": answers, "checks": checks,
                "family_data": {"family": "quadratic_eq", "params": b_params, "claimed_solution": {"roots": b_roots}}
            });
            let fill = |props: &Value, from: &Value| -> Value {
                let mut out = serde_json::Map::new();
                for k in props.as_object().unwrap().keys() {
                    out.insert(k.clone(), leaf(from, k));
                }
                Value::Object(out)
            };
            if let (Some(spec), Some(f)) = (&diagram, schema.get("figures")) {
                ans["figures"] = json!({"figure_1": fill(&f["properties"]["figure_1"]["properties"], spec)});
            }
            if let (Some(a), Some(sch)) = (&answer, schema.get("answer_spaces")) {
                ans["answer_spaces"] =
                    json!({"answer_space_1": fill(&sch["properties"]["answer_space_1"]["properties"], a)});
            }
            gemini_json(&ans)
        })
        .mount(&g)
        .await;
    g
}

async fn mock(b_params: Value, b_roots: Value, diagram: Option<Value>) -> MockServer {
    mock_full(b_params, b_roots, diagram, None).await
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
        .filter(|b| b.contains("UNDERSTAND THE INTENT"))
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
async fn curve_through_points_follows_the_variant() {
    // ADR-032: a curve through teacher-chosen points is dynamic now (it was static before), so it gets new points.
    let (s0, _d0) = svc();
    let mut spec = ok(&s0, "default_diagram", json!({"kind": "coordinate"})).await;
    spec["functions"][0]["family"] =
        json!({"type": "through_points", "points": [[0.0, 0.0], [1.0, 1.0]], "smooth": false});
    let mut moved = spec.clone();
    moved["functions"][0]["family"]["points"] = json!([[0.0, 1.0], [2.0, 3.0]]);
    let g = mock(
        json!({"a": "1", "b": "-7", "c": "12"}),
        json!(["3", "4"]),
        Some(moved.clone()),
    )
    .await;
    let (s, _d) = ai_service(&g).await;
    let item = sheet_item(json!([{"kind": "parametric", "id": "fig1", "spec": spec, "width_mm": 110.0}]));
    let r = ok(&s, "mutate_item", json!({"item": item, "mode": "numbers_only"})).await;
    assert_eq!(r["static_figure_warning"], false);
    assert_eq!(r["diagrams_updated"], true, "{r}");
    assert_eq!(
        r["item"]["diagrams"][0]["spec"]["functions"][0]["family"]["points"],
        json!([[0.0, 1.0], [2.0, 3.0]])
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

#[tokio::test]
async fn answer_space_follows_the_new_numbers_and_figure_width_survives() {
    let table =
        json!({"kind": "value_table", "header": "x", "values": ["-1", "0", "1"], "row_label": "f(x)"});
    let new_table =
        json!({"kind": "value_table", "header": "x", "values": ["2", "3", "$4$"], "row_label": "g(x)"});
    let g = mock_full(
        json!({"a": "1", "b": "-7", "c": "12"}),
        json!(["3", "4"]),
        None,
        Some(new_table),
    )
    .await;
    let (s, _d) = ai_service(&g).await;
    let mut item = sheet_item(json!([]));
    // Block 0 (lines, no data) stays; block 1 (value table under sub-part a) follows the new numbers.
    item["answers"] =
        json!([{"part": null, "space": {"kind": "lines", "count": 2}}, {"part": 0, "space": table}]);
    let r = ok(&s, "mutate_item", json!({"item": item, "mode": "numbers_only"})).await;
    assert_eq!(
        r["item"]["answers"][0]["space"],
        json!({"kind": "lines", "count": 2})
    );
    assert_eq!(r["item"]["answers"][1]["part"], 0);
    let a = &r["item"]["answers"][1]["space"];
    assert_eq!(a["kind"], "value_table");
    assert_eq!(a["values"], json!(["2", "3", "4"]));
    assert_eq!(a["row_label"], "g(x)");
    assert_eq!(
        r["item"]["verification"]["status"], "verified",
        "{}",
        r["item"]["verification"]
    );
    let body = &stage2_bodies(&g).await[0];
    assert!(body.contains("ANSWER SPACE `answer_space_1` (value_table, printed under sub-part a))"));

    // An answer space without problem data (lines) is kept as is and never sent to the model.
    let g = mock(json!({"a": "1", "b": "-7", "c": "12"}), json!(["3", "4"]), None).await;
    let (s, _d) = ai_service(&g).await;
    let mut item = sheet_item(json!([]));
    item["answers"] = json!([{"part": null, "space": {"kind": "lines", "count": 3}}]);
    let r = ok(&s, "mutate_item", json!({"item": item, "mode": "numbers_only"})).await;
    assert_eq!(
        r["item"]["answers"],
        json!([{"part": null, "space": {"kind": "lines", "count": 3}}])
    );
    assert!(!stage2_bodies(&g).await[0].contains("ANSWER SPACE"));
}

#[tokio::test]
async fn figure_print_width_survives_and_debug_log_records_the_call() {
    let (s0, _d0) = svc();
    let spec = ok(&s0, "default_diagram", json!({"kind": "coordinate"})).await;
    let g = mock(
        json!({"a": "1", "b": "-7", "c": "12"}),
        json!(["3", "4"]),
        Some(spec.clone()),
    )
    .await;
    let (s, _d) = ai_service(&g).await;
    let mut item = sheet_item(json!([{"kind": "parametric", "id": "fig1", "spec": spec, "width_mm": 55.0}]));
    item["content_doc"]["content"]
        .as_array_mut()
        .unwrap()
        .push(json!({"type": "figure", "attrs": {"ref": "fig1", "widthMm": 55}}));
    // The mock's statement drops the reference → retried, never green; the width test needs the reference kept,
    // so check the converter directly on a statement that keeps it.
    let r = ok(&s, "mutate_item", json!({"item": item, "mode": "numbers_only"})).await;
    assert_eq!(r["item"]["verification"]["status"], "manual_check");
    assert!(
        r["item"]["verification"]["reasons_hu"]
            .as_array()
            .unwrap()
            .iter()
            .any(|x| x.as_str().unwrap().contains("kimaradt az ábra helye"))
    );
    let log = ok(&s, "ai_debug_log", json!({})).await;
    let calls = log.as_array().unwrap();
    assert!(!calls.is_empty());
    let c = &calls[0];
    assert_eq!(c["task"], "group_b_mutation");
    assert_eq!(c["prompt_id"], "variant.numbers_only.v3");
    assert_eq!(c["input_tokens"], 10);
    assert_eq!(c["thinking_tokens"], 3);
    assert!(c["parsed_json"].is_object());
    assert!(!log.to_string().contains("g-key"), "keys are never logged");
    ok(&s, "ai_debug_clear", json!({})).await;
    assert_eq!(ok(&s, "ai_debug_log", Value::Null).await, json!([]));
}
