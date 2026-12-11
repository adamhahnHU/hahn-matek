//! Problem Pack + legacy Word importers (ADR-006, ADR-012). Command handlers for: `preview_pack`, `preview_pack_bytes`,
//! `import_pack` (routed here from the service), `import_pack_bytes`, `import_word`, `import_word_bytes`. Word results
//! then pass the AI review of ADR-029 ([`crate::word_review`]; `ai_review: false` skips it).
//! Contract types: [`crate::contracts`]. Heavy work runs in `spawn_blocking`; pack imports emit
//! [`IMPORT_PROGRESS_EVENT`] (`ImportProgress`) every 50 lines.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use base64::Engine as _;
use hm_export::docx_import::{self, ImportedProblem, WordImport, WordImportError};
use hm_store::exam_ref;
use hm_store::model::ExamLevel;
use hm_store::pack::{self, AssetTarget, ImportOptions, ImportProgress};
use serde::Deserialize;
use serde_json::Value;

use crate::contracts::{DuplicatePolicy, PackPreview, StagedProblem, WordImportResult};
use crate::service::{join_error, parse, to_json};
use crate::word_review;
use crate::{AppService, CommandError, EventSink};

/// Event name of the pack import progress payload (`ImportProgress { done, total }`).
pub const IMPORT_PROGRESS_EVENT: &str = "import_progress";

const MAX_PACK_BYTES: usize = 512 << 20;
const MAX_WORD_BYTES: usize = 128 << 20;

#[cfg(test)]
#[path = "cmd_import_tests.rs"]
mod tests;

/// Per-service state owned by this module (held by [`AppService`]).
#[derive(Debug, Default)]
pub(crate) struct ImportState {}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PackPathArgs {
    path: String,
    #[serde(default)]
    on_duplicate: Option<DuplicatePolicy>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PreviewArgs {
    path: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PreviewBytesArgs {
    file_name: String,
    bytes_base64: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PackBytesArgs {
    file_name: String,
    bytes_base64: String,
    #[serde(default)]
    on_duplicate: Option<DuplicatePolicy>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WordPathArgs {
    path: String,
    /// AI review pass after the coded parser (ADR-029); default on.
    #[serde(default)]
    ai_review: Option<bool>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WordBytesArgs {
    file_name: String,
    bytes_base64: String,
    #[serde(default)]
    ai_review: Option<bool>,
}

/// Returns `None` when `cmd` is not one of this module's commands.
pub(crate) async fn dispatch(
    svc: &AppService,
    cmd: &str,
    args: &Value,
    events: &dyn EventSink,
) -> Option<Result<Value, CommandError>> {
    let result = match cmd {
        "preview_pack" => preview_pack(svc, args.clone()).await,
        "preview_pack_bytes" => preview_pack_bytes(svc, args.clone()).await,
        "import_pack" => import_pack(svc, args.clone(), events).await,
        "import_pack_bytes" => import_pack_bytes(svc, args.clone(), events).await,
        "import_word" => import_word(svc, args.clone()).await,
        "import_word_bytes" => import_word_bytes(svc, args.clone()).await,
        _ => return None,
    };
    Some(result)
}

pub(crate) fn policy(p: Option<DuplicatePolicy>) -> pack::DuplicatePolicy {
    match p.unwrap_or_default() {
        DuplicatePolicy::Skip => pack::DuplicatePolicy::Skip,
        DuplicatePolicy::Update => pack::DuplicatePolicy::Update,
        DuplicatePolicy::KeepBoth => pack::DuplicatePolicy::KeepBoth,
    }
}

fn word_error(e: WordImportError) -> CommandError {
    match e {
        WordImportError::Unreadable => CommandError::WordUnreadable,
        WordImportError::AssetWrite => CommandError::FileWrite,
        WordImportError::WordNotInstalled => CommandError::WordNotInstalled,
        WordImportError::WordTimeout => CommandError::WordTimeout,
    }
}

pub(crate) fn decode_base64(s: &str, max: usize) -> Result<Vec<u8>, CommandError> {
    if s.len() / 4 * 3 > max {
        return Err(CommandError::InvalidInput {
            field: "bytes_base64".into(),
        });
    }
    base64::engine::general_purpose::STANDARD
        .decode(s.trim())
        .map_err(|_| CommandError::InvalidInput {
            field: "bytes_base64".into(),
        })
}

/// A temporary file removed on drop.
pub(crate) struct TempFile(pub(crate) PathBuf);

impl TempFile {
    pub(crate) fn write(bytes: &[u8], ext: &str) -> Result<Self, CommandError> {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let path =
            std::env::temp_dir().join(format!("hahn-matek-import-{}-{nanos}.{ext}", std::process::id()));
        std::fs::write(&path, bytes).map_err(|_| CommandError::Storage)?;
        Ok(Self(path))
    }
}

impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

async fn preview_pack(svc: &AppService, args: Value) -> Result<Value, CommandError> {
    let a: PreviewArgs = parse(args)?;
    preview_at(svc, PathBuf::from(a.path), None).await
}

/// `preview_pack_bytes { file_name, bytes_base64 }` — same answer as `preview_pack` for a browser/drag-drop upload.
async fn preview_pack_bytes(svc: &AppService, args: Value) -> Result<Value, CommandError> {
    let a: PreviewBytesArgs = parse(args)?;
    let _ = a.file_name; // informational only
    let bytes = decode_base64(&a.bytes_base64, MAX_PACK_BYTES)?;
    let tmp = TempFile::write(&bytes, "zip")?;
    let path = tmp.0.clone();
    preview_at(svc, path, Some(tmp)).await
}

async fn preview_at(
    svc: &AppService,
    path: PathBuf,
    keep_alive: Option<TempFile>,
) -> Result<Value, CommandError> {
    let store = svc.store.clone();
    let preview = tokio::task::spawn_blocking(move || {
        let _keep = keep_alive;
        let mut store = store.lock().map_err(|_| CommandError::Storage)?;
        pack::preview_pack_zip(&mut store, &path).map_err(CommandError::from)
    })
    .await
    .map_err(join_error)??;
    to_json(PackPreview {
        pack_id: preview.pack_id,
        source_title: preview.source_title,
        source_is_new: preview.source_is_new,
        problem_count: preview.problem_count,
        new_count: preview.new_count,
        duplicate_count: preview.duplicate_count,
        invalid: preview.invalid,
    })
}

/// `import_pack { path, on_duplicate? }`.
pub(crate) async fn import_pack(
    svc: &AppService,
    args: Value,
    events: &dyn EventSink,
) -> Result<Value, CommandError> {
    let a: PackPathArgs = parse(args)?;
    run_pack_import(svc, PathBuf::from(a.path), None, policy(a.on_duplicate), events).await
}

async fn import_pack_bytes(
    svc: &AppService,
    args: Value,
    events: &dyn EventSink,
) -> Result<Value, CommandError> {
    let a: PackBytesArgs = parse(args)?;
    let _ = a.file_name; // informational only
    let bytes = decode_base64(&a.bytes_base64, MAX_PACK_BYTES)?;
    let tmp = TempFile::write(&bytes, "zip")?;
    let path = tmp.0.clone();
    run_pack_import(svc, path, Some(tmp), policy(a.on_duplicate), events).await
}

pub(crate) async fn run_pack_import(
    svc: &AppService,
    path: PathBuf,
    keep_alive: Option<TempFile>,
    on_duplicate: pack::DuplicatePolicy,
    events: &dyn EventSink,
) -> Result<Value, CommandError> {
    let store = Arc::clone(&svc.store);
    let target = AssetTarget::packs(&svc.assets_dir);
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<ImportProgress>();
    let mut handle = tokio::task::spawn_blocking(move || {
        let _keep = keep_alive;
        let mut store = store.lock().map_err(|_| CommandError::Storage)?;
        let options = ImportOptions {
            on_duplicate,
            dry_run: false,
        };
        pack::import_pack_zip_with(&mut store, &path, &target, options, &mut |p| {
            let _ = tx.send(p);
        })
        .map_err(CommandError::from)
    });
    let emit = |p: ImportProgress| {
        if let Ok(payload) = serde_json::to_value(p) {
            events.emit(IMPORT_PROGRESS_EVENT, payload);
        }
    };
    let summary = loop {
        tokio::select! {
            Some(p) = rx.recv() => emit(p),
            joined = &mut handle => break joined.map_err(join_error)??,
        }
    };
    while let Ok(p) = rx.try_recv() {
        emit(p);
    }
    to_json(summary)
}

/// Deepest topic path below a NAT branch the store accepts (ADR-025: depth ≤ 5 including the branch).
const MAX_TOPIC_PATH: usize = 4;

fn staged(
    p: ImportedProblem,
    level_hint: Option<ExamLevel>,
    file_topic: Option<&str>,
    grade_hint: Option<u8>,
) -> StagedProblem {
    let mut topic_path: Vec<String> = Vec::new();
    for name in file_topic
        .map(str::to_string)
        .into_iter()
        .chain(p.heading_path.iter().cloned())
    {
        if topic_path.last().is_none_or(|last| *last != name) {
            topic_path.push(name);
        }
    }
    topic_path.truncate(MAX_TOPIC_PATH);
    let exam_ref = p
        .source_code
        .map(|c| exam_ref::resolve(&c.parsed, &c.raw, level_hint));
    StagedProblem {
        label: p.label,
        content_doc: p.content_doc,
        solution_doc: p.solution_doc,
        diagrams: p.diagrams,
        points: p.points,
        warnings_hu: p.warnings_hu,
        exam_ref,
        topic_path,
        grade_hint,
        review_hu: Vec::new(),
        figure_hints: Vec::new(),
    }
}

/// `Gyakorló feladatok - középszint.docx` → középszint; `emelt` → emelt szint; otherwise unknown.
pub(crate) fn level_hint(file_name: &str) -> Option<ExamLevel> {
    let folded = hm_math_core::fold(file_name);
    match (folded.contains("emelt"), folded.contains("kozep")) {
        (true, false) => Some(ExamLevel::Emelt),
        (false, true) => Some(ExamLevel::Kozep),
        _ => None,
    }
}

fn word_result(file_name: String, grade_hint: Option<u8>, w: WordImport) -> WordImportResult {
    let hint = level_hint(&file_name);
    let topic = docx_import::file_topic(&file_name);
    WordImportResult {
        problems: w
            .problems
            .into_iter()
            .map(|p| staged(p, hint, topic.as_deref(), grade_hint))
            .collect(),
        file_name,
        warnings_hu: w.warnings_hu,
        review: None,
    }
}

async fn import_word(svc: &AppService, args: Value) -> Result<Value, CommandError> {
    let a: WordPathArgs = parse(args)?;
    let ai_review = a.ai_review.unwrap_or(true);
    let assets = svc.assets_dir.clone();
    let result = tokio::task::spawn_blocking(move || {
        let path = PathBuf::from(&a.path);
        let file_name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let grade = docx_import::grade_from_folder(&path);
        docx_import::import_word_file(&path, &assets)
            .map(|w| word_result(file_name, grade, w))
            .map_err(word_error)
    })
    .await
    .map_err(join_error)??;
    to_json(word_review::reviewed(svc, result, ai_review).await)
}

async fn import_word_bytes(svc: &AppService, args: Value) -> Result<Value, CommandError> {
    let a: WordBytesArgs = parse(args)?;
    let bytes = decode_base64(&a.bytes_base64, MAX_WORD_BYTES)?;
    let assets = svc.assets_dir.clone();
    let file_name = Path::new(&a.file_name)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let result = tokio::task::spawn_blocking(move || {
        docx_import::import_word_bytes(&bytes, None, &assets)
            .map(|w| word_result(file_name, None, w))
            .map_err(word_error)
    })
    .await
    .map_err(join_error)??;
    to_json(word_review::reviewed(svc, result, a.ai_review.unwrap_or(true)).await)
}
