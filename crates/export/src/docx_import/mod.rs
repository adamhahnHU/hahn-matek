//! Legacy teacher Word importer (ADR-012, SPEC §5.5 item 2): `.docx` (pure Rust) and `.doc` (converted by the
//! teacher's own Microsoft Word, [`word_com`]).
//!
//! Pipeline: `zip` → `word/document.xml` (+ `numbering.xml`, `styles.xml`, relationships, `media/`,
//! `embeddings/`) parsed with `roxmltree` → paragraphs of inline items (text with bold/italic/underline, OMML
//! math converted by [`omml`], images, legacy equation objects decoded by [`ole`] + [`mtef`]) → split into
//! problems (Word auto-numbering: `ilvl 0` starts a problem, letter levels / `ilvl ≥ 1` are sub-parts; typed
//! numbering `1.`, `1)`, `1.)`, `1/a`, `2. feladat`, `a)`; `(6 pont)` hints → points; `Megoldás:` → solution) →
//! Tiptap documents (ADR-015 vocabulary) normalized through `hm-math-core` (INV-02). Images are copied
//! content-addressed into `<assets>/import/<sha256>.<ext>` and referenced by `figure` nodes.
//!
//! Nothing here touches the database: the result is staged for the teacher's approval.

pub mod images;
pub mod metafile;
pub mod mtef;
mod ns;
pub mod ole;
pub mod omml;
mod plain_math;
mod shapes;
mod svgout;
mod tex;
pub mod word_com;

use std::collections::HashMap;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::time::Duration;

use hm_math_core::doc::{Block, FigureAlign, FigureItem, Inline, ListStyle, TableCell, TableRow};
use hm_store::model::Figure;
use roxmltree::{Document, Node};
use serde_json::Value;
use sha2::{Digest, Sha256};

use ns::{Ns, attr, child, descendant, in_ns, is, on_off};

/// Warning for an equation object that could not be decoded (its preview image is imported instead).
pub const EQUATION_FAILED_HU: &str = "Ezt a képletet nem sikerült beolvasni – érdemes újraírni.";
/// A picture in an old drawing format (or an unknown one) that could not be converted: a placeholder stands in.
pub const LEGACY_IMAGE_HU: &str = "Az egyik ábrát nem sikerült átalakítani, ezért egy jelzés áll a helyén. Érdemes \
     az ábrát képként újra beilleszteni.";
/// A picture in an old drawing format that was converted, but not every detail could be kept.
pub const LEGACY_IMAGE_PARTIAL_HU: &str = "Az egyik régi formátumú ábrát átalakítottuk, de lehet, hogy nem minden \
     részlete látszik. Érdemes összevetni az eredetivel.";
/// A picture that was only linked from the Word file, not stored in it.
pub const LINKED_IMAGE_HU: &str = "Az egyik kép nem volt a Word-fájlba mentve (csak hivatkozás volt rá), ezért nem \
     tudtuk átvenni. Illeszd be újra a képet!";
/// A drawing made of Word shapes that was converted into a picture, with some parts missing.
pub const NATIVE_DRAWING_PARTIAL_HU: &str = "Az eredeti fájlban rajzolt ábra volt, ezt nem tudtuk teljesen átvenni. \
     Érdemes összevetni az eredetivel, és szükség esetén újrarajzolni.";
const OBJECT_AS_IMAGE_HU: &str = "Egy beágyazott objektumot (például táblázatot) képként vettünk át.";
const NO_NUMBERING_HU: &str =
    "Nem találtunk számozott feladatokat, ezért az egész fájlt egy feladatként vettük át.";
const PREAMBLE_HU: &str = "A fájl elején lévő szöveget (például a címet) nem vettük fel feladatként.";
const TABLE_HU: &str = "Egy keretként használt táblázat tartalmát sima bekezdésekként vettük át.";
/// A figure drawn with Word's own shapes (lines, arrows, text boxes, groups, charts) has no picture we could keep.
pub const NATIVE_DRAWING_HU: &str = "Az eredeti fájlban Wordben rajzolt ábra (vonalak, alakzatok, szövegdobozok vagy \
     diagram) volt, ezt nem tudtuk átvenni. Érdemes újrarajzolni az ábrakészítővel, vagy képként beilleszteni.";

const MAX_XML: u64 = 64 << 20;
const MAX_MEDIA: u64 = 32 << 20;

/// Subdirectory of the data directory's `assets/` that receives imported images.
pub const ASSET_SUBDIR: &str = "import";

/// One problem split out of a Word file.
#[derive(Debug, Clone, PartialEq)]
pub struct ImportedProblem {
    /// e.g. `3.` or `2. feladat` as found in the file.
    pub label: String,
    /// Normalized Tiptap document.
    pub content_doc: Value,
    pub solution_doc: Option<Value>,
    /// `Figure::Asset`s referenced by the documents (paths relative to `assets/`).
    pub diagrams: Vec<Figure>,
    /// Sum of the `(N pont)` hints.
    pub points: Option<u32>,
    /// Teacher-facing Hungarian notes.
    pub warnings_hu: Vec<String>,
    /// The érettségi source code of a coded label (`3/050528/7.)`, ADR-024 §2); resolved by the caller, which
    /// knows the level hint.
    pub source_code: Option<SourceCode>,
    /// Section headings above the problem in the file (outermost first), e.g. `["Mértani sorozat"]` (ADR-025 §3).
    /// Roman numerals are stripped. Empty when the file has no headings.
    pub heading_path: Vec<String>,
}

/// A source-coded label as found in the file: its text (kept as `source_ref`) and its parse.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceCode {
    pub raw: String,
    pub parsed: hm_store::exam_ref::CodedLabel,
}

/// Result of reading one Word file.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct WordImport {
    pub problems: Vec<ImportedProblem>,
    pub warnings_hu: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum WordImportError {
    /// Corrupt, password-protected or not a Word file.
    #[error("word file unreadable")]
    Unreadable,
    /// Imported images could not be written.
    #[error("assets could not be written")]
    AssetWrite,
    /// `.doc` needs Microsoft Word.
    #[error("microsoft word not available")]
    WordNotInstalled,
    /// Word did not finish converting in time.
    #[error("word conversion timed out")]
    WordTimeout,
}

impl From<word_com::WordComError> for WordImportError {
    fn from(e: word_com::WordComError) -> Self {
        match e {
            word_com::WordComError::WordNotInstalled => WordImportError::WordNotInstalled,
            word_com::WordComError::Timeout => WordImportError::WordTimeout,
            word_com::WordComError::Failed => WordImportError::Unreadable,
        }
    }
}

/// Main topic from a collection's file name: `1Halmazok, logika, százalékszámítás.docx` → `Halmazok, logika,
/// százalékszámítás`. Drops the Word extension and a leading 1–2 digit number glued to the text (or followed by
/// `.`, `-`, `_`, `)`).
pub fn file_topic(file_name: &str) -> Option<String> {
    let name = file_name.rsplit(['/', '\\']).next().unwrap_or(file_name);
    let stem = match name.rsplit_once('.') {
        Some((stem, ext)) if matches!(ext.to_lowercase().as_str(), "docx" | "doc" | "docm" | "dotx") => stem,
        _ => name,
    };
    let digits = stem.chars().take_while(char::is_ascii_digit).count();
    let mut rest = stem;
    if (1..=2).contains(&digits) {
        let after = &stem[digits..];
        let trimmed = after.trim_start_matches(['.', '-', '_', ')', ' ']);
        let glued = after.starts_with(|c: char| c.is_alphabetic());
        let sep = after.starts_with(['.', '-', '_', ')']) && trimmed.starts_with(|c: char| c.is_alphabetic());
        if glued || sep {
            rest = trimmed;
        }
    }
    let cleaned = rest
        .replace('_', " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    (cleaned.chars().any(char::is_alphabetic) && !is_sheet_title(&cleaned)).then_some(cleaned)
}

/// School year from a folder name on the path: `9.évfolyam`, `9. évfolyam`, `9.evf`, `10. osztály` → 9 / 10.
/// The nearest folder wins; the file name itself is ignored.
pub fn grade_from_folder(path: &Path) -> Option<u8> {
    let parent = path.parent()?;
    parent.components().rev().find_map(|c| {
        let name = c.as_os_str().to_str()?.to_lowercase();
        let digits = name.chars().take_while(char::is_ascii_digit).count();
        if !(1..=2).contains(&digits) {
            return None;
        }
        let n: u8 = name[..digits].parse().ok()?;
        let rest = name[digits..].trim_start_matches(['.', ' ', '-', '_']);
        ((5..=12).contains(&n)
            && (rest.starts_with("évf") || rest.starts_with("evf") || rest.starts_with("oszt")))
        .then_some(n)
    })
}

/// Reads a `.docx` or `.doc` file (`.doc` is converted with Microsoft Word first; detection is by content).
pub fn import_word_file(path: &Path, assets_root: &Path) -> Result<WordImport, WordImportError> {
    let bytes = std::fs::read(path).map_err(|_| WordImportError::Unreadable)?;
    import_word_bytes(&bytes, Some(path), assets_root)
}

/// Reads Word file bytes. `original` (when known) is used for `.doc` conversion; otherwise the bytes are written
/// to a temporary file first.
pub fn import_word_bytes(
    bytes: &[u8],
    original: Option<&Path>,
    assets_root: &Path,
) -> Result<WordImport, WordImportError> {
    if bytes.starts_with(b"PK\x03\x04") {
        return import_docx_bytes(bytes, assets_root);
    }
    if bytes.starts_with(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]) {
        if is_encrypted_package(bytes) {
            return Err(WordImportError::Unreadable);
        }
        let tmp = TempDir::new().ok_or(WordImportError::Unreadable)?;
        let src = match original {
            Some(p) => p.to_path_buf(),
            None => {
                let p = tmp.path.join("regi.doc");
                std::fs::write(&p, bytes).map_err(|_| WordImportError::Unreadable)?;
                p
            }
        };
        let dst = tmp.path.join("atalakitott.docx");
        word_com::convert_doc_to_docx(&src, &dst, word_com::DEFAULT_TIMEOUT)?;
        let converted = std::fs::read(&dst).map_err(|_| WordImportError::Unreadable)?;
        return import_docx_bytes(&converted, assets_root);
    }
    Err(WordImportError::Unreadable)
}

/// A password-protected `.docx` is an OLE file with an `EncryptedPackage` stream.
fn is_encrypted_package(bytes: &[u8]) -> bool {
    cfb::CompoundFile::open(Cursor::new(bytes))
        .map(|cf| cf.exists("/EncryptedPackage"))
        .unwrap_or(false)
}

/// Self-deleting temporary directory (no extra crate needed).
struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new() -> Option<Self> {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let path = std::env::temp_dir().join(format!("hahn-matek-word-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&path).ok()?;
        Some(Self { path })
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

/// Conversion timeout used by [`import_word_bytes`] for `.doc` files.
pub const DOC_CONVERSION_TIMEOUT: Duration = word_com::DEFAULT_TIMEOUT;

// ------------------------------------------------------------------ package

struct Package<'b> {
    zip: zip::ZipArchive<Cursor<&'b [u8]>>,
}

impl Package<'_> {
    fn read(&mut self, name: &str, max: u64) -> Option<Vec<u8>> {
        let name = name.trim_start_matches('/');
        let mut entry = self.zip.by_name(name).ok()?;
        if entry.size() > max {
            return None;
        }
        let mut buf = Vec::new();
        entry.by_ref().take(max + 1).read_to_end(&mut buf).ok()?;
        (buf.len() as u64 <= max).then_some(buf)
    }

    fn read_text(&mut self, name: &str) -> Option<String> {
        let bytes = self.read(name, MAX_XML)?;
        let s = String::from_utf8(bytes).ok()?;
        Some(s.trim_start_matches('\u{feff}').to_string())
    }
}

fn parse_xml(text: &str) -> Option<Document<'_>> {
    Document::parse_with_options(
        text,
        roxmltree::ParsingOptions {
            allow_dtd: false,
            ..Default::default()
        },
    )
    .ok()
}

/// Ids of relationships that point outside the package (linked pictures).
fn parse_external_rels(text: &str) -> std::collections::HashSet<String> {
    let Some(doc) = parse_xml(text) else {
        return std::collections::HashSet::new();
    };
    doc.descendants()
        .filter(|n| n.tag_name().name() == "Relationship")
        .filter(|r| r.attribute("TargetMode") == Some("External"))
        .filter_map(|r| r.attribute("Id").map(str::to_string))
        .collect()
}

/// Relationship id → target part name (resolved against `base_dir`), internal targets only.
fn parse_rels(text: &str, base_dir: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let Some(doc) = parse_xml(text) else {
        return out;
    };
    for r in doc
        .descendants()
        .filter(|n| n.tag_name().name() == "Relationship")
    {
        if r.attribute("TargetMode") == Some("External") {
            continue;
        }
        if let (Some(id), Some(target)) = (r.attribute("Id"), r.attribute("Target")) {
            out.insert(id.to_string(), resolve_part(base_dir, target));
        }
    }
    out
}

fn resolve_part(base_dir: &str, target: &str) -> String {
    let joined = if let Some(abs) = target.strip_prefix('/') {
        abs.to_string()
    } else if base_dir.is_empty() {
        target.to_string()
    } else {
        format!("{base_dir}/{target}")
    };
    let mut parts: Vec<&str> = Vec::new();
    for seg in joined.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            s => parts.push(s),
        }
    }
    parts.join("/")
}

#[derive(Debug, Clone)]
struct Level {
    fmt: String,
    text: String,
    start: u32,
}

#[derive(Debug, Default)]
struct Numbering {
    nums: HashMap<u32, u32>,
    abstracts: HashMap<u32, HashMap<u8, Level>>,
}

impl Numbering {
    fn parse(text: &str) -> Self {
        let mut n = Numbering::default();
        let Some(doc) = parse_xml(text) else {
            return n;
        };
        let root = doc.root_element();
        for a in root.children().filter(|c| is(*c, Ns::W, "abstractNum")) {
            let Some(id) = attr(a, Ns::W, "abstractNumId").and_then(|v| v.parse().ok()) else {
                continue;
            };
            let mut levels = HashMap::new();
            for l in a.children().filter(|c| is(*c, Ns::W, "lvl")) {
                let Some(ilvl) = attr(l, Ns::W, "ilvl").and_then(|v| v.parse().ok()) else {
                    continue;
                };
                let val = |name: &str| child(l, Ns::W, name).and_then(|c| attr(c, Ns::W, "val"));
                levels.insert(
                    ilvl,
                    Level {
                        fmt: val("numFmt").unwrap_or("decimal").to_string(),
                        text: val("lvlText").unwrap_or("").to_string(),
                        start: val("start").and_then(|v| v.parse().ok()).unwrap_or(1),
                    },
                );
            }
            n.abstracts.insert(id, levels);
        }
        for num in root.children().filter(|c| is(*c, Ns::W, "num")) {
            let id = attr(num, Ns::W, "numId").and_then(|v| v.parse().ok());
            let abs = child(num, Ns::W, "abstractNumId")
                .and_then(|c| attr(c, Ns::W, "val"))
                .and_then(|v| v.parse().ok());
            if let (Some(id), Some(abs)) = (id, abs) {
                n.nums.insert(id, abs);
            }
        }
        n
    }

    fn level(&self, num_id: u32, ilvl: u8) -> Option<&Level> {
        self.abstracts.get(self.nums.get(&num_id)?)?.get(&ilvl)
    }
}

/// Paragraph style id → `(numId, ilvl)` (following `basedOn`).
#[derive(Debug, Default)]
struct Styles {
    num: HashMap<String, (Option<u32>, Option<u8>)>,
    based_on: HashMap<String, String>,
    /// Style id → display name (`heading 1`, `Címsor 1`).
    names: HashMap<String, String>,
    /// Style id → `outlineLvl` (0-based).
    outline: HashMap<String, u8>,
}

impl Styles {
    fn parse(text: &str) -> Self {
        let mut s = Styles::default();
        let Some(doc) = parse_xml(text) else {
            return s;
        };
        for st in doc.root_element().children().filter(|c| is(*c, Ns::W, "style")) {
            let Some(id) = attr(st, Ns::W, "styleId") else {
                continue;
            };
            if let Some(b) = child(st, Ns::W, "basedOn").and_then(|b| attr(b, Ns::W, "val")) {
                s.based_on.insert(id.to_string(), b.to_string());
            }
            if let Some(np) = child(st, Ns::W, "pPr").and_then(|p| child(p, Ns::W, "numPr")) {
                s.num.insert(id.to_string(), num_pr(np));
            }
            if let Some(n) = child(st, Ns::W, "name").and_then(|n| attr(n, Ns::W, "val")) {
                s.names.insert(id.to_string(), n.to_string());
            }
            if let Some(l) = child(st, Ns::W, "pPr")
                .and_then(|p| child(p, Ns::W, "outlineLvl"))
                .and_then(|o| attr(o, Ns::W, "val"))
                .and_then(|v| v.parse().ok())
            {
                s.outline.insert(id.to_string(), l);
            }
        }
        s
    }

    fn numbering(&self, style: &str) -> Option<(u32, u8)> {
        let mut cur = style.to_string();
        for _ in 0..12 {
            if let Some((Some(id), ilvl)) = self.num.get(&cur) {
                return Some((*id, ilvl.unwrap_or(0)));
            }
            cur = self.based_on.get(&cur)?.clone();
        }
        None
    }
}

impl Styles {
    /// Word heading level (1-based) of a paragraph style: by id/name (`Heading1`, `Címsor 1`) or `outlineLvl`,
    /// following `basedOn`.
    fn heading_level(&self, style: &str) -> Option<u8> {
        let mut cur = style.to_string();
        for _ in 0..12 {
            let name = self.names.get(&cur).map(String::as_str);
            if let Some(l) = heading_level_of_name(&cur).or_else(|| name.and_then(heading_level_of_name)) {
                return Some(l);
            }
            if let Some(l) = self.outline.get(&cur) {
                return (*l < 9).then_some(l + 1);
            }
            cur = self.based_on.get(&cur)?.clone();
        }
        None
    }
}

/// `Heading1`, `heading 2`, `Címsor3`, `Cmsor 1` → level.
fn heading_level_of_name(name: &str) -> Option<u8> {
    let lower = name.to_lowercase();
    let rest = ["heading", "címsor", "cmsor", "cimsor"]
        .iter()
        .find_map(|p| lower.strip_prefix(p))?;
    let n: u8 = rest.trim().parse().ok()?;
    (1..=9).contains(&n).then_some(n)
}

fn num_pr(np: Node<'_, '_>) -> (Option<u32>, Option<u8>) {
    let id = child(np, Ns::W, "numId")
        .and_then(|c| attr(c, Ns::W, "val"))
        .and_then(|v| v.parse().ok());
    let ilvl = child(np, Ns::W, "ilvl")
        .and_then(|c| attr(c, Ns::W, "val"))
        .and_then(|v| v.parse().ok());
    (id, ilvl)
}

// ------------------------------------------------------------------ paragraphs & inline items

/// Block-level children of a container (`w:body`, `w:tc`), looking through content controls and custom XML.
fn block_children<'a, 'i>(n: Node<'a, 'i>) -> Vec<Node<'a, 'i>> {
    let mut out = Vec::new();
    for c in n.children().filter(Node::is_element) {
        if is(c, Ns::W, "sdt") {
            if let Some(content) = child(c, Ns::W, "sdtContent") {
                out.extend(block_children(content));
            }
        } else if is(c, Ns::W, "customXml") {
            out.extend(block_children(c));
        } else {
            out.push(c);
        }
    }
    out
}

fn table_rows<'a, 'i>(tbl: Node<'a, 'i>) -> Vec<Node<'a, 'i>> {
    block_children(tbl)
        .into_iter()
        .filter(|c| is(*c, Ns::W, "tr"))
        .collect()
}

fn table_cells<'a, 'i>(row: Node<'a, 'i>) -> Vec<Node<'a, 'i>> {
    block_children(row)
        .into_iter()
        .filter(|c| is(*c, Ns::W, "tc"))
        .collect()
}

/// The paragraphs of a table cell (not those of text boxes inside it).
fn cell_paragraphs<'a, 'i>(cell: Node<'a, 'i>) -> Vec<Node<'a, 'i>> {
    block_children(cell)
        .into_iter()
        .filter(|c| is(*c, Ns::W, "p"))
        .collect()
}

#[derive(Debug, Clone, PartialEq)]
enum Item {
    Text {
        text: String,
        bold: bool,
        italic: bool,
        underline: bool,
    },
    Break,
    Math(String),
    Display(String),
    /// A picture; `Some(side)` = the text flows beside it (a floating picture with square/tight wrap, or the picture
    /// cell of a "text | picture" layout table; ADR-026).
    Figure(String, Option<FigureAlign>),
    Warning(String),
    /// A Word superscript/subscript run (resolved into maths or text by [`plain_math`] at the end of the paragraph).
    Script {
        text: String,
        sup: bool,
        bold: bool,
        italic: bool,
        underline: bool,
    },
    /// Shapes drawn with Word's own tools; all drawings of a paragraph become one picture.
    Drawing(Box<shapes::Drawing>, Option<FigureAlign>),
    /// A finished block (a data table).
    Block(Block),
}

#[derive(Debug, Clone, Default)]
struct Para {
    num: Option<(u32, u8)>,
    items: Vec<Item>,
    /// Word heading level (1-based) from the paragraph style or its outline level.
    heading: Option<u8>,
}

#[derive(Clone, Copy, Default)]
struct Fmt {
    bold: bool,
    italic: bool,
    underline: bool,
    sup: bool,
    sub: bool,
}

struct Walker<'p, 'b> {
    pkg: &'p mut Package<'b>,
    rels: HashMap<String, String>,
    /// Relationship ids of external (linked) targets.
    external: std::collections::HashSet<String>,
    styles: Styles,
    numbering: &'p Numbering,
    shapetypes: shapes::ShapeTypes,
    assets_root: PathBuf,
    figures: HashMap<String, Figure>,
    next_figure: u32,
    saw_table: bool,
    io_error: bool,
}

impl Walker<'_, '_> {
    fn body(&mut self, node: Node<'_, '_>, out: &mut Vec<Para>) {
        for c in node.children().filter(Node::is_element) {
            if is(c, Ns::W, "p") {
                out.push(self.paragraph(c));
            } else if is(c, Ns::W, "tbl") {
                self.table(c, out);
            } else if is(c, Ns::W, "sdt") {
                if let Some(content) = child(c, Ns::W, "sdtContent") {
                    self.body(content, out);
                }
            } else if is(c, Ns::W, "customXml") || c.tag_name().name() == "AlternateContent" {
                self.body(c, out);
            } else if is(c, Ns::M, "oMathPara") {
                let mut items = Vec::new();
                self.math_para(c, &mut items);
                out.push(Para {
                    num: None,
                    items,
                    heading: None,
                });
            }
        }
    }

    /// A Word table (gap analysis P1/5): "text | picture" layout tables become wrapped figures (ADR-026), tables of
    /// pictures become figure rows with captions, frames (one column) and tables holding whole problems are
    /// flattened into paragraphs, everything else becomes a real table block (ADR-030 §2).
    fn table(&mut self, tbl: Node<'_, '_>, out: &mut Vec<Para>) {
        if let Some(paras) = self.layout_table(tbl) {
            out.extend(paras);
            return;
        }
        let rows: Vec<Node<'_, '_>> = table_rows(tbl);
        let grid: Vec<Vec<Node<'_, '_>>> = rows.iter().map(|r| table_cells(*r)).collect();
        let span = |c: Node<'_, '_>| -> usize {
            child(c, Ns::W, "tcPr")
                .and_then(|p| child(p, Ns::W, "gridSpan"))
                .and_then(|g| attr(g, Ns::W, "val"))
                .and_then(|v| v.parse::<usize>().ok())
                .unwrap_or(1)
                .clamp(1, 63)
        };
        let cols = grid
            .iter()
            .map(|r| r.iter().map(|c| span(*c)).sum::<usize>())
            .max()
            .unwrap_or(0);
        let nested = tbl.descendants().skip(1).any(|n| is(n, Ns::W, "tbl"));
        if cols <= 1 || nested || grid.is_empty() {
            self.flatten_table(tbl, out);
            return;
        }
        // Read every cell once.
        let mut cells: Vec<Vec<(Vec<Para>, usize)>> = Vec::new();
        for row in &grid {
            let mut r = Vec::new();
            for c in row {
                let paras: Vec<Para> = cell_paragraphs(*c)
                    .into_iter()
                    .map(|p| self.paragraph(p))
                    .collect();
                r.push((paras, span(*c)));
            }
            cells.push(r);
        }
        // Problems typed inside the cells (a table used to lay out the worksheet): keep the old flat reading, so the
        // problems still split.
        let holds_problems = cells.iter().flatten().flat_map(|(ps, _)| ps).any(|p| {
            let lead = leading_text(&p.items);
            let numbered = p.num.is_some_and(|(id, ilvl)| {
                ilvl == 0
                    && self.numbering.level(id, ilvl).is_some_and(|l| {
                        !matches!(l.fmt.as_str(), "bullet" | "none" | "lowerLetter" | "upperLetter")
                    })
            });
            // A label with its statement, or a bare label cell (`1.` | statement in the next cell).
            numbered
                || matches!(
                    match_label(&lead),
                    Some((Label::Problem { .. } | Label::Coded(_), _))
                )
        });
        // Sub-parts laid out in a grid (`a) 3·4 =` | `b) 12:3 =`): flat, so they stay the task's a), b) list.
        let subpart_cells = cells
            .iter()
            .flatten()
            .filter(|(ps, _)| {
                ps.first()
                    .is_some_and(|p| matches!(match_label(&leading_text(&p.items)), Some((Label::Sub(_), _))))
            })
            .count();
        if holds_problems || subpart_cells >= 2 {
            self.saw_table = true;
            for p in cells.into_iter().flatten().flat_map(|(ps, _)| ps) {
                out.push(p);
            }
            return;
        }
        let header_row = rows.first().is_some_and(|r| {
            child(*r, Ns::W, "trPr")
                .and_then(|p| child(p, Ns::W, "tblHeader"))
                .is_some_and(|h| on_off(h, Ns::W))
        }) || cells.first().is_some_and(|r| {
            let mut any = false;
            let all_bold = r
                .iter()
                .flat_map(|(ps, _)| ps)
                .flat_map(|p| &p.items)
                .all(|it| match it {
                    Item::Text { text, bold, .. } => {
                        any |= !text.trim().is_empty();
                        *bold || text.trim().is_empty()
                    }
                    Item::Break | Item::Warning(_) => true,
                    _ => false,
                });
            any && all_bold && cells.len() > 1
        });
        let mut warnings: Vec<Item> = Vec::new();
        if let Some(rows) = self.picture_table(&cells) {
            out.push(Para {
                num: None,
                items: rows,
                heading: None,
            });
            return;
        }
        let mut hoisted: Vec<Item> = Vec::new();
        let mut table_rows_out = Vec::new();
        for (ri, row) in cells.into_iter().enumerate() {
            let mut out_cells = Vec::new();
            for (paras, n) in row {
                let mut content = Vec::new();
                for p in paras {
                    let mut items = Vec::new();
                    for it in p.items {
                        match it {
                            Item::Figure(id, _) => hoisted.push(Item::Figure(id, None)),
                            Item::Warning(_) => warnings.push(it),
                            other => items.push(other),
                        }
                    }
                    let mut ws = Vec::new();
                    for b in items_to_blocks(items, &mut ws) {
                        match b {
                            Block::Paragraph(inl) => content.push(Block::Paragraph(inl)),
                            Block::MathDisplay { latex } => {
                                content.push(Block::Paragraph(vec![Inline::Math { latex }]));
                            }
                            // Editor table cells hold paragraphs only: anything else goes after the table.
                            other => hoisted.push(Item::Block(other)),
                        }
                    }
                    warnings.extend(ws.into_iter().map(Item::Warning));
                }
                out_cells.push(TableCell {
                    header: ri == 0 && header_row,
                    content,
                });
                for _ in 1..n {
                    out_cells.push(TableCell {
                        header: ri == 0 && header_row,
                        content: Vec::new(),
                    });
                }
            }
            while out_cells.len() < cols {
                out_cells.push(TableCell {
                    header: ri == 0 && header_row,
                    content: Vec::new(),
                });
            }
            table_rows_out.push(TableRow { cells: out_cells });
        }
        let mut items = vec![Item::Block(Block::Table { rows: table_rows_out })];
        items.extend(hoisted);
        items.extend(warnings);
        out.push(Para {
            num: None,
            items,
            heading: None,
        });
    }

    /// Old reading for frames and layout tables: every paragraph of every cell, in order.
    fn flatten_table(&mut self, tbl: Node<'_, '_>, out: &mut Vec<Para>) {
        let single_frame = table_rows(tbl).len() <= 1;
        if !single_frame {
            self.saw_table = true;
        }
        for row in table_rows(tbl) {
            for cell in table_cells(row) {
                for c in block_children(cell) {
                    if is(c, Ns::W, "p") {
                        out.push(self.paragraph(c));
                    } else if is(c, Ns::W, "tbl") {
                        self.flatten_table(c, out);
                    }
                }
            }
        }
    }

    /// A table whose every non-empty cell holds a picture (with at most a short caption): one figure row per table
    /// row (gap analysis §3, the four graph options A–D). `None` for any other table.
    fn picture_table(&mut self, cells: &[Vec<(Vec<Para>, usize)>]) -> Option<Vec<Item>> {
        let mut out = Vec::new();
        let mut any = false;
        let mut rows_items: Vec<Vec<FigureItem>> = Vec::new();
        for row in cells {
            let mut items = Vec::new();
            for (paras, _) in row {
                let figs: Vec<&String> = paras
                    .iter()
                    .flat_map(|p| &p.items)
                    .filter_map(|it| match it {
                        Item::Figure(id, _) => Some(id),
                        _ => None,
                    })
                    .collect();
                let other = paras.iter().flat_map(|p| &p.items).any(|it| {
                    matches!(
                        it,
                        Item::Math(_) | Item::Display(_) | Item::Block(_) | Item::Drawing(..)
                    )
                });
                let text: String = paras
                    .iter()
                    .flat_map(|p| &p.items)
                    .filter_map(|it| match it {
                        Item::Text { text, .. } => Some(text.as_str()),
                        _ => None,
                    })
                    .collect::<Vec<_>>()
                    .join(" ");
                let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
                match figs.as_slice() {
                    [] if text.is_empty() && !other => {}
                    [id] if !other && text.chars().count() <= 40 => {
                        any = true;
                        let caption = if text.is_empty() {
                            Vec::new()
                        } else {
                            vec![Inline::Text {
                                text,
                                bold: false,
                                italic: false,
                                underline: false,
                            }]
                        };
                        items.push(FigureItem {
                            ref_id: (*id).clone(),
                            caption,
                        });
                    }
                    _ => return None,
                }
                for it in paras.iter().flat_map(|p| &p.items) {
                    if let Item::Warning(_) = it {
                        out.push(it.clone());
                    }
                }
            }
            rows_items.push(items);
        }
        if !any {
            return None;
        }
        let mut blocks = Vec::new();
        for items in rows_items {
            match items.len() {
                0 => {}
                1 => {
                    let Some(it) = items.into_iter().next() else {
                        continue;
                    };
                    blocks.push(Item::Block(Block::Figure {
                        ref_id: it.ref_id,
                        width_mm: None,
                        align: FigureAlign::Center,
                        caption: it.caption,
                        wrap: false,
                    }));
                }
                _ => blocks.push(Item::Block(Block::FigureRow { items, gap_mm: None })),
            }
        }
        blocks.extend(out);
        Some(blocks)
    }

    /// "text | picture" (or "picture | text") layout tables, a very common way to put a figure beside the statement
    /// in Word (ADR-026): in every row the picture becomes a wrapped figure on its side, followed by the text cell's
    /// paragraphs. `None` for any other table.
    fn layout_table(&mut self, tbl: Node<'_, '_>) -> Option<Vec<Para>> {
        let rows = table_rows(tbl);
        if rows.is_empty() {
            return None;
        }
        // Cheap structural check of every row first, so ordinary tables are not parsed twice.
        let has_pic = |c: Node<'_, '_>| {
            c.descendants()
                .any(|n| is(n, Ns::A, "blip") || is(n, Ns::V, "imagedata"))
        };
        let mut plan = Vec::new();
        for row in &rows {
            let cells = table_cells(*row);
            let [a, b] = cells.as_slice() else { return None };
            let (pic_cell, text_cell, side) = match (has_pic(*a), has_pic(*b)) {
                (false, true) => (*b, *a, FigureAlign::Right),
                (true, false) => (*a, *b, FigureAlign::Left),
                _ => return None,
            };
            if c_text(text_cell).trim().is_empty() || !c_text(pic_cell).trim().is_empty() {
                return None;
            }
            if text_cell.descendants().any(|n| is(n, Ns::W, "tbl")) {
                return None;
            }
            plan.push((pic_cell, text_cell, side));
        }
        let mut out = Vec::new();
        for (pic_cell, text_cell, side) in plan {
            let mut figure_paras = Vec::new();
            for p in cell_paragraphs(pic_cell) {
                let mut para = self.paragraph(p);
                for it in &mut para.items {
                    if let Item::Figure(_, wrap) = it {
                        *wrap = Some(side);
                    }
                }
                para.items
                    .retain(|it| !matches!(it, Item::Text { text, .. } if text.trim().is_empty()));
                if !para.items.is_empty() {
                    figure_paras.push(para);
                }
            }
            let mut text_paras: Vec<Para> = cell_paragraphs(text_cell)
                .into_iter()
                .map(|p| self.paragraph(p))
                .collect();
            // The figure goes with the first text paragraph (often the numbered task line), after its text so the
            // numbering logic still sees the label first; it prints before that paragraph.
            match text_paras.first_mut() {
                Some(first) => first.items.extend(figure_paras.into_iter().flat_map(|p| p.items)),
                None => text_paras = figure_paras,
            }
            out.extend(text_paras);
        }
        Some(out)
    }

    fn paragraph(&mut self, p: Node<'_, '_>) -> Para {
        let ppr = child(p, Ns::W, "pPr");
        let direct = ppr.and_then(|pr| child(pr, Ns::W, "numPr")).map(num_pr);
        let num = match direct {
            Some((Some(0), _)) => None,
            Some((Some(id), ilvl)) => Some((id, ilvl.unwrap_or(0))),
            Some((None, ilvl)) => ppr
                .and_then(|pr| child(pr, Ns::W, "pStyle"))
                .and_then(|s| attr(s, Ns::W, "val"))
                .and_then(|s| self.styles.numbering(s))
                .map(|(id, l)| (id, ilvl.unwrap_or(l))),
            None => ppr
                .and_then(|pr| child(pr, Ns::W, "pStyle"))
                .and_then(|s| attr(s, Ns::W, "val"))
                .and_then(|s| self.styles.numbering(s)),
        };
        let mut items = Vec::new();
        self.inline_children(p, Fmt::default(), &mut items);
        let mut items = self.finish_items(items);
        // Warnings carry no layout; keep them out of the way of label detection (`9.` after a drawn arrow).
        items.sort_by_key(|i| matches!(i, Item::Warning(_)));
        let heading = ppr
            .and_then(|pr| child(pr, Ns::W, "pStyle"))
            .and_then(|s| attr(s, Ns::W, "val"))
            .and_then(|s| self.styles.heading_level(s))
            .or_else(|| {
                ppr.and_then(|pr| child(pr, Ns::W, "outlineLvl"))
                    .and_then(|o| attr(o, Ns::W, "val"))
                    .and_then(|v| v.parse::<u8>().ok())
                    .filter(|l| *l < 9)
                    .map(|l| l + 1)
            });
        // Word puts a floating picture's anchor run anywhere in its paragraph, usually first; it is printed before
        // the paragraph either way (`items_to_blocks`), and at the end it does not hide a leading `2.` label.
        let (mut items, floats): (Vec<Item>, Vec<Item>) = items
            .into_iter()
            .partition(|it| !matches!(it, Item::Figure(_, Some(_))));
        items.extend(floats);
        Para { num, items, heading }
    }

    fn inline_children(&mut self, node: Node<'_, '_>, fmt: Fmt, out: &mut Vec<Item>) {
        for c in node.children().filter(Node::is_element) {
            self.inline(c, fmt, out);
        }
    }

    fn inline(&mut self, c: Node<'_, '_>, fmt: Fmt, out: &mut Vec<Item>) {
        if is(c, Ns::W, "r") {
            self.run(c, fmt, out);
        } else if is(c, Ns::M, "oMath") {
            let latex = omml::omml_to_latex(c);
            if !latex.is_empty() {
                out.push(Item::Math(latex));
            }
        } else if is(c, Ns::M, "oMathPara") {
            self.math_para(c, out);
        } else if c.tag_name().name() == "AlternateContent" {
            self.alternate(c, fmt, out);
        } else if is(c, Ns::W, "del")
            || is(c, Ns::W, "moveFrom")
            || is(c, Ns::W, "pPr")
            || is(c, Ns::W, "rPr")
        {
        } else if is(c, Ns::W, "hyperlink")
            || is(c, Ns::W, "smartTag")
            || is(c, Ns::W, "ins")
            || is(c, Ns::W, "moveTo")
            || is(c, Ns::W, "fldSimple")
            || is(c, Ns::W, "customXml")
            || is(c, Ns::W, "dir")
            || is(c, Ns::W, "bdo")
            || is(c, Ns::W, "sdtContent")
        {
            self.inline_children(c, fmt, out);
        } else if is(c, Ns::W, "sdt")
            && let Some(content) = child(c, Ns::W, "sdtContent")
        {
            self.inline_children(content, fmt, out);
        }
    }

    fn alternate(&mut self, c: Node<'_, '_>, fmt: Fmt, out: &mut Vec<Item>) {
        let before = out.len();
        let in_run = c.parent().is_some_and(|p| is(p, Ns::W, "r"));
        let branch = |this: &mut Self, b: Node<'_, '_>, out: &mut Vec<Item>| {
            if in_run {
                this.run_content(b, fmt, out);
            } else {
                this.inline_children(b, fmt, out);
            }
        };
        if let Some(choice) = c.children().find(|n| n.tag_name().name() == "Choice") {
            branch(self, choice, out);
        }
        // Only warnings or a shape drawing so far: a rendered picture of the same content in the fallback is more
        // faithful than our conversion.
        let only_drawn = out[before..]
            .iter()
            .all(|i| matches!(i, Item::Warning(_) | Item::Drawing(..)));
        let fallback = c.children().find(|n| n.tag_name().name() == "Fallback");
        let fallback_has_picture = fallback.is_some_and(|fb| {
            fb.descendants()
                .any(|n| is(n, Ns::V, "imagedata") || is(n, Ns::A, "blip"))
        });
        let choice_empty = out.len() == before || out[before..].iter().all(|i| matches!(i, Item::Warning(_)));
        if only_drawn
            && (fallback_has_picture || choice_empty)
            && let Some(fb) = fallback
        {
            let held: Vec<Item> = out.drain(before..).collect();
            branch(self, fb, out);
            if out.len() == before {
                out.extend(held);
            }
        }
    }

    fn math_para(&mut self, c: Node<'_, '_>, out: &mut Vec<Item>) {
        for m in c.children().filter(|n| is(*n, Ns::M, "oMath")) {
            let latex = omml::omml_to_latex(m);
            if !latex.is_empty() {
                out.push(Item::Display(latex));
            }
        }
    }

    fn run(&mut self, r: Node<'_, '_>, base: Fmt, out: &mut Vec<Item>) {
        let mut fmt = base;
        if let Some(rpr) = child(r, Ns::W, "rPr") {
            if let Some(b) = child(rpr, Ns::W, "b") {
                fmt.bold = on_off(b, Ns::W);
            }
            if let Some(i) = child(rpr, Ns::W, "i") {
                fmt.italic = on_off(i, Ns::W);
            }
            if let Some(u) = child(rpr, Ns::W, "u") {
                fmt.underline = on_off(u, Ns::W);
            }
            match child(rpr, Ns::W, "vertAlign").and_then(|v| attr(v, Ns::W, "val")) {
                Some("superscript") => fmt.sup = true,
                Some("subscript") => fmt.sub = true,
                _ => {}
            }
        }
        self.run_content(r, fmt, out);
    }

    /// The content elements of a run (text, breaks, pictures, equations). Also used for the `Choice`/`Fallback`
    /// branches of an `mc:AlternateContent` that sits inside a run, where Word puts shapes and pictures.
    fn run_content(&mut self, r: Node<'_, '_>, fmt: Fmt, out: &mut Vec<Item>) {
        for c in r.children().filter(Node::is_element) {
            if is(c, Ns::W, "t") {
                self.text(c.text().unwrap_or_default(), fmt, out);
            } else if is(c, Ns::W, "tab") || is(c, Ns::W, "ptab") {
                self.text(" ", fmt, out);
            } else if is(c, Ns::W, "br") || is(c, Ns::W, "cr") {
                out.push(Item::Break);
            } else if is(c, Ns::W, "noBreakHyphen") {
                self.text("-", fmt, out);
            } else if is(c, Ns::W, "sym") {
                let ch = attr(c, Ns::W, "char")
                    .and_then(|h| u32::from_str_radix(h, 16).ok())
                    .and_then(|code| {
                        let low = if code >= 0xF000 { code - 0xF000 } else { code };
                        mtef::symbol_font(low).or_else(|| char::from_u32(code))
                    });
                if let Some(ch) = ch {
                    self.text(&ch.to_string(), fmt, out);
                }
            } else if is(c, Ns::W, "drawing") {
                self.drawing(c, out);
            } else if is(c, Ns::W, "pict") {
                self.pict(c, out);
            } else if is(c, Ns::W, "object") {
                self.object(c, out);
            } else if is(c, Ns::M, "oMath") {
                self.inline(c, fmt, out);
            } else if c.tag_name().name() == "AlternateContent" {
                self.alternate(c, fmt, out);
            }
        }
    }

    fn text(&mut self, s: &str, fmt: Fmt, out: &mut Vec<Item>) {
        if s.is_empty() {
            return;
        }
        if fmt.sup || fmt.sub {
            // Resolved at the end of the paragraph: `a` + subscript `n` is a formula, `cm` + superscript `2` is text.
            if let Some(Item::Script { text, sup, .. }) = out.last_mut()
                && *sup == fmt.sup
            {
                text.push_str(s);
                return;
            }
            out.push(Item::Script {
                text: s.to_string(),
                sup: fmt.sup,
                bold: fmt.bold,
                italic: fmt.italic,
                underline: fmt.underline,
            });
            return;
        }
        if let Some(Item::Text {
            text: prev,
            bold,
            italic,
            underline,
        }) = out.last_mut()
            && *bold == fmt.bold
            && *italic == fmt.italic
            && *underline == fmt.underline
        {
            prev.push_str(s);
            return;
        }
        out.push(Item::Text {
            text: s.to_string(),
            bold: fmt.bold,
            italic: fmt.italic,
            underline: fmt.underline,
        });
    }

    /// End of a paragraph: typed formulas and script runs become maths ([`plain_math`]); all Word drawings of the
    /// paragraph become one picture.
    fn finish_items(&mut self, items: Vec<Item>) -> Vec<Item> {
        let items = resolve_plain_math(items);
        if !items.iter().any(|i| matches!(i, Item::Drawing(..))) {
            return items;
        }
        let mut merged: Option<(shapes::Drawing, Option<FigureAlign>)> = None;
        let mut slot = None;
        let mut rest = Vec::with_capacity(items.len());
        for it in items {
            match it {
                Item::Drawing(d, side) => {
                    let d = *d;
                    match merged.as_mut() {
                        None => {
                            slot = Some(rest.len());
                            merged = Some((d, side));
                        }
                        Some((m, _)) => {
                            let mut d = d;
                            if d.inline
                                && let Some(b) = svgout::bbox(&m.elems)
                                && let Some(db) = svgout::bbox(&d.elems)
                            {
                                // inline drawings sit side by side
                                d.translate(b.x1 + 6.0 - db.x0, b.y0 - db.y0);
                            }
                            m.elems.extend(d.elems);
                            m.partial |= d.partial;
                        }
                    }
                }
                other => rest.push(other),
            }
        }
        let Some((drawing, side)) = merged else {
            return rest;
        };
        let mut produced = Vec::new();
        if shapes::is_empty(&drawing) {
            produced.push(Item::Warning(NATIVE_DRAWING_HU.into()));
        } else {
            match self.store_drawing(&drawing) {
                Some(id) => produced.push(Item::Figure(id, side)),
                None => produced.push(Item::Warning(NATIVE_DRAWING_HU.into())),
            }
            if drawing.partial {
                produced.push(Item::Warning(NATIVE_DRAWING_PARTIAL_HU.into()));
            }
        }
        // After the text: a drawing anchored at the start of the line must not hide a `2.` label.
        let _ = slot;
        rest.extend(produced);
        rest
    }

    /// Writes a converted drawing as an SVG asset; returns its figure id.
    fn store_drawing(&mut self, d: &shapes::Drawing) -> Option<String> {
        let b = svgout::bbox(&d.elems)?;
        let pad = 3.0;
        let view = svgout::BBox {
            x0: b.x0 - pad,
            y0: b.y0 - pad,
            x1: b.x1 + pad,
            y1: b.y1 + pad,
        };
        let svg = svgout::write_svg(&d.elems, view, None, 0.5);
        let width_mm = view.width() * 25.4 / 72.0;
        self.store_asset(svg.as_bytes(), "svg", "image/svg+xml", None, Some(width_mm))
    }

    fn drawing(&mut self, d: Node<'_, '_>, out: &mut Vec<Item>) {
        let alt = descendant(d, Ns::Wp, "docPr")
            .and_then(|p| p.attribute("descr").or_else(|| p.attribute("title")))
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let width_mm = descendant(d, Ns::Wp, "extent")
            .and_then(|e| e.attribute("cx"))
            .and_then(|cx| cx.parse::<f64>().ok())
            .map(emu_to_mm);
        // Shapes, groups and canvases (possibly with pictures inside) are converted as one drawing (ADR-030).
        if drawing_has_native_content(d) {
            let mut resolve = |rid: &str| self.image_data_url(rid);
            let drawing = shapes::from_drawingml(d, &mut resolve);
            out.push(Item::Drawing(Box::new(drawing), floating_side(d)));
            return;
        }
        for blip in d.descendants().filter(|n| is(*n, Ns::A, "blip")) {
            if let Some(rid) = attr(blip, Ns::R, "embed") {
                if let Some(item) = self.image(rid, alt.clone(), width_mm, out) {
                    out.push(match item {
                        Item::Figure(id, _) => Item::Figure(id, floating_side(d)),
                        other => other,
                    });
                    return;
                }
            } else if attr(blip, Ns::R, "link").is_some() {
                out.push(Item::Warning(LINKED_IMAGE_HU.into()));
                return;
            }
        }
    }

    /// `w:pict`: picture frames (`v:shape` with `v:imagedata`) directly in it are pictures; drawn shapes (and pictures
    /// grouped with them) become one drawing.
    fn pict(&mut self, p: Node<'_, '_>, out: &mut Vec<Item>) {
        self.vml_picture(p, out);
        if vml_has_native_shapes(p) {
            let types = std::mem::take(&mut self.shapetypes);
            let mut resolve = |rid: &str| self.image_data_url(rid);
            let drawing = shapes::from_vml(p, &types, &mut resolve);
            self.shapetypes = types;
            out.push(Item::Drawing(Box::new(drawing), None));
        }
    }

    fn vml_picture(&mut self, p: Node<'_, '_>, out: &mut Vec<Item>) {
        // Only frames that are not part of a group (those are drawn with the group).
        let frames: Vec<Node<'_, '_>> = p
            .descendants()
            .filter(|n| is(*n, Ns::V, "imagedata"))
            .filter(|n| !n.ancestors().any(|a| is(a, Ns::V, "group")))
            .collect();
        for img in frames {
            let shape = img.parent().filter(|s| in_ns(*s, Ns::V));
            let width = shape.and_then(|s| s.attribute("style")).and_then(vml_width_mm);
            let alt = img
                .attributes()
                .find(|a| a.name() == "title")
                .map(|a| a.value().trim())
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            if let Some(rid) = attr(img, Ns::R, "id").or_else(|| attr(img, Ns::O, "relid")) {
                if let Some(item) = self.image(rid, alt, width, out) {
                    out.push(item);
                }
            } else if attr(img, Ns::R, "href").is_some() || img.attribute("src").is_some() {
                out.push(Item::Warning(LINKED_IMAGE_HU.into()));
            }
        }
    }

    /// OLE object: an equation is decoded to math; on failure (or for other objects) the preview image is used.
    fn object(&mut self, o: Node<'_, '_>, out: &mut Vec<Item>) {
        let ole = descendant(o, Ns::O, "OLEObject");
        let prog_id = ole.and_then(|n| n.attribute("ProgID")).unwrap_or_default();
        let is_equation = ole::is_equation_prog_id(prog_id);
        if is_equation
            && let Some(rid) = ole.and_then(|n| attr(n, Ns::R, "id"))
            && let Some(part) = self.rels.get(rid).cloned()
            && let Some(bytes) = self.pkg.read(&part, MAX_MEDIA)
            && let Ok(latex) = ole::equation_latex(&bytes)
        {
            out.push(Item::Math(latex));
            return;
        }
        let before = out.len();
        self.vml_picture(o, out);
        if out.len() == before {
            // no preview either: nothing visible to keep
            if is_equation {
                out.push(Item::Warning(EQUATION_FAILED_HU.into()));
            }
            return;
        }
        out.push(Item::Warning(
            if is_equation {
                EQUATION_FAILED_HU
            } else {
                OBJECT_AS_IMAGE_HU
            }
            .into(),
        ));
    }

    /// Copies an image part into `assets/import/` (converted to a displayable format, ADR-030) and registers its
    /// figure; returns the figure item.
    fn image(
        &mut self,
        rid: &str,
        alt: Option<String>,
        width_mm: Option<f64>,
        out: &mut Vec<Item>,
    ) -> Option<Item> {
        if self.external.contains(rid) {
            out.push(Item::Warning(LINKED_IMAGE_HU.into()));
            return None;
        }
        let part = self.rels.get(rid)?.clone();
        let bytes = self.pkg.read(&part, MAX_MEDIA)?;
        let prepared = images::prepare(&bytes, &part);
        if let Some((orig, ext)) = &prepared.original {
            // Keep the untouched original next to the placeholder, so nothing is lost.
            let _ = self.write_asset(orig, ext);
        }
        let width = match prepared.outcome {
            images::Outcome::Failed => prepared.width_mm,
            _ => width_mm.or(prepared.width_mm),
        };
        let id = self.store_asset(&prepared.bytes, prepared.ext, prepared.mime, alt, width)?;
        match prepared.outcome {
            images::Outcome::Ok => {}
            images::Outcome::Partial => out.push(Item::Warning(LEGACY_IMAGE_PARTIAL_HU.into())),
            images::Outcome::Failed => out.push(Item::Warning(LEGACY_IMAGE_HU.into())),
        }
        Some(Item::Figure(id, None))
    }

    /// A picture part as a `data:` URL for drawings that embed it (PNG/JPEG/SVG only).
    fn image_data_url(&mut self, rid: &str) -> Option<String> {
        use base64::Engine as _;
        let part = self.rels.get(rid)?.clone();
        let bytes = self.pkg.read(&part, MAX_MEDIA)?;
        let p = images::prepare(&bytes, &part);
        (p.outcome != images::Outcome::Failed).then(|| {
            format!(
                "data:{};base64,{}",
                p.mime,
                base64::engine::general_purpose::STANDARD.encode(&p.bytes)
            )
        })
    }

    /// Content-addressed write into `assets/import/`; returns the relative path.
    fn write_asset(&mut self, bytes: &[u8], ext: &str) -> Option<String> {
        let sha = hex(&Sha256::digest(bytes));
        let rel_path = format!("{ASSET_SUBDIR}/{sha}.{ext}");
        let dest = self.assets_root.join(ASSET_SUBDIR).join(format!("{sha}.{ext}"));
        if !dest.exists() {
            let ok = dest
                .parent()
                .is_some_and(|dir| std::fs::create_dir_all(dir).is_ok())
                && {
                    let tmp = dest.with_extension("part");
                    std::fs::write(&tmp, bytes).is_ok() && std::fs::rename(&tmp, &dest).is_ok()
                };
            if !ok {
                self.io_error = true;
                return None;
            }
        }
        Some(rel_path)
    }

    /// Writes an asset and registers a figure for it; returns the figure id.
    fn store_asset(
        &mut self,
        bytes: &[u8],
        ext: &str,
        mime: &str,
        alt: Option<String>,
        width_mm: Option<f64>,
    ) -> Option<String> {
        let rel_path = self.write_asset(bytes, ext)?;
        self.next_figure += 1;
        let id = format!("kep-{}", self.next_figure);
        self.figures.insert(
            id.clone(),
            Figure::Asset {
                id: id.clone(),
                path: rel_path,
                mime: mime.into(),
                alt_hu: alt,
                width_mm: width_mm.map(|w| w.clamp(10.0, 170.0)),
            },
        );
        Some(id)
    }
}

/// Resolves Word script runs and typed formulas in a paragraph's items ([`plain_math`]).
fn resolve_plain_math(items: Vec<Item>) -> Vec<Item> {
    type Format = (bool, bool, bool);
    let mut out = Vec::with_capacity(items.len());
    let mut toks: Vec<plain_math::Tok> = Vec::new();
    let mut formats: Vec<Format> = Vec::new();
    let flush = |toks: &mut Vec<plain_math::Tok>, formats: &[Format], out: &mut Vec<Item>| {
        if toks.is_empty() {
            return;
        }
        for piece in plain_math::convert(std::mem::take(toks)) {
            match piece {
                plain_math::Piece::Math(latex) => out.push(Item::Math(latex)),
                plain_math::Piece::Text(text, f) => {
                    let (bold, italic, underline) = formats.get(f).copied().unwrap_or_default();
                    out.push(Item::Text {
                        text,
                        bold,
                        italic,
                        underline,
                    });
                }
            }
        }
    };
    let format_index = |formats: &mut Vec<Format>, f: Format| -> usize {
        formats.iter().position(|x| *x == f).unwrap_or_else(|| {
            formats.push(f);
            formats.len() - 1
        })
    };
    for it in items {
        match it {
            Item::Text {
                text,
                bold,
                italic,
                underline,
            } => {
                let f = format_index(&mut formats, (bold, italic, underline));
                toks.extend(text.chars().map(|c| plain_math::Tok::Char(c, f)));
            }
            Item::Script {
                text,
                sup,
                bold,
                italic,
                underline,
            } => {
                let f = format_index(&mut formats, (bold, italic, underline));
                toks.push(plain_math::Tok::Script(text, sup, f));
            }
            other => {
                flush(&mut toks, &formats, &mut out);
                out.push(other);
            }
        }
    }
    flush(&mut toks, &formats, &mut out);
    out
}

/// The side of a floating picture that text wraps around (`wp:anchor` with square or tight/through wrap); `None` for
/// an inline picture or any other wrap (top-and-bottom, behind or in front of the text).
fn floating_side(d: Node<'_, '_>) -> Option<FigureAlign> {
    let anchor = descendant(d, Ns::Wp, "anchor")?;
    let wraps = anchor
        .children()
        .any(|c| matches!(c.tag_name().name(), "wrapSquare" | "wrapTight" | "wrapThrough"));
    if !wraps {
        return None;
    }
    let pos = child(anchor, Ns::Wp, "positionH");
    let aligned = pos
        .and_then(|p| child(p, Ns::Wp, "align"))
        .and_then(|a| a.text())
        .map(str::trim);
    match aligned {
        Some("left" | "inside") => Some(FigureAlign::Left),
        Some("center") => None,
        Some(_) => Some(FigureAlign::Right),
        None => {
            // An offset: which half of the text column the picture's centre falls in. A page-relative offset
            // includes the left margin (Word's default 25 mm is assumed; the section's own margin is not read here).
            let off = pos
                .and_then(|p| child(p, Ns::Wp, "posOffset"))
                .and_then(|o| o.text())
                .and_then(|t| t.trim().parse::<f64>().ok())
                .map_or(0.0, emu_to_mm);
            let from = pos.and_then(|p| p.attribute("relativeFrom")).unwrap_or("column");
            let left_edge = match from {
                "page" | "leftMargin" | "insideMargin" => off - IMPORT_ASSUMED_MARGIN_MM,
                _ => off,
            };
            let width = child(anchor, Ns::Wp, "extent")
                .and_then(|e| e.attribute("cx"))
                .and_then(|c| c.parse::<f64>().ok())
                .map_or(0.0, emu_to_mm);
            Some(if left_edge + width / 2.0 > IMPORT_TEXT_WIDTH_MM / 2.0 {
                FigureAlign::Right
            } else {
                FigureAlign::Left
            })
        }
    }
}

/// Left margin and text width assumed for a floating picture's position (A4 with Word's 25 mm margins ≈ 160 mm).
const IMPORT_ASSUMED_MARGIN_MM: f64 = 25.0;
const IMPORT_TEXT_WIDTH_MM: f64 = 160.0;

/// All `w:t` text of a node (for structural checks only).
fn c_text(n: Node<'_, '_>) -> String {
    n.descendants()
        .filter(|d| is(*d, Ns::W, "t"))
        .filter_map(|d| d.text())
        .collect()
}

/// A DrawingML drawing that shows something without being a picture: a shape (`wps:wsp`), group, drawing
/// canvas, chart, SmartArt or ink. Matched by element name; these parts have several namespace versions.
fn drawing_has_native_content(d: Node<'_, '_>) -> bool {
    d.descendants().filter(Node::is_element).any(|n| {
        let name = n.tag_name().name();
        let uri = n.tag_name().namespace().unwrap_or_default();
        matches!(name, "wsp" | "wgp" | "wpc" | "chart" | "relIds" | "contentPart")
            && (uri.contains("wordprocessingShape")
                || uri.contains("wordprocessingGroup")
                || uri.contains("wordprocessingCanvas")
                || uri.contains("drawingml/2006/chart")
                || uri.contains("drawingml/2006/diagram")
                || uri.contains("wordprocessingInk")
                || uri.contains("2010/wordml"))
    })
}

/// A VML picture (`w:pict`) made of drawn shapes rather than an embedded image. Word's horizontal rule
/// (`v:rect o:hr="t"`) is a separator, not a figure, and is ignored.
fn vml_has_native_shapes(p: Node<'_, '_>) -> bool {
    p.descendants().filter(|n| in_ns(*n, Ns::V)).any(|n| {
        let name = n.tag_name().name();
        let horizontal_rule = n.attributes().any(|a| {
            a.name() == "hr" && a.namespace().is_some_and(|u| Ns::O.uris().contains(&u)) && a.value() == "t"
        });
        if horizontal_rule {
            return false;
        }
        match name {
            "line" | "polyline" | "oval" | "rect" | "roundrect" | "arc" | "curve" | "group" | "textbox" => {
                true
            }
            // A plain `v:shape` is a picture frame when it holds `v:imagedata` (already handled by the caller).
            "shape" => descendant(n, Ns::V, "imagedata").is_none(),
            _ => false,
        }
    })
}

fn emu_to_mm(emu: f64) -> f64 {
    (emu / 36_000.0 * 10.0).round() / 10.0
}

/// `width:123.4pt;height:…` → millimetres.
fn vml_width_mm(style: &str) -> Option<f64> {
    let w = style
        .split(';')
        .find_map(|kv| kv.trim().strip_prefix("width:"))?
        .trim();
    let (num, unit) = w.split_at(w.find(|c: char| c.is_ascii_alphabetic()).unwrap_or(w.len()));
    let v: f64 = num.trim().parse().ok()?;
    let mm = match unit {
        "pt" | "" => v * 25.4 / 72.0,
        "in" => v * 25.4,
        "cm" => v * 10.0,
        "mm" => v,
        "px" => v * 25.4 / 96.0,
        _ => return None,
    };
    Some((mm * 10.0).round() / 10.0)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

// ------------------------------------------------------------------ typed numbering & point hints

#[derive(Debug, Clone, PartialEq)]
enum Label {
    /// `1.`, `1)`, `1.)`, `2. feladat`; `sub` for `1/a`.
    Problem { label: String, sub: Option<char> },
    /// `3/050528/7.)`: the teacher's problem 3 is problem 7 of an érettségi paper (ADR-024 §2).
    Coded(SourceCode),
    /// `a)`
    Sub(char),
    /// `Megoldás:`
    Solution,
}

/// Matches a typed label at the start of `s`; returns the label and the number of bytes it occupies (including
/// the following whitespace).
fn match_label(s: &str) -> Option<(Label, usize)> {
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() && (b[i] == b' ' || b[i] == b'\t') {
        i += 1;
    }
    let start = i;
    let skip_ws = |mut j: usize| {
        while j < b.len() && (b[j] == b' ' || b[j] == b'\t') {
            j += 1;
        }
        j
    };
    let ends_word = |j: usize| j >= b.len() || (!(b[j] as char).is_alphanumeric() && b[j] < 0x80);
    // Megoldás
    if let Some(rest) = s[start..].strip_prefix("Megoldás") {
        let after = start + "Megoldás".len();
        let r = rest.trim_start_matches([' ', '\t']);
        if r.is_empty() || r.starts_with(':') || r.starts_with('.') {
            let mut j = after;
            j = skip_ws(j);
            if j < b.len() && (b[j] == b':' || b[j] == b'.') {
                j += 1;
            }
            return Some((Label::Solution, skip_ws(j)));
        }
    }
    // source-coded labels (before `1/a`, which would reject them)
    if let Some(c) = hm_store::exam_ref::parse_label(&s[start..]) {
        let raw = s[start..start + c.len].trim_end().to_string();
        return Some((
            Label::Coded(SourceCode {
                raw,
                parsed: c.clone(),
            }),
            start + c.len,
        ));
    }
    // number-led labels
    let digits_end = (start..b.len())
        .find(|&j| !b[j].is_ascii_digit())
        .unwrap_or(b.len());
    if digits_end > start && digits_end - start <= 3 {
        let n: u32 = s[start..digits_end].parse().ok()?;
        if n == 0 || n > 200 {
            return None;
        }
        let mut j = skip_ws(digits_end);
        // 1/a
        if j < b.len() && b[j] == b'/' {
            let k = skip_ws(j + 1);
            if k < b.len()
                && b[k].is_ascii_lowercase()
                && (k + 1 >= b.len() || !b[k + 1].is_ascii_alphabetic())
            {
                let mut e = k + 1;
                if e < b.len() && (b[e] == b')' || b[e] == b'.') {
                    e += 1;
                }
                return Some((
                    Label::Problem {
                        label: format!("{n}."),
                        sub: Some(b[k] as char),
                    },
                    skip_ws(e),
                ));
            }
            return None;
        }
        if j < b.len() && b[j] == b'.' {
            j += 1;
            // 1.)
            if j < b.len() && b[j] == b')' {
                return Some((
                    Label::Problem {
                        label: format!("{n}.)"),
                        sub: None,
                    },
                    skip_ws(j + 1),
                ));
            }
            // 2. feladat
            let k = skip_ws(j);
            let lower = s[k..].to_lowercase();
            if lower.starts_with("feladat") {
                let mut e = k + "feladat".len();
                if ends_word(e) {
                    e = skip_ws(e);
                    if e < b.len() && (b[e] == b':' || b[e] == b'.') {
                        e += 1;
                    }
                    return Some((
                        Label::Problem {
                            label: format!("{n}. feladat"),
                            sub: None,
                        },
                        skip_ws(e),
                    ));
                }
            }
            // 1.
            if j >= b.len() || b[j] == b' ' || b[j] == b'\t' {
                return Some((
                    Label::Problem {
                        label: format!("{n}."),
                        sub: None,
                    },
                    skip_ws(j),
                ));
            }
            return None;
        }
        if j < b.len() && b[j] == b')' {
            return Some((
                Label::Problem {
                    label: format!("{n})"),
                    sub: None,
                },
                skip_ws(j + 1),
            ));
        }
        return None;
    }
    // a)
    if start + 1 < b.len() && b[start].is_ascii_lowercase() && b[start + 1] == b')' {
        return Some((Label::Sub(b[start] as char), skip_ws(start + 2)));
    }
    None
}

/// Removes `(6 pont)` / `(6 p)` hints; returns the cleaned text and the points found.
fn take_points(s: &str) -> (String, Vec<u32>) {
    let mut out = String::with_capacity(s.len());
    let mut points = Vec::new();
    let mut rest = s;
    while let Some(open) = rest.find('(') {
        let after = &rest[open + 1..];
        let inner_end = after.find(')');
        let parsed = inner_end.and_then(|end| {
            let inner = after[..end].trim();
            let digits_end = inner.find(|c: char| !c.is_ascii_digit()).unwrap_or(inner.len());
            if digits_end == 0 {
                return None;
            }
            let unit = inner[digits_end..].trim().trim_end_matches('.');
            let n: u32 = inner[..digits_end].parse().ok()?;
            matches!(unit, "pont" | "p" | "pt").then_some((n, end))
        });
        match parsed {
            Some((n, end)) => {
                points.push(n);
                out.push_str(rest[..open].trim_end());
                rest = &after[end + 1..];
            }
            None => {
                out.push_str(&rest[..=open]);
                rest = after;
            }
        }
    }
    out.push_str(rest);
    (out, points)
}

/// Strips `n` bytes of leading text from the items (text items only).
fn strip_leading(items: &mut Vec<Item>, mut n: usize) {
    while n > 0 {
        let Some(Item::Text { text, .. }) = items.first_mut() else {
            return;
        };
        if text.len() <= n {
            n -= text.len();
            items.remove(0);
        } else {
            let cut = (n..=text.len())
                .find(|&k| text.is_char_boundary(k))
                .unwrap_or(text.len());
            text.replace_range(..cut, "");
            n = 0;
        }
    }
    if let Some(Item::Text { text, .. }) = items.first_mut() {
        let trimmed = text.trim_start().to_string();
        *text = trimmed;
    }
}

fn leading_text(items: &[Item]) -> String {
    let mut s = String::new();
    for it in items {
        match it {
            Item::Text { text, .. } => s.push_str(text),
            _ => break,
        }
    }
    s
}

// ------------------------------------------------------------------ problem building

#[derive(Debug, Default)]
struct SubList {
    start: u32,
    items: Vec<Vec<Block>>,
}

#[derive(Debug, Default)]
struct Section {
    blocks: Vec<Block>,
    list: Option<SubList>,
}

impl Section {
    fn sink(&mut self) -> &mut Vec<Block> {
        match &mut self.list {
            Some(l) if !l.items.is_empty() => {
                let n = l.items.len();
                &mut l.items[n - 1]
            }
            _ => &mut self.blocks,
        }
    }

    fn new_sub(&mut self, letter: char) {
        match &mut self.list {
            Some(l) => l.items.push(Vec::new()),
            None => {
                self.list = Some(SubList {
                    start: u32::from(letter) - u32::from('a') + 1,
                    items: vec![Vec::new()],
                });
            }
        }
    }

    fn bullet(&mut self, blocks: Vec<Block>) {
        let sink = self.sink();
        if let Some(Block::BulletList { items }) = sink.last_mut() {
            items.push(blocks);
        } else {
            sink.push(Block::BulletList { items: vec![blocks] });
        }
    }

    fn finish(mut self) -> Vec<Block> {
        if let Some(l) = self.list.take() {
            self.blocks.push(Block::OrderedList {
                style: ListStyle::LowerAlpha,
                start: l.start.max(1),
                items: l.items,
            });
        }
        self.blocks
    }

    fn is_empty(&self) -> bool {
        self.blocks.is_empty() && self.list.is_none()
    }
}

#[derive(Debug, Default)]
struct Building {
    label: String,
    heading_path: Vec<String>,
    code: Option<SourceCode>,
    statement: Section,
    solution: Section,
    in_solution: bool,
    points: Vec<u32>,
    warnings: Vec<String>,
}

impl Building {
    fn section(&mut self) -> &mut Section {
        if self.in_solution {
            &mut self.solution
        } else {
            &mut self.statement
        }
    }
}

/// Inline items → blocks (paragraphs, display math, figures). Warnings are collected separately.
fn items_to_blocks(items: Vec<Item>, warnings: &mut Vec<String>) -> Vec<Block> {
    let mut blocks = Vec::new();
    // Floating pictures go before the paragraph's first block (`paragraph()` puts them last in `items`).
    let para_start = 0;
    let mut inlines: Vec<Inline> = Vec::new();
    fn flush(inlines: &mut Vec<Inline>, blocks: &mut Vec<Block>) {
        // trim surrounding whitespace and breaks
        while matches!(inlines.last(), Some(Inline::HardBreak)) {
            inlines.pop();
        }
        while matches!(inlines.first(), Some(Inline::HardBreak)) {
            inlines.remove(0);
        }
        if let Some(Inline::Text { text, .. }) = inlines.first_mut() {
            *text = text.trim_start().to_string();
        }
        if let Some(Inline::Text { text, .. }) = inlines.last_mut() {
            *text = text.trim_end().to_string();
        }
        inlines.retain(|i| !matches!(i, Inline::Text { text, .. } if text.is_empty()));
        if !inlines.is_empty() {
            blocks.push(Block::Paragraph(std::mem::take(inlines)));
        }
        inlines.clear();
    }
    for it in items {
        match it {
            Item::Text {
                text,
                bold,
                italic,
                underline,
            } => inlines.push(Inline::Text {
                text,
                bold,
                italic,
                underline,
            }),
            Item::Break => inlines.push(Inline::HardBreak),
            Item::Math(latex) => inlines.push(Inline::Math { latex }),
            Item::Display(latex) => {
                flush(&mut inlines, &mut blocks);
                blocks.push(Block::MathDisplay { latex });
            }
            Item::Figure(id, None) => {
                flush(&mut inlines, &mut blocks);
                blocks.push(Block::Figure {
                    ref_id: id,
                    width_mm: None,
                    align: FigureAlign::Center,
                    caption: Vec::new(),
                    wrap: false,
                });
            }
            // A floating picture belongs before everything of its paragraph, which flows beside it.
            Item::Figure(id, Some(side)) => blocks.insert(
                para_start,
                Block::Figure {
                    ref_id: id,
                    width_mm: None,
                    align: side,
                    caption: Vec::new(),
                    wrap: true,
                },
            ),
            Item::Warning(w) => {
                if !warnings.contains(&w) {
                    warnings.push(w);
                }
            }
            Item::Script { text, .. } => inlines.push(Inline::Text {
                text,
                bold: false,
                italic: false,
                underline: false,
            }),
            Item::Block(b) => {
                flush(&mut inlines, &mut blocks);
                blocks.push(b);
            }
            // Drawings are turned into figures at the end of their paragraph (`finish_items`).
            Item::Drawing(..) => {}
        }
    }
    flush(&mut inlines, &mut blocks);
    blocks
}

fn letter(n: u32) -> char {
    char::from_u32(u32::from('a') + (n.saturating_sub(1) % 26)).unwrap_or('a')
}

fn format_counter(n: u32, fmt: &str) -> String {
    match fmt {
        "lowerLetter" => letter(n).to_string(),
        "upperLetter" => letter(n).to_ascii_uppercase().to_string(),
        "lowerRoman" | "upperRoman" => {
            let r = roman(n);
            if fmt == "lowerRoman" { r.to_lowercase() } else { r }
        }
        _ => n.to_string(),
    }
}

fn roman(mut n: u32) -> String {
    const T: [(u32, &str); 13] = [
        (1000, "M"),
        (900, "CM"),
        (500, "D"),
        (400, "CD"),
        (100, "C"),
        (90, "XC"),
        (50, "L"),
        (40, "XL"),
        (10, "X"),
        (9, "IX"),
        (5, "V"),
        (4, "IV"),
        (1, "I"),
    ];
    let mut s = String::new();
    for (v, r) in T {
        while n >= v {
            s.push_str(r);
            n -= v;
        }
    }
    s
}

enum ParaKind {
    Problem {
        label: String,
        sub: Option<char>,
        code: Option<SourceCode>,
    },
    Sub(char),
    Bullet,
    Solution,
    Continue,
}

struct Splitter<'n> {
    numbering: &'n Numbering,
    counters: HashMap<u32, [u32; 9]>,
    current: Option<Building>,
    done: Vec<Building>,
    preamble: Vec<Block>,
    preamble_warnings: Vec<String>,
    headings: Vec<HeadingEntry>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HeadingHow {
    /// Word heading style / outline level.
    Style(u8),
    /// `II. Mértani sorozat`.
    Roman,
    /// Whole paragraph bold or underlined.
    Format,
}

#[derive(Debug, Clone)]
struct HeadingEntry {
    rank: u8,
    how: HeadingHow,
    text: String,
}

/// A paragraph that looks like a section heading (ADR-025 §3).
#[derive(Debug, Clone)]
struct HeadingShape {
    text: String,
    how: HeadingHow,
}

fn roman_value(s: &str) -> Option<u32> {
    if s.is_empty() || s.len() > 6 {
        return None;
    }
    let mut total = 0;
    let mut prev = 0;
    for c in s.chars().rev() {
        let v = match c {
            'I' => 1,
            'V' => 5,
            'X' => 10,
            'L' => 50,
            _ => return None,
        };
        if v < prev {
            total -= v;
        } else {
            total += v;
            prev = v;
        }
    }
    (1..=49).contains(&total).then_some(total)
}

/// Splits `II. Mértani sorozat` into the title (roman numeral and its punctuation removed).
fn strip_roman(text: &str) -> Option<&str> {
    let end = text.find(|c: char| !matches!(c, 'I' | 'V' | 'X' | 'L'))?;
    roman_value(&text[..end])?;
    let rest = text[end..].strip_prefix(['.', ')'])?;
    if !rest.starts_with([' ', '\t']) {
        return None;
    }
    let rest = rest.trim_start();
    rest.chars().next().filter(|c| c.is_uppercase())?;
    Some(rest)
}

/// Pure shape check: is this paragraph, taken alone, a heading candidate? Problem labels always win.
fn heading_shape(para: &Para) -> Option<HeadingShape> {
    if para.num.is_some() && para.heading.is_none() {
        return None;
    }
    let mut text = String::new();
    let (mut all_bold, mut all_underline) = (true, true);
    for it in &para.items {
        match it {
            Item::Text {
                text: t,
                bold,
                underline,
                ..
            } => {
                text.push_str(t);
                if !t.trim().is_empty() {
                    all_bold &= *bold;
                    all_underline &= *underline;
                }
            }
            _ => return None,
        }
    }
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.is_empty() || match_label(&text).is_some() {
        return None;
    }
    let text = text
        .strip_suffix(':')
        .map_or(text.as_str(), str::trim_end)
        .to_string();
    if text.is_empty() || text.chars().count() > 80 {
        return None;
    }
    if text.ends_with(['.', '?', '!', '…', ',', ';']) {
        return None;
    }
    if text.contains(['=', '<', '>', '^', '$', '\\', '∑', '∫', '√', '≤', '≥', '≠', '±']) {
        return None;
    }
    if !take_points(&text).1.is_empty() {
        return None;
    }
    let roman = strip_roman(&text).map(str::to_string);
    let how = if let Some(l) = para.heading {
        HeadingHow::Style(l)
    } else if roman.is_some() {
        HeadingHow::Roman
    } else if (all_bold || all_underline) && text.chars().next().is_some_and(char::is_uppercase) {
        HeadingHow::Format
    } else {
        return None;
    };
    Some(HeadingShape {
        text: roman.unwrap_or(text),
        how,
    })
}

/// Titles of a test or worksheet rather than a topic (also applied to file names): kind of paper, class, group, date or name line.
pub(crate) fn is_sheet_title(text: &str) -> bool {
    let folded = hm_math_core::fold(text);
    const WORDS: &[&str] = &[
        "dolgozat",
        "temazaro",
        "feladatlap",
        "felmero",
        "zarthelyi",
        "szamonkeres",
        "gyakorlolap",
        "hazi feladat",
        "csoport",
        "osztaly",
        "nev:",
        "datum",
    ];
    if WORDS.iter().any(|w| folded.contains(w)) {
        return true;
    }
    // A class code ("10.B", "9. c") or a school year ("2024/25", "2025.").
    let tokens: Vec<&str> = folded.split_whitespace().collect();
    let class_code = |t: &str, next: Option<&&str>| {
        let digits = t.chars().take_while(char::is_ascii_digit).count();
        if !(1..=2).contains(&digits) {
            return false;
        }
        let rest = &t[digits..];
        let letter = |s: &str| s.chars().count() == 1 && s.chars().all(|c| c.is_ascii_lowercase());
        rest.strip_prefix('.')
            .is_some_and(|r| letter(r) || (r.is_empty() && next.is_some_and(|n| letter(n))))
    };
    let year = |t: &str| {
        let digits = t.chars().take_while(char::is_ascii_digit).count();
        digits == 4 && t[..4].starts_with("20")
    };
    tokens
        .iter()
        .enumerate()
        .any(|(i, t)| class_code(t, tokens.get(i + 1)) || year(t))
}

fn is_blank(p: &Para) -> bool {
    p.items.iter().all(|i| match i {
        Item::Text { text, .. } => text.trim().is_empty(),
        Item::Break => true,
        _ => false,
    })
}

impl Splitter<'_> {
    /// Would this paragraph open a problem (without touching the counters)?
    fn starts_problem(&self, p: &Para) -> bool {
        if let Some((id, ilvl)) = p.num
            && let Some(level) = self.numbering.level(id, ilvl)
            && level.fmt != "none"
        {
            return ilvl == 0 && !matches!(level.fmt.as_str(), "bullet" | "lowerLetter" | "upperLetter");
        }
        matches!(
            match_label(&leading_text(&p.items)),
            Some((Label::Problem { .. } | Label::Coded(_), _))
        )
    }

    /// Bold/underlined-only headings are accepted only when the next real paragraph opens a problem (or is
    /// itself such a heading), so emphasised lines inside a statement stay with their problem.
    fn heading_follows(&self, rest: &[Para]) -> bool {
        for p in rest {
            if is_blank(p) {
                continue;
            }
            if self.starts_problem(p) {
                return true;
            }
            if heading_shape(p).is_none() {
                return false;
            }
        }
        false
    }

    fn heading_of(&self, para: &Para, rest: &[Para]) -> Option<HeadingShape> {
        if let Some(t) = self.numbered_title(para, rest) {
            return Some(t);
        }
        let shape = heading_shape(para)?;
        (shape.how != HeadingHow::Format || self.heading_follows(rest)).then_some(shape)
    }

    /// A bold, title-like line with a typed number (`12. Sorozatok összefoglalás`) right before source-coded
    /// problems (`1/050528/7.)`) is the sheet's title, not problem 12.
    fn numbered_title(&self, para: &Para, rest: &[Para]) -> Option<HeadingShape> {
        if para.num.is_some() {
            return None;
        }
        let lead = leading_text(&para.items);
        let (Label::Problem { sub: None, .. }, n) = match_label(&lead)? else {
            return None;
        };
        let all_bold = para.items.iter().all(|it| match it {
            Item::Text { text, bold, .. } => *bold || text.trim().is_empty(),
            _ => false,
        });
        let title = lead[n..].split_whitespace().collect::<Vec<_>>().join(" ");
        if !all_bold
            || !(3..=80).contains(&title.chars().count())
            || !title.chars().next().is_some_and(char::is_uppercase)
            || title.ends_with(['.', '?', '!', ':', ',', ';'])
            || !take_points(&title).1.is_empty()
        {
            return None;
        }
        let next = rest.iter().find(|p| !is_blank(p))?;
        matches!(
            match_label(&leading_text(&next.items)),
            Some((Label::Coded(_), _))
        )
        .then_some(HeadingShape {
            text: title,
            how: HeadingHow::Format,
        })
    }

    fn apply_heading(&mut self, h: HeadingShape) {
        // A worksheet title ("Témazáró dolgozat – 10.B") is not a topic: it is dropped like before, not recorded.
        if is_sheet_title(&h.text) {
            return;
        }
        let top = self.headings.last().map_or(0, |e| e.rank);
        let rank = match h.how {
            HeadingHow::Style(l) => l,
            how => self
                .headings
                .iter()
                .find(|e| e.how == how)
                // a roman title outranks plain bold sub-headings
                .or_else(|| {
                    (how == HeadingHow::Roman)
                        .then(|| self.headings.iter().find(|e| e.how == HeadingHow::Format))
                        .flatten()
                })
                .map_or(top.saturating_add(1).min(9), |e| e.rank),
        };
        while self.headings.last().is_some_and(|e| e.rank >= rank) {
            self.headings.pop();
        }
        self.headings.push(HeadingEntry {
            rank,
            how: h.how,
            text: h.text,
        });
    }

    fn heading_path(&self) -> Vec<String> {
        self.headings.iter().map(|e| e.text.clone()).collect()
    }

    fn classify(&mut self, para: &mut Para) -> ParaKind {
        if let Some((num_id, ilvl)) = para.num
            && let Some(level) = self.numbering.level(num_id, ilvl).cloned()
            && level.fmt != "none"
        {
            let ilvl_idx = usize::from(ilvl.min(8));
            let counters = self.counters.entry(num_id).or_insert([0; 9]);
            counters[ilvl_idx] = if counters[ilvl_idx] == 0 {
                level.start
            } else {
                counters[ilvl_idx] + 1
            };
            for c in counters.iter_mut().skip(ilvl_idx + 1) {
                *c = 0;
            }
            let n = counters[ilvl_idx];
            let snapshot = *counters;
            if level.fmt == "bullet" {
                return ParaKind::Bullet;
            }
            if matches!(level.fmt.as_str(), "lowerLetter" | "upperLetter") || ilvl > 0 {
                return ParaKind::Sub(letter(n));
            }
            let mut label = level.text.clone();
            for (k, value) in snapshot.iter().enumerate() {
                let token = format!("%{}", k + 1);
                if label.contains(&token) {
                    let fmt = if k == ilvl_idx {
                        level.fmt.as_str()
                    } else {
                        "decimal"
                    };
                    label = label.replace(&token, &format_counter(*value, fmt));
                }
            }
            let label = if label.trim().is_empty() {
                format!("{n}.")
            } else {
                label.trim().to_string()
            };
            return ParaKind::Problem {
                label,
                sub: None,
                code: None,
            };
        }
        let lead = leading_text(&para.items);
        match match_label(&lead) {
            Some((label, consumed)) => {
                strip_leading(&mut para.items, consumed);
                match label {
                    Label::Problem { label, sub } => ParaKind::Problem {
                        label,
                        sub,
                        code: None,
                    },
                    Label::Coded(code) => ParaKind::Problem {
                        label: format!("{}.", code.parsed.own_number),
                        sub: None,
                        code: Some(code),
                    },
                    Label::Sub(c) => ParaKind::Sub(c),
                    Label::Solution => ParaKind::Solution,
                }
            }
            None => ParaKind::Continue,
        }
    }

    fn push(&mut self, mut para: Para, rest: &[Para]) {
        if let Some(h) = self.heading_of(&para, rest) {
            if para.num.is_some() {
                // keep the list counters in step
                let _ = self.classify(&mut para.clone());
            }
            self.apply_heading(h);
            return;
        }
        let kind = self.classify(&mut para);
        // point hints
        let mut points = Vec::new();
        for it in &mut para.items {
            if let Item::Text { text, .. } = it
                && text.contains('(')
            {
                let (clean, found) = take_points(text);
                if !found.is_empty() {
                    *text = clean;
                    points.extend(found);
                }
            }
        }
        let mut warnings = Vec::new();
        let blocks = items_to_blocks(para.items, &mut warnings);
        match kind {
            ParaKind::Problem { label, sub, code } => {
                if let Some(done) = self.current.take() {
                    self.done.push(done);
                }
                let mut b = Building {
                    label,
                    code,
                    heading_path: self.heading_path(),
                    ..Default::default()
                };
                if let Some(letter) = sub {
                    b.statement.new_sub(letter);
                }
                b.statement.sink().extend(blocks);
                b.points.extend(points);
                b.warnings.extend(warnings);
                self.current = Some(b);
            }
            ParaKind::Sub(letter) => {
                let path = self.heading_path();
                let cur = self.current.get_or_insert_with(|| Building {
                    label: "1.".into(),
                    heading_path: path,
                    ..Default::default()
                });
                let section = cur.section();
                section.new_sub(letter);
                section.sink().extend(blocks);
                cur.points.extend(points);
                cur.warnings.extend(warnings);
            }
            ParaKind::Solution => match self.current.as_mut() {
                Some(cur) => {
                    cur.in_solution = true;
                    cur.solution.sink().extend(blocks);
                    cur.warnings.extend(warnings);
                }
                None => {
                    self.preamble.extend(blocks);
                    self.preamble_warnings.extend(warnings);
                }
            },
            ParaKind::Bullet => match self.current.as_mut() {
                Some(cur) => {
                    if !blocks.is_empty() {
                        cur.section().bullet(blocks);
                    }
                    cur.points.extend(points);
                    cur.warnings.extend(warnings);
                }
                None => {
                    self.preamble.extend(blocks);
                    self.preamble_warnings.extend(warnings);
                }
            },
            ParaKind::Continue => match self.current.as_mut() {
                Some(cur) => {
                    cur.section().sink().extend(blocks);
                    cur.points.extend(points);
                    cur.warnings.extend(warnings);
                }
                None => {
                    self.preamble.extend(blocks);
                    self.preamble_warnings.extend(warnings);
                }
            },
        }
    }
}

/// Reads a `.docx` package (bytes) into staged problems; images go to `<assets_root>/import/`.
pub fn import_docx_bytes(bytes: &[u8], assets_root: &Path) -> Result<WordImport, WordImportError> {
    let zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| WordImportError::Unreadable)?;
    let mut pkg = Package { zip };

    // main part from the package relationships (default word/document.xml)
    let main = pkg
        .read_text("_rels/.rels")
        .and_then(|t| {
            let doc = parse_xml(&t)?;
            doc.descendants()
                .filter(|n| n.tag_name().name() == "Relationship")
                .find(|n| {
                    n.attribute("Type")
                        .is_some_and(|t| t.ends_with("/officeDocument"))
                })
                .and_then(|n| n.attribute("Target"))
                .map(|t| resolve_part("", t))
        })
        .unwrap_or_else(|| "word/document.xml".into());
    let (dir, file) = main.rsplit_once('/').unwrap_or(("", main.as_str()));
    let rels_name = if dir.is_empty() {
        format!("_rels/{file}.rels")
    } else {
        format!("{dir}/_rels/{file}.rels")
    };
    let rels_text = pkg.read_text(&rels_name);
    let rels = rels_text
        .as_deref()
        .map(|t| parse_rels(t, dir))
        .unwrap_or_default();
    let external = rels_text.as_deref().map(parse_external_rels).unwrap_or_default();
    let numbering = rels_target(&rels_name, &mut pkg, dir, "/numbering")
        .and_then(|p| pkg.read_text(&p))
        .map(|t| Numbering::parse(&t))
        .unwrap_or_default();
    let styles = rels_target(&rels_name, &mut pkg, dir, "/styles")
        .and_then(|p| pkg.read_text(&p))
        .map(|t| Styles::parse(&t))
        .unwrap_or_default();
    let doc_text = pkg.read_text(&main).ok_or(WordImportError::Unreadable)?;
    let doc = parse_xml(&doc_text).ok_or(WordImportError::Unreadable)?;
    let body = doc
        .root_element()
        .children()
        .find(|c| is(*c, Ns::W, "body"))
        .ok_or(WordImportError::Unreadable)?;

    let shapetypes = shapes::collect_shapetypes(doc.root_element());
    let mut walker = Walker {
        pkg: &mut pkg,
        rels,
        external,
        styles,
        numbering: &numbering,
        shapetypes,
        assets_root: assets_root.to_path_buf(),
        figures: HashMap::new(),
        next_figure: 0,
        saw_table: false,
        io_error: false,
    };
    let mut paras = Vec::new();
    walker.body(body, &mut paras);
    if walker.io_error {
        return Err(WordImportError::AssetWrite);
    }
    let figures = std::mem::take(&mut walker.figures);
    let saw_table = walker.saw_table;

    let mut splitter = Splitter {
        numbering: &numbering,
        counters: HashMap::new(),
        current: None,
        done: Vec::new(),
        preamble: Vec::new(),
        preamble_warnings: Vec::new(),
        headings: Vec::new(),
    };
    for i in 0..paras.len() {
        let p = std::mem::take(&mut paras[i]);
        splitter.push(p, &paras[i + 1..]);
    }
    if let Some(cur) = splitter.current.take() {
        splitter.done.push(cur);
    }
    let mut result = WordImport::default();
    let final_path = splitter.heading_path();
    let mut buildings = splitter.done;
    if buildings.is_empty() {
        if !splitter.preamble.is_empty() {
            buildings.push(Building {
                label: "1.".into(),
                heading_path: final_path,
                statement: Section {
                    blocks: std::mem::take(&mut splitter.preamble),
                    list: None,
                },
                warnings: std::mem::take(&mut splitter.preamble_warnings),
                ..Default::default()
            });
            result.warnings_hu.push(NO_NUMBERING_HU.into());
        }
    } else {
        if !splitter.preamble.is_empty() {
            result.warnings_hu.push(PREAMBLE_HU.into());
        }
        for w in std::mem::take(&mut splitter.preamble_warnings) {
            if !result.warnings_hu.contains(&w) {
                result.warnings_hu.push(w);
            }
        }
    }
    if saw_table {
        result.warnings_hu.push(TABLE_HU.into());
    }
    for b in buildings {
        if b.statement.is_empty() && b.solution.is_empty() {
            continue;
        }
        result.problems.push(finish_problem(b, &figures));
    }
    Ok(result)
}

/// Target part of the main document's relationship whose type ends with `type_suffix`.
fn rels_target(rels_name: &str, pkg: &mut Package<'_>, dir: &str, type_suffix: &str) -> Option<String> {
    let text = pkg.read_text(rels_name)?;
    let doc = parse_xml(&text)?;
    doc.descendants()
        .filter(|n| n.tag_name().name() == "Relationship")
        .find(|n| n.attribute("Type").is_some_and(|t| t.ends_with(type_suffix)))
        .and_then(|n| n.attribute("Target"))
        .map(|t| resolve_part(dir, t))
}

fn finish_problem(b: Building, figures: &HashMap<String, Figure>) -> ImportedProblem {
    let mut warnings = Vec::new();
    for w in b.warnings {
        if !warnings.contains(&w) {
            warnings.push(w);
        }
    }
    let content = hm_math_core::doc::normalize_doc(&hm_math_core::doc::to_json(&b.statement.finish()));
    let solution_blocks = b.solution.finish();
    let solution = (!solution_blocks.is_empty())
        .then(|| hm_math_core::doc::normalize_doc(&hm_math_core::doc::to_json(&solution_blocks)));
    for w in content
        .warnings
        .iter()
        .chain(solution.iter().flat_map(|s| s.warnings.iter()))
    {
        if !warnings.contains(&w.message_hu) {
            warnings.push(w.message_hu.clone());
        }
    }
    let mut refs = hm_math_core::doc::figure_refs(&content.doc);
    if let Some(s) = &solution {
        refs.extend(hm_math_core::doc::figure_refs(&s.doc));
    }
    let mut diagrams = Vec::new();
    for r in refs {
        if let Some(f) = figures.get(&r)
            && !diagrams.iter().any(|d: &Figure| d.id() == r)
        {
            diagrams.push(f.clone());
        }
    }
    let points = (!b.points.is_empty()).then(|| b.points.iter().sum());
    ImportedProblem {
        label: b.label,
        content_doc: content.doc,
        solution_doc: solution.map(|s| s.doc),
        diagrams,
        points,
        warnings_hu: warnings,
        source_code: b.code,
        heading_path: b.heading_path,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sheet_titles_are_not_topics() {
        for t in [
            "Témazáró dolgozat – 10.B",
            "Röpdolgozat",
            "A csoport",
            "9. c osztály",
            "Felmérő 2024/25",
            "Név:",
            "11.A",
        ] {
            assert!(is_sheet_title(t), "{t}");
        }
        for t in [
            "Halmazok",
            "Mértani sorozat",
            "Logikai szita",
            "Szöveges feladatok",
            "Pitagorasz-tétel",
        ] {
            assert!(!is_sheet_title(t), "{t}");
        }
    }

    #[test]
    fn typed_labels() {
        let p = |s: &str| match_label(s).map(|(l, n)| (l, s[n..].to_string()));
        assert_eq!(
            p("1. Oldd meg!"),
            Some((
                Label::Problem {
                    label: "1.".into(),
                    sub: None
                },
                "Oldd meg!".into()
            ))
        );
        assert_eq!(
            p("12) Számítsd ki"),
            Some((
                Label::Problem {
                    label: "12)".into(),
                    sub: None
                },
                "Számítsd ki".into()
            ))
        );
        assert_eq!(
            p("3.) Mennyi"),
            Some((
                Label::Problem {
                    label: "3.)".into(),
                    sub: None
                },
                "Mennyi".into()
            ))
        );
        assert_eq!(
            p("2. feladat: Egy kocka"),
            Some((
                Label::Problem {
                    label: "2. feladat".into(),
                    sub: None
                },
                "Egy kocka".into()
            ))
        );
        assert_eq!(
            p("1/a Bontsd"),
            Some((
                Label::Problem {
                    label: "1.".into(),
                    sub: Some('a')
                },
                "Bontsd".into()
            ))
        );
        assert_eq!(p("b) x = ?"), Some((Label::Sub('b'), "x = ?".into())));
        assert_eq!(p("Megoldás: x = 2"), Some((Label::Solution, "x = 2".into())));
        assert_eq!(p("3.5 cm hosszú"), None);
        assert_eq!(p("2023-ban"), None);
        assert_eq!(p("Az a) részben"), None);
    }

    #[test]
    fn point_hints_are_taken_out() {
        assert_eq!(
            take_points("Oldd meg az egyenletet! (6 pont)"),
            ("Oldd meg az egyenletet!".into(), vec![6])
        );
        assert_eq!(
            take_points("(lásd az ábrát) (2 p)"),
            ("(lásd az ábrát)".into(), vec![2])
        );
        assert_eq!(take_points("f(x) = 2"), ("f(x) = 2".into(), vec![]));
    }

    #[test]
    fn helpers() {
        assert_eq!(resolve_part("word", "media/image1.png"), "word/media/image1.png");
        assert_eq!(resolve_part("word", "../customXml/x.xml"), "customXml/x.xml");
        assert_eq!(resolve_part("word", "/word/media/a.png"), "word/media/a.png");
        assert_eq!(vml_width_mm("width:72pt;height:10pt"), Some(25.4));
        assert_eq!(format_counter(4, "upperRoman"), "IV");
    }
}
