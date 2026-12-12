#![allow(clippy::unwrap_used)]
//! Megoldás készítése (ADR-032) against wiremock: levels, pictures, the vision fallback and the point check.

mod common;

use std::sync::Mutex;

use common::*;
use hm_ai::pipeline::ProblemForAi;
use hm_ai::solution::{HU_PICTURES_NOT_SEEN, ProblemPicture, SolutionBody, SolutionLevel, generate_solution};
use hm_ai::{AiError, ProviderKind};
use serde_json::{Value, json};
use wiremock::matchers::method;
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

const G: (ProviderKind, &str) = (ProviderKind::Gemini, "g-key");
const D: (ProviderKind, &str) = (ProviderKind::OpenAiCompatible, "d-key");

fn problem() -> ProblemForAi {
    ProblemForAi {
        statement_md: "Az ábrán látható derékszögű háromszögben számítsa ki az $x$ oldal hosszát!\n\n\
                       ![ábra](asset:fig-1)\n\na) Mekkora $x$?\nb) Mekkora a háromszög területe?"
            .into(),
        solution_md: Some("RÉGI MEGOLDÁS".into()),
        evfolyam: 10,
        temakor_fo: "geometria".into(),
        temakor_al: None,
        nehezseg: 2,
        points: Some(5),
        diagrams: Vec::new(),
        has_static_figure: true,
        static_diagrams: Vec::new(),
        answer_spaces: Vec::new(),
    }
}

fn picture() -> ProblemPicture {
    ProblemPicture {
        id: "fig-1".into(),
        png: b"\x89PNG\r\n\x1a\nfake".to_vec(),
    }
}

/// Answers in order (the last one repeats).
struct Script(Mutex<Vec<Value>>, fn(&str) -> ResponseTemplate);

impl Respond for Script {
    fn respond(&self, _: &Request) -> ResponseTemplate {
        let mut q = self.0.lock().unwrap();
        let v = if q.len() > 1 { q.remove(0) } else { q[0].clone() };
        (self.1)(&v.to_string())
    }
}

async fn server(answers: Vec<Value>, reply: fn(&str) -> ResponseTemplate) -> MockServer {
    let s = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(Script(Mutex::new(answers), reply))
        .mount(&s)
        .await;
    s
}

fn guide_answer(rows_b: &[u32]) -> Value {
    json!({
        "figure_reading": "asset:fig-1: befogók 6 cm és 8 cm, derékszög C-nél",
        "notes_md": [],
        "parts": [
            {"label": "a)", "total_points": 3, "solutions": [{"title": null, "remarks_md": ["Számolási hiba esetén a további pontok járnak."], "rows": [
                {"content_md": "Pitagorasz-tétel: $x^2 = 6^2 + 8^2$", "points": 1, "points_text": "1 pont", "note_md": null},
                {"content_md": "$x = 10$ (cm)", "points": 2, "points_text": "2 pont", "note_md": "Mértékegység nélkül is jár."}
            ]}]},
            {"label": "b)", "total_points": 2, "solutions": [{"title": null, "remarks_md": [], "rows":
                rows_b.iter().map(|p| json!({"content_md": "$T = \\frac{6 \\cdot 8}{2} = 24$", "points": p,
                    "points_text": format!("{p} pont"), "note_md": null})).collect::<Vec<_>>()
            }]}
        ]
    })
}

#[tokio::test]
async fn pictures_go_to_the_model_with_their_labels() {
    let g = server(vec![guide_answer(&[2])], gemini_text).await;
    let r = router(settings(&g.uri(), "http://127.0.0.1:9"), &[G]);
    let out = generate_solution(&r, &problem(), &[picture()], SolutionLevel::Grading)
        .await
        .unwrap();
    assert!(out.notes_hu.is_empty(), "{:?}", out.notes_hu);
    assert!(out.figure_reading.contains("6 cm"));
    let SolutionBody::Grading(guide) = out.body else {
        panic!("level")
    };
    assert_eq!(guide.total_points(), 5);
    assert_eq!(guide.parts[0].label.as_deref(), Some("a)"));
    assert_eq!(
        guide.parts[0].solutions[0].rows[1].note_md.as_deref(),
        Some("Mértékegység nélkül is jár.")
    );

    let b = &bodies(&g).await[0];
    let parts = b["contents"][0]["parts"].as_array().unwrap();
    let texts: Vec<&str> = parts.iter().filter_map(|p| p["text"].as_str()).collect();
    assert!(texts.contains(&"PICTURE asset:fig-1"), "{texts:?}");
    assert!(parts.iter().any(|p| p["inlineData"]["mimeType"] == "image/png"));
    // The solution being replaced never reaches the model.
    assert!(!b.to_string().contains("RÉGI MEGOLDÁS"));
    let sys = b["systemInstruction"]["parts"][0]["text"].as_str().unwrap();
    assert!(sys.contains("javítási-értékelési útmutató"));
    assert_eq!(b["generationConfig"]["thinkingConfig"]["thinkingLevel"], "HIGH");
}

#[tokio::test]
async fn without_a_vision_model_the_task_is_solved_from_text_and_the_teacher_is_told() {
    // Reasoning primary (Gemini) has no key; the DeepSeek fallback is text-only.
    let d = server(
        vec![json!({"figure_reading": "pictures not available", "answers": [
            {"part": "a)", "result_md": "$x = 10$ cm", "points": 3},
            {"part": "b)", "result_md": "$T = 24 \\text{ cm}^2$", "points": 2}
        ]})],
        openai_text,
    )
    .await;
    let r = router(settings("http://127.0.0.1:9", &d.uri()), &[D]);
    let out = generate_solution(&r, &problem(), &[picture()], SolutionLevel::Brief)
        .await
        .unwrap();
    assert_eq!(out.notes_hu, vec![HU_PICTURES_NOT_SEEN.to_string()]);
    let SolutionBody::Brief(answers) = out.body else {
        panic!("level")
    };
    assert_eq!(answers.len(), 2);
    assert_eq!(answers[0].points, Some(3));
    let b = bodies(&d).await;
    assert_eq!(b.len(), 1);
    let sent = b[0].to_string();
    assert!(sent.contains("cannot be shown to you"));
    assert!(!sent.contains("image_url"));
}

#[tokio::test]
async fn a_guide_whose_points_do_not_add_up_is_corrected_once() {
    // First answer: b) rows give 3 → total 6 ≠ 5; second answer is right.
    let g = server(vec![guide_answer(&[1, 2]), guide_answer(&[2])], gemini_text).await;
    let r = router(settings(&g.uri(), "http://127.0.0.1:9"), &[G]);
    let out = generate_solution(&r, &problem(), &[], SolutionLevel::Grading)
        .await
        .unwrap();
    assert!(out.notes_hu.is_empty(), "{:?}", out.notes_hu);
    let b = bodies(&g).await;
    assert_eq!(b.len(), 2);
    assert!(b[1].to_string().contains("REJECTED by our point check"));

    // Still wrong after the correction: kept, with a note.
    let g = server(vec![guide_answer(&[1, 2])], gemini_text).await;
    let r = router(settings(&g.uri(), "http://127.0.0.1:9"), &[G]);
    let out = generate_solution(&r, &problem(), &[], SolutionLevel::Grading)
        .await
        .unwrap();
    assert_eq!(out.notes_hu.len(), 1);
    assert!(
        out.notes_hu[0].contains("6 pont") && out.notes_hu[0].contains("5 pont"),
        "{:?}",
        out.notes_hu
    );
}

#[tokio::test]
async fn detailed_level_has_the_four_sections_and_bad_answers_fail() {
    let g = server(
        vec![
            json!({"figure_reading": "", "domain_md": null, "theorems_md": "Pitagorasz-tétel",
            "steps_md": "1. $x^2 = 100$", "answer_md": "**$x = 10$ cm**"}),
        ],
        gemini_text,
    )
    .await;
    let r = router(settings(&g.uri(), "http://127.0.0.1:9"), &[G]);
    let out = generate_solution(&r, &problem(), &[], SolutionLevel::Detailed)
        .await
        .unwrap();
    let SolutionBody::Detailed(sol) = out.body else {
        panic!("level")
    };
    assert_eq!(sol.domain_md, None);
    assert!(sol.theorems_md.contains("Pitagorasz"));

    let g = server(vec![json!({"figure_reading": "", "answers": []})], gemini_text).await;
    let r = router(settings(&g.uri(), "http://127.0.0.1:9"), &[G]);
    let err = generate_solution(&r, &problem(), &[], SolutionLevel::Brief)
        .await
        .unwrap_err();
    assert_eq!(err, AiError::BadResponse);
}

#[test]
fn solution_future_is_send() {
    fn assert_send<T: Send>(_: &T) {}
    let r = router(settings("http://x", "http://y"), &[]);
    let p = problem();
    assert_send(&generate_solution(&r, &p, &[], SolutionLevel::Brief));
}
