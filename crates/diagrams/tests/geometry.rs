//! H. Geometry construction scene (ADR-023): snapshots of every point definition and object, SVG lint, construction
//! errors naming the failing step, hit regions, the frame used for dragging, and a no-panic property test.

#![allow(clippy::unwrap_used)]

mod support;

use hm_diagrams::*;
use proptest::prelude::*;

fn s(v: &str) -> String {
    v.to_owned()
}

fn fr(id: &str, x: f64, y: f64) -> GeoPoint {
    pt(id, PointDef::Free { x, y })
}

fn pt(id: &str, def: PointDef) -> GeoPoint {
    GeoPoint {
        id: s(id),
        def,
        label: None,
        dot: false,
    }
}

fn dot(mut q: GeoPoint) -> GeoPoint {
    q.dot = true;
    q
}

fn unnamed(mut q: GeoPoint) -> GeoPoint {
    q.label = Some(String::new());
    q
}

fn ob(id: &str, shape: GeoShape) -> GeoObject {
    GeoObject {
        id: s(id),
        shape,
        style: GeoStyle::Main,
        label: String::new(),
        hidden: false,
    }
}

fn styled(mut o: GeoObject, style: GeoStyle) -> GeoObject {
    o.style = style;
    o
}

fn labelled(mut o: GeoObject, label: &str) -> GeoObject {
    o.label = s(label);
    o
}

fn seg(a: &str, b: &str) -> GeoShape {
    GeoShape::Segment { a: s(a), b: s(b) }
}

fn poly(ids: &[&str]) -> GeoShape {
    GeoShape::Polygon {
        points: ids.iter().map(|i| s(i)).collect(),
    }
}

fn scene(points: Vec<GeoPoint>, objects: Vec<GeoObject>) -> GeometrySpec {
    GeometrySpec {
        points,
        objects,
        schematic: false,
        blank_labels: None,
    }
}

fn base() -> GeometrySpec {
    let DiagramSpec::Geometry(g) = default_spec("geometry").unwrap() else {
        unreachable!()
    };
    g
}

fn cases() -> Vec<(&'static str, GeometrySpec)> {
    let mut out = vec![("geometry_default_trapezoid", base())];

    // Circle with an inscribed quadrilateral and a diameter (Kör részei).
    out.push((
        "geometry_inscribed_quadrilateral",
        scene(
            vec![
                dot(fr("O", 0.0, 0.0)),
                unnamed(fr("R", 4.0, 0.0)),
                pt(
                    "A",
                    PointDef::OnCircle {
                        circle: s("k"),
                        angle_deg: 200.0,
                    },
                ),
                pt(
                    "B",
                    PointDef::OnCircle {
                        circle: s("k"),
                        angle_deg: 290.0,
                    },
                ),
                pt(
                    "C",
                    PointDef::OnCircle {
                        circle: s("k"),
                        angle_deg: 20.0,
                    },
                ),
                pt(
                    "D",
                    PointDef::OnCircle {
                        circle: s("k"),
                        angle_deg: 120.0,
                    },
                ),
            ],
            vec![
                labelled(
                    ob(
                        "k",
                        GeoShape::Circle {
                            center: s("O"),
                            through: Some(s("R")),
                            r: None,
                        },
                    ),
                    "k",
                ),
                ob("", poly(&["A", "B", "C", "D"])),
                styled(ob("", seg("A", "C")), GeoStyle::Dashed),
                labelled(
                    ob(
                        "",
                        GeoShape::AngleMark {
                            vertex: s("B"),
                            from: s("A"),
                            to: s("C"),
                            arcs: 1,
                        },
                    ),
                    "β",
                ),
                labelled(
                    ob(
                        "",
                        GeoShape::AngleMark {
                            vertex: s("D"),
                            from: s("C"),
                            to: s("A"),
                            arcs: 2,
                        },
                    ),
                    "δ",
                ),
            ],
        ),
    ));

    // Tangent from an external point: the touching point is where the Thales circle over OP meets k.
    out.push((
        "geometry_tangent_from_external_point",
        scene(
            vec![
                dot(fr("O", 0.0, 0.0)),
                dot(fr("P", 7.0, 0.0)),
                unnamed(pt("F", PointDef::Midpoint { a: s("O"), b: s("P") })),
                pt(
                    "E",
                    PointDef::Intersection {
                        a: s("k"),
                        b: s("thales"),
                        which: 0,
                    },
                ),
            ],
            vec![
                labelled(
                    ob(
                        "k",
                        GeoShape::Circle {
                            center: s("O"),
                            through: None,
                            r: Some(3.0),
                        },
                    ),
                    "k",
                ),
                styled(
                    ob(
                        "thales",
                        GeoShape::Circle {
                            center: s("F"),
                            through: Some(s("O")),
                            r: None,
                        },
                    ),
                    GeoStyle::Hidden,
                ),
                labelled(ob("", seg("O", "E")), "r"),
                ob("", GeoShape::Ray { a: s("P"), b: s("E") }),
                styled(ob("", seg("O", "P")), GeoStyle::Dashed),
                ob(
                    "",
                    GeoShape::RightAngle {
                        vertex: s("E"),
                        from: s("O"),
                        to: s("P"),
                    },
                ),
            ],
        ),
    ));

    // Regular hexagon with vectors a and b from the centre (11. Vektorok image57).
    let mut hex: Vec<GeoPoint> = vec![dot(fr("O", 0.0, 0.0))];
    for (k, id) in ["A", "B", "C", "D", "E", "F"].iter().enumerate() {
        hex.push(pt(
            id,
            PointDef::RegularPolygonVertex {
                center: s("O"),
                r: 3.0,
                n: 6,
                k: k as u32,
                start_deg: 180.0,
            },
        ));
    }
    out.push((
        "geometry_hexagon_vectors",
        scene(
            hex,
            vec![
                ob("", poly(&["A", "B", "C", "D", "E", "F"])),
                labelled(
                    ob(
                        "a",
                        GeoShape::Vector {
                            from: s("O"),
                            to: s("A"),
                        },
                    ),
                    "\\vec{a}",
                ),
                labelled(
                    ob(
                        "b",
                        GeoShape::Vector {
                            from: s("O"),
                            to: s("B"),
                        },
                    ),
                    "\\vec{b}",
                ),
            ],
        ),
    ));

    // Triangle cut by a parallel: intersections, translation, parallel marks, a dimension and a brace.
    out.push((
        "geometry_triangle_cut_by_parallel",
        GeometrySpec {
            points: vec![
                fr("A", 0.0, 0.0),
                fr("B", 9.0, 0.0),
                fr("C", 3.0, 6.0),
                pt(
                    "P",
                    PointDef::OnSegment {
                        a: s("C"),
                        b: s("A"),
                        t: 0.4,
                    },
                ),
                unnamed(pt(
                    "P2",
                    PointDef::Translate {
                        p: s("P"),
                        by: s("ab"),
                    },
                )),
                pt(
                    "Q",
                    PointDef::Intersection {
                        a: s("pp"),
                        b: s("bc"),
                        which: 0,
                    },
                ),
            ],
            objects: vec![
                styled(
                    ob(
                        "ab",
                        GeoShape::Vector {
                            from: s("A"),
                            to: s("B"),
                        },
                    ),
                    GeoStyle::Hidden,
                ),
                styled(ob("pp", seg("P", "P2")), GeoStyle::Hidden),
                styled(ob("bc", seg("B", "C")), GeoStyle::Hidden),
                ob("", poly(&["A", "B", "C"])),
                ob("", seg("P", "Q")),
                ob(
                    "",
                    GeoShape::ParallelMarks {
                        a: s("P"),
                        b: s("Q"),
                        count: 1,
                    },
                ),
                ob(
                    "",
                    GeoShape::ParallelMarks {
                        a: s("A"),
                        b: s("B"),
                        count: 1,
                    },
                ),
                labelled(
                    ob(
                        "d1",
                        GeoShape::Dimension {
                            a: s("A"),
                            b: s("B"),
                            kind: DimensionKind::Arrow,
                            flip: false,
                        },
                    ),
                    "12 cm",
                ),
                labelled(
                    ob(
                        "d2",
                        GeoShape::Dimension {
                            a: s("P"),
                            b: s("C"),
                            kind: DimensionKind::Brace,
                            flip: false,
                        },
                    ),
                    "x",
                ),
            ],
            schematic: true,
            blank_labels: Some(vec![s("d2")]),
        },
    ));

    // Arc, sector, hatching, a rotation, equal ticks, a line and free text.
    out.push((
        "geometry_sector_hatch_rotation_text",
        scene(
            vec![
                dot(fr("O", 0.0, 0.0)),
                fr("A", 4.0, 0.0),
                pt(
                    "B",
                    PointDef::Rotate {
                        p: s("A"),
                        center: s("O"),
                        degrees: 70.0,
                    },
                ),
                pt(
                    "C",
                    PointDef::Rotate {
                        p: s("A"),
                        center: s("O"),
                        degrees: 160.0,
                    },
                ),
                unnamed(fr("L1", -5.0, -2.0)),
                unnamed(fr("L2", 5.0, -1.0)),
            ],
            vec![
                ob(
                    "",
                    GeoShape::Hatch {
                        points: vec![s("O"), s("A"), s("B")],
                    },
                ),
                ob(
                    "",
                    GeoShape::Sector {
                        center: s("O"),
                        from: s("A"),
                        to: s("B"),
                    },
                ),
                styled(
                    ob(
                        "",
                        GeoShape::Arc {
                            center: s("O"),
                            from: s("B"),
                            to: s("C"),
                        },
                    ),
                    GeoStyle::Dashed,
                ),
                ob("", seg("O", "C")),
                ob(
                    "",
                    GeoShape::EqualTicks {
                        a: s("O"),
                        b: s("A"),
                        count: 2,
                    },
                ),
                ob(
                    "",
                    GeoShape::EqualTicks {
                        a: s("O"),
                        b: s("C"),
                        count: 2,
                    },
                ),
                labelled(
                    ob(
                        "",
                        GeoShape::AngleMark {
                            vertex: s("O"),
                            from: s("A"),
                            to: s("B"),
                            arcs: 1,
                        },
                    ),
                    "70^\\circ",
                ),
                labelled(
                    ob(
                        "",
                        GeoShape::Line {
                            a: s("L1"),
                            b: s("L2"),
                        },
                    ),
                    "e",
                ),
                labelled(ob("", GeoShape::Text { x: 2.5, y: 3.5 }), "T = ?"),
            ],
        ),
    ));

    // Foot of a perpendicular outside the segment, and point names left as student blanks.
    let mut blanks = base();
    blanks.blank_labels = Some(vec![s("C"), s("T")]);
    out.push(("geometry_blank_point_names", blanks));

    out
}

#[test]
fn geometry_snapshots() {
    let dump = std::env::var("HM_DIAGRAMS_DUMP").ok();
    for (name, spec) in cases() {
        let ds = DiagramSpec::Geometry(spec);
        let out = render(&ds).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        support::lint_svg(name, &out.svg);
        support::freeze_if_requested(&format!("case-{name}"), &ds);
        assert!(!out.alt_hu.trim().is_empty(), "{name}");
        assert_eq!(render(&ds).unwrap(), out, "{name}: deterministic");
        if let Some(dir) = &dump {
            std::fs::write(format!("{dir}/{name}.svg"), &out.svg).unwrap();
        }
        insta::assert_snapshot!(name, out.svg);
    }
}

fn eval(spec: &GeometrySpec) -> Vec<[f64; 2]> {
    geometry_points(spec).unwrap()
}

fn close(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9
}

#[test]
fn points_are_constructed_exactly() {
    let c = cases();
    let get = |n: &str| c.iter().find(|x| x.0 == n).unwrap().1.clone();
    // Foot of the altitude from D(2; 3,5) on AB is T(2; 0).
    assert!(close(eval(&base())[4], [2.0, 0.0]));
    // The tangent point E satisfies OE ⟂ PE and |OE| = 3, and lies above OP (left of O → F).
    let t = eval(&get("geometry_tangent_from_external_point"));
    let (o, pp, e) = (t[0], t[1], t[3]);
    let dot = (e[0] - o[0]) * (e[0] - pp[0]) + (e[1] - o[1]) * (e[1] - pp[1]);
    assert!(dot.abs() < 1e-9 && (e[0].hypot(e[1]) - 3.0).abs() < 1e-9 && e[1] > 0.0);
    // Q lies on BC and PQ ∥ AB.
    let q = eval(&get("geometry_triangle_cut_by_parallel"));
    assert!((q[5][1] - q[3][1]).abs() < 1e-9);
    // Hexagon vertex 0 at 180°, vertex 1 at 240°.
    let h = eval(&get("geometry_hexagon_vectors"));
    assert!(close(h[1], [-3.0, 0.0]));
    assert!((h[2][0] + 1.5).abs() < 1e-9 && (h[2][1] + 3.0 * 3f64.sqrt() / 2.0).abs() < 1e-9);
}

fn err(spec: GeometrySpec) -> DiagramError {
    render(&DiagramSpec::Geometry(spec)).unwrap_err()
}

#[test]
fn construction_errors_name_the_failing_step() {
    // Parallel lines.
    let mut g = scene(
        vec![
            fr("A", 0.0, 0.0),
            fr("B", 4.0, 0.0),
            fr("C", 0.0, 2.0),
            fr("D", 4.0, 2.0),
            pt(
                "X",
                PointDef::Intersection {
                    a: s("l1"),
                    b: s("l2"),
                    which: 0,
                },
            ),
        ],
        vec![
            ob("l1", GeoShape::Line { a: s("A"), b: s("B") }),
            ob("l2", GeoShape::Line { a: s("C"), b: s("D") }),
        ],
    );
    assert_eq!(
        err(g.clone()),
        DiagramError::ConstructionFailed {
            id: s("X"),
            reason: ConstructionFailure::Parallel
        }
    );
    // A circle missing a line.
    g.objects[1] = ob(
        "l2",
        GeoShape::Circle {
            center: s("C"),
            through: None,
            r: Some(1.0),
        },
    );
    assert_eq!(
        err(g.clone()),
        DiagramError::ConstructionFailed {
            id: s("X"),
            reason: ConstructionFailure::NoIntersection
        }
    );
    // A forward reference and a missing id.
    let fwd = scene(
        vec![
            pt("M", PointDef::Midpoint { a: s("A"), b: s("B") }),
            fr("A", 0.0, 0.0),
            fr("B", 1.0, 0.0),
        ],
        vec![],
    );
    // The error names the step that refers to the missing id (M), not the id itself.
    assert_eq!(err(fwd), DiagramError::UnknownReference { id: s("M") });
    let missing = scene(vec![fr("A", 0.0, 0.0)], vec![ob("", seg("A", "Z"))]);
    assert_eq!(err(missing), DiagramError::UnknownReference { id: s("object:0") });
    // Points and objects share one name space.
    let clash = scene(
        vec![fr("k", 0.0, 0.0), fr("A", 1.0, 0.0)],
        vec![ob("k", seg("k", "A"))],
    );
    assert_eq!(err(clash), DiagramError::InvalidData);
    // A hidden object keeps its style and is not printed.
    let mut dashed = styled(ob("", seg("k", "A")), GeoStyle::Dashed);
    dashed.hidden = true;
    let hidden = scene(vec![dot(fr("k", 0.0, 0.0)), dot(fr("A", 1.0, 0.0))], vec![dashed]);
    let svg = render(&DiagramSpec::Geometry(hidden)).unwrap().svg;
    assert!(!svg.contains("stroke-dasharray"), "{svg}");
    // A foot on a circle: wrong object type.
    let wrong = scene(
        vec![
            fr("A", 0.0, 0.0),
            fr("B", 2.0, 0.0),
            pt(
                "T",
                PointDef::Foot {
                    p: s("B"),
                    line: s("k"),
                },
            ),
        ],
        vec![ob(
            "k",
            GeoShape::Circle {
                center: s("A"),
                through: Some(s("B")),
                r: None,
            },
        )],
    );
    assert_eq!(
        err(wrong),
        DiagramError::ConstructionFailed {
            id: s("T"),
            reason: ConstructionFailure::WrongObject
        }
    );
    // Bad polygon parameters and an unnamed object's reference.
    let bad_n = scene(
        vec![
            fr("O", 0.0, 0.0),
            pt(
                "A",
                PointDef::RegularPolygonVertex {
                    center: s("O"),
                    r: 1.0,
                    n: 2,
                    k: 0,
                    start_deg: 90.0,
                },
            ),
        ],
        vec![],
    );
    assert!(matches!(
        err(bad_n),
        DiagramError::ConstructionFailed {
            reason: ConstructionFailure::BadParameter,
            ..
        }
    ));
    let flat = scene(
        vec![fr("A", 0.0, 0.0), fr("B", 1.0, 0.0)],
        vec![ob(
            "",
            GeoShape::Polygon {
                points: vec![s("A"), s("B")],
            },
        )],
    );
    assert_eq!(
        err(flat),
        DiagramError::ConstructionFailed {
            id: s("object:0"),
            reason: ConstructionFailure::BadParameter
        }
    );
    // Duplicate ids and empty scenes.
    let dup = scene(vec![fr("A", 0.0, 0.0), fr("A", 1.0, 0.0)], vec![]);
    assert_eq!(err(dup), DiagramError::InvalidData);
    assert_eq!(err(scene(vec![], vec![])), DiagramError::InvalidCount);
}

#[test]
fn errors_serialize_with_the_failing_id() {
    let e = DiagramError::ConstructionFailed {
        id: s("X"),
        reason: ConstructionFailure::Parallel,
    };
    assert_eq!(
        serde_json::to_string(&e).unwrap(),
        r#"{"code":"construction_failed","id":"X","reason":"parallel"}"#
    );
}

fn centre(path: &str) -> (f64, f64) {
    let n: Vec<f64> = path[1..]
        .split(['m', ',', ' '])
        .take(2)
        .map(|x| x.parse().unwrap())
        .collect();
    (n[0], n[1])
}

#[test]
fn hit_regions_and_frame_agree() {
    let ds = DiagramSpec::Geometry(base());
    let regions = hit_regions(&ds);
    let points: Vec<&HitRegion> = regions.iter().filter(|r| r.kind == HitKind::Point).collect();
    let ids: Vec<&str> = points.iter().map(|r| r.id.as_str()).collect();
    assert_eq!(ids, ["point:A", "point:B", "point:C", "point:D", "point:T"]);
    assert!(
        regions
            .iter()
            .any(|r| r.kind == HitKind::Object && r.id == "object:1")
    );
    // The hidden segment `ab` has no region.
    assert!(!regions.iter().any(|r| r.id == "object:0"));
    let f = geometry_frame(&ds).unwrap();
    for (r, q) in points.iter().zip(geometry_points(&base()).unwrap()) {
        let (x, y) = centre(&r.path);
        assert!((x - (f.origin_x + q[0] * f.scale)).abs() < 0.01, "{}", r.id);
        assert!((y - (f.origin_y - q[1] * f.scale)).abs() < 0.01, "{}", r.id);
    }
}

#[test]
fn minimal_json_uses_defaults() {
    let ds: DiagramSpec = serde_json::from_str(
        r#"{"kind":"geometry","points":[{"id":"A","def":{"type":"free","x":0,"y":0}},{"id":"B","def":{"type":"free","x":3,"y":0}}],"objects":[{"shape":{"type":"segment","a":"A","b":"B"},"label":"3 cm"}]}"#,
    )
    .unwrap();
    let out = render(&ds).unwrap();
    assert_eq!(out.alt_hu, "Geometriai ábra: A, B pont; 1 szakasz.");
    let json = serde_json::to_string(&ds).unwrap();
    assert!(!json.contains("blank_labels") && !json.contains("\"label\":null"));
}

#[test]
fn schematic_note_is_printed() {
    let mut g = base();
    g.schematic = true;
    let out = render(&DiagramSpec::Geometry(g)).unwrap();
    assert!(out.svg.contains("nem méretarányos"));
    assert!(out.alt_hu.ends_with("Az ábra nem méretarányos."));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]
    #[test]
    fn never_panics(
        coords in prop::collection::vec((-50.0f64..50.0, -50.0f64..50.0), 1..6),
        defs in prop::collection::vec((0u8..9, 0usize..8, 0usize..8, -3.0f64..3.0), 0..8),
        shapes in prop::collection::vec((0u8..15, 0usize..12, 0usize..12, 0usize..12), 0..10),
    ) {
        let mut points: Vec<GeoPoint> = coords.iter().enumerate().map(|(i, &(x, y))| fr(&format!("P{i}"), x, y)).collect();
        let pid = |k: usize| format!("P{}", k % 14);
        let oid = |k: usize| format!("o{}", k % 10);
        for (i, &(kind, a, b, t)) in defs.iter().enumerate() {
            let def = match kind {
                0 => PointDef::Midpoint { a: pid(a), b: pid(b) },
                1 => PointDef::OnSegment { a: pid(a), b: pid(b), t },
                2 => PointDef::OnCircle { circle: oid(a), angle_deg: t * 100.0 },
                3 => PointDef::Intersection { a: oid(a), b: oid(b), which: (b % 2) as u8 },
                4 => PointDef::Foot { p: pid(a), line: oid(b) },
                5 => PointDef::Rotate { p: pid(a), center: pid(b), degrees: t * 90.0 },
                6 => PointDef::Translate { p: pid(a), by: oid(b) },
                7 => PointDef::RegularPolygonVertex { center: pid(a), r: t, n: (b % 8) as u32, k: (a % 8) as u32, start_deg: 90.0 },
                _ => PointDef::Free { x: t, y: -t },
            };
            points.push(pt(&format!("P{}", coords.len() + i), def));
        }
        let objects: Vec<GeoObject> = shapes.iter().enumerate().map(|(i, &(kind, a, b, c))| {
            let shape = match kind {
                0 => seg(&pid(a), &pid(b)),
                1 => GeoShape::Ray { a: pid(a), b: pid(b) },
                2 => GeoShape::Line { a: pid(a), b: pid(b) },
                3 => GeoShape::Polygon { points: vec![pid(a), pid(b), pid(c)] },
                4 => GeoShape::Circle { center: pid(a), through: Some(pid(b)), r: None },
                5 => GeoShape::Arc { center: pid(a), from: pid(b), to: pid(c) },
                6 => GeoShape::Sector { center: pid(a), from: pid(b), to: pid(c) },
                7 => GeoShape::Vector { from: pid(a), to: pid(b) },
                8 => GeoShape::AngleMark { vertex: pid(a), from: pid(b), to: pid(c), arcs: (c % 4) as u8 },
                9 => GeoShape::RightAngle { vertex: pid(a), from: pid(b), to: pid(c) },
                10 => GeoShape::EqualTicks { a: pid(a), b: pid(b), count: 2 },
                11 => GeoShape::Dimension { a: pid(a), b: pid(b), kind: DimensionKind::Brace, flip: c % 2 == 0 },
                12 => GeoShape::Hatch { points: vec![pid(a), pid(b), pid(c)] },
                13 => GeoShape::Text { x: a as f64, y: b as f64 },
                _ => GeoShape::Circle { center: pid(a), through: None, r: Some(b as f64) },
            };
            labelled(ob(&format!("o{i}"), shape), if c % 3 == 0 { "x" } else { "" })
        }).collect();
        let ds = DiagramSpec::Geometry(GeometrySpec { points, objects, schematic: a_bool(&coords), blank_labels: Some(vec![s("o1"), s("P0")]) });
        if let Ok(out) = render(&ds) {
            support::lint_svg("proptest", &out.svg);
        }
        let _ = hit_regions(&ds);
    }
}

fn a_bool(v: &[(f64, f64)]) -> bool {
    v.len().is_multiple_of(2)
}
