//! Versions, answer spaces, print preferences and page rendering (2026-11-30). Uses the real engines.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::tests::common;

use hm_store::model::{
    AnswerSpace, CellStyle, DocType, DocTypeDef, HeaderCell, HeaderCellKind, HeaderLayout, HeaderRow,
    PointsPlacement, PrintPrefs, TaskNumberStyle, Worksheet,
};

use crate::content::{self, Engines};
use crate::typst_markup::{self, Fallbacks};
use crate::{Variant, export_docx_with, export_pdf_with, render_pages};

fn assets() -> common::FixtureAssets {
    common::FixtureAssets::new()
}

/// The fixture's group A with one answer space of every kind (tasks 1–6 in order; task 6 keeps the sheet default).
fn answer_sheet() -> Worksheet {
    let mut ws = common::fixture_exam();
    ws.doc.default_answer = Some(AnswerSpace::Lines { count: 3 });
    let spaces = [
        AnswerSpace::Grid { height_mm: 30 },
        AnswerSpace::Blank { height_mm: 25 },
        AnswerSpace::Coordinate {
            x_min: -4,
            x_max: 6,
            y_min: -3,
            y_max: 5,
        },
        AnswerSpace::ValueTable {
            header: "x".into(),
            values: vec!["-2".into(), "-1".into(), "0".into(), "1{,}5".into()],
            row_label: "f(x)".into(),
        },
        AnswerSpace::ShortAnswer {
            unit: Some("cm²".into()),
            label: None,
            boxed: false,
        },
    ];
    for (item, space) in ws.doc.groups[0].items.iter_mut().zip(spaces) {
        item.set_single_answer(Some(space));
    }
    ws
}

fn typst_source(ws: &Worksheet, variant: Variant, prefs: &PrintPrefs) -> String {
    let mut warnings = Vec::new();
    let sheet = content::prepare(ws, variant, prefs, &assets(), &Engines::REAL, &mut warnings).unwrap();
    let markup = typst_markup::build(&sheet, &Engines::REAL, &Fallbacks::default());
    let start = markup.source.find("// ---- generated body ----").unwrap();
    markup.source[start..].to_string()
}

fn docx_document(ws: &Worksheet, variant: Variant, prefs: &PrintPrefs) -> String {
    use std::io::Read;
    let out = export_docx_with(ws, variant, prefs, &assets()).unwrap();
    assert!(out.warnings.is_empty(), "{:?}", out.warnings);
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(out.bytes)).unwrap();
    let mut s = String::new();
    z.by_name("word/document.xml")
        .unwrap()
        .read_to_string(&mut s)
        .unwrap();
    roxmltree::Document::parse(&s).unwrap();
    s
}

fn scratch(name: &str, bytes: &[u8]) {
    if let Some(dir) = std::env::var_os("HM_EXPORT_SCRATCH") {
        let dir = std::path::PathBuf::from(dir);
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(dir.join(name), bytes);
    }
}

#[test]
fn every_answer_kind_reaches_the_typst_source() {
    let ws = answer_sheet();
    let src = typst_source(&ws, Variant::student(0), &PrintPrefs::default());
    for needle in [
        "#hm-grid-image(\"answer/1-grid.svg\"",
        "#hm-blank-space(25mm)",
        "#hm-answer-image(\"answer/3-coord.svg\"",
        "#hm-value-table(",
        "#hm-short-answer(\"cm²\")",
        "#hm-lines(3)",
    ] {
        assert!(src.contains(needle), "missing {needle}:\n{src}");
    }
    // The value table's first row is math (decimal comma kept tight), the second row is empty.
    assert!(src.contains("[$1\",\"5$], [$f ( x )$], [], [], [], [])"), "{src}");
    // Solutions sheets never print answer spaces.
    let sol = typst_source(&ws, Variant::solutions(0), &PrintPrefs::default());
    assert!(
        !sol.contains("hm-lines") && !sol.contains("hm-value-table"),
        "{sol}"
    );

    let out = export_pdf_with(&ws, Variant::student(0), &PrintPrefs::default(), &assets()).unwrap();
    assert!(out.warnings.is_empty(), "{:?}", out.warnings);
    let text = common::pdf_text::extract(&out.bytes);
    assert!(text.contains("Válasz:") && text.contains("cm²"), "{text}");
    scratch("answers_A.pdf", &out.bytes);
}

#[test]
fn every_answer_kind_reaches_the_docx() {
    let ws = answer_sheet();
    let doc = docx_document(&ws, Variant::student(0), &PrintPrefs::default());
    // Lines: dotted-bottom paragraphs (3 for task 6).
    assert_eq!(doc.matches("w:val=\"HMAnswerLine\"").count(), 3);
    // Grid + coordinate system: two drawings beyond the fixture's two figures, each with its vector original.
    assert_eq!(doc.matches("<w:drawing>").count(), 4);
    assert_eq!(doc.matches("svgBlip").count(), 3);
    // Blank: an exact-height paragraph (25 mm = 1417 twips).
    assert!(doc.contains("w:line=\"1417\" w:lineRule=\"exact\""), "{doc}");
    // Value table: a real Word table with OMML in the given row and an empty second row.
    let parsed = roxmltree::Document::parse(&doc).unwrap();
    let ns_w = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
    let ns_m = "http://schemas.openxmlformats.org/officeDocument/2006/math";
    let value_table = parsed
        .descendants()
        .filter(|n| n.has_tag_name((ns_w, "tbl")))
        .find(|t| t.descendants().any(|n| n.has_tag_name((ns_m, "oMath"))))
        .expect("value table");
    let rows: Vec<_> = value_table
        .children()
        .filter(|n| n.has_tag_name((ns_w, "tr")))
        .collect();
    assert_eq!(rows.len(), 2);
    let maths = |r: &roxmltree::Node| {
        r.descendants()
            .filter(|n| n.has_tag_name((ns_m, "oMath")))
            .count()
    };
    assert_eq!(maths(&rows[0]), 5);
    assert_eq!(maths(&rows[1]), 1, "only the row label is given");
    // Short answer.
    assert!(doc.contains("Válasz: ") && doc.contains(" cm²"), "{doc}");
    assert!(doc.contains("w:val=\"HMShortAnswer\""));
}

#[test]
fn answer_space_resolution_order() {
    let mut ws = common::fixture_exam();
    ws.doc.groups[0].items.truncate(2);
    ws.doc.groups[0].items[0].set_single_answer(Some(AnswerSpace::Blank { height_mm: 40 }));
    let mut prefs = PrintPrefs::default();
    prefs.doc_type_mut(&DocType::TEMAZARO).unwrap().default_answer = AnswerSpace::Grid { height_mm: 20 };
    // Sheet default `None` → the doc type's preference.
    ws.doc.default_answer = None;
    let src = typst_source(&ws, Variant::student(0), &prefs);
    assert!(
        src.contains("hm-blank-space(40mm)") && src.contains("2-grid.svg"),
        "{src}"
    );
    // Sheet default beats the preference; the item's own setting beats both.
    ws.doc.default_answer = Some(AnswerSpace::None);
    let src = typst_source(&ws, Variant::student(0), &prefs);
    assert!(
        src.contains("hm-blank-space(40mm)") && !src.contains("grid.svg"),
        "{src}"
    );
    // Gyakorló uses its own preference.
    ws.doc_type = DocType::Gyakorlo;
    ws.doc.default_answer = None;
    prefs.doc_type_mut(&DocType::GYAKORLO).unwrap().default_answer = AnswerSpace::ShortAnswer {
        unit: None,
        label: None,
        boxed: false,
    };
    let src = typst_source(&ws, Variant::student(0), &prefs);
    assert!(src.contains("#hm-short-answer(none)"), "{src}");
}

/// The body of task `n` in the generated Typst source (up to the next task).
fn task_source(src: &str, n: u32) -> &str {
    let start = src.find(&format!("#hm-task({n},")).unwrap();
    let end = src[start + 1..]
        .find("#hm-task(")
        .map_or(src.len(), |e| start + 1 + e);
    &src[start..end]
}

#[test]
fn per_part_answers_print_inside_their_sub_part() {
    for two in [false, true] {
        let ws = common::fixture_answer_parts(two);
        let src = typst_source(&ws, Variant::student(0), &PrintPrefs::default());
        let t1 = task_source(&src, 1);
        // Inside the enum: a) coordinate system, b) lines, c) boxed short answer — each in its own item.
        let enum_at = t1
            .find("#enum(numbering: n => strong(numbering(\"a)\", n))")
            .unwrap();
        let coord = t1
            .find("#hm-part-answer(hm-answer-image(\"answer/1a-coord.svg\"")
            .unwrap();
        let lines = t1.find("#hm-part-answer(hm-lines(3))").unwrap();
        let boxed = t1
            .find("\n#hm-short-answer(\"cm²\", label: \"T =\", boxed: true)\n]")
            .unwrap();
        let enum_end = t1.rfind(")\n\n").unwrap();
        assert!(
            enum_at < coord && coord < lines && lines < boxed && boxed < enum_end,
            "{t1}"
        );
        // The sheet default is not added to a task with its own layout.
        assert!(!t1.contains("#hm-lines(4)"), "{t1}");

        // Task 2: two short answers inside the parts, the grid after the closing paragraph.
        let t2 = task_source(&src, 2);
        assert!(
            t2.contains("hm-short-answer(\"cm\", label: \"A másik befogó hossza:\")"),
            "{t2}"
        );
        assert!(t2.contains("hm-short-answer(\"°\", boxed: true)"), "{t2}");
        let grid = t2.find("\n#hm-grid-image(\"answer/2-grid.svg\"").unwrap();
        assert!(t2.find("Készíts vázlatot!").unwrap() < grid, "{t2}");

        // Task 4: the space of the deleted part c) falls back to the end, before the end slot.
        let t4 = task_source(&src, 4);
        let orphan = t4.find("\n#hm-blank-space(15mm)").unwrap();
        let end = t4.find("\n#hm-short-answer(none)").unwrap();
        assert!(orphan < end, "{t4}");
        // The last part needs no extra room before the next part.
        assert_eq!(t4.matches("#hm-part-answer(hm-lines(2))").count(), 1, "{t4}");
        assert!(t4.contains("\n#hm-lines(2)\n]"), "{t4}");

        let out = export_pdf_with(&ws, Variant::student(0), &PrintPrefs::default(), &assets()).unwrap();
        assert!(out.warnings.is_empty(), "{:?}", out.warnings);
        let text = common::pdf_text::extract(&out.bytes);
        assert!(
            text.contains("T =") && text.contains("A másik befogó hossza:"),
            "{text}"
        );
        scratch(&format!("answer_parts_{two}.pdf"), &out.bytes);
    }
}

#[test]
fn per_part_answers_in_the_docx() {
    let ws = common::fixture_answer_parts(false);
    let doc = docx_document(&ws, Variant::student(0), &PrintPrefs::default());
    // Lines of b) are indented to the part's text and come right after it (before part c)).
    let b = doc.find("zérushelyeit!").unwrap();
    let line = doc[b..].find("w:val=\"HMAnswerLine\"").unwrap() + b;
    let c = doc.find("csúcspontja").unwrap();
    assert!(line < c, "lines of b) must precede part c)");
    assert!(doc[line..c].contains("<w:ind w:left=\"360\"/>"));
    // c): the boxed short answer with its label and unit.
    let boxed = doc[c..].find("HMShortAnswer").unwrap() + c;
    assert!(
        doc[boxed..boxed + 900].contains("<w:pBdr>"),
        "{}",
        &doc[boxed..boxed + 900]
    );
    assert!(doc.contains(">T = <") && doc.contains("> cm²<"));
    // Labels replace "Válasz:"; the end slot of task 4 keeps it.
    assert!(doc.contains(">A másik befogó hossza: <"));
    assert_eq!(doc.matches(">Válasz: <").count(), 2, "task 2 b) and task 4 end");
}

fn cell(kind: HeaderCellKind, id: &str, f: impl FnOnce(&mut HeaderCell)) -> HeaderCell {
    let mut c = HeaderCell::new(kind, id);
    f(&mut c);
    c
}

fn layout(rows: Vec<Vec<HeaderCell>>) -> HeaderLayout {
    HeaderLayout {
        rows: rows
            .into_iter()
            .map(|cells| HeaderRow {
                cells,
                above_title: false,
            })
            .collect(),
        ..HeaderLayout::default()
    }
}

#[test]
fn header_cells_follow_layout_order_and_sheet_override() {
    use HeaderCellKind as K;
    let mut ws = common::fixture_exam();
    let mut prefs = PrintPrefs::default();
    prefs.doc_type_mut(&DocType::TEMAZARO).unwrap().header = layout(vec![vec![
        cell(K::Grade, "a", |_| {}),
        cell(K::Time, "b", |_| {}),
        cell(K::Name, "c", |_| {}),
        cell(K::Teacher, "d", |_| {}),
    ]]);
    prefs.time_minutes = 40;
    prefs.teacher_name = "Kovács Éva".into();
    let src = typst_source(&ws, Variant::student(0), &prefs);
    let pos = |s: &str| src.find(s).unwrap_or_else(|| panic!("missing {s}: {src}"));
    assert!(pos("Jegy:") < pos("40 perc"));
    assert!(pos("40 perc") < pos("Név:"));
    assert!(pos("Név:") < pos("Kovács Éva"));
    assert!(!src.contains("Osztály:"));

    // The sheet's own layout wins; a group cell is only printed with >= 2 versions.
    ws.doc.header_layout = Some(layout(vec![vec![
        cell(K::Group, "g", |_| {}),
        cell(K::Class, "c", |_| {}),
        cell(K::Name, "n", |_| {}),
    ]]));
    let src = typst_source(&ws, Variant::student(1), &prefs);
    assert!(
        src.contains("value: \"B\"") && src.contains("bold: true"),
        "{src}"
    );
    assert!(src.find("Osztály:").unwrap() < src.find("Név:").unwrap());
    ws.doc.groups.truncate(1);
    let src = typst_source(&ws, Variant::student(0), &prefs);
    assert!(!src.contains("Csoport"), "{src}");

    // .docx keeps the same order.
    let doc = docx_document(&ws, Variant::student(0), &prefs);
    assert!(doc.find("Osztály:").unwrap() < doc.find("Név:").unwrap());
}

#[test]
fn header_cell_styles_render_in_typst_and_docx() {
    use HeaderCellKind as K;
    let ws = common::fixture_exam();
    let mut prefs = PrintPrefs::default();
    let def = prefs.doc_type_mut(&DocType::TEMAZARO).unwrap();
    def.header = layout(vec![
        vec![
            cell(K::Name, "n", |c| c.width = 6),
            cell(K::Score, "s", |c| {
                c.style = CellStyle::Box;
                c.width = 4;
                c.label = "Pontszám:".into();
            }),
            cell(K::Grade, "g", |c| c.style = CellStyle::Box),
        ],
        vec![
            cell(K::Custom, "x", |c| {
                c.label = "Neptun-kód:".into();
                c.style = CellStyle::Text;
                c.text = Some("ABC123".into());
            }),
            cell(K::ScoreTable, "t", |_| {}),
        ],
    ]);
    let src = typst_source(&ws, Variant::student(0), &prefs);
    assert!(src.contains("hm-cell(\"line\", label: \"Név:\""), "{src}");
    assert!(
        src.contains("hm-cell(\"box\", label: \"Pontszám:\", suffix: \"/ 40 pont\""),
        "{src}"
    );
    assert!(src.contains("square: true"), "{src}");
    assert!(src.contains("#hm-score-table("), "{src}");
    let out = export_pdf_with(&ws, Variant::student(0), &prefs, &assets()).unwrap();
    let text = common::pdf_text::extract(&out.bytes);
    assert!(text.contains("Pontszám:") && text.contains("Max."), "{text}");

    let doc = docx_document(&ws, Variant::student(0), &prefs);
    assert!(
        doc.contains("<w:tcBorders>") && doc.contains("Max.") && doc.contains("Elért"),
        "{doc}"
    );
}

#[test]
fn custom_document_type_resolves_header_file_code_and_answer() {
    use HeaderCellKind as K;
    let mut ws = common::fixture_exam();
    let mut prefs = PrintPrefs::default();
    prefs.doc_types.push(DocTypeDef {
        id: DocType::new("roppu-7k2a"),
        name: "Röpdolgozat 2".into(),
        file_code: "RP".into(),
        header: layout(vec![vec![cell(K::Custom, "z", |c| c.label = "Terem:".into())]]),
        default_answer: AnswerSpace::Blank { height_mm: 33 },
        ..DocTypeDef::default()
    });
    ws.doc_type = DocType::new("roppu-7k2a");
    ws.doc.default_answer = None;
    let src = typst_source(&ws, Variant::student(0), &prefs);
    assert!(src.contains("Terem:") && !src.contains("Név:"), "{src}");
    assert!(src.contains("hm-blank-space(33mm)"), "{src}");
    let name = crate::suggested_file_name_with(&ws, Variant::student(0), "pdf", Some(&prefs));
    assert!(name.contains("_RP"), "{name}");
    // An unknown id falls back to the first type.
    ws.doc_type = DocType::new("torolt-0000");
    let src = typst_source(&ws, Variant::student(0), &prefs);
    assert!(src.contains("Név:"), "{src}");
}

#[test]
fn single_version_prints_no_letter_anywhere() {
    let mut ws = common::fixture_exam();
    ws.doc.groups.truncate(1);
    ws.doc.header_layout = Some(layout(vec![vec![
        cell(HeaderCellKind::Name, "n", |_| {}),
        cell(HeaderCellKind::Group, "g", |_| {}),
    ]]));
    let out = export_pdf_with(&ws, Variant::student(0), &PrintPrefs::default(), &assets()).unwrap();
    let text = common::pdf_text::extract(&out.bytes);
    assert!(!text.contains("Csoport") && !text.contains("csoport"), "{text}");
    let out = export_pdf_with(&ws, Variant::solutions(0), &PrintPrefs::default(), &assets()).unwrap();
    let text = common::pdf_text::extract(&out.bytes);
    assert!(
        text.contains("Modellmegoldás") && !text.contains("csoport"),
        "{text}"
    );
}

#[test]
fn task_heading_styles_and_score_box() {
    let ws = common::fixture_exam();
    let mut prefs = PrintPrefs {
        points_placement: PointsPlacement::ScoreBox,
        ..PrintPrefs::default()
    };
    let src = typst_source(&ws, Variant::student(0), &prefs);
    assert!(
        src.contains("#hm-task(1, \"1. feladat\", right: hm-scorebox(5))["),
        "{src}"
    );
    let out = export_pdf_with(&ws, Variant::student(0), &prefs, &assets()).unwrap();
    let text = common::pdf_text::extract(&out.bytes);
    assert!(text.contains("/ 5 p") && !text.contains("(5 pont)"), "{text}");
    scratch("scorebox_A.pdf", &out.bytes);
    let doc = docx_document(&ws, Variant::student(0), &prefs);
    assert!(
        doc.contains("/ 5 p") && doc.contains("<w:bdr w:val=\"single\""),
        "{doc}"
    );

    prefs.points_placement = PointsPlacement::AfterNumber;
    prefs.number_style = TaskNumberStyle::Paren;
    let src = typst_source(&ws, Variant::student(0), &prefs);
    assert!(src.contains("#hm-task(1, \"1)\", after: hm-points(5))["), "{src}");
    prefs.points_placement = PointsPlacement::Hidden;
    prefs.number_style = TaskNumberStyle::Number;
    let src = typst_source(&ws, Variant::student(0), &prefs);
    assert!(src.contains("#hm-task(1, \"1.\")["), "{src}");
    let doc = docx_document(&ws, Variant::student(0), &prefs);
    assert!(!doc.contains("pont)"), "points hidden");
}

#[test]
fn preferences_reach_the_page_setup() {
    let mut ws = common::fixture_exam();
    let prefs = PrintPrefs {
        font_size_pt: 13,
        page_numbers: false,
        show_source_on_student_sheet: true,
        ..PrintPrefs::default()
    };
    ws.doc.groups[0].items[1].meta.source_label = Some("Sokszínű 10. • 145/8".into());
    let src = typst_source(&ws, Variant::student(0), &prefs);
    assert!(src.contains("font-size: 13pt, page-numbers: false"), "{src}");
    assert!(src.contains("#hm-source(\"Sokszínű 10. • 145/8\")"), "{src}");
    let out = export_pdf_with(&ws, Variant::student(0), &prefs, &assets()).unwrap();
    let text = common::pdf_text::extract(&out.bytes);
    assert!(!text.contains("oldal"), "{text}");
    let doc = docx_document(&ws, Variant::student(0), &prefs);
    assert!(!doc.contains("footerReference"));
}

#[test]
fn render_pages_returns_one_png_per_page() {
    let mut ws = answer_sheet();
    // Long enough for two pages.
    ws.doc.default_answer = Some(AnswerSpace::Lines { count: 12 });
    let prefs = PrintPrefs::default();
    let pdf = export_pdf_with(&ws, Variant::student(0), &prefs, &assets()).unwrap();
    assert!(pdf.page_count >= 2, "{}", pdf.page_count);
    let pages = render_pages(&ws, Variant::student(0), &prefs, &assets(), 72).unwrap();
    assert_eq!(pages.pages.len(), pdf.page_count as usize);
    assert_eq!(pages.dpi, 72);
    for png in &pages.pages {
        assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
        // A4 at 72 dpi = 595 × 842 px.
        let w = u32::from_be_bytes(png[16..20].try_into().unwrap());
        let h = u32::from_be_bytes(png[20..24].try_into().unwrap());
        assert_eq!((w, h), (595, 842));
    }
    // dpi is clamped.
    assert_eq!(
        render_pages(&ws, Variant::student(0), &prefs, &assets(), 5000)
            .unwrap()
            .dpi,
        300
    );
    if std::env::var_os("HM_EXPORT_SCRATCH").is_some() {
        let ws = answer_sheet();
        let pages = render_pages(&ws, Variant::student(0), &prefs, &assets(), 110).unwrap();
        for (i, p) in pages.pages.iter().enumerate() {
            scratch(&format!("answers_page{}.png", i + 1), p);
        }
        let mut exam = common::fixture_exam();
        // Visual check of a fill-in figure: the triangle with blanks.
        for fig in exam
            .doc
            .groups
            .iter_mut()
            .flat_map(|g| g.items.iter_mut())
            .flat_map(|i| i.diagrams.iter_mut())
        {
            if let hm_store::model::Figure::Parametric {
                spec: hm_diagrams::DiagramSpec::Triangle(t),
                ..
            } = fig
            {
                t.blank_labels = Some(vec!["side_c".into(), "angle_b".into(), "vertex_a".into()]);
            }
        }
        let pages = render_pages(&exam, Variant::student(0), &prefs, &assets(), 110).unwrap();
        for (i, p) in pages.pages.iter().enumerate() {
            scratch(&format!("exam_page{}.png", i + 1), p);
        }
    }
}

#[test]
fn solution_sheet_puts_source_on_the_heading_and_divides_tasks() {
    let ws = common::fixture_exam();
    let src = typst_source(&ws, Variant::solutions(0), &PrintPrefs::default());
    assert!(
        src.contains("meta: hm-source-tag(\"Sokszínű 10. • 145/8\")"),
        "{src}"
    );
    assert!(!src.contains("#hm-source("), "{src}");
    // The first task has no rule above it, the second one has.
    let first = src.find("#hm-task(1,").unwrap();
    let first_line = &src[first..src[first..].find('\n').unwrap() + first];
    assert!(!first_line.contains("divider"), "{first_line}");
    assert!(src.contains("divider: true)["), "{src}");
}
