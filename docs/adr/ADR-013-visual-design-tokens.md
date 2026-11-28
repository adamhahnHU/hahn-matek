# ADR-013 — Visual design system tokens ("Crisp Paper & Ink")

- Status: Accepted
- Date: 2026-11-28
- Spec: §7.1, §7.2, INV-09, INV-10, §2.2 zone 7

## Principles
Two surfaces, one accent. The **archive** (Feladatbank) is a cool, quiet slate-paper surface; the **active sheet** is a
pure white A4 page lifted slightly off a neutral desk. One deep slate-blue marks the verbs that move work forward
(*ÁTMÁSOLÁS A LAPRA*, *Nyomtatás / PDF*). Everything else is ink on paper. Light theme only (print parity).

## Tokens (source of truth: `apps/desktop/src/styles/tokens.css`, exposed to Tailwind via `@theme`)

### Color (contrast measured against its intended background)
| Token | Value | Use | Contrast |
| --- | --- | --- | --- |
| `ink` | `#111827` | primary text | 17.7 on white, 16.5 on archive |
| `ink-muted` | `#4B5563` | secondary text, metadata | 7.0 on archive (AAA) |
| `archive` | `#F5F7FA` | left pane background | — |
| `desk` | `#E9ECF0` | right pane background around the sheet | — |
| `paper` | `#FFFFFF` | A4 sheet, cards, inputs | — |
| `line` | `#D5DBE3` | 1 px structural dividers, card borders | — |
| `line-strong` | `#AEB7C2` | input borders, button borders | — |
| `primary` | `#1E4A72` | primary actions, selected tab | 9.2 white-on-primary (AAA) |
| `primary-hover` / `primary-active` | `#183C5D` / `#12304B` | states | — |
| `primary-subtle` | `#E8EFF6` | selected rows, active filter chips | 7.9 with primary text |
| `focus` | `#2F6FB0` | 2 px focus outline, 2 px offset | — |
| `warn-bg` / `warn-line` / `warn-ink` | `#FFF6DB` / `#D9A21B` / `#6B4500` | "Kézi ellenőrzés javasolt" | 7.9 |
| `danger` / `danger-bg` | `#B42318` / `#FDEEEC` | destructive actions only, always with confirmation | 5.8 / 6.6 |
| `ok` / `ok-bg` | `#1E6B3A` / `#E8F4EC` | parity badge, success toasts | 5.8 |

Excluded by construction (Tailwind default palette reset): purple/indigo/violet, gradients, beige/cream/parchment
washes, glow shadows, `backdrop-blur`.

### Typography (all fonts bundled offline, full Hungarian `ő ű` coverage)
- UI: **Atkinson Hyperlegible Next** (variable) — designed for low-vision legibility; distinct `Il1`, `0O`.
- Sheet preview text: **Libertinus Serif** — same family as the PDF output, so the paper preview predicts print.
- Math: MathLive's bundled fonts on screen; New Computer Modern Math in PDF.
- Scale: `text-sm 13px` (badges/metadata only), `text-base 15px` (UI controls), `text-body 16px` (problem text in cards),
  `text-math 18px`, `text-lg 18px`, `text-xl 20px`, `text-2xl 24px`. Line height 1.45 (UI) / 1.5 (problem text).

### Shape, space, elevation, motion
- Radius: `4px` controls, `6px` cards/panels/dialogs. `rounded-full` is not available (reset) except for the radio dot.
- Spacing: 4 px base scale (`1 = 4px … 12 = 48px`). Card padding 12 px; 3–4 cards visible in a 900 px tall pane.
- Hit targets: buttons ≥ 32 px tall, primary 36 px, ribbon buttons 40 × 40 px min with label under the glyph.
- Elevation: only the A4 sheet and dialogs have shadows — `0 1px 2px rgb(17 24 39 / .06), 0 4px 12px rgb(17 24 39 / .06)`.
- Motion: 120 ms ease-out for expand/collapse and pane resize; disabled under `prefers-reduced-motion`.

### Components rules
- `Button` requires `label` (Hungarian); icon optional, never alone. Variants: `primary`, `secondary` (white, `line-strong`
  border), `ghost` (toolbar), `danger`.
- Every empty state has a sentence + one action (e.g. *"Még nincs feladat a lapon. Válassz a bal oldali Feladatbankból!"*).
- Window: slim top bar (title, active sheet name, Korábbi dolgozatok, Beérkezett fotók, Telegram kapcsolat, Beállítások);
  resizable 50/50 split with a 1 px divider and a 6 px grab zone; min window 1280 × 720, tuned for 2560 × 1080 / 3440 × 1440.

## Consequences
Visual review (gate 10) checks screenshots against this table and the §7.2 list.
