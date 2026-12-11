# ADR-024 — Érettségi paper identity, source codes, duplicate detection and merge

Status: Accepted (2026-12-08). Extends ADR-005 Addendum A (érettségi sources), ADR-006 (pack identity and duplicate
rules) and ADR-020 (official scoring guide import). Track B.1–B.3 of the expansion plan.

## Context

1. **Paper identity collides.** One érettségi source is one paper, keyed `erettsegi-YYYY-session-level`
   (`hm-app::erettsegi::source_id`). But a session can have several papers: May 2005 had three középszint papers
   (10th, 28th, 29th), every year has a foreign-language (*idegen nyelvű*, "id") paper, some years a *pótló* paper,
   and there are sample papers (*minta* 1–3). They all map to the same key today.
2. **The teacher's source codes are lost.** His sheets label problems `N/CODE/k` (`4/0610/13.`, `15/101019/16.`,
   `2/04M1/7.`) where CODE names a paper. The importer does not recognize the pattern; in some files this even hides
   problem starts (13 problems lost in *Sorozatok*).
3. **Duplicates are only exact.** Today a duplicate is the same `(source_id, external_id)` (ADR-006) or the same
   `content_hash`. His retyped copy of an official problem is never matched. The teacher's requirement: **when two
   versions of a problem meet, the fuller one — the one with the official solution — is kept, and nothing is lost.**

## Decision

### 1. Paper identity (migration 0005)
- `sources` gains `exam_variant TEXT NULL CHECK (exam_variant IN ('fo','id','potlo','minta'))`, `exam_date TEXT NULL`
  (ISO day) and `exam_variant_no INTEGER NULL` (minta 1/2/3, or the order of same-day papers).
- Slugs: the **main** paper of a session keeps `erettsegi-YYYY-session-level` (every existing source and pack stays
  valid). Other papers get a suffix: `-id`, `-potlo`, `-minta1`, and for extra same-session papers the day
  `-0528`. `source_id` gains this rule with tests; ADR-020 packs already written are unchanged.
- A bundled, read-only **paper registry** `crates/store/data/erettsegi_papers.json` lists every középszint and
  emelt paper 2005–2026: date, session, level, variant, number of problems, part boundaries. It resolves codes,
  feeds dropdowns and shows "Ez a feladatlap még nincs a bankban". It is data, versioned with the app.

### 2. Source-code grammar (`hm-store::exam_ref`, pure)
`parse_exam_ref(&str) -> Option<ExamRef>` on a label prefix `N/CODE/k` with the spacing and typo variants seen in
the corpus (`4/33/1310/ 8.)`, `15/101019/16.`, missing trailing dot, `)` instead of `.`).

| CODE | Meaning |
|---|---|
| `YYMMDD` | that day → one paper (e.g. `050528`) |
| `YYMM` | year + month → the main paper of the session (`0610`, `1505`) |
| `YYMn`, `YYM<n>` | sample paper n (`04M1`, `17M3`) |
| `YYM` | ambiguous: May main paper or a sample → several candidates |

`ExamRef { candidates: Vec<(paper_key, confidence)>, number: u8, sub_part: Option<char>, raw: String }`. Resolution
uses the registry; a code that matches nothing keeps `raw` and no candidates. The importer treats a coded label as a
problem start, strips the code from the visible label and stores `raw` as `source_ref`, the number as
`exam_number`, and the `ExamRef` on the staged problem (`StagedProblem.exam_ref`, optional). **Ambiguity is never
resolved silently**: more than one candidate means the teacher confirms in the import review.

### 3. Finding duplicates — one function, three signals
`find_duplicates(candidate) -> Vec<DuplicateMatch { problem_id, signal, reasons }>` in `hm-store`, used by Word import
staging, pack import, the ADR-020 érettségi import and a manual "Duplikátumok keresése" action.

1. **Exam key**: same resolved paper + `exam_number` (+ sub-part). Strongest signal.
2. **Content hash** (exists): identical after normalization.
3. **Near match**: token shingles (k = 3, after `hm-math-core` plain-text normalization) with Jaccard ≥ 0.8 **and**
   an equal multiset of numbers in the statement. Candidates come from FTS5 (top 50 by rank), so the check stays
   fast on 10 000+ problems. Numbers are compared after Hungarian number normalization (`3,5` = `3{,}5` = `3.5`).

### 4. Completeness — which version is kept
A deterministic ordering, compared field by field (first difference wins), shown to the teacher as **reasons**, never
as a score:

1. has an official scoring guide (ADR-020 `scoring_guide`);
2. solution origin is official (`solution_origin = official`);
3. has any solution (`solution_doc`);
4. more sub-parts (his copy often contains only *c)*);
5. more parametric figures, then more figures of any kind;
6. has official points;
7. longer statement (plain-text length);
8. tie: the older problem (lower id) is kept.

### 5. Merge semantics: never lose data, always reversible
- The fuller problem stays **canonical**. From the other it absorbs (as a suggestion the teacher can untick): tags,
  `chapter_hint`, topic links (ADR-025), teacher notes, figures the canonical one lacks.
- The other problem is **not deleted**: new nullable column `problems.merged_into INTEGER REFERENCES problems(id)`.
  Merged problems are hidden from the bank list, search and composer; the canonical problem shows them under
  "Összevont változatok" with a "Szétválasztás" action (undo = clear `merged_into` and remove absorbed items that
  came only from the merge; the absorbed set is recorded in `problem_merges(canonical_id, merged_id, absorbed_json,
  merged_at)`).
- Worksheets are unaffected: sheet items are snapshots with `origin_problem_id`; "Megnyitás a bankban" follows
  `merged_into` to the canonical problem.
- **Subset**: when the other version is a sub-part of the canonical one (his *c)* vs. the official *a)–c)*), the
  merge records `subset_part` so that adding the canonical problem to a sheet can offer "Csak a c) rész"
  (sub-part selection on the sheet item, reusing ADR-019 part indexing).
- **Automatic merge only when exam key and content hash both match.** Every other match goes to a review list with
  a side-by-side comparison (statement, solution, figures, points, the reasons from §4) and three actions:
  *Összevonás (a teljesebb marad)* · *Mindkettő marad* · *Nem ugyanaz*. "Nem ugyanaz" is stored in
  `duplicate_dismissals(a_id, b_id)` and never asked again.
- **Both directions**: importing the official paper after his sheets merges his copies into the official problems;
  importing his sheets later flags the staged copies with "Ez már megvan a bankban hivatalos megoldással — a
  teljesebbet tartjuk meg".
- Pack import keeps the ADR-006 policies (`Skip` / `Update` / `KeepBoth`); near matches found during a pack import
  go to the same review list instead of being decided by the policy.

### 6. Migration 0005 safety
0005 only adds columns and tables. Before it runs, the store copies the database file to `hahn-matek.db.bak-v4`
(no pre-migration backup existed before) and keeps it until the next successful start. A test opens a v4 database
copy and checks that all data is still readable after 0005.

## Options considered

| Option | For | Against |
|---|---|---|
| **Signals + completeness order + reversible soft merge** (chosen) | nothing is lost; teacher stays in control; official version wins | more UI (review list) |
| Delete the poorer duplicate | simple | irreversible; loses his notes and tags |
| Fuzzy text similarity only | finds more | maths problems differing only in numbers are different problems; false merges |
| Keep everything, only show a "hasonló" badge | no risk | the bank fills with copies; the teacher asked for the fuller one to be kept |

## Consequences
- Every érettségi paper, including id/pótló/minta papers, has its own source; old slugs keep working.
- The teacher's coded labels become exact links to official problems, which is what makes automatic merges safe.
- Merged problems remain in the database; storage grows slightly, and undo is always possible.

## Notes (implementation)

- **Sample paper slugs** have no session segment: `erettsegi-YYYY-level-mintaN` (`erettsegi-2017-kozep-minta3`).
  Extra same-session main papers without a known day fall back to `-N` instead of `-MMDD`.
- **Registry contents** (`crates/store/data/erettsegi_papers.json`): every May and October paper of both levels
  2005–2026, the May idegen nyelvű papers, the February 2006 középszint paper, the three May 2005 középszint papers,
  and the samples seen in the teacher's corpus (2004/1–2, 2017/1–3, 2024/1). Days are recorded only where the
  corpus confirms them (2005–2010 középszint); problem counts are omitted from 2024 on. A code naming a paper the
  registry lacks (e.g. an October id paper) still yields a candidate, marked `listed: false`.
- **Level** is not part of the teacher's codes. `resolve` takes a level hint (file name / sheet title); without one,
  középszint is preferred (weight 100) over emelt (25), and emelt is dropped for problem numbers above its 9.
- **Backup**: `Store::open` writes `<file>.bak-v<old>` with `VACUUM INTO` before migrating (consistent under WAL)
  and removes old backups at the next start that finds the database current.
- §3–5 (2026-12-09): `hm_store::dedup` implements the three signals, the completeness order (`FullerReason`, the
  first differing field) and merge/split/dismiss. Statement length counts letters and digits only, so punctuation
  never decides which version stays. A problem with merged variants cannot itself be merged (split first), so every
  merge stays exactly reversible. Absorbed figures are appended to the canonical statement as figure nodes (an
  unreferenced figure would never print) and removed again on split. The Word import checks each staged problem and
  merges it on save only on a certain match (exam key + content hash); a cited sub-part is recorded as
  `subset_part` when the official problem stays.
- Review fixes (2026-12-09):
  - Merging a problem that has variants moves them to the new canonical problem. Their absorbed records are emptied,
    because what they added stays on the merged problem. This way the teacher's copies, once merged with each other,
    can still be merged into the official problem.
  - A split removes an absorbed figure only while it is identical to the variant's copy, and finds its figure node at
    any depth.
  - `exam_paper: ""` unlinks a paper on update; omitting it keeps the link.
  - A pack (including the official érettségi paper) whose problem is fuller than a content-identical bank problem is
    inserted, and the old copy is merged into it. Before this, the official problem was skipped as a duplicate.
  - The Word import repeats the duplicate check on the saved problem before an automatic merge, so an edit made
    during review is never merged on the strength of the old text.
  - Deliberately deferred:
    - the cited sub-part is not part of the stored exam key (it is kept in `source_ref`, and the review shows both
      versions);
    - near matches found during a pack import are not queued separately; the whole-bank "Duplikátumok" search finds
      them;
    - "Megnyitás a bankban" does not exist yet; when it is built, it follows `Problem.merged_into`;
    - the whole-bank search runs as one command; on very large banks it should report progress.
