//! `hm-ai` — provider-agnostic dual-tier AI router (ADR-009, Phase 2).
//!
//! * [`Router`] resolves a [`Task`] to its tier's configured model, enforces vision capability, fetches the key from a
//!   [`secrets::SecretStore`], calls one of the three wire [`adapters`], validates structured JSON locally (one repair
//!   retry) and fails over to the tier's second-vendor model on outages.
//! * [`pipeline`]: B Csoport mutation (verifier-gated, ADR-007), whole-sheet Group B + parity, Modellmegoldás.
//! * [`settings`]: teacher-editable configuration, IPC views, connection test.
//! * [`tools`] + [`Router::complete_tools`]: provider-neutral native function calling (Gemini `functionCall` with
//!   `thoughtSignature` echo, OpenAI-compatible `tool_calls`, Anthropic `tool_use`).
//! * [`import_review`]: token-sparing review of Word imports (ADR-029): deterministic triage + edit plans.
//! * [`composer`]: AI Feladatsor Összeállító (Addendum C) — `search_bank` tool loop, `INV-AI-NO-FABRICATION`.
//!
//! Network calls happen only here (and in `hm-capture`); every test mocks HTTP with `wiremock`.

pub mod adapters;
pub mod composer;
pub mod debug;
pub mod error;
pub mod exam_import;
pub mod figure_policy;
pub mod figure_redraw;
pub mod import_review;
pub mod markdown;
pub mod ocr;
pub mod pipeline;
pub mod prompts;
pub mod router;
pub mod schema;
pub mod secrets;
pub mod settings;
pub mod tools;
mod variant_figure;

pub use error::AiError;
pub use router::Router;
pub use secrets::{KeyringStore, MemoryStore, SecretStore, best_available};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

/// Workload tier (SPEC §5.6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Tier {
    /// Fast & low-cost: Vision OCR, metadata tagging, diagram bounding boxes.
    Fast,
    /// Deep math reasoning: B Csoport mutation, Modellmegoldás, parity audit.
    Reasoning,
}

/// Wire protocol of a configured provider.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ProviderKind {
    OpenAiCompatible,
    Anthropic,
    Gemini,
}

/// Reasoning depth requested from a model; mapped per provider by the router (ADR-009).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Thinking {
    Low,
    Medium,
    High,
}

/// A pipeline task; the thinking level is chosen per task, not per model (ADR-009 rev. 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Task {
    /// Vision OCR, metadata tagging, diagram bounding boxes.
    Ocr,
    /// B Csoport mutation (verifier-gated).
    GroupBMutation,
    /// Modellmegoldás and the difficulty-parity audit.
    ModelSolution,
    /// AI Feladatsor Összeállító: tool-calling worksheet composer (Addendum C), text only.
    Compose,
}

impl Task {
    pub fn tier(self) -> Tier {
        match self {
            Task::Ocr | Task::Compose => Tier::Fast,
            Task::GroupBMutation | Task::ModelSolution => Tier::Reasoning,
        }
    }

    /// Default thinking level. Always sent explicitly: Gemini 4's server default is `HIGH`.
    pub fn default_thinking(self) -> Thinking {
        match self {
            Task::Ocr => Thinking::Low,
            Task::GroupBMutation | Task::Compose => Thinking::Medium,
            Task::ModelSolution => Thinking::High,
        }
    }

    /// Stable code (debug log).
    pub fn code(self) -> &'static str {
        match self {
            Task::Ocr => "ocr",
            Task::GroupBMutation => "group_b_mutation",
            Task::ModelSolution => "model_solution",
            Task::Compose => "compose",
        }
    }

    /// Whether requests for this task carry images.
    pub fn needs_vision(self) -> bool {
        matches!(self, Task::Ocr)
    }
}

/// Gemini 4: thinking tokens count toward the output cap, so every call sets at least this much.
pub const GEMINI_MIN_MAX_OUTPUT_TOKENS: u32 = 32_768;
const _: () = assert!(
    GEMINI_MIN_MAX_OUTPUT_TOKENS >= 32_768,
    "ADR-009: Gemini 4 output cap"
);

/// Role of a default within its tier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Role {
    /// Used unless the teacher changes Settings.
    Primary,
    /// Second vendor: automatic failover and budget mode (only active once its key is entered).
    Fallback,
    /// Offered in the Settings picker.
    Selectable,
}

/// A default model choice; editable in Settings (ADR-009).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelDefault {
    pub tier: Tier,
    pub role: Role,
    pub provider: ProviderKind,
    pub base_url: &'static str,
    pub model: &'static str,
    /// Accepts image input. Image-bearing requests are never routed to a model without vision.
    pub vision: bool,
}

const GOOGLE: &str = "https://generativelanguage.googleapis.com";
const DEEPSEEK: &str = "https://api.deepseek.com";
const ANTHROPIC: &str = "https://api.anthropic.com";

#[rustfmt::skip]
const fn d(tier: Tier, role: Role, provider: ProviderKind, base_url: &'static str, model: &'static str, vision: bool) -> ModelDefault {
    ModelDefault { tier, role, provider, base_url, model, vision }
}

/// Default model table (ADR-009 revision 3, official IDs verified 2026-11-28).
#[rustfmt::skip]
pub const DEFAULT_MODELS: &[ModelDefault] = &[
    // Tier 1 — Vision OCR, tagging, diagram bounding boxes (thinking LOW).
    d(Tier::Fast, Role::Primary, ProviderKind::Gemini, GOOGLE, "gemini-4-hydrogen", true),
    d(Tier::Fast, Role::Fallback, ProviderKind::OpenAiCompatible, DEEPSEEK, "deepseek-flash", true),
    d(Tier::Fast, Role::Selectable, ProviderKind::Gemini, GOOGLE, "gemini-3.5-flash-lite", true),
    d(Tier::Fast, Role::Selectable, ProviderKind::Anthropic, ANTHROPIC, "claude-haiku-5-5", true),
    // Tier 2 — B Csoport (MEDIUM), Modellmegoldás / parity (HIGH).
    d(Tier::Reasoning, Role::Primary, ProviderKind::Gemini, GOOGLE, "gemini-4-hydrogen", true),
    d(Tier::Reasoning, Role::Fallback, ProviderKind::OpenAiCompatible, DEEPSEEK, "deepseek-v4-pro", false),
    d(Tier::Reasoning, Role::Selectable, ProviderKind::Gemini, GOOGLE, "gemini-4-carbon", true),
    d(Tier::Reasoning, Role::Selectable, ProviderKind::Anthropic, ANTHROPIC, "claude-sonnet-5-5", true),
];

/// The default with a given role for a tier (Primary and Fallback always exist).
pub fn default_for(tier: Tier, role: Role) -> Option<&'static ModelDefault> {
    DEFAULT_MODELS.iter().find(|m| m.tier == tier && m.role == role)
}

/// Models that may serve a task: same tier, and vision-capable when the task carries images.
pub fn eligible_models(task: Task) -> impl Iterator<Item = &'static ModelDefault> {
    DEFAULT_MODELS
        .iter()
        .filter(move |m| m.tier == task.tier() && (!task.needs_vision() || m.vision))
}

/// Whether a model accepts image input. Known IDs come from [`DEFAULT_MODELS`]; unknown custom IDs are treated as
/// vision-capable only for Gemini and Anthropic (all their current chat models accept images), never for
/// OpenAI-compatible hosts, where text-only models are common (e.g. `deepseek-v4-pro`).
pub fn vision_capable(provider: ProviderKind, model: &str) -> bool {
    match DEFAULT_MODELS.iter().find(|m| m.model == model) {
        Some(m) => m.vision,
        None => matches!(provider, ProviderKind::Gemini | ProviderKind::Anthropic),
    }
}

/// One user content part.
#[derive(Debug, Clone, PartialEq)]
pub enum Part {
    Text(String),
    Image { mime: String, bytes: Vec<u8> },
}

/// A provider-neutral request. Prompt order is stable-first: `system` (constant per task) → schema → `parts`
/// (per-request content), so Gemini's implicit prefix caching can hit.
#[derive(Debug, Clone, PartialEq)]
pub struct AiRequest {
    pub task: Task,
    pub system: String,
    pub parts: Vec<Part>,
    /// JSON Schema for structured output; the answer is validated locally against it.
    pub schema: Option<Value>,
    /// Overrides [`Task::default_thinking`].
    pub thinking: Option<Thinking>,
    /// Stable id of the system prompt for the debug log (default: the task code).
    pub prompt_id: Option<String>,
    /// Pipeline attempt number for the debug log (variant retries).
    pub attempt: Option<u8>,
}

impl AiRequest {
    pub fn new(task: Task, system: impl Into<String>) -> Self {
        Self {
            task,
            system: system.into(),
            parts: Vec::new(),
            schema: None,
            thinking: None,
            prompt_id: None,
            attempt: None,
        }
    }

    pub fn prompt_id(mut self, id: impl Into<String>) -> Self {
        self.prompt_id = Some(id.into());
        self
    }

    pub fn attempt(mut self, attempt: u8) -> Self {
        self.attempt = Some(attempt);
        self
    }

    pub fn text(mut self, text: impl Into<String>) -> Self {
        self.parts.push(Part::Text(text.into()));
        self
    }

    pub fn image(mut self, mime: impl Into<String>, bytes: Vec<u8>) -> Self {
        self.parts.push(Part::Image {
            mime: mime.into(),
            bytes,
        });
        self
    }

    pub fn schema(mut self, schema: Value) -> Self {
        self.schema = Some(schema);
        self
    }

    pub fn thinking(mut self, thinking: Thinking) -> Self {
        self.thinking = Some(thinking);
        self
    }

    pub fn has_images(&self) -> bool {
        self.parts.iter().any(|p| matches!(p, Part::Image { .. }))
    }

    pub fn effective_thinking(&self) -> Thinking {
        self.thinking.unwrap_or_else(|| self.task.default_thinking())
    }
}

/// Token usage (summed over the repair retry, if any), from the vendor's usage fields.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Usage {
    pub input_tokens: u64,
    /// Includes thinking tokens where the provider reports them separately.
    pub output_tokens: u64,
    /// Thinking/reasoning tokens (part of `output_tokens`): Gemini `thoughtsTokenCount`, DeepSeek
    /// `completion_tokens_details.reasoning_tokens`.
    #[serde(default)]
    pub thinking_tokens: u64,
    /// Prompt tokens served from the vendor's (implicit) cache (part of `input_tokens`).
    #[serde(default)]
    pub cached_input_tokens: u64,
}

impl Usage {
    /// Field-wise sum (repair retries, multi-call pipelines).
    pub fn add(&self, o: &Usage) -> Usage {
        Usage {
            input_tokens: self.input_tokens + o.input_tokens,
            output_tokens: self.output_tokens + o.output_tokens,
            thinking_tokens: self.thinking_tokens + o.thinking_tokens,
            cached_input_tokens: self.cached_input_tokens + o.cached_input_tokens,
        }
    }
}

/// A successful answer.
#[derive(Debug, Clone, PartialEq)]
pub struct AiResponse {
    /// Parsed and schema-validated JSON (only when the request had a schema).
    pub json: Option<Value>,
    pub text: String,
    /// Model ID that produced the answer.
    pub model: String,
    pub provider: ProviderKind,
    pub usage: Usage,
    /// True when the tier's second-vendor model answered (failover, vision routing or budget mode).
    pub used_fallback: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vision_capability_lookup() {
        assert!(vision_capable(ProviderKind::Gemini, "gemini-4-hydrogen"));
        assert!(!vision_capable(ProviderKind::OpenAiCompatible, "deepseek-v4-pro"));
        assert!(vision_capable(ProviderKind::OpenAiCompatible, "deepseek-flash"));
        assert!(vision_capable(ProviderKind::Anthropic, "claude-custom-9"));
        assert!(!vision_capable(
            ProviderKind::OpenAiCompatible,
            "some-custom-model"
        ));
    }

    #[test]
    fn hydrogen_is_primary_for_both_tiers_with_second_vendor_fallback() {
        for tier in [Tier::Fast, Tier::Reasoning] {
            let primary = default_for(tier, Role::Primary).expect("primary");
            let fallback = default_for(tier, Role::Fallback).expect("fallback");
            assert_eq!(primary.model, "gemini-4-hydrogen");
            assert_ne!(
                primary.provider, fallback.provider,
                "fallback must be another vendor"
            );
        }
        assert!(
            DEFAULT_MODELS
                .iter()
                .any(|m| m.model == "gemini-4-carbon" && m.role == Role::Selectable)
        );
    }

    #[test]
    fn thinking_levels_per_task() {
        assert_eq!(Task::Ocr.default_thinking(), Thinking::Low);
        assert_eq!(Task::GroupBMutation.default_thinking(), Thinking::Medium);
        assert_eq!(Task::ModelSolution.default_thinking(), Thinking::High);
        assert_eq!(Task::Compose.default_thinking(), Thinking::Medium);
        assert_eq!(Task::Compose.tier(), Tier::Fast);
        assert!(!Task::Compose.needs_vision());
    }

    #[test]
    fn text_only_models_never_serve_vision_tasks() {
        assert!(eligible_models(Task::Ocr).all(|m| m.vision));
        assert!(!eligible_models(Task::Ocr).any(|m| m.model == "deepseek-v4-pro"));
        assert!(eligible_models(Task::ModelSolution).any(|m| m.model == "deepseek-v4-pro"));
    }

    #[test]
    fn exactly_one_primary_per_tier_and_https_only() {
        for tier in [Tier::Fast, Tier::Reasoning] {
            let n = DEFAULT_MODELS
                .iter()
                .filter(|m| m.tier == tier && m.role == Role::Primary)
                .count();
            assert_eq!(n, 1);
        }
        assert!(DEFAULT_MODELS.iter().all(|m| m.base_url.starts_with("https://")));
    }
}
