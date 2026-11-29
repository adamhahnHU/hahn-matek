//! Pipeline inputs/outputs (SPEC §5.6, ADR-007, ADR-009). Content travels as Markdown-math (see
//! `hm_math_core::doc`); `hm-app` converts sheet items to and from these types.

use std::collections::BTreeSet;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

use hm_math_core::verify::{
    DifficultyProfile, FailReason, FamilyInfo, Invariants, MutationCandidate, Verdict,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::prompts;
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

/// Max stage-2 attempts per problem (SPEC §5.6 step 4).
pub const MAX_ATTEMPTS: u8 = 3;
/// Group B concurrency (bounded to stay inside free-tier rate limits).
pub const GROUP_B_CONCURRENCY: usize = 3;
/// Parity tolerance per pair: relative to A's score, with an absolute floor.
pub const PARITY_REL_TOLERANCE: f64 = 0.15;
pub const PARITY_ABS_TOLERANCE: f64 = 0.5;

const HU_UNVERIFIABLE: &str =
    "Ehhez a feladattípushoz nincs automatikus matematikai ellenőrzés – kézi ellenőrzés javasolt.";
const HU_REJECTED: &str = "Az automatikus ellenőrzés nem fogadta el a változatot – kézi ellenőrzés javasolt.";
/// Addendum B.2 copy for a raster figure that cannot follow the new numbers.
pub const HU_STATIC_FIGURE: &str = "Az ábra nem frissült automatikusan — ellenőrizze a számokat!";
const HU_FAMILY_CHANGED: &str = "Az új változat más feladattípusba került, mint az eredeti feladat.";
const HU_DIAGRAM_MISMATCH: &str = "Az ábra adatai nem frissültek megfelelően az új számokhoz.";

/// The deterministic gate used by the pipelines. [`MathCoreVerifier`] delegates to `hm_math_core::verify`; tests
/// substitute stubs.
pub trait Verifier: Send + Sync {
    fn families(&self) -> Vec<FamilyInfo>;
    fn derive_invariants(&self, family: &str, params: &Value) -> Invariants;
    fn verify(&self, candidate: &MutationCandidate, invariants: &Invariants) -> Verdict;
    fn difficulty_profile(&self, family: &str, params: &Value, nehezseg: u8) -> DifficultyProfile;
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

/// Stage 1 result after local cross-checking.
#[derive(Debug, Clone)]
struct Analysis {
    family: String,
    params: Value,
    skill: String,
    solution_type: String,
    invariants: Invariants,
    /// Human-readable notes where the model's claimed invariants disagree with the local recomputation.
    claim_mismatches: Vec<String>,
}

#[derive(Debug, Clone)]
struct Draft {
    statement_md: String,
    solution_md: Option<String>,
    diagrams: Vec<DiagramParams>,
    family: String,
    params: Value,
    claimed_solution: Value,
    reasons: Vec<FailReason>,
}

/// Internal result carrying what the parity check needs.
#[derive(Debug, Clone)]
struct MutationRun {
    outcome: MutationOutcome,
    family_a: String,
    params_a: Value,
    params_b: Value,
}

fn problem_text(p: &ProblemForAi) -> String {
    let mut t = format!(
        "PROBLEM (A csoport)\nÉvfolyam: {}\nTémakör: {}{}\nNehézség (1–5): {}\n",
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
    if p.has_static_figure {
        t.push_str("\nThe problem also has a raster figure that cannot be changed: keep every quantity the figure shows.\n");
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

fn invariants_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "integer_roots": {"type": "boolean"},
            "rational_roots": {"type": "boolean"},
            "real_solution_count": {"type": ["integer", "null"]},
            "positive_integer_quantities": {"type": "boolean"},
            "special_angles": {"type": "boolean"}
        },
        "required": ["integer_roots", "rational_roots", "real_solution_count", "positive_integer_quantities", "special_angles"]
    })
}

fn stage1_schema(families: &[FamilyInfo]) -> Value {
    let mut family = json!({"type": "string"});
    if !families.is_empty() {
        family["enum"] = json!(families.iter().map(|f| f.code).collect::<Vec<_>>());
    }
    let mut schema = json!({
        "type": "object",
        "properties": {
            "family": family,
            "params": {"type": "object"},
            "skill": {"type": "string"},
            "solution_type": {"type": "string"},
            "geometric_constraints": {"type": "array", "items": {"type": "string"}},
            "claimed_invariants": invariants_schema()
        },
        "required": ["family", "params", "skill", "solution_type", "geometric_constraints", "claimed_invariants"]
    });
    if !families.is_empty() {
        // Family-specific params shape, validated locally (repair retry on mismatch).
        schema["anyOf"] = Value::Array(
            families
                .iter()
                .map(|f| json!({"properties": {"family": {"const": f.code}, "params": f.params_schema}}))
                .collect(),
        );
    }
    schema
}

fn stage2_schema(family: Option<&FamilyInfo>, family_code: &str, diagram_ids: &[String]) -> Value {
    let params = family.map_or_else(|| json!({"type": "object"}), |f| f.params_schema.clone());
    let solution = family.map_or_else(|| json!({}), |f| f.solution_schema.clone());
    let mut item_id = json!({"type": "string"});
    if !diagram_ids.is_empty() {
        item_id["enum"] = json!(diagram_ids);
    }
    let mut diagrams = json!({
        "type": "array",
        "items": {
            "type": "object",
            "properties": {"id": item_id, "spec": {"type": "object"}},
            "required": ["id", "spec"]
        }
    });
    if diagram_ids.is_empty() {
        diagrams["maxItems"] = json!(0);
    }
    json!({
        "type": "object",
        "properties": {
            "statement_md": {"type": "string"},
            "solution_md": {"type": "string"},
            // Not an enum: a different family is a verifier-style failure (fed back, retried), not a schema error.
            "family": {"type": "string", "description": format!("must be exactly `{family_code}`")},
            "params": params,
            "claimed_solution": solution,
            "diagram_params": diagrams
        },
        "required": ["statement_md", "solution_md", "family", "params", "claimed_solution", "diagram_params"]
    })
}

fn json_bool(v: &Value, k: &str) -> Option<bool> {
    v.get(k).and_then(Value::as_bool)
}

fn compare_claims(claimed: &Value, local: &Invariants) -> Vec<String> {
    let mut out = Vec::new();
    let flags = [
        ("integer_roots", local.integer_roots),
        ("rational_roots", local.rational_roots),
        ("positive_integer_quantities", local.positive_integer_quantities),
        ("special_angles", local.special_angles),
    ];
    for (k, l) in flags {
        if let Some(c) = json_bool(claimed, k)
            && c != l
        {
            out.push(format!("{k}: you claimed {c}, local recomputation gives {l}"));
        }
    }
    let claimed_count = claimed
        .get("real_solution_count")
        .and_then(Value::as_u64)
        .and_then(|n| u8::try_from(n).ok());
    if local.real_solution_count.is_some() && claimed_count != local.real_solution_count {
        out.push(format!(
            "real_solution_count: you claimed {claimed_count:?}, local recomputation gives {:?}",
            local.real_solution_count
        ));
    }
    out
}

async fn analyze(
    router: &Router,
    verifier: &dyn Verifier,
    families: &[FamilyInfo],
    problem: &ProblemForAi,
) -> Result<Analysis, AiError> {
    let req = AiRequest::new(Task::GroupBMutation, prompts::stage1_system(&catalogue(families)))
        .schema(stage1_schema(families))
        .text(problem_text(problem));
    let json = router.complete(req).await?.json.ok_or(AiError::BadResponse)?;
    let mut family = json
        .get("family")
        .and_then(Value::as_str)
        .unwrap_or("generic")
        .to_string();
    if !families.is_empty() && !families.iter().any(|f| f.code == family) {
        family = "generic".to_string();
    }
    let params = json.get("params").cloned().unwrap_or_else(|| json!({}));
    let invariants = verifier.derive_invariants(&family, &params);
    let claim_mismatches = compare_claims(
        json.get("claimed_invariants").unwrap_or(&Value::Null),
        &invariants,
    );
    let s = |k: &str| {
        json.get(k)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    };
    Ok(Analysis {
        family,
        params,
        skill: s("skill"),
        solution_type: s("solution_type"),
        invariants,
        claim_mismatches,
    })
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

fn stage2_user(problem: &ProblemForAi, a: &Analysis, previous: Option<&Draft>) -> String {
    let mut t = problem_text(problem);
    t.push_str(&format!(
        "\nANALYSIS\nFamily: `{}`\nGroup A params: {}\nSkill: {}\nSolution type: {}\nInvariants to preserve \
         (recomputed locally, authoritative): {}\n",
        a.family,
        a.params,
        a.skill,
        a.solution_type,
        serde_json::to_string(&a.invariants).unwrap_or_default()
    ));
    if !a.claim_mismatches.is_empty() {
        t.push_str(&format!(
            "Note — the classification's claimed invariants disagree with the local recomputation (local wins):\n- {}\n",
            a.claim_mismatches.join("\n- ")
        ));
    }
    if let Some(d) = previous {
        let prev = json!({
            "statement_md": d.statement_md,
            "params": d.params,
            "claimed_solution": d.claimed_solution,
            "diagram_params": d.diagrams.iter().map(|x| json!({"id": x.id, "spec": x.spec})).collect::<Vec<_>>()
        });
        let reasons: Vec<String> = d
            .reasons
            .iter()
            .map(|r| format!("- [{}] {}", r.code, r.detail_en))
            .collect();
        t.push_str(&format!(
            "\n{}\n{}\n\nRejected variant:\n{}\n",
            prompts::RETRY_FEEDBACK_HEADER,
            reasons.join("\n"),
            prev
        ));
    }
    t
}

/// Stage 2 + 3: one mutation attempt, normalized and verified. `Err` only for router errors.
async fn attempt(
    router: &Router,
    verifier: &dyn Verifier,
    family: Option<&FamilyInfo>,
    problem: &ProblemForAi,
    mode: MutationMode,
    a: &Analysis,
    previous: Option<&Draft>,
) -> Result<(Draft, Verdict), AiError> {
    let mode_text = match mode {
        MutationMode::NumbersOnly => prompts::MODE_NUMBERS_ONLY,
        MutationMode::StoryAndNumbers => prompts::MODE_STORY_AND_NUMBERS,
    };
    let ids: Vec<String> = problem.diagrams.iter().map(|d| d.id.clone()).collect();
    let req = AiRequest::new(Task::GroupBMutation, prompts::stage2_system(mode_text))
        .schema(stage2_schema(family, &a.family, &ids))
        .text(stage2_user(problem, a, previous));
    let json = router.complete(req).await?.json.ok_or(AiError::BadResponse)?;

    let (statement_md, _) = hm_math_core::normalize_text(
        json.get("statement_md")
            .and_then(Value::as_str)
            .unwrap_or_default(),
    );
    let solution_md = json
        .get("solution_md")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .map(|s| hm_math_core::normalize_text(s).0);
    let diagrams: Vec<DiagramParams> = json
        .get("diagram_params")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|d| {
                    Some(DiagramParams {
                        id: d.get("id")?.as_str()?.to_string(),
                        spec: d.get("spec")?.clone(),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let params = json.get("params").cloned().unwrap_or(Value::Null);
    let claimed_solution = json.get("claimed_solution").cloned().unwrap_or(Value::Null);

    let mut statement_latex = Vec::new();
    collect_math(
        &hm_math_core::doc::from_markdown_math(&statement_md).doc,
        &mut statement_latex,
    );
    let candidate = MutationCandidate {
        family: a.family.clone(),
        params: params.clone(),
        claimed_solution: claimed_solution.clone(),
        statement_latex,
    };
    let mut verdict = verifier.verify(&candidate, &a.invariants);

    // ADR-007 forward note: the variant must keep the original's family (a new story may not smuggle in a different
    // mathematical model). Always a retryable failure, even when the verifier could not judge the draft.
    let returned_family = json.get("family").and_then(Value::as_str).unwrap_or_default();
    if returned_family != a.family {
        let mut reasons = verdict.reasons().to_vec();
        reasons.push(FailReason {
            code: "family_changed".into(),
            detail_en: format!(
                "the variant must stay in family `{}` with the same structure and invariants; you returned family \
                 `{returned_family}`",
                a.family
            ),
            detail_hu: HU_FAMILY_CHANGED.into(),
        });
        verdict = Verdict::Fail { reasons };
    }

    // Local lockstep check: every parametric diagram must come back exactly once.
    let want: BTreeSet<&str> = ids.iter().map(String::as_str).collect();
    let got: BTreeSet<&str> = diagrams.iter().map(|d| d.id.as_str()).collect();
    if want != got || diagrams.len() != ids.len() {
        let reason = FailReason {
            code: "diagram_mismatch".into(),
            detail_en: format!(
                "diagram_params must contain each of these diagram ids exactly once, with values updated to the new \
                 numbers: {ids:?}"
            ),
            detail_hu: HU_DIAGRAM_MISMATCH.into(),
        };
        verdict = match verdict {
            Verdict::Pass => Verdict::Fail {
                reasons: vec![reason],
            },
            Verdict::Fail { mut reasons } => {
                reasons.push(reason);
                Verdict::Fail { reasons }
            }
            Verdict::Unverifiable { mut reasons } => {
                reasons.push(reason);
                Verdict::Unverifiable { reasons }
            }
        };
    }
    // Keep diagrams in input order.
    let mut ordered = Vec::with_capacity(ids.len());
    for id in &ids {
        if let Some(d) = diagrams.iter().find(|d| &d.id == id) {
            ordered.push(d.clone());
        }
    }
    let draft = Draft {
        statement_md,
        solution_md,
        diagrams: ordered,
        family: a.family.clone(),
        params,
        claimed_solution,
        reasons: verdict.reasons().to_vec(),
    };
    Ok((draft, verdict))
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

async fn mutate_inner(
    router: &Router,
    verifier: &dyn Verifier,
    problem: &ProblemForAi,
    mode: MutationMode,
) -> Result<MutationRun, AiError> {
    let families = verifier.families();
    let analysis = analyze(router, verifier, &families, problem).await?;
    let family_info = families.iter().find(|f| f.code == analysis.family);

    let mut best: Option<Draft> = None;
    let mut last: Option<Draft> = None;
    let mut attempts: u8 = 0;
    let mut final_state: Option<(bool, Vec<String>)> = None;
    while attempts < MAX_ATTEMPTS {
        attempts += 1;
        let result = attempt(
            router,
            verifier,
            family_info,
            problem,
            mode,
            &analysis,
            last.as_ref(),
        )
        .await;
        let (draft, verdict) = match result {
            Ok(x) => x,
            // A later attempt failed at the network/format level: ship the best draft so far, amber.
            Err(e) => match best.take() {
                Some(b) => {
                    let reasons = hungarian_reasons(&b.reasons, HU_REJECTED);
                    best = Some(b);
                    final_state = Some((false, reasons));
                    break;
                }
                None => return Err(e),
            },
        };
        let better = best
            .as_ref()
            .is_none_or(|b| draft.reasons.len() <= b.reasons.len());
        match verdict {
            Verdict::Pass => {
                best = Some(draft);
                final_state = Some((true, Vec::new()));
                break;
            }
            Verdict::Unverifiable { reasons } => {
                best = Some(draft);
                final_state = Some((false, hungarian_reasons(&reasons, HU_UNVERIFIABLE)));
                break;
            }
            Verdict::Fail { .. } => {
                if better {
                    best = Some(draft.clone());
                }
                last = Some(draft);
            }
        }
    }
    let best = best.ok_or(AiError::BadResponse)?;
    let (mut verified, mut reasons_hu) =
        final_state.unwrap_or_else(|| (false, hungarian_reasons(&best.reasons, HU_REJECTED)));
    if problem.has_static_figure {
        verified = false;
        reasons_hu.push(HU_STATIC_FIGURE.to_string());
    }
    Ok(MutationRun {
        family_a: analysis.family.clone(),
        params_a: analysis.params.clone(),
        params_b: best.params.clone(),
        outcome: MutationOutcome {
            statement_md: best.statement_md,
            solution_md: best.solution_md,
            diagrams: best.diagrams,
            verified,
            reasons_hu,
            attempts,
            family: Some(best.family),
        },
    })
}

/// Addendum B core (ADR-007 forward note): structural analysis → parameter mutation → deterministic verification →
/// bounded retry (max [`MAX_ATTEMPTS`]). Never returns a failing draft as verified: on repeated `Fail` or on
/// `Unverifiable` the best draft comes back with `verified = false` and Hungarian `reasons_hu` for the amber
/// „Kézi ellenőrzés javasolt” badge. `Err` only when no draft could be produced at all.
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
            .map(|s| hm_math_core::normalize_text(s).0)
    };
    Ok(ModelSolution {
        domain_md: section("domain_md"),
        theorems_md: section("theorems_md").ok_or(AiError::BadResponse)?,
        steps_md: section("steps_md").ok_or(AiError::BadResponse)?,
        answer_md: section("answer_md").ok_or(AiError::BadResponse)?,
    })
}
