---
paths:
  - "crates/**/*.rs"
  - "crates/**/Cargo.toml"
  - "crates/store/migrations/**"
  - "apps/desktop/src-tauri/**"
  - "Cargo.toml"
---

# Rust backend rules

- Domain logic lives in `crates/hm-*` library crates with **no Tauri dependency**. `apps/desktop/src-tauri` only wires
  state and exposes IPC commands (ADR-001). If a command body grows beyond a few lines of glue, move the logic into a crate.
- Errors: `thiserror` enums in libraries, `anyhow` only in binaries (`hm-cli`). IPC errors cross the boundary as stable
  `code`s (`#[serde(tag = "code")]`); Hungarian copy is chosen in the frontend. Never send raw error strings, SQL, paths
  or HTTP status text to the UI.
- No `unwrap`/`expect` in non-test code (clippy `unwrap_used` is on). `unsafe` is forbidden workspace-wide.
- SQLite: only through `hm-store`. Schema changes = new numbered file in `crates/store/migrations/` (never edit an
  applied migration after release). Multi-row writes (pack import, Telegram batch + offset) run in one transaction.
- The app spawns **no external processes** (no Typst/Pandoc binaries, ADR-008; only exception: `.doc` conversion via the teacher's Word COM, ADR-012) and makes network calls only in `hm-ai`
  and `hm-capture`. Everything else must work offline (INV-04).
- Secrets (AI keys, Telegram bot token) go to the OS keyring (`keyring` crate), never to SQLite, logs, or backups.
- Long work (export, image processing, imports) runs off the UI thread (`spawn_blocking` / async) and reports progress events.
- Every SPEC §10 gate has a named test (see ADR-014). New features come with tests in the owning crate; network and
  Telegram are always mocked in tests.
- Before finishing: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`.
