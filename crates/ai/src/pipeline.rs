//! Pipeline inputs/outputs (SPEC §5.6, ADR-007, ADR-009). Content travels as Markdown-math (see
//! `hm_math_core::doc`); `hm-app` converts sheet items to and from these types.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Addendum B. Phase 2 uses `NumbersOnly` for whole-sheet B Csoport; `StoryAndNumbers` is Phase 3.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MutationMode {
    /// „Számok cseréje” — same wording and structure, fresh parameters.
    NumbersOnly,
    /// „Új szöveges keret” — new everyday story + numbers, identical mathematical model (Phase 3).
    StoryAndNumbers,
}

/// One Group A problem handed to the mutation pipeline.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProblemForAi {
    pub statement_md: String,
    pub solution_md: Option<String>,
    pub evfolyam: u8,
    /// `temakor_fo` code, e.g. `szamelmelet_algebra`.
    pub temakor_fo: String,
    pub temakor_al: Option<String>,
    pub nehezseg: u8,
    pub points: Option<u32>,
    /// Parametric diagrams attached to the problem: (figure id, `DiagramSpec` JSON).
    pub diagrams: Vec<DiagramParams>,
    /// True if the problem has a raster figure that cannot be updated automatically.
    pub has_static_figure: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DiagramParams {
    pub id: String,
    pub spec: Value,
}

/// Result of `mutate_single_problem`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MutationOutcome {
    pub statement_md: String,
    pub solution_md: Option<String>,
    /// Updated parametric diagram specs (same ids as the input).
    pub diagrams: Vec<DiagramParams>,
    /// Deterministic verifier verdict for the returned draft.
    pub verified: bool,
    /// Hungarian reasons for the amber badge (empty if verified).
    pub reasons_hu: Vec<String>,
    pub attempts: u8,
    pub family: Option<String>,
}

/// Sheet-level difficulty parity (SPEC §5.6 step 5).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export)]
pub struct ParityReport {
    pub balanced: bool,
    pub score_a: f32,
    pub score_b: f32,
    /// Item ids (B) whose difficulty deviates noticeably from their A pair.
    pub outliers: Vec<String>,
}

/// Modellmegoldás in the four mandated sections (SPEC §5.6 Pipeline B), each Markdown-math.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelSolution {
    /// Értelmezési tartomány / feltételek (if applicable).
    pub domain_md: Option<String>,
    /// Alkalmazott tételek, összefüggések.
    pub theorems_md: String,
    /// Részletes számítási lépések.
    pub steps_md: String,
    /// Ellenőrzés és szöveges válasz.
    pub answer_md: String,
}
