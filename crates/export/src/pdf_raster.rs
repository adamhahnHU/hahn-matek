//! PDF pages → PNG images without new native dependencies (ADR-020): a one-image-per-page Typst document
//! (`image("src.pdf", page: n)`; Typst embeds `hayro`) rendered with `typst-render`. Used by the Érettségi importer to
//! show exam pages to a vision model and to cut figures out of them.

use image::{GenericImageView, ImageFormat};
use typst::foundations::Datetime;
use typst_layout::PagedDocument;

use crate::typst_markup::typst_str;
use crate::world::ExamWorld;

/// Errors of the rasterizer (developer detail only; the UI maps them to one Hungarian message).
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum RasterError {
    #[error("not a readable PDF")]
    Unreadable,
    #[error("page {0} does not exist")]
    NoSuchPage(usize),
    #[error("rendering failed: {0}")]
    Render(String),
}

/// One rendered page.
#[derive(Debug, Clone, PartialEq)]
pub struct RenderedPage {
    /// 1-based page number in the PDF.
    pub page: usize,
    pub png: Vec<u8>,
    pub width_px: u32,
    pub height_px: u32,
}

const SRC: &str = "src.pdf";

/// Number of pages of a PDF.
pub fn pdf_page_count(pdf: &[u8]) -> Result<usize, RasterError> {
    let doc = hayro_syntax::Pdf::new(pdf.to_vec()).map_err(|_| RasterError::Unreadable)?;
    Ok(doc.pages().len())
}

/// Renders the given 1-based pages at `dpi` (clamped to 36–300), white background.
pub fn render_pdf_pages(pdf: &[u8], pages: &[usize], dpi: u32) -> Result<Vec<RenderedPage>, RasterError> {
    if pages.is_empty() {
        return Ok(Vec::new());
    }
    let count = pdf_page_count(pdf)?;
    if let Some(bad) = pages.iter().find(|p| **p == 0 || **p > count) {
        return Err(RasterError::NoSuchPage(*bad));
    }
    let mut src = String::from("#set page(width: auto, height: auto, margin: 0pt, fill: white)\n");
    for (i, p) in pages.iter().enumerate() {
        if i > 0 {
            src.push_str("#pagebreak()\n");
        }
        src.push_str(&format!("#image({}, page: {p})\n", typst_str(SRC)));
    }
    let today = Datetime::from_ymd(2000, 1, 1).ok_or_else(|| RasterError::Render("date".into()))?;
    let world = ExamWorld::new(src, vec![(SRC.to_string(), pdf.to_vec())], today)
        .ok_or_else(|| RasterError::Render("virtual path".into()))?;
    let doc = typst::compile::<PagedDocument>(&world)
        .output
        .map_err(|d| RasterError::Render(d.iter().map(|d| d.message.to_string()).collect::<Vec<_>>().join("; ")))?;
    let options = typst_render::RenderOptions {
        pixel_per_pt: typst::utils::Scalar::new(f64::from(dpi.clamp(36, 300)) / 72.0),
        render_bleed: false,
    };
    let mut out = Vec::with_capacity(pages.len());
    for (page, frame) in pages.iter().zip(doc.pages()) {
        let pixmap = typst_render::render(frame, &options);
        let (width_px, height_px) = (pixmap.width(), pixmap.height());
        let png = pixmap
            .encode_png()
            .map_err(|e| RasterError::Render(format!("png: {e}")))?;
        out.push(RenderedPage {
            page: *page,
            png,
            width_px,
            height_px,
        });
    }
    drop(doc);
    typst::comemo::evict(10);
    Ok(out)
}

/// Fraction of "ink" pixels (luma < 160) of a PNG, sampled on a coarse grid. Near-empty pages (≈ 0.002) can be skipped.
pub fn ink_ratio(png: &[u8]) -> Result<f32, RasterError> {
    let img = image::load_from_memory_with_format(png, ImageFormat::Png)
        .map_err(|e| RasterError::Render(e.to_string()))?
        .to_luma8();
    let (w, h) = img.dimensions();
    let (mut ink, mut total) = (0u64, 0u64);
    for y in (0..h).step_by(2) {
        for x in (0..w).step_by(2) {
            total += 1;
            if img.get_pixel(x, y).0[0] < 160 {
                ink += 1;
            }
        }
    }
    Ok(if total == 0 { 0.0 } else { ink as f32 / total as f32 })
}

/// Cuts a region out of a rendered page. `bbox = [x0, y0, x1, y1]` in fractions of the page (origin top-left).
/// The box is padded by `pad` (fraction of the page width), then trimmed to the ink inside it plus a small margin,
/// so a slightly loose or tight model box still yields a tidy figure. Returns the PNG and its pixel size.
pub fn crop_png(png: &[u8], bbox: [f32; 4], pad: f32) -> Result<(Vec<u8>, u32, u32), RasterError> {
    let img = image::load_from_memory_with_format(png, ImageFormat::Png)
        .map_err(|e| RasterError::Render(e.to_string()))?;
    let (w, h) = img.dimensions();
    let clamp = |v: f32| if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 };
    let [mut x0, mut y0, mut x1, mut y1] = bbox.map(clamp);
    if x1 < x0 {
        std::mem::swap(&mut x0, &mut x1);
    }
    if y1 < y0 {
        std::mem::swap(&mut y0, &mut y1);
    }
    let pad_x = pad.max(0.0);
    let pad_y = pad.max(0.0) * w as f32 / h.max(1) as f32;
    let px = |v: f32, max: u32| ((v * max as f32).round() as i64).clamp(0, i64::from(max)) as u32;
    let (cx0, cy0) = (px(x0 - pad_x, w), px(y0 - pad_y, h));
    let (cx1, cy1) = (px(x1 + pad_x, w), px(y1 + pad_y, h));
    if cx1 <= cx0 + 4 || cy1 <= cy0 + 4 {
        return Err(RasterError::Render("empty crop".into()));
    }
    // Trim to ink.
    let luma = img.to_luma8();
    let (mut ix0, mut iy0, mut ix1, mut iy1) = (u32::MAX, u32::MAX, 0u32, 0u32);
    for y in cy0..cy1 {
        for x in cx0..cx1 {
            if luma.get_pixel(x, y).0[0] < 200 {
                ix0 = ix0.min(x);
                iy0 = iy0.min(y);
                ix1 = ix1.max(x);
                iy1 = iy1.max(y);
            }
        }
    }
    let (tx0, ty0, tx1, ty1) = if ix0 == u32::MAX {
        (cx0, cy0, cx1, cy1)
    } else {
        let m = (w / 200).max(2);
        (
            ix0.saturating_sub(m).max(cx0),
            iy0.saturating_sub(m).max(cy0),
            (ix1 + m + 1).min(cx1),
            (iy1 + m + 1).min(cy1),
        )
    };
    let cropped = img.crop_imm(tx0, ty0, tx1 - tx0, ty1 - ty0);
    let mut out = std::io::Cursor::new(Vec::new());
    cropped
        .write_to(&mut out, ImageFormat::Png)
        .map_err(|e| RasterError::Render(e.to_string()))?;
    Ok((out.into_inner(), tx1 - tx0, ty1 - ty0))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A two-page PDF produced by our own exporter.
    fn sample_pdf() -> Vec<u8> {
        let src = "#set page(width: 100pt, height: 140pt, margin: 10pt)\n#rect(width: 40pt, height: 30pt, fill: black)\n#pagebreak()\nMásodik";
        let today = Datetime::from_ymd(2000, 1, 1).unwrap();
        let world = ExamWorld::new(src.into(), Vec::new(), today).unwrap();
        let doc = typst::compile::<PagedDocument>(&world).output.unwrap();
        typst_pdf::pdf(&doc, &typst_pdf::PdfOptions::default()).unwrap()
    }

    #[test]
    fn counts_renders_and_crops_pages() {
        let pdf = sample_pdf();
        assert_eq!(pdf_page_count(&pdf).unwrap(), 2);
        let pages = render_pdf_pages(&pdf, &[1, 2], 144).unwrap();
        assert_eq!(pages.len(), 2);
        // 100 pt × 140 pt at 2 px/pt.
        assert_eq!((pages[0].width_px, pages[0].height_px), (200, 280));
        assert!(pages[0].png.starts_with(b"\x89PNG"));
        let ink = ink_ratio(&pages[0].png).unwrap();
        assert!(ink > 0.05 && ink < 0.2, "{ink}");
        // A loose box around the black rectangle is trimmed to it (80 × 60 px + margins).
        let (png, w, h) = crop_png(&pages[0].png, [0.0, 0.0, 0.7, 0.5], 0.0).unwrap();
        assert!(png.starts_with(b"\x89PNG"));
        assert!((80..=90).contains(&w) && (60..=70).contains(&h), "{w}×{h}");
        assert_eq!(render_pdf_pages(&pdf, &[3], 72), Err(RasterError::NoSuchPage(3)));
        assert_eq!(pdf_page_count(b"not a pdf"), Err(RasterError::Unreadable));
    }
}
