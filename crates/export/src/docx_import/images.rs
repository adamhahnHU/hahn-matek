//! Pictures found in Word files → formats every part of the app can show and print (ADR-030).
//!
//! The WebView shows PNG/JPEG/GIF/BMP/SVG, but the Typst PDF and our `.docx` writer only take PNG, JPEG and SVG, and
//! nothing shows EMF/WMF/TIFF. So: PNG/JPEG/SVG are kept as they are; GIF, BMP, TIFF and WebP are re-encoded as PNG;
//! EMF/WMF are converted ([`super::metafile`]). When that fails, the figure becomes a neutral placeholder picture
//! with a Hungarian notice (the original file is kept next to it) and the import reports it.

use super::metafile;
use super::svgout::placeholder_svg;

/// What became of one picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Shown as it was in the file (or losslessly re-encoded).
    Ok,
    /// Converted from a drawing format, but some details were skipped.
    Partial,
    /// Could not be converted: a placeholder stands in.
    Failed,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Prepared {
    pub bytes: Vec<u8>,
    pub ext: &'static str,
    pub mime: &'static str,
    /// Printed width found in the picture itself (metafile frame), if any.
    pub width_mm: Option<f64>,
    pub outcome: Outcome,
    /// The untouched source when it was replaced by a placeholder: `(bytes, extension)`.
    pub original: Option<(Vec<u8>, &'static str)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Png,
    Jpeg,
    Svg,
    Raster(&'static str),
    Emf,
    Wmf,
    Unknown,
}

fn kind(b: &[u8], part: &str) -> Kind {
    if b.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Kind::Png;
    }
    if b.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Kind::Jpeg;
    }
    if b.starts_with(b"GIF8") {
        return Kind::Raster("gif");
    }
    if b.starts_with(b"BM") {
        return Kind::Raster("bmp");
    }
    if b.starts_with(b"II*\0") || b.starts_with(b"MM\0*") {
        return Kind::Raster("tif");
    }
    if b.len() > 12 && b.starts_with(b"RIFF") && &b[8..12] == b"WEBP" {
        return Kind::Raster("webp");
    }
    if metafile::is_emf(b) {
        return Kind::Emf;
    }
    if metafile::is_wmf(b) {
        return Kind::Wmf;
    }
    let head = String::from_utf8_lossy(&b[..b.len().min(2048)]);
    if head.contains("<svg") {
        return Kind::Svg;
    }
    let lower = part.to_ascii_lowercase();
    if lower.ends_with(".emf") {
        return Kind::Emf;
    }
    if lower.ends_with(".wmf") {
        return Kind::Wmf;
    }
    Kind::Unknown
}

/// Placeholder text (two short lines, no jargon).
const PLACEHOLDER: [&str; 2] = ["Ezt az ábrát nem sikerült átvenni.", "Illeszd be újra képként!"];

fn placeholder(original: &[u8], ext: &'static str) -> Prepared {
    Prepared {
        bytes: placeholder_svg(&PLACEHOLDER).into_bytes(),
        ext: "svg",
        mime: "image/svg+xml",
        width_mm: Some(80.0),
        outcome: Outcome::Failed,
        original: Some((original.to_vec(), ext)),
    }
}

fn kept(bytes: &[u8], ext: &'static str, mime: &'static str) -> Prepared {
    Prepared {
        bytes: bytes.to_vec(),
        ext,
        mime,
        width_mm: None,
        outcome: Outcome::Ok,
        original: None,
    }
}

fn png(bytes: Vec<u8>, width_mm: Option<f64>, outcome: Outcome) -> Prepared {
    Prepared {
        bytes,
        ext: "png",
        mime: "image/png",
        width_mm,
        outcome,
        original: None,
    }
}

/// Converts one picture part of a Word file (`part`: its name in the package, for extension hints).
pub fn prepare(bytes: &[u8], part: &str) -> Prepared {
    match kind(bytes, part) {
        Kind::Png => kept(bytes, "png", "image/png"),
        Kind::Jpeg => kept(bytes, "jpg", "image/jpeg"),
        Kind::Svg => kept(bytes, "svg", "image/svg+xml"),
        Kind::Raster(ext) => match image::load_from_memory(bytes)
            .ok()
            .and_then(|img| metafile::encode_png(&img))
        {
            Some(p) => png(p, None, Outcome::Ok),
            None => placeholder(bytes, ext),
        },
        k @ (Kind::Emf | Kind::Wmf) => {
            let ext = if k == Kind::Emf { "emf" } else { "wmf" };
            match metafile::convert(bytes) {
                Ok(metafile::Converted::Png { png: p, width_mm }) => png(p, width_mm, Outcome::Ok),
                Ok(metafile::Converted::Svg {
                    svg,
                    width_mm,
                    partial,
                }) => Prepared {
                    bytes: svg.into_bytes(),
                    ext: "svg",
                    mime: "image/svg+xml",
                    width_mm,
                    outcome: if partial { Outcome::Partial } else { Outcome::Ok },
                    original: None,
                },
                Err(_) => placeholder(bytes, ext),
            }
        }
        Kind::Unknown => placeholder(bytes, "bin"),
    }
}

/// For a stored picture in a format the app cannot show (an older import): the converted bytes and their mime
/// type. `None` when the bytes are already displayable or cannot be converted.
pub fn to_web_image(bytes: &[u8]) -> Option<(Vec<u8>, &'static str)> {
    match kind(bytes, "") {
        Kind::Png | Kind::Jpeg | Kind::Svg | Kind::Unknown => None,
        _ => {
            let p = prepare(bytes, "");
            (p.outcome != Outcome::Failed).then_some((p.bytes, p.mime))
        }
    }
}

/// Like [`to_web_image`], but a picture that cannot be converted becomes the placeholder picture, so the app never
/// serves bytes the WebView cannot draw. `None` when the bytes are already displayable (or not a picture at all).
pub fn displayable(bytes: &[u8]) -> Option<(Vec<u8>, &'static str)> {
    match kind(bytes, "") {
        Kind::Png | Kind::Jpeg | Kind::Svg | Kind::Unknown => None,
        _ => {
            let p = prepare(bytes, "");
            Some((p.bytes, p.mime))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bmp_becomes_png_and_garbage_becomes_a_placeholder() {
        let img =
            image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(3, 2, image::Rgb([200, 10, 10])));
        let mut bmp = std::io::Cursor::new(Vec::new());
        img.write_to(&mut bmp, image::ImageFormat::Bmp).unwrap();
        let p = prepare(bmp.get_ref(), "media/image1.bmp");
        assert_eq!((p.ext, p.outcome), ("png", Outcome::Ok));
        assert!(p.bytes.starts_with(b"\x89PNG"));
        let bad = prepare(b"not a picture at all", "media/image9.pict");
        assert_eq!((bad.ext, bad.outcome), ("svg", Outcome::Failed));
        assert_eq!(bad.original.as_ref().map(|o| o.1), Some("bin"));
        assert!(to_web_image(bmp.get_ref()).is_some());
        assert!(to_web_image(b"\x89PNG\r\n\x1a\n").is_none());
    }
}
