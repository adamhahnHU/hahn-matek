//! Geometry presets and conversions (ADR-023 §2–3).
//!
//! A preset is a plain function that returns an ordinary, editable [`GeometrySpec`]: once applied there is no link
//! back to it. Coordinates that the construction DAG cannot express (a triangle from its side lengths, circumcentre,
//! incentre) are computed here and emitted as free points.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::geom::{P, foot, p};
use crate::shape::quad_model;
use crate::triangle::{effective_sides, layout};
use crate::{
    DiagramError, DiagramSpec, DimensionKind, GeoObject, GeoPoint, GeoShape, GeoStyle, GeometrySpec,
    PointDef, ShapeKind, ShapeSpec, TriangleSpec, TriangleTemplate, Vertex,
};

/// The ready-made scenes of the geometry gallery.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum GeometryPreset {
    /// Trapezoid with the altitude from D and the diagonal AC (the default scene).
    Trapezoid,
    /// Isosceles trapezoid with equal legs and equal base angles marked.
    IsoscelesTrapezoid,
    /// Circle with an inscribed quadrilateral whose diagonal AC is a diameter.
    InscribedQuadrilateral,
    /// Tangent from an external point, with the radius to the point of tangency and the right angle.
    Tangent,
    /// Regular hexagon with the diagonals from A.
    RegularPolygon,
    /// Triangle cut by a segment parallel to its base.
    TriangleParallel,
    /// House outline: a square with a triangular roof.
    House,
    /// Parallelogram with its diagonals and their intersection.
    Parallelogram,
    /// Rhombus with perpendicular diagonals and equal sides marked.
    Rhombus,
    /// Map sketch: places, north arrow, a bearing angle and distances.
    MapSketch,
    /// Square with the vectors a, b and a + b.
    VectorSquare,
    /// Regular hexagon with position vectors from the centre.
    VectorHexagon,
    /// Parallelogram rule for adding two vectors.
    ParallelogramRule,
    /// Triangle (head-to-tail) rule for adding two vectors.
    TriangleRule,
}

impl GeometryPreset {
    pub const ALL: [GeometryPreset; 14] = [
        GeometryPreset::Trapezoid,
        GeometryPreset::IsoscelesTrapezoid,
        GeometryPreset::InscribedQuadrilateral,
        GeometryPreset::Tangent,
        GeometryPreset::RegularPolygon,
        GeometryPreset::TriangleParallel,
        GeometryPreset::House,
        GeometryPreset::Parallelogram,
        GeometryPreset::Rhombus,
        GeometryPreset::MapSketch,
        GeometryPreset::VectorSquare,
        GeometryPreset::VectorHexagon,
        GeometryPreset::ParallelogramRule,
        GeometryPreset::TriangleRule,
    ];
}

/// Rounds computed coordinates so stored specs stay short and deterministic.
fn r6(v: f64) -> f64 {
    let r = (v * 1e6).round() / 1e6;
    if r == 0.0 { 0.0 } else { r }
}

fn s(v: &str) -> String {
    v.to_owned()
}

/// Small builder for scenes.
#[derive(Default)]
struct Scene {
    points: Vec<GeoPoint>,
    objects: Vec<GeoObject>,
    blanks: Vec<String>,
}

impl Scene {
    fn point(&mut self, id: &str, def: PointDef) -> &mut GeoPoint {
        self.points.push(GeoPoint {
            id: s(id),
            def,
            label: None,
            dot: false,
        });
        let last = self.points.len() - 1;
        &mut self.points[last]
    }

    fn free(&mut self, id: &str, x: f64, y: f64) -> &mut GeoPoint {
        self.point(id, PointDef::Free { x: r6(x), y: r6(y) })
    }

    fn obj(&mut self, id: &str, shape: GeoShape, style: GeoStyle, label: &str) {
        self.objects.push(GeoObject {
            id: s(id),
            shape,
            style,
            label: s(label),
            hidden: false,
        });
    }

    fn seg(&mut self, a: &str, b: &str, style: GeoStyle, label: &str) {
        self.obj("", GeoShape::Segment { a: s(a), b: s(b) }, style, label);
    }

    fn polygon(&mut self, pts: &[&str]) {
        self.obj(
            "",
            GeoShape::Polygon {
                points: pts.iter().map(|v| s(v)).collect(),
            },
            GeoStyle::Main,
            "",
        );
    }

    fn angle(&mut self, vertex: &str, from: &str, to: &str, arcs: u8, label: &str) {
        self.obj(
            "",
            GeoShape::AngleMark {
                vertex: s(vertex),
                from: s(from),
                to: s(to),
                arcs,
            },
            GeoStyle::Main,
            label,
        );
    }

    fn right(&mut self, vertex: &str, from: &str, to: &str) {
        self.obj(
            "",
            GeoShape::RightAngle {
                vertex: s(vertex),
                from: s(from),
                to: s(to),
            },
            GeoStyle::Main,
            "",
        );
    }

    fn ticks(&mut self, a: &str, b: &str, count: u8) {
        self.obj(
            "",
            GeoShape::EqualTicks {
                a: s(a),
                b: s(b),
                count,
            },
            GeoStyle::Main,
            "",
        );
    }

    fn vector(&mut self, from: &str, to: &str, label: &str) {
        self.obj(
            "",
            GeoShape::Vector {
                from: s(from),
                to: s(to),
            },
            GeoStyle::Main,
            label,
        );
    }

    /// A construction point that prints no name.
    fn helper(&mut self, id: &str, def: PointDef) {
        self.point(id, def).label = Some(String::new());
    }

    /// A construction object that is not printed.
    fn hidden(&mut self, id: &str, shape: GeoShape) {
        self.objects.push(GeoObject {
            id: s(id),
            shape,
            style: GeoStyle::Main,
            label: String::new(),
            hidden: true,
        });
    }

    /// A vector that only carries a translation (not printed).
    fn hidden_vector(&mut self, id: &str, from: &str, to: &str) {
        self.objects.push(GeoObject {
            id: s(id),
            shape: GeoShape::Vector {
                from: s(from),
                to: s(to),
            },
            style: GeoStyle::Main,
            label: String::new(),
            hidden: true,
        });
    }

    /// Diagonals AC and BD (thin, labelled) and their intersection M.
    fn diagonals(&mut self, e: &str, f: &str, dot: bool) {
        self.obj(
            "ac",
            GeoShape::Segment { a: s("A"), b: s("C") },
            GeoStyle::Thin,
            e,
        );
        self.obj(
            "bd",
            GeoShape::Segment { a: s("B"), b: s("D") },
            GeoStyle::Thin,
            f,
        );
        let m = self.point(
            "M",
            PointDef::Intersection {
                a: s("ac"),
                b: s("bd"),
                which: 0,
            },
        );
        m.dot = dot;
        if !dot {
            m.label = Some(String::new());
        }
    }

    fn done(self, schematic: bool) -> GeometrySpec {
        GeometrySpec {
            points: self.points,
            objects: self.objects,
            schematic,
            blank_labels: (!self.blanks.is_empty()).then_some(self.blanks),
        }
    }
}

/// The scene of a gallery preset.
pub fn geometry_preset(preset: GeometryPreset) -> GeometrySpec {
    match preset {
        GeometryPreset::Trapezoid => trapezoid(),
        GeometryPreset::IsoscelesTrapezoid => isosceles_trapezoid(),
        GeometryPreset::InscribedQuadrilateral => inscribed_quadrilateral(),
        GeometryPreset::Tangent => tangent(),
        GeometryPreset::RegularPolygon => regular_polygon(6),
        GeometryPreset::TriangleParallel => triangle_parallel(),
        GeometryPreset::House => house(),
        GeometryPreset::Parallelogram => parallelogram(),
        GeometryPreset::Rhombus => rhombus(),
        GeometryPreset::MapSketch => map_sketch(),
        GeometryPreset::VectorSquare => vector_square(),
        GeometryPreset::VectorHexagon => vector_hexagon(),
        GeometryPreset::ParallelogramRule => parallelogram_rule(),
        GeometryPreset::TriangleRule => triangle_rule(),
    }
}

fn trapezoid() -> GeometrySpec {
    let mut g = Scene::default();
    g.free("A", 0.0, 0.0);
    g.free("B", 8.0, 0.0);
    g.free("C", 6.0, 3.5);
    g.free("D", 2.0, 3.5);
    g.point(
        "T",
        PointDef::Foot {
            p: s("D"),
            line: s("ab"),
        },
    );
    g.obj(
        "ab",
        GeoShape::Segment { a: s("A"), b: s("B") },
        GeoStyle::Hidden,
        "",
    );
    g.polygon(&["A", "B", "C", "D"]);
    g.seg("D", "T", GeoStyle::Dashed, "m");
    g.right("T", "D", "B");
    g.seg("A", "C", GeoStyle::Thin, "");
    g.done(true)
}

fn isosceles_trapezoid() -> GeometrySpec {
    // C is D mirrored in the perpendicular bisector of AB, so dragging A, B or D keeps the legs equal.
    let mut g = Scene::default();
    g.free("A", 0.0, 0.0);
    g.free("B", 8.0, 0.0);
    g.free("D", 2.0, 3.5);
    g.obj(
        "ab",
        GeoShape::Segment { a: s("A"), b: s("B") },
        GeoStyle::Main,
        "",
    );
    g.helper(
        "F",
        PointDef::Foot {
            p: s("D"),
            line: s("ab"),
        },
    );
    g.helper("M", PointDef::Midpoint { a: s("A"), b: s("B") });
    g.helper(
        "G",
        PointDef::Rotate {
            p: s("F"),
            center: s("M"),
            degrees: 180.0,
        },
    );
    g.hidden_vector("fd", "F", "D");
    g.point(
        "C",
        PointDef::Translate {
            p: s("G"),
            by: s("fd"),
        },
    );
    g.seg("B", "C", GeoStyle::Main, "");
    g.seg("C", "D", GeoStyle::Main, "");
    g.seg("D", "A", GeoStyle::Main, "");
    g.angle("A", "B", "D", 1, "α");
    g.angle("B", "C", "A", 1, "α");
    g.ticks("A", "D", 1);
    g.ticks("B", "C", 1);
    g.done(true)
}

fn inscribed_quadrilateral() -> GeometrySpec {
    let mut g = Scene::default();
    g.free("O", 0.0, 0.0).dot = true;
    g.obj(
        "k",
        GeoShape::Circle {
            center: s("O"),
            through: None,
            r: Some(4.0),
        },
        GeoStyle::Main,
        "k",
    );
    for (id, deg) in [("A", 200.0), ("B", 290.0), ("C", 20.0), ("D", 115.0)] {
        g.point(
            id,
            PointDef::OnCircle {
                circle: s("k"),
                angle_deg: deg,
            },
        );
    }
    g.polygon(&["A", "B", "C", "D"]);
    g.seg("A", "C", GeoStyle::Dashed, "");
    g.angle("B", "C", "A", 1, "β");
    g.angle("D", "A", "C", 2, "δ");
    g.done(false)
}

fn tangent() -> GeometrySpec {
    let mut g = Scene::default();
    g.free("O", 0.0, 0.0).dot = true;
    g.free("P", 7.0, 0.0).dot = true;
    g.obj(
        "k",
        GeoShape::Circle {
            center: s("O"),
            through: None,
            r: Some(2.5),
        },
        GeoStyle::Main,
        "k",
    );
    // Thales circle over OP (construction only): it meets k at the point of tangency.
    g.point("F", PointDef::Midpoint { a: s("O"), b: s("P") }).label = Some(String::new());
    g.obj(
        "thales",
        GeoShape::Circle {
            center: s("F"),
            through: Some(s("O")),
            r: None,
        },
        GeoStyle::Hidden,
        "",
    );
    g.point(
        "E",
        PointDef::Intersection {
            a: s("k"),
            b: s("thales"),
            which: 0,
        },
    );
    g.obj("", GeoShape::Line { a: s("P"), b: s("E") }, GeoStyle::Main, "e");
    g.seg("O", "E", GeoStyle::Main, "r");
    g.seg("O", "P", GeoStyle::Dashed, "");
    g.right("E", "O", "P");
    g.done(false)
}

/// Regular `n`-gon (3–12, clamped) inscribed in a circle of radius 4, with the diagonals from the first vertex.
pub fn regular_polygon(n: u32) -> GeometrySpec {
    let n = n.clamp(3, 12);
    let mut g = Scene::default();
    g.free("O", 0.0, 0.0).label = Some(String::new());
    let names: Vec<String> = (0..n).map(|k| char::from(b'A' + k as u8).to_string()).collect();
    for (k, id) in names.iter().enumerate() {
        g.point(
            id,
            PointDef::RegularPolygonVertex {
                center: s("O"),
                r: 4.0,
                n,
                k: k as u32,
                // A at the bottom left, counter-clockwise, with a horizontal bottom side.
                start_deg: 270.0 - 180.0 / f64::from(n),
            },
        );
    }
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    g.polygon(&refs);
    for id in refs.iter().take(refs.len().saturating_sub(1)).skip(2) {
        g.seg(refs[0], id, GeoStyle::Thin, "");
    }
    g.done(false)
}

fn triangle_parallel() -> GeometrySpec {
    let mut g = Scene::default();
    g.free("A", 0.0, 0.0);
    g.free("B", 8.0, 0.0);
    g.free("C", 3.2, 5.0);
    g.point(
        "P",
        PointDef::OnSegment {
            a: s("C"),
            b: s("A"),
            t: 0.4,
        },
    );
    g.point(
        "Q",
        PointDef::OnSegment {
            a: s("C"),
            b: s("B"),
            t: 0.4,
        },
    );
    g.seg("A", "B", GeoStyle::Main, "12 cm");
    g.seg("B", "C", GeoStyle::Main, "");
    g.seg("C", "A", GeoStyle::Main, "");
    g.seg("P", "Q", GeoStyle::Main, "x");
    g.obj(
        "",
        GeoShape::ParallelMarks {
            a: s("A"),
            b: s("B"),
            count: 1,
        },
        GeoStyle::Main,
        "",
    );
    g.obj(
        "",
        GeoShape::ParallelMarks {
            a: s("P"),
            b: s("Q"),
            count: 1,
        },
        GeoStyle::Main,
        "",
    );
    g.done(true)
}

fn house() -> GeometrySpec {
    // The square is built from AB, so dragging A or B keeps it a square; the roof's top E is free.
    let mut g = Scene::default();
    g.free("A", 0.0, 0.0);
    g.free("B", 6.0, 0.0);
    g.point(
        "C",
        PointDef::Rotate {
            p: s("A"),
            center: s("B"),
            degrees: -90.0,
        },
    );
    g.point(
        "D",
        PointDef::Rotate {
            p: s("B"),
            center: s("A"),
            degrees: 90.0,
        },
    );
    g.free("E", 3.0, 9.0);
    g.polygon(&["A", "B", "C", "E", "D"]);
    g.seg("D", "C", GeoStyle::Main, "");
    g.right("A", "B", "D");
    g.right("B", "C", "A");
    g.obj(
        "",
        GeoShape::Dimension {
            a: s("A"),
            b: s("B"),
            kind: DimensionKind::Arrow,
            flip: false,
        },
        GeoStyle::Main,
        "6 m",
    );
    g.done(true)
}

fn parallelogram() -> GeometrySpec {
    // C = D + AB: dragging A, B or D keeps it a parallelogram.
    let mut g = Scene::default();
    g.free("A", 0.0, 0.0);
    g.free("B", 7.0, 0.0);
    g.free("D", 2.0, 3.5);
    g.hidden_vector("vab", "A", "B");
    g.point(
        "C",
        PointDef::Translate {
            p: s("D"),
            by: s("vab"),
        },
    );
    g.seg("A", "B", GeoStyle::Main, "a");
    g.seg("B", "C", GeoStyle::Main, "b");
    g.seg("C", "D", GeoStyle::Main, "");
    g.seg("D", "A", GeoStyle::Main, "");
    g.diagonals("e", "f", true);
    g.done(true)
}

fn rhombus() -> GeometrySpec {
    // D is B turned about A and C = D + AB, so every side stays equal when A or B is dragged.
    let mut g = Scene::default();
    g.free("A", 0.0, 0.0);
    g.free("B", 5.0, 0.0);
    g.point(
        "D",
        PointDef::Rotate {
            p: s("B"),
            center: s("A"),
            degrees: 53.130_102,
        },
    );
    g.hidden_vector("vab", "A", "B");
    g.point(
        "C",
        PointDef::Translate {
            p: s("D"),
            by: s("vab"),
        },
    );
    g.polygon(&["A", "B", "C", "D"]);
    g.diagonals("e", "f", false);
    g.right("M", "C", "D");
    for (a, b) in [("A", "B"), ("B", "C"), ("C", "D"), ("D", "A")] {
        g.ticks(a, b, 1);
    }
    g.done(false)
}

fn map_sketch() -> GeometrySpec {
    let mut g = Scene::default();
    g.free("A", 0.0, 0.0).dot = true;
    g.free("B", 5.0, 3.0).dot = true;
    g.free("C", 8.5, -1.0).dot = true;
    g.free("N", 0.0, 3.0).label = Some(s("É"));
    g.vector("A", "N", "");
    g.seg("A", "B", GeoStyle::Main, "5 km");
    g.seg("B", "C", GeoStyle::Main, "4 km");
    g.seg("A", "C", GeoStyle::Dashed, "x");
    g.angle("A", "N", "B", 1, "α");
    g.done(true)
}

fn vector_square() -> GeometrySpec {
    let mut g = Scene::default();
    g.free("A", 0.0, 0.0);
    g.free("B", 4.0, 0.0);
    g.point(
        "D",
        PointDef::Rotate {
            p: s("B"),
            center: s("A"),
            degrees: 90.0,
        },
    );
    g.obj(
        "va",
        GeoShape::Vector {
            from: s("A"),
            to: s("B"),
        },
        GeoStyle::Main,
        "a",
    );
    g.point(
        "C",
        PointDef::Translate {
            p: s("D"),
            by: s("va"),
        },
    );
    g.seg("B", "C", GeoStyle::Thin, "");
    g.seg("C", "D", GeoStyle::Thin, "");
    g.vector("A", "D", "b");
    g.vector("A", "C", "a+b");
    g.done(false)
}

fn vector_hexagon() -> GeometrySpec {
    let mut g = regular_polygon(6);
    // Only the outline: drop the diagonals, show the centre and two position vectors.
    g.objects.truncate(1);
    g.points[0].label = None;
    g.points[0].dot = true;
    let mut extra = Scene::default();
    extra.vector("O", "A", "a");
    extra.vector("O", "B", "b");
    g.objects.extend(extra.objects);
    g
}

fn parallelogram_rule() -> GeometrySpec {
    // C = B + a: the sum stays correct when O, A or B is dragged.
    let mut g = Scene::default();
    g.free("O", 0.0, 0.0);
    g.free("A", 5.0, 1.0);
    g.free("B", 1.5, 3.5);
    g.obj(
        "va",
        GeoShape::Vector {
            from: s("O"),
            to: s("A"),
        },
        GeoStyle::Main,
        "a",
    );
    g.point(
        "C",
        PointDef::Translate {
            p: s("B"),
            by: s("va"),
        },
    );
    g.seg("A", "C", GeoStyle::Dashed, "");
    g.seg("B", "C", GeoStyle::Dashed, "");
    g.vector("O", "B", "b");
    g.vector("O", "C", "a+b");
    g.done(false)
}

fn triangle_rule() -> GeometrySpec {
    let mut g = Scene::default();
    g.free("O", 0.0, 0.0);
    g.free("A", 5.0, 1.0);
    g.free("C", 6.5, 4.5);
    g.vector("O", "A", "a");
    g.vector("A", "C", "b");
    g.vector("O", "C", "a+b");
    g.done(false)
}

// ---------------------------------------------------------------- conversion (ADR-023 §3)

/// Converts a triangle or a plane quadrilateral into an equivalent, editable geometry scene ("Szabad szerkesztésként
/// folytatom"). Solids and other kinds are refused with `invalid_data`; invalid input keeps its usual error.
pub fn to_geometry(spec: &DiagramSpec) -> Result<GeometrySpec, DiagramError> {
    match spec {
        DiagramSpec::Triangle(t) => triangle_to_geometry(t),
        DiagramSpec::Shape(sh) => shape_to_geometry(sh),
        _ => Err(DiagramError::InvalidData),
    }
}

/// True for the specs [`to_geometry`] can convert.
pub fn converts_to_geometry(spec: &DiagramSpec) -> bool {
    match spec {
        DiagramSpec::Triangle(_) => true,
        DiagramSpec::Shape(sh) => matches!(
            sh.shape,
            ShapeKind::Parallelogram
                | ShapeKind::Trapezoid
                | ShapeKind::Rhombus
                | ShapeKind::Kite
                | ShapeKind::Rectangle
        ),
        _ => false,
    }
}

const ABC: [&str; 3] = ["A", "B", "C"];
const SIDE_IDS: [&str; 3] = ["side_a", "side_b", "side_c"];
const ANGLE_IDS: [&str; 3] = ["angle_a", "angle_b", "angle_c"];

/// The point label for a vertex name: `None` when it equals the id.
fn name_label(id: &str, name: &str) -> Option<String> {
    let name = name.trim();
    (name != id).then(|| name.to_owned())
}

/// Lowercase index letter for `m_a`, `s_a`, `f_a`, as the triangle kind prints it.
fn index_letter(spec: &TriangleSpec, i: usize) -> String {
    let name = spec.vertex_labels[i].trim();
    if name.chars().count() == 1 && name.chars().all(char::is_alphabetic) {
        name.to_lowercase()
    } else {
        ["a", "b", "c"][i].to_owned()
    }
}

fn triangle_to_geometry(spec: &TriangleSpec) -> Result<GeometrySpec, DiagramError> {
    let sides = effective_sides(spec.template, spec.sides)?;
    // The triangle kind lays out in screen units (y down); the scene is y up.
    let v: [P; 3] = layout(spec.template, sides).map(|q| p(q.x, -q.y));
    let mut g = Scene::default();
    for i in 0..3 {
        g.free(ABC[i], v[i].x, v[i].y).label = name_label(ABC[i], &spec.vertex_labels[i]);
    }
    // Side a = BC, b = CA, c = AB.
    for i in 0..3 {
        let (a, b) = (ABC[(i + 1) % 3], ABC[(i + 2) % 3]);
        g.obj(
            SIDE_IDS[i],
            GeoShape::Segment { a: s(a), b: s(b) },
            GeoStyle::Main,
            spec.side_labels[i].trim(),
        );
    }
    let right = spec.template == TriangleTemplate::Right;
    for i in 0..3 {
        let (u, w) = (ABC[(i + 1) % 3], ABC[(i + 2) % 3]);
        let label = spec.angle_labels[i].trim();
        if right && i == 2 && spec.right_angle_mark {
            g.obj(
                ANGLE_IDS[i],
                GeoShape::RightAngle {
                    vertex: s(ABC[i]),
                    from: s(u),
                    to: s(w),
                },
                GeoStyle::Main,
                label,
            );
        } else if spec.angle_arcs[i] || !label.is_empty() {
            g.obj(
                ANGLE_IDS[i],
                GeoShape::AngleMark {
                    vertex: s(ABC[i]),
                    from: s(u),
                    to: s(w),
                    // A label without its arc stays a label only, as in the triangle kind.
                    arcs: u8::from(spec.angle_arcs[i]),
                },
                GeoStyle::Main,
                label,
            );
        }
    }
    let at = |vx: Vertex| match vx {
        Vertex::A => 0,
        Vertex::B => 1,
        Vertex::C => 2,
    };
    if let Some(vx) = spec.altitude {
        let i = at(vx);
        let (j, k) = ((i + 1) % 3, (i + 2) % 3);
        let (f, _) = foot(v[i], v[j], v[k]);
        let scale = sides.iter().fold(0.0_f64, |m, x| m.max(*x));
        // When the foot is a vertex (right angle there) the altitude is a side: nothing to add, as in the triangle kind.
        if f.dist(v[j]).min(f.dist(v[k])) > 1e-6 * scale {
            g.helper(
                "T",
                PointDef::Foot {
                    p: s(ABC[i]),
                    line: s(SIDE_IDS[i]),
                },
            );
            g.seg(
                ABC[i],
                "T",
                GeoStyle::Dashed,
                &format!("m_{}", index_letter(spec, i)),
            );
            // The foot may fall outside the side (obtuse triangle): mark the angle toward the side's farther end
            // and extend the side to the foot, as the triangle kind does.
            let toward = if f.dist(v[j]) > f.dist(v[k]) {
                ABC[j]
            } else {
                ABC[k]
            };
            g.right("T", ABC[i], toward);
            let t = (f - v[j]).dot(v[k] - v[j]) / (v[k] - v[j]).dot(v[k] - v[j]);
            if !(0.0..=1.0).contains(&t) {
                let near = if t < 0.0 { ABC[j] } else { ABC[k] };
                g.seg(near, "T", GeoStyle::Dashed, "");
            }
        }
    }
    if let Some(vx) = spec.median {
        let i = at(vx);
        let (u, w) = (ABC[(i + 1) % 3], ABC[(i + 2) % 3]);
        g.helper("F", PointDef::Midpoint { a: s(u), b: s(w) });
        g.seg(
            ABC[i],
            "F",
            GeoStyle::Thin,
            &format!("s_{}", index_letter(spec, i)),
        );
        g.ticks(u, "F", 1);
        g.ticks("F", w, 1);
    }
    // Angle bisectors are constructed (unit points on both arms, their midpoint), so they follow dragged vertices.
    let bisector_line = |g: &mut Scene, i: usize| -> String {
        let id = format!("bis{}", ABC[i].to_lowercase());
        if g.objects.iter().any(|o| o.id == id) {
            return id;
        }
        let (vi, vj, vk) = (ABC[i], ABC[(i + 1) % 3], ABC[(i + 2) % 3]);
        let unit = format!("unit{}", vi.to_lowercase());
        g.hidden(
            &unit,
            GeoShape::Circle {
                center: s(vi),
                through: None,
                r: Some(1.0),
            },
        );
        let mut arm = |other: &str| {
            let line = format!("arm{}{}", vi.to_lowercase(), other.to_lowercase());
            g.hidden(
                &line,
                GeoShape::Line {
                    a: s(vi),
                    b: s(other),
                },
            );
            let q = format!("U{}{}", vi.to_lowercase(), other.to_lowercase());
            // Ordered along the arm: the second intersection lies toward `other`.
            g.helper(
                &q,
                PointDef::Intersection {
                    a: line,
                    b: unit.clone(),
                    which: 1,
                },
            );
            q
        };
        let (uj, uk) = (arm(vj), arm(vk));
        let w = format!("W{}", vi.to_lowercase());
        g.helper(&w, PointDef::Midpoint { a: uj, b: uk });
        g.hidden(&id, GeoShape::Line { a: s(vi), b: w });
        id
    };
    if let Some(vx) = spec.bisector {
        let i = at(vx);
        let line = bisector_line(&mut g, i);
        g.helper(
            "G",
            PointDef::Intersection {
                a: line,
                b: s(SIDE_IDS[i]),
                which: 0,
            },
        );
        g.seg(
            ABC[i],
            "G",
            GeoStyle::Thin,
            &format!("f_{}", index_letter(spec, i)),
        );
    }
    if spec.circumcircle {
        // Centre K: the intersection of two perpendicular bisectors.
        for (a, b) in [("A", "B"), ("B", "C")] {
            let tag = format!("{a}{b}").to_lowercase();
            g.helper(&format!("M{tag}"), PointDef::Midpoint { a: s(a), b: s(b) });
            g.helper(
                &format!("R{tag}"),
                PointDef::Rotate {
                    p: s(a),
                    center: format!("M{tag}"),
                    degrees: 90.0,
                },
            );
            g.hidden(
                &format!("perp{tag}"),
                GeoShape::Line {
                    a: format!("M{tag}"),
                    b: format!("R{tag}"),
                },
            );
        }
        g.point(
            "K",
            PointDef::Intersection {
                a: s("perpab"),
                b: s("perpbc"),
                which: 0,
            },
        )
        .dot = true;
        g.obj(
            "",
            GeoShape::Circle {
                center: s("K"),
                through: Some(s("A")),
                r: None,
            },
            GeoStyle::Thin,
            "",
        );
    }
    if spec.incircle {
        // Centre O: two angle bisectors meet; the circle touches side c at E.
        let (la, lb) = (bisector_line(&mut g, 0), bisector_line(&mut g, 1));
        g.point(
            "O",
            PointDef::Intersection {
                a: la,
                b: lb,
                which: 0,
            },
        )
        .dot = true;
        g.helper(
            "E",
            PointDef::Foot {
                p: s("O"),
                line: s(SIDE_IDS[2]),
            },
        );
        g.obj(
            "",
            GeoShape::Circle {
                center: s("O"),
                through: Some(s("E")),
                r: None,
            },
            GeoStyle::Thin,
            "",
        );
    }
    if let Some(list) = &spec.blank_labels {
        for id in list {
            let id = id.trim();
            let mapped = match id {
                "vertex_a" => "A",
                "vertex_b" => "B",
                "vertex_c" => "C",
                other => other,
            };
            if g.points.iter().any(|q| q.id == mapped) || g.objects.iter().any(|o| o.id == mapped) {
                g.blanks.push(s(mapped));
            }
        }
    }
    Ok(g.done(false))
}

fn shape_to_geometry(spec: &ShapeSpec) -> Result<GeometrySpec, DiagramError> {
    if !converts_to_geometry(&DiagramSpec::Shape(spec.clone())) {
        return Err(DiagramError::InvalidData);
    }
    let v = quad_model(spec)?.map(|q| p(q.x, -q.y));
    let label = |key: &str| spec.labels.get(key).map(|t| t.trim()).unwrap_or("");
    let names = ["A", "B", "C", "D"];
    let mut g = Scene::default();
    for (i, id) in names.iter().enumerate() {
        let pt = g.free(id, v[i].x, v[i].y);
        if !spec.vertex_labels {
            pt.label = Some(String::new());
        }
    }
    let side_labels: [&str; 4] = match spec.shape {
        ShapeKind::Rectangle | ShapeKind::Parallelogram => [label("a"), label("b"), "", ""],
        ShapeKind::Trapezoid => [label("a"), label("b"), label("c"), ""],
        ShapeKind::Rhombus => [label("a"), "", "", ""],
        _ => [label("s"), "", "", ""],
    };
    let ids = ["ab", "bc", "cd", "da"];
    for i in 0..4 {
        g.obj(
            ids[i],
            GeoShape::Segment {
                a: s(names[i]),
                b: s(names[(i + 1) % 4]),
            },
            GeoStyle::Main,
            side_labels[i],
        );
    }
    let diag = |g: &mut Scene, id: &str, a: &str, b: &str, text: &str| {
        g.obj(id, GeoShape::Segment { a: s(a), b: s(b) }, GeoStyle::Thin, text);
    };
    match spec.shape {
        ShapeKind::Kite => {
            diag(&mut g, "ac", "A", "C", label("a"));
            diag(&mut g, "bd", "B", "D", label("b"));
            g.point(
                "M",
                PointDef::Intersection {
                    a: s("ac"),
                    b: s("bd"),
                    which: 0,
                },
            )
            .label = Some(String::new());
            g.right("M", "B", "C");
        }
        ShapeKind::Rhombus if !label("d").is_empty() => {
            diag(&mut g, "ac", "A", "C", label("d"));
            diag(&mut g, "bd", "B", "D", "");
        }
        ShapeKind::Rhombus => {}
        _ if !label("d").is_empty() => diag(&mut g, "ac", "A", "C", label("d")),
        _ => {}
    }
    if spec.show_height && !matches!(spec.shape, ShapeKind::Rectangle | ShapeKind::Kite) {
        g.helper(
            "T",
            PointDef::Foot {
                p: s("D"),
                line: s("ab"),
            },
        );
        g.seg("D", "T", GeoStyle::Dashed, label("m"));
        // Outside the base (trapezoid with c > a, obtuse parallelogram): extend the base and mark toward its far end.
        let (f, _) = foot(v[3], v[0], v[1]);
        let t = (f - v[0]).dot(v[1] - v[0]) / (v[1] - v[0]).dot(v[1] - v[0]);
        g.right("T", "D", if t > 0.5 { "A" } else { "B" });
        if !(0.0..=1.0).contains(&t) {
            g.seg(if t < 0.0 { "A" } else { "B" }, "T", GeoStyle::Dashed, "");
        }
    }
    Ok(g.done(false))
}
