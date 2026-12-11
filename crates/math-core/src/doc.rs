//! Content document model (ADR-015): the Tiptap/ProseMirror JSON stored in `content_doc` / `solution_doc`, plus a
//! typed view of it for exporters, and conversion from the Markdown-math dialect used by Problem Packs and AI output.
//!
//! JSON node vocabulary (exactly what the editor produces):
//! ```text
//! doc          { content: Block[] }
//! paragraph    { content?: Inline[] }
//! text         { text, marks?: [{type: "bold"|"italic"|"underline"}] }
//! hardBreak    {}
//! mathInline   { attrs: { latex } }            canonical normalized LaTeX
//! mathDisplay  { attrs: { latex } }
//! orderedList  { attrs: { start: 1, type: "a"|"1" }, content: listItem[] }   "a" = sub-parts a) b) c)
//! bulletList   { content: listItem[] }
//! listItem     { content: Block[] }
//! figure       { attrs: { ref: "<figure id>", widthMm?: number, align?: "left"|"center"|"right", wrap?: boolean },
//!                content?: Caption[] }                       wrap = text flows beside a left/right figure (ADR-026)
//! figureRow    { attrs: { gapMm?: number }, content: figureRowItem[] }          2–6 small figures side by side
//! figureRowItem { attrs: { ref: "<figure id>" }, content?: Caption[] }
//! Caption      = (text | mathInline)* — the figure caption (ADR-028); no content = no caption
//! table        { content: tableRow[] }
//! tableRow     { content: (tableHeader | tableCell)[] }
//! tableHeader  { content: Block[] }
//! tableCell    { content: Block[] }
//! ```
//! Markdown-math dialect (ADR-006): blank-line separated paragraphs, `**bold**`, `*italic*`, `$…$` inline math,
//! `$$…$$` display math (own paragraph), lines starting `a) b) …` form a sub-part list, `1. 2. …` a numbered list,
//! `- ` a bullet list, `| a | b |` pipe tables, `![alt](diagram:<id>)` or `![alt](asset:<id>)` a figure reference.
//! An alt text starting with `felirat:` is the figure's caption (`![felirat: A $\cup$ B](diagram:x)`); two or more
//! image tokens on one line form a figure row (ADR-028). A single figure followed by `{wrap=right}` or `{wrap=left}`
//! is a figure on that side with the following text beside it (ADR-026).
//! A single newline inside a paragraph is a `hardBreak`; `\$` and `\*` are literal characters.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::NotationWarning;
use crate::text::{Segment, normalize_prose, segments};

/// Horizontal alignment of a figure block on the sheet / PDF / `.docx`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FigureAlign {
    Left,
    #[default]
    Center,
    Right,
}

impl FigureAlign {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Center => "center",
            Self::Right => "right",
        }
    }

    pub fn from_opt_str(s: Option<&str>) -> Self {
        match s {
            Some("left") => Self::Left,
            Some("right") => Self::Right,
            _ => Self::Center,
        }
    }
}

#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_false(b: &bool) -> bool {
    !*b
}

/// One figure of a [`Block::FigureRow`] with its optional caption.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FigureItem {
    pub ref_id: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub caption: Vec<Inline>,
}

/// One cell inside a [`Block::Table`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TableCell {
    pub header: bool,
    pub content: Vec<Block>,
}

/// One row inside a [`Block::Table`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TableRow {
    pub cells: Vec<TableCell>,
}

/// Typed block view of a document.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Block {
    Paragraph(Vec<Inline>),
    MathDisplay {
        latex: String,
    },
    OrderedList {
        style: ListStyle,
        start: u32,
        items: Vec<Vec<Block>>,
    },
    BulletList {
        items: Vec<Vec<Block>>,
    },
    Figure {
        ref_id: String,
        width_mm: Option<f64>,
        #[serde(default)]
        align: FigureAlign,
        /// Caption printed under the figure (ADR-028); empty = none.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        caption: Vec<Inline>,
        /// The blocks after the figure flow beside it (ADR-026). Only with `align` left/right; a centred figure never
        /// wraps (normalized on parse).
        #[serde(default, skip_serializing_if = "is_false")]
        wrap: bool,
    },
    /// Several small figures side by side, each with its own caption (ADR-028).
    FigureRow {
        items: Vec<FigureItem>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        gap_mm: Option<f64>,
    },
    Table {
        rows: Vec<TableRow>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Inline {
    Text {
        text: String,
        bold: bool,
        italic: bool,
        underline: bool,
    },
    Math {
        latex: String,
    },
    HardBreak,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ListStyle {
    /// `a)`, `b)`, `c)` — Hungarian sub-parts.
    LowerAlpha,
    /// `1.`, `2.`
    Decimal,
}

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum DocError {
    #[error("not a document node")]
    NotADoc,
    #[error("unknown node type {0}")]
    UnknownNode(String),
    #[error("malformed node: {0}")]
    Malformed(String),
}

/// A document plus the notation warnings produced while building/normalizing it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export)]
pub struct NormalizedDoc {
    pub doc: Value,
    pub warnings: Vec<NotationWarning>,
}

// ---------------------------------------------------------------------------------------------------------------
// JSON → typed view
// ---------------------------------------------------------------------------------------------------------------

fn node_type(v: &Value) -> Result<&str, DocError> {
    v.get("type")
        .and_then(Value::as_str)
        .ok_or_else(|| DocError::Malformed("node without type".into()))
}

fn content(v: &Value) -> Result<&[Value], DocError> {
    match v.get("content") {
        None | Some(Value::Null) => Ok(&[]),
        Some(Value::Array(a)) => Ok(a),
        Some(_) => Err(DocError::Malformed("content is not a list".into())),
    }
}

fn attr<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    v.get("attrs").and_then(|a| a.get(key))
}

fn latex_attr(v: &Value) -> Result<String, DocError> {
    attr(v, "latex")
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| DocError::Malformed("math node without latex".into()))
}

/// Parses Tiptap JSON into the typed view.
pub fn parse(doc: &Value) -> Result<Vec<Block>, DocError> {
    if doc.get("type").and_then(Value::as_str) != Some("doc") {
        return Err(DocError::NotADoc);
    }
    content(doc)?.iter().map(parse_block).collect()
}

fn parse_items(v: &Value) -> Result<Vec<Vec<Block>>, DocError> {
    content(v)?
        .iter()
        .map(|item| {
            let t = node_type(item)?;
            if t != "listItem" {
                return Err(DocError::UnknownNode(t.to_string()));
            }
            content(item)?.iter().map(parse_block).collect()
        })
        .collect()
}

fn parse_table_rows(v: &Value) -> Result<Vec<TableRow>, DocError> {
    content(v)?
        .iter()
        .map(|row| {
            let rt = node_type(row)?;
            if rt != "tableRow" {
                return Err(DocError::UnknownNode(rt.to_string()));
            }
            let cells = content(row)?
                .iter()
                .map(|cell| {
                    let ct = node_type(cell)?;
                    let header = match ct {
                        "tableHeader" => true,
                        "tableCell" => false,
                        other => return Err(DocError::UnknownNode(other.to_string())),
                    };
                    let blocks = content(cell)?
                        .iter()
                        .map(parse_block)
                        .collect::<Result<Vec<_>, _>>()?;
                    Ok(TableCell {
                        header,
                        content: blocks,
                    })
                })
                .collect::<Result<Vec<_>, _>>()?;
            Ok(TableRow { cells })
        })
        .collect()
}

fn parse_block(v: &Value) -> Result<Block, DocError> {
    let t = node_type(v)?;
    match t {
        "paragraph" => Ok(Block::Paragraph(
            content(v)?.iter().map(parse_inline).collect::<Result<_, _>>()?,
        )),
        "mathDisplay" => Ok(Block::MathDisplay {
            latex: latex_attr(v)?,
        }),
        "orderedList" => {
            let style = match attr(v, "type").and_then(Value::as_str) {
                Some("a") => ListStyle::LowerAlpha,
                _ => ListStyle::Decimal,
            };
            let start = attr(v, "start")
                .and_then(Value::as_u64)
                .and_then(|n| u32::try_from(n).ok())
                .unwrap_or(1);
            Ok(Block::OrderedList {
                style,
                start,
                items: parse_items(v)?,
            })
        }
        "bulletList" => Ok(Block::BulletList {
            items: parse_items(v)?,
        }),
        "figure" => {
            let ref_id = attr(v, "ref")
                .and_then(Value::as_str)
                .ok_or_else(|| DocError::Malformed("figure without ref".into()))?
                .to_string();
            let width_mm = attr(v, "widthMm").and_then(Value::as_f64);
            let align = FigureAlign::from_opt_str(attr(v, "align").and_then(Value::as_str));
            let wrap = align != FigureAlign::Center && attr(v, "wrap").and_then(Value::as_bool) == Some(true);
            Ok(Block::Figure {
                ref_id,
                width_mm,
                align,
                caption: content(v)?.iter().map(parse_inline).collect::<Result<_, _>>()?,
                wrap,
            })
        }
        "figureRow" => {
            let items = content(v)?
                .iter()
                .map(|item| {
                    let t = node_type(item)?;
                    if t != "figureRowItem" {
                        return Err(DocError::UnknownNode(t.to_string()));
                    }
                    let ref_id = attr(item, "ref")
                        .and_then(Value::as_str)
                        .ok_or_else(|| DocError::Malformed("figure row item without ref".into()))?
                        .to_string();
                    Ok(FigureItem {
                        ref_id,
                        caption: content(item)?
                            .iter()
                            .map(parse_inline)
                            .collect::<Result<_, _>>()?,
                    })
                })
                .collect::<Result<Vec<_>, _>>()?;
            Ok(Block::FigureRow {
                items,
                gap_mm: attr(v, "gapMm").and_then(Value::as_f64),
            })
        }
        "table" => Ok(Block::Table {
            rows: parse_table_rows(v)?,
        }),
        other => Err(DocError::UnknownNode(other.to_string())),
    }
}

fn parse_inline(v: &Value) -> Result<Inline, DocError> {
    let t = node_type(v)?;
    match t {
        "text" => {
            let text = v
                .get("text")
                .and_then(Value::as_str)
                .ok_or_else(|| DocError::Malformed("text node without text".into()))?
                .to_string();
            let marks: Vec<&str> = v
                .get("marks")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|m| m.get("type").and_then(Value::as_str))
                        .collect()
                })
                .unwrap_or_default();
            Ok(Inline::Text {
                text,
                bold: marks.contains(&"bold"),
                italic: marks.contains(&"italic"),
                underline: marks.contains(&"underline"),
            })
        }
        "hardBreak" => Ok(Inline::HardBreak),
        "mathInline" => Ok(Inline::Math {
            latex: latex_attr(v)?,
        }),
        other => Err(DocError::UnknownNode(other.to_string())),
    }
}

// ---------------------------------------------------------------------------------------------------------------
// typed view → JSON
// ---------------------------------------------------------------------------------------------------------------

/// Typed view → Tiptap JSON.
pub fn to_json(blocks: &[Block]) -> Value {
    json!({"type": "doc", "content": blocks.iter().map(block_json).collect::<Vec<_>>()})
}

fn items_json(items: &[Vec<Block>]) -> Vec<Value> {
    items
        .iter()
        .map(|blocks| json!({"type": "listItem", "content": blocks.iter().map(block_json).collect::<Vec<_>>()}))
        .collect()
}

fn block_json(b: &Block) -> Value {
    match b {
        Block::Paragraph(inlines) => {
            if inlines.is_empty() {
                json!({"type": "paragraph"})
            } else {
                json!({"type": "paragraph", "content": inlines.iter().map(inline_json).collect::<Vec<_>>()})
            }
        }
        Block::MathDisplay { latex } => json!({"type": "mathDisplay", "attrs": {"latex": latex}}),
        Block::OrderedList { style, start, items } => {
            let t = match style {
                ListStyle::LowerAlpha => "a",
                ListStyle::Decimal => "1",
            };
            json!({"type": "orderedList", "attrs": {"start": start, "type": t}, "content": items_json(items)})
        }
        Block::BulletList { items } => json!({"type": "bulletList", "content": items_json(items)}),
        Block::Figure {
            ref_id,
            width_mm,
            align,
            caption,
            wrap,
        } => {
            let mut attrs = serde_json::Map::new();
            attrs.insert("ref".into(), Value::String(ref_id.clone()));
            if let Some(w) = width_mm {
                attrs.insert("widthMm".into(), json!(w));
            }
            if *align != FigureAlign::Center {
                attrs.insert("align".into(), Value::String(align.as_str().into()));
                if *wrap {
                    attrs.insert("wrap".into(), Value::Bool(true));
                }
            }
            let mut node = json!({"type": "figure", "attrs": Value::Object(attrs)});
            if !caption.is_empty() {
                node["content"] = caption.iter().map(inline_json).collect();
            }
            node
        }
        Block::FigureRow { items, gap_mm } => {
            let items: Vec<Value> = items
                .iter()
                .map(|it| {
                    let mut n = json!({"type": "figureRowItem", "attrs": {"ref": it.ref_id}});
                    if !it.caption.is_empty() {
                        n["content"] = it.caption.iter().map(inline_json).collect();
                    }
                    n
                })
                .collect();
            let mut node = json!({"type": "figureRow", "content": items});
            if let Some(g) = gap_mm {
                node["attrs"] = json!({"gapMm": g});
            }
            node
        }
        Block::Table { rows } => {
            let row_vals: Vec<Value> = rows
                .iter()
                .map(|r| {
                    let cell_vals: Vec<Value> = r
                        .cells
                        .iter()
                        .map(|c| {
                            let ty = if c.header { "tableHeader" } else { "tableCell" };
                            let inner: Vec<Value> = if c.content.is_empty() {
                                vec![json!({"type": "paragraph"})]
                            } else {
                                c.content.iter().map(block_json).collect()
                            };
                            json!({"type": ty, "content": inner})
                        })
                        .collect();
                    json!({"type": "tableRow", "content": cell_vals})
                })
                .collect();
            json!({"type": "table", "content": row_vals})
        }
    }
}

fn inline_json(i: &Inline) -> Value {
    match i {
        Inline::Text {
            text,
            bold,
            italic,
            underline,
        } => {
            let mut marks = Vec::new();
            if *bold {
                marks.push(json!({"type": "bold"}));
            }
            if *italic {
                marks.push(json!({"type": "italic"}));
            }
            if *underline {
                marks.push(json!({"type": "underline"}));
            }
            if marks.is_empty() {
                json!({"type": "text", "text": text})
            } else {
                json!({"type": "text", "text": text, "marks": marks})
            }
        }
        Inline::Math { latex } => json!({"type": "mathInline", "attrs": {"latex": latex}}),
        Inline::HardBreak => json!({"type": "hardBreak"}),
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Markdown-math → document
// ---------------------------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Marker {
    /// `a)` … with the letter's position (a = 1), so a list resumed after a paragraph keeps its letters.
    Alpha(u32),
    Decimal(u32),
    Bullet,
}

/// Recognizes a list marker; returns the marker and the byte length of marker + following space.
fn list_marker(line: &str) -> Option<(Marker, usize)> {
    let b = line.as_bytes();
    if b.len() >= 3 && b[0].is_ascii_lowercase() && b[1] == b')' && b[2] == b' ' {
        return Some((Marker::Alpha(u32::from(b[0] - b'a') + 1), 3));
    }
    // Érettségi solutions often write `**a)** ...`
    if b.len() >= 7
        && b[0] == b'*'
        && b[1] == b'*'
        && b[2].is_ascii_lowercase()
        && b[3] == b')'
        && b[4] == b'*'
        && b[5] == b'*'
        && b[6] == b' '
    {
        return Some((Marker::Alpha(u32::from(b[2] - b'a') + 1), 7));
    }
    if b.len() >= 2 && (b[0] == b'-' || b[0] == b'*') && b[1] == b' ' {
        return Some((Marker::Bullet, 2));
    }
    let digits = b.iter().take_while(|c| c.is_ascii_digit()).count();
    if digits > 0 && digits <= 3 && b.get(digits) == Some(&b'.') && b.get(digits + 1) == Some(&b' ') {
        let n = line[..digits].parse().ok()?;
        return Some((Marker::Decimal(n), digits + 2));
    }
    None
}

/// Splits a Markdown pipe-table line into trimmed cells without splitting on `|` inside `$...$` math or `\|`.
fn split_table_row(line: &str) -> Option<Vec<String>> {
    let trimmed = line.trim();
    if !trimmed.starts_with('|') || !trimmed.ends_with('|') || trimmed.len() < 3 {
        return None;
    }
    let inner = &trimmed[1..trimmed.len() - 1];
    let mut cells = Vec::new();
    let mut cur = String::new();
    let mut in_math = false;
    let chars: Vec<char> = inner.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '\\' && i + 1 < chars.len() {
            if chars[i + 1] == '|' && !in_math {
                cur.push('|');
            } else {
                cur.push(c);
                cur.push(chars[i + 1]);
            }
            i += 2;
            continue;
        }
        if c == '$' {
            in_math = !in_math;
            cur.push(c);
            i += 1;
            continue;
        }
        if c == '|' && !in_math {
            cells.push(cur.trim().to_string());
            cur.clear();
            i += 1;
            continue;
        }
        cur.push(c);
        i += 1;
    }
    cells.push(cur.trim().to_string());
    if cells.is_empty() { None } else { Some(cells) }
}

fn is_table_separator(cells: &[String]) -> bool {
    !cells.is_empty()
        && cells.iter().all(|c| {
            let s = c.trim();
            !s.is_empty() && s.chars().all(|ch| matches!(ch, '-' | ':' | ' ')) && s.contains('-')
        })
}

/// One `![alt](target)` token: `(alt, target)`.
type ImageToken = (String, String);

/// Splits a line made only of image tokens (separated by whitespace). The alt text may contain `$…$` math, which
/// may itself contain `]`; the target has no whitespace. `None` when anything else is on the line.
fn image_tokens(line: &str) -> Option<Vec<ImageToken>> {
    let mut out = Vec::new();
    let mut rest = line.trim();
    while !rest.is_empty() {
        let body = rest.strip_prefix("![")?;
        let mut in_math = false;
        let mut close = None;
        let mut chars = body.char_indices();
        while let Some((i, c)) = chars.next() {
            match c {
                '\\' => {
                    chars.next();
                }
                '$' => in_math = !in_math,
                ']' if !in_math && body[i + 1..].starts_with('(') => {
                    close = Some(i);
                    break;
                }
                _ => {}
            }
        }
        let close = close?;
        let alt = &body[..close];
        let after = &body[close + 2..];
        let end = after.find(')')?;
        let target = &after[..end];
        if target.is_empty() || target.contains(char::is_whitespace) {
            return None;
        }
        out.push((alt.to_string(), target.to_string()));
        rest = after[end + 1..].trim_start();
    }
    if out.is_empty() { None } else { Some(out) }
}

/// `![alt](target)` alone on a line → alt and target (legacy parser, kept for odd targets such as `a(b)`).
fn figure_line_legacy(line: &str) -> Option<ImageToken> {
    let rest = line.trim().strip_prefix("![")?;
    let close = rest.find("](")?;
    let target = rest[close + 2..].strip_suffix(')')?;
    if target.contains(char::is_whitespace) || target.is_empty() {
        return None;
    }
    Some((rest[..close].to_string(), target.to_string()))
}

fn figure_id(target: &str) -> String {
    target
        .strip_prefix("diagram:")
        .or_else(|| target.strip_prefix("asset:"))
        .unwrap_or(target)
        .to_string()
}

/// The caption text of an alt text with the `felirat:` marker (ADR-028), if any.
pub fn caption_text(alt: &str) -> Option<&str> {
    let t = alt.trim();
    let head = t.get(..7)?;
    if !head.eq_ignore_ascii_case("felirat") || t.as_bytes().get(7) != Some(&b':') {
        return None;
    }
    let c = t[8..].trim();
    if c.is_empty() { None } else { Some(c) }
}

/// A figure line ending in `{wrap=right}` / `{wrap=left}` (ADR-026) → the line without it and the side.
fn split_wrap_suffix(line: &str) -> (&str, Option<FigureAlign>) {
    for (suffix, side) in [
        ("{wrap=right}", FigureAlign::Right),
        ("{wrap=left}", FigureAlign::Left),
    ] {
        // A space before the suffix is tolerated (`![](diagram:a) {wrap=right}`).
        if let Some(head) = line.strip_suffix(suffix).map(str::trim_end)
            && head.ends_with(')')
        {
            return (head, Some(side));
        }
    }
    (line, None)
}

/// The tokens of a line of one figure (1 token) or of a figure row (2 or more).
fn figure_tokens(line: &str) -> Option<Vec<ImageToken>> {
    image_tokens(line).or_else(|| figure_line_legacy(line).map(|t| vec![t]))
}

/// Lines of a pending list: marker and, per item, its `(byte offset, line)` pairs.
type PendingList<'a> = Option<(Marker, Vec<Vec<(usize, &'a str)>>)>;

struct MdBuilder {
    warnings: Vec<NotationWarning>,
}

impl MdBuilder {
    fn math(&mut self, latex: &str, offset: usize) -> String {
        let n = crate::normalize(latex);
        self.warnings
            .extend(n.warnings.into_iter().map(|w| w.shifted(offset)));
        n.latex
    }

    /// Inline content of a figure caption (one line; display math becomes inline math).
    fn caption(&mut self, text: &str, offset: usize) -> Vec<Inline> {
        let mut blocks = Vec::new();
        self.inlines(&[(offset, text)], &mut blocks);
        let mut out = Vec::new();
        for b in blocks {
            match b {
                Block::Paragraph(i) => out.extend(i),
                Block::MathDisplay { latex } => out.push(Inline::Math { latex }),
                _ => {}
            }
        }
        out
    }

    /// Inline content of one paragraph (lines joined by hard breaks). Display math segments split the paragraph.
    fn inlines(&mut self, lines: &[(usize, &str)], out: &mut Vec<Block>) {
        let mut cur: Vec<Inline> = Vec::new();
        let mut bold = false;
        let mut italic = false;
        for (li, (offset, line)) in lines.iter().enumerate() {
            if li > 0 && !cur.is_empty() {
                cur.push(Inline::HardBreak);
            }
            for seg in segments(line) {
                match seg {
                    Segment::Prose(p) => {
                        let seg_offset = offset + (p.as_ptr() as usize - line.as_ptr() as usize);
                        let fixed = normalize_prose(p, seg_offset, &mut self.warnings);
                        prose_inlines(&fixed, &mut bold, &mut italic, &mut cur);
                    }
                    Segment::Inline(m, at) => {
                        let latex = self.math(m, offset + at);
                        cur.push(Inline::Math { latex });
                    }
                    Segment::Display(m, at) => {
                        let latex = self.math(m, offset + at);
                        trim_trailing_break(&mut cur);
                        if !cur.is_empty() {
                            out.push(Block::Paragraph(std::mem::take(&mut cur)));
                        }
                        out.push(Block::MathDisplay { latex });
                    }
                }
            }
        }
        trim_trailing_break(&mut cur);
        if !cur.is_empty() {
            out.push(Block::Paragraph(cur));
        }
    }
}

fn trim_trailing_break(cur: &mut Vec<Inline>) {
    while matches!(cur.last(), Some(Inline::HardBreak)) {
        cur.pop();
    }
    while let Some(Inline::Text { text, .. }) = cur.last() {
        if text.trim().is_empty() {
            cur.pop();
        } else {
            break;
        }
    }
}

fn push_text(cur: &mut Vec<Inline>, text: &str, bold: bool, italic: bool) {
    if text.is_empty() {
        return;
    }
    if let Some(Inline::Text {
        text: t,
        bold: b,
        italic: i,
        underline: false,
    }) = cur.last_mut()
        && *b == bold
        && *i == italic
    {
        t.push_str(text);
        return;
    }
    cur.push(Inline::Text {
        text: text.to_string(),
        bold,
        italic,
        underline: false,
    });
}

/// `**bold**`, `*italic*`, `\*` / `\$` escapes. A marker only opens when a matching closer follows.
fn prose_inlines(s: &str, bold: &mut bool, italic: &mut bool, cur: &mut Vec<Inline>) {
    let mut buf = String::new();
    let mut i = 0;
    let bytes = s.as_bytes();
    while i < bytes.len() {
        let rest = &s[i..];
        if rest.starts_with("\\*") || rest.starts_with("\\$") || rest.starts_with("\\\\") {
            buf.push_str(&rest[1..2]);
            i += 2;
            continue;
        }
        if rest.starts_with("**") && (*bold || rest[2..].contains("**")) {
            push_text(cur, &buf, *bold, *italic);
            buf.clear();
            *bold = !*bold;
            i += 2;
            continue;
        }
        if rest.starts_with('*') && (*italic || rest[1..].contains('*')) {
            push_text(cur, &buf, *bold, *italic);
            buf.clear();
            *italic = !*italic;
            i += 1;
            continue;
        }
        let c = rest.chars().next().unwrap_or(' ');
        buf.push(c);
        i += c.len_utf8();
    }
    push_text(cur, &buf, *bold, *italic);
}

/// Markdown-math → normalized document.
pub fn from_markdown_math(md: &str) -> NormalizedDoc {
    let mut b = MdBuilder { warnings: Vec::new() };
    let mut blocks: Vec<Block> = Vec::new();
    // (byte offset, line) pairs
    let mut lines: Vec<(usize, &str)> = Vec::new();
    let mut off = 0;
    for l in md.split('\n') {
        lines.push((off, l.strip_suffix('\r').unwrap_or(l)));
        off += l.len() + 1;
    }
    let mut para: Vec<(usize, &str)> = Vec::new();
    let mut list: PendingList = None;

    fn flush_para(b: &mut MdBuilder, para: &mut Vec<(usize, &str)>, blocks: &mut Vec<Block>) {
        if !para.is_empty() {
            b.inlines(para, blocks);
            para.clear();
        }
    }
    fn flush_list(b: &mut MdBuilder, list: &mut PendingList, blocks: &mut Vec<Block>) {
        let Some((marker, items)) = list.take() else {
            return;
        };
        let items: Vec<Vec<Block>> = items
            .iter()
            .map(|lines| {
                let mut out = Vec::new();
                b.inlines(lines, &mut out);
                out
            })
            .collect();
        blocks.push(match marker {
            Marker::Alpha(n) => Block::OrderedList {
                style: ListStyle::LowerAlpha,
                start: n,
                items,
            },
            Marker::Decimal(n) => Block::OrderedList {
                style: ListStyle::Decimal,
                start: n,
                items,
            },
            Marker::Bullet => Block::BulletList { items },
        });
    }

    let mut k = 0;
    while k < lines.len() {
        let (off, raw) = lines[k];
        let line = raw.trim_end();
        let trimmed = line.trim_start();
        let lead = line.len() - trimmed.len();
        if trimmed.is_empty() {
            flush_para(&mut b, &mut para, &mut blocks);
            flush_list(&mut b, &mut list, &mut blocks);
            k += 1;
            continue;
        }
        // pipe table: two or more consecutive `| ... |` lines
        if para.is_empty()
            && list.is_none()
            && let Some(first_row) = split_table_row(trimmed)
        {
            let mut raw_rows: Vec<(usize, Vec<String>)> = vec![(off + lead, first_row)];
            let mut j = k + 1;
            while j < lines.len() {
                let (joff, jraw) = lines[j];
                let jtrim = jraw.trim();
                if let Some(cells) = split_table_row(jtrim) {
                    raw_rows.push((joff, cells));
                    j += 1;
                } else {
                    break;
                }
            }
            if raw_rows.len() >= 2 {
                let has_sep = is_table_separator(&raw_rows[1].1);
                let col_count = raw_rows
                    .iter()
                    .enumerate()
                    .filter(|(idx, _)| !(has_sep && *idx == 1))
                    .map(|(_, (_, r))| r.len())
                    .max()
                    .unwrap_or(0);
                if col_count > 0 {
                    let mut rows = Vec::new();
                    for (idx, (roff, mut cells)) in raw_rows.into_iter().enumerate() {
                        if has_sep && idx == 1 {
                            continue;
                        }
                        let header = has_sep && idx == 0;
                        cells.resize(col_count, String::new());
                        let parsed_cells = cells
                            .into_iter()
                            .map(|cell_text| {
                                let mut cblocks = Vec::new();
                                if !cell_text.is_empty() {
                                    b.inlines(&[(roff, cell_text.as_str())], &mut cblocks);
                                }
                                if cblocks.is_empty() {
                                    cblocks.push(Block::Paragraph(Vec::new()));
                                }
                                TableCell {
                                    header,
                                    content: cblocks,
                                }
                            })
                            .collect();
                        rows.push(TableRow { cells: parsed_cells });
                    }
                    blocks.push(Block::Table { rows });
                    k = j;
                    continue;
                }
            }
        }
        // display math block possibly spanning lines
        if trimmed.starts_with("$$") && para.is_empty() {
            let start_off = off + lead + 2;
            let mut text = String::from(&trimmed[2..]);
            let mut j = k;
            let mut closed = text.contains("$$");
            while !closed && j + 1 < lines.len() {
                j += 1;
                text.push('\n');
                text.push_str(lines[j].1);
                closed = lines[j].1.contains("$$");
            }
            if closed && let Some(end) = text.find("$$") {
                let after = text[end + 2..].trim().to_string();
                if after.is_empty() {
                    flush_list(&mut b, &mut list, &mut blocks);
                    let latex = b.math(&text[..end], start_off);
                    blocks.push(Block::MathDisplay { latex });
                    k = j + 1;
                    continue;
                }
            }
        }
        let (fig_line, wrap_side) = split_wrap_suffix(trimmed);
        if let Some(tokens) = figure_tokens(fig_line).filter(|t| wrap_side.is_none() || t.len() == 1) {
            flush_para(&mut b, &mut para, &mut blocks);
            flush_list(&mut b, &mut list, &mut blocks);
            let mut caps: Vec<Vec<Inline>> = tokens
                .iter()
                .map(|(alt, _)| caption_text(alt).map_or_else(Vec::new, |c| b.caption(c, off + lead)))
                .collect();
            if tokens.len() == 1 {
                blocks.push(Block::Figure {
                    ref_id: figure_id(&tokens[0].1),
                    width_mm: None,
                    align: wrap_side.unwrap_or(FigureAlign::Center),
                    caption: caps.pop().unwrap_or_default(),
                    wrap: wrap_side.is_some(),
                });
            } else {
                let items = tokens
                    .iter()
                    .zip(caps)
                    .map(|((_, t), caption)| FigureItem {
                        ref_id: figure_id(t),
                        caption,
                    })
                    .collect();
                blocks.push(Block::FigureRow { items, gap_mm: None });
            }
            k += 1;
            continue;
        }
        if let Some((marker, len)) = list_marker(trimmed) {
            flush_para(&mut b, &mut para, &mut blocks);
            let same_kind = |a: Marker, c: Marker| {
                matches!(
                    (a, c),
                    (Marker::Alpha(_), Marker::Alpha(_))
                        | (Marker::Bullet, Marker::Bullet)
                        | (Marker::Decimal(_), Marker::Decimal(_))
                )
            };
            if !list.as_ref().is_some_and(|(m, _)| same_kind(*m, marker)) {
                flush_list(&mut b, &mut list, &mut blocks);
                list = Some((marker, Vec::new()));
            }
            if let Some((_, items)) = list.as_mut() {
                items.push(vec![(off + lead + len, &trimmed[len..])]);
            }
            k += 1;
            continue;
        }
        if let Some((_, items)) = list.as_mut() {
            // continuation line of the last list item
            if let Some(last) = items.last_mut() {
                last.push((off + lead, trimmed));
            }
            k += 1;
            continue;
        }
        para.push((off + lead, trimmed));
        k += 1;
    }
    flush_para(&mut b, &mut para, &mut blocks);
    flush_list(&mut b, &mut list, &mut blocks);
    NormalizedDoc {
        doc: to_json(&blocks),
        warnings: b.warnings,
    }
}

// ---------------------------------------------------------------------------------------------------------------
// document → Markdown-math
// ---------------------------------------------------------------------------------------------------------------

fn escape_md(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if matches!(c, '$' | '*' | '\\') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

fn inlines_md(inlines: &[Inline]) -> String {
    let mut out = String::new();
    for i in inlines {
        match i {
            Inline::Text {
                text, bold, italic, ..
            } => {
                let t = escape_md(text);
                let (lead, core, trail) = split_ws(&t);
                out.push_str(lead);
                if !core.is_empty() {
                    let m = match (*bold, *italic) {
                        (true, true) => "***",
                        (true, false) => "**",
                        (false, true) => "*",
                        (false, false) => "",
                    };
                    out.push_str(m);
                    out.push_str(core);
                    out.push_str(m);
                }
                out.push_str(trail);
            }
            Inline::Math { latex } => {
                out.push('$');
                out.push_str(latex);
                out.push('$');
            }
            Inline::HardBreak => out.push('\n'),
        }
    }
    out
}

fn split_ws(s: &str) -> (&str, &str, &str) {
    let core_start = s.len() - s.trim_start().len();
    let trimmed = s.trim();
    let core_end = core_start + trimmed.len();
    (&s[..core_start], &s[core_start..core_end], &s[core_end..])
}

/// `true` when a figure caption has no visible text or formula (exporters then print no caption).
pub fn caption_is_blank(caption: &[Inline]) -> bool {
    caption.iter().all(|i| match i {
        Inline::Text { text, .. } => text.trim().is_empty(),
        Inline::Math { latex } => latex.trim().is_empty(),
        Inline::HardBreak => true,
    })
}

/// `![felirat: caption](target)`; the marker only appears for a non-empty caption (ADR-028).
fn image_md(ref_id: &str, caption: &[Inline]) -> String {
    let alt = if caption_is_blank(caption) {
        String::new()
    } else {
        let flat: Vec<Inline> = caption
            .iter()
            .map(|i| match i {
                Inline::HardBreak => Inline::Text {
                    text: " ".into(),
                    bold: false,
                    italic: false,
                    underline: false,
                },
                other => other.clone(),
            })
            .collect();
        format!("felirat: {}", inlines_md(&flat).trim())
    };
    if ref_id.contains(':') || ref_id.contains('/') || ref_id.contains('.') {
        format!("![{alt}]({ref_id})")
    } else {
        format!("![{alt}](diagram:{ref_id})")
    }
}

fn blocks_md(blocks: &[Block]) -> String {
    blocks.iter().map(block_md).collect::<Vec<_>>().join("\n\n")
}

fn item_md(prefix: &str, blocks: &[Block]) -> String {
    let body = blocks
        .iter()
        .map(|b| match b {
            Block::Paragraph(i) => inlines_md(i),
            other => block_md(other),
        })
        .collect::<Vec<_>>()
        .join("\n");
    format!("{prefix}{body}")
}

fn block_md(b: &Block) -> String {
    match b {
        Block::Paragraph(i) => inlines_md(i),
        Block::MathDisplay { latex } => format!("$${latex}$$"),
        Block::OrderedList { style, start, items } => items
            .iter()
            .enumerate()
            .map(|(k, item)| {
                let prefix = match style {
                    ListStyle::LowerAlpha => {
                        let offset = start.saturating_sub(1) as usize + k;
                        let letter = char::from(b'a' + u8::try_from(offset % 26).unwrap_or(0));
                        format!("{letter}) ")
                    }
                    ListStyle::Decimal => format!("{}. ", *start as usize + k),
                };
                item_md(&prefix, item)
            })
            .collect::<Vec<_>>()
            .join("\n"),
        Block::BulletList { items } => items
            .iter()
            .map(|i| item_md("- ", i))
            .collect::<Vec<_>>()
            .join("\n"),
        Block::Figure {
            ref_id,
            caption,
            wrap,
            align,
            ..
        } => {
            let img = image_md(ref_id, caption);
            match (wrap, align) {
                (true, FigureAlign::Right) => format!("{img}{{wrap=right}}"),
                (true, FigureAlign::Left) => format!("{img}{{wrap=left}}"),
                _ => img,
            }
        }
        Block::FigureRow { items, .. } => items
            .iter()
            .map(|it| image_md(&it.ref_id, &it.caption))
            .collect::<Vec<_>>()
            .join(" "),
        Block::Table { rows } => {
            if rows.is_empty() {
                return String::new();
            }
            let cell_md = |c: &TableCell| -> String {
                let s = c
                    .content
                    .iter()
                    .map(|b| match b {
                        Block::Paragraph(i) => inlines_md(i),
                        other => block_md(other),
                    })
                    .collect::<Vec<_>>()
                    .join(" ");
                s.replace('\n', " ")
            };
            let mut out = Vec::new();
            let has_header = rows.first().is_some_and(|r| r.cells.iter().any(|c| c.header));
            for (idx, row) in rows.iter().enumerate() {
                let line = row.cells.iter().map(cell_md).collect::<Vec<_>>().join(" | ");
                out.push(format!("| {line} |"));
                if idx == 0 && has_header {
                    let sep = (0..row.cells.len())
                        .map(|_| "---")
                        .collect::<Vec<_>>()
                        .join(" | ");
                    out.push(format!("| {sep} |"));
                }
            }
            out.join("\n")
        }
    }
}

/// Document → Markdown-math (used for AI prompts; round-trips with [`from_markdown_math`]).
pub fn to_markdown_math(doc: &Value) -> String {
    match parse(doc) {
        Ok(blocks) => blocks_md(&blocks),
        Err(_) => plain_text(doc),
    }
}

// ---------------------------------------------------------------------------------------------------------------
// generic walks & structural helpers
// ---------------------------------------------------------------------------------------------------------------

/// Returns `true` when `blocks` contains no visible text, math, figures, or non-empty tables.
pub fn is_effectively_empty(blocks: &[Block]) -> bool {
    blocks.iter().all(|b| match b {
        Block::Paragraph(inlines) => inlines.iter().all(|i| match i {
            Inline::Text { text, .. } => text.trim().is_empty(),
            Inline::HardBreak => true,
            Inline::Math { latex } => latex.trim().is_empty(),
        }),
        Block::MathDisplay { latex } => latex.trim().is_empty(),
        Block::OrderedList { items, .. } | Block::BulletList { items } => {
            items.iter().all(|it| is_effectively_empty(it))
        }
        Block::Figure { .. } | Block::FigureRow { .. } => false,
        Block::Table { rows } => rows.is_empty(),
    })
}

/// If `inlines` starts with a sub-part marker like `a) ` (plain or bold, with optional leading whitespace),
/// returns `(letter_index 0..25, remaining_inlines)`.
fn strip_subpart_prefix(inlines: &[Inline]) -> Option<(u8, Vec<Inline>)> {
    let first = inlines.first()?;
    let Inline::Text {
        text,
        bold,
        italic,
        underline,
    } = first
    else {
        return None;
    };
    let trimmed = text.trim_start();
    let b = trimmed.as_bytes();
    if b.len() < 2 || !b[0].is_ascii_lowercase() || b[1] != b')' {
        return None;
    }
    let letter = b[0] - b'a';
    let after = &trimmed[2..];
    // Either `a) ...` inside the same text node, or exact `a)` followed by another inline (space/math) or end.
    if !after.is_empty() && !after.starts_with(char::is_whitespace) {
        return None;
    }
    let mut rest = Vec::with_capacity(inlines.len());
    let after_trimmed = after.trim_start();
    if !after_trimmed.is_empty() {
        rest.push(Inline::Text {
            text: after_trimmed.to_string(),
            bold: *bold,
            italic: *italic,
            underline: *underline,
        });
    }
    for (idx, item) in inlines.iter().skip(1).enumerate() {
        if idx == 0
            && rest.is_empty()
            && let Inline::Text {
                text: t,
                bold: b2,
                italic: i2,
                underline: u2,
            } = item
        {
            let t2 = t.trim_start();
            if !t2.is_empty() {
                rest.push(Inline::Text {
                    text: t2.to_string(),
                    bold: *b2,
                    italic: *i2,
                    underline: *u2,
                });
            }
            continue;
        }
        rest.push(item.clone());
    }
    Some((letter, rest))
}

fn is_solution_closing_paragraph(inlines: &[Inline]) -> bool {
    let Some(Inline::Text { text, .. }) = inlines.first() else {
        return false;
    };
    let t = text.trim_start();
    t.starts_with("Válasz:")
        || t.starts_with("Ellenőrzés:")
        || t.starts_with("Következtetés:")
        || t.starts_with("Megjegyzés:")
}

/// Normalizes érettségi-style solution blocks so paragraph-based `**a)** ... / **b)** ... / **c)** ...` sections
/// (including intervening display equations and continuation paragraphs) render as a single consistent
/// `OrderedList(LowerAlpha)` — matching regular and AI-generated solutions. Trailing `Válasz:` / `Ellenőrzés:`
/// summaries stay outside the list.
pub fn normalize_solution_blocks(blocks: Vec<Block>) -> Vec<Block> {
    // Only normalize when there is a sequential `a)`, `b)`... run at top level.
    let mut starts: Vec<(usize, u8)> = Vec::new();
    for (idx, b) in blocks.iter().enumerate() {
        if let Block::Paragraph(inlines) = b
            && let Some((letter, _)) = strip_subpart_prefix(inlines)
        {
            starts.push((idx, letter));
        }
    }
    // Need at least `a)` and `b)` in order starting from `a)` (letter 0).
    let first_a = starts.iter().position(|(_, l)| *l == 0);
    let Some(pos) = first_a else {
        return blocks;
    };
    let mut run: Vec<(usize, u8)> = Vec::new();
    let mut expected = 0u8;
    for &(idx, letter) in &starts[pos..] {
        if letter == expected {
            run.push((idx, letter));
            expected = expected.saturating_add(1);
        }
    }
    if run.len() < 2 {
        return blocks;
    }

    let list_start = run[0].0;
    let last_start = run[run.len() - 1].0;
    // Find where the last sub-part ends (stop before a closing summary paragraph like `**Válasz:**`).
    let mut list_end = blocks.len();
    for (idx, blk) in blocks.iter().enumerate().skip(last_start + 1) {
        if let Block::Paragraph(inlines) = blk
            && is_solution_closing_paragraph(inlines)
        {
            list_end = idx;
            break;
        }
    }

    let mut out = Vec::with_capacity(blocks.len());
    out.extend_from_slice(&blocks[..list_start]);

    let mut items: Vec<Vec<Block>> = Vec::with_capacity(run.len());
    for (r_idx, &(start_idx, _)) in run.iter().enumerate() {
        let end_idx = if r_idx + 1 < run.len() {
            run[r_idx + 1].0
        } else {
            list_end
        };
        let mut item_blocks = Vec::new();
        if let Block::Paragraph(inlines) = &blocks[start_idx]
            && let Some((_, rest)) = strip_subpart_prefix(inlines)
            && !rest.is_empty()
        {
            item_blocks.push(Block::Paragraph(rest));
        }
        item_blocks.extend_from_slice(&blocks[start_idx + 1..end_idx]);
        if item_blocks.is_empty() {
            item_blocks.push(Block::Paragraph(Vec::new()));
        }
        items.push(item_blocks);
    }

    out.push(Block::OrderedList {
        style: ListStyle::LowerAlpha,
        start: 1,
        items,
    });
    out.extend_from_slice(&blocks[list_end..]);
    out
}

/// For tasks whose sub-parts (`a)`, `b)`, `c)`, `d)`, …) were written as plain/bold paragraphs rather than an
/// `OrderedList(LowerAlpha)`, returns the inclusive end block index for each sub-part so per-subpart answer spaces
/// can be placed right after every sub-part (any count `N >= 2`).
pub fn subpart_paragraph_end_indices(blocks: &[Block]) -> Option<Vec<usize>> {
    let mut run: Vec<usize> = Vec::new();
    let mut expected = 0u8;
    for (idx, b) in blocks.iter().enumerate() {
        if let Block::Paragraph(inlines) = b
            && let Some((letter, _)) = strip_subpart_prefix(inlines)
            && letter == expected
        {
            run.push(idx);
            expected = expected.saturating_add(1);
        }
    }
    if run.len() < 2 {
        return None;
    }
    let mut ends = Vec::with_capacity(run.len());
    for i in 0..run.len() {
        let end = if i + 1 < run.len() {
            run[i + 1] - 1
        } else {
            blocks.len() - 1
        };
        ends.push(end);
    }
    Some(ends)
}

/// Normalizes every math node in a document (INV-02). Unknown node types are preserved.
pub fn normalize_doc(doc: &Value) -> NormalizedDoc {
    fn walk(v: &mut Value, w: &mut Vec<NotationWarning>) {
        if let Some(t) = v.get("type").and_then(Value::as_str)
            && (t == "mathInline" || t == "mathDisplay")
            && let Some(latex) = v.pointer_mut("/attrs/latex")
            && let Some(s) = latex.as_str()
        {
            let n = crate::normalize(s);
            w.extend(n.warnings);
            *latex = Value::String(n.latex);
        }
        if let Some(Value::Array(children)) = v.get_mut("content") {
            for c in children {
                walk(c, w);
            }
        }
    }
    let mut doc = doc.clone();
    let mut warnings = Vec::new();
    walk(&mut doc, &mut warnings);
    NormalizedDoc { doc, warnings }
}

fn plain_inlines(inlines: &[Inline]) -> String {
    let mut out = String::new();
    for i in inlines {
        match i {
            Inline::Text { text, .. } => out.push_str(text),
            Inline::Math { latex } => out.push_str(&crate::to_plain_text(latex)),
            Inline::HardBreak => out.push('\n'),
        }
    }
    out
}

fn plain_blocks(blocks: &[Block], out: &mut Vec<String>) {
    for b in blocks {
        match b {
            Block::Paragraph(i) => out.push(plain_inlines(i)),
            Block::MathDisplay { latex } => out.push(crate::to_plain_text(latex)),
            Block::OrderedList { style, start, items } => {
                for (k, item) in items.iter().enumerate() {
                    let prefix = match style {
                        ListStyle::LowerAlpha => {
                            format!("{})", char::from(b'a' + u8::try_from(k % 26).unwrap_or(0)))
                        }
                        ListStyle::Decimal => format!("{}.", *start as usize + k),
                    };
                    let mut inner = Vec::new();
                    plain_blocks(item, &mut inner);
                    out.push(format!("{prefix} {}", inner.join(" ")));
                }
            }
            Block::BulletList { items } => {
                for item in items {
                    let mut inner = Vec::new();
                    plain_blocks(item, &mut inner);
                    out.push(format!("• {}", inner.join(" ")));
                }
            }
            Block::Figure { caption, .. } => {
                let c = plain_inlines(caption);
                if !c.trim().is_empty() {
                    out.push(c);
                }
            }
            Block::FigureRow { items, .. } => {
                let caps: Vec<String> = items
                    .iter()
                    .map(|it| plain_inlines(&it.caption))
                    .filter(|c| !c.trim().is_empty())
                    .collect();
                if !caps.is_empty() {
                    out.push(caps.join(" | "));
                }
            }
            Block::Table { rows } => {
                for row in rows {
                    let cells: Vec<String> = row
                        .cells
                        .iter()
                        .map(|c| {
                            let mut inner = Vec::new();
                            plain_blocks(&c.content, &mut inner);
                            inner.join(" ")
                        })
                        .collect();
                    out.push(cells.join(" | "));
                }
            }
        }
    }
}

/// Readable plain text (math via [`crate::to_plain_text`]) for FTS indexing and previews.
pub fn plain_text(doc: &Value) -> String {
    match parse(doc) {
        Ok(blocks) => {
            let mut out = Vec::new();
            plain_blocks(&blocks, &mut out);
            out.join("\n")
        }
        Err(_) => {
            // lenient fallback: collect every text and formula in document order
            fn walk(v: &Value, out: &mut Vec<String>) {
                if let Some(t) = v.get("text").and_then(Value::as_str) {
                    out.push(t.to_string());
                }
                if let Some(l) = v.pointer("/attrs/latex").and_then(Value::as_str) {
                    out.push(crate::to_plain_text(l));
                }
                if let Some(Value::Array(c)) = v.get("content") {
                    for x in c {
                        walk(x, out);
                    }
                }
            }
            let mut out = Vec::new();
            walk(doc, &mut out);
            out.join(" ")
        }
    }
}

/// Number of lettered sub-parts (`a)`, `b)`, …) of a problem statement: the items of its top-level `a)`-style
/// lists, or else the run of `a) …` paragraphs. `0` for a problem without sub-parts. Used to tell the fuller of two
/// versions of a problem apart (ADR-024 §4).
pub fn subpart_count(doc: &Value) -> usize {
    let Ok(blocks) = parse(doc) else {
        return 0;
    };
    let listed: usize = blocks
        .iter()
        .map(|b| match b {
            Block::OrderedList {
                style: ListStyle::LowerAlpha,
                items,
                ..
            } => items.len(),
            _ => 0,
        })
        .sum();
    if listed > 0 {
        return listed;
    }
    subpart_paragraph_end_indices(&blocks).map_or(0, |v| v.len())
}

/// Layout facts of one figure reference that a rewrite (AI variant) must keep: whether it has a caption, and which
/// figure row it sits in (index in document order, `None` = on its own).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FigureSlot {
    pub ref_id: String,
    pub captioned: bool,
    pub row: Option<usize>,
}

/// Every figure reference of `blocks` (nested lists and tables included) with its caption / row facts.
pub fn figure_slots(blocks: &[Block]) -> Vec<FigureSlot> {
    fn has_text(c: &[Inline]) -> bool {
        !plain_inlines(c).trim().is_empty()
    }
    fn walk(blocks: &[Block], rows: &mut usize, out: &mut Vec<FigureSlot>) {
        for b in blocks {
            match b {
                Block::Figure { ref_id, caption, .. } => out.push(FigureSlot {
                    ref_id: ref_id.clone(),
                    captioned: has_text(caption),
                    row: None,
                }),
                Block::FigureRow { items, .. } => {
                    for it in items {
                        out.push(FigureSlot {
                            ref_id: it.ref_id.clone(),
                            captioned: has_text(&it.caption),
                            row: Some(*rows),
                        });
                    }
                    *rows += 1;
                }
                Block::OrderedList { items, .. } | Block::BulletList { items } => {
                    for it in items {
                        walk(it, rows, out);
                    }
                }
                Block::Table { rows: trs } => {
                    for r in trs {
                        for c in &r.cells {
                            walk(&c.content, rows, out);
                        }
                    }
                }
                Block::Paragraph(_) | Block::MathDisplay { .. } => {}
            }
        }
    }
    let mut out = Vec::new();
    walk(blocks, &mut 0, &mut out);
    out
}

/// Ids referenced by `figure` and `figureRowItem` nodes, in document order.
pub fn figure_refs(doc: &Value) -> Vec<String> {
    fn walk(v: &Value, out: &mut Vec<String>) {
        if matches!(
            v.get("type").and_then(Value::as_str),
            Some("figure" | "figureRowItem")
        ) && let Some(r) = v.pointer("/attrs/ref").and_then(Value::as_str)
        {
            out.push(r.to_string());
        }
        if let Some(Value::Array(c)) = v.get("content") {
            for x in c {
                walk(x, out);
            }
        }
    }
    let mut out = Vec::new();
    walk(doc, &mut out);
    out
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    #[test]
    fn counts_lettered_sub_parts() {
        let listed = from_markdown_math("Oldd meg!\n\na) $x+1=2$\nb) $x-1=0$\nc) $2x=4$").doc;
        assert_eq!(super::subpart_count(&listed), 3);
        let plain = from_markdown_math("Egy szöveg sub-part nélkül.").doc;
        assert_eq!(super::subpart_count(&plain), 0);
    }
    use super::*;

    const MD: &str = "Oldja meg a valós számok halmazán az egyenletet: $x^2-5x+6=0$, ahol **x** egész.\n\n\
$$\\frac{1}{x-2} = 3.5$$\n\n\
a) Mennyi $\\tan 45°$?\n\
b) Egy *téglalap* oldala 10cm.\n\n\
1. első\n\
2. második\n\n\
- pont $P(2.5, -1)$\n\n\
![ábra](diagram:fig-1)\n\n\
![fotó](asset:img-2)";

    #[test]
    fn markdown_to_doc() {
        let n = from_markdown_math(MD);
        let blocks = parse(&n.doc).unwrap();
        assert_eq!(blocks.len(), 7, "{blocks:#?}");
        assert!(matches!(&blocks[1], Block::MathDisplay { latex } if latex == "\\frac{1}{x - 2} = 3{,}5"));
        assert!(
            matches!(&blocks[2], Block::OrderedList { style: ListStyle::LowerAlpha, items, .. } if items.len() == 2)
        );
        assert!(
            matches!(&blocks[3], Block::OrderedList { style: ListStyle::Decimal, start: 1, items } if items.len() == 2)
        );
        assert!(matches!(&blocks[4], Block::BulletList { .. }));
        assert_eq!(
            figure_refs(&n.doc),
            vec!["fig-1".to_string(), "img-2".to_string()]
        );
        assert!(
            n.warnings
                .iter()
                .any(|w| w.code == crate::WarningCode::EnglishTrigName)
        );
        let text = plain_text(&n.doc);
        assert!(text.contains("a) Mennyi tg 45°?"), "{text}");
        assert!(text.contains("10 cm"), "{text}");
        assert!(text.contains("P(2,5; −1)"), "{text}");
    }

    #[test]
    fn markdown_round_trip() {
        let n = from_markdown_math(MD);
        let md = to_markdown_math(&n.doc);
        let again = from_markdown_math(&md);
        assert_eq!(n.doc, again.doc, "{md}");
        assert!(again.warnings.is_empty(), "{:?}", again.warnings);
        assert_eq!(to_markdown_math(&again.doc), md);
    }

    #[test]
    fn json_round_trip_and_strictness() {
        let n = from_markdown_math(MD);
        let blocks = parse(&n.doc).unwrap();
        assert_eq!(to_json(&blocks), n.doc);
        let bad = json!({"type": "doc", "content": [{"type": "blockquote"}]});
        assert_eq!(parse(&bad), Err(DocError::UnknownNode("blockquote".into())));
        let lenient = json!({"type": "doc", "content": [{"type": "paragraph", "content": [
            {"type": "text", "text": "x", "marks": [{"type": "highlight"}, {"type": "bold"}]}]}]});
        assert!(
            matches!(&parse(&lenient).unwrap()[0], Block::Paragraph(i) if matches!(&i[0], Inline::Text { bold: true, .. }))
        );
        assert_eq!(parse(&json!({"type": "paragraph"})), Err(DocError::NotADoc));
    }

    #[test]
    fn figure_wrap_json_and_markdown_round_trip() {
        let d = json!({"type": "doc", "content": [
            {"type": "figure", "attrs": {"ref": "a", "align": "right", "wrap": true}},
            {"type": "paragraph", "content": [{"type": "text", "text": "Szöveg."}]},
            {"type": "figure", "attrs": {"ref": "b", "align": "center", "wrap": true}},
            {"type": "figure", "attrs": {"ref": "c", "align": "left", "wrap": false}}
        ]});
        let blocks = parse(&d).unwrap();
        assert!(matches!(
            &blocks[0],
            Block::Figure {
                wrap: true,
                align: FigureAlign::Right,
                ..
            }
        ));
        // A centred figure never wraps; `wrap: false` is not written back.
        assert!(matches!(&blocks[2], Block::Figure { wrap: false, .. }));
        let re = to_json(&blocks);
        assert_eq!(re.pointer("/content/0/attrs/wrap"), Some(&json!(true)));
        assert_eq!(re.pointer("/content/2/attrs/wrap"), None);
        assert_eq!(re.pointer("/content/3/attrs/wrap"), None);

        let md = to_markdown_math(&re);
        assert!(md.contains("](diagram:a){wrap=right}"), "{md}");
        let back = parse(&from_markdown_math(&md).doc).unwrap();
        assert!(matches!(
            &back[0],
            Block::Figure {
                wrap: true,
                align: FigureAlign::Right,
                ..
            }
        ));
        let left = parse(&from_markdown_math("![felirat: $x$](asset:q){wrap=left}\n\nSzöveg").doc).unwrap();
        assert!(
            matches!(&left[0], Block::Figure { wrap: true, align: FigureAlign::Left, caption, .. } if caption.len() == 1)
        );
        // A row never wraps: the suffix leaves the line as text.
        let spaced = parse(&from_markdown_math("![](asset:q) {wrap=right}").doc).unwrap();
        assert!(matches!(
            &spaced[0],
            Block::Figure {
                wrap: true,
                align: FigureAlign::Right,
                ..
            }
        ));
        let row = parse(&from_markdown_math("![](asset:a) ![](asset:b){wrap=left}").doc).unwrap();
        assert!(matches!(&row[0], Block::Paragraph(_)));
        // Documents without wrap are unchanged.
        let plain =
            json!({"type": "doc", "content": [{"type": "figure", "attrs": {"ref": "x", "align": "right"}}]});
        assert_eq!(to_json(&parse(&plain).unwrap()), plain);
    }

    #[test]
    fn table_json_and_markdown_round_trip() {
        let md = "| $x$ | $|x|$ | Megjegyzés |\n| --- | --- | --- |\n| $-2.5$ | $2.5$ | pozitív |\n| $0$ | $0$ | nulla |";
        let n = from_markdown_math(md);
        let blocks = parse(&n.doc).unwrap();
        assert_eq!(blocks.len(), 1);
        let Block::Table { rows } = &blocks[0] else {
            panic!("expected table, got {blocks:#?}");
        };
        assert_eq!(rows.len(), 3);
        assert!(rows[0].cells.iter().all(|c| c.header));
        assert!(rows[1].cells.iter().all(|c| !c.header));
        assert_eq!(rows[0].cells.len(), 3);
        // Math inside table cell was normalized (`2.5` -> `2{,}5`) and `|x|` stayed intact!
        let text = plain_text(&n.doc);
        assert!(text.contains("−2,5"), "{text}");
        assert!(text.contains("|x|"), "{text}");
        // Round-trip via JSON and Markdown-math
        assert_eq!(to_json(&blocks), n.doc);
        let md2 = to_markdown_math(&n.doc);
        let n2 = from_markdown_math(&md2);
        assert_eq!(n.doc, n2.doc, "{md2}");
    }

    #[test]
    fn figure_align_round_trip() {
        let d = json!({"type": "doc", "content": [
            {"type": "figure", "attrs": {"ref": "a", "widthMm": 80.0, "align": "left"}},
            {"type": "figure", "attrs": {"ref": "b", "align": "center"}},
            {"type": "figure", "attrs": {"ref": "c", "align": "right"}}
        ]});
        let blocks = parse(&d).unwrap();
        assert!(matches!(
            &blocks[0],
            Block::Figure {
                align: FigureAlign::Left,
                width_mm: Some(80.0),
                ..
            }
        ));
        assert!(matches!(
            &blocks[1],
            Block::Figure {
                align: FigureAlign::Center,
                ..
            }
        ));
        assert!(matches!(
            &blocks[2],
            Block::Figure {
                align: FigureAlign::Right,
                ..
            }
        ));
        let re = to_json(&blocks);
        assert_eq!(re.pointer("/content/0/attrs/align").unwrap(), "left");
        assert!(re.pointer("/content/1/attrs/align").is_none());
        assert_eq!(re.pointer("/content/2/attrs/align").unwrap(), "right");
    }

    #[test]
    fn normalize_erettsegi_solution_groups_subparts_and_keeps_valasz() {
        let blocks = vec![
            Block::Paragraph(vec![Inline::Text {
                text: "a)".into(),
                bold: true,
                italic: false,
                underline: false,
            }]),
            Block::MathDisplay {
                latex: "V = 96\\pi".into(),
            },
            Block::Paragraph(vec![
                Inline::Text {
                    text: "b) ".into(),
                    bold: true,
                    italic: false,
                    underline: false,
                },
                Inline::Text {
                    text: "Szög számítása.".into(),
                    bold: false,
                    italic: false,
                    underline: false,
                },
            ]),
            Block::Paragraph(vec![
                Inline::Text {
                    text: "c) ".into(),
                    bold: true,
                    italic: false,
                    underline: false,
                },
                Inline::Text {
                    text: "Arány.".into(),
                    bold: false,
                    italic: false,
                    underline: false,
                },
            ]),
            Block::Paragraph(vec![
                Inline::Text {
                    text: "d) ".into(),
                    bold: true,
                    italic: false,
                    underline: false,
                },
                Inline::Text {
                    text: "Negyedik rész.".into(),
                    bold: false,
                    italic: false,
                    underline: false,
                },
            ]),
            Block::Paragraph(vec![
                Inline::Text {
                    text: "Válasz: ".into(),
                    bold: true,
                    italic: false,
                    underline: false,
                },
                Inline::Text {
                    text: "kész.".into(),
                    bold: false,
                    italic: false,
                    underline: false,
                },
            ]),
        ];
        let norm = normalize_solution_blocks(blocks);
        assert_eq!(norm.len(), 2, "{norm:#?}");
        let Block::OrderedList { style, items, .. } = &norm[0] else {
            panic!("expected OrderedList, got {norm:#?}");
        };
        assert_eq!(*style, ListStyle::LowerAlpha);
        assert_eq!(items.len(), 4);
        // Item a) starts directly with MathDisplay (no orphaned empty "a)" paragraph)
        assert!(matches!(&items[0][0], Block::MathDisplay { .. }));
        // Trailing Válasz paragraph stays outside the list
        assert!(matches!(&norm[1], Block::Paragraph(_)));
    }

    #[test]
    fn normalize_doc_preserves_unknown_nodes() {
        let d = json!({"type": "doc", "content": [
            {"type": "callout", "content": [{"type": "mathInline", "attrs": {"latex": "3.5"}}]}]});
        let n = normalize_doc(&d);
        assert_eq!(
            n.doc.pointer("/content/0/content/0/attrs/latex").unwrap(),
            "3{,}5"
        );
        assert_eq!(n.doc.pointer("/content/0/type").unwrap(), "callout");
        assert_eq!(n.warnings.len(), 1);
    }

    #[test]
    fn sub_parts_resumed_after_a_paragraph_keep_their_letters() {
        let n = from_markdown_math(
            "a) Első.

Egy kis szöveg.

c) Harmadik.
d) Negyedik.",
        );
        let blocks = parse(&n.doc).unwrap();
        assert!(matches!(&blocks[0], Block::OrderedList { start: 1, .. }));
        assert!(matches!(
            &blocks[2],
            Block::OrderedList {
                start: 3,
                items,
                ..
            } if items.len() == 2
        ));
    }

    fn cap_doc() -> Value {
        json!({"type": "doc", "content": [
            {"type": "figure", "attrs": {"ref": "v1", "widthMm": 60.0}, "content": [
                {"type": "text", "text": "1. ábra: "},
                {"type": "mathInline", "attrs": {"latex": "A \\cup B"}}
            ]},
            {"type": "figureRow", "attrs": {"gapMm": 6.0}, "content": [
                {"type": "figureRowItem", "attrs": {"ref": "a"}, "content": [{"type": "text", "text": "A"}]},
                {"type": "figureRowItem", "attrs": {"ref": "b"}},
                {"type": "figureRowItem", "attrs": {"ref": "c"}, "content": [
                    {"type": "mathInline", "attrs": {"latex": "]a; b["}}
                ]}
            ]}
        ]})
    }

    #[test]
    fn figure_caption_and_row_json_round_trip() {
        let doc = cap_doc();
        let blocks = parse(&doc).unwrap();
        assert!(matches!(&blocks[0], Block::Figure { caption, .. } if caption.len() == 2));
        assert!(
            matches!(&blocks[1], Block::FigureRow { items, gap_mm: Some(g) } if items.len() == 3 && *g == 6.0)
        );
        assert_eq!(to_json(&blocks), doc);
        // no caption → no content key (old JSON stays byte-identical)
        let plain = json!({"type": "doc", "content": [{"type": "figure", "attrs": {"ref": "x"}}]});
        assert_eq!(to_json(&parse(&plain).unwrap()), plain);
    }

    #[test]
    fn figure_caption_and_row_markdown_round_trip() {
        let md = to_markdown_math(&cap_doc());
        assert_eq!(
            md,
            "![felirat: 1. ábra: $A \\cup B$](diagram:v1)\n\n![felirat: A](diagram:a) ![](diagram:b) ![felirat: $]a; b[$](diagram:c)"
        );
        let back = from_markdown_math(&md);
        let (a, b) = (parse(&back.doc).unwrap(), parse(&cap_doc()).unwrap());
        // widths and gaps are not part of the dialect
        let Block::Figure {
            caption: ca, ref_id, ..
        } = &a[0]
        else {
            panic!()
        };
        let Block::Figure { caption: cb, .. } = &b[0] else {
            panic!()
        };
        assert_eq!(ref_id, "v1");
        assert_eq!(ca, cb);
        let Block::FigureRow { items: ia, gap_mm } = &a[1] else {
            panic!()
        };
        let Block::FigureRow { items: ib, .. } = &b[1] else {
            panic!()
        };
        assert_eq!(ia, ib);
        assert_eq!(*gap_mm, None);
        assert_eq!(figure_refs(&back.doc), ["v1", "a", "b", "c"]);
    }

    #[test]
    fn plain_alt_texts_are_not_captions() {
        let n = from_markdown_math("![ábra](diagram:d1)\n\n![Kocka hálója](asset:k)");
        for b in parse(&n.doc).unwrap() {
            assert!(matches!(b, Block::Figure { caption, .. } if caption.is_empty()));
        }
        assert_eq!(to_markdown_math(&n.doc), "![](diagram:d1)\n\n![](diagram:k)");
    }

    #[test]
    fn caption_in_plain_text_and_refs() {
        let doc = cap_doc();
        let t = plain_text(&doc);
        assert!(t.contains("1. ábra: "));
        // Only the non-empty captions of a row are kept (no "A |  | " noise in search and dedup text).
        assert!(!t.contains("|  |"), "{t:?}");
        assert_eq!(figure_refs(&doc), ["v1", "a", "b", "c"]);
    }
}
