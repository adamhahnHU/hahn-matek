//! OpenAI-compatible Chat Completions adapter (DeepSeek, OpenRouter, any compatible host).
//!
//! * `POST {base}/chat/completions`, `Authorization: Bearer <key>`.
//! * Structured output: `response_format: {type: "json_schema", json_schema: {name, schema, strict: true}}` when the
//!   schema fits the strict dialect; otherwise — or after the host answers 400 to `json_schema` (remembered per base
//!   URL for the router's lifetime) — `response_format: {type: "json_object"}` with the schema in the system prompt.
//! * Images: `image_url` parts with `data:` URLs. Text-only requests send `content` as a plain string, which every
//!   compatible host accepts.
//! * Reasoning depth: `reasoning_effort` only for model IDs known to accept it. DeepSeek (`deepseek-*`, verified live
//!   2026-11-30: `/models` lists `low`/`high`/`max`) gets Low → `low`, Medium/High → `high`; `gpt-5*` / `o<digit>*`
//!   get `low`/`medium`/`high`; other hosts get no such field (unknown fields are rejected by some hosts). DeepSeek's
//!   `reasoning_content` is never read as the answer.
//! * No `temperature`/`top_p`: provider defaults (ADR-009 keeps sampling out of the router entirely).

use std::collections::HashSet;
use std::sync::Mutex;

use serde_json::{Value, json};

use super::{
    Call, RawAnswer, RawTurn, ToolCtx, effort_word, join_url, map_status, non_empty, parse_body, send,
};
use crate::schema::{schema_instruction, to_openai_strict};
use crate::tools::{Message, ModelTurn, ToolCall, ToolChoice};
use crate::{AiError, Part, Thinking};

/// How the response format is requested.
#[derive(Debug, Clone, PartialEq)]
pub enum Format {
    None,
    JsonSchema(Value),
    JsonObject,
}

pub fn reasoning_effort(model: &str, thinking: Thinking) -> Option<&'static str> {
    let m = model.to_ascii_lowercase();
    if m.starts_with("deepseek") {
        // DeepSeek V4 (`/models` → `effort.supported_levels`: low, high, max; server default high).
        return Some(match thinking {
            Thinking::Low => "low",
            Thinking::Medium | Thinking::High => "high",
        });
    }
    let o_series = m.len() > 1 && m.starts_with('o') && m.as_bytes()[1].is_ascii_digit();
    (m.starts_with("gpt-5") || o_series).then(|| effort_word(thinking))
}

pub fn build_body(call: &Call<'_>, format: &Format) -> Value {
    let mut system = call.system.to_string();
    if let (Format::JsonObject, Some(s)) = (format, call.schema) {
        system.push_str(&schema_instruction(s));
    }
    let has_images = call.parts.iter().any(|p| matches!(p, Part::Image { .. }));
    let user_content = if has_images {
        Value::Array(
            call.parts
                .iter()
                .map(|p| match p {
                    Part::Text(t) => json!({"type": "text", "text": t}),
                    Part::Image { mime, bytes } => json!({
                        "type": "image_url",
                        "image_url": {"url": format!("data:{mime};base64,{}", super::base64(bytes))}
                    }),
                })
                .collect(),
        )
    } else {
        Value::String(super::joined_text(call.parts))
    };
    let mut body = json!({
        "model": call.model,
        "messages": [
            {"role": "system", "content": system},
            {"role": "user", "content": user_content}
        ],
        "stream": false
    });
    match format {
        Format::None => {}
        Format::JsonSchema(s) => {
            body["response_format"] = json!({
                "type": "json_schema",
                "json_schema": {"name": "hahn_matek_answer", "schema": s, "strict": true}
            });
        }
        Format::JsonObject => body["response_format"] = json!({"type": "json_object"}),
    }
    if let Some(effort) = reasoning_effort(call.model, call.thinking) {
        body["reasoning_effort"] = json!(effort);
    }
    body
}

pub async fn complete(
    http: &reqwest::Client,
    call: &Call<'_>,
    json_schema_rejected: &Mutex<HashSet<String>>,
) -> Result<RawAnswer, AiError> {
    let host_rejected = json_schema_rejected
        .lock()
        .map(|set| set.contains(call.base_url))
        .unwrap_or(false);
    let mut format = match call.schema {
        None => Format::None,
        Some(s) => match to_openai_strict(s) {
            Some(strict) if !host_rejected => Format::JsonSchema(strict),
            _ => Format::JsonObject,
        },
    };
    loop {
        let req = http
            .post(join_url(call.base_url, "/chat/completions"))
            .timeout(call.timeout)
            .bearer_auth(call.key)
            .json(&build_body(call, &format));
        let (status, headers, body) = send(req).await?;
        if status.is_success() {
            return parse_response(&parse_body(&body)?);
        }
        if status.as_u16() == 400 && matches!(format, Format::JsonSchema(_)) {
            if let Ok(mut set) = json_schema_rejected.lock() {
                set.insert(call.base_url.to_string());
            }
            format = Format::JsonObject;
            continue;
        }
        return Err(match status.as_u16() {
            // DeepSeek: insufficient balance.
            402 => AiError::Quota { retry_after: None },
            _ => map_status(status, &headers),
        });
    }
}

fn parse_response(v: &Value) -> Result<RawAnswer, AiError> {
    let choice = v.pointer("/choices/0").ok_or(AiError::BadResponse)?;
    if choice.pointer("/message/refusal").is_some_and(|r| !r.is_null())
        || choice.get("finish_reason").and_then(Value::as_str) == Some("content_filter")
    {
        return Err(AiError::BadResponse);
    }
    let text = choice
        .pointer("/message/content")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    if text.trim().is_empty() {
        return Err(AiError::BadResponse);
    }
    Ok(RawAnswer {
        text,
        usage: super::openai_usage(v),
        finish_reason: choice
            .get("finish_reason")
            .and_then(Value::as_str)
            .map(str::to_string),
    })
}

// ------------------------------------------------------------------ native function calling (Phase 4)

fn assistant_message(turn: &ModelTurn) -> Value {
    if let Some(raw @ Value::Object(_)) = &turn.provider_content {
        let mut raw = raw.clone();
        raw["role"] = json!("assistant");
        return raw;
    }
    let mut msg = json!({
        "role": "assistant",
        "content": if turn.text.is_empty() { Value::Null } else { json!(turn.text) }
    });
    if !turn.calls.is_empty() {
        msg["tool_calls"] = Value::Array(
            turn.calls
                .iter()
                .map(|c| {
                    json!({"id": c.id, "type": "function",
                           "function": {"name": c.name, "arguments": c.args.to_string()}})
                })
                .collect(),
        );
    }
    msg
}

fn user_message(parts: &[Part]) -> Value {
    let has_images = parts.iter().any(|p| matches!(p, Part::Image { .. }));
    let content = if has_images {
        Value::Array(
            parts
                .iter()
                .map(|p| match p {
                    Part::Text(t) => json!({"type": "text", "text": t}),
                    Part::Image { mime, bytes } => json!({
                        "type": "image_url",
                        "image_url": {"url": format!("data:{mime};base64,{}", super::base64(bytes))}
                    }),
                })
                .collect(),
        )
    } else {
        Value::String(super::joined_text(parts))
    };
    json!({"role": "user", "content": content})
}

/// Chat Completions body with `tools` / `tool_choice`; tool results are `role: "tool"` messages.
pub fn build_tool_body(ctx: &ToolCtx<'_>) -> Value {
    let mut messages = vec![json!({"role": "system", "content": ctx.system})];
    for m in ctx.messages {
        match m {
            Message::User(parts) => messages.push(user_message(parts)),
            Message::Model(turn) => messages.push(assistant_message(turn)),
            Message::ToolResults(results) => {
                for r in results {
                    messages.push(
                        json!({"role": "tool", "tool_call_id": r.call_id, "content": r.content.to_string()}),
                    );
                }
            }
        }
    }
    let tools: Vec<Value> = ctx
        .tools
        .iter()
        .map(|t| json!({"type": "function", "function": {"name": t.name, "description": t.description, "parameters": t.parameters}}))
        .collect();
    let mut body = json!({
        "model": ctx.model,
        "messages": messages,
        "tools": tools,
        "tool_choice": match ctx.choice { ToolChoice::Auto => "auto", ToolChoice::None => "none" },
        "stream": false
    });
    if let Some(effort) = reasoning_effort(ctx.model, ctx.thinking) {
        body["reasoning_effort"] = json!(effort);
    }
    body
}

pub async fn complete_tools(http: &reqwest::Client, ctx: &ToolCtx<'_>) -> Result<RawTurn, AiError> {
    let req = http
        .post(join_url(ctx.base_url, "/chat/completions"))
        .timeout(ctx.timeout)
        .bearer_auth(ctx.key)
        .json(&build_tool_body(ctx));
    let (status, headers, body) = send(req).await?;
    if !status.is_success() {
        return Err(match status.as_u16() {
            402 => AiError::Quota { retry_after: None },
            _ => map_status(status, &headers),
        });
    }
    parse_tool_response(&parse_body(&body)?)
}

fn parse_tool_response(v: &Value) -> Result<RawTurn, AiError> {
    let choice = v.pointer("/choices/0").ok_or(AiError::BadResponse)?;
    if choice.pointer("/message/refusal").is_some_and(|r| !r.is_null())
        || choice.get("finish_reason").and_then(Value::as_str) == Some("content_filter")
    {
        return Err(AiError::BadResponse);
    }
    let message = choice.get("message").cloned().ok_or(AiError::BadResponse)?;
    let text = message
        .get("content")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let mut calls = Vec::new();
    for c in message
        .get("tool_calls")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let id = c.get("id").and_then(Value::as_str).ok_or(AiError::BadResponse)?;
        let name = c
            .pointer("/function/name")
            .and_then(Value::as_str)
            .ok_or(AiError::BadResponse)?;
        let args = match c.pointer("/function/arguments") {
            Some(Value::String(s)) if s.trim().is_empty() => json!({}),
            Some(Value::String(s)) => crate::schema::parse_model_json(s).map_err(|_| AiError::BadResponse)?,
            Some(o @ Value::Object(_)) => o.clone(),
            _ => json!({}),
        };
        if !args.is_object() {
            return Err(AiError::BadResponse);
        }
        calls.push(ToolCall {
            id: id.to_string(),
            name: name.to_string(),
            args,
            thought_signature: None,
        });
    }
    non_empty(
        ModelTurn {
            text,
            calls,
            provider_content: Some(message),
        },
        super::openai_usage(v),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn effort_only_for_known_models() {
        assert_eq!(reasoning_effort("deepseek-v4-pro", Thinking::High), Some("high"));
        assert_eq!(reasoning_effort("o4-mini", Thinking::Low), Some("low"));
        assert_eq!(reasoning_effort("deepseek-flash", Thinking::Low), Some("low"));
        assert_eq!(
            reasoning_effort("deepseek-v4-pro", Thinking::Medium),
            Some("high")
        );
        assert_eq!(reasoning_effort("openrouter/foo", Thinking::Low), None);
    }

    #[test]
    fn body_shapes() {
        let parts = [Part::Text("a".into()), Part::Text("b".into())];
        let schema = json!({"type":"object","properties":{"x":{"type":"string"}},"required":["x"]});
        let call = Call {
            base_url: "http://x",
            model: "deepseek-v4-pro",
            key: "k",
            timeout: Duration::from_secs(1),
            system: "sys",
            parts: &parts,
            schema: Some(&schema),
            thinking: Thinking::Medium,
        };
        let b = build_body(&call, &Format::JsonSchema(to_openai_strict(&schema).unwrap()));
        assert_eq!(b["messages"][1]["content"], "a\n\nb");
        assert_eq!(b["response_format"]["json_schema"]["strict"], true);
        assert_eq!(b["reasoning_effort"], "high");
        let b = build_body(&call, &Format::JsonObject);
        assert_eq!(b["response_format"]["type"], "json_object");
        assert!(
            b["messages"][0]["content"]
                .as_str()
                .unwrap()
                .contains("JSON Schema")
        );
        assert!(!b.to_string().contains("temperature"));
    }
}
