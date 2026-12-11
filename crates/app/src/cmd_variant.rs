//! Per-problem variants „Másik változat” (Addendum B). Command handlers for: `mutate_item`, `save_item_to_bank`.
//! Contract types: [`crate::contracts`].
//!
//! * `mutate_item` runs `hm_ai::pipeline::mutate_single_problem` (verifier-gated, up to `MAX_ATTEMPTS`) on the
//!   sheet copy and returns its replacement: same item id / origin / metadata, new content, synced parametric figures,
//!   `verification` = Verified or ManualCheck with Hungarian reasons. The bank record is never touched (ADR-005).
//! * `save_item_to_bank` stores the sheet copy as a **new** problem (never an update of the origin), tipus from the
//!   origin problem or `gyakorlo`, source optional and only of kind `own`.

use hm_store::model::{ProblemInput, SheetItem, SourceKind, Tipus};
use serde::Deserialize;
use serde_json::Value;

use crate::contracts::VariantMode;
use crate::service::{parse, to_json};
use crate::{AppService, CommandError, EventSink, convert};

/// Per-service state owned by this module (held by [`AppService`]).
#[derive(Debug, Default)]
pub(crate) struct VariantState {}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MutateArgs {
    item: SheetItem,
    mode: VariantMode,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SaveArgs {
    item: SheetItem,
    #[serde(default)]
    source_id: Option<String>,
}

/// Returns `None` when `cmd` is not one of this module's commands.
pub(crate) async fn dispatch(
    svc: &AppService,
    cmd: &str,
    args: &Value,
    _events: &dyn EventSink,
) -> Option<Result<Value, CommandError>> {
    match cmd {
        "mutate_item" => Some(mutate_item(svc, args.clone()).await),
        "save_item_to_bank" => Some(save_item_to_bank(svc, args.clone())),
        _ => None,
    }
}

async fn mutate_item(svc: &AppService, args: Value) -> Result<Value, CommandError> {
    let a: MutateArgs = parse(args)?;
    let router = svc.router()?;
    let problem = convert::problem_for_ai(&a.item);
    let outcome = hm_ai::pipeline::mutate_single_problem(
        &router,
        &hm_ai::pipeline::MathCoreVerifier,
        &problem,
        convert::mutation_mode(a.mode),
    )
    .await?;
    to_json(convert::variant_result(&a.item, outcome))
}

fn save_item_to_bank(svc: &AppService, args: Value) -> Result<Value, CommandError> {
    let a: SaveArgs = parse(args)?;
    let mut store = svc.store()?;
    let source_id = a
        .source_id
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    if let Some(id) = &source_id {
        let invalid = || CommandError::InvalidInput {
            field: "source_id".into(),
        };
        let source = store.get_source(id).map_err(|_| invalid())?;
        if source.kind != SourceKind::Own {
            return Err(invalid());
        }
    }
    // Keep the origin's purpose when it still exists; a variant of a deleted problem defaults to practice.
    let tipus = a
        .item
        .origin_problem_id
        .and_then(|id| store.get_problem(id).ok())
        .map_or(Tipus::Gyakorlo, |p| p.tipus);
    let it = a.item;
    let input = ProblemInput {
        id: None,
        evfolyam: it.meta.evfolyam,
        szint: it.meta.szint,
        temakor_fo: it.meta.temakor_fo,
        temakor_al: it.meta.temakor_al,
        nehezseg: it.meta.nehezseg,
        tipus,
        source_id,
        source_ref: None,
        chapter_hint: None,
        ajanlott_pontszam: it.points,
        exam_part: None,
        exam_number: None,
        official_points: None,
        exam_paper: None,
        cimkek: Vec::new(),
        content_doc: it.content_doc,
        solution_doc: it.solution_doc,
        diagrams: it.diagrams,
        scoring_guide: it.scoring_guide,
        solution_origin: it.solution_origin,
        topic_ids: None,
        topic_path: None,
    };
    to_json(store.save_problem(&input)?)
}
