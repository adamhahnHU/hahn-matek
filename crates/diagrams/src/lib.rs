//! `hm-diagrams` — parametric SVG Diagram Studio builders (SPEC §5.4 pathway 3).
//!
//! Every diagram is a parametric descriptor ([`DiagramSpec`]) rendered to a pure black-and-white, print-safe SVG.
//! The descriptor is stored next to the problem so the form re-opens with all parameters intact.

pub mod spec;

pub use spec::*;

/// Renders a diagram to a print-safe SVG (pure function of the spec).
pub fn render(spec: &DiagramSpec) -> Result<RenderedDiagram, DiagramError> {
    let _ = spec;
    Err(DiagramError::InvalidCount) // CONTRACT STUB — implemented in Phase 2 (diagrams workstream).
}

/// Clickable elementary regions of a Venn diagram (empty for other kinds).
pub fn venn_regions(spec: &DiagramSpec) -> Vec<VennRegion> {
    let _ = spec;
    Vec::new() // CONTRACT STUB
}

/// A sensible starting spec for each Diagram Studio tab (`coordinate`, `triangle`, `shape`, `venn`, `number_line`).
pub fn default_spec(kind: &str) -> Option<DiagramSpec> {
    let _ = kind;
    None // CONTRACT STUB
}
