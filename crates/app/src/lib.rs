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
//! | `normalize_math` | `{ latex }` | `Normalized` |
//! | `normalize_doc` | `{ doc }` | `NormalizedDoc` |
//! | `list_worksheets` | – | `WorksheetSummary[]` |
//! | `get_worksheet` | `{ id }` | `Worksheet` |
//! | `latest_draft` | – | `Worksheet \| null` (most recently updated draft, for restore on launch) |
//! | `save_worksheet` | `{ worksheet: Worksheet }` | `Worksheet` (with id / updated_at) |
//! | `delete_worksheet` | `{ id }` | `null` |
//! | `duplicate_worksheet` | `{ id }` | `Worksheet` |
//! | `render_diagram` | `{ spec: DiagramSpec }` | `RenderedDiagram` |
//! | `venn_regions` | `{ spec: DiagramSpec }` | `VennRegion[]` |
//! | `default_diagram` | `{ kind }` | `DiagramSpec` |
//! | `asset_data_url` | `{ path }` | `string` (`data:` URL of an image under `assets/`) |
//! | `export_pdf` | `{ request: ExportRequest }` | [`ExportResult`] |
//! | `export_docx` | `{ request: ExportRequest }` | [`ExportResult`] |
//! | `get_ai_settings` | – | `AiSettingsView` |
//! | `save_ai_settings` | `{ settings: AiSettings }` | `AiSettingsView` |
//! | `set_api_key` | `{ provider: ProviderKind, key: string \| null }` | `AiSettingsView` |
//! | `test_ai_connection` | `{ tier: Tier }` | `ConnectionResult` |
//! | `generate_group_b` | `{ items: SheetItem[] }` (group A) | [`GroupBResult`] — emits `group_b_progress` events |
//! | `generate_model_solution` | `{ item: SheetItem }` | [`ModelSolutionResult`] |
//! | `import_pack` | `{ path }` (absolute path of a `*.hahnpack.zip`) | `ImportSummary` |
//!
//! No-argument commands accept `{}` or `null`; every other command rejects unknown or missing fields
//! (`invalid_args`). Errors are [`CommandError`] JSON objects, e.g. `{"code":"not_found"}`.

mod convert;
mod errors;
mod service;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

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

/// Which sheet to export.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ExportVariant {
    /// (A) Csoport student sheet.
    GroupA,
    /// (B) Csoport student sheet.
    GroupB,
    /// Modellmegoldás reference sheet for group A (problems + solutions).
    SolutionsA,
    /// Modellmegoldás reference sheet for group B.
    SolutionsB,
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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct GroupBResult {
    /// One B item per A item (same order), each with `pair_id` and `verification`.
    pub items: Vec<hm_store::model::SheetItem>,
    pub parity: hm_ai::pipeline::ParityReport,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ModelSolutionResult {
    pub solution_doc: serde_json::Value,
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
}
