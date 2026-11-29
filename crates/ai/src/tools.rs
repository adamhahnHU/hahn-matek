//! Provider-neutral native function calling (ADR-009, Phase 4 notes).
//!
//! A tool conversation is a list of [`Message`]s after the system prompt. The router sends it to one provider per
//! round ([`crate::Router::complete_tools`]) and returns the model's [`ModelTurn`]: free text and/or [`ToolCall`]s.
//! The caller executes the calls, appends `Message::Model(turn)` + `Message::ToolResults(..)` and asks again.
//!
//! Provider rules:
//! * **Gemini 3+/4** — model turns are echoed back *verbatim* (`ModelTurn::provider_content`), so every
//!   `thoughtSignature` on `functionCall` (and text) parts goes back exactly as received. Without a raw copy the
//!   adapter rebuilds the parts from [`ToolCall::thought_signature`].
//! * **OpenAI-compatible** — the assistant message (incl. `tool_calls` and any `reasoning_content`) is echoed back;
//!   results go as `role: "tool"` messages.
//! * **Anthropic** — assistant content blocks (incl. thinking blocks and their signatures) are echoed back; results go
//!   as `tool_result` blocks.
//!
//! Because the raw echo is provider-specific, a conversation is pinned to the model that answered its first round
//! ([`Route`]); failover happens only on the first round.

use serde_json::Value;

use crate::{Part, ProviderKind, Task, Thinking, Usage};

/// A function the model may call. `parameters` is a JSON Schema (converted per provider).
#[derive(Debug, Clone, PartialEq)]
pub struct ToolDecl {
    pub name: String,
    pub description: String,
    pub parameters: Value,
}

/// Whether the model may call tools in this round.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolChoice {
    /// The model decides (`AUTO` / `"auto"`).
    Auto,
    /// Tools stay declared (the history references them) but no call is allowed (`NONE` / `"none"`).
    None,
}

/// One function call requested by the model.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolCall {
    /// Provider call id (OpenAI `tool_calls[].id`, Anthropic `tool_use.id`, Gemini `functionCall.id` or a synthetic
    /// `call_<n>` when Gemini sends none).
    pub id: String,
    pub name: String,
    /// Parsed arguments (always a JSON object; `{}` when the model sent none).
    pub args: Value,
    /// Gemini 3+/4 `thoughtSignature` of the `functionCall` part — must be echoed back with the call.
    pub thought_signature: Option<String>,
}

/// The model's answer in one round.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ModelTurn {
    /// Visible text (thought summaries excluded).
    pub text: String,
    pub calls: Vec<ToolCall>,
    /// The provider-native model message, echoed back verbatim in the next round (Gemini `content`, OpenAI assistant
    /// message, Anthropic content block array). `None` → rebuilt from `text` + `calls`.
    pub provider_content: Option<Value>,
}

/// The result of one executed call.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolResult {
    /// [`ToolCall::id`] of the call this answers.
    pub call_id: String,
    pub name: String,
    /// Tool output (sent as a JSON object; non-objects are wrapped as `{"result": …}` where a provider needs that).
    pub content: Value,
}

/// One conversation entry after the system prompt.
#[derive(Debug, Clone, PartialEq)]
pub enum Message {
    User(Vec<Part>),
    Model(ModelTurn),
    ToolResults(Vec<ToolResult>),
}

/// A tool-calling request (one round).
#[derive(Debug, Clone, PartialEq)]
pub struct ToolRequest {
    pub task: Task,
    pub system: String,
    pub messages: Vec<Message>,
    pub tools: Vec<ToolDecl>,
    pub choice: ToolChoice,
    /// Overrides [`Task::default_thinking`].
    pub thinking: Option<Thinking>,
}

impl ToolRequest {
    pub fn has_images(&self) -> bool {
        self.messages.iter().any(|m| match m {
            Message::User(parts) => parts.iter().any(|p| matches!(p, Part::Image { .. })),
            _ => false,
        })
    }

    pub fn effective_thinking(&self) -> Thinking {
        self.thinking.unwrap_or_else(|| self.task.default_thinking())
    }
}

/// The model a tool conversation is pinned to after its first round.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Route {
    pub provider: ProviderKind,
    pub base_url: String,
    pub model: String,
}

/// A successful round.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolResponse {
    pub turn: ModelTurn,
    pub route: Route,
    pub usage: Usage,
    /// True when the tier's second-vendor model answered.
    pub used_fallback: bool,
}

/// Wraps non-object tool output as `{"result": …}` (Gemini `functionResponse.response` must be an object).
pub(crate) fn as_object(v: &Value) -> Value {
    if v.is_object() {
        v.clone()
    } else {
        serde_json::json!({ "result": v })
    }
}
