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

/// Which paper of a session (ADR-024 §1): the main paper, the foreign-language (*idegen nyelvű*) paper, a
/// *pótló* paper, or a sample paper (*mintafeladatsor*).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ExamVariant {
    #[default]
    Fo,
    Id,
    Potlo,
    Minta,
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
    /// Which paper of the session (ADR-024 §1); `None` = the main paper of a pre-v5 source.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub exam_variant: Option<ExamVariant>,
    /// ISO day of the paper, where known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub exam_date: Option<String>,
    /// Sample paper number, or the order of same-session main papers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub exam_variant_no: Option<u8>,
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
    /// The érettségi paper this problem cites when its source is another one (ADR-024 §2), e.g.
    /// `erettsegi-2005-majus-kozep-0528`; with `exam_number` it is the exam key of duplicate detection.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub exam_paper: Option<String>,
    /// Set when this problem was merged into a fuller duplicate (ADR-024 §5); it is then hidden from the bank.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub merged_into: Option<i32>,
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
    /// Topic tree nodes the problem sits under (ADR-025), primary first; its name is `temakor_al`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<crate::topics::TopicRef>>", optional)]
    pub topics: Vec<crate::topics::TopicRef>,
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
    /// The érettségi paper this problem cites when its source is another one (ADR-024 §2), e.g.
    /// `erettsegi-2005-majus-kozep-0528`; with `exam_number` it is the exam key of duplicate detection. On update,
    /// omitted keeps the stored link and `""` removes it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub exam_paper: Option<String>,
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
    /// Topic tree nodes, primary first (ADR-025). Must belong to `temakor_fo`'s branch. Takes precedence over
    /// `topic_path`; when both are absent the primary node follows `temakor_al` (found or created).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub topic_ids: Option<Vec<i32>>,
    /// A path of topic names below the branch root (an imported heading path or a pack `topic_path`), resolved
    /// against the tree with the anchor rules of ADR-025 §2; missing nodes are created.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub topic_path: Option<Vec<String>>,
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
    /// Topic tree node (ADR-025); its whole subtree matches.
    #[ts(optional)]
    pub topic_id: Option<i32>,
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

pub use crate::doctypes::{
    CellStyle, DocType, DocTypeDef, HAlign, HeaderCell, HeaderCellKind, HeaderLayout, HeaderRow,
    TitleOptions, TitleSize, builtin_doc_types, default_file_code, normalize_doc_types, sanitize_file_code,
};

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
    /// Legacy header switches; superseded by [`Self::header_layout`] (kept for older documents, not used by export).
    pub header: HeaderFlags,
    pub layout: LayoutOptions,
    /// **Versions (csoportok)** — the only source of truth for the sheet's tasks (2026-11-30). One version at first,
    /// shown without a letter; as soon as there are ≥ 2 they are labelled A, B, C… by position ([`group_label`]).
    /// Each version is either blank (teacher adds problems) or generated from another version (items carry `pair_id`).
    pub groups: Vec<SheetGroup>,
    /// This sheet's own header ("csak ennél a lapnál", ADR-018); `None` = the document type's layout.
    /// Legacy per-sheet `header_fields` lists are converted into this on read.
    pub header_layout: Option<HeaderLayout>,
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
            header_layout: None,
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
    header_layout: Option<HeaderLayout>,
    /// Legacy (before ADR-018): ordered field list of this sheet.
    header_fields: Vec<HeaderField>,
    /// Unknown kind (a newer version) → no sheet default instead of a load failure.
    #[serde(deserialize_with = "lenient_answer")]
    default_answer: Option<AnswerSpace>,
    grading_footer: bool,
    group_a: Option<Vec<SheetItem>>,
    group_b: Option<Vec<SheetItem>>,
}

fn lenient_answer<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<AnswerSpace>, D::Error> {
    let v = Option::<Value>::deserialize(d)?;
    Ok(v.and_then(|v| serde_json::from_value(v).ok()))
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
        // A legacy field list was only stored when the teacher changed this sheet's header: it becomes the sheet's
        // own layout (ADR-018).
        let header_layout = w.header_layout.or_else(|| {
            (!header_fields.is_empty()).then(|| HeaderLayout::from_legacy_fields(&header_fields))
        });
        WorksheetDoc {
            subtitle: w.subtitle,
            date: w.date,
            header: w.header,
            layout: LayoutOptions {
                two_columns: w.layout.two_columns,
            },
            groups,
            header_layout,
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
///
/// Deserialization accepts the legacy single `answer` field (before ADR-019) and turns it into [`Self::answers`].
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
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
    /// Student answer spaces of this task, keyed to its sub-parts (ADR-019). `None` = the sheet default (one space
    /// at the end of the task); `Some(vec![])` = explicitly nothing.
    pub answers: Option<Vec<AnswerBlock>>,
    /// Snapshot of the problem's official scoring guide (ADR-020); never copied into generated variants.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub scoring_guide: Option<ScoringGuide>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub solution_origin: Option<SolutionOrigin>,
    /// Answer spaces dropped on load because this version does not know their kind (ADR-027 §5); the editor shows a
    /// notice. Never written back.
    #[serde(skip_serializing)]
    #[ts(optional)]
    pub unreadable_answers: Option<u32>,
}

/// One answer space of a task (ADR-019): under sub-part `part` (`0` = `a)`, `1` = `b)`, …) or, with `part = None`,
/// after the whole task. A task has at most one block per slot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AnswerBlock {
    pub part: Option<u8>,
    pub space: AnswerSpace,
}

impl SheetItem {
    /// The task's own answer blocks (`None` = it follows the sheet default).
    pub fn answer_blocks(&self) -> Option<&[AnswerBlock]> {
        self.answers.as_deref()
    }

    /// Sets one answer space after the whole task (`None` = follow the sheet default again).
    pub fn set_single_answer(&mut self, space: Option<AnswerSpace>) {
        self.answers = space.map(|space| vec![AnswerBlock { part: None, space }]);
    }
}

/// Wire shape of [`SheetItem`]: the current fields plus the legacy single `answer`.
#[derive(Deserialize)]
struct SheetItemWire {
    id: String,
    origin_problem_id: Option<i32>,
    points: Option<u32>,
    content_doc: Value,
    solution_doc: Option<Value>,
    diagrams: Vec<Figure>,
    meta: ItemMeta,
    pair_id: Option<String>,
    verification: Option<ItemVerification>,
    /// Read block by block: a kind this version does not know (a sheet saved by a newer version) is dropped and
    /// counted instead of failing the whole sheet (ADR-027 §5).
    #[serde(default)]
    answers: Option<Vec<Value>>,
    #[serde(default)]
    answer: Option<Value>,
    #[serde(default)]
    scoring_guide: Option<ScoringGuide>,
    #[serde(default)]
    solution_origin: Option<SolutionOrigin>,
}

impl From<SheetItemWire> for SheetItem {
    fn from(w: SheetItemWire) -> Self {
        let mut dropped = 0u32;
        let answers = match (w.answers, w.answer) {
            (Some(list), _) => Some(
                list.into_iter()
                    .filter_map(|v| {
                        let b = serde_json::from_value::<AnswerBlock>(v).ok();
                        dropped += u32::from(b.is_none());
                        b
                    })
                    .collect(),
            ),
            (None, Some(v)) => match serde_json::from_value::<AnswerSpace>(v) {
                Ok(space) => Some(vec![AnswerBlock { part: None, space }]),
                Err(_) => {
                    dropped += 1;
                    None
                }
            },
            (None, None) => None,
        };
        SheetItem {
            id: w.id,
            origin_problem_id: w.origin_problem_id,
            points: w.points,
            content_doc: w.content_doc,
            solution_doc: w.solution_doc,
            diagrams: w.diagrams,
            meta: w.meta,
            pair_id: w.pair_id,
            verification: w.verification,
            answers,
            scoring_guide: w.scoring_guide,
            solution_origin: w.solution_origin,
            unreadable_answers: (dropped > 0).then_some(dropped),
        }
    }
}

impl<'de> Deserialize<'de> for SheetItem {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        SheetItemWire::deserialize(d).map(Into::into)
    }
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
    /// Rövid válasz: one line `Válasz: …………` with an optional unit after it (e.g. `cm²`). `label` replaces
    /// `Válasz:` (e.g. `B =`); `boxed` frames it like the érettségi result boxes (ADR-019).
    ShortAnswer {
        unit: Option<String>,
        #[serde(default)]
        label: Option<String>,
        #[serde(default)]
        boxed: bool,
    },
    /// Betűjel (ADR-027): "A helyes válasz betűjele:" and an érettségi box. `label` replaces the text; `key` is the
    /// correct letter, printed in the box on the solution sheet.
    Choice {
        #[serde(default)]
        label: Option<String>,
        #[serde(default)]
        key: Option<String>,
    },
    /// Igaz/Hamis (ADR-027): an I/H row for statements A, B, C, … (`count` of them; the student circles one).
    /// `key[i]` = statement `i` is true.
    TrueFalse {
        count: u8,
        #[serde(default)]
        key: Option<Vec<bool>>,
    },
    /// Kitöltendő táblázat (ADR-027): given cells print their value, blank cells are left empty to write into (their
    /// `key` fills them on the solution sheet). Values are math (canonical LaTeX). At most 12 × 12.
    Table {
        #[serde(default)]
        header_row: bool,
        #[serde(default)]
        header_col: bool,
        cells: Vec<Vec<AnswerCell>>,
    },
    /// Doboz-ábra sablon (ADR-027, ADR-022): the row minimum / alsó kvartilis / medián / felső kvartilis / maximum
    /// and a scaled axis from `min` to `max` (ticks every `step`). `key` = the five values; the solution sheet fills
    /// the row and draws the box.
    BoxPlotTemplate {
        min: f64,
        max: f64,
        step: f64,
        #[serde(default)]
        key: Option<Vec<f64>>,
    },
    /// Ábra mint munkaterület (ADR-027): any diagram printed blank (empty Venn, axis only, vertices only, …); the
    /// solution sheet prints `solution_spec` instead. `width_mm` = print width (default: the diagram's own).
    Figure {
        spec: Box<hm_diagrams::DiagramSpec>,
        #[serde(default)]
        solution_spec: Option<Box<hm_diagrams::DiagramSpec>>,
        #[serde(default)]
        width_mm: Option<u16>,
    },
}

/// One cell of an [`AnswerSpace::Table`]: `given` = printed on the student sheet; otherwise blank, with `key` for
/// the solution sheet.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AnswerCell {
    #[serde(default)]
    pub given: Option<String>,
    #[serde(default)]
    pub key: Option<String>,
}

impl AnswerSpace {
    /// Structured spaces (ADR-027) print their filled version on the solution sheet when a key exists.
    pub fn has_key(&self) -> bool {
        match self {
            AnswerSpace::Choice { key, .. } => key.as_deref().is_some_and(|k| !k.trim().is_empty()),
            AnswerSpace::TrueFalse { key, .. } => key.as_ref().is_some_and(|k| !k.is_empty()),
            AnswerSpace::Table { cells, .. } => cells
                .iter()
                .flatten()
                .any(|c| c.given.is_none() && c.key.as_deref().is_some_and(|k| !k.trim().is_empty())),
            AnswerSpace::BoxPlotTemplate { key, .. } => key.as_ref().is_some_and(|k| k.len() == 5),
            AnswerSpace::Figure { solution_spec, .. } => solution_spec.is_some(),
            _ => false,
        }
    }
}

/// A field of the sheet header — legacy (before ADR-018), only read to migrate old documents and preferences.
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

/// Legacy (before ADR-018) per document type defaults, only read to migrate old preferences.
#[derive(Deserialize, Default)]
#[serde(default)]
struct LegacyDocTypePrefs {
    header_fields: Vec<HeaderField>,
    /// Unknown kind (a newer version) → no sheet default instead of a load failure.
    #[serde(deserialize_with = "lenient_answer")]
    default_answer: Option<AnswerSpace>,
    two_columns: bool,
}

/// Teacher's "set once, keep forever" print preferences (stored in `settings` under `print.prefs`).
///
/// Deserialization migrates the pre-ADR-018 shape (`temazaro` / `gyakorlo` objects) into [`Self::doc_types`] and
/// always yields a tidy list containing every built-in type ([`normalize_doc_types`]).
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct PrintPrefs {
    /// Document types in picker order; the first one is the fallback for unknown ids (ADR-018).
    pub doc_types: Vec<DocTypeDef>,
    pub number_style: TaskNumberStyle,
    pub points_placement: PointsPlacement,
    /// Print the source label (e.g. `Sokszínű 10. • 145/8`) under the task on student sheets.
    pub show_source_on_student_sheet: bool,
    /// Body font size in points (10–13).
    pub font_size_pt: u8,
    pub school_name: String,
    pub teacher_name: String,
    /// For time cells without fixed text; 0 = blank line.
    pub time_minutes: u16,
    /// Page footer `1. oldal / 2`.
    pub page_numbers: bool,
    /// Hide the answer space preview on screen while editing a task (default `true`).
    pub hide_answer_while_editing: bool,
    /// Show shortened original statements on the Modellmegoldás tab and exports (default `false` = full statement).
    pub compact_solution_statements: bool,
}

impl Default for PrintPrefs {
    fn default() -> Self {
        Self {
            doc_types: builtin_doc_types(),
            number_style: TaskNumberStyle::Feladat,
            points_placement: PointsPlacement::Right,
            show_source_on_student_sheet: false,
            font_size_pt: 11,
            school_name: String::new(),
            teacher_name: String::new(),
            time_minutes: 45,
            page_numbers: true,
            hide_answer_while_editing: true,
            compact_solution_statements: false,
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
        self.parts
            .iter()
            .all(|p| p.solutions.iter().all(|s| s.rows.is_empty()))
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

impl PrintPrefs {
    /// The definition of `id`; an unknown id resolves to the first type (ADR-018).
    pub fn doc_type(&self, id: &DocType) -> std::borrow::Cow<'_, DocTypeDef> {
        use std::borrow::Cow;
        match self
            .doc_types
            .iter()
            .find(|d| &d.id == id)
            .or_else(|| self.doc_types.first())
        {
            Some(d) => Cow::Borrowed(d),
            None => Cow::Owned(
                DocTypeDef::builtin(id)
                    .unwrap_or_else(|| builtin_doc_types().into_iter().next().unwrap_or_default()),
            ),
        }
    }

    /// Mutable definition of `id` (`None` when the id is not in the list).
    pub fn doc_type_mut(&mut self, id: &DocType) -> Option<&mut DocTypeDef> {
        self.doc_types.iter_mut().find(|d| &d.id == id)
    }
}

#[derive(Deserialize)]
#[serde(default)]
struct PrintPrefsWire {
    doc_types: Vec<DocTypeDef>,
    temazaro: Option<LegacyDocTypePrefs>,
    gyakorlo: Option<LegacyDocTypePrefs>,
    number_style: TaskNumberStyle,
    points_placement: PointsPlacement,
    show_source_on_student_sheet: bool,
    font_size_pt: u8,
    school_name: String,
    teacher_name: String,
    time_minutes: u16,
    page_numbers: bool,
    hide_answer_while_editing: bool,
    compact_solution_statements: bool,
}

impl Default for PrintPrefsWire {
    fn default() -> Self {
        let d = PrintPrefs::default();
        Self {
            doc_types: Vec::new(),
            temazaro: None,
            gyakorlo: None,
            number_style: d.number_style,
            points_placement: d.points_placement,
            show_source_on_student_sheet: d.show_source_on_student_sheet,
            font_size_pt: d.font_size_pt,
            school_name: d.school_name,
            teacher_name: d.teacher_name,
            time_minutes: d.time_minutes,
            page_numbers: d.page_numbers,
            hide_answer_while_editing: d.hide_answer_while_editing,
            compact_solution_statements: d.compact_solution_statements,
        }
    }
}

/// Default header field lists before ADR-018 (a list equal to these takes the new built-in layout).
const LEGACY_TEMAZARO_FIELDS: [HeaderField; 6] = [
    HeaderField::Name,
    HeaderField::Class,
    HeaderField::Date,
    HeaderField::Group,
    HeaderField::Score,
    HeaderField::Grade,
];
const LEGACY_GYAKORLO_FIELDS: [HeaderField; 2] = [HeaderField::Date, HeaderField::TotalPoints];

impl From<PrintPrefsWire> for PrintPrefs {
    fn from(w: PrintPrefsWire) -> Self {
        let mut doc_types = w.doc_types;
        if doc_types.is_empty() {
            doc_types = builtin_doc_types();
            for (id, legacy, default_fields) in [
                (DocType::TEMAZARO, w.temazaro, &LEGACY_TEMAZARO_FIELDS[..]),
                (DocType::GYAKORLO, w.gyakorlo, &LEGACY_GYAKORLO_FIELDS[..]),
            ] {
                let (Some(legacy), Some(def)) = (legacy, doc_types.iter_mut().find(|d| d.id == id)) else {
                    continue;
                };
                if !legacy.header_fields.is_empty() && legacy.header_fields != default_fields {
                    def.header = HeaderLayout::from_legacy_fields(&legacy.header_fields);
                }
                if let Some(a) = legacy.default_answer {
                    def.default_answer = a;
                }
                def.two_columns = legacy.two_columns;
            }
        }
        normalize_doc_types(&mut doc_types);
        PrintPrefs {
            doc_types,
            number_style: w.number_style,
            points_placement: w.points_placement,
            show_source_on_student_sheet: w.show_source_on_student_sheet,
            font_size_pt: w.font_size_pt,
            school_name: w.school_name,
            teacher_name: w.teacher_name,
            time_minutes: w.time_minutes,
            page_numbers: w.page_numbers,
            hide_answer_while_editing: w.hide_answer_while_editing,
            compact_solution_statements: w.compact_solution_statements,
        }
    }
}

impl<'de> Deserialize<'de> for PrintPrefs {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        PrintPrefsWire::deserialize(d).map(Into::into)
    }
}

#[cfg(test)]
mod print_prefs_tests {
    #![allow(clippy::unwrap_used)]
    use serde_json::json;

    use super::*;

    #[test]
    fn old_prefs_shape_migrates_to_doc_types() {
        let old = json!({
            "temazaro": {"header_fields": ["name","class","date","group","score","grade"],
                         "default_answer": {"kind": "grid", "height_mm": 30}, "two_columns": false},
            "gyakorlo": {"header_fields": ["teacher", "name"], "default_answer": {"kind": "none"}, "two_columns": true},
            "number_style": "paren", "points_placement": "score_box", "show_source_on_student_sheet": true,
            "font_size_pt": 12, "school_name": "Kossuth", "teacher_name": "Kovács Éva", "time_minutes": 40,
            "page_numbers": false
        });
        let p: PrintPrefs = serde_json::from_value(old).unwrap();
        let ids: Vec<&str> = p.doc_types.iter().map(|d| d.id.as_str()).collect();
        assert_eq!(ids, ["temazaro", "gyakorlo", "ropdolgozat"]);
        let tz = p.doc_type(&DocType::TEMAZARO);
        // The untouched default list takes the new built-in layout, the answer space is kept.
        assert_eq!(tz.header, DocTypeDef::builtin(&DocType::TEMAZARO).unwrap().header);
        assert_eq!(tz.default_answer, AnswerSpace::Grid { height_mm: 30 });
        let gy = p.doc_type(&DocType::GYAKORLO);
        assert!(gy.two_columns);
        let kinds: Vec<_> = gy.header.rows[0].cells.iter().map(|c| c.kind).collect();
        assert_eq!(kinds, [HeaderCellKind::Teacher, HeaderCellKind::Name]);
        assert_eq!(p.number_style, TaskNumberStyle::Paren);
        assert_eq!(p.teacher_name, "Kovács Éva");
        assert!(!p.page_numbers);

        // The new shape round-trips without legacy keys.
        let v = serde_json::to_value(&p).unwrap();
        assert!(v.get("temazaro").is_none());
        let again: PrintPrefs = serde_json::from_value(v).unwrap();
        assert_eq!(again, p);
        // Empty / unknown input gives the defaults.
        assert_eq!(
            serde_json::from_value::<PrintPrefs>(json!({})).unwrap(),
            PrintPrefs::default()
        );
    }

    #[test]
    fn unknown_type_resolves_to_the_first() {
        let mut p = PrintPrefs::default();
        p.doc_types.rotate_left(1);
        assert_eq!(p.doc_type(&DocType::new("torolt-ab12")).id, DocType::GYAKORLO);
        assert_eq!(p.doc_type(&DocType::ROPDOLGOZAT).id, DocType::ROPDOLGOZAT);
        p.doc_types.clear();
        assert_eq!(p.doc_type(&DocType::new("x")).id, DocType::TEMAZARO);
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
    fn unknown_answer_kinds_are_dropped_not_fatal() {
        let mut v = item("a1");
        v["answers"] = json!([
            {"part": 0, "space": {"kind": "lines", "count": 3}},
            {"part": 1, "space": {"kind": "hologram", "depth": 7}},
            {"part": null, "space": {"kind": "choice", "label": null, "key": "B"}}
        ]);
        let it: SheetItem = serde_json::from_value(v).unwrap();
        assert_eq!(it.answers.as_ref().map(Vec::len), Some(2));
        assert_eq!(it.unreadable_answers, Some(1));
        // The count is a load-time notice only: never written back.
        assert!(
            serde_json::to_value(&it)
                .unwrap()
                .get("unreadable_answers")
                .is_none()
        );
        let doc: WorksheetDoc = serde_json::from_value(json!({
            "groups": [{"id": "g", "items": [item("a2")]}],
            "default_answer": {"kind": "hologram"}
        }))
        .unwrap();
        assert_eq!(doc.default_answer, None);
        assert_eq!(doc.groups[0].items[0].unreadable_answers, None);
    }

    #[test]
    fn structured_answer_spaces_round_trip_and_know_their_key() {
        let spaces = json!([
            {"kind": "choice", "label": null, "key": "C"},
            {"kind": "true_false", "count": 3, "key": [true, false, true]},
            {"kind": "table", "header_row": true, "header_col": false, "cells": [
                [{"given": "a", "key": null}, {"given": "b", "key": null}],
                [{"given": "3", "key": null}, {"given": null, "key": "4"}]]},
            {"kind": "box_plot_template", "min": 0.0, "max": 10.0, "step": 1.0, "key": [1.0, 3.0, 5.0, 7.0, 9.0]},
            {"kind": "true_false", "count": 2, "key": null}
        ]);
        let parsed: Vec<AnswerSpace> = serde_json::from_value(spaces.clone()).unwrap();
        assert_eq!(serde_json::to_value(&parsed).unwrap(), spaces);
        assert_eq!(
            parsed.iter().map(AnswerSpace::has_key).collect::<Vec<_>>(),
            [true, true, true, true, false]
        );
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
        let layout = doc
            .header_layout
            .clone()
            .expect("legacy flags become the sheet's own header");
        let kinds: Vec<HeaderCellKind> = layout
            .rows
            .iter()
            .flat_map(|r| r.cells.iter().map(|c| c.kind))
            .collect();
        assert_eq!(
            kinds,
            vec![HeaderCellKind::Name, HeaderCellKind::Date, HeaderCellKind::Group]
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
        assert!(doc.header_layout.is_none());
    }

    #[test]
    fn legacy_single_answer_becomes_an_end_of_task_block() {
        let mut v = item("a1");
        v["answer"] = json!({"kind": "lines", "count": 5});
        let it: SheetItem = serde_json::from_value(v).unwrap();
        assert_eq!(
            it.answers,
            Some(vec![AnswerBlock {
                part: None,
                space: AnswerSpace::Lines { count: 5 }
            }])
        );
        // Written back only as `answers`; reads back identically.
        let out = serde_json::to_value(&it).unwrap();
        assert!(out.get("answer").is_none());
        assert_eq!(serde_json::from_value::<SheetItem>(out).unwrap(), it);

        // `null` / missing stays "follow the sheet".
        let mut v = item("a2");
        v["answer"] = Value::Null;
        assert_eq!(serde_json::from_value::<SheetItem>(v).unwrap().answers, None);
        assert_eq!(
            serde_json::from_value::<SheetItem>(item("a3")).unwrap().answers,
            None
        );
    }

    #[test]
    fn per_part_answers_and_short_answer_round_trip() {
        let mut v = item("a1");
        v["answers"] = json!([
            {"part": 0, "space": {"kind": "coordinate", "x_min": -5, "x_max": 5, "y_min": -4, "y_max": 4}},
            {"part": 2, "space": {"kind": "short_answer", "unit": "cm", "label": "B =", "boxed": true}},
            {"part": null, "space": {"kind": "short_answer", "unit": null}}
        ]);
        let it: SheetItem = serde_json::from_value(v).unwrap();
        let blocks = it.answer_blocks().unwrap();
        assert_eq!(blocks.len(), 3);
        assert_eq!(blocks[1].part, Some(2));
        assert_eq!(
            blocks[2].space,
            AnswerSpace::ShortAnswer {
                unit: None,
                label: None,
                boxed: false
            }
        );
        let again: SheetItem = serde_json::from_value(serde_json::to_value(&it).unwrap()).unwrap();
        assert_eq!(again, it);

        let mut it = it;
        it.set_single_answer(Some(AnswerSpace::Grid { height_mm: 40 }));
        assert_eq!(it.answer_blocks().map(<[AnswerBlock]>::len), Some(1));
        it.set_single_answer(None);
        assert_eq!(it.answers, None);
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
