//! Built-in starter bank (SPEC §5.1, Addendum A, ADR-014 Phase 1 fixture requirements): coverage of the NAT 2020
//! taxonomy, Érettségi papers, every diagram kind, the raster figure and the tricky Hungarian math matrix.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::{BTreeMap, BTreeSet};

use hm_store::Store;
use hm_store::model::*;
use hm_store::seed::{SEED_SETTING_KEY, install_starter_bank};
use serde_json::Value;

fn installed() -> (Store, tempfile::TempDir, Vec<Problem>) {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(&dir.path().join("matek.db")).unwrap();
    assert!(install_starter_bank(&mut store, &dir.path().join("assets")).unwrap());
    let page = store
        .search(&SearchQuery {
            limit: 1000,
            ..Default::default()
        })
        .unwrap();
    let problems = page
        .items
        .iter()
        .map(|c| store.get_problem(c.id).unwrap())
        .collect();
    (store, dir, problems)
}

fn strings(v: &Value, out: &mut String) {
    match v {
        Value::String(s) => {
            out.push_str(s);
            out.push('\n');
        }
        Value::Array(a) => a.iter().for_each(|x| strings(x, out)),
        Value::Object(o) => o.values().for_each(|x| strings(x, out)),
        _ => {}
    }
}

/// All stored statement + solution content (text and math).
fn all_content(problems: &[Problem]) -> String {
    let mut s = String::new();
    for p in problems {
        strings(&p.content_doc, &mut s);
        if let Some(sol) = &p.solution_doc {
            strings(sol, &mut s);
        }
    }
    s
}

#[test]
fn seed_bank_covers_the_curriculum() {
    let (store, _dir, problems) = installed();
    assert_eq!(problems.len(), 30);
    assert_eq!(store.counts().unwrap().problems, 30);

    let branches: BTreeSet<_> = problems.iter().map(|p| p.temakor_fo.code()).collect();
    assert_eq!(branches.len(), 5, "all NAT 2020 branches");
    let grades: BTreeSet<u8> = problems.iter().map(|p| p.evfolyam).collect();
    assert_eq!(grades, BTreeSet::from([9, 10, 11, 12]));
    let levels: BTreeSet<_> = problems.iter().map(|p| p.szint == Szint::Emelt).collect();
    assert_eq!(levels.len(), 2, "both levels");
    let difficulties: BTreeSet<u8> = problems.iter().map(|p| p.nehezseg).collect();
    assert_eq!(difficulties, BTreeSet::from([1, 2, 3, 4, 5]));
    let types: BTreeSet<_> = problems.iter().map(|p| format!("{:?}", p.tipus)).collect();
    assert_eq!(types.len(), 3);

    let subtopics = store.facets().unwrap().subtopics;
    for p in &problems {
        assert!(p.solution_doc.is_some(), "#{} has no Modellmegoldás", p.id);
        assert!(p.ajanlott_pontszam.is_some(), "#{} has no points", p.id);
        assert!(p.chapter_hint.is_some(), "#{} has no chapter", p.id);
        assert!(!p.cimkek.is_empty(), "#{} has no tags", p.id);
        let sub = p.temakor_al.as_deref().expect("subtopic");
        assert!(
            subtopics
                .iter()
                .any(|s| s.temakor_fo == p.temakor_fo && s.name == sub),
            "#{}: subtopic {sub}",
            p.id
        );
        assert!(p.source.is_some(), "#{} has no source", p.id);
    }

    let sources = store.list_sources().unwrap();
    let ids: BTreeSet<_> = sources.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(
        ids,
        BTreeSet::from([
            "sajat-feladatok",
            "pelda-tankonyv-10",
            "erettsegi-2011-majus-kozep",
            "erettsegi-2024-majus-kozep"
        ])
    );
    let own = store.get_source("sajat-feladatok").unwrap();
    assert_eq!((own.category, own.kind), (SourceCategory::Sajat, SourceKind::Own));
    let book = store.get_source("pelda-tankonyv-10").unwrap();
    assert_eq!(book.kind, SourceKind::Textbook);
    assert!(book.authors.unwrap().contains("helykitöltő"));
}

#[test]
fn seed_bank_has_two_realistic_erettsegi_papers() {
    let (store, _dir, problems) = installed();
    let mut per_paper: BTreeMap<String, Vec<&Problem>> = BTreeMap::new();
    for p in &problems {
        if p.source.as_ref().is_some_and(|s| s.kind == SourceKind::Erettsegi) {
            per_paper.entry(p.source_id.clone().unwrap()).or_default().push(p);
        }
    }
    assert_eq!(per_paper.len(), 2);
    assert!(per_paper.values().map(Vec::len).sum::<usize>() >= 8);
    for (paper, items) in &per_paper {
        let src = store.get_source(paper).unwrap();
        assert_eq!(src.category, SourceCategory::Erettsegi);
        assert_eq!(src.exam_session, Some(ExamSession::Majus));
        assert_eq!(src.exam_level, Some(ExamLevel::Kozep));
        assert!(src.authors.unwrap().contains("mintájára"));
        for p in items {
            let (part, number, points) = (
                p.exam_part.expect("exam part"),
                p.exam_number.expect("exam number"),
                p.official_points.expect("official points"),
            );
            match part {
                ExamPart::I => assert!((2..=4).contains(&points) && number <= 12),
                ExamPart::IIA => assert!(points == 12 && (13..=15).contains(&number)),
                ExamPart::IIB => assert!(points == 17 && (16..=18).contains(&number)),
                ExamPart::II => {}
            }
            assert!(
                p.source_ref
                    .as_deref()
                    .unwrap()
                    .starts_with(&src.exam_year.unwrap().to_string())
            );
        }
        let parts: BTreeSet<_> = items.iter().map(|p| p.exam_part.unwrap()).collect();
        assert!(parts.len() >= 2, "{paper}: several exam parts");
    }
    assert_eq!(store.facets().unwrap().exam_years, vec![2024, 2011]);

    // Canonical paper order.
    let paper = store
        .search(&SearchQuery {
            scope: Scope::Erettsegi,
            source_id: Some("erettsegi-2011-majus-kozep".into()),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(paper.ordering, Ordering::ExamPaper);
    let numbers: Vec<u32> = paper.items.iter().map(|c| c.exam_number.unwrap()).collect();
    assert_eq!(numbers, vec![2, 5, 13, 17]);
    let library = store
        .search(&SearchQuery {
            scope: Scope::Library,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(library.total, 22);
}

#[test]
fn seed_bank_has_every_diagram_kind_and_one_raster_figure() {
    let (store, dir, problems) = installed();
    let mut kinds = BTreeSet::new();
    let mut rasters = Vec::new();
    for p in &problems {
        for f in &p.diagrams {
            match f {
                Figure::Parametric { spec, .. } => {
                    // Round-trips as the hm-diagrams contract type.
                    let json = serde_json::to_value(spec).unwrap();
                    let back: hm_diagrams::DiagramSpec = serde_json::from_value(json.clone()).unwrap();
                    assert_eq!(&back, spec);
                    // Renderable print-safe SVG (hm-diagrams).
                    let svg = hm_diagrams::render(spec)
                        .unwrap_or_else(|e| panic!("#{} figure {}: {e:?}", p.id, f.id()));
                    assert!(svg.svg.contains("<svg"));
                    kinds.insert(json["kind"].as_str().unwrap().to_string());
                }
                Figure::Asset {
                    path, mime, alt_hu, ..
                } => {
                    assert!(path.starts_with("seed/"), "{path}");
                    assert_eq!(mime, "image/png");
                    assert!(alt_hu.is_some());
                    let bytes = std::fs::read(dir.path().join("assets").join(path)).unwrap();
                    assert!(bytes.starts_with(b"\x89PNG"));
                    assert!(bytes.len() < 60 * 1024);
                    rasters.push(p.id);
                }
            }
        }
    }
    assert_eq!(
        kinds,
        ["coordinate", "number_line", "shape", "triangle", "venn"]
            .map(String::from)
            .into()
    );
    assert_eq!(rasters.len(), 1, "exactly one raster figure");
    let registered: i64 = store
        .conn()
        .query_row(
            "SELECT count(*) FROM assets WHERE rel_path LIKE 'seed/%'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(registered, 1);

    // Inline figures inside statements: at least one parametric and the raster one.
    let mut inline_parametric = false;
    for p in &problems {
        let mut s = String::new();
        strings(&p.content_doc, &mut s);
        for f in &p.diagrams {
            if matches!(f, Figure::Parametric { .. }) && s.contains(f.id()) {
                inline_parametric = true;
            }
        }
        if p.id == rasters[0] {
            assert!(!s.contains("assets/"), "raster reference rewritten");
            assert!(s.contains(p.diagrams[0].id()), "raster figure referenced inline");
        }
    }
    assert!(inline_parametric, "a parametric figure inside a statement");
}

#[test]
fn seed_bank_contains_the_tricky_hungarian_math_matrix() {
    let (_store, _dir, problems) = installed();
    let all = all_content(&problems);
    let compact: String = all
        .replace("\\ ", "")
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    for needle in [
        "3{,}5",
        "-0{,}25",
        "\\overrightarrow{AB}",
        "\\vec{v}",
        "\\sqrt[3]",
        "\\begin{cases}",
        "\\text{ cm}",
    ] {
        assert!(all.contains(needle), "missing {needle}");
    }
    for needle in ["P(2{,}5;-1)", "[1;4]", "]a;b[", "(x;y)=(3;-1)"] {
        assert!(compact.contains(needle), "missing {needle}");
    }
    assert!(
        all.contains("30^\\circ") || all.contains("30^{\\circ}"),
        "degrees"
    );
}

/// Depends on the hm-math-core normalizer: `\tg` / `\ctg` input macros become `\operatorname{tg}` / `{ctg}`.
#[test]
fn seed_bank_trig_names_are_normalized() {
    let (_store, _dir, problems) = installed();
    let all = all_content(&problems);
    assert!(all.contains("\\operatorname{tg}"));
    assert!(all.contains("\\operatorname{ctg}"));
    assert!(!all.contains("\\tg ") && !all.contains("\\ctg "));
}

#[test]
fn seed_install_is_idempotent_and_respects_deletions() {
    let dir = tempfile::tempdir().unwrap();
    let assets = dir.path().join("assets");
    let mut store = Store::open(&dir.path().join("matek.db")).unwrap();
    assert!(install_starter_bank(&mut store, &assets).unwrap());
    assert!(!install_starter_bank(&mut store, &assets).unwrap());
    assert_eq!(store.counts().unwrap().problems, 30);
    assert!(store.get_setting(SEED_SETTING_KEY).unwrap().is_some());

    // The teacher deletes problems: they never come back.
    let ids: Vec<i32> = store
        .search(&SearchQuery::default())
        .unwrap()
        .items
        .iter()
        .map(|c| c.id)
        .collect();
    for id in &ids[..5] {
        store.delete_problem(*id).unwrap();
    }
    drop(store);
    let mut store = Store::open(&dir.path().join("matek.db")).unwrap();
    assert!(!install_starter_bank(&mut store, &assets).unwrap());
    assert_eq!(store.counts().unwrap().problems, 25);

    // Re-running the packs themselves is also harmless (dedup rules).
    let summaries = hm_store::seed::install_packs(&mut store, &assets).unwrap();
    let inserted: u32 = summaries.iter().map(|s| s.inserted).sum();
    assert_eq!(inserted, 5, "only the deleted ones would come back");
    assert!(summaries.iter().all(|s| s.invalid.is_empty()));
}
