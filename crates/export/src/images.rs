//! Image helpers: format sniffing, pixel sizes, SVG parsing and 300 DPI rasterization (for `.docx`).

use resvg::tiny_skia;
use resvg::usvg;

use crate::fonts::{TEXT_FAMILY, usvg_fontdb};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ImageKind {
    Png,
    Jpeg,
    Svg,
}

impl ImageKind {
    pub fn extension(self) -> &'static str {
        match self {
            ImageKind::Png => "png",
            ImageKind::Jpeg => "jpg",
            ImageKind::Svg => "svg",
        }
    }
}

/// Detects the format from the file content (never trusts the stored mime type).
pub(crate) fn sniff(bytes: &[u8]) -> Option<ImageKind> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some(ImageKind::Png);
    }
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some(ImageKind::Jpeg);
    }
    let head = &bytes[..bytes.len().min(1024)];
    let text = String::from_utf8_lossy(head);
    let t = text.trim_start_matches('\u{feff}').trim_start();
    if (t.starts_with("<?xml") || t.starts_with("<svg") || t.starts_with("<!--")) && text.contains("<svg") {
        return Some(ImageKind::Svg);
    }
    None
}

/// Pixel size of a PNG (IHDR) or baseline/progressive JPEG (SOFn marker).
pub(crate) fn raster_size(bytes: &[u8], kind: ImageKind) -> Option<(u32, u32)> {
    match kind {
        ImageKind::Png => {
            if bytes.len() < 24 || &bytes[12..16] != b"IHDR" {
                return None;
            }
            let w = u32::from_be_bytes(bytes[16..20].try_into().ok()?);
            let h = u32::from_be_bytes(bytes[20..24].try_into().ok()?);
            Some((w, h))
        }
        ImageKind::Jpeg => jpeg_size(bytes),
        ImageKind::Svg => None,
    }
}

fn jpeg_size(b: &[u8]) -> Option<(u32, u32)> {
    let mut i = 2usize;
    while i + 4 <= b.len() {
        if b[i] != 0xFF {
            i += 1;
            continue;
        }
        let marker = b[i + 1];
        if marker == 0xFF {
            i += 1;
            continue;
        }
        if marker == 0xD8 || marker == 0x01 || (0xD0..=0xD7).contains(&marker) {
            i += 2;
            continue;
        }
        let len = usize::from(u16::from_be_bytes([b[i + 2], b[i + 3]]));
        let is_sof = matches!(marker, 0xC0..=0xCF) && !matches!(marker, 0xC4 | 0xC8 | 0xCC);
        if is_sof {
            if i + 9 > b.len() {
                return None;
            }
            let h = u32::from(u16::from_be_bytes([b[i + 5], b[i + 6]]));
            let w = u32::from(u16::from_be_bytes([b[i + 7], b[i + 8]]));
            return Some((w, h));
        }
        if len < 2 {
            return None;
        }
        i += 2 + len;
    }
    None
}

fn usvg_options() -> usvg::Options<'static> {
    usvg::Options {
        font_family: TEXT_FAMILY.to_string(),
        fontdb: usvg_fontdb(),
        ..usvg::Options::default()
    }
}

/// Parses an SVG with the embedded fonts only.
pub(crate) fn parse_svg(bytes: &[u8]) -> Option<usvg::Tree> {
    usvg::Tree::from_data(bytes, &usvg_options()).ok()
}

/// Intrinsic size (CSS px) of an SVG.
pub(crate) fn svg_size(bytes: &[u8]) -> Option<(f64, f64)> {
    let tree = parse_svg(bytes)?;
    let s = tree.size();
    let (w, h) = (f64::from(s.width()), f64::from(s.height()));
    (w > 0.0 && h > 0.0).then_some((w, h))
}

/// Rasterizes an SVG to a white-background PNG of `width_mm` at `dpi`. Returns (png, width_px, height_px).
pub(crate) fn rasterize_svg(svg: &[u8], width_mm: f64, dpi: f64) -> Option<(Vec<u8>, u32, u32)> {
    let tree = parse_svg(svg)?;
    let size = tree.size();
    let (sw, sh) = (f64::from(size.width()), f64::from(size.height()));
    if sw <= 0.0 || sh <= 0.0 {
        return None;
    }
    let px_w = (width_mm / 25.4 * dpi).round().clamp(1.0, 8000.0);
    let px_h = (px_w * sh / sw).round().clamp(1.0, 8000.0);
    // Both values are clamped to [1, 8000], so the conversions are exact.
    let (pw, ph) = (px_w as u32, px_h as u32);
    let mut pixmap = tiny_skia::Pixmap::new(pw, ph)?;
    pixmap.fill(tiny_skia::Color::WHITE);
    let scale = (px_w / sw) as f32;
    let scale_y = (px_h / sh) as f32;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale_y),
        &mut pixmap.as_mut(),
    );
    let png = pixmap.encode_png().ok()?;
    Some((png, pw, ph))
}

/// Any stored picture (PNG, JPEG, SVG, or a Word EMF/WMF/TIFF/BMP/GIF) as raster bytes a vision model can read:
/// vector pictures are drawn on white at 160 mm, 200 dpi. `None` for bytes that are not a picture.
pub fn picture_for_vision(bytes: &[u8]) -> Option<Vec<u8>> {
    let converted = crate::docx_import::images::displayable(bytes);
    let bytes = converted.as_ref().map_or(bytes, |(b, _)| b.as_slice());
    match sniff(bytes)? {
        ImageKind::Png | ImageKind::Jpeg => Some(bytes.to_vec()),
        ImageKind::Svg => rasterize_svg(bytes, 160.0, 200.0).map(|(png, _, _)| png),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vector_pictures_are_rasterized_for_vision() {
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20"><line x1="0" y1="10" x2="40" y2="10" stroke="red"/></svg>"#;
        let png = picture_for_vision(svg).unwrap();
        assert!(png.starts_with(b"\x89PNG"));
        assert_eq!(
            picture_for_vision(b"\x89PNG\r\n\x1a\nxx").unwrap(),
            b"\x89PNG\r\n\x1a\nxx"
        );
        assert_eq!(picture_for_vision(b"hello"), None);
    }

    #[test]
    fn sniffs_formats() {
        assert_eq!(sniff(b"\x89PNG\r\n\x1a\n...."), Some(ImageKind::Png));
        assert_eq!(sniff(&[0xFF, 0xD8, 0xFF, 0xE0]), Some(ImageKind::Jpeg));
        assert_eq!(
            sniff(b"<?xml version=\"1.0\"?><svg xmlns=\"http://www.w3.org/2000/svg\"/>"),
            Some(ImageKind::Svg)
        );
        assert_eq!(sniff(b"GIF89a"), None);
    }

    #[test]
    fn rasterizes_at_300_dpi() {
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="100" viewBox="0 0 200 100"><line x1="0" y1="0" x2="200" y2="100" stroke="black" stroke-width="2"/></svg>"#;
        let (png, w, h) = rasterize_svg(svg, 50.8, 300.0).expect("rasterize");
        assert_eq!((w, h), (600, 300));
        assert_eq!(raster_size(&png, ImageKind::Png), Some((600, 300)));
    }
}
