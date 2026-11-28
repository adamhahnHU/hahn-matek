//! `hm-ai` — provider-agnostic dual-tier AI router (ADR-009, Phase 2).

pub mod pipeline;
pub mod settings;

use serde::{Deserialize, Serialize};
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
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
}

impl Task {
    pub fn tier(self) -> Tier {
        match self {
            Task::Ocr => Tier::Fast,
            Task::GroupBMutation | Task::ModelSolution => Tier::Reasoning,
        }
    }

    /// Default thinking level. Always sent explicitly: Gemini 4's server default is `HIGH`.
    pub fn default_thinking(self) -> Thinking {
        match self {
            Task::Ocr => Thinking::Low,
            Task::GroupBMutation => Thinking::Medium,
            Task::ModelSolution => Thinking::High,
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

#[cfg(test)]
mod tests {
    use super::*;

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
