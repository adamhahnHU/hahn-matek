//! [`AppService`]: owns the store, the data/asset directories and the AI router; dispatches every IPC command.

use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, RwLock};
use std::time::Instant;

use base64::Engine as _;
use hm_ai::settings::{AiSettings, AiSettingsView};
use hm_ai::{ProviderKind, Router, SecretStore, Tier};
use hm_store::Store;
use hm_store::model::{ProblemInput, SearchQuery, SheetItem, Source, Worksheet};
use serde::Deserialize;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::errors::invalid_args;
use crate::{
    AppStatus, CommandError, ExportRequest, ExportResult, ExportVariant, GroupBResult, ModelSolutionResult,
    Progress, convert,
};

/// Store `settings` key holding the AI configuration (JSON of [`AiSettings`]; never keys).
pub const AI_SETTINGS_KEY: &str = "ai.settings";

/// Event name of the B Csoport progress payload ([`Progress`]).
pub const GROUP_B_PROGRESS_EVENT: &str = "group_b_progress";

/// Receives backend → UI events (Tauri window events; no-op for the dev bridge and tests).
pub trait EventSink: Send + Sync {
    fn emit(&self, name: &str, payload: Value);
}

/// Discards every event.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoEvents;

impl EventSink for NoEvents {
    fn emit(&self, _name: &str, _payload: Value) {}
}

/// The application service (`Send + Sync`; share it behind an `Arc`).
pub struct AppService {
    pub(crate) store: Arc<Mutex<Store>>,
    pub(crate) assets_dir: PathBuf,
    pub(crate) secrets: Arc<dyn SecretStore>,
    pub(crate) router: RwLock<Router>,
    seeded_now: bool,
    // Phase 3–4 workstream state (each module owns its own struct).
    #[allow(dead_code)] // read by the workstream modules once they land
    pub(crate) capture: crate::cmd_capture::CaptureState,
    #[allow(dead_code)]
    pub(crate) import: crate::cmd_import::ImportState,
    #[allow(dead_code)]
    pub(crate) variant: crate::cmd_variant::VariantState,
    #[allow(dead_code)]
    pub(crate) composer: crate::cmd_composer::ComposerState,
}

impl std::fmt::Debug for AppService {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AppService")
            .field("assets_dir", &self.assets_dir)
            .field("seeded_now", &self.seeded_now)
            .finish_non_exhaustive()
    }
}

// ------------------------------------------------------------------ argument shapes

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NoArgs {}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct IntId {
    id: i32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StrId {
    id: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SourceArgs {
    source: Source,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct QueryArgs {
    query: SearchQuery,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProblemArgs {
    input: ProblemInput,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PairArgs {
    a: i32,
    b: i32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MergeArgs {
    request: hm_store::dedup::MergeRequest,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PlainArgs {
    text: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LatexArgs {
    latex: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DocArgs {
    doc: Value,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WorksheetArgs {
    worksheet: Worksheet,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SpecArgs {
    spec: hm_diagrams::DiagramSpec,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct KindArgs {
    kind: String,
}

#[derive(Deserialize)]
struct DegreesArgs {
    degrees: Vec<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PathArgs {
    path: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ExportArgs {
    request: ExportRequest,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SettingsArgs {
    settings: AiSettings,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct KeyArgs {
    provider: ProviderKind,
    key: Option<String>,
    /// Per-host key slot (OpenAI-compatible models outside DeepSeek); absent = provider-wide key.
    #[serde(default)]
    host: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TierArgs {
    tier: Tier,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ItemsArgs {
    items: Vec<SheetItem>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SolutionArgs {
    item: SheetItem,
    /// Generate even though the item has the official solution (the teacher confirmed).
    #[serde(default)]
    force: bool,
}

pub(crate) fn parse<T: DeserializeOwned>(args: Value) -> Result<T, CommandError> {
    let args = if args.is_null() {
        Value::Object(Default::default())
    } else {
        args
    };
    serde_json::from_value(args).map_err(invalid_args)
}

pub(crate) fn to_json<T: Serialize>(v: T) -> Result<Value, CommandError> {
    serde_json::to_value(v).map_err(|_| CommandError::Storage)
}

pub(crate) fn join_error(_: tokio::task::JoinError) -> CommandError {
    CommandError::Storage
}

fn mime_for(path: &str) -> Option<&'static str> {
    let ext = Path::new(path).extension()?.to_str()?.to_ascii_lowercase();
    Some(match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        "svg" => "image/svg+xml",
        // Old Word imports (before ADR-030): converted on the fly by `asset_data_url`.
        "emf" => "image/x-emf",
        "wmf" => "image/x-wmf",
        "tif" | "tiff" => "image/tiff",
        _ => return None,
    })
}

/// A relative path that stays inside `assets/` (no `..`, no root/drive prefix, no backslashes).
pub(crate) fn safe_asset_path(path: &str) -> Option<&Path> {
    if path.is_empty() || path.contains('\\') || path.contains(':') {
        return None;
    }
    let p = Path::new(path);
    p.components()
        .all(|c| matches!(c, Component::Normal(_)))
        .then_some(p)
}

pub(crate) fn export_variant(v: ExportVariant) -> hm_export::Variant {
    hm_export::Variant {
        group: usize::try_from(v.group).unwrap_or(usize::MAX),
        solutions: v.solutions,
    }
}

#[derive(Clone, Copy)]
enum ExportFormat {
    Pdf,
    Docx,
}

fn load_ai_settings(store: &Store) -> AiSettings {
    store
        .get_setting(AI_SETTINGS_KEY)
        .ok()
        .flatten()
        .and_then(|json| serde_json::from_str(&json).ok())
        .unwrap_or_default()
}

impl AppService {
    /// Opens (creating if needed) `data_dir/matek.db` and `data_dir/assets/`, installs the starter bank on the first
    /// launch, loads the AI settings and connects the OS keyring (or a session-only store when none works).
    pub fn open(data_dir: &Path) -> Result<Self, CommandError> {
        let assets_dir = data_dir.join("assets");
        std::fs::create_dir_all(&assets_dir).map_err(|_| CommandError::Storage)?;
        let store = Store::open(&data_dir.join("matek.db"))?;
        Self::build(store, assets_dir, hm_ai::best_available())
    }

    /// In-memory database + session-only key store (tests). `assets_dir` must exist or be creatable.
    pub fn open_in_memory_for_tests(assets_dir: &Path) -> Result<Self, CommandError> {
        std::fs::create_dir_all(assets_dir).map_err(|_| CommandError::Storage)?;
        Self::build(
            Store::open_in_memory()?,
            assets_dir.to_path_buf(),
            Arc::new(hm_ai::MemoryStore::new()),
        )
    }

    fn build(
        mut store: Store,
        assets_dir: PathBuf,
        secrets: Arc<dyn SecretStore>,
    ) -> Result<Self, CommandError> {
        let seeded_now = hm_store::seed::install_starter_bank(&mut store, &assets_dir)?;
        let settings = load_ai_settings(&store);
        let router = Router::new(settings, secrets.clone());
        Ok(Self {
            store: Arc::new(Mutex::new(store)),
            assets_dir,
            secrets,
            router: RwLock::new(router),
            seeded_now,
            capture: Default::default(),
            import: Default::default(),
            variant: Default::default(),
            composer: Default::default(),
        })
    }

    /// The data directory's `assets/` folder.
    pub fn assets_dir(&self) -> &Path {
        &self.assets_dir
    }

    /// True when the starter bank was installed by this `open`.
    pub fn seeded_now(&self) -> bool {
        self.seeded_now
    }

    /// Pre-loads fonts and the Typst library so the first export is fast. Blocking; call on a background thread.
    pub fn warm_up_export() {
        hm_export::warm_up();
    }

    pub(crate) fn store(&self) -> Result<MutexGuard<'_, Store>, CommandError> {
        self.store.lock().map_err(|_| CommandError::Storage)
    }

    pub(crate) fn router(&self) -> Result<Router, CommandError> {
        self.router
            .read()
            .map(|r| r.clone())
            .map_err(|_| CommandError::Storage)
    }

    fn settings_view(&self) -> Result<AiSettingsView, CommandError> {
        let settings = self.router()?.settings().clone();
        Ok(AiSettingsView::build(settings, self.secrets.as_ref()))
    }

    /// Dispatches one IPC command (see the command table in the crate docs).
    pub async fn call(&self, cmd: &str, args: Value, events: &dyn EventSink) -> Result<Value, CommandError> {
        match cmd {
            "export_pdf" => {
                self.export(parse::<ExportArgs>(args)?.request, ExportFormat::Pdf)
                    .await
            }
            "export_docx" => {
                self.export(parse::<ExportArgs>(args)?.request, ExportFormat::Docx)
                    .await
            }
            "import_pack" => crate::cmd_import::import_pack(self, args, events).await,
            "test_ai_connection" => {
                let tier = parse::<TierArgs>(args)?.tier;
                let router = self.router()?;
                to_json(hm_ai::settings::test_connection(&router, tier).await)
            }
            // `generate_group` is the version-neutral name (2026-11-30); both take the source version's items.
            "generate_group_b" | "generate_group" => {
                self.generate_group_b(parse::<ItemsArgs>(args)?.items, events)
                    .await
            }
            "generate_model_solution" => {
                let a = parse::<SolutionArgs>(args)?;
                let item = a.item;
                // An official scoring guide is never silently replaced by an AI text (ADR-020).
                if item.scoring_guide.is_some() && !a.force {
                    return Err(CommandError::OfficialSolutionExists);
                }
                let router = self.router()?;
                let problem = convert::problem_for_ai(&item);
                let sol = hm_ai::pipeline::generate_model_solution(&router, &problem).await?;
                to_json(ModelSolutionResult {
                    solution_doc: convert::model_solution_doc(&sol),
                })
            }
            _ => {
                if let Some(r) = crate::cmd_capture::dispatch(self, cmd, &args, events).await {
                    return r;
                }
                if let Some(r) = crate::cmd_import::dispatch(self, cmd, &args, events).await {
                    return r;
                }
                if let Some(r) = crate::cmd_variant::dispatch(self, cmd, &args, events).await {
                    return r;
                }
                if let Some(r) = crate::cmd_composer::dispatch(self, cmd, &args, events).await {
                    return r;
                }
                if let Some(r) = crate::cmd_print::dispatch(self, cmd, &args, events).await {
                    return r;
                }
                if let Some(r) = crate::cmd_erettsegi::dispatch(self, cmd, &args, events).await {
                    return r;
                }
                if let Some(r) = crate::cmd_topics::dispatch(self, cmd, &args) {
                    return r;
                }
                self.call_sync(cmd, args)
            }
        }
    }

    /// Quick synchronous commands (store queries, normalization, diagram rendering, settings).
    fn call_sync(&self, cmd: &str, args: Value) -> Result<Value, CommandError> {
        match cmd {
            "app_status" => {
                parse::<NoArgs>(args)?;
                let counts = self.store()?.counts()?;
                let ai_configured = hm_ai::secrets::ALL_PROVIDERS
                    .iter()
                    .any(|p| self.secrets.has_key(*p));
                to_json(AppStatus {
                    version: env!("CARGO_PKG_VERSION").to_string(),
                    schema_version: u32::try_from(hm_store::SCHEMA_VERSION).unwrap_or(0),
                    counts,
                    seeded_now: self.seeded_now,
                    ai_configured,
                })
            }
            "list_sources" => {
                parse::<NoArgs>(args)?;
                to_json(self.store()?.list_sources()?)
            }
            "save_source" => {
                let a: SourceArgs = parse(args)?;
                to_json(self.store()?.save_source(&a.source)?)
            }
            "delete_source" => {
                let a: StrId = parse(args)?;
                self.store()?.delete_source(&a.id)?;
                Ok(Value::Null)
            }
            "search_problems" => {
                let a: QueryArgs = parse(args)?;
                to_json(self.store()?.search(&a.query)?)
            }
            "get_problem" => {
                let a: IntId = parse(args)?;
                to_json(self.store()?.get_problem(a.id)?)
            }
            "save_problem" => {
                let a: ProblemArgs = parse(args)?;
                to_json(self.store()?.save_problem(&a.input)?)
            }
            "delete_problem" => {
                let a: IntId = parse(args)?;
                self.store()?.delete_problem(a.id)?;
                Ok(Value::Null)
            }
            // Duplicates and merges (ADR-024 §3–5)
            "find_duplicates" => {
                let a: ProblemArgs = parse(args)?;
                to_json(self.store()?.find_duplicates(&a.input)?)
            }
            "problem_duplicates" => {
                let a: IntId = parse(args)?;
                to_json(self.store()?.problem_duplicates(a.id)?)
            }
            "find_all_duplicates" => {
                parse::<NoArgs>(args)?;
                to_json(self.store()?.find_all_duplicates()?)
            }
            "merge_preview" => {
                let a: PairArgs = parse(args)?;
                to_json(self.store()?.merge_preview(a.a, a.b)?)
            }
            "merge_problems" => {
                let a: MergeArgs = parse(args)?;
                let mut store = self.store()?;
                store.merge_problems(&a.request)?;
                to_json(store.get_problem(a.request.canonical_id)?)
            }
            "split_merge" => {
                let a: IntId = parse(args)?;
                self.store()?.split_merge(a.id)?;
                Ok(Value::Null)
            }
            "dismiss_duplicate" => {
                let a: PairArgs = parse(args)?;
                self.store()?.dismiss_duplicate(a.a, a.b)?;
                Ok(Value::Null)
            }
            "merged_variants" => {
                let a: IntId = parse(args)?;
                to_json(self.store()?.merged_variants(a.id)?)
            }
            "facets" => {
                parse::<NoArgs>(args)?;
                to_json(self.store()?.facets()?)
            }
            "normalize_math" => {
                let a: LatexArgs = parse(args)?;
                to_json(hm_math_core::normalize(&a.latex))
            }
            "math_plain_text" => {
                // ADR-019: a formula as plain text the teacher can edit (value-table cells); typed back through
                // `normalize_math`, so the UI never shows or converts LaTeX itself.
                let a: LatexArgs = parse(args)?;
                to_json(hm_math_core::to_plain_text(&a.latex))
            }
            "math_from_plain" => {
                // ADR-019: typed plain text (`1/2`, `√2`, `π`) → canonical math for value-table cells.
                let a: PlainArgs = parse(args)?;
                to_json(hm_math_core::from_plain_text(&a.text))
            }
            "normalize_doc" => {
                let a: DocArgs = parse(args)?;
                to_json(hm_math_core::doc::normalize_doc(&a.doc))
            }
            "list_worksheets" => {
                parse::<NoArgs>(args)?;
                to_json(self.store()?.list_worksheets()?)
            }
            "get_worksheet" => {
                let a: IntId = parse(args)?;
                to_json(self.store()?.get_worksheet(a.id)?)
            }
            "latest_draft" => {
                parse::<NoArgs>(args)?;
                to_json(self.store()?.latest_draft()?)
            }
            "save_worksheet" => {
                let a: WorksheetArgs = parse(args)?;
                to_json(self.store()?.save_worksheet(&a.worksheet)?)
            }
            "delete_worksheet" => {
                let a: IntId = parse(args)?;
                self.store()?.delete_worksheet(a.id)?;
                Ok(Value::Null)
            }
            "duplicate_worksheet" => {
                let a: IntId = parse(args)?;
                to_json(self.store()?.duplicate_worksheet(a.id)?)
            }
            "render_diagram" => {
                let a: SpecArgs = parse(args)?;
                to_json(hm_diagrams::render(&a.spec)?)
            }
            "venn_regions" => {
                let a: SpecArgs = parse(args)?;
                to_json(hm_diagrams::venn_regions(&a.spec))
            }
            "diagram_hit_regions" => {
                let a: SpecArgs = parse(args)?;
                to_json(hm_diagrams::hit_regions(&a.spec))
            }
            "geometry_frame" => {
                let a: SpecArgs = parse(args)?;
                to_json(hm_diagrams::geometry_frame(&a.spec))
            }
            "diagram_to_geometry" => {
                let a: SpecArgs = parse(args)?;
                to_json(hm_diagrams::to_geometry(&a.spec)?)
            }
            "graph_from_degrees" => {
                let a: DegreesArgs = parse(args)?;
                // The graph kind draws at most 20 vertices.
                if a.degrees.is_empty() || a.degrees.len() > 20 {
                    return Err(CommandError::InvalidInput {
                        field: "degrees".into(),
                    });
                }
                to_json(crate::contracts::DegreeSequenceResult::from_sequence(&a.degrees))
            }
            "default_diagram" => {
                let a: KindArgs = parse(args)?;
                let spec = hm_diagrams::default_spec(&a.kind)
                    .ok_or(CommandError::InvalidInput { field: "kind".into() })?;
                to_json(spec)
            }
            "asset_data_url" => {
                let a: PathArgs = parse(args)?;
                to_json(self.asset_data_url(&a.path)?)
            }
            "upload_image" => {
                #[derive(Deserialize)]
                #[serde(deny_unknown_fields)]
                struct UploadImageArgs {
                    path: String,
                    #[serde(default)]
                    alt_hu: Option<String>,
                }
                let a: UploadImageArgs = parse(args)?;
                let bytes = std::fs::read(&a.path).map_err(|e| match e.kind() {
                    std::io::ErrorKind::NotFound => CommandError::NotFound,
                    _ => CommandError::Storage,
                })?;
                let alt = a.alt_hu.or_else(|| {
                    Path::new(&a.path)
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .map(str::to_string)
                });
                to_json(self.save_uploaded_image(&bytes, alt)?)
            }
            "upload_image_bytes" => {
                #[derive(Deserialize)]
                #[serde(deny_unknown_fields)]
                struct UploadImageBytesArgs {
                    file_name: String,
                    bytes_base64: String,
                    #[serde(default)]
                    alt_hu: Option<String>,
                }
                let a: UploadImageBytesArgs = parse(args)?;
                let bytes = base64::engine::general_purpose::STANDARD
                    .decode(a.bytes_base64.trim())
                    .map_err(|_| CommandError::InvalidInput {
                        field: "bytes_base64".into(),
                    })?;
                let alt = a.alt_hu.or_else(|| {
                    Path::new(&a.file_name)
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .map(str::to_string)
                });
                to_json(self.save_uploaded_image(&bytes, alt)?)
            }
            "get_ai_settings" => {
                parse::<NoArgs>(args)?;
                to_json(self.settings_view()?)
            }
            "save_ai_settings" => {
                let a: SettingsArgs = parse(args)?;
                let json = serde_json::to_string(&a.settings).map_err(|_| CommandError::Storage)?;
                self.store()?.set_setting(AI_SETTINGS_KEY, &json)?;
                {
                    let mut router = self.router.write().map_err(|_| CommandError::Storage)?;
                    *router = router.with_settings(a.settings);
                }
                to_json(self.settings_view()?)
            }
            "set_api_key" => {
                let a: KeyArgs = parse(args)?;
                let host = a.host.as_deref().map(str::trim).filter(|h| !h.is_empty());
                self.secrets
                    .set_for(a.provider, host, a.key.as_deref())
                    .map_err(|_| CommandError::Storage)?;
                to_json(self.settings_view()?)
            }
            // Developer debug view (ADR-017 §6): the router's in-memory ring buffer, oldest first.
            "ai_debug_log" => {
                parse::<NoArgs>(args)?;
                to_json(self.router()?.debug_log())
            }
            "ai_debug_clear" => {
                parse::<NoArgs>(args)?;
                self.router()?.clear_debug_log();
                Ok(Value::Null)
            }
            _ => Err(CommandError::UnknownCommand),
        }
    }

    fn save_uploaded_image(
        &self,
        raw: &[u8],
        alt_hu: Option<String>,
    ) -> Result<hm_store::model::Figure, CommandError> {
        use sha2::{Digest, Sha256};

        const MAX_IMAGE_BYTES: usize = 15 * 1024 * 1024;
        if raw.is_empty() || raw.len() > MAX_IMAGE_BYTES {
            return Err(CommandError::InvalidInput {
                field: "image".into(),
            });
        }

        // Preserve PNG, JPEG and SVG verbatim (all natively supported by Typst PDF and OOXML .docx);
        // transcode other raster formats (WebP, GIF, BMP, TIFF) to PNG so export never degrades to a placeholder.
        let (stored_bytes, ext, mime): (Vec<u8>, &'static str, &'static str) =
            if raw.starts_with(b"\x89PNG\r\n\x1a\n") {
                (raw.to_vec(), "png", "image/png")
            } else if raw.starts_with(&[0xff, 0xd8, 0xff]) {
                (raw.to_vec(), "jpg", "image/jpeg")
            } else if std::str::from_utf8(raw)
                .ok()
                .is_some_and(|s| s.trim_start().contains("<svg"))
            {
                (raw.to_vec(), "svg", "image/svg+xml")
            } else {
                let img = image::load_from_memory(raw).map_err(|_| CommandError::InvalidInput {
                    field: "image".into(),
                })?;
                let mut buf = std::io::Cursor::new(Vec::new());
                img.write_to(&mut buf, image::ImageFormat::Png)
                    .map_err(|_| CommandError::Storage)?;
                (buf.into_inner(), "png", "image/png")
            };

        let digest = Sha256::digest(&stored_bytes);
        let mut hex = String::with_capacity(64);
        for b in digest {
            use std::fmt::Write as _;
            let _ = write!(hex, "{b:02x}");
        }
        let rel = format!("uploads/{hex}.{ext}");
        let dest = self.assets_dir.join(&rel);
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent).map_err(|_| CommandError::Storage)?;
        }
        if !dest.exists() {
            std::fs::write(&dest, &stored_bytes).map_err(|_| CommandError::Storage)?;
        }
        let alt_hu = alt_hu.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        Ok(hm_store::model::Figure::Asset {
            id: uuid::Uuid::now_v7().to_string(),
            path: rel,
            mime: mime.to_string(),
            alt_hu,
            width_mm: Some(75.0),
        })
    }

    fn asset_data_url(&self, path: &str) -> Result<String, CommandError> {
        let invalid = || CommandError::InvalidInput { field: "path".into() };
        let rel = safe_asset_path(path).ok_or_else(invalid)?;
        let mime = mime_for(path).ok_or_else(invalid)?;
        let bytes = std::fs::read(self.assets_dir.join(rel)).map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => CommandError::NotFound,
            _ => CommandError::Storage,
        })?;
        // Formats the WebView cannot show (EMF/WMF/TIFF from older Word imports) are converted (ADR-030 §1).
        let (bytes, mime) = match hm_export::docx_import::images::displayable(&bytes) {
            Some((converted, m)) if matches!(mime, "image/x-emf" | "image/x-wmf" | "image/tiff") => {
                (converted, m)
            }
            _ => (bytes, mime),
        };
        Ok(format!(
            "data:{mime};base64,{}",
            base64::engine::general_purpose::STANDARD.encode(bytes)
        ))
    }

    async fn export(&self, request: ExportRequest, format: ExportFormat) -> Result<Value, CommandError> {
        let assets_dir = self.assets_dir.clone();
        let prefs = crate::cmd_print::load_print_prefs(&*self.store()?);
        let result = tokio::task::spawn_blocking(move || -> Result<ExportResult, CommandError> {
            let started = Instant::now();
            let variant = export_variant(request.variant);
            let assets = hm_export::DirAssets::new(assets_dir);
            let (bytes, page_count, ext) = match format {
                ExportFormat::Pdf => {
                    let out = hm_export::export_pdf_with(&request.worksheet, variant, &prefs, &assets)?;
                    (out.bytes, Some(out.page_count), "pdf")
                }
                ExportFormat::Docx => {
                    let out = hm_export::export_docx_with(&request.worksheet, variant, &prefs, &assets)?;
                    (out.bytes, None, "docx")
                }
            };
            let file_name =
                hm_export::suggested_file_name_with(&request.worksheet, variant, ext, Some(&prefs));
            let (saved_path, bytes_base64) = match request.save_path {
                Some(path) => {
                    std::fs::write(&path, &bytes).map_err(|_| CommandError::FileWrite)?;
                    (Some(path), None)
                }
                None => (
                    None,
                    Some(base64::engine::general_purpose::STANDARD.encode(&bytes)),
                ),
            };
            Ok(ExportResult {
                saved_path,
                bytes_base64,
                file_name,
                page_count,
                elapsed_ms: u32::try_from(started.elapsed().as_millis()).unwrap_or(u32::MAX),
            })
        })
        .await
        .map_err(join_error)??;
        to_json(result)
    }

    async fn generate_group_b(
        &self,
        items: Vec<SheetItem>,
        events: &dyn EventSink,
    ) -> Result<Value, CommandError> {
        let router = self.router()?;
        let problems: Vec<_> = items.iter().map(convert::problem_for_ai).collect();
        let progress = |done: u32, total: u32| {
            if let Ok(payload) = serde_json::to_value(Progress { done, total }) {
                events.emit(GROUP_B_PROGRESS_EVENT, payload);
            }
        };
        let (outcomes, parity) = hm_ai::pipeline::generate_group_b(
            &router,
            &hm_ai::pipeline::MathCoreVerifier,
            &problems,
            progress,
        )
        .await?;
        if outcomes.len() != items.len() {
            return Err(CommandError::AiBadResponse);
        }
        let b_items: Vec<SheetItem> = items
            .iter()
            .zip(outcomes)
            .map(|(a, outcome)| convert::group_b_item(a, outcome))
            .collect();
        let parity = convert::map_parity(parity, &b_items);
        to_json(GroupBResult {
            items: b_items,
            parity,
        })
    }
}
