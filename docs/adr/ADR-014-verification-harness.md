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
| 6 `.docx` OMML | `crates/export/tests/export_gates.rs::docx_omml_gate` (+ Pandoc oracle when `pandoc` is on PATH) |
| 7 Telegram → Inbox | `crates/capture/tests/telegram_bridge.rs` (fixture `getUpdates` payloads, mock Vision) |
| 8 Pack round trip | `crates/store/tests/pack_roundtrip.rs` (fixture `.hahnpack.zip`) |
| 9 Zero-error build | `verify.sh full` |
| 10 Visual & spec review | Playwright screenshots of the dev UI (`apps/desktop/e2e/`) + fresh-context reviewer subagent |

Gates for features of later phases exist as `#[ignore]`d placeholders until their phase starts, so the map is visible
from day one and nobody "forgets" a gate.

### Claude Code Stop hook
`.claude/settings.json` registers `scripts/stop-gate.sh` on `Stop`. It runs `verify.sh fast` only when tracked
source files changed since `HEAD`, and blocks the stop (exit 2, failures on stderr) if anything fails. It passes through
when `stop_hook_active` is set to avoid loops.

### CI (`.github/workflows/ci.yml`)
- `linux`: system deps for Tauri, Rust + pnpm caches, `verify.sh full`.
- `windows`: `cargo test --workspace` and `tauri build` (NSIS, per-user) — the only place a real Windows binary is produced.

## Consequences
"Done" for a phase = all its gates green in `verify.sh full` + reviewer report, not a model's self-assessment.
