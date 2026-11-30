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

### Addendum A optional fields (2026-11-28, still `schema_version: 1`)
Added as **optional** properties so every existing v1 pack stays valid (v1 readers already ignore unknown optional fields):
- `manifest.source`: `kind` (`textbook | erettsegi | own | worksheet`; when absent it is derived from `category`),
  `exam_year` (integer), `exam_session` (`majus | oktober | februar`), `exam_level` (`kozep | emelt`).
- problem line: `exam_part` (`I. | II. | II/A. | II/B.`), `exam_number` (1–30), `official_points` (integer ≥ 0).
The JSON Schema enforces that `exam_*` source fields are only meaningful together with `kind: "erettsegi"` (documented,
not rejected, to stay lenient towards seeding tools).

The built-in starter bank (SPEC §5.1) is itself expressed as v1 packs embedded in `hm-store` and installed on first launch
through the same import code path — so the seed exercises the importer, the normalizer and the dedup rules on every
fresh install.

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

## Phase 3 implementation notes (2026-11-29)
- **Duplicate policy** (`hm_store::pack::DuplicatePolicy`, mirrored by the IPC `DuplicatePolicy`; optional
  `on_duplicate` on `import_pack` / `import_pack_bytes`, CLI `--on-duplicate skip|update|keep-both`):
  - `skip` (default) = the guarantees above, unchanged (exact re-import skipped, unchanged problems updated, local
    edits kept, content duplicates skipped);
  - `update` = same key + different hash always overwrites, also a locally edited problem (its `origin_hash` is reset);
  - `keep_both` = same key + different hash inserts the pack's version as a new problem with external id
    `<id>~2`, `~3` … (a line warning names it); a content-hash match without key match is inserted too. Exact
    re-imports and already-imported copies (hash match) are still skipped, so repeating an import is idempotent
    under every policy.
- **Preview** (`preview_pack_zip`, IPC `preview_pack { path }` → `PackPreview`): the same code path with
  `ImportOptions { dry_run: true }` — every validation, normalization and dedup decision runs inside the transaction,
  which is then rolled back; no asset file is written. `duplicate_count` = exact/content duplicates + updates of
  unchanged problems + kept local edits.
- **Validation** mirrors `hahnpack-v1.schema.json` with Hungarian reasons: manifest `category`, Addendum A `kind`,
  `exam_session`, `exam_level`, `exam_year` (1990–2100) and `grade_hint` are checked before deserialization (the pack
  is rejected as a whole: *"A feladatcsomag adatlapja hibás: …"*); lines check `exam_part` enum, `exam_number` 1–30,
  `official_points` / `ajanlott_pontszam` non-negative integers and asset `role` (`figure` | `solution_figure`).
- **Progress:** `hm-app` forwards `ImportProgress` from the blocking import through a channel and emits
  `import_progress` events (every 50 lines + final). `import_pack_bytes` writes the decoded upload to a temporary file
  that is removed afterwards. No schema change was needed (no migration `0004`).
