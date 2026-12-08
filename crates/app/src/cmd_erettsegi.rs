//! Érettségi PDF import commands (ADR-020):
//!
//! | command | args | result |
//! | --- | --- | --- |
//! | `erettsegi_analyze` | `{ feladatlap_base64, utmutato_base64?: string \| null }` | `ExamDraft` — emits `erettsegi_progress` (`ExamImportProgress`) |
//! | `erettsegi_save` | `{ draft: ExamDraft, on_duplicate?: DuplicatePolicy }` | `ImportSummary` (skipped tasks are left out) |
//! | `source_grading_notes` | `{ id }` (source id) | `string \| null` (Markdown-math of the útmutató's general rules) |

use std::sync::Arc;

use serde::Deserialize;
use serde_json::Value;

use crate::cmd_import::{TempFile, decode_base64, policy, run_pack_import};
use crate::contracts::DuplicatePolicy;
use crate::erettsegi::{self, ERETTSEGI_PROGRESS_EVENT, ExamDraft, ExamImportProgress, ExamImportStep};
use crate::service::{parse, to_json};
use crate::{AppService, CommandError, EventSink};

const MAX_PDF_BYTES: usize = 64 << 20;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AnalyzeArgs {
    feladatlap_base64: String,
    #[serde(default)]
    utmutato_base64: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SaveArgs {
    draft: ExamDraft,
    #[serde(default)]
    on_duplicate: Option<DuplicatePolicy>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SourceIdArgs {
    id: String,
}

/// Returns `None` when `cmd` is not one of this module's commands.
pub(crate) async fn dispatch(
    svc: &AppService,
    cmd: &str,
    args: &Value,
    events: &dyn EventSink,
) -> Option<Result<Value, CommandError>> {
    let result = match cmd {
        "erettsegi_analyze" => analyze(svc, args.clone(), events).await,
        "erettsegi_save" => save(svc, args.clone(), events).await,
        "source_grading_notes" => parse::<SourceIdArgs>(args.clone())
            .and_then(|a| Ok(svc.store()?.source_grading_notes(&a.id)?))
            .and_then(to_json),
        _ => return None,
    };
    Some(result)
}

async fn analyze(svc: &AppService, args: Value, events: &dyn EventSink) -> Result<Value, CommandError> {
    let a: AnalyzeArgs = parse(args)?;
    let fl = Arc::new(decode_base64(&a.feladatlap_base64, MAX_PDF_BYTES)?);
    let ut = match a
        .utmutato_base64
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(b) => Some(Arc::new(decode_base64(b, MAX_PDF_BYTES)?)),
        None => None,
    };
    let router = svc.router()?;
    let progress = |step: ExamImportStep, done: u32, total: u32| {
        if let Ok(payload) = serde_json::to_value(ExamImportProgress { step, done, total }) {
            events.emit(ERETTSEGI_PROGRESS_EVENT, payload);
        }
    };
    let raw = erettsegi::read_exam(&router, fl.clone(), ut.clone(), &progress).await?;
    let draft = erettsegi::build_draft(&raw, fl, ut, &progress).await?;
    to_json(draft)
}

async fn save(svc: &AppService, args: Value, events: &dyn EventSink) -> Result<Value, CommandError> {
    let a: SaveArgs = parse(args)?;
    if a.draft.tasks.iter().all(|t| t.skip) {
        return Err(CommandError::InvalidInput {
            field: "draft".into(),
        });
    }
    let bytes = erettsegi::write_pack(&a.draft, "")?;
    let tmp = TempFile::write(&bytes, "zip")?;
    let path = tmp.0.clone();
    run_pack_import(svc, path, Some(tmp), policy(a.on_duplicate), events).await
}
