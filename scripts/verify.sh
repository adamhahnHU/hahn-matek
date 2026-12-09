#!/usr/bin/env bash
# Hahn-Matek verification harness (ADR-014).
#   scripts/verify.sh fast   fmt + clippy + cargo test + frontend typecheck/lint/test
#   scripts/verify.sh full   fast + frontend production build + export E2E gates
set -euo pipefail
cd "$(dirname "$0")/.."
mode="${1:-fast}"

step() { printf '\n==> %s\n' "$*"; }

if [ ! -d node_modules ]; then
  step "pnpm install"
  pnpm install --frozen-lockfile
fi

step "cargo fmt --check"
cargo fmt --all -- --check

step "cargo clippy (deny warnings)"
cargo clippy --workspace --all-targets --locked -- -D warnings

step "cargo test"
cargo test --workspace --locked

# ts-rs regenerates the IPC bindings during `cargo test` (ADR-015). In CI they must match the committed files,
# otherwise Rust and TypeScript have drifted.
if [ -n "${CI:-}" ]; then
  step "IPC bindings up to date"
  git diff --exit-code -- apps/desktop/src/lib/bindings
  test -z "$(git ls-files --others --exclude-standard -- apps/desktop/src/lib/bindings)"
  # Demo-mode samples and gallery pictures are written by `cargo test` too (ADR-021 §7).
  step "Diagram demo samples up to date"
  git diff --exit-code -- apps/desktop/src/lib/diagrams/mock/samples.ts apps/desktop/src/lib/diagrams/geometryPresets.ts
  test -z "$(git ls-files --others --exclude-standard -- apps/desktop/src/lib/diagrams/geometryPresets.ts)"
fi

step "frontend typecheck"
pnpm typecheck

step "frontend lint"
pnpm lint

step "frontend unit tests"
pnpm test

if [ "$mode" = "full" ]; then
  step "frontend production build"
  pnpm build

  step "export E2E gates (Typst PDF + .docx OMML)"
  cargo test -p hm-export --test export_gates --locked -- --include-ignored
fi

printf '\nAll %s checks passed.\n' "$mode"
