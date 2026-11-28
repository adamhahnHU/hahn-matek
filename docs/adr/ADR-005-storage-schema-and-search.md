# ADR-005 — Storage: SQLite schema, `sources` registry, accent-folding FTS5

- Status: Accepted
- Date: 2026-11-28
- Spec: INV-03, INV-11, §3.3, §5.1, §10.1 gate 2

## Decision
1. **Driver:** `rusqlite` 0.43 with the `bundled` feature (ships its own SQLite with FTS5, identical on Windows and
   Linux; no system SQLite). Chosen over `sqlx` (async, macro/compile-time DB, heavier) because all access is local
   and short; calls run on a blocking thread from Tauri commands.
2. **Connections:** one writer connection (behind a mutex) + small reader pool; `PRAGMA journal_mode=WAL`,
   `synchronous=NORMAL`, `foreign_keys=ON`, `busy_timeout=5000`. The Telegram worker writes through the same writer.
3. **Migrations:** plain SQL files embedded with `include_str!`, applied in order, tracked by `PRAGMA user_version`.
   Schema v1 lives in `crates/store/migrations/0001_init.sql` and is the reference for the tables below.
4. **Tables (v1)**
   - `sources` — book/collection registry exactly as SPEC §3.3 (`id` slug PK, `title`, `short_label`, `category`
     CHECK-constrained to `tankonyv|feladatgyujtemeny|erettsegi|sajat|egyeb`, `authors`, `grade_hint`, `edition_year`,
     `isbn`, timestamps).
   - `problems` — `id INTEGER PRIMARY KEY` (the visible `#1042`) + `uuid TEXT UNIQUE` (UUIDv7, used by packs/backups);
     all §3.3 metadata with CHECK constraints (`evfolyam 9..12`, `nehezseg 1..5`, enums); `source_id` FK
     (`ON DELETE SET NULL`), `source_ref`, `chapter_hint`, `external_id` (pack identity, `UNIQUE(source_id, external_id)`),
     `content_doc` / `solution_doc` (Tiptap JSON), `plain_text` (math rendered to readable text), `diagrams` (JSON array of
     descriptors referencing `assets`), `content_hash` (indexed), `origin_hash` (hash at import time, to detect local edits).
   - `tags`, `problem_tags` — custom labels (`cimkek`) as a relation, so tag filters are indexed.
   - `assets` — `id`, `sha256 UNIQUE`, `rel_path` under `assets/`, `mime`, `width`, `height`, `kind`.
   - `worksheets` — drafts and past tests: title, type (`temazaro|gyakorlo`), header flags, layout toggles, and `doc`
     (JSON with `groups.A`, `groups.B`, `solutions`; items keep a snapshot of problem content + `origin_problem_id`).
   - `inbox_jobs` — the Capture Inbox contract (ADR-010), `idempotency_key UNIQUE`.
   - `settings` — key/value (includes `telegram.last_update_id`, never secrets; secrets go to the OS keyring, ADR-009).
   - `problems_fts` — FTS5 external-content table over `plain_text`, `temakor_al`, `chapter_hint`, `source_ref`,
     source title and tags, kept in sync by triggers.
5. **Accent-insensitive search:** tokenizer `unicode61 remove_diacritics 2`. Mode 2 also folds characters with
   multiple/rare diacritics — critical for Hungarian `ő`/`ű` (double acute), which mode 1 mishandles. Queries are
   tokenized and prefix-matched (`terfog*`) and combined with SQL filters (grade, level, branch, difficulty,
   `source_id`, tags) in one statement. The Phase 0 skeleton already contains a test proving
   `diszkriminans → diszkrimináns`, `szogfuggveny → szögfüggvény`, `terfogat → térfogat`, `gyok → gyök`, `ötödik ← otodik`
   with a `source_id` filter.
6. **Copy semantics (confirmed by the product owner, 2026-11-28):** "ÁTMÁSOLÁS A LAPRA" copies a snapshot into the worksheet (Total Commander *copy*); editing on the
   sheet does not change the bank unless the teacher chooses *"Változtatás mentése a bankba is"*.
7. **Backup:** zip of a `VACUUM INTO` snapshot + `assets/` (consistent while the app runs).

## Addendum A — Érettségi as a first-class source kind (migration `0002_erettsegi.sql`, 2026-11-28)
Backward-compatible additions (new numbered migration; `0001` untouched):
- `sources.kind TEXT NOT NULL DEFAULT 'own' CHECK (kind IN ('textbook','erettsegi','own','worksheet'))` — the coarse
  scope used by the Feladatbank scope switcher. Backfilled from `category`: `tankonyv|feladatgyujtemeny → textbook`,
  `erettsegi → erettsegi`, `sajat|egyeb → own`. `category` (SPEC §3.3) stays as the finer, teacher-facing label.
- `sources.exam_year INTEGER NULL CHECK (exam_year BETWEEN 1990 AND 2100)`,
  `sources.exam_session TEXT NULL CHECK (exam_session IN ('majus','oktober','februar'))`,
  `sources.exam_level TEXT NULL CHECK (exam_level IN ('kozep','emelt'))`. One Érettségi source = one exam paper
  (e.g. `erettsegi-2011-majus-kozep`), which makes "a single specific paper selected" a plain `source_id` filter.
- `problems.exam_part TEXT NULL CHECK (exam_part IN ('I.','II.','II/A.','II/B.'))`, `problems.exam_number INTEGER NULL
  CHECK (exam_number BETWEEN 1 AND 30)`, `problems.official_points INTEGER NULL CHECK (official_points >= 0)`.
- Indexes: `problems(source_id, exam_number)` (canonical paper order) and
  `sources(kind, exam_year, exam_session, exam_level)` (instant Év / Időszak / Szint filtering).
- Ordering rules in `Store::search`: one Érettségi paper selected → `exam_number ASC` (the UI draws `I. rész` /
  `II/A. rész` / `II/B. rész` dividers on `exam_part` changes); Érettségi scope without a single paper →
  `exam_year DESC, session (május, október, február), exam_level, exam_number`; otherwise relevance (FTS rank) when a
  keyword is given, else newest first.
- The scope switcher maps to `kind`: *Minden feladat* = no filter, *Tankönyvek & Saját* = `kind <> 'erettsegi'` (problems
  without a source included), *Érettségi* = `kind = 'erettsegi'`.

## Consequences
- 20 000+ problems: FTS5 queries are well below the 50 ms budget; a benchmark test with 20k synthetic rows is part of
  Phase 1 gate 2.
- Schema changes after first release require a new numbered migration — never edit `0001` after release.
