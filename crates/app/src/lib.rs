//! `hm-app` — application service layer (ADR-015).
//!
//! The complete IPC command surface lives here, behind one dispatcher:
//! `AppService::call(command, args_json) -> Result<result_json, CommandError>`.
//! The Tauri shell forwards its single `call` command to it; the headless dev bridge (`hahn-matek-cli dev-server`)
//! exposes the same dispatcher over loopback HTTP so the UI can run against the real backend in a plain browser
//! (Playwright screenshots, UI development without a webview).
//!
//! ## Command table (args are a JSON object; `→` is the JSON result)
//! | command | args | result |
//! | --- | --- | --- |
//! | `app_status` | – | [`AppStatus`] |
//! | `list_sources` | – | `Source[]` |
//! | `save_source` | `{ source: Source }` | `Source` |
//! | `delete_source` | `{ id }` | `null` (problems keep, `source_id` → null) |
//! | `search_problems` | `{ query: SearchQuery }` | `SearchPage` |
//! | `get_problem` | `{ id }` | `Problem` |
//! | `save_problem` | `{ input: ProblemInput }` | `SaveProblemResult` |
//! | `delete_problem` | `{ id }` | `null` |
//! | `facets` | – | `Facets` |
//! | `find_duplicates` | `{ input: ProblemInput }` | `DuplicateMatch[]` (ADR-024 §3; `input.id` is left out) |
//! | `problem_duplicates` | `{ id }` | `DuplicateMatch[]` |
//! | `find_all_duplicates` | – | `DuplicatePair[]` (whole bank, each pair once) |
//! | `merge_preview` | `{ a, b }` | `MergePreview` (which is fuller, what a merge carries over) |
//! | `merge_problems` | `{ request: MergeRequest }` | `Problem` (the canonical problem after the merge) |
//! | `split_merge` | `{ id }` (the merged problem) | `null` |
//! | `dismiss_duplicate` | `{ a, b }` | `null` ("Nem ugyanaz") |
//! | `merged_variants` | `{ id }` | `MergedVariant[]` |
//! | `normalize_math` | `{ latex }` | `Normalized` |
//! | `math_plain_text` | `{ latex }` | `string` (readable plain text, e.g. `−1/2`, `√2`; ADR-019) |
//! | `math_from_plain` | `{ text }` | `string` (typed plain text → canonical math; ADR-019) |
//! | `normalize_doc` | `{ doc }` | `NormalizedDoc` |
//! | `list_worksheets` | – | `WorksheetSummary[]` |
//! | `get_worksheet` | `{ id }` | `Worksheet` |
//! | `latest_draft` | – | `Worksheet \| null` (most recently updated draft, for restore on launch) |
//! | `save_worksheet` | `{ worksheet: Worksheet }` | `Worksheet` (with id / updated_at) |
//! | `delete_worksheet` | `{ id }` | `null` |
//! | `duplicate_worksheet` | `{ id }` | `Worksheet` |
//! | `render_diagram` | `{ spec: DiagramSpec }` | `RenderedDiagram` |
//! | `venn_regions` | `{ spec: DiagramSpec }` | `VennRegion[]` |
//! | `diagram_hit_regions` | `{ spec: DiagramSpec }` | `HitRegion[]` (click-to-edit overlay; ADR-021 §6) |
//! | `geometry_frame` | `{ spec: DiagramSpec }` | `GeometryFrame \| null` (scene → SVG transform for dragging points; ADR-023) |
//! | `diagram_to_geometry` | `{ spec: DiagramSpec }` (triangle or plane quadrilateral) | `GeometrySpec` ("Szabad szerkesztésként folytatom"; other kinds: `diagram` / `invalid_data`) |
//! | `default_diagram` | `{ kind }` | `DiagramSpec` |
//! | `graph_from_degrees` | `{ degrees: number[] }` (1–20 entries) | `DegreeSequenceResult` (Havel–Hakimi graph or why none exists) |
//! | `asset_data_url` | `{ path }` | `string` (`data:` URL of an image under `assets/`) |
//! | `export_pdf` | `{ request: ExportRequest }` | [`ExportResult`] |
//! | `export_docx` | `{ request: ExportRequest }` | [`ExportResult`] |
//! | `get_ai_settings` | – | `AiSettingsView` |
//! | `save_ai_settings` | `{ settings: AiSettings }` | `AiSettingsView` |
//! | `set_api_key` | `{ provider: ProviderKind, key: string \| null, host?: string }` | `AiSettingsView` |
//! | `test_ai_connection` | `{ tier: Tier }` | `ConnectionResult` |
//! | `ai_debug_log` | – | `AiCallRecord[]` (last 200 AI calls, oldest first; no keys/headers/images — developer debug view) |
//! | `ai_debug_clear` | – | `null` |
//! | `generate_group_b` / `generate_group` | `{ items: SheetItem[] }` (the source version's items) | [`GroupBResult`] (new items with `pair_id`; the UI appends them as a new version) — emits `group_b_progress` events |
//! | `generate_model_solution` | `{ item: SheetItem, force?: bool, level?: SolutionLevel }` (`brief` / `grading` / `detailed`, default `detailed`; the task's pictures are sent too, ADR-032; `official_solution_exists` when the item has the official guide and `force` is not set) | [`ModelSolutionResult`] |
//! | `import_pack` | `{ path, on_duplicate?: DuplicatePolicy }` (absolute path of a `*.hahnpack.zip`) | `ImportSummary` — emits `import_progress` |
//! | **Topic tree** (`cmd_topics.rs`, ADR-025) | | |
//! | `topic_tree` | `{ query?: SearchQuery }` | `TopicNode[]` (all nodes; counts of bank problems matching `query`, its `topic_id` ignored) |
//! | `create_topic` | `{ parent_id, name, grade_hint? }` | `TopicNode` |
//! | `rename_topic` | `{ id, name }` | `TopicNode` (not roots; `temakor_al` of problems follows) |
//! | `move_topic` | `{ id, parent_id, index? }` (also reorders; same branch only) | `null` |
//! | `merge_topics` | `{ from, into }` (`from` must be a custom node) | `null` |
//! | `delete_topic` | `{ id, move_problems_to? }` (required when problems sit in the subtree; no anchors inside) | `null` |
//! | `undo_topic_change` | – | `TopicChangeKind \| null` |
//! | `can_undo_topic_change` | – | `boolean` |
//! | `set_problem_topics` | `{ problem_id, topic_ids }` (primary first, same branch) | `TopicRef[]` |
//! | `preview_topic_path` | `{ temakor_fo, path: string[] }` | `TopicPathPreview` (import review; writes nothing) |
//! | **Phase 3 — capture** (`cmd_capture.rs`) | | |
//! | `telegram_status` | – | `TelegramStatus` |
//! | `telegram_set_token` | `{ token: string \| null }` (validated with `getMe`; `null` forgets token + pairing) | `TelegramStatus` |
//! | `telegram_start_pairing` | – | `PairingInfo` |
//! | `telegram_unpair` | – | `TelegramStatus` |
//! | `list_inbox` | `{ include_done: bool }` | `InboxJob[]` (newest first; `committed`/`discarded` only when `include_done`) |
//! | `inbox_drop_photo` | `{ file_name, bytes_base64 }` (desktop photo drop) | `InboxJob` |
//! | `inbox_retry` | `{ job_id }` | `InboxJob` (re-runs preprocessing/OCR) |
//! | `inbox_commit` | `{ job_id, input: ProblemInput, save_to_bank: bool }` | `InboxCommitResult` |
//! | `inbox_discard` | `{ job_id }` | `null` |
//! | **Phase 3 — importers** (`cmd_import.rs`) | | |
//! | `preview_pack` | `{ path }` | `PackPreview` |
//! | `preview_pack_bytes` | `{ file_name, bytes_base64 }` (browser/drag-drop) | `PackPreview` |
//! | `import_pack_bytes` | `{ file_name, bytes_base64, on_duplicate?: DuplicatePolicy }` (browser/drag-drop) | `ImportSummary` |
//! | `import_word` | `{ path }` (`.docx`, or `.doc` via Word on Windows) | `WordImportResult` |
//! | `import_word_bytes` | `{ file_name, bytes_base64 }` | `WordImportResult` |
//! | **Phase 3 — variants** (`cmd_variant.rs`) | | |
//! | `mutate_item` | `{ item: SheetItem, mode: VariantMode }` | `VariantResult` |
//! | `save_item_to_bank` | `{ item: SheetItem, source_id?: string }` (new `own` problem, never overwrites the origin) | `SaveProblemResult` |
//! | **Print** (`cmd_print.rs`, 2026-11-30) | | |
//! | `render_pages` | `{ request: ExportRequest, dpi?: number }` (default 150 for preview, 300 for printing) | `PagePreview` |
//! | `get_print_prefs` | – | `PrintPrefs` |
//! | `save_print_prefs` | `{ prefs: PrintPrefs }` | `PrintPrefs` |
//! | **Phase 4 — composer** (`cmd_composer.rs`) | | |
//! | `compose_worksheet` | `{ request: ComposeRequest }` | `ComposeResult` |
//! | `composer_swap` | `{ used_ids: number[], backup_pool_ids: number[] }` (zero network) | `SwapResult` |
//! | **Érettségi PDF import** (`cmd_erettsegi.rs`, ADR-020) | | |
//! | `erettsegi_analyze` | `{ feladatlap_base64, utmutato_base64?: string \| null }` | `ExamDraft` — emits `erettsegi_progress` |
//! | `erettsegi_save` | `{ draft: ExamDraft, on_duplicate?: DuplicatePolicy }` | `ImportSummary` |
//! | `source_grading_notes` | `{ id }` | `string \| null` |
//!
//! No-argument commands accept `{}` or `null`; every other command rejects unknown or missing fields
//! (`invalid_args`). Errors are [`CommandError`] JSON objects, e.g. `{"code":"not_found"}`.

mod cmd_capture;
mod cmd_composer;
mod cmd_erettsegi;
mod cmd_import;
mod cmd_print;
mod cmd_solution;
mod cmd_topics;
mod cmd_variant;
pub mod contracts;
mod convert;
pub mod erettsegi;
mod errors;
mod service;
mod word_review;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

pub use cmd_print::PRINT_PREFS_KEY;
pub use service::{AppService, EventSink, NoEvents};

pub use hm_store::model::Counts;

/// Status shown in the top bar / used for first-launch decisions.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AppStatus {
    pub version: String,
    pub schema_version: u32,
    pub counts: Counts,
    /// True when the starter bank was installed during this launch (UI shows a one-line welcome note).
    pub seeded_now: bool,
    /// At least one AI provider key is configured.
    pub ai_configured: bool,
}

/// Which sheet to export (2026-11-30): version `group` (index into `WorksheetDoc.groups`) as a student sheet, or its
/// Modellmegoldás (`solutions: true`). The letter (A, B, …) is derived from the position and printed only when the
/// worksheet has ≥ 2 versions; file names follow the same rule (`…_TZ_A.pdf` vs `…_TZ.pdf`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct ExportVariant {
    /// 0-based version index.
    pub group: u32,
    /// Modellmegoldás reference sheet (problems + solutions) instead of the student sheet.
    pub solutions: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ExportRequest {
    pub worksheet: hm_store::model::Worksheet,
    pub variant: ExportVariant,
    /// Absolute path chosen in the native save dialog; `None` → bytes are returned (browser/dev bridge).
    pub save_path: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ExportResult {
    /// Set when `save_path` was given.
    pub saved_path: Option<String>,
    /// Base64 file content when no `save_path` was given.
    pub bytes_base64: Option<String>,
    /// Suggested file name, e.g. `10B_masodfoku_TZ_A.pdf`.
    pub file_name: String,
    pub page_count: Option<u32>,
    pub elapsed_ms: u32,
}

/// Result of generating a new version from an existing one (`generate_group_b` / `generate_group`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct GroupBResult {
    /// One new item per source item (same order), each with `pair_id` (= the source item's id) and `verification`.
    pub items: Vec<hm_store::model::SheetItem>,
    pub parity: hm_ai::pipeline::ParityReport,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ModelSolutionResult {
    pub solution_doc: serde_json::Value,
    /// Hungarian notes for the teacher (pictures the model could not see, points that do not add up); shown as a
    /// warning toast.
    pub notes_hu: Vec<String>,
}

/// Progress event payload for `group_b_progress`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Progress {
    pub done: u32,
    pub total: u32,
}

/// Errors crossing the IPC boundary: stable codes only; Hungarian copy is chosen by the frontend (`hu.ts`).
#[derive(Debug, Clone, PartialEq, thiserror::Error, Serialize, Deserialize, TS)]
#[serde(tag = "code", rename_all = "snake_case")]
#[ts(export)]
pub enum CommandError {
    #[error("unknown command")]
    UnknownCommand,
    #[error("invalid arguments")]
    InvalidArgs,
    #[error("storage unavailable")]
    Storage,
    #[error("not found")]
    NotFound,
    /// Input rejected by validation (e.g. grade out of range); `field` names the offending field.
    #[error("invalid input")]
    InvalidInput { field: String },
    #[error("diagram cannot be drawn")]
    Diagram { reason: hm_diagrams::DiagramError },
    #[error("export failed")]
    ExportFailed,
    #[error("file could not be written")]
    FileWrite,
    #[error("no internet connection")]
    AiOffline,
    #[error("no AI key configured")]
    AiKeyMissing,
    #[error("AI key rejected")]
    AiInvalidKey,
    #[error("AI quota exhausted")]
    AiQuota,
    #[error("AI timed out")]
    AiTimeout,
    #[error("AI answer unusable")]
    AiBadResponse,
    #[error("AI service error")]
    AiServer,
    /// The configured model ID is unknown to the provider.
    #[error("AI model not found")]
    AiModelNotFound,
    /// The task needs image input but no configured model accepts images.
    #[error("AI model does not accept images")]
    AiModelLacksVision,
    /// A Problem Pack was rejected as a whole (nothing imported); `message_hu` is the importer's teacher-facing
    /// Hungarian explanation (`PackError::message_hu`).
    #[error("problem pack rejected")]
    PackRejected { message_hu: String },
    /// Command declared in the contract but not available in this build.
    #[error("not implemented")]
    NotImplemented,
    /// Telegram rejected the bot token.
    #[error("telegram token rejected")]
    TelegramInvalidToken,
    /// Telegram could not be reached.
    #[error("telegram unreachable")]
    TelegramOffline,
    /// The action needs a bot token / pairing first.
    #[error("telegram not configured")]
    TelegramNotConfigured,
    /// The photo/image could not be decoded.
    #[error("image unreadable")]
    ImageUnreadable,
    /// The Word file could not be read (corrupt, password-protected, not a Word file).
    #[error("word file unreadable")]
    WordUnreadable,
    /// `.doc` conversion needs Microsoft Word, which is not installed (or this is not Windows).
    #[error("microsoft word not available")]
    WordNotInstalled,
    /// Word did not finish converting in time (process was closed).
    #[error("word conversion timed out")]
    WordTimeout,
    /// The composer found nothing usable in the bank, even after relaxing filters.
    #[error("no matching problems")]
    ComposerNoMatch,
    /// The file is not a readable PDF (or has no / too many pages) — Érettségi import (ADR-020).
    #[error("pdf unreadable")]
    PdfUnreadable,
    /// The task already has the official solution; AI generation needs an explicit override (ADR-020).
    #[error("official solution exists")]
    OfficialSolutionExists,
    /// The database was created by a newer Hahn-Matek version than this binary supports.
    #[error("database schema too new")]
    SchemaTooNew,
}
