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
