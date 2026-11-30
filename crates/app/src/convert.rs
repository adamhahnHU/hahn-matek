//! Sheet item ⇄ AI pipeline conversions (Group B mutation, Modellmegoldás).

use hm_ai::composer::{CandidateSummary, ComposePreset, DocumentType, SearchBankArgs, truncate_statement};
use hm_ai::pipeline::{
    DiagramParams, ModelSolution, MutationMode, MutationOutcome, ParityReport, ProblemForAi,
};
use hm_math_core::doc;
use hm_store::compose::CandidateFilter;
use hm_store::model::{
    ExamLevel, ExamSession, Figure, ItemMeta, ItemVerification, Problem, SheetItem, SourceKind, Tipus,
    VerificationStatus,
};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::contracts::{ComposerPreset, VariantMode, VariantResult};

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
                    diagrams.push(DiagramParams { id: id.clone(), spec });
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
        answer_space: data_answer_space(item),
    }
}

// ------------------------------------------------------------------ answer space adapter (ADR-017)
//
// The AI pipeline works on the answer space as JSON. These functions are the only place that knows where it sits on a
// sheet item: today `SheetItem.answer: Option<AnswerSpace>`. Any nesting under `answer` / `answers` (a list, or an
// object of lists such as per-sub-part spaces) is searched too, so a change of that field's shape needs no pipeline
// change.

/// Answer-space kinds whose content depends on the problem's numbers.
fn has_problem_data(a: &Value) -> bool {
    match a.get("kind").and_then(Value::as_str) {
        Some("value_table" | "coordinate") => true,
        Some("short_answer") => a.get("unit").is_some_and(Value::is_string),
        _ => false,
    }
}

/// Every answer-space object (an object with a `kind`) under `answer` / `answers`, depth first.
fn answer_slots(item: &Value) -> Vec<Value> {
    fn walk(v: &Value, out: &mut Vec<Value>) {
        match v {
            Value::Object(m) if m.get("kind").is_some_and(Value::is_string) => out.push(v.clone()),
            Value::Object(m) => m.values().for_each(|c| walk(c, out)),
            Value::Array(a) => a.iter().for_each(|c| walk(c, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    for k in ["answer", "answers"] {
        if let Some(v) = item.get(k) {
            walk(v, &mut out);
        }
    }
    out
}

/// The first answer space of the item that carries problem data (what the variant must update).
pub(crate) fn data_answer_space(item: &SheetItem) -> Option<Value> {
    let v = serde_json::to_value(item).ok()?;
    answer_slots(&v).into_iter().find(has_problem_data)
}

/// `item` with the answer space equal to `old` replaced by `new` (wherever it sits); unchanged when the result would
/// not deserialize (e.g. an out-of-range coordinate) — the original answer space is then kept.
pub(crate) fn with_answer_space(item: SheetItem, old: &Value, new: &Value) -> SheetItem {
    fn replace(v: &mut Value, old: &Value, new: &Value) {
        if v == old {
            *v = new.clone();
            return;
        }
        match v {
            Value::Object(m) => m.values_mut().for_each(|c| replace(c, old, new)),
            Value::Array(a) => a.iter_mut().for_each(|c| replace(c, old, new)),
            _ => {}
        }
    }
    let Ok(mut v) = serde_json::to_value(&item) else {
        return item;
    };
    for k in ["answer", "answers"] {
        if let Some(slot) = v.get_mut(k) {
            replace(slot, old, new);
        }
    }
    serde_json::from_value(v).unwrap_or(item)
}

/// Copies `widthMm` of every figure node in `original` onto the figure nodes with the same `ref` in `doc` (the
/// Markdown-math round trip does not carry print widths).
pub(crate) fn keep_figure_widths(doc: &mut Value, original: &Value) {
    fn widths(v: &Value, out: &mut Vec<(String, Value)>) {
        match v {
            Value::Object(m) => {
                if m.get("type").and_then(Value::as_str) == Some("figure")
                    && let Some(attrs) = m.get("attrs")
                    && let (Some(r), Some(w)) =
                        (attrs.get("ref").and_then(Value::as_str), attrs.get("widthMm"))
                    && !w.is_null()
                {
                    out.push((r.to_string(), w.clone()));
                }
                m.values().for_each(|c| widths(c, out));
            }
            Value::Array(a) => a.iter().for_each(|c| widths(c, out)),
            _ => {}
        }
    }
    fn apply(v: &mut Value, w: &[(String, Value)]) {
        match v {
            Value::Object(m) => {
                if m.get("type").and_then(Value::as_str) == Some("figure")
                    && let Some(Value::Object(attrs)) = m.get_mut("attrs")
                    && let Some(r) = attrs.get("ref").and_then(Value::as_str).map(str::to_string)
                    && let Some((_, width)) = w.iter().find(|(id, _)| *id == r)
                {
                    attrs.insert("widthMm".into(), width.clone());
                }
                m.values_mut().for_each(|c| apply(c, w));
            }
            Value::Array(a) => a.iter_mut().for_each(|c| apply(c, w)),
            _ => {}
        }
    }
    let mut w = Vec::new();
    widths(original, &mut w);
    if !w.is_empty() {
        apply(doc, &w);
    }
}

/// Builds the B item mirroring `a` from a mutation outcome.
pub(crate) fn group_b_item(a: &SheetItem, outcome: MutationOutcome) -> SheetItem {
    let (mut item, _) = mutated_copy(a, outcome);
    item.id = uuid::Uuid::now_v7().to_string();
    item.origin_problem_id = None;
    item.pair_id = Some(a.id.clone());
    item
}

/// Per-card „Másik változat” (Addendum B.2): the sheet copy with new content — same `id`, `origin_problem_id`,
/// `pair_id`, points and metadata; parametric figures synced; `verification` set.
pub(crate) fn variant_result(item: &SheetItem, outcome: MutationOutcome) -> VariantResult {
    let static_figure_warning = item.diagrams.iter().any(|f| matches!(f, Figure::Asset { .. }));
    let has_parametric = item
        .diagrams
        .iter()
        .any(|f| matches!(f, Figure::Parametric { .. }));
    let (mut new_item, stale) = mutated_copy(item, outcome);
    if static_figure_warning && let Some(v) = new_item.verification.as_mut() {
        v.status = VerificationStatus::ManualCheck;
        if !v.reasons_hu.iter().any(|r| r == DIAGRAM_NOT_UPDATED_HU) {
            v.reasons_hu.push(DIAGRAM_NOT_UPDATED_HU.to_string());
        }
    }
    VariantResult {
        item: new_item,
        diagrams_updated: has_parametric && !stale,
        static_figure_warning,
    }
}

/// `base` with the outcome's content and synced parametric figures; identity fields unchanged. Returns whether a
/// parametric figure could not be updated (kept as is, with the amber reason).
fn mutated_copy(base: &SheetItem, outcome: MutationOutcome) -> (SheetItem, bool) {
    let a = base;
    let old_answer = data_answer_space(a);
    let mut reasons_hu = outcome.reasons_hu;
    let mut diagram_stale = false;
    let diagrams =
        a.diagrams
            .iter()
            .map(|fig| match fig {
                Figure::Parametric { id, spec, width_mm } => {
                    let updated = outcome.diagrams.iter().find(|d| &d.id == id).and_then(|d| {
                        serde_json::from_value::<hm_diagrams::DiagramSpec>(d.spec.clone()).ok()
                    });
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
    let mut content_doc = doc::from_markdown_math(&outcome.statement_md).doc;
    keep_figure_widths(&mut content_doc, &a.content_doc);
    let item = SheetItem {
        // The task keeps its answer space; one with problem data follows the new numbers below.
        answer: a.answer.clone(),
        id: a.id.clone(),
        origin_problem_id: a.origin_problem_id,
        points: a.points,
        content_doc,
        solution_doc: outcome
            .solution_md
            .as_deref()
            .map(|md| doc::from_markdown_math(md).doc),
        diagrams,
        meta: a.meta.clone(),
        pair_id: a.pair_id.clone(),
        verification: Some(ItemVerification {
            status,
            reasons_hu,
            attempts: outcome.attempts,
            family: outcome.family,
        }),
    };
    let item = match (&old_answer, &outcome.answer_space) {
        (Some(old), Some(new)) => with_answer_space(item, old, new),
        _ => item,
    };
    (item, diagram_stale)
}

// ------------------------------------------------------------------ bank → sheet (ADR-005 §6: a copy, not a link)

/// Database code of a serde-`snake_case` enum (e.g. `Szint::Kozepszint` → `kozepszint`, `ExamPart::I` → `I.`).
pub(crate) fn code_of<T: Serialize>(v: &T) -> String {
    match serde_json::to_value(v) {
        Ok(Value::String(s)) => s,
        _ => String::new(),
    }
}

/// Parses a database code back into its enum (`None` for unknown codes).
pub(crate) fn from_code<T: DeserializeOwned>(code: &str) -> Option<T> {
    serde_json::from_value(Value::String(code.to_string())).ok()
}

fn session_hu(s: ExamSession) -> &'static str {
    match s {
        ExamSession::Majus => "május",
        ExamSession::Oktober => "október",
        ExamSession::Februar => "február",
    }
}

/// Teacher-facing source line, e.g. `Érettségi 2011. május • I/3` or `Sokszínű 10. • 145/8` — the same rule as the
/// frontend's `sourceLabel` (`sheet-logic.ts`).
pub(crate) fn source_label(p: &Problem) -> Option<String> {
    let Some(s) = &p.source else {
        return p.source_ref.clone();
    };
    if s.kind == SourceKind::Erettsegi {
        let head = if s.exam_level == Some(ExamLevel::Emelt) {
            "Emelt érettségi"
        } else {
            "Érettségi"
        };
        let when = [
            s.exam_year.map(|y| format!("{y}.")),
            s.exam_session.map(|x| session_hu(x).to_string()),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" ");
        let part = p.exam_part.map(|x| code_of(&x).trim_end_matches('.').to_string());
        let reference = match (&part, p.exam_number) {
            (Some(part), Some(n)) => Some(format!("{part}/{n}")),
            (Some(part), None) => Some(part.clone()),
            (None, Some(n)) => Some(n.to_string()),
            (None, None) => p.source_ref.clone(),
        };
        let title = if when.is_empty() {
            s.short_label.clone()
        } else {
            format!("{head} {when}")
        };
        return Some(match reference {
            Some(r) => format!("{title} • {r}"),
            None => title,
        });
    }
    Some(match &p.source_ref {
        Some(r) => format!("{} • {r}", s.short_label),
        None => s.short_label.clone(),
    })
}

/// Snapshot of a bank problem as a new group A item (mirrors the frontend's `itemFromProblem`).
pub(crate) fn item_from_problem(p: &Problem) -> SheetItem {
    SheetItem {
        answer: None,
        id: uuid::Uuid::now_v7().to_string(),
        origin_problem_id: Some(p.id),
        points: p.official_points.or(p.ajanlott_pontszam),
        content_doc: p.content_doc.clone(),
        solution_doc: p.solution_doc.clone(),
        diagrams: p.diagrams.clone(),
        meta: ItemMeta {
            evfolyam: p.evfolyam,
            szint: p.szint,
            temakor_fo: p.temakor_fo,
            temakor_al: p.temakor_al.clone(),
            nehezseg: p.nehezseg,
            source_label: source_label(p),
        },
        pair_id: None,
        verification: None,
    }
}

/// Compact `search_bank` candidate (model-facing only).
pub(crate) fn candidate_summary(p: &Problem) -> CandidateSummary {
    CandidateSummary {
        id: p.id,
        evfolyam: p.evfolyam,
        szint: code_of(&p.szint),
        temakor_fo: p.temakor_fo.code().to_string(),
        temakor_al: p.temakor_al.clone(),
        nehezseg: p.nehezseg,
        tipus: code_of(&p.tipus),
        source: source_label(p),
        source_kind: p.source.as_ref().map(|s| code_of(&s.kind)),
        exam_year: p.source.as_ref().and_then(|s| s.exam_year),
        exam_part: p.exam_part.map(|x| code_of(&x)),
        points: p.official_points.or(p.ajanlott_pontszam),
        statement: truncate_statement(&doc::to_markdown_math(&p.content_doc)),
    }
}

/// `search_bank` arguments (codes already validated by `hm-ai`) → store filter.
pub(crate) fn candidate_filter(a: &SearchBankArgs) -> CandidateFilter {
    CandidateFilter {
        evfolyam: a.evfolyam,
        szint: a.szint.as_deref().and_then(from_code),
        temakor_fo: a.temakor_fo.as_deref().and_then(from_code),
        nehezseg_max: a.nehezseg_max,
        tipus: a.tipus.as_deref().and_then(from_code),
        source_kind: a.source_kind.as_deref().and_then(from_code),
        exam_year_min: a.exam_year_min,
        exam_year_max: a.exam_year_max,
        exam_part: a.exam_part.as_deref().and_then(from_code),
        keywords: a.keywords.clone(),
        limit: u32::try_from(a.limit).unwrap_or(35),
    }
}

pub(crate) fn compose_preset(p: ComposerPreset) -> ComposePreset {
    match p {
        ComposerPreset::Beugro => ComposePreset::Beugro,
        ComposerPreset::OraiGyakorlo => ComposePreset::OraiGyakorlo,
        ComposerPreset::Temazaro => ComposePreset::Temazaro,
        ComposerPreset::ErettsegiGyakorlo => ComposePreset::ErettsegiGyakorlo,
    }
}

pub(crate) fn document_tipus(d: DocumentType) -> Tipus {
    match d {
        DocumentType::Gyakorlo => Tipus::Gyakorlo,
        DocumentType::Temazaro => Tipus::Temazaro,
    }
}

pub(crate) fn mutation_mode(m: VariantMode) -> MutationMode {
    match m {
        VariantMode::NumbersOnly => MutationMode::NumbersOnly,
        VariantMode::StoryAndNumbers => MutationMode::StoryAndNumbers,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answer_slots_are_found_at_any_nesting() {
        let v = json!({"answers": {"end": [{"kind": "lines", "count": 2}],
            "parts": [null, {"kind": "value_table", "header": "x", "values": ["1"], "row_label": "y"}]}});
        let slots = answer_slots(&v);
        assert_eq!(slots.len(), 2);
        assert!(!has_problem_data(&slots[0]) && has_problem_data(&slots[1]));
        assert!(!has_problem_data(&json!({"kind": "short_answer", "unit": null})));
        assert!(has_problem_data(&json!({"kind": "short_answer", "unit": "cm"})));
    }

    #[test]
    fn figure_widths_are_copied_by_ref() {
        let original =
            json!({"type": "doc", "content": [{"type": "figure", "attrs": {"ref": "f1", "widthMm": 55}}]});
        let mut doc = json!({"type": "doc", "content": [
            {"type": "paragraph", "content": [{"type": "text", "text": "x"}]},
            {"type": "figure", "attrs": {"ref": "f1"}}]});
        keep_figure_widths(&mut doc, &original);
        assert_eq!(doc["content"][1]["attrs"]["widthMm"], 55);
    }
}
