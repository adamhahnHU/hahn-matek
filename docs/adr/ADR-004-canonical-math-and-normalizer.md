# ADR-004 — Canonical math representation and the Hungarian normalizer (`math-core`)

- Status: Accepted
- Date: 2026-11-28
- Spec: INV-02, §3.1, §10.1 gate 1

## Context
Math flows in from MathLive, AI output, OCR, Problem Packs and `.docx` (OMML), and flows out to Typst, OMML, the
smartboard view and the search index. SPEC §3.1 asks for one deterministic normalizer used everywhere.

## Decision
1. **Canonical form = normalized LaTeX string** (what MathLive edits natively), stored in `latex` attributes of
   document math nodes.
2. `hm-math-core` owns a **parser for the LaTeX subset we support** (everything the ribbon can produce + common
   textbook/AI LaTeX) into a typed AST (`MathNode`: `Number{int, frac}`, `Ident`, `Op`, `Frac`, `Sqrt{index}`,
   `Sup`, `Sub`, `Fenced{open, close}`, `Func{name}`, `Accent{vec|overrightarrow|bar}`, `Text`, `Cases`,
   `Matrix`, `SetName(ℕℤℚℝ)`, `Unknown{raw}` …). Unknown commands are preserved verbatim and produce a lint warning,
   never data loss.
3. **Normalizer = AST → AST rewrite passes** (each a pure function with its own tests):
   decimal period → `{,}`; `\tan`/`\cot` **and the common Hungarian input macros `\tg`/`\ctg`** → `\operatorname{tg}`/`\operatorname{ctg}`; scalar `*`/`\times` → `\cdot`
   (`\times` kept for vector cross product context, e.g. between `\vec` operands); coordinate/interval comma → `;`
   (`P(2{,}5; -1)`, `[1; 4]`, `]a; b[`); ASCII relations → `\le \ge \neq \pm`; `\mathbf{v}` → `\vec{v}`;
   bare `N Z Q R` in set context → `\mathbb{…}`; units spaced (`10\text{ cm}`); degrees `^\circ`.
4. **Linter** reports what it changed / could not decide (`NotationWarning { code, span, message_hu }`), used by the
   inbox review UI and the Group B gate.
5. **Emitters from the same AST:** canonical LaTeX (round-trip stable: `normalize(normalize(x)) == normalize(x)`),
   Typst math (decimal comma emitted as an ordinary-class comma so Typst adds no punctuation space),
   OMML (ADR-008), plain text for FTS, MathJSON-like evaluation tree for the verifier (ADR-007).
6. **Text-level normalizer** for prose segments (Markdown/plain inputs from packs/OCR): finds `$…$`/`$$…$$`,
   normalizes math inside, and fixes prose-level number formats only in unambiguous cases (`10cm` → `10 cm`).

## Typst emitter pitfalls found in the Phase 0 spike
- `vec(v)` in Typst math is a **column vector** (renders `(v)`); `\vec{v}` must emit `arrow(v)`, `\overrightarrow{AB}`
  must emit `arrow(A B)`.
- A decimal comma emitted via a `math.class("normal", ",")` variable still rendered as `3 , 5` with spacing. The
  Phase 1 emitter must produce a tight `3,5` and is covered by a rendered-PDF snapshot test (text extraction must yield
  `3,5`); candidate encodings are tried there, not guessed.
- `\operatorname{tg}` → `op("tg")` rendered correctly (upright, operator spacing).

## Why not regex or an off-the-shelf converter
- Regex cannot distinguish `(2.5, -1)` (coordinate) from `f(2.5)` (decimal argument) or `[1, 4]` from a list.
- `pulldown-latex` (LaTeX→MathML) and `mitex` (LaTeX→Typst) each cover one direction and none of the Hungarian
  rules; owning one AST gives three outputs plus normalization with a single test suite.

## Consequences
- The supported subset is explicit and grows by tests. Property tests (`proptest`) assert idempotence and that
  emitters never panic on parser output.
