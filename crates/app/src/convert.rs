//! Sheet item ⇄ AI pipeline conversions (Group B mutation, Modellmegoldás).

use hm_ai::pipeline::{DiagramParams, ModelSolution, MutationOutcome, ParityReport, ProblemForAi};
use hm_math_core::doc;
use hm_store::model::{Figure, ItemVerification, SheetItem, VerificationStatus};
use serde_json::{Value, json};

/// Shown when a parametric figure could not be carried over to the B variant automatically.
pub(crate) const DIAGRAM_NOT_UPDATED_HU: &str =
    "Az ábra nem frissült automatikusan — ellenőrizze a számokat!";

/// Section headings of the Modellmegoldás document (SPEC §5.6 Pipeline B).
pub(crate) const SECTION_DOMAIN_HU: &str = "Értelmezési tartomány, feltételek";
pub(crate) const SECTION_THEOREMS_HU: &str = "Alkalmazott tételek, összefüggések";
pub(crate) const SECTION_STEPS_HU: &str = "Részletes számítási lépések";
pub(crate) const SECTION_ANSWER_HU: &str = "Ellenőrzés és szöveges válasz";

/// A sheet item as handed to the AI pipelines.
pub(crate) fn problem_for_ai(item: &SheetItem) -> ProblemForAi {
    let mut diagrams = Vec::new();
    let mut has_static_figure = false;
    for fig in &item.diagrams {
        match fig {
            Figure::Parametric { id, spec, .. } => {
                if let Ok(spec) = serde_json::to_value(spec) {
                    diagrams.push(DiagramParams {
                        id: id.clone(),
                        spec,
                    });
                }
            }
            Figure::Asset { .. } => has_static_figure = true,
        }
    }
    ProblemForAi {
        statement_md: doc::to_markdown_math(&item.content_doc),
        solution_md: item.solution_doc.as_ref().map(doc::to_markdown_math),
        evfolyam: item.meta.evfolyam,
        temakor_fo: item.meta.temakor_fo.code().to_string(),
        temakor_al: item.meta.temakor_al.clone(),
        nehezseg: item.meta.nehezseg,
        points: item.points,
        diagrams,
        has_static_figure,
    }
}

/// Builds the B item mirroring `a` from a mutation outcome.
pub(crate) fn group_b_item(a: &SheetItem, outcome: MutationOutcome) -> SheetItem {
    let mut reasons_hu = outcome.reasons_hu;
    let mut diagram_stale = false;
    let diagrams = a
        .diagrams
        .iter()
        .map(|fig| match fig {
            Figure::Parametric { id, spec, width_mm } => {
                let updated = outcome
                    .diagrams
                    .iter()
                    .find(|d| &d.id == id)
                    .and_then(|d| serde_json::from_value::<hm_diagrams::DiagramSpec>(d.spec.clone()).ok());
                let spec = match updated {
                    Some(s) => s,
                    None => {
                        diagram_stale = true;
                        spec.clone()
                    }
                };
                Figure::Parametric {
                    id: id.clone(),
                    spec,
                    width_mm: *width_mm,
                }
            }
            asset @ Figure::Asset { .. } => asset.clone(),
        })
        .collect();
    if diagram_stale && !reasons_hu.iter().any(|r| r == DIAGRAM_NOT_UPDATED_HU) {
        reasons_hu.push(DIAGRAM_NOT_UPDATED_HU.to_string());
    }
    let status = if outcome.verified && reasons_hu.is_empty() {
        VerificationStatus::Verified
    } else {
        VerificationStatus::ManualCheck
    };
    SheetItem {
        id: uuid::Uuid::now_v7().to_string(),
        origin_problem_id: None,
        points: a.points,
        content_doc: doc::from_markdown_math(&outcome.statement_md).doc,
        solution_doc: outcome
            .solution_md
            .as_deref()
            .map(|md| doc::from_markdown_math(md).doc),
        diagrams,
        meta: a.meta.clone(),
        pair_id: Some(a.id.clone()),
        verification: Some(ItemVerification {
            status,
            reasons_hu,
            attempts: outcome.attempts,
            family: outcome.family,
        }),
    }
}

/// Parity outliers come back as 0-based item indices; the UI wants B item ids.
pub(crate) fn map_parity(mut parity: ParityReport, b_items: &[SheetItem]) -> ParityReport {
    parity.outliers = parity
        .outliers
        .iter()
        .filter_map(|o| o.parse::<usize>().ok())
        .filter_map(|i| b_items.get(i).map(|b| b.id.clone()))
        .collect();
    parity
}

fn bold_heading(text: &str) -> Value {
    json!({
        "type": "paragraph",
        "content": [{"type": "text", "text": text, "marks": [{"type": "bold"}]}]
    })
}

fn blocks_of(md: &str) -> Vec<Value> {
    match doc::from_markdown_math(md).doc.get("content") {
        Some(Value::Array(blocks)) => blocks.clone(),
        _ => Vec::new(),
    }
}

/// One Tiptap document: bold section heading + section content, in the mandated order.
pub(crate) fn model_solution_doc(sol: &ModelSolution) -> Value {
    let mut content = Vec::new();
    let mut section = |title: &str, md: &str| {
        content.push(bold_heading(title));
        content.extend(blocks_of(md));
    };
    if let Some(domain) = sol.domain_md.as_deref().filter(|d| !d.trim().is_empty()) {
        section(SECTION_DOMAIN_HU, domain);
    }
    section(SECTION_THEOREMS_HU, &sol.theorems_md);
    section(SECTION_STEPS_HU, &sol.steps_md);
    section(SECTION_ANSWER_HU, &sol.answer_md);
    json!({"type": "doc", "content": content})
}
