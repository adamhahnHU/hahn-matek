//! Windows metafiles (EMF, WMF) → SVG, pure Rust (ADR-030). Neither the WebView nor Typst can show a metafile,
//! and Word stores pasted Excel tables, charts and the preview of every embedded object as one.
//!
//! Only the common subset is interpreted: lines, poly(poly)lines/polygons, Béziers, rectangles, rounded rectangles,
//! ellipses, arcs, GDI paths, text (`EXTTEXTOUT`/`TEXTOUT`), pens/brushes/fonts, mapping modes, world transforms
//! and device-independent bitmaps (`STRETCHDIBITS` & co., decoded to PNG). Clipping, raster operations, regions
//! and EMF+ records are ignored; a metafile that draws something we skipped is reported as `partial`.
//! A metafile that is nothing but one bitmap is returned as that bitmap (PNG).

use std::collections::HashMap;
use std::io::Cursor;

use base64::Engine as _;

use super::svgout::{
    BBox, Elem, Matrix, Pt, Seg, Stroke, arc_segs, bbox, ellipse_segs, rect_segs, write_svg,
};

/// Result of a metafile conversion.
#[derive(Debug, Clone, PartialEq)]
pub enum Converted {
    Svg {
        svg: String,
        /// Printed width from the metafile header, when it has one.
        width_mm: Option<f64>,
        /// Something visible was skipped.
        partial: bool,
    },
    /// The metafile only wrapped a bitmap.
    Png { png: Vec<u8>, width_mm: Option<f64> },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MetafileError {
    /// Not a metafile we can read (truncated, EMF+-only, nothing drawn).
    Unsupported,
}

const MAX_RECORDS: usize = 200_000;
const MAX_ELEMS: usize = 50_000;

pub fn is_emf(b: &[u8]) -> bool {
    b.len() > 44 && b.starts_with(&[1, 0, 0, 0]) && &b[40..44] == b" EMF"
}

pub fn is_wmf(b: &[u8]) -> bool {
    b.starts_with(&[0xD7, 0xCD, 0xC6, 0x9A]) || b.starts_with(&[1, 0, 9, 0]) || b.starts_with(&[2, 0, 9, 0])
}

/// Converts an EMF or WMF file.
pub fn convert(bytes: &[u8]) -> Result<Converted, MetafileError> {
    if is_emf(bytes) {
        emf(bytes)
    } else if is_wmf(bytes) {
        wmf(bytes)
    } else {
        Err(MetafileError::Unsupported)
    }
}

// ------------------------------------------------------------------ little-endian readers

fn u16_at(b: &[u8], o: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(o..o + 2)?.try_into().ok()?))
}
fn i16_at(b: &[u8], o: usize) -> Option<i16> {
    Some(i16::from_le_bytes(b.get(o..o + 2)?.try_into().ok()?))
}
fn u32_at(b: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(o..o + 4)?.try_into().ok()?))
}
fn i32_at(b: &[u8], o: usize) -> Option<i32> {
    Some(i32::from_le_bytes(b.get(o..o + 4)?.try_into().ok()?))
}
fn f32_at(b: &[u8], o: usize) -> Option<f64> {
    let v = f64::from(f32::from_le_bytes(b.get(o..o + 4)?.try_into().ok()?));
    v.is_finite().then_some(v)
}

fn colorref(v: u32) -> String {
    let [r, g, b, _] = v.to_le_bytes();
    format!("#{r:02x}{g:02x}{b:02x}")
}

// ------------------------------------------------------------------ bitmaps

/// A packed DIB (`BITMAPINFO` + pixels) → PNG. `bits_at`: offset of the pixel data when known (EMF gives it).
const MAX_DIB_PIXELS: u64 = 25_000_000;

pub(crate) fn dib_to_png(dib: &[u8], bits_at: Option<usize>) -> Option<Vec<u8>> {
    let header = u32_at(dib, 0)? as usize;
    let offset = match bits_at {
        Some(o) => o,
        None => {
            if header == 12 {
                let bitcount = u16_at(dib, 10)?;
                let colors = if bitcount <= 8 { 1usize << bitcount } else { 0 };
                12 + colors * 3
            } else {
                let bitcount = u16_at(dib, 14)?;
                let compression = u32_at(dib, 16)?;
                let used = u32_at(dib, 32)? as usize;
                let colors = if used > 0 {
                    used.min(256)
                } else if bitcount <= 8 {
                    1usize << bitcount
                } else {
                    0
                };
                let masks = if header == 40 && matches!(compression, 3 | 6) {
                    12
                } else {
                    0
                };
                header + masks + colors * 4
            }
        }
    };
    if offset > dib.len() || header < 12 {
        return None;
    }
    // A corrupt (RLE-compressed) header can promise a gigantic image; a worksheet picture is never above 25 MP.
    let (w, h) = if header == 12 {
        (u64::from(u16_at(dib, 4)?), u64::from(u16_at(dib, 6)?))
    } else {
        let w = u32_at(dib, 4)? as i32;
        let h = u32_at(dib, 8)? as i32;
        (u64::from(w.unsigned_abs()), u64::from(h.unsigned_abs()))
    };
    if w.saturating_mul(h) > MAX_DIB_PIXELS {
        return None;
    }
    let total = 14 + dib.len();
    let mut file = Vec::with_capacity(total);
    file.extend_from_slice(b"BM");
    file.extend_from_slice(&u32::try_from(total).ok()?.to_le_bytes());
    file.extend_from_slice(&[0, 0, 0, 0]);
    file.extend_from_slice(&u32::try_from(14 + offset).ok()?.to_le_bytes());
    file.extend_from_slice(dib);
    let img = image::load_from_memory_with_format(&file, image::ImageFormat::Bmp).ok()?;
    encode_png(&img)
}

pub(crate) fn encode_png(img: &image::DynamicImage) -> Option<Vec<u8>> {
    let mut out = Cursor::new(Vec::new());
    // RGBA8 keeps every source format (palette, 16-bit, CMYK TIFF …) encodable.
    image::DynamicImage::ImageRgba8(img.to_rgba8())
        .write_to(&mut out, image::ImageFormat::Png)
        .ok()?;
    Some(out.into_inner())
}

fn png_href(png: &[u8]) -> String {
    format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(png)
    )
}

// ------------------------------------------------------------------ shared drawing state

#[derive(Debug, Clone)]
enum Obj {
    Pen { style: u32, width: f64, color: String },
    Brush { style: u32, color: String },
    Font(Font),
    Other,
}

#[derive(Debug, Clone)]
struct Font {
    height: f64,
    escapement: f64,
    bold: bool,
    italic: bool,
    family: Option<String>,
    charset: u8,
}

impl Default for Font {
    fn default() -> Self {
        Font {
            height: 12.0,
            escapement: 0.0,
            bold: false,
            italic: false,
            family: None,
            charset: 0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum MapMode {
    Text,
    Metric { units_per_mm: f64 },
    Iso,
    Aniso,
}

#[derive(Debug, Clone)]
struct State {
    pen: Option<(u32, f64, String)>,
    brush: Option<String>,
    font: Font,
    text_color: String,
    text_align: u32,
    even_odd: bool,
    map_mode: MapMode,
    win_org: Pt,
    win_ext: Pt,
    vp_org: Pt,
    vp_ext: Pt,
    world: Matrix,
    cur: Pt,
}

impl Default for State {
    fn default() -> Self {
        State {
            pen: Some((0, 0.0, "#000000".into())),
            brush: Some("#ffffff".into()),
            font: Font::default(),
            text_color: "#000000".into(),
            text_align: 0,
            even_odd: true,
            map_mode: MapMode::Text,
            win_org: Pt::new(0.0, 0.0),
            win_ext: Pt::new(1.0, 1.0),
            vp_org: Pt::new(0.0, 0.0),
            vp_ext: Pt::new(1.0, 1.0),
            world: Matrix::IDENTITY,
            cur: Pt::new(0.0, 0.0),
        }
    }
}

struct Canvas {
    st: State,
    saved: Vec<State>,
    objects: HashMap<u32, Obj>,
    elems: Vec<Elem>,
    /// Open GDI path (EMF `BEGINPATH`…`ENDPATH`), in device coordinates.
    path: Option<Vec<Seg>>,
    /// Closed path waiting for `FILLPATH`/`STROKEPATH`.
    finished_path: Option<Vec<Seg>>,
    partial: bool,
    /// Device pixels per millimetre (EMF header), for metric mapping modes.
    dev_per_mm: Pt,
    bitmaps: usize,
    vectors: usize,
}

impl Canvas {
    fn new(dev_per_mm: Pt) -> Self {
        Canvas {
            st: State::default(),
            saved: Vec::new(),
            objects: HashMap::new(),
            elems: Vec::new(),
            path: None,
            finished_path: None,
            partial: false,
            dev_per_mm,
            bitmaps: 0,
            vectors: 0,
        }
    }

    /// Logical → device transform (world, then page mapping).
    fn matrix(&self) -> Matrix {
        let s = &self.st;
        let (sx, sy) = match s.map_mode {
            MapMode::Text => (1.0, 1.0),
            MapMode::Metric { units_per_mm } => (
                self.dev_per_mm.x / units_per_mm,
                -self.dev_per_mm.y / units_per_mm,
            ),
            MapMode::Aniso | MapMode::Iso => {
                let sx = if s.win_ext.x.abs() > 1e-9 {
                    s.vp_ext.x / s.win_ext.x
                } else {
                    1.0
                };
                let sy = if s.win_ext.y.abs() > 1e-9 {
                    s.vp_ext.y / s.win_ext.y
                } else {
                    1.0
                };
                if s.map_mode == MapMode::Iso {
                    let m = sx.abs().min(sy.abs());
                    (m * sx.signum(), m * sy.signum())
                } else {
                    (sx, sy)
                }
            }
        };
        let page = Matrix::translate(s.vp_org.x, s.vp_org.y)
            .then_after(&Matrix::scale(sx, sy))
            .then_after(&Matrix::translate(-s.win_org.x, -s.win_org.y));
        page.then_after(&s.world)
    }

    fn stroke(&self) -> Option<Stroke> {
        let (style, width, color) = self.st.pen.as_ref()?;
        let kind = style & 0x0F;
        if kind == 5 {
            return None;
        }
        // width 0 = a cosmetic pen: one device pixel whatever the mapping
        let w = if *width <= 0.0 {
            1.0
        } else {
            width * self.matrix().mean_scale()
        };
        let dash = match kind {
            1 => Some(vec![3.0, 2.0]),
            2 => Some(vec![1.0, 1.5]),
            3 => Some(vec![3.0, 1.5, 1.0, 1.5]),
            4 => Some(vec![3.0, 1.5, 1.0, 1.5, 1.0, 1.5]),
            _ => None,
        };
        Some(Stroke {
            color: color.clone(),
            width: w,
            dash,
            arrow_start: false,
            arrow_end: false,
        })
    }

    fn push(&mut self, segs: Vec<Seg>, closed: bool) {
        if let Some(p) = self.path.as_mut() {
            p.extend(segs);
            return;
        }
        if self.elems.len() >= MAX_ELEMS {
            self.partial = true;
            return;
        }
        let fill = if closed { self.st.brush.clone() } else { None };
        let stroke = self.stroke();
        if fill.is_none() && stroke.is_none() {
            return;
        }
        self.vectors += 1;
        self.elems.push(Elem::Path {
            segs,
            stroke,
            fill,
            even_odd: self.st.even_odd,
        });
    }

    fn poly(&mut self, pts: &[Pt], closed: bool) {
        if pts.len() < 2 {
            return;
        }
        let m = self.matrix();
        let mut segs = vec![Seg::M(m.apply(pts[0]))];
        segs.extend(pts[1..].iter().map(|p| Seg::L(m.apply(*p))));
        if closed {
            segs.push(Seg::Z);
        }
        self.push(segs, closed);
        if let Some(last) = pts.last() {
            self.st.cur = *last;
        }
    }

    /// Polyline continuing from the current position (`POLYLINETO`).
    fn poly_to(&mut self, pts: &[Pt]) {
        let mut all = vec![self.st.cur];
        all.extend_from_slice(pts);
        if self.path.is_some() {
            let m = self.matrix();
            if let Some(p) = self.path.as_mut() {
                if p.is_empty() {
                    p.push(Seg::M(m.apply(self.st.cur)));
                }
                p.extend(pts.iter().map(|q| Seg::L(m.apply(*q))));
            }
            if let Some(l) = pts.last() {
                self.st.cur = *l;
            }
            return;
        }
        self.poly(&all, false);
    }

    fn bezier(&mut self, pts: &[Pt], from_current: bool) {
        let m = self.matrix();
        let (start, rest) = if from_current {
            (self.st.cur, pts)
        } else {
            match pts.split_first() {
                Some((f, r)) => (*f, r),
                None => return,
            }
        };
        let mut segs = Vec::new();
        let in_path = self.path.as_ref().is_some_and(|p| !p.is_empty());
        if !(from_current && in_path) {
            segs.push(Seg::M(m.apply(start)));
        }
        for [c1, c2, end] in rest.as_chunks::<3>().0 {
            segs.push(Seg::C(m.apply(*c1), m.apply(*c2), m.apply(*end)));
            self.st.cur = *end;
        }
        self.push(segs, false);
    }

    fn line_to(&mut self, p: Pt) {
        let m = self.matrix();
        let from = self.st.cur;
        self.st.cur = p;
        if let Some(path) = self.path.as_mut() {
            if path.is_empty() {
                path.push(Seg::M(m.apply(from)));
            }
            path.push(Seg::L(m.apply(p)));
            return;
        }
        self.push(vec![Seg::M(m.apply(from)), Seg::L(m.apply(p))], false);
    }

    fn move_to(&mut self, p: Pt) {
        self.st.cur = p;
        if self.path.is_some() {
            let m = self.matrix();
            if let Some(path) = self.path.as_mut() {
                path.push(Seg::M(m.apply(p)));
            }
        }
    }

    fn rect(&mut self, l: f64, t: f64, r: f64, b: f64) {
        let m = self.matrix();
        self.push(rect_segs(l, t, r, b, &m), true);
    }

    fn ellipse(&mut self, l: f64, t: f64, r: f64, b: f64) {
        let m = self.matrix();
        self.push(ellipse_segs(l, t, r, b, &m), true);
    }

    fn round_rect(&mut self, l: f64, t: f64, r: f64, b: f64, cw: f64, ch: f64) {
        let (l, r) = (l.min(r), l.max(r));
        let (t, b) = (t.min(b), t.max(b));
        let rx = (cw / 2.0).abs().min((r - l) / 2.0);
        let ry = (ch / 2.0).abs().min((b - t) / 2.0);
        if rx < 1e-9 || ry < 1e-9 {
            self.rect(l, t, r, b);
            return;
        }
        let m = self.matrix();
        let mut segs = arc_segs(l + rx, t + ry, rx, ry, 180.0, 90.0, true, &m);
        segs.extend(arc_segs(r - rx, t + ry, rx, ry, 270.0, 90.0, false, &m));
        segs.extend(arc_segs(r - rx, b - ry, rx, ry, 0.0, 90.0, false, &m));
        segs.extend(arc_segs(l + rx, b - ry, rx, ry, 90.0, 90.0, false, &m));
        segs.push(Seg::Z);
        self.push(segs, true);
    }

    /// `ARC`/`CHORD`/`PIE`: counter-clockwise from the start radial to the end radial (GDI default direction).
    fn arc(&mut self, bx: [f64; 4], start: Pt, end: Pt, kind: ArcKind) {
        let (l, t, r, b) = (
            bx[0].min(bx[2]),
            bx[1].min(bx[3]),
            bx[0].max(bx[2]),
            bx[1].max(bx[3]),
        );
        let (cx, cy) = ((l + r) / 2.0, (t + b) / 2.0);
        let (rx, ry) = ((r - l) / 2.0, (b - t) / 2.0);
        if rx < 1e-9 || ry < 1e-9 {
            return;
        }
        let ang = |p: Pt| ((p.y - cy) / ry).atan2((p.x - cx) / rx).to_degrees();
        let a0 = ang(start);
        let mut a1 = ang(end);
        // counter-clockwise on a y-down page = decreasing angle
        while a1 >= a0 {
            a1 -= 360.0;
        }
        let m = self.matrix();
        let mut segs = arc_segs(cx, cy, rx, ry, a0, a1 - a0, true, &m);
        match kind {
            ArcKind::Arc => self.push(segs, false),
            ArcKind::Chord => {
                segs.push(Seg::Z);
                self.push(segs, true);
            }
            ArcKind::Pie => {
                segs.push(Seg::L(m.apply(Pt::new(cx, cy))));
                segs.push(Seg::Z);
                self.push(segs, true);
            }
        }
    }

    fn text(&mut self, at: Pt, text: &str) {
        let text: String = text.chars().filter(|c| !c.is_control()).collect();
        if text.trim().is_empty() {
            return;
        }
        let m = self.matrix();
        let size = (self.st.font.height.abs() * m.mean_scale()).max(0.5);
        let p = m.apply(at);
        let align = self.st.text_align;
        let anchor = match align & 0x06 {
            6 => "middle",
            2 => "end",
            _ => "start",
        };
        let rotate = -self.st.font.escapement / 10.0;
        let (sin, cos) = rotate.to_radians().sin_cos();
        // TA_BASELINE = 24, TA_BOTTOM = 8, TA_TOP = 0: shift to the baseline along the text's own up direction.
        let down = match align & 0x18 {
            24 => 0.0,
            8 => -size * 0.2,
            _ => size * 0.8,
        };
        let base = Pt::new(p.x - sin * down, p.y + cos * down);
        self.vectors += 1;
        self.elems.push(Elem::Text {
            at: base,
            size,
            text,
            color: self.st.text_color.clone(),
            bold: self.st.font.bold,
            italic: self.st.font.italic,
            anchor,
            rotate,
            family: self.st.font.family.clone(),
        });
    }

    fn bitmap(&mut self, dest: [f64; 4], png: Vec<u8>) {
        let m = self.matrix();
        let p0 = m.apply(Pt::new(dest[0], dest[1]));
        let p1 = m.apply(Pt::new(dest[0] + dest[2], dest[1] + dest[3]));
        let (x, y) = (p0.x.min(p1.x), p0.y.min(p1.y));
        let (w, h) = ((p1.x - p0.x).abs(), (p1.y - p0.y).abs());
        if w < 1e-9 || h < 1e-9 {
            return;
        }
        self.bitmaps += 1;
        self.elems.push(Elem::Image {
            x,
            y,
            w,
            h,
            href: png_href(&png),
        });
    }

    fn select(&mut self, ih: u32, stock_base: u32) {
        if ih & stock_base != 0 {
            match ih & !stock_base {
                0 => self.st.brush = Some("#ffffff".into()),
                1 => self.st.brush = Some("#c0c0c0".into()),
                2 => self.st.brush = Some("#808080".into()),
                3 => self.st.brush = Some("#404040".into()),
                4 => self.st.brush = Some("#000000".into()),
                5 => self.st.brush = None,
                6 => self.st.pen = Some((0, 0.0, "#ffffff".into())),
                7 => self.st.pen = Some((0, 0.0, "#000000".into())),
                8 => self.st.pen = None,
                10..=17 => self.st.font = Font::default(),
                _ => {}
            }
            return;
        }
        match self.objects.get(&ih) {
            Some(Obj::Pen { style, width, color }) => {
                self.st.pen = (style & 0x0F != 5).then(|| (*style, *width, color.clone()));
            }
            Some(Obj::Brush { style, color }) => {
                // BS_NULL = 1; hatched/pattern brushes are approximated by their colour.
                self.st.brush = (*style != 1).then(|| color.clone());
                if *style >= 2 {
                    self.partial = true;
                }
            }
            Some(Obj::Font(f)) => self.st.font = f.clone(),
            Some(Obj::Other) | None => {}
        }
    }

    fn save(&mut self) {
        if self.saved.len() < 256 {
            self.saved.push(self.st.clone());
        }
    }

    fn restore(&mut self, rel: i32) {
        // A corrupt file can ask for 2^31 levels: never loop past what was saved.
        let n = if rel < 0 { rel.unsigned_abs() as usize } else { 1 }.min(self.saved.len());
        if n > 0 {
            let keep = self.saved.len() - n;
            if let Some(s) = self.saved.drain(keep..).next() {
                self.st = s;
            }
        }
    }

    fn finish(self, view: Option<BBox>, size_mm: Option<(f64, f64)>) -> Result<Converted, MetafileError> {
        if self.elems.is_empty() {
            return Err(MetafileError::Unsupported);
        }
        let drawn = bbox(&self.elems).ok_or(MetafileError::Unsupported)?;
        // Nothing but one bitmap (possibly over a white background): hand back the bitmap itself.
        if self.bitmaps == 1
            && self.elems.iter().all(|e| match e {
                Elem::Image { .. } => true,
                Elem::Path { stroke, fill, .. } => {
                    stroke.is_none() && fill.as_deref().is_none_or(|f| f == "#ffffff")
                }
                Elem::Text { .. } => false,
            })
            && let Some(Elem::Image { href, .. }) =
                self.elems.iter().find(|e| matches!(e, Elem::Image { .. }))
            && let Some(b64) = href.strip_prefix("data:image/png;base64,")
            && let Ok(png) = base64::engine::general_purpose::STANDARD.decode(b64)
        {
            return Ok(Converted::Png {
                png,
                width_mm: size_mm.map(|s| s.0),
            });
        }
        let view = view
            .filter(|v| v.width() > 1e-6 && v.height() > 1e-6)
            .unwrap_or(drawn);
        let min_stroke = (view.width().max(view.height()) / 900.0).max(1e-6);
        let size = size_mm.or_else(|| {
            // No physical size: 96 dpi device pixels.
            Some((view.width() * 25.4 / 96.0, view.height() * 25.4 / 96.0))
        });
        let svg = write_svg(&self.elems, view, size, min_stroke);
        Ok(Converted::Svg {
            svg,
            width_mm: size_mm.map(|s| s.0),
            partial: self.partial,
        })
    }
}

#[derive(Clone, Copy)]
enum ArcKind {
    Arc,
    Chord,
    Pie,
}

// ------------------------------------------------------------------ EMF

fn emf(b: &[u8]) -> Result<Converted, MetafileError> {
    let rect = |o: usize| -> Option<[f64; 4]> {
        Some([
            f64::from(i32_at(b, o)?),
            f64::from(i32_at(b, o + 4)?),
            f64::from(i32_at(b, o + 8)?),
            f64::from(i32_at(b, o + 12)?),
        ])
    };
    let frame = rect(24).ok_or(MetafileError::Unsupported)?;
    let dev = (
        f64::from(i32_at(b, 72).unwrap_or(1)),
        f64::from(i32_at(b, 76).unwrap_or(1)),
    );
    let mm = (
        f64::from(i32_at(b, 80).unwrap_or(1)),
        f64::from(i32_at(b, 84).unwrap_or(1)),
    );
    let dev_per_mm = if dev.0 > 0.0 && dev.1 > 0.0 && mm.0 > 0.0 && mm.1 > 0.0 {
        Pt::new(dev.0 / mm.0, dev.1 / mm.1)
    } else {
        Pt::new(96.0 / 25.4, 96.0 / 25.4)
    };
    let mut c = Canvas::new(dev_per_mm);
    // The frame (0.01 mm) in device units is the picture Word shows.
    let view = BBox {
        x0: frame[0] / 100.0 * dev_per_mm.x,
        y0: frame[1] / 100.0 * dev_per_mm.y,
        x1: frame[2] / 100.0 * dev_per_mm.x,
        y1: frame[3] / 100.0 * dev_per_mm.y,
    };
    let size_mm = ((frame[2] - frame[0]) / 100.0, (frame[3] - frame[1]) / 100.0);
    let size_mm = (size_mm.0 > 0.5 && size_mm.1 > 0.5).then_some(size_mm);
    let mut emf_plus = false;
    let mut off = 0usize;
    let mut count = 0;
    while off + 8 <= b.len() && count < MAX_RECORDS {
        count += 1;
        let ty = u32_at(b, off).ok_or(MetafileError::Unsupported)?;
        let size = u32_at(b, off + 4).ok_or(MetafileError::Unsupported)? as usize;
        if size < 8 || off + size > b.len() {
            break;
        }
        let r = &b[off..off + size];
        if ty == 14 {
            break;
        }
        emf_record(&mut c, ty, r, &mut emf_plus);
        off += size;
    }
    if c.elems.is_empty() && emf_plus {
        return Err(MetafileError::Unsupported);
    }
    c.finish(Some(view), size_mm)
}

fn pts32(r: &[u8], at: usize, n: usize) -> Vec<Pt> {
    (0..n)
        .map_while(|i| {
            Some(Pt::new(
                f64::from(i32_at(r, at + i * 8)?),
                f64::from(i32_at(r, at + i * 8 + 4)?),
            ))
        })
        .collect()
}

fn pts16(r: &[u8], at: usize, n: usize) -> Vec<Pt> {
    (0..n)
        .map_while(|i| {
            Some(Pt::new(
                f64::from(i16_at(r, at + i * 4)?),
                f64::from(i16_at(r, at + i * 4 + 2)?),
            ))
        })
        .collect()
}

fn utf16_at(r: &[u8], at: usize, n: usize) -> String {
    let units: Vec<u16> = (0..n).map_while(|i| u16_at(r, at + i * 2)).collect();
    String::from_utf16_lossy(&units)
}

fn xform(r: &[u8], o: usize) -> Option<Matrix> {
    Some(Matrix {
        a: f32_at(r, o)?,
        b: f32_at(r, o + 4)?,
        c: f32_at(r, o + 8)?,
        d: f32_at(r, o + 12)?,
        e: f32_at(r, o + 16)?,
        f: f32_at(r, o + 20)?,
    })
}

#[allow(clippy::too_many_lines)]
fn emf_record(c: &mut Canvas, ty: u32, r: &[u8], emf_plus: &mut bool) {
    let i = |o: usize| f64::from(i32_at(r, o).unwrap_or(0));
    let u = |o: usize| u32_at(r, o).unwrap_or(0);
    match ty {
        // SETWINDOWEXTEX, SETWINDOWORGEX, SETVIEWPORTEXTEX, SETVIEWPORTORGEX
        9 => c.st.win_ext = Pt::new(i(8), i(12)),
        10 => c.st.win_org = Pt::new(i(8), i(12)),
        11 => c.st.vp_ext = Pt::new(i(8), i(12)),
        12 => c.st.vp_org = Pt::new(i(8), i(12)),
        // SETMAPMODE
        17 => {
            c.st.map_mode = match u(8) {
                2 => MapMode::Metric { units_per_mm: 10.0 },
                3 => MapMode::Metric { units_per_mm: 100.0 },
                4 => MapMode::Metric {
                    units_per_mm: 100.0 / 25.4,
                },
                5 => MapMode::Metric {
                    units_per_mm: 1000.0 / 25.4,
                },
                6 => MapMode::Metric {
                    units_per_mm: 1440.0 / 25.4,
                },
                7 => MapMode::Iso,
                8 => MapMode::Aniso,
                _ => MapMode::Text,
            };
        }
        19 => c.st.even_odd = u(8) != 2,
        22 => c.st.text_align = u(8),
        24 => c.st.text_color = colorref(u(8)),
        27 => c.move_to(Pt::new(i(8), i(12))),
        // SAVEDC, RESTOREDC
        33 => c.save(),
        34 => c.restore(i32_at(r, 8).unwrap_or(-1)),
        35 => {
            if let Some(m) = xform(r, 8) {
                c.st.world = m;
            }
        }
        36 => {
            let m = xform(r, 8).unwrap_or(Matrix::IDENTITY);
            match u(32) {
                1 => c.st.world = Matrix::IDENTITY,
                // MWT_LEFTMULTIPLY: the new transform applies first.
                2 => c.st.world = c.st.world.then_after(&m),
                3 => c.st.world = m.then_after(&c.st.world),
                4 => c.st.world = m,
                _ => {}
            }
        }
        37 => c.select(u(8), 0x8000_0000),
        38 => {
            let color = colorref(u(24));
            c.objects.insert(
                u(8),
                Obj::Pen {
                    style: u(12),
                    width: i(16).abs(),
                    color,
                },
            );
        }
        39 => {
            c.objects.insert(
                u(8),
                Obj::Brush {
                    style: u(12),
                    color: colorref(u(16)),
                },
            );
        }
        40 => {
            c.objects.remove(&u(8));
        }
        42 => c.ellipse(i(8), i(12), i(16), i(20)),
        43 => c.rect(i(8), i(12), i(16), i(20)),
        44 => c.round_rect(i(8), i(12), i(16), i(20), i(24), i(28)),
        45 | 46 | 47 | 55 => {
            let kind = match ty {
                46 => ArcKind::Chord,
                47 => ArcKind::Pie,
                _ => ArcKind::Arc,
            };
            c.arc(
                [i(8), i(12), i(16), i(20)],
                Pt::new(i(24), i(28)),
                Pt::new(i(32), i(36)),
                kind,
            );
        }
        54 => c.line_to(Pt::new(i(8), i(12))),
        // POLYBEZIER, POLYGON, POLYLINE, POLYBEZIERTO, POLYLINETO (32-bit points)
        2..=6 => {
            let n = u(24) as usize;
            let pts = pts32(r, 28, n);
            match ty {
                2 => c.bezier(&pts, false),
                3 => c.poly(&pts, true),
                4 => c.poly(&pts, false),
                5 => c.bezier(&pts, true),
                _ => c.poly_to(&pts),
            }
        }
        // 16-bit point variants
        85..=89 => {
            let n = u(24) as usize;
            let pts = pts16(r, 28, n);
            match ty {
                85 => c.bezier(&pts, false),
                86 => c.poly(&pts, true),
                87 => c.poly(&pts, false),
                88 => c.bezier(&pts, true),
                _ => c.poly_to(&pts),
            }
        }
        // POLYPOLYLINE, POLYPOLYGON (32-bit), and 16-bit
        7 | 8 | 90 | 91 => {
            let polys = u(24) as usize;
            let total = u(28) as usize;
            if polys > 100_000 || total > 1_000_000 {
                c.partial = true;
                return;
            }
            let counts: Vec<usize> = (0..polys).map(|k| u(32 + k * 4) as usize).collect();
            let at = 32 + polys * 4;
            let pts = if ty <= 8 {
                pts32(r, at, total)
            } else {
                pts16(r, at, total)
            };
            let closed = ty == 8 || ty == 91;
            let mut start = 0;
            if closed && c.path.is_none() {
                // one compound shape, so holes stay holes
                let m = c.matrix();
                let mut segs = Vec::new();
                for n in counts {
                    let Some(chunk) = pts.get(start..start + n) else {
                        break;
                    };
                    if let Some((f, rest)) = chunk.split_first() {
                        segs.push(Seg::M(m.apply(*f)));
                        segs.extend(rest.iter().map(|p| Seg::L(m.apply(*p))));
                        segs.push(Seg::Z);
                    }
                    start += n;
                }
                c.push(segs, true);
            } else {
                for n in counts {
                    let Some(chunk) = pts.get(start..start + n) else {
                        break;
                    };
                    c.poly(chunk, closed);
                    start += n;
                }
            }
        }
        // BEGINPATH, ENDPATH, CLOSEFIGURE, FILLPATH, STROKEANDFILLPATH, STROKEPATH, SELECTCLIPPATH, ABORTPATH
        59 => c.path = Some(Vec::new()),
        60 => c.finished_path = c.path.take(),
        61 => {
            if let Some(p) = c.path.as_mut() {
                p.push(Seg::Z);
            }
        }
        62..=64 => {
            if let Some(segs) = c.finished_path.take().or_else(|| c.path.take()) {
                let fill = if ty == 64 { None } else { c.st.brush.clone() };
                let stroke = if ty == 62 { None } else { c.stroke() };
                if (fill.is_some() || stroke.is_some()) && segs.len() > 1 {
                    c.vectors += 1;
                    c.elems.push(Elem::Path {
                        segs,
                        stroke,
                        fill,
                        even_odd: c.st.even_odd,
                    });
                }
            }
        }
        65 | 66 => {}
        67 | 68 => {
            c.path = None;
            c.finished_path = None;
        }
        // GDICOMMENT: EMF+ records live here (`EMF+` signature); dual EMFs repeat everything as GDI records.
        70 => {
            if r.get(12..16) == Some(b"EMF+") {
                *emf_plus = true;
            }
        }
        // BITBLT, STRETCHBLT, SETDIBITSTODEVICE, STRETCHDIBITS
        76 | 77 | 80 | 81 => emf_bitmap(c, ty, r),
        82 => {
            let height = i(12);
            let face = utf16_at(r, 40, 32);
            let face = face.trim_end_matches('\0').trim().to_string();
            c.objects.insert(
                u(8),
                Obj::Font(Font {
                    height: if height > 0.0 { height * 0.85 } else { -height },
                    escapement: i(20),
                    bold: i(28) >= 600.0,
                    italic: r.get(32).is_some_and(|v| *v != 0),
                    family: (!face.is_empty()).then_some(face),
                    charset: r.get(35).copied().unwrap_or(0),
                }),
            );
        }
        // EXTTEXTOUTA, EXTTEXTOUTW
        83 | 84 => {
            let at = Pt::new(i(36), i(40));
            let n = (u(44) as usize).min(8192);
            let off = u(48) as usize;
            let text = if ty == 84 {
                utf16_at(r, off, n)
            } else {
                let bytes = r.get(off..off + n).unwrap_or_default();
                ansi(bytes, c.st.font.charset)
            };
            let options = u(52);
            // ETO_GLYPH_INDEX: glyph ids, not characters
            if options & 0x10 != 0 {
                c.partial = true;
                return;
            }
            let at = if c.st.text_align & 1 != 0 { c.st.cur } else { at };
            c.text(at, &text);
        }
        95 => {
            let style = u(28);
            let width = i(32).abs();
            c.objects.insert(
                u(8),
                Obj::Pen {
                    style,
                    width,
                    color: colorref(u(40)),
                },
            );
        }
        // other object creators keep their handle slot
        48..=51 | 93 | 94 => {
            c.objects.insert(u(8), Obj::Other);
        }
        // visible records we do not interpret
        41 | 53 | 56 | 71..=74 | 78 | 79 | 92 | 96 | 97 => c.partial = true,
        _ => {}
    }
}

fn emf_bitmap(c: &mut Canvas, ty: u32, r: &[u8]) {
    let i = |o: usize| f64::from(i32_at(r, o).unwrap_or(0));
    let u = |o: usize| u32_at(r, o).unwrap_or(0) as usize;
    // (dest x, y, w, h), (offBmi, cbBmi, offBits, cbBits), source (x, y, w, h)
    let (dest, bmi, src) = match ty {
        76 | 77 => {
            let dest = [i(24), i(28), i(32), i(36)];
            let src_wh = if ty == 77 {
                (i(100), i(104))
            } else {
                (i(32), i(36))
            };
            (
                dest,
                (u(84), u(88), u(92), u(96)),
                [i(44), i(48), src_wh.0, src_wh.1],
            )
        }
        80 => (
            [i(24), i(28), i(40), i(44)],
            (u(48), u(52), u(56), u(60)),
            [i(32), i(36), i(40), i(44)],
        ),
        _ => (
            [i(24), i(28), i(72), i(76)],
            (u(48), u(52), u(56), u(60)),
            [i(32), i(36), i(40), i(44)],
        ),
    };
    let (off_bmi, cb_bmi, off_bits, cb_bits) = bmi;
    if cb_bmi == 0 || cb_bits == 0 {
        // A blit without a bitmap paints with the brush (PATCOPY) or white/black.
        let rop = u32_at(r, 40).unwrap_or(0);
        let fill = match rop {
            0x00FF_0062 => Some("#ffffff".to_string()),
            0x0000_0042 => Some("#000000".to_string()),
            0x00F0_0021 => c.st.brush.clone(),
            _ => None,
        };
        if let Some(f) = fill
            && (76..=77).contains(&ty)
        {
            let m = c.matrix();
            let segs = rect_segs(dest[0], dest[1], dest[0] + dest[2], dest[1] + dest[3], &m);
            c.elems.push(Elem::Path {
                segs,
                stroke: None,
                fill: Some(f),
                even_odd: false,
            });
        }
        return;
    }
    let (Some(info), Some(bits)) = (
        r.get(off_bmi..off_bmi + cb_bmi),
        r.get(off_bits..off_bits + cb_bits),
    ) else {
        c.partial = true;
        return;
    };
    let mut dib = info.to_vec();
    dib.extend_from_slice(bits);
    let Some(png) = dib_to_png(&dib, Some(cb_bmi)).map(|p| crop_png(p, src)) else {
        c.partial = true;
        return;
    };
    c.bitmap(dest, png);
}

/// Crops a decoded bitmap to the source rectangle of a blit (DIB rows count from the bottom).
fn crop_png(png: Vec<u8>, src: [f64; 4]) -> Vec<u8> {
    let Ok(img) = image::load_from_memory_with_format(&png, image::ImageFormat::Png) else {
        return png;
    };
    let (w, h) = (f64::from(img.width()), f64::from(img.height()));
    let (sx, sy, sw, sh) = (src[0], src[1], src[2].abs(), src[3].abs());
    if sw < 1.0 || sh < 1.0 || (sx <= 0.0 && sy <= 0.0 && sw >= w && sh >= h) {
        return png;
    }
    if sx < 0.0 || sy < 0.0 || sx + sw > w || sy + sh > h {
        return png;
    }
    // Truncation is fine: these are pixel indices inside the bitmap.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let cropped = img.crop_imm(sx as u32, (h - sy - sh).max(0.0) as u32, sw as u32, sh as u32);
    encode_png(&cropped).unwrap_or(png)
}

// ------------------------------------------------------------------ WMF

#[allow(clippy::too_many_lines)]
fn wmf(b: &[u8]) -> Result<Converted, MetafileError> {
    let mut off = 0usize;
    let mut view: Option<BBox> = None;
    let mut size_mm = None;
    if b.starts_with(&[0xD7, 0xCD, 0xC6, 0x9A]) {
        let l = f64::from(i16_at(b, 6).ok_or(MetafileError::Unsupported)?);
        let t = f64::from(i16_at(b, 8).ok_or(MetafileError::Unsupported)?);
        let r = f64::from(i16_at(b, 10).ok_or(MetafileError::Unsupported)?);
        let bt = f64::from(i16_at(b, 12).ok_or(MetafileError::Unsupported)?);
        let inch = f64::from(u16_at(b, 14).unwrap_or(1440).max(1));
        view = Some(BBox {
            x0: l.min(r),
            y0: t.min(bt),
            x1: l.max(r),
            y1: t.max(bt),
        });
        size_mm = Some(((r - l).abs() / inch * 25.4, (bt - t).abs() / inch * 25.4));
        off = 22;
    }
    let header_words = usize::from(u16_at(b, off + 2).ok_or(MetafileError::Unsupported)?);
    off += header_words.max(9) * 2;
    // WMF coordinates are drawn in logical units; the window org/ext (or the placeable box) is the view.
    let mut c = Canvas::new(Pt::new(1.0, 1.0));
    let mut slots: Vec<Option<Obj>> = Vec::new();
    let mut window: (Option<Pt>, Option<Pt>) = (None, None);
    let mut count = 0;
    while off + 6 <= b.len() && count < MAX_RECORDS {
        count += 1;
        let words = u32_at(b, off).ok_or(MetafileError::Unsupported)? as usize;
        let func = u16_at(b, off + 4).ok_or(MetafileError::Unsupported)?;
        let size = words.saturating_mul(2);
        if func == 0 || size < 6 || off + size > b.len() {
            break;
        }
        let r = &b[off..off + size];
        let s = |k: usize| f64::from(i16_at(r, 6 + k * 2).unwrap_or(0));
        let w = |k: usize| u16_at(r, 6 + k * 2).unwrap_or(0);
        let alloc = |obj: Obj, slots: &mut Vec<Option<Obj>>| {
            if let Some(free) = slots.iter().position(Option::is_none) {
                slots[free] = Some(obj);
            } else {
                slots.push(Some(obj));
            }
        };
        match func {
            0x0103 => {
                c.st.map_mode = match w(0) {
                    7 => MapMode::Iso,
                    8 => MapMode::Aniso,
                    _ => MapMode::Text,
                };
            }
            // Window/viewport: kept as the view box; drawing stays in logical units.
            0x020B => window.0 = Some(Pt::new(s(1), s(0))),
            0x020C => window.1 = Some(Pt::new(s(1), s(0))),
            0x0106 => c.st.even_odd = w(0) != 2,
            0x012E => c.st.text_align = u32::from(w(0)),
            0x0209 => c.st.text_color = colorref(u32_at(r, 6).unwrap_or(0)),
            0x001E => c.save(),
            0x0127 => c.restore(i32::from(i16_at(r, 6).unwrap_or(-1))),
            0x0214 => c.move_to(Pt::new(s(1), s(0))),
            0x0213 => c.line_to(Pt::new(s(1), s(0))),
            0x041B => c.rect(s(3), s(2), s(1), s(0)),
            0x0418 => c.ellipse(s(3), s(2), s(1), s(0)),
            0x061C => c.round_rect(s(5), s(4), s(3), s(2), s(1), s(0)),
            0x0817 | 0x081A | 0x0830 => {
                let kind = match func {
                    0x081A => ArcKind::Pie,
                    0x0830 => ArcKind::Chord,
                    _ => ArcKind::Arc,
                };
                c.arc(
                    [s(7), s(6), s(5), s(4)],
                    Pt::new(s(3), s(2)),
                    Pt::new(s(1), s(0)),
                    kind,
                );
            }
            0x0324 | 0x0325 => {
                let n = usize::from(w(0));
                let pts = pts16(r, 8, n);
                c.poly(&pts, func == 0x0324);
            }
            0x0538 => {
                let polys = usize::from(w(0));
                let counts: Vec<usize> = (0..polys).map(|k| usize::from(w(1 + k))).collect();
                let mut at = 8 + polys * 2;
                let m = c.matrix();
                let mut segs = Vec::new();
                for n in counts {
                    let pts = pts16(r, at, n);
                    if let Some((f, rest)) = pts.split_first() {
                        segs.push(Seg::M(m.apply(*f)));
                        segs.extend(rest.iter().map(|p| Seg::L(m.apply(*p))));
                        segs.push(Seg::Z);
                    }
                    at += n * 4;
                }
                c.push(segs, true);
            }
            0x02FA => {
                let style = u32::from(w(0));
                let width = s(1).abs();
                let color = colorref(u32_at(r, 12).unwrap_or(0));
                alloc(Obj::Pen { style, width, color }, &mut slots);
            }
            0x02FC => {
                let style = u32::from(w(0));
                let color = colorref(u32_at(r, 8).unwrap_or(0));
                alloc(Obj::Brush { style, color }, &mut slots);
            }
            0x02FB => {
                let height = s(0);
                let face_bytes = r.get(6 + 18..(6 + 18 + 32).min(r.len())).unwrap_or_default();
                let face_end = face_bytes
                    .iter()
                    .position(|b| *b == 0)
                    .unwrap_or(face_bytes.len());
                let face = String::from_utf8_lossy(&face_bytes[..face_end])
                    .trim()
                    .to_string();
                alloc(
                    Obj::Font(Font {
                        height: if height > 0.0 { height * 0.85 } else { -height },
                        escapement: s(2),
                        bold: s(4) >= 600.0,
                        italic: r.get(16).is_some_and(|v| *v != 0),
                        family: (!face.is_empty()).then_some(face),
                        charset: r.get(19).copied().unwrap_or(0),
                    }),
                    &mut slots,
                );
            }
            0x00F7 | 0x01F9 | 0x0142 | 0x06FF => alloc(Obj::Other, &mut slots),
            0x012D => {
                let idx = usize::from(w(0));
                if let Some(Some(obj)) = slots.get(idx) {
                    let key = 0x1000_0000;
                    c.objects.insert(key, obj.clone());
                    c.select(key, 0x8000_0000);
                }
            }
            0x01F0 => {
                if let Some(slot) = slots.get_mut(usize::from(w(0))) {
                    *slot = None;
                }
            }
            0x0521 => {
                let n = usize::from(w(0));
                let text = ansi(r.get(8..8 + n).unwrap_or_default(), c.st.font.charset);
                let at = 8 + n.div_ceil(2) * 2;
                let y = f64::from(i16_at(r, at).unwrap_or(0));
                let x = f64::from(i16_at(r, at + 2).unwrap_or(0));
                c.text(Pt::new(x, y), &text);
            }
            0x0A32 => {
                let (y, x) = (s(0), s(1));
                let n = usize::from(w(2));
                let opts = w(3);
                let at = if opts & 0x0006 != 0 { 14 + 8 } else { 14 };
                let text = ansi(r.get(at..at + n).unwrap_or_default(), c.st.font.charset);
                let p = if c.st.text_align & 1 != 0 {
                    c.st.cur
                } else {
                    Pt::new(x, y)
                };
                c.text(p, &text);
            }
            // STRETCHDIB, DIBSTRETCHBLT, DIBBITBLT, SETDIBTODEV
            0x0F43 => {
                let dest = [s(10), s(9), s(8), s(7)];
                if let Some(png) = r.get(28..).and_then(|d| dib_to_png(d, None)) {
                    c.bitmap(dest, png);
                } else {
                    c.partial = true;
                }
            }
            0x0B41 | 0x0940 => {
                // With a bitmap: rop(2 words), srcH, srcW, ySrc, xSrc, [destH, destW (stretch only)], yDest, xDest, DIB.
                let stretch = func == 0x0B41;
                let words_before = if stretch { 10 } else { 8 };
                let dest = if stretch {
                    [s(9), s(8), s(7), s(6)]
                } else {
                    [s(7), s(6), s(3), s(2)]
                };
                let dib_at = 6 + words_before * 2;
                let has_bitmap = size > dib_at + 40;
                if has_bitmap && let Some(png) = r.get(dib_at..).and_then(|d| dib_to_png(d, None)) {
                    c.bitmap(dest, png);
                } else if has_bitmap {
                    c.partial = true;
                }
            }
            0x0D33 => {
                let dest = [s(8), s(7), s(6), s(5)];
                if let Some(png) = r.get(24..).and_then(|d| dib_to_png(d, None)) {
                    c.bitmap(dest, png);
                } else {
                    c.partial = true;
                }
            }
            // visible records we do not interpret: FLOODFILL, EXTFLOODFILL, FILLREGION, FRAMEREGION, PAINTREGION,
            // INVERTREGION, PATBLT, SETPIXEL, BITBLT/STRETCHBLT (old bitmaps)
            0x0419 | 0x0548 | 0x0228 | 0x0429 | 0x012B | 0x012A | 0x061D | 0x041F | 0x0922 | 0x0B23 => {
                c.partial = true;
            }
            _ => {}
        }
        off += size;
    }
    if view.is_none()
        && let (Some(org), Some(ext)) = window
    {
        view = Some(BBox {
            x0: org.x.min(org.x + ext.x),
            y0: org.y.min(org.y + ext.y),
            x1: org.x.max(org.x + ext.x),
            y1: org.y.max(org.y + ext.y),
        });
    }
    c.finish(view, size_mm.filter(|s: &(f64, f64)| s.0 > 0.5 && s.1 > 0.5))
}

/// 8-bit text of a metafile font: Central European (238) → Windows-1250, everything else → Windows-1252.
fn ansi(bytes: &[u8], charset: u8) -> String {
    const CP1250: &str = "€\u{81}‚\u{83}„…†‡\u{88}‰Š‹ŚŤŽŹ\u{90}‘’“”•–—\u{98}™š›śťžź\u{a0}ˇ˘Ł¤Ą¦§¨©Ş«¬\u{ad}®Ż°±˛ł´µ¶·¸ąş»Ľ˝ľżŔÁÂĂÄĹĆÇČÉĘËĚÍÎĎĐŃŇÓÔŐÖ×ŘŮÚŰÜÝŢßŕáâăäĺćçčéęëěíîďđńňóôőö÷řůúűüýţ˙";
    const CP1252: &str = "€\u{81}‚ƒ„…†‡ˆ‰Š‹Œ\u{8d}Ž\u{8f}\u{90}‘’“”•–—˜™š›œ\u{9d}žŸ";
    bytes
        .iter()
        .take_while(|b| **b != 0)
        .map(|&b| {
            if b < 0x80 {
                char::from(b)
            } else if charset == 238 {
                CP1250.chars().nth(usize::from(b - 0x80)).unwrap_or('?')
            } else if b < 0xA0 {
                CP1252.chars().nth(usize::from(b - 0x80)).unwrap_or('?')
            } else {
                char::from(b)
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cp1250_maps_hungarian_letters() {
        assert_eq!(ansi(&[0xF5, 0xFB, 0xD5, 0xDB, b'a'], 238), "őűŐŰa");
        assert_eq!(ansi(&[0xE9, 0x80], 0), "é€");
        // the whole upper half is mapped (table length)
        assert_eq!(ansi(&[0x80, 0xFF], 238), "€˙");
    }
}
