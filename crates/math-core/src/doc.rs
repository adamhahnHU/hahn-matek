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
//! figure       { attrs: { ref: "<figure id>", widthMm?: number } }        refers to the owner's `diagrams[].id`
//! ```
//! Markdown-math dialect (ADR-006): blank-line separated paragraphs, `**bold**`, `*italic*`, `$…$` inline math,
//! `$$…$$` display math (own paragraph), lines starting `a) b) …` form a sub-part list, `1. 2. …` a numbered list,
//! `- ` a bullet list, `![alt](diagram:<id>)` or `![alt](asset:<id>)` a figure reference (own paragraph).
//! A single newline inside a paragraph is a `hardBreak`; `\$` and `\*` are literal characters.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::NotationWarning;
use crate::text::{Segment, normalize_prose, segments};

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
            Ok(Block::Figure { ref_id, width_mm })
        }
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
        Block::Figure { ref_id, width_mm } => match width_mm {
            Some(w) => json!({"type": "figure", "attrs": {"ref": ref_id, "widthMm": w}}),
            None => json!({"type": "figure", "attrs": {"ref": ref_id}}),
        },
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

/// `![alt](target)` alone on a line → figure ref.
fn figure_line(line: &str) -> Option<String> {
    let rest = line.trim().strip_prefix("![")?;
    let close = rest.find("](")?;
    let target = rest[close + 2..].strip_suffix(')')?;
    if target.contains(char::is_whitespace) || target.is_empty() {
        return None;
    }
    let id = target
        .strip_prefix("diagram:")
        .or_else(|| target.strip_prefix("asset:"))
        .unwrap_or(target);
    Some(id.to_string())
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
        if let Some(id) = figure_line(trimmed) {
            flush_para(&mut b, &mut para, &mut blocks);
            flush_list(&mut b, &mut list, &mut blocks);
            blocks.push(Block::Figure {
                ref_id: id,
                width_mm: None,
            });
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
                        let letter = char::from(b'a' + u8::try_from(k % 26).unwrap_or(0));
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
        Block::Figure { ref_id, .. } => {
            if ref_id.contains(':') || ref_id.contains('/') || ref_id.contains('.') {
                format!("![]({ref_id})")
            } else {
                format!("![](diagram:{ref_id})")
            }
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
// generic walks
// ---------------------------------------------------------------------------------------------------------------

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
            Block::Figure { .. } => {}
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

/// Ids referenced by `figure` nodes, in document order.
pub fn figure_refs(doc: &Value) -> Vec<String> {
    fn walk(v: &Value, out: &mut Vec<String>) {
        if v.get("type").and_then(Value::as_str) == Some("figure")
            && let Some(r) = v.pointer("/attrs/ref").and_then(Value::as_str)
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
        let bad = json!({"type": "doc", "content": [{"type": "table"}]});
        assert_eq!(parse(&bad), Err(DocError::UnknownNode("table".into())));
        let lenient = json!({"type": "doc", "content": [{"type": "paragraph", "content": [
            {"type": "text", "text": "x", "marks": [{"type": "highlight"}, {"type": "bold"}]}]}]});
        assert!(
            matches!(&parse(&lenient).unwrap()[0], Block::Paragraph(i) if matches!(&i[0], Inline::Text { bold: true, .. }))
        );
        assert_eq!(parse(&json!({"type": "paragraph"})), Err(DocError::NotADoc));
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
        // Érettségi statements put context paragraphs between sub-parts (ADR-020).
        let n = from_markdown_math(
            "a) Első.

Egy kis szöveg.

c) Harmadik.
d) Negyedik.",
        );
        let blocks = parse(&n.doc).unwrap();
        assert!(matches!(&blocks[0], Block::OrderedList { start: 1, .. }));
        assert!(matches!(&blocks[2], Block::OrderedList { start: 3, items, .. } if items.len() == 2));
    }
}
