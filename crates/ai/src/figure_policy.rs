//! Which parametric figures the model may change in a variant (ADR-021 §8).
//!
//! A kind is **dynamic** only once a deterministic consistency checker for it exists in `hm-math-core::verify` and
//! its schema block is in [`crate::prompts`]. Everything else is **static**: the variant keeps the figure unchanged
//! and the teacher sees the static-figure notice, as for raster figures.

use hm_diagrams::DiagramSpec;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FigurePolicy {
    /// Sent to the model as editable parameters.
    Dynamic,
    /// Kept as is; the variant carries the "Az ábra nem frissült automatikusan" notice.
    Static,
}

/// The single policy table (one row per kind). Every kind is dynamic since ADR-032: a curve through teacher-chosen
/// points travels as its points (leaves) or whole, and its numbers are checked against the statement like the other
/// coordinate data. [`FigurePolicy::Static`] stays for kinds added later without a checker.
pub fn figure_policy(spec: &DiagramSpec) -> FigurePolicy {
    match spec {
        DiagramSpec::Coordinate(_)
        | DiagramSpec::Triangle(_)
        | DiagramSpec::Shape(_)
        | DiagramSpec::Venn(_)
        | DiagramSpec::NumberLine(_) => FigurePolicy::Dynamic,
        // Plan A.9: data and labels checked against the statement by `hm_math_core::verify::figures`; ADR-032: whole
        // charts and graphs, geometry positions follow new lengths.
        DiagramSpec::Chart(_) | DiagramSpec::Graph(_) | DiagramSpec::Geometry(_) => FigurePolicy::Dynamic,
        // A.8: branch sums and leaf products are checked by `hm_math_core::verify::figures::check_tree`.
        DiagramSpec::Tree(_) => FigurePolicy::Dynamic,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn policy_table() {
        let spec = |kind: &str| hm_diagrams::default_spec(kind).unwrap_or_else(|| panic!("{kind}"));
        for kind in [
            "coordinate",
            "triangle",
            "shape",
            "venn",
            "number_line",
            "chart",
            "graph",
            "geometry",
        ] {
            assert_eq!(figure_policy(&spec(kind)), FigurePolicy::Dynamic, "{kind}");
        }
        assert_eq!(figure_policy(&spec("tree")), FigurePolicy::Dynamic);
        use hm_diagrams::FunctionFamily;
        let DiagramSpec::Coordinate(mut c) = spec("coordinate") else {
            unreachable!()
        };
        c.functions[0].family = FunctionFamily::ThroughPoints {
            points: vec![[0.0, 0.0], [1.0, 1.0]],
            smooth: false,
        };
        assert_eq!(
            figure_policy(&DiagramSpec::Coordinate(c)),
            FigurePolicy::Dynamic,
            "ADR-032: a curve through points follows the new data"
        );
    }
}
