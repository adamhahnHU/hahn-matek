//! Pipeline inputs/outputs (SPEC §5.6, ADR-007, ADR-009, ADR-017). Content travels as Markdown-math (see
//! `hm_math_core::doc`); `hm-app` converts sheet items to and from these types.
//!
//! **Variant contract (ADR-017).** One structured call per attempt: the model states the intent of the problem and its
//! plan for clean numbers, classifies the original into a verifier family, writes the new statement, updates every
//! dependent part (parametric figures and the answer space as *exact per-object leaf schemas*, the worked solution),
//! lists its final answers and proves them with numeric `checks`. `hm_math_core::verify::verify_variant` recomputes
//! the family and every check exactly; failures go back to the model (max [`MAX_ATTEMPTS`]); missing evidence ends
//! amber, never green.

use std::collections::BTreeSet;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

use hm_math_core::verify::{
    COVERAGE_CODES, DifficultyProfile, FailReason, FamilyInfo, FinalAnswer, Invariants, MutationCandidate,
    NumericCheck, Verdict,
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::prompts;
use crate::variant_figure::{self, EditLevel};
use crate::{AiError, AiRequest, Router, Task};

/// Addendum B. Whole-sheet B Csoport always uses `NumbersOnly`; the per-card „Másik változat” offers both modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MutationMode {
    /// „Számok cseréje” — same wording and structure, fresh parameters.
    NumbersOnly,
    /// „Új szöveges keret” — new everyday story + numbers, identical mathematical model; same family code enforced.
    StoryAndNumbers,
}

impl MutationMode {
    fn code(self) -> &'static str {
        match self {
            MutationMode::NumbersOnly => "numbers_only",
            MutationMode::StoryAndNumbers => "story_and_numbers",
        }
    }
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
    /// True if the problem has a figure that cannot be updated automatically: a raster image, or a parametric
    /// figure whose data the variant must not change (`figure_policy` = static).
    pub has_static_figure: bool,
    /// Static parametric figures, sent read-only so that the variant stays consistent with the data they show.
    #[serde(default)]
    pub static_diagrams: Vec<DiagramParams>,
    /// The task's answer spaces that carry problem data (value table, coordinate ranges, short-answer unit), in the
    /// store's `AnswerSpace` JSON. Spaces without data (lines, grid, blank) are not listed.
    #[serde(default)]
    pub answer_spaces: Vec<AnswerSpaceForAi>,
}

/// One answer space handed to the variant (ADR-017 §2).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnswerSpaceForAi {
    /// Where it is printed, for the prompt: `after the whole task`, `under sub-part b)`.
    pub place: String,
    /// `AnswerSpace` JSON.
    pub space: Value,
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
    /// Updated parametric diagram specs (same ids as the input; a figure whose update failed is left out).
    pub diagrams: Vec<DiagramParams>,
    /// Updated answer spaces, aligned with `ProblemForAi::answer_spaces` (`None` = keep the original: not updated).
    #[serde(default)]
    pub answer_spaces: Vec<Option<Value>>,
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

/// Max variant attempts per problem (SPEC §5.6 step 4).
pub const MAX_ATTEMPTS: u8 = 3;
/// Attempts after which a draft whose only problem is missing evidence (no wrong number) is shipped amber.
pub const MAX_COVERAGE_ATTEMPTS: u8 = 2;
/// Group B concurrency (bounded to stay inside free-tier rate limits).
pub const GROUP_B_CONCURRENCY: usize = 3;
/// Parity tolerance per pair: relative to A's score, with an absolute floor.
pub const PARITY_REL_TOLERANCE: f64 = 0.15;
pub const PARITY_ABS_TOLERANCE: f64 = 0.5;

const HU_REJECTED: &str = "Az automatikus ellenőrzés nem fogadta el a változatot – kézi ellenőrzés javasolt.";
/// Addendum B.2 copy for a raster figure that cannot follow the new numbers.
pub const HU_STATIC_FIGURE: &str = "Az ábra nem frissült automatikusan — ellenőrizze a számokat!";
const HU_FAMILY_CHANGED: &str = "Az új változat más feladattípusba került, mint az eredeti feladat.";
const HU_DIAGRAM_MISMATCH: &str = "Az ábra adatai nem frissültek megfelelően az új számokhoz.";
const HU_FIGURE_INVALID: &str =
    "Az ábra az új számokkal nem rajzolható meg (például nem teljesül a háromszög-egyenlőtlenség).";
const HU_FIGURE_REF: &str = "Az új feladatszövegből kimaradt az ábra helye.";
const HU_FIGURE_LAYOUT: &str =
    "Az új feladatszövegből kimaradt egy ábrafelirat, vagy szétesett az egymás mellé tett ábrák sora.";
const HU_FIGURE_STRUCTURE: &str = "Az új változat ábrája más típusú feladatot mutat, mint az eredeti (például más függvénytípust vagy diagramot).";
const HU_SUBPARTS: &str = "Az új változatban más a részkérdések száma, mint az eredetiben.";
const HU_IDENTICAL: &str = "A változat szövege megegyezik az eredetivel.";
const HU_ANSWER_SPACE: &str = "A válaszhely adatai (például az értéktáblázat) nem frissültek megfelelően.";

/// The deterministic gate used by the pipelines. [`MathCoreVerifier`] delegates to `hm_math_core::verify`; tests
/// substitute stubs.
pub trait Verifier: Send + Sync {
    fn families(&self) -> Vec<FamilyInfo>;
    fn derive_invariants(&self, family: &str, params: &Value) -> Invariants;
    /// Family verifier (+ notation lint) only.
    fn verify(&self, candidate: &MutationCandidate, invariants: &Invariants) -> Verdict;
    fn difficulty_profile(&self, family: &str, params: &Value, nehezseg: u8) -> DifficultyProfile;

    /// ADR-017: family verdict (an `Unverifiable` family contributes nothing) + the recomputed numeric checks and the
    /// coverage of the final answers. Same rule as `hm_math_core::verify::verify_variant`.
    fn verify_variant(
        &self,
        candidate: &MutationCandidate,
        invariants: &Invariants,
        checks: &[NumericCheck],
        answers: &[FinalAnswer],
    ) -> Verdict {
        hm_math_core::verify::combine_variant(self.verify(candidate, invariants), candidate, checks, answers)
    }

    /// Whether an updated parametric figure can be drawn (`hm_diagrams::render`); `Some` reason otherwise.
    fn check_figure(&self, id: &str, spec: &Value) -> Option<FailReason> {
        let err = match serde_json::from_value::<hm_diagrams::DiagramSpec>(spec.clone()) {
            Ok(s) => match hm_diagrams::render(&s) {
                Ok(_) => return None,
                Err(e) => e.to_string(),
            },
            Err(e) => format!("the values do not form a valid figure ({e})"),
        };
        Some(FailReason {
            code: "figure_invalid".into(),
            detail_en: format!("figure `{id}` cannot be drawn with the new values: {err}"),
            detail_hu: HU_FIGURE_INVALID.into(),
        })
    }
}

/// Production verifier (ADR-007).
#[derive(Debug, Default, Clone, Copy)]
pub struct MathCoreVerifier;

impl Verifier for MathCoreVerifier {
    fn families(&self) -> Vec<FamilyInfo> {
        hm_math_core::verify::families()
    }
    fn derive_invariants(&self, family: &str, params: &Value) -> Invariants {
        hm_math_core::verify::derive_invariants(family, params)
    }
    fn verify(&self, candidate: &MutationCandidate, invariants: &Invariants) -> Verdict {
        hm_math_core::verify::verify(candidate, invariants)
    }
    fn difficulty_profile(&self, family: &str, params: &Value, nehezseg: u8) -> DifficultyProfile {
        hm_math_core::verify::difficulty_profile(family, params, nehezseg)
    }
}

// ------------------------------------------------------------------ editable objects (figures, answer space)

/// Keys of figure/answer-space JSON that define the *structure* and are never handed to the model.
const FIXED_KEYS: &[&str] = &[
    "kind",
    "template",
    "type",
    "shape",
    "altitude",
    "median",
    "bisector",
    "blank_labels",
    "set_count",
    "label_every",
    "shaded",
    // Solids (A.6): base side count and section type are structure.
    "n",
    "section",
    // Venn layout, number-line student blank (A.7) and tree orientation (A.8) are structure, not data.
    "layout",
    "blank",
    "orientation",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LeafKind {
    Number,
    Integer,
    Text,
}

/// One value the model may change: JSON pointer into the original object + flat property name.
#[derive(Debug, Clone)]
struct Leaf {
    pointer: String,
    name: String,
    kind: LeafKind,
}

/// A figure or an answer space, flattened into its changeable leaves (exact schema per object, ADR-017 §2).
#[derive(Debug, Clone)]
struct Editable {
    /// Property name in the answer: `figure_1`, … under `figures`; `answer_space_1`, … under `answer_spaces`.
    key: String,
    /// The figure id (`None` for an answer space).
    figure_id: Option<String>,
    /// Index into `ProblemForAi::answer_spaces` (answer spaces only) and where it is printed.
    answer: Option<(usize, String)>,
    original: Value,
    leaves: Vec<Leaf>,
    /// Figures only: leaves, or the whole spec as JSON text (ADR-032). Answer spaces are always leaves.
    level: EditLevel,
}

fn collect_leaves(v: &Value, pointer: &str, name: &str, out: &mut Vec<Leaf>) {
    match v {
        Value::Object(map) => {
            for (k, child) in map {
                if FIXED_KEYS.contains(&k.as_str()) {
                    continue;
                }
                let p = format!("{pointer}/{}", k.replace('~', "~0").replace('/', "~1"));
                let n = if name.is_empty() {
                    k.clone()
                } else {
                    format!("{name}.{k}")
                };
                collect_leaves(child, &p, &n, out);
            }
        }
        Value::Array(arr) => {
            for (i, child) in arr.iter().enumerate() {
                collect_leaves(child, &format!("{pointer}/{i}"), &format!("{name}.{i}"), out);
            }
        }
        Value::Number(n) => out.push(Leaf {
            pointer: pointer.to_string(),
            name: name.to_string(),
            kind: if n.is_f64() {
                LeafKind::Number
            } else {
                LeafKind::Integer
            },
        }),
        Value::String(_) => out.push(Leaf {
            pointer: pointer.to_string(),
            name: name.to_string(),
            kind: LeafKind::Text,
        }),
        Value::Bool(_) | Value::Null => {}
    }
}

/// Which leaves of a figure the model may change, for kinds whose structure is made of references (ids, point
/// definitions) or style switches: only data and labels (plan A.9; geometry positions stay, ADR-023 §5).
fn leaf_allowed(kind: &str, name: &str) -> bool {
    let parts: Vec<&str> = name.split('.').collect();
    let idx = |k: usize| parts.get(k).is_some_and(|p| p.parse::<usize>().is_ok());
    match kind {
        // Labels, and the numbers of the construction (ADR-032): free point positions, ratios, radii and angles,
        // so the drawing can follow new lengths. Ids and references stay.
        "geometry" => {
            (parts.len() == 3
                && (parts[0] == "points" || parts[0] == "objects")
                && idx(1)
                && parts[2] == "label")
                || (parts.len() == 4
                    && parts[0] == "points"
                    && idx(1)
                    && parts[2] == "def"
                    && matches!(
                        parts[3],
                        "x" | "y" | "t" | "r" | "angle_deg" | "degrees" | "start_deg"
                    ))
        }
        "graph" => {
            parts.len() == 3
                && (parts[0] == "edges" || parts[0] == "vertices")
                && idx(1)
                && parts[2] == "label"
        }
        // A tree keeps its shape: only node names, edge probabilities, leaf results and the start label change.
        "tree" => name == "root" || matches!(parts.last(), Some(&"label" | &"prob" | &"result")),
        "chart" => match parts[0] {
            "categories" | "raw" | "points" | "five_number" => true,
            "series" => parts.len() >= 3 && idx(1) && (parts[2] == "values" || parts[2] == "name"),
            "x_title" | "y_title" | "y_min" | "y_max" | "y_step" | "x_min" | "x_max" | "x_step" => {
                parts.len() == 1
            }
            _ => false,
        },
        _ => true,
    }
}

/// Figure quantities before and after the variant for the figure ↔ text check (plan A.9): numeric data leaves, the
/// numbers inside labels, and chart totals and counts. Only for the kinds the check covers.
/// Labelled dimensions of a solid (`shape`: label keys `a b c m r`) or a triangle (side labels against `sides`).
fn labelled_dimensions(
    original: &Value,
    new: &Value,
) -> Vec<hm_math_core::verify::figures::LabelledDimension> {
    use hm_math_core::verify::figures::LabelledDimension;
    let mut out = Vec::new();
    let mut push = |what: &str, lp: &str, vp: &str| {
        let s = |v: &Value, p: &str| v.pointer(p).and_then(Value::as_str).unwrap_or("").to_string();
        let f = |v: &Value, p: &str| v.pointer(p).and_then(Value::as_f64);
        if let (Some(old_value), Some(new_value)) = (f(original, vp), f(new, vp)) {
            out.push(LabelledDimension {
                what: what.to_string(),
                old_label: s(original, lp),
                old_value,
                new_label: s(new, lp),
                new_value,
            });
        }
    };
    match original.get("kind").and_then(Value::as_str) {
        Some("shape") => {
            for (key, field) in [("a", "a"), ("b", "b"), ("c", "c"), ("m", "h"), ("r", "r")] {
                push(key, &format!("/labels/{key}"), &format!("/{field}"));
            }
        }
        Some("triangle") => {
            // The sides the renderer draws (right: c = hypot(a, b); isosceles: b = a; equilateral: all a), not the
            // stored ones it ignores.
            let drawn = |v: &Value| -> Option<[f64; 3]> {
                let t: hm_diagrams::TriangleTemplate =
                    serde_json::from_value(v.get("template")?.clone()).ok()?;
                let s: [f64; 3] = serde_json::from_value(v.get("sides")?.clone()).ok()?;
                hm_diagrams::effective_sides(t, s).ok()
            };
            let label = |v: &Value, i: usize| {
                v.pointer(&format!("/side_labels/{i}"))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string()
            };
            match (drawn(original), drawn(new)) {
                (Some(o), Some(n)) => {
                    for (i, side) in ["a", "b", "c"].iter().enumerate() {
                        out.push(LabelledDimension {
                            what: (*side).to_string(),
                            old_label: label(original, i),
                            old_value: o[i],
                            new_label: label(new, i),
                            new_value: n[i],
                        });
                    }
                }
                _ => {
                    for (i, side) in ["a", "b", "c"].iter().enumerate() {
                        push(side, &format!("/side_labels/{i}"), &format!("/sides/{i}"));
                    }
                }
            }
        }
        _ => {}
    }
    out
}

/// Which figure quantities are data the statement may quote (A.9). Axis ranges, steps and counts are drawing
/// choices: a "5" in the text must not tie them to the statement.
fn text_checked(kind: &str, name: &str) -> bool {
    let parts: Vec<&str> = name.split('.').collect();
    match kind {
        // Marked points (coordinates and labels) and the plotted formulas.
        "coordinate" => matches!(parts.first(), Some(&"points" | &"functions")),
        // Interval endpoints, marked points and their labels.
        "number_line" => matches!(parts.first(), Some(&"intervals" | &"points")),
        // Numbers written into the regions (element counts).
        "venn" => parts.first() == Some(&"region_texts"),
        // Labels; point positions are drawing choices (ADR-032).
        "geometry" => parts.last() == Some(&"label"),
        _ => true,
    }
}

fn figure_numbers(e: &Editable, new: &Value) -> Vec<hm_math_core::verify::figures::FigureNumber> {
    use hm_math_core::verify::figures::{FigureNumber, label_numbers};
    let kind = e.original.get("kind").and_then(Value::as_str).unwrap_or("");
    if !matches!(
        kind,
        "chart" | "graph" | "geometry" | "coordinate" | "number_line" | "venn" | "tree"
    ) {
        return Vec::new();
    }
    let mut out = Vec::new();
    for l in e.leaves.iter().filter(|l| text_checked(kind, &l.name)) {
        let (Some(a), Some(b)) = (e.original.pointer(&l.pointer), new.pointer(&l.pointer)) else {
            continue;
        };
        match l.kind {
            LeafKind::Number | LeafKind::Integer => {
                if let (Some(a), Some(b)) = (a.as_f64(), b.as_f64()) {
                    out.push(FigureNumber {
                        what: l.name.clone(),
                        old: a,
                        new: b,
                    });
                }
            }
            LeafKind::Text => {
                let (na, nb) = (
                    label_numbers(a.as_str().unwrap_or("")),
                    label_numbers(b.as_str().unwrap_or("")),
                );
                if na.len() == nb.len() {
                    for (k, (a, b)) in na.iter().zip(&nb).enumerate() {
                        let what = if na.len() == 1 {
                            format!("the number in label {}", l.name)
                        } else {
                            format!("number {} in label {}", k + 1, l.name)
                        };
                        out.push(FigureNumber {
                            what,
                            old: *a,
                            new: *b,
                        });
                    }
                }
            }
        }
    }
    if kind == "chart" {
        // Totals and counts the statement often quotes ("összesen 30 tanuló").
        let sums = |v: &Value| -> Vec<(String, f64, f64)> {
            let mut s = Vec::new();
            if let Some(series) = v.get("series").and_then(Value::as_array) {
                for (i, se) in series.iter().enumerate() {
                    let vals: Vec<f64> = se
                        .get("values")
                        .and_then(Value::as_array)
                        .map(|a| a.iter().filter_map(Value::as_f64).collect())
                        .unwrap_or_default();
                    s.push((
                        format!("the total of series.{i}.values"),
                        vals.iter().sum(),
                        vals.len() as f64,
                    ));
                }
            }
            if let Some(raw) = v.get("raw").and_then(Value::as_array).filter(|a| !a.is_empty()) {
                let vals: Vec<f64> = raw.iter().filter_map(Value::as_f64).collect();
                s.push(("the total of raw".into(), vals.iter().sum(), vals.len() as f64));
            }
            s
        };
        for ((what, a, _), (_, b, _)) in sums(&e.original).into_iter().zip(sums(new)) {
            out.push(FigureNumber { what, old: a, new: b });
        }
    }
    out
}

/// ADR-028: every caption and every figure row of the original survives the rewrite (the model may reword a caption,
/// never drop it, and may not split a row into single figures).
fn figure_layout_reasons(original_md: &str, new_md: &str) -> Vec<FailReason> {
    use hm_math_core::doc::{figure_slots, from_markdown_math, parse};
    let slots = |md: &str| {
        parse(&from_markdown_math(md).doc)
            .map(|b| figure_slots(&b))
            .unwrap_or_default()
    };
    let (old, new) = (slots(original_md), slots(new_md));
    let find = |id: &str| new.iter().find(|s| s.ref_id == id);
    let mut out = Vec::new();
    for o in old.iter().filter(|o| o.captioned) {
        if find(&o.ref_id).is_some_and(|n| !n.captioned) {
            out.push(reason(
                "figure_caption_missing",
                format!(
                    "the figure ![...]({}) had a caption `felirat: ...` in the original: keep the caption (adapt \
                     its numbers to the new data)",
                    o.ref_id
                ),
                HU_FIGURE_LAYOUT,
            ));
        }
    }
    // A figure that is no longer a figure block (moved into a text line) would print as raw text and lose its caption.
    for o in old.iter().filter(|o| {
        find(&o.ref_id).is_none()
            && ["diagram", "asset"]
                .iter()
                .any(|k| new_md.contains(&format!("]({k}:{})", o.ref_id)))
    }) {
        out.push(reason(
            "figure_not_on_own_line",
            format!(
                "the figure ![...]({}) must stay on its own paragraph (a blank line before and after), never inside \
                 a sentence",
                o.ref_id
            ),
            HU_FIGURE_LAYOUT,
        ));
    }
    let mut rows: Vec<usize> = old.iter().filter_map(|o| o.row).collect();
    rows.dedup();
    for r in rows {
        let members: Vec<&str> = old
            .iter()
            .filter(|o| o.row == Some(r))
            .map(|o| o.ref_id.as_str())
            .collect();
        let placed: Vec<Option<usize>> = members.iter().filter_map(|id| find(id)).map(|n| n.row).collect();
        let together = placed
            .first()
            .is_some_and(|f| f.is_some() && placed.iter().all(|p| p == f));
        if !placed.is_empty() && !together {
            out.push(reason(
                "figure_row_split",
                format!(
                    "the figures {} stood side by side on ONE line in the original: keep them on one line, \
                     separated by a single space",
                    members.join(", ")
                ),
                HU_FIGURE_LAYOUT,
            ));
        }
    }
    out
}

/// ADR-032: a variant keeps the original's lettered sub-parts (the same questions in the same order).
fn subpart_reason(original_md: &str, new_md: &str) -> Option<FailReason> {
    use hm_math_core::doc::{from_markdown_math, subpart_count};
    let (old, new) = (
        subpart_count(&from_markdown_math(original_md).doc),
        subpart_count(&from_markdown_math(new_md).doc),
    );
    (old != new).then(|| {
        reason(
            "subparts_changed",
            format!(
                "the original has {old} lettered sub-parts (a), b), …), your version has {new}: keep the same \
                 sub-parts, asking the same kind of quantity in the same order, one per line"
            ),
            HU_SUBPARTS,
        )
    })
}

fn editables(problem: &ProblemForAi, mode: MutationMode) -> Vec<Editable> {
    let mut out = Vec::new();
    for (i, d) in problem.diagrams.iter().enumerate() {
        let mut leaves = Vec::new();
        collect_leaves(&d.spec, "", "", &mut leaves);
        let kind = d.spec.get("kind").and_then(Value::as_str).unwrap_or("");
        leaves.retain(|l| leaf_allowed(kind, &l.name));
        out.push(Editable {
            key: format!("figure_{}", i + 1),
            figure_id: Some(d.id.clone()),
            answer: None,
            original: d.spec.clone(),
            leaves,
            level: variant_figure::edit_level(kind, mode),
        });
    }
    for (i, a) in problem.answer_spaces.iter().enumerate() {
        let mut leaves = Vec::new();
        collect_leaves(&a.space, "", "", &mut leaves);
        if !leaves.is_empty() {
            out.push(Editable {
                key: format!("answer_space_{}", i + 1),
                figure_id: None,
                answer: Some((i, a.place.clone())),
                original: a.space.clone(),
                leaves,
                level: EditLevel::Leaves,
            });
        }
    }
    out
}

fn editable_schema(e: &Editable) -> Value {
    let mut props = Map::new();
    for l in &e.leaves {
        let t = match l.kind {
            LeafKind::Number => "number",
            LeafKind::Integer => "integer",
            LeafKind::Text => "string",
        };
        props.insert(l.name.clone(), json!({"type": t}));
    }
    let required: Vec<&str> = e.leaves.iter().map(|l| l.name.as_str()).collect();
    json!({"type": "object", "properties": props, "required": required, "additionalProperties": false})
}

/// Current leaf values of an editable, for the prompt.
fn editable_values(e: &Editable) -> Value {
    let mut m = Map::new();
    for l in &e.leaves {
        if let Some(v) = e.original.pointer(&l.pointer) {
            m.insert(l.name.clone(), v.clone());
        }
    }
    Value::Object(m)
}

/// Writes `x.y` decimals of a plain-text figure label with the Hungarian decimal comma.
fn hungarian_label(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    for (i, c) in chars.iter().enumerate() {
        let between_digits =
            i > 0 && i + 1 < chars.len() && chars[i - 1].is_ascii_digit() && chars[i + 1].is_ascii_digit();
        if *c == '.' && between_digits {
            out.push(',');
        } else {
            out.push(*c);
        }
    }
    out
}

/// Applies the model's leaf values onto a copy of the original. `Err` = English reason for the model.
fn apply_editable(e: &Editable, answer: Option<&Value>) -> Result<Value, String> {
    let answer = answer
        .and_then(Value::as_object)
        .ok_or_else(|| format!("`{}` is missing", e.key))?;
    let mut out = e.original.clone();
    for l in &e.leaves {
        let v = answer
            .get(&l.name)
            .ok_or_else(|| format!("`{}.{}` is missing", e.key, l.name))?;
        let new = match l.kind {
            LeafKind::Number => {
                let f = v
                    .as_f64()
                    .filter(|f| f.is_finite())
                    .ok_or_else(|| format!("`{}.{}` must be a number", e.key, l.name))?;
                json!(f)
            }
            LeafKind::Integer => {
                let n = v
                    .as_i64()
                    .or_else(|| v.as_f64().filter(|f| f.fract() == 0.0).map(|f| f as i64))
                    .filter(|n| n.abs() <= 120)
                    .ok_or_else(|| {
                        format!("`{}.{}` must be an integer between -120 and 120", e.key, l.name)
                    })?;
                json!(n)
            }
            LeafKind::Text => {
                let s = v
                    .as_str()
                    .ok_or_else(|| format!("`{}.{}` must be a string", e.key, l.name))?;
                if e.figure_id.is_some() {
                    if s.contains('\\') || s.contains('$') {
                        return Err(format!(
                            "figure labels are plain Unicode text: `{}.{}` = \"{s}\" contains LaTeX; write e.g. \
                             \"c = 13 cm\", \"α = 30°\", \"x²\"",
                            e.key, l.name
                        ));
                    }
                    json!(hungarian_label(s))
                } else {
                    // Answer-space texts are math (canonical LaTeX) except the short-answer unit and label.
                    if l.name == "unit" || l.name == "label" {
                        json!(s.trim())
                    } else {
                        json!(hm_math_core::normalize(s.trim().trim_matches('$')).latex)
                    }
                }
            }
        };
        if let Some(slot) = out.pointer_mut(&l.pointer) {
            *slot = new;
        }
    }
    Ok(out)
}

// ------------------------------------------------------------------ schema and prompt

/// Drops `description` keywords: the family catalogue in the system prompt already explains every field, and the
/// union is sent twice per request (≈ 40 % of the prompt tokens otherwise).
fn without_descriptions(v: &Value) -> Value {
    match v {
        Value::Object(m) => Value::Object(
            m.iter()
                .filter(|(k, _)| k.as_str() != "description")
                .map(|(k, c)| {
                    // `properties` maps names to schemas: a property may itself be called `description`.
                    let c = if k == "properties" {
                        Value::Object(
                            c.as_object()
                                .map(|p| {
                                    p.iter()
                                        .map(|(n, s)| (n.clone(), without_descriptions(s)))
                                        .collect()
                                })
                                .unwrap_or_default(),
                        )
                    } else {
                        without_descriptions(c)
                    };
                    (k.clone(), c)
                })
                .collect(),
        ),
        Value::Array(a) => Value::Array(a.iter().map(without_descriptions).collect()),
        other => other.clone(),
    }
}

fn family_branch(f: &FamilyInfo, with_solution: bool) -> Value {
    let mut props = Map::new();
    props.insert("family".into(), json!({"type": "string", "enum": [f.code]}));
    if f.code != "generic" {
        props.insert("params".into(), without_descriptions(&f.params_schema));
        if with_solution {
            props.insert(
                "claimed_solution".into(),
                without_descriptions(&f.solution_schema),
            );
        }
    }
    let required: Vec<String> = props.keys().cloned().collect();
    json!({"type": "object", "properties": props, "required": required, "additionalProperties": false})
}

fn family_union(families: &[&FamilyInfo], with_solution: bool) -> Value {
    match families {
        [one] => family_branch(one, with_solution),
        many => json!({"anyOf": many.iter().map(|f| family_branch(f, with_solution)).collect::<Vec<_>>()}),
    }
}

fn str_schema() -> Value {
    json!({"type": "string"})
}

/// The whole answer schema. `lock` restricts `original`/`family_data` to the family chosen in attempt 1.
fn variant_schema(families: &[FamilyInfo], lock: Option<&str>, eds: &[Editable]) -> Value {
    let allowed: Vec<&FamilyInfo> = match lock {
        Some(code) => families.iter().filter(|f| f.code == code).collect(),
        None => families.iter().collect(),
    };
    let generic = FamilyInfo {
        code: "generic",
        description_en: "",
        params_schema: json!({}),
        solution_schema: json!({}),
    };
    let allowed = if allowed.is_empty() {
        vec![&generic]
    } else {
        allowed
    };
    let mut props = Map::new();
    props.insert(
        "analysis".into(),
        json!({"type": "object", "properties": {
            "skill": str_schema(), "question_type": str_schema(), "nice_numbers": str_schema(),
            "plan": str_schema()},
            "required": ["skill", "question_type", "nice_numbers", "plan"], "additionalProperties": false}),
    );
    props.insert("original".into(), family_union(&allowed, false));
    props.insert("statement_md".into(), str_schema());
    for (field, group) in [
        (
            "figures",
            eds.iter().filter(|e| e.figure_id.is_some()).collect::<Vec<_>>(),
        ),
        (
            "answer_spaces",
            eds.iter().filter(|e| e.answer.is_some()).collect::<Vec<_>>(),
        ),
    ] {
        if group.is_empty() {
            continue;
        }
        let mut fp = Map::new();
        for e in &group {
            let schema = match e.level {
                EditLevel::Leaves => editable_schema(e),
                EditLevel::Full => variant_figure::full_schema(),
            };
            fp.insert(e.key.clone(), schema);
        }
        let req: Vec<&str> = group.iter().map(|e| e.key.as_str()).collect();
        props.insert(
            field.into(),
            json!({"type": "object", "properties": fp, "required": req, "additionalProperties": false}),
        );
    }
    props.insert("solution_md".into(), str_schema());
    props.insert(
        "final_answers".into(),
        json!({"type": "array", "items": {"type": "object", "properties": {
            "label": str_schema(), "value": str_schema()},
            "required": ["label", "value"], "additionalProperties": false}}),
    );
    props.insert(
        "checks".into(),
        json!({"type": "array", "items": {"type": "object", "properties": {
            "relation": str_schema(), "answer": str_schema()},
            "required": ["relation", "answer"], "additionalProperties": false}}),
    );
    props.insert("family_data".into(), family_union(&allowed, true));
    let required: Vec<String> = props.keys().cloned().collect();
    json!({"type": "object", "properties": props, "required": required, "additionalProperties": false})
}

fn problem_text(p: &ProblemForAi) -> String {
    let mut t = format!(
        "PROBLEM (original)\nÉvfolyam: {}\nTémakör: {}{}\nNehézség (1–5): {}\n",
        p.evfolyam,
        p.temakor_fo,
        p.temakor_al
            .as_deref()
            .map(|a| format!(" / {a}"))
            .unwrap_or_default(),
        p.nehezseg
    );
    if let Some(pts) = p.points {
        t.push_str(&format!("Pontszám: {pts}\n"));
    }
    t.push_str(&format!("\nStatement (Markdown-math):\n{}\n", p.statement_md));
    if let Some(sol) = &p.solution_md {
        t.push_str(&format!("\nOriginal solution (Markdown-math):\n{sol}\n"));
    }
    for d in &p.diagrams {
        t.push_str(&format!("\nParametric diagram id `{}` spec:\n{}\n", d.id, d.spec));
    }
    for d in &p.static_diagrams {
        t.push_str(&format!(
            "\nFixed figure id `{}` (read-only: it is not regenerated, do not return it) spec:\n{}\n",
            d.id, d.spec
        ));
    }
    if p.has_static_figure {
        t.push_str(
            "\nThe problem also has a figure that cannot be changed (a picture or a fixed figure above): keep every \
             quantity the figure shows.\n",
        );
    }
    t
}

fn catalogue(families: &[FamilyInfo]) -> String {
    families
        .iter()
        .map(|f| format!("- `{}`: {}", f.code, f.description_en))
        .collect::<Vec<_>>()
        .join("\n")
}

fn variant_user(
    problem: &ProblemForAi,
    eds: &[Editable],
    lock: Option<&Analysis>,
    previous: Option<&Draft>,
) -> String {
    let mut t = problem_text(problem);
    let kind_of = |e: &Editable| {
        e.original
            .get("kind")
            .and_then(Value::as_str)
            .unwrap_or("figure")
            .to_string()
    };
    for e in eds {
        match &e.figure_id {
            Some(id) if e.level == EditLevel::Full => {
                t.push_str(&variant_figure::full_prompt(&e.key, id, &kind_of(e), &e.original));
            }
            Some(id) => {
                let kind = kind_of(e);
                t.push_str(&format!(
                    "\nFIGURE `{}` = diagram `{id}` ({kind}, shown where the statement has ![...](diagram:{id})). \
                     Return under figures.{} every value below, updated to your version:\n{}\n",
                    e.key,
                    e.key,
                    editable_values(e)
                ));
            }
            None => {
                let kind = e
                    .original
                    .get("kind")
                    .and_then(Value::as_str)
                    .unwrap_or("answer space");
                let place = e.answer.as_ref().map_or("", |(_, p)| p.as_str());
                t.push_str(&format!(
                    "\nANSWER SPACE `{}` ({kind}, printed {place}). Return under answer_spaces.{} every value below, \
                     fitting your version (value-table header/values/row label are LaTeX; unit and label are plain \
                     text):\n{}\n",
                    e.key,
                    e.key,
                    editable_values(e)
                ));
            }
        }
    }
    let whole: Vec<String> = eds
        .iter()
        .filter(|e| e.figure_id.is_some() && e.level == EditLevel::Full)
        .map(kind_of)
        .collect();
    t.push_str(&variant_figure::type_references(whole.iter().map(String::as_str)));
    if let Some(a) = lock {
        t.push_str(&format!(
            "\nThe original was classified as family `{}` with params {} — keep exactly this family.\n",
            a.family, a.params
        ));
    }
    if let Some(d) = previous {
        let reasons: Vec<String> = d
            .reasons
            .iter()
            .map(|r| format!("- [{}] {}", r.code, r.detail_en))
            .collect();
        t.push_str(&format!(
            "\n{}\n{}\n\nRejected version:\n{}\n",
            prompts::VARIANT_RETRY_HEADER,
            reasons.join("\n"),
            d.raw
        ));
    }
    t
}

// ------------------------------------------------------------------ one attempt

/// The original's classification (from attempt 1, locked afterwards).
#[derive(Debug, Clone)]
struct Analysis {
    family: String,
    params: Value,
    invariants: Invariants,
}

#[derive(Debug, Clone)]
struct Draft {
    statement_md: String,
    solution_md: Option<String>,
    diagrams: Vec<DiagramParams>,
    answer_spaces: Vec<Option<Value>>,
    family: String,
    params: Value,
    reasons: Vec<FailReason>,
    /// The model's answer (fed back verbatim, compactly, on retry).
    raw: Value,
}

impl Draft {
    /// Reasons that say a number is wrong (as opposed to missing evidence).
    fn hard_count(&self) -> usize {
        self.reasons
            .iter()
            .filter(|r| !COVERAGE_CODES.contains(&r.code.as_str()))
            .count()
    }
}

fn reason(code: &str, en: String, hu: &str) -> FailReason {
    FailReason {
        code: code.into(),
        detail_en: en,
        detail_hu: hu.into(),
    }
}

/// Collects canonical LaTeX of every math node (inline and display) in a Tiptap document.
fn collect_math(node: &Value, out: &mut Vec<String>) {
    match node {
        Value::Object(map) => {
            if matches!(
                map.get("type").and_then(Value::as_str),
                Some("mathInline" | "mathDisplay")
            ) && let Some(latex) = map
                .get("attrs")
                .and_then(|a| a.get("latex"))
                .and_then(Value::as_str)
            {
                out.push(latex.to_string());
            }
            for v in map.values() {
                collect_math(v, out);
            }
        }
        Value::Array(arr) => arr.iter().for_each(|v| collect_math(v, out)),
        _ => {}
    }
}

fn str_field(v: &Value, k: &str) -> String {
    v.get(k).and_then(Value::as_str).unwrap_or_default().to_string()
}

fn list_of<T, F: Fn(&Value) -> Option<T>>(v: &Value, k: &str, f: F) -> Vec<T> {
    v.get(k)
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(&f).collect())
        .unwrap_or_default()
}

fn normalized_statement(md: &str) -> String {
    hm_math_core::normalize_text(md)
        .0
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// One variant attempt: request → parse → apply figures/answer space → verify. `Err` only for router errors.
#[allow(clippy::too_many_arguments)]
async fn attempt(
    router: &Router,
    verifier: &dyn Verifier,
    families: &[FamilyInfo],
    problem: &ProblemForAi,
    mode: MutationMode,
    lock: Option<&Analysis>,
    previous: Option<&Draft>,
    attempt_no: u8,
) -> Result<(Draft, Analysis), AiError> {
    let mode_text = match mode {
        MutationMode::NumbersOnly => prompts::MODE_NUMBERS_ONLY,
        MutationMode::StoryAndNumbers => prompts::MODE_STORY_AND_NUMBERS,
    };
    let eds = editables(problem, mode);
    let req = AiRequest::new(
        Task::GroupBMutation,
        prompts::variant_system(&catalogue(families), mode_text),
    )
    .prompt_id(format!(
        "variant.{}.{}",
        mode.code(),
        prompts::VARIANT_PROMPT_VERSION
    ))
    .attempt(attempt_no)
    .schema(variant_schema(families, lock.map(|a| a.family.as_str()), &eds))
    .text(variant_user(problem, &eds, lock, previous));
    let json = router.complete(req).await?.json.ok_or(AiError::BadResponse)?;

    // The original's classification: from this answer on attempt 1, locked afterwards.
    let analysis = match lock {
        Some(a) => a.clone(),
        None => {
            let original = json.get("original").cloned().unwrap_or(Value::Null);
            let mut family = str_field(&original, "family");
            if !families.iter().any(|f| f.code == family) {
                family = "generic".into();
            }
            let params = original.get("params").cloned().unwrap_or_else(|| json!({}));
            let invariants = verifier.derive_invariants(&family, &params);
            Analysis {
                family,
                params,
                invariants,
            }
        }
    };

    let (statement_md, _) =
        hm_math_core::normalize_text(&crate::markdown::tidy(&str_field(&json, "statement_md")));
    let solution_md = Some(str_field(&json, "solution_md"))
        .filter(|s| !s.trim().is_empty())
        .map(|s| hm_math_core::normalize_text(&crate::markdown::tidy(&s)).0);
    let family_data = json.get("family_data").cloned().unwrap_or(Value::Null);
    let returned_family = str_field(&family_data, "family");
    let params = family_data.get("params").cloned().unwrap_or_else(|| json!({}));
    let claimed_solution = family_data
        .get("claimed_solution")
        .cloned()
        .unwrap_or_else(|| json!({}));
    let checks: Vec<NumericCheck> = list_of(&json, "checks", |c| {
        Some(NumericCheck {
            relation: c.get("relation")?.as_str()?.to_string(),
            answer: c
                .get("answer")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
        })
    });
    let answers: Vec<FinalAnswer> = list_of(&json, "final_answers", |a| {
        Some(FinalAnswer {
            label: a.get("label")?.as_str()?.to_string(),
            value: a
                .get("value")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
        })
    });

    let mut statement_latex = Vec::new();
    collect_math(
        &hm_math_core::doc::from_markdown_math(&statement_md).doc,
        &mut statement_latex,
    );
    let candidate = MutationCandidate {
        family: analysis.family.clone(),
        params: params.clone(),
        claimed_solution,
        statement_latex,
    };
    let mut reasons = verifier
        .verify_variant(&candidate, &analysis.invariants, &checks, &answers)
        .reasons()
        .to_vec();

    // ADR-007: the variant keeps the original's family (a new story may not smuggle in another model).
    if returned_family != analysis.family {
        reasons.push(reason(
            "family_changed",
            format!(
                "family_data must stay in family `{}` (the original's family) with the same structure and \
                 invariants; you returned family `{returned_family}`",
                analysis.family
            ),
            HU_FAMILY_CHANGED,
        ));
    }
    if statement_md.trim().is_empty()
        || normalized_statement(&statement_md) == normalized_statement(&problem.statement_md)
    {
        reasons.push(reason(
            "variant_identical",
            "statement_md is empty or identical to the original: write the new version with new numbers"
                .into(),
            HU_IDENTICAL,
        ));
    }

    // Figures: exact leaf objects → full specs, each drawable, each still referenced by the statement.
    let figures = json.get("figures");
    let spaces = json.get("answer_spaces");
    let mut diagrams = Vec::new();
    let mut answer_spaces: Vec<Option<Value>> = vec![None; problem.answer_spaces.len()];
    for e in &eds {
        match &e.figure_id {
            Some(id) => {
                let answer = figures.and_then(|f| f.get(&e.key));
                let mismatch = |why| reason("diagram_mismatch", why, HU_DIAGRAM_MISMATCH);
                let applied = match e.level {
                    EditLevel::Leaves => apply_editable(e, answer).map_err(mismatch),
                    // A whole figure must also stay the same type of question (ADR-032).
                    EditLevel::Full => variant_figure::apply_full(&e.key, &e.original, answer)
                        .map_err(mismatch)
                        .and_then(|spec| {
                            match variant_figure::structure_change(&e.key, &e.original, &spec) {
                                Some(why) => {
                                    Err(reason("figure_structure_changed", why, HU_FIGURE_STRUCTURE))
                                }
                                None => Ok(spec),
                            }
                        }),
                };
                match applied {
                    Ok(spec) => match verifier.check_figure(id, &spec) {
                        None => {
                            if spec.get("kind").and_then(Value::as_str) == Some("tree") {
                                use hm_math_core::verify::figures::check_tree;
                                let branches = |v: &Value| v.get("branches").cloned().unwrap_or(Value::Null);
                                // A teacher's tree that breaks the rules on purpose ("find the mistake") is not
                                // held against the variant: only a tree that was consistent must stay so.
                                if check_tree(id, &branches(&e.original)).is_empty() {
                                    reasons.extend(check_tree(id, &branches(&spec)));
                                }
                            }
                            reasons.extend(hm_math_core::verify::figures::check_label_dimensions(
                                id,
                                &labelled_dimensions(&e.original, &spec),
                            ));
                            reasons.extend(hm_math_core::verify::figures::check_figure_text(
                                id,
                                &problem.statement_md,
                                &statement_md,
                                &figure_numbers(e, &spec),
                            ));
                            diagrams.push(DiagramParams { id: id.clone(), spec });
                        }
                        Some(r) => reasons.push(r),
                    },
                    Err(r) => reasons.push(r),
                }
                let target = format!("diagram:{id}");
                if problem.statement_md.contains(&target) && !statement_md.contains(&target) {
                    reasons.push(reason(
                        "figure_reference_missing",
                        format!(
                            "statement_md must keep the figure reference ![...]({target}) at the same place"
                        ),
                        HU_FIGURE_REF,
                    ));
                }
            }
            None => match apply_editable(e, spaces.and_then(|s| s.get(&e.key))) {
                Ok(a) => {
                    if let Some((i, _)) = e.answer
                        && let Some(slot) = answer_spaces.get_mut(i)
                    {
                        *slot = Some(a);
                    }
                }
                Err(why) => reasons.push(reason("answer_space_invalid", why, HU_ANSWER_SPACE)),
            },
        }
    }

    reasons.extend(figure_layout_reasons(&problem.statement_md, &statement_md));
    reasons.extend(subpart_reason(&problem.statement_md, &statement_md));

    let draft = Draft {
        statement_md,
        solution_md,
        diagrams,
        answer_spaces,
        family: analysis.family.clone(),
        params,
        reasons,
        raw: json,
    };
    Ok((draft, analysis))
}

fn hungarian_reasons(reasons: &[FailReason], fallback: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for r in reasons {
        if !r.detail_hu.trim().is_empty() && !out.contains(&r.detail_hu) {
            out.push(r.detail_hu.clone());
        }
    }
    if out.is_empty() {
        out.push(fallback.to_string());
    }
    out
}

/// The verifier families worth offering the model for this problem (token budget). Every family brings its parameter
/// and solution schema twice into the answer schema, so the full list costs ~7k input tokens; a problem whose text has
/// none of a family's markers cannot be that family, and offering it only costs money. Deliberately permissive: a
/// family dropped by mistake only means the variant is proven through the `generic` recomputed checks (ADR-017).
fn candidate_families(all: Vec<FamilyInfo>, problem: &ProblemForAi) -> Vec<FamilyInfo> {
    let mut text = problem.statement_md.to_lowercase();
    if let Some(sol) = &problem.solution_md {
        text.push('\n');
        text.push_str(&sol.to_lowercase());
    }
    let kinds: Vec<String> = problem
        .diagrams
        .iter()
        .chain(&problem.static_diagrams)
        .filter_map(|d| d.spec.get("kind").and_then(Value::as_str).map(str::to_string))
        .collect();
    let has = |words: &[&str]| words.iter().any(|w| text.contains(w));
    let spans = math_spans(&text);
    // Imported plain text without `$`: the whole text stands in for the math.
    let math: String = if spans.is_empty() {
        text.clone()
    } else {
        spans.join(" ")
    };
    // An unknown: a letter variable inside math next to an operator or relation (x, y, n, a, …; not \text words).
    let unknown = math_has_unknown(&math);
    let relation = math.contains('=') || has(&["\\le", "\\ge", "<", ">"]);
    let equation = unknown && relation;
    let inequality = unknown && (has(&["\\le", "\\ge", "<", ">", "\\lt", "\\gt"]) || has(&["egyenlőtlen"]));
    let triangle = has(&[
        "háromszög",
        "derékszög",
        "átló",
        "létra",
        "magasság",
        "befogó",
        "átfogó",
        "szinusz",
        "koszinusz",
        "pitagorasz",
        "\\sin",
        "\\cos",
        "tg",
    ]) || kinds.iter().any(|k| k == "triangle");
    let keep = |code: &str| -> bool {
        match code {
            "generic" => true,
            "linear_eq" => equation,
            "quadratic_eq" | "inequality_quadratic" => {
                (equation || inequality)
                    && (math.contains("^2") || math.contains("^{2}") || has(&["másodfok"]))
            }
            "rational_eq" => equation && math.contains("\\frac"),
            "sqrt_eq" => equation && math.contains("\\sqrt"),
            "abs_eq" => equation && (math.contains('|') || math.contains("\\left|")),
            "exp_eq" => equation && math.contains('^'),
            "log_eq" => equation && has(&["\\log", "\\lg", "\\ln"]),
            "linear_system_2x2" => {
                equation && (has(&["egyenletrendszer", "\\begin{cases}"]) || math.matches('=').count() >= 2)
            }
            "inequality_linear" => inequality,
            "arithmetic_seq" | "geometric_seq" => has(&[
                "sorozat",
                "a_",
                "differencia",
                "hányados",
                "tag",
                "elem",
                "…",
                "...",
                "\\ldots",
                "\\dots",
            ]),
            "compound_interest" => has(&["kamat", "%", "százal", "betét", "hitel", "értékcsökken"]),
            "triangle" | "right_triangle" | "triangle_inequality" => triangle,
            "solid" => {
                has(&[
                    "kocka",
                    "téglatest",
                    "hasáb",
                    "gúla",
                    "henger",
                    "kúp",
                    "gömb",
                    "térfogat",
                    "felszín",
                ]) || kinds.iter().any(|k| k == "shape" || k == "solid")
            }
            "probability_classic" => {
                has(&["valószín", "dobókock", "érmé", "húz", "esemény"]) || kinds.iter().any(|k| k == "tree")
            }
            "statistics_dataset" => {
                has(&[
                    "átlag",
                    "medián",
                    "módusz",
                    "szórás",
                    "terjedelem",
                    "gyakoris",
                    "adatsor",
                    "kvartilis",
                ]) || kinds.iter().any(|k| k == "chart")
            }
            "word_integer" => has(&["hány", "darab", " fő", "összesen", "mennyi"]),
            // A family added later is offered until it gets markers here.
            _ => true,
        }
    };
    all.into_iter().filter(|f| keep(f.code)).collect()
}

/// The `$…$` / `$$…$$` spans of a Markdown-math text (without the dollars; `\$` is a literal dollar).
fn math_spans(text: &str) -> Vec<&str> {
    let b = text.as_bytes();
    let mut spans = Vec::new();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'\\' => i += 2,
            b'$' => {
                let delim = if b.get(i + 1) == Some(&b'$') { 2 } else { 1 };
                let start = i + delim;
                let mut j = start;
                let mut end = None;
                while j < b.len() {
                    if b[j] == b'\\' {
                        j += 2;
                        continue;
                    }
                    if b[j] == b'$' && (delim == 1 || b.get(j + 1) == Some(&b'$')) {
                        end = Some(j);
                        break;
                    }
                    j += 1;
                }
                let Some(e) = end else { break };
                if let Some(span) = text.get(start..e).filter(|s| !s.trim().is_empty()) {
                    spans.push(span);
                }
                i = e + delim;
            }
            _ => i += 1,
        }
    }
    spans
}

/// A single-letter variable inside math (outside `\command` names and `\text{…}`), e.g. the x of `2x + 3 = 7`.
fn math_has_unknown(math: &str) -> bool {
    let mut cleaned = String::with_capacity(math.len());
    let mut chars = math.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' {
            let mut name = String::new();
            while let Some(&n) = chars.peek() {
                if n.is_ascii_alphabetic() {
                    name.push(n);
                    chars.next();
                } else {
                    break;
                }
            }
            if name == "text" || name == "mathrm" || name == "operatorname" {
                // Skip the braced argument.
                let mut depth = 0;
                for n in chars.by_ref() {
                    match n {
                        '{' => depth += 1,
                        '}' => {
                            depth -= 1;
                            if depth <= 0 {
                                break;
                            }
                        }
                        _ => {}
                    }
                }
            }
            cleaned.push(' ');
        } else {
            cleaned.push(c);
        }
    }
    cleaned.chars().any(|c| c.is_alphabetic())
}

/// Internal result carrying what the parity check needs.
#[derive(Debug, Clone)]
struct MutationRun {
    outcome: MutationOutcome,
    family_a: String,
    params_a: Value,
    params_b: Value,
}

async fn mutate_inner(
    router: &Router,
    verifier: &dyn Verifier,
    problem: &ProblemForAi,
    mode: MutationMode,
) -> Result<MutationRun, AiError> {
    let families = candidate_families(verifier.families(), problem);
    let mut lock: Option<Analysis> = None;
    let mut best: Option<Draft> = None;
    let mut last: Option<Draft> = None;
    let mut attempts: u8 = 0;
    let mut verified = false;
    while attempts < MAX_ATTEMPTS {
        attempts += 1;
        let result = attempt(
            router,
            verifier,
            &families,
            problem,
            mode,
            lock.as_ref(),
            last.as_ref(),
            attempts,
        )
        .await;
        let draft = match result {
            Ok((draft, analysis)) => {
                lock.get_or_insert(analysis);
                draft
            }
            // A later attempt failed at the network/format level: ship the best draft so far, amber.
            Err(e) if best.is_none() => return Err(e),
            Err(_) => break,
        };
        if draft.reasons.is_empty() {
            best = Some(draft);
            verified = true;
            break;
        }
        let better = best
            .as_ref()
            .is_none_or(|b| (draft.hard_count(), draft.reasons.len()) <= (b.hard_count(), b.reasons.len()));
        let evidence_only = draft.hard_count() == 0;
        if better {
            best = Some(draft.clone());
        }
        last = Some(draft);
        // Missing evidence (nothing recomputed wrong) gets one more chance, then ships amber.
        if evidence_only && attempts >= MAX_COVERAGE_ATTEMPTS {
            break;
        }
    }
    let best = best.ok_or(AiError::BadResponse)?;
    let mut reasons_hu = if verified {
        Vec::new()
    } else {
        hungarian_reasons(&best.reasons, HU_REJECTED)
    };
    if problem.has_static_figure {
        verified = false;
        reasons_hu.push(HU_STATIC_FIGURE.to_string());
    }
    let analysis = lock.ok_or(AiError::BadResponse)?;
    // Figures that failed to update are left out; the caller keeps the original and adds the amber copy.
    let ids: BTreeSet<&str> = best.diagrams.iter().map(|d| d.id.as_str()).collect();
    let all_figures_updated = problem.diagrams.iter().all(|d| ids.contains(d.id.as_str()));
    if !all_figures_updated {
        verified = false;
    }
    Ok(MutationRun {
        family_a: analysis.family.clone(),
        params_a: analysis.params.clone(),
        params_b: best.params.clone(),
        outcome: MutationOutcome {
            statement_md: best.statement_md,
            solution_md: best.solution_md,
            diagrams: best.diagrams,
            answer_spaces: best.answer_spaces,
            verified,
            reasons_hu,
            attempts,
            family: Some(best.family),
        },
    })
}

/// Addendum B core (ADR-007, ADR-017): one structured call per attempt (intent → clean numbers → statement, figures,
/// answer space, solution → final answers + numeric checks), deterministic recomputation, bounded retry (max
/// [`MAX_ATTEMPTS`]). Never returns a failing draft as verified: on repeated failure or missing evidence the best
/// draft comes back with `verified = false` and Hungarian `reasons_hu` for the amber „Kézi ellenőrzés javasolt”
/// badge. `Err` only when no draft could be produced at all.
pub async fn mutate_single_problem(
    router: &Router,
    verifier: &dyn Verifier,
    problem: &ProblemForAi,
    mode: MutationMode,
) -> Result<MutationOutcome, AiError> {
    mutate_inner(router, verifier, problem, mode)
        .await
        .map(|r| r.outcome)
}

/// Whole-sheet B Csoport: `NumbersOnly` for every item (at most [`GROUP_B_CONCURRENCY`] in flight, output in input
/// order), then the difficulty equalizer. `progress(done, total)` is called with `(0, total)` first and after each
/// finished item. The first router error aborts the batch (items not yet started are skipped).
pub async fn generate_group_b(
    router: &Router,
    verifier: &dyn Verifier,
    items: &[ProblemForAi],
    progress: impl Fn(u32, u32) + Sync,
) -> Result<(Vec<MutationOutcome>, ParityReport), AiError> {
    let total = items.len();
    let total_u32 = u32::try_from(total).unwrap_or(u32::MAX);
    progress(0, total_u32);
    let next = AtomicUsize::new(0);
    let done = AtomicU32::new(0);
    let results: Mutex<Vec<Option<MutationRun>>> = Mutex::new((0..total).map(|_| None).collect());
    let failure: Mutex<Option<AiError>> = Mutex::new(None);

    let worker = || async {
        loop {
            if failure.lock().map(|f| f.is_some()).unwrap_or(true) {
                break;
            }
            let i = next.fetch_add(1, Ordering::SeqCst);
            if i >= total {
                break;
            }
            match mutate_inner(router, verifier, &items[i], MutationMode::NumbersOnly).await {
                Ok(run) => {
                    if let Ok(mut r) = results.lock() {
                        r[i] = Some(run);
                    }
                    let d = done.fetch_add(1, Ordering::SeqCst) + 1;
                    progress(d, total_u32);
                }
                Err(e) => {
                    if let Ok(mut f) = failure.lock() {
                        f.get_or_insert(e);
                    }
                    break;
                }
            }
        }
    };
    const _: () = assert!(GROUP_B_CONCURRENCY == 3, "three workers are joined below");
    tokio::join!(worker(), worker(), worker());

    if let Some(e) = failure.into_inner().map_err(|_| AiError::Server)? {
        return Err(e);
    }
    let runs: Vec<MutationRun> = results
        .into_inner()
        .map_err(|_| AiError::Server)?
        .into_iter()
        .collect::<Option<Vec<_>>>()
        .ok_or(AiError::Server)?;
    let parity = parity_report(verifier, items, &runs);
    Ok((runs.into_iter().map(|r| r.outcome).collect(), parity))
}

fn parity_report(verifier: &dyn Verifier, items: &[ProblemForAi], runs: &[MutationRun]) -> ParityReport {
    let mut score_a = 0.0_f64;
    let mut score_b = 0.0_f64;
    let mut outliers = Vec::new();
    for (i, (item, run)) in items.iter().zip(runs).enumerate() {
        let family_b = run.outcome.family.as_deref().unwrap_or(&run.family_a);
        let a = verifier
            .difficulty_profile(&run.family_a, &run.params_a, item.nehezseg)
            .score;
        let b = verifier
            .difficulty_profile(family_b, &run.params_b, item.nehezseg)
            .score;
        score_a += a;
        score_b += b;
        let tolerance = (PARITY_REL_TOLERANCE * a.abs()).max(PARITY_ABS_TOLERANCE);
        if (b - a).abs() > tolerance || family_b != run.family_a {
            outliers.push(i.to_string());
        }
    }
    ParityReport {
        balanced: outliers.is_empty(),
        score_a: score_a as f32,
        score_b: score_b as f32,
        outliers,
    }
}

fn model_solution_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "domain_md": {"type": ["string", "null"]},
            "theorems_md": {"type": "string"},
            "steps_md": {"type": "string"},
            "answer_md": {"type": "string"}
        },
        "required": ["domain_md", "theorems_md", "steps_md", "answer_md"]
    })
}

/// Pipeline B — Modellmegoldás (Tier 2, thinking HIGH): the four SPEC sections, each normalized with
/// `hm_math_core::normalize_text`.
pub async fn generate_model_solution(
    router: &Router,
    problem: &ProblemForAi,
) -> Result<ModelSolution, AiError> {
    let req = AiRequest::new(Task::ModelSolution, prompts::model_solution_system())
        .schema(model_solution_schema())
        .text(problem_text(problem));
    let json = router.complete(req).await?.json.ok_or(AiError::BadResponse)?;
    let section = |k: &str| -> Option<String> {
        json.get(k)
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .map(|s| hm_math_core::normalize_text(&crate::markdown::tidy(s)).0)
    };
    Ok(ModelSolution {
        domain_md: section("domain_md"),
        theorems_md: section("theorems_md").ok_or(AiError::BadResponse)?,
        steps_md: section("steps_md").ok_or(AiError::BadResponse)?,
        answer_md: section("answer_md").ok_or(AiError::BadResponse)?,
    })
}

#[cfg(test)]
mod figure_tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn editable(kind: &str) -> Editable {
        let spec = serde_json::to_value(hm_diagrams::default_spec(kind).unwrap()).unwrap();
        let mut leaves = Vec::new();
        collect_leaves(&spec, "", "", &mut leaves);
        leaves.retain(|l| leaf_allowed(kind, &l.name));
        Editable {
            key: "figure_1".into(),
            figure_id: Some("f".into()),
            answer: None,
            original: spec,
            leaves,
            level: EditLevel::Leaves,
        }
    }

    #[test]
    fn geometry_exposes_labels_and_free_positions_graph_labels_only() {
        let g = editable("geometry");
        assert!(g.leaves.iter().any(|l| l.name.ends_with(".label")));
        assert!(
            g.leaves.iter().any(|l| l.name.ends_with(".def.x")),
            "ADR-032: free points may move"
        );
        assert!(
            g.leaves
                .iter()
                .all(|l| l.name.ends_with(".label") || l.name.contains(".def.")),
            "{:?}",
            g.leaves
        );
        // Positions are drawing choices: only labels are compared with the statement.
        assert!(
            g.leaves
                .iter()
                .all(|l| text_checked("geometry", &l.name) == l.name.ends_with(".label"))
        );
        let gr = editable("graph");
        assert!(
            gr.leaves.iter().all(|l| l.name.ends_with(".label")),
            "{:?}",
            gr.leaves
        );
        let c = editable("chart");
        assert!(c.leaves.iter().any(|l| l.name.starts_with("series.0.values.")));
        assert!(
            c.leaves
                .iter()
                .all(|l| !l.name.starts_with("fills") && l.name != "chart")
        );
        // Older kinds keep every leaf.
        assert!(
            editable("triangle")
                .leaves
                .iter()
                .any(|l| l.name.starts_with("sides."))
        );
        // Structural switches never reach the model (a nested Venn must stay nested).
        for kind in ["venn", "number_line", "chart", "graph", "tree"] {
            let e = editable(kind);
            for key in ["layout", "blank", "orientation"] {
                assert!(e.leaves.iter().all(|l| l.name != key), "{kind}: {key}");
            }
        }
    }

    #[test]
    fn chart_numbers_include_totals() {
        let e = editable("chart");
        let mut new = e.original.clone();
        let v = new.pointer_mut("/series/0/values/0").unwrap();
        let old = v.as_f64().unwrap();
        *v = json!(old + 5.0);
        let nums = figure_numbers(&e, &new);
        assert!(
            nums.iter()
                .any(|n| n.what == "series.0.values.0" && n.new == old + 5.0)
        );
        let total = nums.iter().find(|n| n.what.starts_with("the total")).unwrap();
        assert!((total.new - total.old - 5.0).abs() < 1e-9);
    }

    #[test]
    fn label_numbers_pair_up() {
        let mut e = editable("geometry");
        e.original["objects"][2]["label"] = json!("m = 4 cm");
        let mut new = e.original.clone();
        new["objects"][2]["label"] = json!("m = 6 cm");
        let nums = figure_numbers(&e, &new);
        assert!(nums.iter().any(|n| n.old == 4.0 && n.new == 6.0), "{nums:?}");
        // The statement quoted 4 cm: a new statement without 6 fails, one with 6 passes.
        let r = hm_math_core::verify::figures::check_figure_text(
            "f",
            "A trapéz magassága 4 cm.",
            "A trapéz magassága 4 cm.",
            &nums,
        );
        assert_eq!(r.len(), 1);
        assert!(
            hm_math_core::verify::figures::check_figure_text(
                "f",
                "A trapéz magassága 4 cm.",
                "A trapéz magassága 6 cm.",
                &nums
            )
            .is_empty()
        );
    }

    #[test]
    fn captions_and_figure_rows_must_survive_a_variant() {
        let original = "Nézd meg!\n\n![felirat: 1. ábra: $a = 3$](diagram:f1)\n\n![felirat: A](diagram:a) ![](diagram:b)";
        let kept =
            "Új!\n\n![felirat: 1. ábra: $a = 5$](diagram:f1)\n\n![felirat: A](diagram:a) ![](diagram:b)";
        assert!(figure_layout_reasons(original, kept).is_empty());
        let codes = |md: &str| -> Vec<String> {
            figure_layout_reasons(original, md)
                .into_iter()
                .map(|r| r.code)
                .collect()
        };
        assert_eq!(
            codes("Új!\n\n![](diagram:f1)\n\n![felirat: A](diagram:a) ![](diagram:b)"),
            ["figure_caption_missing"]
        );
        assert_eq!(
            codes("Új!\n\n![felirat: 1. ábra](diagram:f1)\n\n![felirat: A](diagram:a)\n\n![](diagram:b)"),
            ["figure_row_split"]
        );
    }

    #[test]
    fn solid_and_triangle_labels_follow_their_dimensions() {
        use hm_math_core::verify::figures::check_label_dimensions;
        let shape =
            |a: f64, label: &str| json!({"kind": "shape", "shape": "cube", "a": a, "labels": {"a": label}});
        assert!(
            check_label_dimensions(
                "k",
                &labelled_dimensions(&shape(4.0, "a = 4 cm"), &shape(6.0, "a = 6 cm"))
            )
            .is_empty()
        );
        let bad = check_label_dimensions(
            "k",
            &labelled_dimensions(&shape(4.0, "a = 4 cm"), &shape(6.0, "a = 4 cm")),
        );
        assert_eq!(bad.len(), 1);
        let tri = |c: f64, label: &str| json!({"kind": "triangle", "sides": [3.0, 4.0, c], "side_labels": ["", "", label]});
        let bad = check_label_dimensions("t", &labelled_dimensions(&tri(5.0, "c = 5"), &tri(6.0, "c = 5")));
        assert_eq!(bad[0].code, "figure_label_mismatch");
    }

    #[test]
    fn older_figure_kinds_check_only_their_data_against_the_text() {
        assert!(text_checked("coordinate", "points.0.x"));
        assert!(!text_checked("coordinate", "x_max"));
        assert!(text_checked("number_line", "intervals.0.from.value"));
        assert!(!text_checked("number_line", "step"));
        assert!(text_checked("venn", "region_texts.ab"));
        assert!(!text_checked("venn", "set_count"));
        assert!(text_checked("chart", "x_min"));
    }

    #[test]
    fn a_tree_variant_changes_names_and_probabilities_only() {
        assert!(leaf_allowed("tree", "branches.0.prob"));
        assert!(leaf_allowed("tree", "branches.1.children.0.result"));
        assert!(leaf_allowed("tree", "root"));
        assert!(!leaf_allowed("tree", "orientation"));
    }

    #[test]
    fn triangle_labels_are_checked_against_the_drawn_sides() {
        use hm_math_core::verify::figures::check_label_dimensions;
        let tri = |sides: [f64; 3], c: &str| json!({"kind": "triangle", "template": "right", "sides": sides, "side_labels": ["", "", c]});
        // The model kept the ignored stored hypotenuse 5; the drawn one is 10, as the label says.
        let dims = labelled_dimensions(&tri([3.0, 4.0, 5.0], "c = 5"), &tri([6.0, 8.0, 5.0], "c = 10"));
        assert!(check_label_dimensions("t", &dims).is_empty(), "{dims:?}");
        let dims = labelled_dimensions(&tri([3.0, 4.0, 5.0], "c = 5"), &tri([6.0, 8.0, 5.0], "c = 5"));
        assert_eq!(check_label_dimensions("t", &dims).len(), 1);
    }

    #[test]
    fn a_figure_moved_into_a_sentence_fails() {
        let codes: Vec<String> = figure_layout_reasons(
            "Nézd!\n\n![felirat: A](diagram:a)",
            "Nézd: ![felirat: A](diagram:a)",
        )
        .into_iter()
        .map(|r| r.code)
        .collect();
        assert_eq!(codes, ["figure_not_on_own_line"]);
    }
}

#[cfg(test)]
mod family_filter_tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn codes(statement: &str) -> Vec<&'static str> {
        let p = ProblemForAi {
            statement_md: statement.into(),
            solution_md: None,
            evfolyam: 9,
            temakor_fo: "x".into(),
            temakor_al: None,
            nehezseg: 1,
            points: None,
            diagrams: Vec::new(),
            has_static_figure: false,
            static_diagrams: Vec::new(),
            answer_spaces: Vec::new(),
        };
        candidate_families(hm_math_core::verify::families(), &p)
            .iter()
            .map(|f| f.code)
            .collect()
    }

    #[test]
    fn a_trivial_true_false_statement_offers_only_generic() {
        assert_eq!(codes("Igaz vagy hamis? $2 + 2 = 6$"), ["generic"]);
    }

    #[test]
    fn equations_keep_their_families_and_the_schema_shrinks() {
        let q = codes("Oldja meg az $x^2 - 5x + 6 = 0$ egyenletet!");
        assert!(q.contains(&"quadratic_eq") && q.contains(&"linear_eq") && q.contains(&"generic"));
        assert!(!q.contains(&"triangle") && !q.contains(&"statistics_dataset"));
        assert!(codes("$\\sqrt{x + 3} = x - 3$").contains(&"sqrt_eq"));
        assert!(codes("$\\log_2 (x - 1) = 3$").contains(&"log_eq"));
        assert!(codes("Egy számtani sorozatban $a_1 = 3$ és $d = 4$.").contains(&"arithmetic_seq"));
        assert!(codes("Egy háromszög oldalai 3, 4 és 5 cm.").contains(&"triangle"));
        assert!(codes("Oldd meg: $$x^2-5x+6=0$$").contains(&"quadratic_eq"));
        assert!(codes("Oldd meg az egyenletet:\n\n$$3(x-2) = 12$$").contains(&"linear_eq"));
        assert!(
            codes("Oldd meg: 3(x-2) = 12").contains(&"linear_eq"),
            "plain text without $"
        );
        assert!(codes("Egy 5 m hosszú létra a falnak támaszkodik.").contains(&"right_triangle"));
        assert!(codes("Mennyi az 1, 4, 7, 10, … sorozat 20. eleme?").contains(&"arithmetic_seq"));
        assert_eq!(math_spans("a \\$5 és $x$ meg $$y$$"), ["x", "y"]);
        // `\text{cm}` is not an unknown.
        assert!(!codes("$5\\text{ cm} + 3\\text{ cm} = 8\\text{ cm}$").contains(&"linear_eq"));
        let all = hm_math_core::verify::families();
        let full = serde_json::to_string(&variant_schema(&all, None, &[]))
            .unwrap()
            .len();
        let p = ProblemForAi {
            statement_md: "Igaz vagy hamis? $2 + 2 = 6$".into(),
            solution_md: None,
            evfolyam: 9,
            temakor_fo: "x".into(),
            temakor_al: None,
            nehezseg: 1,
            points: None,
            diagrams: Vec::new(),
            has_static_figure: false,
            static_diagrams: Vec::new(),
            answer_spaces: Vec::new(),
        };
        let few = candidate_families(all, &p);
        let small = serde_json::to_string(&variant_schema(&few, None, &[]))
            .unwrap()
            .len();
        assert!(small * 5 < full, "{small} vs {full}");
    }
}
