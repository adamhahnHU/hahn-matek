//! Local handwriting photo cleanup (ADR-011): deterministic, pure Rust, no native libraries.
//!
//! Page pipeline (`<job>_enhanced.png`): decode → EXIF orientation → long edge ≤ 2400 px → grayscale → background
//! flattening (downsample ×8, grey closing, blur, upsample, divide) → 1 % / 99 % level stretch + mild gamma.
//! Figure pipeline (`<job>_figN.png`): normalized crop (padded 3 %) → Sauvola adaptive binarization → speck removal,
//! giving pure black on white for B&W photocopiers. The raw photo is never modified.

use std::io::Cursor;

use image::imageops::{self, FilterType};
use image::{DynamicImage, GrayImage, ImageDecoder, ImageFormat, ImageReader, Luma};
use imageproc::filter::gaussian_blur_f32;
use imageproc::morphology::{Mask, grayscale_dilate, grayscale_erode};
use imageproc::region_labelling::{Connectivity, connected_components};

/// OCR quality plateau; keeps old CPUs fast.
pub const MAX_LONG_EDGE: u32 = 2400;
/// Downsampling factor of the background estimate.
const BG_FACTOR: u32 = 8;
/// Radius (in downsampled pixels) of the grey closing: wider than any pen stroke or ruled-line gap.
const BG_CLOSE_RADIUS: u8 = 5;
const BG_BLUR_SIGMA: f32 = 4.0;
const GAMMA: f32 = 1.3;
/// Padding of a figure crop, as a fraction of the page size.
pub const FIGURE_PAD: f32 = 0.03;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum EnhanceError {
    /// The bytes are not a decodable image.
    #[error("image unreadable")]
    Unreadable,
    #[error("image encoding failed")]
    Encode,
    /// The bounding box is empty or outside the page.
    #[error("invalid crop box")]
    BadBox,
}

/// Decodes any supported format and applies the EXIF orientation.
pub fn decode_oriented(bytes: &[u8]) -> Result<DynamicImage, EnhanceError> {
    let reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| EnhanceError::Unreadable)?;
    let mut decoder = reader.into_decoder().map_err(|_| EnhanceError::Unreadable)?;
    let orientation = decoder.orientation().ok();
    let mut img = DynamicImage::from_decoder(decoder).map_err(|_| EnhanceError::Unreadable)?;
    if let Some(o) = orientation {
        img.apply_orientation(o);
    }
    Ok(img)
}

/// Cheap header check: is this a decodable image at all? (No pixel decoding.)
pub fn is_decodable(bytes: &[u8]) -> bool {
    ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()
        .and_then(|r| r.into_decoder().ok())
        .is_some()
}

/// File extension for the detected format (`jpg`, `png`, …), `None` for unknown data.
pub fn extension_for(bytes: &[u8]) -> Option<&'static str> {
    Some(match image::guess_format(bytes).ok()? {
        ImageFormat::Jpeg => "jpg",
        ImageFormat::Png => "png",
        ImageFormat::WebP => "webp",
        ImageFormat::Gif => "gif",
        ImageFormat::Bmp => "bmp",
        ImageFormat::Tiff => "tif",
        _ => return None,
    })
}

fn limit_long_edge(img: DynamicImage) -> DynamicImage {
    let (w, h) = (img.width(), img.height());
    let long = w.max(h);
    if long <= MAX_LONG_EDGE {
        return img;
    }
    let scale = f64::from(MAX_LONG_EDGE) / f64::from(long);
    let nw = ((f64::from(w) * scale).round() as u32).max(1);
    let nh = ((f64::from(h) * scale).round() as u32).max(1);
    img.resize_exact(nw, nh, FilterType::CatmullRom)
}

/// Estimates the paper background (shadows, uneven light) by suppressing everything thinner than the closing window.
fn estimate_background(gray: &GrayImage) -> GrayImage {
    let (w, h) = gray.dimensions();
    let factor = BG_FACTOR.min(w.min(h) / 16).max(1);
    let (sw, sh) = ((w / factor).max(1), (h / factor).max(1));
    let small = imageops::resize(gray, sw, sh, FilterType::Triangle);
    let mask = Mask::square(BG_CLOSE_RADIUS);
    let closed = grayscale_erode(&grayscale_dilate(&small, &mask), &mask);
    let blurred = gaussian_blur_f32(&closed, BG_BLUR_SIGMA);
    imageops::resize(&blurred, w, h, FilterType::Triangle)
}

/// Flat-field correction: divides by the background so the paper becomes white and the light even.
fn flatten(gray: &GrayImage) -> GrayImage {
    let bg = estimate_background(gray);
    let mut out = GrayImage::new(gray.width(), gray.height());
    for (x, y, p) in gray.enumerate_pixels() {
        let b = u32::from(bg.get_pixel(x, y).0[0]).max(1);
        let v = (u32::from(p.0[0]) * 255 / b).min(255);
        out.put_pixel(x, y, Luma([v as u8]));
    }
    out
}

/// 1 % / 99 % percentile stretch followed by a mild gamma (darkens faint pencil, keeps white at white).
fn stretch(gray: &GrayImage) -> GrayImage {
    let mut hist = [0u64; 256];
    for p in gray.pixels() {
        hist[usize::from(p.0[0])] += 1;
    }
    let total: u64 = hist.iter().sum();
    let percentile = |q: u64| -> u8 {
        let target = total * q / 100;
        let mut acc = 0u64;
        for (v, n) in hist.iter().enumerate() {
            acc += n;
            if acc > target {
                return v as u8;
            }
        }
        255
    };
    // Paper white point: anything lighter than ~90 % grey (faint ruled lines, grain) becomes white.
    let hi = percentile(99).clamp(160, 230);
    // Little ink: the 1 % level would sit on the paper; never stretch more than the paper-to-ink range.
    let lo = percentile(1).min(160).min(hi.saturating_sub(32));
    let span = f32::from(hi - lo).max(1.0);
    let mut lut = [0u8; 256];
    for (v, slot) in lut.iter_mut().enumerate() {
        let t = ((v as f32 - f32::from(lo)) / span).clamp(0.0, 1.0);
        *slot = (255.0 * t.powf(GAMMA)).round() as u8;
    }
    let mut out = gray.clone();
    for p in out.pixels_mut() {
        p.0[0] = lut[usize::from(p.0[0])];
    }
    out
}

/// The cleaned grayscale page (input of OCR and of figure crops).
pub fn enhance_page(bytes: &[u8]) -> Result<GrayImage, EnhanceError> {
    let img = limit_long_edge(decode_oriented(bytes)?);
    Ok(stretch(&flatten(&img.to_luma8())))
}

/// Lossless PNG bytes of a grayscale image.
pub fn encode_png(img: &GrayImage) -> Result<Vec<u8>, EnhanceError> {
    let mut out = Cursor::new(Vec::new());
    img.write_to(&mut out, ImageFormat::Png)
        .map_err(|_| EnhanceError::Encode)?;
    Ok(out.into_inner())
}

/// Sauvola adaptive threshold (`k = 0.2`, `R = 128`) with an integral-image window; ink → 0, paper → 255.
fn sauvola(gray: &GrayImage) -> GrayImage {
    let (w, h) = (gray.width() as usize, gray.height() as usize);
    let stride = w + 1;
    let mut sum = vec![0u64; stride * (h + 1)];
    let mut sq = vec![0u64; stride * (h + 1)];
    for y in 0..h {
        let (mut row, mut row_sq) = (0u64, 0u64);
        for x in 0..w {
            let v = u64::from(gray.get_pixel(x as u32, y as u32).0[0]);
            row += v;
            row_sq += v * v;
            sum[(y + 1) * stride + x + 1] = sum[y * stride + x + 1] + row;
            sq[(y + 1) * stride + x + 1] = sq[y * stride + x + 1] + row_sq;
        }
    }
    let half = (w.min(h) / 24).clamp(7, 40);
    let mut out = GrayImage::new(w as u32, h as u32);
    for y in 0..h {
        let (y0, y1) = (y.saturating_sub(half), (y + half + 1).min(h));
        for x in 0..w {
            let (x0, x1) = (x.saturating_sub(half), (x + half + 1).min(w));
            let area = ((x1 - x0) * (y1 - y0)) as f64;
            let rect = |t: &[u64]| -> f64 {
                (t[y1 * stride + x1] + t[y0 * stride + x0] - t[y0 * stride + x1] - t[y1 * stride + x0]) as f64
            };
            let mean = rect(&sum) / area;
            let var = (rect(&sq) / area - mean * mean).max(0.0);
            let threshold = mean * (1.0 + 0.2 * (var.sqrt() / 128.0 - 1.0));
            let v = f64::from(gray.get_pixel(x as u32, y as u32).0[0]);
            out.put_pixel(x as u32, y as u32, Luma([if v < threshold { 0 } else { 255 }]));
        }
    }
    out
}

/// Whitens ink components smaller than `min_px` pixels (dust, paper grain).
fn remove_specks(bin: &mut GrayImage, min_px: usize) {
    let mut mask = GrayImage::new(bin.width(), bin.height());
    for (x, y, p) in bin.enumerate_pixels() {
        if p.0[0] == 0 {
            mask.put_pixel(x, y, Luma([255]));
        }
    }
    let labels = connected_components(&mask, Connectivity::Eight, Luma([0u8]));
    let mut sizes = std::collections::HashMap::<u32, usize>::new();
    for p in labels.pixels() {
        if p.0[0] != 0 {
            *sizes.entry(p.0[0]).or_default() += 1;
        }
    }
    for (x, y, p) in labels.enumerate_pixels() {
        if p.0[0] != 0 && sizes.get(&p.0[0]).copied().unwrap_or(0) < min_px {
            bin.put_pixel(x, y, Luma([255]));
        }
    }
}

/// Crops a normalized `[x1, y1, x2, y2]` box (padded by [`FIGURE_PAD`]) out of the cleaned page.
pub fn crop_normalized(page: &GrayImage, bbox: [f32; 4]) -> Result<GrayImage, EnhanceError> {
    let [x1, y1, x2, y2] = bbox;
    if !bbox.iter().all(|v| v.is_finite()) || x2 <= x1 || y2 <= y1 {
        return Err(EnhanceError::BadBox);
    }
    let (w, h) = (page.width() as f32, page.height() as f32);
    let px1 = ((x1 - FIGURE_PAD).clamp(0.0, 1.0) * w).floor() as u32;
    let py1 = ((y1 - FIGURE_PAD).clamp(0.0, 1.0) * h).floor() as u32;
    let px2 = (((x2 + FIGURE_PAD).clamp(0.0, 1.0) * w).ceil() as u32).min(page.width());
    let py2 = (((y2 + FIGURE_PAD).clamp(0.0, 1.0) * h).ceil() as u32).min(page.height());
    if px2 <= px1 || py2 <= py1 {
        return Err(EnhanceError::BadBox);
    }
    Ok(imageops::crop_imm(page, px1, py1, px2 - px1, py2 - py1).to_image())
}

/// A hand-drawn figure ready for print: crop + Sauvola binarization + speck removal (pure black on white).
pub fn figure_binarized(page: &GrayImage, bbox: [f32; 4]) -> Result<GrayImage, EnhanceError> {
    let crop = crop_normalized(page, bbox)?;
    let mut bin = sauvola(&crop);
    let min_px = (crop.width() as usize * crop.height() as usize / 20_000).clamp(4, 60);
    remove_specks(&mut bin, min_px);
    Ok(bin)
}

/// Softer figure variant for the manual crop editor: crop only, grey levels kept.
pub fn figure_soft(page: &GrayImage, bbox: [f32; 4]) -> Result<GrayImage, EnhanceError> {
    crop_normalized(page, bbox)
}

/// Long edge the AI redraw gets at least (small screenshots are enlarged so thin lines and tick labels stay legible).
pub const AI_MIN_LONG_EDGE: u32 = 1280;
/// Long edge the AI redraw gets at most.
pub const AI_MAX_LONG_EDGE: u32 = 2048;

/// The picture the AI redraw looks at: the original in colour (EXIF orientation applied, transparency on white),
/// enlarged when small and reduced when huge. Never binarized: colours tell function graphs apart and thresholding
/// a small, anti-aliased image destroys thin lines and labels.
pub fn ai_view(bytes: &[u8]) -> Result<Vec<u8>, EnhanceError> {
    let img = on_white(&decode_oriented(bytes)?);
    let (w, h) = (img.width(), img.height());
    let long = w.max(h).max(1);
    let target = long.clamp(AI_MIN_LONG_EDGE, AI_MAX_LONG_EDGE);
    let img = if target == long {
        img
    } else {
        let scale = f64::from(target) / f64::from(long);
        let nw = ((f64::from(w) * scale).round() as u32).max(1);
        let nh = ((f64::from(h) * scale).round() as u32).max(1);
        imageops::resize(&img, nw, nh, FilterType::Lanczos3)
    };
    let mut out = Cursor::new(Vec::new());
    img.write_to(&mut out, ImageFormat::Png)
        .map_err(|_| EnhanceError::Encode)?;
    Ok(out.into_inner())
}

/// RGB on a white background (transparent pixels become paper, not black).
fn on_white(img: &DynamicImage) -> image::RgbImage {
    let rgba = img.to_rgba8();
    let mut out = image::RgbImage::new(rgba.width(), rgba.height());
    for (x, y, p) in rgba.enumerate_pixels() {
        let a = u16::from(p.0[3]);
        let mix = |c: u8| ((u16::from(c) * a + 255 * (255 - a)) / 255) as u8;
        out.put_pixel(x, y, image::Rgb([mix(p.0[0]), mix(p.0[1]), mix(p.0[2])]));
    }
    out
}

/// A picture that is already clean (a screenshot, a scan, a Word figure) rather than a phone photo of paper:
/// small, or mostly pure white. Such pictures are kept as they are instead of being binarized.
pub fn is_clean_picture(bytes: &[u8]) -> Result<bool, EnhanceError> {
    let img = decode_oriented(bytes)?;
    if img.width().max(img.height()) < 1000 {
        return Ok(true);
    }
    let rgb = on_white(&img);
    let total = u64::from(rgb.width()) * u64::from(rgb.height());
    let white = rgb.pixels().filter(|p| p.0.iter().all(|c| *c >= 245)).count() as u64;
    Ok(white * 2 >= total)
}

/// The picture itself as PNG (orientation applied, transparency on white), for clean pictures.
pub fn as_png(bytes: &[u8]) -> Result<Vec<u8>, EnhanceError> {
    let img = on_white(&decode_oriented(bytes)?);
    let mut out = Cursor::new(Vec::new());
    img.write_to(&mut out, ImageFormat::Png)
        .map_err(|_| EnhanceError::Encode)?;
    Ok(out.into_inner())
}

/// A whole photo of a hand-drawn figure, ready for print (the "ábra a telefonról" flow): the cleaned page,
/// binarized like an inbox figure crop, then trimmed to the ink with a small white margin. A blank photo keeps its
/// full size.
pub fn photo_figure(bytes: &[u8]) -> Result<GrayImage, EnhanceError> {
    let page = enhance_page(bytes)?;
    let full = figure_binarized(&page, [0.0, 0.0, 1.0, 1.0])?;
    let Some((x1, y1, x2, y2)) = ink_bounds(&full) else {
        return Ok(full);
    };
    let pad = (full.width().max(full.height()) / 40).max(8);
    let (cx1, cy1) = (x1.saturating_sub(pad), y1.saturating_sub(pad));
    let cx2 = (x2 + 1 + pad).min(full.width());
    let cy2 = (y2 + 1 + pad).min(full.height());
    Ok(imageops::crop_imm(&full, cx1, cy1, cx2 - cx1, cy2 - cy1).to_image())
}

/// Inclusive pixel bounds of the black pixels of a binarized image.
fn ink_bounds(bin: &GrayImage) -> Option<(u32, u32, u32, u32)> {
    let mut b: Option<(u32, u32, u32, u32)> = None;
    for (x, y, p) in bin.enumerate_pixels() {
        if p.0[0] == 0 {
            b = Some(match b {
                None => (x, y, x, y),
                Some((x1, y1, x2, y2)) => (x1.min(x), y1.min(y), x2.max(x), y2.max(y)),
            });
        }
    }
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Synthetic "photo": white paper with a left-to-right lighting gradient and a dark corner shadow, ruled lines
    /// and a few ink strokes (a cross and a block) that must survive.
    pub(crate) fn shadowed_photo(w: u32, h: u32) -> GrayImage {
        let mut img = GrayImage::new(w, h);
        for y in 0..h {
            for x in 0..w {
                let light = 235.0 - 90.0 * (x as f32 / w as f32) - 40.0 * (y as f32 / h as f32);
                let mut v = light;
                if y % 40 == 0 {
                    v *= 0.85; // ruled line
                }
                let cross = (x as i32 - 100).abs() < 3 && (60..180).contains(&y)
                    || (y as i32 - 120).abs() < 3 && (40..160).contains(&x);
                let block = (250..300).contains(&x) && (150..170).contains(&y);
                if cross || block {
                    v = light * 0.18;
                }
                img.put_pixel(x, y, Luma([v.clamp(0.0, 255.0) as u8]));
            }
        }
        img
    }

    fn png(img: &GrayImage) -> Vec<u8> {
        encode_png(img).unwrap()
    }

    fn mean(img: &GrayImage) -> f64 {
        img.pixels().map(|p| f64::from(p.0[0])).sum::<f64>() / f64::from(img.width() * img.height())
    }

    fn checksum(img: &GrayImage) -> String {
        use sha2::{Digest, Sha256};
        Sha256::digest(img.as_raw())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    #[test]
    fn shadow_and_lines_are_removed_but_ink_survives() {
        let photo = shadowed_photo(400, 300);
        assert!(mean(&photo) < 200.0, "fixture must be visibly shadowed");
        let out = enhance_page(&png(&photo)).unwrap();
        // Paper → white (ink excluded from the mean via a clean corner region).
        let corner = imageops::crop_imm(&out, 300, 200, 90, 90).to_image();
        assert!(mean(&corner) > 245.0, "background mean {}", mean(&corner));
        // Ink strokes stay dark.
        let ink_before = photo.pixels().filter(|p| p.0[0] < 80).count();
        let ink_after = out.pixels().filter(|p| p.0[0] < 128).count();
        assert!(ink_before > 500);
        assert!(
            ink_after * 10 >= ink_before * 8,
            "ink {ink_after} of {ink_before} preserved"
        );
        assert!(out.get_pixel(100, 120).0[0] < 100);
        assert!(out.get_pixel(270, 160).0[0] < 100);
    }

    #[test]
    fn output_is_deterministic() {
        let bytes = png(&shadowed_photo(320, 240));
        let a = enhance_page(&bytes).unwrap();
        let b = enhance_page(&bytes).unwrap();
        assert_eq!(checksum(&a), checksum(&b));
        assert_eq!(png(&a), png(&b));
    }

    #[test]
    fn long_edge_is_limited() {
        let big = GrayImage::from_pixel(3000, 1000, Luma([240]));
        let out = enhance_page(&png(&big)).unwrap();
        assert_eq!(out.dimensions(), (2400, 800));
    }

    #[test]
    fn exif_orientation_is_applied() {
        // Minimal JPEG with EXIF orientation 6 (rotate 90° CW): a 40×20 image must come out 20×40.
        let img = DynamicImage::ImageLuma8(GrayImage::from_pixel(40, 20, Luma([200])));
        let mut jpeg = Cursor::new(Vec::new());
        img.write_to(&mut jpeg, ImageFormat::Jpeg).unwrap();
        let mut bytes = jpeg.into_inner();
        // APP1 EXIF segment right after SOI.
        let exif: Vec<u8> = [
            b"Exif\0\0".as_slice(),
            &[0x4d, 0x4d, 0x00, 0x2a, 0, 0, 0, 8],
            &[0, 1, 0x01, 0x12, 0, 3, 0, 0, 0, 1, 0, 6, 0, 0],
            &[0, 0, 0, 0],
        ]
        .concat();
        let mut seg = vec![0xff, 0xe1];
        seg.extend(((exif.len() + 2) as u16).to_be_bytes());
        seg.extend(exif);
        bytes.splice(2..2, seg);
        let out = decode_oriented(&bytes).unwrap();
        assert_eq!((out.width(), out.height()), (20, 40));
    }

    #[test]
    fn garbage_is_unreadable() {
        assert_eq!(
            enhance_page(b"not an image").unwrap_err(),
            EnhanceError::Unreadable
        );
    }

    #[test]
    fn figure_crop_is_binary_padded_and_despeckled() {
        let mut page = GrayImage::from_pixel(500, 400, Luma([255]));
        // A drawn rectangle outline (the "figure") in the box [0.2, 0.25, 0.6, 0.75] and isolated dust.
        for x in 100..300 {
            for t in 0..4 {
                page.put_pixel(x, 100 + t, Luma([20]));
                page.put_pixel(x, 296 + t, Luma([20]));
            }
        }
        for y in 100..300 {
            for t in 0..4 {
                page.put_pixel(100 + t, y, Luma([20]));
                page.put_pixel(296 + t, y, Luma([20]));
            }
        }
        page.put_pixel(150, 200, Luma([0]));
        page.put_pixel(220, 180, Luma([0]));
        let bbox = [0.2, 0.25, 0.6, 0.75];
        let fig = figure_binarized(&page, bbox).unwrap();
        // 3 % padding on each side: 0.46 × 500 = 230 wide, 0.56 × 400 = 224 high (±1 px rounding).
        assert!((229..=232).contains(&fig.width()), "w {}", fig.width());
        assert!((223..=226).contains(&fig.height()), "h {}", fig.height());
        assert!(fig.pixels().all(|p| p.0[0] == 0 || p.0[0] == 255));
        let ink = fig.pixels().filter(|p| p.0[0] == 0).count();
        assert!(ink > 1500, "outline kept ({ink})");
        // The two single-pixel specks are gone: no black pixel near the dust positions (crop origin ≈ (85, 88)).
        for (sx, sy) in [(150u32, 200u32), (220, 180)] {
            for dx in 0..5 {
                for dy in 0..5 {
                    assert_eq!(fig.get_pixel(sx - 85 - 2 + dx, sy - 88 - 2 + dy).0[0], 255);
                }
            }
        }
        assert!(matches!(
            figure_binarized(&page, [0.5, 0.5, 0.4, 0.9]),
            Err(EnhanceError::BadBox)
        ));
    }

    #[test]
    fn photo_figure_is_trimmed_to_the_drawing() {
        // A shadowed photo-like page with a square outline in its middle third.
        let mut page = GrayImage::from_pixel(900, 600, Luma([235]));
        for (x, y, p) in page.enumerate_pixels_mut() {
            p.0[0] = (235.0 - 50.0 * (x as f32 / 900.0)) as u8;
            let on_x = (300..600).contains(&x) && ((200..206).contains(&y) || (394..400).contains(&y));
            let on_y = (200..400).contains(&y) && ((300..306).contains(&x) || (594..600).contains(&x));
            if on_x || on_y {
                p.0[0] = 30;
            }
        }
        let fig = photo_figure(&png(&page)).unwrap();
        assert!(fig.pixels().all(|p| p.0[0] == 0 || p.0[0] == 255));
        // Trimmed to the 300 × 200 square plus a margin of at most 2.5 % of the long edge (≥ 8 px) per side.
        assert!((300..=360).contains(&fig.width()), "w {}", fig.width());
        assert!((200..=260).contains(&fig.height()), "h {}", fig.height());
        assert!(fig.pixels().filter(|p| p.0[0] == 0).count() > 3000);
        // White margin all around.
        assert!((0..fig.width()).all(|x| fig.get_pixel(x, 0).0[0] == 255));
        assert!((0..fig.height()).all(|y| fig.get_pixel(0, y).0[0] == 255));
    }

    #[test]
    fn blank_photo_figure_keeps_its_size() {
        let page = GrayImage::from_pixel(300, 200, Luma([240]));
        let fig = photo_figure(&png(&page)).unwrap();
        assert_eq!((fig.width(), fig.height()), (300, 200));
    }

    #[test]
    fn ai_view_keeps_colour_and_enlarges_small_pictures() {
        let mut img = image::RgbaImage::from_pixel(290, 125, image::Rgba([0, 0, 0, 0]));
        for x in 10..280 {
            img.put_pixel(x, 60, image::Rgba([220, 20, 20, 255]));
        }
        let mut buf = Cursor::new(Vec::new());
        DynamicImage::ImageRgba8(img)
            .write_to(&mut buf, ImageFormat::Png)
            .unwrap();
        let bytes = buf.into_inner();
        let view = image::load_from_memory(&ai_view(&bytes).unwrap())
            .unwrap()
            .to_rgb8();
        assert_eq!(view.width(), AI_MIN_LONG_EDGE);
        assert_eq!(view.height(), (125.0_f64 * 1280.0 / 290.0).round() as u32);
        assert_eq!(
            view.get_pixel(5, 5).0,
            [255, 255, 255],
            "transparent becomes white"
        );
        let red = view.pixels().filter(|p| p.0[0] > 150 && p.0[1] < 90).count();
        assert!(red > 1000, "the red line stays red ({red})");
        assert!(is_clean_picture(&bytes).unwrap(), "small screenshot");
    }

    #[test]
    fn a_shadowed_phone_photo_is_not_clean() {
        let photo = shadowed_photo(1600, 1200);
        assert!(!is_clean_picture(&png(&photo)).unwrap());
        let white = GrayImage::from_pixel(1600, 1200, Luma([255]));
        assert!(is_clean_picture(&png(&white)).unwrap());
    }
}
