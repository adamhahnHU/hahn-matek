# Hahn-Matek

Offline-first math problem bank and exam builder for a Hungarian high school teacher:
**Desktop Studio** (Windows, Tauri 2) + **Telegram Capture Bridge** (photos from the phone into the desktop inbox).

- Product spec: [`SPEC.md`](SPEC.md) · Agent instructions: [`CLAUDE.md`](CLAUDE.md)
- Architecture decisions: [`docs/adr/`](docs/adr/README.md)

## Development

Prerequisites: Rust (stable), Node 22 + pnpm 10; on Linux the Tauri system packages
(`libwebkit2gtk-4.1-dev libgtk-3-dev libsoup-3.0-dev librsvg2-dev`).

```bash
pnpm install
pnpm tauri dev            # desktop app
bash scripts/verify.sh    # all fast checks (fmt, clippy, tests, typecheck, lint)
```

Windows installers (NSIS, per-user) are produced by the `windows` CI job.
