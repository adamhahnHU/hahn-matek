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
- **Legacy equation objects** (Equation Editor 3.0 / MathType OLE in older files) are not OMML: their preview image is
  imported as a figure and the problem gets an amber "Képlet képként érkezett – érdemes újraírni" note. MathType files
  sometimes include a MathML/LaTeX annotation, which is used when present.
- Staging UI: parsed problems appear as editable cards with a Source selector (e.g. *"Saját régi dolgozatok"*);
  nothing enters the bank before approval. Old binary `.doc` files get the message
  *"Ezt a régi Word-formátumot nem tudom megnyitni. Kérlek, mentsd el a Wordben .docx formátumban."*

## Consequences
Fixture `.docx` files (numbered list, typed numbering, OMML fractions/roots, embedded PNG) drive the tests.
