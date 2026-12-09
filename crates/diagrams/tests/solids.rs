//! A.6 solids extension of the `shape` kind: snapshots of every new solid and option, SVG lint, determinism,
//! validation errors, additive JSON and a no-panic property test.

#![allow(clippy::unwrap_used)]

mod support;

use hm_diagrams::*;
use proptest::prelude::*;

fn base(kind: ShapeKind) -> ShapeSpec {
    let DiagramSpec::Shape(mut spec) = default_spec("shape").unwrap() else {
        unreachable!()
    };
    spec.shape = kind;
    spec.labels.clear();
    spec.vertex_labels = true;
    spec
}

fn with(kind: ShapeKind, f: impl FnOnce(&mut ShapeSpec)) -> ShapeSpec {
    let mut spec = base(kind);
    f(&mut spec);
    spec
}

fn labels(spec: &mut ShapeSpec, l: &[(&str, &str)]) {
    for (k, v) in l {
        spec.labels.insert((*k).to_owned(), (*v).to_owned());
    }
}

fn cases() -> Vec<(&'static str, ShapeSpec)> {
    vec![
        (
            "solid_prism3",
            with(ShapeKind::Prism, |s| {
                (s.n, s.a, s.h) = (3, 4.0, 6.0);
                labels(s, &[("a", "a"), ("m", "m")]);
            }),
        ),
        (
            "solid_prism6",
            with(ShapeKind::Prism, |s| {
                (s.n, s.a, s.h) = (6, 3.0, 5.0);
                labels(s, &[("a", "a"), ("m", "m")]);
            }),
        ),
        (
            "solid_prism8_no_names",
            with(ShapeKind::Prism, |s| {
                (s.n, s.a, s.h) = (8, 2.0, 4.0);
                s.vertex_labels = false;
            }),
        ),
        (
            "solid_regular_pyramid3",
            with(ShapeKind::RegularPyramid, |s| {
                (s.n, s.a, s.h) = (3, 4.0, 5.0);
                s.show_height = true;
                labels(s, &[("a", "a"), ("m", "m"), ("s", "s")]);
            }),
        ),
        (
            "solid_regular_pyramid6",
            with(ShapeKind::RegularPyramid, |s| {
                (s.n, s.a, s.h) = (6, 3.0, 6.0);
                s.show_height = true;
                labels(s, &[("a", "a"), ("m", "m")]);
            }),
        ),
        (
            "solid_tetrahedron",
            with(ShapeKind::Tetrahedron, |s| {
                s.a = 5.0;
                s.show_height = true;
                labels(s, &[("a", "a"), ("m", "m")]);
            }),
        ),
        (
            "solid_corner_tetrahedron",
            with(ShapeKind::CornerTetrahedron, |s| {
                (s.a, s.b, s.c) = (4.0, 3.0, 5.0);
                labels(s, &[("a", "a"), ("b", "b"), ("c", "c")]);
            }),
        ),
        (
            "solid_truncated_cone",
            with(ShapeKind::TruncatedCone, |s| {
                (s.r, s.r2, s.h) = (3.0, 1.5, 4.0);
                s.show_height = true;
                s.show_radius = true;
                labels(s, &[("r", "R"), ("b", "r"), ("m", "m"), ("s", "s")]);
            }),
        ),
        (
            "solid_truncated_pyramid",
            with(ShapeKind::TruncatedPyramid, |s| {
                (s.a, s.a2, s.h) = (6.0, 3.0, 4.0);
                s.show_height = true;
                labels(s, &[("a", "a"), ("b", "b"), ("m", "m")]);
            }),
        ),
        (
            "solid_hemisphere",
            with(ShapeKind::Hemisphere, |s| {
                s.r = 3.0;
                s.show_radius = true;
                labels(s, &[("r", "r")]);
            }),
        ),
        (
            "opt_cube_space_diagonal",
            with(ShapeKind::Cube, |s| {
                s.a = 4.0;
                s.space_diagonal = true;
                s.face_diagonal = true;
                labels(s, &[("a", "a"), ("d", "d"), ("t", "t")]);
            }),
        ),
        (
            "opt_cuboid_diagonal_angle",
            with(ShapeKind::Cuboid, |s| {
                (s.a, s.b, s.c) = (4.0, 3.0, 2.5);
                s.diagonal_angle = true;
                labels(s, &[("d", "d"), ("t", "t"), ("w", "α")]);
            }),
        ),
        (
            "opt_cube_inscribed_sphere",
            with(ShapeKind::Cube, |s| {
                s.a = 4.0;
                s.inscribed_sphere = true;
                labels(s, &[("a", "a")]);
            }),
        ),
        (
            "opt_cone_inscribed_sphere",
            with(ShapeKind::Cone, |s| {
                (s.r, s.h) = (3.0, 4.0);
                s.inscribed_sphere = true;
                labels(s, &[("r", "r")]);
            }),
        ),
        (
            "opt_cuboid_section_diagonal",
            with(ShapeKind::Cuboid, |s| {
                (s.a, s.b, s.c) = (4.0, 3.0, 2.5);
                s.section = Some(SectionKind::Diagonal);
            }),
        ),
        (
            "opt_cube_section_midpoints",
            with(ShapeKind::Cube, |s| {
                s.a = 4.0;
                s.section = Some(SectionKind::Midpoints);
            }),
        ),
    ]
}

#[test]
fn solids_snapshots() {
    let dump = std::env::var("HM_DIAGRAMS_DUMP").ok();
    for (name, spec) in cases() {
        let ds = DiagramSpec::Shape(spec);
        let out = render(&ds).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        support::lint_svg(name, &out.svg);
        assert!(!out.alt_hu.trim().is_empty(), "{name}");
        assert_eq!(render(&ds).unwrap(), out, "{name}: deterministic");
        if let Some(dir) = &dump {
            std::fs::write(format!("{dir}/{name}.svg"), &out.svg).unwrap();
        }
        insta::assert_snapshot!(name, out.svg);
    }
}

#[test]
fn hidden_edges_are_dashed() {
    for (name, spec) in cases() {
        if !matches!(
            spec.shape,
            ShapeKind::Prism
                | ShapeKind::RegularPyramid
                | ShapeKind::Tetrahedron
                | ShapeKind::CornerTetrahedron
                | ShapeKind::TruncatedPyramid
                | ShapeKind::TruncatedCone
                | ShapeKind::Hemisphere
        ) {
            continue;
        }
        let out = render(&DiagramSpec::Shape(spec)).unwrap();
        assert!(out.svg.contains("stroke-dasharray"), "{name}");
    }
}

#[test]
fn names_and_alt_text_are_hungarian() {
    let out = render(&DiagramSpec::Shape(with(ShapeKind::Prism, |s| {
        (s.n, s.a, s.h) = (6, 3.0, 5.0);
        labels(s, &[("a", "3 cm")]);
    })))
    .unwrap();
    assert_eq!(out.alt_hu, "Szabályos hasáb, 6 oldalú alappal, 3 cm");
    assert_eq!(hm_diagrams::shape_name(ShapeKind::TruncatedCone), "Csonka kúp");
    assert_eq!(hm_diagrams::shape_name(ShapeKind::Hemisphere), "Félgömb");
    let out = render(&DiagramSpec::Shape(with(ShapeKind::Cube, |s| {
        s.a = 2.0;
        s.section = Some(SectionKind::Diagonal);
        s.inscribed_sphere = true;
    })))
    .unwrap();
    assert!(out.alt_hu.contains("átlós síkmetszettel"));
    assert!(out.alt_hu.contains("beírt gömbbel"));
}

#[test]
fn invalid_dimensions_are_errors() {
    let bad = [
        with(ShapeKind::Prism, |s| (s.n, s.a, s.h) = (9, 1.0, 1.0)),
        with(ShapeKind::Prism, |s| (s.n, s.a, s.h) = (2, 1.0, 1.0)),
        with(ShapeKind::RegularPyramid, |s| (s.n, s.a, s.h) = (5, 0.0, 1.0)),
        with(ShapeKind::Tetrahedron, |s| s.a = -1.0),
        with(ShapeKind::CornerTetrahedron, |s| {
            (s.a, s.b, s.c) = (1.0, 0.0, 1.0)
        }),
        with(ShapeKind::TruncatedCone, |s| (s.r, s.r2, s.h) = (2.0, 2.0, 1.0)),
        with(ShapeKind::TruncatedCone, |s| (s.r, s.r2, s.h) = (2.0, 0.0, 1.0)),
        with(ShapeKind::TruncatedPyramid, |s| {
            (s.a, s.a2, s.h) = (2.0, 3.0, 1.0)
        }),
        with(ShapeKind::Hemisphere, |s| s.r = f64::NAN),
    ];
    for spec in bad {
        assert_eq!(
            render(&DiagramSpec::Shape(spec)),
            Err(DiagramError::InvalidDimension)
        );
    }
}

#[test]
fn old_json_round_trips_without_new_keys() {
    let spec = default_spec("shape").unwrap();
    let json = serde_json::to_string(&spec).unwrap();
    for key in [
        "\"n\"",
        "a2",
        "r2",
        "space_diagonal",
        "face_diagonal",
        "diagonal_angle",
        "inscribed_sphere",
        "section",
    ] {
        assert!(!json.contains(key), "{key}");
    }
    // A spec saved before A.6 has none of the new keys and still loads.
    let old = r#"{"kind":"shape","shape":"cone","a":0,"b":0,"c":0,"h":4,"r":2,"angle_deg":0,
        "labels":{},"vertex_labels":false,"show_height":false,"show_radius":false}"#;
    let parsed: DiagramSpec = serde_json::from_str(old).unwrap();
    assert!(render(&parsed).is_ok());
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(300))]
    #[test]
    fn never_panics(
        kind in 0usize..18,
        dims in prop::collection::vec(-2.0f64..30.0, 6),
        n in 0u8..12,
        flags in 0u16..512,
        sec in 0u8..3,
    ) {
        let kinds = [
            ShapeKind::Cube, ShapeKind::Cuboid, ShapeKind::Cylinder, ShapeKind::Pyramid, ShapeKind::Cone,
            ShapeKind::Sphere, ShapeKind::Prism, ShapeKind::RegularPyramid, ShapeKind::Tetrahedron,
            ShapeKind::CornerTetrahedron, ShapeKind::TruncatedCone, ShapeKind::TruncatedPyramid,
            ShapeKind::Hemisphere, ShapeKind::Rectangle, ShapeKind::Trapezoid, ShapeKind::Rhombus,
            ShapeKind::Kite, ShapeKind::Parallelogram,
        ];
        let mut spec = base(kinds[kind]);
        (spec.a, spec.b, spec.c, spec.h, spec.r, spec.a2) = (dims[0], dims[1], dims[2], dims[3], dims[4], dims[5]);
        spec.r2 = dims[5] / 2.0;
        spec.n = n;
        spec.show_height = flags & 1 != 0;
        spec.show_radius = flags & 2 != 0;
        spec.space_diagonal = flags & 4 != 0;
        spec.face_diagonal = flags & 8 != 0;
        spec.diagonal_angle = flags & 16 != 0;
        spec.inscribed_sphere = flags & 32 != 0;
        spec.vertex_labels = flags & 64 != 0;
        spec.section = match sec { 1 => Some(SectionKind::Diagonal), 2 => Some(SectionKind::Midpoints), _ => None };
        let t = std::time::Instant::now();
        let _ = render(&DiagramSpec::Shape(spec));
        prop_assert!(t.elapsed().as_millis() < 500);
    }
}
