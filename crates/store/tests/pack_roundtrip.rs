//! SPEC §10.2 gate 8 — Problem Pack (`*.hahnpack.zip`) round trip (ADR-006), plus the importer's dedup rules,
//! validation and transactionality.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io::Write;
use std::path::{Path, PathBuf};

use hm_store::model::*;
use hm_store::pack::{
    AssetTarget, DuplicatePolicy, ImportOptions, ImportProgress, ImportSummary, import_pack_zip,
    import_pack_zip_with, preview_pack_zip,
};
use hm_store::{PackError, Store, StoreError};
use serde_json::{Value, json};

/// 1×1 PNG.
const PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52, 0x00,
    0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f, 0x15, 0xc4, 0x89, 0x00,
    0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78, 0xda, 0x63, 0x64, 0x60, 0xf8, 0x5f, 0x0f, 0x00, 0x02,
    0x87, 0x01, 0x80, 0xeb, 0x47, 0xba, 0x92, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42,
    0x60, 0x82,
];
const SVG: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 60"><polygon points="5,55 95,55 5,5" fill="none" stroke="black" stroke-width="1"/></svg>"#;

fn manifest(schema_version: i64, problem_count: usize) -> Value {
    json!({
        "schema_version": schema_version,
        "pack_id": "sokszinu-mat-9-2026",
        "created_at": "2026-12-05T10:00:00Z",
        "source": {
            "id": "sokszinu-mat-9",
            "title": "Sokszínű Matematika 9.",
            "short_label": "Sokszínű 9.",
            "category": "tankonyv",
            "authors": "Bemutató szerzők (próbacsomag)",
            "grade_hint": 9,
            "edition_year": "2024",
            "isbn": null
        },
        "problem_count": problem_count
    })
}

/// Ten problems of a Hungarian textbook chapter; notation partly in "foreign" input form.
fn ten_problems() -> Vec<Value> {
    let mut v = Vec::new();
    let statements = [
        "Egy henger alapkörének sugara $3.5$ cm, magassága $10$ cm. Számítsd ki a henger térfogatát!",
        "Számítsd ki $\\tan 45^\\circ$ és $\\cot 45^\\circ$ értékét!",
        "Add meg a $P(2.5, -1)$ pont tükörképét az origóra!",
        "Oldd meg a $[1, 4]$ intervallumon: $2x - 3 = 1$.",
        "Az ábrán látható derékszögű háromszögben számítsd ki az átfogót!\n\n![háromszög](assets/haromszog.svg)",
        "Olvasd le a kocka hálójáról, melyik lap kerül szemben az $A$ lappal!\n\n![kockaháló](assets/kocka_halo.png)",
        "Írd fel a $2 * 3 + 4$ kifejezés értékét!",
        "Mekkora a kúp alkotója, ha $r = 6$ és $m = 8$?",
        "Hány részhalmaza van egy ötelemű halmaznak?",
        "Egy dobókockával dobunk. Mekkora a valószínűsége, hogy prímszámot dobunk?",
    ];
    for (i, st) in statements.iter().enumerate() {
        let mut p = json!({
            "external_id": format!("145/{}", i + 1),
            "evfolyam": 9,
            "szint": "kozepszint",
            "temakor_fo": "geometria",
            "temakor_al": "Térgeometria",
            "nehezseg": 1 + (i % 5),
            "tipus": "gyakorlo",
            "source_ref": format!("145. oldal / {}. feladat", i + 1),
            "chapter_hint": "VII. Másodfokú függvények és térgeometria",
            "ajanlott_pontszam": 4,
            "cimkek": ["9.A"],
            "statement_markdown_math": st,
            "solution_markdown_math": format!("Megoldás a(z) {}. feladathoz: $x = 3.5$.", i + 1),
        });
        if i == 5 {
            p["assets"] =
                json!([{ "path": "assets/kocka_halo.png", "role": "figure", "alt_hu": "Kocka hálója" }]);
        }
        if i == 7 {
            p["diagrams"] = json!([{
                "id": "kup",
                "width_mm": 50,
                "spec": {"kind": "shape", "shape": "cone", "a": 0, "b": 0, "c": 0, "h": 8, "r": 6, "angle_deg": 0,
                         "labels": {"r": "6", "m": "8"}, "vertex_labels": false, "show_height": true,
                         "show_radius": true}
            }]);
        }
        v.push(p);
    }
    v
}

fn write_zip(dir: &Path, name: &str, manifest: &Value, lines: &[Value]) -> PathBuf {
    let path = dir.join(name);
    let file = std::fs::File::create(&path).unwrap();
    let mut zip = zip::ZipWriter::new(file);
    let opts = zip::write::SimpleFileOptions::default();
    zip.start_file("manifest.json", opts).unwrap();
    zip.write_all(serde_json::to_string_pretty(manifest).unwrap().as_bytes())
        .unwrap();
    zip.start_file("problems.jsonl", opts).unwrap();
    for l in lines {
        zip.write_all(serde_json::to_string(l).unwrap().as_bytes())
            .unwrap();
        zip.write_all(b"\n").unwrap();
    }
    zip.start_file("assets/kocka_halo.png", opts).unwrap();
    zip.write_all(PNG).unwrap();
    zip.start_file("assets/haromszog.svg", opts).unwrap();
    zip.write_all(SVG.as_bytes()).unwrap();
    zip.finish().unwrap();
    path
}

fn import(store: &mut Store, zip: &Path, assets: &Path) -> (ImportSummary, Vec<ImportProgress>) {
    let mut events = Vec::new();
    let summary = import_pack_zip(store, zip, &AssetTarget::packs(assets), &mut |p| events.push(p)).unwrap();
    (summary, events)
}

fn search_ids(store: &Store, text: &str) -> Vec<i32> {
    store
        .search(&SearchQuery {
            text: Some(text.into()),
            ..Default::default()
        })
        .unwrap()
        .items
        .iter()
        .map(|c| c.id)
        .collect()
}

/// Every string in a document (text and math), concatenated.
fn doc_strings(v: &Value, out: &mut String) {
    match v {
        Value::String(s) => {
            out.push_str(s);
            out.push('\n');
        }
        Value::Array(a) => a.iter().for_each(|x| doc_strings(x, out)),
        Value::Object(o) => o.values().for_each(|x| doc_strings(x, out)),
        _ => {}
    }
}

#[test]
fn gate8_problem_pack_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let assets = dir.path().join("assets");
    let lines = ten_problems();
    let zip = write_zip(
        dir.path(),
        "sokszinu-9.hahnpack.zip",
        &manifest(1, lines.len()),
        &lines,
    );
    let mut store = Store::open(&dir.path().join("matek.db")).unwrap();

    let (summary, events) = import(&mut store, &zip, &assets);
    assert_eq!(summary.inserted, 10, "{summary:?}");
    assert!(summary.invalid.is_empty(), "{:?}", summary.invalid);
    assert_eq!(summary.summary_hu, "10 új feladat betöltve");
    assert_eq!(events.last(), Some(&ImportProgress { done: 10, total: 10 }));

    // Source registry record (kind derived from the category).
    let src = store.get_source("sokszinu-mat-9").unwrap();
    assert_eq!(src.title, "Sokszínű Matematika 9.");
    assert_eq!(
        (src.category, src.kind),
        (SourceCategory::Tankonyv, SourceKind::Textbook)
    );
    assert_eq!((src.grade_hint, src.problem_count), (Some(9), 10));

    // Assets copied content-addressed into assets/packs/ and registered as figures.
    let all = store
        .search(&SearchQuery {
            source_id: Some("sokszinu-mat-9".into()),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(all.total, 10);
    let mut asset_paths = Vec::new();
    let mut parametric = 0;
    for card in &all.items {
        for f in store.get_problem(card.id).unwrap().diagrams {
            match f {
                Figure::Asset { path, mime, .. } => {
                    assert!(path.starts_with("packs/"), "{path}");
                    assert!(assets.join(&path).is_file(), "{path} not copied");
                    asset_paths.push((path, mime));
                }
                Figure::Parametric { id, .. } => {
                    assert_eq!(id, "kup");
                    parametric += 1;
                }
            }
        }
    }
    asset_paths.sort();
    assert_eq!(asset_paths.len(), 2);
    assert!(
        asset_paths
            .iter()
            .any(|(p, m)| p.ends_with(".png") && m == "image/png")
    );
    assert!(
        asset_paths
            .iter()
            .any(|(p, m)| p.ends_with(".svg") && m == "image/svg+xml")
    );
    assert!(!std::fs::read(assets.join(&asset_paths[0].0)).unwrap().is_empty());
    assert_eq!(parametric, 1);
    let registered: i64 = store
        .conn()
        .query_row("SELECT count(*) FROM assets", [], |r| r.get(0))
        .unwrap();
    assert_eq!(registered, 2);
    // Pack Markdown references were rewritten to figure ids.
    let png_problem = store
        .get_problem(
            all.items
                .iter()
                .find(|c| {
                    c.figure_count == 1 && {
                        let p = store.get_problem(c.id).unwrap();
                        matches!(p.diagrams[0], Figure::Asset { ref mime, .. } if mime == "image/png")
                    }
                })
                .unwrap()
                .id,
        )
        .unwrap();
    let mut text = String::new();
    doc_strings(&png_problem.content_doc, &mut text);
    assert!(!text.contains("assets/kocka_halo.png"), "{text}");

    // FTS: book title, chapter and subtopic are searchable without diacritics; tags are indexed.
    assert_eq!(search_ids(&store, "sokszinu").len(), 10);
    assert_eq!(search_ids(&store, "masodfoku fuggvenyek").len(), 10);
    assert_eq!(search_ids(&store, "tergeometria").len(), 10);
    assert_eq!(store.facets().unwrap().tags, vec!["9.A".to_string()]);

    // Second import: zero duplicates inserted.
    let before = store.counts().unwrap();
    let (again, _) = import(&mut store, &zip, &assets);
    assert_eq!(again.inserted, 0);
    assert_eq!(again.updated, 0);
    assert_eq!(again.skipped_duplicates.len(), 10);
    assert_eq!(
        again.summary_hu,
        "Nincs új feladat a csomagban (10 már szerepelt a bankban)"
    );
    assert_eq!(store.counts().unwrap(), before);
    let registered: i64 = store
        .conn()
        .query_row("SELECT count(*) FROM assets", [], |r| r.get(0))
        .unwrap();
    assert_eq!(registered, 2);
}

/// Depends on the hm-math-core normalizer and plain-text extractor (fails while those are contract stubs).
#[test]
fn gate8_pack_notation_is_normalized_and_statement_text_searchable() {
    let dir = tempfile::tempdir().unwrap();
    let lines = ten_problems();
    let zip = write_zip(dir.path(), "p.hahnpack.zip", &manifest(1, lines.len()), &lines);
    let mut store = Store::open_in_memory().unwrap();
    import(&mut store, &zip, &dir.path().join("assets"));
    let mut all = String::new();
    for card in store.search(&SearchQuery::default()).unwrap().items {
        let p = store.get_problem(card.id).unwrap();
        doc_strings(&p.content_doc, &mut all);
        doc_strings(p.solution_doc.as_ref().unwrap(), &mut all);
    }
    assert!(all.contains("3{,}5"), "decimal comma");
    assert!(!all.contains("3.5"), "decimal period left in place");
    assert!(all.contains("\\operatorname{tg}") && all.contains("\\operatorname{ctg}"));
    assert!(!all.contains("\\tan") && !all.contains("\\cot"));
    let compact: String = all
        .replace("\\ ", "")
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    assert!(compact.contains("P(2{,}5;-1)"), "semicolon coordinates");
    assert!(compact.contains("[1;4]"), "semicolon interval");
    assert!(all.contains("\\cdot") && !all.contains("2 * 3"));
    // Statement text (plain_text) is indexed.
    assert_eq!(search_ids(&store, "henger terfogatat").len(), 1);
    assert_eq!(search_ids(&store, "valoszinusege").len(), 1);
}

#[test]
fn dedup_rules_update_keep_local_and_hash_duplicates() {
    let dir = tempfile::tempdir().unwrap();
    let assets = dir.path().join("assets");
    let mut store = Store::open_in_memory().unwrap();
    let lines = ten_problems();
    let zip = write_zip(dir.path(), "v1.hahnpack.zip", &manifest(1, 10), &lines);
    import(&mut store, &zip, &assets);
    let id_of = |store: &Store, ext: &str| -> i32 {
        store
            .conn()
            .query_row("SELECT id FROM problems WHERE external_id = ?1", [ext], |r| {
                r.get(0)
            })
            .unwrap()
    };

    // The teacher edits 145/2 locally.
    let edited_id = id_of(&store, "145/2");
    let p = store.get_problem(edited_id).unwrap();
    let input = ProblemInput {
        id: Some(p.id),
        evfolyam: p.evfolyam,
        szint: p.szint,
        temakor_fo: p.temakor_fo,
        temakor_al: p.temakor_al.clone(),
        nehezseg: p.nehezseg,
        tipus: p.tipus,
        source_id: p.source_id.clone(),
        source_ref: p.source_ref.clone(),
        chapter_hint: p.chapter_hint.clone(),
        ajanlott_pontszam: p.ajanlott_pontszam,
        exam_part: None,
        exam_number: None,
        official_points: None,
        exam_paper: None,
        cimkek: p.cimkek.clone(),
        content_doc: json!({"type": "doc", "content": [{"type": "paragraph", "content": [{"type": "text", "text": "Saját átírás"}]}]}),
        solution_doc: p.solution_doc.clone(),
        diagrams: p.diagrams.clone(),
        scoring_guide: None,
        solution_origin: None,
        topic_ids: None,
        topic_path: None,
    };
    store.save_problem(&input).unwrap();

    // v2 of the pack changes 145/1 and 145/2, copies 145/3's text under a new id, adds bad lines.
    let mut v2 = ten_problems();
    v2[0]["statement_markdown_math"] =
        json!("Egy henger sugara $4$ cm, magassága $9$ cm. Mekkora a térfogata?");
    v2[1]["statement_markdown_math"] = json!("Új szöveg a kiadótól.");
    let mut copy = v2[2].clone();
    copy["external_id"] = json!("146/1");
    v2.push(copy);
    v2.push(
        json!({"external_id": "146/2", "evfolyam": 8, "szint": "kozepszint", "temakor_fo": "geometria",
                   "nehezseg": 2, "tipus": "gyakorlo", "statement_markdown_math": "x"}),
    );
    v2.push(
        json!({"external_id": "146/3", "evfolyam": 9, "szint": "kozepszint", "temakor_fo": "geometria",
                   "nehezseg": 2, "tipus": "gyakorlo"}),
    );
    v2.push(
        json!({"external_id": "146/4", "evfolyam": 9, "szint": "kozepszint", "temakor_fo": "geometria",
                   "nehezseg": 2, "tipus": "gyakorlo", "statement_markdown_math": "![x](assets/nincs.png)"}),
    );
    v2.push(
        json!({"external_id": "146/5", "evfolyam": 9, "szint": "kozepszint", "temakor_fo": "geometria",
                   "nehezseg": 2, "tipus": "gyakorlo", "statement_markdown_math": "Rossz ábra",
                   "diagrams": [{"id": "d", "spec": {"kind": "triangle"}}]}),
    );
    let zip2 = write_zip(dir.path(), "v2.hahnpack.zip", &manifest(1, 14), &v2);
    let (s, _) = import(&mut store, &zip2, &assets);

    assert_eq!(s.inserted, 0, "{s:?}");
    assert_eq!(s.updated, 1);
    assert_eq!(s.kept_local, vec![(2, edited_id)]);
    // 8 unchanged lines + the copied text (duplicate of 145/3 by content hash).
    assert_eq!(s.skipped_duplicates.len(), 9);
    assert!(s.skipped_duplicates.contains(&(11, id_of(&store, "145/3"))));
    let invalid_lines: Vec<u32> = s.invalid.iter().map(|(l, _)| *l).collect();
    assert_eq!(invalid_lines, vec![12, 13, 14, 15]);
    assert_eq!(s.invalid[0].1, "Az évfolyam csak 9–12 lehet.");
    assert_eq!(s.invalid[1].1, "Hiányzik a feladat szövege.");
    assert_eq!(s.invalid[2].1, "Hiányzó ábrafájl: assets/nincs.png");
    assert!(s.invalid[3].1.contains("paraméteres ábra"));
    assert!(
        s.summary_hu
            .starts_with("Nincs új feladat a csomagban (9 már szerepelt a bankban, 1 frissítve")
    );
    assert!(s.summary_hu.contains("4 hibás sor kimaradt"));

    // The updated problem has the publisher's new text and counts as unedited again.
    let updated = store.get_problem(id_of(&store, "145/1")).unwrap();
    let mut text = String::new();
    doc_strings(&updated.content_doc, &mut text);
    assert!(text.contains("sugara"));
    let (h, o): (String, String) = store
        .conn()
        .query_row(
            "SELECT content_hash, origin_hash FROM problems WHERE id = ?1",
            [updated.id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(h, o);
    // The locally edited one is untouched.
    let mut text = String::new();
    doc_strings(&store.get_problem(edited_id).unwrap().content_doc, &mut text);
    assert!(text.contains("Saját átírás"));
}

#[test]
fn newer_pack_versions_and_fatal_errors_commit_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let lines = ten_problems();
    let mut store = Store::open_in_memory().unwrap();

    let zip = write_zip(dir.path(), "v2.hahnpack.zip", &manifest(2, 10), &lines);
    let err = import_pack_zip(&mut store, &zip, &AssetTarget::packs(dir.path()), &mut |_| {}).unwrap_err();
    match err {
        StoreError::Pack(p) => {
            assert_eq!(
                p.message_hu(),
                "Ez a feladatcsomag egy újabb programverzióhoz készült."
            )
        }
        other => panic!("{other:?}"),
    }

    // Not a zip at all.
    let bogus = dir.path().join("bogus.hahnpack.zip");
    std::fs::write(&bogus, b"nem zip").unwrap();
    assert!(matches!(
        import_pack_zip(&mut store, &bogus, &AssetTarget::packs(dir.path()), &mut |_| {}),
        Err(StoreError::Pack(PackError::Unreadable))
    ));

    // Asset directory cannot be created (a file is in the way) → whole pack rolled back.
    let blocker = dir.path().join("blocker");
    std::fs::write(&blocker, b"x").unwrap();
    let zip = write_zip(dir.path(), "ok.hahnpack.zip", &manifest(1, 10), &lines);
    let err = import_pack_zip(&mut store, &zip, &AssetTarget::packs(&blocker), &mut |_| {}).unwrap_err();
    assert!(matches!(err, StoreError::Pack(PackError::AssetWrite)), "{err:?}");
    let c = store.counts().unwrap();
    assert_eq!((c.problems, c.sources), (0, 0));
}

// ------------------------------------------------------------------ Phase 3: duplicate policies, preview, Érettségi

fn import_with(store: &mut Store, zip: &Path, assets: &Path, policy: DuplicatePolicy) -> ImportSummary {
    let options = ImportOptions {
        on_duplicate: policy,
        dry_run: false,
    };
    import_pack_zip_with(store, zip, &AssetTarget::packs(assets), options, &mut |_| {}).unwrap()
}

fn ext_id(store: &Store, ext: &str) -> Option<i32> {
    store
        .conn()
        .query_row("SELECT id FROM problems WHERE external_id = ?1", [ext], |r| {
            r.get(0)
        })
        .ok()
}

/// Teacher edits 145/2 locally; v2 of the pack changes 145/1 and 145/2.
fn edited_bank_and_v2(dir: &Path, store: &mut Store) -> (PathBuf, i32) {
    let assets = dir.join("assets");
    let zip = write_zip(dir, "v1.hahnpack.zip", &manifest(1, 10), &ten_problems());
    import(store, &zip, &assets);
    let edited = ext_id(store, "145/2").unwrap();
    let p = store.get_problem(edited).unwrap();
    let input = ProblemInput {
        id: Some(p.id),
        evfolyam: p.evfolyam,
        szint: p.szint,
        temakor_fo: p.temakor_fo,
        temakor_al: p.temakor_al.clone(),
        nehezseg: p.nehezseg,
        tipus: p.tipus,
        source_id: p.source_id.clone(),
        source_ref: p.source_ref.clone(),
        chapter_hint: p.chapter_hint.clone(),
        ajanlott_pontszam: p.ajanlott_pontszam,
        exam_part: None,
        exam_number: None,
        official_points: None,
        exam_paper: None,
        cimkek: p.cimkek.clone(),
        content_doc: json!({"type": "doc", "content": [{"type": "paragraph", "content": [{"type": "text", "text": "Saját átírás"}]}]}),
        solution_doc: p.solution_doc.clone(),
        diagrams: p.diagrams.clone(),
        scoring_guide: None,
        solution_origin: None,
        topic_ids: None,
        topic_path: None,
    };
    store.save_problem(&input).unwrap();
    let mut v2 = ten_problems();
    v2[0]["statement_markdown_math"] =
        json!("Egy henger sugara $4$ cm, magassága $9$ cm. Mekkora a térfogata?");
    v2[1]["statement_markdown_math"] = json!("Új szöveg a kiadótól.");
    (write_zip(dir, "v2.hahnpack.zip", &manifest(1, 10), &v2), edited)
}

fn text_of(store: &Store, id: i32) -> String {
    let mut t = String::new();
    doc_strings(&store.get_problem(id).unwrap().content_doc, &mut t);
    t
}

#[test]
fn duplicate_policy_skip_is_the_adr006_default() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open_in_memory().unwrap();
    let (v2, edited) = edited_bank_and_v2(dir.path(), &mut store);
    let s = import_with(&mut store, &v2, &dir.path().join("assets"), DuplicatePolicy::Skip);
    assert_eq!((s.inserted, s.updated), (0, 1), "{s:?}");
    assert_eq!(s.kept_local, vec![(2, edited)]);
    assert_eq!(s.skipped_duplicates.len(), 8);
    assert!(text_of(&store, edited).contains("Saját átírás"));
}

#[test]
fn duplicate_policy_update_overwrites_local_edits() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open_in_memory().unwrap();
    let (v2, edited) = edited_bank_and_v2(dir.path(), &mut store);
    let before = store.counts().unwrap().problems;
    let s = import_with(
        &mut store,
        &v2,
        &dir.path().join("assets"),
        DuplicatePolicy::Update,
    );
    assert_eq!((s.inserted, s.updated), (0, 2), "{s:?}");
    assert!(s.kept_local.is_empty());
    assert_eq!(s.skipped_duplicates.len(), 8);
    assert!(text_of(&store, edited).contains("Új szöveg a kiadótól"));
    assert_eq!(store.counts().unwrap().problems, before);
    // idempotent afterwards
    let again = import_with(
        &mut store,
        &v2,
        &dir.path().join("assets"),
        DuplicatePolicy::Update,
    );
    assert_eq!(
        (again.inserted, again.updated, again.skipped_duplicates.len()),
        (0, 0, 10)
    );
}

#[test]
fn duplicate_policy_keep_both_inserts_copies_with_fresh_identity() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open_in_memory().unwrap();
    let (v2, edited) = edited_bank_and_v2(dir.path(), &mut store);
    let before = store.counts().unwrap().problems;
    let s = import_with(
        &mut store,
        &v2,
        &dir.path().join("assets"),
        DuplicatePolicy::KeepBoth,
    );
    assert_eq!((s.inserted, s.updated), (2, 0), "{s:?}");
    assert_eq!(s.skipped_duplicates.len(), 8);
    assert_eq!(store.counts().unwrap().problems, before + 2);
    // originals untouched (incl. the local edit), copies under suffixed ids
    assert!(text_of(&store, edited).contains("Saját átírás"));
    assert!(text_of(&store, ext_id(&store, "145/1").unwrap()).contains("3{,}5"));
    assert!(text_of(&store, ext_id(&store, "145/1~2").unwrap()).contains("Mekkora a térfogata"));
    assert!(!text_of(&store, ext_id(&store, "145/1").unwrap()).contains("Mekkora a térfogata"));
    assert!(text_of(&store, ext_id(&store, "145/2~2").unwrap()).contains("Új szöveg"));
    assert!(s.warnings.iter().any(|(l, w)| *l == 1 && w.contains("145/1~2")));
    // re-import: the copies are recognised, nothing new
    let again = import_with(
        &mut store,
        &v2,
        &dir.path().join("assets"),
        DuplicatePolicy::KeepBoth,
    );
    assert_eq!(again.inserted, 0, "{again:?}");
    assert_eq!(store.counts().unwrap().problems, before + 2);
}

#[test]
fn preview_counts_match_the_import_and_write_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let assets = dir.path().join("assets");
    let mut lines = ten_problems();
    lines.push(
        json!({"external_id": "bad", "evfolyam": 9, "szint": "kozepszint", "temakor_fo": "geometria",
                      "nehezseg": 2, "tipus": "dolgozat", "statement_markdown_math": "x"}),
    );
    let zip = write_zip(dir.path(), "p.hahnpack.zip", &manifest(1, 11), &lines);
    let mut store = Store::open_in_memory().unwrap();

    let pv = preview_pack_zip(&mut store, &zip).unwrap();
    assert_eq!(pv.pack_id, "sokszinu-mat-9-2026");
    assert_eq!(pv.source_title, "Sokszínű Matematika 9.");
    assert!(pv.source_is_new);
    assert_eq!((pv.problem_count, pv.new_count, pv.duplicate_count), (11, 10, 0));
    assert_eq!(pv.invalid.len(), 1);
    assert_eq!(pv.invalid[0].0, 11);
    // nothing written: no rows, no source, no asset files
    let c = store.counts().unwrap();
    assert_eq!((c.problems, c.sources), (0, 0));
    assert!(!assets.exists());
    assert!(!Path::new("packs").exists());

    let s = import(&mut store, &zip, &assets).0;
    assert_eq!(s.inserted, pv.new_count);
    let pv2 = preview_pack_zip(&mut store, &zip).unwrap();
    assert!(!pv2.source_is_new);
    assert_eq!((pv2.new_count, pv2.duplicate_count), (0, 10));
}

#[test]
fn progress_is_reported_every_50_lines() {
    let dir = tempfile::tempdir().unwrap();
    let lines: Vec<Value> = (1..=120)
        .map(|i| {
            json!({"external_id": format!("p{i}"), "evfolyam": 10, "szint": "kozepszint",
                   "temakor_fo": "szamelmelet_algebra", "nehezseg": 1, "tipus": "gyakorlo",
                   "statement_markdown_math": format!("Számítsd ki: ${i} + {i}$")})
        })
        .collect();
    let zip = write_zip(dir.path(), "big.hahnpack.zip", &manifest(1, 120), &lines);
    let mut store = Store::open_in_memory().unwrap();
    let (s, events) = import(&mut store, &zip, &dir.path().join("assets"));
    assert_eq!(s.inserted, 120);
    let done: Vec<u32> = events.iter().map(|e| e.done).collect();
    assert_eq!(done, vec![50, 100, 120]);
    assert!(events.iter().all(|e| e.total == 120));
}

fn erettsegi_manifest() -> Value {
    json!({
        "schema_version": 1,
        "pack_id": "erettsegi-2024-majus-kozep",
        "created_at": "2026-12-05T10:00:00Z",
        "source": {
            "id": "erettsegi-2024-majus-kozep",
            "title": "Matematika érettségi 2024. május (középszint)",
            "short_label": "Érettségi 2024 máj.",
            "category": "erettsegi",
            "kind": "erettsegi",
            "exam_year": 2024,
            "exam_session": "majus",
            "exam_level": "kozep"
        },
        "problem_count": 2
    })
}

fn erettsegi_line(ext: &str, part: Value, number: Value, points: Value) -> Value {
    json!({"external_id": ext, "evfolyam": 12, "szint": "kozepszint", "temakor_fo": "szamelmelet_algebra",
           "nehezseg": 2, "tipus": "gyakorlo",
           "statement_markdown_math": format!("Érettségi feladat {ext}: $2x = 6$"),
           "exam_part": part, "exam_number": number, "official_points": points})
}

#[test]
fn erettsegi_fields_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let lines = vec![
        erettsegi_line("1", json!("I."), json!(1), json!(2)),
        erettsegi_line("13", json!("II/A."), json!(13), json!(12)),
    ];
    let zip = write_zip(dir.path(), "e.hahnpack.zip", &erettsegi_manifest(), &lines);
    let mut store = Store::open_in_memory().unwrap();
    let (s, _) = import(&mut store, &zip, &dir.path().join("assets"));
    assert_eq!(s.inserted, 2, "{s:?}");
    assert!(s.warnings.is_empty(), "{:?}", s.warnings);
    let src = store.get_source("erettsegi-2024-majus-kozep").unwrap();
    assert_eq!(src.kind, SourceKind::Erettsegi);
    assert_eq!(
        (src.exam_year, src.exam_session, src.exam_level),
        (Some(2024), Some(ExamSession::Majus), Some(ExamLevel::Kozep))
    );
    let p = store.get_problem(ext_id(&store, "13").unwrap()).unwrap();
    assert_eq!(
        (p.exam_part, p.exam_number, p.official_points),
        (Some(ExamPart::IIA), Some(13), Some(12))
    );
    let p = store.get_problem(ext_id(&store, "1").unwrap()).unwrap();
    assert_eq!(
        (p.exam_part, p.exam_number, p.official_points),
        (Some(ExamPart::I), Some(1), Some(2))
    );
}

#[test]
fn erettsegi_paper_identity_round_trips() {
    let dir = tempfile::tempdir().unwrap();
    let mut manifest = erettsegi_manifest();
    manifest["source"]["id"] = json!("erettsegi-2024-majus-kozep-id");
    manifest["source"]["exam_variant"] = json!("id");
    manifest["pack_id"] = json!("erettsegi-2024-majus-kozep-id");
    let zip = write_zip(
        dir.path(),
        "id.hahnpack.zip",
        &manifest,
        &[erettsegi_line("1", json!("I."), json!(1), json!(2))],
    );
    let mut store = Store::open_in_memory().unwrap();
    let (s, _) = import(&mut store, &zip, &dir.path().join("assets"));
    assert_eq!(s.inserted, 1, "{s:?}");
    let src = store.get_source("erettsegi-2024-majus-kozep-id").unwrap();
    assert_eq!(src.exam_variant, Some(ExamVariant::Id));
    assert_eq!(src.exam_date, None);

    // An unknown variant is refused with a Hungarian reason.
    manifest["source"]["exam_variant"] = json!("pot");
    let zip = write_zip(dir.path(), "bad.hahnpack.zip", &manifest, &[]);
    let err = import_pack_zip(
        &mut store,
        &zip,
        &AssetTarget::packs(&dir.path().join("assets")),
        &mut |_| {},
    )
    .unwrap_err();
    assert!(format!("{err:?}").contains("fajtája"), "{err:?}");
}

#[test]
fn invalid_erettsegi_values_are_rejected_with_hungarian_reasons() {
    let dir = tempfile::tempdir().unwrap();
    let lines = vec![
        erettsegi_line("1", json!("III."), json!(1), json!(2)),
        erettsegi_line("2", json!("I."), json!(31), json!(2)),
        erettsegi_line("3", json!("I."), json!(3), json!(-1)),
        erettsegi_line("4", json!("I."), json!(4), json!(2)),
    ];
    let zip = write_zip(dir.path(), "e.hahnpack.zip", &erettsegi_manifest(), &lines);
    let mut store = Store::open_in_memory().unwrap();
    let (s, _) = import(&mut store, &zip, &dir.path().join("assets"));
    assert_eq!(s.inserted, 1);
    assert_eq!(
        s.invalid,
        vec![
            (
                1,
                "Ismeretlen vizsgarész (I., II., II/A. vagy II/B. lehet).".to_string()
            ),
            (2, "A vizsgafeladat sorszáma csak 1–30 lehet.".to_string()),
            (
                3,
                "A hivatalos pontszám csak nemnegatív egész szám lehet.".to_string()
            ),
        ]
    );

    // manifest-level enums: the whole pack is rejected with a Hungarian reason
    for (key, value, expected) in [
        (
            "exam_session",
            json!("junius"),
            "az érettségi időszaka csak május, október vagy február lehet.",
        ),
        (
            "exam_level",
            json!("alap"),
            "az érettségi szintje csak közép- vagy emelt szint lehet.",
        ),
        (
            "kind",
            json!("tankonyv"),
            "ismeretlen forrástípus (tankönyv, érettségi, saját vagy feladatlap lehet).",
        ),
        (
            "exam_year",
            json!(1850),
            "az érettségi éve csak 1990 és 2100 közötti évszám lehet.",
        ),
    ] {
        let mut m = erettsegi_manifest();
        m["source"][key] = value;
        let zip = write_zip(dir.path(), "bad.hahnpack.zip", &m, &lines);
        let mut store = Store::open_in_memory().unwrap();
        let err =
            import_pack_zip(&mut store, &zip, &AssetTarget::packs(dir.path()), &mut |_| {}).unwrap_err();
        match err {
            StoreError::Pack(p) => assert_eq!(
                p.message_hu(),
                format!("A feladatcsomag adatlapja hibás: {expected}"),
                "{key}"
            ),
            other => panic!("{other:?}"),
        }
        assert_eq!(store.counts().unwrap().problems, 0);
    }
}

/// ADR-024 §5, both directions: the teacher's retyped copy came first; importing the official paper keeps the
/// official (fuller) version and merges the copy into it instead of skipping the official problem.
#[test]
fn official_paper_absorbs_an_earlier_teacher_copy() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open_in_memory().unwrap();
    let text = "Egy háromszög két szöge 40° és 75°. Hány fokos a harmadik szöge?";
    let copy = store
        .save_problem(&ProblemInput {
            id: None,
            evfolyam: 12,
            szint: Szint::Kozepszint,
            temakor_fo: TemakorFo::Geometria,
            temakor_al: None,
            nehezseg: 1,
            tipus: Tipus::Temazaro,
            source_id: None,
            source_ref: Some("3/2405/13.)".into()),
            chapter_hint: Some("Háromszögek".into()),
            ajanlott_pontszam: Some(2),
            exam_part: None,
            exam_number: None,
            official_points: None,
            exam_paper: None,
            cimkek: vec!["12.A".into()],
            content_doc: json!({"type": "doc", "content": [{"type": "paragraph", "content": [{"type": "text", "text": text}]}]}),
            solution_doc: None,
            diagrams: vec![],
            scoring_guide: None,
            solution_origin: None,
            topic_ids: None,
            topic_path: None,
        })
        .unwrap()
        .problem
        .id;
    let mut line = erettsegi_line("13", json!("II/A."), json!(13), json!(12));
    line["statement_markdown_math"] = json!(text);
    let mut manifest = erettsegi_manifest();
    manifest["problem_count"] = json!(1);
    let zip = write_zip(dir.path(), "e.hahnpack.zip", &manifest, &[line]);
    let (s, _) = import(&mut store, &zip, &dir.path().join("assets"));
    assert_eq!(s.inserted, 1, "{s:?}");
    assert!(s.skipped_duplicates.is_empty());
    assert!(
        s.warnings.iter().any(|(_, w)| w.contains("hiányosabb változata")),
        "{:?}",
        s.warnings
    );
    let official = ext_id(&store, "13").unwrap();
    assert_eq!(store.get_problem(copy).unwrap().merged_into, Some(official));
    let p = store.get_problem(official).unwrap();
    assert_eq!(p.cimkek, ["12.A"]);
    assert_eq!(p.chapter_hint.as_deref(), Some("Háromszögek"));

    // Importing the same paper again changes nothing.
    let (again, _) = import(&mut store, &zip, &dir.path().join("assets"));
    assert_eq!(
        (again.inserted, again.skipped_duplicates.len()),
        (0, 1),
        "{again:?}"
    );
}

#[test]
fn pack_topic_path_places_problems_in_the_tree() {
    let dir = tempfile::tempdir().unwrap();
    let assets = dir.path().join("assets");
    let mut lines = ten_problems();
    lines.truncate(3);
    lines[0]["topic_path"] = json!(["Térgeometria", "Hengerek"]);
    lines[1]["topic_path"] = json!(["Térgeometria", "Hengerek"]);
    // lines[2] has no topic_path: it follows temakor_al as before
    let zip = write_zip(dir.path(), "t.hahnpack.zip", &manifest(1, lines.len()), &lines);
    let mut store = Store::open(&dir.path().join("matek.db")).unwrap();
    let (summary, _) = import(&mut store, &zip, &assets);
    assert_eq!(summary.inserted, 3, "{summary:?}");
    assert!(summary.invalid.is_empty(), "{:?}", summary.invalid);

    let ids: Vec<i32> = ["145/1", "145/2", "145/3"]
        .iter()
        .map(|e| ext_id(&store, e).unwrap())
        .collect();
    let a = store.get_problem(ids[0]).unwrap();
    let b = store.get_problem(ids[1]).unwrap();
    let c = store.get_problem(ids[2]).unwrap();
    assert_eq!(
        a.topics[0].path[1..],
        ["Térgeometria", "Hengerek"],
        "{:?}",
        a.topics
    );
    assert_eq!(a.topics[0].id, b.topics[0].id);
    assert_eq!(a.temakor_al.as_deref(), Some("Hengerek"));
    assert_ne!(c.topics[0].id, a.topics[0].id);
    assert_eq!(c.temakor_al.as_deref(), Some("Térgeometria"));
}
