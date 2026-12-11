//! Duplicate detection, completeness order and reversible merges (ADR-024 §3–5).
#![allow(clippy::unwrap_used)]

use hm_store::dedup::{DuplicateSignal, FullerReason, MergeRequest};
use hm_store::model::*;
use hm_store::{Store, StoreError};
use serde_json::json;

fn doc(text: &str) -> serde_json::Value {
    json!({"type": "doc", "content": [{"type": "paragraph", "content": [{"type": "text", "text": text}]}]})
}

fn paper(store: &mut Store) -> String {
    let id = "erettsegi-2005-majus-kozep-0528".to_string();
    store
        .save_source(&Source {
            id: id.clone(),
            title: "Érettségi 2005. május 28. – Középszint".into(),
            short_label: "Érettségi".into(),
            category: SourceCategory::Erettsegi,
            kind: SourceCategory::Erettsegi.default_kind(),
            authors: None,
            grade_hint: None,
            edition_year: None,
            isbn: None,
            exam_year: Some(2005),
            exam_session: Some(ExamSession::Majus),
            exam_level: Some(ExamLevel::Kozep),
            exam_variant: None,
            exam_date: Some("2005-05-28".into()),
            exam_variant_no: Some(2),
            problem_count: 0,
        })
        .unwrap();
    id
}

fn input(text: &str) -> ProblemInput {
    ProblemInput {
        id: None,
        evfolyam: 12,
        szint: Szint::Kozepszint,
        temakor_fo: TemakorFo::Geometria,
        temakor_al: None,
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

fn save(store: &mut Store, i: &ProblemInput) -> i32 {
    store.save_problem(i).unwrap().problem.id
}

const RECT: &str = "Egy téglalap két oldalának aránya 3 : 5, kerülete 48 cm. Mekkora a területe?";

fn search_ids(store: &Store) -> Vec<i32> {
    store
        .search(&SearchQuery::default())
        .unwrap()
        .items
        .iter()
        .map(|c| c.id)
        .collect()
}

#[test]
fn exam_key_and_hash_together_are_automatic_and_the_official_version_is_fuller() {
    let mut store = Store::open_in_memory().unwrap();
    let paper = paper(&mut store);
    let mut official = input(RECT);
    official.source_id = Some(paper.clone());
    official.exam_number = Some(7);
    official.solution_doc = Some(doc("A terület 135 cm²."));
    official.solution_origin = Some(SolutionOrigin::Official);
    let official_id = save(&mut store, &official);

    // The teacher's coded copy: same paper and number, same text, no solution.
    let mut copy = input(RECT);
    copy.source_ref = Some("3/050528/7.)".into());
    copy.exam_paper = Some(paper.clone());
    copy.exam_number = Some(7);
    let found = store.find_duplicates(&copy).unwrap();
    assert_eq!(found.len(), 1);
    let m = &found[0];
    assert_eq!(m.problem_id, official_id);
    assert_eq!(
        m.signals,
        [DuplicateSignal::ExamKey, DuplicateSignal::ContentHash]
    );
    assert!(m.automatic && m.existing_is_fuller);
    assert_eq!(m.reason, FullerReason::OfficialSolution);
    assert_eq!(m.similarity, 100);

    // Only the exam key (retyped differently): reported, but not automatic.
    let mut retyped = input("Számítsd ki a téglalap területét!");
    retyped.exam_paper = Some(paper);
    retyped.exam_number = Some(7);
    let found = store.find_duplicates(&retyped).unwrap();
    assert_eq!(found[0].signals, [DuplicateSignal::ExamKey]);
    assert!(!found[0].automatic);
}

#[test]
fn near_matches_need_the_same_numbers() {
    let mut store = Store::open_in_memory().unwrap();
    let a = save(&mut store, &input(RECT));
    save(
        &mut store,
        &input("Egy téglalap két oldalának aránya 3 : 5, kerülete 60 cm. Mekkora a területe?"),
    );
    save(
        &mut store,
        &input("Oldd meg a valós számok halmazán: x² − 5x + 6 = 0."),
    );
    // Retyped: other punctuation and spacing, no accents on one word, a missing question mark.
    let near = input("Egy teglalap két oldalának aránya 3:5; kerülete 48 cm! Mekkora a területe");
    let found = store.find_duplicates(&near).unwrap();
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].problem_id, a);
    assert_eq!(found[0].signals, [DuplicateSignal::NearMatch]);
    assert!(found[0].similarity >= 80);
    assert!(found[0].existing_is_fuller, "equal: the stored (older) one stays");
    assert_eq!(found[0].reason, FullerReason::Older);
}

#[test]
fn merge_hides_absorbs_and_split_restores_exactly() {
    let mut store = Store::open_in_memory().unwrap();
    let mut full = input(RECT);
    full.solution_doc = Some(doc("135 cm²"));
    full.cimkek = vec!["Geometria".into()];
    let keep = save(&mut store, &full);
    let mut poor = input(RECT);
    poor.cimkek = vec!["10.B".into(), "geometria".into()];
    poor.chapter_hint = Some("Síkidomok".into());
    poor.diagrams = vec![Figure::Asset {
        id: "fig-1".into(),
        path: "import/abra.png".into(),
        mime: "image/png".into(),
        alt_hu: None,
        width_mm: None,
    }];
    let other = save(&mut store, &poor);

    let pairs = store.find_all_duplicates().unwrap();
    assert_eq!(pairs.len(), 1);
    assert_eq!((pairs[0].keep_id, pairs[0].other_id), (keep, other));
    assert_eq!(pairs[0].reason, FullerReason::HasSolution);

    let preview = store.merge_preview(other, keep).unwrap();
    assert_eq!((preview.keep_id, preview.other_id), (keep, other));
    assert_eq!(preview.tags, ["10.B"]);
    assert_eq!(preview.chapter_hint.as_deref(), Some("Síkidomok"));
    assert_eq!(preview.figures, 1);

    let before = store.get_problem(keep).unwrap();
    store
        .merge_problems(&MergeRequest {
            canonical_id: keep,
            merged_id: other,
            absorb_tags: true,
            absorb_chapter_hint: true,
            absorb_figures: true,
            subset_part: None,
        })
        .unwrap();
    let merged = store.get_problem(keep).unwrap();
    assert_eq!(merged.cimkek, ["10.B", "Geometria"]);
    assert_eq!(merged.chapter_hint.as_deref(), Some("Síkidomok"));
    assert_eq!(merged.diagrams.len(), 1);
    assert_eq!(hm_math_core::doc::figure_refs(&merged.content_doc), ["fig-1"]);
    assert_eq!(store.get_problem(other).unwrap().merged_into, Some(keep));
    assert_eq!(search_ids(&store), [keep], "the merged copy is hidden");
    assert!(store.find_all_duplicates().unwrap().is_empty());
    let variants = store.merged_variants(keep).unwrap();
    assert_eq!(variants.len(), 1);
    assert_eq!(variants[0].card.id, other);

    // A merged problem cannot be merged again.
    let third = save(&mut store, &input("Teljesen más feladat a körről."));
    let again = MergeRequest {
        canonical_id: third,
        merged_id: other,
        absorb_tags: false,
        absorb_chapter_hint: false,
        absorb_figures: false,
        subset_part: None,
    };
    assert!(matches!(
        store.merge_problems(&again),
        Err(StoreError::InvalidInput { .. })
    ));

    store.split_merge(other).unwrap();
    let after = store.get_problem(keep).unwrap();
    assert_eq!(after.cimkek, before.cimkek);
    assert_eq!(after.chapter_hint, before.chapter_hint);
    assert_eq!(after.diagrams, before.diagrams);
    assert_eq!(after.content_doc, before.content_doc);
    assert_eq!(store.get_problem(other).unwrap().merged_into, None);
    assert!(store.merged_variants(keep).unwrap().is_empty());
    let mut ids = search_ids(&store);
    ids.sort_unstable();
    assert_eq!(ids, [keep, other, third]);
    assert!(matches!(store.split_merge(other), Err(StoreError::NotFound)));
}

#[test]
fn dismissed_pairs_are_not_proposed_again() {
    let mut store = Store::open_in_memory().unwrap();
    let a = save(&mut store, &input(RECT));
    let b = save(&mut store, &input(RECT));
    assert_eq!(store.problem_duplicates(b).unwrap()[0].problem_id, a);
    store.dismiss_duplicate(b, a).unwrap();
    store.dismiss_duplicate(a, b).unwrap(); // idempotent, either order
    assert!(store.problem_duplicates(b).unwrap().is_empty());
    assert!(store.find_all_duplicates().unwrap().is_empty());
}

#[test]
fn subset_part_is_recorded_and_validated() {
    let mut store = Store::open_in_memory().unwrap();
    let a = save(
        &mut store,
        &input("a) Oldd meg! b) Ábrázold! c) Számold ki a területét!"),
    );
    let b = save(&mut store, &input("Számold ki a területét!"));
    let mut req = MergeRequest {
        canonical_id: a,
        merged_id: b,
        absorb_tags: false,
        absorb_chapter_hint: false,
        absorb_figures: false,
        subset_part: Some("cc".into()),
    };
    assert!(
        matches!(store.merge_problems(&req), Err(StoreError::InvalidInput { field }) if field == "subset_part")
    );
    req.subset_part = Some("C".into());
    store.merge_problems(&req).unwrap();
    assert_eq!(
        store.merged_variants(a).unwrap()[0].subset_part.as_deref(),
        Some("c")
    );
}

fn req(canonical_id: i32, merged_id: i32) -> MergeRequest {
    MergeRequest {
        canonical_id,
        merged_id,
        absorb_tags: true,
        absorb_chapter_hint: true,
        absorb_figures: true,
        subset_part: None,
    }
}

#[test]
fn copies_merged_with_each_other_still_merge_into_the_official_problem() {
    let mut store = Store::open_in_memory().unwrap();
    let mut copy = input(RECT);
    copy.cimkek = vec!["10.B".into()];
    let a = save(&mut store, &copy);
    copy.cimkek = vec!["11.C".into()];
    let b = save(&mut store, &copy);
    store.merge_problems(&req(a, b)).unwrap();
    let mut official = input(RECT);
    official.solution_doc = Some(doc("135 cm²"));
    official.solution_origin = Some(SolutionOrigin::Official);
    let c = save(&mut store, &official);

    let pairs = store.find_all_duplicates().unwrap();
    assert_eq!((pairs[0].keep_id, pairs[0].other_id), (c, a));
    store.merge_problems(&req(c, a)).unwrap();
    let mut variants: Vec<i32> = store
        .merged_variants(c)
        .unwrap()
        .iter()
        .map(|v| v.card.id)
        .collect();
    variants.sort_unstable();
    assert_eq!(variants, [a, b], "b followed a to the official problem");
    assert_eq!(store.get_problem(b).unwrap().merged_into, Some(c));
    assert_eq!(store.get_problem(c).unwrap().cimkek, ["10.B", "11.C"]);
    // Splitting b removes nothing from c (what b added lives on a); splitting a takes a's tags back.
    store.split_merge(b).unwrap();
    assert_eq!(store.get_problem(c).unwrap().cimkek, ["10.B", "11.C"]);
    store.split_merge(a).unwrap();
    assert!(store.get_problem(c).unwrap().cimkek.is_empty());
    assert_eq!(
        store.get_problem(a).unwrap().cimkek,
        ["10.B", "11.C"],
        "nothing was lost"
    );
}

#[test]
fn split_keeps_a_figure_edited_after_the_merge() {
    let mut store = Store::open_in_memory().unwrap();
    let mut full = input(RECT);
    full.solution_doc = Some(doc("135 cm²"));
    let keep = save(&mut store, &full);
    let mut poor = input(RECT);
    let asset = |alt: &str| Figure::Asset {
        id: "fig-1".into(),
        path: "import/abra.png".into(),
        mime: "image/png".into(),
        alt_hu: Some(alt.into()),
        width_mm: None,
    };
    poor.diagrams = vec![asset("régi")];
    let other = save(&mut store, &poor);
    store.merge_problems(&req(keep, other)).unwrap();

    // The teacher edits the absorbed figure and moves its node into a list.
    let mut p = store.get_problem(keep).unwrap();
    let mut edited = input(RECT);
    edited.id = Some(keep);
    edited.solution_doc = p.solution_doc.take();
    edited.diagrams = vec![asset("javított")];
    edited.content_doc = json!({"type": "doc", "content": [
        {"type": "paragraph", "content": [{"type": "text", "text": RECT}]},
        {"type": "bulletList", "content": [{"type": "listItem", "content": [
            {"type": "figure", "attrs": {"ref": "fig-1"}}]}]}
    ]});
    store.save_problem(&edited).unwrap();
    store.split_merge(other).unwrap();
    let after = store.get_problem(keep).unwrap();
    assert_eq!(
        after.diagrams,
        vec![asset("javított")],
        "the edited figure exists only here: it stays"
    );
    assert_eq!(hm_math_core::doc::figure_refs(&after.content_doc), ["fig-1"]);
}

#[test]
fn split_removes_an_unchanged_figure_wherever_its_node_was_moved() {
    let mut store = Store::open_in_memory().unwrap();
    let mut full = input(RECT);
    full.solution_doc = Some(doc("135 cm²"));
    let keep = save(&mut store, &full);
    let mut poor = input(RECT);
    poor.diagrams = vec![Figure::Asset {
        id: "fig-1".into(),
        path: "import/abra.png".into(),
        mime: "image/png".into(),
        alt_hu: None,
        width_mm: None,
    }];
    let other = save(&mut store, &poor);
    let before = store.get_problem(keep).unwrap();
    store.merge_problems(&req(keep, other)).unwrap();
    let merged = store.get_problem(keep).unwrap();
    let mut moved = input(RECT);
    moved.id = Some(keep);
    moved.solution_doc = merged.solution_doc.clone();
    moved.diagrams = merged.diagrams.clone();
    moved.content_doc = json!({"type": "doc", "content": [
        {"type": "paragraph", "content": [{"type": "text", "text": RECT}]},
        {"type": "bulletList", "content": [{"type": "listItem", "content": [
            {"type": "figure", "attrs": {"ref": "fig-1"}}]}]}
    ]});
    store.save_problem(&moved).unwrap();
    store.split_merge(other).unwrap();
    let after = store.get_problem(keep).unwrap();
    assert_eq!(after.diagrams, before.diagrams);
    assert!(
        hm_math_core::doc::figure_refs(&after.content_doc).is_empty(),
        "no dangling figure node"
    );
}

#[test]
fn deleting_a_canonical_problem_brings_its_variants_back() {
    let mut store = Store::open_in_memory().unwrap();
    let a = save(&mut store, &input(RECT));
    let b = save(&mut store, &input(RECT));
    store.merge_problems(&req(a, b)).unwrap();
    store.delete_problem(a).unwrap();
    assert_eq!(store.get_problem(b).unwrap().merged_into, None);
    assert_eq!(search_ids(&store), [b]);
}

#[test]
fn an_exam_paper_link_can_be_removed() {
    let mut store = Store::open_in_memory().unwrap();
    let mut i = input(RECT);
    i.exam_paper = Some("erettsegi-2005-majus-kozep-0528".into());
    i.exam_number = Some(7);
    let id = save(&mut store, &i);
    i.id = Some(id);
    i.exam_paper = None; // omitted: kept
    assert!(store.save_problem(&i).unwrap().problem.exam_paper.is_some());
    i.exam_paper = Some(String::new()); // "": removed
    assert_eq!(store.save_problem(&i).unwrap().problem.exam_paper, None);
}
