# ADR-012 — Legacy teacher `.docx` import (pure Rust)

- Status: Accepted
- Date: 2026-11-28
- Spec: §5.5 item 2, §5.4 pathway 1, §2.2 zone 4

## Decision
- `zip` + `quick-xml` streaming parse of `word/document.xml`, `numbering.xml`, `_rels`, `media/` — in `hm-export::docx_import`
  (sharing OOXML knowledge with the writer). `docx-rs` was rejected for import: its reader does not convert OMML.
- **OMML → AST** converter (inverse of the ADR-008 emitter) → canonical LaTeX via `hm-math-core`, then normalized.
- **Splitting into problems:** Word auto-numbering is *not* in the text — paragraphs with `w:numPr` at `ilvl 0` start
  a new problem, `ilvl 1` become sub-parts; typed numbering is matched by patterns (`1.`, `1)`, `1.)`, `1/a`, `2. feladat`,
  `a)`), with point hints (`(6 pont)`) captured into `ajanlott_pontszam`.
- Embedded images (`a:blip` → media) are copied to `assets/` and attached to the problem they appear in;
  EMF/WMF previews are converted to PNG when possible, otherwise kept as attachment with a warning.
- **Legacy equation objects** (Equation Editor 3.0 and MathType OLE objects — confirmed present in the teacher's archive):
  the embedded OLE compound file is opened with the `cfb` crate and its `Equation Native` stream is decoded by our own
  **MTEF decoder** (MTEF v3 = Equation Editor 3.0, v5 = MathType; documented binary format) into the `hm-math-core` AST →
  normalized, editable math. Only if decoding fails is the WMF/EMF preview imported as an image with the amber note
  *"Ezt a képletet nem sikerült beolvasni – érdemes újraírni."* MathType objects that carry a MathML/LaTeX annotation use it.
- **Old binary `.doc` files** (confirmed present): there is no reliable pure-Rust `.doc` reader. Because the teacher has
  Microsoft Word installed, the importer converts `.doc → .docx` through **Word's own COM automation** (`windows` crate,
  `Documents.Open` + `SaveAs2(wdFormatXMLDocument)`, Word kept invisible), then runs the normal `.docx` path. A folder-level
  *"Régi Word-fájlok átalakítása"* batch action converts a whole archive at once; originals are never modified.
  This is the single, documented exception to ADR-001's "no external processes" rule (it automates the teacher's own Word).
  If Word is unavailable the teacher sees: *"A régi .doc fájlok megnyitásához Microsoft Word szükséges. Mentsd el őket .docx
  formátumban, és próbáld újra."*
- Staging UI: parsed problems appear as editable cards with a Source selector (e.g. *"Saját régi dolgozatok"*);
  nothing enters the bank before approval.

## Consequences
Fixture `.docx` files (numbered list, typed numbering, OMML fractions/roots, embedded PNG, an Equation 3.0 object and a
MathType object) drive the tests; MTEF decoding is unit-tested on extracted `Equation Native` streams. The Word COM
conversion is tested on the Windows CI runner only when Word is present (skipped otherwise).

## Phase 3 implementation notes (2026-11-29)
- **Module:** `hm_export::docx_import` (`crates/export/src/docx_import/`): `mod.rs` (package, numbering/styles,
  paragraph walker, problem splitter), `omml.rs` (OMML → LaTeX), `mtef.rs` (MTEF v3/v5 decoder), `ole.rs` (OLE
  compound files), `word_com.rs` (`.doc` conversion), `tex.rs` (shared escaping). Entry points:
  `import_word_file(path, assets_root)`, `import_word_bytes(bytes, original, assets_root)` (content sniffing: `PK` →
  `.docx`, OLE → `.doc`; an OLE file with `EncryptedPackage` = password-protected `.docx` → unreadable),
  `import_docx_bytes`. Output: `ImportedProblem { label, content_doc, solution_doc, diagrams, points, warnings_hu }`,
  mapped 1:1 to the IPC `StagedProblem`. Nothing is written to the database.
- **XML parser:** the already-present `roxmltree` (DOM, namespace-aware, DTDs refused) instead of `quick-xml`:
  `document.xml` of a teacher worksheet is small, and the inverse-OMML conversion needs random access to children
  (`m:dPr`, `m:naryPr`, single-child checks for cases/matrices). Both transitional and strict OOXML namespaces are
  accepted.
- **Splitting:** `w:numPr` (direct or via the paragraph style's `basedOn` chain) resolved through `numbering.xml`:
  `ilvl 0` with a non-letter format starts a problem (label rendered from `lvlText`, e.g. `3.`); letter formats and
  `ilvl ≥ 1` are sub-parts (`orderedList type "a"`); bullets stay bullet lists inside the current problem. Typed
  labels at paragraph start: `1.`, `1)`, `1.)`, `2. feladat[:]`, `1/a` (problem + first sub-part), `a)`, and
  `Megoldás[:]` (following paragraphs go to `solution_doc`). `3.5 cm` or `2023-ban` are not labels. `(6 pont)` /
  `(6 p)` hints are removed from the text and summed into `points`. Text before the first problem is dropped with a
  note; a file without any numbering becomes one problem (with a note). Tables are flattened to paragraphs.
- **OMML → LaTeX** covers the full ADR-008 emitter vocabulary and Word's own output (fractions incl. `lin`/`noBar`,
  radicals with index / `degHide`, scripts, `sPre`, delimiters with default `(`/`)` and separators, Hungarian
  `]a; b[`, n-ary with sub/sup hiding, functions incl. `log` bases and `lim` limits, matrices → `pmatrix` / `bmatrix` /
  `vmatrix`, `eqArr` → `cases` inside a left brace, `aligned` otherwise, accents with `\vec` vs `\overrightarrow` by
  body width, bars, group characters, `limLow`/`limUpp`, phantoms, `m:nor` → `\text{}`, double-struck → `\mathbb`).
  A comma between digits becomes `{,}`; Unicode operators pass through and are mapped by the `hm-math-core` parser.
  Every formula is then normalized by `hm_math_core::doc::normalize_doc` (INV-02). Oracle: a `.docx` written by our
  own exporter (fixture exam, solutions variant) is re-imported and every formula compared with `same_math`.
- **Images:** `a:blip` (DrawingML) and `v:imagedata` (VML) → `assets/import/<sha256>.<ext>` (atomic write,
  content-addressed), `Figure::Asset` with `alt_hu` from `wp:docPr/@descr` and print width from `wp:extent` /
  VML `style`. EMF/WMF/TIFF are kept (no pure-Rust converter is available) with the note *"Az egyik ábra régi
  Word-formátumú, ezért lehet, hogy nem jelenik meg. Érdemes képként újra beilleszteni."*
- **Legacy equations:** `w:object` with `o:OLEObject/@ProgID` `Equation.*` (Equation.3, Equation.DSMT4 …) →
  `cfb` 0.14 (new workspace dependency, MIT) opens `embeddings/oleObject*.bin`; a TeX annotation stream (name
  containing `LaTeX`/`TeX`) wins, otherwise `Equation Native` is decoded by our MTEF decoder. The byte layout we
  implement (EQNOLEFILEHDR, v3 and v5 records, template selector tables, typefaces, Symbol-font mapping for v3,
  embellishments) is documented at the top of `mtef.rs`; unit tests build v3 and v5 streams by hand
  (`mtef::build`), and the `.docx` tests embed a compound file built with `cfb`. Decoding failures import the
  preview image with *"Ezt a képletet nem sikerült beolvasni – érdemes újraírni."*; MathML-only annotations are not
  read (MTEF is always present in such objects).
- **`.doc` via Word — implementation revised:** `unsafe_code = "forbid"` cannot be overridden per module, and
  late-bound COM through the `windows` crate needs `unsafe`. The conversion therefore runs Word's COM automation
  from a small generated **PowerShell** script (`powershell.exe -NoProfile -NonInteractive -EncodedCommand …`,
  `CREATE_NO_WINDOW`): `New-Object -ComObject Word.Application`, `Visible=$false`, `DisplayAlerts=0`,
  `Documents.Open(path, $false, $true, $false, <dummy password>)` (read-only, not added to recent files; protected
  files fail instead of prompting), `SaveAs2(tmp.docx, 16)`, `Close($false)`, and `Quit(0)` in a `finally` block on
  every path. Before opening the document the script prints `HM_PID=<pid>` of the Word process it started (new
  `WINWORD` process vs. the ones running before, else `GetWindowThreadProcessId(Application.Hwnd)`). The Rust side
  enforces a 60 s timeout; on expiry it kills PowerShell and `taskkill /F /T` the reported Word PID, so no invisible
  Word is left behind. Paths are embedded as PowerShell single-quoted literals (quotes doubled, control characters
  rejected) inside the UTF-16LE base64 payload, so no command-line quoting is involved. Missing Word → `HM_NO_WORD` →
  `WordNotInstalled`; non-Windows builds return `WordNotInstalled` without spawning anything. This stays the single
  external-process exception of ADR-001. Tests (Linux): script generation/escaping, the encoded payload, the
  non-Windows stub, and the runner's protocol + timeout-kill logic against a `sh` stand-in that reports a sleeping
  child's PID.
- **IPC** (`hm-app/src/cmd_import.rs`): `import_word { path }`, `import_word_bytes { file_name, bytes_base64 }` →
  `WordImportResult`; errors `word_unreadable`, `word_not_installed`, `word_timeout`, `file_write`. Work runs in
  `spawn_blocking`. CLI: `hahn-matek-cli import-word <file> [--assets <dir>] [--json]`.

## Native Word drawings (2026-12-08)

The teacher corpus review (`docs/research/2026-12-08-teacher-word-corpus-gap-analysis.md`) found coordinate grids,
map sketches and labelled points drawn with Word's own shape tools (VML `v:group`/`v:line`/`v:oval`, DrawingML
`wps:wsp`/`wpg:wgp`/`wpc:wpc`, charts, SmartArt, ink). These were dropped without a trace. They are still not
converted, but the problem that contained one now carries `NATIVE_DRAWING_HU` ("…Wordben rajzolt ábra… nem tudtuk
átvenni…") so the teacher knows to redraw it in the Diagram Studio. Rules:

- Reported once per drawing, after any picture the same drawing carries (a shape with a picture fill keeps the picture).
- `mc:AlternateContent`: when the `Choice` branch yields only the warning, the `Fallback` is tried too, so a rendered
  VML fallback picture is kept; the warning stays if the fallback adds nothing.
- Word's horizontal rule (`v:rect o:hr="t"`) is a separator, not a figure, and is not reported.
- A drawing before the first problem is reported in the file-level warnings instead of being discarded.
- Fixed with it: an `mc:AlternateContent` inside a run (where Word 2010+ puts shapes and their fallback pictures) was
  read with paragraph-level rules and its pictures were skipped; it is now read with run-level rules. On the
  teacher corpus this recovers one picture; problem counts are unchanged (1942).
- Warnings are moved after the paragraph content so a drawing before `9.` does not hide the problem label.
