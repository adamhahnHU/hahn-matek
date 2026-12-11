#![allow(clippy::unwrap_used)]
//! Topic tree commands over the dispatcher (ADR-025).

use hm_app::{AppService, CommandError, NoEvents};
use serde_json::{Value, json};

async fn call(s: &AppService, cmd: &str, args: Value) -> Result<Value, CommandError> {
    s.call(cmd, args, &NoEvents).await
}

fn find<'a>(tree: &'a Value, name: &str) -> &'a Value {
    tree.as_array()
        .unwrap()
        .iter()
        .find(|n| n["name"] == name)
        .unwrap()
}

#[tokio::test]
async fn tree_commands_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let s = AppService::open_in_memory_for_tests(&dir.path().join("assets")).unwrap();

    let tree = call(&s, "topic_tree", json!({})).await.unwrap();
    let venn = find(&tree, "Venn-ábrák");
    assert_eq!(venn["kind"], "anchor");
    let venn_id = venn["id"].as_i64().unwrap();

    let created = call(
        &s,
        "create_topic",
        json!({"parent_id": venn_id, "name": "Logikai szita"}),
    )
    .await
    .unwrap();
    assert_eq!(created["kind"], "custom");
    let id = created["id"].as_i64().unwrap();
    assert!(matches!(
        call(&s, "create_topic", json!({"parent_id": venn_id, "name": "logikai szita"})).await,
        Err(CommandError::InvalidInput { field }) if field == "name"
    ));

    let renamed = call(&s, "rename_topic", json!({"id": id, "name": "Szita"}))
        .await
        .unwrap();
    assert_eq!(renamed["name"], "Szita");
    assert_eq!(
        call(&s, "can_undo_topic_change", json!({})).await.unwrap(),
        json!(true)
    );
    assert_eq!(
        call(&s, "undo_topic_change", json!({})).await.unwrap(),
        json!("rename")
    );

    let preview = call(
        &s,
        "preview_topic_path",
        json!({"temakor_fo": "gondolkodasi_modszerek", "path": ["Logikai szita"]}),
    )
    .await
    .unwrap();
    assert_eq!(preview["node_id"], json!(id));
    assert_eq!(preview["steps"], json!(["existing"]));

    // Filter by subtree through search_problems; an unknown node matches nothing.
    let page = call(&s, "search_problems", json!({"query": {"topic_id": 999_999}}))
        .await
        .unwrap();
    assert_eq!(page["total"], 0);

    assert!(matches!(
        call(&s, "delete_topic", json!({"id": venn_id})).await,
        Err(CommandError::InvalidInput { field }) if field == "id"
    ));
    call(&s, "delete_topic", json!({"id": id})).await.unwrap();
    assert_eq!(
        call(&s, "undo_topic_change", json!({})).await.unwrap(),
        json!("delete")
    );
    assert_eq!(
        call(&s, "undo_topic_change", json!({})).await.unwrap(),
        json!("create")
    );
    assert_eq!(
        call(&s, "undo_topic_change", json!({})).await.unwrap(),
        Value::Null
    );
}
