//! Pipeline tests that run today, independent of the still-in-progress `hm-math-core` / `hm-diagrams`
//! implementations: they substitute a test-only Tiptap parser, the fixture's verified Typst table and a hand-made
//! triangle SVG via [`Engines`]. The gate tests (`tests/export_gates.rs`) run the same fixture through the public API
//! with the real engines.
#![allow(clippy::unwrap_used, clippy::expect_used)]

#[path = "../tests/common/mod.rs"]
pub(crate) mod common;

use std::sync::OnceLock;
use std::time::Instant;

use hm_diagrams::{DiagramError, DiagramSpec, RenderedDiagram};
use hm_math_core::doc::{Block, DocError, Inline, ListStyle};
use serde_json::Value;

use crate::content::Engines;
use crate::{PrintPrefs, Variant, WarningCode};

// ------------------------------------------------------------------ test engines

/// Minimal parser for the ADR-015 vocabulary (test-only stand-in for `hm_math_core::doc::parse`).
fn test_parse(doc: &Value) -> Result<Vec<Block>, DocError> {
    if doc.get("type").and_then(Value::as_str) != Some("doc") {
        return Err(DocError::NotADoc);
    }
    blocks(doc)
}

fn children(v: &Value) -> &[Value] {
    v.get("content")
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

fn attr<'a>(v: &'a Value, k: &str) -> Option<&'a Value> {
    v.get("attrs").and_then(|a| a.get(k))
}

fn blocks(v: &Value) -> Result<Vec<Block>, DocError> {
    children(v).iter().map(block).collect()
}

fn block(v: &Value) -> Result<Block, DocError> {
    let ty = v.get("type").and_then(Value::as_str).unwrap_or_default();
    Ok(match ty {
        "paragraph" => Block::Paragraph(children(v).iter().map(inline).collect::<Result<_, _>>()?),
        "mathDisplay" => Block::MathDisplay {
            latex: attr(v, "latex")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .into(),
        },
        "orderedList" => Block::OrderedList {
            style: if attr(v, "type").and_then(Value::as_str) == Some("a") {
                ListStyle::LowerAlpha
            } else {
                ListStyle::Decimal
            },
            start: attr(v, "start").and_then(Value::as_u64).unwrap_or(1) as u32,
            items: children(v).iter().map(blocks).collect::<Result<_, _>>()?,
        },
        "bulletList" => Block::BulletList {
            items: children(v).iter().map(blocks).collect::<Result<_, _>>()?,
        },
        "figure" => Block::Figure {
            ref_id: attr(v, "ref").and_then(Value::as_str).unwrap_or_default().into(),
            width_mm: attr(v, "widthMm").and_then(Value::as_f64),
            align: match attr(v, "align").and_then(Value::as_str) {
                Some("left") => hm_math_core::doc::FigureAlign::Left,
                Some("right") => hm_math_core::doc::FigureAlign::Right,
                _ => hm_math_core::doc::FigureAlign::Center,
            },
            caption: Vec::new(),
            wrap: false,
        },
        other => return Err(DocError::UnknownNode(other.into())),
    })
}

fn inline(v: &Value) -> Result<Inline, DocError> {
    let ty = v.get("type").and_then(Value::as_str).unwrap_or_default();
    Ok(match ty {
        "text" => {
            let marks: Vec<&str> = v
                .get("marks")
                .and_then(Value::as_array)
                .map(|ms| ms.iter().filter_map(|m| m.get("type")?.as_str()).collect())
                .unwrap_or_default();
            Inline::Text {
                text: v.get("text").and_then(Value::as_str).unwrap_or_default().into(),
                bold: marks.contains(&"bold"),
                italic: marks.contains(&"italic"),
                underline: marks.contains(&"underline"),
            }
        }
        "mathInline" => Inline::Math {
            latex: attr(v, "latex")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .into(),
        },
        "hardBreak" => Inline::HardBreak,
        other => return Err(DocError::UnknownNode(other.into())),
    })
}

/// The fixture's verified Typst; unknown LaTeX passes through (and then falls back to plain text).
fn test_to_typst(latex: &str) -> String {
    common::all_formulas()
        .iter()
        .find(|f| f.latex == latex)
        .map_or_else(|| latex.to_string(), |f| f.typst.to_string())
}

fn test_plain(latex: &str) -> String {
    latex.replace("{,}", ",")
}

/// Plain-run OMML (structure is tested in the gates with the real emitter).
fn test_to_omml(latex: &str, display: bool) -> String {
    let inner = format!(
        "<m:oMath><m:r><m:t>{}</m:t></m:r></m:oMath>",
        crate::xml::escape(&test_plain(latex))
    );
    if display {
        format!("<m:oMathPara>{inner}</m:oMathPara>")
    } else {
        inner
    }
}

/// Hand-made right triangle (what `hm_diagrams::render` will produce, roughly).
fn test_render(_spec: &DiagramSpec) -> Result<RenderedDiagram, DiagramError> {
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="300" height="200" viewBox="0 0 300 200"><rect x="0" y="0" width="300" height="200" fill="#ffffff"/><polygon points="40,170 260,170 40,40" fill="none" stroke="#000000" stroke-width="1.6"/><path d="M 52 170 A 12 12 0 0 0 40 158" fill="none" stroke="#000000" stroke-width="1"/><circle cx="44" cy="166" r="1.3" fill="#000000"/><text x="28" y="186" font-family="Libertinus Serif" font-size="16" fill="#000000">C</text><text x="264" y="186" font-family="Libertinus Serif" font-size="16" fill="#000000">B</text><text x="28" y="36" font-family="Libertinus Serif" font-size="16" fill="#000000">A</text><text x="130" y="192" font-family="Libertinus Serif" font-size="14" fill="#000000">a = 6 cm</text><text x="150" y="98" font-family="Libertinus Serif" font-size="14" fill="#000000">c (Ő)</text></svg>"##;
    Ok(RenderedDiagram {
        svg: svg.into(),
        width: 300.0,
        height: 200.0,
        alt_hu: "Derékszögű háromszög".into(),
    })
}

const TEST_ENGINES: Engines = Engines {
    parse: test_parse,
    to_typst: test_to_typst,
    to_omml: test_to_omml,
    to_plain_text: test_plain,
    render_diagram: test_render,
};

pub(crate) fn scratch_dir() -> Option<std::path::PathBuf> {
    // Set `HM_EXPORT_SCRATCH=<dir>` to keep the produced files for visual inspection.
    let dir = std::path::PathBuf::from(std::env::var_os("HM_EXPORT_SCRATCH")?);
    std::fs::create_dir_all(&dir).ok().map(|_| dir)
}

fn assets() -> &'static common::FixtureAssets {
    static A: OnceLock<common::FixtureAssets> = OnceLock::new();
    A.get_or_init(common::FixtureAssets::new)
}

fn pdf_text(bytes: &[u8]) -> String {
    common::pdf_text::extract(bytes)
}

const STUDENT_A: Variant = Variant::student(0);

fn prefs() -> &'static PrintPrefs {
    static P: OnceLock<PrintPrefs> = OnceLock::new();
    P.get_or_init(PrintPrefs::default)
}

// ------------------------------------------------------------------ tests

#[test]
fn pipeline_pdf_with_fixture_engines() {
    let ws = common::fixture_exam();
    let out = crate::pdf::export(&ws, STUDENT_A, prefs(), assets(), &TEST_ENGINES).expect("pdf");
    assert!(out.bytes.starts_with(b"%PDF-"));
    assert!(out.page_count >= 1);
    assert!(out.warnings.is_empty(), "{:?}", out.warnings);
    let text = pdf_text(&out.bytes);
    for word in [
        "Név:",
        "Osztály:",
        "Dátum:",
        "Csoport:",
        "Pontszám:",
        "Jegy:",
        "/ 40",
        "pont",
        "feladat",
    ] {
        assert!(text.contains(word), "missing {word:?} in {text}");
    }
    assert!(text.contains(common::HU_SAMPLE), "{text}");
    assert!(
        text.contains("3,5") && text.contains("0,25") && !text.contains("3, 5"),
        "{text}"
    );
    assert!(text.contains("1. oldal"), "{text}");
    if let Some(dir) = scratch_dir() {
        std::fs::write(dir.join("unit_temazaro_A.pdf"), &out.bytes).unwrap();
    }
}

#[test]
fn pipeline_pdf_variants_compile() {
    let ws = common::fixture_exam();
    let gy = common::fixture_gyakorlo();
    for (name, ws, variant) in [
        ("unit_temazaro_B", &ws, Variant::student(1)),
        ("unit_megoldas_A", &ws, Variant::solutions(0)),
        ("unit_gyakorlo_A", &gy, STUDENT_A),
    ] {
        let out = crate::pdf::export(ws, variant, prefs(), assets(), &TEST_ENGINES).expect(name);
        let text = pdf_text(&out.bytes);
        if variant.is_solutions() {
            assert!(text.contains("Modellmegoldás"), "{text}");
            assert!(text.contains("Ehhez a feladathoz még nincs megoldás."), "{text}");
            assert!(text.contains("Sokszínű 10."), "{text}");
        }
        if name == "unit_gyakorlo_A" {
            assert!(
                !text.contains("Név:") && text.contains("2026. december 3."),
                "{text}"
            );
        }
        if let Some(dir) = scratch_dir() {
            std::fs::write(dir.join(format!("{name}.pdf")), &out.bytes).unwrap();
        }
    }
}

#[test]
fn broken_formula_and_figure_fall_back_with_warnings() {
    let mut ws = common::fixture_exam();
    // A formula the Typst emitter cannot handle and an asset that does not exist.
    ws.doc.groups[0].items[0].content_doc = common::doc(vec![common::p(vec![
        common::t("Hibás: "),
        serde_json::json!({"type": "mathInline", "attrs": {"latex": "sqrt(x"}}),
        serde_json::json!({"type": "mathInline", "attrs": {"latex": "undefinedvar + 1"}}),
    ])]);
    if let hm_store::model::Figure::Asset { path, .. } = &mut ws.doc.groups[0].items[5].diagrams[0] {
        *path = "missing.png".into();
    }
    let out =
        crate::pdf::export(&ws, STUDENT_A, prefs(), assets(), &TEST_ENGINES).expect("pdf despite errors");
    let codes: Vec<WarningCode> = out.warnings.iter().map(|w| w.code).collect();
    assert_eq!(
        codes.iter().filter(|c| **c == WarningCode::MathFallback).count(),
        2,
        "{:?}",
        out.warnings
    );
    assert!(
        codes.contains(&WarningCode::FigureUnavailable),
        "{:?}",
        out.warnings
    );
    assert!(out.warnings.iter().all(|w| w.task.is_some()));
}

#[test]
fn public_api_exports_with_real_engines() {
    // The public API with the real math-core / diagrams engines.
    let ws = common::fixture_exam();
    let out = crate::export_pdf(&ws, STUDENT_A, assets()).expect("pdf");
    assert!(out.bytes.starts_with(b"%PDF-"));
    assert!(out.warnings.is_empty(), "{:?}", out.warnings);
}

#[test]
fn empty_group_is_a_stable_error() {
    let mut ws = common::fixture_exam();
    ws.doc.groups[1].items.clear();
    let err = crate::export_pdf(&ws, Variant::student(1), assets()).unwrap_err();
    assert_eq!(err.code(), "group_empty");
    let err = crate::export_pdf(&ws, Variant::student(7), assets()).unwrap_err();
    assert_eq!(err.code(), "group_empty");
}

#[test]
fn warm_compile_is_fast() {
    crate::warm_up();
    let ws = common::fixture_exam();
    let _ = crate::pdf::export(&ws, STUDENT_A, prefs(), assets(), &TEST_ENGINES).unwrap();
    let mut times = Vec::new();
    for _ in 0..7 {
        let t = Instant::now();
        let _ = crate::pdf::export(&ws, STUDENT_A, prefs(), assets(), &TEST_ENGINES).unwrap();
        times.push(t.elapsed().as_secs_f64() * 1000.0);
    }
    times.sort_by(f64::total_cmp);
    println!(
        "warm compile (fixture engines): median {:.1} ms, all {times:.1?}",
        times[3]
    );
    assert!(times[3] < 100.0, "median {:.1} ms", times[3]);
}

/// Oracle for `hm_math_core::to_typst`: math-core's markup must lay out exactly like the encoding verified in
/// `probe.rs` / the fixture table (same glyphs, same positions within 0.05 pt).
#[test]
fn real_to_typst_renders_like_verified_encoding() {
    let mut bad = Vec::new();
    for f in common::all_formulas() {
        let raw = hm_math_core::to_typst(f.latex);
        let real = crate::typst_fixups::apply(&raw);
        let a = crate::probe::math_glyphs(&real);
        let raw_glyphs = crate::probe::math_glyphs(&raw);
        if raw_glyphs.len() != b_len(f.typst) || raw != real {
            println!("RAW-DIFF {:40} raw={raw:40} fixed={real}", f.latex);
        }
        let b = crate::probe::math_glyphs(f.typst);
        let same = a.len() == b.len()
            && a.iter()
                .zip(&b)
                .all(|(x, y)| same_char(&x.ch, &y.ch) && ((x.x - a[0].x) - (y.x - b[0].x)).abs() < 0.05);
        if !same {
            let show = |g: &[crate::probe::PlacedGlyph]| {
                g.iter()
                    .map(|g| format!("{}@{:.2}", g.ch, g.x))
                    .collect::<Vec<_>>()
                    .join(" ")
            };
            bad.push(format!(
                "{}\n   math-core: {real}\n      {}\n   verified : {}\n      {}",
                f.latex,
                show(&a),
                f.typst,
                show(&b)
            ));
        }
    }
    assert!(
        bad.is_empty(),
        "{} formula(s) differ:\n{}",
        bad.len(),
        bad.join("\n")
    );
}

fn b_len(typst: &str) -> usize {
    crate::probe::math_glyphs(typst).len()
}

/// U+00B7 MIDDLE DOT (math-core) and U+22C5 DOT OPERATOR (Typst `dot`) lay out identically.
fn same_char(a: &str, b: &str) -> bool {
    a == b || (matches!(a, "·" | "⋅") && matches!(b, "·" | "⋅"))
}

fn unzip(bytes: &[u8]) -> std::collections::BTreeMap<String, Vec<u8>> {
    use std::io::Read;
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).expect("zip");
    let mut out = std::collections::BTreeMap::new();
    for i in 0..z.len() {
        let mut f = z.by_index(i).unwrap();
        let mut v = Vec::new();
        f.read_to_end(&mut v).unwrap();
        out.insert(f.name().unwrap().to_string(), v);
    }
    out
}

#[test]
fn pipeline_docx_with_fixture_engines() {
    let ws = common::fixture_exam();
    let gy = common::fixture_gyakorlo();
    for (name, ws, variant) in [
        ("unit_temazaro_A", &ws, STUDENT_A),
        ("unit_megoldas_A", &ws, Variant::solutions(0)),
        ("unit_gyakorlo_A", &gy, STUDENT_A),
    ] {
        let out = crate::docx::export(ws, variant, prefs(), assets(), &TEST_ENGINES).expect(name);
        assert!(out.warnings.is_empty(), "{name}: {:?}", out.warnings);
        let again = crate::docx::export(ws, variant, prefs(), assets(), &TEST_ENGINES).unwrap();
        assert_eq!(out.bytes, again.bytes, "{name}: not deterministic");
        let files = unzip(&out.bytes);
        for (path, data) in &files {
            if path.ends_with(".xml") || path.ends_with(".rels") {
                let text = std::str::from_utf8(data).unwrap();
                roxmltree::Document::parse(text).unwrap_or_else(|e| panic!("{name} {path}: {e}"));
            }
        }
        let doc = std::str::from_utf8(&files["word/document.xml"]).unwrap();
        assert!(doc.contains(common::HU_SAMPLE));
        assert_eq!(doc.matches("<w:drawing>").count(), 2, "{name}");
        assert_eq!(doc.matches("svgBlip").count(), 1, "{name}");
        if let Some(dir) = scratch_dir() {
            std::fs::write(dir.join(format!("{name}.docx")), &out.bytes).unwrap();
        }
    }
}

#[test]
fn official_guide_renders_in_pdf_and_docx() {
    // ADR-020: the solution sheet prints the útmutató table; the student sheet never shows guide figures.
    let ws = common::fixture_erettsegi();
    let out = crate::export_pdf(&ws, Variant::solutions(0), assets()).expect("pdf");
    assert!(out.warnings.is_empty(), "{:?}", out.warnings);
    let text = pdf_text(&out.bytes);
    for needle in [
        "Összesen:",
        "első megoldás",
        "második megoldás",
        "Megjegyzés:",
        "11 pont",
    ] {
        assert!(text.contains(needle), "{needle} missing in {text}");
    }
    let student = crate::export_pdf(&ws, Variant::student(0), assets()).expect("pdf");
    let student_text = pdf_text(&student.bytes);
    assert!(!student_text.contains("Összesen:"));
    let docx = crate::export_docx(&ws, Variant::solutions(0), assets()).expect("docx");
    let files = unzip(&docx.bytes);
    let doc = std::str::from_utf8(&files["word/document.xml"]).unwrap();
    roxmltree::Document::parse(doc).expect("well-formed");
    assert!(doc.contains("HMGuideCell") && doc.contains("Összesen:") && doc.contains("második megoldás"));
    assert_eq!(doc.matches("<w:tbl>").count(), 4, "one table per solution");
}
