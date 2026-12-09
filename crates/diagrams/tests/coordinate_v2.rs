//! A. Coordinate system extensions (plan A.3): restricted domains with endpoint dots, piecewise and through-points
//! families, up to six graphs told apart by line pattern, axis titles and steps, lines, segments, polygons, circles
//! and vectors. Old specs stay byte-identical (golden lock in `snapshots.rs` / `legacy.rs`); these are new cases.

#![allow(clippy::unwrap_used)]

mod support;

use hm_diagrams::*;
use proptest::prelude::*;

fn base(x: [f64; 2], y: [f64; 2]) -> CoordinateSpec {
    CoordinateSpec {
        x_min: x[0],
        x_max: x[1],
        y_min: y[0],
        y_max: y[1],
        grid: true,
        tick_labels: true,
        ..Default::default()
    }
}

fn f(name: &str, family: FunctionFamily) -> FunctionPlot {
    FunctionPlot {
        name: name.into(),
        family,
        dashed: false,
        show_label: true,
        domain: None,
        line: None,
    }
}

fn dom(from: Option<(f64, bool)>, to: Option<(f64, bool)>) -> Domain {
    let e = |(value, closed)| Endpoint { value, closed };
    Domain {
        from: from.map(e),
        to: to.map(e),
    }
}

fn line(a: f64, b: f64, c: f64, label: &str, style: LineStyle) -> CoordLine {
    CoordLine {
        a,
        b,
        c,
        label: label.into(),
        style,
    }
}

fn cases() -> Vec<(&'static str, CoordinateSpec)> {
    let mut out = Vec::new();

    // 9. Lineáris image2: five lines a–e in one system.
    let mut five = base([-6.0, 6.0], [-6.0, 6.0]);
    five.lines = vec![
        line(1.0, -1.0, -2.0, "a", LineStyle::Solid),
        line(2.0, 1.0, 3.0, "b", LineStyle::Dashed),
        line(0.0, 1.0, -4.0, "c", LineStyle::Dotted),
        line(1.0, 0.0, 3.0, "d", LineStyle::DashDot),
        line(1.0, 2.0, 0.0, "e", LineStyle::Solid),
    ];
    out.push(("coord_five_lines", five));

    // Restricted domain with an empty and a filled end: f: [−2; 4[ → ℝ, x ↦ 0,5x + 1.
    let mut restricted = base([-5.0, 5.0], [-3.0, 5.0]);
    let mut g = f("f", FunctionFamily::Linear { m: 0.5, b: 1.0 });
    g.domain = Some(dom(Some((-2.0, true)), Some((4.0, false))));
    restricted.functions = vec![g];
    out.push(("coord_restricted_domain", restricted));

    // Piecewise with a jump (filled/empty dots at x = 1).
    let mut pw = base([-5.0, 5.0], [-3.0, 5.0]);
    pw.functions = vec![f(
        "f",
        FunctionFamily::Piecewise {
            pieces: vec![
                Piece {
                    family: FunctionFamily::Linear { m: 1.0, b: 2.0 },
                    domain: dom(Some((-4.0, true)), Some((1.0, true))),
                },
                Piece {
                    family: FunctionFamily::Quadratic {
                        a: 0.0,
                        b: 0.0,
                        c: -1.0,
                    },
                    domain: dom(Some((1.0, false)), Some((4.0, true))),
                },
            ],
        },
    )];
    out.push(("coord_piecewise_jump", pw));

    // 9. Függvénytranszformációk: six abs-value graphs told apart by line pattern.
    let mut six = base([-6.0, 6.0], [-4.0, 6.0]);
    let styles = [
        LineStyle::Solid,
        LineStyle::Dashed,
        LineStyle::Dotted,
        LineStyle::DashDot,
        LineStyle::Solid,
        LineStyle::Dashed,
    ];
    six.functions = ["f", "g", "h", "i", "j", "k"]
        .iter()
        .zip(styles)
        .enumerate()
        .map(|(i, (n, st))| {
            let mut p = f(
                n,
                FunctionFamily::Abs {
                    a: 1.0,
                    h: i as f64 - 2.5,
                    k: -(i as f64) * 0.5,
                },
            );
            p.line = Some(st);
            p.show_label = i < 2;
            p
        })
        .collect();
    out.push(("coord_six_graphs_line_styles", six));

    // Curves through points ("read the rule off the graph"), smooth and broken.
    let mut thr = base([-1.0, 9.0], [-2.0, 6.0]);
    let pts = vec![[0.0, 1.0], [2.0, 4.0], [4.0, 4.5], [6.0, 1.0], [8.0, 0.0]];
    let mut smooth = f(
        "f",
        FunctionFamily::ThroughPoints {
            points: pts.clone(),
            smooth: true,
        },
    );
    smooth.domain = Some(dom(Some((0.0, true)), Some((8.0, true))));
    let mut broken = f(
        "g",
        FunctionFamily::ThroughPoints {
            points: pts.iter().map(|q| [q[0], q[1] - 1.5]).collect(),
            smooth: false,
        },
    );
    broken.dashed = true;
    thr.functions = vec![smooth, broken];
    out.push(("coord_through_points", thr));

    // 9. Arányosság image2: a travel graph with titled axes, x by 5 and y by 100, first quadrant only.
    let mut travel = base([0.0, 30.0], [0.0, 600.0]);
    travel.x_title = "idő (perc)".into();
    travel.y_title = "út (m)".into();
    travel.x_step = Some(5.0);
    travel.y_step = Some(100.0);
    travel.functions = vec![f(
        "",
        FunctionFamily::ThroughPoints {
            points: vec![[0.0, 0.0], [10.0, 300.0], [15.0, 300.0], [25.0, 600.0]],
            smooth: false,
        },
    )];
    out.push(("coord_travel_graph_titles_steps", travel));

    // 11. Koordinátageometria: circle, hatched triangle, segment, vectors, vertical line.
    let mut geo = base([-6.0, 6.0], [-5.0, 5.0]);
    geo.circles = vec![CoordCircle {
        center: [1.0, 1.0],
        r: 3.0,
        label: "k".into(),
        style: LineStyle::Solid,
        show_center: true,
    }];
    geo.polygons = vec![CoordPolygon {
        points: vec![[-5.0, -4.0], [-1.0, -4.0], [-3.0, -1.0]],
        hatch: true,
        vertex_labels: vec!["A".into(), "B".into(), "C".into()],
    }];
    geo.segments = vec![CoordSegment {
        from: [2.0, -4.0],
        to: [5.0, -2.0],
        label: "s".into(),
        style: LineStyle::Solid,
        endpoints: true,
    }];
    geo.vectors = vec![
        CoordVector {
            from: None,
            to: [-3.0, 3.0],
            label: "v".into(),
        },
        CoordVector {
            from: Some([3.0, 3.0]),
            to: [5.0, 4.0],
            label: "AB".into(),
        },
    ];
    geo.lines = vec![line(1.0, 0.0, 4.5, "e", LineStyle::Dashed)];
    out.push(("coord_geometry_objects", geo));

    // A circle that leaves the plot box is clipped, not drawn outside the bounded viewBox.
    let mut clipped = base([-3.0, 3.0], [-3.0, 3.0]);
    clipped.circles = vec![CoordCircle {
        center: [2.0, 0.0],
        r: 2.5,
        label: String::new(),
        style: LineStyle::Dotted,
        show_center: false,
    }];
    clipped.polygons = vec![CoordPolygon {
        points: vec![[-2.0, -2.0], [5.0, -2.0], [5.0, 2.0], [-2.0, 2.0]],
        hatch: true,
        vertex_labels: Vec::new(),
    }];
    out.push(("coord_clipped_objects", clipped));

    out
}

#[test]
fn coordinate_v2_snapshots() {
    let dump = std::env::var("HM_DIAGRAMS_DUMP").ok();
    for (name, spec) in cases() {
        let ds = DiagramSpec::Coordinate(spec);
        let out = render(&ds).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        support::lint_svg(name, &out.svg);
        support::freeze_if_requested(&format!("case-{name}"), &ds);
        assert_eq!(render(&ds).unwrap(), out, "{name}: deterministic");
        if let Some(dir) = &dump {
            std::fs::write(format!("{dir}/{name}.svg"), &out.svg).unwrap();
        }
        insta::assert_snapshot!(name, out.svg);
    }
}

fn svg_of(name: &str) -> String {
    let s = cases().into_iter().find(|c| c.0 == name).unwrap().1;
    render(&DiagramSpec::Coordinate(s)).unwrap().svg
}

#[test]
fn domain_ends_are_filled_or_empty_dots() {
    let svg = svg_of("coord_restricted_domain");
    let hollow = r##"fill="#fff" stroke="#000""##;
    assert_eq!(svg.matches(hollow).count(), 1, "one open end");
    let pw = svg_of("coord_piecewise_jump");
    assert_eq!(pw.matches(hollow).count(), 1, "the jump's open end");
}

#[test]
fn titles_and_steps_replace_the_defaults() {
    let svg = svg_of("coord_travel_graph_titles_steps");
    assert!(svg.contains("idő (perc)") && svg.contains("út (m)"));
    for label in ["100", "200", "500", "600"] {
        assert!(svg.contains(&format!(">{label}<")), "y label {label}");
    }
    assert!(svg.contains(">25<"), "x labelled by 5");
}

#[test]
fn alt_texts_name_the_new_content() {
    let alt = |n: &str| {
        let s = cases().into_iter().find(|c| c.0 == n).unwrap().1;
        render(&DiagramSpec::Coordinate(s)).unwrap().alt_hu
    };
    assert_eq!(
        alt("coord_five_lines"),
        "Koordináta-rendszer (x: −6 … 6, y: −6 … 6): 5 egyenes"
    );
    assert_eq!(
        alt("coord_through_points"),
        "Koordináta-rendszer: f (pontokon átmenő görbe); g (pontokon átmenő görbe)"
    );
    assert!(alt("coord_piecewise_jump").contains("szakaszonként megadott"));
    assert!(alt("coord_geometry_objects").ends_with("1 egyenes, 1 szakasz, 1 sokszög, 1 kör, 2 vektor"));
}

#[test]
fn old_json_round_trips_without_new_keys() {
    let json = r#"{"kind":"coordinate","x_min":-5.0,"x_max":5.0,"y_min":-5.0,"y_max":5.0,"grid":true,"tick_labels":true,"functions":[{"name":"f","family":{"type":"linear","m":2.0,"b":-3.0},"dashed":false,"show_label":true}],"points":[],"auto_key_points":false}"#;
    let spec: DiagramSpec = serde_json::from_str(json).unwrap();
    assert_eq!(serde_json::to_string(&spec).unwrap(), json);
}

#[test]
fn validation_errors() {
    let err = |s: CoordinateSpec| render(&DiagramSpec::Coordinate(s)).unwrap_err();
    let lin = || FunctionFamily::Linear { m: 1.0, b: 0.0 };
    let mut s = base([-5.0, 5.0], [-5.0, 5.0]);
    let mut g = f("f", lin());
    g.domain = Some(dom(Some((3.0, true)), Some((1.0, true))));
    s.functions = vec![g];
    assert_eq!(err(s), DiagramError::InvalidRange);

    let mut s = base([-5.0, 5.0], [-5.0, 5.0]);
    s.functions = vec![f(
        "f",
        FunctionFamily::ThroughPoints {
            points: vec![[0.0, 0.0], [0.0, 1.0]],
            smooth: true,
        },
    )];
    assert_eq!(err(s), DiagramError::InvalidDimension);

    let mut s = base([-5.0, 5.0], [-5.0, 5.0]);
    s.functions = vec![f(
        "f",
        FunctionFamily::Piecewise {
            pieces: vec![Piece {
                family: FunctionFamily::Piecewise { pieces: Vec::new() },
                domain: dom(None, None),
            }],
        },
    )];
    assert_eq!(err(s), DiagramError::InvalidCount);

    let mut s = base([-5.0, 5.0], [-5.0, 5.0]);
    s.x_step = Some(0.01);
    assert_eq!(err(s), DiagramError::InvalidRange);

    let mut s = base([-5.0, 5.0], [-5.0, 5.0]);
    s.lines = vec![line(0.0, 0.0, 1.0, "", LineStyle::Solid)];
    assert_eq!(err(s), DiagramError::InvalidDimension);

    let mut s = base([-5.0, 5.0], [-5.0, 5.0]);
    s.circles = vec![CoordCircle {
        center: [0.0, 0.0],
        r: 0.0,
        label: String::new(),
        style: LineStyle::Solid,
        show_center: false,
    }];
    assert_eq!(err(s), DiagramError::InvalidDimension);

    let mut s = base([-5.0, 5.0], [-5.0, 5.0]);
    s.polygons = vec![CoordPolygon {
        points: vec![[0.0, 0.0], [1.0, 1.0]],
        hatch: false,
        vertex_labels: Vec::new(),
    }];
    assert_eq!(err(s), DiagramError::InvalidCount);
}

fn arb_family() -> impl Strategy<Value = FunctionFamily> {
    let v = -50.0f64..50.0;
    prop_oneof![
        (v.clone(), v.clone()).prop_map(|(m, b)| FunctionFamily::Linear { m, b }),
        (v.clone(), v.clone(), v.clone()).prop_map(|(a, h, k)| FunctionFamily::Reciprocal { a, h, k }),
        (v.clone(), v.clone(), v.clone()).prop_map(|(a, h, k)| FunctionFamily::Sqrt { a, h, k }),
        (prop::collection::vec((v.clone(), v.clone()), 0..8), any::<bool>()).prop_map(|(pts, smooth)| {
            FunctionFamily::ThroughPoints {
                points: pts.into_iter().map(|(x, y)| [x, y]).collect(),
                smooth,
            }
        }),
    ]
}

fn arb_domain() -> impl Strategy<Value = Option<Domain>> {
    let end = prop::option::of((-60.0f64..60.0, any::<bool>()));
    prop::option::of((end.clone(), end)).prop_map(|d| d.map(|(a, b)| dom(a, b)))
}

fn arb_spec() -> impl Strategy<Value = CoordinateSpec> {
    (
        prop::collection::vec((arb_family(), arb_domain(), 0u8..4), 0..7),
        prop::collection::vec((arb_family(), arb_domain()), 0..4),
        prop::option::of(0.05f64..20.0),
        prop::collection::vec((-20.0f64..20.0, -20.0f64..20.0, -20.0f64..20.0), 0..4),
        prop::collection::vec((-20.0f64..20.0, -20.0f64..20.0, -5.0f64..30.0), 0..3),
        prop::collection::vec(
            prop::collection::vec((-30.0f64..30.0, -30.0f64..30.0), 0..6),
            0..3,
        ),
        any::<bool>(),
    )
        .prop_map(|(fs, pieces, step, lines, circles, polys, auto)| {
            let mut s = base([-10.0, 10.0], [-8.0, 8.0]);
            s.auto_key_points = auto;
            s.x_step = step;
            s.functions = fs
                .into_iter()
                .map(|(family, domain, st)| {
                    let mut p = f("f", family);
                    p.domain = domain;
                    p.line = Some(
                        [
                            LineStyle::Solid,
                            LineStyle::Dashed,
                            LineStyle::Dotted,
                            LineStyle::DashDot,
                        ][usize::from(st)],
                    );
                    p
                })
                .collect();
            if !pieces.is_empty() {
                s.functions.push(f(
                    "g",
                    FunctionFamily::Piecewise {
                        pieces: pieces
                            .into_iter()
                            .map(|(family, d)| Piece {
                                family,
                                domain: d.unwrap_or(dom(None, None)),
                            })
                            .collect(),
                    },
                ));
            }
            s.lines = lines
                .into_iter()
                .map(|(a, b, c)| line(a, b, c, "e", LineStyle::Solid))
                .collect();
            s.circles = circles
                .into_iter()
                .map(|(x, y, r)| CoordCircle {
                    center: [x, y],
                    r,
                    label: "k".into(),
                    style: LineStyle::Dashed,
                    show_center: true,
                })
                .collect();
            s.polygons = polys
                .into_iter()
                .map(|pts| CoordPolygon {
                    points: pts.into_iter().map(|(x, y)| [x, y]).collect(),
                    hatch: true,
                    vertex_labels: vec!["A".into()],
                })
                .collect();
            s
        })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]
    #[test]
    fn any_extended_coordinate_renders_or_errors(spec in arb_spec()) {
        let t = std::time::Instant::now();
        if let Ok(out) = render(&DiagramSpec::Coordinate(spec)) {
            support::lint_svg("proptest", &out.svg);
        }
        prop_assert!(t.elapsed().as_millis() < 3000, "too slow: {:?}", t.elapsed());
    }
}
