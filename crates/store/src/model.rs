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
// The parametric spec is larger than an asset reference; figures live in short per-task lists, so boxing would only
// complicate every constructor.
#[allow(clippy::large_enum_variant)]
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
    /// Official scoring guide (javítási-értékelési útmutató, ADR-020); authoritative for rendering when present.
    #[serde(default)]
    #[ts(optional)]
    pub scoring_guide: Option<ScoringGuide>,
    /// Where the solution comes from (`None` = unknown / legacy).
    #[serde(default)]
    #[ts(optional)]
    pub solution_origin: Option<SolutionOrigin>,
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
    /// Official scoring guide (ADR-020).
    #[serde(default)]
    #[ts(optional)]
    pub scoring_guide: Option<ScoringGuide>,
    #[serde(default)]
    #[ts(optional)]
    pub solution_origin: Option<SolutionOrigin>,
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
    /// The problem carries the official scoring guide (badge "Hivatalos megoldás").
    #[serde(default)]
    pub has_official_solution: bool,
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

/// The editable content of a worksheet.
///
/// Deserialization migrates legacy documents (before 2026-11-30: `group_a` / `group_b`) into [`Self::groups`] and
/// guarantees at least one (possibly empty) version.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct WorksheetDoc {
    /// Topic subtitle (Gyakorló feladatsor) / optional line under the title.
    pub subtitle: String,
    /// Free date text, e.g. `2026. december 3.` (empty = blank line on témazáró).
    pub date: String,
    /// Legacy header switches; superseded by [`Self::header_fields`] (kept for older documents, not used by export).
    pub header: HeaderFlags,
    pub layout: LayoutOptions,
    /// **Versions (csoportok)** — the only source of truth for the sheet's tasks (2026-11-30). One version at first,
    /// shown without a letter; as soon as there are ≥ 2 they are labelled A, B, C… by position ([`group_label`]).
    /// Each version is either blank (teacher adds problems) or generated from another version (items carry `pair_id`).
    pub groups: Vec<SheetGroup>,
    /// Ordered header fields actually printed on this sheet (initialized from [`PrintPrefs`] for the doc type).
    /// Empty = use the doc type's defaults from the print preferences.
    pub header_fields: Vec<HeaderField>,
    /// Answer space for items without their own setting (`None` = the doc type's default from the print preferences).
    pub default_answer: Option<AnswerSpace>,
    /// Optional grading table under the solution sheet (Phase 4 fills thresholds).
    pub grading_footer: bool,
}

impl Default for WorksheetDoc {
    /// A new sheet: one empty, unlabelled version.
    fn default() -> Self {
        Self {
            subtitle: String::new(),
            date: String::new(),
            header: HeaderFlags::default(),
            layout: LayoutOptions::default(),
            groups: vec![SheetGroup::new()],
            header_fields: Vec::new(),
            default_answer: None,
            grading_footer: false,
        }
    }
}

impl WorksheetDoc {
    /// Items of version `index` (empty slice when out of range).
    pub fn group_items(&self, index: usize) -> &[SheetItem] {
        self.groups.get(index).map_or(&[], |g| g.items.as_slice())
    }

    /// Items of the first version (what lists/summaries count).
    pub fn first_items(&self) -> &[SheetItem] {
        self.group_items(0)
    }
}

/// Wire shape accepted on input: the current fields plus the legacy `group_a` / `group_b` lists.
#[derive(Deserialize, Default)]
#[serde(default)]
struct WorksheetDocWire {
    subtitle: String,
    date: String,
    header: HeaderFlags,
    layout: LegacyLayout,
    groups: Vec<SheetGroup>,
    header_fields: Vec<HeaderField>,
    default_answer: Option<AnswerSpace>,
    grading_footer: bool,
    group_a: Option<Vec<SheetItem>>,
    group_b: Option<Vec<SheetItem>>,
}

/// [`LayoutOptions`] plus the legacy `answer_lines` switch.
#[derive(Deserialize, Default)]
#[serde(default)]
struct LegacyLayout {
    answer_lines: Option<bool>,
    two_columns: bool,
}

/// Legacy answer-line count used when migrating `layout.answer_lines = true` documents.
pub const LEGACY_ANSWER_LINES: u8 = 4;

/// Stable ids given to migrated legacy versions (ids are only unique within a worksheet).
pub const LEGACY_GROUP_A_ID: &str = "legacy-group-a";
pub const LEGACY_GROUP_B_ID: &str = "legacy-group-b";

impl From<WorksheetDocWire> for WorksheetDoc {
    fn from(w: WorksheetDocWire) -> Self {
        let legacy = w.group_a.is_some() || w.group_b.is_some();
        let mut groups = w.groups;
        let mut header_fields = w.header_fields;
        let mut default_answer = w.default_answer;
        if legacy && groups.is_empty() {
            let a = w.group_a.unwrap_or_default();
            let b = w.group_b.unwrap_or_default();
            groups.push(SheetGroup {
                id: LEGACY_GROUP_A_ID.into(),
                items: a,
                generated_from: None,
            });
            if !b.is_empty() {
                groups.push(SheetGroup {
                    id: LEGACY_GROUP_B_ID.into(),
                    items: b,
                    generated_from: Some(LEGACY_GROUP_A_ID.into()),
                });
            }
            // The old header switches become an explicit field list when the teacher had changed them.
            if header_fields.is_empty() && w.header != HeaderFlags::default() {
                let h = w.header;
                for (on, f) in [
                    (h.name, HeaderField::Name),
                    (h.class, HeaderField::Class),
                    (h.date, HeaderField::Date),
                    (h.group, HeaderField::Group),
                ] {
                    if on {
                        header_fields.push(f);
                    }
                }
            }
            // The old global dotted-lines switch keeps its look; without it the sheet had no answer space.
            if default_answer.is_none() {
                default_answer = Some(if w.layout.answer_lines == Some(true) {
                    AnswerSpace::Lines {
                        count: LEGACY_ANSWER_LINES,
                    }
                } else {
                    AnswerSpace::None
                });
            }
        }
        if groups.is_empty() {
            groups.push(SheetGroup::new());
        }
        WorksheetDoc {
            subtitle: w.subtitle,
            date: w.date,
            header: w.header,
            layout: LayoutOptions {
                two_columns: w.layout.two_columns,
            },
            groups,
            header_fields,
            default_answer,
            grading_footer: w.grading_footer,
        }
    }
}

impl<'de> Deserialize<'de> for WorksheetDoc {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        WorksheetDocWire::deserialize(d).map(Into::into)
    }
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
    /// Snapshot of the problem's official scoring guide (ADR-020); never copied into generated variants.
    #[serde(default)]
    #[ts(optional)]
    pub scoring_guide: Option<ScoringGuide>,
    #[serde(default)]
    #[ts(optional)]
    pub solution_origin: Option<SolutionOrigin>,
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
    /// The sheet has ≥ 2 versions (kept name for compatibility).
    pub has_group_b: bool,
    /// Number of versions (csoportok) on the sheet.
    #[serde(default)]
    pub group_count: u32,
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

impl SheetGroup {
    /// A new empty version with a fresh id.
    pub fn new() -> Self {
        Self {
            id: uuid::Uuid::now_v7().to_string(),
            items: Vec::new(),
            generated_from: None,
        }
    }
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

// ------------------------------------------------------------------ official scoring guide (ADR-020)

/// Where a problem's / item's solution comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SolutionOrigin {
    /// Imported from the Oktatási Hivatal's javítási-értékelési útmutató.
    Official,
    /// Written by the AI (Modellmegoldás, variants).
    Ai,
    /// Written or edited by the teacher.
    Teacher,
}

impl SolutionOrigin {
    pub fn code(self) -> &'static str {
        match self {
            SolutionOrigin::Official => "official",
            SolutionOrigin::Ai => "ai",
            SolutionOrigin::Teacher => "teacher",
        }
    }
}

/// The official scoring guide of one task (javítási-értékelési útmutató).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct ScoringGuide {
    /// One entry per sub-part (`a)`, `b)` …) or a single unlabelled part.
    pub parts: Vec<GuidePart>,
    /// Task-level remarks (Markdown-math) printed after all parts.
    pub notes_md: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct GuidePart {
    /// `a)`, `b)` … (`None` for a task without sub-parts).
    pub label: Option<String>,
    /// The official solution, or several alternatives (`első megoldás`, `második megoldás` …).
    pub solutions: Vec<GuideSolution>,
    /// `Összesen: N pont`.
    pub total_points: u32,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct GuideSolution {
    /// `első megoldás` … (`None` when the part has a single solution).
    pub title: Option<String>,
    pub rows: Vec<GuideRow>,
    /// `Megjegyzés: …` paragraphs after the table (Markdown-math, without the `Megjegyzés:` prefix).
    pub remarks_md: Vec<String>,
}

/// One row of the official point table.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct GuideRow {
    /// The step (Markdown-math; may contain `![…](asset:<figure id>)`).
    pub content_md: String,
    /// Points this row is worth (sum of `1-1 pont` items); `None` when the row carries no points.
    pub points: Option<u32>,
    /// Verbatim points cell: `2 pont`, `1-1 pont`, `1 pont*`.
    pub points_text: String,
    /// The italic note column (Markdown-math).
    pub note_md: Option<String>,
    /// A double rule above this row: a new *gondolati egység* starts here.
    pub unit_break: bool,
}

impl ScoringGuide {
    /// Sum of the parts' totals.
    pub fn total_points(&self) -> u32 {
        self.parts.iter().map(|p| p.total_points).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.parts.iter().all(|p| p.solutions.iter().all(|s| s.rows.is_empty()))
    }

    /// Every Markdown-math string of the guide, mutably (normalization, asset rewriting).
    pub fn for_each_md_mut(&mut self, mut f: impl FnMut(&mut String)) {
        for n in &mut self.notes_md {
            f(n);
        }
        for p in &mut self.parts {
            for s in &mut p.solutions {
                for r in &mut s.rows {
                    f(&mut r.content_md);
                    if let Some(n) = r.note_md.as_mut() {
                        f(n);
                    }
                }
                for m in &mut s.remarks_md {
                    f(m);
                }
            }
        }
    }

    /// Every Markdown-math string of the guide.
    pub fn md_strings(&self) -> Vec<&str> {
        let mut out: Vec<&str> = self.notes_md.iter().map(String::as_str).collect();
        for p in &self.parts {
            for s in &p.solutions {
                for r in &s.rows {
                    out.push(&r.content_md);
                    if let Some(n) = &r.note_md {
                        out.push(n);
                    }
                }
                out.extend(s.remarks_md.iter().map(String::as_str));
            }
        }
        out
    }

    /// A readable flattened Markdown-math version (stored as `solution_doc` for search and older views).
    pub fn to_markdown_math(&self) -> String {
        let mut out: Vec<String> = Vec::new();
        for p in &self.parts {
            let mut head = String::new();
            if let Some(l) = &p.label {
                head.push_str(&format!("**{l}**"));
            }
            for (i, s) in p.solutions.iter().enumerate() {
                let mut h = head.clone();
                if let Some(t) = &s.title {
                    if !h.is_empty() {
                        h.push(' ');
                    }
                    h.push_str(&format!("*{t}*"));
                }
                if !h.is_empty() && (i == 0 || s.title.is_some()) {
                    out.push(h);
                }
                for r in &s.rows {
                    let mut line = r.content_md.trim().to_string();
                    if !r.points_text.trim().is_empty() {
                        line.push_str(&format!(" ({})", r.points_text.trim()));
                    }
                    if let Some(n) = r.note_md.as_deref().map(str::trim).filter(|n| !n.is_empty()) {
                        line.push_str(&format!(" – *{n}*"));
                    }
                    if !line.trim().is_empty() {
                        out.push(line);
                    }
                }
                for m in &s.remarks_md {
                    out.push(format!("*Megjegyzés:* {}", m.trim()));
                }
            }
            if p.total_points > 0 {
                out.push(format!("Összesen: {} pont", p.total_points));
            }
        }
        for n in &self.notes_md {
            out.push(format!("*Megjegyzés:* {}", n.trim()));
        }
        out.join("\n\n")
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

#[cfg(test)]
mod versions_tests {
    use serde_json::json;

    use super::*;

    fn item(id: &str) -> Value {
        json!({
            "id": id, "origin_problem_id": null, "points": 3,
            "content_doc": {"type": "doc", "content": []}, "solution_doc": null, "diagrams": [],
            "meta": {"evfolyam": 10, "szint": "kozepszint", "temakor_fo": "geometria", "temakor_al": null,
                     "nehezseg": 2, "source_label": null},
            "pair_id": null, "verification": null
        })
    }

    #[test]
    fn legacy_document_migrates_to_versions_and_round_trips() {
        let legacy = json!({
            "subtitle": "x", "date": "",
            "header": {"name": true, "class": false, "date": true, "group": true},
            "layout": {"answer_lines": true, "two_columns": true},
            "group_a": [item("a1"), item("a2")],
            "group_b": [item("b1")],
            "grading_footer": false
        });
        let doc: WorksheetDoc = serde_json::from_value(legacy).unwrap();
        assert_eq!(doc.groups.len(), 2);
        assert_eq!(doc.groups[0].id, LEGACY_GROUP_A_ID);
        assert_eq!(doc.groups[0].items.len(), 2);
        assert_eq!(doc.groups[0].generated_from, None);
        assert_eq!(doc.groups[1].items[0].id, "b1");
        assert_eq!(doc.groups[1].generated_from.as_deref(), Some(LEGACY_GROUP_A_ID));
        assert!(doc.layout.two_columns);
        assert_eq!(
            doc.default_answer,
            Some(AnswerSpace::Lines {
                count: LEGACY_ANSWER_LINES
            })
        );
        assert_eq!(
            doc.header_fields,
            vec![HeaderField::Name, HeaderField::Date, HeaderField::Group]
        );

        // The new shape has no legacy keys and reads back identically.
        let v = serde_json::to_value(&doc).unwrap();
        assert!(v.get("group_a").is_none() && v.get("group_b").is_none());
        assert!(v["layout"].get("answer_lines").is_none());
        let again: WorksheetDoc = serde_json::from_value(v).unwrap();
        assert_eq!(again, doc);
    }

    #[test]
    fn legacy_without_b_and_without_lines() {
        let doc: WorksheetDoc =
            serde_json::from_value(json!({"group_a": [item("a1")], "group_b": []})).unwrap();
        assert_eq!(doc.groups.len(), 1);
        assert_eq!(doc.default_answer, Some(AnswerSpace::None));
        assert!(doc.header_fields.is_empty());
    }

    #[test]
    fn new_and_empty_documents_have_one_unlabelled_version() {
        let doc: WorksheetDoc = serde_json::from_value(json!({})).unwrap();
        assert_eq!(doc.groups.len(), 1);
        assert!(doc.groups[0].items.is_empty());
        assert!(!doc.groups[0].id.is_empty());
        assert_eq!(doc.default_answer, None);
        assert_eq!(WorksheetDoc::default().groups.len(), 1);
        assert_eq!(group_label(0, doc.groups.len()), None);
    }
}
