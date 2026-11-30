//! Generates the Typst source for a [`Sheet`]: the embedded template followed by a body that calls it.
//!
//! All teacher text is emitted as Typst *string literals* (`#"…"`), so no character typed by the teacher can be
//! interpreted as markup. Math comes from `hm_math_core::to_typst`. The byte range of every formula and figure is
//! recorded, so a compile error located inside one of them can be answered with a per-element fallback (plain-text
//! formula, placeholder figure) instead of failing the whole export.

use std::collections::HashSet;
use std::fmt::Write as _;
use std::ops::Range;

use hm_math_core::doc::{Block, Inline, ListStyle};
use hm_store::model::{AnswerSpace, HeaderField, PointsPlacement};

use crate::answer;
use crate::content::{Engines, FigureData, GuideView, ResolvedFigure, Sheet, Task};
use crate::page::{A4_WIDTH_MM, MARGIN_MM};

pub(crate) const TEMPLATE: &str = include_str!("template.typ");

/// Width of one column in two-column mode (8 mm gutter).
const TWO_COLUMN_WIDTH_MM: f64 = ((A4_WIDTH_MM - 2.0 * MARGIN_MM) as f64 - 8.0) / 2.0;
const ONE_COLUMN_WIDTH_MM: f64 = (A4_WIDTH_MM - 2.0 * MARGIN_MM) as f64;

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

/// One header field as Typst code (`None` = nothing to print, e.g. a total of 0 points).
fn field_cell(sheet: &Sheet, f: HeaderField) -> Option<String> {
    let st = &sheet.style;
    let text = |s: &str| format!("text(size: 0.95em, {})", typst_str(s));
    Some(match f {
        HeaderField::Name => "hm-field([Név:])".to_string(),
        HeaderField::Class => "hm-field([Osztály:])".to_string(),
        HeaderField::Date => {
            if sheet.date.is_empty() {
                "hm-field([Dátum:])".to_string()
            } else {
                format!("hm-field([Dátum:], value: {})", text(&sheet.date))
            }
        }
        HeaderField::Group => {
            let l = sheet.group_label.as_ref()?;
            format!("hm-field-text([Csoport: #strong({})])", typst_str(l))
        }
        HeaderField::Score => {
            if sheet.total_points > 0 {
                format!(
                    "hm-field([Elért pontszám:], suffix: \"/ {}\")",
                    sheet.total_points
                )
            } else {
                "hm-field([Elért pontszám:])".to_string()
            }
        }
        HeaderField::Grade => "hm-field([Érdemjegy:])".to_string(),
        HeaderField::Time => {
            if st.time_minutes > 0 {
                format!("hm-field-text([Munkaidő: {} perc])", st.time_minutes)
            } else {
                "hm-field([Munkaidő:])".to_string()
            }
        }
        HeaderField::School => {
            if st.school_name.is_empty() {
                "hm-field([Iskola:])".to_string()
            } else {
                format!("hm-field-text({})", typst_str(&st.school_name))
            }
        }
        HeaderField::Teacher => {
            if st.teacher_name.is_empty() {
                "hm-field([Tanár:])".to_string()
            } else {
                format!("hm-field-text([Tanár: #{}])", typst_str(&st.teacher_name))
            }
        }
        HeaderField::TotalPoints => {
            if sheet.total_points == 0 {
                return None;
            }
            format!("hm-field-text(hm-total({}))", sheet.total_points)
        }
    })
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
            self.title_lines(sheet);
            let cells: Vec<(HeaderField, String)> = sheet
                .header_fields
                .iter()
                .filter_map(|f| field_cell(sheet, *f).map(|c| (*f, c)))
                .collect();
            if !cells.is_empty() {
                let cols = cells.len().min(3);
                let wide_name = crate::content::wide_name(cells.len());
                let rendered: Vec<String> = cells
                    .into_iter()
                    .map(|(f, c)| {
                        if wide_name && f == HeaderField::Name {
                            format!("grid.cell(colspan: 2, {c})")
                        } else {
                            c
                        }
                    })
                    .collect();
                let _ = writeln!(self.out, "#hm-fields({cols}, {})", rendered.join(", "));
            }
        }
        self.out.push_str("#hm-header-rule()\n");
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
        let _ = writeln!(self.out, "#hm-title({}, {subtitle})", typst_str(&title));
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
            self.out.push_str("]\n#hm-solution-label()\n\n");
            match (&task.guide, &task.solution) {
                (Some(guide), _) => self.guide(guide, task),
                (None, Some(sol)) => self.blocks(sol, task),
                (None, None) => self.out.push_str("#hm-no-solution()\n"),
            }
        } else {
            self.blocks(&task.body, task);
            if sheet.style.show_source_on_student_sheet
                && let Some(label) = &task.source_label
            {
                let _ = writeln!(self.out, "#hm-source({})\n", typst_str(label));
            }
            if let Some(space) = &task.answer {
                self.answer(space);
            }
        }
        self.out.push_str("]\n");
    }

    /// The official scoring guide (ADR-020): per part / alternative a heading and a point table, then remarks.
    fn guide(&mut self, guide: &GuideView, task: &Task) {
        for part in &guide.parts {
            let several = part.solutions.len() > 1;
            for (i, sol) in part.solutions.iter().enumerate() {
                // The part label heads its first table; alternatives repeat it with their title.
                let label = (i == 0 || several).then_some(part.label.as_deref()).flatten();
                let title = sol.title.as_deref();
                if label.is_some() || title.is_some() {
                    let opt = |v: Option<&str>| v.map_or_else(|| "none".to_string(), typst_str);
                    let _ = writeln!(self.out, "#hm-guide-head({}, {})", opt(label), opt(title));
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
                    self.blocks(&row.content, task);
                    let _ = write!(self.out, "], points: {}, note: ", typst_str(&row.points_text));
                    if row.note.is_empty() {
                        self.out.push_str("none");
                    } else {
                        self.out.push('[');
                        self.blocks(&row.note, task);
                        self.out.push(']');
                    }
                    let _ = write!(self.out, ", unit: {})", row.unit_break);
                }
                self.out.push_str(")\n\n");
                for remark in &sol.remarks {
                    self.out.push_str("#hm-guide-remark[");
                    self.blocks(remark, task);
                    self.out.push_str("]\n");
                }
            }
        }
        for note in &guide.notes {
            self.out.push_str("#hm-guide-remark[");
            self.blocks(note, task);
            self.out.push_str("]\n");
        }
    }

    fn answer(&mut self, space: &AnswerSpace) {
        match space {
            AnswerSpace::None => {}
            AnswerSpace::Lines { count } => {
                let _ = writeln!(self.out, "\n#hm-lines({count})");
            }
            AnswerSpace::Blank { height_mm } => {
                let _ = writeln!(self.out, "\n#hm-blank-space({height_mm}mm)");
            }
            AnswerSpace::Grid { height_mm } => {
                let (svg, w, _) =
                    answer::grid_svg(answer::grid_width_mm(self.column_width_mm), f64::from(*height_mm));
                let path = format!("answer/{}-grid.svg", self.task);
                let _ = writeln!(self.out, "\n#hm-grid-image({}, {w:.2}mm)", typst_str(&path));
                self.files.push((path, svg.into_bytes()));
            }
            AnswerSpace::Coordinate {
                x_min,
                x_max,
                y_min,
                y_max,
            } => {
                let (svg, w, _) =
                    answer::coordinate_svg(*x_min, *x_max, *y_min, *y_max, self.column_width_mm);
                let path = format!("answer/{}-coord.svg", self.task);
                let _ = writeln!(self.out, "\n#hm-answer-image({}, {w:.2}mm)", typst_str(&path));
                self.files.push((path, svg.into_bytes()));
            }
            AnswerSpace::ValueTable {
                header,
                values,
                row_label,
            } => {
                let cols = values.len() + 1;
                // Value cells: at most 18 mm, narrower when many values share the column.
                let cell = ((self.column_width_mm - 22.0) / values.len().max(1) as f64).clamp(8.0, 18.0);
                let _ = write!(self.out, "\n#hm-value-table({cell:.2}mm");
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
                self.out.push_str(")\n");
            }
            AnswerSpace::ShortAnswer { unit } => {
                let unit = unit.as_deref().map_or_else(|| "none".to_string(), typst_str);
                let _ = writeln!(self.out, "\n#hm-short-answer({unit})");
            }
        }
    }

    fn blocks(&mut self, blocks: &[Block], task: &Task) {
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
                let numbering = match style {
                    ListStyle::LowerAlpha => "a)",
                    ListStyle::Decimal => "1.",
                };
                let _ = write!(
                    self.out,
                    "#enum(numbering: \"{numbering}\", start: {}",
                    (*start).max(1)
                );
                for item in items {
                    self.out.push_str(", [\n");
                    self.blocks(item, task);
                    self.out.push(']');
                }
                self.out.push_str(")\n\n");
            }
            Block::BulletList { items } => {
                self.out.push_str("#list(");
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        self.out.push_str(", ");
                    }
                    self.out.push_str("[\n");
                    self.blocks(item, task);
                    self.out.push(']');
                }
                self.out.push_str(")\n\n");
            }
            Block::Figure { ref_id, width_mm } => {
                if let Some(fig) = task.figures.get(ref_id) {
                    self.figure(ref_id, fig, *width_mm);
                }
                self.out.push_str("\n\n");
            }
        }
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

    fn figure(&mut self, id: &str, fig: &ResolvedFigure, width_override: Option<f64>) {
        let index = self.figures.len();
        let start = self.out.len();
        let width = width_override
            .filter(|w| w.is_finite() && *w >= 5.0)
            .unwrap_or(fig.width_mm)
            .min(self.column_width_mm);
        let height = width * fig.aspect();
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
                    "#hm-figure({}, {width:.2}mm, {})",
                    typst_str(&path),
                    typst_str(&fig.alt)
                );
                self.files.push((path, bytes));
            }
            None => {
                let _ = write!(self.out, "#hm-placeholder({width:.2}mm, {height:.2}mm)");
            }
        }
        self.figures.push(Located {
            range: start..self.out.len(),
            task: self.task,
            what: id.to_string(),
        });
    }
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
