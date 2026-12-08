//! Wire adapters (raw HTTPS via `reqwest` + rustls). Each adapter turns one [`Call`] into exactly one HTTP request
//! (the OpenAI-compatible adapter may send a second one when the host rejects `json_schema`) and maps every failure to
//! an [`AiError`]. Adapters never log keys, prompts or response bodies.

pub mod anthropic;
pub mod gemini;
pub mod openai;

use std::time::Duration;

use reqwest::StatusCode;
use reqwest::header::{HeaderMap, RETRY_AFTER};
use serde_json::Value;

use crate::tools::{Message, ModelTurn, ToolChoice, ToolDecl};
use crate::{AiError, Part, Thinking, Usage};

/// One provider call, fully resolved by the router.
#[derive(Debug, Clone, Copy)]
pub struct Call<'a> {
    pub base_url: &'a str,
    pub model: &'a str,
    pub key: &'a str,
    pub timeout: Duration,
    pub system: &'a str,
    pub parts: &'a [Part],
    pub schema: Option<&'a Value>,
    pub thinking: Thinking,
}

/// Raw provider answer before local validation.
#[derive(Debug, Clone, PartialEq)]
pub struct RawAnswer {
    pub text: String,
    pub usage: Usage,
    /// Vendor finish reason (`STOP`, `MAX_TOKENS`, `stop`, `length` …) for the debug log.
    pub finish_reason: Option<String>,
}

fn n(v: &Value, p: &str) -> u64 {
    v.pointer(p).and_then(Value::as_u64).unwrap_or(0)
}

/// Gemini `usageMetadata`: output = candidates + thoughts.
pub(crate) fn gemini_usage(v: &Value) -> Usage {
    let thoughts = n(v, "/usageMetadata/thoughtsTokenCount");
    Usage {
        input_tokens: n(v, "/usageMetadata/promptTokenCount"),
        output_tokens: n(v, "/usageMetadata/candidatesTokenCount") + thoughts,
        thinking_tokens: thoughts,
        cached_input_tokens: n(v, "/usageMetadata/cachedContentTokenCount"),
    }
}

/// Chat Completions `usage` (DeepSeek: `completion_tokens` already includes the reasoning tokens).
pub(crate) fn openai_usage(v: &Value) -> Usage {
    let cached =
        n(v, "/usage/prompt_cache_hit_tokens").max(n(v, "/usage/prompt_tokens_details/cached_tokens"));
    Usage {
        input_tokens: n(v, "/usage/prompt_tokens"),
        output_tokens: n(v, "/usage/completion_tokens"),
        thinking_tokens: n(v, "/usage/completion_tokens_details/reasoning_tokens"),
        cached_input_tokens: cached,
    }
}

/// Anthropic Messages `usage`.
pub(crate) fn anthropic_usage(v: &Value) -> Usage {
    Usage {
        input_tokens: n(v, "/usage/input_tokens") + n(v, "/usage/cache_read_input_tokens"),
        output_tokens: n(v, "/usage/output_tokens"),
        thinking_tokens: 0,
        cached_input_tokens: n(v, "/usage/cache_read_input_tokens"),
    }
}

/// One tool-calling round, fully resolved by the router.
#[derive(Debug, Clone, Copy)]
pub struct ToolCtx<'a> {
    pub base_url: &'a str,
    pub model: &'a str,
    pub key: &'a str,
    pub timeout: Duration,
    pub system: &'a str,
    pub messages: &'a [Message],
    pub tools: &'a [ToolDecl],
    pub choice: ToolChoice,
    pub thinking: Thinking,
}

/// Raw model turn of a tool round.
#[derive(Debug, Clone, PartialEq)]
pub struct RawTurn {
    pub turn: ModelTurn,
    pub usage: Usage,
}

/// A model turn must carry text or at least one call.
pub(crate) fn non_empty(turn: ModelTurn, usage: Usage) -> Result<RawTurn, AiError> {
    if turn.calls.is_empty() && turn.text.trim().is_empty() {
        return Err(AiError::BadResponse);
    }
    Ok(RawTurn { turn, usage })
}

pub(crate) fn join_url(base: &str, path: &str) -> String {
    format!("{}{}", base.trim_end_matches('/'), path)
}

/// Sends a request and reads the body. Transport errors: connect/DNS → `Offline`, client timeout → `Timeout`.
pub(crate) async fn send(req: reqwest::RequestBuilder) -> Result<(StatusCode, HeaderMap, String), AiError> {
    let resp = req.send().await.map_err(map_transport)?;
    let status = resp.status();
    let headers = resp.headers().clone();
    let body = resp.text().await.map_err(|e| {
        if e.is_timeout() {
            AiError::Timeout
        } else {
            AiError::Server
        }
    })?;
    Ok((status, headers, body))
}

pub(crate) fn map_transport(e: reqwest::Error) -> AiError {
    // Connect/DNS/TLS failures and malformed base URLs (builder errors) all mean "this host cannot be reached as
    // configured" → Offline. Only a timeout after the connection was made is a real `Timeout`.
    if e.is_timeout() && !e.is_connect() {
        AiError::Timeout
    } else {
        AiError::Offline
    }
}

/// `Retry-After` in seconds (HTTP-date form is ignored).
pub(crate) fn retry_after(headers: &HeaderMap) -> Option<u64> {
    headers
        .get(RETRY_AFTER)?
        .to_str()
        .ok()?
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|s| s.is_finite() && *s >= 0.0)
        .map(|s| s.ceil() as u64)
}

/// Status mapping shared by all providers (provider-specific cases are handled before calling this).
pub(crate) fn map_status(status: StatusCode, headers: &HeaderMap) -> AiError {
    match status.as_u16() {
        401 | 403 => AiError::InvalidKey,
        404 => AiError::ModelNotFound,
        408 => AiError::Timeout,
        429 => AiError::Quota {
            retry_after: retry_after(headers),
        },
        500..=599 => AiError::Server,
        _ => AiError::BadResponse,
    }
}

pub(crate) fn parse_body(body: &str) -> Result<Value, AiError> {
    serde_json::from_str(body).map_err(|_| AiError::BadResponse)
}

pub(crate) fn base64(bytes: &[u8]) -> String {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

/// Text parts joined in order (used where a provider wants one string).
pub(crate) fn joined_text(parts: &[Part]) -> String {
    parts
        .iter()
        .filter_map(|p| match p {
            Part::Text(t) => Some(t.as_str()),
            Part::Image { .. } => None,
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}

pub(crate) fn effort_word(t: Thinking) -> &'static str {
    match t {
        Thinking::Low => "low",
        Thinking::Medium => "medium",
        Thinking::High => "high",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use reqwest::header::HeaderValue;

    #[test]
    fn status_mapping() {
        let mut h = HeaderMap::new();
        h.insert(RETRY_AFTER, HeaderValue::from_static("17"));
        assert_eq!(map_status(StatusCode::UNAUTHORIZED, &h), AiError::InvalidKey);
        assert_eq!(map_status(StatusCode::FORBIDDEN, &h), AiError::InvalidKey);
        assert_eq!(map_status(StatusCode::NOT_FOUND, &h), AiError::ModelNotFound);
        assert_eq!(
            map_status(StatusCode::TOO_MANY_REQUESTS, &h),
            AiError::Quota {
                retry_after: Some(17)
            }
        );
        assert_eq!(map_status(StatusCode::SERVICE_UNAVAILABLE, &h), AiError::Server);
        assert_eq!(map_status(StatusCode::BAD_REQUEST, &h), AiError::BadResponse);
        assert_eq!(join_url("https://x/", "/v1/messages"), "https://x/v1/messages");
    }
}
