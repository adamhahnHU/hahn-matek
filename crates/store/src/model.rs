//! Domain vocabulary shared by the store, importers, exporters and the IPC layer (SPEC §3.2–3.3, Addendum A,
//! ADR-005, ADR-015). Every type here is part of the IPC contract and exported to TypeScript via `ts-rs`
//! (`apps/desktop/src/lib/bindings/`), so the frontend can never drift from the backend.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

// ------------------------------------------------------------------ enums

/// The five official NAT 2020 branches (`temakor_fo`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum TemakorFo {
    GondolkodasiModszerek,
    SzamelmeletAlgebra,
    FuggvenyekAnalizis,
    Geometria,
    ValoszinusegStatisztika,
}

impl TemakorFo {
    pub const ALL: [TemakorFo; 5] = [
        TemakorFo::GondolkodasiModszerek,
        TemakorFo::SzamelmeletAlgebra,
        TemakorFo::FuggvenyekAnalizis,
        TemakorFo::Geometria,
        TemakorFo::ValoszinusegStatisztika,
    ];

    /// Database / pack code.
    pub fn code(self) -> &'static str {
        match self {
            TemakorFo::GondolkodasiModszerek => "gondolkodasi_modszerek",
            TemakorFo::SzamelmeletAlgebra => "szamelmelet_algebra",
            TemakorFo::FuggvenyekAnalizis => "fuggvenyek_analizis",
            TemakorFo::Geometria => "geometria",
            TemakorFo::ValoszinusegStatisztika => "valoszinuseg_statisztika",
        }
    }

    /// Official Hungarian display name.
    pub fn label_hu(self) -> &'static str {
        match self {
            TemakorFo::GondolkodasiModszerek => {
                "Gondolkodási módszerek, halmazok, logika, kombinatorika, gráfok"
            }
            TemakorFo::SzamelmeletAlgebra => "Számelmélet és algebra",
            TemakorFo::FuggvenyekAnalizis => "Függvények és az analízis elemei",
            TemakorFo::Geometria => "Geometria, trigonometria és koordinátageometria",
            TemakorFo::ValoszinusegStatisztika => "Valószínűségszámítás és statisztika",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Szint {
    Kozepszint,
    Emelt,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Tipus {
    Gyakorlo,
    Temazaro,
    Beugro,
}

/// Fine-grained, teacher-facing source category (SPEC §3.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SourceCategory {
    Tankonyv,
    Feladatgyujtemeny,
    Erettsegi,
    Sajat,
    Egyeb,
}

/// Coarse source kind driving the Feladatbank scope switcher (Addendum A).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SourceKind {
    Textbook,
    Erettsegi,
    Own,
    Worksheet,
}

impl SourceCategory {
    /// Default kind for a category (migration 0002 backfill rule).
    pub fn default_kind(self) -> SourceKind {
        match self {
            SourceCategory::Tankonyv | SourceCategory::Feladatgyujtemeny => SourceKind::Textbook,
            SourceCategory::Erettsegi => SourceKind::Erettsegi,
            SourceCategory::Sajat | SourceCategory::Egyeb => SourceKind::Own,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ExamSession {
    Majus,
    Oktober,
    Februar,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ExamLevel {
    Kozep,
    Emelt,
}

/// Part of an Érettségi paper. Serialized exactly as printed: `"I."`, `"II."`, `"II/A."`, `"II/B."`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[ts(export)]
pub enum ExamPart {
    #[serde(rename = "I.")]
    I,
    #[serde(rename = "II.")]
    II,
    #[serde(rename = "II/A.")]
    IIA,
    #[serde(rename = "II/B.")]
    IIB,
}

// ------------------------------------------------------------------ sources

/// Book / collection / exam paper (SPEC §3.3 + Addendum A).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Source {
    /// Stable slug, e.g. `sokszinu-mat-10`, `erettsegi-2011-majus-kozep`.
    pub id: String,
    pub title: String,
    /// Compact badge label (≤ 24 chars).
    pub short_label: String,
    pub category: SourceCategory,
    pub kind: SourceKind,
    pub authors: Option<String>,
    pub grade_hint: Option<u8>,
    pub edition_year: Option<String>,
    pub isbn: Option<String>,
    pub exam_year: Option<u16>,
    pub exam_session: Option<ExamSession>,
    pub exam_level: Option<ExamLevel>,
    /// Number of problems citing this source (read-only; ignored on save).
    pub problem_count: u32,
}

/// What a problem card needs to show about its source.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SourceBadge {
    pub id: String,
    pub short_label: String,
    pub kind: SourceKind,
    pub exam_year: Option<u16>,
    pub exam_session: Option<ExamSession>,
    pub exam_level: Option<ExamLevel>,
}

// ------------------------------------------------------------------ figures

/// A figure attached to a problem or sheet item (`problems.diagrams` JSON array element), referenced from the
/// document by `figure` nodes (`attrs.ref == id`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum Figure {
    /// Pathway 3: parametric SVG (re-editable).
    Parametric {
        id: String,
        spec: hm_diagrams::DiagramSpec,
        /// Print width in millimetres (default 70).
        width_mm: Option<f64>,
    },
    /// Pathways 1–2: an image file under the data directory's `assets/` folder.
    Asset {
        id: String,
        /// Relative to `assets/`, forward slashes, e.g. `seed/kocka-halo.png`.
        path: String,
        mime: String,
        alt_hu: Option<String>,
        width_mm: Option<f64>,
    },
}

impl Figure {
    pub fn id(&self) -> &str {
        match self {
            Figure::Parametric { id, .. } | Figure::Asset { id, .. } => id,
        }
    }
}

// ------------------------------------------------------------------ problems

/// Full problem record (SPEC §3.3 + Addendum A).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Problem {
    /// Visible display id (`#1042`).
    pub id: i32,
    pub uuid: String,
    pub evfolyam: u8,
    pub szint: Szint,
    pub temakor_fo: TemakorFo,
    pub temakor_al: Option<String>,
    pub nehezseg: u8,
    pub tipus: Tipus,
    pub source_id: Option<String>,
    pub source: Option<SourceBadge>,
    pub source_ref: Option<String>,
    pub chapter_hint: Option<String>,
    pub ajanlott_pontszam: Option<u32>,
    pub exam_part: Option<ExamPart>,
    pub exam_number: Option<u32>,
    pub official_points: Option<u32>,
    pub cimkek: Vec<String>,
    /// Tiptap JSON (see `hm_math_core::doc`).
    pub content_doc: Value,
    pub solution_doc: Option<Value>,
    pub diagrams: Vec<Figure>,
    pub plain_text: String,
    pub created_at: String,
    pub updated_at: String,
}

/// Create (`id = None`) or update a problem. The backend normalizes all math (INV-02), recomputes
/// `plain_text` / `content_hash`, and reports a near-duplicate.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ProblemInput {
    pub id: Option<i32>,
    pub evfolyam: u8,
    pub szint: Szint,
    pub temakor_fo: TemakorFo,
    pub temakor_al: Option<String>,
    pub nehezseg: u8,
    pub tipus: Tipus,
    pub source_id: Option<String>,
    pub source_ref: Option<String>,
    pub chapter_hint: Option<String>,
    pub ajanlott_pontszam: Option<u32>,
    pub exam_part: Option<ExamPart>,
    pub exam_number: Option<u32>,
    pub official_points: Option<u32>,
    pub cimkek: Vec<String>,
    pub content_doc: Value,
    pub solution_doc: Option<Value>,
    pub diagrams: Vec<Figure>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SaveProblemResult {
    pub problem: Problem,
    /// An existing problem with the same normalized content (SPEC §5.2 dedup notice), if any.
    pub similar_to: Option<i32>,
}

/// One row of the virtualized Feladatbank list.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ProblemCard {
    pub id: i32,
    pub evfolyam: u8,
    pub szint: Szint,
    pub temakor_fo: TemakorFo,
    pub temakor_al: Option<String>,
    pub nehezseg: u8,
    pub tipus: Tipus,
    /// `official_points` if set, else `ajanlott_pontszam`.
    pub points: Option<u32>,
    pub source: Option<SourceBadge>,
    pub source_ref: Option<String>,
    pub exam_part: Option<ExamPart>,
    pub exam_number: Option<u32>,
    pub cimkek: Vec<String>,
    /// Statement document (cards render the first lines with static math).
    pub content_doc: Value,
    pub has_solution: bool,
    pub figure_count: u32,
}

/// Feladatbank scope switcher (Addendum A.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Scope {
    /// Minden feladat
    #[default]
    All,
    /// Tankönyvek & Saját (`kind <> 'erettsegi'`, plus problems without a source)
    Library,
    /// Érettségi (`kind = 'erettsegi'`)
    Erettsegi,
}

/// Search + filters. Empty vectors / `None` mean "no filter".
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct SearchQuery {
    /// Free text, accent-insensitive prefix search (FTS5).
    pub text: Option<String>,
    pub scope: Scope,
    pub evfolyam: Vec<u8>,
    pub szint: Option<Szint>,
    pub temakor_fo: Option<TemakorFo>,
    pub nehezseg: Vec<u8>,
    pub source_id: Option<String>,
    pub tag: Option<String>,
    pub exam_year: Option<u16>,
    pub exam_session: Option<ExamSession>,
    pub exam_level: Option<ExamLevel>,
    pub exam_part: Option<ExamPart>,
    pub offset: u32,
    /// Page size (default 100 when 0).
    pub limit: u32,
}

/// How the page is ordered (the UI draws exam-part dividers only for `ExamPaper`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Ordering {
    /// A single Érettségi paper is selected: `exam_number ASC`.
    ExamPaper,
    /// Érettségi scope, several papers: newest exam first, then canonical number.
    ExamChronological,
    /// Keyword search: FTS rank.
    Relevance,
    /// Default: newest problems first.
    Newest,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SearchPage {
    pub total: u32,
    pub offset: u32,
    pub items: Vec<ProblemCard>,
    pub ordering: Ordering,
}

/// Values for filter dropdowns.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Facets {
    /// Érettségi years present in the bank, newest first.
    pub exam_years: Vec<u16>,
    /// Subtopics in use (plus the seeded NAT 2020 list), per branch.
    pub subtopics: Vec<SubtopicFacet>,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SubtopicFacet {
    pub temakor_fo: TemakorFo,
    pub name: String,
}

// ------------------------------------------------------------------ worksheets

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum DocType {
    /// Témazáró dolgozat (student header lines).
    #[default]
    Temazaro,
    /// Gyakorló feladatsor (title + subtitle + optional date).
    Gyakorlo,
}

/// A worksheet (draft or past test) with its full content.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Worksheet {
    /// `None` until first saved.
    pub id: Option<i32>,
    pub uuid: String,
    pub title: String,
    pub doc_type: DocType,
    pub doc: WorksheetDoc,
    pub is_draft: bool,
    pub updated_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct WorksheetDoc {
    /// Topic subtitle (Gyakorló feladatsor) / optional line under the title.
    pub subtitle: String,
    /// Free date text, e.g. `2026. december 3.` (empty = blank line on témazáró).
    pub date: String,
    pub header: HeaderFlags,
    pub layout: LayoutOptions,
    /// Group A items in order; numbering is derived from position.
    pub group_a: Vec<SheetItem>,
    /// Group B items (each `pair_id` = the A item it mirrors).
    pub group_b: Vec<SheetItem>,
    /// **Versions (csoportok), replacing `group_a`/`group_b` (2026-11-30).** One version at first, shown without a
    /// letter; as soon as there are ≥ 2 they are labelled A, B, C… by position ([`group_label`]). Each version is
    /// either blank (teacher adds problems) or generated from another version (items carry `pair_id`).
    /// Legacy documents (`group_a`/`group_b`) are migrated on load by the store.
    pub groups: Vec<SheetGroup>,
    /// Ordered header fields actually printed on this sheet (initialized from [`PrintPrefs`] for the doc type).
    /// Empty = use the doc type's defaults from the print preferences.
    pub header_fields: Vec<HeaderField>,
    /// Answer space for items without their own setting (`None` = the doc type's default from the print preferences).
    pub default_answer: Option<AnswerSpace>,
    /// Optional grading table under the solution sheet (Phase 4 fills thresholds).
    pub grading_footer: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct HeaderFlags {
    pub name: bool,
    pub class: bool,
    pub date: bool,
    pub group: bool,
}

impl Default for HeaderFlags {
    fn default() -> Self {
        Self {
            name: true,
            class: true,
            date: true,
            group: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct LayoutOptions {
    /// Pontozott kidolgozási sorok.
    pub answer_lines: bool,
    /// Kéthasábos takarékos elrendezés.
    pub two_columns: bool,
}

/// One task on the sheet: a snapshot copy of a bank problem (ADR-005 copy semantics) or a blank new task.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SheetItem {
    /// Stable item id (uuid) within the worksheet.
    pub id: String,
    pub origin_problem_id: Option<i32>,
    pub points: Option<u32>,
    pub content_doc: Value,
    pub solution_doc: Option<Value>,
    pub diagrams: Vec<Figure>,
    pub meta: ItemMeta,
    /// B items: the id of the A item this one mirrors.
    pub pair_id: Option<String>,
    /// B items: outcome of the deterministic sanity gate.
    pub verification: Option<ItemVerification>,
    /// Student answer space under this task (`None` = sheet default).
    #[serde(default)]
    pub answer: Option<AnswerSpace>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ItemMeta {
    pub evfolyam: u8,
    pub szint: Szint,
    pub temakor_fo: TemakorFo,
    pub temakor_al: Option<String>,
    pub nehezseg: u8,
    /// e.g. `Érettségi 2011. május • II/13` or `Sokszínű 10. • 145/8` (teacher-facing, shown on the solution sheet).
    pub source_label: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum VerificationStatus {
    /// Passed every deterministic check.
    Verified,
    /// Amber "Kézi ellenőrzés javasolt".
    ManualCheck,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ItemVerification {
    pub status: VerificationStatus,
    /// Teacher-facing Hungarian reasons (empty when verified).
    pub reasons_hu: Vec<String>,
    /// Generation attempts used (1–3).
    pub attempts: u8,
    /// Detected problem family (e.g. `quadratic_eq`) — informational.
    pub family: Option<String>,
}

/// Row of the "Korábbi dolgozatok" drawer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WorksheetSummary {
    pub id: i32,
    pub title: String,
    pub doc_type: DocType,
    pub item_count: u32,
    pub total_points: u32,
    pub has_group_b: bool,
    pub is_draft: bool,
    pub updated_at: String,
}

// ------------------------------------------------------------------ misc

/// Status bar summary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Counts {
    pub problems: u32,
    pub sources: u32,
    pub inbox_pending: u32,
    pub worksheets: u32,
}

// ------------------------------------------------------------------ versions, answer spaces, print preferences

/// One version (csoport) of a worksheet.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct SheetGroup {
    /// Stable id (uuid) — never shown.
    pub id: String,
    /// Items in order; numbering is derived from position.
    pub items: Vec<SheetItem>,
    /// Set when the version was generated from another one (items' `pair_id` reference that version's items).
    pub generated_from: Option<String>,
}

/// Teacher-facing label of version `index` among `count` versions: `None` for a single version, else `A`, `B`, …
/// (`Z` is followed by `AA`, `AB`, … — never reached in practice).
pub fn group_label(index: usize, count: usize) -> Option<String> {
    if count <= 1 {
        return None;
    }
    let mut n = index;
    let mut out = Vec::new();
    loop {
        out.push(b'A' + u8::try_from(n % 26).unwrap_or(0));
        if n < 26 {
            break;
        }
        n = n / 26 - 1;
    }
    out.reverse();
    Some(String::from_utf8_lossy(&out).into_owned())
}

/// Space left for the student's work under a task.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum AnswerSpace {
    /// Nothing (typical for a gyakorló feladatsor).
    None,
    /// Pontozott kidolgozási sorok — `count` dotted lines (≈ 8 mm apart).
    Lines { count: u8 },
    /// Négyzetrácsos hely (5 mm squares, like a Hungarian math notebook) of the given height.
    Grid { height_mm: u16 },
    /// Üres hely of the given height.
    Blank { height_mm: u16 },
    /// Üres koordináta-rendszer to draw into (1 unit = 1 cm grid, axes labelled x, y, origin O).
    Coordinate {
        x_min: i8,
        x_max: i8,
        y_min: i8,
        y_max: i8,
    },
    /// Értéktáblázat kitöltésre: first row given (`header` e.g. `x`, `values` e.g. -2..2), second row empty
    /// (`row_label` e.g. `f(x)`). Labels/values are math (canonical LaTeX).
    ValueTable {
        header: String,
        values: Vec<String>,
        row_label: String,
    },
    /// Rövid válasz: one line `Válasz: …………` with an optional unit after it (e.g. `cm²`).
    ShortAnswer { unit: Option<String> },
}

/// A field of the sheet header.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum HeaderField {
    /// Név: ……
    Name,
    /// Osztály: ……
    Class,
    /// Dátum (prints the sheet's date or a blank line).
    Date,
    /// Csoport (only printed when there are ≥ 2 versions).
    Group,
    /// Elért pontszám: …… / összes
    Score,
    /// Érdemjegy: ……
    Grade,
    /// Munkaidő: N perc (from `PrintPrefs::time_minutes`).
    Time,
    /// Iskola neve (from `PrintPrefs::school_name`).
    School,
    /// Tanár neve (from `PrintPrefs::teacher_name`).
    Teacher,
    /// Összesen: N pont (total of the sheet).
    TotalPoints,
}

/// How a task's heading looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum TaskNumberStyle {
    /// `1. feladat`
    #[default]
    Feladat,
    /// `1.`
    Number,
    /// `1)`
    Paren,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum PointsPlacement {
    /// Right-aligned on the heading line: `(7 pont)`.
    #[default]
    Right,
    /// Right after the task number: `1. feladat (7 pont)`.
    AfterNumber,
    /// Empty score box at the right margin `__ / 7 p` (érettségi style).
    ScoreBox,
    /// Not printed.
    Hidden,
}

/// Per document type defaults (Beállítások → Nyomtatás).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct DocTypePrefs {
    /// Header fields in print order.
    pub header_fields: Vec<HeaderField>,
    pub default_answer: AnswerSpace,
    pub two_columns: bool,
}

/// Teacher's "set once, keep forever" print preferences (stored in `settings` under `print.prefs`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct PrintPrefs {
    pub temazaro: DocTypePrefs,
    pub gyakorlo: DocTypePrefs,
    pub number_style: TaskNumberStyle,
    pub points_placement: PointsPlacement,
    /// Print the source label (e.g. `Sokszínű 10. • 145/8`) under the task on student sheets.
    pub show_source_on_student_sheet: bool,
    /// Body font size in points (10–13).
    pub font_size_pt: u8,
    pub school_name: String,
    pub teacher_name: String,
    /// For `HeaderField::Time`; 0 = blank line.
    pub time_minutes: u16,
    /// Page footer `1. oldal / 2`.
    pub page_numbers: bool,
}

impl Default for DocTypePrefs {
    fn default() -> Self {
        Self {
            header_fields: vec![HeaderField::Name, HeaderField::Class, HeaderField::Date],
            default_answer: AnswerSpace::None,
            two_columns: false,
        }
    }
}

impl Default for PrintPrefs {
    fn default() -> Self {
        Self {
            temazaro: DocTypePrefs {
                header_fields: vec![
                    HeaderField::Name,
                    HeaderField::Class,
                    HeaderField::Date,
                    HeaderField::Group,
                    HeaderField::Score,
                    HeaderField::Grade,
                ],
                default_answer: AnswerSpace::Lines { count: 6 },
                two_columns: false,
            },
            gyakorlo: DocTypePrefs {
                header_fields: vec![HeaderField::Date, HeaderField::TotalPoints],
                default_answer: AnswerSpace::None,
                two_columns: false,
            },
            number_style: TaskNumberStyle::Feladat,
            points_placement: PointsPlacement::Right,
            show_source_on_student_sheet: false,
            font_size_pt: 11,
            school_name: String::new(),
            teacher_name: String::new(),
            time_minutes: 45,
            page_numbers: true,
        }
    }
}

#[cfg(test)]
mod group_label_tests {
    use super::group_label;

    #[test]
    fn labels() {
        assert_eq!(group_label(0, 1), None);
        assert_eq!(group_label(0, 2).as_deref(), Some("A"));
        assert_eq!(group_label(4, 5).as_deref(), Some("E"));
        assert_eq!(group_label(25, 30).as_deref(), Some("Z"));
        assert_eq!(group_label(26, 30).as_deref(), Some("AA"));
    }
}
