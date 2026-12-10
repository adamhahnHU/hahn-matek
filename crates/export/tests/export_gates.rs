//! SPEC §10.2 gates 5 and 6 — export end-to-end gates (ADR-008 Phase 1 acceptance checks, ADR-014).
//!
//! Both gates export the shared fixture (`tests/common/mod.rs`) through the public API with the real
//! `hm-math-core` and `hm-diagrams` engines. Samples are written to `$HM_EXPORT_SAMPLES` when that is set.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::collections::BTreeMap;
use std::io::Read;
use std::time::Instant;

use common::pdf_text;
use hm_export::{Variant, export_docx, export_pdf};

const STUDENT_A: Variant = Variant::student(0);

fn save(name: &str, bytes: &[u8]) {
    if let Ok(dir) = std::env::var("HM_EXPORT_SAMPLES") {
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(name), bytes).unwrap();
    }
}

// ====================================================================== gate 5: Typst PDF

#[test]
fn typst_pdf_gate() {
    let ws = common::fixture_exam();
    let assets = common::FixtureAssets::new();
    let out = export_pdf(&ws, STUDENT_A, &assets).expect("export_pdf");
    assert!(
        out.warnings.is_empty(),
        "unexpected warnings: {:#?}",
        out.warnings
    );
    assert!(out.bytes.starts_with(b"%PDF-"), "not a PDF");
    assert!(out.page_count >= 1);
    assert_eq!(pdf_text::page_count(&out.bytes), out.page_count as usize);
    save("gate_temazaro_A.pdf", &out.bytes);

    // Text: Hungarian header words, ő ű Ő Ű exactly, tight decimal commas.
    let text = pdf_text::extract(&out.bytes);
    for needle in [
        "Név:",
        "Osztály:",
        "Dátum:",
        "Csoport: A",
        "Pontszám:",
        "/ 40",
        "Jegy:",
        "1. feladat",
        "(5 pont)",
        common::HU_SAMPLE,
        "Ő és Ű is számít.",
        "1. oldal / 1",
    ] {
        assert!(text.contains(needle), "missing {needle:?} in:\n{text}");
    }
    for decimal in ["3,5", "0,25", "2,5", "3,14"] {
        assert!(text.contains(decimal), "decimal {decimal} not tight in:\n{text}");
    }
    assert!(!text.contains("3, 5") && !text.contains("3 ,5"), "{text}");

    // Only the embedded fonts, no fallback.
    let fonts = pdf_text::font_names(&out.bytes);
    let allowed = [
        "LibertinusSerif-Regular",
        "LibertinusSerif-Italic",
        "LibertinusSerif-Bold",
        "LibertinusSerif-BoldItalic",
        "NewCMMath-Book",
    ];
    assert!(!fonts.is_empty());
    assert!(
        fonts.iter().all(|f| allowed.contains(&f.as_str())),
        "unexpected fonts: {fonts:?}"
    );
    assert!(fonts.iter().any(|f| f == "NewCMMath-Book"), "{fonts:?}");

    // Deterministic: byte-identical on repeat (no creation date, stable document id).
    let again = export_pdf(&ws, STUDENT_A, &assets).unwrap();
    assert!(again.bytes == out.bytes, "PDF output is not byte-identical");

    // Other variants compile too.
    let gy = common::fixture_gyakorlo();
    for (name, ws, variant) in [
        ("gate_temazaro_B.pdf", &ws, Variant::student(1)),
        ("gate_megoldas_A.pdf", &ws, Variant::solutions(0)),
        ("gate_gyakorlo_A.pdf", &gy, STUDENT_A),
    ] {
        let o = export_pdf(ws, variant, &assets).expect(name);
        assert!(o.warnings.is_empty(), "{name}: {:#?}", o.warnings);
        let t = pdf_text::extract(&o.bytes);
        match name {
            "gate_temazaro_B.pdf" => assert!(t.contains("Csoport: B") && t.contains("4,5"), "{t}"),
            "gate_megoldas_A.pdf" => {
                assert!(t.contains("Modellmegoldás – A csoport"), "{t}");
                assert!(t.contains("Ehhez a feladathoz még nincs megoldás."), "{t}");
                assert!(t.contains("Érettségi 2011. május"), "{t}");
                assert!(t.contains("6,5"), "{t}");
            }
            _ => assert!(!t.contains("Név:") && t.contains("2026. december 3."), "{t}"),
        }
        save(name, &o.bytes);
    }
}

/// Warm compile of the fixture well under 100 ms (SPEC §5.7). Two numbers are printed: "repeat" (identical input,
/// Typst's memoization fully hits — the preview-refresh case) and "fresh" (memoization cache cleared before every
/// run — the worst case for a changed sheet). Both must stay under the budget.
#[test]
fn typst_pdf_gate_warm_compile_under_100ms() {
    let ws = common::fixture_exam();
    let assets = common::FixtureAssets::new();
    hm_export::warm_up();
    export_pdf(&ws, STUDENT_A, &assets).unwrap();
    let median = |mut v: Vec<f64>| {
        v.sort_by(f64::total_cmp);
        v[v.len() / 2]
    };
    let mut repeat = Vec::new();
    for _ in 0..9 {
        let t = Instant::now();
        export_pdf(&ws, STUDENT_A, &assets).unwrap();
        repeat.push(t.elapsed().as_secs_f64() * 1e3);
    }
    let mut fresh = Vec::new();
    for _ in 0..9 {
        typst::comemo::evict(0);
        let t = Instant::now();
        export_pdf(&ws, STUDENT_A, &assets).unwrap();
        fresh.push(t.elapsed().as_secs_f64() * 1e3);
    }
    let (r, f) = (median(repeat.clone()), median(fresh.clone()));
    println!("warm PDF export of the fixture: repeat median {r:.1} ms {repeat:.1?}");
    println!("warm PDF export of the fixture: fresh  median {f:.1} ms {fresh:.1?}");
    assert!(r < 100.0, "repeat median {r:.1} ms");
    assert!(f < 100.0, "fresh median {f:.1} ms");
}

/// Every embedded font has glyphs for the whole Hungarian alphabet (ADR-008 acceptance check 1).
#[test]
fn embedded_fonts_cover_hungarian_alphabet() {
    let lower = "aábcdeéfghiíjklmnoóöőpqrstuúüűvwxyz";
    let alphabet: String = lower.chars().chain(lower.to_uppercase().chars()).collect();
    assert_eq!(hm_export::fonts::EMBEDDED_FONTS.len(), 5);
    for font in hm_export::fonts::EMBEDDED_FONTS.iter() {
        let face = ttf_parser::Face::parse(font.data, 0).expect(font.file);
        let missing: String = alphabet
            .chars()
            .filter(|c| face.glyph_index(*c).is_none())
            .collect();
        assert!(
            missing.is_empty(),
            "{} ({}) lacks {missing:?}",
            font.file,
            font.style
        );
    }
}

// ====================================================================== gate 6: .docx + OMML

const NS_M: &str = "http://schemas.openxmlformats.org/officeDocument/2006/math";
const NS_W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const NS_R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

fn unzip(bytes: &[u8]) -> BTreeMap<String, Vec<u8>> {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).expect("zip");
    let mut out = BTreeMap::new();
    for i in 0..z.len() {
        let mut f = z.by_index(i).unwrap();
        let mut v = Vec::new();
        f.read_to_end(&mut v).unwrap();
        out.insert(f.name().unwrap().to_string(), v);
    }
    out
}

fn m_text(node: roxmltree::Node) -> String {
    node.descendants()
        .filter(|n| n.has_tag_name((NS_M, "t")))
        .filter_map(|n| n.text())
        .collect()
}

fn png_size(png: &[u8]) -> (u32, u32) {
    assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"), "not a PNG");
    let w = u32::from_be_bytes(png[16..20].try_into().unwrap());
    let h = u32::from_be_bytes(png[20..24].try_into().unwrap());
    (w, h)
}

#[test]
fn docx_omml_gate() {
    let ws = common::fixture_exam();
    let assets = common::FixtureAssets::new();
    let out = export_docx(&ws, STUDENT_A, &assets).expect("export_docx");
    assert!(
        out.warnings.is_empty(),
        "unexpected warnings: {:#?}",
        out.warnings
    );
    save("gate_temazaro_A.docx", &out.bytes);
    let again = export_docx(&ws, STUDENT_A, &assets).unwrap();
    assert!(again.bytes == out.bytes, ".docx output is not byte-identical");

    let files = unzip(&out.bytes);
    for part in [
        "[Content_Types].xml",
        "_rels/.rels",
        "word/document.xml",
        "word/styles.xml",
        "word/_rels/document.xml.rels",
        "docProps/core.xml",
        "docProps/app.xml",
    ] {
        assert!(files.contains_key(part), "missing part {part}");
    }
    let xml = std::str::from_utf8(&files["word/document.xml"]).unwrap();
    let doc = roxmltree::Document::parse(xml).expect("document.xml well-formed");

    // One editable equation per formula (INV-05), no formula leaked as plain text.
    let omaths: Vec<roxmltree::Node> = doc
        .descendants()
        .filter(|n| n.has_tag_name((NS_M, "oMath")))
        .collect();
    assert!(
        omaths.len() >= common::GROUP_A_FORMULAS.len(),
        "{} m:oMath for {} formulas",
        omaths.len(),
        common::GROUP_A_FORMULAS.len()
    );
    let display = common::GROUP_A_FORMULAS.iter().filter(|f| f.display).count();
    let paras = doc
        .descendants()
        .filter(|n| n.has_tag_name((NS_M, "oMathPara")))
        .count();
    assert_eq!(paras, display, "display equations");
    let body_text: String = doc
        .descendants()
        .filter(|n| n.has_tag_name((NS_W, "t")))
        .filter_map(|n| n.text())
        .collect();
    assert!(
        !body_text.contains('\\'),
        "raw LaTeX leaked into text runs: {body_text}"
    );

    // Expected OMML structures.
    let has = |name: &str| doc.descendants().any(|n| n.has_tag_name((NS_M, name)));
    assert!(has("f"), "no m:f (fraction)");
    let rad_deg = doc
        .descendants()
        .filter(|n| n.has_tag_name((NS_M, "rad")))
        .filter_map(|r| r.children().find(|c| c.has_tag_name((NS_M, "deg"))))
        .any(|deg| m_text(deg) == "3");
    assert!(rad_deg, "no m:rad with m:deg = 3 (cube root)");
    let arrow_over_ab = doc.descendants().any(|n| {
        (n.has_tag_name((NS_M, "acc")) || n.has_tag_name((NS_M, "groupChr")))
            && n.descendants().any(|c| {
                c.has_tag_name((NS_M, "chr"))
                    && c.attribute((NS_M, "val"))
                        .is_some_and(|v| ["\u{20D7}", "\u{2192}"].contains(&v))
            })
            && n.children()
                .find(|c| c.has_tag_name((NS_M, "e")))
                .is_some_and(|e| m_text(e).replace(' ', "") == "AB")
    });
    assert!(arrow_over_ab, "no arrow accent spanning AB");
    assert!(has("eqArr"), "no m:eqArr (cases)");
    let tg_func = doc
        .descendants()
        .filter(|n| n.has_tag_name((NS_M, "func")))
        .filter_map(|f| f.children().find(|c| c.has_tag_name((NS_M, "fName"))))
        .any(|n| m_text(n) == "tg");
    assert!(tg_func, "no m:func named tg");
    let ctg_func = doc
        .descendants()
        .filter(|n| n.has_tag_name((NS_M, "fName")))
        .any(|n| m_text(n) == "ctg");
    assert!(ctg_func, "no m:func named ctg");
    let all_math: String = omaths.iter().map(|m| m_text(*m)).collect();
    for decimal in ["3,5", "0,25", "2,5"] {
        assert!(
            all_math.contains(decimal),
            "decimal comma {decimal} missing in OMML: {all_math}"
        );
    }

    // Header table cells.
    let cell_texts: Vec<String> = doc
        .descendants()
        .filter(|n| n.has_tag_name((NS_W, "tc")))
        .map(|tc| {
            tc.descendants()
                .filter(|n| n.has_tag_name((NS_W, "t")))
                .filter_map(|n| n.text())
                .collect()
        })
        .collect();
    // Default témazáró header (ADR-018): Név, Osztály, Dátum / Csoport, Pontszám (box), Jegy (box).
    let fields: Vec<&String> = cell_texts.iter().filter(|c| !c.is_empty()).take(6).collect();
    assert_eq!(
        fields,
        [
            "Név: ",
            "Osztály: ",
            "Dátum: ",
            "Csoport: A",
            "Pontszám:",
            "/ 40 pont"
        ],
        "{cell_texts:?}"
    );
    // Blank fields are dotted tab leaders (editable text), one per blank field.
    let dotted_blanks = doc
        .descendants()
        .filter(|n| n.has_tag_name((NS_W, "tab")) && n.attribute((NS_W, "leader")) == Some("dot"))
        .count();
    assert_eq!(dotted_blanks, 3, "blank header fields with a dotted leader");
    assert!(body_text.contains(common::HU_SAMPLE), "{body_text}");

    // Language.
    let styles = std::str::from_utf8(&files["word/styles.xml"]).unwrap();
    assert!(styles.contains("w:lang w:val=\"hu-HU\""), "no hu-HU language");

    // Images: every r:embed resolves to a part in the zip.
    let rels_xml = std::str::from_utf8(&files["word/_rels/document.xml.rels"]).unwrap();
    let rels_doc = roxmltree::Document::parse(rels_xml).unwrap();
    let rels: BTreeMap<String, String> = rels_doc
        .descendants()
        .filter(|n| n.has_tag_name("Relationship"))
        .map(|n| {
            (
                n.attribute("Id").unwrap().into(),
                n.attribute("Target").unwrap().into(),
            )
        })
        .collect();
    let target = |rid: &str| -> Vec<u8> {
        let t = rels.get(rid).unwrap_or_else(|| panic!("dangling r:embed {rid}"));
        files
            .get(&format!("word/{t}"))
            .unwrap_or_else(|| panic!("missing image part {t}"))
            .clone()
    };
    let blips: Vec<roxmltree::Node> = doc
        .descendants()
        .filter(|n| n.tag_name().name() == "blip")
        .collect();
    assert_eq!(blips.len(), 2, "one blip per figure");
    let svg_blips: Vec<roxmltree::Node> = doc
        .descendants()
        .filter(|n| n.tag_name().name() == "svgBlip")
        .collect();
    assert_eq!(svg_blips.len(), 1, "svgBlip for the parametric figure only");
    // Parametric triangle: PNG at ≥ 300 DPI for its printed width (60 mm, from the figure node) + its SVG.
    let tri_blip = blips
        .iter()
        .find(|b| b.descendants().any(|d| d.tag_name().name() == "svgBlip"))
        .unwrap();
    let png = target(tri_blip.attribute((NS_R, "embed")).unwrap());
    let (pw, _) = png_size(&png);
    let min_px = (60.0f64 / 25.4 * 300.0).floor() as u32;
    assert!(
        pw >= min_px,
        "triangle PNG {pw} px < {min_px} px (300 DPI at 60 mm)"
    );
    let svg = target(svg_blips[0].attribute((NS_R, "embed")).unwrap());
    assert!(
        std::str::from_utf8(&svg).unwrap().contains("<svg"),
        "svgBlip target is not an SVG"
    );
    // Raster asset embedded as is.
    let raster_blip = blips
        .iter()
        .find(|b| !b.descendants().any(|d| d.tag_name().name() == "svgBlip"))
        .unwrap();
    assert_eq!(
        target(raster_blip.attribute((NS_R, "embed")).unwrap()),
        common::raster_png()
    );
    // Extents: 60 mm and 32 mm wide → EMU.
    let extents: Vec<u64> = doc
        .descendants()
        .filter(|n| n.tag_name().name() == "extent")
        .map(|n| n.attribute("cx").unwrap().parse().unwrap())
        .collect();
    assert_eq!(extents, vec![60 * 36_000, 32 * 36_000]);

    // Solutions and group B package too.
    for (name, variant) in [
        ("gate_megoldas_A.docx", Variant::solutions(0)),
        ("gate_temazaro_B.docx", Variant::student(1)),
    ] {
        let o = export_docx(&ws, variant, &assets).expect(name);
        assert!(o.warnings.is_empty(), "{name}: {:#?}", o.warnings);
        let f = unzip(&o.bytes);
        roxmltree::Document::parse(std::str::from_utf8(&f["word/document.xml"]).unwrap()).unwrap();
        save(name, &o.bytes);
    }
    let gy = export_docx(&common::fixture_gyakorlo(), STUDENT_A, &assets).unwrap();
    save("gate_gyakorlo_A.docx", &gy.bytes);

    pandoc_round_trip(&out.bytes);
}

#[test]
fn split_four_subparts_table_and_figure_align_export_cleanly() {
    use hm_store::model::{AnswerBlock, AnswerSpace, Figure};
    use serde_json::json;

    let mut ws = common::fixture_gyakorlo();
    let assets = common::FixtureAssets::new();

    // Érettségi-style task where an intervening paragraph splits a), b) and c), d) into TWO orderedList(a) blocks,
    // plus a teacher-authored table containing math and a right-aligned figure.
    let task_doc = common::doc(vec![
        common::p(vec![common::t(
            "Az alábbi táblázat egy kísérlet adatait mutatja:",
        )]),
        json!({
            "type": "table",
            "content": [
                {
                    "type": "tableRow",
                    "content": [
                        {"type": "tableHeader", "content": [common::p(vec![common::m(&common::A1_A)])]},
                        {"type": "tableHeader", "content": [common::p(vec![common::t("Érték")])]}
                    ]
                },
                {
                    "type": "tableRow",
                    "content": [
                        {"type": "tableCell", "content": [common::p(vec![common::t("Első")])]},
                        {"type": "tableCell", "content": [common::p(vec![common::m(&common::A1_B)])]}
                    ]
                }
            ]
        }),
        json!({"type": "figure", "attrs": {"ref": "fig-right", "widthMm": 55, "align": "right"}}),
        common::sub_parts(vec![
            vec![common::p(vec![common::t("Első részfeladat")])],
            vec![common::p(vec![common::t("Második részfeladat")])],
        ]),
        common::p(vec![common::t("A második fordulóban az adatok megváltoznak:")]),
        json!({
            "type": "orderedList",
            "attrs": {"start": 3, "type": "a"},
            "content": [
                {"type": "listItem", "content": [common::p(vec![common::t("Harmadik részfeladat")])]},
                {"type": "listItem", "content": [common::p(vec![common::t("Negyedik részfeladat")])]}
            ]
        }),
    ]);
    let item = &mut ws.doc.groups[0].items[0];
    item.content_doc = task_doc;
    item.diagrams = vec![Figure::Asset {
        id: "fig-right".into(),
        path: common::RASTER_PATH.into(),
        mime: "image/png".into(),
        alt_hu: Some("Oszlopdiagram".into()),
        width_mm: Some(55.0),
    }];
    item.answers = Some(vec![
        AnswerBlock {
            part: Some(0),
            space: AnswerSpace::Lines { count: 3 },
        },
        AnswerBlock {
            part: Some(1),
            space: AnswerSpace::Lines { count: 3 },
        },
        AnswerBlock {
            part: Some(2),
            space: AnswerSpace::Lines { count: 3 },
        },
        AnswerBlock {
            part: Some(3),
            space: AnswerSpace::Lines { count: 3 },
        },
    ]);
    ws.doc.groups[0].items.truncate(1);

    // Typst PDF compiles cleanly with table + all 4 sub-parts.
    let pdf = export_pdf(&ws, STUDENT_A, &assets).expect("export_pdf split 4-subpart + table");
    assert!(pdf.warnings.is_empty(), "warnings: {:#?}", pdf.warnings);
    let text = pdf_text::extract(&pdf.bytes);
    for needle in [
        "Érték",
        "Első részfeladat",
        "Második részfeladat",
        "Harmadik részfeladat",
        "Negyedik részfeladat",
    ] {
        assert!(text.contains(needle), "missing {needle:?} in PDF:\n{text}");
    }

    // Word .docx has native <w:tbl>, right-aligned figure, and 4 × 3 = 12 HMAnswerLine paragraphs (not capped at 2!).
    let docx = export_docx(&ws, STUDENT_A, &assets).expect("export_docx split 4-subpart + table");
    assert!(docx.warnings.is_empty(), "warnings: {:#?}", docx.warnings);
    let files = unzip(&docx.bytes);
    let xml = std::str::from_utf8(&files["word/document.xml"]).unwrap();
    let parsed = roxmltree::Document::parse(xml).expect("well-formed document.xml");
    let answer_lines = parsed
        .descendants()
        .filter(|n| n.has_tag_name((NS_W, "pStyle")) && n.attribute((NS_W, "val")) == Some("HMAnswerLine"))
        .count();
    assert_eq!(
        answer_lines, 12,
        "expected all 4 split sub-parts × 3 lines = 12 answer lines"
    );
    let tbl_count = parsed
        .descendants()
        .filter(|n| n.has_tag_name((NS_W, "tbl")))
        .count();
    assert!(tbl_count >= 1, "expected native <w:tbl> in docx");
    let right_aligned = parsed
        .descendants()
        .any(|n| n.has_tag_name((NS_W, "jc")) && n.attribute((NS_W, "val")) == Some("right"));
    assert!(right_aligned, "expected right-aligned figure paragraph");
}

#[test]
fn tall_first_task_starts_on_page_one_instead_of_leaving_header_only_page() {
    use hm_store::model::{AnswerBlock, AnswerSpace};

    let mut ws = common::fixture_gyakorlo();
    ws.doc_type = "temazaro".into();
    let assets = common::FixtureAssets::new();
    let item = &mut ws.doc.groups[0].items[0];
    // ~220 mm tall task (4 sub-parts × 5 dotted lines = 170 mm of lines + text):
    // shorter than hm-tall-limit (248 mm) yet taller than remaining space below Page 1's header.
    item.content_doc = serde_json::json!({
        "type": "doc",
        "content": [
            {"type": "paragraph", "content": [{"type": "text", "text": "Bevezető szöveg egy hosszabb érettségi feladathoz."}]},
            {"type": "orderedList", "attrs": {"start": 1, "type": "a"}, "content": [
                {"type": "listItem", "content": [{"type": "paragraph", "content": [{"type": "text", "text": "Első részfeladat szövege."}]}]},
                {"type": "listItem", "content": [{"type": "paragraph", "content": [{"type": "text", "text": "Második részfeladat szövege."}]}]},
                {"type": "listItem", "content": [{"type": "paragraph", "content": [{"type": "text", "text": "Harmadik részfeladat szövege."}]}]},
                {"type": "listItem", "content": [{"type": "paragraph", "content": [{"type": "text", "text": "Negyedik részfeladat szövege."}]}]}
            ]}
        ]
    });
    item.diagrams.clear();
    item.answers = Some(
        (0..4)
            .map(|part| AnswerBlock {
                part: Some(part),
                space: AnswerSpace::Lines { count: 5 },
            })
            .collect(),
    );
    ws.doc.groups[0].items.truncate(1);

    let pdf = export_pdf(&ws, STUDENT_A, &assets).expect("export_pdf tall Task 1");
    let page1_text: String = pdf_text::placed_chars(&pdf.bytes)
        .into_iter()
        .filter(|c| c.page == 1)
        .map(|c| c.ch)
        .collect();
    assert!(
        page1_text.contains("Elsőrészfeladat") || page1_text.contains("Első részfeladat"),
        "Task 1 was pushed off Page 1! Page 1 only had:\n{page1_text}"
    );
}

#[test]
fn deleted_figure_not_referenced_in_doc_is_not_exported() {
    use hm_store::model::Figure;

    let mut ws = common::fixture_gyakorlo();
    let assets = common::FixtureAssets::new();
    let item = &mut ws.doc.groups[0].items[0];
    item.content_doc = serde_json::json!({
        "type": "doc",
        "content": [{"type": "paragraph", "content": [{"type": "text", "text": "Csak szöveg, a képet töröltük."}]}]
    });
    // Leftover unreferenced diagram entry (as if deleted from the editor before pruning).
    item.diagrams = vec![Figure::Asset {
        id: "ghost-fig".into(),
        path: "uploads/does-not-exist.png".into(),
        mime: "image/png".into(),
        alt_hu: Some("Törölt kép".into()),
        width_mm: Some(60.0),
    }];
    ws.doc.groups[0].items.truncate(1);

    let pdf = export_pdf(&ws, STUDENT_A, &assets).expect("export_pdf");
    assert!(
        pdf.warnings.is_empty(),
        "unreferenced deleted figure should not trigger warnings or render: {:#?}",
        pdf.warnings
    );
    let docx = export_docx(&ws, STUDENT_A, &assets).expect("export_docx");
    assert!(
        docx.warnings.is_empty(),
        "unreferenced deleted figure should not appear in docx: {:#?}",
        docx.warnings
    );
    let files = unzip(&docx.bytes);
    assert!(
        !files.keys().any(|k| k.starts_with("word/media/")),
        "deleted figure must not embed media in docx: {:?}",
        files.keys().collect::<Vec<_>>()
    );
}

#[test]
fn compact_solution_statements_toggle_controls_statement_length() {
    let mut ws = common::fixture_gyakorlo();
    let assets = common::FixtureAssets::new();
    let item = &mut ws.doc.groups[0].items[0];
    item.content_doc = serde_json::json!({
        "type": "doc",
        "content": [
            {"type": "paragraph", "content": [{"type": "text", "text": "Első bekezdés a feladatból."}]},
            {"type": "paragraph", "content": [{"type": "text", "text": "Második részletes bekezdés egyedi kulcsszóval: ARANYMETSZÉS."}]}
        ]
    });
    item.diagrams.clear();
    ws.doc.groups[0].items.truncate(1);

    // Default (compact_solution_statements = false): full original statement is exported.
    let full_prefs = hm_export::PrintPrefs::default();
    assert!(!full_prefs.compact_solution_statements);
    let full_pdf = hm_export::export_pdf_with(&ws, Variant::solutions(0), &full_prefs, &assets)
        .expect("full solutions pdf");
    assert!(pdf_text::extract(&full_pdf.bytes).contains("ARANYMETSZÉS"));

    // Compact (compact_solution_statements = true): statement is shortened to opening summary.
    let compact_prefs = hm_export::PrintPrefs {
        compact_solution_statements: true,
        ..Default::default()
    };
    let compact_pdf = hm_export::export_pdf_with(&ws, Variant::solutions(0), &compact_prefs, &assets)
        .expect("compact solutions pdf");
    let compact_text = pdf_text::extract(&compact_pdf.bytes);
    assert!(compact_text.contains("Első bekezdés"));
    assert!(!compact_text.contains("ARANYMETSZÉS"));
}

// ---------------------------------------------------------------------- Pandoc oracle

/// Pandoc (texmath) spells a few constructs differently from our canonical LaTeX. Applied to pandoc's TeX before
/// `hm_math_core::normalize`, each rule maps a pandoc spelling to the canonical one:
/// * `\overset{\rightarrow}{AB}` / `\overrightarrow{AB}` for the OMML arrow accent → `\overrightarrow{AB}`;
///   `\overset{\rightarrow}{v}` / `\vec{v}` → `\vec{v}` (one letter);
/// * `{tg}` (texmath's spelling of an `m:func` whose name is not a TeX operator), `\text{tg}`, `\mathrm{tg}`
///   → `\operatorname{tg}` (same for ctg);
/// * `\left\{ \begin{array}{…} … \end{array} \right.` (texmath's reading of `m:d` `{` + `m:eqArr`)
///   → `\begin{cases} … \end{cases}`; a trailing `\ ` pandoc appends to display math is dropped;
/// * `\left.` / `\right.` and `\left` / `\right` sizing → dropped (canonical form has no sizing commands);
/// * `\circ` written as `{^\circ}` / `^{\circ}` → `^\circ`.
///
/// Comparison is on the normalized strings with all whitespace removed.
fn pandoc_canon(tex: &str) -> String {
    let mut s = tex
        .trim()
        .trim_end_matches("\\ ")
        .trim_end_matches('\\')
        .trim()
        .to_string();
    if let Some(start) = s.find("\\left\\{")
        && let Some(arr) = s[start..].find("\\begin{array}{")
        && let Some(close) = s[start + arr + 14..].find('}')
    {
        let body_start = start + arr + 14 + close + 1;
        s = format!("{}\\begin{{cases}}{}", &s[..start], &s[body_start..])
            .replace("\\end{array}", "\\end{cases}")
            .replace("\\right.", "");
    }
    for (from, to) in [
        (r"\overset{\rightarrow}{AB}", r"\overrightarrow{AB}"),
        (r"\overset{\rightarrow}{v}", r"\vec{v}"),
        (r"\overrightarrow{v}", r"\vec{v}"),
        (r"{ctg}", r"\operatorname{ctg}"),
        (r"{tg}", r"\operatorname{tg}"),
        (r"\mathrm{tg}", r"\operatorname{tg}"),
        (r"\text{tg}", r"\operatorname{tg}"),
        (r"\mathrm{ctg}", r"\operatorname{ctg}"),
        (r"\text{ctg}", r"\operatorname{ctg}"),
        (r"\left.", ""),
        (r"\right.", ""),
        (r"\left", ""),
        (r"\right", ""),
        (r"^{\circ}", r"^\circ"),
    ] {
        s = s.replace(from, to);
    }
    s
}

fn squash(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).collect()
}

fn collect_pandoc(v: &serde_json::Value, math: &mut Vec<String>, text: &mut String) {
    match v {
        serde_json::Value::Object(o) => {
            match o.get("t").and_then(|t| t.as_str()) {
                Some("Math") => {
                    if let Some(tex) = o.get("c").and_then(|c| c.get(1)).and_then(|t| t.as_str()) {
                        math.push(tex.to_string());
                    }
                    return;
                }
                Some("Str") => {
                    if let Some(s) = o.get("c").and_then(|c| c.as_str()) {
                        text.push_str(s);
                    }
                }
                Some("Space") => text.push(' '),
                _ => {}
            }
            for val in o.values() {
                collect_pandoc(val, math, text);
            }
        }
        serde_json::Value::Array(a) => {
            for val in a {
                collect_pandoc(val, math, text);
            }
        }
        _ => {}
    }
}

fn pandoc_round_trip(docx: &[u8]) {
    let probe = std::process::Command::new("pandoc").arg("--version").output();
    if !probe.is_ok_and(|o| o.status.success()) {
        println!("NOTICE: pandoc not found on PATH — skipping the .docx round-trip oracle");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("fixture.docx");
    std::fs::write(&path, docx).unwrap();
    let out = std::process::Command::new("pandoc")
        .args(["-f", "docx", "-t", "json"])
        .arg(&path)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "pandoc failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let (mut math, mut text) = (Vec::new(), String::new());
    collect_pandoc(&json, &mut math, &mut text);

    assert!(
        text.contains(common::HU_SAMPLE),
        "pandoc text lacks {:?}: {text}",
        common::HU_SAMPLE
    );
    assert!(text.contains("Ő és Ű is számít."), "{text}");
    assert_eq!(
        math.len(),
        common::GROUP_A_FORMULAS.len(),
        "pandoc Math nodes: {math:#?}"
    );
    let mut mismatches = Vec::new();
    for (f, tex) in common::GROUP_A_FORMULAS.iter().zip(&math) {
        let expected = squash(&hm_math_core::normalize(f.latex).latex);
        let got = squash(&hm_math_core::normalize(&pandoc_canon(tex)).latex);
        if expected != got {
            mismatches.push(format!(
                "{}: pandoc {tex:?} → {got:?}, expected {expected:?}",
                f.latex
            ));
        }
    }
    assert!(
        mismatches.is_empty(),
        "pandoc round trip:\n{}",
        mismatches.join("\n")
    );
}

/// The figure kinds added in Phases 1–3 (statistics charts, graphs, geometry scenes, probability trees) export like every other parametric figure: rendered
/// into the PDF and embedded in the `.docx` as a print-resolution PNG with its SVG, without warnings.
#[test]
fn new_kind_figures_export_to_pdf_and_docx() {
    use hm_store::model::Figure;

    for kind in ["chart", "graph", "geometry", "tree"] {
        let mut ws = common::fixture_gyakorlo();
        let assets = common::FixtureAssets::new();
        ws.doc.groups[0].items.truncate(1);
        let item = &mut ws.doc.groups[0].items[0];
        let id = format!("fig-{kind}");
        item.content_doc = common::doc(vec![
            common::p(vec![common::t("Olvasd le az ábráról!")]),
            common::figure(&id, Some(80.0)),
        ]);
        item.diagrams = vec![Figure::Parametric {
            id: id.clone(),
            spec: hm_diagrams::default_spec(kind).expect("default spec"),
            width_mm: Some(80.0),
        }];

        let pdf = export_pdf(&ws, STUDENT_A, &assets).expect("export_pdf");
        assert!(
            pdf.warnings.is_empty(),
            "{kind} PDF warnings: {:#?}",
            pdf.warnings
        );
        assert!(pdf.bytes.starts_with(b"%PDF"), "{kind}: not a PDF");
        save(&format!("figure-{kind}.pdf"), &pdf.bytes);

        let docx = export_docx(&ws, STUDENT_A, &assets).expect("export_docx");
        assert!(
            docx.warnings.is_empty(),
            "{kind} docx warnings: {:#?}",
            docx.warnings
        );
        let files = unzip(&docx.bytes);
        let png = files
            .iter()
            .find(|(k, _)| k.starts_with("word/media/") && k.ends_with(".png"))
            .map(|(_, v)| v)
            .unwrap_or_else(|| panic!("{kind}: no PNG in docx: {:?}", files.keys().collect::<Vec<_>>()));
        // 80 mm at ≥ 300 DPI is at least 945 px wide.
        assert!(
            png_size(png).0 >= 945,
            "{kind}: PNG too small for print: {:?}",
            png_size(png)
        );
        assert!(
            files
                .keys()
                .any(|k| k.starts_with("word/media/") && k.ends_with(".svg")),
            "{kind}: SVG companion missing"
        );
        save(&format!("figure-{kind}.docx"), &docx.bytes);
    }
}

#[test]
fn figure_captions_and_rows_export_to_pdf_and_docx() {
    use hm_store::model::Figure;
    use serde_json::json;

    let mut ws = common::fixture_gyakorlo();
    let assets = common::FixtureAssets::new();
    ws.doc.groups[0].items.truncate(1);
    let item = &mut ws.doc.groups[0].items[0];
    let ids = ["cap-a", "cap-b", "cap-c", "cap-d", "cap-e"];
    let cap = |text: &str, latex: Option<&str>| {
        let mut v = vec![json!({"type": "text", "text": text})];
        if let Some(l) = latex {
            v.push(json!({"type": "mathInline", "attrs": {"latex": l}}));
        }
        v
    };
    item.content_doc = common::doc(vec![
        common::p(vec![common::t("Jelöld be a halmazokat!")]),
        json!({"type": "figure", "attrs": {"ref": ids[0], "widthMm": 60}, "content": cap("Egyedi ábrafelirat ", Some("A \\cup B"))}),
        json!({"type": "figureRow", "content": ids.iter().enumerate().map(|(k, id)| {
            let mut n = json!({"type": "figureRowItem", "attrs": {"ref": id}});
            if k != 2 {
                n["content"] = json!(cap(&format!("Sorfelirat {}. ", k + 1), Some("A \\cap B")));
            }
            n
        }).collect::<Vec<_>>()}),
    ]);
    item.diagrams = ids
        .iter()
        .map(|id| Figure::Parametric {
            id: (*id).into(),
            spec: hm_diagrams::default_spec("chart").expect("default spec"),
            width_mm: Some(60.0),
        })
        .collect();

    let pdf = export_pdf(&ws, STUDENT_A, &assets).expect("export_pdf");
    assert!(pdf.warnings.is_empty(), "PDF warnings: {:#?}", pdf.warnings);
    let text = pdf_text::extract(&pdf.bytes);
    assert!(text.contains("Egyedi ábrafelirat"), "caption missing:\n{text}");
    for k in [1, 2, 4, 5] {
        assert!(
            text.contains(&format!("Sorfelirat {k}.")),
            "row caption {k} missing:\n{text}"
        );
    }
    save("figure-captions-rows.pdf", &pdf.bytes);

    let docx = export_docx(&ws, STUDENT_A, &assets).expect("export_docx");
    assert!(docx.warnings.is_empty(), "docx warnings: {:#?}", docx.warnings);
    let files = unzip(&docx.bytes);
    let xml = std::str::from_utf8(&files["word/document.xml"]).unwrap();
    let doc = roxmltree::Document::parse(xml).expect("well-formed document.xml");
    let w = |n: &roxmltree::Node, t: &str| n.has_tag_name((NS_W, t));
    // The caption is a paragraph directly under the image paragraph (which is kept with it).
    let caption_para = doc
        .descendants()
        .find(|n| {
            w(n, "p")
                && n.descendants()
                    .any(|t| w(&t, "t") && t.text().is_some_and(|s| s.contains("Egyedi ábrafelirat")))
        })
        .expect("caption paragraph");
    assert!(
        caption_para.descendants().any(|n| n.tag_name().name() == "oMath"),
        "caption math must be OMML"
    );
    let prev = caption_para
        .prev_siblings()
        .skip(1)
        .find(|n| n.is_element())
        .expect("image paragraph before the caption");
    assert!(prev.descendants().any(|n| w(&n, "keepNext")));
    assert!(prev.descendants().any(|n| n.tag_name().name() == "drawing"));
    // The row is one borderless table: 5 figures → 3 columns, two table rows, no table borders.
    let tbl = doc
        .descendants()
        .find(|n| w(n, "tbl") && n.descendants().any(|d| d.tag_name().name() == "drawing"))
        .expect("figure row table");
    assert_eq!(tbl.descendants().filter(|n| w(n, "gridCol")).count(), 3);
    assert_eq!(tbl.children().filter(|n| w(n, "tr")).count(), 2);
    assert!(!tbl.descendants().any(|n| w(&n, "tblBorders")));
    assert_eq!(
        tbl.descendants()
            .filter(|n| n.tag_name().name() == "drawing")
            .count(),
        5
    );
    save("figure-captions-rows.docx", &docx.bytes);
}

/// Track C (ADR-026): every figure of the fixture exam wrapped (right side, text beside it). Both exports are clean,
/// the PDF keeps all the text, the `.docx` has native floating pictures, and wrapping costs < 10 % export time.
fn wrapped_fixture() -> hm_store::model::Worksheet {
    fn wrap_all(v: &mut serde_json::Value) {
        if v["type"] == "figure" {
            v["attrs"]["align"] = "right".into();
            v["attrs"]["wrap"] = true.into();
            v["attrs"]["widthMm"] = 50.into();
        }
        if let Some(c) = v["content"].as_array_mut() {
            c.iter_mut().for_each(wrap_all);
        }
    }
    let mut ws = common::fixture_exam();
    for item in &mut ws.doc.groups[0].items {
        wrap_all(&mut item.content_doc);
    }
    ws
}

#[test]
fn wrapped_figures_export_to_pdf_and_docx() {
    let ws = wrapped_fixture();
    let assets = common::FixtureAssets::new();
    let pdf = export_pdf(&ws, STUDENT_A, &assets).expect("export_pdf");
    assert!(pdf.warnings.is_empty(), "PDF warnings: {:#?}", pdf.warnings);
    let text = pdf_text::extract(&pdf.bytes);
    assert!(text.contains("hegyesszögeit"), "{text}");
    save("wrapped-figures.pdf", &pdf.bytes);
    let sol = export_pdf(&ws, Variant::solutions(0), &assets).expect("solutions");
    assert!(sol.warnings.is_empty(), "{:#?}", sol.warnings);

    let docx = export_docx(&ws, STUDENT_A, &assets).expect("export_docx");
    assert!(docx.warnings.is_empty(), "docx warnings: {:#?}", docx.warnings);
    let files = unzip(&docx.bytes);
    let xml = std::str::from_utf8(&files["word/document.xml"]).unwrap();
    let doc = roxmltree::Document::parse(xml).expect("well-formed document.xml");
    let anchors: Vec<_> = doc
        .descendants()
        .filter(|n| n.tag_name().name() == "anchor")
        .collect();
    assert!(!anchors.is_empty());
    for a in anchors {
        assert!(a.children().any(|c| c.tag_name().name() == "wrapSquare"));
        // Anchored in a text paragraph, which is what flows beside it.
        let p = a.ancestors().find(|n| n.tag_name().name() == "p").unwrap();
        assert!(p.descendants().any(|n| n.tag_name().name() == "t"));
    }
    save("wrapped-figures.docx", &docx.bytes);
}

/// ADR-026 §7: wrapping must not slow the export by 10 % or more (fresh compiles, medians of 9).
#[test]
#[ignore = "timing; part of `scripts/verify.sh full`"]
fn wrapped_figures_cost_under_ten_percent_export_time() {
    let assets = common::FixtureAssets::new();
    let (plain, wrapped) = (common::fixture_exam(), wrapped_fixture());
    hm_export::warm_up();
    let time = |ws: &hm_store::model::Worksheet| {
        let mut v: Vec<f64> = (0..9)
            .map(|_| {
                typst::comemo::evict(0);
                let t = Instant::now();
                export_pdf(ws, STUDENT_A, &assets).unwrap();
                t.elapsed().as_secs_f64() * 1e3
            })
            .collect();
        v.sort_by(f64::total_cmp);
        v[4]
    };
    let _ = (time(&plain), time(&wrapped));
    let (p, w) = (time(&plain), time(&wrapped));
    println!(
        "fixture export: plain {p:.1} ms, wrapped {w:.1} ms ({:+.1} %)",
        (w / p - 1.0) * 100.0
    );
    // 2 ms absolute slack for timer noise on a ~50 ms export.
    assert!(w <= p * 1.10 + 2.0, "plain {p:.1} ms, wrapped {w:.1} ms");
}
