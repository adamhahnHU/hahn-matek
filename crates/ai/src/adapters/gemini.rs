//! Google Gemini `generateContent` adapter (ADR-009 revision 4).
//!
//! Gemini 4 rules enforced by the request *types* (unit-tested):
//! * `thinkingConfig.thinkingLevel` is always present (`LOW`/`MEDIUM`/`HIGH`) — the server default is `HIGH`;
//! * `temperature`, `topP`, `topK` are unrepresentable: [`GenerationConfig`] has no such fields;
//! * `maxOutputTokens` is always [`MAX_OUTPUT_TOKENS`] (65 536, ≥ the 32 768 floor);
//! * implicit caching only — no `cachedContents` calls; `systemInstruction` (stable) precedes `contents`.
//!
//! Function calling ([`complete_tools`]): `tools.functionDeclarations` + `toolConfig.functionCallingConfig.mode`;
//! model turns (with every `thoughtSignature`) are echoed back verbatim; results go as `functionResponse` parts.

use serde::Serialize;
use serde_json::{Value, json};

use super::{Call, RawAnswer, RawTurn, ToolCtx, join_url, map_status, non_empty, parse_body, send};
use crate::schema::to_gemini_schema;
use crate::tools::{Message, ModelTurn, ToolCall, ToolChoice, ToolDecl, ToolResult, as_object};
use crate::{AiError, GEMINI_MIN_MAX_OUTPUT_TOKENS, Part, Thinking};

/// Sent explicitly on every call (model default; thinking tokens count toward it).
pub const MAX_OUTPUT_TOKENS: u32 = 65_536;
const _: () = assert!(MAX_OUTPUT_TOKENS >= GEMINI_MIN_MAX_OUTPUT_TOKENS);

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GenerateContentRequest {
    pub system_instruction: Content,
    pub contents: Vec<Content>,
    pub generation_config: GenerationConfig,
}

#[derive(Debug, Serialize)]
pub struct Content {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<&'static str>,
    pub parts: Vec<WirePart>,
}

#[derive(Debug, Serialize)]
#[serde(untagged)]
pub enum WirePart {
    Text {
        text: String,
    },
    Inline {
        #[serde(rename = "inlineData")]
        inline_data: InlineData,
    },
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InlineData {
    pub mime_type: String,
    pub data: String,
}

/// Deliberately has no sampling fields (Gemini 4: fixed temperature/topP/topK).
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GenerationConfig {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub response_mime_type: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub response_schema: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub response_json_schema: Option<Value>,
    pub max_output_tokens: u32,
    pub thinking_config: ThinkingConfig,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub media_resolution: Option<&'static str>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ThinkingConfig {
    pub thinking_level: ThinkingLevel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum ThinkingLevel {
    Low,
    Medium,
    High,
}

impl From<Thinking> for ThinkingLevel {
    fn from(t: Thinking) -> Self {
        match t {
            Thinking::Low => ThinkingLevel::Low,
            Thinking::Medium => ThinkingLevel::Medium,
            Thinking::High => ThinkingLevel::High,
        }
    }
}

pub fn build_request(call: &Call<'_>) -> GenerateContentRequest {
    let has_images = call.parts.iter().any(|p| matches!(p, Part::Image { .. }));
    let parts = call
        .parts
        .iter()
        .map(|p| match p {
            Part::Text(t) => WirePart::Text { text: t.clone() },
            Part::Image { mime, bytes } => WirePart::Inline {
                inline_data: InlineData {
                    mime_type: mime.clone(),
                    data: super::base64(bytes),
                },
            },
        })
        .collect();
    let (response_mime_type, response_schema, response_json_schema) = match call.schema {
        None => (None, None, None),
        Some(s) => match to_gemini_schema(s) {
            Some(g) => (Some("application/json"), Some(g), None),
            None => (Some("application/json"), None, Some(s.clone())),
        },
    };
    let media_resolution = if has_images && call.thinking == Thinking::Low {
        Some("MEDIA_RESOLUTION_MEDIUM")
    } else {
        None
    };
    GenerateContentRequest {
        system_instruction: Content {
            role: None,
            parts: vec![WirePart::Text {
                text: call.system.to_string(),
            }],
        },
        contents: vec![Content {
            role: Some("user"),
            parts,
        }],
        generation_config: GenerationConfig {
            response_mime_type,
            response_schema,
            response_json_schema,
            max_output_tokens: MAX_OUTPUT_TOKENS,
            thinking_config: ThinkingConfig {
                thinking_level: call.thinking.into(),
            },
            media_resolution,
        },
    }
}

pub async fn complete(http: &reqwest::Client, call: &Call<'_>) -> Result<RawAnswer, AiError> {
    let url = join_url(
        call.base_url,
        &format!("/v1beta/models/{}:generateContent", call.model),
    );
    let req = http
        .post(url)
        .timeout(call.timeout)
        .header("x-goog-api-key", call.key)
        .json(&build_request(call));
    let (status, headers, body) = send(req).await?;
    if !status.is_success() {
        return Err(map_error(status, &headers, &body));
    }
    parse_response(&parse_body(&body)?)
}

fn map_error(status: reqwest::StatusCode, headers: &reqwest::header::HeaderMap, body: &str) -> AiError {
    let code = status.as_u16();
    if code == 400 && (body.contains("API_KEY_INVALID") || body.contains("API key not valid")) {
        return AiError::InvalidKey;
    }
    if code == 429 {
        let from_body = parse_body(body).ok().and_then(|v| retry_delay(&v));
        return AiError::Quota {
            retry_after: super::retry_after(headers).or(from_body),
        };
    }
    map_status(status, headers)
}

/// `error.details[].retryDelay` (`"30s"`, `"1.5s"`) → seconds.
fn retry_delay(v: &Value) -> Option<u64> {
    v.pointer("/error/details")?.as_array()?.iter().find_map(|d| {
        let s = d.get("retryDelay")?.as_str()?.strip_suffix('s')?;
        let f: f64 = s.parse().ok()?;
        (f.is_finite() && f >= 0.0).then(|| f.ceil() as u64)
    })
}

fn parse_response(v: &Value) -> Result<RawAnswer, AiError> {
    if v.pointer("/promptFeedback/blockReason").is_some() {
        return Err(AiError::BadResponse);
    }
    let cand = v.pointer("/candidates/0").ok_or(AiError::BadResponse)?;
    if let Some(reason) = cand.get("finishReason").and_then(Value::as_str)
        && matches!(
            reason,
            "SAFETY" | "RECITATION" | "BLOCKLIST" | "PROHIBITED_CONTENT" | "SPII" | "LANGUAGE" | "OTHER"
        )
    {
        return Err(AiError::BadResponse);
    }
    let text: String = cand
        .pointer("/content/parts")
        .and_then(Value::as_array)
        .map(|parts| {
            parts
                .iter()
                .filter(|p| !p.get("thought").and_then(Value::as_bool).unwrap_or(false))
                .filter_map(|p| p.get("text").and_then(Value::as_str))
                .collect()
        })
        .unwrap_or_default();
    if text.trim().is_empty() {
        return Err(AiError::BadResponse);
    }
    Ok(RawAnswer {
        text,
        usage: super::gemini_usage(v),
        finish_reason: cand
            .get("finishReason")
            .and_then(Value::as_str)
            .map(str::to_string),
    })
}

// ------------------------------------------------------------------ native function calling (Phase 4)

/// `generateContent` with `tools.functionDeclarations`. Shares [`GenerationConfig`], so the Gemini 4 rules hold here
/// too: explicit `thinkingLevel`, no sampling fields, `maxOutputTokens` 65 536, no `cachedContents`.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolGenerateRequest {
    pub system_instruction: Content,
    /// `user` / `model` turns; model turns are echoed verbatim (thought signatures included).
    pub contents: Vec<Value>,
    pub tools: Vec<Value>,
    pub tool_config: Value,
    pub generation_config: GenerationConfig,
}

const SYNTHETIC_ID_PREFIX: &str = "gemini_call_";

fn tool_decl(t: &ToolDecl) -> Value {
    match to_gemini_schema(&t.parameters) {
        Some(p) => json!({"name": t.name, "description": t.description, "parameters": p}),
        None => json!({"name": t.name, "description": t.description, "parametersJsonSchema": t.parameters}),
    }
}

fn user_part(p: &Part) -> Value {
    match p {
        Part::Text(t) => json!({"text": t}),
        Part::Image { mime, bytes } => {
            json!({"inlineData": {"mimeType": mime, "data": super::base64(bytes)}})
        }
    }
}

/// The model turn as Gemini wants it back: the raw `content` (role forced to `model`), else rebuilt with each call's
/// `thoughtSignature` on its `functionCall` part.
fn model_content(turn: &ModelTurn) -> Value {
    if let Some(Value::Object(raw)) = &turn.provider_content {
        let mut raw = raw.clone();
        raw.insert("role".into(), json!("model"));
        return Value::Object(raw);
    }
    let mut parts = Vec::new();
    if !turn.text.trim().is_empty() {
        parts.push(json!({"text": turn.text}));
    }
    for c in &turn.calls {
        let mut fc = json!({"name": c.name, "args": c.args});
        if !c.id.starts_with(SYNTHETIC_ID_PREFIX) {
            fc["id"] = json!(c.id);
        }
        let mut part = json!({"functionCall": fc});
        if let Some(sig) = &c.thought_signature {
            part["thoughtSignature"] = json!(sig);
        }
        parts.push(part);
    }
    json!({"role": "model", "parts": parts})
}

fn response_part(r: &ToolResult) -> Value {
    let mut fr = json!({"name": r.name, "response": as_object(&r.content)});
    if !r.call_id.starts_with(SYNTHETIC_ID_PREFIX) {
        fr["id"] = json!(r.call_id);
    }
    json!({"functionResponse": fr})
}

/// Appends user parts to the previous user turn (Gemini wants alternating roles).
fn push_user(contents: &mut Vec<Value>, parts: Vec<Value>) {
    if let Some(last) = contents.last_mut()
        && last.get("role").and_then(Value::as_str) == Some("user")
        && let Some(arr) = last.get_mut("parts").and_then(Value::as_array_mut)
    {
        arr.extend(parts);
        return;
    }
    contents.push(json!({"role": "user", "parts": parts}));
}

pub fn build_tool_request(ctx: &ToolCtx<'_>) -> ToolGenerateRequest {
    let mut contents: Vec<Value> = Vec::new();
    for m in ctx.messages {
        match m {
            Message::User(parts) => push_user(&mut contents, parts.iter().map(user_part).collect()),
            Message::Model(turn) => contents.push(model_content(turn)),
            Message::ToolResults(results) => {
                push_user(&mut contents, results.iter().map(response_part).collect())
            }
        }
    }
    let mode = match ctx.choice {
        ToolChoice::Auto => "AUTO",
        ToolChoice::None => "NONE",
    };
    ToolGenerateRequest {
        system_instruction: Content {
            role: None,
            parts: vec![WirePart::Text {
                text: ctx.system.to_string(),
            }],
        },
        contents,
        tools: vec![json!({"functionDeclarations": ctx.tools.iter().map(tool_decl).collect::<Vec<_>>()})],
        tool_config: json!({"functionCallingConfig": {"mode": mode}}),
        generation_config: GenerationConfig {
            response_mime_type: None,
            response_schema: None,
            response_json_schema: None,
            max_output_tokens: MAX_OUTPUT_TOKENS,
            thinking_config: ThinkingConfig {
                thinking_level: ctx.thinking.into(),
            },
            media_resolution: None,
        },
    }
}

pub async fn complete_tools(http: &reqwest::Client, ctx: &ToolCtx<'_>) -> Result<RawTurn, AiError> {
    let url = join_url(
        ctx.base_url,
        &format!("/v1beta/models/{}:generateContent", ctx.model),
    );
    let req = http
        .post(url)
        .timeout(ctx.timeout)
        .header("x-goog-api-key", ctx.key)
        .json(&build_tool_request(ctx));
    let (status, headers, body) = send(req).await?;
    if !status.is_success() {
        return Err(map_error(status, &headers, &body));
    }
    parse_tool_response(&parse_body(&body)?)
}

fn parse_tool_response(v: &Value) -> Result<RawTurn, AiError> {
    if v.pointer("/promptFeedback/blockReason").is_some() {
        return Err(AiError::BadResponse);
    }
    let cand = v.pointer("/candidates/0").ok_or(AiError::BadResponse)?;
    if let Some(reason) = cand.get("finishReason").and_then(Value::as_str)
        && matches!(
            reason,
            "SAFETY"
                | "RECITATION"
                | "BLOCKLIST"
                | "PROHIBITED_CONTENT"
                | "SPII"
                | "LANGUAGE"
                | "OTHER"
                | "MALFORMED_FUNCTION_CALL"
        )
    {
        return Err(AiError::BadResponse);
    }
    let content = cand.get("content").cloned().unwrap_or_else(|| json!({}));
    let parts = content
        .get("parts")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut text = String::new();
    let mut calls = Vec::new();
    for p in &parts {
        if let Some(fc) = p.get("functionCall") {
            let name = fc
                .get("name")
                .and_then(Value::as_str)
                .ok_or(AiError::BadResponse)?;
            let args = match fc.get("args") {
                Some(a @ Value::Object(_)) => {
                    let mut a = a.clone();
                    crate::schema::repair_latex_controls(&mut a);
                    a
                }
                None | Some(Value::Null) => json!({}),
                Some(_) => return Err(AiError::BadResponse),
            };
            let id = fc
                .get("id")
                .and_then(Value::as_str)
                .map(str::to_string)
                .unwrap_or_else(|| format!("{SYNTHETIC_ID_PREFIX}{}", calls.len()));
            calls.push(ToolCall {
                id,
                name: name.to_string(),
                args,
                thought_signature: p
                    .get("thoughtSignature")
                    .and_then(Value::as_str)
                    .map(str::to_string),
            });
        } else if !p.get("thought").and_then(Value::as_bool).unwrap_or(false)
            && let Some(t) = p.get("text").and_then(Value::as_str)
        {
            text.push_str(t);
        }
    }
    non_empty(
        ModelTurn {
            text,
            calls,
            provider_content: Some(content),
        },
        super::gemini_usage(v),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::time::Duration;

    fn call<'a>(parts: &'a [Part], schema: Option<&'a Value>, thinking: Thinking) -> Call<'a> {
        Call {
            base_url: "http://x",
            model: "gemini-4-hydrogen",
            key: "k",
            timeout: Duration::from_secs(1),
            system: "sys",
            parts,
            schema,
            thinking,
        }
    }

    #[test]
    fn request_shape_has_explicit_thinking_and_no_sampling() {
        let parts = [
            Part::Text("hello".into()),
            Part::Image {
                mime: "image/png".into(),
                bytes: vec![1, 2, 3],
            },
        ];
        let schema = json!({"type":"object","properties":{"a":{"type":"string"}},"required":["a"]});
        for (t, word) in [
            (Thinking::Low, "LOW"),
            (Thinking::Medium, "MEDIUM"),
            (Thinking::High, "HIGH"),
        ] {
            let body = serde_json::to_value(build_request(&call(&parts, Some(&schema), t))).unwrap();
            assert_eq!(body["generationConfig"]["thinkingConfig"]["thinkingLevel"], word);
            assert_eq!(body["generationConfig"]["maxOutputTokens"], 65_536);
            assert_eq!(body["generationConfig"]["responseMimeType"], "application/json");
            assert_eq!(body["generationConfig"]["responseSchema"]["type"], "OBJECT");
            assert_eq!(body["systemInstruction"]["parts"][0]["text"], "sys");
            assert_eq!(body["contents"][0]["parts"][1]["inlineData"]["data"], "AQID");
            let s = body.to_string();
            for k in ["temperature", "topP", "topK", "cachedContent"] {
                assert!(!s.contains(k), "{k} must never be sent");
            }
        }
    }

    #[test]
    fn free_form_schema_goes_as_json_schema() {
        let schema = json!({"type":"object","properties":{"spec":{"type":"object"}}});
        let body = serde_json::to_value(build_request(&call(&[], Some(&schema), Thinking::Low))).unwrap();
        assert!(body["generationConfig"].get("responseSchema").is_none());
        assert_eq!(body["generationConfig"]["responseJsonSchema"], schema);
    }

    #[test]
    fn response_parsing_skips_thoughts() {
        let v = json!({"candidates":[{"content":{"parts":[{"text":"thinking...","thought":true},{"text":"{\"a\":1}"}]},
            "finishReason":"STOP"}],"usageMetadata":{"promptTokenCount":5,"candidatesTokenCount":3,"thoughtsTokenCount":2}});
        let a = parse_response(&v).unwrap();
        assert_eq!(a.text, "{\"a\":1}");
        assert_eq!(a.usage.output_tokens, 5);
        assert_eq!(
            parse_response(&json!({"promptFeedback":{"blockReason":"SAFETY"}})),
            Err(AiError::BadResponse)
        );
        assert_eq!(
            retry_delay(&json!({"error":{"details":[{"retryDelay":"1.5s"}]}})),
            Some(2)
        );
    }
}
