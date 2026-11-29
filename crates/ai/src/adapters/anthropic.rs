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

use super::{
    Call, RawAnswer, RawTurn, ToolCtx, effort_word, join_url, map_status, non_empty, parse_body, send,
};
use crate::schema::{schema_instruction, to_anthropic_schema};
use crate::tools::{Message, ModelTurn, ToolCall, ToolChoice};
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

// ------------------------------------------------------------------ native function calling (Phase 4)

fn user_blocks(parts: &[Part]) -> Vec<Value> {
    parts
        .iter()
        .map(|p| match p {
            Part::Text(t) => json!({"type": "text", "text": t}),
            Part::Image { mime, bytes } => json!({
                "type": "image",
                "source": {"type": "base64", "media_type": mime, "data": super::base64(bytes)}
            }),
        })
        .collect()
}

fn assistant_blocks(turn: &ModelTurn) -> Value {
    if let Some(raw @ Value::Array(_)) = &turn.provider_content {
        return raw.clone();
    }
    let mut blocks = Vec::new();
    if !turn.text.trim().is_empty() {
        blocks.push(json!({"type": "text", "text": turn.text}));
    }
    for c in &turn.calls {
        blocks.push(json!({"type": "tool_use", "id": c.id, "name": c.name, "input": c.args}));
    }
    Value::Array(blocks)
}

/// Pushes user blocks, merging into the previous user message (roles must alternate).
fn push_user(messages: &mut Vec<Value>, blocks: Vec<Value>) {
    if let Some(last) = messages.last_mut()
        && last.get("role").and_then(Value::as_str) == Some("user")
        && let Some(arr) = last.get_mut("content").and_then(Value::as_array_mut)
    {
        arr.extend(blocks);
        return;
    }
    messages.push(json!({"role": "user", "content": blocks}));
}

/// Messages API body with `tools` / `tool_choice`; results are `tool_result` blocks.
pub fn build_tool_body(ctx: &ToolCtx<'_>) -> Value {
    let mut messages: Vec<Value> = Vec::new();
    for m in ctx.messages {
        match m {
            Message::User(parts) => push_user(&mut messages, user_blocks(parts)),
            Message::Model(turn) => messages.push(json!({"role": "assistant", "content": assistant_blocks(turn)})),
            Message::ToolResults(results) => push_user(
                &mut messages,
                results
                    .iter()
                    .map(|r| json!({"type": "tool_result", "tool_use_id": r.call_id, "content": r.content.to_string()}))
                    .collect(),
            ),
        }
    }
    let tools: Vec<Value> = ctx
        .tools
        .iter()
        .map(|t| json!({"name": t.name, "description": t.description, "input_schema": t.parameters}))
        .collect();
    let mut body = json!({
        "model": ctx.model,
        "max_tokens": MAX_TOKENS,
        "system": ctx.system,
        "messages": messages,
        "tools": tools,
        "tool_choice": {"type": match ctx.choice { ToolChoice::Auto => "auto", ToolChoice::None => "none" }},
        "output_config": {"effort": effort_word(ctx.thinking)}
    });
    if uses_server_fallback(ctx.model) {
        body["fallbacks"] = json!("default");
    }
    body
}

pub async fn complete_tools(http: &reqwest::Client, ctx: &ToolCtx<'_>) -> Result<RawTurn, AiError> {
    let mut req = http
        .post(join_url(ctx.base_url, "/v1/messages"))
        .timeout(ctx.timeout)
        .header("x-api-key", ctx.key)
        .header("anthropic-version", ANTHROPIC_VERSION)
        .json(&build_tool_body(ctx));
    if uses_server_fallback(ctx.model) {
        req = req.header("anthropic-beta", FALLBACK_BETA);
    }
    let (status, headers, body) = send(req).await?;
    if !status.is_success() {
        return Err(match status.as_u16() {
            529 => AiError::Server,
            _ => map_status(status, &headers),
        });
    }
    parse_tool_response(&parse_body(&body)?)
}

fn parse_tool_response(v: &Value) -> Result<RawTurn, AiError> {
    match v.get("stop_reason").and_then(Value::as_str) {
        Some("refusal") | None => return Err(AiError::BadResponse),
        _ => {}
    }
    let blocks = v
        .get("content")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut text = String::new();
    let mut calls = Vec::new();
    for b in &blocks {
        match b.get("type").and_then(Value::as_str) {
            Some("text") => text.push_str(b.get("text").and_then(Value::as_str).unwrap_or_default()),
            Some("tool_use") => calls.push(ToolCall {
                id: b
                    .get("id")
                    .and_then(Value::as_str)
                    .ok_or(AiError::BadResponse)?
                    .to_string(),
                name: b
                    .get("name")
                    .and_then(Value::as_str)
                    .ok_or(AiError::BadResponse)?
                    .to_string(),
                args: b
                    .get("input")
                    .filter(|i| i.is_object())
                    .cloned()
                    .unwrap_or_else(|| json!({})),
                thought_signature: None,
            }),
            _ => {}
        }
    }
    let n = |p: &str| v.pointer(p).and_then(Value::as_u64).unwrap_or(0);
    non_empty(
        ModelTurn {
            text,
            calls,
            provider_content: Some(Value::Array(blocks)),
        },
        Usage {
            input_tokens: n("/usage/input_tokens"),
            output_tokens: n("/usage/output_tokens"),
        },
    )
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
