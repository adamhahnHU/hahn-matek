---
paths:
  - "crates/math-core/**"
  - "crates/export/**"
  - "crates/diagrams/**"
---

# math-core rules (Hungarian notation, verification, emitters)

- `hm-math-core` is the **only** place where Hungarian notation rules (SPEC §3.1) and Group B sanity checks (ADR-007)
  are implemented. Importers, OCR, AI pipelines, exporters and the UI call it; nobody re-implements a rule.
- Canonical form is normalized LaTeX parsed into the `MathNode` AST (ADR-004). Rewrites are AST passes, not regex.
  Unknown commands are preserved verbatim and reported as `WarningCode::UnknownCommand` — never dropped.
- Required properties, each covered by tests:
  - idempotence: `normalize(normalize(x)) == normalize(x)` (proptest);
  - Hungarian forms survive every emitter: `3{,}5`, `\operatorname{tg}`, `\operatorname{ctg}`, `\cdot`, `P(x; y)`,
    `[a; b]`, `]a; b[`, `\vec{v}`, `\overrightarrow{AB}`, `\mathbb{R}`, `30^\circ`, `10\text{ cm}`;
  - emitters (Typst, OMML, plain text) never panic on parser output.
- Verifier: exact arithmetic (`BigRational`) for algebraic checks; `f64` only for transcendental bounds with explicit
  tolerances. Never trust a model-claimed answer — recompute it. Unknown families fall back to `generic`, which is
  green only through the ADR-017 recomputation channel (`verify::checks`): every model-supplied numeric check must
  recompute true and every final answer must be covered by one (or by a passing family verifier's recomputed
  solution). Missing evidence yields the amber "Kézi ellenőrzés javasolt" state, never a silent pass. The entry point
  for AI variants is `verify_variant` / `combine_variant`; keep `checks.rs` free of model-specific heuristics beyond
  the documented ones (top-level `;` splitting, thousands groups, `\approx` rounding).
- Every `FailReason` has a stable `code`, a precise English `detail_en` (fed back to the model) and a teacher-facing
  Hungarian `detail_hu` without jargon.
- SVG diagrams (`hm-diagrams`): pure black on white, explicit `stroke`/`stroke-width` on every shape, bounded `viewBox`,
  no CSS classes/filters/opacity tricks, escaped text, dashed lines for hidden edges, Hungarian right-angle mark
  (quarter arc with a dot). Snapshot-test every builder with `insta`.
- Gate tests (ADR-014): notation → `tests/notation.rs`, verifier → `tests/verifier.rs`, exports → `crates/export/tests/export_gates.rs`.
