//! Topic tree commands (ADR-025): the bank's tree filter, the "Témakörök" settings page and the import review.

use hm_store::model::{SearchQuery, TemakorFo};
use serde::Deserialize;
use serde_json::Value;

use crate::service::{parse, to_json};
use crate::{AppService, CommandError};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TreeArgs {
    #[serde(default)]
    query: Option<SearchQuery>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CreateArgs {
    parent_id: i32,
    name: String,
    #[serde(default)]
    grade_hint: Option<u8>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RenameArgs {
    id: i32,
    name: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MoveArgs {
    id: i32,
    parent_id: i32,
    #[serde(default)]
    index: Option<u32>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MergeArgs {
    from: i32,
    into: i32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DeleteArgs {
    id: i32,
    #[serde(default)]
    move_problems_to: Option<i32>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProblemTopicsArgs {
    problem_id: i32,
    topic_ids: Vec<i32>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PathArgs {
    temakor_fo: TemakorFo,
    path: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NoArgs {}

pub(crate) fn dispatch(svc: &AppService, cmd: &str, args: &Value) -> Option<Result<Value, CommandError>> {
    let args = args.clone();
    let r = match cmd {
        "topic_tree" => (|| {
            let a: TreeArgs = parse(args)?;
            to_json(svc.store()?.topic_tree(&a.query.unwrap_or_default())?)
        })(),
        "create_topic" => (|| {
            let a: CreateArgs = parse(args)?;
            to_json(svc.store()?.create_topic(a.parent_id, &a.name, a.grade_hint)?)
        })(),
        "rename_topic" => (|| {
            let a: RenameArgs = parse(args)?;
            to_json(svc.store()?.rename_topic(a.id, &a.name)?)
        })(),
        "move_topic" => (|| {
            let a: MoveArgs = parse(args)?;
            svc.store()?.move_topic(a.id, a.parent_id, a.index)?;
            Ok(Value::Null)
        })(),
        "merge_topics" => (|| {
            let a: MergeArgs = parse(args)?;
            svc.store()?.merge_topics(a.from, a.into)?;
            Ok(Value::Null)
        })(),
        "delete_topic" => (|| {
            let a: DeleteArgs = parse(args)?;
            svc.store()?.delete_topic(a.id, a.move_problems_to)?;
            Ok(Value::Null)
        })(),
        "undo_topic_change" => (|| {
            parse::<NoArgs>(args)?;
            to_json(svc.store()?.undo_topic_change()?)
        })(),
        "can_undo_topic_change" => (|| {
            parse::<NoArgs>(args)?;
            to_json(svc.store()?.can_undo_topic_change()?)
        })(),
        "set_problem_topics" => (|| {
            let a: ProblemTopicsArgs = parse(args)?;
            to_json(svc.store()?.set_problem_topics(a.problem_id, &a.topic_ids)?)
        })(),
        "preview_topic_path" => (|| {
            let a: PathArgs = parse(args)?;
            to_json(svc.store()?.preview_topic_path(a.temakor_fo, &a.path)?)
        })(),
        _ => return None,
    };
    Some(r)
}
