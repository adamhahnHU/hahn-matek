# ADR-006 — Problem Pack format v1 (`*.hahnpack.zip`) and importer

- Status: Accepted
- Date: 2026-11-28
- Spec: INV-11, §5.5, §8, §10.2 gate 8

## Decision
Archive layout (UTF-8 everywhere):
```
manifest.json      pack metadata + embedded source record (SPEC §8.1)
problems.jsonl     one problem object per line
assets/            .png / .svg / .jpg referenced by problems (relative paths)
```
Machine-readable contract: [`docs/schemas/hahnpack-v1.schema.json`](../schemas/hahnpack-v1.schema.json)
(manifest + problem line definitions). The future seeding workstream validates against this file.

### Problem line (v1)
Required: `external_id`, `evfolyam`, `szint`, `temakor_fo`, `nehezseg`, `tipus`, and exactly one of
`statement_markdown_math` / `statement_doc`.
Optional: `temakor_al`, `source_ref`, `chapter_hint`, `ajanlott_pontszam`, `cimkek[]`, `solution_markdown_math` /
`solution_doc`, `assets[]` (`{ "path": "assets/p145_8.png", "role": "figure", "alt_hu": "…" }`).

- `statement_markdown_math`: Markdown subset (paragraphs, `**bold**`, `*italic*`, ordered lists for sub-parts
  `a)`, `b)`), math in `$…$` / `$$…$$`, figures referenced as `![ábra](assets/x.png)`. Easiest for an LLM/OCR
  seeding pipeline to emit; converted to Tiptap JSON by the importer.
- `statement_doc`: Tiptap JSON for lossless tool-to-tool transfer.
- `temakor_fo` enum: `gondolkodasi_modszerek | szamelmelet_algebra | fuggvenyek_analizis | geometria | valoszinuseg_statisztika`.

### Importer guarantees (Phase 3)
1. Validate manifest (`schema_version == 1`, else Hungarian error *"Ez a feladatcsomag egy újabb programverzióhoz készült."*).
2. Upsert `sources` from `manifest.source`.
3. Per line: validate → normalize every math segment with `hm-math-core` (INV-02; warnings collected) →
   compute `content_hash = sha256(fold(plain_text) + canonical math)` → dedup:
   - same `(source_id, external_id)` and same hash → **skip**;
   - same `(source_id, external_id)`, different hash, problem unchanged locally (`content_hash == origin_hash`) → **update**;
   - same key but teacher edited it locally → **keep local**, report;
   - no key match but `content_hash` matches another problem → **skip as duplicate** (reported with `#id`).
4. Assets copied into `%APPDATA%/HahnMatek/assets/` content-addressed by sha256 (dedup across packs).
5. Entire pack in **one transaction**; FTS maintained by triggers; progress events every 50 lines.
6. Summary in Hungarian: *"632 új feladat betöltve (8 már szerepelt a bankban)"*; invalid lines listed with line number
   and Hungarian reason; nothing partial is committed on fatal errors.
7. Same code path from the UI (`[ Importálás → Feladatcsomag betöltése ]`) and the CLI:
   `hahn-matek-cli import-pack <file.hahnpack.zip> [--db <path>]`.

## Consequences
- Future schema versions add fields; v1 readers reject unknown *major* versions, ignore unknown optional fields.
