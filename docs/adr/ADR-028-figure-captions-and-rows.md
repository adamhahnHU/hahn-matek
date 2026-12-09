# ADR-028 — Figure captions and figure rows

Status: Accepted (2026-12-09). Plan item A.10 (shares the doc-model change with ADR-026).

## Context

Érettségi sheets print a caption under a figure ("1. ábra", "A ∪ B") and show several small figures side by side
(shaded Venn regions, the options A–D of a multiple-choice graph question). Today a `figure` block is a single image
with no caption and always on its own line. Everything must stay additive: old documents, packs and AI logs load and
print byte-identically, and the teacher never sees LaTeX (INV-01), so formulas in captions are edited with the same
MathLive editing as everywhere else.

## Decision

### 1. Document model (Tiptap JSON ⇄ `hm_math_core::doc::Block`)

- **Caption = content of the node**, not an attribute. `figure` becomes a node with content `(text | mathInline)*`
  (marks allowed, no hard breaks); no content = no caption. Reason: the existing editor, math node views, the
  Matematikai Eszköztár ribbon and undo all work on ProseMirror content; an `attrs.caption` array would need a second,
  nested editor, which breaks the "one editor, at most one live math field" rule (ADR-003). JSON of old figures
  (no `content`) is unchanged, and a figure without caption serializes exactly as before.
- `Block::Figure` gains `caption: Vec<Inline>` (`#[serde(default, skip_serializing_if = "Vec::is_empty")]`).
- New block `Block::FigureRow { items: Vec<FigureItem>, gap_mm: Option<f64> }`, `FigureItem { ref_id, caption }`.
  JSON: `{"type":"figureRow","attrs":{"gapMm"?},"content":[{"type":"figureRowItem","attrs":{"ref"},"content":[inline…]}]}`.
  A row holds 2–6 items in the editor; the typed view accepts 1 or more (lenient on import), the exporters cap the
  number of columns (below).
- `figure_refs` also collects the `ref` of every `figureRowItem`, so every caller that gathers a document's figures
  (export, pack import, dedup, docx import) keeps working. Walkers that rewrite `figure` refs (pack asset paths,
  dedup removal) treat `figureRowItem` the same.
- Plain text: the caption text (math through `to_plain_text`) is its own line after the figure; a row gives one line
  with the captions joined by ` | ` (only when at least one caption is non-empty).

### 2. Markdown-math dialect (packs, AI)

- **Caption = the alt text of the image line, marked with `felirat:`**: `![felirat: A ∪ B halmaz $A \cup B$](diagram:venn1)`.
  The alt slot already exists, old readers ignore it (they show the figure and lose only the caption, which is
  graceful), and no paragraph is mis-read as a caption (a following `*italic*` line would be ambiguous). The marker is
  needed because generated and imported alts are already in use (`![ábra](diagram:x)` appended by the pack importer,
  AI output, `assets/…` pictures with a descriptive alt); those must stay captionless and print byte-identically.
  Inline math and bold/italic use the normal inline syntax; line breaks become spaces. The writer
  emits `felirat:` only for a non-empty caption.
- **Row = two or more image tokens on one line**, separated by spaces: `![A](diagram:a) ![B](diagram:b)`. Rows have
  no markdown field for the gap (a row rebuilt from markdown uses the default 4 mm). Older readers show such a line as ordinary text, which
  is acceptable for a format they never produced.

### 3. Print output

- **Typst:** a captioned figure is `block(breakable: false)[ image / align(center, text(size: 0.85em)[caption]) ]`, so
  caption and image never split across pages; the caption is centered under the figure (the figure's own alignment
  decides where the block sits). A row is a `grid` with `columns: (1fr,) * c`, where `c = n` for n ≤ 4 and 3 for 5–6
  (so 5–6 figures wrap to a second row), each cell a captioned figure scaled to the cell; unbreakable. `gap` defaults
  to 4 mm.
- **DOCX:** the caption is a centered paragraph directly under the image paragraph (keep-with-previous: the image
  paragraph has `keepNext`), math through the existing OMML path. A row is a borderless table (no borders, `fixed`
  layout, equal columns) with the figure and the caption in each cell; rows wrap like in Typst.
- Documents without captions or rows produce byte-identical Typst/DOCX/PDF output.

### 4. Editor (teacher-facing, all copy in `hu.ts`)

- Figure toolbar: text button **Ábrafelirat** (puts the cursor into the caption line below the figure; an empty
  caption shows a faint "Ábrafelirat" placeholder only while the figure is selected or has the cursor) and **Felirat
  törlése** (only when a caption exists). Formulas inside the caption are inserted with the normal ribbon/**+ Képlet**
  and edited by clicking them (MathLive).
- Enter in a caption moves the cursor to the next block; Backspace at the start of an empty caption does nothing (it
  must not delete the figure).
- Select 2 or more consecutive figures (a text selection spanning them) and choose **Egymás mellé** in the figure
  toolbar → one `figureRow` (captions kept). In a row, the toolbar has **Szétbontás** (back to separate figures,
  captions kept) and **Törlés**; every item has its own caption line with the same behaviour.
- `DocView` (read-only) renders captions and rows with the same layout as the editor.

### 5. Compatibility

- Pack importer: alt texts without the `felirat:` marker stay alt text, as before. Packs stay v1; the schema only documents the
  syntax in the description of `statement_markdown_math`.
- ts-rs bindings do not change (`Block` is not exported); the Tiptap schema grows by `figureRow` and `figureRowItem`.
- ADR-026 (`wrap`) is compatible: `wrap` will be an attribute of `figure` and `figureRow`; neither the content
  model nor the markdown syntax here conflicts with it.

## Consequences

- A figure is no longer an atom node: the caption is editable text. ProseMirror treats it as a textblock, so Enter and
  Backspace are overridden (above).
- Figure rows render the images smaller than a lone figure (cell width); the teacher still controls the figure's
  own `widthMm` as an upper bound.
