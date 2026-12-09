//! Geometry presets and the triangle/shape → geometry conversion (ADR-023 §2–3): every preset renders cleanly and is
//! snapshot-tested; conversions keep the original's vertices, labels and blanks.

#![allow(clippy::unwrap_used)]

mod support;

use hm_diagrams::*;

fn check(name: &str, spec: GeometrySpec) -> RenderedDiagram {
    let ds = DiagramSpec::Geometry(spec);
    let out = render(&ds).unwrap_or_else(|e| panic!("{name}: {e:?}"));
    support::lint_svg(name, &out.svg);
    if let Ok(dir) = std::env::var("HM_DIAGRAMS_DUMP") {
        std::fs::write(format!("{dir}/{name}.svg"), &out.svg).unwrap();
    }
    // Presets are stored as plain data: they survive a round trip unchanged.
    let json = serde_json::to_string(&ds).unwrap();
    assert_eq!(serde_json::from_str::<DiagramSpec>(&json).unwrap(), ds, "{name}");
    out
}

fn snake(p: GeometryPreset) -> String {
    serde_json::to_value(p).unwrap().as_str().unwrap().to_owned()
}

#[test]
fn every_preset_renders() {
    for p in GeometryPreset::ALL {
        let name = format!("preset_{}", snake(p));
        let out = check(&name, geometry_preset(p));
        insta::assert_snapshot!(name, out.svg);
    }
}

#[test]
fn default_scene_is_the_trapezoid_preset() {
    assert_eq!(
        default_spec("geometry").unwrap(),
        DiagramSpec::Geometry(geometry_preset(GeometryPreset::Trapezoid))
    );
}

#[test]
fn regular_polygons_3_to_12() {
    for n in 3..=12 {
        let g = regular_polygon(n);
        let pts = geometry_points(&g).unwrap();
        // Centre plus n vertices, all at distance 4, with the bottom side horizontal.
        assert_eq!(pts.len(), n as usize + 1);
        for q in &pts[1..] {
            assert!((q[0].hypot(q[1]) - 4.0).abs() < 1e-9, "n = {n}");
        }
        assert!(
            (pts[1][1] - pts[2][1]).abs() < 1e-9,
            "n = {n}: bottom side not horizontal"
        );
        assert!(pts[1][0] < pts[2][0], "n = {n}: A must be left of B");
        check(&format!("regular_{n}"), g);
    }
    assert_eq!(regular_polygon(2).points.len(), 4, "clamped to a triangle");
}

fn triangle(t: TriangleTemplate) -> TriangleSpec {
    let DiagramSpec::Triangle(mut spec) = default_spec("triangle").unwrap() else {
        unreachable!()
    };
    spec.template = t;
    spec
}

fn dist(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

#[test]
fn triangle_converts_with_its_sides_labels_and_extras() {
    let mut t = triangle(TriangleTemplate::General);
    t.sides = [5.0, 6.0, 7.0];
    t.side_labels = ["a".into(), "b".into(), "c = 7 cm".into()];
    t.vertex_labels = ["P".into(), "B".into(), String::new()];
    t.altitude = Some(Vertex::C);
    t.median = Some(Vertex::A);
    t.bisector = Some(Vertex::B);
    t.circumcircle = true;
    t.incircle = true;
    t.blank_labels = Some(vec!["side_c".into(), "vertex_a".into(), "angle_b".into()]);
    let g = to_geometry(&DiagramSpec::Triangle(t.clone())).unwrap();
    let pts = geometry_points(&g).unwrap();
    // A, B, C are the first three points; the side lengths are kept exactly.
    assert!((dist(pts[1], pts[2]) - 5.0).abs() < 1e-5);
    assert!((dist(pts[2], pts[0]) - 6.0).abs() < 1e-5);
    assert!((dist(pts[0], pts[1]) - 7.0).abs() < 1e-5);
    assert_eq!(g.points[0].label.as_deref(), Some("P"));
    assert_eq!(g.points[1].label, None);
    assert_eq!(g.points[2].label.as_deref(), Some(""));
    let side_c = g.objects.iter().find(|o| o.id == "side_c").unwrap();
    assert_eq!(side_c.label, "c = 7 cm");
    assert_eq!(
        g.blank_labels.as_deref(),
        Some(&["side_c".to_owned(), "A".to_owned(), "angle_b".to_owned()][..])
    );
    for label in ["m_c", "s_p", "f_b"] {
        assert!(g.objects.iter().any(|o| o.label == label), "missing {label}");
    }
    check("convert_triangle_general", g);
}

#[test]
fn every_triangle_template_converts() {
    for t in [
        TriangleTemplate::Right,
        TriangleTemplate::General,
        TriangleTemplate::Isosceles,
        TriangleTemplate::Equilateral,
    ] {
        let mut spec = triangle(t);
        for v in [Vertex::A, Vertex::B, Vertex::C] {
            spec.altitude = Some(v);
            let g = to_geometry(&DiagramSpec::Triangle(spec.clone())).unwrap();
            check(&format!("convert_{t:?}_{v:?}"), g);
        }
    }
    // An obtuse triangle's altitude foot falls outside the side.
    let mut obtuse = triangle(TriangleTemplate::General);
    obtuse.sides = [3.0, 4.0, 6.5];
    obtuse.altitude = Some(Vertex::A);
    let g = to_geometry(&DiagramSpec::Triangle(obtuse)).unwrap();
    let out = check("convert_triangle_obtuse", g);
    insta::assert_snapshot!("convert_triangle_obtuse", out.svg);
}

#[test]
fn right_triangle_keeps_its_right_angle() {
    let spec = triangle(TriangleTemplate::Right);
    let g = to_geometry(&DiagramSpec::Triangle(spec)).unwrap();
    assert!(
        g.objects
            .iter()
            .any(|o| o.id == "angle_c" && matches!(o.shape, GeoShape::RightAngle { .. }))
    );
    let out = check("convert_triangle_right", g);
    insta::assert_snapshot!("convert_triangle_right", out.svg);
}

#[test]
fn invalid_triangle_keeps_its_error() {
    let mut t = triangle(TriangleTemplate::General);
    t.sides = [1.0, 2.0, 10.0];
    assert_eq!(
        to_geometry(&DiagramSpec::Triangle(t)),
        Err(DiagramError::InvalidTriangle)
    );
}

fn shape(kind: ShapeKind) -> ShapeSpec {
    let DiagramSpec::Shape(mut spec) = default_spec("shape").unwrap() else {
        unreachable!()
    };
    spec.shape = kind;
    spec
}

#[test]
fn plane_shapes_convert_and_solids_are_refused() {
    for kind in [
        ShapeKind::Rectangle,
        ShapeKind::Parallelogram,
        ShapeKind::Trapezoid,
        ShapeKind::Rhombus,
        ShapeKind::Kite,
    ] {
        let mut spec = shape(kind);
        spec.show_height = true;
        for key in ["a", "b", "c", "d", "m", "s"] {
            spec.labels.insert(key.into(), key.into());
        }
        let ds = DiagramSpec::Shape(spec);
        assert!(converts_to_geometry(&ds), "{kind:?}");
        let g = to_geometry(&ds).unwrap();
        let name = format!("convert_{kind:?}").to_lowercase();
        let out = check(&name, g);
        insta::assert_snapshot!(name, out.svg);
    }
    for kind in [
        ShapeKind::Cube,
        ShapeKind::Cuboid,
        ShapeKind::Cylinder,
        ShapeKind::Pyramid,
        ShapeKind::Cone,
        ShapeKind::Sphere,
    ] {
        let ds = DiagramSpec::Shape(shape(kind));
        assert!(!converts_to_geometry(&ds), "{kind:?}");
        assert_eq!(to_geometry(&ds), Err(DiagramError::InvalidData), "{kind:?}");
    }
    for kind in ["coordinate", "venn", "number_line", "chart", "graph", "geometry"] {
        let ds = default_spec(kind).unwrap();
        assert!(!converts_to_geometry(&ds), "{kind}");
        assert!(to_geometry(&ds).is_err(), "{kind}");
    }
}

#[test]
fn hidden_vertex_names_stay_hidden() {
    let mut spec = shape(ShapeKind::Rectangle);
    spec.vertex_labels = false;
    let g = to_geometry(&DiagramSpec::Shape(spec)).unwrap();
    assert!(g.points.iter().all(|q| q.label.as_deref() == Some("")));
}

fn moved(mut g: GeometrySpec, id: &str, x: f64, y: f64) -> GeometrySpec {
    let p = g.points.iter_mut().find(|q| q.id == id).unwrap();
    p.def = PointDef::Free { x, y };
    g
}

fn at(g: &GeometrySpec, id: &str) -> [f64; 2] {
    let pts = geometry_points(g).unwrap();
    pts[g.points.iter().position(|q| q.id == id).unwrap()]
}

fn line_dist(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    ((p[0] - a[0]) * dy - (p[1] - a[1]) * dx).abs() / dx.hypot(dy)
}

#[test]
fn converted_circles_and_bisector_follow_a_dragged_vertex() {
    let mut t = triangle(TriangleTemplate::General);
    t.sides = [5.0, 6.0, 7.0];
    t.circumcircle = true;
    t.incircle = true;
    t.bisector = Some(Vertex::A);
    let g = to_geometry(&DiagramSpec::Triangle(t)).unwrap();
    let g = moved(g, "A", -3.0, 1.5);
    let (a, b, c) = (at(&g, "A"), at(&g, "B"), at(&g, "C"));
    let k = at(&g, "K");
    assert!((dist(k, a) - dist(k, b)).abs() < 1e-9 && (dist(k, a) - dist(k, c)).abs() < 1e-9);
    let o = at(&g, "O");
    let (ra, rb, rc) = (line_dist(o, b, c), line_dist(o, c, a), line_dist(o, a, b));
    assert!((ra - rb).abs() < 1e-9 && (ra - rc).abs() < 1e-9, "{ra} {rb} {rc}");
    // The bisector foot divides BC in the ratio AB : AC.
    let gp = at(&g, "G");
    assert!((dist(b, gp) / dist(gp, c) - dist(a, b) / dist(a, c)).abs() < 1e-9);
    check("convert_triangle_dragged", g);
}

#[test]
fn right_triangle_altitude_on_a_leg_adds_nothing() {
    for v in [Vertex::A, Vertex::B] {
        let mut t = triangle(TriangleTemplate::Right);
        t.altitude = Some(v);
        let g = to_geometry(&DiagramSpec::Triangle(t)).unwrap();
        assert!(g.points.iter().all(|q| q.id != "T"), "{v:?}");
        assert_eq!(
            g.objects
                .iter()
                .filter(|o| matches!(o.shape, GeoShape::RightAngle { .. }))
                .count(),
            1
        );
    }
}

#[test]
fn right_angle_keeps_its_label_and_blank() {
    let mut t = triangle(TriangleTemplate::Right);
    t.angle_labels[2] = "γ".into();
    let out = check(
        "convert_right_label",
        to_geometry(&DiagramSpec::Triangle(t.clone())).unwrap(),
    );
    assert!(out.svg.contains("γ"));
    t.blank_labels = Some(vec!["angle_c".into()]);
    let g = to_geometry(&DiagramSpec::Triangle(t)).unwrap();
    assert_eq!(g.blank_labels.as_deref(), Some(&["angle_c".to_owned()][..]));
    let out = check("convert_right_blank", g);
    assert!(!out.svg.contains("γ"));
    insta::assert_snapshot!("convert_right_blank", out.svg);
}

#[test]
fn helper_points_print_no_names() {
    let mut t = triangle(TriangleTemplate::General);
    t.vertex_labels = ["R".into(), "S".into(), "T".into()];
    t.altitude = Some(Vertex::C);
    t.median = Some(Vertex::A);
    let out = check(
        "convert_named_rst",
        to_geometry(&DiagramSpec::Triangle(t)).unwrap(),
    );
    assert_eq!(out.svg.matches(">T<").count(), 1, "{}", out.svg);
}

#[test]
fn label_without_arc_stays_a_label() {
    let mut t = triangle(TriangleTemplate::General);
    t.angle_arcs = [false; 3];
    t.angle_labels = ["α".into(), String::new(), String::new()];
    let g = to_geometry(&DiagramSpec::Triangle(t)).unwrap();
    let mark = g.objects.iter().find(|o| o.id == "angle_a").unwrap();
    assert!(matches!(mark.shape, GeoShape::AngleMark { arcs: 0, .. }));
    check("convert_label_only", g);
}

#[test]
fn presets_keep_their_shape_when_dragged() {
    let g = moved(geometry_preset(GeometryPreset::Parallelogram), "B", 8.0, 1.0);
    let (a, b, c, d) = (at(&g, "A"), at(&g, "B"), at(&g, "C"), at(&g, "D"));
    assert!((c[0] - d[0] - (b[0] - a[0])).abs() < 1e-9 && (c[1] - d[1] - (b[1] - a[1])).abs() < 1e-9);
    let g = moved(geometry_preset(GeometryPreset::Rhombus), "B", 4.0, 2.0);
    let (a, b, c, d) = (at(&g, "A"), at(&g, "B"), at(&g, "C"), at(&g, "D"));
    for (p, q) in [(b, c), (c, d), (d, a)] {
        assert!((dist(p, q) - dist(a, b)).abs() < 1e-9);
    }
    let g = moved(geometry_preset(GeometryPreset::IsoscelesTrapezoid), "D", 1.0, 3.0);
    let (a, b, c, d) = (at(&g, "A"), at(&g, "B"), at(&g, "C"), at(&g, "D"));
    assert!((dist(a, d) - dist(b, c)).abs() < 1e-9);
    let g = moved(geometry_preset(GeometryPreset::ParallelogramRule), "A", 4.0, -1.0);
    let (o, a, b, c) = (at(&g, "O"), at(&g, "A"), at(&g, "B"), at(&g, "C"));
    assert!((c[0] - (a[0] + b[0] - o[0])).abs() < 1e-9 && (c[1] - (a[1] + b[1] - o[1])).abs() < 1e-9);
    for p in [GeometryPreset::House, GeometryPreset::VectorSquare] {
        let g = moved(geometry_preset(p), "B", 5.0, 2.0);
        let (a, b, c, d) = (at(&g, "A"), at(&g, "B"), at(&g, "C"), at(&g, "D"));
        assert!(
            (dist(a, b) - dist(b, c)).abs() < 1e-9 && (dist(a, d) - dist(a, b)).abs() < 1e-9,
            "{p:?}"
        );
    }
}

#[test]
fn vector_names_with_an_index() {
    let mut g = geometry_preset(GeometryPreset::TriangleRule);
    g.objects[0].label = "e_x".into();
    let out = check("vector_index", g);
    assert!(!out.svg.contains("_"), "{}", out.svg);
}
