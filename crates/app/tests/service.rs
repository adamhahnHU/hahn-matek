#![allow(clippy::unwrap_used)]
//! `AppService` command dispatcher tests (no webview, no real network).

use std::sync::Mutex;

use base64::Engine as _;
use hm_ai::ProviderKind;
use hm_ai::settings::{AiSettings, TierConfig};
use hm_app::{AppService, CommandError, EventSink, NoEvents};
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

#[derive(Default)]
struct Rec(Mutex<Vec<(String, Value)>>);
impl EventSink for Rec {
    fn emit(&self, name: &str, payload: Value) {
        self.0.lock().unwrap().push((name.to_string(), payload));
    }
}

fn item(id: &str, text: &str) -> Value {
    json!({
        "id": id, "origin_problem_id": null, "points": 4,
        "content_doc": {"type": "doc", "content": [{"type": "paragraph", "content": [{"type": "text", "text": text}]}]},
        "solution_doc": null, "diagrams": [],
        "meta": {"evfolyam": 10, "szint": "kozepszint", "temakor_fo": "szamelmelet_algebra",
                 "temakor_al": null, "nehezseg": 2, "source_label": null},
        "pair_id": null, "verification": null
    })
}

/// A worksheet with two versions (A, B) in the current shape.
fn worksheet(title: &str, a: Vec<Value>, b: Vec<Value>) -> Value {
    json!({
        "id": null, "uuid": "", "title": title, "doc_type": "temazaro",
        "doc": {"subtitle": "", "date": "", "groups": [
            {"id": "ga", "items": a, "generated_from": null},
            {"id": "gb", "items": b, "generated_from": "ga"}
        ]},
        "is_draft": true, "updated_at": null
    })
}

/// A worksheet as stored before 2026-11-30 (`group_a` / `group_b`).
fn legacy_worksheet(title: &str, a: Vec<Value>, b: Vec<Value>) -> Value {
    json!({
        "id": null, "uuid": "", "title": title, "doc_type": "temazaro",
        "doc": {"subtitle": "", "date": "", "group_a": a, "group_b": b,
                "layout": {"answer_lines": true, "two_columns": false}},
        "is_draft": true, "updated_at": null
    })
}

fn variant(group: u32, solutions: bool) -> Value {
    json!({"group": group, "solutions": solutions})
}

#[tokio::test]
async fn open_installs_seed_once() {
    let dir = tempfile::tempdir().unwrap();
    let s = AppService::open(dir.path()).unwrap();
    assert!(s.seeded_now());
    let st = ok(&s, "app_status", Value::Null).await;
    assert_eq!(st["counts"]["problems"], 30);
    assert_eq!(st["seeded_now"], true);
    assert_eq!(st["ai_configured"], false);
    drop(s);
    let s2 = AppService::open(dir.path()).unwrap();
    assert!(!s2.seeded_now());
    let st = ok(&s2, "app_status", json!({})).await;
    assert_eq!(st["counts"]["problems"], 30);
}

#[tokio::test]
async fn erettsegi_single_paper_is_ordered_by_exam_number() {
    let (s, _d) = svc();
    let sources = ok(&s, "list_sources", json!({})).await;
    let src = sources
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["kind"] == "erettsegi" && x["problem_count"].as_u64().unwrap_or(0) > 1)
        .unwrap()
        .clone();
    let page = ok(
        &s,
        "search_problems",
        json!({"query": {"scope": "erettsegi", "exam_year": src["exam_year"],
            "exam_session": src["exam_session"], "exam_level": src["exam_level"], "limit": 50}}),
    )
    .await;
    assert_eq!(page["ordering"], "exam_paper");
    let nums: Vec<u64> = page["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["exam_number"].as_u64().unwrap())
        .collect();
    assert!(nums.len() > 1);
    let mut sorted = nums.clone();
    sorted.sort_unstable();
    assert_eq!(nums, sorted);
}

#[tokio::test]
async fn problem_get_save_and_dedup() {
    let (s, _d) = svc();
    let page = ok(&s, "search_problems", json!({"query": {"limit": 1}})).await;
    let id = page["items"][0]["id"].clone();
    let p = ok(&s, "get_problem", json!({"id": id})).await;
    assert_eq!(p["id"], id);
    let mut input = json!({
        "id": null, "evfolyam": 10, "szint": "kozepszint", "temakor_fo": "szamelmelet_algebra",
        "temakor_al": null, "nehezseg": 2, "tipus": "gyakorlo", "source_id": null, "source_ref": null,
        "chapter_hint": null, "ajanlott_pontszam": 3, "exam_part": null, "exam_number": null,
        "official_points": null, "cimkek": [], "diagrams": [], "solution_doc": null,
        "content_doc": p["content_doc"].clone()
    });
    let saved = ok(&s, "save_problem", json!({"input": input.clone()})).await;
    assert!(saved["problem"]["id"].is_number());
    assert_eq!(saved["similar_to"], id);
    input["id"] = saved["problem"]["id"].clone();
    ok(&s, "delete_problem", json!({"id": saved["problem"]["id"]})).await;
    let err = call(&s, "get_problem", json!({"id": saved["problem"]["id"]})).await;
    assert_eq!(err, Err(CommandError::NotFound));
    ok(&s, "facets", json!({})).await;
}

#[tokio::test]
async fn duplicates_merge_split_and_dismiss() {
    let (s, _d) = svc();
    let input = |solution: bool| {
        json!({
            "id": null, "evfolyam": 10, "szint": "kozepszint", "temakor_fo": "szamelmelet_algebra",
            "temakor_al": null, "nehezseg": 2, "tipus": "gyakorlo", "source_id": null, "source_ref": null,
            "chapter_hint": null, "ajanlott_pontszam": 3, "exam_part": null, "exam_number": null,
            "official_points": null, "cimkek": ["ismétlés"], "diagrams": [],
            "solution_doc": if solution { json!({"type": "doc", "content": [{"type": "paragraph", "content": [{"type": "text", "text": "x = 7"}]}]}) } else { json!(null) },
            "content_doc": {"type": "doc", "content": [{"type": "paragraph", "content": [
                {"type": "text", "text": "Egy szám háromszorosánál 4-gyel nagyobb szám 25. Melyik ez a szám?"}]}]}
        })
    };
    let a = ok(&s, "save_problem", json!({"input": input(false)})).await["problem"]["id"].clone();
    let b = ok(&s, "save_problem", json!({"input": input(true)})).await["problem"]["id"].clone();
    let found = ok(&s, "problem_duplicates", json!({"id": a})).await;
    assert_eq!(found[0]["problem_id"], b);
    assert_eq!(found[0]["signals"], json!(["content_hash"]));
    assert_eq!(found[0]["reason"], "has_solution");
    let staged = ok(&s, "find_duplicates", json!({"input": input(false)})).await;
    assert_eq!(staged.as_array().unwrap().len(), 2);
    let pairs = ok(&s, "find_all_duplicates", json!({})).await;
    assert_eq!(pairs[0]["keep_id"], b);
    let preview = ok(&s, "merge_preview", json!({"a": a, "b": b})).await;
    assert_eq!(preview["keep_id"], b);
    let canonical = ok(
        &s,
        "merge_problems",
        json!({"request": {"canonical_id": b, "merged_id": a, "absorb_tags": true,
                           "absorb_chapter_hint": true, "absorb_figures": true}}),
    )
    .await;
    assert_eq!(canonical["id"], b);
    assert_eq!(ok(&s, "get_problem", json!({"id": a})).await["merged_into"], b);
    let variants = ok(&s, "merged_variants", json!({"id": b})).await;
    assert_eq!(variants[0]["card"]["id"], a);
    ok(&s, "split_merge", json!({"id": a})).await;
    ok(&s, "dismiss_duplicate", json!({"a": a, "b": b})).await;
    assert_eq!(ok(&s, "problem_duplicates", json!({"id": a})).await, json!([]));
}

#[tokio::test]
async fn sources_crud() {
    let (s, _d) = svc();
    let mut src = ok(&s, "list_sources", json!({})).await[0].clone();
    src["id"] = json!("");
    src["title"] = json!("Saját gyűjtemény");
    src["short_label"] = json!("Saját");
    src["category"] = json!("sajat");
    src["kind"] = json!("own");
    for k in ["exam_year", "exam_session", "exam_level"] {
        src[k] = Value::Null;
    }
    src["problem_count"] = json!(0);
    let saved = ok(&s, "save_source", json!({"source": src})).await;
    let id = saved["id"].as_str().unwrap().to_string();
    assert!(!id.is_empty());
    ok(&s, "delete_source", json!({"id": id})).await;
    assert_eq!(
        call(&s, "delete_source", json!({"id": "nincs-ilyen"})).await,
        Err(CommandError::NotFound)
    );
}

#[tokio::test]
async fn worksheets_crud_latest_draft_duplicate() {
    let (s, _d) = svc();
    assert_eq!(ok(&s, "latest_draft", json!({})).await, Value::Null);
    let ws = ok(
        &s,
        "save_worksheet",
        json!({"worksheet": worksheet("Dolgozat", vec![item("a1", "Oldja meg!")], vec![])}),
    )
    .await;
    let id = ws["id"].clone();
    assert!(id.is_number());
    assert_eq!(ok(&s, "latest_draft", json!({})).await["id"], id);
    assert_eq!(
        ok(&s, "list_worksheets", json!({}))
            .await
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let dup = ok(&s, "duplicate_worksheet", json!({"id": id})).await;
    assert_eq!(dup["title"], "Dolgozat (másolat)");
    assert_eq!(
        ok(&s, "get_worksheet", json!({"id": dup["id"]})).await["doc"]["groups"][0]["items"][0]["id"],
        "a1"
    );
    ok(&s, "delete_worksheet", json!({"id": id})).await;
    assert_eq!(
        call(&s, "get_worksheet", json!({"id": id})).await,
        Err(CommandError::NotFound)
    );
}

#[tokio::test]
async fn diagrams_and_normalizer() {
    let (s, _d) = svc();
    let kinds = [
        "function_graph",
        "triangle",
        "circle",
        "coordinate_system",
        "venn",
        "number_line",
        "bar_chart",
        "tree",
        "graph",
        "solid",
    ];
    let mut rendered = 0;
    for k in kinds {
        let Ok(spec) = call(&s, "default_diagram", json!({"kind": k})).await else {
            continue;
        };
        let r = ok(&s, "render_diagram", json!({"spec": spec})).await;
        assert!(r["svg"].as_str().unwrap().contains("<svg"), "{k}");
        rendered += 1;
    }
    assert!(rendered >= 3, "only {rendered} kinds rendered");
    let venn = ok(&s, "default_diagram", json!({"kind": "venn"})).await;
    let hits = ok(&s, "diagram_hit_regions", json!({"spec": venn})).await;
    let old = ok(&s, "venn_regions", json!({"spec": venn})).await;
    assert_eq!(hits.as_array().unwrap().len(), old.as_array().unwrap().len());
    assert_eq!(hits[0]["kind"], json!("region"));
    assert_eq!(hits[0]["id"], old[0]["id"]);
    // Geometry (ADR-023): the frame for dragging, and triangles converted to editable scenes.
    let geo = ok(&s, "default_diagram", json!({"kind": "geometry"})).await;
    let frame = ok(&s, "geometry_frame", json!({"spec": geo})).await;
    assert!(frame["scale"].as_f64().unwrap() > 0.0, "{frame}");
    assert_eq!(ok(&s, "geometry_frame", json!({"spec": venn})).await, json!(null));
    let tri = ok(&s, "default_diagram", json!({"kind": "triangle"})).await;
    let scene = ok(&s, "diagram_to_geometry", json!({"spec": tri})).await;
    let wrapped = json!({"kind": "geometry", "points": scene["points"], "objects": scene["objects"], "schematic": false});
    let r = ok(&s, "render_diagram", json!({"spec": wrapped})).await;
    assert!(r["svg"].as_str().unwrap().contains("<svg"));
    assert!(matches!(
        call(&s, "diagram_to_geometry", json!({"spec": venn})).await,
        Err(CommandError::Diagram { .. })
    ));
    assert_eq!(
        call(&s, "default_diagram", json!({"kind": "nincs"})).await,
        Err(CommandError::InvalidInput { field: "kind".into() })
    );
    let n = ok(&s, "normalize_math", json!({"latex": "tan x = 3.5"})).await;
    let out = n.to_string();
    assert!(out.contains("operatorname{tg}") && out.contains("3{,}5"), "{out}");
    let p = ok(&s, "math_plain_text", json!({"latex": "-\\frac{1}{2}"})).await;
    assert_eq!(p, json!("−1/2"));
    let f = ok(&s, "math_from_plain", json!({"text": "−1/2"})).await;
    assert_eq!(f, json!("-\\frac{1}{2}"));
    let d = ok(
        &s,
        "normalize_doc",
        json!({"doc": {"type": "doc", "content": []}}),
    )
    .await;
    assert!(d.is_object());
}

#[tokio::test]
async fn asset_data_url_is_confined() {
    let (s, d) = svc();
    for bad in ["../matek.db", "/etc/passwd", "a/../../x.png", "C:\\x.png", ""] {
        assert!(
            matches!(
                call(&s, "asset_data_url", json!({"path": bad})).await,
                Err(CommandError::InvalidInput { .. })
            ),
            "{bad}"
        );
    }
    std::fs::write(d.path().join("assets").join("t.png"), [1u8, 2, 3]).unwrap();
    let url = ok(&s, "asset_data_url", json!({"path": "t.png"})).await;
    assert!(url.as_str().unwrap().starts_with("data:image/png;base64,"));
    assert_eq!(
        call(&s, "asset_data_url", json!({"path": "missing.png"})).await,
        Err(CommandError::NotFound)
    );
    // A metafile from an older Word import is never served as is (the WebView cannot draw it, ADR-030 §1).
    let mut emf = vec![0u8; 88];
    emf[0] = 1;
    emf[4] = 88;
    emf[40..44].copy_from_slice(b" EMF");
    std::fs::write(d.path().join("assets").join("old.emf"), &emf).unwrap();
    let url = ok(&s, "asset_data_url", json!({"path": "old.emf"})).await;
    assert!(
        url.as_str().unwrap().starts_with("data:image/svg+xml;base64,"),
        "{url}"
    );
}

#[tokio::test]
async fn error_codes() {
    let (s, _d) = svc();
    assert_eq!(
        call(&s, "nincs_ilyen", json!({})).await,
        Err(CommandError::UnknownCommand)
    );
    assert_eq!(
        call(&s, "get_problem", json!({})).await,
        Err(CommandError::InvalidArgs)
    );
    assert_eq!(
        call(&s, "get_problem", json!({"id": 1, "x": 2})).await,
        Err(CommandError::InvalidArgs)
    );
    assert_eq!(
        call(&s, "app_status", json!({"x": 1})).await,
        Err(CommandError::InvalidArgs)
    );
    let ai = call(
        &s,
        "generate_model_solution",
        json!({"item": item("a1", "Oldja meg: $x^2=4$")}),
    )
    .await;
    assert_eq!(ai, Err(CommandError::AiKeyMissing));
    let ai = call(&s, "generate_group_b", json!({"items": [item("a1", "x")]})).await;
    assert_eq!(ai, Err(CommandError::AiKeyMissing));
}

#[tokio::test]
async fn ai_settings_and_keys() {
    let (s, _d) = svc();
    let v = ok(&s, "get_ai_settings", json!({})).await;
    assert!(
        v["keys"]
            .as_array()
            .unwrap()
            .iter()
            .all(|k| k["configured"] == false)
    );
    let v = ok(&s, "set_api_key", json!({"provider": "gemini", "key": "k"})).await;
    assert!(
        v["keys"]
            .as_array()
            .unwrap()
            .iter()
            .any(|k| k["configured"] == true)
    );
    assert_eq!(ok(&s, "app_status", json!({})).await["ai_configured"], true);
    let v = ok(&s, "save_ai_settings", json!({"settings": v["settings"].clone()})).await;
    assert!(v["settings"].is_object());
    ok(&s, "set_api_key", json!({"provider": "gemini", "key": null})).await;
    assert_eq!(ok(&s, "app_status", json!({})).await["ai_configured"], false);
}

fn gemini_json(v: &Value) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(json!({
        "candidates": [{"content": {"role": "model", "parts": [{"text": v.to_string()}]}, "finishReason": "STOP"}],
        "usageMetadata": {"promptTokenCount": 10, "candidatesTokenCount": 5, "thoughtsTokenCount": 3}
    }))
}

fn responder(r: &Request) -> ResponseTemplate {
    let body = String::from_utf8_lossy(&r.body).into_owned();
    if body.contains("javítási-értékelési útmutató") {
        return gemini_json(&json!({
            "figure_reading": "",
            "parts": [{"label": null, "total_points": 4, "solutions": [{"title": null, "rows": [
                {"content_md": "$D = 25 - 24 = 1$", "points": 1, "points_text": "1 pont", "note_md": null},
                {"content_md": "$x_1 = 2$, $x_2 = 3$", "points": 2, "points_text": "2 pont",
                 "note_md": "Ez a pont akkor is jár, ha a gyököket szorzattá alakítással kapja meg."},
                {"content_md": "Az egyenlet megoldásai: $2$ és $3$.", "points": 1, "points_text": "1 pont", "note_md": null}
            ], "remarks_md": []}]}],
            "notes_md": []
        }));
    }
    if body.contains("Modellmegoldás") {
        return gemini_json(&json!({
            "figure_reading": "",
            "domain_md": null,
            "theorems_md": "Megoldóképlet.",
            "steps_md": "1. $D = 25 - 24 = 1$",
            "answer_md": "Az egyenlet megoldásai: $x_1 = 2$ és $x_2 = 3$."
        }));
    }
    // ADR-017 variant answer (one call per attempt).
    gemini_json(&json!({
        "analysis": {"skill": "másodfokú egyenlet", "nice_numbers": "egész gyökök", "plan": "gyökök 3 és 4"},
        "original": {"family": "quadratic_eq", "params": {"a": "1", "b": "-5", "c": "6"}},
        "statement_md": "B változat: Oldja meg az $x^2 - 7x + 12 = 0$ egyenletet!",
        "solution_md": "$x_1 = 3$, $x_2 = 4$",
        "final_answers": [{"label": "x_1", "value": "3"}, {"label": "x_2", "value": "4"}],
        "checks": [{"relation": "3^2 - 7 \\cdot 3 + 12 = 0", "answer": "x_1"},
                   {"relation": "4^2 - 7 \\cdot 4 + 12 = 0", "answer": "x_2"}],
        "family_data": {"family": "quadratic_eq", "params": {"a": "1", "b": "-7", "c": "12"},
            "claimed_solution": {"roots": ["3", "4"]}}
    }))
}

async fn ai_service(g: &MockServer) -> (AppService, tempfile::TempDir) {
    let (s, d) = svc();
    let tier = |_: ()| TierConfig {
        provider: ProviderKind::Gemini,
        base_url: g.uri(),
        model: "gemini-4-hydrogen".into(),
        timeout_secs: 5,
    };
    let settings = AiSettings {
        fast: tier(()),
        reasoning: tier(()),
        fast_fallback: None,
        reasoning_fallback: None,
        allow_fallback: false,
        ..AiSettings::default()
    };
    ok(&s, "save_ai_settings", json!({"settings": settings})).await;
    ok(&s, "set_api_key", json!({"provider": "gemini", "key": "g-key"})).await;
    (s, d)
}

#[tokio::test]
async fn group_b_and_model_solution_against_mock() {
    let g = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(responder)
        .mount(&g)
        .await;
    let (s, _d) = ai_service(&g).await;
    let items = json!([
        item("a1", "Oldja meg: $x^2 - 5x + 6 = 0$"),
        item("a2", "Oldja meg: $x^2 - 5x + 6 = 0$")
    ]);
    let rec = Rec::default();
    let res = s
        .call("generate_group_b", json!({"items": items}), &rec)
        .await
        .unwrap();
    // The version-neutral alias runs the same pipeline.
    let alias = s
        .call("generate_group", json!({"items": items}), &NoEvents)
        .await
        .unwrap();
    assert_eq!(alias["items"].as_array().unwrap().len(), 2);
    assert_eq!(alias["items"][1]["pair_id"], "a2");
    let b = res["items"].as_array().unwrap();
    assert_eq!(b.len(), 2);
    assert_eq!(b[0]["pair_id"], "a1");
    assert_eq!(b[1]["pair_id"], "a2");
    assert_ne!(b[0]["id"], "a1");
    assert_eq!(
        b[0]["verification"]["status"], "verified",
        "{}",
        b[0]["verification"]
    );
    assert!(res["parity"].is_object());
    {
        let ev = rec.0.lock().unwrap();
        assert!(!ev.is_empty());
        assert!(ev.iter().all(|(n, _)| n == "group_b_progress"));
        assert_eq!(ev.last().unwrap().1["done"], ev.last().unwrap().1["total"]);
    }

    let sol = ok(
        &s,
        "generate_model_solution",
        json!({"item": item("a1", "Oldja meg: $x^2 - 5x + 6 = 0$")}),
    )
    .await;
    let text = sol["solution_doc"].to_string();
    assert!(text.contains("Alkalmazott tételek, összefüggések"));
    assert!(text.contains("Részletes számítási lépések"));
    assert!(text.contains("Ellenőrzés és szöveges válasz"));
    assert!(!text.contains("Értelmezési tartomány"));
    assert_eq!(sol["notes_hu"], json!([]));

    // The middle level is laid out like an érettségi útmutató: a table of steps, points and notes.
    let guide = ok(
        &s,
        "generate_model_solution",
        json!({"item": item("a1", "Oldja meg: $x^2 - 5x + 6 = 0$"), "level": "grading"}),
    )
    .await;
    let text = guide["solution_doc"].to_string();
    assert!(text.contains("\"table\""), "{text}");
    assert!(text.contains("2 pont"));
    assert!(text.contains("Ez a pont akkor is jár"));
    assert!(text.contains("Összesen: 4 pont"));
    assert_eq!(guide["notes_hu"], json!([]));
}

#[tokio::test]
async fn exports_produce_pdf_and_docx() {
    let (s, d) = svc();
    let ws = worksheet(
        "Dolgozat",
        vec![item("a1", "Oldja meg!")],
        vec![item("b1", "Oldja meg!")],
    );
    let pdf = ok(
        &s,
        "export_pdf",
        json!({"request": {"worksheet": ws, "variant": variant(0, false), "save_path": null}}),
    )
    .await;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(pdf["bytes_base64"].as_str().unwrap())
        .unwrap();
    assert!(bytes.starts_with(b"%PDF-"));
    assert_eq!(pdf["file_name"], "feladatlap_TZ_A.pdf");
    assert!(pdf["elapsed_ms"].is_number());
    let path = d.path().join("out.docx");
    let docx = ok(
        &s,
        "export_docx",
        json!({"request": {"worksheet": ws, "variant": variant(1, true), "save_path": path.to_str().unwrap()}}),
    )
    .await;
    assert_eq!(docx["saved_path"], path.to_str().unwrap());
    assert_eq!(docx["file_name"], "feladatlap_TZ_B_megoldas.docx");
    // A version that does not exist / the old string variants are rejected.
    assert!(
        call(
            &s,
            "export_pdf",
            json!({"request": {"worksheet": ws, "variant": variant(5, false), "save_path": null}}),
        )
        .await
        .is_err()
    );
    assert_eq!(
        call(
            &s,
            "export_pdf",
            json!({"request": {"worksheet": ws, "variant": "group_a", "save_path": null}}),
        )
        .await,
        Err(CommandError::InvalidArgs)
    );
    assert!(docx["bytes_base64"].is_null());
    assert!(std::fs::read(&path).unwrap().starts_with(b"PK"));
    let bad = call(
        &s,
        "export_pdf",
        json!({"request": {"worksheet": ws, "variant": variant(0, false), "save_path": d.path().join("no/such/dir/x.pdf").to_str().unwrap()}}),
    )
    .await;
    assert_eq!(bad, Err(CommandError::FileWrite));
}

#[tokio::test]
async fn legacy_worksheet_is_migrated_to_versions() {
    let (s, _d) = svc();
    let saved = ok(
        &s,
        "save_worksheet",
        json!({"worksheet": legacy_worksheet("Régi dolgozat", vec![item("a1", "x"), item("a2", "y")], vec![item("b1", "z")])}),
    )
    .await;
    let doc = &saved["doc"];
    assert!(doc.get("group_a").is_none() && doc.get("group_b").is_none());
    let groups = doc["groups"].as_array().unwrap();
    assert_eq!(groups.len(), 2);
    assert_eq!(groups[0]["items"].as_array().unwrap().len(), 2);
    assert_eq!(groups[1]["items"][0]["id"], "b1");
    assert_eq!(groups[1]["generated_from"], groups[0]["id"]);
    assert_eq!(doc["default_answer"], json!({"kind": "lines", "count": 4}));
    let again = ok(&s, "get_worksheet", json!({"id": saved["id"]})).await;
    assert_eq!(again["doc"], saved["doc"]);
    let list = ok(&s, "list_worksheets", json!({})).await;
    assert_eq!(list[0]["has_group_b"], true);
    assert_eq!(list[0]["group_count"], 2);
}

#[tokio::test]
async fn print_prefs_round_trip_and_reach_the_export() {
    let (s, _d) = svc();
    let defaults = ok(&s, "get_print_prefs", json!({})).await;
    assert_eq!(defaults["font_size_pt"], 11);
    assert_eq!(defaults["points_placement"], "right");
    assert_eq!(
        defaults["doc_types"][0]["default_answer"],
        json!({"kind": "lines", "count": 6})
    );

    let mut prefs = defaults.clone();
    prefs["font_size_pt"] = json!(40);
    prefs["teacher_name"] = json!("  Kovács Éva  ");
    prefs["points_placement"] = json!("score_box");
    prefs["doc_types"][0]["header"]["rows"] = json!([{"cells": [
        {"id": "x", "kind": "grade", "label": "Jegy:", "width": 3},
        {"id": "x", "kind": "name", "label": "Név:", "width": 6},
        {"id": "", "kind": "teacher", "label": "Tanár:", "style": "text", "width": 4}
    ]}]);
    prefs["doc_types"][0]["default_answer"] = json!({"kind": "none"});
    let saved = ok(&s, "save_print_prefs", json!({"prefs": prefs})).await;
    assert_eq!(saved["font_size_pt"], 13, "clamped");
    assert_eq!(saved["teacher_name"], "Kovács Éva");
    let ids: Vec<&str> = saved["doc_types"][0]["header"]["rows"][0]["cells"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids.len(), 3);
    assert!(
        ids[0] != ids[1] && ids[1] != ids[2] && ids[0] != ids[2] && ids.iter().all(|i| !i.is_empty()),
        "{ids:?}"
    );
    assert_eq!(ok(&s, "get_print_prefs", Value::Null).await, saved);
    assert_eq!(
        call(&s, "save_print_prefs", json!({"prefs": {"font_size_pt": "x"}})).await,
        Err(CommandError::InvalidArgs)
    );

    // The export uses them (header order, teacher name, score box).
    let ws = worksheet("Dolgozat", vec![item("a1", "Oldja meg!")], vec![]);
    let pdf = ok(
        &s,
        "export_docx",
        json!({"request": {"worksheet": ws, "variant": variant(0, false), "save_path": null}}),
    )
    .await;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(pdf["bytes_base64"].as_str().unwrap())
        .unwrap();
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut doc = String::new();
    std::io::Read::read_to_string(&mut z.by_name("word/document.xml").unwrap(), &mut doc).unwrap();
    let pos = |n: &str| doc.find(n).unwrap_or_else(|| panic!("missing {n}"));
    assert!(pos("Jegy:") < pos("Név:") && pos("Név:") < pos("Kovács Éva"));
    assert!(doc.contains("/ 4 p"), "score box");
    // An empty second version is still a version: the first one is labelled A.
    assert_eq!(pdf["file_name"], "feladatlap_TZ_A.docx");
}

#[tokio::test]
async fn render_pages_returns_png_data_urls_per_page() {
    let (s, _d) = svc();
    // Enough tasks with answer lines for two pages.
    let items: Vec<Value> = (0..9)
        .map(|k| {
            let mut it = item(&format!("a{k}"), "Számítsa ki a háromszög területét!");
            it["answer"] = json!({"kind": "lines", "count": 5});
            it
        })
        .collect();
    let mut ws = worksheet("Dolgozat", items, vec![]);
    ws["doc"]["groups"].as_array_mut().unwrap().truncate(1);
    let pdf = ok(
        &s,
        "export_pdf",
        json!({"request": {"worksheet": ws, "variant": variant(0, false), "save_path": null}}),
    )
    .await;
    let page_count = pdf["page_count"].as_u64().unwrap();
    assert!(page_count >= 2, "{page_count}");
    assert_eq!(pdf["file_name"], "feladatlap_TZ.pdf", "single version: no letter");
    let preview = ok(
        &s,
        "render_pages",
        json!({"request": {"worksheet": ws, "variant": variant(0, false), "save_path": null}, "dpi": 60}),
    )
    .await;
    let pages = preview["pages"].as_array().unwrap();
    assert_eq!(pages.len() as u64, page_count);
    for p in pages {
        let url = p.as_str().unwrap();
        let png = base64::engine::general_purpose::STANDARD
            .decode(url.strip_prefix("data:image/png;base64,").unwrap())
            .unwrap();
        assert!(png.starts_with(b"\x89PNG"));
    }
    assert_eq!(preview["dpi"], 60);
    assert_eq!(preview["file_name"], "feladatlap_TZ.pdf");
    assert!(preview["elapsed_ms"].is_number());
    // Default and capped resolution.
    let dflt = ok(
        &s,
        "render_pages",
        json!({"request": {"worksheet": ws, "variant": variant(0, false), "save_path": null}}),
    )
    .await;
    assert_eq!(dflt["dpi"], 150);
    let capped = ok(
        &s,
        "render_pages",
        json!({"request": {"worksheet": ws, "variant": variant(0, false), "save_path": null}, "dpi": 1200}),
    )
    .await;
    assert_eq!(capped["dpi"], 300);
    assert_eq!(
        call(
            &s,
            "render_pages",
            json!({"request": {"worksheet": ws, "variant": variant(3, false), "save_path": null}}),
        )
        .await,
        Err(CommandError::ExportFailed)
    );
}

#[tokio::test]
async fn upload_image_bytes_stores_asset_and_returns_figure() {
    let (s, _d) = svc();
    let png_b64 =
        "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=";
    let fig = ok(
        &s,
        "upload_image_bytes",
        json!({"file_name": "abra.png", "bytes_base64": png_b64}),
    )
    .await;
    assert_eq!(fig["kind"], "asset");
    let path = fig["path"].as_str().unwrap();
    assert!(path.starts_with("uploads/") && path.ends_with(".png"), "{path}");
    let url = ok(&s, "asset_data_url", json!({"path": path})).await;
    assert!(url.as_str().unwrap().starts_with("data:image/png;base64,"));

    assert!(
        call(
            &s,
            "upload_image_bytes",
            json!({"file_name": "bad.png", "bytes_base64": "bm90LWFuLWltYWdl"}),
        )
        .await
        .is_err()
    );
}

#[tokio::test]
async fn hide_answer_while_editing_pref_defaults_true_and_round_trips() {
    let (s, _d) = svc();
    let mut prefs = ok(&s, "get_print_prefs", json!({})).await;
    assert_eq!(prefs["hide_answer_while_editing"], true);
    prefs["hide_answer_while_editing"] = json!(false);
    let saved = ok(&s, "save_print_prefs", json!({"prefs": prefs})).await;
    assert_eq!(saved["hide_answer_while_editing"], false);
    assert_eq!(
        ok(&s, "get_print_prefs", json!({})).await["hide_answer_while_editing"],
        false
    );
}

#[tokio::test]
async fn startup_opens_fresh_and_existing_v4_db_and_reports_newer_schema() {
    let dir = tempfile::tempdir().unwrap();
    // 1. Fresh install on disk initializes and seeds the starter bank.
    {
        let s = AppService::open(dir.path()).unwrap();
        let status = ok(&s, "app_status", json!({})).await;
        assert!(status["counts"]["problems"].as_i64().unwrap() > 0);
        assert_eq!(
            ok(&s, "get_print_prefs", json!({})).await["hide_answer_while_editing"],
            true
        );
    }
    // 2. Re-opening the existing schema v4 database on disk succeeds cleanly.
    {
        let s = AppService::open(dir.path()).unwrap();
        assert_eq!(
            ok(&s, "get_print_prefs", json!({})).await["hide_answer_while_editing"],
            true
        );
    }
    // 3. A database created by a newer app version (SQLite header bytes 60..64 = user_version)
    //    produces a dedicated SchemaTooNew error instead of a generic folder-permission failure.
    let db_path = dir.path().join("matek.db");
    let mut bytes = std::fs::read(&db_path).unwrap();
    bytes[60..64].copy_from_slice(&99u32.to_be_bytes());
    std::fs::write(&db_path, bytes).unwrap();
    assert_eq!(
        AppService::open(dir.path()).err(),
        Some(CommandError::SchemaTooNew)
    );
}

#[tokio::test]
async fn graph_from_degrees_builds_or_explains() {
    let (s, _dir) = svc();
    let g = ok(&s, "graph_from_degrees", json!({"degrees": [2, 2, 2]})).await;
    assert_eq!(g, json!({"status": "graph", "edges": [[0, 1], [0, 2], [1, 2]]}));
    let odd = ok(&s, "graph_from_degrees", json!({"degrees": [3, 2, 2]})).await;
    assert_eq!(odd, json!({"status": "odd_sum"}));
    let big = ok(&s, "graph_from_degrees", json!({"degrees": [3, 1, 2]})).await;
    assert_eq!(big, json!({"status": "degree_too_large", "degree": 3}));
    let no = ok(&s, "graph_from_degrees", json!({"degrees": [3, 3, 1, 1]})).await;
    assert_eq!(no, json!({"status": "not_graphic"}));
    assert_eq!(
        call(&s, "graph_from_degrees", json!({"degrees": []})).await,
        Err(CommandError::InvalidInput {
            field: "degrees".into()
        })
    );
}

#[tokio::test]
async fn model_solution_sends_the_task_pictures() {
    let g = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(responder)
        .mount(&g)
        .await;
    let (s, _d) = ai_service(&g).await;
    let png_b64 =
        "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=";
    let fig = ok(
        &s,
        "upload_image_bytes",
        json!({"file_name": "abra.png", "bytes_base64": png_b64}),
    )
    .await;
    let id = fig["id"].as_str().unwrap().to_string();
    let mut task = item("a1", "Mekkora az ábrán látható háromszög területe?");
    task["diagrams"] = json!([
        fig,
        {"kind": "asset", "id": "elveszett", "path": "uploads/nincs-ilyen.png", "mime": "image/png",
         "width_px": 10, "height_px": 10, "caption": null},
        {"kind": "asset", "id": "ut-1", "path": "uploads/ut.png", "mime": "image/png",
         "width_px": 10, "height_px": 10, "caption": null}
    ]);
    let sol = ok(&s, "generate_model_solution", json!({"item": task})).await;

    let requests = g.received_requests().await.unwrap();
    let body = String::from_utf8_lossy(&requests.last().unwrap().body).into_owned();
    assert!(body.contains(&format!("PICTURE asset:{id}")), "{body}");
    assert!(body.contains("\"inlineData\""));
    // A guide picture of the replaced solution is never sent.
    assert!(!body.contains("asset:ut-1"));
    // The missing file is reported to the teacher instead of silently dropped.
    let notes = sol["notes_hu"].as_array().unwrap();
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(notes[0].as_str().unwrap().contains("1 képét"));
}
