# ADR-007 — Group B mathematical sanity verification: pure-Rust structured verifier

- Status: Accepted
- Date: 2026-11-28
- Spec: INV-06, §5.6 Pipeline A, §10.1 gate 3, §2.2 zone 3

## Options considered
| Option | Verdict |
| --- | --- |
| Bundled Python + SymPy sidecar (PyInstaller) | 60–150 MB extra, 1–3 s cold start on an old CPU, antivirus false positives on frozen Python executables, second runtime to patch. Rejected. |
| WASM CAS in the webview (e.g. Cortex Compute Engine) | Good for display-side evaluation, but the gate must run in the backend pipeline and in `cargo test`; JS CAS results are not authoritative enough for "never ship broken problems". Rejected as authority. |
| Full Rust CAS crate | The serious option (Symbolica) has a restrictive licence; small crates are immature. Rejected. |
| **Structured verification in Rust (chosen)** | High-school exam problems belong to a small set of *families*. Verifying a family's invariants with exact arithmetic is simpler and stronger than general symbolic solving. |

## Decision
1. Tier 2 must return **structured JSON** for every mutated problem (enforced via provider structured-output modes):
   `{ family, params, invariants_from_a, statement_markdown_math, claimed_solution, diagram_params? }`.
   The family and invariants come from stage 1 (*Structural Didactic Analysis*) of Group A.
2. `hm-math-core::verify` recomputes everything locally — **no LLM self-trust**:
   - exact arithmetic with `num-rational`/`num-bigint` (`BigRational`), `f64` only for transcendental sanity bounds;
   - expression evaluation over the ADR-004 AST (substitute claimed solutions, check denominators ≠ 0, log arguments > 0,
     log bases > 0 and ≠ 1, even-root radicands ≥ 0, `|sin|, |cos| ≤ 1`);
   - family verifiers (v1): `linear_eq`, `quadratic_eq` (discriminant, perfect-square/rational-root parity with A,
     integer-root invariant), `rational_eq`, `sqrt_eq` (extraneous-root check), `abs_eq`, `exp_eq`, `log_eq`,
     `linear_system_2x2`, `inequality_linear/quadratic`, `arithmetic_seq`, `geometric_seq`, `compound_interest`,
     `triangle` (strict triangle inequality, angle sum = 180°, positive area, sine/cosine-rule consistency, special-angle
     invariant), `right_triangle`, `solid` (positive dimensions/volume/surface), `word_integer` (discrete quantities are
     positive integers), `probability_classic` (0 ≤ p ≤ 1, favourable ≤ total), `statistics_dataset`,
     `generic` (substitution-only check of the claimed solution);
   - Hungarian notation lint on the B statement (ADR-004).
3. Output: `Verdict::Pass` or `Verdict::Fail { reasons: Vec<FailReason> }` where each reason has a machine code and a
   precise English sentence fed back to Tier 2 (max 3 attempts) plus a Hungarian sentence for the amber
   *"Kézi ellenőrzés javasolt"* badge.
4. **Difficulty parity:** per-problem difficulty (A's `nehezseg`, plus structural metrics: step count, root type,
   magnitude of numbers) compared sheet-wide → *"A és B csoport nehézsége kiegyensúlyozott"* or a specific warning.
5. Families not recognized → `generic` + mandatory amber badge (never silently green).

## Forward note — Phase 3 (Addendum B, 2026-11-28)
The verifier is invoked from a single composable entry point in `hm-ai`:
`mutate_single_problem(problem, mode: MutationMode)` with `MutationMode::NumbersOnly` (*„Számok cseréje”*) and
`MutationMode::StoryAndNumbers` (*„Új szöveges keret”*). Both modes run exactly the same deterministic gate described
above; `StoryAndNumbers` additionally requires the family/invariants of the original to be preserved (same family code,
same invariants), so a new story can never smuggle in a different mathematical model. Phase 2's whole-sheet B Csoport
generation is just `NumbersOnly` applied to every problem on the sheet; the per-card *„Másik változat”* UI and
`StoryAndNumbers` are Phase 3 work.

## Phase 3–4 implementation notes (2026-11-29)
- `StoryAndNumbers` uses its own stage-2 prompt prefix (new everyday Hungarian story and first names, same family,
  invariants, difficulty and sub-part order); both modes run the identical verifier gate and `MAX_ATTEMPTS` (3).
- **Family lock:** stage 2's `family` is no longer a schema enum. A variant whose `family` differs from stage 1's is a
  retryable `Fail` (`family_changed`, English detail fed back, Hungarian reason on the amber badge) — also when the
  verifier would have said `Unverifiable`. Repeated changes end as `ManualCheck`, never green.
- Raster figures: the variant is always `ManualCheck` with the Addendum B.2 copy „Az ábra nem frissült automatikusan —
  ellenőrizze a számokat!” (`VariantResult.static_figure_warning`); parametric figures are replaced in lockstep by
  id, otherwise kept with the same copy (`diagrams_updated = false`).
- `mutate_item` returns the same sheet item (id, origin, pair, points, metadata) with new content; the bank record is
  untouched. `save_item_to_bank` always inserts a new problem (tipus from the origin, else `gyakorlo`; optional
  source must be of kind `own`).

## Consequences
- Gate 3 is plain `cargo test -p hm-math-core`: rejects `a=2,b=3,c=9`, `x=2` in `1/(x-2)`, non-integer root when the
  integer-root invariant is active, negative person counts; accepts valid variants.
- Adding a problem family = adding a verifier + tests; the router's prompt lists the available family names.

## Note 2026-11-30: superseded parts (ADR-017)
The two-stage analysis + mutation flow is replaced by one structured call per attempt (ADR-017). `generic` problems
are no longer always amber: they are verified when every final answer is recomputed by a true numeric check
(`hm_math_core::verify::checks`, `verify_variant`); missing evidence still ends amber, never green. The family lock,
`MAX_ATTEMPTS` = 3, the raster-figure rule and the Hungarian reason copy are unchanged.
