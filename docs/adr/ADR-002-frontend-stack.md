# ADR-002 — Frontend stack: Svelte 5 + Vite + Tailwind v4 (reset theme)

- Status: Accepted
- Date: 2026-11-28
- Spec: §2.2 zone 1, INV-08, INV-09, §7

## Context
The UI hosts a ProseMirror editor (Tiptap), MathLive web components, a virtualized problem list that must stay at
60 fps with 20 000+ rows, and an SVG diagram studio. The target CPU is old; the target user tolerates no glitches.

## Options considered
| Option | Notes |
| --- | --- |
| React 19 + `@tiptap/react` | Largest ecosystem. Tiptap's React bindings have known tearing/portal issues with node views; React's runtime and re-render model cost the most on old CPUs. |
| **Svelte 5 (runes)** | Compiled, fine-grained reactivity, smallest runtime. Tiptap core and MathLive are framework-agnostic (vanilla DOM / web component), so no binding layer is needed. |
| Solid 2 | Similar performance to Svelte; smaller ecosystem for headless a11y primitives. |

## Decision
- **Svelte 5.59** (runes) + **Vite 8** + **TypeScript 6.0.x** as a plain SPA (no SvelteKit: no routing/SSR needed in Tauri).
  TypeScript is pinned to `~6.0` because `svelte-check` and `typescript-eslint` do not yet support TS 7.
- **Tailwind CSS v4** via `@tailwindcss/vite`, with the **default theme reset** (`--color-*: initial`, etc.) and only
  our tokens (ADR-013) defined. Forbidden colors (purple, indigo, beige) and pill radii therefore *do not exist* as
  utilities — the Section 7.2 exclusions become a build-time property, not a review hope.
- **Headless primitives:** `bits-ui` 2.x (Svelte 5 native) for dialogs, tabs, menus, comboboxes (keyboard + a11y).
- **Icons:** `@lucide/svelte`, always rendered next to a Hungarian label (a `<Button icon label>` component makes a
  label mandatory at the type level).
- **Virtual list:** `@tanstack/svelte-virtual` for the Feladatbank list.
- **Fonts:** bundled locally via `@fontsource*` packages (no CDN — INV-04). See ADR-013.
- **i18n:** every user-facing string lives in `src/lib/i18n/hu.ts` (typed dictionary). A unit test scans it for
  forbidden jargon (`LaTeX`, `JSON`, `SQLite`, `HTTP` …). No runtime i18n library: the product is Hungarian-only.
- **Quality:** ESLint 10 + `eslint-plugin-svelte` + `typescript-eslint`, `svelte-check`, Vitest 5.

## Consequences
- Tiptap node views are written as vanilla DOM classes (ADR-003), which also avoids framework re-render churn inside
  the editor.
- Contributors used to default Tailwind palettes will hit "unknown utility" errors — intentional.
