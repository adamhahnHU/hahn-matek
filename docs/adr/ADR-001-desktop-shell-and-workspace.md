# ADR-001 — Desktop shell (Tauri 2) and workspace layout

- Status: Accepted
- Date: 2026-11-28
- Spec: INV-03, INV-04, INV-08, §4, §9 Phase 0

## Context
Part 1 must start quickly and stay lean on an older Windows laptop, work fully offline, and own all
domain logic (normalizer, verifier, exporters, Telegram polling) in one process. Part 2 (Telegram bridge)
is not a separate deployable: it is a background worker inside Part 1 talking to Telegram's servers.

## Decision
1. **Shell:** Tauri **2.13** (WebView2 on Windows). Plugins limited to what we need:
   `single-instance` (also prevents two `getUpdates` consumers → Telegram 409), `dialog`,
   `notification` (Phase 3). No `shell` plugin — no external processes are spawned (see ADR-008); sole exception: converting old `.doc` files through the teacher's own Word via COM (ADR-012).
2. **Windows packaging:** NSIS, **per-user install** (no admin rights), `webviewInstallMode: embedBootstrapper`
   so installation works offline. Builds run on a `windows-latest` CI runner (ADR-014).
3. **Data dir:** `%APPDATA%\HahnMatek\` resolved via `app.path().data_dir().join("HahnMatek")` — *not*
   `app_data_dir()`, which would use the bundle identifier (`hu.hahnmatek.studio`) as folder name and break the
   path promised in SPEC §5.1.
4. **One Rust source of truth.** All domain logic lives in plain Rust library crates with no Tauri dependency,
   so it is unit-testable on any OS and reusable by the headless CLI:

```
Cargo.toml                 workspace (resolver 3, edition 2024)
crates/
  math-core/   hm-math-core   LaTeX-subset AST, Hungarian normalizer & linter, emitters, Group B verifier
  store/       hm-store       SQLite schema/migrations, FTS5 search, sources registry, pack importer
  diagrams/    hm-diagrams    parametric SVG builders (Phase 2)
  export/      hm-export      embedded Typst PDF + native OOXML/OMML .docx (Phase 1)
  capture/     hm-capture     Telegram long-polling, inbox ingestion, image preprocessing (Phase 3)
  ai/          hm-ai          provider-agnostic dual-tier router (Phase 2)
  cli/         hm-cli         headless `hahn-matek-cli` (pack import for the seeding workstream, diagnostics)
apps/desktop/               Svelte 5 frontend (Vite)
apps/desktop/src-tauri/     hahn-matek-desktop: thin Tauri crate = IPC commands + wiring only
docs/adr/, docs/schemas/    decisions and machine-readable contracts (pack JSON Schema)
```
5. **The frontend never re-implements math rules.** Normalization/linting is called over Tauri IPC
   (local, sub-millisecond). A WASM build of `math-core` is possible later but is not planned.
6. **IPC types:** Rust structs are the source; TypeScript types are generated with `ts-rs` into
   `apps/desktop/src/lib/bindings/` (Phase 1). `tauri-specta` was rejected: still pre-1.0 for Tauri 2.

## Trade-offs
- Tauri vs Electron: WebView2 is shared with the OS (Evergreen), so install size is ~10 MB instead of ~150 MB and
  idle RAM is typically half. Cost: rendering differences between WebView2 versions — mitigated by targeting only
  Chromium (WebView2) features and testing on Windows CI.
- Pure-Rust domain crates add a crate boundary, but make every Section 10 gate runnable with `cargo test` on Linux CI.

## Consequences
- The Tauri crate must stay thin; any logic that grows there is a review finding.
- Linux dev builds need `libwebkit2gtk-4.1-dev` etc. (installed by the CI workflow).
