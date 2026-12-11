//! Shared preparation for both exporters: select the group, parse documents into typed blocks, resolve figures.

use std::collections::HashMap;

use hm_diagrams::{DiagramError, DiagramSpec, RenderedDiagram};
use hm_math_core::doc::{Block, DocError, Inline, ListStyle};
use hm_store::model::{
    Figure, HeaderLayout, PointsPlacement, PrintPrefs, ScoringGuide, SheetItem, TaskNumberStyle, Worksheet,
    group_label,
};
use serde_json::Value;

use crate::answer::TaskAnswers;
use crate::images::{self, ImageKind};
use crate::page::DEFAULT_FIGURE_WIDTH_MM;
use crate::{AssetSource, ExportError, ExportWarning, Variant, WarningCode};

/// The functions the exporters borrow from other crates. Production code always uses [`Engines::REAL`]; unit tests
/// may substitute fixtures while the real implementations are still being written.
#[derive(Clone, Copy)]
pub(crate) struct Engines {
    pub parse: fn(&Value) -> Result<Vec<Block>, DocError>,
    pub to_typst: fn(&str) -> String,
    pub to_omml: fn(&str, bool) -> String,
    pub to_plain_text: fn(&str) -> String,
    pub render_diagram: fn(&DiagramSpec) -> Result<RenderedDiagram, DiagramError>,
}

impl Engines {
    pub const REAL: Engines = Engines {
        parse: hm_math_core::doc::parse,
        to_typst: hm_math_core::to_typst,
        to_omml: hm_math_core::to_omml,
        to_plain_text: hm_math_core::to_plain_text,
        render_diagram: hm_diagrams::render,
    };
}

/// A sheet ready for typesetting.
#[derive(Debug, Clone)]
pub(crate) struct Sheet {
    pub title: String,
    pub subtitle: String,
    pub date: String,
    /// `A`, `B`, … — `None` when the sheet has a single version.
    pub group_label: Option<String>,
    pub solutions: bool,
    pub total_points: u32,
    pub tasks: Vec<Task>,
    pub two_columns: bool,
    /// The student-sheet header (sheet override or the document type's layout, ADR-018).
    pub header: HeaderLayout,
    pub style: PrintStyle,
}

/// The print preferences the exporters need (already clamped).
#[derive(Debug, Clone)]
pub(crate) struct PrintStyle {
    pub number_style: TaskNumberStyle,
    pub points_placement: PointsPlacement,
    pub show_source_on_student_sheet: bool,
    pub font_size_pt: f64,
    pub school_name: String,
    pub teacher_name: String,
    pub time_minutes: u16,
    pub page_numbers: bool,
}

impl PrintStyle {
    pub fn from_prefs(p: &PrintPrefs) -> Self {
        Self {
            number_style: p.number_style,
            points_placement: p.points_placement,
            show_source_on_student_sheet: p.show_source_on_student_sheet,
            font_size_pt: f64::from(p.font_size_pt.clamp(10, 13)),
            school_name: clean_text(&p.school_name),
            teacher_name: clean_text(&p.teacher_name),
            time_minutes: p.time_minutes.min(600),
            page_numbers: p.page_numbers,
        }
    }

    /// The preferences with the document type's number style / points placement overrides applied.
    pub fn from_prefs_for(p: &PrintPrefs, def: &hm_store::model::DocTypeDef) -> Self {
        let mut s = Self::from_prefs(p);
        if let Some(n) = def.number_style {
            s.number_style = n;
        }
        if let Some(pp) = def.points_placement {
            s.points_placement = pp;
        }
        s
    }

    /// `1. feladat` / `1.` / `1)`.
    pub fn task_label(&self, number: u32) -> String {
        match self.number_style {
            TaskNumberStyle::Feladat => format!("{number}. feladat"),
            TaskNumberStyle::Number => format!("{number}."),
            TaskNumberStyle::Paren => format!("{number})"),
        }
    }
}

impl Sheet {
    /// Teacher-facing title of the solutions sheet: `Modellmegoldás` (+ ` – A csoport`).
    pub fn solutions_title(&self) -> String {
        match &self.group_label {
            Some(l) => format!("Modellmegoldás – {l} csoport"),
            None => "Modellmegoldás".to_string(),
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Task {
    /// 1-based position on the sheet.
    pub number: u32,
    pub points: Option<u32>,
    pub body: Vec<Block>,
    /// Solutions variant only: `None` = no solution written yet.
    pub solution: Option<Vec<Block>>,
    pub source_label: Option<String>,
    /// Figures by id.
    pub figures: HashMap<String, ResolvedFigure>,
    /// Student sheets only: the effective answer spaces, per sub-part and at the end (already clamped, ADR-019).
    pub answers: TaskAnswers,
    /// Solutions variant only: the official scoring guide (ADR-020); rendered instead of `solution`.
    pub guide: Option<GuideView>,
}

/// The official scoring guide with every cell parsed into blocks (ADR-020).
#[derive(Debug, Clone)]
pub(crate) struct GuideView {
    pub parts: Vec<GuidePartView>,
    pub notes: Vec<Vec<Block>>,
}

#[derive(Debug, Clone)]
pub(crate) struct GuidePartView {
    pub label: Option<String>,
    pub total_points: u32,
    pub solutions: Vec<GuideSolutionView>,
}

#[derive(Debug, Clone)]
pub(crate) struct GuideSolutionView {
    pub title: Option<String>,
    pub rows: Vec<GuideRowView>,
    pub remarks: Vec<Vec<Block>>,
}

#[derive(Debug, Clone)]
pub(crate) struct GuideRowView {
    pub content: Vec<Block>,
    pub points_text: String,
    pub note: Vec<Block>,
    pub unit_break: bool,
}

impl GuideView {
    /// Every block list of the guide (figure references).
    fn all_blocks(&self) -> Vec<&[Block]> {
        let mut out: Vec<&[Block]> = self.notes.iter().map(Vec::as_slice).collect();
        for p in &self.parts {
            for s in &p.solutions {
                for r in &s.rows {
                    out.push(&r.content);
                    out.push(&r.note);
                }
                out.extend(s.remarks.iter().map(Vec::as_slice));
            }
        }
        out
    }
}

/// Parses the guide's Markdown-math cells (ADR-020).
fn guide_view(
    g: &ScoringGuide,
    number: u32,
    engines: &Engines,
    warnings: &mut Vec<ExportWarning>,
) -> GuideView {
    let mut md = |text: &str| -> Vec<Block> {
        if text.trim().is_empty() {
            return Vec::new();
        }
        let doc = hm_math_core::doc::from_markdown_math(text).doc;
        parse_doc(&doc, number, engines, warnings)
    };
    GuideView {
        parts: g
            .parts
            .iter()
            .map(|p| GuidePartView {
                label: p.label.as_deref().map(clean_text).filter(|l| !l.is_empty()),
                total_points: p.total_points,
                solutions: p
                    .solutions
                    .iter()
                    .map(|s| GuideSolutionView {
                        title: s.title.as_deref().map(clean_text).filter(|t| !t.is_empty()),
                        rows: s
                            .rows
                            .iter()
                            .map(|r| GuideRowView {
                                content: md(&r.content_md),
                                // Never wrapped: `1-1 pont` stays on one line in the narrow column.
                                points_text: clean_text(&r.points_text)
                                    .replace(' ', "\u{a0}")
                                    .replace('-', "\u{2011}"),
                                note: md(r.note_md.as_deref().unwrap_or_default()),
                                unit_break: r.unit_break,
                            })
                            .collect(),
                        remarks: s.remarks_md.iter().map(|m| md(m)).collect(),
                    })
                    .collect(),
            })
            .collect(),
        notes: g.notes_md.iter().map(|m| md(m)).collect(),
    }
}

#[derive(Debug, Clone)]
pub(crate) struct ResolvedFigure {
    pub data: FigureData,
    /// Print width (before clamping to the column width).
    pub width_mm: f64,
    pub alt: String,
}

#[derive(Debug, Clone)]
pub(crate) enum FigureData {
    /// Vector figure (parametric diagram or SVG asset). Size in CSS px (96 dpi user units).
    Svg { svg: String, width: f64, height: f64 },
    /// PNG / JPEG asset with its pixel size.
    Raster {
        bytes: Vec<u8>,
        kind: ImageKind,
        width_px: u32,
        height_px: u32,
    },
    /// Could not be produced; printed as a neutral box (aspect ratio 2:1).
    Placeholder,
}

impl ResolvedFigure {
    /// Height/width ratio for layout.
    pub fn aspect(&self) -> f64 {
        let r = match &self.data {
            FigureData::Svg { width, height, .. } => height / width,
            FigureData::Raster {
                width_px, height_px, ..
            } => f64::from(*height_px) / f64::from(*width_px),
            FigureData::Placeholder => 0.5,
        };
        if r.is_finite() && r > 0.0 { r } else { 0.5 }
    }
}

/// Builds the sheet for one variant. Warnings are appended to `warnings`.
pub(crate) fn prepare(
    ws: &Worksheet,
    variant: Variant,
    prefs: &PrintPrefs,
    assets: &dyn AssetSource,
    engines: &Engines,
    warnings: &mut Vec<ExportWarning>,
) -> Result<Sheet, ExportError> {
    let items = ws.doc.group_items(variant.group);
    if items.is_empty() {
        return Err(ExportError::EmptyGroup);
    }
    let label = group_label(variant.group, ws.doc.groups.len());
    let mut tasks = Vec::with_capacity(items.len());
    for (i, item) in items.iter().enumerate() {
        let number = u32::try_from(i + 1).unwrap_or(u32::MAX);
        let mut task = prepare_task(
            item,
            number,
            variant.solutions,
            prefs.compact_solution_statements,
            assets,
            engines,
            warnings,
        );
        // Solution sheets use the answer spaces only for their keys (ADR-027 §2).
        let parts = sub_part_map(&task.body).count();
        task.answers = crate::answer::resolve(item, ws, prefs, parts);
        tasks.push(task);
    }
    let total_points = items.iter().filter_map(|it| it.points).sum();
    let def = prefs.doc_type(&ws.doc_type);
    let mut header = ws.doc.header_layout.clone().unwrap_or_else(|| def.header.clone());
    header.sanitize();
    Ok(Sheet {
        title: clean_text(&ws.title),
        subtitle: clean_text(&ws.doc.subtitle),
        date: clean_text(&ws.doc.date),
        group_label: label,
        solutions: variant.solutions,
        total_points,
        tasks,
        two_columns: ws.doc.layout.two_columns || def.two_columns,
        header,
        style: PrintStyle::from_prefs_for(prefs, &def),
    })
}

fn prepare_task(
    item: &SheetItem,
    number: u32,
    solutions: bool,
    compact_solutions: bool,
    assets: &dyn AssetSource,
    engines: &Engines,
    warnings: &mut Vec<ExportWarning>,
) -> Task {
    let mut body = parse_doc(&item.content_doc, number, engines, warnings);
    if solutions && compact_solutions {
        body = compact_statement(&body);
    }
    // The official guide is parsed on both sheets: its figures must never be appended to the student's statement.
    let guide = item
        .scoring_guide
        .as_ref()
        .filter(|g| !g.is_empty())
        .map(|g| guide_view(g, number, engines, warnings));
    let solution = if solutions {
        item.solution_doc
            .as_ref()
            .map(|d| hm_math_core::doc::normalize_solution_blocks(parse_doc(d, number, engines, warnings)))
            .filter(|b| !hm_math_core::doc::is_effectively_empty(b))
    } else {
        None
    };

    // Only resolve and export figures that are actually referenced in the document(s), matching on-screen preview:
    // a figure deleted from the text must never ghost-reappear in the exported PDF/DOCX.
    let mut referenced = Vec::new();
    collect_figure_refs(&body, &mut referenced);
    if let Some(sol) = &solution {
        collect_figure_refs(sol, &mut referenced);
    }
    if let Some(g) = &guide {
        for blocks in g.all_blocks() {
            collect_figure_refs(blocks, &mut referenced);
        }
    }
    let mut figures = HashMap::new();
    for fig in &item.diagrams {
        if referenced.iter().any(|r| r == fig.id()) {
            figures.insert(
                fig.id().to_string(),
                resolve_figure(fig, number, assets, engines, warnings),
            );
        }
    }
    // References to figures the task does not have.
    for r in &referenced {
        if !figures.contains_key(r) {
            warnings.push(ExportWarning {
                code: WarningCode::FigureMissing,
                task: Some(number),
                detail: format!("figure node refers to unknown id {r:?}"),
            });
            figures.insert(
                r.clone(),
                ResolvedFigure {
                    data: FigureData::Placeholder,
                    width_mm: DEFAULT_FIGURE_WIDTH_MM,
                    alt: String::new(),
                },
            );
        }
    }

    Task {
        number,
        points: item.points,
        body,
        solution,
        source_label: item
            .meta
            .source_label
            .as_deref()
            .map(clean_text)
            .filter(|s| !s.is_empty()),
        figures,
        answers: TaskAnswers::default(),
        guide: if solutions { guide } else { None },
    }
}

/// Shortens a task statement for compact Modellmegoldás sheets: keeps the opening paragraph (or first sub-part line)
/// without figures/tables and appends an ellipsis when content was omitted.
fn compact_statement(blocks: &[Block]) -> Vec<Block> {
    const MAX_CHARS: usize = 220;
    let first_inlines: Option<(&[Inline], bool)> = blocks.iter().enumerate().find_map(|(idx, b)| match b {
        Block::Paragraph(inlines) if !inlines.is_empty() => {
            Some((inlines.as_slice(), idx + 1 < blocks.len()))
        }
        Block::OrderedList { items, .. } | Block::BulletList { items } => {
            let first = items.first()?.iter().find_map(|ib| match ib {
                Block::Paragraph(inlines) if !inlines.is_empty() => Some(inlines.as_slice()),
                _ => None,
            })?;
            Some((first, items.len() > 1 || idx + 1 < blocks.len()))
        }
        _ => None,
    });
    let Some((inlines, has_more)) = first_inlines else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut chars = 0usize;
    let mut truncated = false;
    for inline in inlines {
        match inline {
            Inline::Text {
                text,
                bold,
                italic,
                underline,
            } => {
                let len = text.chars().count();
                if chars + len <= MAX_CHARS {
                    chars += len;
                    out.push(Inline::Text {
                        text: text.clone(),
                        bold: *bold,
                        italic: *italic,
                        underline: *underline,
                    });
                } else {
                    let keep = MAX_CHARS.saturating_sub(chars);
                    let mut slice: String = text.chars().take(keep).collect();
                    if let Some(pos) = slice.rfind(char::is_whitespace)
                        && pos > keep / 2
                    {
                        slice.truncate(pos);
                    }
                    let slice = slice.trim_end().to_string();
                    if !slice.is_empty() {
                        out.push(Inline::Text {
                            text: slice,
                            bold: *bold,
                            italic: *italic,
                            underline: *underline,
                        });
                    }
                    truncated = true;
                    break;
                }
            }
            Inline::Math { latex } => {
                if chars + 12 > MAX_CHARS && !out.is_empty() {
                    truncated = true;
                    break;
                }
                chars += 12;
                out.push(Inline::Math { latex: latex.clone() });
            }
            Inline::HardBreak => {
                truncated = true;
                break;
            }
        }
    }
    if truncated || has_more {
        out.push(Inline::Text {
            text: "…".to_string(),
            bold: false,
            italic: false,
            underline: false,
        });
    }
    vec![Block::Paragraph(out)]
}

fn parse_doc(doc: &Value, number: u32, engines: &Engines, warnings: &mut Vec<ExportWarning>) -> Vec<Block> {
    match (engines.parse)(doc) {
        Ok(blocks) => blocks,
        Err(e) => {
            warnings.push(ExportWarning {
                code: WarningCode::DocumentUnreadable,
                task: Some(number),
                detail: format!("doc::parse failed: {e}"),
            });
            Vec::new()
        }
    }
}

/// How sub-parts (`a)`, `b)`, `c)`, `d)`, … — any count `N`) are laid out in a task statement (ADR-019).
///
/// Érettségi statements frequently place a context paragraph, table or figure between `b)` and `c)`, which splits the
/// list into multiple top-level `OrderedList(LowerAlpha)` blocks (`start: 1` then `start: 3`). We collect **all** of
/// them so every sub-part gets its answer space rather than capping at the first list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SubPartMap {
    /// `(block_index, starting_part_index, item_count)` for every top-level `OrderedList(LowerAlpha)`.
    AlphaLists(Vec<(usize, usize, usize)>),
    /// Fallback when sub-parts are written as top-level `a) … / b) … / c) …` paragraphs: inclusive end block per part.
    ParagraphEnds(Vec<usize>),
    None,
}

impl SubPartMap {
    pub(crate) fn count(&self) -> usize {
        match self {
            SubPartMap::AlphaLists(lists) => lists.iter().map(|(_, _, n)| *n).sum(),
            SubPartMap::ParagraphEnds(ends) => ends.len(),
            SubPartMap::None => 0,
        }
    }

    /// When `block_idx` is one of the alpha sub-part lists, returns its starting part index (0-based).
    pub(crate) fn alpha_list_offset(&self, block_idx: usize) -> Option<usize> {
        let SubPartMap::AlphaLists(lists) = self else {
            return None;
        };
        lists
            .iter()
            .find_map(|&(idx, offset, _)| (idx == block_idx).then_some(offset))
    }

    /// When `block_idx` ends a paragraph-based sub-part, returns its 0-based part index.
    pub(crate) fn paragraph_end_part(&self, block_idx: usize) -> Option<usize> {
        let SubPartMap::ParagraphEnds(ends) = self else {
            return None;
        };
        ends.iter().position(|&end| end == block_idx)
    }
}

pub(crate) fn sub_part_map(blocks: &[Block]) -> SubPartMap {
    let mut lists = Vec::new();
    let mut offset = 0usize;
    for (i, b) in blocks.iter().enumerate() {
        if let Block::OrderedList {
            style: ListStyle::LowerAlpha,
            items,
            ..
        } = b
            && !items.is_empty()
        {
            lists.push((i, offset, items.len()));
            offset += items.len();
        }
    }
    if !lists.is_empty() {
        return SubPartMap::AlphaLists(lists);
    }
    if let Some(ends) = hm_math_core::doc::subpart_paragraph_end_indices(blocks) {
        return SubPartMap::ParagraphEnds(ends);
    }
    SubPartMap::None
}

pub(crate) fn collect_figure_refs(blocks: &[Block], out: &mut Vec<String>) {
    for b in blocks {
        match b {
            Block::Figure { ref_id, .. } => {
                if !out.contains(ref_id) {
                    out.push(ref_id.clone());
                }
            }
            Block::FigureRow { items, .. } => {
                for it in items {
                    if !out.contains(&it.ref_id) {
                        out.push(it.ref_id.clone());
                    }
                }
            }
            Block::OrderedList { items, .. } | Block::BulletList { items } => {
                for it in items {
                    collect_figure_refs(it, out);
                }
            }
            Block::Table { rows } => {
                for row in rows {
                    for cell in &row.cells {
                        collect_figure_refs(&cell.content, out);
                    }
                }
            }
            Block::Paragraph(_) | Block::MathDisplay { .. } => {}
        }
    }
}

fn resolve_figure(
    fig: &Figure,
    number: u32,
    assets: &dyn AssetSource,
    engines: &Engines,
    warnings: &mut Vec<ExportWarning>,
) -> ResolvedFigure {
    let mut fail = |detail: String| {
        warnings.push(ExportWarning {
            code: WarningCode::FigureUnavailable,
            task: Some(number),
            detail,
        });
        FigureData::Placeholder
    };
    match fig {
        Figure::Parametric {
            id, spec, width_mm, ..
        } => {
            let (data, alt) = match (engines.render_diagram)(spec) {
                Ok(r) if r.width > 0.0 && r.height > 0.0 => (
                    FigureData::Svg {
                        svg: r.svg,
                        width: r.width,
                        height: r.height,
                    },
                    r.alt_hu,
                ),
                Ok(_) => (fail(format!("diagram {id:?} has an empty size")), String::new()),
                Err(e) => (
                    fail(format!("diagram {id:?} failed to render: {e}")),
                    String::new(),
                ),
            };
            ResolvedFigure {
                data,
                width_mm: sane_width(*width_mm),
                alt,
            }
        }
        Figure::Asset {
            id,
            path,
            alt_hu,
            width_mm,
            ..
        } => {
            let data = match assets.read(path) {
                None => fail(format!("asset {id:?} not found at {path:?}")),
                Some(bytes) => match images::sniff(&bytes) {
                    Some(ImageKind::Svg) => match images::svg_size(&bytes) {
                        Some((w, h)) => FigureData::Svg {
                            svg: String::from_utf8_lossy(&bytes).into_owned(),
                            width: w,
                            height: h,
                        },
                        None => fail(format!("asset {id:?}: unreadable SVG")),
                    },
                    Some(kind) => match images::raster_size(&bytes, kind) {
                        Some((w, h)) if w > 0 && h > 0 => FigureData::Raster {
                            bytes,
                            kind,
                            width_px: w,
                            height_px: h,
                        },
                        _ => fail(format!("asset {id:?}: unreadable image header")),
                    },
                    // EMF/WMF/TIFF/GIF/BMP from older Word imports are converted here (ADR-030 §1).
                    None => match crate::docx_import::images::to_web_image(&bytes) {
                        Some((converted, _)) => match images::sniff(&converted) {
                            Some(ImageKind::Svg) => match images::svg_size(&converted) {
                                Some((w, h)) => FigureData::Svg {
                                    svg: String::from_utf8_lossy(&converted).into_owned(),
                                    width: w,
                                    height: h,
                                },
                                None => fail(format!("asset {id:?}: unreadable converted SVG")),
                            },
                            Some(kind) => match images::raster_size(&converted, kind) {
                                Some((w, h)) if w > 0 && h > 0 => FigureData::Raster {
                                    bytes: converted,
                                    kind,
                                    width_px: w,
                                    height_px: h,
                                },
                                _ => fail(format!("asset {id:?}: unreadable converted image")),
                            },
                            None => fail(format!("asset {id:?}: unsupported image format")),
                        },
                        None => fail(format!("asset {id:?}: unsupported image format")),
                    },
                },
            };
            ResolvedFigure {
                data,
                width_mm: sane_width(*width_mm),
                alt: alt_hu.clone().unwrap_or_default(),
            }
        }
    }
}

/// Valid print width or the default.
pub(crate) fn sane_width(w: Option<f64>) -> f64 {
    match w {
        Some(w) if w.is_finite() && w >= 5.0 => w,
        _ => DEFAULT_FIGURE_WIDTH_MM,
    }
}

/// Collapses control characters / newlines to spaces and trims.
pub(crate) fn clean_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if c.is_control() {
            out.push(' ');
        } else {
            out.push(c);
        }
    }
    out.trim().to_string()
}
