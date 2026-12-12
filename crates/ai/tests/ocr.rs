#![allow(clippy::unwrap_used)]
//! Vision OCR (Task::Ocr, Tier 1) against wiremock.

mod common;

use common::*;
use hm_ai::ocr::run_ocr;
use hm_ai::{AiError, ProviderKind};
use serde_json::json;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer};

const G: (ProviderKind, &str) = (ProviderKind::Gemini, "g-key");

fn answer() -> serde_json::Value {
    json!({
        "statement_markdown_math": "Számolja ki: $3.5 \\cdot 2$.",
        "detected_diagrams": [{"bbox_norm": [0.1, 0.2, 0.5, 0.6]}],
        "suggested": {"evfolyam": 11, "szint": null, "temakor_fo": "geometria", "temakor_al": null,
                      "nehezseg": 3, "tipus": null, "source_ref": "84/3", "source_hint": "Sokszínű 11."},
        "confidence": 0.8
    })
}

#[tokio::test]
async fn ocr_sends_image_hint_and_source_names_with_thinking_low_and_parses_the_draft() {
    let g = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(GEMINI_PATH))
        .respond_with(gemini_json(&answer()))
        .mount(&g)
        .await;
    let router = router(settings(&g.uri(), "http://127.0.0.1:1"), &[G]);
    let draft = run_ocr(
        &router,
        vec![0x89, b'P', b'N', b'G'],
        Some("Sokszínű 11. 84/3"),
        &["Sokszínű matematika 11.".to_string()],
    )
    .await
    .unwrap();
    assert_eq!(draft.detected_diagrams.len(), 1);
    assert_eq!(draft.suggested.source_ref.as_deref(), Some("84/3"));
    assert_eq!(draft.suggested.evfolyam, Some(11));
    assert!((draft.confidence - 0.8).abs() < 1e-6);

    let body = bodies(&g).await.remove(0);
    assert_eq!(body["generationConfig"]["thinkingConfig"]["thinkingLevel"], "LOW");
    let text = body.to_string();
    assert!(text.contains("image/png"));
    assert!(text.contains("Sokszínű matematika 11."));
    assert!(text.contains("84/3"));
    assert!(
        text.contains("detected_diagrams"),
        "strict schema is part of the request"
    );
}

#[tokio::test]
async fn ocr_without_key_or_with_unusable_answer_reports_stable_errors() {
    let g = MockServer::start().await;
    let router_no_key = router(settings(&g.uri(), "http://127.0.0.1:1"), &[]);
    assert_eq!(
        run_ocr(&router_no_key, vec![1], None, &[]).await.unwrap_err(),
        AiError::KeyMissing
    );
    assert_eq!(request_count(&g).await, 0);

    Mock::given(method("POST"))
        .and(path(GEMINI_PATH))
        .respond_with(gemini_text("this is not json"))
        .mount(&g)
        .await;
    let router = router(settings(&g.uri(), "http://127.0.0.1:1"), &[G]);
    assert_eq!(
        run_ocr(&router, vec![1], None, &[]).await.unwrap_err(),
        AiError::BadResponse
    );
}

// ------------------------------------------------------------------ figure redraw („Ábra fotóról”)

async fn mount_answers(g: &MockServer, answers: &[serde_json::Value]) {
    for a in answers {
        Mock::given(method("POST"))
            .and(path(GEMINI_PATH))
            .respond_with(gemini_json(a))
            .up_to_n_times(1)
            .mount(g)
            .await;
    }
}

fn triangle_spec() -> serde_json::Value {
    let mut v = serde_json::to_value(hm_diagrams::default_spec("triangle").unwrap()).unwrap();
    v.as_object_mut().unwrap().remove("kind");
    v["side_labels"] = json!(["a", "b", "c = 2.5 cm"]);
    v
}

#[tokio::test]
async fn redraw_classifies_fills_the_kind_with_its_type_reference_and_repairs_once() {
    use hm_ai::figure_redraw::{Redraw, redraw_figure};
    let g = MockServer::start().await;
    mount_answers(
        &g,
        &[
            json!({"kind": "triangle", "description": "A right triangle ABC, hypotenuse c = 2.5 cm."}),
            json!({"spec_json": "{\"sides\": \"nope\"}"}),
            json!({"spec_json": triangle_spec().to_string()}),
        ],
    )
    .await;
    let router = router(settings(&g.uri(), "http://127.0.0.1:1"), &[G]);
    let Redraw::Figure(spec) = redraw_figure(&router, vec![0x89, b'P']).await.unwrap() else {
        panic!("figure expected");
    };
    let hm_diagrams::DiagramSpec::Triangle(t) = *spec else {
        panic!("triangle expected");
    };
    assert_eq!(t.side_labels[2], "c = 2,5 cm", "Hungarian decimal comma");

    let bodies = bodies(&g).await;
    assert_eq!(bodies.len(), 3);
    assert_eq!(
        bodies[0]["generationConfig"]["thinkingConfig"]["thinkingLevel"],
        "LOW"
    );
    assert!(bodies[0].to_string().contains("image/png"));
    let fill = bodies[1].to_string();
    assert!(fill.contains("TriangleTemplate"), "type reference sent");
    assert!(fill.contains("hypotenuse c = 2.5 cm"), "description passed on");
    assert_eq!(
        bodies[1]["generationConfig"]["thinkingConfig"]["thinkingLevel"],
        "MEDIUM"
    );
    assert!(
        bodies[2].to_string().contains("It was rejected"),
        "repair names the error"
    );
}

#[tokio::test]
async fn redraw_of_an_unknown_drawing_or_a_twice_bad_answer() {
    use hm_ai::figure_redraw::{Redraw, redraw_figure};
    let g = MockServer::start().await;
    mount_answers(&g, &[json!({"kind": "none", "description": "a map"})]).await;
    let r = router(settings(&g.uri(), "http://127.0.0.1:1"), &[G]);
    assert_eq!(redraw_figure(&r, vec![1]).await.unwrap(), Redraw::NotDrawable);
    assert_eq!(request_count(&g).await, 1);

    let g = MockServer::start().await;
    mount_answers(
        &g,
        &[
            json!({"kind": "venn", "description": "two sets"}),
            json!({"spec_json": "{}"}),
            json!({"spec_json": "{\"sets\": 2}"}),
            json!({"spec_json": "{\"set_labels\": 7}"}),
        ],
    )
    .await;
    let r = router(settings(&g.uri(), "http://127.0.0.1:1"), &[G]);
    assert_eq!(
        redraw_figure(&r, vec![1]).await.unwrap_err(),
        AiError::BadResponse
    );
}
