//! `hm-export` — document output (Phase 1) and legacy `.docx` import (Phase 3).
//!
//! * PDF: Typst linked as a library with embedded fonts and a generated template (ADR-008 §1) — [`export_pdf`].
//! * `.docx`: native OOXML writer, math emitted as OMML by `hm-math-core` (ADR-008 §2) — [`export_docx`].
//! * Import: OMML → AST, numbered-list splitting, embedded figures (ADR-012, Phase 3).
//!
//! Both exporters share one preparation step ([`content`]): the worksheet's group (A/B) is selected, every content
//! document is parsed into the typed `hm_math_core::doc::Block` view and every figure is resolved (parametric specs
//! rendered by `hm_diagrams::render`, assets read through an [`AssetSource`]). Nothing in this crate ever panics on
//! bad content: an unreadable document, a formula that does not typeset or a figure that cannot be rendered becomes a
//! neutral fallback in the output plus an [`ExportWarning`] with a stable code.

mod content;
mod docx;
pub mod docx_import;
pub mod fonts;
mod images;
mod names;
mod pdf;
mod typst_fixups;
mod typst_markup;
mod world;
mod xml;

#[cfg(test)]
extern crate self as hm_export;
#[cfg(test)]
mod probe;
#[cfg(test)]
mod tests;

use std::path::{Component, Path, PathBuf};

use hm_store::model::Worksheet;

pub use names::suggested_file_name;
pub use pdf::warm_up;

/// Page geometry shared by every export target (SPEC §5.7, INV-10).
pub mod page {
    /// A4 width in millimetres.
    pub const A4_WIDTH_MM: f32 = 210.0;
    /// A4 height in millimetres.
    pub const A4_HEIGHT_MM: f32 = 297.0;
    /// Uniform page margin in millimetres.
    pub const MARGIN_MM: f32 = 20.0;
    /// Default print width of a figure when neither the document nor the figure says otherwise.
    pub const DEFAULT_FIGURE_WIDTH_MM: f64 = 70.0;
    /// Raster resolution for figures embedded in `.docx` (SPEC §5.7: 300+ DPI).
    pub const DOCX_RASTER_DPI: f64 = 300.0;
}

/// Worksheet group.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Group {
    A,
    B,
}

impl Group {
    /// `"A"` / `"B"` as printed in the header.
    pub fn letter(self) -> &'static str {
        match self {
            Group::A => "A",
            Group::B => "B",
        }
    }
}

/// Which sheet to produce.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Variant {
    /// Student sheet of one group.
    Student { group: Group },
    /// Modellmegoldás: each task's statement followed by its model solution.
    Solutions { group: Group },
}

impl Variant {
    pub fn group(self) -> Group {
        match self {
            Variant::Student { group } | Variant::Solutions { group } => group,
        }
    }

    pub fn is_solutions(self) -> bool {
        matches!(self, Variant::Solutions { .. })
    }
}

/// Read access to image files under the data directory's `assets/` folder (`Figure::Asset::path`).
pub trait AssetSource {
    /// Bytes of the file at `rel_path` (forward slashes, relative to `assets/`), or `None` if it does not exist.
    fn read(&self, rel_path: &str) -> Option<Vec<u8>>;
}

/// An [`AssetSource`] without any files (every asset figure becomes a placeholder + warning).
#[derive(Debug, Clone, Copy, Default)]
pub struct NoAssets;

impl AssetSource for NoAssets {
    fn read(&self, _rel_path: &str) -> Option<Vec<u8>> {
        None
    }
}

/// Reads assets from a directory (the app's `assets/` folder). Rejects absolute paths and `..` components, so a
/// crafted figure path can never read outside the folder.
#[derive(Debug, Clone)]
pub struct DirAssets {
    root: PathBuf,
}

impl DirAssets {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }
}

impl AssetSource for DirAssets {
    fn read(&self, rel_path: &str) -> Option<Vec<u8>> {
        let rel = Path::new(rel_path);
        if rel.components().any(|c| !matches!(c, Component::Normal(_))) {
            return None;
        }
        std::fs::read(self.root.join(rel)).ok()
    }
}

/// Non-fatal problem found while exporting. The document was still produced (with a neutral fallback).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportWarning {
    pub code: WarningCode,
    /// 1-based task number on the sheet, if the warning belongs to a task.
    pub task: Option<u32>,
    /// Developer detail (English; logs only, never shown to the teacher).
    pub detail: String,
}

/// Stable warning codes (Hungarian copy is chosen by the frontend).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WarningCode {
    /// A content/solution document could not be read; the task is printed without that part.
    DocumentUnreadable,
    /// A formula could not be typeset; it is printed as plain text.
    MathFallback,
    /// A figure referenced by the document does not exist on the task.
    FigureMissing,
    /// A figure could not be rendered/read/decoded; a neutral placeholder box was printed.
    FigureUnavailable,
    /// A task is taller than a page and had to be allowed to break across pages.
    TaskTooTall,
}

impl WarningCode {
    pub fn code(self) -> &'static str {
        match self {
            WarningCode::DocumentUnreadable => "document_unreadable",
            WarningCode::MathFallback => "math_fallback",
            WarningCode::FigureMissing => "figure_missing",
            WarningCode::FigureUnavailable => "figure_unavailable",
            WarningCode::TaskTooTall => "task_too_tall",
        }
    }
}

/// Fatal export failure. `code()` is stable and crosses the IPC boundary; `detail()` is for developer logs only
/// (it may contain raw compiler diagnostics) and must never be shown to the teacher.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ExportError {
    /// The selected group has no tasks (e.g. group B was not generated yet).
    #[error("the selected group has no tasks")]
    EmptyGroup,
    /// The generated Typst document did not compile (template bug or unexpected content).
    #[error("typesetting failed: {detail}")]
    Typeset { detail: String },
    /// The PDF writer failed.
    #[error("pdf writing failed: {detail}")]
    PdfWrite { detail: String },
    /// Packaging the `.docx` failed.
    #[error("docx packaging failed: {detail}")]
    DocxPackage { detail: String },
}

impl ExportError {
    pub fn code(&self) -> &'static str {
        match self {
            ExportError::EmptyGroup => "group_empty",
            ExportError::Typeset { .. } => "typeset_failed",
            ExportError::PdfWrite { .. } => "pdf_write_failed",
            ExportError::DocxPackage { .. } => "docx_package_failed",
        }
    }

    pub fn detail(&self) -> &str {
        match self {
            ExportError::EmptyGroup => "",
            ExportError::Typeset { detail }
            | ExportError::PdfWrite { detail }
            | ExportError::DocxPackage { detail } => detail,
        }
    }
}

/// A compiled PDF.
#[derive(Debug, Clone)]
pub struct PdfOutput {
    pub bytes: Vec<u8>,
    pub page_count: u32,
    pub warnings: Vec<ExportWarning>,
}

/// A packaged `.docx`.
#[derive(Debug, Clone)]
pub struct DocxOutput {
    pub bytes: Vec<u8>,
    pub warnings: Vec<ExportWarning>,
}

/// Compiles the sheet to an A4 PDF with the embedded Typst compiler (ADR-008 §1).
pub fn export_pdf(
    ws: &Worksheet,
    variant: Variant,
    assets: &dyn AssetSource,
) -> Result<PdfOutput, ExportError> {
    pdf::export(ws, variant, assets, &content::Engines::REAL)
}

/// Writes the sheet as a native `.docx` with editable OMML equations (ADR-008 §2, INV-05).
pub fn export_docx(
    ws: &Worksheet,
    variant: Variant,
    assets: &dyn AssetSource,
) -> Result<DocxOutput, ExportError> {
    docx::export(ws, variant, assets, &content::Engines::REAL)
}
