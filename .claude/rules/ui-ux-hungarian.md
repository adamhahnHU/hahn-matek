---
paths:
  - "apps/desktop/src/**"
  - "apps/desktop/index.html"
  - "apps/desktop/e2e/**"
---

# UI/UX & Hungarian copy rules

## Copy (INV-09)
- Every teacher-visible string lives in `apps/desktop/src/lib/i18n/hu.ts`. No literal UI text in components.
- Natural, polite-informal Hungarian as used between colleagues in a staffroom (*"Válassz a bal oldali Feladatbankból!"*).
  Short sentences, verbs first on buttons (*Mentés*, *Nyomtatás*, *Átmásolás a lapra*).
- Never expose: `LaTeX`, `JSON`, `SQLite`, `FTS5`, `OMML`, `Typst`, `HTTP`/status codes, `API`, file paths, stack traces.
  (`API kulcs` may appear only inside the Settings AI wizard.) `hu.test.ts` enforces a jargon blocklist.
- Errors say what happened and what to do next, in Hungarian, without blame.
- Numbers/dates in Hungarian format: decimal comma (`3,5`), `2026. november 28.`, `40 pont`.

## Math (INV-01)
- The teacher never sees or types LaTeX. Math is edited only through MathLive + the Matematikai Eszköztár ribbon
  (ADR-003). Never render a `latex` attribute as text; static display uses MathLive markup.
- Never normalize math in the UI with regex — call the backend normalizer (`hm-math-core`) over IPC.

## Visual craft (SPEC §7, ADR-013)
- Use only design tokens from `src/styles/tokens.css` (Tailwind theme is reset; default palettes do not exist).
- No cream/beige/parchment backgrounds, no purple/indigo, no gradients, no glassmorphism/blur, no glow shadows.
- Radius: `rounded-control` (4 px) or `rounded-card` (6 px). No pill buttons.
- Every button uses `Button.svelte` with a Hungarian `label`; icons (Lucide) are optional and never alone.
- One primary color for forward verbs (*ÁTMÁSOLÁS A LAPRA*, *Nyomtatás / PDF*); amber only for verification warnings;
  red only for destructive actions, always with confirmation.
- Base text 15–16 px, math 18 px; contrast ≥ AA (target AAA for body text). Visible focus outline on every control.
- Total Commander layout: Feladatbank left (archive surface), Szerkesztő right (white A4 sheet on the desk); explicit
  transfer buttons plus drag-and-drop. No modals where in-place expansion works. No dashboards, KPI widgets, hero banners,
  onboarding carousels, or cards nested in cards.
- Lists that can grow (Feladatbank, Beérkezett fotók) are virtualized from the start.
- Verify UI changes with Playwright screenshots at 2560 × 1080 and 1280 × 720 before declaring them done.
