//! Deterministic Group B sanity verifier (ADR-007). Public contract used by `hm-ai`'s mutation pipeline.
//!
//! Flow: stage 1 (Tier 2) classifies the Group A problem into a *family* with family-specific `params`;
//! [`derive_invariants`] recomputes the invariants of A locally (never trusting the model); stage 2 returns a
//! [`MutationCandidate`] for B; [`verify`] recomputes everything with exact arithmetic and returns a [`Verdict`].

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Outcome of verifying one mutated problem.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "verdict", rename_all = "snake_case")]
pub enum Verdict {
    /// Every deterministic check passed.
    Pass,
    /// At least one check failed — retry with `reasons` fed back to the model (max 3 attempts).
    Fail { reasons: Vec<FailReason> },
    /// The family cannot be verified deterministically (`generic`): never silently green — the UI shows the amber
    /// "Kézi ellenőrzés javasolt" badge. Retrying does not help.
    Unverifiable { reasons: Vec<FailReason> },
}

impl Verdict {
    pub fn is_pass(&self) -> bool {
        matches!(self, Verdict::Pass)
    }

    pub fn reasons(&self) -> &[FailReason] {
        match self {
            Verdict::Pass => &[],
            Verdict::Fail { reasons } | Verdict::Unverifiable { reasons } => reasons,
        }
    }
}

/// One concrete reason a mutation was rejected.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FailReason {
    /// Stable machine code, e.g. `triangle_inequality`, `zero_denominator`, `non_integer_root`.
    pub code: String,
    /// Precise sentence fed back to the Tier 2 model on retry.
    pub detail_en: String,
    /// Sentence shown on the amber "Kézi ellenőrzés javasolt" badge.
    pub detail_hu: String,
}

/// Invariants of the Group A problem that Group B must preserve. Computed locally by [`derive_invariants`];
/// unknown/irrelevant flags stay `false`/`None`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Invariants {
    /// All real roots/solutions are integers.
    pub integer_roots: bool,
    /// All real roots/solutions are rational.
    pub rational_roots: bool,
    /// Number of distinct real solutions (e.g. quadratic with D > 0 → 2).
    pub real_solution_count: Option<u8>,
    /// Discrete quantities (people, coins, ages …) must be positive integers.
    pub positive_integer_quantities: bool,
    /// Angles are "special" (multiples of 30° or 45°) so exact trig values exist.
    pub special_angles: bool,
}

/// A Group B draft as returned by the Tier 2 model (structured output).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MutationCandidate {
    /// Family code from [`families`], e.g. `quadratic_eq`.
    pub family: String,
    /// Family-specific parameters (shape: `FamilyInfo::params_schema`).
    pub params: Value,
    /// The model's claimed solution (shape: `FamilyInfo::solution_schema`). Recomputed, never trusted.
    pub claimed_solution: Value,
    /// Every math segment of the B statement (canonical LaTeX) — notation-linted.
    pub statement_latex: Vec<String>,
}

/// A verifiable problem family (ADR-007 §2).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FamilyInfo {
    pub code: &'static str,
    /// What the family covers and how `params` / `claimed_solution` are shaped (English, goes into prompts).
    pub description_en: &'static str,
    /// JSON Schema for `params` (used for provider structured output + local validation).
    pub params_schema: Value,
    /// JSON Schema for `claimed_solution`.
    pub solution_schema: Value,
}

/// Structural difficulty metrics used for the A/B parity badge.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DifficultyProfile {
    /// Comparable scalar (higher = harder). Same family + same structure ⇒ comparable values.
    pub score: f64,
    /// Estimated solution steps.
    pub steps: u8,
    /// Largest absolute number appearing in params/solution (magnitude effect on difficulty).
    pub magnitude: f64,
}

/// All supported families (the router lists these codes in the stage-1 prompt).
pub fn families() -> Vec<FamilyInfo> {
    Vec::new() // CONTRACT STUB — implemented by the math-core workstream.
}

/// Recomputes the invariants of a Group A problem from its classified params.
pub fn derive_invariants(family: &str, params: &Value) -> Invariants {
    let _ = (family, params);
    Invariants::default() // CONTRACT STUB
}

/// Verifies a Group B candidate against the A invariants (and the candidate's own internal consistency).
pub fn verify(candidate: &MutationCandidate, invariants: &Invariants) -> Verdict {
    let _ = (candidate, invariants);
    Verdict::Unverifiable { reasons: Vec::new() } // CONTRACT STUB
}

/// Difficulty metrics for parity comparison.
pub fn difficulty_profile(family: &str, params: &Value, nehezseg: u8) -> DifficultyProfile {
    let _ = (family, params);
    DifficultyProfile {
        score: f64::from(nehezseg),
        steps: 0,
        magnitude: 0.0,
    } // CONTRACT STUB
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verdict_serializes_with_tag() {
        let v = Verdict::Fail {
            reasons: vec![FailReason {
                code: "triangle_inequality".into(),
                detail_en: "a + b must be greater than c (2 + 3 <= 9)".into(),
                detail_hu: "A háromszög-egyenlőtlenség nem teljesül (2 + 3 ≤ 9).".into(),
            }],
        };
        let json = serde_json::to_string(&v).unwrap();
        assert!(json.starts_with(r#"{"verdict":"fail""#), "{json}");
        assert!(!v.is_pass());
        assert!(Verdict::Pass.is_pass());
    }
}
