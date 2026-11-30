//! MTEF decoder for legacy equation objects (ADR-012): Equation Editor 3.0 (`Equation.3`, MTEF v3) and MathType
//! (`Equation.DSMT4`…, MTEF v5). Input is the `Equation Native` stream of the embedded OLE compound file; output
//! is raw LaTeX that the caller normalizes through `hm-math-core`.
//!
//! # Byte layout implemented here (all integers little-endian)
//!
//! **`Equation Native` stream** = `EQNOLEFILEHDR` (28 bytes) + MTEF data:
//! ```text
//! u16 cbHdr (=28) | u32 version | u16 cf | u32 cbObject (MTEF length) | u32 reserved ×4
//! ```
//! **MTEF header**: v3 = 5 bytes `[version=3][platform][product][product version][product subversion]`;
//! v5 = the same 5 bytes (`version=5`) + NUL-terminated application key + 1 byte equation options.
//!
//! **Records.** v3: one tag byte, low nibble = record type, high nibble = options. v5: a type byte; LINE, CHAR,
//! TMPL, PILE, MATRIX, EMBELL and COLOR_DEF / EQN_PREFS have a following options byte. Types: 0 END, 1 LINE,
//! 2 CHAR, 3 TMPL, 4 PILE, 5 MATRIX, 6 EMBELL, 7 RULER, 8 FONT (v3) / FONT_STYLE_DEF (v5), 9 SIZE, 10–14 FULL /
//! SUB / SUB2 / SYM / SUBSYM, v5 only: 15 COLOR, 16 COLOR_DEF, 17 FONT_DEF, 18 EQN_PREFS, 19 ENCODING_DEF,
//! ≥ 100 FUTURE (`u16` length + skipped bytes).
//!
//! | record | layout after the tag (`[nudge]` when option 0x8 is set: 2 bytes, or 2 + 4 when both are 128) |
//! | --- | --- |
//! | LINE | `[nudge][u16 line spacing if 0x4][RULER if 0x2][object list unless 0x1 (null line)]` |
//! | CHAR | `[nudge][typeface+128][u16 char]` v5: + `[u8 font pos if 0x04][u16 font pos if 0x10]`, no char if 0x20; then the embellishment list if v3 0x2 / v5 0x1 |
//! | TMPL | `[nudge][selector][variation (v5: 2 bytes if the first has bit 0x80)][template options][object list]` |
//! | PILE | `[nudge][halign][valign][RULER if 0x2][object list of LINEs]` |
//! | MATRIX | `[nudge][valign][h_just][v_just][rows][cols][row parts: ⌈2(rows+1)/8⌉ bytes][col parts: ⌈2(cols+1)/8⌉][object list, row-major]` |
//! | EMBELL | `[nudge][embellishment]` |
//! | RULER | `[n stops][n × (type u8, offset i16)]` |
//! | FONT (v3) | `[typeface][style][NUL-terminated name]` |
//! | FONT_STYLE_DEF (v5) | `[font def index][style]` |
//! | SIZE | `[101][u16 point size]` or `[100][size][i16 delta]` or `[size][delta]` |
//! | COLOR / COLOR_DEF / FONT_DEF / ENCODING_DEF | `[index]` / `[options][3 or 4 × u16][name if 0x4]` / `[encoding index][name]` / `[name]` |
//! | EQN_PREFS | `[options][count + nibble-coded sizes][count + nibble-coded spaces][count + styles (index, style if index≠0)]` |
//!
//! An object list ends with END. Templates: the list holds one LINE per slot plus extra CHARs (fence characters,
//! the integral sign …), which are ignored — the template selector defines the output.
//!
//! **Template selectors.** v5 (MathType): 0 angle, 1 paren, 2 brace, 3 bracket, 4 bar, 5 double bar, 6 floor,
//! 7 ceiling, 8 white bracket, 9 interval (variation bits: left `(` 0x0 `)` 0x1 `[` 0x2 `]` 0x3, right `(` 0x00
//! `)` 0x10 `[` 0x20 `]` 0x30), 10 root (slots: radicand, index), 11 fraction (numerator, denominator), 12 underbar,
//! 13 overbar, 14 arrow, 15 integral (slots: integrand, lower, upper; variation & 3 = 1/2/3 signs, & 4 = contour),
//! 16 sum, 17 product, 18 coproduct, 19 union, 20 intersection, 21 integral op, 22 sum op, 23 limit (main, lower,
//! upper), 24 horizontal brace (variation 1 = above), 25 horizontal bracket, 26 long division, 27 subscript,
//! 28 superscript, 29 sub+sup (slots: sub, sup — scripts attach to the preceding object), 30 Dirac, 31 vector
//! accent, 32 tilde, 33 hat, 34 arc, 35 status, 36 strike, 37 box. Fences honour variation bits 0x1 (left
//! present) / 0x2 (right present); 0 means both.
//!
//! v3 (Equation Editor 3.0): 0–7 fences as in v5, 8 `[[`, 9 `]]`, 10 `][`, 11 `[)`, 12 `(]`, 13 root, 14 fraction,
//! 15 script (variation 0 superscript, 1 subscript, 2 both; slots sub, sup), 16 underbar, 17 overbar, 18–20
//! arrows, 21–23 single/double/triple integral, 24–26 contour integrals, 27 upper brace, 28 lower brace,
//! 29/30 sum, 31/32 product, 33/34 coproduct, 35/36 union, 37/38 intersection, 39 limit, 40 long division,
//! 41 slash fraction, 42 integral op, 43 sum op, 44 left scripts, 45 Dirac, 46 under arrow, 47 over arrow, 48 arc.
//!
//! **Characters.** Typeface (stored + 128): 1 text, 2 function, 3 variable, 4 lower-case Greek, 5 upper-case Greek,
//! 6 symbol, 7 vector, 8 number, 9–10 user, 11 MT Extra, 12 text (FE), 22 expanding, 23 marker, 24 space.
//! MTEF v5 character codes are Unicode-based MT codes. For v3, Greek/symbol typefaces may carry Symbol-font codes
//! (`p` = π, `0xA3` = ≤ …); codes below 0x100 in those typefaces are mapped through the Symbol font table,
//! everything else is read as Unicode. Runs of function-typeface characters form a function name (`sin`, `tg`),
//! runs of text-typeface characters become `\text{…}`. Embellishments: 2 dot, 3 double dot, 4 triple dot,
//! 5 prime, 6 double prime, 7 back prime, 8 tilde, 9 hat, 10 not, 11 right arrow, 12 left arrow, 13 double arrow,
//! 14/15 harpoons, 16 mid bar, 17 overbar, 18 triple prime.

use super::tex;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum MtefError {
    #[error("equation data truncated")]
    Truncated,
    #[error("unsupported MTEF version {0}")]
    UnsupportedVersion(u8),
    #[error("unknown record type {0}")]
    BadRecord(u8),
    #[error("equation nests too deeply")]
    TooDeep,
    #[error("equation is empty")]
    Empty,
}

const MAX_DEPTH: usize = 64;

/// Decodes an `Equation Native` stream (with its 28-byte OLE header) into raw LaTeX.
pub fn decode_equation_native(stream: &[u8]) -> Result<String, MtefError> {
    if stream.len() < 28 {
        return Err(MtefError::Truncated);
    }
    let cb_hdr = usize::from(u16::from_le_bytes([stream[0], stream[1]]));
    let cb_object = u32::from_le_bytes([stream[8], stream[9], stream[10], stream[11]]) as usize;
    if cb_hdr < 28 || cb_hdr >= stream.len() {
        return Err(MtefError::Truncated);
    }
    let end = cb_hdr.saturating_add(cb_object).min(stream.len());
    let end = if cb_object == 0 { stream.len() } else { end };
    decode_mtef(&stream[cb_hdr..end])
}

/// Decodes bare MTEF data (header + records) into raw LaTeX.
pub fn decode_mtef(data: &[u8]) -> Result<String, MtefError> {
    let mut p = Parser {
        data,
        pos: 0,
        v5: false,
    };
    let version = p.u8()?;
    match version {
        2 | 3 => {
            p.skip(4)?;
        }
        5 => {
            p.v5 = true;
            p.skip(4)?;
            p.cstring()?; // application key, e.g. "DSMT6"
            p.u8()?; // equation options
        }
        v => return Err(MtefError::UnsupportedVersion(v)),
    }
    let objs = p.object_list(0, true)?;
    let mut lines: Vec<String> = Vec::new();
    for o in &objs {
        match o {
            Obj::Line(Some(items)) => lines.push(emit_items(items)),
            Obj::Pile(rows) => lines.push(emit_pile(rows, false)),
            Obj::Line(None) => {}
            other => lines.push(emit_items(std::slice::from_ref(other))),
        }
    }
    let latex = lines
        .into_iter()
        .filter(|l| !l.trim().is_empty())
        .collect::<Vec<_>>()
        .join(" \\\\ ");
    if latex.trim().is_empty() {
        Err(MtefError::Empty)
    } else {
        Ok(latex.trim().to_string())
    }
}

// ------------------------------------------------------------------ object model

#[derive(Debug, Clone, PartialEq)]
enum Obj {
    /// `None` = null line (empty slot).
    Line(Option<Vec<Obj>>),
    Char {
        typeface: u8,
        ch: char,
        embells: Vec<u8>,
    },
    Tmpl {
        kind: Tk,
        slots: Vec<Option<Vec<Obj>>>,
    },
    Pile(Vec<Option<Vec<Obj>>>),
    Matrix {
        cols: usize,
        cells: Vec<Option<Vec<Obj>>>,
    },
}

/// Template kinds (selector tables of v3 and v5 mapped to one vocabulary).
#[derive(Debug, Clone, Copy, PartialEq)]
enum Tk {
    Fence(&'static str, &'static str),
    Root,
    Fract,
    Sub,
    Sup,
    SubSup,
    LeftScripts,
    BigOp(&'static str),
    Lim,
    OverBar,
    UnderBar,
    Vec,
    Hat,
    Tilde,
    OverBrace,
    UnderBrace,
    Arc,
    Other,
}

const TF_TEXT: u8 = 1;
const TF_FUNCTION: u8 = 2;
const TF_LCGREEK: u8 = 4;
const TF_UCGREEK: u8 = 5;
const TF_SYMBOL: u8 = 6;
const TF_VECTOR: u8 = 7;
const TF_MARKER: u8 = 23;
const TF_SPACE: u8 = 24;
const TF_TEXT_FE: u8 = 12;

struct Parser<'a> {
    data: &'a [u8],
    pos: usize,
    v5: bool,
}

impl Parser<'_> {
    fn u8(&mut self) -> Result<u8, MtefError> {
        let b = *self.data.get(self.pos).ok_or(MtefError::Truncated)?;
        self.pos += 1;
        Ok(b)
    }

    fn u16(&mut self) -> Result<u16, MtefError> {
        Ok(u16::from_le_bytes([self.u8()?, self.u8()?]))
    }

    fn skip(&mut self, n: usize) -> Result<(), MtefError> {
        if self.pos + n > self.data.len() {
            return Err(MtefError::Truncated);
        }
        self.pos += n;
        Ok(())
    }

    fn cstring(&mut self) -> Result<(), MtefError> {
        while self.u8()? != 0 {}
        Ok(())
    }

    fn nudge(&mut self) -> Result<(), MtefError> {
        let dx = self.u8()?;
        let dy = self.u8()?;
        if dx == 128 && dy == 128 {
            self.skip(4)?;
        }
        Ok(())
    }

    fn ruler(&mut self) -> Result<(), MtefError> {
        // the RULER record carries its own tag
        let tag = self.u8()?;
        let rtype = if self.v5 { tag } else { tag & 0x0F };
        if rtype != 7 {
            return Err(MtefError::BadRecord(rtype));
        }
        let n = usize::from(self.u8()?);
        self.skip(n * 3)
    }

    fn size_record(&mut self) -> Result<(), MtefError> {
        match self.u8()? {
            101 => self.skip(2),
            100 => self.skip(3),
            _ => self.skip(1),
        }
    }

    /// Nibble-coded dimension array (EQN_PREFS): `count` values, each ending with nibble 0xF.
    fn nibble_array(&mut self) -> Result<(), MtefError> {
        let count = self.u8()?;
        let mut remaining = count;
        let mut high = true;
        let mut byte = 0u8;
        while remaining > 0 {
            let nib = if high {
                byte = self.u8()?;
                byte >> 4
            } else {
                byte & 0x0F
            };
            high = !high;
            if nib == 0x0F {
                remaining -= 1;
            }
        }
        Ok(())
    }

    /// Reads records until END. `top`: definitions (fonts, sizes, prefs) may appear.
    fn object_list(&mut self, depth: usize, top: bool) -> Result<Vec<Obj>, MtefError> {
        if depth > MAX_DEPTH {
            return Err(MtefError::TooDeep);
        }
        let mut out = Vec::new();
        loop {
            if top && self.pos >= self.data.len() {
                break;
            }
            let tag = self.u8()?;
            let (rtype, mut opts) = if self.v5 { (tag, 0) } else { (tag & 0x0F, tag >> 4) };
            if self.v5 && matches!(rtype, 1..=6) {
                opts = self.u8()?;
            }
            match rtype {
                0 => break,
                1 => out.push(Obj::Line(self.line(opts, depth)?)),
                2 => out.push(self.char_rec(opts)?),
                3 => out.push(self.tmpl(opts, depth)?),
                4 => {
                    if opts & 0x8 != 0 {
                        self.nudge()?;
                    }
                    self.skip(2)?; // halign, valign
                    if opts & 0x2 != 0 {
                        self.ruler()?;
                    }
                    let rows = self.object_list(depth + 1, false)?;
                    out.push(Obj::Pile(lines_of(rows)));
                }
                5 => {
                    if opts & 0x8 != 0 {
                        self.nudge()?;
                    }
                    self.skip(3)?; // valign, h_just, v_just
                    let rows = usize::from(self.u8()?);
                    let cols = usize::from(self.u8()?);
                    self.skip((2 * (rows + 1)).div_ceil(8))?;
                    self.skip((2 * (cols + 1)).div_ceil(8))?;
                    let cells = self.object_list(depth + 1, false)?;
                    out.push(Obj::Matrix {
                        cols: cols.max(1),
                        cells: lines_of(cells),
                    });
                }
                6 => {
                    // stray embellishment outside a CHAR: skip
                    if opts & 0x8 != 0 {
                        self.nudge()?;
                    }
                    self.u8()?;
                }
                7 => {
                    let n = usize::from(self.u8()?);
                    self.skip(n * 3)?;
                }
                8 => {
                    if self.v5 {
                        self.skip(2)?;
                    } else {
                        self.skip(2)?;
                        self.cstring()?;
                    }
                }
                9 => self.size_record()?,
                10..=14 => {}
                15 if self.v5 => self.skip(1)?,
                16 if self.v5 => {
                    let o = self.u8()?;
                    self.skip(if o & 0x1 != 0 { 8 } else { 6 })?;
                    if o & 0x4 != 0 {
                        self.cstring()?;
                    }
                }
                17 if self.v5 => {
                    self.u8()?;
                    self.cstring()?;
                }
                18 if self.v5 => {
                    self.u8()?; // options
                    self.nibble_array()?;
                    self.nibble_array()?;
                    let n = self.u8()?;
                    for _ in 0..n {
                        if self.u8()? != 0 {
                            self.u8()?;
                        }
                    }
                }
                19 if self.v5 => self.cstring()?,
                t if self.v5 && t >= 100 => {
                    let len = usize::from(self.u16()?);
                    self.skip(len)?;
                }
                t => return Err(MtefError::BadRecord(t)),
            }
        }
        Ok(out)
    }

    fn line(&mut self, opts: u8, depth: usize) -> Result<Option<Vec<Obj>>, MtefError> {
        if opts & 0x8 != 0 {
            self.nudge()?;
        }
        if opts & 0x4 != 0 {
            self.skip(2)?;
        }
        if opts & 0x2 != 0 {
            self.ruler()?;
        }
        if opts & 0x1 != 0 {
            return Ok(None);
        }
        Ok(Some(self.object_list(depth + 1, false)?))
    }

    fn char_rec(&mut self, opts: u8) -> Result<Obj, MtefError> {
        if opts & 0x8 != 0 {
            self.nudge()?;
        }
        let tf_raw = self.u8()?;
        let typeface = if tf_raw >= 128 { tf_raw - 128 } else { tf_raw };
        let (code, embell_flag) = if self.v5 {
            let mut code: Option<u32> = None;
            if opts & 0x20 == 0 {
                code = Some(u32::from(self.u16()?));
            }
            if opts & 0x04 != 0 {
                let b = self.u8()?;
                code.get_or_insert(u32::from(b));
            }
            if opts & 0x10 != 0 {
                let w = self.u16()?;
                code.get_or_insert(u32::from(w));
            }
            (code.unwrap_or(0x20), opts & 0x01 != 0)
        } else {
            (u32::from(self.u16()?), opts & 0x2 != 0)
        };
        let mut embells = Vec::new();
        if embell_flag {
            loop {
                let tag = self.u8()?;
                let rtype = if self.v5 { tag } else { tag & 0x0F };
                match rtype {
                    0 => break,
                    6 => {
                        let o = if self.v5 { self.u8()? } else { tag >> 4 };
                        if o & 0x8 != 0 {
                            self.nudge()?;
                        }
                        embells.push(self.u8()?);
                    }
                    t => return Err(MtefError::BadRecord(t)),
                }
            }
        }
        let ch = decode_char(typeface, code, self.v5);
        Ok(Obj::Char {
            typeface,
            ch,
            embells,
        })
    }

    fn tmpl(&mut self, opts: u8, depth: usize) -> Result<Obj, MtefError> {
        if opts & 0x8 != 0 {
            self.nudge()?;
        }
        let selector = self.u8()?;
        let mut variation = u16::from(self.u8()?);
        if self.v5 && variation & 0x80 != 0 {
            variation = (variation & 0x7F) | (u16::from(self.u8()?) << 7);
        }
        self.u8()?; // template-specific options
        let objs = self.object_list(depth + 1, false)?;
        let slots: Vec<Option<Vec<Obj>>> = objs
            .into_iter()
            .filter_map(|o| match o {
                Obj::Line(l) => Some(l),
                Obj::Pile(rows) => Some(Some(vec![Obj::Pile(rows)])),
                Obj::Matrix { cols, cells } => Some(Some(vec![Obj::Matrix { cols, cells }])),
                _ => None,
            })
            .collect();
        let kind = if self.v5 {
            template_v5(selector, variation)
        } else {
            template_v3(selector, variation)
        };
        Ok(Obj::Tmpl { kind, slots })
    }
}

fn lines_of(objs: Vec<Obj>) -> Vec<Option<Vec<Obj>>> {
    objs.into_iter()
        .filter_map(|o| match o {
            Obj::Line(l) => Some(l),
            _ => None,
        })
        .collect()
}

fn fence_sides(var: u16, open: &'static str, close: &'static str) -> Tk {
    match var & 0x3 {
        1 => Tk::Fence(open, ""),
        2 => Tk::Fence("", close),
        _ => Tk::Fence(open, close),
    }
}

fn fence(selector: u8, var: u16) -> Option<Tk> {
    Some(match selector {
        0 => fence_sides(var, "⟨", "⟩"),
        1 => fence_sides(var, "(", ")"),
        2 => fence_sides(var, "{", "}"),
        3 => fence_sides(var, "[", "]"),
        4 => fence_sides(var, "|", "|"),
        5 => fence_sides(var, "‖", "‖"),
        6 => fence_sides(var, "⌊", "⌋"),
        7 => fence_sides(var, "⌈", "⌉"),
        _ => return None,
    })
}

fn template_v5(selector: u8, var: u16) -> Tk {
    if let Some(f) = fence(selector, var) {
        return f;
    }
    match selector {
        8 => fence_sides(var, "⟦", "⟧"),
        9 => {
            let side = |bits: u16| match bits {
                0 => "(",
                1 => ")",
                2 => "[",
                _ => "]",
            };
            Tk::Fence(side(var & 0x3), side((var >> 4) & 0x3))
        }
        10 => Tk::Root,
        11 => Tk::Fract,
        12 => Tk::UnderBar,
        13 => Tk::OverBar,
        15 | 21 => Tk::BigOp(integral(var & 0x3, var & 0x4 != 0)),
        16 | 22 => Tk::BigOp("sum"),
        17 => Tk::BigOp("prod"),
        18 => Tk::BigOp("coprod"),
        19 => Tk::BigOp("bigcup"),
        20 => Tk::BigOp("bigcap"),
        23 => Tk::Lim,
        24 => {
            if var & 0x1 != 0 {
                Tk::OverBrace
            } else {
                Tk::UnderBrace
            }
        }
        27 => Tk::Sub,
        28 => Tk::Sup,
        29 => Tk::SubSup,
        31 => Tk::Vec,
        32 => Tk::Tilde,
        33 => Tk::Hat,
        34 => Tk::Arc,
        _ => Tk::Other,
    }
}

fn template_v3(selector: u8, var: u16) -> Tk {
    if let Some(f) = fence(selector, var) {
        return f;
    }
    match selector {
        8 => Tk::Fence("[", "["),
        9 => Tk::Fence("]", "]"),
        10 => Tk::Fence("]", "["),
        11 => Tk::Fence("[", ")"),
        12 => Tk::Fence("(", "]"),
        13 => Tk::Root,
        14 | 41 => Tk::Fract,
        15 => match var {
            0 => Tk::Sup,
            1 => Tk::Sub,
            _ => Tk::SubSup,
        },
        16 => Tk::UnderBar,
        17 => Tk::OverBar,
        21 => Tk::BigOp("int"),
        22 => Tk::BigOp("iint"),
        23 => Tk::BigOp("iiint"),
        24..=26 => Tk::BigOp("oint"),
        27 => Tk::OverBrace,
        28 => Tk::UnderBrace,
        29 | 30 | 43 => Tk::BigOp("sum"),
        31 | 32 => Tk::BigOp("prod"),
        33 | 34 => Tk::BigOp("coprod"),
        35 | 36 => Tk::BigOp("bigcup"),
        37 | 38 => Tk::BigOp("bigcap"),
        39 => Tk::Lim,
        42 => Tk::BigOp("int"),
        44 => Tk::LeftScripts,
        47 => Tk::Vec,
        48 => Tk::Arc,
        _ => Tk::Other,
    }
}

fn integral(count: u16, contour: bool) -> &'static str {
    match (count, contour) {
        (_, true) => "oint",
        (2, _) => "iint",
        (3, _) => "iiint",
        _ => "int",
    }
}

/// Symbol-font code → Unicode (Greek letters and the common math symbols of Equation Editor 3.0).
pub(crate) fn symbol_font(code: u32) -> Option<char> {
    let c = char::from_u32(code)?;
    Some(match c {
        'a' => 'α',
        'b' => 'β',
        'g' => 'γ',
        'd' => 'δ',
        'e' => 'ε',
        'z' => 'ζ',
        'h' => 'η',
        'q' => 'θ',
        'J' => 'ϑ',
        'i' => 'ι',
        'k' => 'κ',
        'l' => 'λ',
        'm' => 'μ',
        'n' => 'ν',
        'x' => 'ξ',
        'o' => 'ο',
        'p' => 'π',
        'v' => 'ϖ',
        'r' => 'ρ',
        's' => 'σ',
        'V' => 'ς',
        't' => 'τ',
        'u' => 'υ',
        'f' => 'φ',
        'j' => 'ϕ',
        'c' => 'χ',
        'y' => 'ψ',
        'w' => 'ω',
        'G' => 'Γ',
        'D' => 'Δ',
        'Q' => 'Θ',
        'L' => 'Λ',
        'X' => 'Ξ',
        'P' => 'Π',
        'S' => 'Σ',
        'U' => 'Υ',
        'F' => 'Φ',
        'Y' => 'Ψ',
        'W' => 'Ω',
        '\u{A3}' => '≤',
        '\u{B3}' => '≥',
        '\u{B4}' => '×',
        '\u{B1}' => '±',
        '\u{B9}' => '≠',
        '\u{D7}' => '⋅',
        '\u{B7}' => '•',
        '\u{A5}' => '∞',
        '\u{B0}' => '°',
        '\u{D6}' => '√',
        '\u{E5}' => '∑',
        '\u{F2}' => '∫',
        '\u{CE}' => '∈',
        '\u{CF}' => '∉',
        '\u{C7}' => '∩',
        '\u{C8}' => '∪',
        '\u{CC}' => '⊂',
        '\u{CD}' => '⊆',
        '\u{C9}' => '⊃',
        '\u{CA}' => '⊇',
        '\u{DE}' => '⇒',
        '\u{DB}' => '⇔',
        '\u{AE}' => '→',
        '\u{AC}' => '←',
        '\u{BB}' => '≈',
        '\u{BA}' => '≡',
        '\u{D0}' => '∠',
        '\u{5E}' => '⊥',
        '\u{A2}' => '′',
        '\u{B2}' => '″',
        '\u{C6}' => '∅',
        '\u{B6}' => '∂',
        '\u{D1}' => '∇',
        '\u{2D}' => '−',
        '\u{B8}' => '÷',
        '\u{BD}' => '|',
        '\u{5C}' => '∴',
        '\u{A6}' => 'ƒ',
        '\u{7E}' => '∼',
        '\u{40}' => '≅',
        _ => return None,
    })
}

fn decode_char(typeface: u8, code: u32, v5: bool) -> char {
    if matches!(typeface, TF_LCGREEK | TF_UCGREEK | TF_SYMBOL)
        && code < 0x100
        && (!v5 || typeface != TF_SYMBOL)
        && let Some(c) = symbol_font(code)
    {
        // v3 Symbol-font codes; also v5 Greek typeface carrying a Latin letter
        if !v5 || char::from_u32(code).is_some_and(|ch| ch.is_ascii_alphabetic()) {
            return c;
        }
    }
    char::from_u32(code).unwrap_or(' ')
}

// ------------------------------------------------------------------ LaTeX emission

fn emit_line(line: &Option<Vec<Obj>>) -> String {
    line.as_deref().map(emit_items).unwrap_or_default()
}

fn slot(slots: &[Option<Vec<Obj>>], i: usize) -> String {
    slots.get(i).map(emit_line).unwrap_or_default().trim().to_string()
}

fn push(out: &mut String, piece: &str) {
    if piece.is_empty() {
        return;
    }
    // `\alpha` followed by a letter needs a separating space
    let ends_cmd = {
        let t = out.trim_end_matches(|c: char| c.is_ascii_alphabetic());
        t.ends_with('\\') && t.len() < out.len()
    };
    if ends_cmd && piece.starts_with(|c: char| c.is_ascii_alphabetic()) {
        out.push(' ');
    }
    out.push_str(piece);
}

fn emit_items(items: &[Obj]) -> String {
    let mut out = String::new();
    let mut i = 0;
    while i < items.len() {
        match &items[i] {
            Obj::Char { typeface, .. }
                if *typeface == TF_FUNCTION || *typeface == TF_TEXT || *typeface == TF_TEXT_FE =>
            {
                let tf = *typeface;
                let mut word = String::new();
                let mut j = i;
                while let Some(Obj::Char {
                    typeface: t,
                    ch,
                    embells,
                }) = items.get(j)
                {
                    let same = *t == tf || (tf != TF_FUNCTION && matches!(*t, TF_TEXT | TF_TEXT_FE));
                    if !same || !embells.is_empty() {
                        break;
                    }
                    word.push(*ch);
                    j += 1;
                }
                if word.is_empty() {
                    // embellished function/text char: treat as a single symbol
                    push(&mut out, &emit_char(&items[i]));
                    i += 1;
                    continue;
                }
                if tf == TF_FUNCTION {
                    let trimmed = word.trim();
                    if trimmed.chars().all(char::is_alphabetic) && !trimmed.is_empty() {
                        push(&mut out, &tex::function_name(trimmed));
                    } else {
                        push(&mut out, &tex::math_text(&word, false));
                    }
                } else {
                    push(&mut out, &format!("\\text{{{}}}", tex::escape_text(&word)));
                }
                i = j;
            }
            Obj::Char { .. } => {
                push(&mut out, &emit_char(&items[i]));
                i += 1;
            }
            Obj::Line(l) => {
                let s = emit_line(l);
                push(&mut out, &s);
                i += 1;
            }
            Obj::Tmpl { kind, slots } => {
                let piece = emit_template(*kind, slots, &mut out);
                push(&mut out, &piece);
                i += 1;
            }
            Obj::Pile(rows) => {
                push(&mut out, &emit_pile(rows, false));
                i += 1;
            }
            Obj::Matrix { cols, cells } => {
                push(&mut out, &emit_matrix(*cols, cells, "matrix"));
                i += 1;
            }
        }
    }
    out
}

fn emit_char(obj: &Obj) -> String {
    let Obj::Char {
        typeface,
        ch,
        embells,
    } = obj
    else {
        return String::new();
    };
    if matches!(*typeface, TF_MARKER) || ('\u{E000}'..='\u{F8FF}').contains(ch) {
        return String::new();
    }
    if *typeface == TF_SPACE {
        return "\\,".into();
    }
    let mut s = tex::math_text(&ch.to_string(), false);
    if *typeface == TF_VECTOR && ch.is_ascii_alphabetic() {
        s = format!("\\mathbf{{{s}}}");
    }
    for e in embells {
        s = match e {
            2 => format!("\\dot{{{s}}}"),
            3 => format!("\\ddot{{{s}}}"),
            4 => format!("\\dddot{{{s}}}"),
            5 => format!("{s}'"),
            6 => format!("{s}''"),
            18 => format!("{s}'''"),
            8 => format!("\\tilde{{{s}}}"),
            9 => format!("\\hat{{{s}}}"),
            10 => format!("\\not{s}"),
            11 | 14 => format!("\\vec{{{s}}}"),
            12 | 15 => format!("\\overleftarrow{{{s}}}"),
            13 => format!("\\overleftrightarrow{{{s}}}"),
            17 => format!("\\bar{{{s}}}"),
            _ => s,
        };
    }
    s
}

fn emit_pile(rows: &[Option<Vec<Obj>>], cases: bool) -> String {
    let body = rows
        .iter()
        .map(|r| emit_line(r).trim().to_string())
        .collect::<Vec<_>>()
        .join(" \\\\ ");
    if rows.len() <= 1 {
        return body;
    }
    if cases {
        format!("\\begin{{cases}}{body}\\end{{cases}}")
    } else {
        format!("\\begin{{aligned}}{body}\\end{{aligned}}")
    }
}

fn emit_matrix(cols: usize, cells: &[Option<Vec<Obj>>], env: &str) -> String {
    let rows: Vec<String> = cells
        .chunks(cols.max(1))
        .map(|row| {
            row.iter()
                .map(|c| emit_line(c).trim().to_string())
                .collect::<Vec<_>>()
                .join(" & ")
        })
        .collect();
    format!("\\begin{{{env}}}{}\\end{{{env}}}", rows.join(" \\\\ "))
}

/// The single pile / matrix inside a slot, if that is all the slot holds.
fn only_structure(line: Option<&Option<Vec<Obj>>>) -> Option<&Obj> {
    match line {
        Some(Some(items)) if items.len() == 1 => match &items[0] {
            o @ (Obj::Pile(_) | Obj::Matrix { .. }) => Some(o),
            _ => None,
        },
        _ => None,
    }
}

/// LaTeX of a template. Script templates attach to what is already in `out`.
fn emit_template(kind: Tk, slots: &[Option<Vec<Obj>>], out: &mut String) -> String {
    match kind {
        Tk::Fence(open, close) => {
            match (only_structure(slots.first()), open, close) {
                (Some(Obj::Pile(rows)), "{", "") if rows.len() > 1 => return emit_pile(rows, true),
                (Some(Obj::Matrix { cols, cells }), o, c) => {
                    let env = match (o, c) {
                        ("(", ")") => Some("pmatrix"),
                        ("[", "]") => Some("bmatrix"),
                        ("|", "|") => Some("vmatrix"),
                        ("{", "}") => Some("Bmatrix"),
                        _ => None,
                    };
                    if let Some(env) = env {
                        return emit_matrix(*cols, cells, env);
                    }
                }
                _ => {}
            }
            format!(
                "\\left{} {} \\right{}",
                tex::delim(open),
                slot(slots, 0),
                tex::delim(close)
            )
        }
        Tk::Root => {
            let index = slot(slots, 1);
            if index.is_empty() {
                format!("\\sqrt{{{}}}", slot(slots, 0))
            } else {
                format!("\\sqrt[{index}]{{{}}}", slot(slots, 0))
            }
        }
        Tk::Fract => format!("\\frac{{{}}}{{{}}}", slot(slots, 0), slot(slots, 1)),
        Tk::Sub | Tk::Sup | Tk::SubSup => {
            let (sub, sup) = if kind == Tk::Sup && slots.len() == 1 {
                (String::new(), slot(slots, 0))
            } else {
                (slot(slots, 0), slot(slots, 1))
            };
            if out.trim().is_empty() {
                out.push_str("{}");
            }
            let mut s = String::new();
            if !sub.is_empty() {
                s.push_str(&format!("_{{{sub}}}"));
            }
            if !sup.is_empty() {
                s.push_str(&format!("^{{{sup}}}"));
            }
            s
        }
        Tk::LeftScripts => format!("{{}}_{{{}}}^{{{}}}", slot(slots, 0), slot(slots, 1)),
        Tk::BigOp(name) => {
            let mut s = format!("\\{name}");
            let lower = slot(slots, 1);
            let upper = slot(slots, 2);
            if !lower.is_empty() {
                s.push_str(&format!("_{{{lower}}}"));
            }
            if !upper.is_empty() {
                s.push_str(&format!("^{{{upper}}}"));
            }
            let body = slot(slots, 0);
            if !body.is_empty() {
                s.push(' ');
                s.push_str(&body);
            }
            s
        }
        Tk::Lim => {
            let main = slot(slots, 0);
            let lower = slot(slots, 1);
            let head = if main.is_empty() || main.contains("lim") {
                "\\lim".to_string()
            } else {
                main
            };
            if lower.is_empty() {
                format!("{head} ")
            } else {
                format!("{head}_{{{lower}}} ")
            }
        }
        Tk::OverBar => format!("\\overline{{{}}}", slot(slots, 0)),
        Tk::UnderBar => format!("\\underline{{{}}}", slot(slots, 0)),
        Tk::Vec => {
            let b = slot(slots, 0);
            if tex::is_wide(&b) {
                format!("\\overrightarrow{{{b}}}")
            } else {
                format!("\\vec{{{b}}}")
            }
        }
        Tk::Hat => format!("\\hat{{{}}}", slot(slots, 0)),
        Tk::Tilde => format!("\\tilde{{{}}}", slot(slots, 0)),
        Tk::OverBrace => format!("\\overbrace{{{}}}", slot(slots, 0)),
        Tk::UnderBrace => format!("\\underbrace{{{}}}", slot(slots, 0)),
        Tk::Arc => format!("\\overset{{\\frown}}{{{}}}", slot(slots, 0)),
        Tk::Other => (0..slots.len())
            .map(|i| slot(slots, i))
            .collect::<Vec<_>>()
            .join(" "),
    }
}

// ------------------------------------------------------------------ test support: byte-stream builders

/// Builders for hand-made MTEF streams (unit tests here and the `.docx` import tests).
#[doc(hidden)]
pub mod build {
    /// Wraps MTEF data in the 28-byte `EQNOLEFILEHDR`.
    pub fn equation_native(mtef: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(28 + mtef.len());
        out.extend_from_slice(&28u16.to_le_bytes());
        out.extend_from_slice(&0x0002_0000u32.to_le_bytes());
        out.extend_from_slice(&0xC1C0u16.to_le_bytes());
        out.extend_from_slice(&(mtef.len() as u32).to_le_bytes());
        out.extend_from_slice(&[0u8; 16]);
        out.extend_from_slice(mtef);
        out
    }

    /// MTEF v3 (Equation Editor 3.0): one tag byte per record.
    pub mod v3 {
        pub const HEADER: [u8; 5] = [3, 1, 1, 3, 0];
        pub const END: u8 = 0x00;
        /// LINE with an object list (close it with `END`).
        pub const LINE: u8 = 0x01;
        /// Null line (empty slot).
        pub const NULL_LINE: u8 = 0x11;

        pub fn ch(typeface: u8, c: char) -> Vec<u8> {
            let mut v = vec![0x02, 128 + typeface];
            v.extend_from_slice(&(c as u16).to_le_bytes());
            v
        }

        /// `variable` letters, `number` digits, `symbol` operators.
        pub fn var(c: char) -> Vec<u8> {
            ch(3, c)
        }
        pub fn num(c: char) -> Vec<u8> {
            ch(8, c)
        }
        pub fn sym(c: char) -> Vec<u8> {
            ch(6, c)
        }

        /// TMPL header (close the subobject list with `END`).
        pub fn tmpl(selector: u8, variation: u8) -> Vec<u8> {
            vec![0x03, selector, variation, 0]
        }

        /// A LINE holding `body`, terminated.
        pub fn line(body: &[u8]) -> Vec<u8> {
            let mut v = vec![LINE];
            v.extend_from_slice(body);
            v.push(END);
            v
        }
    }

    /// MTEF v5 (MathType): type byte + options byte.
    pub mod v5 {
        pub fn header() -> Vec<u8> {
            let mut v = vec![5, 1, 0, 6, 9];
            v.extend_from_slice(b"DSMT6\0");
            v.push(0);
            v
        }
        pub const END: u8 = 0;

        pub fn ch(typeface: u8, c: char) -> Vec<u8> {
            let mut v = vec![2, 0, 128 + typeface];
            v.extend_from_slice(&(c as u16).to_le_bytes());
            v
        }
        pub fn var(c: char) -> Vec<u8> {
            ch(3, c)
        }
        pub fn num(c: char) -> Vec<u8> {
            ch(8, c)
        }
        pub fn func(c: char) -> Vec<u8> {
            ch(2, c)
        }

        pub fn tmpl(selector: u8, variation: u8) -> Vec<u8> {
            vec![3, 0, selector, variation, 0]
        }

        pub fn line(body: &[u8]) -> Vec<u8> {
            let mut v = vec![1, 0];
            v.extend_from_slice(body);
            v.push(END);
            v
        }

        pub fn null_line() -> Vec<u8> {
            vec![1, 1]
        }

        /// FONT_DEF + EQN_PREFS-free definitions MathType writes before the equation.
        pub fn defs() -> Vec<u8> {
            let mut v = vec![19];
            v.extend_from_slice(b"WinAllBasicCodePages\0");
            v.extend_from_slice(&[17, 1]);
            v.extend_from_slice(b"Times New Roman\0");
            v.extend_from_slice(&[8, 1, 0]); // FONT_STYLE_DEF
            v.extend_from_slice(&[10]); // FULL
            v
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::build::*;
    use super::*;

    fn cat(parts: &[&[u8]]) -> Vec<u8> {
        parts.concat()
    }

    fn assert_math(got: &str, expected: &str) {
        assert!(
            hm_math_core::same_math(got, expected),
            "decoded {got:?} (normalized {:?}), expected {expected:?}",
            hm_math_core::normalize(got).latex
        );
    }

    /// v3: `x^2 + 1/2` — LINE[ x, TMPL script(sup)[null, LINE[2]], +, TMPL fraction[LINE[1], LINE[2]] ].
    #[test]
    fn v3_superscript_and_fraction() {
        let sup = cat(&[
            &v3::tmpl(15, 0),
            &[v3::NULL_LINE],
            &v3::line(&v3::num('2')),
            &[v3::END],
        ]);
        let frac = cat(&[
            &v3::tmpl(14, 0),
            &v3::line(&v3::num('1')),
            &v3::line(&v3::num('2')),
            &[v3::END],
        ]);
        let body = cat(&[&v3::var('x'), &sup, &v3::sym('+'), &frac]);
        let mtef = cat(&[&v3::HEADER, &v3::line(&body), &[v3::END]]);
        let latex = decode_equation_native(&equation_native(&mtef)).unwrap();
        assert_math(&latex, "x^{2}+\\frac{1}{2}");
    }

    /// v3: Greek via Symbol-font code (`p` in the lower-case Greek typeface = π), square root, `≤` via Symbol code.
    #[test]
    fn v3_greek_root_and_symbol_font() {
        let root = cat(&[
            &v3::tmpl(13, 0),
            &v3::line(&v3::num('2')),
            &[v3::NULL_LINE],
            &[v3::END],
        ]);
        let body = cat(&[&v3::ch(4, 'p'), &v3::sym('\u{A3}'), &root]);
        let mtef = cat(&[&v3::HEADER, &v3::line(&body), &[v3::END]]);
        let latex = decode_mtef(&mtef).unwrap();
        assert_math(&latex, "\\pi\\le\\sqrt{2}");
    }

    /// v3: nth root index slot, parenthesis fence, sum with limits.
    #[test]
    fn v3_nth_root_fence_and_sum() {
        let root = cat(&[
            &v3::tmpl(13, 1),
            &v3::line(&v3::var('x')),
            &v3::line(&v3::num('3')),
            &[v3::END],
        ]);
        let paren = cat(&[
            &v3::tmpl(1, 0),
            &v3::line(&cat(&[&v3::var('a'), &v3::sym('+'), &v3::var('b')])),
            &v3::sym('('),
            &v3::sym(')'),
            &[v3::END],
        ]);
        let sum = cat(&[
            &v3::tmpl(29, 0),
            &v3::line(&v3::var('k')),
            &v3::line(&cat(&[&v3::var('k'), &v3::sym('='), &v3::num('1')])),
            &v3::line(&v3::var('n')),
            &[v3::END],
        ]);
        let body = cat(&[&root, &v3::sym('+'), &paren, &v3::sym('+'), &sum]);
        let mtef = cat(&[&v3::HEADER, &v3::line(&body), &[v3::END]]);
        let latex = decode_mtef(&mtef).unwrap();
        assert_math(&latex, "\\sqrt[3]{x}+\\left(a+b\\right)+\\sum_{k=1}^{n} k");
    }

    /// v5 (MathType): definitions before the equation, function name run, subscript, Unicode MT code (≤),
    /// embellished vector, cases (brace fence, left only, around a pile).
    #[test]
    fn v5_function_subscript_vector_and_cases() {
        let sub = cat(&[
            &v5::tmpl(27, 0),
            &v5::line(&v5::num('1')),
            &v5::null_line(),
            &[v5::END],
        ]);
        let mut vec_v = vec![2, 1, 128 + 3];
        vec_v.extend_from_slice(&('v' as u16).to_le_bytes());
        vec_v.extend_from_slice(&[6, 0, 11, 0]); // EMBELL right arrow, END of embellishment list
        let line1 = cat(&[
            &v5::func('s'),
            &v5::func('i'),
            &v5::func('n'),
            &v5::var('x'),
            &sub,
        ]);
        let mtef = cat(&[
            &v5::header(),
            &v5::defs(),
            &v5::line(&cat(&[&line1, &v5::ch(6, '≤'), &vec_v])),
            &[v5::END],
        ]);
        let latex = decode_mtef(&mtef).unwrap();
        assert_math(&latex, "\\sin x_{1}\\le\\vec{v}");

        let pile = cat(&[
            &[4, 0, 1, 1],
            &v5::line(&cat(&[&v5::var('x'), &v5::ch(6, '='), &v5::num('1')])),
            &v5::line(&cat(&[&v5::var('y'), &v5::ch(6, '='), &v5::num('2')])),
            &[v5::END],
        ]);
        let cases = cat(&[&v5::tmpl(2, 1), &v5::line(&pile), &[v5::END]]);
        let mtef = cat(&[&v5::header(), &v5::line(&cases), &[v5::END]]);
        let latex = decode_mtef(&mtef).unwrap();
        assert_math(&latex, "\\begin{cases}x=1 \\\\ y=2\\end{cases}");
    }

    /// v5: Hungarian open interval `]a; b[` from the interval template.
    #[test]
    fn v5_interval_template() {
        let iv = cat(&[
            &v5::tmpl(9, 0x03 | 0x20),
            &v5::line(&cat(&[&v5::var('a'), &v5::ch(6, ';'), &v5::var('b')])),
            &[v5::END],
        ]);
        let mtef = cat(&[&v5::header(), &v5::line(&iv), &[v5::END]]);
        let latex = decode_mtef(&mtef).unwrap();
        assert!(latex.contains("\\left]") && latex.contains("\\right["), "{latex}");
    }

    #[test]
    fn garbage_is_rejected_not_panicking() {
        assert_eq!(decode_equation_native(&[0u8; 10]), Err(MtefError::Truncated));
        let mtef = cat(&[&v3::HEADER, &[v3::LINE, 0x02, 131]]);
        assert_eq!(decode_mtef(&mtef), Err(MtefError::Truncated));
        assert_eq!(decode_mtef(&[9, 0, 0]), Err(MtefError::UnsupportedVersion(9)));
        let empty = cat(&[&v3::HEADER, &v3::line(&[]), &[v3::END]]);
        assert_eq!(decode_mtef(&empty), Err(MtefError::Empty));
        // fuzz-ish: every prefix of a valid stream must return without panicking
        let body = cat(&[&v3::var('x'), &v3::sym('+'), &v3::num('1')]);
        let full = cat(&[&v3::HEADER, &v3::line(&body), &[v3::END]]);
        for n in 0..full.len() {
            let _ = decode_mtef(&full[..n]);
        }
    }
}
