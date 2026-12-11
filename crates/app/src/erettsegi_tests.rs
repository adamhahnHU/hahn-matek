use hm_ai::exam_import::{ExamIndex, IndexedTask};
use hm_store::model::{GuidePart, GuideRow, GuideSolution, ScoringGuide};

use super::*;

fn index(tasks: &[(u32, &[u32])]) -> ExamIndex {
    ExamIndex {
        tasks: tasks
            .iter()
            .map(|(n, p)| IndexedTask {
                number: *n,
                part: "I".into(),
                pages: p.to_vec(),
            })
            .collect(),
        ..ExamIndex::default()
    }
}

#[test]
fn batches_keep_tasks_whole_and_stay_within_four_pages() {
    let idx = index(&[
        (1, &[3]),
        (2, &[3]),
        (3, &[3, 4]),
        (4, &[4, 5]),
        (5, &[6]),
        (6, &[7, 8, 9, 10, 11]),
    ]);
    let b = batches(&idx, &BTreeSet::new());
    assert_eq!(b[0], (vec![1, 2, 3, 4, 5], vec![3, 4, 5, 6]));
    // A task longer than the limit travels alone with all of its pages.
    assert_eq!(b[1], (vec![6], vec![7, 8, 9, 10, 11]));
    // Pages classified as blank/summary are never sent.
    let b = batches(&idx, &BTreeSet::from([4]));
    assert_eq!(b[0].1, vec![3, 5, 6]);
}

fn row(points: u32) -> GuideRow {
    GuideRow {
        content_md: "x".into(),
        points: Some(points),
        points_text: format!("{points} pont"),
        note_md: None,
        unit_break: false,
    }
}

#[test]
fn points_are_cross_checked() {
    let guide = ScoringGuide {
        parts: vec![
            GuidePart {
                label: Some("a)".into()),
                total_points: 3,
                solutions: vec![GuideSolution {
                    title: None,
                    rows: vec![row(1), row(2)],
                    remarks_md: vec![],
                }],
            },
            GuidePart {
                label: Some("b)".into()),
                total_points: 4,
                solutions: vec![GuideSolution {
                    title: Some("első megoldás".into()),
                    rows: vec![row(1), row(2)],
                    remarks_md: vec![],
                }],
            },
        ],
        notes_md: vec![],
    };
    let parts = vec![
        DraftPartPoints {
            label: "a)".into(),
            points: 3,
        },
        DraftPartPoints {
            label: "b)".into(),
            points: 4,
        },
    ];
    let checks = check_task(7, &parts, Some(&guide), true);
    assert_eq!(checks.len(), 1);
    assert!(!checks[0].ok);
    assert!(
        checks[0]
            .message_hu
            .contains("b) rész első megoldás sorai 3 pontot"),
        "{checks:?}"
    );
    let mut fixed = guide.clone();
    fixed.parts[1].solutions[0].rows.push(row(1));
    let ok = check_task(7, &parts, Some(&fixed), true);
    assert!(ok[0].ok && ok.len() == 1);
    assert!(!check_task(7, &parts, None, true)[0].ok);
    assert!(check_task(7, &parts, None, false).is_empty());
}

#[test]
fn labels_parts_and_metadata_are_mapped() {
    assert_eq!(sub_label("a"), Some("a)".into()));
    assert_eq!(sub_label("(b)"), Some("b)".into()));
    assert_eq!(sub_label(" "), None);
    assert_eq!(part_of("II. A", 14), ExamPart::IIA);
    assert_eq!(part_of("?", 17), ExamPart::IIB);
    assert_eq!(session_of("május"), Some(ExamSession::Majus));
    assert_eq!(level_of("kozep"), Some(ExamLevel::Kozep));
    let mut used = BTreeSet::new();
    assert_eq!(figure_id("ut-9-", "gfig1", &mut used), "ut-9-gfig1");
    assert_eq!(figure_id("ut-9-", "gfig1", &mut used), "ut-9-gfig1-2");
}

#[test]
fn source_ids_tell_papers_of_a_session_apart() {
    let meta = |variant, date: Option<&str>, no| ExamMeta {
        exam_year: 2005,
        exam_session: ExamSession::Majus,
        exam_level: ExamLevel::Kozep,
        exam_variant: variant,
        exam_date: date.map(String::from),
        exam_variant_no: no,
    };
    // The main paper keeps the pre-ADR-024 slug and title.
    assert_eq!(source_id(&meta(None, None, None)), "erettsegi-2005-majus-kozep");
    assert_eq!(
        source_title(&meta(None, None, None)),
        "Érettségi 2005. május – Középszint"
    );
    assert_eq!(
        source_id(&meta(Some(ExamVariant::Fo), Some("2005-05-28"), Some(2))),
        "erettsegi-2005-majus-kozep-0528"
    );
    assert_eq!(
        source_id(&meta(Some(ExamVariant::Id), None, None)),
        "erettsegi-2005-majus-kozep-id"
    );
    // Old drafts without the new fields still deserialize as the main paper.
    let old: ExamMeta =
        serde_json::from_str(r#"{"exam_year":2011,"exam_session":"oktober","exam_level":"emelt"}"#).unwrap();
    assert_eq!(source_id(&old), "erettsegi-2011-oktober-emelt");
}

#[test]
fn dangling_figure_lines_are_dropped_and_wrapped_ones_kept() {
    let figs = [draft_figure("ut-1-a", Vec::new(), 300, 200, "ábra")];
    let md = "Szöveg\n![](asset:ut-1-a){wrap=right}\n![](asset:ut-1-b)\n![](asset:ut-1-a)";
    assert_eq!(
        drop_dangling_refs(md, &figs),
        "Szöveg\n![](asset:ut-1-a){wrap=right}\n![](asset:ut-1-a)"
    );
}

#[test]
fn figure_row_lines_lose_only_their_unknown_figures() {
    let figs = [
        draft_figure("a", Vec::new(), 300, 200, "ábra"),
        draft_figure("c", Vec::new(), 300, 200, "ábra"),
    ];
    // Captions may contain `]` and `(`; the whole row survives when every figure is known.
    let row = "![felirat: $]a; b[$ (1)](asset:a) ![felirat: B](asset:c)";
    assert_eq!(drop_dangling_refs(row, &figs), row);
    assert_eq!(
        drop_dangling_refs("![](asset:a) ![](asset:b) ![](asset:c)", &figs),
        "![](asset:a) ![](asset:c)"
    );
    assert_eq!(
        drop_dangling_refs("![](asset:x) ![](asset:y)\nSzöveg", &figs),
        "Szöveg"
    );
    // Lines without figures keep their spacing.
    assert_eq!(drop_dangling_refs("   b)  szöveg", &figs), "   b)  szöveg");
}

#[test]
fn an_indented_row_keeps_its_indentation_after_a_removal() {
    let figs = [draft_figure("a", Vec::new(), 300, 200, "ábra")];
    assert_eq!(
        drop_dangling_refs("   ![](asset:a)  ![](asset:x)", &figs),
        "   ![](asset:a)"
    );
}
