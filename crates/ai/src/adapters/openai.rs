//! OpenAI-compatible Chat Completions adapter (DeepSeek, OpenRouter, any compatible host).
//!
//! * `POST {base}/chat/completions`, `Authorization: Bearer <key>`.
//! * Structured output: `response_format: {type: "json_schema", json_schema: {name, schema, strict: true}}` when the
//!   schema fits the strict dialect; otherwise — or after the host answers 400 to `json_schema` (remembered per base
//!   URL for the router's lifetime) — `response_format: {type: "json_object"}` with the schema in the system prompt.
//! * Images: `image_url` parts with `data:` URLs. Text-only requests send `content` as a plain string, which every
//!   compatible host accepts.
//! * Reasoning depth: `reasoning_effort` (`low`/`medium`/`high`) only for model IDs known to accept it
//!   (`deepseek-v4*`, `deepseek-reasoner`, `gpt-5*`, `o<digit>*`); other hosts get no such field (unknown fields are
//!   rejected by some hosts). DeepSeek V4's exact parameter name is unverified offline — revisit with a live key.
//! * No `temperature`/`top_p`: provider defaults (ADR-009 keeps sampling out of the router entirely).

use std::collections::HashSet;
use std::sync::Mutex;

use serde_json::{Value, json};

use super::{Call, RawAnswer, effort_word, join_url, map_status, parse_body, send};
use crate::schema::{schema_instruction, to_openai_strict};
use crate::{AiError, Part, Thinking, Usage};

/// How the response format is requested.
#[derive(Debug, Clone, PartialEq)]
pub enum Format {
    None,
    JsonSchema(Value),
    JsonObject,
}

pub fn reasoning_effort(model: &str, thinking: Thinking) -> Option<&'static str> {
    let m = model.to_ascii_lowercase();
    let o_series = m.len() > 1 && m.starts_with('o') && m.as_bytes()[1].is_ascii_digit();
    (m.starts_with("deepseek-v4") || m.starts_with("deepseek-reasoner") || m.starts_with("gpt-5") || o_series)
        .then(|| effort_word(thinking))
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
    let n = |p: &str| v.pointer(p).and_then(Value::as_u64).unwrap_or(0);
    Ok(RawAnswer {
        text,
        usage: Usage {
            input_tokens: n("/usage/prompt_tokens"),
            output_tokens: n("/usage/completion_tokens"),
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn effort_only_for_known_models() {
        assert_eq!(reasoning_effort("deepseek-v4-pro", Thinking::High), Some("high"));
        assert_eq!(reasoning_effort("o4-mini", Thinking::Low), Some("low"));
        assert_eq!(reasoning_effort("deepseek-flash", Thinking::Low), None);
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
        assert_eq!(b["reasoning_effort"], "medium");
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
