//! Document types and the sheet-header model (ADR-018): open [`DocType`] ids, [`DocTypeDef`] (name, file code,
//! header layout, defaults) and the [`HeaderLayout`] the header designer edits and both exporters render.
//!
//! Re-exported from [`crate::model`]; part of the IPC contract (ts-rs bindings).

use std::borrow::Cow;
use std::collections::HashSet;
use std::fmt;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::model::{AnswerSpace, HeaderField, PointsPlacement, TaskNumberStyle};

// ------------------------------------------------------------------ document type id

/// Id of a document type (`temazaro`, `gyakorlo`, `ropdolgozat` or a custom `ropi-x7k2`). Serialized as a plain string.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(transparent)]
#[ts(export)]
pub struct DocType(Cow<'static, str>);

/// Longest accepted id (also enforced by the database).
pub const MAX_DOC_TYPE_ID_LEN: usize = 64;

#[allow(non_upper_case_globals)]
impl DocType {
    pub const TEMAZARO: DocType = DocType(Cow::Borrowed("temazaro"));
    pub const GYAKORLO: DocType = DocType(Cow::Borrowed("gyakorlo"));
    pub const ROPDOLGOZAT: DocType = DocType(Cow::Borrowed("ropdolgozat"));
    /// Compatibility spelling of [`Self::TEMAZARO`] (the former enum variant).
    pub const Temazaro: DocType = Self::TEMAZARO;
    /// Compatibility spelling of [`Self::GYAKORLO`] (the former enum variant).
    pub const Gyakorlo: DocType = Self::GYAKORLO;

    /// A type id from any text: trimmed and cut to [`MAX_DOC_TYPE_ID_LEN`] characters; empty → `temazaro`.
    pub fn new(id: impl Into<String>) -> Self {
        let id: String = id.into();
        let id: String = id
            .trim()
            .chars()
            .filter(|c| !c.is_control())
            .take(MAX_DOC_TYPE_ID_LEN)
            .collect();
        if id.is_empty() {
            Self::TEMAZARO
        } else {
            DocType(Cow::Owned(id))
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The id with the same normalization as [`Self::new`].
    pub fn sanitized(&self) -> Self {
        Self::new(self.as_str())
    }
}

impl Default for DocType {
    fn default() -> Self {
        Self::TEMAZARO
    }
}

impl fmt::Display for DocType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<&str> for DocType {
    fn from(s: &str) -> Self {
        Self::new(s)
    }
}

impl From<String> for DocType {
    fn from(s: String) -> Self {
        Self::new(s)
    }
}

impl PartialEq<str> for DocType {
    fn eq(&self, other: &str) -> bool {
        self.as_str() == other
    }
}

impl PartialEq<&str> for DocType {
    fn eq(&self, other: &&str) -> bool {
        self.as_str() == *other
    }
}

// ------------------------------------------------------------------ header layout

/// What a header cell shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum HeaderCellKind {
    /// Név
    Name,
    /// Osztály
    Class,
    /// Dátum (the sheet's date, or blank)
    Date,
    /// Csoport — only printed with ≥ 2 versions (otherwise empty space)
    Group,
    /// Elért pontszám + `/ N pont`
    Score,
    /// Érdemjegy
    Grade,
    /// Munkaidő (`N perc` from the print preferences)
    Time,
    /// Iskola neve (print preferences)
    School,
    /// Tanár neve (print preferences)
    Teacher,
    /// Összesen: N pont
    TotalPoints,
    /// Free label (e.g. `Terem:`), optional fixed text
    Custom,
    /// Points table `feladat / max. / elért` generated from the tasks
    ScoreTable,
    /// Empty space
    Spacer,
}

impl HeaderCellKind {
    pub const ALL: [HeaderCellKind; 13] = [
        HeaderCellKind::Name,
        HeaderCellKind::Class,
        HeaderCellKind::Date,
        HeaderCellKind::Group,
        HeaderCellKind::Score,
        HeaderCellKind::Grade,
        HeaderCellKind::Time,
        HeaderCellKind::School,
        HeaderCellKind::Teacher,
        HeaderCellKind::TotalPoints,
        HeaderCellKind::Custom,
        HeaderCellKind::ScoreTable,
        HeaderCellKind::Spacer,
    ];

    /// Stable code (same as the serde name).
    pub fn code(self) -> &'static str {
        match self {
            HeaderCellKind::Name => "name",
            HeaderCellKind::Class => "class",
            HeaderCellKind::Date => "date",
            HeaderCellKind::Group => "group",
            HeaderCellKind::Score => "score",
            HeaderCellKind::Grade => "grade",
            HeaderCellKind::Time => "time",
            HeaderCellKind::School => "school",
            HeaderCellKind::Teacher => "teacher",
            HeaderCellKind::TotalPoints => "total_points",
            HeaderCellKind::Custom => "custom",
            HeaderCellKind::ScoreTable => "score_table",
            HeaderCellKind::Spacer => "spacer",
        }
    }

    /// Printed label of a new cell (colon included; the teacher can rename it).
    pub fn default_label(self) -> &'static str {
        match self {
            HeaderCellKind::Name => "Név:",
            HeaderCellKind::Class => "Osztály:",
            HeaderCellKind::Date => "Dátum:",
            HeaderCellKind::Group => "Csoport:",
            HeaderCellKind::Score => "Pontszám:",
            HeaderCellKind::Grade => "Jegy:",
            HeaderCellKind::Time => "Munkaidő:",
            HeaderCellKind::School => "Iskola:",
            HeaderCellKind::Teacher => "Tanár:",
            HeaderCellKind::TotalPoints => "Összesen:",
            HeaderCellKind::Custom | HeaderCellKind::ScoreTable | HeaderCellKind::Spacer => "",
        }
    }

    pub fn default_style(self) -> CellStyle {
        match self {
            HeaderCellKind::Name | HeaderCellKind::Class | HeaderCellKind::Date | HeaderCellKind::Custom => {
                CellStyle::Line
            }
            HeaderCellKind::Score | HeaderCellKind::Grade => CellStyle::Box,
            _ => CellStyle::Text,
        }
    }

    pub fn default_width(self) -> u8 {
        match self {
            HeaderCellKind::Name => 6,
            HeaderCellKind::Class
            | HeaderCellKind::Group
            | HeaderCellKind::Grade
            | HeaderCellKind::Spacer => 2,
            HeaderCellKind::Score | HeaderCellKind::School | HeaderCellKind::Teacher => 4,
            HeaderCellKind::ScoreTable => 12,
            _ => 3,
        }
    }
}

/// How a cell is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum CellStyle {
    /// Label + dotted fill line (`Név: ……………`).
    #[default]
    Line,
    /// Label + a drawn rectangle (`Pontszám: [        / 30 pont]`; a square for the grade).
    Box,
    /// Label and value as plain text (`Csoport: A`).
    Text,
}

/// Horizontal alignment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum HAlign {
    #[default]
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum TitleSize {
    /// 13 pt
    Small,
    /// 16 pt
    #[default]
    Medium,
    /// 19 pt
    Large,
}

impl TitleSize {
    pub fn points(self) -> f64 {
        match self {
            TitleSize::Small => 13.0,
            TitleSize::Medium => 16.0,
            TitleSize::Large => 19.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct TitleOptions {
    pub show: bool,
    pub size: TitleSize,
    /// `left` or `center` (`right` prints centred).
    pub align: HAlign,
    /// Print the sheet's subtitle (altéma) under the title when it is filled in.
    pub show_subtitle: bool,
}

impl Default for TitleOptions {
    fn default() -> Self {
        Self {
            show: true,
            size: TitleSize::Medium,
            align: HAlign::Center,
            show_subtitle: true,
        }
    }
}

/// One field of the header.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct HeaderCell {
    /// Unique within the layout (never shown).
    pub id: String,
    pub kind: HeaderCellKind,
    /// Printed exactly as written (`Név:`); empty = no label.
    pub label: String,
    pub style: CellStyle,
    /// Relative width within the row, 1–12.
    pub width: u8,
    pub align: HAlign,
    /// Fixed value printed instead of the automatic one (e.g. `20 perc`, `214-es terem`).
    pub text: Option<String>,
}

impl Default for HeaderCell {
    fn default() -> Self {
        Self::new(HeaderCellKind::Custom, "")
    }
}

impl HeaderCell {
    /// A cell of `kind` with its default label, style and width.
    pub fn new(kind: HeaderCellKind, id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            kind,
            label: kind.default_label().to_string(),
            style: kind.default_style(),
            width: kind.default_width(),
            align: if kind == HeaderCellKind::TotalPoints {
                HAlign::Right
            } else {
                HAlign::Left
            },
            text: None,
        }
    }

    fn with(mut self, f: impl FnOnce(&mut Self)) -> Self {
        f(&mut self);
        self
    }

    /// The fixed text when it is not blank.
    pub fn fixed_text(&self) -> Option<&str> {
        self.text.as_deref().map(str::trim).filter(|t| !t.is_empty())
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct HeaderRow {
    pub cells: Vec<HeaderCell>,
    /// Printed above the title instead of below it.
    pub above_title: bool,
}

/// The whole student-sheet header: title block, rows of cells, rule underneath.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct HeaderLayout {
    pub title: TitleOptions,
    pub rows: Vec<HeaderRow>,
    /// Solid rule under the header.
    pub rule_below: bool,
}

impl Default for HeaderLayout {
    fn default() -> Self {
        Self {
            title: TitleOptions::default(),
            rows: Vec::new(),
            rule_below: true,
        }
    }
}

pub const MAX_HEADER_ROWS: usize = 6;
pub const MAX_ROW_CELLS: usize = 6;
pub const MAX_CELL_WIDTH: u8 = 12;
pub const MAX_LABEL_CHARS: usize = 40;
pub const MAX_CELL_TEXT_CHARS: usize = 80;

fn clean(s: &str, max: usize) -> String {
    s.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(max)
        .collect::<String>()
        .trim_end()
        .to_string()
}

impl HeaderLayout {
    /// Clamps the layout to printable limits: ≤ 6 rows of ≤ 6 cells, widths 1–12, short labels, unique ids, at
    /// most one score table, no empty rows.
    pub fn sanitize(&mut self) {
        self.rows.retain(|r| !r.cells.is_empty());
        self.rows.truncate(MAX_HEADER_ROWS);
        let mut ids: HashSet<String> = HashSet::new();
        let mut table_seen = false;
        let mut next = 1usize;
        for row in &mut self.rows {
            row.cells.retain(|c| {
                if c.kind == HeaderCellKind::ScoreTable {
                    if table_seen {
                        return false;
                    }
                    table_seen = true;
                }
                true
            });
            row.cells.truncate(MAX_ROW_CELLS);
            for c in &mut row.cells {
                c.width = c.width.clamp(1, MAX_CELL_WIDTH);
                c.label = clean(c.label.trim_start(), MAX_LABEL_CHARS);
                c.text = c
                    .text
                    .as_deref()
                    .map(|t| clean(t.trim(), MAX_CELL_TEXT_CHARS))
                    .filter(|t| !t.is_empty());
                let id = c.id.trim().to_string();
                if id.is_empty() || ids.contains(&id) {
                    loop {
                        let cand = format!("c{next}");
                        next += 1;
                        if !ids.contains(&cand) {
                            c.id = cand;
                            break;
                        }
                    }
                } else {
                    c.id = id;
                }
                ids.insert(c.id.clone());
            }
        }
        self.rows.retain(|r| !r.cells.is_empty());
    }

    /// Converts a legacy ordered field list (before ADR-018) into a layout that prints like it did: up to three
    /// equal columns per row, dotted lines for the blanks, plain text for the rest.
    pub fn from_legacy_fields(fields: &[HeaderField]) -> Self {
        let mut seen: Vec<HeaderField> = Vec::new();
        for f in fields {
            if !seen.contains(f) {
                seen.push(*f);
            }
        }
        let mut rows = Vec::new();
        let mut spacer = 0usize;
        for chunk in seen.chunks(3) {
            let mut cells: Vec<HeaderCell> = chunk
                .iter()
                .map(|f| {
                    let kind = legacy_kind(*f);
                    HeaderCell::new(kind, kind.code()).with(|c| {
                        c.width = 4;
                        c.align = HAlign::Left;
                        c.style = match f {
                            HeaderField::Name
                            | HeaderField::Class
                            | HeaderField::Date
                            | HeaderField::Score
                            | HeaderField::Grade => CellStyle::Line,
                            _ => CellStyle::Text,
                        };
                        c.label = match f {
                            HeaderField::Score => "Elért pontszám:".into(),
                            HeaderField::Grade => "Érdemjegy:".into(),
                            _ => c.label.clone(),
                        };
                    })
                })
                .collect();
            // The old grid had min(n, 3) equal columns: pad the last row of a multi-row header.
            while seen.len() > 3 && cells.len() < 3 {
                spacer += 1;
                cells.push(
                    HeaderCell::new(HeaderCellKind::Spacer, format!("spacer-{spacer}")).with(|c| c.width = 4),
                );
            }
            rows.push(HeaderRow {
                cells,
                above_title: false,
            });
        }
        HeaderLayout {
            title: TitleOptions::default(),
            rows,
            rule_below: true,
        }
    }

    /// Whether some cell of `kind` is in the layout.
    pub fn has_kind(&self, kind: HeaderCellKind) -> bool {
        self.rows.iter().any(|r| r.cells.iter().any(|c| c.kind == kind))
    }
}

fn legacy_kind(f: HeaderField) -> HeaderCellKind {
    match f {
        HeaderField::Name => HeaderCellKind::Name,
        HeaderField::Class => HeaderCellKind::Class,
        HeaderField::Date => HeaderCellKind::Date,
        HeaderField::Group => HeaderCellKind::Group,
        HeaderField::Score => HeaderCellKind::Score,
        HeaderField::Grade => HeaderCellKind::Grade,
        HeaderField::Time => HeaderCellKind::Time,
        HeaderField::School => HeaderCellKind::School,
        HeaderField::Teacher => HeaderCellKind::Teacher,
        HeaderField::TotalPoints => HeaderCellKind::TotalPoints,
    }
}

// ------------------------------------------------------------------ document type definitions

/// A document type the teacher can pick for a sheet (Beállítások → Dokumentumtípusok).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct DocTypeDef {
    pub id: DocType,
    /// Teacher-facing name, e.g. `Témazáró dolgozat`.
    pub name: String,
    /// 1–4 upper-case letters/digits used in file names (`TZ`).
    pub file_code: String,
    /// Built-in types can be edited and reset, not deleted.
    pub builtin: bool,
    pub header: HeaderLayout,
    pub default_answer: AnswerSpace,
    pub two_columns: bool,
    /// `None` = the global setting.
    pub number_style: Option<TaskNumberStyle>,
    /// `None` = the global setting.
    pub points_placement: Option<PointsPlacement>,
}

impl Default for DocTypeDef {
    fn default() -> Self {
        Self {
            id: DocType::new("sajat"),
            name: String::new(),
            file_code: String::new(),
            builtin: false,
            header: HeaderLayout::default(),
            default_answer: AnswerSpace::None,
            two_columns: false,
            number_style: None,
            points_placement: None,
        }
    }
}

pub const MAX_DOC_TYPES: usize = 30;
pub const MAX_TYPE_NAME_CHARS: usize = 60;

fn cell(kind: HeaderCellKind, f: impl FnOnce(&mut HeaderCell)) -> HeaderCell {
    HeaderCell::new(kind, kind.code()).with(f)
}

fn row(cells: Vec<HeaderCell>) -> HeaderRow {
    HeaderRow {
        cells,
        above_title: false,
    }
}

impl DocTypeDef {
    /// The built-in definition with this id.
    pub fn builtin(id: &DocType) -> Option<DocTypeDef> {
        builtin_doc_types().into_iter().find(|d| &d.id == id)
    }
}

/// The three built-in types in their default order.
pub fn builtin_doc_types() -> Vec<DocTypeDef> {
    use HeaderCellKind as K;
    vec![
        DocTypeDef {
            id: DocType::TEMAZARO,
            name: "Témazáró dolgozat".into(),
            file_code: "TZ".into(),
            builtin: true,
            header: HeaderLayout {
                title: TitleOptions::default(),
                rows: vec![
                    row(vec![
                        cell(K::Name, |c| c.width = 7),
                        cell(K::Class, |c| c.width = 3),
                        cell(K::Date, |c| c.width = 4),
                    ]),
                    row(vec![
                        cell(K::Group, |c| c.width = 4),
                        cell(K::Score, |c| c.width = 6),
                        cell(K::Grade, |c| {
                            c.width = 4;
                            c.align = HAlign::Right;
                        }),
                    ]),
                ],
                rule_below: true,
            },
            default_answer: AnswerSpace::Lines { count: 6 },
            two_columns: false,
            number_style: None,
            points_placement: None,
        },
        DocTypeDef {
            id: DocType::GYAKORLO,
            name: "Gyakorló feladatsor".into(),
            file_code: "GY".into(),
            builtin: true,
            header: HeaderLayout {
                title: TitleOptions::default(),
                rows: vec![row(vec![
                    cell(K::Date, |c| c.width = 4),
                    cell(K::Spacer, |c| c.width = 6),
                    cell(K::TotalPoints, |c| c.width = 4),
                ])],
                rule_below: true,
            },
            default_answer: AnswerSpace::None,
            two_columns: false,
            number_style: None,
            points_placement: None,
        },
        DocTypeDef {
            id: DocType::ROPDOLGOZAT,
            name: "Röpdolgozat".into(),
            file_code: "RD".into(),
            builtin: true,
            header: HeaderLayout {
                title: TitleOptions {
                    show: true,
                    size: TitleSize::Small,
                    align: HAlign::Left,
                    show_subtitle: false,
                },
                rows: vec![row(vec![
                    cell(K::Name, |c| c.width = 6),
                    cell(K::Class, |c| c.width = 2),
                    cell(K::Score, |c| {
                        c.width = 4;
                        c.label = "Pont:".into();
                    }),
                ])],
                rule_below: true,
            },
            default_answer: AnswerSpace::Lines { count: 4 },
            two_columns: false,
            number_style: Some(TaskNumberStyle::Number),
            points_placement: None,
        },
    ]
}

/// `TZ`-style file code: up to 4 ASCII letters/digits, upper case; derived from the name's initials when empty.
pub fn sanitize_file_code(code: &str, name: &str) -> String {
    let fold = |c: char| -> Option<char> {
        let c = match c {
            'á' | 'Á' => 'A',
            'é' | 'É' => 'E',
            'í' | 'Í' => 'I',
            'ó' | 'Ó' | 'ö' | 'Ö' | 'ő' | 'Ő' => 'O',
            'ú' | 'Ú' | 'ü' | 'Ü' | 'ű' | 'Ű' => 'U',
            c => c,
        };
        c.is_ascii_alphanumeric().then(|| c.to_ascii_uppercase())
    };
    let out: String = code.chars().filter_map(fold).take(4).collect();
    if !out.is_empty() {
        return out;
    }
    let initials: String = name
        .split_whitespace()
        .filter_map(|w| w.chars().find_map(fold))
        .take(3)
        .collect();
    match initials.len() {
        0 => "LAP".into(),
        1 => name.chars().filter_map(fold).take(2).collect(),
        _ => initials,
    }
}

/// Tidies the list of document types: valid ids (unique), names, file codes and layouts; every built-in present
/// (missing ones are appended); at most [`MAX_DOC_TYPES`].
pub fn normalize_doc_types(types: &mut Vec<DocTypeDef>) {
    let builtins = builtin_doc_types();
    let mut seen: HashSet<DocType> = HashSet::new();
    types.retain_mut(|d| {
        d.id = d.id.sanitized();
        if !seen.insert(d.id.clone()) {
            return false;
        }
        let builtin = builtins.iter().find(|b| b.id == d.id);
        d.builtin = builtin.is_some();
        d.name = clean(d.name.trim(), MAX_TYPE_NAME_CHARS);
        if d.name.is_empty() {
            d.name = builtin.map_or_else(|| "Saját laptípus".to_string(), |b| b.name.clone());
        }
        d.file_code = sanitize_file_code(&d.file_code, &d.name);
        d.header.sanitize();
        true
    });
    types.truncate(MAX_DOC_TYPES);
    for b in builtins {
        if !types.iter().any(|d| d.id == b.id) {
            types.push(b);
        }
    }
}

/// The built-in file code of a type id (`TZ`, `GY`, `RD`), or the initials of an unknown id.
pub fn default_file_code(id: &DocType) -> String {
    DocTypeDef::builtin(id).map_or_else(
        || sanitize_file_code("", &id.as_str().replace(['-', '_'], " ")),
        |d| d.file_code,
    )
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn doc_type_ids_are_plain_strings() {
        assert_eq!(serde_json::to_string(&DocType::TEMAZARO).unwrap(), "\"temazaro\"");
        let t: DocType = serde_json::from_str("\"ropi-x7k2\"").unwrap();
        assert_eq!(t.as_str(), "ropi-x7k2");
        assert_eq!(DocType::new("  "), DocType::TEMAZARO);
        assert_eq!(DocType::Gyakorlo, DocType::GYAKORLO);
        assert_eq!(DocType::new("x".repeat(100)).as_str().len(), MAX_DOC_TYPE_ID_LEN);
    }

    #[test]
    fn sanitize_clamps_and_dedupes() {
        let mut l = HeaderLayout {
            rows: vec![
                HeaderRow {
                    cells: (0..9)
                        .map(|i| {
                            HeaderCell::new(HeaderCellKind::Custom, if i < 2 { "dup" } else { "" }).with(
                                |c| {
                                    c.width = if i == 0 { 0 } else { 99 };
                                    c.label = "x".repeat(100);
                                    c.text = Some("   ".into());
                                },
                            )
                        })
                        .collect(),
                    above_title: false,
                },
                HeaderRow::default(),
                HeaderRow {
                    cells: vec![
                        HeaderCell::new(HeaderCellKind::ScoreTable, "t1"),
                        HeaderCell::new(HeaderCellKind::ScoreTable, "t2"),
                    ],
                    above_title: false,
                },
            ],
            ..HeaderLayout::default()
        };
        l.sanitize();
        assert_eq!(l.rows.len(), 2);
        let r = &l.rows[0].cells;
        assert_eq!(r.len(), MAX_ROW_CELLS);
        assert_eq!(r[0].width, 1);
        assert_eq!(r[1].width, 12);
        assert_eq!(r[0].label.chars().count(), MAX_LABEL_CHARS);
        assert_eq!(r[0].text, None);
        let ids: HashSet<_> = r.iter().map(|c| c.id.clone()).collect();
        assert_eq!(ids.len(), r.len());
        assert_eq!(l.rows[1].cells.len(), 1);
    }

    #[test]
    fn normalize_restores_builtins_and_codes() {
        let mut types = vec![
            DocTypeDef {
                id: DocType::new("ropi-ab12"),
                name: "  Röpi témazáró ".into(),
                file_code: "ő-x!yz9".into(),
                builtin: true,
                ..DocTypeDef::default()
            },
            DocTypeDef {
                id: DocType::new("ropi-ab12"),
                ..DocTypeDef::default()
            },
            DocTypeDef {
                id: DocType::GYAKORLO,
                name: String::new(),
                ..DocTypeDef::default()
            },
        ];
        normalize_doc_types(&mut types);
        assert_eq!(types.len(), 4);
        assert_eq!(types[0].name, "Röpi témazáró");
        assert!(!types[0].builtin);
        assert_eq!(types[0].file_code, "OXYZ");
        assert_eq!(types[1].name, "Gyakorló feladatsor");
        assert!(types[1].builtin);
        assert_eq!(types[2].id, DocType::TEMAZARO);
        assert_eq!(types[3].id, DocType::ROPDOLGOZAT);
        assert_eq!(sanitize_file_code("", "Órai röpdolgozat"), "OR");
        assert_eq!(sanitize_file_code("", "Felmérő"), "FE");
        assert_eq!(default_file_code(&DocType::new("heti-teszt-ab12")), "HTA");
    }

    #[test]
    fn legacy_fields_convert_to_rows_of_three() {
        let l = HeaderLayout::from_legacy_fields(&[
            HeaderField::Name,
            HeaderField::Class,
            HeaderField::Date,
            HeaderField::Group,
            HeaderField::Name,
        ]);
        assert_eq!(l.rows.len(), 2);
        assert_eq!(l.rows[0].cells.len(), 3);
        assert_eq!(l.rows[1].cells[0].kind, HeaderCellKind::Group);
        assert_eq!(l.rows[1].cells[0].style, CellStyle::Text);
        assert_eq!(l.rows[1].cells.len(), 3, "padded with spacers");
        let one = HeaderLayout::from_legacy_fields(&[HeaderField::Date, HeaderField::TotalPoints]);
        assert_eq!(one.rows[0].cells.len(), 2);
    }
}

/// Writes the default print preferences next to the ts-rs bindings (`defaultPrintPrefs.json`), so the UI's demo
/// mode and "Alapértelmezés visszaállítása" use exactly the built-in layouts (ADR-018 §5). Runs with `cargo test`.
#[cfg(test)]
mod export_defaults {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    #[test]
    fn export_default_print_prefs_json() {
        let Some(dir) = std::env::var_os("TS_RS_EXPORT_DIR") else {
            return;
        };
        let path = std::path::Path::new(&dir).join("defaultPrintPrefs.json");
        let mut json = serde_json::to_string_pretty(&crate::model::PrintPrefs::default()).unwrap();
        json.push('\n');
        if std::fs::read_to_string(&path).ok().as_deref() != Some(json.as_str()) {
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(&path, json).unwrap();
        }
    }
}
