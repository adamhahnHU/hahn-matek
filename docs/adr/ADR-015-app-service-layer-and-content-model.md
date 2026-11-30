# ADR-015 — Application service layer, dev bridge, and the content document model

- Status: Accepted
- Date: 2026-11-28
- Spec: §4, §5.2–5.4, INV-01, INV-02, INV-04, ADR-001 (thin shell), ADR-014 gate 10

## Context
Phases 1–2 add ~30 IPC commands (bank, sources, worksheets, diagrams, export, AI). Three needs pull in the same
direction:
1. ADR-001 wants the Tauri crate to stay a thin shell with no logic.
2. Gate 10 needs screenshots of the *real* UI with the *real* seed bank; Playwright drives Chromium, not the
   WebKitGTK/WebView2 webview inside Tauri.
3. Many problem/sheet structures (Tiptap documents, figures, worksheets) are shared by the store, the exporters,
   the AI pipelines and the UI and must never drift.

## Decision
### 1. `crates/app` (`hm-app`) — one dispatcher for every command
`AppService::call(command: &str, args: serde_json::Value) -> Result<Value, CommandError>` owns the whole command table
(documented in `crates/app/src/lib.rs`). It holds the store, the data/asset directories, the AI router and settings.
- **Tauri** registers exactly one command, `call { cmd, args }`, forwarding to the dispatcher (plus native-only glue:
  save dialogs, event emission). The shell stays a few dozen lines.
- **Dev bridge:** `hahn-matek-cli dev-server [--db <path>] [--port 1430]` serves `POST /call` on **127.0.0.1 only**
  (`tiny_http`), with the same dispatcher. Vite proxies `/__hm` to it, so `pnpm dev` in a normal browser runs against the
  real backend. It is a developer tool; it is never started by the desktop app and never binds a non-loopback address.
- **Mock:** when neither Tauri nor the bridge is reachable, the frontend falls back to an in-memory mock (`api/mock.ts`)
  and shows a "Bemutató mód" notice — `pnpm dev` alone never shows a dead UI.
- Errors cross as `CommandError` (`#[serde(tag = "code")]`); Hungarian copy lives in `hu.ts` (`errors.*`).

### 2. Generated TypeScript bindings
All IPC types derive `ts_rs::TS` and are written to `apps/desktop/src/lib/bindings/` by `cargo test`
(`TS_RS_EXPORT_DIR` in `.cargo/config.toml`). The bindings are committed; `verify.sh` fails if `cargo test` leaves them
modified (`git diff --exit-code apps/desktop/src/lib/bindings`), so Rust and TS cannot drift.

### 3. Content document model (Tiptap JSON) and figures
- `content_doc` / `solution_doc` are Tiptap/ProseMirror JSON with a fixed vocabulary: `doc`, `paragraph`, `text`
  (marks `bold`/`italic`/`underline`), `hardBreak`, `mathInline{latex}`, `mathDisplay{latex}`,
  `orderedList{start, type: "a" | "1"}` (`a` = Hungarian sub-parts *a)*, *b)*), `bulletList`, `listItem`,
  `figure{ref, widthMm?}`.
- `hm_math_core::doc` owns parsing (typed `Block`/`Inline` view for exporters), Markdown-math ⇄ document conversion
  (packs, seed, AI output), math normalization of whole documents, plain-text extraction (FTS) and figure references.
- Figures (`problems.diagrams`, `SheetItem.diagrams`) are `Figure::Parametric { id, spec: DiagramSpec, width_mm }` or
  `Figure::Asset { id, path, mime, alt_hu, width_mm }` (path relative to `assets/`); documents reference them by id.
  Parametric specs are re-editable; the SVG is always re-rendered from the spec (never stored stale).
- Worksheets store a `WorksheetDoc` (layout toggles, versions `groups` — see the 2026-11-30 note below —, sheet items as snapshots with
  `origin_problem_id`, B items with `pair_id` and `verification`).

### 4. Starter bank = built-in packs
The 30-problem NAT 2020 seed (incl. 8 Érettségi problems from two papers) is stored as v1 Problem Pack lines
(`crates/store/seed/`) and installed on first launch through the pack importer (ADR-006), with one bundled raster figure
copied into `assets/seed/`.

### 5. Tauri plugins
`tauri-plugin-dialog` (native save dialog for PDF/.docx) is pinned with `default-features = false, features =
["xdg-portal"]`: its default `gtk3` feature pulls a gtk-sys version that conflicts with Tauri's on Linux. Windows is
unaffected (native dialogs). Capabilities grant only `dialog:default` + `dialog:allow-save`.

## Consequences
- Every command is testable with plain `cargo test -p hm-app` (no webview).
- The Tauri crate cannot accumulate logic: it has nothing to call but `AppService`.
- Adding a command = one match arm in `hm-app` + one wrapper in `apps/desktop/src/lib/api/commands.ts`.

## 2026-11-30: versions instead of fixed A/B groups; print preferences
### Versions (csoportok)
- `WorksheetDoc.groups: Vec<SheetGroup>` is the **only** source of truth for a sheet's tasks; `group_a` / `group_b`
  were removed from the struct (and the TS bindings). A new sheet has one empty, unlabelled version. Labels are never
  stored: `group_label(index, count)` gives `None` for a single version and `A`, `B`, `C`, … by position otherwise, so
  deleting or reordering versions relabels them automatically. A version is blank (teacher adds problems) or generated
  from another one (`generated_from` = source version id; items carry `pair_id`).
- **Legacy migration on load** (custom `Deserialize` of `WorksheetDoc`, so it applies to the store, the IPC layer and
  old drafts alike): `group_a` → version 1 (`legacy-group-a`), non-empty `group_b` → version 2 with
  `generated_from = legacy-group-a`; a changed `HeaderFlags` set becomes an explicit `header_fields` list; the old
  `layout.answer_lines` switch becomes `default_answer = Lines { count: 4 }` (or `None` when it was off), so old
  sheets print as before. Saving writes only the new shape.
- `ExportVariant` is now `{ group: u32 /* version index */, solutions: bool }`. The `Csoport` header field and the
  `_A` file-name suffix appear only with ≥ 2 versions. `generate_group_b` keeps its name and result type
  (`GroupBResult`, items with `pair_id`); `generate_group` is a version-neutral alias. The UI appends the returned items
  as a new version. `WorksheetSummary` gained `group_count` (additive); `has_group_b` means "≥ 2 versions".

### Print preferences
- `PrintPrefs` (per doc type: header fields + order, default answer space, two columns; global: task number style,
  points placement, source label on student sheets, font size, school/teacher name, working time, page numbers) is
  stored as JSON in `settings` under `print.prefs` (`get_print_prefs` / `save_print_prefs`, defaults =
  `PrintPrefs::default()`; saving clamps the font size to 10–13 pt, trims names and drops duplicate header fields).
- Every export (`export_pdf`, `export_docx`, `render_pages`) reads the preferences from the store. A sheet's own
  `header_fields` (when non-empty) and `default_answer` override the doc type's defaults; `two_columns` is on when the
  sheet or the doc type's preference asks for it.
- Commands live in `crates/app/src/cmd_print.rs` (one module per workstream, like `cmd_variant.rs`).
