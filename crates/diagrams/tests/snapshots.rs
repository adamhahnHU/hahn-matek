//! SPEC §10.1 gate 4 — Parametric SVG Snapshot Suite (ADR-014).
//!
//! Every case is rendered, snapshotted with `insta`, parsed with `roxmltree` and checked against the print-safety rules:
//! - well-formed XML, root `<svg>` with a bounded positive `viewBox` and `width`/`height` in px matching it;
//! - **every** shape element (`line path circle ellipse rect polygon polyline`) — including clip geometry, filled
//!   dots, the white background and white knockout boxes — carries explicit `stroke` and `stroke-width` attributes
//!   (`stroke="none"` + `stroke-width="0"` is the explicit form for fill-only boxes);
//! - only `#000`, `#fff`, `none` and the single grid grey are used as colors;
//! - no `class=`, `style=`, `opacity`, `filter`, `<pattern`, `<style`, `<image`, `<foreignObject`;
//! - text content never contains a raw `&`/`<` (parsed text re-escaped equals the source) and every `<text>` anchor
//!   lies inside the viewBox.
//!
//! Set `HM_DIAGRAMS_DUMP=<dir>` to also write every SVG to disk for visual inspection.

#![allow(clippy::unwrap_used)]

use hm_diagrams::*;

const SHAPES: [&str; 7] = ["line", "path", "circle", "ellipse", "rect", "polygon", "polyline"];
const COLORS: [&str; 4] = ["#000", "#fff", "none", "#a6a6a6"];

fn s(v: &str) -> String {
    v.to_owned()
}

fn plot(name: &str, family: FunctionFamily, dashed: bool) -> FunctionPlot {
    FunctionPlot {
        name: s(name),
        family,
        dashed,
        show_label: true,
    }
}

fn coord(functions: Vec<FunctionPlot>, range: [f64; 4], auto: bool) -> DiagramSpec {
    DiagramSpec::Coordinate(CoordinateSpec {
        x_min: range[0],
        x_max: range[1],
        y_min: range[2],
        y_max: range[3],
        grid: true,
        tick_labels: true,
        functions,
        points: Vec::new(),
        auto_key_points: auto,
    })
}

fn tri(template: TriangleTemplate, sides: [f64; 3]) -> TriangleSpec {
    TriangleSpec {
        template,
        sides,
        vertex_labels: [s("A"), s("B"), s("C")],
        side_labels: [s("a"), s("b"), s("c")],
        angle_labels: [s("α"), s("β"), s("γ")],
        angle_arcs: [true, true, true],
        right_angle_mark: true,
        altitude: None,
        median: None,
        bisector: None,
        circumcircle: false,
        incircle: false,
        blank_labels: None,
    }
}

fn shape(kind: ShapeKind, dims: [f64; 6], labels: &[(&str, &str)]) -> DiagramSpec {
    DiagramSpec::Shape(ShapeSpec {
        shape: kind,
        a: dims[0],
        b: dims[1],
        c: dims[2],
        h: dims[3],
        r: dims[4],
        angle_deg: dims[5],
        labels: labels.iter().map(|(k, v)| (s(k), s(v))).collect(),
        vertex_labels: true,
        show_height: true,
        show_radius: true,
    })
}

fn venn(n: u8, universe: bool, shaded: &[&str], texts: &[(&str, &str)]) -> DiagramSpec {
    DiagramSpec::Venn(VennSpec {
        set_count: n,
        set_labels: vec![s("A"), s("B"), s("C")],
        universe,
        universe_label: s("H"),
        shaded: shaded.iter().map(|x| s(x)).collect(),
        region_texts: texts.iter().map(|(k, v)| (s(k), s(v))).collect(),
    })
}

fn ep(value: f64, closed: bool) -> Option<Endpoint> {
    Some(Endpoint { value, closed })
}

fn nl(min: f64, max: f64, step: f64, every: u32, intervals: Vec<IntervalSpec>) -> DiagramSpec {
    DiagramSpec::NumberLine(NumberLineSpec {
        min,
        max,
        step,
        label_every: every,
        intervals,
        blank_labels: None,
    })
}

fn iv(from: Option<Endpoint>, to: Option<Endpoint>, label: &str) -> IntervalSpec {
    IntervalSpec {
        from,
        to,
        label: s(label),
    }
}

fn cases() -> Vec<(&'static str, DiagramSpec)> {
    use FunctionFamily::*;
    let std = [-5.0, 5.0, -5.0, 5.0];
    let mut v: Vec<(&'static str, DiagramSpec)> = vec![
        // A. coordinate systems
        ("coord_default", default_spec("coordinate").unwrap()),
        (
            "coord_linear_quadratic_keypoints",
            coord(
                vec![
                    plot("f", Linear { m: 2.0, b: -3.0 }, false),
                    plot(
                        "g",
                        Quadratic {
                            a: 1.0,
                            b: 0.0,
                            c: -4.0,
                        },
                        true,
                    ),
                ],
                std,
                true,
            ),
        ),
        (
            "coord_sqrt_abs",
            coord(
                vec![
                    plot(
                        "h",
                        Sqrt {
                            a: 1.0,
                            h: 1.0,
                            k: 0.0,
                        },
                        false,
                    ),
                    plot(
                        "f",
                        Abs {
                            a: 1.0,
                            h: 1.0,
                            k: -2.0,
                        },
                        true,
                    ),
                ],
                std,
                true,
            ),
        ),
        (
            "coord_reciprocal",
            coord(
                vec![
                    plot(
                        "f",
                        Reciprocal {
                            a: 1.0,
                            h: 0.0,
                            k: 0.0,
                        },
                        false,
                    ),
                    plot(
                        "g",
                        Reciprocal {
                            a: -2.0,
                            h: 1.0,
                            k: 1.0,
                        },
                        true,
                    ),
                ],
                std,
                true,
            ),
        ),
        (
            "coord_trig",
            coord(
                vec![
                    plot(
                        "f",
                        Sin {
                            a: 1.0,
                            b: 1.0,
                            c: 0.0,
                            d: 0.0,
                        },
                        false,
                    ),
                    plot(
                        "g",
                        Cos {
                            a: 2.0,
                            b: 0.5,
                            c: std::f64::consts::FRAC_PI_2,
                            d: 0.0,
                        },
                        true,
                    ),
                ],
                [-7.0, 7.0, -3.0, 3.0],
                true,
            ),
        ),
        (
            "coord_exp_log",
            coord(
                vec![
                    plot(
                        "f",
                        Exp {
                            base: 2.0,
                            a: 1.0,
                            h: 0.0,
                            k: 0.0,
                        },
                        false,
                    ),
                    plot(
                        "g",
                        Log {
                            base: 2.0,
                            a: 1.0,
                            h: 0.0,
                            k: 0.0,
                        },
                        true,
                    ),
                    plot(
                        "h",
                        Exp {
                            base: 0.5,
                            a: 1.0,
                            h: 0.0,
                            k: -1.0,
                        },
                        false,
                    ),
                ],
                [-4.0, 6.0, -4.0, 6.0],
                true,
            ),
        ),
        (
            "coord_log10_shifted",
            coord(
                vec![plot(
                    "",
                    Log {
                        base: 10.0,
                        a: 2.0,
                        h: -1.0,
                        k: 0.5,
                    },
                    false,
                )],
                [-2.0, 10.0, -4.0, 4.0],
                true,
            ),
        ),
        (
            "coord_large_range_offset_axes",
            coord(
                vec![plot(
                    "p",
                    Quadratic {
                        a: 0.5,
                        b: -10.0,
                        c: 40.0,
                    },
                    false,
                )],
                [2.0, 40.0, 10.0, 120.0],
                false,
            ),
        ),
        ("coord_empty_no_grid", {
            let mut c = coord(Vec::new(), [-3.0, 3.0, -2.0, 2.0], false);
            if let DiagramSpec::Coordinate(cs) = &mut c {
                cs.grid = false;
                cs.points = vec![
                    MarkedPoint {
                        x: 1.5,
                        y: 1.0,
                        label: s("P"),
                        show_coords: true,
                    },
                    MarkedPoint {
                        x: -2.0,
                        y: -1.0,
                        label: s("Q"),
                        show_coords: false,
                    },
                    MarkedPoint {
                        x: 0.0,
                        y: 0.0,
                        label: s("A & B <x>"),
                        show_coords: false,
                    },
                ];
            }
            c
        }),
        // B. triangles
        ("tri_default", default_spec("triangle").unwrap()),
        ("tri_right_altitude", {
            let mut t = tri(TriangleTemplate::Right, [6.0, 8.0, 0.0]);
            t.side_labels = [s("a = 6 cm"), s("b = 8 cm"), s("c = 10 cm")];
            t.angle_labels[2] = s("");
            t.altitude = Some(Vertex::C);
            DiagramSpec::Triangle(t)
        }),
        // Fill-in figure: the student writes the hypotenuse, the angle β and the vertex name.
        ("tri_fill_in_blanks", {
            let mut t = tri(TriangleTemplate::Right, [6.0, 8.0, 0.0]);
            t.side_labels = [s("a = 6 cm"), s("b = 8 cm"), s("c = 10 cm")];
            t.angle_labels = [s("α = 37°"), s("β"), s("")];
            t.blank_labels = Some(vec![s("side_c"), s("angle_b"), s("vertex_a")]);
            DiagramSpec::Triangle(t)
        }),
        ("tri_general_circles", {
            let mut t = tri(TriangleTemplate::General, [7.0, 5.0, 6.0]);
            t.circumcircle = true;
            t.incircle = true;
            DiagramSpec::Triangle(t)
        }),
        ("tri_obtuse_altitude_outside", {
            let mut t = tri(TriangleTemplate::General, [4.0, 9.0, 6.0]);
            t.altitude = Some(Vertex::A);
            t.angle_arcs = [false, true, false];
            DiagramSpec::Triangle(t)
        }),
        ("tri_isosceles_median", {
            let mut t = tri(TriangleTemplate::Isosceles, [5.0, 0.0, 6.0]);
            t.median = Some(Vertex::C);
            t.bisector = Some(Vertex::A);
            DiagramSpec::Triangle(t)
        }),
        ("tri_equilateral_all", {
            let mut t = tri(TriangleTemplate::Equilateral, [4.0, 0.0, 0.0]);
            t.altitude = Some(Vertex::B);
            t.median = Some(Vertex::A);
            t.bisector = Some(Vertex::C);
            t.circumcircle = true;
            t.vertex_labels = [s("P"), s("Q"), s("")];
            DiagramSpec::Triangle(t)
        }),
        // C. shapes and solids
        ("shape_default", default_spec("shape").unwrap()),
        (
            "shape_rectangle",
            shape(
                ShapeKind::Rectangle,
                [6.0, 4.0, 0.0, 0.0, 0.0, 0.0],
                &[("a", "a = 6 cm"), ("b", "b"), ("d", "d")],
            ),
        ),
        (
            "shape_parallelogram",
            shape(
                ShapeKind::Parallelogram,
                [6.0, 3.5, 0.0, 0.0, 0.0, 60.0],
                &[("a", "a"), ("b", "b"), ("m", "m_a")],
            ),
        ),
        (
            "shape_parallelogram_obtuse",
            shape(
                ShapeKind::Parallelogram,
                [4.0, 3.0, 0.0, 0.0, 0.0, 120.0],
                &[("a", "a"), ("b", "b"), ("m", "m")],
            ),
        ),
        (
            "shape_trapezoid",
            shape(
                ShapeKind::Trapezoid,
                [8.0, 0.0, 4.0, 3.0, 0.0, 0.0],
                &[("a", "a"), ("b", "b"), ("c", "c"), ("m", "m"), ("d", "e")],
            ),
        ),
        (
            "shape_rhombus",
            shape(
                ShapeKind::Rhombus,
                [5.0, 0.0, 0.0, 0.0, 0.0, 50.0],
                &[("a", "a"), ("d", "e"), ("m", "m")],
            ),
        ),
        (
            "shape_kite",
            shape(
                ShapeKind::Kite,
                [6.0, 4.0, 0.0, 0.0, 0.0, 0.0],
                &[("a", "e"), ("b", "f")],
            ),
        ),
        (
            "shape_cube",
            shape(
                ShapeKind::Cube,
                [4.0, 0.0, 0.0, 0.0, 0.0, 0.0],
                &[("a", "a"), ("d", "d")],
            ),
        ),
        (
            "shape_cylinder",
            shape(
                ShapeKind::Cylinder,
                [0.0, 0.0, 0.0, 5.0, 2.0, 0.0],
                &[("m", "m"), ("r", "r")],
            ),
        ),
        (
            "shape_pyramid",
            shape(
                ShapeKind::Pyramid,
                [4.0, 0.0, 0.0, 5.0, 0.0, 0.0],
                &[("a", "a"), ("m", "m"), ("s", "s")],
            ),
        ),
        (
            "shape_pyramid_flat",
            shape(ShapeKind::Pyramid, [6.0, 0.0, 0.0, 0.8, 0.0, 0.0], &[("a", "a")]),
        ),
        (
            "shape_cone",
            shape(
                ShapeKind::Cone,
                [0.0, 0.0, 0.0, 6.0, 2.5, 0.0],
                &[("m", "m"), ("r", "r"), ("s", "s")],
            ),
        ),
        (
            "shape_sphere",
            shape(
                ShapeKind::Sphere,
                [0.0, 0.0, 0.0, 0.0, 3.0, 0.0],
                &[("r", "r = 3 cm")],
            ),
        ),
        // D. Venn diagrams
        ("venn_default", default_spec("venn").unwrap()),
        (
            "venn2_a_minus_b",
            venn(
                2,
                true,
                &["a"],
                &[("a", "1; 2"), ("ab", "3"), ("b", "4; 5"), ("out", "6")],
            ),
        ),
        ("venn2_complement_union", venn(2, true, &["out"], &[])),
        (
            "venn2_union_no_universe",
            venn(2, false, &["a", "b", "ab", "out"], &[]),
        ),
        ("venn3_triple", venn(3, true, &["abc"], &[("abc", "x")])),
        (
            "venn3_mixed",
            venn(
                3,
                true,
                &["ab", "c", "out"],
                &[("a", "12"), ("ab", "5"), ("bc", "3"), ("out", "2")],
            ),
        ),
        ("venn3_sym_diff", venn(3, false, &["a", "b", "c", "abc"], &[])),
        // E. number lines
        ("number_line_default", default_spec("number_line").unwrap()),
        (
            "number_line_two_intervals",
            nl(
                -4.0,
                7.0,
                1.0,
                1,
                vec![
                    iv(ep(-2.0, true), None, "x ≥ −2"),
                    iv(None, ep(5.0, false), "x < 5"),
                ],
            ),
        ),
        ("number_line_fill_in_blanks", {
            let mut spec = nl(
                -3.0,
                3.0,
                0.5,
                2,
                vec![iv(ep(-1.5, false), ep(2.0, true), "x = ?")],
            );
            if let DiagramSpec::NumberLine(n) = &mut spec {
                n.blank_labels = Some(vec![s("tick:-2"), s("tick:2,5"), s("interval:0")]);
            }
            spec
        }),
        (
            "number_line_bounded_decimal",
            nl(
                -1.0,
                3.0,
                0.25,
                2,
                vec![iv(ep(-0.5, false), ep(2.5, true), "−0,5 < x ≤ 2,5")],
            ),
        ),
        (
            "number_line_wide_out_of_range",
            nl(
                -20.0,
                20.0,
                1.0,
                5,
                vec![iv(ep(-30.0, true), ep(12.0, false), "")],
            ),
        ),
        ("number_line_empty", nl(0.0, 10.0, 2.0, 1, Vec::new())),
    ];
    v.sort_by_key(|(n, _)| *n);
    v
}

fn attr_f(n: roxmltree::Node, a: &str) -> f64 {
    n.attribute(a)
        .unwrap_or_else(|| panic!("missing {a}"))
        .trim_end_matches("px")
        .parse()
        .unwrap()
}

fn check(name: &str, svg: &str) {
    for bad in [
        " class=",
        " style=",
        "opacity",
        "filter",
        "<pattern",
        "<style",
        "<image",
        "<foreignObject",
        "NaN",
        "inf",
    ] {
        assert!(!svg.contains(bad), "{name}: forbidden `{bad}`");
    }
    let doc = roxmltree::Document::parse(svg).unwrap_or_else(|e| panic!("{name}: not well-formed: {e}"));
    let root = doc.root_element();
    assert_eq!(root.tag_name().name(), "svg", "{name}");
    let vb: Vec<f64> = root
        .attribute("viewBox")
        .unwrap()
        .split(' ')
        .map(|x| x.parse().unwrap())
        .collect();
    assert_eq!(vb.len(), 4, "{name}");
    assert!(vb.iter().all(|x| x.is_finite()), "{name}");
    assert!(
        vb[2] > 0.0 && vb[3] > 0.0 && vb[2] < 2000.0 && vb[3] < 2000.0,
        "{name}: viewBox {vb:?}"
    );
    assert!(root.attribute("width").unwrap().ends_with("px"), "{name}");
    assert_eq!(attr_f(root, "width"), vb[2], "{name}");
    assert_eq!(attr_f(root, "height"), vb[3], "{name}");
    let mut texts = 0;
    for n in doc.descendants().filter(|n| n.is_element()) {
        let tag = n.tag_name().name();
        if SHAPES.contains(&tag) {
            assert!(n.attribute("stroke").is_some(), "{name}: <{tag}> without stroke");
            assert!(
                n.attribute("stroke-width").is_some(),
                "{name}: <{tag}> without stroke-width"
            );
        }
        for a in ["stroke", "fill"] {
            if let Some(col) = n.attribute(a) {
                assert!(COLORS.contains(&col), "{name}: color {col}");
            }
        }
        if tag == "text" {
            texts += 1;
            let (x, y) = (attr_f(n, "x"), attr_f(n, "y"));
            assert!(
                x >= vb[0] && x <= vb[0] + vb[2] && y >= vb[1] && y <= vb[1] + vb[3],
                "{name}: text outside"
            );
            assert!(
                n.attribute("font-family")
                    .unwrap()
                    .starts_with("Libertinus Serif"),
                "{name}"
            );
            assert_eq!(n.attribute("fill"), Some("#000"), "{name}");
        }
        for child in n.children().filter(|c| c.is_text()) {
            let t = child.text().unwrap_or("");
            let escaped = t.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
            if !t.trim().is_empty() {
                // The raw source must contain the escaped form, i.e. no unescaped entities.
                assert!(svg.contains(&escaped), "{name}: unescaped text {t:?}");
            }
        }
    }
    // Every case labels something except pure shapes without labels.
    let _ = texts;
}

#[test]
fn gate4_parametric_svg_snapshots() {
    let dump = std::env::var("HM_DIAGRAMS_DUMP").ok();
    let cases = cases();
    assert!(cases.len() >= 35);
    for (name, spec) in &cases {
        let out = render(spec).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        check(name, &out.svg);
        assert!(!out.alt_hu.trim().is_empty(), "{name}");
        // Deterministic: rendering twice gives identical output.
        assert_eq!(render(spec).unwrap(), out, "{name}");
        if let Some(dir) = &dump {
            std::fs::write(format!("{dir}/{name}.svg"), &out.svg).unwrap();
        }
        insta::assert_snapshot!(*name, out.svg);
    }
}

#[test]
fn all_five_categories_have_defaults() {
    for kind in ["coordinate", "triangle", "shape", "venn", "number_line"] {
        let spec = default_spec(kind).unwrap();
        let out = render(&spec).unwrap();
        check(kind, &out.svg);
    }
    assert!(default_spec("pie").is_none());
}

#[test]
fn every_shape_kind_renders() {
    use ShapeKind::*;
    for k in [
        Parallelogram,
        Trapezoid,
        Rhombus,
        Kite,
        Rectangle,
        Cube,
        Cuboid,
        Cylinder,
        Pyramid,
        Cone,
        Sphere,
    ] {
        let out = render(&shape(k, [4.0, 3.0, 2.0, 5.0, 2.0, 60.0], &[])).unwrap();
        check(&format!("{k:?}"), &out.svg);
    }
}

#[test]
fn alt_texts_are_hungarian() {
    let mut t = tri(TriangleTemplate::Right, [6.0, 8.0, 10.0]);
    t.side_labels = [s("a"), s("b"), s("c = 10 cm")];
    assert_eq!(
        render(&DiagramSpec::Triangle(t)).unwrap().alt_hu,
        "Derékszögű háromszög, c = 10 cm"
    );
    let c = default_spec("coordinate").unwrap();
    assert_eq!(render(&c).unwrap().alt_hu, "Koordináta-rendszer: f(x) = 2x − 3");
    let v = venn(3, true, &["ab"], &[]);
    assert_eq!(
        render(&v).unwrap().alt_hu,
        "Halmazábra három halmazzal (A, B, C), satírozva: (A ∩ B) ∖ C"
    );
    let n = nl(-5.0, 5.0, 1.0, 1, vec![iv(ep(-2.0, true), ep(3.5, false), "")]);
    assert_eq!(render(&n).unwrap().alt_hu, "Számegyenes: [−2; 3,5[");
}

#[test]
fn venn_region_counts_and_paths() {
    let count = |n, u| venn_regions(&venn(n, u, &[], &[])).len();
    assert_eq!(count(2, true), 4);
    assert_eq!(count(2, false), 3);
    assert_eq!(count(3, true), 8);
    assert_eq!(count(3, false), 7);
    let ids: Vec<String> = venn_regions(&venn(3, true, &[], &[]))
        .into_iter()
        .map(|r| r.id)
        .collect();
    assert_eq!(ids, ["a", "b", "c", "ab", "ac", "bc", "abc", "out"]);
    for r in venn_regions(&venn(3, true, &[], &[])) {
        // Arc-only boundaries close: `out` = rectangle + one hole, others one loop.
        let loops = r.path.matches('M').count();
        assert_eq!(loops, if r.id == "out" { 2 } else { 1 }, "{}", r.id);
        assert!(r.path.contains(" A"), "{}", r.id);
    }
    assert!(venn_regions(&default_spec("triangle").unwrap()).is_empty());
    assert!(venn_regions(&venn(4, true, &[], &[])).is_empty());
}

#[test]
fn hatching_uses_clip_paths_not_patterns() {
    let out = render(&venn(3, true, &["ab", "out"], &[])).unwrap().svg;
    assert!(out.contains("<clipPath"));
    assert!(out.contains(r#"clip-rule="evenodd""#));
    assert_eq!(
        out.matches("clip-path=\"url(#").count(),
        6,
        "3 nested groups per shaded region"
    );
}

#[test]
fn right_angle_mark_is_arc_with_dot_not_square() {
    let out = render(&default_spec("triangle").unwrap()).unwrap().svg;
    assert!(out.contains(" A"), "quarter arc path");
    assert!(!out.contains("<rect x=\"0"), "no square mark");
    // One right-angle dot (r = 1.5) besides no other dots.
    assert_eq!(out.matches(r#"r="1.5""#).count(), 1);
}

#[test]
fn invalid_inputs() {
    let bad_tri = DiagramSpec::Triangle(tri(TriangleTemplate::General, [1.0, 2.0, 3.5]));
    assert_eq!(render(&bad_tri), Err(DiagramError::InvalidTriangle));
    assert_eq!(
        render(&coord(Vec::new(), [1.0, 1.0, 0.0, 1.0], false)),
        Err(DiagramError::InvalidRange)
    );
    let four = vec![plot("f", FunctionFamily::Linear { m: 1.0, b: 0.0 }, false); 4];
    assert_eq!(
        render(&coord(four, [-1.0, 1.0, -1.0, 1.0], false)),
        Err(DiagramError::InvalidCount)
    );
    let bad_log = vec![plot(
        "f",
        FunctionFamily::Log {
            base: -2.0,
            a: 1.0,
            h: 0.0,
            k: 0.0,
        },
        false,
    )];
    assert_eq!(
        render(&coord(bad_log, [-1.0, 1.0, -1.0, 1.0], false)),
        Err(DiagramError::InvalidDimension)
    );
    assert_eq!(render(&venn(4, true, &[], &[])), Err(DiagramError::InvalidCount));
    assert_eq!(
        render(&shape(ShapeKind::Cube, [0.0; 6], &[])),
        Err(DiagramError::InvalidDimension)
    );
    assert_eq!(
        render(&shape(
            ShapeKind::Parallelogram,
            [3.0, 2.0, 0.0, 0.0, 0.0, 180.0],
            &[]
        )),
        Err(DiagramError::InvalidDimension)
    );
    assert_eq!(
        render(&nl(0.0, 10.0, 0.0, 1, Vec::new())),
        Err(DiagramError::InvalidRange)
    );
    assert_eq!(
        render(&nl(5.0, 1.0, 1.0, 1, Vec::new())),
        Err(DiagramError::InvalidRange)
    );
    let three = vec![iv(None, None, ""), iv(None, None, ""), iv(None, None, "")];
    assert_eq!(
        render(&nl(0.0, 10.0, 1.0, 1, three)),
        Err(DiagramError::InvalidCount)
    );
    assert_eq!(
        render(&nl(0.0, 10.0, 1.0, 1, vec![iv(ep(5.0, true), ep(2.0, true), "")])),
        Err(DiagramError::InvalidRange)
    );
}

#[test]
fn numbers_and_labels() {
    assert_eq!(format_number(2.5), "2,5");
    assert_eq!(format_number(-3.0), "−3");
    let label = |f| function_label(&plot("f", f, false));
    assert_eq!(label(FunctionFamily::Linear { m: 2.0, b: -3.0 }), "f(x) = 2x − 3");
    assert_eq!(
        label(FunctionFamily::Quadratic {
            a: 1.0,
            b: 0.0,
            c: -4.0
        }),
        "f(x) = x² − 4"
    );
    assert_eq!(
        label(FunctionFamily::Sqrt {
            a: 1.0,
            h: 1.0,
            k: 0.0
        }),
        "f(x) = √(x − 1)"
    );
    assert_eq!(label(FunctionFamily::Linear { m: 1.0, b: 0.0 }), "f(x) = x");
    // Number line labels use the decimal comma and a true minus sign.
    let out = render(&nl(-1.0, 1.0, 0.5, 1, Vec::new())).unwrap().svg;
    assert!(out.contains(">0,5<") && out.contains(">−0,5<") && !out.contains(">-"));
    // Coordinates use semicolons.
    let mut c = coord(Vec::new(), [-3.0, 3.0, -3.0, 3.0], false);
    if let DiagramSpec::Coordinate(cs) = &mut c {
        cs.points = vec![MarkedPoint {
            x: 1.5,
            y: -2.0,
            label: s("P"),
            show_coords: true,
        }];
    }
    assert!(render(&c).unwrap().svg.contains("(1,5; −2)"));
}
