//! Legacy Word importer (ADR-012, SPEC §5.5 item 2): fixture `.docx` packages are built programmatically
//! (OOXML parts written into a zip) and run through `hm_export::docx_import`.
//!
//! Covers Word auto-numbering, typed numbering (`1.)`, `2. feladat`, `3/a`, `b)`, `4)`), point hints, solutions,
//! OMML (fraction, root with index, superscript, cases, vector, Hungarian interval), embedded PNG, an Equation
//! Editor 3.0 OLE object (compound file with an `Equation Native` stream) and a broken one falling back to its
//! preview image, plus a round trip through our own `.docx` writer.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::io::Write;

use hm_export::docx_import::{
    EQUATION_FAILED_HU, ImportedProblem, WordImportError, file_topic, grade_from_folder, import_docx_bytes,
    import_word_bytes, mtef, ole,
};
use hm_store::model::Figure;
use serde_json::Value;

const NS: &str = concat!(
    r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" "#,
    r#"xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math" "#,
    r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
    r#"xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" "#,
    r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
    r#"xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture" "#,
    r#"xmlns:v="urn:schemas-microsoft-com:vml" "#,
    r#"xmlns:o="urn:schemas-microsoft-com:office:office""#
);

/// 1×1 PNG.
const PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52, 0x00,
    0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f, 0x15, 0xc4, 0x89, 0x00,
    0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78, 0xda, 0x63, 0x64, 0x60, 0xf8, 0x5f, 0x0f, 0x00, 0x02,
    0x87, 0x01, 0x80, 0xeb, 0x47, 0xba, 0x92, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42,
    0x60, 0x82,
];

#[derive(Default)]
struct Docx {
    body: String,
    numbering: Option<String>,
    rels: Vec<(String, &'static str, String)>,
    files: Vec<(String, Vec<u8>)>,
}

const REL_IMAGE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image";
const REL_OLE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/oleObject";
const REL_NUMBERING: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/numbering";

impl Docx {
    fn add_part(&mut self, rel_id: &str, rel_type: &'static str, target: &str, bytes: Vec<u8>) {
        self.rels.push((rel_id.into(), rel_type, target.into()));
        self.files.push((format!("word/{target}"), bytes));
    }

    fn bytes(&self) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        let opts = zip::write::SimpleFileOptions::default();
        let put = |zip: &mut zip::ZipWriter<_>, name: &str, data: &[u8]| {
            zip.start_file(name, opts).unwrap();
            zip.write_all(data).unwrap();
        };
        put(
            &mut zip,
            "[Content_Types].xml",
            br#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/><Default Extension="bin" ContentType="application/vnd.openxmlformats-officedocument.oleObject"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#,
        );
        put(
            &mut zip,
            "_rels/.rels",
            br#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#,
        );
        let mut rels = self.rels.clone();
        if let Some(n) = &self.numbering {
            rels.push(("rIdNum".into(), REL_NUMBERING, "numbering.xml".into()));
            put(&mut zip, "word/numbering.xml", n.as_bytes());
        }
        let rel_xml: String = rels
            .iter()
            .map(|(id, t, target)| format!(r#"<Relationship Id="{id}" Type="{t}" Target="{target}"/>"#))
            .collect();
        put(
            &mut zip,
            "word/_rels/document.xml.rels",
            format!(
                r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{rel_xml}</Relationships>"#
            )
            .as_bytes(),
        );
        put(
            &mut zip,
            "word/document.xml",
            format!(
                r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document {NS}><w:body>{}<w:sectPr/></w:body></w:document>"#,
                self.body
            )
            .as_bytes(),
        );
        for (name, data) in &self.files {
            put(&mut zip, name, data);
        }
        zip.finish().unwrap().into_inner()
    }
}

fn r(text: &str) -> String {
    format!(r#"<w:r><w:t xml:space="preserve">{text}</w:t></w:r>"#)
}
fn bold(text: &str) -> String {
    format!(r#"<w:r><w:rPr><w:b/></w:rPr><w:t xml:space="preserve">{text}</w:t></w:r>"#)
}
fn p(content: &str) -> String {
    format!("<w:p>{content}</w:p>")
}
fn p_num(num_id: u32, ilvl: u8, content: &str) -> String {
    format!(
        r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="{ilvl}"/><w:numId w:val="{num_id}"/></w:numPr></w:pPr>{content}</w:p>"#
    )
}
fn math(inner: &str) -> String {
    format!("<m:oMath>{inner}</m:oMath>")
}
fn mr(t: &str) -> String {
    format!("<m:r><m:t>{t}</m:t></m:r>")
}

const NUMBERING: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<w:numbering xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:abstractNum w:abstractNumId="0">
    <w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%1."/></w:lvl>
    <w:lvl w:ilvl="1"><w:start w:val="1"/><w:numFmt w:val="lowerLetter"/><w:lvlText w:val="%2)"/></w:lvl>
  </w:abstractNum>
  <w:abstractNum w:abstractNumId="1">
    <w:lvl w:ilvl="0"><w:numFmt w:val="bullet"/><w:lvlText w:val="•"/></w:lvl>
  </w:abstractNum>
  <w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num>
  <w:num w:numId="2"><w:abstractNumId w:val="1"/></w:num>
</w:numbering>"#;

fn import(docx: &Docx) -> (Vec<ImportedProblem>, Vec<String>, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let res = import_docx_bytes(&docx.bytes(), dir.path()).expect("import");
    (res.problems, res.warnings_hu, dir)
}

/// All `latex` attributes of math nodes, in document order.
fn maths(doc: &Value) -> Vec<String> {
    fn walk(v: &Value, out: &mut Vec<String>) {
        if let Some(l) = v.pointer("/attrs/latex").and_then(Value::as_str) {
            out.push(l.to_string());
        }
        if let Some(Value::Array(c)) = v.get("content") {
            c.iter().for_each(|x| walk(x, out));
        }
    }
    let mut out = Vec::new();
    walk(doc, &mut out);
    out
}

fn text(doc: &Value) -> String {
    hm_math_core::doc::plain_text(doc)
}

fn sub_parts(doc: &Value) -> usize {
    doc["content"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|b| b["type"] == "orderedList" && b["attrs"]["type"] == "a")
        .map(|b| b["content"].as_array().unwrap().len())
        .sum()
}

fn assert_has_math(doc: &Value, expected: &str) {
    let all = maths(doc);
    assert!(
        all.iter().any(|m| hm_math_core::same_math(m, expected)),
        "no formula equal to {expected:?} in {all:?}"
    );
}

#[test]
fn word_auto_numbering_splits_problems_and_sub_parts() {
    let body = [
        p(&bold("Témazáró dolgozat – 10.B")),
        p_num(
            1,
            0,
            &format!(
                "{}{}",
                r("Oldd meg az egyenletrendszert! (6 pont)"),
                math(&format!(
                    "<m:f><m:num>{}</m:num><m:den>{}</m:den></m:f>",
                    mr("x"),
                    mr("2")
                ))
            ),
        ),
        p_num(1, 1, &r("a valós számok halmazán;")),
        p_num(1, 1, &r("az egész számok halmazán.")),
        p_num(1, 0, &r("Mennyi a kocka térfogata, ha az éle 3,5 cm?")),
        p_num(2, 0, &r("felírás")),
        p_num(2, 0, &r("számolás")),
        p_num(1, 0, &r("Harmadik feladat. (4 pont)")),
    ]
    .concat();
    let docx = Docx {
        body,
        numbering: Some(NUMBERING.into()),
        ..Default::default()
    };
    let (problems, warnings, _dir) = import(&docx);
    assert_eq!(problems.len(), 3, "{problems:#?}");
    assert_eq!(problems[0].label, "1.");
    assert_eq!(problems[1].label, "2.");
    assert_eq!(problems[2].label, "3.");
    assert_eq!(problems[0].points, Some(6));
    assert_eq!(problems[2].points, Some(4));
    assert_eq!(problems[1].points, None);
    assert_eq!(sub_parts(&problems[0].content_doc), 2);
    assert!(text(&problems[0].content_doc).contains("a) a valós számok halmazán"));
    assert!(!text(&problems[0].content_doc).contains("pont"));
    assert_has_math(&problems[0].content_doc, "\\frac{x}{2}");
    // bullets stay inside problem 2
    let p2 = &problems[1].content_doc;
    assert!(
        p2["content"]
            .as_array()
            .unwrap()
            .iter()
            .any(|b| b["type"] == "bulletList")
    );
    // The bold title is taken as a heading (ADR-025 §3), but a worksheet title never becomes a topic.
    assert!(!warnings.iter().any(|w| w.contains("címet")), "{warnings:?}");
    assert!(problems.iter().all(|p| p.heading_path.is_empty()));
}

#[test]
fn typed_numbering_patterns_points_and_solutions() {
    let body = [
        p(&r("1.) Számítsd ki a kifejezés értékét! (3 pont)")),
        p(&r("2. feladat: Egy derékszögű háromszög befogói 3 cm és 4 cm.")),
        p(&r("Mekkora az átfogó?")),
        p(&r("Megoldás: az átfogó 5 cm.")),
        p(&r("3/a Bontsd szorzattá: (2 pont)")),
        p(&r("b) Egyszerűsítsd a törtet! (2 pont)")),
        p(&r("4) Ábrázold a függvényt!")),
    ]
    .concat();
    let docx = Docx {
        body,
        ..Default::default()
    };
    let (problems, warnings, _dir) = import(&docx);
    let labels: Vec<&str> = problems.iter().map(|p| p.label.as_str()).collect();
    assert_eq!(labels, ["1.)", "2. feladat", "3.", "4)"]);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(problems[0].points, Some(3));
    assert!(text(&problems[0].content_doc).starts_with("Számítsd ki"));
    assert!(text(&problems[1].content_doc).contains("Mekkora az átfogó?"));
    let sol = problems[1].solution_doc.as_ref().expect("solution");
    assert_eq!(text(sol), "az átfogó 5 cm.");
    assert!(!text(&problems[1].content_doc).contains("Megoldás"));
    assert_eq!(sub_parts(&problems[2].content_doc), 2);
    assert_eq!(problems[2].points, Some(4));
    assert!(text(&problems[2].content_doc).contains("b) Egyszerűsítsd"));
}

#[test]
fn source_coded_labels_start_problems_and_keep_the_code() {
    // Cut from the teacher's *Sorozatok összefoglalás*: every problem is coded, the first is bold-split by Word.
    let body = [
        p(&r("Sorozatok összefoglalás")),
        p(&format!(
            "{}{}{}",
            bold("2/1210/1."),
            bold(")"),
            r(" Az {a_n} számtani sorozat első tagja 3.")
        )),
        p(&r("13/1210/12.) A mértani sorozat hányadosa 2. (2 pont)")),
        p(&r("22/0602/15/b.) Összeadjuk a páratlan számokat.")),
        p(&r("4/33/1310/ 8.) Egy számtani sorozat 8. tagja 12.")),
        p(&r("5. Ez egy kódolatlan feladat.")),
    ]
    .concat();
    let docx = Docx {
        body,
        ..Default::default()
    };
    let (problems, _warnings, _dir) = import(&docx);
    let labels: Vec<&str> = problems.iter().map(|p| p.label.as_str()).collect();
    assert_eq!(labels, ["2.", "13.", "22.", "4.", "5."]);
    type Code<'a> = Option<(&'a str, &'a str, u32, Option<char>)>;
    let codes: Vec<Code> = problems
        .iter()
        .map(|p| {
            p.source_code.as_ref().map(|c| {
                (
                    c.raw.as_str(),
                    c.parsed.code.as_str(),
                    c.parsed.number,
                    c.parsed.sub_part,
                )
            })
        })
        .collect();
    assert_eq!(
        codes,
        [
            Some(("2/1210/1.)", "1210", 1, None)),
            Some(("13/1210/12.)", "1210", 12, None)),
            Some(("22/0602/15/b.)", "0602", 15, Some('b'))),
            Some(("4/33/1310/ 8.)", "1310", 8, None)),
            None,
        ]
    );
    // The code is removed from the visible statement.
    assert!(
        text(&problems[0].content_doc).starts_with("Az"),
        "{}",
        text(&problems[0].content_doc)
    );
    assert!(text(&problems[1].content_doc).starts_with("A mértani"));
    assert_eq!(problems[1].points, Some(2));
}

#[test]
fn omml_fraction_root_sup_cases_vector_interval() {
    let frac = math(&format!(
        "<m:f><m:num>{}</m:num><m:den>{}</m:den></m:f>",
        mr("a+b"),
        mr("2")
    ));
    let root = math(&format!(
        "<m:rad><m:deg>{}</m:deg><m:e>{}</m:e></m:rad>{}",
        mr("3"),
        mr("x"),
        mr("=2")
    ));
    let sup = math(&format!(
        "<m:sSup><m:e>{}</m:e><m:sup>{}</m:sup></m:sSup>{}",
        mr("x"),
        mr("2"),
        mr("−5x+6=0")
    ));
    let cases = format!(
        "<m:oMathPara>{}</m:oMathPara>",
        math(&format!(
            r#"<m:d><m:dPr><m:begChr m:val="{{"/><m:endChr m:val=""/></m:dPr><m:e><m:eqArr><m:e>{}</m:e><m:e>{}</m:e></m:eqArr></m:e></m:d>"#,
            mr("2x+y&amp;=7"),
            mr("x−y&amp;=−1")
        ))
    );
    let vector = math(&format!(
        r#"<m:acc><m:accPr><m:chr m:val="⃗"/></m:accPr><m:e>{}</m:e></m:acc>"#,
        mr("AB")
    ));
    let small_vec = math(&format!(
        r#"<m:acc><m:accPr><m:chr m:val="⃗"/></m:accPr><m:e>{}</m:e></m:acc>"#,
        mr("v")
    ));
    let interval = math(&format!(
        r#"<m:d><m:dPr><m:begChr m:val="]"/><m:endChr m:val="["/></m:dPr><m:e>{}</m:e></m:d>"#,
        mr("a;b")
    ));
    let decimal = math(&format!(
        "{}<m:func><m:fName><m:r><m:rPr><m:sty m:val=\"p\"/></m:rPr><m:t>tg</m:t></m:r></m:fName><m:e>{}</m:e></m:func>",
        mr("a=3,5;"),
        mr("x")
    ));
    let body = [
        p(&format!("{}{frac}", r("1. Számítsd ki: "))),
        p(&format!("{}{root}{}{sup}", r("Oldd meg: "), r(" és "))),
        p(&cases),
        p(&format!("{}{vector}{}{small_vec}", r("Vektorok: "), r(", "))),
        p(&format!("{}{interval}{}{decimal}", r("Intervallum: "), r("; "))),
    ]
    .concat();
    let (problems, _, _dir) = import(&Docx {
        body,
        ..Default::default()
    });
    assert_eq!(problems.len(), 1);
    let doc = &problems[0].content_doc;
    assert_has_math(doc, "\\frac{a+b}{2}");
    assert_has_math(doc, "\\sqrt[3]{x}=2");
    assert_has_math(doc, "x^{2}-5x+6=0");
    assert_has_math(doc, "\\begin{cases}2x+y&=7\\\\x-y&=-1\\end{cases}");
    assert_has_math(doc, "\\overrightarrow{AB}");
    assert_has_math(doc, "\\vec{v}");
    assert_has_math(doc, "]a; b[");
    assert_has_math(doc, "a=3{,}5;\\operatorname{tg} x");
    // display math became its own block
    assert!(
        doc["content"]
            .as_array()
            .unwrap()
            .iter()
            .any(|b| b["type"] == "mathDisplay")
    );
    // canonical (normalized) form is stored: Hungarian decimal comma, upright tg
    let all = maths(doc);
    assert!(all.iter().any(|m| m.contains("3{,}5")), "{all:?}");
    assert!(all.iter().any(|m| m.contains("\\operatorname{tg}")), "{all:?}");
}

fn drawing(rid: &str, descr: &str) -> String {
    format!(
        r#"<w:r><w:drawing><wp:inline><wp:extent cx="1800000" cy="900000"/><wp:docPr id="1" name="Kép 1" descr="{descr}"/><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic><pic:blipFill><a:blip r:embed="{rid}"/></pic:blipFill></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r>"#
    )
}

#[test]
fn embedded_png_becomes_an_asset_figure() {
    let mut docx = Docx {
        body: [
            p(&r("1. Olvasd le az ábráról a háromszög oldalait!")),
            p(&drawing("rIdImg1", "Derékszögű háromszög")),
            p(&r("2. Másik feladat.")),
        ]
        .concat(),
        ..Default::default()
    };
    docx.add_part("rIdImg1", REL_IMAGE, "media/image1.png", PNG.to_vec());
    let (problems, _, dir) = import(&docx);
    assert_eq!(problems.len(), 2);
    let p1 = &problems[0];
    assert_eq!(p1.diagrams.len(), 1);
    let Figure::Asset {
        id,
        path,
        mime,
        alt_hu,
        width_mm,
    } = &p1.diagrams[0]
    else {
        panic!("asset figure expected")
    };
    assert_eq!(mime, "image/png");
    assert_eq!(alt_hu.as_deref(), Some("Derékszögű háromszög"));
    assert_eq!(*width_mm, Some(50.0));
    assert!(path.starts_with("import/") && path.ends_with(".png"), "{path}");
    assert_eq!(std::fs::read(dir.path().join(path)).unwrap(), PNG);
    assert_eq!(hm_math_core::doc::figure_refs(&p1.content_doc), vec![id.clone()]);
    assert!(problems[1].diagrams.is_empty());
}

fn ole_object(img_rid: &str, ole_rid: &str, prog_id: &str) -> String {
    format!(
        r##"<w:r><w:object w:dxaOrig="1200" w:dyaOrig="600"><v:shape id="_x0000_i1025" type="#_x0000_t75" style="width:60pt;height:30pt" o:ole=""><v:imagedata r:id="{img_rid}" o:title=""/></v:shape><o:OLEObject Type="Embed" ProgID="{prog_id}" ShapeID="_x0000_i1025" DrawAspect="Content" ObjectID="_1234" r:id="{ole_rid}"/></w:object></w:r>"##
    )
}

/// Equation Editor 3.0 stream for `x^2 + 1/2` (MTEF v3 records built by hand, see `mtef` module docs).
fn equation3_stream() -> Vec<u8> {
    use mtef::build::v3;
    let sup = [
        v3::tmpl(15, 0),
        vec![v3::NULL_LINE],
        v3::line(&v3::num('2')),
        vec![v3::END],
    ]
    .concat();
    let frac = [
        v3::tmpl(14, 0),
        v3::line(&v3::num('1')),
        v3::line(&v3::num('2')),
        vec![v3::END],
    ]
    .concat();
    let body = [v3::var('x'), sup, v3::sym('+'), frac].concat();
    let mtef_data = [v3::HEADER.to_vec(), v3::line(&body), vec![v3::END]].concat();
    mtef::build::equation_native(&mtef_data)
}

#[test]
fn equation_editor_3_object_is_decoded_and_broken_one_falls_back_to_image() {
    let good = ole::build_compound(&[("/Equation Native", &equation3_stream())]).unwrap();
    let broken = ole::build_compound(&[("/Equation Native", b"\x1c\x00garbage".as_slice())]).unwrap();
    let mut docx = Docx {
        body: [
            p(&format!(
                "{}{}",
                r("1. Számítsd ki: "),
                ole_object("rIdPrev1", "rIdOle1", "Equation.3")
            )),
            p(&format!(
                "{}{}",
                r("2. Oldd meg: "),
                ole_object("rIdPrev2", "rIdOle2", "Equation.3")
            )),
        ]
        .concat(),
        ..Default::default()
    };
    docx.add_part("rIdOle1", REL_OLE, "embeddings/oleObject1.bin", good);
    docx.add_part("rIdPrev1", REL_IMAGE, "media/image1.png", PNG.to_vec());
    docx.add_part("rIdOle2", REL_OLE, "embeddings/oleObject2.bin", broken);
    // a distinct preview (content-addressed names must differ)
    let mut png2 = PNG.to_vec();
    png2.extend_from_slice(b"\0preview2");
    docx.add_part("rIdPrev2", REL_IMAGE, "media/image2.png", png2);
    let (problems, _, dir) = import(&docx);
    assert_eq!(problems.len(), 2);
    // decoded: editable math, no image, no warning
    assert_has_math(&problems[0].content_doc, "x^{2}+\\frac{1}{2}");
    assert!(problems[0].diagrams.is_empty());
    assert!(
        problems[0].warnings_hu.is_empty(),
        "{:?}",
        problems[0].warnings_hu
    );
    // broken: preview image + amber note
    assert!(maths(&problems[1].content_doc).is_empty());
    assert_eq!(problems[1].diagrams.len(), 1);
    assert_eq!(problems[1].warnings_hu, vec![EQUATION_FAILED_HU.to_string()]);
    let Figure::Asset { path, width_mm, .. } = &problems[1].diagrams[0] else {
        panic!()
    };
    assert!(dir.path().join(path).is_file());
    assert_eq!(*width_mm, Some(21.2));
}

#[test]
fn mathtype_v5_object_is_decoded() {
    use mtef::build::v5;
    let frac = [
        v5::tmpl(11, 0),
        v5::line(&v5::var('a')),
        v5::line(&v5::var('b')),
        vec![v5::END],
    ]
    .concat();
    let mtef_data = [v5::header(), v5::defs(), v5::line(&frac), vec![v5::END]].concat();
    let ole_bin =
        ole::build_compound(&[("/Equation Native", &mtef::build::equation_native(&mtef_data))]).unwrap();
    let mut docx = Docx {
        body: p(&format!(
            "{}{}",
            r("1. Egyszerűsítsd: "),
            ole_object("rIdPrev", "rIdOle", "Equation.DSMT4")
        )),
        ..Default::default()
    };
    docx.add_part("rIdOle", REL_OLE, "embeddings/oleObject1.bin", ole_bin);
    docx.add_part("rIdPrev", REL_IMAGE, "media/image1.png", PNG.to_vec());
    let (problems, _, _dir) = import(&docx);
    assert_has_math(&problems[0].content_doc, "\\frac{a}{b}");
}

#[test]
fn unnumbered_file_becomes_one_problem_and_bad_input_is_rejected() {
    let (problems, warnings, _dir) = import(&Docx {
        body: p(&r("Írj egy példát egy prímszámra!")),
        ..Default::default()
    });
    assert_eq!(problems.len(), 1);
    assert!(warnings.iter().any(|w| w.contains("egy feladatként")));

    let dir = tempfile::tempdir().unwrap();
    assert_eq!(
        import_docx_bytes(b"not a zip", dir.path()).unwrap_err(),
        WordImportError::Unreadable
    );
    assert_eq!(
        import_word_bytes(b"plain text", None, dir.path()).unwrap_err(),
        WordImportError::Unreadable
    );
    // a zip that is not a Word document
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    zip.start_file("hello.txt", zip::write::SimpleFileOptions::default())
        .unwrap();
    zip.write_all(b"hi").unwrap();
    let bytes = zip.finish().unwrap().into_inner();
    assert_eq!(
        import_docx_bytes(&bytes, dir.path()).unwrap_err(),
        WordImportError::Unreadable
    );
}

/// A legacy binary `.doc` needs Microsoft Word: on Linux the importer reports it cleanly.
#[cfg(not(windows))]
#[test]
fn legacy_doc_without_word_reports_word_not_installed() {
    let doc = ole::build_compound(&[("/WordDocument", b"\xec\xa5legacy".as_slice())]).unwrap();
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(
        import_word_bytes(&doc, None, dir.path()).unwrap_err(),
        WordImportError::WordNotInstalled
    );
    // password-protected .docx (OLE container with an EncryptedPackage) is unreadable, not a Word conversion
    let enc = ole::build_compound(&[("/EncryptedPackage", b"x".as_slice())]).unwrap();
    assert_eq!(
        import_word_bytes(&enc, None, dir.path()).unwrap_err(),
        WordImportError::Unreadable
    );
}

/// Our own `.docx` writer (ADR-008) emits OMML; the importer must read every formula of the export fixture back
/// as the same mathematics (the OMML reader is the inverse of the emitter).
#[test]
fn round_trip_through_our_docx_writer_preserves_every_formula() {
    let ws = common::fixture_exam();
    let assets = common::FixtureAssets::new();
    let out = hm_export::export_docx(&ws, hm_export::Variant::solutions(0), &assets).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let res = import_docx_bytes(&out.bytes, dir.path()).unwrap();
    assert!(!res.problems.is_empty());
    let mut all = Vec::new();
    for p in &res.problems {
        all.extend(maths(&p.content_doc));
        if let Some(s) = &p.solution_doc {
            all.extend(maths(s));
        }
    }
    let expected: Vec<&str> = common::GROUP_A_FORMULAS
        .iter()
        .map(|f| f.latex)
        .chain([common::S1.latex, common::S3.latex])
        .collect();
    let missing: Vec<&&str> = expected
        .iter()
        .filter(|e| !all.iter().any(|m| hm_math_core::same_math(m, e)))
        .collect();
    assert!(
        missing.is_empty(),
        "not read back: {missing:#?}\nimported: {all:#?}"
    );
    // the raster figure comes back as an asset
    assert!(
        res.problems.iter().any(|p| !p.diagrams.is_empty()),
        "{:#?}",
        res.problems.iter().map(|p| &p.label).collect::<Vec<_>>()
    );
}

// ------------------------------------------------------------------ native Word drawings (gap analysis 2026-12-08)

const NS_WPS: &str = "http://schemas.microsoft.com/office/word/2010/wordprocessingShape";
const NS_MC: &str = "http://schemas.openxmlformats.org/markup-compatibility/2006";

/// A DrawingML shape (`wps:wsp`) with a text box label, as Word 2010+ writes it, with a VML fallback.
fn shape_drawing(label: &str) -> String {
    format!(
        r#"<w:r><mc:AlternateContent xmlns:mc="{NS_MC}"><mc:Choice Requires="wps"><w:drawing><wp:anchor><wp:extent cx="900000" cy="900000"/><wp:docPr id="7" name="Szövegdoboz 7"/><a:graphic><a:graphicData uri="{NS_WPS}"><wps:wsp xmlns:wps="{NS_WPS}"><wps:txbx><w:txbxContent><w:p><w:r><w:t>{label}</w:t></w:r></w:p></w:txbxContent></wps:txbx></wps:wsp></a:graphicData></a:graphic></wp:anchor></w:drawing></mc:Choice><mc:Fallback><w:pict><v:shape xmlns:v="urn:schemas-microsoft-com:vml" style="width:70pt;height:70pt"><v:textbox><w:txbxContent><w:p><w:r><w:t>{label}</w:t></w:r></w:p></w:txbxContent></v:textbox></v:shape></w:pict></mc:Fallback></mc:AlternateContent></w:r>"#
    )
}

/// A VML group of lines (the 2008–2012 papers draw coordinate grids and map sketches like this).
fn vml_group() -> &'static str {
    r#"<w:r><w:pict><v:group xmlns:v="urn:schemas-microsoft-com:vml" style="width:100pt;height:80pt" coordsize="100,80"><v:line from="0,0" to="100,80"/><v:oval style="width:10pt;height:10pt"/></v:group></w:pict></w:r>"#
}

/// Word's horizontal rule — a separator, not a figure.
fn vml_horizontal_rule() -> &'static str {
    r##"<w:r><w:pict><v:rect xmlns:v="urn:schemas-microsoft-com:vml" xmlns:o="urn:schemas-microsoft-com:office:office" style="width:0;height:1.5pt" o:hralign="center" o:hrstd="t" o:hr="t" fillcolor="#a0a0a0" stroked="f"/></w:pict></w:r>"##
}

#[test]
fn native_word_drawings_are_reported_not_silently_dropped() {
    use hm_export::docx_import::NATIVE_DRAWING_HU;
    let mut docx = Docx {
        body: [
            p(&format!(
                "{}{}",
                r("1. Az ábrán a P és Q pont látható."),
                shape_drawing("P")
            )),
            p(&format!(
                "{}{}",
                shape_drawing("→"),
                r("2. Ábrázolja a függvényt!")
            )),
            p(vml_group()),
            p(&r("3. Egyszerű feladat, elválasztóval.")),
            p(vml_horizontal_rule()),
            p(&r("4. Képes feladat.")),
            p(&drawing("rIdImg1", "Kép")),
        ]
        .concat(),
        ..Default::default()
    };
    docx.add_part("rIdImg1", REL_IMAGE, "media/image1.png", PNG.to_vec());
    let (problems, warnings, _dir) = import(&docx);
    assert_eq!(problems.len(), 4, "{warnings:?}");
    let has = |i: usize| problems[i].warnings_hu.iter().any(|w| w == NATIVE_DRAWING_HU);
    assert!(
        has(0),
        "DrawingML shape + text box: {:?}",
        problems[0].warnings_hu
    );
    assert_eq!(
        problems[0]
            .warnings_hu
            .iter()
            .filter(|w| *w == NATIVE_DRAWING_HU)
            .count(),
        1,
        "reported once"
    );
    assert!(has(1), "VML group of lines");
    assert!(!has(2), "a horizontal rule is not a figure");
    assert!(!has(3), "an ordinary picture is not a native drawing");
    assert_eq!(problems[3].diagrams.len(), 1);
}

#[test]
fn drawing_in_the_preamble_is_reported_at_file_level() {
    use hm_export::docx_import::NATIVE_DRAWING_HU;
    let docx = Docx {
        body: [
            p(vml_group()),
            p(&r("1. Első feladat.")),
            p(&r("2. Második feladat.")),
        ]
        .concat(),
        ..Default::default()
    };
    let (problems, warnings, _dir) = import(&docx);
    assert_eq!(problems.len(), 2);
    assert!(warnings.iter().any(|w| w == NATIVE_DRAWING_HU), "{warnings:?}");
}

#[test]
fn shape_choice_with_picture_fallback_keeps_the_picture() {
    use hm_export::docx_import::NATIVE_DRAWING_HU;
    // Word 2010+: the shape group in `Choice`, a rendered picture of it in the VML `Fallback`.
    let alt = format!(
        r#"<w:r><mc:AlternateContent xmlns:mc="{NS_MC}"><mc:Choice Requires="wpg"><w:drawing><wp:anchor><wp:extent cx="900000" cy="900000"/><wp:docPr id="3" name="Csoport 3"/><a:graphic><a:graphicData uri="{NS_WPS}"><wps:wsp xmlns:wps="{NS_WPS}"/></a:graphicData></a:graphic></wp:anchor></w:drawing></mc:Choice><mc:Fallback><w:pict><v:shape style="width:70pt;height:70pt"><v:imagedata r:id="rIdImg1" o:title=""/></v:shape></w:pict></mc:Fallback></mc:AlternateContent></w:r>"#
    );
    let mut docx = Docx {
        body: [p(&r("1. Ábrás feladat.")), p(&alt), p(&r("2. Másik."))].concat(),
        ..Default::default()
    };
    docx.add_part("rIdImg1", REL_IMAGE, "media/image1.png", PNG.to_vec());
    let (problems, _, _dir) = import(&docx);
    assert_eq!(problems.len(), 2);
    assert_eq!(problems[0].diagrams.len(), 1, "fallback picture kept");
    assert!(
        !problems[0].warnings_hu.iter().any(|w| w == NATIVE_DRAWING_HU),
        "{:?}",
        problems[0].warnings_hu
    );
}

// ---------------------------------------------------------------- section headings (ADR-025 §3)

fn styled(style: &str, text: &str) -> String {
    format!(
        r#"<w:p><w:pPr><w:pStyle w:val="{style}"/></w:pPr>{}</w:p>"#,
        r(text)
    )
}

#[test]
fn headings_become_a_path_and_are_not_glued_to_the_previous_problem() {
    let body = [
        styled("Heading1", "Halmazok"),
        p(&r("1. Add meg az A halmaz elemeit.")),
        p(&bold("Intervallumok:")),
        p(&r("2. Írd fel intervallumként.")),
        p(&format!("{}{}", bold("II. "), bold("Mértani sorozat"))),
        p(&r("3. Mennyi a hányados?")),
        p(&r("Megoldás: 2")),
        styled("Cmsor2", "Összegképlet"),
        p(&r("4. Számítsd ki az összeget.")),
        styled("Heading1", "Függvények"),
        p(&r("5. Ábrázold.")),
    ]
    .concat();
    let (problems, _w, _d) = import(&Docx {
        body,
        ..Default::default()
    });
    assert_eq!(problems.len(), 5, "{problems:#?}");
    let paths: Vec<_> = problems.iter().map(|p| p.heading_path.join(" > ")).collect();
    assert_eq!(
        paths,
        [
            "Halmazok",
            "Halmazok > Intervallumok",
            "Halmazok > Mértani sorozat",
            "Halmazok > Összegképlet",
            "Függvények"
        ]
    );
    for pr in &problems {
        let t = text(&pr.content_doc);
        assert!(
            !t.contains("Intervallumok") && !t.contains("Mértani") && !t.contains("Függvények"),
            "{t}"
        );
    }
}

#[test]
fn roman_headings_replace_each_other() {
    let body = [
        p(&r("I. Halmazok")),
        p(&r("1. Egy.")),
        p(&r("II. Sorozatok")),
        p(&r("2. Kettő.")),
    ]
    .concat();
    let (problems, _w, _d) = import(&Docx {
        body,
        ..Default::default()
    });
    assert_eq!(problems[0].heading_path, ["Halmazok"]);
    assert_eq!(problems[1].heading_path, ["Sorozatok"]);
}

#[test]
fn labels_and_statement_text_are_never_headings() {
    let body = [
        p(&bold("3.")),
        p(&r("Egy kocka éle 3 cm.")),
        p(&bold("2. feladat")),
        p(&r("Oldd meg.")),
        p(&bold("4/0610/5.)")),
        p(&r("Számítsd ki.")),
        // emphasis inside a statement, followed by more statement text
        p(&r("6. Olvasd el a szöveget.")),
        p(&bold("Fontos megjegyzés")),
        p(&r("Ez még ugyanennek a feladatnak a része.")),
        // bold sentence, maths and long text
        p(&bold("Számítsd ki az értékét!")),
        p(&r("7. Következő.")),
        p(&bold("x = 5 + 3")),
        p(&r("8. Következő.")),
        p(&bold(&"Nagyon hosszú félkövér sor ".repeat(4))),
        p(&r("9. Következő.")),
        p(&r("Szöveg sima betűvel")),
        p(&r("10. Következő.")),
    ]
    .concat();
    let (problems, _w, _d) = import(&Docx {
        body,
        ..Default::default()
    });
    assert!(
        problems.iter().all(|p| p.heading_path.is_empty()),
        "{problems:#?}"
    );
    let six = problems.iter().find(|p| p.label == "6.").unwrap();
    assert!(text(&six.content_doc).contains("Fontos megjegyzés"));
    assert!(text(&six.content_doc).contains("ugyanennek"));
}

#[test]
fn underlined_heading_before_a_problem_counts() {
    let u = r#"<w:r><w:rPr><w:u w:val="single"/></w:rPr><w:t>Logikai szita</w:t></w:r>"#;
    let (problems, _w, _d) = import(&Docx {
        body: [p(u), p(&r("1. Egy."))].concat(),
        ..Default::default()
    });
    assert_eq!(problems[0].heading_path, ["Logikai szita"]);
}

#[test]
fn file_topic_and_grade_helpers() {
    assert_eq!(
        file_topic("1Halmazok, logika, százalékszámítás.docx").as_deref(),
        Some("Halmazok, logika, százalékszámítás")
    );
    assert_eq!(file_topic("02. Sorozatok.doc").as_deref(), Some("Sorozatok"));
    assert_eq!(file_topic("Függvények.docx").as_deref(), Some("Függvények"));
    // Dates and worksheet names are not topics.
    assert_eq!(file_topic("2023 május.docx"), None);
    assert_eq!(file_topic("dolgozat.docx"), None);
    assert_eq!(file_topic("10B_temazaro_masodfoku.docx"), None);
    assert_eq!(file_topic("12.docx"), None);
    for folder in ["9.évfolyam", "9. évfolyam", "9.evf"] {
        let path = std::path::PathBuf::from(format!("/tanar/{folder}/Halmazok.docx"));
        assert_eq!(grade_from_folder(&path), Some(9), "{folder}");
    }
    assert_eq!(
        grade_from_folder(std::path::Path::new("/tanar/12. évfolyam/x/a.docx")),
        Some(12)
    );
    assert_eq!(
        grade_from_folder(std::path::Path::new("/tanar/anyagok/a.docx")),
        None
    );
    assert_eq!(grade_from_folder(std::path::Path::new("a.docx")), None);
}

// ------------------------------------------------------------------ text wrap (ADR-026)

fn floating(rid: &str, wrap: &str, pos_h: &str) -> String {
    format!(
        r#"<w:r><w:drawing><wp:anchor distT="0" distB="0" distL="114300" distR="114300" simplePos="0" relativeHeight="1" behindDoc="0" locked="0" layoutInCell="1" allowOverlap="1"><wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="column">{pos_h}</wp:positionH><wp:positionV relativeFrom="paragraph"><wp:posOffset>0</wp:posOffset></wp:positionV><wp:extent cx="1800000" cy="900000"/><wp:effectExtent l="0" t="0" r="0" b="0"/>{wrap}<wp:docPr id="1" name="Kép 1"/><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic><pic:blipFill><a:blip r:embed="{rid}"/></pic:blipFill></pic:pic></a:graphicData></a:graphic></wp:anchor></w:drawing></w:r>"#
    )
}

/// `(align, wrap)` of every figure node, in order.
fn figure_layouts(doc: &Value) -> Vec<(String, bool)> {
    let mut out = Vec::new();
    fn walk(v: &Value, out: &mut Vec<(String, bool)>) {
        if v["type"] == "figure" {
            out.push((
                v["attrs"]["align"].as_str().unwrap_or("center").to_string(),
                v["attrs"]["wrap"].as_bool().unwrap_or(false),
            ));
        }
        if let Some(c) = v["content"].as_array() {
            c.iter().for_each(|c| walk(c, out));
        }
    }
    walk(doc, &mut out);
    out
}

#[test]
fn floating_pictures_with_square_or_tight_wrap_become_wrapped_figures() {
    let mut docx = Docx {
        body: [
            p(&format!(
                "{}{}",
                r("1. Mekkora a háromszög területe?"),
                floating(
                    "rIdImg1",
                    r#"<wp:wrapSquare wrapText="bothSides"/>"#,
                    "<wp:align>right</wp:align>"
                )
            )),
            p(&format!(
                "{}{}",
                floating(
                    "rIdImg1",
                    "<wp:wrapTight wrapText=\"bothSides\"/>",
                    "<wp:posOffset>0</wp:posOffset>"
                ),
                r("2. Olvasd le az ábráról!")
            )),
            p(&format!(
                "{}{}",
                r("3. Fent és lent szöveg."),
                floating("rIdImg1", "<wp:wrapTopAndBottom/>", "<wp:align>center</wp:align>")
            )),
        ]
        .concat(),
        ..Default::default()
    };
    docx.add_part("rIdImg1", REL_IMAGE, "media/image1.png", PNG.to_vec());
    let (problems, _, _dir) = import(&docx);
    assert_eq!(problems.len(), 3);
    assert_eq!(
        figure_layouts(&problems[0].content_doc),
        [("right".to_string(), true)]
    );
    assert_eq!(
        figure_layouts(&problems[1].content_doc),
        [("left".to_string(), true)]
    );
    assert_eq!(
        figure_layouts(&problems[2].content_doc),
        [("center".to_string(), false)]
    );
    // The floating figure comes before the text that flows beside it.
    assert_eq!(problems[0].content_doc["content"][0]["type"], "figure");
}

#[test]
fn floating_picture_goes_before_display_maths_of_its_paragraph() {
    let mut docx = Docx {
        body: p(&format!(
            "{}{}<m:oMathPara>{}</m:oMathPara>",
            floating(
                "rIdImg1",
                r#"<wp:wrapSquare wrapText="bothSides"/>"#,
                "<wp:align>right</wp:align>"
            ),
            r("1. Számítsa ki:"),
            math(&mr("x+1"))
        )),
        ..Default::default()
    };
    docx.add_part("rIdImg1", REL_IMAGE, "media/image1.png", PNG.to_vec());
    let (problems, _, _dir) = import(&docx);
    let types: Vec<_> = problems[0].content_doc["content"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["type"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(types.first().map(String::as_str), Some("figure"), "{types:?}");
}

#[test]
fn text_picture_layout_table_becomes_a_wrapped_figure() {
    let cell = |c: &str| format!("<w:tc><w:tcPr/>{c}</w:tc>");
    let table = |a: &str, b: &str| format!("<w:tbl><w:tblPr/><w:tr>{}{}</w:tr></w:tbl>", cell(a), cell(b));
    let mut docx = Docx {
        body: [
            table(
                &[
                    p(&r("1. Egy derékszögű háromszög befogói 6 cm és 8 cm.")),
                    p(&r("a) Mekkora az átfogó?")),
                ]
                .concat(),
                &p(&drawing("rIdImg1", "")),
            ),
            table(
                &p(&drawing("rIdImg1", "")),
                &p(&r("2. A bal oldali ábra alapján válaszolj!")),
            ),
            // A real two-column table stays a table (and is reported).
            table(&p(&r("3. x")), &p(&r("y"))),
        ]
        .concat(),
        ..Default::default()
    };
    docx.add_part("rIdImg1", REL_IMAGE, "media/image1.png", PNG.to_vec());
    let (problems, warnings, _dir) = import(&docx);
    assert_eq!(
        problems.len(),
        3,
        "{:#?}",
        problems.iter().map(|p| &p.label).collect::<Vec<_>>()
    );
    assert_eq!(
        figure_layouts(&problems[0].content_doc),
        [("right".to_string(), true)]
    );
    assert!(text(&problems[0].content_doc).contains("átfogó"));
    assert_eq!(
        figure_layouts(&problems[1].content_doc),
        [("left".to_string(), true)]
    );
    assert!(warnings.iter().any(|w| w.contains("táblázat")), "{warnings:?}");
}

#[test]
fn our_wrapped_figure_survives_a_word_round_trip() {
    use serde_json::json;
    let mut ws = common::fixture_exam();
    let g = &mut ws.doc.groups[0];
    let mut it = g.items.remove(3);
    it.content_doc = json!({"type": "doc", "content": [
        {"type": "figure", "attrs": {"ref": "fig-haromszog", "widthMm": 50.0, "align": "right", "wrap": true}},
        {"type": "paragraph", "content": [{"type": "text", "text": "Számítsd ki a háromszög hegyesszögeit!"}]}
    ]});
    g.items = vec![it];
    let out =
        hm_export::export_docx(&ws, hm_export::Variant::student(0), &common::FixtureAssets::new()).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let res = import_docx_bytes(&out.bytes, dir.path()).unwrap();
    let layouts: Vec<_> = res
        .problems
        .iter()
        .flat_map(|p| figure_layouts(&p.content_doc))
        .collect();
    assert_eq!(layouts, [("right".to_string(), true)], "{:#?}", res.problems);
}

#[test]
fn a_page_relative_offset_counts_the_margin_and_the_picture_width() {
    // 62 mm from the page edge is 37 mm into the text, and a 20 mm picture ends at 57 mm: the left half.
    let left = floating(
        "rIdImg1",
        r#"<wp:wrapSquare wrapText="bothSides"/>"#,
        "<wp:posOffset>2232000</wp:posOffset>",
    )
    .replace(r#"relativeFrom="column""#, r#"relativeFrom="page""#)
    .replace(r#"cx="1800000""#, r#"cx="720000""#);
    // 50 mm from the column with a 100 mm picture: its centre is at 100 mm, the right half.
    let right = floating(
        "rIdImg1",
        r#"<wp:wrapSquare wrapText="bothSides"/>"#,
        "<wp:posOffset>1800000</wp:posOffset>",
    )
    .replace(r#"cx="1800000""#, r#"cx="3600000""#);
    let mut docx = Docx {
        body: [
            p(&format!("{}{left}", r("1. Első feladat szövege."))),
            p(&format!("{}{right}", r("2. Második feladat szövege."))),
        ]
        .concat(),
        ..Default::default()
    };
    docx.add_part("rIdImg1", REL_IMAGE, "media/image1.png", PNG.to_vec());
    let (problems, _, _dir) = import(&docx);
    assert_eq!(
        figure_layouts(&problems[0].content_doc),
        [("left".to_string(), true)]
    );
    assert_eq!(
        figure_layouts(&problems[1].content_doc),
        [("right".to_string(), true)]
    );
}
