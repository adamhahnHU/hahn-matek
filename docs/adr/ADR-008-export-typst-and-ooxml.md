# ADR-008 — Export: embedded Typst library + native OOXML/OMML writer

- Status: Accepted (deviates from SPEC baseline: no bundled `typst.exe`, no bundled Pandoc)
- Date: 2026-11-28
- Spec: INV-04, INV-05, INV-10, §5.7, §10.2 gates 5–6

## 1. PDF: Typst as a Rust library, not a sidecar binary
**Baseline:** bundle the Windows `typst` CLI and spawn it.
**Decision:** link Typst **0.15.x** (`typst`, `typst-pdf`) into `hm-export` with our own `World` implementation:
fonts embedded in the binary (Libertinus Serif for text, New Computer Modern Math for formulas — both include the
Hungarian `ő ű`), the exam template as an embedded `.typ` file, diagrams/photos as in-memory virtual files.

Why it is better here:
- **Speed:** no process spawn, fonts parsed once and kept warm → repeat compiles of a 2–4 page test are typically
  tens of milliseconds (sub-100 ms target from §5.7 becomes realistic on an old CPU; a cold `typst.exe` start with
  font discovery is not).
- **Robustness:** no sidecar `.exe` for Windows Defender/SmartScreen to quarantine, no temp-file paths with Hungarian
  characters on the command line, no font discovery on the teacher's system (identical output everywhere).
- **Errors:** compiler diagnostics arrive as structs → mapped to Hungarian messages; never raw stderr.

Trade-off: larger app binary and longer Rust build (~4 min clean release build of Typst on 4 cores). Typst upgrades are
a `Cargo.toml` bump plus template snapshot tests. Phase 1 embeds only the fonts we use (not all of `typst-assets`) and
measures the stripped installer size.

**Phase 0 spike (2026-11-28, `typst` 0.15.1 via `typst-as-lib` 0.18, Linux, 4 vCPU, release build):** a Hungarian exam
fragment (header table, fractions, roots, Greek letters, `ő ű`, embedded SVG triangle) compiled to PDF in **8 ms cold /
~5 ms warm**, with font loading 3 ms. Fonts embedded: Libertinus Serif Regular/Bold, NewCMMath-Book. Valid `%PDF-` header.
This confirms the sub-100 ms target with a wide margin, even allowing 5–10× for an old Windows CPU.

Layout rules (template): A4, 20 mm margins, Hungarian hyphenation (`lang: "hu"`), problem blocks wrapped in
`block(breakable: false)` (falls back to breakable only when a block exceeds a page), optional dotted answer lines,
optional two-column mode, header per ADR-013 (Név / Osztály / Dátum / Csoport).

**Printing:** the compiled PDF opens in an in-app preview window using WebView2's built-in PDF viewer; `[ Nyomtatás ]`
/ `Ctrl+P` triggers the system print dialog (Tauri webview print). No dependency on an installed PDF reader.

## 2. `.docx`: native OOXML writer with OMML from our AST
**Baseline:** bundle Pandoc.
**Decision:** generate the `.docx` ourselves (`zip` + `quick-xml`): `document.xml`, `styles.xml` (lang `hu-HU`),
`numbering.xml`, header table, media, relationships. Math is emitted **directly from the ADR-004 AST to OMML**
(`<m:oMath>`, `<m:f>`, `<m:rad>`, `<m:sSup>`, `<m:sSub>`, `<m:d>`, `<m:func>`, `<m:acc>`, `<m:eqArr>`), with `tg`/`ctg`
as upright function names and decimal commas preserved.
Diagrams: SVG rasterized with `resvg` at 300 DPI PNG, plus the original SVG via the `asvg:svgBlip` extension
(Word 2016+ shows vector; older Word shows the PNG).

Why it is better here:
- Pandoc's Windows build is a very large Haskell executable (well over 100 MB unpacked) and would be a second
  external process for one feature.
- We already own the math AST; a LaTeX → string → Pandoc → texmath round trip would re-parse our Hungarian forms
  and needs post-fixing anyway (e.g. `\operatorname{tg}`).
- Header tables with bottom borders and exact styles are easier to control in hand-written OOXML than through a
  Pandoc reference-doc.

Trade-off: we maintain an OMML emitter (~1 000 lines incl. tests). Mitigation: **Pandoc is used as a test oracle in CI**
(`pandoc out.docx -t json` must find `Math` nodes for every formula and the expected text), and the gate 6 test
inspects `word/document.xml` directly.

## Phase 1 acceptance checks (added 2026-11-28 at product-owner request)
1. **Fonts fully embedded, identical on Windows and Linux.** Every font the template uses (Libertinus Serif regular /
   italic / bold / bold-italic for text, New Computer Modern Math for formulas) is compiled into the binary
   (`include_bytes!`), and the Typst `World` performs **no system font discovery**. Tests assert:
   - each embedded text font has glyphs for `ő ű Ő Ű` (and the rest of the Hungarian alphabet) in every style used;
   - the produced PDF embeds only these fonts (no fallback font appears) and text extraction of a fixture containing
     `ő ű Ő Ű` returns those exact characters;
   - the same fixture yields byte-identical PDFs on the Linux and Windows CI jobs (Typst output is deterministic given
     identical fonts and inputs; creation date is fixed in tests).
2. **Tricky Hungarian math matrix**, shared by the Typst snapshot tests, the OMML snapshot tests, the Pandoc round-trip
   oracle and the seed bank (ADR-014): decimal commas (`3{,}5`, `-0{,}25`), `\tg` / `\ctg` (input macros normalized to
   `\operatorname{tg}` / `\operatorname{ctg}`), two-letter vectors (`\overrightarrow{AB}`), single-letter vectors
   (`\vec{v}`), `n`-th roots (`\sqrt[3]{x}`), equation systems (`\begin{cases} … \end{cases}`), semicolon coordinates and
   intervals (`P(2{,}5; -1)`, `[1; 4]`, `]a; b[`), degrees and spaced units, and **inline figures** (a parametric SVG and a
   raster image inside a problem block, kept on the same page as the problem header).
   For each case the tests assert: Typst renders tight decimal commas and upright `tg`/`ctg`; OMML contains the expected
   structures (`m:rad` with `m:deg` for the cube root, `m:acc`/`m:groupChr` arrow over both letters, `m:eqArr` or
   `m:d`+`m:eqArr` for systems, `m:func` with `tg`); Pandoc reading the `.docx` back yields `Math` nodes whose content
   matches the canonical form after normalization.

## Consequences
- Gate 5 asserts `Ok`, `%PDF-` header and page count from the in-process compiler (instead of a CLI exit code).
- No `tauri-plugin-shell`; the app spawns no external processes at all.

## Teacher feedback round (2026-11-30): typography, answer spaces, print preferences, page rendering
Driven by daily-use feedback from a Hungarian math teacher (body text glued to the heading, uneven spacing, fixed
3–6 dotted lines, preview "This content is blocked", printing printed the app window).

### 3. Typography (Typst template)
- Task heading `*1. feladat*` is bold; points sit on the **same line/baseline** (one paragraph with `h(1fr)`), not in
  a two-cell grid. Heading → statement: a normal line gap plus a fixed 3.2 mm (`hm-head-gap`), so the statement no
  longer sits on the heading. Between tasks 7 mm (`hm-task-gap`, weak). Paragraphs inside a task 0.75 em apart.
- Sub-parts `a)` `b)`: one `enum` rule for the whole sheet — 1 mm indent, 2 mm body indent, 1.8 mm between items.
  Display math 2 mm above/below; figures centred with 3 mm above/below.
- Header: title (+ subtitle) first, then the header fields in a grid of up to 3 equal columns (dotted fill lines,
  pre-filled values such as the date or `Munkaidő: 45 perc`); the name field spans two columns when that costs no
  extra row; a 0.8 pt rule closes the header. Page-number footer `1. oldal / 2` is optional (preference).
- Body font size comes from the preferences (10–13 pt, default 11 pt); margins stay 20 mm. Warm compile of the gate
  fixture ≈ 4 ms (repeat) / ≈ 23 ms (fresh) on the 4-core CI box.
- Points placement: right (`(7 pont)`), after the number, **score box** `____ / 7 p` (érettségi style; the
  solutions sheet always shows `(7 pont)`), or hidden. Number style: `1. feladat` / `1.` / `1)`.

### 4. Answer spaces (per task, per doc type)
`SheetItem.answer` → `WorksheetDoc.default_answer` → `PrintPrefs.<doc type>.default_answer` (first set value wins;
`AnswerSpace::None` is an explicit "nothing"). Values are clamped (≤ 30 lines, heights 5–240 mm, axes ±20 and always
containing the origin, ≤ 12 table values). Answer spaces are part of the task block, so they never get separated from
their task unless the task is taller than a page. Solutions sheets never print answer spaces.

| kind | PDF (Typst) | `.docx` (stays editable) |
| --- | --- | --- |
| lines | dotted full-width rules 8.5 mm apart | paragraphs with a dotted bottom border, exact 8.5 mm line height |
| grid | 5 mm light-grey squares, whole cells across the column (generated SVG, vector) | the same SVG as a 300 DPI PNG + `asvg:svgBlip` |
| blank | empty block of the given height | one exact-height empty paragraph |
| coordinate | generated SVG: 1 cm grid (smaller only if the column is too narrow), axes with arrows, *x*, *y*, O, unit ticks `1` | PNG + SVG like the grid |
| value table | `table` with the given first row (math) and an empty 9 mm second row | a **real Word table** (OMML in the cells, `cantSplit`) |
| short answer | right-aligned `Válasz: ……… unit` | right-aligned paragraph with a dotted tab leader |

The grid / coordinate SVGs (`hm-export::answer`) follow the print-safety rules of the diagrams crate (black on white,
one grid grey, explicit strokes) and are generated per export, never stored.

### 5. Page rendering for preview and printing
`render_pages` compiles exactly the same Typst document as the PDF export and rasterizes each page with
**`typst-render` 0.15.1** (same version as `typst`; pure Rust, no extra fonts or processes) to PNG, returned as
`data:` URLs (default 150 dpi, capped at 300, minimum 36). The UI shows these images as the preview and prints them
(an `<img>` per page in a print-only container), which avoids WebView PDF-viewer restrictions ("This content is
blocked" for blob PDFs in an iframe) and guarantees that the printout is the document, not the app window. The PDF
remains the file for saving/sharing. Alternative rejected: shipping pdf.js (large, another renderer whose output could
differ from the PDF we produce).
