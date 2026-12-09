//! Which parametric figures the model may change in a variant (ADR-021 §8).
//!
//! A kind is **dynamic** only once a deterministic consistency checker for it exists in `hm-math-core::verify` and
//! its schema block is in [`crate::prompts`]. Everything else is **static**: the variant keeps the figure unchanged
//! and the teacher sees the static-figure notice, as for raster figures.

use hm_diagrams::{DiagramSpec, FunctionFamily};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FigurePolicy {
    /// Sent to the model as editable parameters.
    Dynamic,
    /// Kept as is; the variant carries the "Az ábra nem frissült automatikusan" notice.
    Static,
}

/// The single policy table (one row per kind).
pub fn figure_policy(spec: &DiagramSpec) -> FigurePolicy {
    match spec {
        DiagramSpec::Coordinate(c) => {
            // A curve through teacher-chosen points has no parameters the model could keep consistent.
            let through = |f: &FunctionFamily| matches!(f, FunctionFamily::ThroughPoints { .. });
            let any_through = c.functions.iter().any(|fp| match &fp.family {
                FunctionFamily::Piecewise { pieces } => pieces.iter().any(|p| through(&p.family)),
                f => through(f),
            });
            if any_through {
                FigurePolicy::Static
            } else {
                FigurePolicy::Dynamic
            }
        }
        DiagramSpec::Triangle(_)
        | DiagramSpec::Shape(_)
        | DiagramSpec::Venn(_)
        | DiagramSpec::NumberLine(_) => FigurePolicy::Dynamic,
        // New kinds (ADR-021): static until their checker lands.
        DiagramSpec::Chart(_) | DiagramSpec::Graph(_) | DiagramSpec::Geometry(_) | DiagramSpec::Tree(_) => {
            FigurePolicy::Static
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn policy_table() {
        let spec = |kind: &str| hm_diagrams::default_spec(kind).unwrap_or_else(|| panic!("{kind}"));
        for kind in ["coordinate", "triangle", "shape", "venn", "number_line"] {
            assert_eq!(figure_policy(&spec(kind)), FigurePolicy::Dynamic, "{kind}");
        }
        for kind in ["chart", "graph", "geometry", "tree"] {
            assert_eq!(figure_policy(&spec(kind)), FigurePolicy::Static, "{kind}");
        }
        let DiagramSpec::Coordinate(mut c) = spec("coordinate") else {
            unreachable!()
        };
        c.functions[0].family = FunctionFamily::ThroughPoints {
            points: vec![[0.0, 0.0], [1.0, 1.0]],
            smooth: false,
        };
        assert_eq!(figure_policy(&DiagramSpec::Coordinate(c)), FigurePolicy::Static);
    }
}
