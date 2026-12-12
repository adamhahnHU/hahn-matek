#![allow(clippy::unwrap_used)]
//! Variant (ADR-017) / Group B / Modellmegoldás pipelines against wiremock, with a scripted family verifier (the
//! numeric checks are always evaluated for real by `hm_math_core`).

mod common;

use std::collections::VecDeque;
use std::sync::Mutex;

use common::*;
use hm_ai::pipeline::{
    AnswerSpaceForAi, DiagramParams, MathCoreVerifier, MutationMode, ProblemForAi, Verifier,
    generate_group_b, generate_model_solution, mutate_single_problem,
};
use hm_ai::{ProviderKind, Router};
use hm_math_core::verify::{
    DifficultyProfile, FailReason, FamilyInfo, Invariants, MutationCandidate, Verdict,
};
use serde_json::{Value, json};
use wiremock::matchers::method;
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

const G: (ProviderKind, &str) = (ProviderKind::Gemini, "g-key");

/// Scripted family verifier: pops verdicts in order (default `Pass`); difficulty score = `params.a`.
#[derive(Default)]
struct StubVerifier {
    verdicts: Mutex<VecDeque<Verdict>>,
    verify_calls: Mutex<u32>,
}

impl StubVerifier {
    fn scripted(v: Vec<Verdict>) -> Self {
        Self {
            verdicts: Mutex::new(v.into()),
            ..Self::default()
        }
    }
}

impl Verifier for StubVerifier {
    fn families(&self) -> Vec<FamilyInfo> {
        vec![
            FamilyInfo {
                code: "quadratic_eq",
                description_en: "ax^2+bx+c=0; params {a,b,c} integers; claimed_solution {roots: number[]}",
                params_schema: json!({"type": "object", "properties": {"a": {"type": "integer"}, "b": {"type": "integer"},
                    "c": {"type": "integer"}}, "required": ["a", "b", "c"], "additionalProperties": false}),
                solution_schema: json!({"type": "object", "properties": {"roots": {"type": "array", "items": {"type": "number"}}},
                    "required": ["roots"], "additionalProperties": false}),
            },
            FamilyInfo {
                code: "generic",
                description_en: "anything else",
                params_schema: json!({"type": "object"}),
                solution_schema: json!({"type": "object"}),
            },
        ]
    }
    fn derive_invariants(&self, _f: &str, _p: &Value) -> Invariants {
        Invariants {
            integer_roots: true,
            real_solution_count: Some(2),
            ..Invariants::default()
        }
    }
    fn verify(&self, _c: &MutationCandidate, _i: &Invariants) -> Verdict {
        *self.verify_calls.lock().unwrap() += 1;
        self.verdicts.lock().unwrap().pop_front().unwrap_or(Verdict::Pass)
    }
    fn difficulty_profile(&self, _f: &str, params: &Value, _n: u8) -> DifficultyProfile {
        DifficultyProfile {
            score: params["a"].as_f64().unwrap_or(0.0),
            steps: 3,
            magnitude: 1.0,
        }
    }
}

fn fail(en: &str, hu: &str) -> Verdict {
    Verdict::Fail {
        reasons: vec![FailReason {
            code: "non_integer_root".into(),
            detail_en: en.into(),
            detail_hu: hu.into(),
        }],
    }
}

fn problem(marker: &str) -> ProblemForAi {
    ProblemForAi {
        statement_md: format!("{marker}: Oldja meg az $x^2 - 5x + 6 = 0$ egyenletet!"),
        solution_md: Some("$x_1 = 2$, $x_2 = 3$".into()),
        evfolyam: 10,
        temakor_fo: "szamelmelet_algebra".into(),
        temakor_al: Some("masodfoku_egyenletek".into()),
        nehezseg: 2,
        points: Some(4),
        diagrams: Vec::new(),
        has_static_figure: false,
        static_diagrams: Vec::new(),
        answer_spaces: Vec::new(),
    }
}

fn triangle_spec(sides: [f64; 3], labels: [&str; 3]) -> Value {
    json!({"kind": "triangle", "template": "right", "sides": sides, "vertex_labels": ["A", "B", "C"],
        "side_labels": labels, "angle_labels": ["", "", ""], "angle_arcs": [false, false, false],
        "right_angle_mark": true, "altitude": null, "median": null, "bisector": null,
        "circumcircle": false, "incircle": false})
}

/// The leaf answer for [`triangle_spec`] with new sides/labels.
fn triangle_leaves(sides: [f64; 3], labels: [&str; 3]) -> Value {
    json!({"sides.0": sides[0], "sides.1": sides[1], "sides.2": sides[2],
        "vertex_labels.0": "A", "vertex_labels.1": "B", "vertex_labels.2": "C",
        "side_labels.0": labels[0], "side_labels.1": labels[1], "side_labels.2": labels[2],
        "angle_labels.0": "", "angle_labels.1": "", "angle_labels.2": ""})
}

fn body_text(r: &Request) -> String {
    String::from_utf8_lossy(&r.body).into_owned()
}

fn is_variant(body: &str) -> bool {
    body.contains("UNDERSTAND THE INTENT")
}

/// A complete, correct variant answer for x² − 7x + 12 = 0 (roots 3 and 4), with valid checks.
fn variant_answer(marker: &str, a: i64, family: &str) -> Value {
    json!({
        "analysis": {"skill": "másodfokú egyenlet", "question_type": "q", "nice_numbers": "egész gyökök", "plan": "gyökök: 3 és 4"},
        "original": {"family": "quadratic_eq", "params": {"a": 1, "b": -5, "c": 6}},
        "statement_md": format!("B változat {marker}: Oldja meg az $x^2 - 7x + 12 = 0$ egyenletet!"),
        "solution_md": "$x_1 = 3$, $x_2 = 4$",
        "final_answers": [{"label": "x_1", "value": "3"}, {"label": "x_2", "value": "4"}],
        "checks": [
            {"relation": "3^2 - 7 \\cdot 3 + 12 = 0", "answer": "x_1"},
            {"relation": "4^2 - 7 \\cdot 4 + 12 = 0", "answer": "x_2"}
        ],
        "family_data": if family == "generic" { json!({"family": "generic"}) } else {
            json!({"family": family, "params": {"a": a, "b": -7, "c": 12}, "claimed_solution": {"roots": [3, 4]}})
        }
    })
}

/// Gemini mock: model solution or variant by the system prompt. The variant echoes the `ITEM-n` marker into the
/// statement; `ITEM-2` gets a much larger `a` (parity outlier); figures/answer space are answered when asked.
fn responder(r: &Request) -> ResponseTemplate {
    let body = body_text(r);
    if body.contains("Modellmegoldás") {
        return gemini_json(&json!({
            "domain_md": null,
            "theorems_md": "Megoldóképlet: $x_{1,2} = \\frac{-b \\pm \\sqrt{b^2 - 4ac}}{2a}$",
            "steps_md": "1. $D = 25 - 24 = 1$",
            "answer_md": "Az egyenlet megoldásai: **$x_1 = 2$ és $x_2 = 3$**."
        }));
    }
    let marker = (0..10)
        .map(|i| format!("ITEM-{i}"))
        .find(|m| body.contains(m.as_str()))
        .unwrap_or_default();
    let a = if marker == "ITEM-2" { 9 } else { 1 };
    let mut ans = variant_answer(&marker, a, "quadratic_eq");
    if body.contains("FIGURE `figure_1`") {
        ans["figures"] =
            json!({"figure_1": triangle_leaves([6.0, 8.0, 10.0], ["a = 6 cm", "b = 8.0 cm", "c"])});
        ans["statement_md"] = json!(format!(
            "B változat {marker}: $x^2 - 7x + 12 = 0$\n\n![](diagram:fig1)"
        ));
    }
    if body.contains("ANSWER SPACE `answer_space_1` (value_table") {
        ans["answer_spaces"] = json!({"answer_space_1": {"header": "x", "values.0": "3", "values.1": "4", "row_label": "$f(x)$"}});
    }
    gemini_json(&ans)
}

async fn setup() -> (MockServer, Router) {
    let g = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(responder)
        .mount(&g)
        .await;
    let r = router(settings(&g.uri(), "http://127.0.0.1:9"), &[G]);
    (g, r)
}

async fn variant_bodies(g: &MockServer) -> Vec<String> {
    g.received_requests()
        .await
        .unwrap_or_default()
        .iter()
        .map(body_text)
        .filter(|b| is_variant(b))
        .collect()
}

#[tokio::test]
async fn variant_passes_on_first_attempt_with_one_call() {
    let (g, r) = setup().await;
    let v = StubVerifier::scripted(vec![Verdict::Pass]);
    let out = mutate_single_problem(&r, &v, &problem("ITEM-0"), MutationMode::NumbersOnly)
        .await
        .unwrap();
    assert!(out.verified, "{:?}", out.reasons_hu);
    assert!(out.reasons_hu.is_empty());
    assert_eq!(out.attempts, 1);
    assert_eq!(out.family.as_deref(), Some("quadratic_eq"));
    assert!(out.statement_md.starts_with("B változat"));
    assert_eq!(request_count(&g).await, 1, "one structured call per attempt");
    let b = &bodies(&g).await[0];
    assert_eq!(b["generationConfig"]["thinkingConfig"]["thinkingLevel"], "MEDIUM");
    // No free-form object anywhere: the schema is expressible in Gemini's responseSchema.
    assert!(
        b["generationConfig"]["responseSchema"].is_object(),
        "{}",
        b["generationConfig"]
    );
    assert!(b["generationConfig"].get("responseJsonSchema").is_none());
    let sys = b["systemInstruction"]["parts"][0]["text"].as_str().unwrap();
    assert!(
        sys.contains("`quadratic_eq`: ax^2"),
        "catalogue listed with description_en"
    );
    assert!(sys.contains("Számok cseréje") && sys.contains("\\operatorname{tg}"));
    assert!(sys.contains("UNDERSTAND THE INTENT") && sys.contains("each LaTeX backslash is written TWICE"));
}

#[tokio::test]
async fn failure_reason_is_fed_back_and_second_attempt_passes() {
    let (g, r) = setup().await;
    let v = StubVerifier::scripted(vec![
        fail(
            "discriminant 13 is not a perfect square",
            "A diszkrimináns nem négyzetszám.",
        ),
        Verdict::Pass,
    ]);
    let out = mutate_single_problem(&r, &v, &problem("ITEM-0"), MutationMode::NumbersOnly)
        .await
        .unwrap();
    assert!(out.verified);
    assert_eq!(out.attempts, 2);
    let s2 = variant_bodies(&g).await;
    assert_eq!(s2.len(), 2);
    assert!(!s2[0].contains("discriminant 13"));
    assert!(
        s2[1].contains("discriminant 13 is not a perfect square"),
        "exact detail_en fed back"
    );
    assert!(s2[1].contains("REJECTED by our deterministic recomputation"));
    // Attempt 2 is locked to the family chosen in attempt 1.
    assert!(s2[1].contains("keep exactly this family"));
}

#[tokio::test]
async fn three_failures_return_amber_draft() {
    let (g, r) = setup().await;
    let v = StubVerifier::scripted(vec![
        fail("root 2.5 is not an integer", "A gyök nem egész szám."),
        fail("root 2.5 is not an integer", "A gyök nem egész szám."),
        fail("root 2.5 is not an integer", "A gyök nem egész szám."),
        Verdict::Pass,
    ]);
    let out = mutate_single_problem(&r, &v, &problem("ITEM-0"), MutationMode::NumbersOnly)
        .await
        .unwrap();
    assert!(!out.verified, "never silently ship a failing problem");
    assert_eq!(out.attempts, 3);
    assert_eq!(out.reasons_hu, vec!["A gyök nem egész szám.".to_string()]);
    assert_eq!(*v.verify_calls.lock().unwrap(), 3);
    assert_eq!(variant_bodies(&g).await.len(), 3);
}

/// A generic problem is verified when its checks recompute and cover every answer (no family verifier needed).
#[tokio::test]
async fn generic_family_is_verified_by_recomputed_checks() {
    let g = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(|_: &Request| {
            gemini_json(&json!({
                "analysis": {"skill": "Pitagorasz", "question_type": "q", "nice_numbers": "számhármas", "plan": "5-12-13"},
                "original": {"family": "generic"},
                "statement_md": "Egy derékszögű háromszög befogói $5\\text{ cm}$ és $12\\text{ cm}$. a) Átfogó? b) Terület?",
                "solution_md": "$c = 13$, $T = 30$",
                "final_answers": [{"label": "a", "value": "13"}, {"label": "b", "value": "30\\text{ cm}^2"}],
                "checks": [{"relation": "\\sqrt{5^2 + 12^2} = 13", "answer": "a"},
                           {"relation": "\\frac{5 \\cdot 12}{2} = 30", "answer": "b"}],
                "family_data": {"family": "generic"}
            }))
        })
        .mount(&g)
        .await;
    let r = router(settings(&g.uri(), "http://127.0.0.1:9"), &[G]);
    let v = StubVerifier::scripted(vec![Verdict::Unverifiable { reasons: vec![] }]);
    let out = mutate_single_problem(&r, &v, &problem("ITEM-0"), MutationMode::NumbersOnly)
        .await
        .unwrap();
    assert!(out.verified, "{:?}", out.reasons_hu);
    assert_eq!(out.attempts, 1);
}

/// A false check is fed back with the recomputed values; missing evidence alone ends amber after two attempts.
#[tokio::test]
async fn false_check_is_fed_back_and_missing_evidence_ends_amber() {
    let g = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(|_: &Request| {
            gemini_json(&json!({
                "analysis": {"skill": "s", "question_type": "q", "nice_numbers": "n", "plan": "p"},
                "original": {"family": "generic"},
                "statement_md": "Mennyi $\\sqrt{50^2 - 14^2}$?",
                "solution_md": "47",
                "final_answers": [{"label": "a", "value": "47"}, {"label": "b", "value": "5"}],
                "checks": [{"relation": "\\sqrt{50^2 - 14^2} = 47", "answer": "a"}],
                "family_data": {"family": "generic"}
            }))
        })
        .mount(&g)
        .await;
    let r = router(settings(&g.uri(), "http://127.0.0.1:9"), &[G]);
    let v = StubVerifier::default();
    let out = mutate_single_problem(&r, &v, &problem("ITEM-0"), MutationMode::NumbersOnly)
        .await
        .unwrap();
    assert!(!out.verified);
    assert_eq!(
        out.attempts, 3,
        "a false check is a hard failure: every attempt is used"
    );
    let second = &variant_bodies(&g).await[1];
    assert!(
        second.contains("check_false") && second.contains("evaluates to 48"),
        "{second}"
    );
    assert!(
        out.reasons_hu
            .iter()
            .all(|r| !r.contains('\\') && !r.contains("LaTeX"))
    );

    // Only coverage missing (the check is true, answer `b` has none): one retry, then amber.
    let g2 = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(|_: &Request| {
            gemini_json(&json!({
                "analysis": {"skill": "s", "question_type": "q", "nice_numbers": "n", "plan": "p"},
                "original": {"family": "generic"},
                "statement_md": "Mennyi $\\sqrt{50^2 - 14^2}$?", "solution_md": "48",
                "final_answers": [{"label": "a", "value": "48"}, {"label": "b", "value": "5"}],
                "checks": [{"relation": "\\sqrt{50^2 - 14^2} = 48", "answer": "a"}],
                "family_data": {"family": "generic"}
            }))
        })
        .mount(&g2)
        .await;
    let r2 = router(settings(&g2.uri(), "http://127.0.0.1:9"), &[G]);
    let out = mutate_single_problem(&r2, &v, &problem("ITEM-0"), MutationMode::NumbersOnly)
        .await
        .unwrap();
    assert!(!out.verified);
    assert_eq!(out.attempts, 2);
    assert_eq!(
        out.reasons_hu,
        vec!["Nem minden végeredményt sikerült géppel újraszámolni, kézi ellenőrzés javasolt.".to_string()]
    );
}

#[tokio::test]
async fn story_mode_figures_and_answer_space_move_in_lockstep() {
    let (g, r) = setup().await;
    let v = StubVerifier::default();
    let mut p = problem("ITEM-0");
    p.statement_md.push_str("\n\n![](diagram:fig1)");
    p.diagrams = vec![DiagramParams {
        id: "fig1".into(),
        spec: triangle_spec([3.0, 4.0, 5.0], ["a = 3 cm", "b = 4 cm", "c"]),
    }];
    p.answer_spaces = vec![AnswerSpaceForAi {
        place: "under sub-part b)".into(),
        space: json!({"kind": "value_table", "header": "x", "values": ["1", "2"], "row_label": "f(x)"}),
    }];
    let out = mutate_single_problem(&r, &v, &p, MutationMode::StoryAndNumbers)
        .await
        .unwrap();
    assert!(out.verified, "{:?}", out.reasons_hu);
    assert_eq!(out.diagrams.len(), 1);
    let spec = &out.diagrams[0].spec;
    assert_eq!(out.diagrams[0].id, "fig1");
    assert_eq!(spec["sides"], json!([6.0, 8.0, 10.0]));
    assert_eq!(
        spec["template"], "right",
        "structure comes from the original, never from the model"
    );
    assert_eq!(
        spec["side_labels"][1], "b = 8,0 cm",
        "decimal comma in figure labels"
    );
    assert_eq!(out.answer_spaces.len(), 1);
    let a = out.answer_spaces[0].clone().unwrap();
    assert_eq!(a["kind"], "value_table");
    assert_eq!(a["values"], json!(["3", "4"]));
    assert_eq!(a["row_label"], "f(x)", "math normalized, $ stripped");
    let body = &variant_bodies(&g).await[0];
    assert!(body.contains("Új szöveges keret"));
    assert!(body.contains("FIGURE `figure_1` = diagram `fig1`"));
    let b: Value = serde_json::from_str(body).unwrap();
    let schema = &b["generationConfig"]["responseSchema"];
    assert_eq!(
        schema["properties"]["figures"]["properties"]["figure_1"]["properties"]["sides.0"]["type"],
        "NUMBER"
    );
    assert!(
        schema["properties"]["figures"]["properties"]["figure_1"]["properties"]
            .get("template")
            .is_none(),
        "structural keys are never offered"
    );
}

#[tokio::test]
async fn undrawable_figure_and_lost_figure_reference_are_rejected() {
    let g = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(|_: &Request| {
            let mut a = variant_answer("ITEM-0", 1, "quadratic_eq");
            // 2 + 3 < 9: not a triangle; and the statement dropped ![](diagram:fig1).
            a["figures"] = json!({"figure_1": triangle_leaves([2.0, 3.0, 9.0], ["a", "b", "c"])});
            gemini_json(&a)
        })
        .mount(&g)
        .await;
    let r = router(settings(&g.uri(), "http://127.0.0.1:9"), &[G]);
    let mut p = problem("ITEM-0");
    p.statement_md.push_str("\n\n![](diagram:fig1)");
    let mut spec = triangle_spec([3.0, 4.0, 5.0], ["a", "b", "c"]);
    spec["template"] = json!("general");
    spec["right_angle_mark"] = json!(false);
    p.diagrams = vec![DiagramParams {
        id: "fig1".into(),
        spec,
    }];
    let out = mutate_single_problem(&r, &StubVerifier::default(), &p, MutationMode::NumbersOnly)
        .await
        .unwrap();
    assert!(!out.verified);
    assert!(out.diagrams.is_empty(), "an undrawable figure is never returned");
    assert!(out.reasons_hu.iter().any(|r| r.contains("nem rajzolható")));
    assert!(
        out.reasons_hu
            .iter()
            .any(|r| r.contains("kimaradt az ábra helye"))
    );
}

#[tokio::test]
async fn static_figure_is_never_green() {
    let (_g, r) = setup().await;
    let v = StubVerifier::default();
    let mut p = problem("ITEM-0");
    p.has_static_figure = true;
    let out = mutate_single_problem(&r, &v, &p, MutationMode::NumbersOnly)
        .await
        .unwrap();
    assert!(!out.verified);
    assert!(
        out.reasons_hu
            .iter()
            .any(|r| r == "Az ábra nem frissült automatikusan — ellenőrizze a számokat!")
    );
}

/// Recorded failure shape: LaTeX written with single backslashes inside JSON (`\frac` = form feed + "rac",
/// `\cdot` = invalid escape) — repaired by the one parsing path, no repair round trip needed.
#[tokio::test]
async fn single_backslash_latex_answer_is_repaired_without_a_retry() {
    let g = MockServer::start().await;
    let raw = r#"{"analysis":{"skill":"s","question_type":"q","nice_numbers":"n","plan":"p"},"original":{"family":"generic"},
"statement_md":"Mennyi $\frac{6 \cdot 8}{2}$ és $\sqrt{100}$? (terület és átfogó)","solution_md":"$\text{T} = 24$",
"final_answers":[{"label":"a","value":"24"},{"label":"b","value":"10"}],
"checks":[{"relation":"\frac{6 \cdot 8}{2} = 24","answer":"a"},{"relation":"\sqrt{6^2 + 8^2} = 10","answer":"b"}],
"family_data":{"family":"generic"}}"#;
    Mock::given(method("POST"))
        .respond_with(move |_: &Request| gemini_text(raw))
        .mount(&g)
        .await;
    let r = router(settings(&g.uri(), "http://127.0.0.1:9"), &[G]);
    let out = mutate_single_problem(
        &r,
        &StubVerifier::default(),
        &problem("ITEM-0"),
        MutationMode::NumbersOnly,
    )
    .await
    .unwrap();
    assert!(out.verified, "{:?}", out.reasons_hu);
    assert!(
        out.statement_md.contains("\\frac{6 \\cdot 8}{2}"),
        "{}",
        out.statement_md
    );
    assert!(out.solution_md.unwrap().contains("\\text{T}"));
    assert_eq!(request_count(&g).await, 1);
    let log = r.debug_log();
    assert_eq!(log.len(), 1);
    assert_eq!(log[0].error, None);
    assert_eq!(log[0].prompt_id, "variant.numbers_only.v3");
    assert_eq!(log[0].attempt, Some(1));
}

#[tokio::test]
async fn group_b_reports_progress_keeps_order_and_flags_parity_outliers() {
    let (_g, r) = setup().await;
    let v = StubVerifier::default();
    let items: Vec<ProblemForAi> = (0..5).map(|i| problem(&format!("ITEM-{i}"))).collect();
    let calls = Mutex::new(Vec::new());
    let (outcomes, parity) = generate_group_b(&r, &v, &items, |d, t| calls.lock().unwrap().push((d, t)))
        .await
        .unwrap();
    assert_eq!(outcomes.len(), 5);
    for (i, o) in outcomes.iter().enumerate() {
        assert!(
            o.statement_md.contains(&format!("ITEM-{i}")),
            "deterministic order: {}",
            o.statement_md
        );
        assert!(o.verified);
    }
    let calls = calls.into_inner().unwrap();
    assert_eq!(calls.first(), Some(&(0, 5)));
    assert_eq!(calls.last(), Some(&(5, 5)));
    assert_eq!(calls.len(), 6);
    assert!(calls.windows(2).all(|w| w[0].0 < w[1].0));
    assert!(!parity.balanced);
    assert_eq!(parity.outliers, vec!["2".to_string()]);
    assert_eq!(parity.score_a, 5.0);
    assert_eq!(parity.score_b, 13.0);
}

#[tokio::test]
async fn group_b_balanced_and_error_aborts() {
    let (_g, r) = setup().await;
    let v = StubVerifier::default();
    let items: Vec<ProblemForAi> = [0, 1, 3].iter().map(|i| problem(&format!("ITEM-{i}"))).collect();
    let (_, parity) = generate_group_b(&r, &v, &items, |_, _| {}).await.unwrap();
    assert!(parity.balanced && parity.outliers.is_empty());

    let dead = router(settings("http://127.0.0.1:9", "http://127.0.0.1:9"), &[]);
    let err = generate_group_b(&dead, &v, &items, |_, _| {}).await.unwrap_err();
    assert_eq!(err, hm_ai::AiError::KeyMissing);
}

#[tokio::test]
async fn model_solution_sections_are_parsed() {
    let (g, r) = setup().await;
    let sol = generate_model_solution(&r, &problem("ITEM-0")).await.unwrap();
    assert_eq!(sol.domain_md, None);
    assert!(sol.theorems_md.contains("Megoldóképlet"));
    assert!(sol.steps_md.starts_with("1."));
    assert!(sol.answer_md.contains("**"));
    let b = &bodies(&g).await[0];
    assert_eq!(b["generationConfig"]["thinkingConfig"]["thinkingLevel"], "HIGH");
    let sys = b["systemInstruction"]["parts"][0]["text"].as_str().unwrap();
    for section in [
        "Értelmezési tartomány",
        "Alkalmazott tételek",
        "Részletes számítási lépések",
        "Ellenőrzés és szöveges válasz",
    ] {
        assert!(sys.contains(section), "{section}");
    }
}

#[test]
fn pipeline_futures_are_send() {
    fn assert_send<T: Send>(_: &T) {}
    let r = router(settings("http://x", "http://y"), &[]);
    let p = problem("x");
    let v = MathCoreVerifier;
    assert_send(&mutate_single_problem(&r, &v, &p, MutationMode::NumbersOnly));
    let items = vec![p.clone()];
    assert_send(&generate_group_b(&r, &v, &items, |_, _| {}));
    assert_send(&generate_model_solution(&r, &p));
}

// ---------------------------------------------------------------------------------------------------------------
// Real `hm_math_core` verifier.
// ---------------------------------------------------------------------------------------------------------------

/// Gemini mock returning a fixed original classification and variant (with a substitution check per answer).
async fn real_setup(
    family: &'static str,
    a_params: Value,
    b_params: Value,
    b_solution: Value,
    checks: Value,
    answers: Value,
) -> (MockServer, Router) {
    let g = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(move |_: &Request| {
            gemini_json(&json!({
                "analysis": {"skill": "s", "question_type": "q", "nice_numbers": "n", "plan": "p"},
                "original": {"family": family, "params": a_params},
                "statement_md": "B: Oldja meg az $x^2 - 7x + 12 = 0$ egyenletet!", "solution_md": "-",
                "final_answers": answers, "checks": checks,
                "family_data": {"family": family, "params": b_params, "claimed_solution": b_solution}
            }))
        })
        .mount(&g)
        .await;
    let r = router(settings(&g.uri(), "http://127.0.0.1:9"), &[G]);
    (g, r)
}

#[tokio::test]
async fn real_verifier_accepts_valid_quadratic_variant() {
    let (_g, r) = real_setup(
        "quadratic_eq",
        json!({"a": "1", "b": "-5", "c": "6"}),
        json!({"a": "1", "b": "-7", "c": "12"}),
        json!({"roots": ["3", "4"]}),
        json!([{"relation": "3^2 - 7 \\cdot 3 + 12 = 0", "answer": "x_1"},
               {"relation": "4^2 - 7 \\cdot 4 + 12 = 0", "answer": "x_2"}]),
        json!([{"label": "x_1", "value": "3"}, {"label": "x_2", "value": "4"}]),
    )
    .await;
    let out = mutate_single_problem(
        &r,
        &MathCoreVerifier,
        &problem("ITEM-0"),
        MutationMode::NumbersOnly,
    )
    .await
    .unwrap();
    assert!(out.verified, "{:?}", out.reasons_hu);
    assert_eq!(out.attempts, 1);
}

#[tokio::test]
async fn real_verifier_covers_answers_recomputed_by_the_family() {
    // No checks at all: the quadratic family recomputes both roots, which covers the two final answers.
    let (_g, r) = real_setup(
        "quadratic_eq",
        json!({"a": "1", "b": "-5", "c": "6"}),
        json!({"a": "1", "b": "-7", "c": "12"}),
        json!({"roots": ["3", "4"]}),
        json!([]),
        json!([{"label": "x_1", "value": "3"}, {"label": "x_2", "value": "4"}]),
    )
    .await;
    let out = mutate_single_problem(
        &r,
        &MathCoreVerifier,
        &problem("ITEM-0"),
        MutationMode::NumbersOnly,
    )
    .await
    .unwrap();
    assert!(out.verified, "{:?}", out.reasons_hu);
}

#[tokio::test]
async fn real_verifier_rejects_degenerate_triangle() {
    let (_g, r) = real_setup(
        "triangle",
        json!({"a": "3", "b": "4", "c": "5", "alpha": null, "beta": null, "gamma": null}),
        json!({"a": "2", "b": "3", "c": "9", "alpha": null, "beta": null, "gamma": null}),
        json!({"a": "2", "b": "3", "c": "9", "alpha": "30", "beta": "50", "gamma": "100", "area": null}),
        json!([{"relation": "2 + 3 + 9 = 14", "answer": "k"}]),
        json!([{"label": "k", "value": "14"}]),
    )
    .await;
    let mut p = problem("ITEM-0");
    p.statement_md = "ITEM-0: Egy háromszög oldalai 3, 4 és 5 cm. Mekkora a kerülete?".into();
    let out = mutate_single_problem(&r, &MathCoreVerifier, &p, MutationMode::NumbersOnly)
        .await
        .unwrap();
    assert!(!out.verified);
    assert_eq!(out.attempts, 3, "a family failure is hard: all attempts used");
}

#[tokio::test]
async fn family_change_is_rejected_fed_back_and_retried() {
    let g = MockServer::start().await;
    let n = std::sync::atomic::AtomicUsize::new(0);
    Mock::given(method("POST"))
        .respond_with(move |_: &Request| {
            let k = n.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let family = if k == 0 { "generic" } else { "quadratic_eq" };
            let mut a = variant_answer("ITEM-0", 1, family);
            a["statement_md"] = json!("Anna 3 kosárba összesen 12 almát tesz: $x^2 - 7x + 12 = 0$.");
            gemini_json(&a)
        })
        .mount(&g)
        .await;
    let r = router(settings(&g.uri(), "http://127.0.0.1:9"), &[G]);
    let v = StubVerifier::default();
    let out = mutate_single_problem(&r, &v, &problem("ITEM-0"), MutationMode::StoryAndNumbers)
        .await
        .unwrap();
    assert!(out.verified, "{:?}", out.reasons_hu);
    assert_eq!(out.attempts, 2);
    assert_eq!(out.family.as_deref(), Some("quadratic_eq"));
    let s2 = variant_bodies(&g).await;
    assert_eq!(s2.len(), 2);
    assert!(s2[0].contains("Új szöveges keret") && s2[0].contains("Hungarian first names"));
    assert!(s2[1].contains("family_changed") && s2[1].contains("you returned family `generic`"));
}

#[tokio::test]
async fn persistent_family_change_and_identical_statement_end_amber() {
    let g = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(|_: &Request| {
            let mut a = variant_answer("ITEM-0", 1, "generic");
            a["statement_md"] = json!("ITEM-0: Oldja meg az $x^2 - 5x + 6 = 0$ egyenletet!");
            gemini_json(&a)
        })
        .mount(&g)
        .await;
    let r = router(settings(&g.uri(), "http://127.0.0.1:9"), &[G]);
    let out = mutate_single_problem(
        &r,
        &StubVerifier::default(),
        &problem("ITEM-0"),
        MutationMode::NumbersOnly,
    )
    .await
    .unwrap();
    assert!(!out.verified, "a different family is never green");
    // From attempt 2 on the schema only admits the locked family: the mock's answer is rejected as malformed and
    // the best draft so far ships amber.
    assert_eq!(out.attempts, 2);
    assert!(out.reasons_hu.iter().any(|r| r.contains("más feladattípusba")));
    assert!(
        out.reasons_hu
            .iter()
            .any(|r| r.contains("megegyezik az eredetivel"))
    );
}
