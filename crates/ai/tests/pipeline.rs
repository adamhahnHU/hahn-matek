#![allow(clippy::unwrap_used)]
//! Mutation / Group B / Modellmegoldás pipelines against wiremock with a scripted verifier.

mod common;

use std::collections::VecDeque;
use std::sync::Mutex;

use common::*;
use hm_ai::pipeline::{
    DiagramParams, MathCoreVerifier, MutationMode, ProblemForAi, Verifier, generate_group_b,
    generate_model_solution, mutate_single_problem,
};
use hm_ai::{ProviderKind, Router};
use hm_math_core::verify::{
    DifficultyProfile, FailReason, FamilyInfo, Invariants, MutationCandidate, Verdict,
};
use serde_json::{Value, json};
use wiremock::matchers::method;
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

const G: (ProviderKind, &str) = (ProviderKind::Gemini, "g-key");

/// Scripted verifier: pops verdicts in order (default `Pass`); difficulty score = `params.a`.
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
        vec![FamilyInfo {
            code: "quadratic_eq",
            description_en: "ax^2+bx+c=0; params {a,b,c} integers; claimed_solution {roots: number[]}",
            params_schema: json!({"type": "object", "properties": {"a": {"type": "integer"}, "b": {"type": "integer"},
                "c": {"type": "integer"}}, "required": ["a", "b", "c"]}),
            solution_schema: json!({"type": "object", "properties": {"roots": {"type": "array", "items": {"type": "number"}}},
                "required": ["roots"]}),
        }]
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
    }
}

fn body_text(r: &Request) -> String {
    String::from_utf8_lossy(&r.body).into_owned()
}

/// Gemini mock that answers stage 1 / stage 2 / model solution by looking at the system prompt.
/// Stage 2 echoes the `ITEM-n` marker into the B statement; `ITEM-2` gets a much larger `a` (parity outlier).
fn responder(r: &Request) -> ResponseTemplate {
    let body = body_text(r);
    if body.contains("STRUCTURAL DIDACTIC") {
        return gemini_json(&json!({
            "family": "quadratic_eq", "params": {"a": 1, "b": -5, "c": 6},
            "skill": "másodfokú egyenlet megoldóképlettel", "solution_type": "two distinct integer roots",
            "geometric_constraints": [],
            "claimed_invariants": {"integer_roots": true, "rational_roots": true, "real_solution_count": 2,
                "positive_integer_quantities": false, "special_angles": false}
        }));
    }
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
    let diagrams = if body.contains("Parametric diagram id `fig1`") {
        json!([{"id": "fig1", "spec": {"kind": "triangle", "a": 4}}])
    } else {
        json!([])
    };
    gemini_json(&json!({
        "statement_md": format!("B változat {marker}: Oldja meg az $x^2 - 7x + 12 = 0$ egyenletet!"),
        "solution_md": "$x_1 = 3$, $x_2 = 4$",
        "family": "quadratic_eq",
        "params": {"a": a, "b": -7, "c": 12},
        "claimed_solution": {"roots": [3, 4]},
        "diagram_params": diagrams
    }))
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

async fn stage2_bodies(g: &MockServer) -> Vec<String> {
    g.received_requests()
        .await
        .unwrap_or_default()
        .iter()
        .map(body_text)
        .filter(|b| b.contains("PARAMETER MUTATION"))
        .collect()
}

#[tokio::test]
async fn mutation_passes_on_first_attempt() {
    let (g, r) = setup().await;
    let v = StubVerifier::scripted(vec![Verdict::Pass]);
    let out = mutate_single_problem(&r, &v, &problem("ITEM-0"), MutationMode::NumbersOnly)
        .await
        .unwrap();
    assert!(out.verified);
    assert!(out.reasons_hu.is_empty());
    assert_eq!(out.attempts, 1);
    assert_eq!(out.family.as_deref(), Some("quadratic_eq"));
    assert!(out.statement_md.starts_with("B változat"));
    assert_eq!(request_count(&g).await, 2, "stage 1 + one stage 2");
    let bodies = bodies(&g).await;
    for b in &bodies {
        assert_eq!(b["generationConfig"]["thinkingConfig"]["thinkingLevel"], "MEDIUM");
    }
    let s1 = bodies[0]["systemInstruction"]["parts"][0]["text"]
        .as_str()
        .unwrap();
    assert!(
        s1.contains("`quadratic_eq`: ax^2"),
        "catalogue listed with description_en"
    );
    let s2 = bodies[1]["systemInstruction"]["parts"][0]["text"]
        .as_str()
        .unwrap();
    assert!(s2.contains("Számok cseréje") && s2.contains("\\operatorname{tg}"));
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
    let s2 = stage2_bodies(&g).await;
    assert_eq!(s2.len(), 2);
    assert!(!s2[0].contains("discriminant 13"));
    assert!(
        s2[1].contains("discriminant 13 is not a perfect square"),
        "exact detail_en fed back"
    );
    assert!(s2[1].contains("REJECTED by the deterministic verifier"));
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
    assert_eq!(stage2_bodies(&g).await.len(), 3);
}

#[tokio::test]
async fn unverifiable_stops_immediately() {
    let (g, r) = setup().await;
    let v = StubVerifier::scripted(vec![Verdict::Unverifiable { reasons: vec![] }, Verdict::Pass]);
    let out = mutate_single_problem(&r, &v, &problem("ITEM-0"), MutationMode::NumbersOnly)
        .await
        .unwrap();
    assert!(!out.verified);
    assert_eq!(out.attempts, 1);
    assert_eq!(out.reasons_hu.len(), 1);
    assert!(out.reasons_hu[0].contains("kézi ellenőrzés"));
    assert_eq!(stage2_bodies(&g).await.len(), 1);
}

#[tokio::test]
async fn story_mode_and_diagram_lockstep() {
    let (g, r) = setup().await;
    let v = StubVerifier::default();
    let mut p = problem("ITEM-0");
    p.diagrams = vec![DiagramParams {
        id: "fig1".into(),
        spec: json!({"kind": "triangle", "a": 3}),
    }];
    let out = mutate_single_problem(&r, &v, &p, MutationMode::StoryAndNumbers)
        .await
        .unwrap();
    assert!(out.verified);
    assert_eq!(out.diagrams.len(), 1);
    assert_eq!(out.diagrams[0].id, "fig1");
    assert_eq!(out.diagrams[0].spec["a"], 4);
    let s2 = stage2_bodies(&g).await;
    assert!(s2[0].contains("Új szöveges keret"));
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
// Real `hm_math_core` verifier (expected to fail while math-core's verifier is still a contract stub).
// ---------------------------------------------------------------------------------------------------------------

/// Gemini mock returning a fixed family/params for stage 1 and a fixed B candidate for stage 2.
async fn real_setup(
    family: &'static str,
    a_params: Value,
    b_params: Value,
    b_solution: Value,
) -> (MockServer, Router) {
    let g = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(move |r: &Request| {
            let body = body_text(r);
            if body.contains("STRUCTURAL DIDACTIC") {
                gemini_json(&json!({"family": family, "params": a_params, "skill": "s", "solution_type": "t",
                    "geometric_constraints": [], "claimed_invariants": {"integer_roots": true, "rational_roots": true,
                    "real_solution_count": null, "positive_integer_quantities": false, "special_angles": false}}))
            } else {
                gemini_json(&json!({"statement_md": "B: $x$", "solution_md": "-", "family": family,
                    "params": b_params, "claimed_solution": b_solution, "diagram_params": []}))
            }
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
async fn real_verifier_rejects_degenerate_triangle() {
    let (_g, r) = real_setup(
        "triangle",
        json!({"a": "3", "b": "4", "c": "5", "alpha": null, "beta": null, "gamma": null}),
        json!({"a": "2", "b": "3", "c": "9", "alpha": null, "beta": null, "gamma": null}),
        json!({"a": "2", "b": "3", "c": "9", "alpha": "30", "beta": "50", "gamma": "100", "area": null}),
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
    assert!(!out.verified);
    assert_eq!(out.attempts, 3, "Fail (not Unverifiable) → all attempts used");
}

#[tokio::test]
async fn family_change_is_rejected_fed_back_and_retried() {
    let g = MockServer::start().await;
    let stage2 = std::sync::atomic::AtomicUsize::new(0);
    Mock::given(method("POST"))
        .respond_with(move |r: &Request| {
            let body = body_text(r);
            if body.contains("STRUCTURAL DIDACTIC") {
                return responder(r);
            }
            let n = stage2.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let family = if n == 0 { "linear_eq" } else { "quadratic_eq" };
            gemini_json(&json!({
                "statement_md": "Anna 3 kosárba összesen 12 almát tesz. Hány alma jut egy kosárba?",
                "solution_md": "$12 : 3 = 4$", "family": family, "params": {"a": 1, "b": -7, "c": 12},
                "claimed_solution": {"roots": [3, 4]}, "diagram_params": []
            }))
        })
        .mount(&g)
        .await;
    let r = router(settings(&g.uri(), "http://127.0.0.1:9"), &[G]);
    // The stub verifier would pass everything: only the family check can reject attempt 1.
    let v = StubVerifier::default();
    let out = mutate_single_problem(&r, &v, &problem("ITEM-0"), MutationMode::StoryAndNumbers)
        .await
        .unwrap();
    assert!(out.verified);
    assert_eq!(out.attempts, 2);
    assert_eq!(out.family.as_deref(), Some("quadratic_eq"));
    let s2 = stage2_bodies(&g).await;
    assert_eq!(s2.len(), 2);
    assert!(s2[0].contains("Új szöveges keret") && s2[0].contains("Hungarian first names"));
    assert!(s2[1].contains("family_changed") && s2[1].contains("you returned family `linear_eq`"));
}

#[tokio::test]
async fn persistent_family_change_ends_amber_with_hungarian_reason() {
    let g = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(|r: &Request| {
            if body_text(r).contains("STRUCTURAL DIDACTIC") {
                return responder(r);
            }
            gemini_json(&json!({
                "statement_md": "B: $2x = 6$", "solution_md": "$x = 3$", "family": "linear_eq",
                "params": {"a": 1, "b": -7, "c": 12}, "claimed_solution": {"roots": [3]}, "diagram_params": []
            }))
        })
        .mount(&g)
        .await;
    let r = router(settings(&g.uri(), "http://127.0.0.1:9"), &[G]);
    let v = StubVerifier::default();
    let out = mutate_single_problem(&r, &v, &problem("ITEM-0"), MutationMode::NumbersOnly)
        .await
        .unwrap();
    assert!(!out.verified, "a different family is never green");
    assert_eq!(out.attempts, 3);
    assert!(out.reasons_hu.iter().any(|r| r.contains("más feladattípusba")));
}
