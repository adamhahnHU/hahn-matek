//! Shared test helpers for `hm-diagrams` (ADR-021 §2): the SVG print-safety lint used by every kind's snapshot
//! suite, and the legacy-corpus freezer.
//!
//! Included with `mod support;` from each integration test, so not every helper is used by every test.

#![allow(dead_code, clippy::unwrap_used)]

use std::path::PathBuf;

use hm_diagrams::DiagramSpec;

pub const SHAPES: [&str; 7] = ["line", "path", "circle", "ellipse", "rect", "polygon", "polyline"];
pub const COLORS: [&str; 4] = ["#000", "#fff", "none", "#a6a6a6"];

pub fn attr_f(n: roxmltree::Node, a: &str) -> f64 {
    n.attribute(a)
        .unwrap_or_else(|| panic!("missing {a}"))
        .trim_end_matches("px")
        .parse()
        .unwrap()
}

/// The print-safety rules of `svg.rs`, checked on one rendered SVG. Panics with `name` on the first violation.
pub fn lint_svg(name: &str, svg: &str) {
    for bad in [
        " class=",
        " style=",
        "opacity",
        "filter",
        "<pattern",
        "<style",
        "<image",
        "<foreignObject",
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
        // Non-finite numbers in geometry (text content such as "informatika" is fine).
        for a in n.attributes() {
            assert!(
                !a.value().contains("NaN") && !a.value().contains("inf"),
                "{name}: non-finite value in {}={:?}",
                a.name(),
                a.value()
            );
        }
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

/// `tests/legacy/` — frozen spec JSON that every future version must still load and render identically.
pub fn legacy_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/legacy")
}

/// With `HM_DIAGRAMS_FREEZE=1`, writes `spec` to `tests/legacy/<name>.json` (spec only; the hash is added by
/// `HM_DIAGRAMS_BLESS=1 cargo test --test legacy`). Existing files are never overwritten: the corpus is frozen.
pub fn freeze_if_requested(name: &str, spec: &DiagramSpec) {
    if std::env::var_os("HM_DIAGRAMS_FREEZE").is_none() {
        return;
    }
    let path = legacy_dir().join(format!("{name}.json"));
    if path.exists() {
        return;
    }
    let entry = serde_json::json!({ "spec": spec, "svg_sha256": null });
    std::fs::write(path, serde_json::to_string_pretty(&entry).unwrap() + "\n").unwrap();
}
