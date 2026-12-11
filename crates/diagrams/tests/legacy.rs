//! Legacy corpus (ADR-021 §2): every diagram spec shape that was ever stored — seed packs, AI fixtures and every
//! snapshot case at the time the figure engine v2 started — is frozen as JSON in `tests/legacy/`. Each one must still
//! deserialize, render, pass the SVG lint and produce byte-identical SVG (SHA-256).
//!
//! A deliberate change to old output is a "golden update" commit: run `HM_DIAGRAMS_BLESS=1 cargo test -p hm-diagrams
//! --test legacy` to rewrite the hashes, and commit nothing else with it.

#![allow(clippy::unwrap_used)]

mod support;

use hm_diagrams::{DiagramSpec, render};
use sha2::{Digest, Sha256};

#[test]
fn legacy_specs_load_and_render_identically() {
    let bless = std::env::var_os("HM_DIAGRAMS_BLESS").is_some();
    let mut files: Vec<_> = std::fs::read_dir(support::legacy_dir())
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    files.sort();
    assert!(files.len() >= 45, "legacy corpus too small: {}", files.len());
    let mut failures = Vec::new();
    for path in &files {
        let name = path.file_stem().unwrap().to_string_lossy().into_owned();
        let raw = std::fs::read_to_string(path).unwrap();
        let mut entry: serde_json::Value = serde_json::from_str(&raw).unwrap();
        let spec: DiagramSpec = serde_json::from_value(entry["spec"].clone())
            .unwrap_or_else(|e| panic!("{name}: stored spec no longer deserializes: {e}"));
        let out = render(&spec).unwrap_or_else(|e| panic!("{name}: no longer renders: {e:?}"));
        support::lint_svg(&name, &out.svg);
        let hash: String = Sha256::digest(out.svg.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        if bless {
            entry["svg_sha256"] = hash.into();
            std::fs::write(path, serde_json::to_string_pretty(&entry).unwrap() + "\n").unwrap();
        } else if entry["svg_sha256"].as_str() != Some(hash.as_str()) {
            failures.push(name);
        }
    }
    assert!(
        failures.is_empty(),
        "old figures changed their output (golden update needed?): {failures:?}"
    );
}
