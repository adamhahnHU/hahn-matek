#![allow(clippy::unwrap_used)]
//! Router + adapter behaviour against wiremock (ADR-009 revision 4).

mod common;

use common::*;
use hm_ai::settings::ConnectionResult;
use hm_ai::{AiError, AiRequest, ProviderKind, Task, Tier};
use serde_json::{Value, json};
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const G: (ProviderKind, &str) = (ProviderKind::Gemini, "g-key");
const D: (ProviderKind, &str) = (ProviderKind::OpenAiCompatible, "d-key");

fn schema() -> Value {
    json!({"type": "object", "properties": {"answer": {"type": "integer"}}, "required": ["answer"]})
}

fn contains_key_anywhere(v: &Value, key: &str) -> bool {
    match v {
        Value::Object(m) => m.contains_key(key) || m.values().any(|x| contains_key_anywhere(x, key)),
        Value::Array(a) => a.iter().any(|x| contains_key_anywhere(x, key)),
        _ => false,
    }
}

#[tokio::test]
async fn gemini_sends_explicit_thinking_level_per_task_and_no_sampling_params() {
    let g = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(GEMINI_PATH))
        .and(header("x-goog-api-key", "g-key"))
        .respond_with(gemini_json(&json!({"answer": 42})))
        .mount(&g)
        .await;
    let r = router(settings(&g.uri(), "http://127.0.0.1:9"), &[G]);
    for task in [Task::Ocr, Task::GroupBMutation, Task::ModelSolution] {
        let resp = r
            .complete(AiRequest::new(task, "sys").text("hi").schema(schema()))
            .await
            .unwrap();
        assert_eq!(resp.json, Some(json!({"answer": 42})));
        assert_eq!(resp.provider, ProviderKind::Gemini);
        assert!(!resp.used_fallback);
    }
    let bodies = bodies(&g).await;
    let levels: Vec<&str> = bodies
        .iter()
        .map(|b| {
            b["generationConfig"]["thinkingConfig"]["thinkingLevel"]
                .as_str()
                .unwrap()
        })
        .collect();
    assert_eq!(levels, ["LOW", "MEDIUM", "HIGH"]);
    for b in &bodies {
        assert_eq!(b["generationConfig"]["maxOutputTokens"], 65_536);
        assert_eq!(b["systemInstruction"]["parts"][0]["text"], "sys");
        for k in ["temperature", "topP", "topK", "top_p", "top_k"] {
            assert!(!contains_key_anywhere(b, k), "{k} must never be sent");
        }
    }
}

#[tokio::test]
async fn explicit_thinking_override_is_sent() {
    let g = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(gemini_text("ok"))
        .mount(&g)
        .await;
    let r = router(settings(&g.uri(), "http://127.0.0.1:9"), &[G]);
    r.complete(
        AiRequest::new(Task::Ocr, "s")
            .text("x")
            .thinking(hm_ai::Thinking::High),
    )
    .await
    .unwrap();
    assert_eq!(
        bodies(&g).await[0]["generationConfig"]["thinkingConfig"]["thinkingLevel"],
        "HIGH"
    );
}

fn text_only_vision_settings(
    deepseek: &str,
    gemini: &str,
    allow_fallback: bool,
) -> hm_ai::settings::AiSettings {
    let mut s = settings(gemini, deepseek);
    s.fast = tier(ProviderKind::OpenAiCompatible, deepseek, "deepseek-v4-pro");
    s.fast_fallback = Some(tier(ProviderKind::Gemini, gemini, "gemini-4-hydrogen"));
    s.allow_fallback = allow_fallback;
    s
}

#[tokio::test]
async fn image_to_text_only_model_is_rejected_before_any_http_call() {
    let d = MockServer::start().await;
    let g = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(openai_text("{}"))
        .mount(&d)
        .await;
    let r = router(text_only_vision_settings(&d.uri(), &g.uri(), false), &[G, D]);
    let err = r
        .complete(
            AiRequest::new(Task::Ocr, "ocr")
                .image("image/png", vec![1, 2, 3])
                .text("read"),
        )
        .await
        .unwrap_err();
    assert_eq!(err, AiError::ModelLacksVision);
    assert_eq!(request_count(&d).await, 0);
    assert_eq!(request_count(&g).await, 0);
}

#[tokio::test]
async fn image_to_text_only_model_fails_over_to_vision_model() {
    let d = MockServer::start().await;
    let g = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(openai_text("{}"))
        .mount(&d)
        .await;
    Mock::given(method("POST"))
        .and(path(GEMINI_PATH))
        .respond_with(gemini_text("látom"))
        .mount(&g)
        .await;
    let r = router(text_only_vision_settings(&d.uri(), &g.uri(), true), &[G, D]);
    let resp = r
        .complete(
            AiRequest::new(Task::Ocr, "ocr")
                .image("image/png", vec![1, 2, 3])
                .text("read"),
        )
        .await
        .unwrap();
    assert_eq!(resp.text, "látom");
    assert_eq!(resp.model, "gemini-4-hydrogen");
    assert!(resp.used_fallback);
    assert_eq!(request_count(&d).await, 0, "text-only model never sees the image");
    let b = &bodies(&g).await[0];
    assert_eq!(
        b["contents"][0]["parts"][0]["inlineData"]["mimeType"],
        "image/png"
    );
    assert_eq!(b["contents"][0]["parts"][0]["inlineData"]["data"], "AQID");
}

#[tokio::test]
async fn connection_refused_maps_to_offline() {
    let port = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().port()
    };
    let url = format!("http://127.0.0.1:{port}");
    let r = router(settings(&url, &url), &[G]);
    let err = r
        .complete(AiRequest::new(Task::Ocr, "s").text("x"))
        .await
        .unwrap_err();
    assert_eq!(err, AiError::Offline);
    assert_eq!(r.test_connection(Tier::Fast).await, ConnectionResult::Offline);
}

#[tokio::test]
async fn unauthorized_maps_to_invalid_key_without_failover() {
    let g = MockServer::start().await;
    let d = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(401))
        .mount(&g)
        .await;
    Mock::given(method("POST"))
        .respond_with(openai_text("x"))
        .mount(&d)
        .await;
    let r = router(settings(&g.uri(), &d.uri()), &[G, D]);
    let err = r
        .complete(AiRequest::new(Task::ModelSolution, "s").text("x"))
        .await
        .unwrap_err();
    assert_eq!(err, AiError::InvalidKey);
    assert_eq!(request_count(&d).await, 0);
    assert_eq!(
        r.test_connection(Tier::Reasoning).await,
        ConnectionResult::InvalidKey
    );
}

#[tokio::test]
async fn gemini_bad_key_400_maps_to_invalid_key() {
    let g = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(400).set_body_json(json!({
            "error": {"code": 400, "message": "API key not valid. Please pass a valid API key.", "status": "INVALID_ARGUMENT",
                      "details": [{"reason": "API_KEY_INVALID"}]}
        })))
        .mount(&g)
        .await;
    let r = router(settings(&g.uri(), "http://127.0.0.1:9"), &[G]);
    assert_eq!(
        r.complete(AiRequest::new(Task::Ocr, "s").text("x"))
            .await
            .unwrap_err(),
        AiError::InvalidKey
    );
}

#[tokio::test]
async fn rate_limit_maps_to_quota_with_retry_after() {
    let g = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(429).insert_header("retry-after", "7"))
        .mount(&g)
        .await;
    let r = router(settings(&g.uri(), "http://127.0.0.1:9"), &[G]);
    let err = r
        .complete(AiRequest::new(Task::Ocr, "s").text("x"))
        .await
        .unwrap_err();
    assert_eq!(err, AiError::Quota { retry_after: Some(7) });
    assert_eq!(r.test_connection(Tier::Fast).await, ConnectionResult::Quota);
}

#[tokio::test]
async fn not_found_maps_to_model_not_found() {
    let g = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(404))
        .mount(&g)
        .await;
    let r = router(settings(&g.uri(), "http://127.0.0.1:9"), &[G]);
    assert_eq!(
        r.test_connection(Tier::Fast).await,
        ConnectionResult::ModelNotFound
    );
}

#[tokio::test]
async fn server_error_fails_over_to_deepseek_when_key_present() {
    let g = MockServer::start().await;
    let d = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(503))
        .mount(&g)
        .await;
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .and(header("authorization", "Bearer d-key"))
        .respond_with(openai_text(r#"{"answer": 7}"#))
        .mount(&d)
        .await;
    let r = router(settings(&g.uri(), &d.uri()), &[G, D]);
    let resp = r
        .complete(
            AiRequest::new(Task::GroupBMutation, "s")
                .text("x")
                .schema(schema()),
        )
        .await
        .unwrap();
    assert_eq!(resp.json, Some(json!({"answer": 7})));
    assert_eq!(resp.model, "deepseek-v4-pro");
    assert_eq!(resp.provider, ProviderKind::OpenAiCompatible);
    assert!(resp.used_fallback);
    let b = &bodies(&d).await[0];
    assert_eq!(b["response_format"]["type"], "json_schema");
    assert_eq!(b["reasoning_effort"], "medium");
    assert!(!contains_key_anywhere(b, "temperature"));
}

#[tokio::test]
async fn server_error_without_fallback_key_is_server() {
    let g = MockServer::start().await;
    let d = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(503))
        .mount(&g)
        .await;
    Mock::given(method("POST"))
        .respond_with(openai_text("{}"))
        .mount(&d)
        .await;
    let r = router(settings(&g.uri(), &d.uri()), &[G]);
    let err = r
        .complete(AiRequest::new(Task::GroupBMutation, "s").text("x"))
        .await
        .unwrap_err();
    assert_eq!(err, AiError::Server);
    assert_eq!(request_count(&d).await, 0);
}

#[tokio::test]
async fn failover_disabled_keeps_primary_error() {
    let g = MockServer::start().await;
    let d = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(500))
        .mount(&g)
        .await;
    Mock::given(method("POST"))
        .respond_with(openai_text("{}"))
        .mount(&d)
        .await;
    let mut s = settings(&g.uri(), &d.uri());
    s.allow_fallback = false;
    let r = router(s, &[G, D]);
    assert_eq!(
        r.complete(AiRequest::new(Task::Ocr, "s").text("x"))
            .await
            .unwrap_err(),
        AiError::Server
    );
    assert_eq!(request_count(&d).await, 0);
}

#[tokio::test]
async fn budget_mode_prefers_the_fallback_model() {
    let g = MockServer::start().await;
    let d = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(gemini_text("google"))
        .mount(&g)
        .await;
    Mock::given(method("POST"))
        .respond_with(openai_text("deepseek"))
        .mount(&d)
        .await;
    let mut s = settings(&g.uri(), &d.uri());
    s.budget_mode = true;
    let r = router(s, &[G, D]);
    let resp = r
        .complete(AiRequest::new(Task::ModelSolution, "s").text("x"))
        .await
        .unwrap();
    assert_eq!(resp.text, "deepseek");
    assert_eq!(request_count(&g).await, 0);
}

#[tokio::test]
async fn missing_key_is_reported() {
    let g = MockServer::start().await;
    let r = router(settings(&g.uri(), "http://127.0.0.1:9"), &[]);
    assert_eq!(
        r.complete(AiRequest::new(Task::Ocr, "s").text("x"))
            .await
            .unwrap_err(),
        AiError::KeyMissing
    );
    assert_eq!(r.test_connection(Tier::Fast).await, ConnectionResult::KeyMissing);
    assert_eq!(request_count(&g).await, 0);
}

#[tokio::test]
async fn invalid_json_gets_one_repair_retry() {
    let g = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(gemini_text("ez nem JSON"))
        .up_to_n_times(1)
        .mount(&g)
        .await;
    Mock::given(method("POST"))
        .respond_with(gemini_json(&json!({"answer": 3})))
        .mount(&g)
        .await;
    let r = router(settings(&g.uri(), "http://127.0.0.1:9"), &[G]);
    let resp = r
        .complete(
            AiRequest::new(Task::GroupBMutation, "s")
                .text("x")
                .schema(schema()),
        )
        .await
        .unwrap();
    assert_eq!(resp.json, Some(json!({"answer": 3})));
    assert_eq!(resp.usage.output_tokens, 16, "usage summed over both calls");
    let b = bodies(&g).await;
    assert_eq!(b.len(), 2);
    let repair = b[1]["contents"][0]["parts"][1]["text"].as_str().unwrap();
    assert!(
        repair.contains("Validation errors") && repair.contains("ez nem JSON"),
        "{repair}"
    );
}

#[tokio::test]
async fn schema_invalid_twice_is_bad_response() {
    let g = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(gemini_json(&json!({"answer": "negyvenkettő"})))
        .mount(&g)
        .await;
    let r = router(settings(&g.uri(), "http://127.0.0.1:9"), &[G]);
    let err = r
        .complete(
            AiRequest::new(Task::GroupBMutation, "s")
                .text("x")
                .schema(schema()),
        )
        .await
        .unwrap_err();
    assert_eq!(err, AiError::BadResponse);
    assert_eq!(request_count(&g).await, 2);
}

#[tokio::test]
async fn openai_host_rejecting_json_schema_falls_back_to_json_object() {
    let d = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(400))
        .up_to_n_times(1)
        .mount(&d)
        .await;
    Mock::given(method("POST"))
        .respond_with(openai_text(r#"{"answer": 1}"#))
        .mount(&d)
        .await;
    let mut s = settings("http://127.0.0.1:9", &d.uri());
    s.reasoning = tier(ProviderKind::OpenAiCompatible, &d.uri(), "deepseek-v4-pro");
    let r = router(s, &[D]);
    let resp = r
        .complete(
            AiRequest::new(Task::ModelSolution, "s")
                .text("x")
                .schema(schema()),
        )
        .await
        .unwrap();
    assert_eq!(resp.json, Some(json!({"answer": 1})));
    let b = bodies(&d).await;
    assert_eq!(b[0]["response_format"]["type"], "json_schema");
    assert_eq!(b[1]["response_format"]["type"], "json_object");
    assert!(
        b[1]["messages"][0]["content"]
            .as_str()
            .unwrap()
            .contains("JSON Schema")
    );
    // Remembered for this host: the next call goes straight to json_object.
    r.complete(
        AiRequest::new(Task::ModelSolution, "s")
            .text("y")
            .schema(schema()),
    )
    .await
    .unwrap();
    assert_eq!(bodies(&d).await[2]["response_format"]["type"], "json_object");
}

#[tokio::test]
async fn anthropic_request_shape_and_refusal() {
    let a = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .and(header("x-api-key", "a-key"))
        .and(header("anthropic-version", "2023-06-01"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "stop_reason": "end_turn",
            "content": [{"type": "text", "text": "{\"answer\": 5}"}],
            "usage": {"input_tokens": 1, "output_tokens": 1}
        })))
        .up_to_n_times(1)
        .mount(&a)
        .await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "stop_reason": "refusal", "content": []
        })))
        .mount(&a)
        .await;
    let mut s = settings("http://127.0.0.1:9", "http://127.0.0.1:9");
    s.reasoning = tier(ProviderKind::Anthropic, &a.uri(), "claude-sonnet-5-5");
    s.allow_fallback = false;
    let r = router(s, &[(ProviderKind::Anthropic, "a-key")]);
    let resp = r
        .complete(
            AiRequest::new(Task::ModelSolution, "s")
                .text("x")
                .schema(schema()),
        )
        .await
        .unwrap();
    assert_eq!(resp.json, Some(json!({"answer": 5})));
    let b = &bodies(&a).await[0];
    assert_eq!(b["output_config"]["effort"], "high");
    assert_eq!(b["output_config"]["format"]["type"], "json_schema");
    assert!(!contains_key_anywhere(b, "temperature"));
    let err = r
        .complete(AiRequest::new(Task::ModelSolution, "s").text("x"))
        .await
        .unwrap_err();
    assert_eq!(err, AiError::BadResponse);
}

#[tokio::test]
async fn connection_test_ok() {
    let g = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(gemini_text("OK"))
        .mount(&g)
        .await;
    let r = router(settings(&g.uri(), "http://127.0.0.1:9"), &[G]);
    assert_eq!(
        hm_ai::settings::test_connection(&r, Tier::Fast).await,
        ConnectionResult::Ok
    );
    let b = &bodies(&g).await[0];
    assert_eq!(b["generationConfig"]["thinkingConfig"]["thinkingLevel"], "LOW");
    assert!(b["generationConfig"].get("responseSchema").is_none());
}

#[test]
fn router_futures_are_send() {
    fn assert_send<T: Send>(_: &T) {}
    let r = router(settings("http://x", "http://y"), &[]);
    let fut = r.complete(AiRequest::new(Task::Ocr, "s"));
    assert_send(&fut);
    let t = r.test_connection(Tier::Fast);
    assert_send(&t);
}

#[tokio::test]
async fn custom_text_only_id_never_receives_images_and_deepseek_needs_its_key() {
    let d = MockServer::start().await;
    let g = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(openai_text("{}"))
        .expect(0)
        .mount(&d)
        .await;
    Mock::given(method("POST"))
        .respond_with(gemini_text("ok"))
        .mount(&g)
        .await;
    // A custom OpenAI-compatible id is treated as text-only → failover to the Gemini vision model.
    let mut s = settings(&g.uri(), &d.uri());
    s.fast = tier(ProviderKind::OpenAiCompatible, &d.uri(), "my-org/custom-text-1");
    s.fast_fallback = Some(tier(ProviderKind::Gemini, &g.uri(), "gemini-4-hydrogen"));
    let r = router(s, &[G, D]);
    let resp = r
        .complete(
            AiRequest::new(Task::Ocr, "ocr")
                .image("image/png", vec![1])
                .text("x"),
        )
        .await
        .unwrap();
    assert_eq!(resp.model, "gemini-4-hydrogen");

    // Without a DeepSeek key the DeepSeek fallback is inactive even when Gemini fails.
    let g2 = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(503))
        .mount(&g2)
        .await;
    let r = router(settings(&g2.uri(), &d.uri()), &[G]);
    let err = r
        .complete(AiRequest::new(Task::GroupBMutation, "s").text("x"))
        .await
        .unwrap_err();
    assert_eq!(err, AiError::Server);
}
