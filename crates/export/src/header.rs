//! The student-sheet header as printable rows (ADR-018 §3), shared by the Typst and the `.docx` writers so both
//! print the same cells with the same values.

use hm_store::model::{CellStyle, HAlign, HeaderCell, HeaderCellKind, HeaderLayout};

use crate::content::Sheet;

/// Tasks per score-table chunk (wider tables wrap).
pub(crate) const SCORE_TABLE_CHUNK: usize = 15;

/// What one header cell prints.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum CellContent {
    /// Nothing (spacer, a group cell on a single-version sheet, a zero total): keeps its width.
    Empty,
    /// The points table generated from the tasks.
    ScoreTable,
    Field(FieldView),
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct FieldView {
    pub kind: HeaderCellKind,
    /// `Box` for a grade prints a square ([`Self::square`]).
    pub style: CellStyle,
    pub align: HAlign,
    /// Printed label (`None` when empty).
    pub label: Option<String>,
    /// Pre-filled value (sheet date, version letter, working time, fixed text …).
    pub value: Option<String>,
    /// Print the value in bold (version letter, point total).
    pub strong: bool,
    /// After the value / at the right end of the line or box (`/ 30 pont`, `pont`).
    pub suffix: Option<String>,
}

impl FieldView {
    /// A grade in a box is a square, not a full-width rectangle.
    pub fn square(&self) -> bool {
        self.style == CellStyle::Box && self.kind == HeaderCellKind::Grade
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RowView {
    /// `(weight 1–12, content)`.
    pub cells: Vec<(u8, CellContent)>,
    pub above_title: bool,
}

impl RowView {
    pub fn weights(&self) -> Vec<u8> {
        self.cells.iter().map(|(w, _)| *w).collect()
    }
}

fn non_empty(s: &str) -> Option<String> {
    let t = s.trim();
    (!t.is_empty()).then(|| t.to_string())
}

fn cell_content(sheet: &Sheet, c: &HeaderCell) -> CellContent {
    let st = &sheet.style;
    let total = sheet.total_points;
    let mut strong = false;
    let mut suffix = None;
    let auto: Option<String> = match c.kind {
        HeaderCellKind::Spacer => return CellContent::Empty,
        HeaderCellKind::ScoreTable => return CellContent::ScoreTable,
        HeaderCellKind::Group => {
            let Some(l) = &sheet.group_label else {
                return CellContent::Empty;
            };
            strong = true;
            Some(l.clone())
        }
        HeaderCellKind::TotalPoints => {
            if total == 0 {
                return CellContent::Empty;
            }
            strong = true;
            suffix = Some("pont".to_string());
            Some(total.to_string())
        }
        HeaderCellKind::Score => {
            if total > 0 {
                suffix = Some(format!("/ {total} pont"));
            }
            None
        }
        HeaderCellKind::Date => non_empty(&sheet.date),
        HeaderCellKind::Time => (st.time_minutes > 0).then(|| format!("{} perc", st.time_minutes)),
        HeaderCellKind::School => non_empty(&st.school_name),
        HeaderCellKind::Teacher => non_empty(&st.teacher_name),
        HeaderCellKind::Name | HeaderCellKind::Class | HeaderCellKind::Grade | HeaderCellKind::Custom => None,
    };
    let value = match c.fixed_text() {
        Some(t) => {
            if c.kind != HeaderCellKind::Group {
                strong = false;
            }
            Some(t.to_string())
        }
        None => auto,
    };
    // A text cell with nothing to print after its label becomes a blank to fill in.
    let style = if c.style == CellStyle::Text && value.is_none() && suffix.is_none() {
        CellStyle::Line
    } else {
        c.style
    };
    CellContent::Field(FieldView {
        kind: c.kind,
        style,
        align: c.align,
        label: non_empty(&c.label),
        value,
        strong,
        suffix,
    })
}

/// The header rows that print on this sheet, in layout order. Rows whose cells are all empty are left out.
pub(crate) fn rows(sheet: &Sheet, layout: &HeaderLayout) -> Vec<RowView> {
    layout
        .rows
        .iter()
        .filter_map(|r| {
            let cells: Vec<(u8, CellContent)> = r
                .cells
                .iter()
                .map(|c| (c.width.clamp(1, 12), cell_content(sheet, c)))
                .collect();
            cells
                .iter()
                .any(|(_, c)| *c != CellContent::Empty)
                .then_some(RowView {
                    cells,
                    above_title: r.above_title,
                })
        })
        .collect()
}

/// Columns of the score table: `(heading, max points)` per task, then `Össz.`; chunked to [`SCORE_TABLE_CHUNK`].
pub(crate) fn score_table_columns(sheet: &Sheet) -> Vec<Vec<(String, String)>> {
    let mut cols: Vec<(String, String)> = sheet
        .tasks
        .iter()
        .map(|t| {
            (
                format!("{}.", t.number),
                t.points.map_or_else(|| "–".to_string(), |p| p.to_string()),
            )
        })
        .collect();
    cols.push((
        "Össz.".to_string(),
        if sheet.total_points > 0 {
            sheet.total_points.to_string()
        } else {
            "–".to_string()
        },
    ));
    cols.chunks(SCORE_TABLE_CHUNK).map(<[_]>::to_vec).collect()
}
