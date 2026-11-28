#!/usr/bin/env bash
# Claude Code Stop hook (ADR-014): block finishing a turn while the fast gate is red.
# Runs only when tracked source files changed; passes through on re-entry to avoid loops.
set -uo pipefail
input="$(cat)"
if printf '%s' "$input" | grep -q '"stop_hook_active"[[:space:]]*:[[:space:]]*true'; then
  exit 0
fi

cd "${CLAUDE_PROJECT_DIR:-$(dirname "$0")/..}" || exit 0

changed="$(git status --porcelain -- crates apps Cargo.toml Cargo.lock package.json pnpm-lock.yaml 2>/dev/null)"
[ -z "$changed" ] && exit 0

log="$(mktemp)"
if bash scripts/verify.sh fast >"$log" 2>&1; then
  rm -f "$log"
  exit 0
fi

{
  echo "Verification gate failed (scripts/verify.sh fast). Fix these before finishing:"
  tail -n 60 "$log"
} >&2
rm -f "$log"
exit 2
