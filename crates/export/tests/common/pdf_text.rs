//! Geometry-aware PDF text extraction for the gates.
//!
//! `pdf_extract::extract_text` inserts a space between every separately positioned glyph, and Typst positions
//! each math glyph individually, so it would turn a perfectly tight `3,5` into `3 , 5`. This extractor records the
//! exact glyph origins reported by pdf-extract and decides spaces from the real advance widths taken from the
//! embedded fonts (pdf-extract reports width 0 for Typst's CID fonts): a space is inserted only where the visual gap
//! exceeds 0.1 em — i.e. where a reader would see one.
#![allow(dead_code, clippy::unwrap_used, clippy::expect_used)]

use pdf_extract::{MediaBox, OutputDev, OutputError, Transform};

#[derive(Debug, Clone)]
pub struct PlacedChar {
    pub ch: String,
    pub x: f64,
    pub y: f64,
    pub size: f64,
    pub page: u32,
}

struct Collector {
    flip: Transform,
    page: u32,
    chars: Vec<PlacedChar>,
}

impl OutputDev for Collector {
    fn begin_page(
        &mut self,
        page_num: u32,
        media_box: &MediaBox,
        _art_box: Option<(f64, f64, f64, f64)>,
    ) -> Result<(), OutputError> {
        self.page = page_num;
        self.flip = Transform::row_major(1., 0., 0., -1., 0., media_box.ury - media_box.lly);
        Ok(())
    }
    fn end_page(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
    fn output_character(
        &mut self,
        trm: &Transform,
        _width: f64,
        _spacing: f64,
        font_size: f64,
        ch: &str,
    ) -> Result<(), OutputError> {
        let p = trm.post_transform(&self.flip);
        let v = trm.transform_vector(euclid::vec2(font_size, font_size));
        self.chars.push(PlacedChar {
            ch: ch.to_string(),
            x: p.m31,
            y: p.m32,
            size: (v.x * v.y).abs().sqrt(),
            page: self.page,
        });
        Ok(())
    }
    fn begin_word(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
    fn end_word(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
    fn end_line(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
}

pub fn placed_chars(pdf: &[u8]) -> Vec<PlacedChar> {
    let doc = pdf_extract::Document::load_mem(pdf).expect("parse pdf");
    let mut c = Collector {
        flip: Transform::identity(),
        page: 0,
        chars: Vec::new(),
    };
    pdf_extract::output_doc(&doc, &mut c).expect("walk pdf");
    c.chars
}

/// Largest advance (em) of `ch` among the embedded fonts (a conservative choice: it can only hide spaces, never
/// invent them).
fn advance_em(ch: &str) -> f64 {
    let Some(c) = ch.chars().next() else { return 0.0 };
    hm_export::fonts::EMBEDDED_FONTS
        .iter()
        .filter_map(|f| {
            let face = ttf_parser::Face::parse(f.data, 0).ok()?;
            let gid = face.glyph_index(c)?;
            let adv = face.glyph_hor_advance(gid)?;
            Some(f64::from(adv) / f64::from(face.units_per_em()))
        })
        .fold(0.0, f64::max)
}

/// Reading-order text with geometric spaces and line breaks.
pub fn extract(pdf: &[u8]) -> String {
    let chars = placed_chars(pdf);
    let mut out = String::new();
    let mut prev: Option<&PlacedChar> = None;
    for c in &chars {
        if let Some(p) = prev {
            let new_line =
                c.page != p.page || (c.y - p.y).abs() > 0.6 * p.size.max(c.size) || c.x < p.x - 1.0;
            if new_line {
                out.push('\n');
            } else if c.ch != " " && !out.ends_with(' ') {
                let gap = c.x - (p.x + advance_em(&p.ch) * p.size);
                if gap > 0.1 * p.size {
                    out.push(' ');
                }
            }
        }
        if !(c.ch == " " && out.ends_with(' ')) {
            out.push_str(&c.ch);
        }
        prev = Some(c);
    }
    out
}

/// Base names of all fonts referenced by the PDF (subset tag `ABCDEF+` and Typst's `-Identity-H` suffix stripped).
pub fn font_names(pdf: &[u8]) -> Vec<String> {
    let doc = pdf_extract::Document::load_mem(pdf).expect("parse pdf");
    let mut names = Vec::new();
    for obj in doc.objects.values() {
        let Ok(dict) = obj.as_dict() else { continue };
        let is_font = dict
            .get(b"Type")
            .ok()
            .and_then(|t| t.as_name().ok())
            .is_some_and(|n| n == b"Font");
        if !is_font {
            continue;
        }
        if let Ok(base) = dict.get(b"BaseFont").and_then(|b| b.as_name()) {
            let name = String::from_utf8_lossy(base).to_string();
            let name = name.split_once('+').map_or(name.as_str(), |(_, n)| n).to_string();
            let name = name.trim_end_matches("-Identity-H").to_string();
            if !names.contains(&name) {
                names.push(name);
            }
        }
    }
    names.sort();
    names
}

pub fn page_count(pdf: &[u8]) -> usize {
    pdf_extract::Document::load_mem(pdf)
        .expect("parse pdf")
        .get_pages()
        .len()
}
