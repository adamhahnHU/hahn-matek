#![allow(clippy::unwrap_used)]
//! Owner-added models (ADR-009 note 2026-11-30): vision flag, Gemini request rules, per-host keys.

mod common;

use std::sync::Arc;

use common::*;
use hm_ai::settings::CustomModel;
use hm_ai::{AiError, AiRequest, MemoryStore, ProviderKind, Router, SecretStore, Task};
use serde_json::Value;
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer};

fn custom(provider: ProviderKind, base: &str, model: &str, vision: bool) -> CustomModel {
    CustomModel {
        id: format!("id-{model}"),
        provider,
        base_url: base.to_string(),
        model: model.to_string(),
        vision,
        label: None,
    }
}

fn contains_key_anywhere(v: &Value, key: &str) -> bool {
    match v {
        Value::Object(m) => m.contains_key(key) || m.values().any(|x| contains_key_anywhere(x, key)),
        Value::Array(a) => a.iter().any(|x| contains_key_anywhere(x, key)),
        _ => false,
    }
}

#[tokio::test]
async fn custom_text_only_model_never_gets_images_and_failover_uses_a_vision_model() {
    // A custom *Gemini* model flagged text-only: the heuristic alone would call it vision-capable.
    let text_only = MockServer::start().await;
    let vision = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(gemini_text("nope"))
        .expect(0)
        .mount(&text_only)
        .await;
    Mock::given(method("POST"))
        .and(path(GEMINI_PATH))
        .respond_with(gemini_text("látom"))
        .mount(&vision)
        .await;
    let mut s = settings(&vision.uri(), "http://127.0.0.1:9");
    s.custom_models.push(custom(
        ProviderKind::Gemini,
        &text_only.uri(),
        "gemini-9-text",
        false,
    ));
    s.fast = tier(ProviderKind::Gemini, &text_only.uri(), "gemini-9-text");
    s.fast_fallback = Some(tier(ProviderKind::Gemini, &vision.uri(), "gemini-4-hydrogen"));
    let r = router(s.clone(), &[(ProviderKind::Gemini, "g")]);
    let resp = r
        .complete(
            AiRequest::new(Task::Ocr, "ocr")
                .image("image/png", vec![1])
                .text("x"),
        )
        .await
        .unwrap();
    assert_eq!(resp.model, "gemini-4-hydrogen");
    assert!(resp.used_fallback);

    // Failover off: rejected before any network call.
    s.allow_fallback = false;
    let r = router(s, &[(ProviderKind::Gemini, "g")]);
    let err = r
        .complete(
            AiRequest::new(Task::Ocr, "ocr")
                .image("image/png", vec![1])
                .text("x"),
        )
        .await
        .unwrap_err();
    assert_eq!(err, AiError::ModelLacksVision);
    assert_eq!(request_count(&text_only).await, 0);
}

#[tokio::test]
async fn custom_openai_model_with_vision_flag_receives_images() {
    let host = MockServer::start().await;
    Mock::given(method("POST"))
        .and(header("authorization", "Bearer or-key"))
        .respond_with(openai_text("ok"))
        .mount(&host)
        .await;
    let mut s = settings("http://127.0.0.1:9", "http://127.0.0.1:9");
    s.custom_models.push(custom(
        ProviderKind::OpenAiCompatible,
        &host.uri(),
        "vendor/vl-1",
        true,
    ));
    s.fast = tier(ProviderKind::OpenAiCompatible, &host.uri(), "vendor/vl-1");
    let store = MemoryStore::new();
    let h = hm_ai::secrets::host_of(&host.uri()).unwrap();
    store
        .set_for(ProviderKind::OpenAiCompatible, Some(&h), Some("or-key"))
        .unwrap();
    let r = Router::new(s, Arc::new(store));
    let resp = r
        .complete(
            AiRequest::new(Task::Ocr, "ocr")
                .image("image/png", vec![1])
                .text("x"),
        )
        .await
        .unwrap();
    assert_eq!(resp.model, "vendor/vl-1");
    assert_eq!(request_count(&host).await, 1);
}

#[tokio::test]
async fn custom_gemini_model_gets_explicit_thinking_and_no_sampling_fields() {
    let g = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1beta/models/gemini-5-lithium:generateContent"))
        .respond_with(gemini_text("ok"))
        .mount(&g)
        .await;
    let mut s = settings(&g.uri(), "http://127.0.0.1:9");
    s.custom_models
        .push(custom(ProviderKind::Gemini, &g.uri(), "gemini-5-lithium", true));
    s.reasoning = tier(ProviderKind::Gemini, &g.uri(), "gemini-5-lithium");
    let r = router(s, &[(ProviderKind::Gemini, "g")]);
    r.complete(AiRequest::new(Task::ModelSolution, "s").text("x"))
        .await
        .unwrap();
    let b = &bodies(&g).await[0];
    assert_eq!(b["generationConfig"]["thinkingConfig"]["thinkingLevel"], "HIGH");
    assert_eq!(b["generationConfig"]["maxOutputTokens"], 65_536);
    for k in ["temperature", "topP", "topK", "top_p", "top_k", "cachedContent"] {
        assert!(!contains_key_anywhere(b, k), "{k} must never be sent");
    }
}

#[tokio::test]
async fn keys_are_picked_per_host() {
    let a = MockServer::start().await;
    let b = MockServer::start().await;
    Mock::given(method("POST"))
        .and(header("authorization", "Bearer key-for-a"))
        .respond_with(openai_text("A"))
        .mount(&a)
        .await;
    Mock::given(method("POST"))
        .and(header("authorization", "Bearer key-for-b"))
        .respond_with(openai_text("B"))
        .mount(&b)
        .await;
    let store = Arc::new(MemoryStore::new());
    let oai = ProviderKind::OpenAiCompatible;
    store
        .set_for(
            oai,
            hm_ai::secrets::host_of(&a.uri()).as_deref(),
            Some("key-for-a"),
        )
        .unwrap();
    store
        .set_for(
            oai,
            hm_ai::secrets::host_of(&b.uri()).as_deref(),
            Some("key-for-b"),
        )
        .unwrap();
    // Provider-wide (DeepSeek) slot stays empty: it must not be used for other hosts.
    assert!(!store.has_key(oai));
    let mut s = settings("http://127.0.0.1:9", "http://127.0.0.1:9");
    s.fast = tier(oai, &a.uri(), "m-a");
    s.reasoning = tier(oai, &b.uri(), "m-b");
    let r = Router::new(s, store);
    assert_eq!(
        r.complete(AiRequest::new(Task::Compose, "s").text("x"))
            .await
            .unwrap()
            .text,
        "A"
    );
    assert_eq!(
        r.complete(AiRequest::new(Task::ModelSolution, "s").text("x"))
            .await
            .unwrap()
            .text,
        "B"
    );

    // A host without its own key is KeyMissing even though other hosts have keys.
    let c = MockServer::start().await;
    let mut s = settings("http://127.0.0.1:9", "http://127.0.0.1:9");
    s.fast = tier(oai, &c.uri(), "m-c");
    s.allow_fallback = false;
    let r = Router::new(s, Arc::new(MemoryStore::with_keys(&[(oai, "deepseek-only")])));
    let err = r
        .complete(AiRequest::new(Task::Compose, "s").text("x"))
        .await
        .unwrap_err();
    assert_eq!(err, AiError::KeyMissing);
    assert_eq!(request_count(&c).await, 0);
}

#[tokio::test]
async fn deepseek_host_uses_the_provider_slot() {
    let oai = ProviderKind::OpenAiCompatible;
    let store = MemoryStore::with_keys(&[(oai, "ds")]);
    assert!(store.has_key_for(oai, "https://api.deepseek.com"));
    assert!(!store.has_key_for(oai, "https://openrouter.ai/api/v1"));
    // Gemini/Anthropic ignore the host (custom proxies keep the provider key).
    let store = MemoryStore::with_keys(&[(ProviderKind::Gemini, "g")]);
    assert!(store.has_key_for(ProviderKind::Gemini, "https://my-proxy.example"));
}
