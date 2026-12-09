//! G. Graphs (graph theory): snapshots of every layout and edge feature, SVG lint, validation, degrees in the alt
//! text, hit regions, determinism of the force layout and a no-panic property test (ADR-021 §3, §10).

#![allow(clippy::unwrap_used)]

mod support;

use hm_diagrams::*;
use proptest::prelude::*;

fn base() -> GraphSpec {
    let DiagramSpec::Graph(s) = default_spec("graph").unwrap() else {
        unreachable!()
    };
    s
}

fn v(id: &str) -> GraphVertex {
    GraphVertex {
        id: id.into(),
        label: String::new(),
        pos: None,
    }
}

fn e(a: &str, b: &str) -> GraphEdge {
    GraphEdge {
        a: a.into(),
        b: b.into(),
        label: String::new(),
        directed: false,
        style: EdgeStyle::Solid,
    }
}

fn verts(ids: &[&str]) -> Vec<GraphVertex> {
    ids.iter().map(|i| v(i)).collect()
}

fn cases() -> Vec<(&'static str, GraphSpec)> {
    let mut out = vec![("graph_default_circle", base())];

    // A–G graph with degrees (11. Valszám image1 style).
    let mut ag = base();
    ag.vertices = verts(&["A", "B", "C", "D", "E", "F", "G"]);
    ag.edges = [
        ("A", "B"),
        ("A", "C"),
        ("B", "C"),
        ("C", "D"),
        ("D", "E"),
        ("E", "F"),
        ("F", "G"),
        ("G", "D"),
        ("B", "F"),
    ]
    .map(|(a, b)| e(a, b))
    .to_vec();
    ag.show_degrees = true;
    out.push(("graph_seven_vertices_degrees", ag.clone()));

    let mut ring = ag.clone();
    ring.vertex_style = VertexStyle::RingLabel;
    ring.show_degrees = false;
    out.push(("graph_ring_labels", ring));

    let mut auto = ag.clone();
    auto.layout = GraphLayout::Auto;
    auto.show_degrees = false;
    out.push(("graph_auto_layout", auto));

    // "Öt falu": villages at given positions, weighted roads, one planned road dashed.
    let mut map = base();
    map.layout = GraphLayout::Manual;
    map.vertices = [
        ("A", "Alsófalu", [0.0, 0.0]),
        ("B", "Bükkös", [4.0, 1.0]),
        ("C", "Cserfa", [6.0, -2.0]),
        ("D", "Dombos", [2.0, -3.0]),
        ("E", "Erdőszél", [1.5, 3.0]),
    ]
    .map(|(id, label, q)| GraphVertex {
        id: id.into(),
        label: label.into(),
        pos: Some(q),
    })
    .to_vec();
    let road = |a: &str, b: &str, km: &str, style: EdgeStyle| GraphEdge {
        label: km.into(),
        style,
        ..e(a, b)
    };
    map.edges = vec![
        road("A", "B", "12 km", EdgeStyle::Solid),
        road("B", "C", "9 km", EdgeStyle::Solid),
        road("A", "D", "8 km", EdgeStyle::Dashed),
        road("E", "B", "7 km", EdgeStyle::Bold),
    ];
    out.push(("graph_manual_weighted_map", map));

    // Definitions: loops, multiple edges, a directed edge.
    let mut multi = base();
    multi.vertices = verts(&["P", "Q", "R"]);
    multi.edges = vec![
        e("P", "Q"),
        e("Q", "P"),
        e("P", "Q"),
        e("Q", "R"),
        e("R", "R"),
        e("R", "R"),
        GraphEdge {
            directed: true,
            ..e("R", "P")
        },
        GraphEdge {
            directed: true,
            ..e("P", "P")
        },
    ];
    multi.show_degrees = true;
    out.push(("graph_loops_and_multi_edges", multi));

    let mut grid = base();
    grid.layout = GraphLayout::Grid;
    grid.vertices = verts(&["1", "2", "3", "4", "5", "6", "7", "8", "9"]);
    grid.edges = [
        ("1", "2"),
        ("2", "3"),
        ("4", "5"),
        ("5", "6"),
        ("7", "8"),
        ("8", "9"),
        ("1", "4"),
        ("4", "7"),
        ("3", "6"),
        ("6", "9"),
    ]
    .map(|(a, b)| e(a, b))
    .to_vec();
    grid.vertex_style = VertexStyle::RingLabel;
    out.push(("graph_grid_rings", grid));

    let mut blank = base();
    blank.blank = GraphBlank::VerticesOnly;
    blank.show_degrees = true;
    out.push(("graph_vertices_only_with_degrees", blank));

    let mut single = base();
    single.vertices = verts(&["A"]);
    single.edges = vec![e("A", "A")];
    out.push(("graph_single_vertex_loop", single));

    let mut pair = base();
    pair.vertices = verts(&["A", "B"]);
    pair.edges = vec![e("A", "B")];
    out.push(("graph_two_vertices", pair));

    out
}

#[test]
fn graph_snapshots() {
    let dump = std::env::var("HM_DIAGRAMS_DUMP").ok();
    for (name, spec) in cases() {
        let ds = DiagramSpec::Graph(spec);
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

#[test]
fn alt_text_lists_vertices_edges_and_degrees() {
    let cases = cases();
    let alt = |n: &str| {
        let s = cases.iter().find(|c| c.0 == n).unwrap().1.clone();
        render(&DiagramSpec::Graph(s)).unwrap().alt_hu
    };
    assert_eq!(
        alt("graph_default_circle"),
        "Gráf: 5 csúcs (A, B, C, D, E), 6 él."
    );
    assert_eq!(
        alt("graph_loops_and_multi_edges"),
        "Irányított gráf: 3 csúcs (P, Q, R), 8 él. Fokszámok: P: 6, Q: 4, R: 6."
    );
    assert!(alt("graph_vertices_only_with_degrees").starts_with("Gráf csúcsai élek nélkül: A, B, C, D, E."));
    assert!(alt("graph_manual_weighted_map").contains("Alsófalu"));
}

#[test]
fn degrees_agree_with_the_math_core() {
    let s = &cases()[1].1;
    let idx = |id: &str| s.vertices.iter().position(|v| v.id == id).unwrap();
    let pairs: Vec<(usize, usize)> = s.edges.iter().map(|e| (idx(&e.a), idx(&e.b))).collect();
    let d = hm_math_core::graph::degrees(s.vertices.len(), &pairs);
    let alt = render(&DiagramSpec::Graph(s.clone())).unwrap().alt_hu;
    for (v, d) in s.vertices.iter().zip(d) {
        assert!(alt.contains(&format!("{}: {d}", v.id)), "{alt}");
    }
}

#[test]
fn validation_errors() {
    let err = |s: GraphSpec| render(&DiagramSpec::Graph(s)).unwrap_err();
    let mut s = base();
    s.vertices.clear();
    assert_eq!(err(s), DiagramError::InvalidCount);
    let mut s = base();
    s.vertices = (0..21).map(|i| v(&i.to_string())).collect();
    assert_eq!(err(s), DiagramError::InvalidCount);
    let mut s = base();
    s.edges = (0..61).map(|_| e("A", "B")).collect();
    assert_eq!(err(s), DiagramError::InvalidCount);
    let mut s = base();
    s.vertices[1].id = "A".into();
    assert_eq!(err(s), DiagramError::InvalidData);
    let mut s = base();
    s.vertices[1].id = "  ".into();
    assert_eq!(err(s), DiagramError::InvalidData);
    let mut s = base();
    s.edges.push(e("A", "Z"));
    assert_eq!(err(s), DiagramError::InvalidData);
    let mut s = base();
    s.layout = GraphLayout::Manual;
    s.vertices[0].pos = Some([f64::NAN, 0.0]);
    assert_eq!(err(s), DiagramError::InvalidData);
}

#[test]
fn minimal_json_uses_defaults() {
    let s: DiagramSpec = serde_json::from_str(
        r#"{"kind":"graph","vertices":[{"id":"A"},{"id":"B"}],"edges":[{"a":"A","b":"B"}]}"#,
    )
    .unwrap();
    let out = render(&s).unwrap();
    assert_eq!(out.alt_hu, "Gráf: 2 csúcs (A, B), 1 él.");
}

#[test]
fn hit_regions_are_the_vertices() {
    let r = hit_regions(&DiagramSpec::Graph(base()));
    let ids: Vec<&str> = r.iter().map(|h| h.id.as_str()).collect();
    assert_eq!(ids, ["vertex:A", "vertex:B", "vertex:C", "vertex:D", "vertex:E"]);
    assert!(
        r.iter()
            .all(|h| h.kind == HitKind::Point && h.path.starts_with('M'))
    );
}

#[test]
fn manual_layout_keeps_given_proportions() {
    let mut s = base();
    s.layout = GraphLayout::Manual;
    s.vertices.truncate(3);
    s.edges.clear();
    s.vertices[0].pos = Some([0.0, 0.0]);
    s.vertices[1].pos = Some([2.0, 0.0]);
    s.vertices[2].pos = Some([0.0, 1.0]);
    let r = hit_regions(&DiagramSpec::Graph(s));
    let center = |h: &HitRegion| {
        let n: Vec<f64> = h.path[1..]
            .split(['m', ',', ' '])
            .take(2)
            .map(|x| x.parse().unwrap())
            .collect();
        (n[0], n[1])
    };
    let (a, b, c) = (center(&r[0]), center(&r[1]), center(&r[2]));
    assert!((a.1 - b.1).abs() < 0.02, "A and B on one row");
    assert!(c.1 < a.1, "y points up");
    let ab = b.0 - a.0;
    let ac = a.1 - c.1;
    assert!((ab / ac - 2.0).abs() < 0.02, "{ab} / {ac}");
}

#[test]
fn physical_width_scales_the_layout_not_the_labels() {
    let ds = DiagramSpec::Graph(cases()[1].1.clone());
    let narrow = render_with(
        &ds,
        &RenderOpts {
            print_width_mm: Some(50.0),
        },
    )
    .unwrap();
    let wide = render_with(
        &ds,
        &RenderOpts {
            print_width_mm: Some(120.0),
        },
    )
    .unwrap();
    assert!(wide.width > narrow.width * 1.8);
    assert!(narrow.svg.contains(r#"font-size="13.3""#) && wide.svg.contains(r#"font-size="13.3""#));
}

fn arb_graph() -> impl Strategy<Value = GraphSpec> {
    let ids = prop::collection::vec("[A-Z]{1,2}", 0..24);
    (
        ids,
        prop::collection::vec(
            (0usize..30, 0usize..30, any::<bool>(), 0u8..3, "[0-9 km]{0,5}"),
            0..70,
        ),
        0u8..4,
        any::<bool>(),
        any::<bool>(),
        any::<bool>(),
        prop::collection::vec(prop::option::of((-1e6f64..1e6, -1e6f64..1e6)), 0..24),
    )
        .prop_map(|(ids, edges, layout, ring, deg, blank, pos)| {
            let vertices: Vec<GraphVertex> = ids
                .iter()
                .enumerate()
                .map(|(i, id)| GraphVertex {
                    id: id.clone(),
                    label: String::new(),
                    pos: pos.get(i).copied().flatten().map(|(x, y)| [x, y]),
                })
                .collect();
            let n = ids.len().max(1);
            let pick = |k: usize| ids.get(k % n).cloned().unwrap_or_else(|| "X".into());
            GraphSpec {
                edges: edges
                    .into_iter()
                    .map(|(a, b, directed, st, label)| GraphEdge {
                        a: pick(a),
                        b: pick(b),
                        label,
                        directed,
                        style: [EdgeStyle::Solid, EdgeStyle::Dashed, EdgeStyle::Bold][usize::from(st)],
                    })
                    .collect(),
                vertices,
                layout: [
                    GraphLayout::Circle,
                    GraphLayout::Grid,
                    GraphLayout::Manual,
                    GraphLayout::Auto,
                ][usize::from(layout)],
                vertex_style: if ring {
                    VertexStyle::RingLabel
                } else {
                    VertexStyle::Dot
                },
                show_degrees: deg,
                blank: if blank {
                    GraphBlank::VerticesOnly
                } else {
                    GraphBlank::None
                },
                positions_mm: blank,
            }
        })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(300))]
    #[test]
    fn any_graph_renders_or_errors_quickly(spec in arb_graph()) {
        let t = std::time::Instant::now();
        let ds = DiagramSpec::Graph(spec);
        if let Ok(out) = render(&ds) {
            support::lint_svg("proptest", &out.svg);
        }
        let _ = hit_regions(&ds);
        prop_assert!(t.elapsed().as_millis() < 500, "too slow: {:?}", t.elapsed());
    }
}

fn centres(spec: &GraphSpec) -> Vec<(f64, f64)> {
    hit_regions(&DiagramSpec::Graph(spec.clone()))
        .iter()
        .map(|h| {
            let n: Vec<f64> = h.path[1..]
                .split(['m', ',', ' '])
                .take(2)
                .map(|x| x.parse().unwrap())
                .collect();
            (n[0], n[1])
        })
        .collect()
}

#[test]
fn pinning_the_drawn_places_in_mm_keeps_the_drawing() {
    // What the studio does on the first drag: every vertex pinned where it is drawn (px → mm, y up).
    let px_mm = 96.0 / 25.4;
    for n in [2, 5, 9] {
        let mut s = base();
        s.vertices.truncate(n);
        s.edges.clear();
        let before = centres(&s);
        for (v, (x, y)) in s.vertices.iter_mut().zip(&before) {
            v.pos = Some([x / px_mm, -y / px_mm]);
        }
        s.layout = GraphLayout::Manual;
        s.positions_mm = true;
        let after = centres(&s);
        for (a, b) in before.iter().zip(&after) {
            assert!(
                (a.0 - b.0).abs() < 0.05 && (a.1 - b.1).abs() < 0.05,
                "n={n}: {a:?} → {b:?}"
            );
        }
    }
}

#[test]
fn positions_in_mm_shrink_only_when_too_wide() {
    let mut s = base();
    s.vertices.truncate(2);
    s.edges.clear();
    s.layout = GraphLayout::Manual;
    s.positions_mm = true;
    s.vertices[0].pos = Some([0.0, 0.0]);
    s.vertices[1].pos = Some([10.0, 0.0]);
    let c = centres(&s);
    assert!((c[1].0 - c[0].0 - 10.0 * 96.0 / 25.4).abs() < 0.05);
    s.vertices[1].pos = Some([500.0, 0.0]);
    let c = centres(&s);
    assert!(c[1].0 - c[0].0 < 70.0 * 96.0 / 25.4);
    // Old specs (no flag) still stretch a map to the full width.
    let json = serde_json::to_string(&DiagramSpec::Graph(base())).unwrap();
    assert!(!json.contains("positions_mm"));
}
