#![allow(clippy::unwrap_used)]
//! Native function calling wire formats (ADR-009 Phase 4 notes) against wiremock.

mod common;

use common::*;
use hm_ai::tools::{Message, ToolChoice, ToolDecl, ToolRequest, ToolResult};
use hm_ai::{AiError, Part, ProviderKind, Task};
use serde_json::{Value, json};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const G: (ProviderKind, &str) = (ProviderKind::Gemini, "g-key");
const D: (ProviderKind, &str) = (ProviderKind::OpenAiCompatible, "d-key");
const A: (ProviderKind, &str) = (ProviderKind::Anthropic, "a-key");

fn decl() -> ToolDecl {
    ToolDecl {
        name: "search_bank".into(),
        description: "search".into(),
        parameters: json!({"type": "object", "properties": {"evfolyam": {"type": "integer"},
            "limit": {"type": "integer"}}, "required": ["limit"]}),
    }
}

fn request(messages: Vec<Message>) -> ToolRequest {
    ToolRequest {
        task: Task::Compose,
        system: "compose".into(),
        messages,
        tools: vec![decl()],
        choice: ToolChoice::Auto,
        thinking: None,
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
async fn gemini_function_call_round_trip_echoes_thought_signature() {
    let g = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(GEMINI_PATH))
        .respond_with(gemini_function_call(
            "search_bank",
            json!({"evfolyam": 9, "limit": 10}),
            "SIG-abc123",
        ))
        .mount(&g)
        .await;
    let r = router(settings(&g.uri(), "http://127.0.0.1:9"), &[G, D]);

    let mut req = request(vec![Message::User(vec![Part::Text("kérés".into())])]);
    let first = r.complete_tools(&req, None).await.unwrap();
    assert_eq!(first.turn.calls.len(), 1);
    let call = &first.turn.calls[0];
    assert_eq!(call.name, "search_bank");
    assert_eq!(call.args["evfolyam"], 9);
    assert_eq!(call.thought_signature.as_deref(), Some("SIG-abc123"));
    assert_eq!(first.route.model, "gemini-4-hydrogen");
    assert!(!first.used_fallback);

    // Round 2: echo the model turn + functionResponse.
    req.messages.push(Message::Model(first.turn.clone()));
    req.messages.push(Message::ToolResults(vec![ToolResult {
        call_id: call.id.clone(),
        name: call.name.clone(),
        content: json!({"count": 0, "problems": []}),
    }]));
    req.choice = ToolChoice::None;
    r.complete_tools(&req, Some(&first.route)).await.unwrap();

    let bodies = bodies(&g).await;
    assert_eq!(bodies.len(), 2);
    for b in &bodies {
        let gc = &b["generationConfig"];
        assert_eq!(
            gc["thinkingConfig"]["thinkingLevel"], "MEDIUM",
            "Compose = thinking MEDIUM, explicit"
        );
        assert_eq!(gc["maxOutputTokens"], 65_536);
        for k in ["temperature", "topP", "topK", "cachedContent", "cachedContents"] {
            assert!(!contains_key_anywhere(b, k), "{k} must never be sent");
        }
        let decl = &b["tools"][0]["functionDeclarations"][0];
        assert_eq!(decl["name"], "search_bank");
        assert_eq!(decl["parameters"]["type"], "OBJECT");
    }
    assert_eq!(bodies[0]["toolConfig"]["functionCallingConfig"]["mode"], "AUTO");
    assert_eq!(bodies[1]["toolConfig"]["functionCallingConfig"]["mode"], "NONE");
    let contents = bodies[1]["contents"].as_array().unwrap();
    assert_eq!(contents.len(), 3, "user, model, user(functionResponse)");
    assert_eq!(contents[1]["role"], "model");
    let echoed = &contents[1]["parts"][0];
    assert_eq!(echoed["functionCall"]["name"], "search_bank");
    assert_eq!(
        echoed["thoughtSignature"], "SIG-abc123",
        "signature echoed exactly"
    );
    assert_eq!(contents[2]["role"], "user");
    let fr = &contents[2]["parts"][0]["functionResponse"];
    assert_eq!(fr["name"], "search_bank");
    assert_eq!(fr["response"]["count"], 0);
}

#[tokio::test]
async fn gemini_rebuilt_turn_keeps_signature_and_wraps_scalar_results() {
    use hm_ai::tools::{ModelTurn, ToolCall};
    let g = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(gemini_text("{\"done\": true}"))
        .mount(&g)
        .await;
    let r = router(settings(&g.uri(), "http://127.0.0.1:9"), &[G]);
    let turn = ModelTurn {
        text: String::new(),
        calls: vec![ToolCall {
            id: "c1".into(),
            name: "search_bank".into(),
            args: json!({"limit": 3}),
            thought_signature: Some("SIG-2".into()),
        }],
        provider_content: None,
    };
    let req = request(vec![
        Message::User(vec![Part::Text("x".into())]),
        Message::Model(turn),
        Message::ToolResults(vec![ToolResult {
            call_id: "c1".into(),
            name: "search_bank".into(),
            content: json!(42),
        }]),
        Message::User(vec![Part::Text("now answer".into())]),
    ]);
    let resp = r.complete_tools(&req, None).await.unwrap();
    assert_eq!(resp.turn.text, "{\"done\": true}");
    assert!(resp.turn.calls.is_empty());
    let b = &bodies(&g).await[0];
    let contents = b["contents"].as_array().unwrap();
    assert_eq!(
        contents.len(),
        3,
        "tool results and the follow-up text share one user turn"
    );
    assert_eq!(contents[1]["parts"][0]["thoughtSignature"], "SIG-2");
    assert_eq!(contents[1]["parts"][0]["functionCall"]["id"], "c1");
    assert_eq!(
        contents[2]["parts"][0]["functionResponse"]["response"]["result"],
        42
    );
    assert_eq!(contents[2]["parts"][1]["text"], "now answer");
}

#[tokio::test]
async fn openai_compatible_tool_calls_format() {
    let d = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "choices": [{"index": 0, "finish_reason": "tool_calls", "message": {
                "role": "assistant", "content": null, "reasoning_content": "gondolkodom",
                "tool_calls": [{"id": "call_1", "type": "function",
                    "function": {"name": "search_bank", "arguments": "{\"evfolyam\":10,\"limit\":5}"}}]}}],
            "usage": {"prompt_tokens": 3, "completion_tokens": 2}
        })))
        .mount(&d)
        .await;
    let mut s = settings("http://127.0.0.1:9", &d.uri());
    s.fast = tier(ProviderKind::OpenAiCompatible, &d.uri(), "deepseek-flash");
    s.fast_fallback = None;
    let r = router(s, &[D]);
    let mut req = request(vec![Message::User(vec![Part::Text("kérés".into())])]);
    let first = r.complete_tools(&req, None).await.unwrap();
    let call = &first.turn.calls[0];
    assert_eq!(
        (call.id.as_str(), call.args["evfolyam"].as_i64()),
        ("call_1", Some(10))
    );

    req.messages.push(Message::Model(first.turn.clone()));
    req.messages.push(Message::ToolResults(vec![ToolResult {
        call_id: "call_1".into(),
        name: "search_bank".into(),
        content: json!({"count": 1, "problems": [{"id": 7}]}),
    }]));
    req.choice = ToolChoice::None;
    r.complete_tools(&req, Some(&first.route)).await.unwrap();

    let bodies = bodies(&d).await;
    let b0 = &bodies[0];
    assert_eq!(b0["tools"][0]["type"], "function");
    assert_eq!(b0["tools"][0]["function"]["name"], "search_bank");
    assert_eq!(b0["tool_choice"], "auto");
    assert!(!contains_key_anywhere(b0, "temperature"));
    let msgs = bodies[1]["messages"].as_array().unwrap();
    assert_eq!(bodies[1]["tool_choice"], "none");
    assert_eq!(msgs[2]["role"], "assistant");
    assert_eq!(msgs[2]["tool_calls"][0]["id"], "call_1");
    assert_eq!(
        msgs[2]["reasoning_content"], "gondolkodom",
        "assistant message echoed verbatim"
    );
    assert_eq!(msgs[3]["role"], "tool");
    assert_eq!(msgs[3]["tool_call_id"], "call_1");
    let content: Value = serde_json::from_str(msgs[3]["content"].as_str().unwrap()).unwrap();
    assert_eq!(content["problems"][0]["id"], 7);
}

#[tokio::test]
async fn anthropic_tool_use_format() {
    let a = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "stop_reason": "tool_use",
            "content": [{"type": "thinking", "thinking": "", "signature": "TH-SIG"},
                        {"type": "tool_use", "id": "tu_1", "name": "search_bank", "input": {"limit": 4}}],
            "usage": {"input_tokens": 1, "output_tokens": 1}
        })))
        .mount(&a)
        .await;
    let mut s = settings("http://127.0.0.1:9", "http://127.0.0.1:9");
    s.fast = tier(ProviderKind::Anthropic, &a.uri(), "claude-haiku-5-5");
    s.fast_fallback = None;
    let r = router(s, &[A]);
    let mut req = request(vec![Message::User(vec![Part::Text("kérés".into())])]);
    let first = r.complete_tools(&req, None).await.unwrap();
    assert_eq!(first.turn.calls[0].id, "tu_1");
    req.messages.push(Message::Model(first.turn.clone()));
    req.messages.push(Message::ToolResults(vec![ToolResult {
        call_id: "tu_1".into(),
        name: "search_bank".into(),
        content: json!({"count": 0}),
    }]));
    r.complete_tools(&req, Some(&first.route)).await.unwrap();
    let b = &bodies(&a).await[1];
    assert_eq!(b["tools"][0]["input_schema"]["type"], "object");
    assert_eq!(
        b["messages"][1]["content"][0]["signature"], "TH-SIG",
        "thinking block echoed"
    );
    assert_eq!(b["messages"][2]["content"][0]["type"], "tool_result");
    assert_eq!(b["messages"][2]["content"][0]["tool_use_id"], "tu_1");
    assert!(!contains_key_anywhere(b, "temperature"));
}

#[tokio::test]
async fn pinned_conversation_never_fails_over() {
    let g = MockServer::start().await;
    let d = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(503))
        .mount(&g)
        .await;
    Mock::given(method("POST"))
        .respond_with(openai_text("{}"))
        .expect(0)
        .mount(&d)
        .await;
    let r = router(settings(&g.uri(), &d.uri()), &[G, D]);
    let route = hm_ai::tools::Route {
        provider: ProviderKind::Gemini,
        base_url: g.uri(),
        model: "gemini-4-hydrogen".into(),
    };
    let err = r
        .complete_tools(
            &request(vec![Message::User(vec![Part::Text("x".into())])]),
            Some(&route),
        )
        .await
        .unwrap_err();
    assert_eq!(err, AiError::Server);
}

#[tokio::test]
async fn image_tool_request_never_reaches_text_only_model() {
    let d = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(openai_text("{}"))
        .expect(0)
        .mount(&d)
        .await;
    let mut s = settings("http://127.0.0.1:9", &d.uri());
    s.fast = tier(ProviderKind::OpenAiCompatible, &d.uri(), "my-custom-text-model");
    s.allow_fallback = false;
    let r = router(s, &[D, G]);
    let req = request(vec![Message::User(vec![
        Part::Text("x".into()),
        Part::Image {
            mime: "image/png".into(),
            bytes: vec![1],
        },
    ])]);
    assert_eq!(
        r.complete_tools(&req, None).await.unwrap_err(),
        AiError::ModelLacksVision
    );
}
