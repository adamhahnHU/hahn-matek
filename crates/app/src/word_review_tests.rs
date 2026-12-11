//! Unit tests of the Word import AI review (`word_review.rs`, ADR-029). The AI is a wiremock Gemini endpoint.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;

use hm_ai::settings::{AiSettings, TierConfig};
use hm_ai::{MemoryStore, ProviderKind, Router};
use hm_store::model::Figure;
use serde_json::{Value, json};
use wiremock::matchers::method;
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::*;

fn router(base: &str, with_key: bool) -> Router {
    let tier = TierConfig {
        provider: ProviderKind::Gemini,
        base_url: base.to_string(),
        model: "gemini-4-hydrogen".into(),
        timeout_secs: 5,
    };
    let settings = AiSettings {
        fast: tier.clone(),
        reasoning: tier,
        allow_fallback: false,
        ..AiSettings::default()
    };
    let keys: &[(ProviderKind, &str)] = if with_key {
        &[(ProviderKind::Gemini, "g-key")]
    } else {
        &[]
    };
    Router::new(settings, Arc::new(MemoryStore::with_keys(keys)))
}

fn gemini_plan(plan: &Value) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(json!({
        "candidates": [{"content": {"role": "model", "parts": [{"text": plan.to_string()}]}, "finishReason": "STOP"}],
        "usageMetadata": {"promptTokenCount": 900, "candidatesTokenCount": 60, "thoughtsTokenCount": 20}
    }))
}

fn plan(v: Value) -> Value {
    let mut base = json!({"merges": [], "splits": [], "attach_figures": [], "subparts": [], "duplicates": [],
        "figures": [], "math_spans": []});
    for (k, x) in v.as_object().unwrap() {
        base[k] = x.clone();
    }
    base
}

fn staged(label: &str, md: &str) -> StagedProblem {
    StagedProblem {
        label: label.into(),
        content_doc: from_markdown_math(md).doc,
        ..empty_problem()
    }
}

fn result(problems: Vec<StagedProblem>) -> WordImportResult {
    WordImportResult {
        file_name: "12. Sorozatok összefoglalás.docx".into(),
        problems,
        warnings_hu: Vec::new(),
        review: None,
    }
}

fn text(p: &StagedProblem) -> String {
    plain_text(&p.content_doc)
}

fn assets() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

/// The shape of *12. Sorozatok összefoglalás*: sub-part and continuation split off as problems of their own.
fn sorozatok() -> Vec<StagedProblem> {
    vec![
        staged(
            "1/050528/3.)",
            "Egy mértani sorozat második tagja $6$, ötödik tagja $48$. Mennyi a sorozat hányadosa?",
        ),
        staged("b)", "b) Mennyi a sorozat első öt tagjának összege?"),
        staged("", "és mennyi a hatodik tag, ha a sorozatot folytatjuk?"),
        staged(
            "2/060509/5.)",
            "Egy számtani sorozat első tagja $3$, különbsége $4$. Mennyi a tizedik tag?",
        ),
        staged(
            "3/070508/11.)",
            "Egy derékszögű háromszög befogói $3$ és $4$ cm hosszúak. Mekkora az átfogó?",
        ),
        staged(
            "4/080506/2.)",
            "Hány olyan háromjegyű szám van, amelynek minden számjegye páratlan?",
        ),
    ]
}

#[tokio::test]
async fn clean_import_makes_no_ai_call() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(gemini_plan(&plan(json!({}))))
        .expect(0)
        .mount(&server)
        .await;
    let mut r = result(vec![
        staged("1.", "Oldd meg a valós számok halmazán: $x^2 - 5x + 6 = 0$!"),
        staged(
            "2.",
            "Egy számtani sorozat első tagja $3$, különbsége $4$. Mennyi a tizedik tag?",
        ),
        staged(
            "3.",
            "Ábrázold a függvényt!\n\na) $f(x) = 2x - 1$\nb) $g(x) = x^2$",
        ),
    ]);
    let before = r.problems.clone();
    review(&router(&server.uri(), true), assets().path(), &mut r).await;
    let rv = r.review.unwrap();
    assert_eq!(rv.status, WordReviewStatus::Clean);
    assert_eq!(rv.ai_calls, 0);
    assert!(rv.notes_hu.is_empty());
    assert_eq!(r.problems, before);
}

#[tokio::test]
async fn sorozatok_pieces_are_merged_and_only_the_window_is_sent() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(gemini_plan(&plan(json!({
            "merges": [{"first": 0, "last": 2}],
            "duplicates": [{"a": 0, "b": 3, "reason": "teszt"}]
        }))))
        .expect(1)
        .mount(&server)
        .await;
    let mut r = result(sorozatok());
    review(&router(&server.uri(), true), assets().path(), &mut r).await;

    let rv = r.review.unwrap();
    assert_eq!(rv.status, WordReviewStatus::Reviewed, "{:?}", rv.notes_hu);
    assert_eq!(rv.ai_calls, 1);
    assert_eq!(r.problems.len(), 4);
    let merged = &r.problems[0];
    assert_eq!(merged.label, "1/050528/3.)");
    let t = text(merged);
    assert!(
        t.contains("hányadosa") && t.contains("öt tagjának") && t.contains("hatodik"),
        "{t}"
    );
    assert!(
        merged
            .review_hu
            .iter()
            .any(|n| n.contains("3 szétszakadt részből"))
    );
    assert!(
        rv.notes_hu
            .iter()
            .any(|n| n == "A mesterséges intelligencia összevont 3 szétszakadt részt 1 feladattá.")
    );
    // The model's duplicate pair (original 0 ~ 3) lands on the later problem with the new numbering.
    assert!(
        r.problems[1]
            .warnings_hu
            .iter()
            .any(|w| w.contains("1/050528/3.)"))
    );

    // Only the suspicious window (#0..#3) travelled; the clean tail did not.
    let reqs = server.received_requests().await.unwrap();
    let body = String::from_utf8_lossy(&reqs[0].body);
    assert!(body.contains("#1 label"), "{body}");
    assert!(!body.contains("#5 label"));
    assert!(!body.contains("4/080506/2.)"));
}

#[tokio::test]
async fn invalid_plan_keeps_the_coded_result() {
    let server = MockServer::start().await;
    // #5 was never sent: the whole plan is rejected.
    Mock::given(method("POST"))
        .respond_with(gemini_plan(&plan(json!({"merges": [{"first": 2, "last": 5}]}))))
        .mount(&server)
        .await;
    let mut r = result(sorozatok());
    let before = r.problems.clone();
    review(&router(&server.uri(), true), assets().path(), &mut r).await;
    let rv = r.review.unwrap();
    assert_eq!(rv.status, WordReviewStatus::Rejected);
    assert_eq!(r.problems, before);
    assert!(rv.notes_hu.iter().any(|n| n.contains("nem volt biztonságosan")));
}

#[tokio::test]
async fn ai_failure_keeps_the_coded_result_with_the_error_code() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(500))
        .mount(&server)
        .await;
    let mut r = result(sorozatok());
    let before = r.problems.clone();
    review(&router(&server.uri(), true), assets().path(), &mut r).await;
    let rv = r.review.unwrap();
    assert_eq!(rv.status, WordReviewStatus::Failed);
    assert_eq!(rv.error, Some(CommandError::AiServer));
    assert_eq!(r.problems, before);
}

#[tokio::test]
async fn without_ai_duplicates_are_still_flagged_and_nothing_is_sent() {
    let text = "Egy számtani sorozat első tagja $3$, különbsége $4$. Számítsd ki a sorozat első húsz tagjának összegét!";
    let mut r = result(vec![
        staged("1.", text),
        staged("2.", "Egy kocka éle $5$ cm. Mekkora a felszíne és a térfogata?"),
        staged("3.", text),
    ]);
    // No key: the router is never asked (an unreachable base URL would fail loudly otherwise).
    review(&router("http://127.0.0.1:9", false), assets().path(), &mut r).await;
    let rv = r.review.unwrap();
    assert_eq!(rv.status, WordReviewStatus::SkippedNoAi);
    assert_eq!(rv.ai_calls, 0);
    assert!(
        r.problems[2]
            .warnings_hu
            .iter()
            .any(|w| w.contains("a(z) 1. feladatra"))
    );
    assert!(r.problems[0].warnings_hu.is_empty());
    assert!(rv.notes_hu.iter().any(|n| n.contains("nincs beállítva")));
}

#[tokio::test]
async fn detached_figure_is_merged_classified_and_plain_math_converted() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(gemini_plan(&plan(json!({
            "merges": [{"first": 0, "last": 1}],
            "figures": [{"figure": "f1", "verdict": "native", "kind": "number_line"}],
            "math_spans": [{"problem": 2, "block": 0, "text": "x^2 = 9"}]
        }))))
        .mount(&server)
        .await;
    let mut figure_only = staged("", "");
    figure_only.content_doc = json!({"type": "doc", "content": [{"type": "figure", "attrs": {"ref": "f1"}}]});
    figure_only.diagrams = vec![Figure::Asset {
        id: "f1".into(),
        path: "import/x.png".into(),
        mime: "image/png".into(),
        alt_hu: Some("számegyenes".into()),
        width_mm: None,
    }];
    let mut r = result(vec![
        staged(
            "1.",
            "Az ábrán egy számegyenes látható. Olvasd le, melyik intervallumot jelöltük!",
        ),
        figure_only,
        staged("2.", "Oldd meg a valós számok halmazán: x^2 = 9"),
    ]);
    review(&router(&server.uri(), true), assets().path(), &mut r).await;
    let rv = r.review.unwrap();
    assert_eq!(rv.status, WordReviewStatus::Reviewed, "{:?}", rv.notes_hu);
    assert_eq!(r.problems.len(), 2);
    let p0 = &r.problems[0];
    assert_eq!(p0.diagrams.len(), 1);
    assert_eq!(
        p0.figure_hints,
        vec![FigureHint {
            figure_id: "f1".into(),
            native_kind: "number_line".into()
        }]
    );
    let doc = r.problems[1].content_doc.to_string();
    assert!(doc.contains("mathInline"), "{doc}");
    assert!(!text(&r.problems[1]).contains("x^2"));
    assert!(rv.notes_hu.iter().any(|n| n.contains("képletté")));
}

#[test]
fn split_moves_figures_and_reads_the_new_label() {
    let mut p = staged(
        "3/050528/7.)",
        "Egy sorozat első tagja $2$.\n\n**4/050528/9.)** Egy háromszög oldalai $3$, $4$ és $5$.",
    );
    if let Some(c) = content_mut(&mut p) {
        c.push(json!({"type": "figure", "attrs": {"ref": "f2"}}));
    }
    p.diagrams = vec![Figure::Asset {
        id: "f2".into(),
        path: "import/y.png".into(),
        mime: "image/png".into(),
        alt_hu: None,
        width_mm: None,
    }];
    let (a, b) = split(p, 1);
    assert!(a.diagrams.is_empty());
    assert_eq!(b.diagrams.len(), 1);
    assert_eq!(b.label, "4/050528/9.)");
}

#[test]
fn relist_turns_subpart_paragraphs_into_a_list_without_losing_text() {
    let mut p = staged("1.", "Számítsd ki!");
    if let Some(c) = content_mut(&mut p) {
        // Two shapes the coded parser leaves behind: a one-item list and a plain `b)` paragraph.
        c.extend(blocks(&from_markdown_math("a) $2^{10}$").doc).iter().cloned());
        c.push(
            json!({"type": "paragraph", "content": [{"type": "text", "text": "b) "},
            {"type": "mathInline", "attrs": {"latex": "3^4"}}]}),
        );
    }
    let before = fingerprint(std::iter::once(&p.content_doc));
    let n = blocks(&p.content_doc).len();
    assert!(relist(&mut p), "{}", p.content_doc);
    assert!(blocks(&p.content_doc).len() < n);
    assert_eq!(fingerprint(std::iter::once(&p.content_doc)), before);
}

#[test]
fn relisting_is_refused_when_the_round_trip_would_lose_formatting() {
    let para = |text: &str, marks: Value| json!({"type": "paragraph", "content": [{"type": "text", "text": text, "marks": marks}]});
    let mut p = staged("1.", "x");
    p.content_doc = json!({"type": "doc", "content": [
        para("a) Az első rész", json!([{"type": "underline"}])),
        para("b) A második rész", json!([])),
    ]});
    let before = p.content_doc.clone();
    assert!(!relist(&mut p));
    assert_eq!(p.content_doc, before);
    // Without the underline the same paragraphs become a list.
    let mut q = staged("1.", "x");
    q.content_doc = json!({"type": "doc", "content": [
        para("a) Az első rész", json!([])),
        para("b) A második rész", json!([])),
    ]});
    assert!(relist(&mut q), "{:#}", q.content_doc);
}
