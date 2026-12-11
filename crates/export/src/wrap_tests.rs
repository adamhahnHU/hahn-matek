//! Track C (ADR-026): text wrap around figures in the Typst output. The shared vectors
//! (`tests/fixtures/wrap_vectors.json`, also run by the editor's Vitest) go through the real `hm-wrap` template, and
//! whole sheets check the region on real glyph positions.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use serde_json::{Value, json};

use hm_store::model::{AnswerBlock, AnswerSpace, PrintPrefs, Worksheet};

use crate::content::{self, Engines};
use crate::tests::common::{self, doc, p, sub_parts, t};
use crate::typst_markup::{self, Fallbacks, TEMPLATE};
use crate::wrap_spike::{compile, runs};
use crate::{Variant, export_pdf_with};
use typst::foundations::Datetime;
use typst_layout::PagedDocument;

const MM: f64 = 72.0 / 25.4;
const VECTORS: &str = include_str!("../tests/fixtures/wrap_vectors.json");

/// Every shared vector through `hm-wrap`: blocks are fixed-height boxes with a marker, the figure is on the left, so a
/// marker is beside the figure exactly when it starts right of it.
#[test]
fn shared_vectors_match_the_typst_template() {
    let v: Value = serde_json::from_str(VECTORS).unwrap();
    let defaults = &v["defaults"];
    for case in v["cases"].as_array().unwrap() {
        let get = |k: &str| case.get(k).unwrap_or(&defaults[k]).as_f64().unwrap();
        let (text_w, fig_w, fig_h) = (get("textWidth"), get("figWidth"), get("figHeight"));
        let blocks = case["blocks"].as_array().unwrap();
        let mut units = String::new();
        for (i, b) in blocks.iter().enumerate() {
            let h = b["height"].as_f64().unwrap();
            let after = if b["endsRegion"].as_bool() == Some(true) {
                format!("[V{i}]")
            } else {
                "none".into()
            };
            units.push_str(&format!("(block(width: 100%, height: {h}pt)[M{i}], {after}),"));
        }
        let margin = (595.276 - text_w) / 2.0;
        let src = format!(
            "{TEMPLATE}\n#set page(paper: \"a4\", margin: (x: {margin}pt, y: 20mm))\n#set text(size: {}pt)\n\
             #set par(spacing: {}pt)\n#hm-wrap(side: left, gap: {}pt, min-text: {}pt, rect(width: {fig_w}pt, height: \
             {fig_h}pt), ({units}))\n",
            get("em"),
            get("parSpacing"),
            get("gap"),
            get("minText"),
        );
        let r = runs(&compile(&src));
        let beside = (0..blocks.len())
            .filter(|i| {
                let m = r.iter().find(|x| x.1 == format!("M{i}")).unwrap();
                m.2 > margin + fig_w
            })
            .count();
        let name = case["name"].as_str().unwrap();
        assert_eq!(
            beside,
            case["expect"]["beside"].as_u64().unwrap() as usize,
            "{name}"
        );
        assert_eq!(beside > 0, case["expect"]["wrapped"].as_bool().unwrap(), "{name}");
    }
}

fn figure(id: &str, width: f64, align: &str, wrap: bool) -> Value {
    json!({"type": "figure", "attrs": {"ref": id, "widthMm": width, "align": align, "wrap": wrap}})
}

/// Task 4 of the fixture exam (the one with the triangle) with `body` as its statement, alone on the sheet.
fn sheet(body: Value, answers: Option<Vec<AnswerBlock>>) -> Worksheet {
    let mut ws = common::fixture_exam();
    let g = &mut ws.doc.groups[0];
    let mut it = g.items.remove(3);
    it.content_doc = body;
    it.answers = answers;
    g.items = vec![it];
    ws.doc.default_answer = None;
    ws
}

/// Compiles a sheet's Typst source (with its figure files) and returns the text runs.
fn layout(ws: &Worksheet, solutions: bool) -> Vec<(usize, String, f64, f64, f64)> {
    let mut warnings = Vec::new();
    let variant = if solutions {
        Variant::solutions(0)
    } else {
        Variant::student(0)
    };
    let sheet = content::prepare(
        ws,
        variant,
        &PrintPrefs::default(),
        &assets(),
        &Engines::REAL,
        &mut warnings,
    )
    .unwrap();
    let m = typst_markup::build(&sheet, &Engines::REAL, &Fallbacks::default());
    let world =
        crate::world::ExamWorld::new(m.source, m.files, Datetime::from_ymd(2026, 1, 1).unwrap()).unwrap();
    let doc = typst::compile::<PagedDocument>(&world).output.unwrap();
    if let Ok(dir) = std::env::var("HM_WRAP_DUMP") {
        let pdf = typst_pdf::pdf(&doc, &typst_pdf::PdfOptions::default()).unwrap();
        let n = std::fs::read_dir(&dir).map(|d| d.count()).unwrap_or(0);
        for p in crate::pdf_raster::render_pdf_pages(&pdf, &[1], 80).unwrap() {
            std::fs::write(format!("{dir}/wrap-{n}.png"), &p.png).unwrap();
        }
    }
    runs(&doc)
}

fn source(ws: &Worksheet, solutions: bool) -> String {
    let mut warnings = Vec::new();
    let variant = if solutions {
        Variant::solutions(0)
    } else {
        Variant::student(0)
    };
    let sheet = content::prepare(
        ws,
        variant,
        &PrintPrefs::default(),
        &assets(),
        &Engines::REAL,
        &mut warnings,
    )
    .unwrap();
    typst_markup::build(&sheet, &Engines::REAL, &Fallbacks::default()).source
}

fn assets() -> common::FixtureAssets {
    common::FixtureAssets::new()
}

const LONG: &str = "Egy derékszögű háromszög befogói 6 cm és 8 cm hosszúak. Számítsd ki az átfogó hosszát, a háromszög \
kerületét és területét, valamint a legkisebb szögét!";

fn abc() -> Value {
    sub_parts(vec![
        vec![p(vec![t("ELSOPART Mekkora az átfogó?")])],
        vec![p(vec![t("MASODIKPART Mekkora a terület?")])],
        vec![p(vec![t(
            "HARMADIKPART Mekkora a legkisebb szög? Indokold a válaszodat részletesen, a számítás menetével együtt!",
        )])],
    ])
}

#[test]
fn wrapped_figure_puts_text_and_sub_parts_beside_it() {
    let body = doc(vec![
        figure("fig-haromszog", 50.0, "right", true),
        p(vec![t(&format!("KEZDET {LONG}"))]),
        abc(),
    ]);
    let ws = sheet(body, None);
    let src = source(&ws, false);
    assert!(src.contains("#hm-wrap(side: right, [#hm-figure("), "{src}");
    assert!(src.contains("alignment: none"));
    // Sub-parts are separate units with continuing letters.
    assert!(src.contains("start: 2"), "{src}");

    let pdf = export_pdf_with(&ws, Variant::student(0), &PrintPrefs::default(), &assets()).unwrap();
    assert!(pdf.warnings.is_empty(), "{:?}", pdf.warnings);
    let r = layout(&ws, false);
    let margin = 20.0 * MM;
    let col = 170.0 * MM - 50.0 * MM - 4.0 * MM;
    let first = r.iter().find(|x| x.1.contains("KEZDET")).unwrap();
    // The triangle is 50 mm wide; its height follows its aspect, at least 30 mm.
    let bottom = first.4 + 30.0 * MM;
    for x in r.iter().filter(|x| x.4 >= first.4 - 1.0 && x.4 <= bottom) {
        // Glyph advances include a trailing space of the line: allow one space.
        assert!(x.3 <= margin + col + 4.0, "'{}' runs into the figure", x.1);
    }
}

#[test]
fn answer_space_ends_the_region_and_starts_below_the_figure() {
    let body = doc(vec![
        figure("fig-haromszog", 50.0, "left", true),
        p(vec![t(LONG)]),
        abc(),
    ]);
    let answers = vec![AnswerBlock {
        part: Some(0),
        space: AnswerSpace::Lines { count: 2 },
    }];
    let src = source(&sheet(body, Some(answers)), false);
    let wrap = &src[src.find("#hm-wrap(").unwrap()..];
    let wrap = &wrap[..wrap.find("),\n))\n").unwrap()];
    // a) carries the answer: it is the last unit; b) and c) print normally after the region.
    assert!(wrap.contains("hm-lines(2)"), "{wrap}");
    assert!(!wrap.contains("MASODIKPART"), "{wrap}");
    let rest = &src[src.find("#hm-wrap(").unwrap() + wrap.len()..];
    assert!(rest.contains("start: 2") && rest.contains("MASODIKPART") && rest.contains("HARMADIKPART"));
    let pdf = export_pdf_with(
        &sheet(
            doc(vec![
                figure("fig-haromszog", 50.0, "left", true),
                p(vec![t(LONG)]),
                abc(),
            ]),
            Some(vec![AnswerBlock {
                part: Some(0),
                space: AnswerSpace::Lines { count: 2 },
            }]),
        ),
        Variant::student(0),
        &PrintPrefs::default(),
        &assets(),
    )
    .unwrap();
    assert!(pdf.warnings.is_empty(), "{:?}", pdf.warnings);
}

#[test]
fn no_region_without_following_text_centred_or_unwrapped() {
    for (body, why) in [
        (
            doc(vec![
                p(vec![t(LONG)]),
                figure("fig-haromszog", 50.0, "right", true),
            ]),
            "last block",
        ),
        (
            doc(vec![
                figure("fig-haromszog", 50.0, "right", false),
                p(vec![t(LONG)]),
            ]),
            "no wrap",
        ),
        (
            doc(vec![
                figure("fig-haromszog", 50.0, "center", true),
                p(vec![t(LONG)]),
            ]),
            "centred",
        ),
        (
            doc(vec![
                figure("fig-haromszog", 50.0, "right", true),
                json!({"type": "mathDisplay", "attrs": {"latex": "x^2"}}),
            ]),
            "display maths stays below",
        ),
    ] {
        let src = source(&sheet(body, None), false);
        assert!(!src.contains("#hm-wrap("), "{why}");
    }
}

#[test]
fn too_wide_figure_keeps_its_width_and_prints_unwrapped() {
    let body = doc(vec![
        figure("fig-haromszog", 120.0, "right", true),
        p(vec![t(LONG)]),
    ]);
    let ws = sheet(body, None);
    let src = source(&ws, false);
    assert!(src.contains("#hm-wrap(") && src.contains("120.00mm"), "{src}");
    let r = layout(&ws, false);
    // The text runs at full width (under the figure).
    assert!(r.iter().any(|x| x.3 > 20.0 * MM + 120.0 * MM));
}

#[test]
fn solution_sheet_keeps_the_wrapped_layout() {
    let body = doc(vec![
        figure("fig-haromszog", 50.0, "right", true),
        p(vec![t(LONG)]),
        abc(),
    ]);
    let src = source(&sheet(body, None), true);
    assert!(src.contains("#hm-wrap(side: right"));
    let pdf = export_pdf_with(
        &sheet(
            doc(vec![
                figure("fig-haromszog", 50.0, "right", true),
                p(vec![t(LONG)]),
            ]),
            None,
        ),
        Variant::solutions(0),
        &PrintPrefs::default(),
        &assets(),
    )
    .unwrap();
    assert!(pdf.warnings.is_empty(), "{:?}", pdf.warnings);
}

#[test]
fn two_column_sheet_wraps_inside_the_column() {
    // A column is 81 mm: only a figure up to 17 mm leaves the 60 mm text column.
    let body = doc(vec![
        figure("fig-haromszog", 15.0, "right", true),
        p(vec![t(LONG)]),
        p(vec![t(LONG)]),
    ]);
    let mut ws = sheet(body, None);
    ws.doc.layout.two_columns = true;
    let src = source(&ws, false);
    assert!(src.contains("#hm-wrap("));
    let r = layout(&ws, false);
    let col_w = (170.0 - 8.0) / 2.0 * MM;
    // The text beside the figure stays left of it, inside the first column.
    let first = r.iter().find(|x| x.1.starts_with("Egy derékszögű")).unwrap();
    assert!(
        first.3 <= 20.0 * MM + col_w - 15.0 * MM - 4.0 * MM + 4.0,
        "{first:?}"
    );
    // Below the full-width header, nothing of the task crosses into the second column.
    let crossing: Vec<_> = r
        .iter()
        .filter(|x| {
            x.0 == 0
                && x.4 > first.4 - 1.0
                && x.4 < 270.0 * MM
                && x.2 < 20.0 * MM + col_w
                && x.3 > 20.0 * MM + col_w + 4.0
        })
        .collect();
    assert!(crossing.is_empty(), "{crossing:?}");
}

// ------------------------------------------------------------------ Word (ADR-026 §5)

fn docx_xml(ws: &Worksheet) -> String {
    use std::io::Read;
    let out = crate::export_docx_with(ws, Variant::student(0), &PrintPrefs::default(), &assets()).unwrap();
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

/// The `<w:p>` that contains `needle`.
fn paragraph_with<'a>(xml: &'a str, needle: &str) -> &'a str {
    let at = xml.find(needle).unwrap();
    let start = xml[..at]
        .rfind("<w:p>")
        .into_iter()
        .chain(xml[..at].rfind("<w:p "))
        .max()
        .unwrap();
    let end = at + xml[at..].find("</w:p>").unwrap();
    &xml[start..end]
}

#[test]
fn docx_floating_picture_is_anchored_in_the_next_paragraph() {
    let body = doc(vec![
        figure("fig-haromszog", 50.0, "right", true),
        p(vec![t(&format!("KEZDET {LONG}"))]),
        abc(),
    ]);
    let xml = docx_xml(&sheet(body, None));
    let para = paragraph_with(&xml, "KEZDET");
    assert!(para.contains("<wp:anchor"), "{para}");
    assert!(para.contains("<wp:wrapSquare wrapText=\"left\"/>"));
    assert!(para.contains("<wp:align>right</wp:align>"));
    assert_eq!(xml.matches("<wp:anchor").count(), 1);
    assert!(!xml.contains("hm-anchor"));
    // The default answer lines after the task start below the figure.
    let last = paragraph_with(&xml, "HARMADIKPART");
    assert!(last.contains("w:clear=\"all\""), "{last}");
}

#[test]
fn docx_answer_space_starts_below_the_figure() {
    let body = doc(vec![
        figure("fig-haromszog", 50.0, "right", true),
        p(vec![t(LONG)]),
        abc(),
    ]);
    let answers = vec![AnswerBlock {
        part: Some(0),
        space: AnswerSpace::Lines { count: 2 },
    }];
    let xml = docx_xml(&sheet(body, Some(answers)));
    assert!(paragraph_with(&xml, "ELSOPART").contains("w:clear=\"all\""));
    assert!(!paragraph_with(&xml, "MASODIKPART").contains("w:clear"));
    assert_eq!(xml.matches("w:clear=\"all\"").count(), 1);
}

#[test]
fn docx_captioned_wrapped_figure_is_a_floating_table() {
    let mut fig = figure("fig-haromszog", 50.0, "left", true);
    fig["content"] = json!([{"type": "text", "text": "1. ábra"}]);
    let xml = docx_xml(&sheet(doc(vec![fig, p(vec![t(LONG)])]), None));
    assert!(xml.contains("w:tblpXSpec=\"left\""), "{xml}");
    assert!(xml.contains("1. ábra"));
    assert!(!xml.contains("<wp:anchor"));
}

#[test]
fn docx_unwrapped_cases_stay_inline() {
    for body in [
        doc(vec![
            p(vec![t(LONG)]),
            figure("fig-haromszog", 50.0, "right", true),
        ]),
        doc(vec![
            figure("fig-haromszog", 120.0, "right", true),
            p(vec![t(LONG)]),
        ]),
        doc(vec![
            figure("fig-haromszog", 50.0, "center", true),
            p(vec![t(LONG)]),
        ]),
    ] {
        let xml = docx_xml(&sheet(body, None));
        assert!(
            !xml.contains("<wp:anchor")
                && !xml.contains("tblpPr")
                && !xml.contains("hm-anchor")
                && !xml.contains("w:clear")
        );
        assert!(xml.contains("<wp:inline"));
    }
}

#[test]
fn wrap_is_task_level_only() {
    // A wrapped figure inside a sub-part prints as an ordinary figure on its side (the editor does the same).
    let body = doc(vec![sub_parts(vec![vec![
        figure("fig-haromszog", 50.0, "right", true),
        p(vec![t(LONG)]),
    ]])]);
    let ws = sheet(body, None);
    assert!(!source(&ws, false).contains("#hm-wrap("));
    let xml = docx_xml(&ws);
    assert!(!xml.contains("<wp:anchor") && !xml.contains("w:clear"));
}

#[test]
fn docx_table_after_the_region_does_not_end_it() {
    let table = json!({"type": "table", "content": [{"type": "tableRow", "content": [
        {"type": "tableCell", "content": [{"type": "paragraph", "content": [{"type": "text", "text": "CELLA"}]}]}
    ]}]});
    let body = doc(vec![
        figure("fig-haromszog", 50.0, "right", true),
        p(vec![t(LONG)]),
        table,
        abc(),
    ]);
    let answers = vec![AnswerBlock {
        part: Some(0),
        space: AnswerSpace::Lines { count: 2 },
    }];
    let xml = docx_xml(&sheet(body, Some(answers)));
    assert!(!paragraph_with(&xml, "CELLA").contains("w:clear"));
    assert!(paragraph_with(&xml, "ELSOPART").contains("w:clear=\"all\""));
}
