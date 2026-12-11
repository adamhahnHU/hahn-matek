# Re-capturing the UX audit screenshots

1. `pnpm install`, then `cargo build -p hm-cli`.
2. Start the UI: `cd apps/desktop && pnpm dev` (port 1420).
3. Start a fresh backend before each editor script: `reset.sh` wipes a throw-away data dir and restarts
   `hahn-matek-cli dev-server` on port 1430. Edit the data-dir path at the top first.
4. Run any script with `node <script>.cjs`. Playwright must be resolvable (`require('playwright')`). Output goes to
   `docs/ux-audit/img/` (the `OUT` constant in `lib.cjs`; adjust it to your checkout).

Scripts: `studio*.cjs`, `shape.cjs`, `tree.cjs` (Figure Studio); `ed1`–`ed4b.cjs` (editing, figures, answer spaces);
`misc*.cjs` (bank, dialogs, settings). `tree.cjs` needs the tree crash fixed, or the local workaround described in
README §10.

`build-pdf.cjs` turns `README.md` plus every image into `hahn-matek-ux-audit.pdf` (A4 landscape; needs `marked` and `playwright`).
