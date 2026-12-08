# ADR-026 — Wrapping text around figures and images

Status: Accepted for semantics, data model and UX (2026-12-08). **The Typst technique (§4) is decided by the Phase 0
spike**, whose result is recorded in §7 before any export code is written. Track C of the expansion plan.

## Context

The standard érettségi layout puts the figure on the right and the statement and sub-parts on the left. The teacher
imitates this in Word with floating pictures or two-column "text | figure" tables, and our sheets cannot do it: a
`figure` block is always on its own line (left, centre or right aligned). Typst 0.15 has no native text wrap
(`place(float: true)` floats only to the top or bottom of the page). Whatever we do must look the same in the editor,
in the PDF (the reference) and in Word.

## Decision

### 1. What the teacher gets (UX)
- Figure toolbar alignment: **Balra · Középre · Jobbra**; for left and right one more toggle **"Szöveg
  körbefuttatása"**. A one-click preset **"Ábra jobbra, szöveg mellette"** sets right + wrap.
- Dragging a figure to the left/right edge shows a ghost of the wrapped layout and snaps into wrap mode; dragging
  it back to the middle unwraps it.
- Guard-rails instead of surprises:
  - the text column beside a figure is at least 60 mm; if a figure would leave less, the toolbar offers "Kisebb ábra
    (55 mm)" and wrapping stays off until the width allows it;
  - wrapping never crosses the end of the task and never flows into answer spaces (ADR-019 blocks start below the
    figure);
  - in two-column sheets, wrapping stays inside the column.
- The same applies to uploaded images (they are `figure` nodes) and to a `figureRow` as a whole (ADR-021 A.10).
- Importer: Word pictures anchored with square/tight wrap and two-cell "text | picture" layout tables become a
  right-aligned wrapped figure.

### 2. Semantics
A wrapped figure applies to the blocks that **follow it in the same task**, until the wrap region is filled (the
following content is as tall as the figure) or the task ends. A wrapped figure as the last block of a task behaves
like a non-wrapped one. The solution sheet uses the same layout. When the wrap region does not fit on the current
page, the figure moves to the next page together with its text (the region is kept together).

### 3. Data model
- Tiptap `figure` attrs: `align` (exists) + `wrap: boolean` (default `false`).
- `hm_math_core::doc::Block::Figure { ref_id, width_mm, align, wrap }` with `#[serde(default)]`; `wrap` is only
  meaningful with `align` left/right (centre + wrap is normalized to no wrap). Markdown round-trip (packs, AI) carries
  it as an attribute. No other change: documents without the attribute print exactly as today.

### 4. Rendering — two candidate techniques, chosen by the spike
- **Option 1 — line-level wrap in Typst.** Vendor the MIT-licensed text-threading package *meander* into the embedded
  Typst world (served from memory by `world.rs`; offline, no package download, INV-04). The paragraphs after the
  figure are threaded line by line into the narrow column beside it and then the full width below. Editor: CSS
  `float` with a margin gives the same line-level behaviour.
- **Option 2 — block-level wrap, in-house.** A greedy rule: following blocks go beside the figure while their
  cumulative height stays below the figure's height; the rest goes full width below. Typst does this with
  `context` + `measure` in a template function `hm-wrap`. The editor runs **the same algorithm in TypeScript** over
  measured DOM heights, so it shows exactly what prints. Shared JSON test vectors run in Rust (through the Typst
  output) and in Vitest.

**Spike exit criteria** (Option 1 must pass all, otherwise Option 2 ships): 10 wrap fixtures built from érettségi
layouts in the corpus render correctly with `a)`–`c)` lists, inline and display maths, and a page break inside the
region; export time grows < 10 %; the package needs no network or file-system access; licence compatible.

### 5. Word export
In both options DOCX uses a native floating picture (`wp:anchor` with `wrapSquare`, side = the figure's alignment,
distance 3 mm), anchored to the first paragraph after the figure. Word's own line breaking will differ slightly; the
PDF preview remains the reference.

### 6. Limits
At most one wrapped figure active at a time per task (a second wrapped figure starts after the first region ends);
figure width ≤ text width − 60 mm; wrapped `figureRow` only as a whole.

### 7. Spike result
*To be filled in by the Phase 0 spike: chosen option, fixture results, timing, and any deviation from §4.*

## Options considered

| Option | For | Against |
|---|---|---|
| **Line-level (Option 1) or block-level (Option 2), decided by a spike** (chosen) | true wrap if it is robust; a guaranteed in-house fallback | Option 1 adds a vendored package; Option 2 is coarser (whole blocks) |
| Two-column grid (text left, figure right) for the whole task | trivial in Typst and DOCX | text never flows under the figure; long statements look wrong; not what Word users expect |
| Wait for native wrap in Typst | no work | not on a known timeline; the teacher needs it now |

## Consequences
- Old documents are unaffected (`wrap` defaults to false).
- The editor, PDF and Word all show a wrapped layout; small line-break differences in Word are accepted.
- Track A.10 (captions, figure rows) and this ADR touch the same doc-model code; they ship in that order.
