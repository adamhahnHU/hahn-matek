//! Topic tree (ADR-025): seeding, linking, matching headings, editing with undo, filtering and counts.
#![allow(clippy::unwrap_used)]

use hm_store::model::*;
use hm_store::topics::{TopicAttach, TopicChangeKind, TopicKind, TopicNode};
use hm_store::{Store, StoreError};
use serde_json::json;

fn doc(text: &str) -> serde_json::Value {
    json!({"type": "doc", "content": [{"type": "paragraph", "content": [{"type": "text", "text": text}]}]})
}

fn input(text: &str, fo: TemakorFo, al: Option<&str>) -> ProblemInput {
    ProblemInput {
        id: None,
        evfolyam: 9,
        szint: Szint::Kozepszint,
        temakor_fo: fo,
        temakor_al: al.map(str::to_string),
        nehezseg: 3,
        tipus: Tipus::Gyakorlo,
        source_id: None,
        source_ref: None,
        chapter_hint: None,
        ajanlott_pontszam: None,
        exam_part: None,
        exam_number: None,
        official_points: None,
        exam_paper: None,
        cimkek: vec![],
        content_doc: doc(text),
        solution_doc: None,
        diagrams: vec![],
        scoring_guide: None,
        solution_origin: None,
        topic_ids: None,
        topic_path: None,
    }
}

fn tree(store: &Store) -> Vec<TopicNode> {
    store.topic_tree(&SearchQuery::default()).unwrap()
}

fn node<'a>(t: &'a [TopicNode], name: &str) -> &'a TopicNode {
    t.iter()
        .find(|n| n.name == name)
        .unwrap_or_else(|| panic!("no node {name}"))
}

fn al(store: &Store, id: i32) -> Option<String> {
    store.get_problem(id).unwrap().temakor_al
}

fn save(store: &mut Store, i: &ProblemInput) -> i32 {
    store.save_problem(i).unwrap().problem.id
}

#[test]
fn fresh_store_has_roots_and_nat_anchors() {
    let store = Store::open_in_memory().unwrap();
    let t = tree(&store);
    let roots: Vec<_> = t.iter().filter(|n| n.kind == TopicKind::Root).collect();
    assert_eq!(roots.len(), 5);
    let venn = node(&t, "Venn-ábrák");
    assert_eq!(venn.kind, TopicKind::Anchor);
    assert_eq!(venn.temakor_fo, TemakorFo::GondolkodasiModszerek);
    assert!(t.iter().all(|n| n.total_count == 0));
}

#[test]
fn saving_links_by_subtopic_and_keeps_temakor_al() {
    let mut store = Store::open_in_memory().unwrap();
    let a = save(&mut store, &input("A", TemakorFo::Geometria, Some("Hasonlóság")));
    let b = save(&mut store, &input("B", TemakorFo::Geometria, Some("Csonkagúla")));
    let c = save(&mut store, &input("C", TemakorFo::Geometria, None));
    let t = tree(&store);
    assert_eq!(node(&t, "Hasonlóság").direct_count, 1);
    let custom = node(&t, "Csonkagúla");
    assert_eq!(custom.kind, TopicKind::Custom);
    assert_eq!(
        custom.parent_id,
        Some(node(&t, TemakorFo::Geometria.label_hu()).id)
    );
    let root = node(&t, TemakorFo::Geometria.label_hu());
    assert_eq!((root.direct_count, root.total_count), (1, 3));
    assert_eq!(al(&store, a).as_deref(), Some("Hasonlóság"));
    assert_eq!(al(&store, c), None);
    let p = store.get_problem(b).unwrap();
    assert_eq!(p.topics.len(), 1);
    assert_eq!(
        p.topics[0].path,
        vec![TemakorFo::Geometria.label_hu().to_string(), "Csonkagúla".into()]
    );

    // Changing the subtopic moves the primary link; an unchanged edit keeps it.
    let mut edit = input("A2", TemakorFo::Geometria, Some("Thálész-tétel"));
    edit.id = Some(a);
    save(&mut store, &edit);
    let t = tree(&store);
    assert_eq!(node(&t, "Hasonlóság").direct_count, 0);
    assert_eq!(node(&t, "Thálész-tétel").direct_count, 1);
}

#[test]
fn explicit_topic_ids_win_and_must_be_in_branch() {
    let mut store = Store::open_in_memory().unwrap();
    let t = tree(&store);
    let (venn, halm, geo) = (
        node(&t, "Venn-ábrák").id,
        node(&t, "Halmazműveletek").id,
        node(&t, "Hasonlóság").id,
    );
    let mut i = input("X", TemakorFo::GondolkodasiModszerek, Some("Permutáció"));
    i.topic_ids = Some(vec![venn, halm]);
    let id = save(&mut store, &i);
    let p = store.get_problem(id).unwrap();
    assert_eq!(p.temakor_al.as_deref(), Some("Venn-ábrák"));
    assert_eq!(
        p.topics.iter().map(|r| r.id).collect::<Vec<_>>(),
        vec![venn, halm]
    );

    i.topic_ids = Some(vec![geo]);
    assert!(
        matches!(store.save_problem(&i), Err(StoreError::InvalidInput { field }) if field == "topic_ids")
    );

    // A plain re-save (no topic_ids) keeps both links because temakor_al still agrees.
    let mut again = input("X", TemakorFo::GondolkodasiModszerek, Some("Venn-ábrák"));
    again.id = Some(id);
    save(&mut store, &again);
    assert_eq!(store.get_problem(id).unwrap().topics.len(), 2);
}

#[test]
fn heading_paths_attach_under_anchors() {
    let mut store = Store::open_in_memory().unwrap();
    let fo = TemakorFo::GondolkodasiModszerek;
    let p = store.preview_topic_path(fo, &["Logikai szita".into()]).unwrap();
    assert_eq!(p.steps, vec![TopicAttach::Synonym]);
    assert_eq!(p.path.last().map(String::as_str), Some("Logikai szita"));
    assert_eq!(p.path[1], "Venn-ábrák");
    assert_eq!(p.node_id, None);

    let exact = store.preview_topic_path(fo, &["venn abrak".into()]).unwrap();
    assert_eq!(exact.steps, vec![TopicAttach::Existing]);
    assert!(exact.node_id.is_some());

    let fa = TemakorFo::FuggvenyekAnalizis;
    let sim = store
        .preview_topic_path(fa, &["II. Mértani sorozat".into(), "Vegyes feladatok".into()])
        .unwrap();
    assert_eq!(sim.steps, vec![TopicAttach::Synonym, TopicAttach::New]);

    let unknown = store
        .preview_topic_path(fo, &["Skatulyázás nélküli fejtörők".into()])
        .unwrap();
    assert_eq!(unknown.steps, vec![TopicAttach::New]);
    assert_eq!(unknown.path.len(), 2);

    // Resolving creates once; the same path resolves to the same node.
    let mut i = input("Szita", fo, None);
    i.topic_path = Some(vec!["Logikai szita".into(), "Három halmaz".into()]);
    let a = save(&mut store, &i);
    i.content_doc = doc("Szita 2");
    let b = save(&mut store, &i);
    let pa = store.get_problem(a).unwrap();
    assert_eq!(pa.temakor_al.as_deref(), Some("Három halmaz"));
    assert_eq!(pa.topics[0].path.len(), 4);
    assert_eq!(pa.topics, store.get_problem(b).unwrap().topics);
    let t = tree(&store);
    assert_eq!(node(&t, "Venn-ábrák").total_count, 2);
}

#[test]
fn search_filters_by_subtree_and_counts_follow_the_query() {
    let mut store = Store::open_in_memory().unwrap();
    let fo = TemakorFo::GondolkodasiModszerek;
    let mut i = input("szita egy", fo, None);
    i.topic_path = Some(vec!["Logikai szita".into()]);
    save(&mut store, &i);
    save(&mut store, &input("venn kettő", fo, Some("Venn-ábrák")));
    save(&mut store, &input("perm három", fo, Some("Permutáció")));
    let t = tree(&store);
    let venn = node(&t, "Venn-ábrák");
    assert_eq!((venn.direct_count, venn.total_count), (1, 2));
    let page = store
        .search(&SearchQuery {
            topic_id: Some(venn.id),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(page.total, 2);
    let counts = store
        .topic_tree(&SearchQuery {
            text: Some("kettő".into()),
            topic_id: Some(venn.id),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(node(&counts, "Venn-ábrák").total_count, 1);
    assert_eq!(node(&counts, "Permutáció").total_count, 0);
}

#[test]
fn rename_move_merge_delete_and_undo() {
    let mut store = Store::open_in_memory().unwrap();
    let fo = TemakorFo::GondolkodasiModszerek;
    let t = tree(&store);
    let venn = node(&t, "Venn-ábrák").id;
    let root = node(&t, fo.label_hu()).id;

    let a = store.create_topic(root, "Intervallumok", Some(9)).unwrap();
    assert_eq!(a.kind, TopicKind::Custom);
    assert!(matches!(
        store.create_topic(root, "intervallumok", None),
        Err(StoreError::InvalidInput { .. })
    ));
    let mut i = input("Intervallum feladat", fo, Some("Intervallumok"));
    let p = save(&mut store, &i);
    assert_eq!(store.get_problem(p).unwrap().topics[0].id, a.id);

    // Rename follows into temakor_al; undo restores it.
    store.rename_topic(a.id, "Számegyenes, intervallumok").unwrap();
    assert_eq!(al(&store, p).as_deref(), Some("Számegyenes, intervallumok"));
    assert_eq!(store.undo_topic_change().unwrap(), Some(TopicChangeKind::Rename));
    assert_eq!(al(&store, p).as_deref(), Some("Intervallumok"));
    assert!(matches!(
        store.rename_topic(root, "X"),
        Err(StoreError::InvalidInput { .. })
    ));

    // Move under the Venn anchor at the front; undo puts it back.
    store.move_topic(a.id, venn, Some(0)).unwrap();
    let t = tree(&store);
    assert_eq!(node(&t, "Intervallumok").parent_id, Some(venn));
    assert!(matches!(
        store.move_topic(venn, a.id, None),
        Err(StoreError::InvalidInput { .. })
    ));
    assert_eq!(store.undo_topic_change().unwrap(), Some(TopicChangeKind::Move));
    assert_eq!(node(&tree(&store), "Intervallumok").parent_id, Some(root));

    // Delete needs a target when problems sit in it; anchors cannot be deleted.
    assert!(
        matches!(store.delete_topic(a.id, None), Err(StoreError::InvalidInput { field }) if field == "move_problems_to")
    );
    assert!(matches!(
        store.delete_topic(venn, Some(root)),
        Err(StoreError::InvalidInput { .. })
    ));
    store.delete_topic(a.id, Some(venn)).unwrap();
    assert_eq!(al(&store, p).as_deref(), Some("Venn-ábrák"));
    assert!(tree(&store).iter().all(|n| n.name != "Intervallumok"));
    assert_eq!(store.undo_topic_change().unwrap(), Some(TopicChangeKind::Delete));
    let t = tree(&store);
    assert_eq!(node(&t, "Intervallumok").id, a.id);
    assert_eq!(al(&store, p).as_deref(), Some("Intervallumok"));
    assert_eq!(store.get_problem(p).unwrap().topics[0].id, a.id);

    // Merge a custom node with a same-named child into another node.
    let b = store.create_topic(root, "Halmazok", None).unwrap();
    let b_child = store.create_topic(b.id, "Gyakorlás", None).unwrap();
    let a_child = store.create_topic(a.id, "Gyakorlás", None).unwrap();
    i.content_doc = doc("Másik");
    i.topic_ids = Some(vec![b_child.id]);
    let q = save(&mut store, &i);
    store.merge_topics(b.id, a.id).unwrap();
    let t = tree(&store);
    assert!(t.iter().all(|n| n.id != b.id && n.id != b_child.id));
    assert_eq!(store.get_problem(q).unwrap().topics[0].id, a_child.id);
    assert!(
        matches!(store.merge_topics(venn, a.id), Err(StoreError::InvalidInput { field }) if field == "from")
    );
    assert_eq!(store.undo_topic_change().unwrap(), Some(TopicChangeKind::Merge));
    assert_eq!(store.get_problem(q).unwrap().topics[0].id, b_child.id);

    // Undo a create.
    assert_eq!(store.undo_topic_change().unwrap(), Some(TopicChangeKind::Create));
    assert!(tree(&store).iter().all(|n| n.id != a_child.id));
}

#[test]
fn depth_is_limited() {
    let mut store = Store::open_in_memory().unwrap();
    let t = tree(&store);
    let mut parent = node(&t, "Venn-ábrák").id; // level 2
    for name in ["A", "B", "C"] {
        parent = store.create_topic(parent, name, None).unwrap().id; // levels 3..5
    }
    assert!(
        matches!(store.create_topic(parent, "D", None), Err(StoreError::InvalidInput { field }) if field == "parent_id")
    );
}

#[test]
fn migration_0006_links_existing_problems() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("matek.db");
    {
        let conn = rusqlite::Connection::open(&path).unwrap();
        for sql in [
            include_str!("../migrations/0001_init.sql"),
            include_str!("../migrations/0002_erettsegi.sql"),
            include_str!("../migrations/0003_doc_types.sql"),
            include_str!("../migrations/0004_scoring_guide.sql"),
            include_str!("../migrations/0005_paper_identity_merges.sql"),
        ] {
            conn.execute_batch(sql).unwrap();
        }
        conn.pragma_update(None, "user_version", 5).unwrap();
        conn.execute_batch(
            r#"INSERT INTO problems (uuid, evfolyam, szint, temakor_fo, temakor_al, nehezseg, tipus, content_doc, content_hash)
               VALUES ('u1', 9, 'kozepszint', 'geometria', 'hasonlóság', 3, 'gyakorlo', '{"type":"doc"}', 'h1'),
                      ('u2', 9, 'kozepszint', 'geometria', 'Csonkagúla', 3, 'gyakorlo', '{"type":"doc"}', 'h2'),
                      ('u3', 9, 'kozepszint', 'geometria', NULL, 3, 'gyakorlo', '{"type":"doc"}', 'h3');"#,
        )
        .unwrap();
    }
    let store = Store::open(&path).unwrap();
    let t = tree(&store);
    assert_eq!(node(&t, "Hasonlóság").direct_count, 1);
    assert_eq!(node(&t, "Csonkagúla").kind, TopicKind::Custom);
    assert_eq!(node(&t, TemakorFo::Geometria.label_hu()).total_count, 3);
    let n: i64 = store
        .conn()
        .query_row("SELECT count(*) FROM problem_topics", [], |r| r.get(0))
        .unwrap();
    assert_eq!(n, 3);
}

#[test]
fn merge_carries_topic_links_and_split_gives_them_back() {
    let mut store = Store::open_in_memory().unwrap();
    let fo = TemakorFo::Geometria;
    let keep = save(&mut store, &input("Hivatalos szöveg", fo, Some("Hasonlóság")));
    let mut his = input("Saját másolat", fo, None);
    his.topic_path = Some(vec!["Hasonló háromszögek gyakorlása".into()]);
    let other = save(&mut store, &his);
    let his_node = store.get_problem(other).unwrap().topics[0].id;
    store
        .merge_problems(&hm_store::dedup::MergeRequest {
            canonical_id: keep,
            merged_id: other,
            absorb_tags: true,
            absorb_chapter_hint: true,
            absorb_figures: true,
            subset_part: None,
        })
        .unwrap();
    let topics: Vec<i32> = store
        .get_problem(keep)
        .unwrap()
        .topics
        .iter()
        .map(|t| t.id)
        .collect();
    assert_eq!(topics.len(), 2);
    assert_eq!(topics[1], his_node);
    assert_eq!(al(&store, keep).as_deref(), Some("Hasonlóság"));
    // The merged copy is hidden, so it is not counted twice.
    let t = tree(&store);
    assert_eq!(node(&t, fo.label_hu()).total_count, 1);
    store.split_merge(other).unwrap();
    assert_eq!(store.get_problem(keep).unwrap().topics.len(), 1);
}

#[test]
fn composer_candidates_filter_by_topic_subtree() {
    use hm_store::compose::CandidateFilter;
    let mut store = Store::open_in_memory().unwrap();
    let fo = TemakorFo::GondolkodasiModszerek;
    let a = save(&mut store, &input("venn egy", fo, Some("Venn-ábrák")));
    save(&mut store, &input("perm kettő", fo, Some("Permutáció")));
    let t = tree(&store);
    let venn = node(&t, "Venn-ábrák").id;
    let hits = store
        .compose_candidates(&CandidateFilter {
            topic_id: Some(venn),
            limit: 20,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(hits.iter().map(|p| p.id).collect::<Vec<_>>(), vec![a]);
    let all = store
        .compose_candidates(&CandidateFilter {
            limit: 20,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(all.len(), 2);
}
