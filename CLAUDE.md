# Hahn-Matek — Project Instructions

## Source of Truth
- Read `SPEC.md` for all product requirements, Hungarian NAT 2020 math invariants, relational Book Source schema, two-part architecture contracts (Desktop Studio + Telegram Capture Bridge), UI visual exclusions, and verification gates.
- Record every major architectural or library decision in `docs/adr/ADR-NNN-<slug>.md` before writing code that depends on it.

## Non-Negotiable Rules
- Zero raw LaTeX exposed to the teacher in standard UI workflows (`SPEC.md` INV-01).
- All UI copy, tooltips, empty states, and errors MUST be idiomatic Hungarian (`hu-HU`). Never leak developer jargon (`JSON`, `SQLite`, `LaTeX`, `OMML`, `API 500`) into user-facing text.
- Enforce Hungarian math notation (`3{,}5`, `\operatorname{tg}`, `\operatorname{ctg}`, `\cdot`, semicolon coordinates `$P(x; y)$`) through the shared deterministic normalizer—never rely on ad-hoc regex scattered across UI components.
- Never silently accept AI-generated "B Csoport" problems without running the deterministic math sanity verifier.
- Do NOT build the multi-hundred-page textbook PDF OCR/seeding pipeline during core Phases 0-4; implement the relational `sources` registry and `*.hahnpack.zip` Bulk Problem Pack Importer (`SPEC.md` Section 8) so textbook seeding plugs in cleanly later.
- Follow `SPEC.md` Section 7.2 strictly for UI craft (no cream/beige washes, no purple gradients, no pill-button spam, no icon-only mystery buttons).

## Verification Commands
- Everything (what the Stop hook runs): `bash scripts/verify.sh fast` — add `full` for production build + export gates
- Workspace tests: `cargo test --workspace` and `pnpm test` (Vitest, `apps/desktop`)
- Typecheck & lint: `pnpm typecheck` (svelte-check) and `pnpm lint` (ESLint)
- Rust checks: `cargo fmt --all -- --check` and `cargo clippy --workspace --all-targets -- -D warnings`
- Export E2E gate (Typst PDF + `.docx` OMML): `cargo test -p hm-export --test export_gates -- --include-ignored`
- Run the app: `pnpm tauri dev` (needs WebView2 on Windows / webkit2gtk-4.1 on Linux); UI only in a browser: `pnpm dev`
  (real backend: also run `cargo run -p hm-cli -- dev-server`; otherwise the UI falls back to demo data)
- IPC types are generated from Rust into `apps/desktop/src/lib/bindings/` by `cargo test` (ts-rs) — never edit them by hand
- Gate → test map: `docs/adr/ADR-014-verification-harness.md`. Later-phase gates exist as `#[ignore]` placeholders.

## Layout
- `crates/math-core` (normalizer, verifier) · `crates/store` (SQLite, FTS5, packs) · `crates/export` (Typst, OOXML)
  · `crates/diagrams` (SVG) · `crates/capture` (Telegram, inbox, image) · `crates/ai` (router) · `crates/app` (IPC command
  dispatcher, ADR-015) · `crates/cli` (incl. `dev-server` bridge for browser UI work)
- `apps/desktop` (Svelte 5 UI; copy in `src/lib/i18n/hu.ts`, tokens in `src/styles/tokens.css`) · `apps/desktop/src-tauri` (thin shell)
- Deferred work that must not be lost: `docs/plans/BACKLOG.md` (add items there instead of leaving them only in chat)
- Decisions: `docs/adr/` · Pack contract: `docs/schemas/hahnpack-v1.schema.json` · Path-scoped rules: `.claude/rules/`

## Workflow Conventions
- Prefer parallel subagents when working on decoupled modules (e.g., `math-core` normalizer/verifier, Parametric SVG Diagram Studio, Dual-Pane UI, Typst/OMML Exporter, and Telegram Capture Bridge).
- After completing each milestone, spawn a fresh-context Reviewer subagent to audit the diff and UI screenshots directly against `SPEC.md`.