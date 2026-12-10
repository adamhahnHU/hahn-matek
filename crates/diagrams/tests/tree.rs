//! I. Probability trees: snapshots (uniform and uneven trees, both orientations, symbolic and numeric products),
//! SVG lint, validation limits, exact products, hit regions, sizing, determinism and a no-panic property test
//! (ADR-021 §3, §10; Notes A.8).

#![allow(clippy::unwrap_used)]

mod support;

use hm_diagrams::*;
use proptest::prelude::*;

fn node(label: &str, prob: &str, children: Vec<TreeNode>) -> TreeNode {
    TreeNode {
        label: label.into(),
        prob: prob.into(),
        children,
        result: String::new(),
    }
}

fn leaf(label: &str, prob: &str) -> TreeNode {
    node(label, prob, Vec::new())
}

fn spec(branches: Vec<TreeNode>) -> TreeSpec {
    TreeSpec {
        root: String::new(),
        branches,
        orientation: TreeOrientation::LeftToRight,
        show_outcomes: false,
        show_product: false,
    }
}

/// The same `(label, prob)` branches under every node, `levels` deep.
fn uniform(branches: &[(&str, &str)], levels: usize) -> Vec<TreeNode> {
    branches
        .iter()
        .map(|(l, p)| {
            node(
                l,
                p,
                if levels > 1 {
                    uniform(branches, levels - 1)
                } else {
                    Vec::new()
                },
            )
        })
        .collect()
}

fn base() -> TreeSpec {
    let DiagramSpec::Tree(s) = default_spec("tree").unwrap() else {
        unreachable!()
    };
    s
}

fn cases() -> Vec<(&'static str, TreeSpec)> {
    let mut out = vec![("tree_default_coin_twice", base())];

    // Drawing two balls without replacement: 3 red, 2 blue.
    let mut balls = spec(vec![
        node("P", "3/5", vec![leaf("P", "2/4"), leaf("K", "2/4")]),
        node("K", "2/5", vec![leaf("P", "3/4"), leaf("K", "1/4")]),
    ]);
    balls.show_product = true;
    out.push(("tree_balls_without_replacement", balls));

    // A die thrown three times: six / not six.
    let mut dice = spec(uniform(&[("H", "1/6"), ("N", "5/6")], 3));
    dice.show_product = true;
    out.push(("tree_dice_six_three_times", dice.clone()));

    let mut dice_td = dice;
    dice_td.orientation = TreeOrientation::TopDown;
    dice_td.show_product = false;
    dice_td.show_outcomes = true;
    out.push(("tree_dice_top_down_outcomes", dice_td));

    // Decimal points typed, a root label, words as outcomes, three branches.
    let mut words = spec(vec![
        node("piros", "0.5", vec![leaf("piros", "0.4"), leaf("kék", "0.6")]),
        node("kék", "0.3", vec![leaf("piros", "0.4"), leaf("kék", "0.6")]),
        node("zöld", "0.2", vec![leaf("piros", "0.4"), leaf("kék", "0.6")]),
    ]);
    words.root = "Start".into();
    words.show_product = true;
    out.push(("tree_words_decimal_points", words));

    // Uneven depth, symbolic probabilities, an own result on one leaf.
    let mut sym = spec(vec![
        node("A", "p", vec![leaf("B", "q"), leaf("C", "1 − q")]),
        leaf("D", "1 − p"),
    ]);
    sym.show_product = true;
    sym.branches[0].children[1].result = "p · (1 − q)".into();
    out.push(("tree_symbolic_uneven", sym));

    // Subscripts, no probabilities, one level.
    let mut sub = spec(vec![leaf("X_1", ""), leaf("X_2", ""), leaf("X_3", "")]);
    sub.show_outcomes = true;
    out.push(("tree_subscripts_outcomes", sub));

    // Widest allowed tree: six branches, two levels (36 leaves), then four levels of two (16 leaves) top-down.
    let wide = spec(uniform(
        &[
            ("1", "1/6"),
            ("2", "1/6"),
            ("3", "1/6"),
            ("4", "1/6"),
            ("5", "1/6"),
            ("6", "1/6"),
        ],
        2,
    ));
    out.push(("tree_six_by_six", wide));
    let mut four = spec(uniform(&[("F", "0,5"), ("I", "0,5")], 4));
    four.orientation = TreeOrientation::TopDown;
    four.show_product = true;
    out.push(("tree_four_levels_top_down_products", four));

    out
}

#[test]
fn tree_snapshots() {
    let dump = std::env::var("HM_DIAGRAMS_DUMP").ok();
    for (name, s) in cases() {
        let ds = DiagramSpec::Tree(s);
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

fn texts(svg: &str) -> Vec<String> {
    let doc = roxmltree::Document::parse(svg).unwrap();
    doc.descendants()
        .filter(|n| n.tag_name().name() == "text")
        .map(|n| {
            n.descendants()
                .filter(|d| d.is_text())
                .filter_map(|d| d.text())
                .collect::<String>()
        })
        .collect()
}

#[test]
fn products_and_outcomes_are_printed() {
    let out = render(&DiagramSpec::Tree(base())).unwrap();
    let t = texts(&out.svg);
    for want in ["P(FF) = 0,25", "P(FI) = 0,25", "P(IF) = 0,25", "P(II) = 0,25"] {
        assert!(t.iter().any(|x| x == want), "{want} missing in {t:?}");
    }
    let (_, balls) = cases()
        .into_iter()
        .find(|c| c.0 == "tree_balls_without_replacement")
        .unwrap();
    let t = texts(&render(&DiagramSpec::Tree(balls)).unwrap().svg);
    // 3/5 · 2/4 = 3/10, 3/5 · 2/4, 2/5 · 3/4 = 3/10, 2/5 · 1/4 = 1/10.
    assert_eq!(
        t.iter()
            .filter(|x| x.starts_with("P("))
            .cloned()
            .collect::<Vec<_>>(),
        ["P(PP) = 3/10", "P(PK) = 3/10", "P(KP) = 3/10", "P(KK) = 1/10"]
    );
    let (_, words) = cases()
        .into_iter()
        .find(|c| c.0 == "tree_words_decimal_points")
        .unwrap();
    let t = texts(&render(&DiagramSpec::Tree(words)).unwrap().svg);
    assert!(t.contains(&"P(piros, piros) = 0,2".to_owned()), "{t:?}");
    assert!(
        t.contains(&"0,5".to_owned()),
        "decimal point printed as a comma: {t:?}"
    );
    assert!(!t.iter().any(|x| x.contains("0.")));
    let (_, sym) = cases()
        .into_iter()
        .find(|c| c.0 == "tree_symbolic_uneven")
        .unwrap();
    let t = texts(&render(&DiagramSpec::Tree(sym)).unwrap().svg);
    assert!(t.contains(&"P(AB) = p · q".to_owned()), "{t:?}");
    assert!(t.contains(&"P(AC) = p · (1 − q)".to_owned()), "own result: {t:?}");
    assert!(t.contains(&"P(D) = 1 − p".to_owned()), "{t:?}");
}

#[test]
fn a_missing_probability_prints_no_product() {
    // A branch just added in the form has no probability yet: a partial product would be a wrong number.
    let mut spec = base();
    spec.branches[0].children[1].prob = String::new();
    let t = texts(&render(&DiagramSpec::Tree(spec)).unwrap().svg);
    assert!(t.iter().any(|x| x == "P(FI)"), "{t:?}");
    assert!(!t.iter().any(|x| x.starts_with("P(FI) =")), "{t:?}");
    assert!(t.iter().any(|x| x == "P(FF) = 0,25"), "{t:?}");
}

#[test]
fn alt_text_is_hungarian_and_lists_outcomes() {
    let out = render(&DiagramSpec::Tree(base())).unwrap();
    assert!(
        out.alt_hu.starts_with("Valószínűségi fa: 2 szint, 4 kimenet."),
        "{}",
        out.alt_hu
    );
    assert!(out.alt_hu.contains("F (0,5), I (0,5)"), "{}", out.alt_hu);
    assert!(out.alt_hu.contains("P(FF) = 0,25"), "{}", out.alt_hu);
}

fn err(s: TreeSpec) -> DiagramError {
    render(&DiagramSpec::Tree(s)).unwrap_err()
}

#[test]
fn limits_are_enforced_with_stable_codes() {
    // No branches, 7 branches, 5 levels, 7 branches deeper down, 65 leaves, overlong text.
    assert_eq!(err(spec(vec![])), DiagramError::InvalidCount);
    let seven: Vec<TreeNode> = (0..7).map(|i| leaf(&i.to_string(), "")).collect();
    assert_eq!(err(spec(seven.clone())), DiagramError::InvalidCount);
    assert_eq!(err(spec(uniform(&[("a", "1")], 5))), DiagramError::InvalidCount);
    assert!(render(&DiagramSpec::Tree(spec(uniform(&[("a", "1")], 4)))).is_ok());
    assert_eq!(err(spec(vec![node("a", "", seven)])), DiagramError::InvalidCount);
    // 6 · 6 · 2 = 72 leaves.
    let three = uniform(
        &[("a", ""), ("b", ""), ("c", ""), ("d", ""), ("e", ""), ("f", "")],
        2,
    )
    .into_iter()
    .map(|mut n| {
        for c in &mut n.children {
            c.children = vec![leaf("x", ""), leaf("y", "")];
        }
        n
    })
    .collect();
    assert_eq!(err(spec(three)), DiagramError::InvalidCount);
    assert_eq!(
        err(spec(vec![leaf(&"x".repeat(41), "")])),
        DiagramError::InvalidData
    );
    assert_eq!(
        err(spec(vec![leaf("a", &"1".repeat(17))])),
        DiagramError::InvalidData
    );
    // Exactly 64 leaves is fine: 4 levels of 2 is 16, 6 · 6 is 36, 4 · 4 · 4 = 64.
    let ok = spec(uniform(&[("a", ""), ("b", ""), ("c", ""), ("d", "")], 3));
    assert!(render(&DiagramSpec::Tree(ok)).is_ok());
}

#[test]
fn hit_regions_name_every_node() {
    let regions = hit_regions(&DiagramSpec::Tree(base()));
    let ids: Vec<&str> = regions.iter().map(|r| r.id.as_str()).collect();
    assert_eq!(
        ids,
        ["node:0", "node:0.0", "node:0.1", "node:1", "node:1.0", "node:1.1"]
    );
    assert!(
        regions
            .iter()
            .all(|r| r.kind == HitKind::Point && r.path.starts_with('M'))
    );
}

#[test]
fn print_width_sets_the_size_and_keeps_label_size() {
    let w = |mm: f64| {
        render_with(
            &DiagramSpec::Tree(base()),
            &RenderOpts {
                print_width_mm: Some(mm),
            },
        )
        .unwrap()
    };
    let (narrow, wide) = (w(70.0), w(140.0));
    assert!(
        wide.width > narrow.width + 50.0,
        "{} vs {}",
        wide.width,
        narrow.width
    );
    // Default is 100 mm ≈ 378 px.
    let d = render(&DiagramSpec::Tree(base())).unwrap();
    assert!((d.width - 100.0 * 96.0 / 25.4).abs() < 30.0, "{}", d.width);
    assert!(narrow.svg.contains("font-size=\"13.3\""));
}

#[test]
fn minimal_json_uses_defaults() {
    let ds: DiagramSpec =
        serde_json::from_str(r#"{"kind":"tree","branches":[{"label":"A","prob":"p"},{"label":"B"}]}"#)
            .unwrap();
    let DiagramSpec::Tree(s) = &ds else { panic!() };
    assert_eq!(s.orientation, TreeOrientation::LeftToRight);
    assert!(!s.show_product && !s.show_outcomes && s.root.is_empty());
    render(&ds).unwrap();
    // Round trip drops the empty optional fields.
    let json = serde_json::to_string(&ds).unwrap();
    assert!(!json.contains("children") && !json.contains("result"), "{json}");
}

fn arb_node(depth: u32) -> BoxedStrategy<TreeNode> {
    let label = prop_oneof!["", "[A-Z]", "[a-zé]{1,6}", "X_[0-9]", "[ -!#-&(-~]{0,45}"];
    let prob = prop_oneof![
        "",
        "[0-9][.,][0-9]{1,3}",
        "[0-9]{1,3}/[0-9]{1,3}",
        "[a-z]",
        "[0-9]{9,20}",
        "[ -!#-&(-~]{0,20}"
    ];
    let children = if depth == 0 {
        Just(Vec::new()).boxed()
    } else {
        prop::collection::vec(arb_node(depth - 1), 0..5).boxed()
    };
    (label, prob, children, prop_oneof!["", "[a-z ·]{0,6}"])
        .prop_map(|(label, prob, children, result)| TreeNode {
            label,
            prob,
            children,
            result,
        })
        .boxed()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]
    #[test]
    fn any_tree_renders_or_errors_quickly(
        branches in prop::collection::vec(arb_node(3), 0..5),
        root in prop_oneof!["", "Start"],
        td in any::<bool>(),
        show_product in any::<bool>(),
        show_outcomes in any::<bool>(),
    ) {
        let t = std::time::Instant::now();
        let ds = DiagramSpec::Tree(TreeSpec {
            root,
            branches,
            orientation: if td { TreeOrientation::TopDown } else { TreeOrientation::LeftToRight },
            show_outcomes,
            show_product,
        });
        if let Ok(out) = render(&ds) {
            support::lint_svg("proptest", &out.svg);
        }
        let _ = hit_regions(&ds);
        // Guards against runaway layouts, not micro-timing: the largest trees (64 leaves, long labels) take ~50 ms
        // in an unoptimized build on a busy machine.
        let budget_ms = if cfg!(debug_assertions) { 250 } else { 50 };
        prop_assert!(t.elapsed().as_millis() < budget_ms, "too slow: {:?}", t.elapsed());
    }
}
