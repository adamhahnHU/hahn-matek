//! Sheet item ⇄ AI pipeline conversions (Group B mutation, Modellmegoldás).

use hm_ai::composer::{CandidateSummary, ComposePreset, DocumentType, SearchBankArgs, truncate_statement};
use hm_ai::figure_policy::{FigurePolicy, figure_policy};
use hm_ai::pipeline::{
    AnswerSpaceForAi, DiagramParams, ModelSolution, MutationMode, MutationOutcome, ParityReport, ProblemForAi,
};
use hm_math_core::doc;
use hm_store::compose::CandidateFilter;
use hm_store::model::{
    AnswerSpace, ExamLevel, ExamSession, Figure, ItemMeta, ItemVerification, Problem, SheetItem,
    SolutionOrigin, SourceKind, Tipus, VerificationStatus,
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
    let mut static_diagrams = Vec::new();
    let mut has_static_figure = false;
    for fig in &item.diagrams {
        match fig {
            Figure::Parametric { id, spec, .. } => {
                let is_static = figure_policy(spec) == FigurePolicy::Static;
                has_static_figure |= is_static;
                if let Ok(spec) = serde_json::to_value(spec) {
                    let target = if is_static {
                        &mut static_diagrams
                    } else {
                        &mut diagrams
                    };
                    target.push(DiagramParams { id: id.clone(), spec });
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
        static_diagrams,
        answer_spaces: data_answer_spaces(item)
            .into_iter()
            .map(|(_, space)| space)
            .collect(),
    }
}

// ------------------------------------------------------------------ answer spaces (ADR-017, ADR-019)

/// Whether an answer space depends on the problem's numbers (and is therefore handed to the variant).
fn has_problem_data(a: &AnswerSpace) -> bool {
    match a {
        AnswerSpace::ValueTable { .. } | AnswerSpace::Coordinate { .. } => true,
        AnswerSpace::ShortAnswer { unit, .. } => unit.is_some(),
        // ADR-027: the given values and keys of a fill-in table and the axis / five numbers of a box plot follow the
        // new data; the model rewrites them like any other answer-space value.
        AnswerSpace::Table { cells, .. } => cells
            .iter()
            .flatten()
            .any(|c| c.given.is_some() || c.key.is_some()),
        AnswerSpace::BoxPlotTemplate { .. } => true,
        _ => false,
    }
}

/// Answer keys belong to the original's numbers, and a model-written key would be printed unchecked (math-core rule:
/// never trust a model-claimed answer). A variant drops every key, and the model never sees them; the teacher fills
/// them in again (deterministic recomputation: BACKLOG).
fn drop_unrecomputable_keys(space: &mut AnswerSpace) {
    match space {
        AnswerSpace::Choice { key, .. } => *key = None,
        AnswerSpace::TrueFalse { key, .. } => *key = None,
        AnswerSpace::Figure { solution_spec, .. } => *solution_spec = None,
        AnswerSpace::BoxPlotTemplate { key, .. } => *key = None,
        AnswerSpace::Table { cells, .. } => cells.iter_mut().flatten().for_each(|c| c.key = None),
        _ => {}
    }
}

/// The item's answer blocks that carry problem data: (block index, what the pipeline sees).
pub(crate) fn data_answer_spaces(item: &SheetItem) -> Vec<(usize, AnswerSpaceForAi)> {
    item.answer_blocks()
        .unwrap_or_default()
        .iter()
        .enumerate()
        .filter(|(_, b)| has_problem_data(&b.space))
        .filter_map(|(i, b)| {
            let place = match b.part {
                None => "after the whole task".to_string(),
                Some(p) => format!("under sub-part {})", char::from(b'a' + p.min(25))),
            };
            Some((
                i,
                AnswerSpaceForAi {
                    place,
                    space: {
                        let mut space = b.space.clone();
                        drop_unrecomputable_keys(&mut space);
                        serde_json::to_value(&space).ok()?
                    },
                },
            ))
        })
        .collect()
}

/// Copies the print layout (`widthMm`, `align`, `wrap`, ADR-026) of every figure node in `original` onto the figure
/// nodes with the same `ref` in `doc`: the Markdown-math round trip does not carry widths and alignment, and the
/// teacher's layout wins over whatever the model wrote. A figure the original did not wrap is not wrapped.
pub(crate) fn keep_figure_widths(doc: &mut Value, original: &Value) {
    type Layout = (String, Option<Value>, Option<Value>, Option<Value>);
    fn layouts(v: &Value, out: &mut Vec<Layout>) {
        match v {
            Value::Object(m) => {
                if m.get("type").and_then(Value::as_str) == Some("figure")
                    && let Some(attrs) = m.get("attrs")
                    && let Some(r) = attrs.get("ref").and_then(Value::as_str)
                {
                    let get = |k: &str| attrs.get(k).filter(|w| !w.is_null()).cloned();
                    out.push((r.to_string(), get("widthMm"), get("align"), get("wrap")));
                }
                m.values().for_each(|c| layouts(c, out));
            }
            Value::Array(a) => a.iter().for_each(|c| layouts(c, out)),
            _ => {}
        }
    }
    fn apply(v: &mut Value, l: &[Layout]) {
        match v {
            Value::Object(m) => {
                if m.get("type").and_then(Value::as_str) == Some("figure")
                    && let Some(Value::Object(attrs)) = m.get_mut("attrs")
                    && let Some(r) = attrs.get("ref").and_then(Value::as_str).map(str::to_string)
                    && let Some((_, width, align, wrap)) = l.iter().find(|(id, ..)| *id == r)
                {
                    if let Some(w) = width {
                        attrs.insert("widthMm".into(), w.clone());
                    }
                    for (k, val) in [("align", align), ("wrap", wrap)] {
                        match val {
                            Some(x) => attrs.insert(k.into(), x.clone()),
                            None => attrs.remove(k),
                        };
                    }
                }
                m.values_mut().for_each(|c| apply(c, l));
            }
            Value::Array(a) => a.iter_mut().for_each(|c| apply(c, l)),
            _ => {}
        }
    }
    let mut l = Vec::new();
    layouts(original, &mut l);
    if !l.is_empty() {
        apply(doc, &l);
    }
    keep_row_gaps(doc, original);
}

/// A figure row's `gapMm` does not survive the markdown round trip: copy it from the original row that shares a
/// figure with it.
fn keep_row_gaps(doc: &mut Value, original: &Value) {
    fn refs(row: &serde_json::Map<String, Value>) -> Vec<&str> {
        row.get("content")
            .and_then(Value::as_array)
            .map(|c| {
                c.iter()
                    .filter_map(|i| i.pointer("/attrs/ref").and_then(Value::as_str))
                    .collect()
            })
            .unwrap_or_default()
    }
    fn rows(v: &Value, out: &mut Vec<(Vec<String>, Value)>) {
        match v {
            Value::Object(m) => {
                if m.get("type").and_then(Value::as_str) == Some("figureRow")
                    && let Some(g) = v.pointer("/attrs/gapMm").filter(|g| !g.is_null())
                {
                    out.push((refs(m).into_iter().map(str::to_string).collect(), g.clone()));
                }
                m.values().for_each(|c| rows(c, out));
            }
            Value::Array(a) => a.iter().for_each(|c| rows(c, out)),
            _ => {}
        }
    }
    // The original row that shares a figure with this one (a variant may reorder the figures).
    fn apply(v: &mut Value, gaps: &[(Vec<String>, Value)]) {
        match v {
            Value::Object(m) => {
                if m.get("type").and_then(Value::as_str) == Some("figureRow") {
                    let mine = refs(m);
                    if let Some((_, g)) = gaps
                        .iter()
                        .find(|(ids, _)| ids.iter().any(|id| mine.contains(&id.as_str())))
                    {
                        let g = g.clone();
                        match m.get_mut("attrs") {
                            Some(Value::Object(a)) => {
                                a.insert("gapMm".into(), g);
                            }
                            _ => {
                                m.insert("attrs".into(), serde_json::json!({ "gapMm": g }));
                            }
                        }
                    }
                }
                m.values_mut().for_each(|c| apply(c, gaps));
            }
            Value::Array(a) => a.iter_mut().for_each(|c| apply(c, gaps)),
            _ => {}
        }
    }
    let mut gaps = Vec::new();
    rows(original, &mut gaps);
    if !gaps.is_empty() {
        apply(doc, &gaps);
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
    // Pictures and static parametric figures (chart, graph, curve through points) keep their content.
    let static_figure_warning = item.diagrams.iter().any(|f| match f {
        Figure::Asset { .. } => true,
        Figure::Parametric { spec, .. } => figure_policy(spec) == FigurePolicy::Static,
    });
    let has_parametric = item.diagrams.iter().any(
        |f| matches!(f, Figure::Parametric { spec, .. } if figure_policy(spec) == FigurePolicy::Dynamic),
    );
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
    let data_blocks: Vec<usize> = data_answer_spaces(a).into_iter().map(|(i, _)| i).collect();
    let mut reasons_hu = outcome.reasons_hu;
    let mut diagram_stale = false;
    let solution_present = outcome
        .solution_md
        .as_deref()
        .is_some_and(|s| !s.trim().is_empty());
    let diagrams =
        a.diagrams
            .iter()
            .filter(|fig| !is_guide_figure(fig.id()))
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
        // The task keeps its answer spaces; those with problem data follow the new numbers below.
        answers: a.answers.clone(),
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
        // A variant never inherits the official guide (its numbers changed, ADR-020).
        scoring_guide: None,
        solution_origin: solution_present.then_some(SolutionOrigin::Ai),
        unreadable_answers: None,
    };
    // Updated answer spaces replace their blocks; one that does not deserialize keeps the original.
    let mut item = item;
    if let Some(blocks) = item.answers.as_mut() {
        for b in blocks.iter_mut() {
            drop_unrecomputable_keys(&mut b.space);
        }
        for (k, new) in outcome.answer_spaces.iter().enumerate() {
            if let (Some(&i), Some(new)) = (data_blocks.get(k), new)
                && let Ok(space) = serde_json::from_value::<AnswerSpace>(new.clone())
                && let Some(block) = blocks.get_mut(i)
            {
                block.space = space;
            }
        }
    }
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
        answers: None,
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
        scoring_guide: p.scoring_guide.clone(),
        unreadable_answers: None,
        solution_origin: p.solution_origin,
    }
}

/// Figures that belong to the official scoring guide only (ADR-020: ids start with `ut-`).
pub(crate) fn is_guide_figure(id: &str) -> bool {
    id.starts_with("ut-")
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
        topic_id: None,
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
    fn only_answer_spaces_with_problem_data_are_handed_over() {
        assert!(!has_problem_data(&AnswerSpace::Lines { count: 3 }));
        assert!(has_problem_data(&AnswerSpace::Coordinate {
            x_min: -1,
            x_max: 5,
            y_min: -2,
            y_max: 6
        }));
        let short = |unit: Option<&str>| AnswerSpace::ShortAnswer {
            unit: unit.map(str::to_string),
            label: None,
            boxed: false,
        };
        assert!(has_problem_data(&short(Some("cm"))));
        assert!(!has_problem_data(&short(None)));
        // Structured spaces (ADR-027): tables with values and box plots go to the model; letters do not.
        let cell = |given: Option<&str>| hm_store::model::AnswerCell {
            given: given.map(str::to_string),
            key: None,
        };
        let table = |c| AnswerSpace::Table {
            header_row: false,
            header_col: false,
            cells: vec![vec![c]],
        };
        assert!(has_problem_data(&table(cell(Some("2")))));
        assert!(!has_problem_data(&table(cell(None))));
        let bp = AnswerSpace::BoxPlotTemplate {
            min: 0.0,
            max: 10.0,
            step: 1.0,
            key: None,
        };
        assert!(has_problem_data(&bp));
        let mut choice = AnswerSpace::Choice {
            label: None,
            key: Some("B".into()),
        };
        assert!(!has_problem_data(&choice));
        drop_unrecomputable_keys(&mut choice);
        assert!(!choice.has_key());
        let mut keyed = AnswerSpace::BoxPlotTemplate {
            min: 0.0,
            max: 10.0,
            step: 1.0,
            key: Some(vec![1.0, 2.0, 3.0, 4.0, 5.0]),
        };
        drop_unrecomputable_keys(&mut keyed);
        assert!(!keyed.has_key());
    }

    #[test]
    fn figure_row_gaps_are_copied_by_first_figure() {
        let original = json!({"type": "doc", "content": [{"type": "figureRow", "attrs": {"gapMm": 7.5}, "content": [
            {"type": "figureRowItem", "attrs": {"ref": "a"}}, {"type": "figureRowItem", "attrs": {"ref": "b"}}]}]});
        // Reordered by the variant: still the same row.
        let mut doc = json!({"type": "doc", "content": [{"type": "figureRow", "content": [
            {"type": "figureRowItem", "attrs": {"ref": "b"}}, {"type": "figureRowItem", "attrs": {"ref": "a"}}]}]});
        keep_figure_widths(&mut doc, &original);
        assert_eq!(doc["content"][0]["attrs"]["gapMm"], 7.5);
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

    #[test]
    fn figure_alignment_and_wrap_are_copied_by_ref() {
        let original = json!({"type": "doc", "content": [
            {"type": "figure", "attrs": {"ref": "f1", "align": "right", "wrap": true}},
            {"type": "figure", "attrs": {"ref": "f2"}}]});
        let mut doc = json!({"type": "doc", "content": [
            {"type": "figure", "attrs": {"ref": "f2", "align": "left", "wrap": true}},
            {"type": "figure", "attrs": {"ref": "f1"}}]});
        keep_figure_widths(&mut doc, &original);
        assert_eq!(
            doc["content"][1]["attrs"],
            json!({"ref": "f1", "align": "right", "wrap": true})
        );
        assert_eq!(doc["content"][0]["attrs"], json!({"ref": "f2"}));
    }
}
