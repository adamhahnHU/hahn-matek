//! Anthropic Messages API adapter (ADR-009).
//!
//! * `POST {base}/v1/messages`, headers `x-api-key`, `anthropic-version: 2023-06-01`.
//! * Structured output via `output_config.format = {type: "json_schema", schema}` (schema closed with
//!   `additionalProperties: false`, unsupported numeric/string constraints stripped — validated locally); schemas with
//!   free-form objects go into the system prompt instead.
//! * Depth via `output_config.effort` (`low`/`medium`/`high`); `thinking` is omitted (adaptive is the default on the
//!   current models and `{type: "disabled"}` is rejected on Sonnet 5.5). No sampling parameters, no assistant prefill.
//! * Sonnet/Opus 5.5 and Fable: server-side refusal fallbacks (`fallbacks: "default"`, beta
//!   `server-side-fallback-2026-07-01`), per ADR-009.
//! * `stop_reason: "refusal"` → `BadResponse` (checked before reading content).

use serde_json::{Value, json};

use super::{Call, RawAnswer, effort_word, join_url, map_status, parse_body, send};
use crate::schema::{schema_instruction, to_anthropic_schema};
use crate::{AiError, Part, Usage};

pub const ANTHROPIC_VERSION: &str = "2023-06-01";
pub const FALLBACK_BETA: &str = "server-side-fallback-2026-07-01";
/// Output cap per call (thinking included). Non-streaming; tier timeouts bound the wall clock.
pub const MAX_TOKENS: u32 = 32_000;

fn uses_server_fallback(model: &str) -> bool {
    ["claude-sonnet-5-5", "claude-opus-5-5", "claude-fable-5"]
        .iter()
        .any(|p| model.starts_with(p))
}

pub fn build_body(call: &Call<'_>) -> Value {
    let native = call.schema.and_then(to_anthropic_schema);
    let mut system = call.system.to_string();
    if let (None, Some(s)) = (&native, call.schema) {
        system.push_str(&schema_instruction(s));
    }
    let content: Vec<Value> = call
        .parts
        .iter()
        .map(|p| match p {
            Part::Text(t) => json!({"type": "text", "text": t}),
            Part::Image { mime, bytes } => json!({
                "type": "image",
                "source": {"type": "base64", "media_type": mime, "data": super::base64(bytes)}
            }),
        })
        .collect();
    let mut output_config = json!({"effort": effort_word(call.thinking)});
    if let Some(s) = native {
        output_config["format"] = json!({"type": "json_schema", "schema": s});
    }
    let mut body = json!({
        "model": call.model,
        "max_tokens": MAX_TOKENS,
        "system": system,
        "messages": [{"role": "user", "content": content}],
        "output_config": output_config
    });
    if uses_server_fallback(call.model) {
        body["fallbacks"] = json!("default");
    }
    body
}

pub async fn complete(http: &reqwest::Client, call: &Call<'_>) -> Result<RawAnswer, AiError> {
    let mut req = http
        .post(join_url(call.base_url, "/v1/messages"))
        .timeout(call.timeout)
        .header("x-api-key", call.key)
        .header("anthropic-version", ANTHROPIC_VERSION)
        .json(&build_body(call));
    if uses_server_fallback(call.model) {
        req = req.header("anthropic-beta", FALLBACK_BETA);
    }
    let (status, headers, body) = send(req).await?;
    if !status.is_success() {
        return Err(match status.as_u16() {
            529 => AiError::Server,
            _ => map_status(status, &headers),
        });
    }
    parse_response(&parse_body(&body)?)
}

fn parse_response(v: &Value) -> Result<RawAnswer, AiError> {
    match v.get("stop_reason").and_then(Value::as_str) {
        Some("refusal") | None => return Err(AiError::BadResponse),
        _ => {}
    }
    let text: String = v
        .get("content")
        .and_then(Value::as_array)
        .map(|blocks| {
            blocks
                .iter()
                .filter(|b| b.get("type").and_then(Value::as_str) == Some("text"))
                .filter_map(|b| b.get("text").and_then(Value::as_str))
                .collect()
        })
        .unwrap_or_default();
    if text.trim().is_empty() {
        return Err(AiError::BadResponse);
    }
    let n = |p: &str| v.pointer(p).and_then(Value::as_u64).unwrap_or(0);
    Ok(RawAnswer {
        text,
        usage: Usage {
            input_tokens: n("/usage/input_tokens"),
            output_tokens: n("/usage/output_tokens"),
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Thinking;
    use std::time::Duration;

    #[test]
    fn body_shape() {
        let parts = [
            Part::Image {
                mime: "image/jpeg".into(),
                bytes: vec![0xff],
            },
            Part::Text("t".into()),
        ];
        let schema =
            json!({"type":"object","properties":{"x":{"type":"string","minLength":1}},"required":["x"]});
        let call = Call {
            base_url: "http://x",
            model: "claude-sonnet-5-5",
            key: "k",
            timeout: Duration::from_secs(1),
            system: "sys",
            parts: &parts,
            schema: Some(&schema),
            thinking: Thinking::High,
        };
        let b = build_body(&call);
        assert_eq!(b["output_config"]["effort"], "high");
        assert_eq!(b["output_config"]["format"]["type"], "json_schema");
        assert_eq!(
            b["output_config"]["format"]["schema"]["additionalProperties"],
            false
        );
        assert!(
            b["output_config"]["format"]["schema"]["properties"]["x"]
                .get("minLength")
                .is_none()
        );
        assert_eq!(b["messages"][0]["content"][0]["source"]["type"], "base64");
        assert_eq!(b["fallbacks"], "default");
        assert_eq!(b["messages"].as_array().unwrap().len(), 1, "no assistant prefill");
        assert!(!b.to_string().contains("temperature"));
    }

    #[test]
    fn refusal_is_bad_response() {
        let v = json!({"stop_reason":"refusal","content":[{"type":"text","text":"{}"}]});
        assert_eq!(parse_response(&v), Err(AiError::BadResponse));
        let ok = json!({"stop_reason":"end_turn","content":[{"type":"thinking","thinking":""},{"type":"text","text":"{\"a\":1}"}],
            "usage":{"input_tokens":3,"output_tokens":4}});
        assert_eq!(parse_response(&ok).unwrap().text, "{\"a\":1}");
    }
}
