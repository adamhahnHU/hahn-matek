//! A.7 extensions of the Venn and number line kinds: layouts, boxed names, text shrink, stacked interval rows,
//! marked points, the axis-only blank. Snapshots + SVG lint + a no-panic property test.

#![allow(clippy::unwrap_used)]

mod support;

use std::collections::BTreeMap;

use hm_diagrams::*;
use proptest::prelude::*;

fn s(v: &str) -> String {
    v.to_owned()
}

fn venn(n: u8, layout: VennLayout, shaded: &[&str], texts: &[(&str, &str)]) -> VennSpec {
    VennSpec {
        set_count: n,
        set_labels: vec![s("A"), s("B"), s("C")],
        universe: true,
        universe_label: s("H"),
        shaded: shaded.iter().map(|x| s(x)).collect(),
        region_texts: texts
            .iter()
            .map(|(k, v)| (s(k), s(v)))
            .collect::<BTreeMap<_, _>>(),
        layout,
        boxed_names: false,
    }
}

fn ep(value: f64, closed: bool) -> Option<Endpoint> {
    Some(Endpoint { value, closed })
}

fn iv(from: Option<Endpoint>, to: Option<Endpoint>, label: &str) -> IntervalSpec {
    IntervalSpec {
        from,
        to,
        label: s(label),
    }
}

fn nl(min: f64, max: f64, intervals: Vec<IntervalSpec>) -> NumberLineSpec {
    NumberLineSpec {
        min,
        max,
        step: 1.0,
        label_every: 1,
        intervals,
        blank_labels: None,
        points: Vec::new(),
        blank: NumberLineBlank::None,
    }
}

fn point(value: f64, closed: bool, label: &str) -> NumberLinePoint {
    NumberLinePoint {
        value,
        closed,
        label: s(label),
    }
}

fn cases() -> Vec<(&'static str, DiagramSpec)> {
    use VennLayout::*;
    let mut v = Vec::new();
    let mut c_in_a = venn(2, Nested, &[], &[("a", "1; 2"), ("ab", "3; 4"), ("out", "5")]);
    c_in_a.set_labels = vec![s("A"), s("C")];
    v.push(("venn_a7_nested_two_numbers", DiagramSpec::Venn(c_in_a)));
    v.push((
        "venn_a7_nested_two_shaded_u",
        DiagramSpec::Venn({
            let mut x = venn(2, Nested, &["a"], &[("ab", "B")]);
            x.universe_label = s("U");
            x
        }),
    ));
    v.push((
        "venn_a7_nested_chain_three",
        DiagramSpec::Venn(venn(
            3,
            Nested,
            &["ab"],
            &[("a", "1"), ("ab", "2"), ("abc", "3"), ("out", "4")],
        )),
    ));
    v.push((
        "venn_a7_disjoint_two",
        DiagramSpec::Venn(venn(2, Disjoint, &["b"], &[("a", "2; 4"), ("b", "1; 3")])),
    ));
    v.push((
        "venn_a7_disjoint_three_no_universe",
        DiagramSpec::Venn({
            let mut x = venn(3, Disjoint, &[], &[("a", "x"), ("c", "z")]);
            x.universe = false;
            x
        }),
    ));
    v.push((
        "venn_a7_boxed_names",
        DiagramSpec::Venn({
            let mut x = venn(2, Standard, &["ab"], &[]);
            x.boxed_names = true;
            x
        }),
    ));
    v.push((
        "venn_a7_boxed_names_nested",
        DiagramSpec::Venn({
            let mut x = venn(2, Nested, &["out"], &[]);
            x.boxed_names = true;
            x
        }),
    ));
    v.push((
        "venn_a7_long_text_shrinks",
        DiagramSpec::Venn(venn(
            2,
            Standard,
            &[],
            &[("ab", "1; 2; 3; 4; 5"), ("a", "10; 20; 30; 40; 50; 60")],
        )),
    ));

    let rows = vec![
        iv(ep(-3.0, true), ep(2.0, false), "A"),
        iv(ep(0.0, false), ep(5.0, true), "B"),
        iv(ep(0.0, false), ep(2.0, false), "A ∩ B"),
        iv(ep(-3.0, true), ep(5.0, true), "A ∪ B"),
    ];
    v.push((
        "number_line_a7_four_rows",
        DiagramSpec::NumberLine(nl(-4.0, 6.0, rows.clone())),
    ));
    v.push((
        "number_line_a7_difference_with_points",
        DiagramSpec::NumberLine({
            let mut x = nl(-4.0, 6.0, rows[..2].to_vec());
            x.points = vec![
                point(0.0, false, "0"),
                point(2.0, true, ""),
                point(5.0, true, "x"),
            ];
            x
        }),
    ));
    v.push((
        "number_line_a7_points_only",
        DiagramSpec::NumberLine({
            let mut x = nl(-3.0, 3.0, Vec::new());
            x.points = vec![point(-2.0, true, "P"), point(1.0, false, "Q")];
            x
        }),
    ));
    v.push((
        "number_line_a7_axis_only",
        DiagramSpec::NumberLine({
            let mut x = nl(-4.0, 6.0, rows.clone());
            x.points = vec![point(1.0, true, "P")];
            x.blank = NumberLineBlank::AxisOnly;
            x
        }),
    ));
    v
}

#[test]
fn a7_snapshots() {
    let dump = std::env::var("HM_DIAGRAMS_DUMP").ok();
    for (name, spec) in cases() {
        let out = render(&spec).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        support::lint_svg(name, &out.svg);
        assert!(!out.alt_hu.trim().is_empty(), "{name}");
        assert_eq!(render(&spec).unwrap(), out, "{name}: deterministic");
        if let Some(dir) = &dump {
            std::fs::write(format!("{dir}/{name}.svg"), &out.svg).unwrap();
        }
        insta::assert_snapshot!(name, out.svg);
    }
}

fn ids(spec: VennSpec) -> Vec<String> {
    venn_regions(&DiagramSpec::Venn(spec))
        .into_iter()
        .map(|r| r.id)
        .collect()
}

#[test]
fn regions_follow_the_layout() {
    use VennLayout::*;
    assert_eq!(ids(venn(2, Nested, &[], &[])), ["a", "ab", "out"]);
    assert_eq!(ids(venn(3, Nested, &[], &[])), ["a", "ab", "abc", "out"]);
    assert_eq!(ids(venn(2, Disjoint, &[], &[])), ["a", "b", "out"]);
    assert_eq!(ids(venn(3, Disjoint, &[], &[])), ["a", "b", "c", "out"]);
    assert_eq!(ids(venn(3, Standard, &[], &[])).len(), 8);
    for l in [Nested, Disjoint] {
        for n in [2, 3] {
            for r in venn_regions(&DiagramSpec::Venn(venn(n, l, &[], &[]))) {
                assert!(r.path.starts_with('M') && r.path.ends_with('Z'), "{}", r.path);
            }
        }
    }
}

#[test]
fn absent_regions_are_ignored() {
    // `b` does not exist when B sits inside A: no hatching, no text, not in the alt text.
    let spec = DiagramSpec::Venn(venn(2, VennLayout::Nested, &["b"], &[("b", "x")]));
    let plain = DiagramSpec::Venn(venn(2, VennLayout::Nested, &[], &[]));
    let a = render(&spec).unwrap();
    assert!(!a.alt_hu.contains("satírozva"));
    assert!(a.alt_hu.contains("B ⊂ A"));
    assert!(!a.svg.contains(">x<"));
    assert_eq!(
        a.svg.matches("<line").count(),
        render(&plain).unwrap().svg.matches("<line").count()
    );
}

#[test]
fn new_fields_stay_out_of_old_json() {
    let old = r#"{"kind":"venn","set_count":2,"set_labels":["A","B","C"],"universe":true,"universe_label":"H","shaded":[],"region_texts":{}}"#;
    let d: DiagramSpec = serde_json::from_str(old).unwrap();
    let back = serde_json::to_string(&d).unwrap();
    assert!(!back.contains("layout") && !back.contains("boxed_names"));
    let old = r#"{"kind":"number_line","min":0,"max":5,"step":1,"label_every":1,"intervals":[]}"#;
    let d: DiagramSpec = serde_json::from_str(old).unwrap();
    let back = serde_json::to_string(&d).unwrap();
    assert!(!back.contains("points") && !back.contains("blank"));
}

#[test]
fn number_line_limits() {
    let five = vec![iv(None, None, ""); 5];
    assert_eq!(
        render(&DiagramSpec::NumberLine(nl(0.0, 5.0, five))),
        Err(DiagramError::InvalidCount)
    );
    let mut many = nl(0.0, 5.0, Vec::new());
    many.points = (0..13).map(|i| point(f64::from(i) * 0.3, true, "")).collect();
    assert_eq!(
        render(&DiagramSpec::NumberLine(many)),
        Err(DiagramError::InvalidCount)
    );
    let mut bad = nl(0.0, 5.0, Vec::new());
    bad.points = vec![point(f64::NAN, true, "")];
    assert_eq!(
        render(&DiagramSpec::NumberLine(bad)),
        Err(DiagramError::InvalidDimension)
    );
}

#[test]
fn axis_only_hides_intervals_and_points() {
    let mut x = nl(0.0, 5.0, vec![iv(ep(1.0, true), ep(3.0, true), "k")]);
    x.points = vec![point(2.0, true, "P")];
    x.blank = NumberLineBlank::AxisOnly;
    let out = render(&DiagramSpec::NumberLine(x)).unwrap();
    assert!(!out.svg.contains("stroke-width=\"3.5\""));
    assert!(!out.svg.contains(">P<"));
}

fn arb_venn() -> impl Strategy<Value = VennSpec> {
    (
        2u8..=4,
        0usize..3,
        any::<bool>(),
        any::<bool>(),
        proptest::collection::vec("[a-d]{0,3}|out", 0..5),
        proptest::collection::btree_map("[a-d]{0,3}|out", "[A-Za-z0-9 ;]{0,60}", 0..5),
    )
        .prop_map(|(n, l, uni, boxed, shaded, texts)| VennSpec {
            set_count: n,
            set_labels: vec![s("A"), s("B")],
            universe: uni,
            universe_label: s(""),
            shaded,
            region_texts: texts,
            layout: [VennLayout::Standard, VennLayout::Nested, VennLayout::Disjoint][l],
            boxed_names: boxed,
        })
}

fn arb_line() -> impl Strategy<Value = NumberLineSpec> {
    let num = prop_oneof![-50.0f64..50.0, Just(f64::NAN), Just(f64::INFINITY), Just(0.0)];
    let end = proptest::option::of(
        (num.clone(), any::<bool>()).prop_map(|(value, closed)| Endpoint { value, closed }),
    );
    (
        num.clone(),
        num.clone(),
        num.clone(),
        proptest::collection::vec((end.clone(), end, "[A-Za-z0-9 ]{0,8}"), 0..7),
        proptest::collection::vec((num, any::<bool>(), "[A-Za-z0-9]{0,6}"), 0..15),
        any::<bool>(),
    )
        .prop_map(|(min, max, step, ivs, pts, blank)| {
            let mut x = nl(min, max, ivs.into_iter().map(|(a, b, l)| iv(a, b, &l)).collect());
            x.step = step;
            x.points = pts.into_iter().map(|(v, c, l)| point(v, c, &l)).collect();
            if blank {
                x.blank = NumberLineBlank::AxisOnly;
            }
            x
        })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(300))]
    #[test]
    fn any_venn_renders_or_errors_quickly(spec in arb_venn()) {
        let t = std::time::Instant::now();
        let ds = DiagramSpec::Venn(spec);
        if let Ok(out) = render(&ds) {
            support::lint_svg("proptest", &out.svg);
        }
        let _ = hit_regions(&ds);
        prop_assert!(t.elapsed().as_millis() < 500, "too slow: {:?}", t.elapsed());
    }

    #[test]
    fn any_number_line_renders_or_errors_quickly(spec in arb_line()) {
        let t = std::time::Instant::now();
        let ds = DiagramSpec::NumberLine(spec);
        if let Ok(out) = render(&ds) {
            support::lint_svg("proptest", &out.svg);
        }
        prop_assert!(t.elapsed().as_millis() < 500, "too slow: {:?}", t.elapsed());
    }
}
