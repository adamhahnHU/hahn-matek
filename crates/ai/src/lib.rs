//! `hm-ai` — provider-agnostic dual-tier AI router (ADR-009, Phase 2).

use serde::{Deserialize, Serialize};

/// Workload tier (SPEC §5.6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tier {
    /// Fast & low-cost: Vision OCR, metadata tagging, diagram bounding boxes.
    Fast,
    /// Deep math reasoning: B Csoport mutation, Modellmegoldás, parity audit.
    Reasoning,
}

/// Wire protocol of a configured provider.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderKind {
    OpenAiCompatible,
    Anthropic,
    Gemini,
}

/// Reasoning depth requested from a model; mapped per provider by the router (ADR-009).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Thinking {
    Low,
    Medium,
    High,
}

/// Role of a default within its tier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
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
    pub thinking: Thinking,
}

const GOOGLE: &str = "https://generativelanguage.googleapis.com";
const DEEPSEEK: &str = "https://api.deepseek.com";
const ANTHROPIC: &str = "https://api.anthropic.com";

const fn d(
    tier: Tier,
    role: Role,
    provider: ProviderKind,
    base_url: &'static str,
    model: &'static str,
    thinking: Thinking,
) -> ModelDefault {
    ModelDefault {
        tier,
        role,
        provider,
        base_url,
        model,
        thinking,
    }
}

/// Default model table (ADR-009, revised 2026-11-28). IDs are verified live by the Settings connection test.
pub const DEFAULT_MODELS: &[ModelDefault] = &[
    // Tier 1 — Vision OCR, tagging, diagram bounding boxes.
    d(
        Tier::Fast,
        Role::Primary,
        ProviderKind::Gemini,
        GOOGLE,
        "gemini-4-hydrogen",
        Thinking::Low,
    ),
    d(
        Tier::Fast,
        Role::Fallback,
        ProviderKind::OpenAiCompatible,
        DEEPSEEK,
        "deepseek-flash",
        Thinking::Low,
    ),
    d(
        Tier::Fast,
        Role::Selectable,
        ProviderKind::Gemini,
        GOOGLE,
        "gemini-3.5-flash-lite",
        Thinking::Low,
    ),
    d(
        Tier::Fast,
        Role::Selectable,
        ProviderKind::Anthropic,
        ANTHROPIC,
        "claude-haiku-5-5",
        Thinking::Low,
    ),
    // Tier 2 — B Csoport mutation, Modellmegoldás, parity audit.
    d(
        Tier::Reasoning,
        Role::Primary,
        ProviderKind::Gemini,
        GOOGLE,
        "gemini-4-carbon",
        Thinking::High,
    ),
    d(
        Tier::Reasoning,
        Role::Fallback,
        ProviderKind::OpenAiCompatible,
        DEEPSEEK,
        "deepseek-v4-pro",
        Thinking::High,
    ),
    d(
        Tier::Reasoning,
        Role::Selectable,
        ProviderKind::Gemini,
        GOOGLE,
        "gemini-4-hydrogen",
        Thinking::High,
    ),
    d(
        Tier::Reasoning,
        Role::Selectable,
        ProviderKind::Anthropic,
        ANTHROPIC,
        "claude-sonnet-5-5",
        Thinking::High,
    ),
];

/// The default with a given role for a tier (Primary and Fallback always exist).
pub fn default_for(tier: Tier, role: Role) -> Option<&'static ModelDefault> {
    DEFAULT_MODELS.iter().find(|m| m.tier == tier && m.role == role)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_tier_has_primary_and_second_vendor_fallback() {
        for tier in [Tier::Fast, Tier::Reasoning] {
            let primary = default_for(tier, Role::Primary).expect("primary");
            let fallback = default_for(tier, Role::Fallback).expect("fallback");
            assert_ne!(
                primary.provider, fallback.provider,
                "fallback must be another vendor"
            );
        }
        assert_eq!(
            default_for(Tier::Fast, Role::Primary).map(|m| m.model),
            Some("gemini-4-hydrogen")
        );
        assert_eq!(
            default_for(Tier::Reasoning, Role::Primary).map(|m| m.model),
            Some("gemini-4-carbon")
        );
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
