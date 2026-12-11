//! AI Feladatsor Összeállító (Addendum C). Command handlers for: `compose_worksheet`, `composer_swap`.
//! Contract types: [`crate::contracts`].
//!
//! * `compose_worksheet` runs `hm_ai::composer::compose` with [`StoreBank`] as the `search_bank` executor and turns
//!   the selected ids into sheet snapshots exactly like the bank → sheet copy (`convert::item_from_problem`). The
//!   model never supplies problem text; `INV-AI-NO-FABRICATION` is enforced in `hm-ai`.
//! * `composer_swap` is purely local (no router access at all): the next unused backup problem as a snapshot.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

use hm_ai::composer::{
    BankSearch, BankSearchError, CandidateSummary, ComposeInput, ComposerError, SearchBankArgs,
};
use hm_store::model::TemakorFo;
use hm_store::topics::TopicAttach;
use hm_store::{Store, StoreError};
use serde::Deserialize;
use serde_json::Value;

use crate::contracts::{ComposeRequest, ComposeResult, SwapResult};
use crate::service::{parse, to_json};
use crate::{AppService, CommandError, EventSink, convert};

/// Per-service state owned by this module (held by [`AppService`]).
#[derive(Debug, Default)]
pub(crate) struct ComposerState {}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ComposeArgs {
    request: ComposeRequest,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SwapArgs {
    used_ids: Vec<i32>,
    backup_pool_ids: Vec<i32>,
}

/// `search_bank` over the local SQLite/FTS5 bank (read-only).
pub(crate) struct StoreBank {
    store: Arc<Mutex<Store>>,
}

impl BankSearch for StoreBank {
    fn search(&self, args: &SearchBankArgs) -> Result<Vec<CandidateSummary>, BankSearchError> {
        let mut filter = convert::candidate_filter(args);
        let store = self.store.lock().map_err(|_| BankSearchError::Storage)?;
        if let Some(path) = args.topic_path.as_ref().filter(|p| !p.is_empty()) {
            match resolve_topic(&store, filter.temakor_fo, path)? {
                Some(id) => filter.topic_id = Some(id),
                // a path that is not in the tree matches nothing (the model sees an empty result)
                None => return Ok(Vec::new()),
            }
        }
        let problems = store
            .compose_candidates(&filter)
            .map_err(|_| BankSearchError::Storage)?;
        Ok(problems.iter().map(convert::candidate_summary).collect())
    }
}

/// The node an existing path leads to: in the given branch, or in the first branch whose tree holds every name.
fn resolve_topic(
    store: &Store,
    branch: Option<TemakorFo>,
    path: &[String],
) -> Result<Option<i32>, BankSearchError> {
    let branches: Vec<TemakorFo> = branch.map_or_else(|| TemakorFo::ALL.to_vec(), |b| vec![b]);
    for b in branches {
        let preview = store
            .preview_topic_path(b, path)
            .map_err(|_| BankSearchError::Storage)?;
        if let Some(id) = preview.node_id
            && preview.steps.iter().all(|s| *s == TopicAttach::Existing)
        {
            return Ok(Some(id));
        }
    }
    Ok(None)
}

/// Returns `None` when `cmd` is not one of this module's commands.
pub(crate) async fn dispatch(
    svc: &AppService,
    cmd: &str,
    args: &Value,
    _events: &dyn EventSink,
) -> Option<Result<Value, CommandError>> {
    match cmd {
        "compose_worksheet" => Some(compose_worksheet(svc, args.clone()).await),
        "composer_swap" => Some(composer_swap(svc, args.clone())),
        _ => None,
    }
}

fn map_composer_error(e: ComposerError) -> CommandError {
    match e {
        ComposerError::Ai(e) => e.into(),
        ComposerError::NoMatch => CommandError::ComposerNoMatch,
        ComposerError::Storage => CommandError::Storage,
        ComposerError::RoundLimit => CommandError::AiBadResponse,
    }
}

async fn compose_worksheet(svc: &AppService, args: Value) -> Result<Value, CommandError> {
    let request = parse::<ComposeArgs>(args)?.request;
    if request.request_hu.trim().is_empty() && request.preset.is_none() {
        return Err(CommandError::InvalidInput {
            field: "request_hu".into(),
        });
    }
    let router = svc.router()?;
    let bank = StoreBank {
        store: svc.store.clone(),
    };
    let input = ComposeInput {
        request_hu: request.request_hu,
        preset: request.preset.map(convert::compose_preset),
    };
    let outcome = hm_ai::composer::compose(&router, &bank, &input)
        .await
        .map_err(map_composer_error)?;
    let store = svc.store()?;
    let problems = store.get_problems(&outcome.selected_ids)?;
    if problems.is_empty() {
        return Err(CommandError::ComposerNoMatch);
    }
    let selected_ids: Vec<i32> = problems.iter().map(|p| p.id).collect();
    let items = problems.iter().map(convert::item_from_problem).collect();
    to_json(ComposeResult {
        suggested_title: outcome.suggested_title,
        document_type: convert::document_tipus(outcome.document_type),
        items,
        selected_ids,
        backup_pool_ids: outcome.backup_pool_ids,
        note_hu: outcome.note_hu,
    })
}

/// „Másik hasonlót”: first pool id that is not on the sheet and still exists. Ids already used or deleted from the
/// bank leave the pool too. No AI, no network.
fn composer_swap(svc: &AppService, args: Value) -> Result<Value, CommandError> {
    let a: SwapArgs = parse(args)?;
    let used: BTreeSet<i32> = a.used_ids.into_iter().collect();
    let store = svc.store()?;
    let mut item = None;
    let mut rest = Vec::with_capacity(a.backup_pool_ids.len());
    for id in a.backup_pool_ids {
        if used.contains(&id) || rest.contains(&id) {
            continue;
        }
        if item.is_some() {
            rest.push(id);
            continue;
        }
        match store.get_problem(id) {
            Ok(p) => item = Some(convert::item_from_problem(&p)),
            Err(StoreError::NotFound) => {}
            Err(e) => return Err(e.into()),
        }
    }
    to_json(SwapResult {
        item,
        backup_pool_ids: rest,
    })
}
