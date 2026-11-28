//! Shared preparation for both exporters: select the group, parse documents into typed blocks, resolve figures.

use std::collections::HashMap;

use hm_diagrams::{DiagramError, DiagramSpec, RenderedDiagram};
use hm_math_core::doc::{Block, DocError};
use hm_store::model::{DocType, Figure, HeaderFlags, LayoutOptions, SheetItem, Worksheet};
use serde_json::Value;

use crate::images::{self, ImageKind};
use crate::page::DEFAULT_FIGURE_WIDTH_MM;
use crate::{AssetSource, ExportError, ExportWarning, Group, Variant, WarningCode};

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
    pub doc_type: DocType,
    pub header: HeaderFlags,
    pub layout: LayoutOptions,
    pub group: Group,
    pub solutions: bool,
    pub total_points: u32,
    pub tasks: Vec<Task>,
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
    Svg {
        svg: String,
        width: f64,
        height: f64,
    },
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
                width_px,
                height_px,
                ..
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
    assets: &dyn AssetSource,
    engines: &Engines,
    warnings: &mut Vec<ExportWarning>,
) -> Result<Sheet, ExportError> {
    let group = variant.group();
    let items = match group {
        Group::A => &ws.doc.group_a,
        Group::B => &ws.doc.group_b,
    };
    if items.is_empty() {
        return Err(ExportError::EmptyGroup);
    }
    let mut tasks = Vec::with_capacity(items.len());
    for (i, item) in items.iter().enumerate() {
        let number = u32::try_from(i + 1).unwrap_or(u32::MAX);
        tasks.push(prepare_task(
            item,
            number,
            variant.is_solutions(),
            assets,
            engines,
            warnings,
        ));
    }
    let total_points = items.iter().filter_map(|it| it.points).sum();
    Ok(Sheet {
        title: clean_text(&ws.title),
        subtitle: clean_text(&ws.doc.subtitle),
        date: clean_text(&ws.doc.date),
        doc_type: ws.doc_type,
        header: ws.doc.header,
        layout: ws.doc.layout,
        group,
        solutions: variant.is_solutions(),
        total_points,
        tasks,
    })
}

fn prepare_task(
    item: &SheetItem,
    number: u32,
    solutions: bool,
    assets: &dyn AssetSource,
    engines: &Engines,
    warnings: &mut Vec<ExportWarning>,
) -> Task {
    let mut body = parse_doc(&item.content_doc, number, engines, warnings);
    let solution = if solutions {
        item.solution_doc
            .as_ref()
            .map(|d| parse_doc(d, number, engines, warnings))
            .filter(|b| !b.is_empty())
    } else {
        None
    };

    let mut figures = HashMap::new();
    for fig in &item.diagrams {
        figures.insert(
            fig.id().to_string(),
            resolve_figure(fig, number, assets, engines, warnings),
        );
    }

    // Figures attached to the task but not placed in its text are printed after the statement.
    let mut referenced = Vec::new();
    collect_figure_refs(&body, &mut referenced);
    if let Some(sol) = &solution {
        collect_figure_refs(sol, &mut referenced);
    }
    for fig in &item.diagrams {
        if !referenced.iter().any(|r| r == fig.id()) {
            body.push(Block::Figure {
                ref_id: fig.id().to_string(),
                width_mm: None,
            });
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
    }
}

fn parse_doc(
    doc: &Value,
    number: u32,
    engines: &Engines,
    warnings: &mut Vec<ExportWarning>,
) -> Vec<Block> {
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

pub(crate) fn collect_figure_refs(blocks: &[Block], out: &mut Vec<String>) {
    for b in blocks {
        match b {
            Block::Figure { ref_id, .. } => {
                if !out.contains(ref_id) {
                    out.push(ref_id.clone());
                }
            }
            Block::OrderedList { items, .. } | Block::BulletList { items } => {
                for it in items {
                    collect_figure_refs(it, out);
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
                Err(e) => (fail(format!("diagram {id:?} failed to render: {e}")), String::new()),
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
                    None => fail(format!("asset {id:?}: unsupported image format")),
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
