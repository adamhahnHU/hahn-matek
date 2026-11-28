//! `hm-export` — document output (Phase 1) and legacy `.docx` import (Phase 3).
//!
//! * PDF: Typst linked as a library with embedded fonts and template (ADR-008 §1).
//! * `.docx`: native OOXML writer, math emitted as OMML from the `hm-math-core` AST (ADR-008 §2).
//! * Import: OMML → AST, numbered-list splitting, embedded figures (ADR-012).

/// Page geometry shared by every export target (SPEC §5.7, INV-10).
pub mod page {
    /// A4 width in millimetres.
    pub const A4_WIDTH_MM: f32 = 210.0;
    /// A4 height in millimetres.
    pub const A4_HEIGHT_MM: f32 = 297.0;
    /// Uniform page margin in millimetres.
    pub const MARGIN_MM: f32 = 20.0;
}
