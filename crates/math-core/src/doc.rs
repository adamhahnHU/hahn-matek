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

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::NotationWarning;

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

/// Parses Tiptap JSON into the typed view.
pub fn parse(doc: &Value) -> Result<Vec<Block>, DocError> {
    let _ = doc;
    Err(DocError::NotADoc) // CONTRACT STUB
}

/// Typed view → Tiptap JSON.
pub fn to_json(blocks: &[Block]) -> Value {
    let _ = blocks;
    serde_json::json!({"type": "doc", "content": []}) // CONTRACT STUB
}

/// Markdown-math → normalized document.
pub fn from_markdown_math(md: &str) -> NormalizedDoc {
    NormalizedDoc {
        doc: serde_json::json!({"type": "doc", "content": [{"type": "paragraph", "content": [{"type": "text", "text": md}]}]}),
        warnings: Vec::new(),
    } // CONTRACT STUB
}

/// Document → Markdown-math (used for AI prompts; round-trips with [`from_markdown_math`]).
pub fn to_markdown_math(doc: &Value) -> String {
    let _ = doc;
    String::new() // CONTRACT STUB
}

/// Normalizes every math node in a document (INV-02). Unknown node types are preserved.
pub fn normalize_doc(doc: &Value) -> NormalizedDoc {
    NormalizedDoc {
        doc: doc.clone(),
        warnings: Vec::new(),
    } // CONTRACT STUB
}

/// Readable plain text (math via [`crate::to_plain_text`]) for FTS indexing and previews.
pub fn plain_text(doc: &Value) -> String {
    let _ = doc;
    String::new() // CONTRACT STUB
}

/// Ids referenced by `figure` nodes, in document order.
pub fn figure_refs(doc: &Value) -> Vec<String> {
    let _ = doc;
    Vec::new() // CONTRACT STUB
}
