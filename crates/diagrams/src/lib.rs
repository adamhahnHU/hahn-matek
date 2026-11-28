//! `hm-diagrams` — parametric SVG Diagram Studio builders (SPEC §5.4, Phase 2).
//!
//! Every diagram is a parametric JSON descriptor ([`DiagramKind`] + parameters) rendered to a pure
//! black-and-white, print-safe SVG. The descriptor is stored next to the SVG so the form re-opens with
//! all parameters intact.

use serde::{Deserialize, Serialize};

/// The five builder families of SPEC §5.4.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiagramKind {
    /// A. Koordináta-rendszer és függvényábrázolás
    CoordinateFunctions,
    /// B. Háromszögek és euklideszi geometria
    Triangle,
    /// C. Négyszögek és térbeli testek
    QuadrilateralOrSolid,
    /// D. Halmazábrák (Venn-diagramok)
    Venn,
    /// E. Számegyenes és intervallumok
    NumberLine,
}
