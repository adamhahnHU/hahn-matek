#![allow(dead_code, clippy::unwrap_used)]
//! Shared wiremock helpers (no real network in any test).

use std::sync::Arc;

use hm_ai::settings::{AiSettings, TierConfig};
use hm_ai::{MemoryStore, ProviderKind, Router};
use serde_json::{Value, json};
use wiremock::{MockServer, Request, ResponseTemplate};

pub const GEMINI_PATH: &str = "/v1beta/models/gemini-4-hydrogen:generateContent";

pub fn gemini_text(text: &str) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(json!({
        "candidates": [{"content": {"role": "model", "parts": [{"text": text}]}, "finishReason": "STOP"}],
        "usageMetadata": {"promptTokenCount": 10, "candidatesTokenCount": 5, "thoughtsTokenCount": 3}
    }))
}

/// Gemini 4 answer with one `functionCall` part carrying a `thoughtSignature`.
pub fn gemini_function_call(name: &str, args: Value, signature: &str) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(json!({
        "candidates": [{"content": {"role": "model", "parts": [
            {"functionCall": {"name": name, "args": args}, "thoughtSignature": signature}
        ]}, "finishReason": "STOP"}],
        "usageMetadata": {"promptTokenCount": 10, "candidatesTokenCount": 5, "thoughtsTokenCount": 3}
    }))
}

pub fn gemini_json(v: &Value) -> ResponseTemplate {
    gemini_text(&v.to_string())
}

pub fn openai_text(text: &str) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(json!({
        "choices": [{"index": 0, "message": {"role": "assistant", "content": text}, "finish_reason": "stop"}],
        "usage": {"prompt_tokens": 4, "completion_tokens": 2}
    }))
}

pub fn tier(provider: ProviderKind, base: &str, model: &str) -> TierConfig {
    TierConfig {
        provider,
        base_url: base.to_string(),
        model: model.to_string(),
        timeout_secs: 5,
    }
}

/// Default settings with both tiers on the Gemini mock and both fallbacks on the DeepSeek mock.
pub fn settings(gemini: &str, deepseek: &str) -> AiSettings {
    AiSettings {
        fast: tier(ProviderKind::Gemini, gemini, "gemini-4-hydrogen"),
        reasoning: tier(ProviderKind::Gemini, gemini, "gemini-4-hydrogen"),
        fast_fallback: Some(tier(ProviderKind::OpenAiCompatible, deepseek, "deepseek-flash")),
        reasoning_fallback: Some(tier(ProviderKind::OpenAiCompatible, deepseek, "deepseek-v4-pro")),
        ..AiSettings::default()
    }
}

pub fn router(settings: AiSettings, keys: &[(ProviderKind, &str)]) -> Router {
    Router::new(settings, Arc::new(MemoryStore::with_keys(keys)))
}

pub async fn bodies(server: &MockServer) -> Vec<Value> {
    server
        .received_requests()
        .await
        .unwrap_or_default()
        .iter()
        .map(|r: &Request| serde_json::from_slice(&r.body).unwrap())
        .collect()
}

pub async fn request_count(server: &MockServer) -> usize {
    server.received_requests().await.unwrap_or_default().len()
}
