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
