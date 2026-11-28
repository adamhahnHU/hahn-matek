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
use hm_store::model::DocType;

use crate::content::{Engines, FigureData, ResolvedFigure, Sheet, Task};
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
        column_width_mm: if sheet.layout.two_columns {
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
        "#show: hm-setup.with(two-columns: {})",
        sheet.layout.two_columns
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
    if sheet.solutions {
        format!("{base} – Modellmegoldás ({}) csoport", sheet.group.letter())
    } else {
        format!("{base} – ({}) csoport", sheet.group.letter())
    }
}

impl Gen<'_> {
    fn header(&mut self, sheet: &Sheet) {
        let parent_scope = sheet.layout.two_columns;
        if parent_scope {
            self.out
                .push_str("#place(top + center, scope: \"parent\", float: true, clearance: 5mm)[\n");
        }
        if sheet.solutions {
            let title = format!("Modellmegoldás – ({}) csoport", sheet.group.letter());
            let subtitle = if sheet.title.is_empty() {
                "none".to_string()
            } else {
                typst_str(&sheet.title)
            };
            let _ = writeln!(self.out, "#hm-title({}, {subtitle})", typst_str(&title));
            if sheet.total_points > 0 {
                let _ = writeln!(
                    self.out,
                    "#align(right, hm-total({}))",
                    sheet.total_points
                );
            }
        } else {
            match sheet.doc_type {
                DocType::Temazaro => self.temazaro_header(sheet),
                DocType::Gyakorlo => self.gyakorlo_header(sheet),
            }
        }
        self.out.push_str("#hm-header-rule()\n");
        if parent_scope {
            self.out.push_str("]\n");
        }
    }

    fn temazaro_header(&mut self, sheet: &Sheet) {
        let h = sheet.header;
        let mut columns: Vec<&str> = Vec::new();
        let mut gutters: Vec<&str> = Vec::new();
        let mut cells: Vec<String> = Vec::new();
        let mut push_pair = |label: &str, width: &'static str, fill: String, cols: &mut Vec<&str>| {
            if !cols.is_empty() {
                gutters.push("6mm");
            }
            cols.push("auto");
            gutters.push("1.5mm");
            cols.push(width);
            cells.push(format!("[{label}]"));
            cells.push(format!("hm-blank({fill})"));
        };
        let none = || "[]".to_string();
        if h.name {
            push_pair("Név:", "1fr", none(), &mut columns);
        }
        if h.class {
            push_pair("Osztály:", "22mm", none(), &mut columns);
        }
        if h.date {
            let fill = if sheet.date.is_empty() {
                none()
            } else {
                format!("text(size: 10.5pt, {})", typst_str(&sheet.date))
            };
            push_pair("Dátum:", "34mm", fill, &mut columns);
        }
        let has_fr = h.name;
        if h.group || !has_fr {
            if !columns.is_empty() {
                gutters.push("6mm");
            }
            if !has_fr {
                // Push the group label to the right edge when there is no flexible name blank.
                columns.push("1fr");
                cells.push("[]".to_string());
                gutters.push("0mm");
            }
            columns.push("auto");
            if h.group {
                cells.push(format!("[Csoport: #strong(\"{}\")]", sheet.group.letter()));
            } else {
                cells.push("[]".to_string());
            }
        }
        if !cells.is_empty() {
            let _ = writeln!(
                self.out,
                "#grid(columns: ({},), column-gutter: ({},), align: bottom, {})",
                columns.join(", "),
                if gutters.is_empty() {
                    "0mm".to_string()
                } else {
                    gutters.join(", ")
                },
                cells.join(", ")
            );
        }
        self.title_lines(sheet);
        if sheet.total_points > 0 {
            let _ = writeln!(
                self.out,
                "#align(right, hm-total({}))",
                sheet.total_points
            );
        }
    }

    fn gyakorlo_header(&mut self, sheet: &Sheet) {
        self.title_lines(sheet);
        let date = if sheet.header.date && !sheet.date.is_empty() {
            format!("text(size: 10.5pt, {})", typst_str(&sheet.date))
        } else {
            "[]".to_string()
        };
        let total = if sheet.total_points > 0 {
            format!("hm-total({})", sheet.total_points)
        } else {
            "[]".to_string()
        };
        let _ = writeln!(
            self.out,
            "#grid(columns: (1fr, auto), align: (left + bottom, right + bottom), {date}, {total})"
        );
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
        let points = task
            .points
            .map_or_else(|| "none".to_string(), |p| p.to_string());
        let _ = writeln!(self.out, "\n#hm-task({}, {points})[", task.number);
        if sheet.solutions {
            if let Some(label) = &task.source_label {
                let _ = writeln!(self.out, "#hm-source({})\n", typst_str(label));
            }
            self.out.push_str("#hm-statement[\n");
            self.blocks(&task.body, task);
            self.out.push_str("]\n#v(1.5mm)\n#hm-solution-label()\n\n");
            match &task.solution {
                Some(sol) => self.blocks(sol, task),
                None => self.out.push_str("#hm-no-solution()\n"),
            }
        } else {
            self.blocks(&task.body, task);
            if sheet.layout.answer_lines {
                let n = task.points.map_or(4, |p| p.clamp(3, 8));
                let _ = writeln!(self.out, "\n#hm-answer-lines({n})");
            }
        }
        self.out.push_str("]\n");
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
            Block::OrderedList {
                style,
                start,
                items,
            } => {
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
            typst = (self.engines.to_typst)(latex).trim().to_string();
            if typst.is_empty() {
                typst = "\"\"".to_string();
            }
            if typst.contains('$') || typst::syntax::parse_math(&typst).diagnosis().errors {
                self.precheck_failures
                    .push((index, self.task, latex.to_string()));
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
            (FigureData::Svg { svg, .. }, false) => {
                Some(("svg", svg.clone().into_bytes()))
            }
            (FigureData::Raster { bytes, kind, .. }, false) => {
                Some((kind.extension(), bytes.clone()))
            }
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
