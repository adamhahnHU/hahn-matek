# ADR-016 — UI: versions, answer space, print preferences, page-image printing

Status: accepted (2026-11-30, frontend round 2)

## Decisions
- **Versions replace fixed A/B.** The UI addresses versions by position in `WorksheetDoc.groups`; labels (`A változat`…)
  mirror `group_label` and are never stored. One version shows as `Feladatsor`. A generated version keeps
  `generated_from` and its items carry `pair_id`; deleting its source frees it (it becomes an ordinary version).
  `src/lib/editor/contract.ts` is the only place that knows the `ExportVariant` binding shape.
- **Answer space** is resolved per task: task → sheet (`default_answer`) → print preference of the document type.
  `null` means "follow the next level", so changing the preference updates every sheet that did not override it.
  New sheets are created with empty `header_fields` / `null` `default_answer` for the same reason.
- **Print preferences** autosave (600 ms) with a visible `Mentve` state; `state/print-prefs.svelte.ts` owns them.
- **Printing the real document.** The preview shows `render_pages` page images (150 dpi). `Nyomtatás` requests 300 dpi
  pages, mounts a print-only `#hm-print` container of A4 `<img>`s (`@page { size: A4; margin: 0 }`, everything else
  `display: none` in `@media print`), calls `window.print()` and removes the container on `afterprint` (5-minute
  safety timer). No PDF viewer is embedded (it is blocked in WebView2).
- **Fill-in diagrams** are read and written through `diagrams/blanks.ts` (`student_blanks` / `blank_labels`) so the
  forms do not depend on the exact backend field name.
