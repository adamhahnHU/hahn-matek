//! SPEC §10.1 gate 2 (skeleton) — accent-insensitive FTS5 search combined with a `source_id` filter.
//! Phase 1 replaces the raw SQL with the `Store::search` API and adds the 20k-row latency benchmark.

#![allow(clippy::unwrap_used)] // helpers outside #[test] fns

use hm_store::{SCHEMA_VERSION, Store, search::fts_query};
use rusqlite::params;

fn seed(store: &Store) {
    let c = store.conn();
    c.execute_batch(
        "INSERT INTO sources (id, title, short_label, category, grade_hint) VALUES
           ('sokszinu-mat-10', 'Sokszínű Matematika 10.', 'Sokszínű 10.', 'tankonyv', 10),
           ('sajat-feladatok', 'Saját feladatok', 'Saját', 'sajat', NULL);",
    )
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
        c.execute(
            "INSERT INTO problems (id, uuid, evfolyam, szint, temakor_fo, temakor_al, nehezseg, tipus,
                                   source_id, content_doc, plain_text, content_hash)
             VALUES (?1, ?2, ?3, 'kozepszint', ?4, ?5, 2, 'gyakorlo', ?6, '{}', ?7, ?8)",
            params![
                id,
                format!("uuid-{id}"),
                grade,
                branch,
                sub,
                src,
                text,
                format!("hash-{id}")
            ],
        )
        .unwrap();
    }
}

fn search(store: &Store, query: &str, source: Option<&str>) -> Vec<i64> {
    let q = fts_query(query).expect("searchable query");
    let mut stmt = store
        .conn()
        .prepare(
            "SELECT p.id FROM problems_fts f JOIN problems p ON p.id = f.rowid
             WHERE problems_fts MATCH ?1 AND (?2 IS NULL OR p.source_id = ?2)
             ORDER BY p.id",
        )
        .unwrap();
    stmt.query_map(params![q, source], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

#[test]
fn migrations_reach_current_version() {
    let store = Store::open_in_memory().unwrap();
    let v: i64 = store
        .conn()
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .unwrap();
    assert_eq!(v, SCHEMA_VERSION);
}

#[test]
fn hungarian_queries_without_diacritics_find_accented_records() {
    let store = Store::open_in_memory().unwrap();
    seed(&store);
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
}

#[test]
fn search_combines_with_book_source_filter() {
    let store = Store::open_in_memory().unwrap();
    seed(&store);
    assert_eq!(search(&store, "diszkriminans", Some("sokszinu-mat-10")), vec![1]);
    assert_eq!(search(&store, "diszkriminans", Some("sajat-feladatok")), vec![5]);
    // Source title is indexed too: searching the book name finds its problems.
    assert_eq!(search(&store, "sokszinu", None), vec![1, 2]);
}

#[test]
fn fts_follows_updates_deletes_and_tags() {
    let store = Store::open_in_memory().unwrap();
    seed(&store);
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
    c.execute("DELETE FROM problem_tags WHERE problem_id = 2", [])
        .unwrap();
    assert!(search(&store, "osz", None).is_empty());

    c.execute("DELETE FROM problems WHERE id = 1", []).unwrap();
    assert_eq!(search(&store, "diszkriminans", None), vec![5]);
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
    let counts = store.counts().unwrap();
    assert_eq!((counts.problems, counts.sources, counts.inbox_pending), (0, 0, 0));
    assert_eq!(counts.worksheets, 0);
}
