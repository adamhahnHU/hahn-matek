//! Track D (ADR-027): structured answer spaces in the PDF and the `.docx`, blank on the student sheet and filled on
//! the solution sheet when a key exists.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use hm_store::model::{AnswerBlock, AnswerCell, AnswerSpace, PrintPrefs, Worksheet};

use crate::tests::common::{self, doc, p, sub_parts, t};
use crate::{Variant, export_docx_with, export_pdf_with};

fn assets() -> common::FixtureAssets {
    common::FixtureAssets::new()
}

fn cell(given: Option<&str>, key: Option<&str>) -> AnswerCell {
    AnswerCell {
        given: given.map(str::to_string),
        key: key.map(str::to_string),
    }
}

pub(crate) fn venn_spec(shaded: bool) -> Box<hm_diagrams::DiagramSpec> {
    let mut v = serde_json::to_value(hm_diagrams::default_spec("venn").unwrap()).unwrap();
    if !shaded && let Some(shaded) = v.get_mut("shaded") {
        *shaded = serde_json::json!([]);
    }
    Box::new(serde_json::from_value(v).unwrap())
}

/// One task with five sub-parts, each with a structured space (all keyed), and a figure work area at the end.
pub(crate) fn structured_sheet(keys: bool) -> Worksheet {
    let mut ws = common::fixture_exam();
    let g = &mut ws.doc.groups[0];
    let mut it = g.items.remove(1);
    it.content_doc = doc(vec![
        p(vec![t("Válaszolj a kérdésekre!")]),
        sub_parts(vec![
            vec![p(vec![t("Melyik grafikon ábrázolja a függvényt?")])],
            vec![p(vec![t("Igaz vagy hamis?")])],
            vec![p(vec![t("Töltsd ki a táblázatot!")])],
            vec![p(vec![t("Ábrázold az adatokat doboz-ábrán!")])],
        ]),
        p(vec![t("Satírozd be az A ∩ B halmazt!")]),
    ]);
    let k = |s: &str| keys.then(|| s.to_string());
    it.answers = Some(vec![
        AnswerBlock {
            part: Some(0),
            space: AnswerSpace::Choice {
                label: None,
                key: k("C"),
            },
        },
        AnswerBlock {
            part: Some(1),
            space: AnswerSpace::TrueFalse {
                count: 4,
                key: keys.then(|| vec![true, false, false, true]),
            },
        },
        AnswerBlock {
            part: Some(2),
            space: AnswerSpace::Table {
                header_row: true,
                header_col: true,
                cells: vec![
                    vec![
                        cell(Some("x"), None),
                        cell(Some("-1"), None),
                        cell(Some("0"), None),
                        cell(Some("2{,}5"), None),
                    ],
                    vec![
                        cell(Some("f(x)"), None),
                        cell(None, keys.then_some("3")),
                        cell(Some("1"), None),
                        cell(None, keys.then_some("-\\frac{3}{4}")),
                    ],
                ],
            },
        },
        AnswerBlock {
            part: Some(3),
            space: AnswerSpace::BoxPlotTemplate {
                min: 0.0,
                max: 20.0,
                step: 1.0,
                key: keys.then(|| vec![2.0, 5.5, 8.0, 12.0, 19.0]),
            },
        },
        AnswerBlock {
            part: None,
            space: AnswerSpace::Figure {
                spec: venn_spec(false),
                solution_spec: keys.then(|| venn_spec(true)),
                width_mm: Some(70),
            },
        },
    ]);
    g.items = vec![it];
    ws.doc.default_answer = None;
    ws
}

fn typst(ws: &Worksheet, variant: Variant) -> String {
    let mut w = Vec::new();
    let sheet = crate::content::prepare(
        ws,
        variant,
        &PrintPrefs::default(),
        &assets(),
        &crate::content::Engines::REAL,
        &mut w,
    )
    .unwrap();
    crate::typst_markup::build(
        &sheet,
        &crate::content::Engines::REAL,
        &crate::typst_markup::Fallbacks::default(),
    )
    .source
    .split_off(crate::typst_markup::TEMPLATE.len())
}

fn dump(name: &str, pdf: &[u8]) {
    if let Ok(dir) = std::env::var("HM_ANSWER_DUMP") {
        for p in crate::pdf_raster::render_pdf_pages(
            pdf,
            &(1..=crate::pdf_raster::pdf_page_count(pdf).unwrap()).collect::<Vec<_>>(),
            80,
        )
        .unwrap()
        {
            std::fs::write(format!("{dir}/{name}-p{}.png", p.page), &p.png).unwrap();
        }
    }
}

#[test]
fn structured_spaces_print_blank_and_keys_go_to_the_solution_sheet() {
    let ws = structured_sheet(true);
    let student = typst(&ws, Variant::student(0));
    for call in [
        "hm-choice(",
        "hm-true-false(4, cell: 13.0mm",
        "hm-answer-table(4",
        "hm-box-plot(",
        "hm-answer-image(",
    ] {
        assert!(student.contains(call), "{call} missing");
    }
    // The student sheet never shows a key.
    assert!(!student.contains("key:") && !student.contains("hm-keys-label"));
    let sol = typst(&ws, Variant::solutions(0));
    assert!(sol.contains("#hm-keys-label()"));
    assert!(sol.contains("hm-choice(key: \"C\")"), "{sol}");
    assert!(sol.contains("key: (true, false, false, true,)"));
    assert!(sol.contains("#\"5,5\""));
    assert!(sol.contains("-fig-key.svg"));

    let pdf = export_pdf_with(&ws, Variant::student(0), &PrintPrefs::default(), &assets()).unwrap();
    assert!(pdf.warnings.is_empty(), "{:?}", pdf.warnings);
    dump("student", &pdf.bytes);
    let pdf = export_pdf_with(&ws, Variant::solutions(0), &PrintPrefs::default(), &assets()).unwrap();
    assert!(pdf.warnings.is_empty(), "{:?}", pdf.warnings);
    dump("solution", &pdf.bytes);
}

#[test]
fn without_keys_the_solution_sheet_prints_no_answer_spaces() {
    let sol = typst(&structured_sheet(false), Variant::solutions(0));
    assert!(!sol.contains("hm-keys-label") && !sol.contains("hm-choice("));
}

fn docx_xml(ws: &Worksheet, variant: Variant, name: &str) -> (String, usize) {
    use std::io::Read;
    let out = export_docx_with(ws, variant, &PrintPrefs::default(), &assets()).unwrap();
    assert!(out.warnings.is_empty(), "{:?}", out.warnings);
    if let Ok(dir) = std::env::var("HM_ANSWER_DUMP") {
        std::fs::write(format!("{dir}/{name}.docx"), &out.bytes).unwrap();
    }
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(out.bytes)).unwrap();
    let media = (0..z.len())
        .filter(|&i| z.by_index(i).unwrap().name().unwrap().starts_with("word/media/"))
        .count();
    let mut s = String::new();
    z.by_name("word/document.xml")
        .unwrap()
        .read_to_string(&mut s)
        .unwrap();
    roxmltree::Document::parse(&s).unwrap();
    (s, media)
}

#[test]
fn structured_spaces_in_word_blank_for_students_filled_on_the_solution_sheet() {
    let ws = structured_sheet(true);
    let (student, media) = docx_xml(&ws, Variant::student(0), "student");
    assert!(student.contains("A helyes válasz betűjele:"));
    assert!(student.contains("Alsó kvartilis") && student.contains("w:fill=\"EFEFEF\""));
    // Box plot axis + figure work area: a PNG and its SVG original each.
    assert_eq!(media, 4);
    assert!(!student.contains("Kitöltött válaszhelyek") && !student.contains(">5,5<"));

    let (sol, media) = docx_xml(&ws, Variant::solutions(0), "solution");
    assert!(sol.contains("Kitöltött válaszhelyek"));
    assert!(sol.contains(">\u{2002}C\u{2002}<"), "choice key in the box");
    assert!(sol.contains(">5,5<") && sol.contains(">19<"));
    assert_eq!(media, 4);

    let (sol, _) = docx_xml(&structured_sheet(false), Variant::solutions(0), "solution-nokey");
    assert!(!sol.contains("Kitöltött válaszhelyek"));
}

#[test]
fn a_manual_task_with_only_filled_answer_spaces_is_not_marked_unsolved() {
    let unsolved = |keys: bool| {
        let mut ws = structured_sheet(keys);
        for it in &mut ws.doc.groups[0].items {
            it.solution_doc = None;
            it.scoring_guide = None;
        }
        let sol = typst(&ws, Variant::solutions(0));
        let (docx, _) = docx_xml(&ws, Variant::solutions(0), "solution-keys-only");
        (
            sol.matches("#hm-no-solution()").count(),
            docx.matches("Ehhez a feladathoz még nincs megoldás.").count(),
        )
    };
    let (typ_keyless, docx_keyless) = unsolved(false);
    let (typ_keyed, docx_keyed) = unsolved(true);
    assert_eq!(typ_keyed + 1, typ_keyless);
    assert_eq!(docx_keyed + 1, docx_keyless);
}
