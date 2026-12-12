#![allow(clippy::unwrap_used)]
//! ADR-032: every figure kind changes with its variant, in both modes, through the real verifier and renderer.
//!
//! The mocked model answers the way the request asks: a list of values when the figure's schema is an object
//! (leaves), the whole figure as JSON text when it is a string (whole figure).

mod common;

use common::*;
use hm_ai::ProviderKind;
use hm_ai::pipeline::{DiagramParams, MathCoreVerifier, MutationMode, ProblemForAi, mutate_single_problem};
use serde_json::{Value, json};
use wiremock::matchers::method;
use wiremock::{Mock, MockServer, Request};

const G: (ProviderKind, &str) = (ProviderKind::Gemini, "g-key");

fn spec(kind: &str) -> Value {
    serde_json::to_value(hm_diagrams::default_spec(kind).unwrap()).unwrap()
}

/// A teacher's figure of each kind (as stored) and the same figure redrawn for a new version.
fn cases() -> Vec<(&'static str, Value, Value)> {
    let mut out = Vec::new();

    // Linear function with a marked point → new slope, intercept and point.
    let mut c = spec("coordinate");
    c["points"] = json!([{"x": 2.0, "y": 1.0, "label": "P", "show_coords": true}]);
    let mut c2 = c.clone();
    c2["functions"][0]["family"] = json!({"type": "linear", "m": -1.0, "b": 3.0});
    c2["points"] = json!([{"x": 1.0, "y": 2.0, "label": "Q", "show_coords": true}]);
    out.push(("coordinate", c, c2));

    // Motion graph through points (static before ADR-032).
    let mut m = spec("coordinate");
    m["x_min"] = json!(0.0);
    m["y_min"] = json!(0.0);
    m["x_max"] = json!(8.0);
    m["y_max"] = json!(8.0);
    m["functions"][0]["family"] = json!({"type": "through_points", "points": [[0.0, 0.0], [2.0, 4.0], [5.0, 4.0], [7.0, 6.0]], "smooth": false});
    let mut m2 = m.clone();
    m2["functions"][0]["family"]["points"] = json!([[0.0, 0.0], [3.0, 3.0], [4.0, 3.0], [7.0, 7.0]]);
    out.push(("coordinate", m, m2));

    let mut t = spec("triangle");
    t["side_labels"] = json!(["a = 6 cm", "b = 8 cm", "c"]);
    let mut t2 = t.clone();
    t2["sides"] = json!([5.0, 12.0, 13.0]);
    t2["side_labels"] = json!(["a = 5 cm", "b = 12 cm", "c"]);
    out.push(("triangle", t, t2));

    let s = spec("shape");
    let mut s2 = s.clone();
    s2["a"] = json!(6.0);
    s2["b"] = json!(4.0);
    s2["c"] = json!(3.0);
    out.push(("shape", s, s2));

    let mut v = spec("venn");
    v["region_texts"] = json!({"a": "5", "ab": "3", "b": "7", "out": "2"});
    let mut v2 = v.clone();
    v2["set_labels"] = json!(["Kosár", "Foci", "C"]);
    v2["region_texts"] = json!({"a": "8", "ab": "4", "b": "6", "out": "1"});
    out.push(("venn", v, v2));

    let n = spec("number_line");
    let mut n2 = n.clone();
    n2["intervals"][0]["from"]["value"] = json!(1.0);
    n2["intervals"][0]["label"] = json!("x ≥ 1");
    out.push(("number_line", n, n2));

    let ch = spec("chart");
    let mut ch2 = ch.clone();
    ch2["series"][0]["values"] = json!([20.0, 11.0, 16.0, 9.0, 13.0]);
    out.push(("chart", ch, ch2));

    let mut gr = spec("graph");
    gr["edges"][0]["label"] = json!("12 km");
    let mut gr2 = gr.clone();
    gr2["edges"][0]["label"] = json!("15 km");
    out.push(("graph", gr, gr2));

    // Trapezoid preset: the free points move, the construction stays.
    let geo = spec("geometry");
    let mut geo2 = geo.clone();
    for p in geo2["points"].as_array_mut().unwrap() {
        if p["def"]["type"] == "free" {
            let x = p["def"]["x"].as_f64().unwrap();
            p["def"]["x"] = json!(x * 1.5);
        }
    }
    out.push(("geometry", geo, geo2));

    let tr = spec("tree");
    let mut tr2 = tr.clone();
    for (i, b) in tr2["branches"].as_array_mut().unwrap().iter_mut().enumerate() {
        b["prob"] = json!(if i == 0 { "0,3" } else { "0,7" });
        b["label"] = json!(if i == 0 { "P" } else { "K" });
    }
    out.push(("tree", tr, tr2));
    out
}

fn problem(spec: &Value) -> ProblemForAi {
    ProblemForAi {
        statement_md: "Az ábra alapján válaszoljon a kérdésre!\n\n![](diagram:fig1)".into(),
        solution_md: Some("$2$".into()),
        evfolyam: 10,
        temakor_fo: "fuggvenyek".into(),
        temakor_al: None,
        nehezseg: 2,
        points: Some(2),
        diagrams: vec![DiagramParams {
            id: "fig1".into(),
            spec: spec.clone(),
        }],
        has_static_figure: false,
        static_diagrams: Vec::new(),
        answer_spaces: Vec::new(),
    }
}

/// The request's schema for `figures.figure_1` (Gemini `responseSchema`).
fn figure_schema(body: &Value) -> Value {
    body["generationConfig"]["responseSchema"]["properties"]["figures"]["properties"]["figure_1"].clone()
}

/// What the scripted model returns for the figure: the leaves the schema asks for, or the whole figure as text.
fn figure_answer(schema: &Value, varied: &Value) -> Value {
    if schema["type"] == "STRING" {
        let mut whole = varied.clone();
        whole.as_object_mut().unwrap().remove("kind");
        return Value::String(whole.to_string());
    }
    let mut leaves = serde_json::Map::new();
    for name in schema["properties"].as_object().unwrap().keys() {
        let pointer = format!("/{}", name.replace('.', "/"));
        leaves.insert(name.clone(), varied.pointer(&pointer).cloned().unwrap());
    }
    Value::Object(leaves)
}

fn answer(figure: Value, statement: &str) -> Value {
    json!({
        "analysis": {"skill": "ábraolvasás", "question_type": "egy érték leolvasása", "nice_numbers": "egész",
            "plan": "új adatok"},
        "original": {"family": "generic"},
        "statement_md": statement,
        "figures": {"figure_1": figure},
        "solution_md": "$3$",
        "final_answers": [{"label": "a", "value": "3"}],
        "checks": [{"relation": "1 + 2 = 3", "answer": "a"}],
        "family_data": {"family": "generic"}
    })
}

async fn mock(respond: impl Fn(&Value) -> Value + Send + Sync + 'static) -> (MockServer, hm_ai::Router) {
    let g = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(move |r: &Request| {
            let body: Value = serde_json::from_slice(&r.body).unwrap();
            gemini_json(&respond(&body))
        })
        .mount(&g)
        .await;
    let r = router(settings(&g.uri(), "http://127.0.0.1:9"), &[G]);
    (g, r)
}

fn prompt_text(body: &Value) -> String {
    body["contents"].to_string()
}

#[tokio::test]
async fn every_figure_kind_follows_its_variant_in_both_modes() {
    for (kind, original, varied) in cases() {
        for mode in [MutationMode::NumbersOnly, MutationMode::StoryAndNumbers] {
            let v = varied.clone();
            let (g, r) = mock(move |body| {
                answer(
                    figure_answer(&figure_schema(body), &v),
                    "Változat: az ábra alapján válaszoljon!\n\n![](diagram:fig1)",
                )
            })
            .await;
            let out = mutate_single_problem(&r, &MathCoreVerifier, &problem(&original), mode)
                .await
                .unwrap();
            assert!(out.verified, "{kind} {mode:?}: {:?}", out.reasons_hu);
            assert_eq!(out.attempts, 1, "{kind} {mode:?}");
            let new = &out.diagrams[0].spec;
            assert_ne!(new, &original, "{kind} {mode:?}: the figure changed");
            assert_eq!(new["kind"], kind);
            let drawn: hm_diagrams::DiagramSpec = serde_json::from_value(new.clone()).unwrap();
            assert!(hm_diagrams::render(&drawn).is_ok(), "{kind} {mode:?}");

            let body: Value = serde_json::from_slice(&g.received_requests().await.unwrap()[0].body).unwrap();
            let whole = figure_schema(&body)["type"] == "STRING";
            let expect_whole = match kind {
                "triangle" | "shape" => false,
                "chart" | "graph" => true,
                _ => mode == MutationMode::StoryAndNumbers,
            };
            assert_eq!(whole, expect_whole, "{kind} {mode:?}");
            assert_eq!(
                prompt_text(&body).contains(&format!("TYPE REFERENCE of `{kind}` figures")),
                whole,
                "{kind} {mode:?}: the type reference goes with a whole figure only"
            );
        }
    }
}

#[tokio::test]
async fn a_whole_figure_may_grow_with_the_new_data() {
    // Chart: a sixth day; graph: a sixth town; Venn: a count in a region that was empty; tree: a third colour.
    let mut chart = spec("chart");
    chart["categories"].as_array_mut().unwrap().push(json!("szombat"));
    chart["series"][0]["values"] = json!([12.0, 15.0, 9.0, 18.0, 14.0, 20.0]);
    let mut graph = spec("graph");
    graph["vertices"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id": "F", "label": ""}));
    graph["edges"]
        .as_array_mut()
        .unwrap()
        .push(json!({"a": "E", "b": "F", "label": ""}));
    let mut venn = spec("venn");
    venn["region_texts"] = json!({"a": "4", "ab": "2", "b": "5", "out": "3"});
    let tree = json!({"kind": "tree", "root": "", "branches": [
        {"label": "P", "prob": "0,5", "children": [{"label": "P", "prob": "0,5"}, {"label": "K", "prob": "0,5"}]},
        {"label": "K", "prob": "0,3", "children": [{"label": "P", "prob": "0,5"}, {"label": "K", "prob": "0,5"}]},
        {"label": "Z", "prob": "0,2", "children": [{"label": "P", "prob": "0,5"}, {"label": "K", "prob": "0,5"}]}],
        "orientation": "left_to_right", "show_outcomes": false, "show_product": true});
    for (kind, grown) in [("chart", chart), ("graph", graph), ("venn", venn), ("tree", tree)] {
        let g2 = grown.clone();
        let (_g, r) = mock(move |body| {
            answer(
                figure_answer(&figure_schema(body), &g2),
                "Változat: az ábra alapján válaszoljon!\n\n![](diagram:fig1)",
            )
        })
        .await;
        let out = mutate_single_problem(
            &r,
            &MathCoreVerifier,
            &problem(&spec(kind)),
            MutationMode::StoryAndNumbers,
        )
        .await
        .unwrap();
        assert!(out.verified, "{kind}: {:?}", out.reasons_hu);
        let mut expected = grown.clone();
        expected["kind"] = json!(kind);
        let back: hm_diagrams::DiagramSpec = serde_json::from_value(out.diagrams[0].spec.clone()).unwrap();
        let want: hm_diagrams::DiagramSpec = serde_json::from_value(expected).unwrap();
        assert_eq!(back, want, "{kind}");
    }
}

#[tokio::test]
async fn a_whole_figure_of_another_question_type_is_fed_back_and_never_shipped() {
    let original = spec("chart");
    let mut pie = original.clone();
    pie["chart"] = json!("pie");
    let p2 = pie.clone();
    let (g, r) = mock(move |body| {
        answer(
            figure_answer(&figure_schema(body), &p2),
            "Változat: az ábra alapján válaszoljon!\n\n![](diagram:fig1)",
        )
    })
    .await;
    let out = mutate_single_problem(
        &r,
        &MathCoreVerifier,
        &problem(&original),
        MutationMode::StoryAndNumbers,
    )
    .await
    .unwrap();
    assert!(!out.verified);
    assert!(
        out.diagrams.is_empty(),
        "the changed figure is not used; the caller keeps the original"
    );
    assert!(
        out.reasons_hu.iter().any(|r| r.contains("más típusú feladatot")),
        "{:?}",
        out.reasons_hu
    );
    let bodies = g.received_requests().await.unwrap();
    let retry = String::from_utf8_lossy(&bodies[1].body).to_string();
    assert!(
        retry.contains("figure_structure_changed") && retry.contains("chart type"),
        "{retry}"
    );
}

#[tokio::test]
async fn broken_figure_text_is_fed_back_and_the_next_answer_passes() {
    let original = spec("graph");
    let mut fixed = original.clone();
    fixed["edges"][0]["label"] = json!("7 km");
    let calls = std::sync::atomic::AtomicU32::new(0);
    let f2 = fixed.clone();
    let (g, r) = mock(move |body| {
        let n = calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let figure = if n == 0 {
            json!("{\"vertices\": [{\"id\": \"A\"")
        } else {
            figure_answer(&figure_schema(body), &f2)
        };
        answer(
            figure,
            "Változat: az ábra alapján válaszoljon!\n\n![](diagram:fig1)",
        )
    })
    .await;
    let out = mutate_single_problem(
        &r,
        &MathCoreVerifier,
        &problem(&original),
        MutationMode::NumbersOnly,
    )
    .await
    .unwrap();
    assert!(out.verified, "{:?}", out.reasons_hu);
    assert_eq!(out.attempts, 2);
    assert_eq!(out.diagrams[0].spec["edges"][0]["label"], "7 km");
    let retry = String::from_utf8_lossy(&g.received_requests().await.unwrap()[1].body).to_string();
    assert!(retry.contains("not valid JSON text"), "{retry}");
}

#[tokio::test]
async fn a_variant_keeps_the_sub_parts() {
    let mut p = problem(&spec("triangle"));
    p.diagrams.clear();
    p.statement_md =
        "Egy derékszögű háromszög befogói $6$ és $8$ cm.\na) Mekkora az átfogó?\nb) Mekkora a terület?"
            .into();
    let (_g, r) = mock(|_| {
        answer(
            Value::Null,
            "Egy derékszögű háromszög befogói $5$ és $12$ cm. Mekkora az átfogó?",
        )
    })
    .await;
    let out = mutate_single_problem(&r, &MathCoreVerifier, &p, MutationMode::StoryAndNumbers)
        .await
        .unwrap();
    assert!(!out.verified);
    assert!(
        out.reasons_hu.iter().any(|r| r.contains("részkérdések száma")),
        "{:?}",
        out.reasons_hu
    );
}

#[tokio::test]
async fn story_mode_asks_for_the_same_question_type() {
    let (g, r) = mock(|body| {
        answer(
            figure_answer(&figure_schema(body), &spec("number_line")),
            "Változat: az ábra alapján válaszoljon!\n\n![](diagram:fig1)",
        )
    })
    .await;
    let _ = mutate_single_problem(
        &r,
        &MathCoreVerifier,
        &problem(&spec("number_line")),
        MutationMode::StoryAndNumbers,
    )
    .await
    .unwrap();
    let body: Value = serde_json::from_slice(&g.received_requests().await.unwrap()[0].body).unwrap();
    let all = body.to_string();
    assert!(all.contains("SAME QUESTION TYPE") && all.contains("question_type"));
    let analysis = &body["generationConfig"]["responseSchema"]["properties"]["analysis"]["properties"];
    assert!(analysis.get("question_type").is_some());
}
