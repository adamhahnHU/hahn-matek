#![allow(clippy::unwrap_used)]
//! AI Feladatsor Összeállító loop (Addendum C) against wiremock with an in-memory bank.

mod common;

use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use common::*;
use hm_ai::ProviderKind;
use hm_ai::composer::{
    BankSearch, BankSearchError, CandidateSummary, ComposeInput, ComposePreset, ComposerError, DocumentType,
    MAX_TOOL_ROUNDS, SearchBankArgs, compose,
};
use serde_json::{Value, json};
use wiremock::matchers::method;
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

const G: (ProviderKind, &str) = (ProviderKind::Gemini, "g-key");

fn cand(id: i32, evfolyam: u8, temakor: &str, nehezseg: u8, kind: &str) -> CandidateSummary {
    CandidateSummary {
        id,
        evfolyam,
        szint: "kozepszint".into(),
        temakor_fo: temakor.into(),
        temakor_al: None,
        nehezseg,
        tipus: "gyakorlo".into(),
        source: None,
        source_kind: Some(kind.into()),
        exam_year: None,
        exam_part: None,
        points: Some(3),
        statement: format!("Feladat {id}: {}", "hosszú szöveg ".repeat(40)),
    }
}

/// Grade 9 has no geometry; grade 10 has three geometry problems.
#[derive(Default)]
struct MemBank {
    calls: Mutex<Vec<SearchBankArgs>>,
}

impl BankSearch for MemBank {
    fn search(&self, args: &SearchBankArgs) -> Result<Vec<CandidateSummary>, BankSearchError> {
        self.calls.lock().unwrap().push(args.clone());
        let all = vec![
            cand(11, 10, "geometria", 3, "textbook"),
            cand(12, 10, "geometria", 1, "textbook"),
            cand(13, 10, "geometria", 2, "own"),
            cand(21, 9, "szamelmelet_algebra", 1, "own"),
        ];
        Ok(all
            .into_iter()
            .filter(|c| args.evfolyam.is_none_or(|e| e == c.evfolyam))
            .filter(|c| args.temakor_fo.as_deref().is_none_or(|t| t == c.temakor_fo))
            .filter(|c| {
                args.source_kind
                    .as_deref()
                    .is_none_or(|k| Some(k) == c.source_kind.as_deref())
            })
            .take(args.limit)
            .collect())
    }
}

fn final_answer(selected: &[i64], backup: &[i64], note: &str) -> ResponseTemplate {
    gemini_json(&json!({
        "suggested_title": "Geometria – gyakorló",
        "document_type": "gyakorlo",
        "selected_ids": selected,
        "backup_pool_ids": backup,
        "note_hu": note
    }))
}

/// Answers the n-th request with the n-th template (the last one repeats).
async fn scripted(script: Vec<ResponseTemplate>) -> MockServer {
    let g = MockServer::start().await;
    let n = AtomicUsize::new(0);
    Mock::given(method("POST"))
        .respond_with(move |_: &Request| {
            let i = n.fetch_add(1, Ordering::SeqCst).min(script.len() - 1);
            script[i].clone()
        })
        .mount(&g)
        .await;
    g
}

fn input(text: &str) -> ComposeInput {
    ComposeInput {
        request_hu: text.into(),
        preset: Some(ComposePreset::OraiGyakorlo),
    }
}

fn texts(body: &Value) -> String {
    body["contents"].to_string()
}

#[tokio::test]
async fn relaxes_grade_when_first_search_is_empty() {
    let g = scripted(vec![
        gemini_function_call(
            "search_bank",
            json!({"evfolyam": 9, "temakor_fo": "geometria", "limit": 20}),
            "S1",
        ),
        gemini_function_call(
            "search_bank",
            json!({"evfolyam": 10, "temakor_fo": "geometria", "limit": 20}),
            "S2",
        ),
        final_answer(
            &[11, 12],
            &[13],
            "9. évfolyamos geometria nincs a bankban, ezért 10. évfolyamos feladatokból válogattam.",
        ),
    ])
    .await;
    let r = router(settings(&g.uri(), "http://127.0.0.1:9"), &[G]);
    let bank = MemBank::default();
    let out = compose(&r, &bank, &input("Gyakorló 9-eseknek geometriából"))
        .await
        .unwrap();
    assert_eq!(out.selected_ids, vec![12, 11], "easiest first");
    assert_eq!(out.backup_pool_ids, vec![13]);
    assert_eq!(out.document_type, DocumentType::Gyakorlo);
    assert!(out.note_hu.contains("10. évfolyamos"));
    assert_eq!(out.tool_rounds, 2);
    {
        let calls = bank.calls.lock().unwrap();
        assert_eq!((calls[0].evfolyam, calls[1].evfolyam), (Some(9), Some(10)));
    }

    let bodies = bodies(&g).await;
    assert_eq!(bodies.len(), 3);
    let sys = bodies[0]["systemInstruction"]["parts"][0]["text"]
        .as_str()
        .unwrap();
    assert!(sys.contains("valoszinuseg_statisztika") && sys.contains("relax exactly ONE filter"));
    assert!(texts(&bodies[0]).contains("Órai gyakorló"));
    for b in &bodies {
        assert_eq!(b["generationConfig"]["thinkingConfig"]["thinkingLevel"], "MEDIUM");
    }
    // Round 2 carries the empty result + relaxation hint; round 3 echoes both signatures.
    assert!(texts(&bodies[1]).contains("Relax exactly ONE filter"));
    let t3 = texts(&bodies[2]);
    assert!(t3.contains("\"thoughtSignature\":\"S1\"") && t3.contains("\"thoughtSignature\":\"S2\""));
    // Statement previews are truncated (~200 chars).
    let resp = &bodies[2]["contents"][4]["parts"][0]["functionResponse"]["response"];
    assert_eq!(resp["count"], 3);
    assert!(resp["problems"][0]["statement"].as_str().unwrap().chars().count() <= 200);
}

#[tokio::test]
async fn fabricated_id_gets_one_correction_then_is_dropped() {
    let g = scripted(vec![
        gemini_function_call("search_bank", json!({"evfolyam": 10, "limit": 10}), "S1"),
        final_answer(&[11, 999], &[13, 777], "Válogatás."),
        final_answer(&[11, 999], &[13], "Válogatás."),
    ])
    .await;
    let r = router(settings(&g.uri(), "http://127.0.0.1:9"), &[G]);
    let out = compose(&r, &MemBank::default(), &input("x")).await.unwrap();
    assert_eq!(out.selected_ids, vec![11], "unknown id never reaches the sheet");
    assert_eq!(out.backup_pool_ids, vec![13]);
    let bodies = bodies(&g).await;
    assert_eq!(bodies.len(), 3, "exactly one corrective retry");
    let t = texts(&bodies[2]);
    assert!(t.contains("never returned by search_bank") && t.contains("999") && t.contains("777"));
}

#[tokio::test]
async fn fabricated_ids_only_is_no_match() {
    let g = scripted(vec![
        gemini_function_call("search_bank", json!({"evfolyam": 10, "limit": 10}), "S1"),
        final_answer(&[500], &[], "Válogatás."),
    ])
    .await;
    let r = router(settings(&g.uri(), "http://127.0.0.1:9"), &[G]);
    let err = compose(&r, &MemBank::default(), &input("x")).await.unwrap_err();
    assert_eq!(err, ComposerError::NoMatch);
}

#[tokio::test]
async fn answer_without_any_search_is_rejected() {
    let g = scripted(vec![final_answer(&[11], &[], "Válogatás.")]).await;
    let r = router(settings(&g.uri(), "http://127.0.0.1:9"), &[G]);
    let err = compose(&r, &MemBank::default(), &input("x")).await.unwrap_err();
    assert_eq!(
        err,
        ComposerError::NoMatch,
        "ids not returned by a tool in this session are fabrication"
    );
}

#[tokio::test]
async fn more_than_three_tool_rounds_stop_cleanly() {
    let g = scripted(vec![gemini_function_call(
        "search_bank",
        json!({"limit": 5}),
        "S",
    )])
    .await;
    let r = router(settings(&g.uri(), "http://127.0.0.1:9"), &[G]);
    let bank = MemBank::default();
    let err = compose(&r, &bank, &input("x")).await.unwrap_err();
    assert_eq!(err, ComposerError::RoundLimit);
    let bodies = bodies(&g).await;
    assert_eq!(
        bodies.len(),
        usize::from(MAX_TOOL_ROUNDS) + 1,
        "3 tool rounds + 1 forced answer"
    );
    assert_eq!(bank.calls.lock().unwrap().len(), 3);
    assert_eq!(bodies[3]["toolConfig"]["functionCallingConfig"]["mode"], "NONE");
    assert!(texts(&bodies[3]).contains("search budget is used up"));
}

#[tokio::test]
async fn invalid_final_json_gets_one_repair() {
    let g = scripted(vec![
        gemini_function_call("search_bank", json!({"limit": 5}), "S"),
        gemini_text("Íme a feladatsor!"),
        final_answer(&[21], &[], "Kész."),
    ])
    .await;
    let r = router(settings(&g.uri(), "http://127.0.0.1:9"), &[G]);
    let out = compose(&r, &MemBank::default(), &input("x")).await.unwrap();
    assert_eq!(out.selected_ids, vec![21]);
    assert!(texts(&bodies(&g).await[2]).contains("did not match the required JSON format"));
}

#[tokio::test]
async fn invalid_tool_arguments_are_reported_to_the_model() {
    let g = scripted(vec![
        gemini_function_call(
            "search_bank",
            json!({"temakor_fo": "trigonometria", "limit": 5}),
            "S",
        ),
        gemini_function_call("search_bank", json!({"temakor_fo": "geometria", "limit": 5}), "S"),
        final_answer(&[12], &[], "Kész."),
    ])
    .await;
    let r = router(settings(&g.uri(), "http://127.0.0.1:9"), &[G]);
    let bank = MemBank::default();
    let out = compose(&r, &bank, &input("x")).await.unwrap();
    assert_eq!(out.selected_ids, vec![12]);
    assert_eq!(
        bank.calls.lock().unwrap().len(),
        1,
        "invalid args never reach the bank"
    );
    assert!(texts(&bodies(&g).await[1]).contains("must be one of"));
}

#[test]
fn compose_future_is_send() {
    fn assert_send<T: Send>(_: &T) {}
    let r = router(settings("http://x", "http://y"), &[]);
    let bank = MemBank::default();
    let i = input("x");
    assert_send(&compose(&r, &bank, &i));
}
