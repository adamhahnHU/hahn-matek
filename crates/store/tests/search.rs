//! SPEC §10.1 gate 2 — accent-insensitive FTS5 search combined with book-source and Érettségi filters through
//! `Store::search`, the Addendum A ordering rules, source CRUD, and the 20k-row latency benchmark.
//!
//! Keyword rows are inserted with explicit `plain_text` (raw SQL) so the search gate does not depend on the
//! math-core plain-text extractor; Érettségi rows go through `Store::save_problem`.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::time::{Duration, Instant};

use hm_store::model::*;
use hm_store::{SCHEMA_VERSION, Store, StoreError};
use rusqlite::params;
use serde_json::json;

fn source(id: &str, title: &str, label: &str, category: SourceCategory) -> Source {
    Source {
        id: id.into(),
        title: title.into(),
        short_label: label.into(),
        category,
        kind: category.default_kind(),
        authors: None,
        grade_hint: None,
        edition_year: None,
        isbn: None,
        exam_year: None,
        exam_session: None,
        exam_level: None,
        exam_variant: None,
        exam_date: None,
        exam_variant_no: None,
        problem_count: 0,
    }
}

fn exam_source(year: u16, session: ExamSession, level: ExamLevel) -> Source {
    let s = match session {
        ExamSession::Majus => "majus",
        ExamSession::Oktober => "oktober",
        ExamSession::Februar => "februar",
    };
    let l = match level {
        ExamLevel::Kozep => "kozep",
        ExamLevel::Emelt => "emelt",
    };
    Source {
        exam_year: Some(year),
        exam_session: Some(session),
        exam_level: Some(level),
        ..source(
            &format!("erettsegi-{year}-{s}-{l}"),
            &format!("Érettségi {year}. {s} {l}"),
            "Érettségi",
            SourceCategory::Erettsegi,
        )
    }
}

fn seed(store: &mut Store) {
    store
        .save_source(&source(
            "sokszinu-mat-10",
            "Sokszínű Matematika 10.",
            "Sokszínű 10.",
            SourceCategory::Tankonyv,
        ))
        .unwrap();
    store
        .save_source(&source(
            "sajat-feladatok",
            "Saját feladatok",
            "Saját",
            SourceCategory::Sajat,
        ))
        .unwrap();
    let rows: [(i64, &str, i64, &str, &str, &str); 5] = [
        (
            1,
            "sokszinu-mat-10",
            10,
            "szamelmelet_algebra",
            "Másodfokú egyenletek",
            "Határozd meg a diszkrimináns értékét, majd oldd meg az egyenletet!",
        ),
        (
            2,
            "sokszinu-mat-10",
            10,
            "geometria",
            "Szögfüggvények",
            "Számítsd ki a szögfüggvény értékét a derékszögű háromszögben!",
        ),
        (
            3,
            "sajat-feladatok",
            12,
            "geometria",
            "Térgeometria",
            "Mekkora a henger térfogata, ha r = 3 cm és m = 5 cm?",
        ),
        (
            4,
            "sajat-feladatok",
            10,
            "szamelmelet_algebra",
            "Gyökvonás",
            "Hozd egyszerűbb alakra a gyökös kifejezést, majd add meg az ötödik hatványt!",
        ),
        (
            5,
            "sajat-feladatok",
            10,
            "szamelmelet_algebra",
            "Másodfokú egyenletek",
            "Mikor nulla a diszkrimináns? Vizsgáld a paraméter értékeit!",
        ),
    ];
    for (id, src, grade, branch, sub, text) in rows {
        store
            .conn()
            .execute(
                "INSERT INTO problems (id, uuid, evfolyam, szint, temakor_fo, temakor_al, nehezseg, tipus,
                                       source_id, content_doc, plain_text, content_hash)
                 VALUES (?1, ?2, ?3, 'kozepszint', ?4, ?5, 2, 'gyakorlo', ?6, ?7, ?8, ?9)",
                params![
                    id,
                    format!("uuid-{id}"),
                    grade,
                    branch,
                    sub,
                    src,
                    json!({"type": "doc", "content": [{"type": "paragraph", "content": [{"type": "text", "text": text}]}]})
                        .to_string(),
                    text,
                    format!("hash-{id}")
                ],
            )
            .unwrap();
    }
}

fn ids(page: &SearchPage) -> Vec<i32> {
    page.items.iter().map(|c| c.id).collect()
}

fn search(store: &Store, text: &str, source: Option<&str>) -> Vec<i32> {
    let page = store
        .search(&SearchQuery {
            text: Some(text.into()),
            source_id: source.map(str::to_string),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(page.total as usize, page.items.len());
    let mut v = ids(&page);
    v.sort_unstable();
    v
}

#[test]
fn migrations_reach_current_version() {
    let store = Store::open_in_memory().unwrap();
    let v: i64 = store
        .conn()
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .unwrap();
    assert_eq!(v, SCHEMA_VERSION);
    assert_eq!(SCHEMA_VERSION, 6);
}

#[test]
fn migration_0005_backs_up_v4_and_keeps_data() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("matek.db");
    {
        let conn = rusqlite::Connection::open(&path).unwrap();
        for sql in [
            include_str!("../migrations/0001_init.sql"),
            include_str!("../migrations/0002_erettsegi.sql"),
            include_str!("../migrations/0003_doc_types.sql"),
            include_str!("../migrations/0004_scoring_guide.sql"),
        ] {
            conn.execute_batch(sql).unwrap();
        }
        conn.pragma_update(None, "user_version", 4).unwrap();
        conn.execute_batch(
            "INSERT INTO sources (id, title, short_label, category, kind, exam_year, exam_session, exam_level)
             VALUES ('erettsegi-2011-majus-kozep','Érettségi 2011. május','Érettségi','erettsegi','erettsegi',
                     2011,'majus','kozep');",
        )
        .unwrap();
    }
    let backup = hm_store::backup_path(&path, 4);
    {
        let store = Store::open(&path).unwrap();
        assert!(
            backup.exists(),
            "a copy of the v4 database is kept before migrating"
        );
        let src = store.get_source("erettsegi-2011-majus-kozep").unwrap();
        assert_eq!(src.exam_year, Some(2011));
        let (variant, merged): (Option<String>, i64) = store
            .conn()
            .query_row(
                "SELECT exam_variant, (SELECT count(*) FROM problem_merges) FROM sources",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!((variant, merged), (None, 0));
        // The backup is a readable v4 database.
        let old = rusqlite::Connection::open(&backup).unwrap();
        let v: i64 = old.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
        assert_eq!(v, 4);
    }
    // The next start finds the database current and removes the backup.
    drop(Store::open(&path).unwrap());
    assert!(!backup.exists());
}

#[test]
fn migration_0002_backfills_kind_from_category() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("matek.db");
    {
        // A v1 database with sources of every category.
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch(include_str!("../migrations/0001_init.sql"))
            .unwrap();
        conn.pragma_update(None, "user_version", 1).unwrap();
        conn.execute_batch(
            "INSERT INTO sources (id, title, short_label, category) VALUES
               ('t1','T','T','tankonyv'), ('f1','F','F','feladatgyujtemeny'), ('e1','E','E','erettsegi'),
               ('s1','S','S','sajat'), ('x1','X','X','egyeb');",
        )
        .unwrap();
    }
    let store = Store::open(&path).unwrap();
    let kinds: Vec<(String, SourceKind)> = store
        .list_sources()
        .unwrap()
        .into_iter()
        .map(|s| (s.id, s.kind))
        .collect();
    for (id, kind) in [
        ("t1", SourceKind::Textbook),
        ("f1", SourceKind::Textbook),
        ("e1", SourceKind::Erettsegi),
        ("s1", SourceKind::Own),
        ("x1", SourceKind::Own),
    ] {
        assert!(kinds.contains(&(id.to_string(), kind)), "{id}: {kinds:?}");
    }
}

#[test]
fn migration_0003_drops_the_doc_type_check_and_keeps_worksheets() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("matek.db");
    let legacy_doc = json!({"subtitle": "x", "header_fields": ["name", "class"], "groups": []}).to_string();
    {
        // A v2 database where `doc_type` is still CHECK-constrained.
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch(include_str!("../migrations/0001_init.sql"))
            .unwrap();
        conn.execute_batch(include_str!("../migrations/0002_erettsegi.sql"))
            .unwrap();
        conn.pragma_update(None, "user_version", 2).unwrap();
        assert!(
            conn.execute(
                "INSERT INTO worksheets (uuid, title, doc_type, doc) VALUES ('u0', 'x', 'ropdolgozat', '{}')",
                [],
            )
            .is_err(),
            "v2 rejects other types"
        );
        conn.execute(
            "INSERT INTO worksheets (id, uuid, title, doc_type, doc, is_draft, created_at, updated_at)
             VALUES (41, 'u1', 'Régi témazáró', 'temazaro', ?1, 0, '2026-01-01T00:00:00.000Z', '2026-01-02T00:00:00.000Z'),
                    (42, 'u2', 'Régi gyakorló', 'gyakorlo', '{}', 1, '2026-01-01T00:00:00.000Z', '2026-01-03T00:00:00.000Z')",
            [&legacy_doc],
        )
        .unwrap();
    }
    let mut store = Store::open(&path).unwrap();
    let old = store.get_worksheet(41).unwrap();
    assert_eq!(old.uuid, "u1");
    assert_eq!(old.title, "Régi témazáró");
    assert_eq!(old.doc_type, DocType::TEMAZARO);
    assert!(!old.is_draft);
    assert_eq!(old.updated_at.as_deref(), Some("2026-01-02T00:00:00.000Z"));
    // The legacy per-sheet field list became the sheet's own header.
    let kinds: Vec<_> = old.doc.header_layout.unwrap().rows[0]
        .cells
        .iter()
        .map(|c| c.kind)
        .collect();
    assert_eq!(kinds, [HeaderCellKind::Name, HeaderCellKind::Class]);
    assert_eq!(store.get_worksheet(42).unwrap().doc_type, DocType::GYAKORLO);
    assert_eq!(store.latest_draft().unwrap().unwrap().id, Some(42));

    // Any type id is accepted now and round-trips; the uuid stays unique.
    let mut ws = worksheet("Röpi");
    ws.doc_type = DocType::new("heti-ropi-x7k2");
    let saved = store.save_worksheet(&ws).unwrap();
    assert_eq!(saved.doc_type.as_str(), "heti-ropi-x7k2");
    assert_eq!(
        store.list_worksheets().unwrap()[0].doc_type.as_str(),
        "heti-ropi-x7k2"
    );
    assert!(
        store
            .conn()
            .execute(
                "INSERT INTO worksheets (uuid, doc_type, doc) VALUES ('u1', 'temazaro', '{}')",
                []
            )
            .is_err()
    );
    assert!(
        store
            .conn()
            .execute(
                "INSERT INTO worksheets (uuid, doc_type, doc) VALUES ('u9', '', '{}')",
                []
            )
            .is_err()
    );
}

#[test]
fn hungarian_queries_without_diacritics_find_accented_records() {
    let mut store = Store::open_in_memory().unwrap();
    seed(&mut store);
    assert_eq!(search(&store, "diszkriminans", None), vec![1, 5]);
    assert_eq!(search(&store, "szogfuggveny", None), vec![2]);
    assert_eq!(search(&store, "terfogat", None), vec![3]);
    assert_eq!(search(&store, "masodfoku", None), vec![1, 5]); // via temakor_al
    // ő / ű (double acute) — the reason for remove_diacritics 2.
    assert_eq!(search(&store, "otodik", None), vec![4]);
    assert_eq!(search(&store, "egyszerubb", None), vec![4]);
    // Prefix + casing.
    assert_eq!(search(&store, "TERFOG", None), vec![3]);
    // Accented input still works.
    assert_eq!(search(&store, "térfogat", None), vec![3]);
    // Keyword search is ordered by relevance.
    let page = store
        .search(&SearchQuery {
            text: Some("diszkriminans".into()),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(page.ordering, Ordering::Relevance);
}

#[test]
fn search_combines_with_book_source_filter() {
    let mut store = Store::open_in_memory().unwrap();
    seed(&mut store);
    assert_eq!(search(&store, "diszkriminans", Some("sokszinu-mat-10")), vec![1]);
    assert_eq!(search(&store, "diszkriminans", Some("sajat-feladatok")), vec![5]);
    // Source title is indexed too: searching the book name finds its problems.
    assert_eq!(search(&store, "sokszinu", None), vec![1, 2]);
}

#[test]
fn filters_compose_and_default_order_is_newest_first() {
    let mut store = Store::open_in_memory().unwrap();
    seed(&mut store);
    let page = store.search(&SearchQuery::default()).unwrap();
    assert_eq!(page.ordering, Ordering::Newest);
    assert_eq!(ids(&page), vec![5, 4, 3, 2, 1]);
    assert_eq!(page.total, 5);

    let page = store
        .search(&SearchQuery {
            evfolyam: vec![10],
            temakor_fo: Some(TemakorFo::SzamelmeletAlgebra),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(ids(&page), vec![5, 4, 1]);

    // Paging: total is the full match count.
    let page = store
        .search(&SearchQuery {
            limit: 2,
            offset: 2,
            ..Default::default()
        })
        .unwrap();
    assert_eq!((page.total, ids(&page)), (5, vec![3, 2]));
    let page = store
        .search(&SearchQuery {
            limit: 2,
            offset: 10,
            ..Default::default()
        })
        .unwrap();
    assert_eq!((page.total, page.items.len()), (5, 0));

    // Cards carry the source badge.
    let card = store
        .search(&SearchQuery {
            text: Some("henger".into()),
            ..Default::default()
        })
        .unwrap()
        .items
        .remove(0);
    assert_eq!(card.source.unwrap().short_label, "Saját");
    assert!(!card.has_solution);
}

#[test]
fn fts_follows_updates_deletes_tags_and_source_renames() {
    let mut store = Store::open_in_memory().unwrap();
    seed(&mut store);
    let c = store.conn();
    c.execute("UPDATE problems SET plain_text = 'Kúp felszíne' WHERE id = 3", [])
        .unwrap();
    assert!(search(&store, "terfogat", None).is_empty());
    assert_eq!(search(&store, "kup", None), vec![3]);

    c.execute("INSERT INTO tags (id, name) VALUES (1, '2026/27 Ősz')", [])
        .unwrap();
    c.execute("INSERT INTO problem_tags (problem_id, tag_id) VALUES (2, 1)", [])
        .unwrap();
    assert_eq!(search(&store, "osz", None), vec![2]);
    let tagged = store
        .search(&SearchQuery {
            tag: Some("2026/27 ősz".into()),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(ids(&tagged), vec![2]);
    assert_eq!(tagged.items[0].cimkek, vec!["2026/27 Ősz".to_string()]);
    c.execute("DELETE FROM problem_tags WHERE problem_id = 2", [])
        .unwrap();
    assert!(search(&store, "osz", None).is_empty());

    c.execute("DELETE FROM problems WHERE id = 1", []).unwrap();
    assert_eq!(search(&store, "diszkriminans", None), vec![5]);

    // Renaming a book re-indexes its problems.
    let mut book = store.get_source("sokszinu-mat-10").unwrap();
    book.title = "Gondolkodni jó! Matematika 10.".into();
    book.short_label = "Gondolkodni jó 10.".into();
    store.save_source(&book).unwrap();
    assert!(search(&store, "sokszinu", None).is_empty());
    assert_eq!(search(&store, "gondolkodni", None), vec![2]);
}

#[test]
fn schema_rejects_invalid_metadata() {
    let store = Store::open_in_memory().unwrap();
    let bad_grade = store.conn().execute(
        "INSERT INTO problems (uuid, evfolyam, szint, temakor_fo, nehezseg, tipus, content_doc, content_hash)
         VALUES ('u', 8, 'kozepszint', 'geometria', 2, 'gyakorlo', '{}', 'h')",
        [],
    );
    assert!(bad_grade.is_err(), "grade 8 must be rejected");
    let bad_part = store.conn().execute(
        "INSERT INTO problems (uuid, evfolyam, szint, temakor_fo, nehezseg, tipus, content_doc, content_hash, exam_part)
         VALUES ('u', 12, 'kozepszint', 'geometria', 2, 'gyakorlo', '{}', 'h', 'III.')",
        [],
    );
    assert!(bad_part.is_err(), "unknown exam part must be rejected");
    let counts = store.counts().unwrap();
    assert_eq!((counts.problems, counts.sources, counts.inbox_pending), (0, 0, 0));
    assert_eq!(counts.worksheets, 0);
}

// ------------------------------------------------------------------ sources

#[test]
fn source_crud_and_validation() {
    let mut store = Store::open_in_memory().unwrap();
    let saved = store
        .save_source(&source(
            "",
            "Sokszínű Matematika 11.",
            "Sokszínű 11.",
            SourceCategory::Tankonyv,
        ))
        .unwrap();
    assert!(saved.id.starts_with("soksz"), "{}", saved.id);
    assert_eq!(saved.kind, SourceKind::Textbook);

    let err = |r: hm_store::Result<Source>| match r {
        Err(StoreError::InvalidInput { field }) => field,
        other => panic!("expected InvalidInput, got {other:?}"),
    };
    assert_eq!(
        err(store.save_source(&source("Rossz Azonosító", "X", "X", SourceCategory::Sajat))),
        "id"
    );
    assert_eq!(
        err(store.save_source(&source(
            "hosszu",
            "X",
            "Ez a rövid név bizony túl hosszú",
            SourceCategory::Sajat
        ))),
        "short_label"
    );
    let mut not_exam = source("konyv", "Könyv", "Könyv", SourceCategory::Tankonyv);
    not_exam.exam_year = Some(2011);
    assert_eq!(err(store.save_source(&not_exam)), "exam_year");

    // Deleting a source keeps its problems.
    store
        .save_source(&source(
            "sajat-feladatok",
            "Saját feladatok",
            "Saját",
            SourceCategory::Sajat,
        ))
        .unwrap();
    let p = store
        .save_problem(&input(Some("sajat-feladatok"), "Egyszerű feladat."))
        .unwrap()
        .problem;
    assert_eq!(store.get_source("sajat-feladatok").unwrap().problem_count, 1);
    store.delete_source("sajat-feladatok").unwrap();
    assert!(matches!(
        store.get_source("sajat-feladatok"),
        Err(StoreError::NotFound)
    ));
    assert!(matches!(
        store.delete_source("sajat-feladatok"),
        Err(StoreError::NotFound)
    ));
    assert_eq!(store.get_problem(p.id).unwrap().source_id, None);
}

// ------------------------------------------------------------------ problems

fn doc(text: &str) -> serde_json::Value {
    json!({"type": "doc", "content": [{"type": "paragraph", "content": [{"type": "text", "text": text}]}]})
}

fn input(source_id: Option<&str>, text: &str) -> ProblemInput {
    ProblemInput {
        id: None,
        evfolyam: 12,
        szint: Szint::Kozepszint,
        temakor_fo: TemakorFo::Geometria,
        temakor_al: Some("Térgeometria".into()),
        nehezseg: 3,
        tipus: Tipus::Gyakorlo,
        source_id: source_id.map(str::to_string),
        source_ref: None,
        chapter_hint: None,
        ajanlott_pontszam: Some(4),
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

#[test]
fn save_problem_validates_round_trips_and_reports_similar() {
    let mut store = Store::open_in_memory().unwrap();
    let mut bad = input(None, "x");
    bad.evfolyam = 8;
    assert!(
        matches!(store.save_problem(&bad), Err(StoreError::InvalidInput { field }) if field == "evfolyam")
    );
    let mut bad = input(None, "x");
    bad.nehezseg = 6;
    assert!(
        matches!(store.save_problem(&bad), Err(StoreError::InvalidInput { field }) if field == "nehezseg")
    );
    let bad = input(Some("nincs-ilyen"), "x");
    assert!(
        matches!(store.save_problem(&bad), Err(StoreError::InvalidInput { field }) if field == "source_id")
    );

    let mut first = input(None, "Mekkora a gömb térfogata?");
    first.cimkek = vec!["10.B".into(), "Javító".into(), "javító".into()];
    first.exam_part = Some(ExamPart::IIA);
    first.solution_doc = Some(doc("Modellmegoldás"));
    let saved = store.save_problem(&first).unwrap();
    assert_eq!(saved.similar_to, None);
    let p = saved.problem;
    assert_eq!(p.cimkek, vec!["10.B".to_string(), "Javító".to_string()]);
    assert_eq!(p.exam_part, Some(ExamPart::IIA));
    assert!(p.solution_doc.is_some());
    assert!(!p.uuid.is_empty());

    let second = store.save_problem(&first).unwrap();
    assert_eq!(second.similar_to, Some(p.id));

    // Update keeps id/uuid; NotFound for unknown ids.
    let mut edit = first.clone();
    edit.id = Some(p.id);
    edit.cimkek = vec![];
    edit.content_doc = doc("Mekkora a kocka felszíne?");
    let updated = store.save_problem(&edit).unwrap();
    assert_eq!(
        (updated.problem.id, updated.problem.uuid.clone()),
        (p.id, p.uuid.clone())
    );
    assert!(updated.problem.cimkek.is_empty());
    assert_eq!(updated.similar_to, None);
    edit.id = Some(9999);
    assert!(matches!(store.save_problem(&edit), Err(StoreError::NotFound)));

    store.delete_problem(p.id).unwrap();
    assert!(matches!(store.get_problem(p.id), Err(StoreError::NotFound)));
    assert!(matches!(store.delete_problem(p.id), Err(StoreError::NotFound)));
}

#[test]
fn facets_list_exam_years_subtopics_and_tags() {
    let mut store = Store::open_in_memory().unwrap();
    store
        .save_source(&exam_source(2011, ExamSession::Majus, ExamLevel::Kozep))
        .unwrap();
    store
        .save_source(&exam_source(2019, ExamSession::Oktober, ExamLevel::Kozep))
        .unwrap(); // no problems → not listed
    let mut p = input(Some("erettsegi-2011-majus-kozep"), "Kúp");
    p.temakor_al = Some("Csonkagúla".into());
    p.cimkek = vec!["Érettségi-felkészítés".into()];
    store.save_problem(&p).unwrap();
    let f = store.facets().unwrap();
    assert_eq!(f.exam_years, vec![2011]);
    assert_eq!(f.tags, vec!["Érettségi-felkészítés".to_string()]);
    for branch in TemakorFo::ALL {
        assert!(f.subtopics.iter().any(|s| s.temakor_fo == branch));
    }
    assert!(
        f.subtopics
            .iter()
            .any(|s| s.temakor_fo == TemakorFo::Geometria && s.name == "Csonkagúla")
    );
    assert!(
        f.subtopics
            .iter()
            .any(|s| s.temakor_fo == TemakorFo::SzamelmeletAlgebra && s.name == "Logaritmus azonosságai")
    );
}

// ------------------------------------------------------------------ Érettségi (Addendum A)

/// Two papers + one textbook problem; problems saved in scrambled order.
fn exam_bank(store: &mut Store) {
    store
        .save_source(&exam_source(2011, ExamSession::Majus, ExamLevel::Kozep))
        .unwrap();
    store
        .save_source(&exam_source(2024, ExamSession::Majus, ExamLevel::Kozep))
        .unwrap();
    store
        .save_source(&exam_source(2024, ExamSession::Oktober, ExamLevel::Kozep))
        .unwrap();
    store
        .save_source(&source("tk", "Tankönyv", "TK", SourceCategory::Tankonyv))
        .unwrap();
    let items = [
        ("erettsegi-2011-majus-kozep", 13, ExamPart::IIA, Szint::Kozepszint),
        ("erettsegi-2024-oktober-kozep", 2, ExamPart::I, Szint::Kozepszint),
        ("erettsegi-2011-majus-kozep", 2, ExamPart::I, Szint::Kozepszint),
        ("erettsegi-2024-majus-kozep", 16, ExamPart::IIB, Szint::Kozepszint),
        ("erettsegi-2011-majus-kozep", 17, ExamPart::IIB, Szint::Kozepszint),
        ("erettsegi-2024-majus-kozep", 3, ExamPart::I, Szint::Kozepszint),
    ];
    for (i, (src, num, part, szint)) in items.into_iter().enumerate() {
        let mut p = input(Some(src), &format!("Érettségi feladat {i}"));
        p.exam_number = Some(num);
        p.exam_part = Some(part);
        p.official_points = Some(num);
        p.szint = szint;
        store.save_problem(&p).unwrap();
    }
    store
        .save_problem(&input(Some("tk"), "Tankönyvi feladat"))
        .unwrap();
    store
        .save_problem(&input(None, "Forrás nélküli jegyzet"))
        .unwrap();
}

fn exam_numbers(page: &SearchPage) -> Vec<(String, u32)> {
    page.items
        .iter()
        .map(|c| (c.source.as_ref().unwrap().id.clone(), c.exam_number.unwrap()))
        .collect()
}

#[test]
fn scope_switcher_separates_erettsegi_from_library() {
    let mut store = Store::open_in_memory().unwrap();
    exam_bank(&mut store);
    let all = store.search(&SearchQuery::default()).unwrap();
    assert_eq!(all.total, 8);
    let library = store
        .search(&SearchQuery {
            scope: Scope::Library,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(library.total, 2, "textbook + sourceless note");
    assert!(
        library
            .items
            .iter()
            .all(|c| c.source.as_ref().is_none_or(|s| s.kind != SourceKind::Erettsegi))
    );
    let exams = store
        .search(&SearchQuery {
            scope: Scope::Erettsegi,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(exams.total, 6);
    // Érettségi cards show official points.
    assert!(exams.items.iter().all(|c| c.points == c.exam_number));
}

#[test]
fn erettsegi_scope_orders_chronologically() {
    let mut store = Store::open_in_memory().unwrap();
    exam_bank(&mut store);
    let page = store
        .search(&SearchQuery {
            scope: Scope::Erettsegi,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(page.ordering, Ordering::ExamChronological);
    let expect = [
        ("erettsegi-2024-majus-kozep", 3),
        ("erettsegi-2024-majus-kozep", 16),
        ("erettsegi-2024-oktober-kozep", 2),
        ("erettsegi-2011-majus-kozep", 2),
        ("erettsegi-2011-majus-kozep", 13),
        ("erettsegi-2011-majus-kozep", 17),
    ]
    .map(|(s, n)| (s.to_string(), n));
    assert_eq!(exam_numbers(&page), expect);
}

#[test]
fn single_paper_orders_by_exam_number_and_filters_compose() {
    let mut store = Store::open_in_memory().unwrap();
    exam_bank(&mut store);
    let by_source = store
        .search(&SearchQuery {
            scope: Scope::Erettsegi,
            source_id: Some("erettsegi-2011-majus-kozep".into()),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(by_source.ordering, Ordering::ExamPaper);
    let nums: Vec<u32> = by_source.items.iter().map(|c| c.exam_number.unwrap()).collect();
    assert_eq!(nums, vec![2, 13, 17]);
    let parts: Vec<ExamPart> = by_source.items.iter().map(|c| c.exam_part.unwrap()).collect();
    assert_eq!(parts, vec![ExamPart::I, ExamPart::IIA, ExamPart::IIB]);

    // Year + session + level selects one paper too.
    let by_fields = store
        .search(&SearchQuery {
            scope: Scope::Erettsegi,
            exam_year: Some(2024),
            exam_session: Some(ExamSession::Majus),
            exam_level: Some(ExamLevel::Kozep),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(by_fields.ordering, Ordering::ExamPaper);
    let nums: Vec<u32> = by_fields.items.iter().map(|c| c.exam_number.unwrap()).collect();
    assert_eq!(nums, vec![3, 16]);

    // Év alone, Időszak alone, Rész alone compose with the scope.
    let year = store
        .search(&SearchQuery {
            scope: Scope::Erettsegi,
            exam_year: Some(2024),
            ..Default::default()
        })
        .unwrap();
    assert_eq!((year.total, year.ordering), (3, Ordering::ExamChronological));
    let october = store
        .search(&SearchQuery {
            exam_session: Some(ExamSession::Oktober),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(october.total, 1);
    let part_i = store
        .search(&SearchQuery {
            scope: Scope::Erettsegi,
            exam_part: Some(ExamPart::I),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(part_i.total, 3);
    let emelt = store
        .search(&SearchQuery {
            exam_level: Some(ExamLevel::Emelt),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(emelt.total, 0);

    // A textbook source filter is not a "paper": newest first.
    let tk = store
        .search(&SearchQuery {
            source_id: Some("tk".into()),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(tk.ordering, Ordering::Newest);
}

// ------------------------------------------------------------------ worksheets

fn item(id: &str, points: Option<u32>) -> SheetItem {
    SheetItem {
        answers: None,
        id: id.into(),
        origin_problem_id: None,
        points,
        content_doc: doc("Feladat"),
        solution_doc: None,
        diagrams: vec![],
        meta: ItemMeta {
            evfolyam: 10,
            szint: Szint::Kozepszint,
            temakor_fo: TemakorFo::SzamelmeletAlgebra,
            temakor_al: None,
            nehezseg: 2,
            source_label: None,
        },
        pair_id: None,
        verification: None,
        scoring_guide: None,
        solution_origin: None,
        unreadable_answers: None,
    }
}

fn worksheet(title: &str) -> Worksheet {
    Worksheet {
        id: None,
        uuid: String::new(),
        title: title.into(),
        doc_type: DocType::Temazaro,
        doc: WorksheetDoc {
            subtitle: "Másodfokú egyenletek".into(),
            groups: vec![SheetGroup {
                id: "g1".into(),
                items: vec![item("a1", Some(5)), item("a2", Some(7)), item("a3", None)],
                generated_from: None,
            }],
            ..Default::default()
        },
        is_draft: true,
        updated_at: None,
    }
}

#[test]
fn worksheet_crud_duplicate_and_latest_draft() {
    let mut store = Store::open_in_memory().unwrap();
    assert!(store.latest_draft().unwrap().is_none());

    let first = store.save_worksheet(&worksheet("10.B témazáró")).unwrap();
    let id = first.id.unwrap();
    assert!(!first.uuid.is_empty());
    assert!(first.updated_at.is_some());
    assert_eq!(first.doc.groups.len(), 1);
    assert_eq!(first.doc.first_items().len(), 3);
    assert_eq!(store.get_worksheet(id).unwrap(), first);

    std::thread::sleep(Duration::from_millis(5));
    let mut second = worksheet("Gyakorló feladatsor");
    second.doc_type = DocType::Gyakorlo;
    let second = store.save_worksheet(&second).unwrap();
    assert_eq!(store.latest_draft().unwrap().unwrap().id, second.id);

    // Editing the older one makes it the latest draft again; the uuid is kept.
    std::thread::sleep(Duration::from_millis(5));
    let mut edited = first.clone();
    edited.uuid = String::new();
    edited.doc.groups.push(SheetGroup {
        id: "g2".into(),
        items: vec![SheetItem {
            pair_id: Some("a1".into()),
            ..item("b1", Some(5))
        }],
        generated_from: Some("g1".into()),
    });
    let edited = store.save_worksheet(&edited).unwrap();
    assert_eq!(edited.uuid, first.uuid);
    assert_eq!(store.latest_draft().unwrap().unwrap().id, Some(id));

    let list = store.list_worksheets().unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].id, id);
    assert_eq!(
        (list[0].item_count, list[0].total_points, list[0].has_group_b),
        (3, 12, true)
    );
    assert_eq!(list[0].group_count, 2);
    assert!(!list[1].has_group_b);
    assert_eq!(list[1].group_count, 1);

    // Finalized tests are not drafts.
    let mut final_test = edited.clone();
    final_test.is_draft = false;
    store.save_worksheet(&final_test).unwrap();
    assert_eq!(store.latest_draft().unwrap().unwrap().id, second.id);

    let copy = store.duplicate_worksheet(id).unwrap();
    assert_eq!(copy.title, "10.B témazáró (másolat)");
    assert_ne!(copy.id, Some(id));
    assert_ne!(copy.uuid, first.uuid);
    assert!(copy.is_draft);
    assert_eq!(copy.doc, final_test.doc);
    assert_eq!(store.counts().unwrap().worksheets, 3);

    store.delete_worksheet(id).unwrap();
    assert!(matches!(store.get_worksheet(id), Err(StoreError::NotFound)));
    assert!(matches!(store.delete_worksheet(id), Err(StoreError::NotFound)));
    assert!(matches!(store.duplicate_worksheet(id), Err(StoreError::NotFound)));
    let mut ghost = worksheet("x");
    ghost.id = Some(4242);
    assert!(matches!(store.save_worksheet(&ghost), Err(StoreError::NotFound)));
}

#[test]
fn settings_round_trip() {
    let mut store = Store::open_in_memory().unwrap();
    assert_eq!(store.get_setting("ui.scope").unwrap(), None);
    store.set_setting("ui.scope", "erettsegi").unwrap();
    store.set_setting("ui.scope", "library").unwrap();
    assert_eq!(store.get_setting("ui.scope").unwrap().as_deref(), Some("library"));
}

// ------------------------------------------------------------------ benchmark (gate 2)

const WORDS: &[&str] = &[
    "másodfokú",
    "egyenlet",
    "diszkrimináns",
    "háromszög",
    "szögfüggvény",
    "térfogat",
    "henger",
    "kúp",
    "valószínűség",
    "függvény",
    "logaritmus",
    "számtani",
    "mértani",
    "sorozat",
    "vektor",
    "kör",
    "egyenes",
    "parabola",
    "gyökvonás",
    "hatvány",
    "halmaz",
    "kombináció",
    "átlag",
    "medián",
    "szórás",
    "terület",
    "kerület",
    "hasonlóság",
    "oldja",
    "határozza",
    "számítsa",
    "ötödik",
    "egyszerűbb",
    "tört",
    "abszolútérték",
    "egyenlőtlenség",
    "derékszögű",
    "koszinusztétel",
];

/// 20 000 synthetic problems in one transaction (deterministic LCG).
fn bulk_bank(store: &mut Store) {
    for (id, title, cat) in [
        (
            "sokszinu-mat-9",
            "Sokszínű Matematika 9.",
            SourceCategory::Tankonyv,
        ),
        (
            "sokszinu-mat-10",
            "Sokszínű Matematika 10.",
            SourceCategory::Tankonyv,
        ),
        (
            "feladatgyujtemeny-1",
            "Matematika feladatgyűjtemény I.",
            SourceCategory::Feladatgyujtemeny,
        ),
        ("sajat-feladatok", "Saját feladatok", SourceCategory::Sajat),
    ] {
        store.save_source(&source(id, title, "Forrás", cat)).unwrap();
    }
    for y in 2005..2025u16 {
        store
            .save_source(&exam_source(y, ExamSession::Majus, ExamLevel::Kozep))
            .unwrap();
    }
    let sources: Vec<String> = store.list_sources().unwrap().into_iter().map(|s| s.id).collect();
    let branches = TemakorFo::ALL.map(|b| b.code());
    let mut seed: u64 = 0x2026_1128;
    let mut next = |n: usize| {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((seed >> 33) as usize) % n
    };
    let conn = store.conn();
    conn.execute_batch("BEGIN").unwrap();
    {
        let mut stmt = conn
            .prepare(
                "INSERT INTO problems (uuid, evfolyam, szint, temakor_fo, temakor_al, nehezseg, tipus, source_id,
                                       content_doc, plain_text, content_hash, exam_number, exam_part)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'gyakorlo', ?7, ?8, ?9, ?10, ?11, ?12)",
            )
            .unwrap();
        for i in 0..20_000 {
            let words: Vec<&str> = (0..24).map(|_| WORDS[next(WORDS.len())]).collect();
            let text = words.join(" ");
            let src = &sources[next(sources.len())];
            let exam = src.starts_with("erettsegi");
            stmt.execute(params![
                format!("bench-{i}"),
                9 + next(4) as i64,
                if next(3) == 0 { "emelt" } else { "kozepszint" },
                branches[next(5)],
                WORDS[next(WORDS.len())],
                1 + next(5) as i64,
                src,
                json!({"type": "doc", "content": [{"type": "paragraph", "content": [{"type": "text", "text": &text}]}]})
                    .to_string(),
                text,
                format!("h{i}"),
                exam.then(|| 1 + next(18) as i64),
                exam.then_some("I."),
            ])
            .unwrap();
        }
    }
    conn.execute_batch("COMMIT").unwrap();
}

fn timed(store: &Store, q: &SearchQuery) -> (Duration, SearchPage) {
    // Median of 5 runs (after one warm-up) keeps the gate stable on busy CI machines.
    let _ = store.search(q).unwrap();
    let mut runs: Vec<(Duration, SearchPage)> = (0..5)
        .map(|_| {
            let t = Instant::now();
            let page = store.search(q).unwrap();
            (t.elapsed(), page)
        })
        .collect();
    runs.sort_by_key(|r| r.0);
    runs.swap_remove(2)
}

#[test]
fn benchmark_20k_rows_filtered_keyword_search_under_50ms() {
    let mut store = Store::open_in_memory().unwrap();
    bulk_bank(&mut store);
    assert_eq!(store.counts().unwrap().problems, 20_000);
    let queries = [
        SearchQuery {
            text: Some("masodfoku egyenlet".into()),
            evfolyam: vec![10],
            ..Default::default()
        },
        SearchQuery {
            text: Some("terfogat".into()),
            scope: Scope::Library,
            temakor_fo: Some(TemakorFo::Geometria),
            ..Default::default()
        },
        SearchQuery {
            text: Some("diszkriminans".into()),
            source_id: Some("sokszinu-mat-10".into()),
            nehezseg: vec![2, 3],
            ..Default::default()
        },
        SearchQuery {
            text: Some("egyszerubb otodik".into()),
            szint: Some(Szint::Emelt),
            ..Default::default()
        },
        SearchQuery {
            scope: Scope::Erettsegi,
            exam_year: Some(2011),
            ..Default::default()
        },
        SearchQuery {
            text: Some("haromszog".into()),
            scope: Scope::Erettsegi,
            ..Default::default()
        },
        SearchQuery {
            evfolyam: vec![11, 12],
            temakor_fo: Some(TemakorFo::FuggvenyekAnalizis),
            ..Default::default()
        },
    ];
    for q in &queries {
        let (elapsed, page) = timed(&store, q);
        assert!(page.total > 0, "query matched nothing: {q:?}");
        assert!(page.items.len() <= 100);
        assert!(
            elapsed < Duration::from_millis(50),
            "search took {elapsed:?} for {q:?} ({} matches)",
            page.total
        );
    }
}
