//! Generates the Typst source for a [`Sheet`]: the embedded template followed by a body that calls it.
//!
//! All teacher text is emitted as Typst *string literals* (`#"…"`), so no character typed by the teacher can be
//! interpreted as markup. Math comes from `hm_math_core::to_typst`. The byte range of every formula and figure is
//! recorded, so a compile error located inside one of them can be answered with a per-element fallback (plain-text
//! formula, placeholder figure) instead of failing the whole export.

use std::collections::HashSet;
use std::fmt::Write as _;
use std::ops::Range;

use hm_math_core::doc::{Block, FigureAlign, FigureItem, Inline, ListStyle, TableRow};
use hm_store::model::{AnswerSpace, CellStyle, HAlign, PointsPlacement};

use crate::header::{CellContent, RowView};

use crate::answer;
use crate::content::{Engines, FigureData, GuideView, ResolvedFigure, Sheet, Task};
use crate::page::{A4_WIDTH_MM, MARGIN_MM};

pub(crate) const TEMPLATE: &str = include_str!("template.typ");

/// Width of one column in two-column mode (8 mm gutter).
const TWO_COLUMN_WIDTH_MM: f64 = ((A4_WIDTH_MM - 2.0 * MARGIN_MM) as f64 - 8.0) / 2.0;
const ONE_COLUMN_WIDTH_MM: f64 = (A4_WIDTH_MM - 2.0 * MARGIN_MM) as f64;
/// Narrowest text column beside a wrapped figure, and the gap between them (ADR-026; same as `hm-wrap`).
const WRAP_MIN_TEXT_MM: f64 = 60.0;
const WRAP_GAP_MM: f64 = 4.0;
/// Indent of a sub-part's text (label `a)` + `body-indent` of the template's `enum`), for answer areas inside it.
const PART_INDENT_MM: f64 = 6.0;

/// Elements that fell back after a failed compile, by emission index.
#[derive(Debug, Default, Clone)]
pub(crate) struct Fallbacks {
    pub formulas: HashSet<usize>,
    pub figures: HashSet<usize>,
}

#[derive(Debug, Clone)]
pub(crate) struct Located {
    pub range: Range<usize>,
    pub task: u32,
    /// LaTeX for formulas, figure id for figures (developer detail).
    pub what: String,
}

pub(crate) struct Markup {
    pub source: String,
    pub formulas: Vec<Located>,
    pub figures: Vec<Located>,
    /// Virtual files referenced by `image(...)`.
    pub files: Vec<(String, Vec<u8>)>,
    /// Formulas whose Typst failed the syntax pre-check (index, task, latex) — reported as warnings.
    pub precheck_failures: Vec<(usize, u32, String)>,
}

/// Escapes a Typst string literal body.
pub(crate) fn typst_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

struct Gen<'a> {
    out: String,
    engines: &'a Engines,
    fallbacks: &'a Fallbacks,
    formulas: Vec<Located>,
    figures: Vec<Located>,
    files: Vec<(String, Vec<u8>)>,
    precheck_failures: Vec<(usize, u32, String)>,
    column_width_mm: f64,
    task: u32,
    /// Printing the solution sheet's keys: structured spaces show their filled version (ADR-027 §2).
    keyed: bool,
}

pub(crate) fn build(sheet: &Sheet, engines: &Engines, fallbacks: &Fallbacks) -> Markup {
    let mut g = Gen {
        out: String::with_capacity(TEMPLATE.len() + 8192),
        engines,
        fallbacks,
        formulas: Vec::new(),
        figures: Vec::new(),
        files: Vec::new(),
        precheck_failures: Vec::new(),
        column_width_mm: if sheet.two_columns {
            TWO_COLUMN_WIDTH_MM
        } else {
            ONE_COLUMN_WIDTH_MM
        },
        task: 0,
        keyed: false,
    };
    g.out.push_str(TEMPLATE);
    g.out.push_str("\n// ---- generated body ----\n");
    let _ = writeln!(
        g.out,
        "#set document(title: {})",
        typst_str(&document_title(sheet))
    );
    let _ = writeln!(
        g.out,
        "#show: hm-setup.with(two-columns: {}, font-size: {}pt, page-numbers: {})",
        sheet.two_columns, sheet.style.font_size_pt, sheet.style.page_numbers
    );
    g.header(sheet);
    for task in &sheet.tasks {
        g.task(sheet, task);
    }
    Markup {
        source: g.out,
        formulas: g.formulas,
        figures: g.figures,
        files: g.files,
        precheck_failures: g.precheck_failures,
    }
}

fn document_title(sheet: &Sheet) -> String {
    let base = if sheet.title.is_empty() {
        "Feladatlap".to_string()
    } else {
        sheet.title.clone()
    };
    match (&sheet.group_label, sheet.solutions) {
        (Some(l), true) => format!("{base} – Modellmegoldás ({l} csoport)"),
        (None, true) => format!("{base} – Modellmegoldás"),
        (Some(l), false) => format!("{base} – {l} csoport"),
        (None, false) => base,
    }
}

/// One header cell as a call of `hm-cell`.
fn typst_cell(c: &CellContent) -> String {
    let CellContent::Field(f) = c else {
        return "[]".to_string();
    };
    let style = match f.style {
        CellStyle::Line => "line",
        CellStyle::Box => "box",
        CellStyle::Text => "text",
    };
    let opt = |name: &str, v: &Option<String>| {
        v.as_ref()
            .map(|t| format!(", {name}: {}", typst_str(t)))
            .unwrap_or_default()
    };
    let al = match f.align {
        HAlign::Left => "left",
        HAlign::Center => "center",
        HAlign::Right => "right",
    };
    format!(
        "hm-cell(\"{style}\"{}{}{}, bold: {}, al: {al}, square: {})",
        opt("label", &f.label),
        opt("value", &f.value),
        opt("suffix", &f.suffix),
        f.strong,
        f.square()
    )
}

impl Gen<'_> {
    fn header(&mut self, sheet: &Sheet) {
        let parent_scope = sheet.two_columns;
        if parent_scope {
            self.out
                .push_str("#place(top + center, scope: \"parent\", float: true, clearance: 5mm)[\n");
        }
        if sheet.solutions {
            let subtitle = if sheet.title.is_empty() {
                "none".to_string()
            } else {
                typst_str(&sheet.title)
            };
            let _ = writeln!(
                self.out,
                "#hm-title({}, {subtitle})",
                typst_str(&sheet.solutions_title())
            );
            if sheet.total_points > 0 {
                let _ = writeln!(
                    self.out,
                    "#v(2mm)\n#align(right, hm-total({}))",
                    sheet.total_points
                );
            }
        } else {
            let rows = crate::header::rows(sheet, &sheet.header);
            for r in rows.iter().filter(|r| r.above_title) {
                self.header_row(sheet, r);
            }
            if sheet.header.title.show {
                self.title_lines(sheet);
            }
            for r in rows.iter().filter(|r| !r.above_title) {
                self.header_row(sheet, r);
            }
        }
        if sheet.solutions || sheet.header.rule_below {
            self.out.push_str("#hm-header-rule()\n");
        } else {
            self.out.push_str("#v(4mm)\n");
        }
        if parent_scope {
            self.out.push_str("]\n");
        }
    }

    fn title_lines(&mut self, sheet: &Sheet) {
        let title = if sheet.title.is_empty() {
            "Feladatlap".to_string()
        } else {
            sheet.title.clone()
        };
        let subtitle = if sheet.subtitle.is_empty() {
            "none".to_string()
        } else {
            typst_str(&sheet.subtitle)
        };
        let t = &sheet.header.title;
        let subtitle = if t.show_subtitle {
            subtitle
        } else {
            "none".to_string()
        };
        let al = if t.align == HAlign::Left { "left" } else { "center" };
        let _ = writeln!(
            self.out,
            "#hm-title({}, {subtitle}, size: {}pt, al: {al})",
            typst_str(&title),
            t.size.points()
        );
    }

    /// One header row as a grid of cells (ADR-018 §3).
    fn header_row(&mut self, sheet: &Sheet, row: &RowView) {
        if row.cells.iter().any(|(_, c)| *c == CellContent::ScoreTable) {
            let cols = crate::header::score_table_columns(sheet);
            let n = cols.first().map_or(1, Vec::len).max(1);
            let cw = (11.0_f64).min((170.0 - 15.0) / n as f64);
            for chunk in &cols {
                let heads: Vec<String> = chunk.iter().map(|(h, _)| typst_str(h)).collect();
                let maxs: Vec<String> = chunk.iter().map(|(_, m)| typst_str(m)).collect();
                let _ = writeln!(
                    self.out,
                    "#hm-score-table({cw:.2}mm, ({},), ({},))",
                    heads.join(", "),
                    maxs.join(", ")
                );
            }
            return;
        }
        let weights: Vec<String> = row.weights().iter().map(ToString::to_string).collect();
        let has_box = row
            .cells
            .iter()
            .any(|(_, c)| matches!(c, CellContent::Field(f) if f.style == CellStyle::Box));
        let cells: Vec<String> = row.cells.iter().map(|(_, c)| typst_cell(c)).collect();
        let _ = writeln!(
            self.out,
            "#hm-hrow(({},), {}, {})",
            weights.join(", "),
            if has_box { "horizon" } else { "bottom" },
            cells.join(", ")
        );
    }

    fn task(&mut self, sheet: &Sheet, task: &Task) {
        self.task = task.number;
        let label = typst_str(&sheet.style.task_label(task.number));
        let mut extra = String::new();
        if let Some(p) = task.points {
            match sheet.style.points_placement {
                PointsPlacement::Right => {
                    let _ = write!(extra, ", right: hm-points({p})");
                }
                PointsPlacement::AfterNumber => {
                    let _ = write!(extra, ", after: hm-points({p})");
                }
                PointsPlacement::ScoreBox if !sheet.solutions => {
                    let _ = write!(extra, ", right: hm-scorebox({p})");
                }
                PointsPlacement::ScoreBox => {
                    let _ = write!(extra, ", right: hm-points({p})");
                }
                PointsPlacement::Hidden => {}
            }
        }
        if sheet.solutions {
            if let Some(label) = &task.source_label {
                let _ = write!(extra, ", meta: hm-source-tag({})", typst_str(label));
            }
            if sheet.tasks.first().is_some_and(|t| t.number != task.number) {
                extra.push_str(", divider: true");
            }
        }
        let _ = writeln!(self.out, "\n#hm-task({}, {label}{extra})[", task.number);
        if sheet.solutions {
            self.out.push_str("#hm-statement[\n");
            self.blocks(&task.body, task);
            let official = task.guide.is_some();
            // Only the filled answer spaces (manual tasks): they are the solution, no "nincs megoldás" line.
            let keys_only = task.guide.is_none() && task.solution.is_none() && task.answers.has_keys();
            self.out.push_str("]\n");
            if !keys_only {
                let _ = writeln!(self.out, "#hm-solution-label(official: {official})\n");
            }
            match (&task.guide, &task.solution) {
                (Some(guide), _) => self.guide(guide, task),
                (None, Some(sol)) => self.blocks(sol, task),
                (None, None) if keys_only => {}
                (None, None) => self.out.push_str("#hm-no-solution()\n"),
            }
            self.answer_keys(task);
        } else {
            self.student_body(task);
            if sheet.style.show_source_on_student_sheet
                && let Some(label) = &task.source_label
            {
                let _ = writeln!(self.out, "#hm-source({})\n", typst_str(label));
            }
            for (i, space) in task.answers.end.iter().enumerate() {
                let slot = if i == 0 { String::new() } else { format!("-{i}") };
                self.answer(space, &slot, false, false);
            }
        }
        self.out.push_str("]\n");
    }

    /// The filled structured answer spaces of a task (ADR-027 §2): those with a key, in print order, each with its
    /// sub-part label. Nothing when no space has a key.
    fn answer_keys(&mut self, task: &Task) {
        let keyed: Vec<(Option<usize>, &AnswerSpace)> = task
            .answers
            .parts
            .iter()
            .enumerate()
            .filter_map(|(i, s)| s.as_ref().map(|s| (Some(i), s)))
            .chain(task.answers.end.iter().map(|s| (None, s)))
            .filter(|(_, s)| s.has_key())
            .collect();
        if keyed.is_empty() {
            return;
        }
        self.keyed = true;
        self.out.push_str("#hm-keys-label()\n");
        for (k, (part, space)) in keyed.into_iter().enumerate() {
            let label = part.map_or_else(String::new, |p| format!("{}) ", crate::docx::alpha_label(p + 1)));
            let _ = write!(self.out, "#hm-key-part({}, [", typst_str(&label));
            let slot = format!("-key{k}");
            self.answer(space, &slot, false, false);
            self.out.push_str("])\n");
        }
        self.keyed = false;
    }

    /// The official scoring guide (ADR-020): per part / alternative a heading and a point table, then remarks.
    fn guide(&mut self, guide: &GuideView, task: &Task) {
        let mut first_head = true;
        for part in &guide.parts {
            let several = part.solutions.len() > 1;
            for (i, sol) in part.solutions.iter().enumerate() {
                // The part label heads its first table; alternatives repeat it with their title.
                let label = (i == 0 || several).then_some(part.label.as_deref()).flatten();
                let title = sol.title.as_deref();
                if label.is_some() || title.is_some() {
                    let opt = |v: Option<&str>| v.map_or_else(|| "none".to_string(), typst_str);
                    let _ = writeln!(
                        self.out,
                        "#hm-guide-head({}, {}, first: {first_head})",
                        opt(label),
                        opt(title)
                    );
                    first_head = false;
                }
                let notes = sol.rows.iter().any(|r| !r.note.is_empty());
                let total = if part.total_points > 0 {
                    part.total_points.to_string()
                } else {
                    "none".to_string()
                };
                let _ = write!(self.out, "#hm-guide-table(total: {total}, notes: {notes}");
                for row in &sol.rows {
                    self.out.push_str(",\n  (content: [");
                    self.nested_blocks(&row.content, task);
                    let _ = write!(self.out, "], points: {}, note: ", typst_str(&row.points_text));
                    if row.note.is_empty() {
                        self.out.push_str("none");
                    } else {
                        self.out.push('[');
                        self.nested_blocks(&row.note, task);
                        self.out.push(']');
                    }
                    let _ = write!(self.out, ", unit: {})", row.unit_break);
                }
                self.out.push_str(")\n\n");
                for remark in &sol.remarks {
                    self.out.push_str("#hm-guide-remark[");
                    self.nested_blocks(remark, task);
                    self.out.push_str("]\n");
                }
            }
        }
        for note in &guide.notes {
            self.out.push_str("#hm-guide-remark[");
            self.nested_blocks(note, task);
            self.out.push_str("]\n");
        }
    }

    /// The statement on the student sheet: like [`Self::blocks`], but every sub-part (`a)`, `b)`, `c)`, `d)`, … —
    /// even when split across multiple lists by intervening text/figures) gets its answer space right underneath.
    fn student_body(&mut self, task: &Task) {
        let has_part_answers = task.answers.parts.iter().any(Option::is_some);
        let map = if has_part_answers {
            crate::content::sub_part_map(&task.body)
        } else {
            crate::content::SubPartMap::None
        };
        self.seq(&task.body, task, Some(&map));
    }

    /// A block sequence; with `map`, sub-parts get their answer spaces (student sheet). A wrapped figure (ADR-026)
    /// takes the blocks after it into an `hm-wrap` region.
    fn seq(&mut self, blocks: &[Block], task: &Task, map: Option<&crate::content::SubPartMap>) {
        let last_idx = blocks.len().saturating_sub(1);
        let mut i = 0;
        // Items of a list already printed inside a wrap region: `(block index, first item left)`.
        let mut resume: Option<(usize, usize)> = None;
        while i < blocks.len() {
            let from = match resume.take() {
                Some((idx, k)) if idx == i => k,
                _ => 0,
            };
            if let Block::Figure {
                ref_id,
                width_mm,
                align,
                caption,
                wrap: true,
            } = &blocks[i]
                && *align != FigureAlign::Center
                && let Some(fig) = task.figures.get(ref_id)
            {
                let units = wrap_units(blocks, i + 1, map, |p| task.answers.part(p).is_some());
                if !units.is_empty() {
                    let fig = fig.clone();
                    let max = self.column_width_mm - WRAP_MIN_TEXT_MM - WRAP_GAP_MM;
                    let side = if *align == FigureAlign::Left {
                        "left"
                    } else {
                        "right"
                    };
                    let _ = write!(self.out, "\n#hm-wrap(side: {side}, [");
                    // Too wide for a 60 mm column: the template prints it unwrapped; keep the teacher's width then.
                    let fits = width_mm.unwrap_or(fig.width_mm).min(self.column_width_mm) <= max;
                    let limit = if fits { max } else { self.column_width_mm };
                    self.figure_with(ref_id, &fig, *width_mm, None, caption, limit);
                    self.out.push_str("], (");
                    for u in &units {
                        self.wrap_unit(blocks, u, task, last_idx);
                    }
                    self.out.push_str("))\n\n");
                    let next = units.last().map_or(i + 1, |u| u.block + 1);
                    if let Some(u) = units.last()
                        && let (Some(k), Block::OrderedList { items, .. }) = (u.item, &blocks[u.block])
                        && k + 1 < items.len()
                    {
                        resume = Some((u.block, k + 1));
                        i = u.block;
                        continue;
                    }
                    i = next;
                    continue;
                }
            }
            match (&blocks[i], map) {
                (Block::OrderedList { style, start, items }, Some(map))
                    if map.alpha_list_offset(i).is_some() =>
                {
                    let offset = map.alpha_list_offset(i).unwrap_or(0) + from;
                    let start = *start + u32::try_from(from).unwrap_or(0);
                    self.ordered_list(*style, start, &items[from..], task, Some((offset, i < last_idx)));
                }
                (Block::OrderedList { style, start, items }, _) if from > 0 => {
                    let start = *start + u32::try_from(from).unwrap_or(0);
                    self.ordered_list(*style, start, &items[from..], task, None);
                }
                (b, _) => {
                    self.block(b, task);
                    if let Some(map) = map
                        && let Some(part_idx) = map.paragraph_end_part(i)
                        && let Some(space) = task.answers.part(part_idx)
                    {
                        let slot = part_slot_name(part_idx);
                        self.answer(space, &slot, false, i < last_idx);
                    }
                }
            }
            i += 1;
        }
    }

    /// One `([body], after)` element of an `hm-wrap` region.
    fn wrap_unit(&mut self, blocks: &[Block], u: &WrapUnit, task: &Task, last_idx: usize) {
        self.out.push_str("([\n");
        match (&blocks[u.block], u.item) {
            (Block::OrderedList { style, start, items }, Some(k)) => {
                let start = *start + u32::try_from(k).unwrap_or(0);
                self.ordered_list(*style, start, &items[k..=k], task, None);
            }
            (b, _) => self.block(b, task),
        }
        self.out.push_str("], ");
        match u.answer {
            Some(part_idx) => {
                let space = task.answers.part(part_idx).cloned().unwrap_or(AnswerSpace::None);
                // `more`: something follows, so the answer keeps a little room before the next part.
                let more = u.block < last_idx
                    || matches!((&blocks[u.block], u.item), (Block::OrderedList { items, .. }, Some(k)) if k + 1 < items.len());
                let indent = if u.item.is_some() { PART_INDENT_MM } else { 0.0 };
                let _ = write!(self.out, "pad(left: {indent:.1}mm)[");
                self.answer(&space, &part_slot_name(part_idx), u.item.is_some(), more);
                self.out.push(']');
            }
            None => self.out.push_str("none"),
        }
        self.out.push_str("),\n");
    }

    /// One answer space. `slot` makes the generated file names unique within the task (`""`, `"a"`, `"-1"`);
    /// `in_part` = printed inside a sub-part's list item (narrower); `gap` = a little room before the next part.
    fn answer(&mut self, space: &AnswerSpace, slot: &str, in_part: bool, gap: bool) {
        if matches!(space, AnswerSpace::None) {
            return;
        }
        let width = if in_part {
            self.column_width_mm - PART_INDENT_MM
        } else {
            self.column_width_mm
        };
        self.out.push_str(if gap { "\n#hm-part-answer(" } else { "\n#" });
        match space {
            AnswerSpace::None => {}
            AnswerSpace::Choice { label, key } => {
                self.out.push_str("hm-choice(");
                if let Some(l) = label {
                    let _ = write!(self.out, "label: {}, ", typst_str(l));
                }
                if let (true, Some(k)) = (self.keyed, key) {
                    let _ = write!(self.out, "key: {}", typst_str(k));
                }
                self.out.push(')');
            }
            AnswerSpace::TrueFalse { count, key } => {
                // 13 mm per statement, narrower when twelve do not fit the column (two columns: 81 mm).
                let cell = ((width - 4.0) / f64::from((*count).max(1))).clamp(6.0, 13.0);
                let _ = write!(self.out, "hm-true-false({count}, cell: {cell:.1}mm");
                if let (true, Some(k)) = (self.keyed, key) {
                    let list: Vec<&str> = k.iter().map(|b| if *b { "true" } else { "false" }).collect();
                    let _ = write!(self.out, ", key: ({},)", list.join(", "));
                }
                self.out.push(')');
            }
            AnswerSpace::Table {
                header_row,
                header_col,
                cells,
            } => {
                let cols = cells.first().map_or(0, Vec::len);
                let _ = write!(self.out, "hm-answer-table({cols}, (");
                let mut hdr = Vec::new();
                for (r, row) in cells.iter().enumerate() {
                    for (c, cell) in row.iter().enumerate() {
                        hdr.push((*header_row && r == 0) || (*header_col && c == 0));
                        self.out.push('[');
                        match (&cell.given, &cell.key) {
                            (Some(g), _) => self.formula(g, false),
                            (None, Some(k)) if self.keyed => self.formula(k, false),
                            _ => {}
                        }
                        self.out.push_str("], ");
                    }
                }
                let hdr: Vec<&str> = hdr.iter().map(|h| if *h { "true" } else { "false" }).collect();
                let _ = write!(self.out, "), ({},))", hdr.join(", "));
            }
            AnswerSpace::BoxPlotTemplate { min, max, step, key } => {
                let key = key.as_deref().filter(|_| self.keyed);
                let (svg, w, _) = answer::box_plot_svg(*min, *max, *step, key, width.min(150.0));
                let path = format!(
                    "answer/{}{slot}-boxplot{}.svg",
                    self.task,
                    if self.keyed { "-key" } else { "" }
                );
                let _ = write!(self.out, "hm-box-plot({}, {w:.2}mm", typst_str(&path));
                for i in 0..5 {
                    match key {
                        Some(k) => {
                            let _ = write!(self.out, ", [#{}]", typst_str(&answer::hu_number(k[i])));
                        }
                        None => self.out.push_str(", []"),
                    }
                }
                self.out.push(')');
                self.files.push((path, svg.into_bytes()));
            }
            AnswerSpace::Figure {
                spec,
                solution_spec,
                width_mm,
            } => {
                let spec = match (self.keyed, solution_spec) {
                    (true, Some(sol)) => sol,
                    _ => spec,
                };
                match answer::figure_svg(self.engines.render_diagram, spec, *width_mm, width) {
                    Some((svg, w, _)) => {
                        let path = format!(
                            "answer/{}{slot}-fig{}.svg",
                            self.task,
                            if self.keyed { "-key" } else { "" }
                        );
                        let _ = write!(
                            self.out,
                            "hm-answer-image({}, {w:.2}mm, label: {})",
                            typst_str(&path),
                            !self.keyed
                        );
                        self.files.push((path, svg.into_bytes()));
                    }
                    // A spec that does not render leaves an empty work area of the same purpose.
                    None => self.out.push_str("hm-blank-space(40mm)"),
                }
            }
            AnswerSpace::Lines { count } => {
                let _ = write!(self.out, "hm-lines({count})");
            }
            AnswerSpace::Blank { height_mm } => {
                let _ = write!(self.out, "hm-blank-space({height_mm}mm)");
            }
            AnswerSpace::Grid { height_mm } => {
                let (svg, w, _) = answer::grid_svg(answer::grid_width_mm(width), f64::from(*height_mm));
                let path = format!("answer/{}{slot}-grid.svg", self.task);
                let _ = write!(self.out, "hm-grid-image({}, {w:.2}mm)", typst_str(&path));
                self.files.push((path, svg.into_bytes()));
            }
            AnswerSpace::Coordinate {
                x_min,
                x_max,
                y_min,
                y_max,
            } => {
                let (svg, w, _) = answer::coordinate_svg(*x_min, *x_max, *y_min, *y_max, width);
                let path = format!("answer/{}{slot}-coord.svg", self.task);
                let _ = write!(
                    self.out,
                    "hm-answer-image({}, {w:.2}mm, label: {})",
                    typst_str(&path),
                    !self.keyed
                );
                self.files.push((path, svg.into_bytes()));
            }
            AnswerSpace::ValueTable {
                header,
                values,
                row_label,
            } => {
                let cols = values.len() + 1;
                // Value cells: at most 18 mm, narrower when many values share the column.
                let cell = ((width - 22.0) / values.len().max(1) as f64).clamp(8.0, 18.0);
                let _ = write!(self.out, "hm-value-table({cell:.2}mm");
                self.out.push_str(", [");
                self.formula(header, false);
                self.out.push(']');
                for v in values {
                    self.out.push_str(", [");
                    self.formula(v, false);
                    self.out.push(']');
                }
                self.out.push_str(", [");
                self.formula(row_label, false);
                self.out.push(']');
                for _ in 1..cols {
                    self.out.push_str(", []");
                }
                self.out.push(')');
            }
            AnswerSpace::ShortAnswer { unit, label, boxed } => {
                let unit = unit.as_deref().map_or_else(|| "none".to_string(), typst_str);
                let _ = write!(self.out, "hm-short-answer({unit}");
                if let Some(label) = label {
                    let _ = write!(self.out, ", label: {}", typst_str(label));
                }
                if *boxed {
                    self.out.push_str(", boxed: true");
                }
                self.out.push(')');
            }
        }
        self.out.push_str(if gap { ")\n" } else { "\n" });
    }

    /// A task-level block sequence (statement, solution): wrapped figures form regions.
    fn blocks(&mut self, blocks: &[Block], task: &Task) {
        self.seq(blocks, task, None);
    }

    /// Blocks inside a list item, a table cell or the scoring guide: wrap is task-level only (as in the editor), so a
    /// wrapped figure here prints as an ordinary figure on its side.
    fn nested_blocks(&mut self, blocks: &[Block], task: &Task) {
        for b in blocks {
            self.block(b, task);
        }
    }

    fn block(&mut self, b: &Block, task: &Task) {
        match b {
            Block::Paragraph(inlines) => {
                for i in inlines {
                    self.inline(i);
                }
                self.out.push_str("\n\n");
            }
            Block::MathDisplay { latex } => {
                self.formula(latex, true);
                self.out.push_str("\n\n");
            }
            Block::OrderedList { style, start, items } => {
                self.ordered_list(*style, *start, items, task, None);
            }
            Block::BulletList { items } => {
                self.out.push_str("#list(");
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        self.out.push_str(", ");
                    }
                    self.out.push_str("[\n");
                    self.nested_blocks(item, task);
                    self.out.push(']');
                }
                self.out.push_str(")\n\n");
            }
            Block::Figure {
                ref_id,
                width_mm,
                align,
                caption,
                ..
            } => {
                if let Some(fig) = task.figures.get(ref_id) {
                    let max = self.column_width_mm;
                    self.figure(ref_id, fig, *width_mm, *align, caption, max);
                }
                self.out.push_str("\n\n");
            }
            Block::FigureRow { items, gap_mm } => self.figure_row(items, *gap_mm, task),
            Block::Table { rows } => {
                self.doc_table(rows, task);
            }
        }
    }

    fn doc_table(&mut self, rows: &[TableRow], task: &Task) {
        let cols = rows.iter().map(|r| r.cells.len()).max().unwrap_or(0);
        if cols == 0 {
            return;
        }
        let _ = write!(self.out, "#hm-table({cols}");
        for row in rows {
            for c in 0..cols {
                if let Some(cell) = row.cells.get(c) {
                    if cell.header {
                        self.out.push_str(", table.cell(fill: luma(94%))[#strong[");
                        self.nested_blocks(&cell.content, task);
                        self.out.push_str("]]");
                    } else {
                        self.out.push_str(", [");
                        self.nested_blocks(&cell.content, task);
                        self.out.push(']');
                    }
                } else {
                    self.out.push_str(", []");
                }
            }
        }
        self.out.push_str(")\n\n");
    }

    /// `a)` / `1.` list. With `answers = Some((offset, has_more_after))`, item `k` gets part `offset + k`'s answer.
    fn ordered_list(
        &mut self,
        style: ListStyle,
        start: u32,
        items: &[Vec<Block>],
        task: &Task,
        answers: Option<(usize, bool)>,
    ) {
        let numbering = match style {
            ListStyle::LowerAlpha => "n => strong(numbering(\"a)\", n))",
            ListStyle::Decimal => "\"1.\"",
        };
        let _ = write!(self.out, "#enum(numbering: {numbering}, start: {}", start.max(1));
        for (k, item) in items.iter().enumerate() {
            self.out.push_str(", [\n");
            self.nested_blocks(item, task);
            if let Some((offset, has_more_after)) = answers {
                let part_idx = offset + k;
                if let Some(space) = task.answers.part(part_idx) {
                    let slot = part_slot_name(part_idx);
                    self.answer(space, &slot, true, k + 1 < items.len() || has_more_after);
                }
            }
            self.out.push(']');
        }
        self.out.push_str(")\n\n");
    }

    fn inline(&mut self, i: &Inline) {
        match i {
            Inline::Text {
                text,
                bold,
                italic,
                underline,
            } => {
                if text.is_empty() {
                    return;
                }
                let mut expr = typst_str(text);
                if *underline {
                    expr = format!("underline({expr})");
                }
                if *italic {
                    expr = format!("emph({expr})");
                }
                if *bold {
                    expr = format!("strong({expr})");
                }
                self.out.push('#');
                self.out.push_str(&expr);
            }
            Inline::Math { latex } => self.formula(latex, false),
            Inline::HardBreak => self.out.push_str("#linebreak()"),
        }
    }

    fn formula(&mut self, latex: &str, display: bool) {
        let index = self.formulas.len();
        let start = self.out.len();
        let mut typst = String::new();
        let mut fallback = self.fallbacks.formulas.contains(&index);
        if !fallback {
            typst = crate::typst_fixups::apply((self.engines.to_typst)(latex).trim());
            if typst.is_empty() {
                typst = "\"\"".to_string();
            }
            if typst.contains('$') || typst::syntax::parse_math(&typst).diagnosis().errors {
                self.precheck_failures.push((index, self.task, latex.to_string()));
                fallback = true;
            }
        }
        if fallback {
            let plain = (self.engines.to_plain_text)(latex);
            let _ = write!(self.out, "#{}", typst_str(plain.trim()));
        } else if display {
            let _ = write!(self.out, "$ {typst} $");
        } else {
            let _ = write!(self.out, "${typst}$");
        }
        self.formulas.push(Located {
            range: start..self.out.len(),
            task: self.task,
            what: latex.to_string(),
        });
    }

    /// 2–6 figures in a grid (ADR-028): up to 4 in one row, 5–6 wrap to 3 columns.
    fn figure_row(&mut self, items: &[FigureItem], gap_mm: Option<f64>, task: &Task) {
        if items.is_empty() {
            return;
        }
        let n = items.len();
        let cols = if n <= 4 { n } else { 3 };
        let gap = gap_mm
            .filter(|g| g.is_finite() && (0.0..=30.0).contains(g))
            .unwrap_or(4.0);
        let cell = ((self.column_width_mm - gap * (cols - 1) as f64) / cols as f64).max(10.0);
        let _ = write!(self.out, "#hm-figure-row({gap:.2}mm, {cols}");
        for it in items {
            self.out.push_str(", [");
            if let Some(fig) = task.figures.get(&it.ref_id) {
                self.figure(&it.ref_id, fig, None, FigureAlign::Center, &it.caption, cell);
            }
            self.out.push(']');
        }
        self.out.push_str(")\n\n");
    }

    fn figure(
        &mut self,
        id: &str,
        fig: &ResolvedFigure,
        width_override: Option<f64>,
        align: FigureAlign,
        caption: &[Inline],
        max_width: f64,
    ) {
        self.figure_with(id, fig, width_override, Some(align), caption, max_width);
    }

    /// A figure call; `align: None` = the bare figure block (inside `hm-wrap`).
    fn figure_with(
        &mut self,
        id: &str,
        fig: &ResolvedFigure,
        width_override: Option<f64>,
        align: Option<FigureAlign>,
        caption: &[Inline],
        max_width: f64,
    ) {
        let index = self.figures.len();
        let start = self.out.len();
        let width = width_override
            .filter(|w| w.is_finite() && *w >= 5.0)
            .unwrap_or(fig.width_mm)
            .min(max_width);
        let height = width * fig.aspect();
        let alignment = match align {
            Some(FigureAlign::Left) => "left",
            Some(FigureAlign::Center) => "center",
            Some(FigureAlign::Right) => "right",
            None => "none",
        };
        let placeholder = self.fallbacks.figures.contains(&index);
        let file = match (&fig.data, placeholder) {
            (_, true) | (FigureData::Placeholder, _) => None,
            (FigureData::Svg { svg, .. }, false) => Some(("svg", svg.clone().into_bytes())),
            (FigureData::Raster { bytes, kind, .. }, false) => Some((kind.extension(), bytes.clone())),
        };
        match file {
            Some((ext, bytes)) => {
                let path = format!("fig/{}-{index}.{ext}", self.task);
                let _ = write!(
                    self.out,
                    "#hm-figure({}, {width:.2}mm, {}, alignment: {alignment}",
                    typst_str(&path),
                    typst_str(&fig.alt)
                );
                self.caption_arg(caption);
                self.out.push(')');
                self.files.push((path, bytes));
            }
            None => {
                let _ = write!(
                    self.out,
                    "#hm-placeholder({width:.2}mm, {height:.2}mm, alignment: {alignment}"
                );
                self.caption_arg(caption);
                self.out.push(')');
            }
        }
        self.figures.push(Located {
            range: start..self.out.len(),
            task: self.task,
            what: id.to_string(),
        });
    }

    /// `, caption: [..]` argument of a figure call (nothing for a blank caption).
    fn caption_arg(&mut self, caption: &[Inline]) {
        if hm_math_core::doc::caption_is_blank(caption) {
            return;
        }
        self.out.push_str(", caption: [");
        for i in caption {
            self.inline(i);
        }
        self.out.push(']');
    }
}

/// One candidate of a wrap region: a whole block, or one item of a list (`item`), with the sub-part whose answer
/// space it carries (`answer`), which ends the region.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct WrapUnit {
    block: usize,
    item: Option<usize>,
    answer: Option<usize>,
}

/// The blocks after a wrapped figure that may go beside it (ADR-026 §2, §6): paragraphs, lists (item by item),
/// bullet lists and tables, up to and including the first one with an answer space. Display maths, another figure
/// or a figure row end the candidates (they always start below the figure).
fn wrap_units(
    blocks: &[Block],
    from: usize,
    map: Option<&crate::content::SubPartMap>,
    has_answer: impl Fn(usize) -> bool,
) -> Vec<WrapUnit> {
    let mut out = Vec::new();
    for (j, b) in blocks.iter().enumerate().skip(from) {
        match b {
            Block::MathDisplay { .. } | Block::Figure { .. } | Block::FigureRow { .. } => break,
            Block::OrderedList { items, .. } => {
                let offset = map.and_then(|m| m.alpha_list_offset(j));
                for k in 0..items.len() {
                    let answer = offset.map(|o| o + k).filter(|&p| has_answer(p));
                    out.push(WrapUnit {
                        block: j,
                        item: Some(k),
                        answer,
                    });
                    if answer.is_some() {
                        return out;
                    }
                }
            }
            _ => {
                let answer = map
                    .and_then(|m| m.paragraph_end_part(j))
                    .filter(|&p| has_answer(p));
                out.push(WrapUnit {
                    block: j,
                    item: None,
                    answer,
                });
                if answer.is_some() {
                    return out;
                }
            }
        }
    }
    out
}

fn part_slot_name(part_idx: usize) -> String {
    u8::try_from(part_idx)
        .ok()
        .filter(|k| *k < 26)
        .map_or_else(|| format!("p{part_idx}"), |k| char::from(b'a' + k).to_string())
}

#[cfg(test)]
mod tests {
    use super::typst_str;

    #[test]
    fn string_literals_escape_quotes_and_backslashes() {
        assert_eq!(typst_str(r#"a "b" \c"#), r#""a \"b\" \\c""#);
        assert_eq!(typst_str("x\ny"), "\"x y\"");
        assert_eq!(typst_str("#$*_[]"), "\"#$*_[]\"");
    }
}
