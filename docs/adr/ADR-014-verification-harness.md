# ADR-014 — Verification harness, Stop hook and CI

- Status: Accepted
- Date: 2026-11-28
- Spec: §10

## Decision
Single entry point: `scripts/verify.sh` (bash; works in Git Bash on Windows too).

| Mode | What runs |
| --- | --- |
| `verify.sh fast` | `cargo fmt --check`, `cargo clippy --workspace --all-targets -D warnings`, `cargo test --workspace`, frontend `typecheck` + `lint` + `test` |
| `verify.sh full` | `fast` + frontend production build + export E2E gates (`cargo test -p hm-export --test export_gates`) |

### Gate → test mapping
| SPEC gate | Location |
| --- | --- |
| 1 Hungarian notation | `crates/math-core/tests/notation.rs` |
| 2 FTS5 + source filter | `crates/store/tests/search.rs` (skeleton version already present) |
| 3 Group B sanity | `crates/math-core/tests/verifier.rs` |
| 4 SVG snapshots | `crates/diagrams/tests/snapshots.rs` (`insta`) |
| 5 Typst PDF | `crates/export/tests/export_gates.rs::typst_pdf_gate` |
| 6 `.docx` OMML | `crates/export/tests/export_gates.rs::docx_omml_gate` (+ Pandoc round-trip oracle; Pandoc is installed in the Linux CI job) |
| 7 Telegram → Inbox | `crates/capture/tests/telegram_bridge.rs` (fixture `getUpdates` payloads, mock Vision) |
| 8 Pack round trip | `crates/store/tests/pack_roundtrip.rs` (fixture `.hahnpack.zip`) |
| 7b Image cleanup | `crates/capture/src/enhance.rs` unit tests (background mean, ink preserved, determinism) |
| 7c Legacy Word import | `crates/export/tests/docx_import.rs` (numbering, OMML, Equation 3.0 / MathType MTEF, image fallback, `.doc` without Word) |
| 7d Per-problem variants (Addendum B) | `crates/app/tests/variant.rs`, `crates/ai/tests/pipeline.rs` |
| 7e Composer (Addendum C) | `crates/ai/tests/composer.rs`, `crates/ai/tests/tools.rs`, `crates/app/tests/composer.rs` |
| 9 Zero-error build | `verify.sh full` |
| 10 Visual & spec review | Playwright screenshots of the dev UI (`apps/desktop/e2e/`) + fresh-context reviewer subagent |

Gates for features of later phases existed as `#[ignore]`d placeholders until their phase started. Since Phase 3
(2026-11-30) no placeholder remains: every gate above is a real, passing test.

### Phase 1 fixture requirements (added 2026-11-28)
- The **30-problem NAT 2020 seed bank** must include, across its problems, every case of the ADR-008 *tricky Hungarian
  math matrix*: decimal commas, `tg`/`ctg`, `\overrightarrow{AB}`, `\sqrt[3]{x}`, a `cases` equation system,
  semicolon coordinates/intervals, units/degrees, and at least two problems with inline figures (one parametric SVG, one
  raster). A test (`crates/store/tests/seed_bank.rs`) asserts this coverage, so removing a case from the seed fails CI.
- Gates 5 and 6 export the same seed-derived fixture exam, so the PDF, OMML and Pandoc round-trip checks always exercise
  that matrix.

### Claude Code Stop hook
`.claude/settings.json` registers `scripts/stop-gate.sh` on `Stop`. It runs `verify.sh fast` only when tracked
source files changed since `HEAD`, and blocks the stop (exit 2, failures on stderr) if anything fails. It passes through
when `stop_hook_active` is set to avoid loops.

### CI (`.github/workflows/ci.yml`)
- `linux`: system deps for Tauri, Rust + pnpm caches, `verify.sh full`.
- `windows`: `cargo test --workspace` and `tauri build` (NSIS, per-user) — the only place a real Windows binary is produced.
  From Phase 1 it also runs the export gates, and the PDF byte-identity check compares its fixture PDF with the Linux one.
- Both jobs run on every push to `claude/**` and `main`, and on manual dispatch (`workflow_dispatch`).

## Consequences
"Done" for a phase = all its gates green in `verify.sh full` + reviewer report, not a model's self-assessment.
