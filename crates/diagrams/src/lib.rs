//! `hm-diagrams` — parametric SVG Diagram Studio builders (SPEC §5.4 pathway 3).
//!
//! Every diagram is a parametric descriptor ([`DiagramSpec`]) rendered to a pure black-and-white, print-safe SVG.
//! The descriptor is stored next to the problem so the form re-opens with all parameters intact.
//!
//! Output rules (see `svg.rs` for the full list): explicit `stroke`/`stroke-width` on every shape, `#000`/`#fff`
//! plus one grid grey, no CSS/opacity/filters/patterns, bounded `viewBox` that contains every label, Libertinus text
//! with italic variables and `<tspan baseline-shift>` sub/superscripts, Hungarian numbers (`2,5`, `−3`), deterministic
//! coordinates (max. 2 decimals).

mod chart;
mod coordinate;
mod draw;
mod functions;
mod geom;
mod geometry;
mod graph;
mod num;
mod number_line;
mod shape;
pub mod spec;
mod svg;
mod triangle;
mod venn;

use std::collections::BTreeMap;

pub use spec::*;

/// Hungarian formula label of a function plot, e.g. `f(x) = 2x − 3` (plain Unicode, for UI lists and alt texts).
pub fn function_label(plot: &FunctionPlot) -> String {
    svg::plain(&functions::formula(&plot.name, &plot.family))
}

/// Hungarian number formatting used in every diagram label (`2,5`, `−3`).
pub fn format_number(v: f64) -> String {
    num::hu(v)
}

/// Renders a diagram to a print-safe SVG (pure function of the spec).
pub fn render(spec: &DiagramSpec) -> Result<RenderedDiagram, DiagramError> {
    match spec {
        DiagramSpec::Coordinate(s) => coordinate::render(s),
        DiagramSpec::Triangle(s) => triangle::render(s),
        DiagramSpec::Shape(s) => shape::render(s),
        DiagramSpec::Venn(s) => venn::render(s),
        DiagramSpec::NumberLine(s) => number_line::render(s),
        DiagramSpec::Chart(s) => chart::render(s, &RenderOpts::default()),
        DiagramSpec::Graph(s) => graph::render(s, &RenderOpts::default()),
        DiagramSpec::Geometry(s) => geometry::render(s, &RenderOpts::default()),
    }
}

/// Renders with options (ADR-021 §5). With `RenderOpts::default()` this is exactly [`render`]. The five original
/// kinds do not use `print_width_mm` yet: each opts in later in its own reviewed golden-update change.
pub fn render_with(spec: &DiagramSpec, opts: &RenderOpts) -> Result<RenderedDiagram, DiagramError> {
    match spec {
        DiagramSpec::Chart(s) => chart::render(s, opts),
        DiagramSpec::Graph(s) => graph::render(s, opts),
        DiagramSpec::Geometry(s) => geometry::render(s, opts),
        _ => render(spec),
    }
}

/// Every shared drawing primitive on one sheet (snapshot suite and SVG lint only; not a diagram kind).
#[doc(hidden)]
pub fn primitive_gallery_svg() -> String {
    draw::primitive_gallery().0
}

/// Clickable regions of a diagram for the Studio's click-to-edit overlay (ADR-021 §6). Generalizes
/// [`venn_regions`]; kinds without editable regions return an empty list.
pub fn hit_regions(spec: &DiagramSpec) -> Vec<HitRegion> {
    match spec {
        DiagramSpec::Venn(v) => venn::regions(v)
            .into_iter()
            .map(|r| HitRegion {
                id: r.id,
                kind: HitKind::Region,
                path: r.path,
            })
            .collect(),
        DiagramSpec::Chart(s) => chart::hit_regions(s, &RenderOpts::default()),
        DiagramSpec::Graph(s) => graph::hit_regions(s, &RenderOpts::default()),
        DiagramSpec::Geometry(s) => geometry::hit_regions(s, &RenderOpts::default()),
        _ => Vec::new(),
    }
}

/// How a geometry scene maps onto its rendered SVG (`None` for other kinds or a scene that cannot be drawn).
pub fn geometry_frame(spec: &DiagramSpec) -> Option<GeometryFrame> {
    match spec {
        DiagramSpec::Geometry(s) => geometry::frame(s, &RenderOpts::default()),
        _ => None,
    }
}

/// Every point of a geometry scene evaluated (scene units, y up), in list order.
pub fn geometry_points(spec: &GeometrySpec) -> Result<Vec<[f64; 2]>, DiagramError> {
    geometry::evaluate(spec).map(|v| v.into_iter().map(|q| [q.x, q.y]).collect())
}

/// Clickable elementary regions of a Venn diagram (empty for other kinds).
///
/// Ids follow [`VennSpec::shaded`]; `out` is included only when the universe is drawn. Paths are exact circle-arc
/// outlines in the coordinate system of the rendered SVG; the `out` path is the universe rectangle with the union of
/// the sets as an oppositely wound hole (renders correctly with both `nonzero` and `evenodd` fill rules).
pub fn venn_regions(spec: &DiagramSpec) -> Vec<VennRegion> {
    match spec {
        DiagramSpec::Venn(v) => venn::regions(v),
        _ => Vec::new(),
    }
}

fn free(id: &str, x: f64, y: f64) -> GeoPoint {
    GeoPoint {
        id: id.into(),
        def: PointDef::Free { x, y },
        label: None,
        dot: false,
    }
}

fn obj(id: &str, shape: GeoShape, style: GeoStyle, label: &str) -> GeoObject {
    GeoObject {
        id: id.into(),
        shape,
        style,
        label: label.into(),
    }
}

/// Trapezoid ABCD with the altitude from D (foot T) and the diagonal AC: the Studio's starting scene.
fn default_geometry() -> GeometrySpec {
    let s = |v: &str| v.to_owned();
    GeometrySpec {
        points: vec![
            free("A", 0.0, 0.0),
            free("B", 8.0, 0.0),
            free("C", 6.0, 3.5),
            free("D", 2.0, 3.5),
            GeoPoint {
                id: "T".into(),
                def: PointDef::Foot {
                    p: s("D"),
                    line: s("ab"),
                },
                label: None,
                dot: false,
            },
        ],
        objects: vec![
            obj(
                "ab",
                GeoShape::Segment { a: s("A"), b: s("B") },
                GeoStyle::Hidden,
                "",
            ),
            obj(
                "",
                GeoShape::Polygon {
                    points: vec![s("A"), s("B"), s("C"), s("D")],
                },
                GeoStyle::Main,
                "",
            ),
            obj(
                "",
                GeoShape::Segment { a: s("D"), b: s("T") },
                GeoStyle::Dashed,
                "m",
            ),
            obj(
                "",
                GeoShape::RightAngle {
                    vertex: s("T"),
                    from: s("D"),
                    to: s("B"),
                },
                GeoStyle::Main,
                "",
            ),
            obj("", GeoShape::Segment { a: s("A"), b: s("C") }, GeoStyle::Thin, ""),
        ],
        schematic: true,
        blank_labels: None,
    }
}

fn strings<const N: usize>(v: [&str; N]) -> [String; N] {
    v.map(str::to_owned)
}

/// A sensible starting spec for each Diagram Studio tab (`coordinate`, `triangle`, `shape`, `venn`, `number_line`,
/// `chart`, `graph`).
pub fn default_spec(kind: &str) -> Option<DiagramSpec> {
    Some(match kind {
        "coordinate" => DiagramSpec::Coordinate(CoordinateSpec {
            x_min: -5.0,
            x_max: 5.0,
            y_min: -5.0,
            y_max: 5.0,
            grid: true,
            tick_labels: true,
            functions: vec![FunctionPlot {
                name: "f".into(),
                family: FunctionFamily::Linear { m: 2.0, b: -3.0 },
                dashed: false,
                show_label: true,
                domain: None,
                line: None,
            }],
            points: Vec::new(),
            auto_key_points: false,
            ..Default::default()
        }),
        "triangle" => DiagramSpec::Triangle(TriangleSpec {
            template: TriangleTemplate::Right,
            sides: [6.0, 8.0, 10.0],
            vertex_labels: strings(["A", "B", "C"]),
            side_labels: strings(["a", "b", "c"]),
            angle_labels: strings(["α", "β", ""]),
            angle_arcs: [true, true, false],
            right_angle_mark: true,
            altitude: None,
            median: None,
            bisector: None,
            circumcircle: false,
            incircle: false,
            blank_labels: None,
        }),
        "shape" => DiagramSpec::Shape(ShapeSpec {
            shape: ShapeKind::Cuboid,
            a: 4.0,
            b: 3.0,
            c: 2.5,
            h: 3.0,
            r: 2.0,
            angle_deg: 60.0,
            labels: BTreeMap::from([
                ("a".into(), "a".into()),
                ("b".into(), "b".into()),
                ("c".into(), "c".into()),
            ]),
            vertex_labels: true,
            show_height: false,
            show_radius: false,
        }),
        "venn" => DiagramSpec::Venn(VennSpec {
            set_count: 2,
            set_labels: vec!["A".into(), "B".into(), "C".into()],
            universe: true,
            universe_label: "H".into(),
            shaded: vec!["ab".into()],
            region_texts: BTreeMap::new(),
        }),
        "number_line" => DiagramSpec::NumberLine(NumberLineSpec {
            min: -5.0,
            max: 5.0,
            step: 1.0,
            label_every: 1,
            intervals: vec![IntervalSpec {
                from: Some(Endpoint {
                    value: -2.0,
                    closed: true,
                }),
                to: None,
                label: "x ≥ −2".into(),
            }],
            blank_labels: None,
        }),
        "chart" => DiagramSpec::Chart(ChartSpec {
            chart: ChartType::Bar,
            categories: ["hétfő", "kedd", "szerda", "csütörtök", "péntek"]
                .map(String::from)
                .to_vec(),
            series: vec![ChartSeries {
                name: "Eladott kifli".into(),
                values: vec![12.0, 15.0, 9.0, 18.0, 14.0],
            }],
            points: Vec::new(),
            raw: Vec::new(),
            five_number: None,
            x_title: String::new(),
            y_title: "darab".into(),
            y_min: None,
            y_max: None,
            y_step: None,
            x_min: None,
            x_max: None,
            x_step: None,
            value_labels: true,
            pie_show: PieLabel::Percent,
            legend: None,
            grid: true,
            blank: ChartBlank::None,
            fills: Vec::new(),
        }),
        "graph" => DiagramSpec::Graph(GraphSpec {
            vertices: ["A", "B", "C", "D", "E"]
                .map(|id| GraphVertex {
                    id: id.into(),
                    label: String::new(),
                    pos: None,
                })
                .to_vec(),
            edges: [
                ("A", "B"),
                ("B", "C"),
                ("C", "D"),
                ("D", "E"),
                ("E", "A"),
                ("A", "C"),
            ]
            .map(|(a, b)| GraphEdge {
                a: a.into(),
                b: b.into(),
                label: String::new(),
                directed: false,
                style: EdgeStyle::Solid,
            })
            .to_vec(),
            layout: GraphLayout::Circle,
            vertex_style: VertexStyle::Dot,
            show_degrees: false,
            blank: GraphBlank::None,
            positions_mm: false,
        }),
        "geometry" => DiagramSpec::Geometry(default_geometry()),
        _ => return None,
    })
}
