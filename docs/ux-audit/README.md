# Hahn-Matek: current UX/UI, as built (for the redesign brief)

> **What this is:** a description of how the app looks and behaves today, with screenshots, written as a brief for
> designers who will propose an overhaul. It records the current state and contains no proposals.
> Section 9 lists friction I noticed while capturing, with the evidence, so the designers don't have to find it again.
>
> **Snapshot:** branch `claude/festive-ramanujan-tt7rm7` (PR [adamhahnhu/hahn-matek#8](https://github.com/adamhahnhu/hahn-matek/pull/8),
> *Figure engine expansion*), commit `4c458b6`, captured 2026-12-11.
> **How it was captured:** browser build (`pnpm dev`) with the **real** Rust backend (`hm-cli dev-server`), so figures
> are drawn by the actual renderer, not demo placeholders. Fresh seeded database, Chromium, **1920 × 1080**, scale 1.
> A few shots are also at **2560 × 1080**, because the layout changes at the `wide` breakpoint (2000 px).
> **Standalone PDF:** [`hahn-matek-ux-audit.pdf`](hahn-matek-ux-audit.pdf) has this document plus every screenshot at full size, with images embedded.
> **Images:** `docs/ux-audit/img/`, 247 files, quantized to 256 colours to keep the repo small. The naming key is in §0.

---

## Contents

0. [How to read the screenshots](#0-how-to-read-the-screenshots)
1. [Design system snapshot](#1-design-system-snapshot)
2. [App shell and the two panes](#2-app-shell-and-the-two-panes)
3. [Writing a problem: the task block and the formula ribbon](#3-writing-a-problem-the-task-block-and-the-formula-ribbon)
4. [The Figure Studio ("Ábra készítése" popup)](#4-the-figure-studio-ábra-készítése-popup)
5. [Figures inside the problem: placement, size, wrap, caption](#5-figures-inside-the-problem-placement-size-wrap-caption)
6. [Answer spaces ("Válaszhely") and the answer-field chooser](#6-answer-spaces-válaszhely-and-the-answer-field-chooser)
7. [Sheet-level dialogs: header, model solution, export, print, composer, drawers](#7-sheet-level-dialogs)
8. [Settings](#8-settings)
9. [Friction observed while capturing (evidence only)](#9-friction-observed-while-capturing-evidence-only)
10. [Bugs found while capturing](#10-bugs-found-while-capturing)
11. [Appendix: full screenshot index](#11-appendix-full-screenshot-index)

---

## 0. How to read the screenshots

| Prefix | Area |
|---|---|
| `A…` | App shell, Feladatbank (problem bank), copying problems to the sheet |
| `B…` | Writing a problem: block, text editor, formula ribbon, tables, lists, points, variants |
| `C…` | Figure Studio: gallery, the 9 figure types, every preset, sub-options, error and confirmation states, wide layout |
| `D…` | Figures placed in a problem: toolbar, sizes, alignment, text wrap, caption, resize, editing, image upload |
| `E…` | Answer spaces: the chooser popover, all 12 kinds (chooser and paper view), per-sub-part mode, structured editors |
| `F…` | Sheet-level dialogs (header, model solution, export, print, composer, drawers, import, duplicates) |
| `G…` | Settings dialog, every section |

Suffixes: `-scroll1/2/3` are the same screen with the scrollable form or panel scrolled down by one viewport.
`-paper` shows how a choice looks on the A4 sheet; `-picker` shows the chooser that produced it.
`-PATCHED` was captured with a one-line local workaround for the crash in §10. The patch is not committed, and
the UI shown is otherwise unchanged.

Most editing shots use the editor's **full-width mode** ("Teljes"), so the A4 sheet is large enough to read. Teachers
normally work in the **split view** (bank on the left, sheet on the right). `A01`, `A02`, `B01`, `B18`–`B20` and `E34` show
the editing UI in that real context.

---

## 1. Design system snapshot

The source is `apps/desktop/src/styles/tokens.css` ("Crisp Paper & Ink", ADR-013). The Tailwind default theme is reset,
so only these tokens exist.

| Token | Value | Used for |
|---|---|---|
| `ink` / `ink-muted` | `#111827` / `#4b5563` | text |
| `paper` | `#ffffff` | A4 sheet, dialogs, inputs |
| `archive` | `#f5f7fa` | bank pane, studio sub-header, ribbon tile strip |
| `desk` | `#e9ecf0` | the surface behind the sheet, studio preview pane |
| `line` / `line-strong` | `#d5dbe3` / `#aeb7c2` | borders |
| `primary` (+hover/active/subtle) | `#1e4a72` | the single accent: forward verbs, selected states |
| `warn-*` | amber | verification warnings, demo banner |
| `danger` / `ok` | `#b42318` / `#1e6b3a` | destructive actions / success toasts |
| Fonts | **Atkinson Hyperlegible Next** (UI), **Libertinus Serif** (everything on the paper) | |
| Type scale | 13 / 15 / 16 / 18 (math) / 18 / 20 / 24 px | |
| Radius | 4 px controls, 6 px cards | no pills |
| Elevation | one soft shadow, only on the sheet and dialogs | |

Shared components (`src/lib/components/`): `Button` (variants `primary` / `secondary` / `ghost` / `danger`; always has
a text label, optional Lucide icon), `SegmentedControl`, `Select` (a **native** `<select>`), `ToggleChip`, `Checkbox`,
`TextField`, `SplitPane`, `Toasts`. The ribbon uses its own `ToolButton`. Dialogs use bits-ui `Dialog`. Math is
rendered and edited with **MathLive**, and rich text with **Tiptap/ProseMirror**.

House rules the redesign must keep (from `CLAUDE.md`, `SPEC.md` §7.2, `.claude/rules/ui-ux-hungarian.md`):
- All copy in natural Hungarian. Never show developer jargon (LaTeX, JSON, …).
- The teacher never sees raw LaTeX.
- No cream or beige washes, no purple, no gradients or glassmorphism, no pill buttons, no buttons that are only an icon.
- One primary colour for forward actions, amber only for warnings, red only for destructive actions (with confirmation).
- "Total Commander" layout: bank on the left, sheet on the right. Prefer expanding in place over modals.

---

## 2. App shell and the two panes

| | |
|---|---|
| ![](img/A01-main-split-empty.png) `A01`: first start, empty sheet, split view | ![](img/A02-main-split-real-data.png) `A02`: split view with the seeded bank |

**Anatomy**
- **Top bar (48 px):** app name on the left. On the right are ghost buttons: *Korábbi dolgozatok* (earlier sheets),
  *Beérkezett fotók* (Telegram inbox, with a count badge), *Telegram kapcsolat*, *Beállítások*.
- **Left pane, Feladatbank:** a segmented scope control (*Minden feladat / Tankönyvek & Saját / Érettségi*), a search
  field, and a filter grid (grade chips, level chips, difficulty chips with stars, topic and source selects). Below
  that: *Szűrők* and *Témakörök* toggles, *Új feladat*, *Duplikátumok*, *Importálás*, then the virtualized card list.
  Each card has a checkbox, ID, grade, topic, stars, points, a figure count, a math preview, *Részletek / Megoldás*,
  and a primary **ÁTMÁSOLÁS A LAPRA »** button (the only all-caps button).
- **Right pane, Szerkesztő és előnézet:** a header with save status (*Mentve 20:01-kor*), *Összeállítás kérés alapján*
  (AI composer) and *Teljes* (maximize). Then tabs *Feladatsor / Modellmegoldás / + Új változat*, a sheet metadata card
  (*Cím, Típus, Fejléc szerkesztése…, Altéma, Dátum, Válaszhely alapból*), the A4 paper, and a sticky footer (*+ Üres
  feladat hozzáadása · Modellmegoldás készítése · Mentés Wordként (.docx) · Nyomtatás / PDF*), plus a line about AI
  setup.
- Each pane can be maximized (*Teljes* ↔ *Vissza az osztott nézethez* / *Osztott nézet*). The divider can be dragged.

| | | |
|---|---|---|
| ![](img/A03-bank-full.png) `A03`: bank maximized | ![](img/A04-bank-problem-details.png) `A04`: card expanded (*Részletek*): source, chapter, topic, type, points, tags, *Megoldás megjelenítése* | ![](img/A05-bank-topic-tree.png) `A05`: *Témakörök* tree above the list |
| ![](img/A06-bank-erettsegi-tab.png) `A06`: *Érettségi* scope with its own filters (year, period, part) | ![](img/A08-sheet-with-bank-problems.png) `A08`: two bank problems copied to the sheet | ![](img/A09-sheet-with-bank-problems-full.png) `A09`: the same sheet, editor maximized |

`A10` shows a copied problem with a figure, as it sits on the sheet. `A07` shows what *Új feladat* (new bank problem)
does today: only a toast, "you'll be able to do this from the next update". See §10.

---

## 3. Writing a problem: the task block and the formula ribbon

### 3.1 The task block ("N. feladat")

| | |
|---|---|
| ![](img/B02-new-problem-editing-full.png) `B02`: a new empty task (not in edit mode) | ![](img/B14-problem-with-points.png) `B14`: a finished task with points |

From top to bottom, a block on the paper has:
1. **Header row:** drag handle (⋮⋮), **"1. feladat (6 pont)"**, where the points value is an inline numeric input
   (`B15`, supports ↑/↓), and *Fel / Le* (move) at the far right.
2. **Statement:** paper typography (Libertinus). Click it to edit. An empty task shows an italic placeholder
   ("Üres feladat — kattints ide, és írd be a szövegét.").
3. **Answer space preview:** dotted lines, grid, and so on. Clicking it opens the chooser (§6). It is hidden while you
   edit, which is a print-settings option.
4. **Answer bar:** *Válaszhely: 6 sor ▾*, plus *Részfeladatonként* when the statement has a), b) sub-parts.
5. **Action bar:** *Szerkesztés* (or *Szerkesztés befejezése* while editing), *+ Ábra*, *+ Kép*, *Másik változat*
   (a menu, `B16`: *Számok cseréje (azonos szöveg)*, *Új szöveges keret és számok*), and on the right *Törlés*, which
   asks for confirmation inline (`B17`: "Biztosan törlöd…? [Igen, törlés] Mégse").

### 3.2 Editing the statement: the "Matematikai Eszköztár" ribbon

When a block is in edit mode, a ribbon appears **above the paper**, outside the scrolling sheet, so it never covers
the formula being edited.

| | |
|---|---|
| ![](img/B02b-new-problem-editing-full-active.png) `B02b`: edit mode, ribbon row 1 only | ![](img/B03-formula-inserted-empty.png) `B03`: *Képlet* pressed: an empty inline formula plus the math tile rows |
| ![](img/B04-formula-typed.png) `B04`: typing `x^2-5x+6=0` | ![](img/B06-formula-editing-full.png) `B06`: formula active, *Szerkezetek* tab |

**Row 1 (always shown while editing):** *Félkövér · Dőlt · Aláhúzott | a), b) lista · Felsorolás | Képlet · Kiemelt
képlet · Táblázat · Kép | Vissza · Újra*. On the far right are *Jelek* (shows or hides the math tiles) and the
primary **Kész** (done).
Every button has an icon and a text label. Pressed states use the primary-subtle fill.

**Row 2 (math tabs):** shown only while a formula is focused or *Jelek* is on. The tabs are *Szerkezetek ·
Függvények és jelölések · Görög betűk · Műveletek, relációk és halmazok*. A hint on the right appears only on `wide`
screens.
**Row 3 (tiles):** large glyph buttons with a Hungarian label underneath, in a horizontally scrolling strip. A right
edge fade means there are more tiles.

| Tab | Screenshot |
|---|---|
| Szerkezetek (fraction, root, nth root, power, index, abs, parentheses, system of equations) | ![](img/B05-ribbon-tab-0-Szerkezetek.png) |
| Függvények és jelölések | ![](img/B05-ribbon-tab-1-Függvények_és_jelölések.png) |
| Görög betűk | ![](img/B05-ribbon-tab-2-Görög_betűk.png) |
| Műveletek, relációk és halmazok | ![](img/B05-ribbon-tab-3-Műveletek_relációk_és_halmazok.png) |

| | |
|---|---|
| ![](img/B07-text-mode-after-formula.png) `B07`: back in text after the formula; tile rows hidden | ![](img/B08-jelek-tools-open-no-formula.png) `B08`: *Jelek* on with no formula focused: the tiles are visible but **disabled** |
| ![](img/B09-subparts-list.png) `B09`: *a), b) lista*: sub-parts | ![](img/B10-display-formula.png) `B10`: *Kiemelt képlet* (display formula, centred) |
| ![](img/B11-table-picker-popover.png) `B11`: *Táblázat* popover: size grid, quick sizes 2×4 / 3×3 / 4×4, *Fejlécsor kiemelése* | ![](img/B12-table-inserted-table-bar.png) `B12`: in a table, an extra **table bar** row appears: *+ Sor, − Sor, + Oszlop, − Oszlop, Fejlécsor, Táblázat törlése* |
| ![](img/B13-problem-done-static.png) `B13`: after *Kész*: the static paper rendering | ![](img/B11b-table-picker-hover.png) `B11b`: table picker on hover |

**In the split view** (how teachers actually work), the ribbon is half as wide and row 1 wraps onto two lines:

| | | |
|---|---|---|
| ![](img/B18-problem-split-view.png) `B18` | ![](img/B19-editing-split-view-ribbon.png) `B19`: ribbon wraps | ![](img/B20-editing-split-view-jelek.png) `B20`: with *Jelek*, the ribbon takes about a third of the pane height |

---

## 4. The Figure Studio ("Ábra készítése" popup)

This is the main subject of the redesign. It opens from *+ Ábra* on a task, from the ribbon, from *Ábra szerkesztése*
on an existing figure, and from the answer-space chooser ("Üres ábra szerkesztése").

### 4.1 Shell

A near-full-screen modal: inset 12 px at 1920 px, 4 vw / 3 vh at `wide`. The backdrop is ink at 40 %, and clicking
outside does nothing.
- **Header:** title *Ábra készítése* (or *Ábra szerkesztése* when editing), the subtitle "Töltsd ki a bal oldali
  mezőket — az ábra jobb oldalt azonnal frissül.", and *Bezárás*.
- **Body:** either the **gallery** or the **editor**.
- **Footer:** *Mégse* and the primary *Ábra beillesztése* (or *Változtatások mentése*). The primary button is disabled
  while the data has an error, and a hint appears on the left ("Előbb javítsd a kiemelt adatokat…").
- Closing with unsaved changes swaps the footer for an inline confirmation (`C44`: "Elveted a módosításokat? Az ábra
  nem kerül a lapra. [Tovább szerkesztem] [× Elvetés és bezárás]").

### 4.2 Gallery ("Milyen ábrát készítesz?")

| | |
|---|---|
| ![](img/C01-studio-gallery.png) `C01`: top of the gallery | ![](img/C01-studio-gallery-scroll1.png) `C01-scroll1` |
| ![](img/C01-studio-gallery-scroll2.png) `C01-scroll2` | ![](img/C02-studio-gallery-search.png) `C02`: search "trapéz" filters kinds and presets |

- A full-width search field, then **groups**: *Függvények és koordináta-rendszer · Síkgeometria és testek · Halmazok
  és számegyenes · Statisztika · Gráfok · Valószínűség*. Recently used kinds come first.
- Each **tile** is a card about 256 px wide with a live thumbnail and the kind name. Below it is a list of **preset**
  links (for example *Parabola*, *Kördiagram*, *Húrtrapéz egyenlő szárakkal*).
- At 1920 px the tiles stay in a narrow left column, and most of the modal width is empty (`C01`). Compare the 2560 px
  version, `C60-wide2560-gallery`.

### 4.3 Editor layout (the same for all 9 kinds)

- **Sub-header** (archive surface): *← Másik ábratípus* (back to the gallery), a separator, the kind icon and name. For
  some kinds there is a right-aligned **"Szabad szerkesztésként folytatom"** button, which converts the figure to the
  free geometry editor.
- **Left, the form:** about 42 % wide (minimum 500 px) at 1920. At `wide` it is 48 % (minimum 900 px) in **two columns**.
  It scrolls vertically. The form is built from `Group` sections: a bold legend with a rule, an optional hint, fields.
- **Right, the preview** (desk surface): heading *Előnézet*, "Fekete-fehér, nyomtatásbarát rajz", "Nyomtatási
  szélesség: 70 mm" on the right, then a large white card with the backend-rendered SVG. Some kinds have click or drag
  interaction in the preview (Venn regions, graph vertices, geometry points), with a hint line under the card. On a
  data error, the last good drawing stays visible, greyed, with a red error card (`C43`).

### 4.4 The nine kinds: default state

| Kind | Default editor | Scrolled |
|---|---|---|
| **Koordináta-rendszer és függvények**: range with quick-pick chips, appearance checkboxes, axis labels, function cards (name, family select, live formula, parameters, domain, line style), *Kiemelt pontok*, objects | ![](img/C10-studio-coordinate-default.png) | ![](img/C10-studio-coordinate-default-scroll1.png) |
| **Háromszögek**: type segmented control (right / general / isosceles / equilateral), sides, labels with a Greek letter picker, angle arcs, special lines (segmented *Nincs / A / B / C csúcsból*), circles, student-blank fields | ![](img/C11-studio-triangle-default.png) | ![](img/C11-studio-triangle-default-scroll1.png) |
| **Négyszögek és testek**: a 3-column grid of icon tiles (5 plane shapes, 13 solids), dimensions, labels, appearance, diagonals and sections | ![](img/C12-studio-shape-default.png) | ![](img/C12-studio-shape-default-scroll1.png) |
| **Halmazábrák (Venn)**: 2 or 3 sets, layout, names, universal-set frame, shading (quick chips, checkboxes, or **click regions in the preview**), elements per region | ![](img/C13-studio-venn-default.png) | ![](img/C13-studio-venn-default-scroll1.png) |
| **Számegyenes**: range and step, interval cards (endpoint open/closed, unbounded, label with *Javasolt felirat*), marked points, student version | ![](img/C14-studio-number_line-default.png) | ![](img/C14-studio-number_line-default-scroll1.png) |
| **Statisztikai diagramok**: chart type select, data grid (category, series, delete row), axes, appearance, *Feladatlapon* (full / axes-only / blank values), fill pattern per series | ![](img/C15-studio-chart-default.png) | ![](img/C15-studio-chart-default-scroll1.png) |
| **Gráfok**: ready graphs (vertex count + complete / cycle, degree sequence), vertex chips, edge cards (from, to, label, line, directed), layout | ![](img/C16-studio-graph-default.png) | ![](img/C16-studio-graph-default-scroll1.png) |
| **Síkgeometriai szerkesztés** (free construction): ready figures (14 preset chips), regular polygon loader, a **tool palette** (*Pont, Szakasz, Egyenes, Sokszög, Kör, Szög jelölése, Derékszög, Felezőpont, Merőleges talppontja, Méretvonal, További eszközök ▾*), a tool-specific mini form with *Hozzáadás*, a point list (name, x, y, hide name, mark point, delete), a shape list, student blanks | ![](img/C17-studio-geometry-default.png) | ![](img/C17-studio-geometry-default-scroll1.png) · ![](img/C17-studio-geometry-default-scroll2.png) |
| **Valószínűségi fa**: levels (add / remove level), orientation, root label, leaf labels and products, a nested branch list (label + probability per node, *Ág hozzáadása*, *Törlés*). **Crashes on open; see §10.** | ![](img/C18-studio-tree-default-PATCHED.png) (patched) | ![](img/C18-studio-tree-default-PATCHED-scroll1.png) |

### 4.5 Sub-options and states, per kind

**Coordinate system: function families** (`C40-*`): *Másodfokú, Négyzetgyök, Szinusz, Exponenciális, Logaritmus,
Szakaszonként megadott, Pontokon átmenő görbe*.

| | | |
|---|---|---|
| ![](img/C40-coord-family-Másodfokú.png) | ![](img/C40-coord-family-Szinusz.png) | ![](img/C40-coord-family-Szakaszonként_megadott.png) piecewise: a pieces editor |
| ![](img/C40-coord-family-Pontokon_átmenő_görbe.png) through points | ![](img/C41-coord-domain-restricted.png) domain restricted | ![](img/C42-coord-objects-added-1.png) all object types added (points, line, segment, polygon, circle, vector) |
| ![](img/C42-coord-objects-added-2.png) bottom of the object list | ![](img/C43-coord-error-state.png) **error state**: field outlined red, inline message, preview greyed with a message, Insert disabled | ![](img/C44-studio-discard-confirm.png) **discard confirmation** in the footer |

**Triangles** (`C45`, `C46`): *Általános, Egyenlő szárú, Egyenlő oldalú* templates; special lines and circles; the
student-blank section.
**Shapes**: one shot per shape, `C47-shape-00` … `C47-shape-16` (parallelogram → hemisphere). Example:

| | | |
|---|---|---|
| ![](img/C47-shape-05-Kocka.png) Kocka | ![](img/C47-shape-14-Csonka_kúp.png) Csonka kúp | ![](img/C47-shape-13-Sarokgúla_három_derékszög_.png) Sarokgúla (the tile label wraps onto 2 lines) |

**Venn** (`C49-*`): shaded A∩B, 3 sets, a region clicked in the preview, elements per region, layouts *Egymásba
ágyazott* and *Különállók*.
**Number line** (`C50-*`): interval and point added; the student-version section.
**Charts** (`C51-*`, `C52-*`): grouped bar, histogram, pie, line, scatter, box plot; the two "student fills it in"
modes.
**Graphs** (`C53-*`): a vertex selected in the preview (prompts "pick the second vertex"), graph from a degree
sequence, the "name in circle" style.
**Geometry** (`C54-*`, `C55-*`): the mini form for every tool in the palette, plus *Körív* from the *További eszközök*
select; a point or object selected in the preview (its card in the list gets highlighted); the point list; the bottom
of the form.

| | | |
|---|---|---|
| ![](img/C54-geo-tool-Szög_jelölése.png) tool: angle mark | ![](img/C55-geo-point-selected.png) selection in the preview highlights the list item | ![](img/C53-graph-vertex-selected.png) graph vertex selection |

### 4.6 Presets (the named starting points under each gallery tile)

Every preset was opened once (`C301`–`C329`), showing the editor state it creates:

| Coordinate | Charts | Graphs / Tree | Geometry |
|---|---|---|---|
| `C301` Parabola · `C302` Szakaszonként megadott · `C303` Görbe pontokon át · `C304` Út–idő grafikon | `C305` Kördiagram · `C306` Hisztogram · `C307` Doboz-ábra · `C308` Pontdiagram · `C309` Vonaldiagram | `C310` Kör (6 csúcs) · `C311` Teljes gráf · `C312` Úthálózat · `C313`–`C315` trees (patched) | `C316` Trapéz … `C329` Vektorösszeadás háromszöggel (14 presets) |

| | | |
|---|---|---|
| ![](img/C304-preset-Út_idő_grafikon.png) | ![](img/C312-preset-Úthálózat_távolságokkal.png) | ![](img/C325-preset-Térképvázlat_irány_és_távolság_.png) |

### 4.7 Wide layout (2560 × 1080)

At ≥ 2000 px the form becomes two columns and gets wider:
`C60-wide2560-coordinate`, `C60-wide2560-geometry`, `C60-wide2560-chart`, `C60-wide2560-gallery`.

![](img/C60-wide2560-geometry.png)

---

## 5. Figures inside the problem: placement, size, wrap, caption

| | |
|---|---|
| ![](img/D01-add-figure-from-problem-gallery.png) `D01`: *+ Ábra* opens the studio gallery | ![](img/D02-studio-parabola-from-problem.png) `D02`: a preset chosen |
| ![](img/D03-figure-on-paper.png) `D03`: inserted at the end of the statement, centred, 75 mm | ![](img/D04-figure-selected-toolbar.png) `D04`: **clicking the figure** puts the block in edit mode and shows the **figure toolbar** under it |

**Figure toolbar** (a two-row panel attached below the figure):
- Row 1: size presets *Kicsi · Közepes · Nagy · Teljes*, a `− 75 mm +` stepper (10 mm steps), alignment *Balra ·
  Középre · Jobbra*.
- Row 2: *Ábra jobbra, szöveg mellette* (a one-click wrap preset), which turns into a *Szöveg körbefuttatása* toggle
  once active; *Ábrafelirat* (caption), plus *Felirat törlése* when there is one; *Ábra szerkesztése* (reopens the
  studio); *Kép törlése* (red text).
- A square resize handle at the bottom-right corner (drag), with the hint "Húzd a sarkát a kép átméretezéséhez".

| | | |
|---|---|---|
| ![](img/D05-figure-size-small.png) `D05` Kicsi | ![](img/D06-figure-align-left.png) `D06` Balra | ![](img/D07-figure-wrap-right.png) `D07` wrap: figure right, text beside it |
| ![](img/D08-figure-caption.png) `D08` caption "1. ábra" | ![](img/D09-figure-resize-dragging.png) `D09` dragging the corner | ![](img/D10-figure-large-wrap-too-wide.png) `D10` *Nagy* while wrapping |
| ![](img/D11-studio-edit-existing-figure.png) `D11` *Ábra szerkesztése*: the studio in edit mode | ![](img/D13-figure-static-after-done.png) `D13` static after *Kész* | ![](img/D14-image-uploaded.png) `D14` *+ Kép*: an uploaded raster image plus a toast |

Wrap rules that exist in copy and logic: text needs at least 60 mm next to a figure; inside a list or table the figure
goes on its own line; two-column print has no room for wrap; *Kisebb ábra (55 mm)* shrink offer.

---

## 6. Answer spaces ("Válaszhely") and the answer-field chooser

### 6.1 The chooser popover

One labelled button under each task (*Válaszhely: 6 sor ▾*) opens a **floating panel** anchored to it. Clicking the
answer preview on the paper opens the same panel anchored there (`E24` hover outline, `E25`).

![](img/E01-answer-picker-open.png)

Panel structure (`E01`):
1. A radio card: **Alapértelmezés (a lap beállítása szerint)**, "Most: 6 sor".
2. **Kind tiles** (picture + name + one-line description), in two groups:
   - *Nincs · Vonalas sorok · Négyzetrács · Üres hely · Koordináta-rendszer · Értéktáblázat · Rövid válasz*
   - **Kitöltendő sablonok megoldókulccsal** (templates with an answer key): *Ábra · Táblázat · Doboz-ábra · Betűjel ·
     Igaz/Hamis*
3. Once a kind is chosen, the tiles **shrink** (descriptions are dropped and kept as hover text), and that kind's
   **settings** appear underneath. A *Kész* button closes the panel.
4. The panel is 27 rem wide, or **44 rem** for table, value table, figure and box plot. It positions itself to fit the
   viewport, so it can jump above or below the trigger.

### 6.2 All twelve kinds: chooser state and the result on paper

| Kind | Chooser (settings) | On the paper |
|---|---|---|
| Nincs (none) | ![](img/E02-answer-kind-none-picker.png) | ![](img/E02-answer-kind-none-paper.png) |
| Vonalas sorok (lines): line-count stepper | ![](img/E03-answer-kind-lines-picker.png) | ![](img/E03-answer-kind-lines-paper.png) |
| Négyzetrács (grid): height in mm | ![](img/E04-answer-kind-grid-picker.png) | ![](img/E04-answer-kind-grid-paper.png) |
| Üres hely (blank): height in mm | ![](img/E05-answer-kind-blank-picker.png) | ![](img/E05-answer-kind-blank-paper.png) |
| Koordináta-rendszer: x/y range steppers and a mini preview | ![](img/E06-answer-kind-coordinate-picker.png) | ![](img/E06-answer-kind-coordinate-paper.png) |
| Értéktáblázat (value table): editable x row, ± columns | ![](img/E07-answer-kind-value_table-picker.png) | ![](img/E07-answer-kind-value_table-paper.png) |
| Rövid válasz (short answer): label, unit, boxed "érettségi" mode | ![](img/E08-answer-kind-short_answer-picker.png) | ![](img/E08-answer-kind-short_answer-paper.png) |
| Ábra (figure template): presets (empty Venn 2/3, bare number line, empty coordinate system, graph with vertices only, empty chart axes), width, *Üres ábra szerkesztése*, solution | ![](img/E09-answer-kind-figure-picker.png) | ![](img/E09-answer-kind-figure-paper.png) |
| Táblázat: header row and column toggles, a cell grid where each cell is *Adott / Kitöltendő*, ± rows and columns | ![](img/E10-answer-kind-table-picker.png) | ![](img/E10-answer-kind-table-paper.png) |
| Doboz-ábra (box plot template): axis start, end, step; answer key (min, Q1, median, Q3, max) | ![](img/E11-answer-kind-box_plot_template-picker.png) | ![](img/E11-answer-kind-box_plot_template-paper.png) |
| Betűjel (letter choice): label before the box, correct letter (*Nincs megadva / A–E*) | ![](img/E12-answer-kind-choice-picker.png) | ![](img/E12-answer-kind-choice-paper.png) |
| Igaz/Hamis (true/false): statement count stepper, an I/H key per statement, a preview | ![](img/E13-answer-kind-true_false-picker.png) | ![](img/E13-answer-kind-true_false-paper.png) |

The `-picker-scroll1` variants show the lower half of the taller panels. The bottom-of-panel detail shots are `E26`
(choice), `E27` (table), `E28` (box plot), `E29` (value table) and `E30` (figure template). `E31` is the studio opened
from a figure template: a Venn in edit mode, *Változtatások mentése*.

### 6.3 Per-sub-part answers

If the statement has an a), b), c) list, the answer bar offers **Részfeladatonként**. It then shows one chooser per
sub-part, plus *A feladat végén* (at the end), plus **Egy közös hely** (go back to one shared space).

| | |
|---|---|
| ![](img/E20-per-part-answer-bar.png) `E20`: per-part bar | ![](img/E21-per-part-picker-a.png) `E21`: chooser for a) |
| ![](img/E22-true-false-editor.png) `E22`: true/false editor for c) | ![](img/E23-per-part-mixed-paper.png) `E23`: **mixed result**: a) short answer, b) coordinate system, c) true/false, rendered under each sub-part |

### 6.4 Sheet-wide default and split view

`E33`: *Válaszhely alapból* in the sheet metadata card opens the same chooser, without the template group.
`E34`: the chooser in the **split view**. It overlaps the top bar and the left (bank) pane.
Settings → *Dokumentumtípusok* also uses the chooser for each sheet type's default (`G07`).

---

## 7. Sheet-level dialogs

| | | |
|---|---|---|
| ![](img/F01-header-dialog.png) `F01` *Fejléc szerkesztése…*: a WYSIWYG header with per-row controls (*+ Mező, Sor fel/le, A cím fölé, Sor törlése*), the selected field's settings, title size and alignment, *Mentés a típus alapértelmezéseként* | ![](img/F02-model-solution-tab.png) `F02` *Modellmegoldás* tab: full / shortened statement toggle, the solution sheet | ![](img/F03-new-version-menu.png) `F03` *+ Új változat* |
| ![](img/F04-export-word-dialog.png) `F04` *Mentés Wordként*: student sheet / model solution, two-column layout | ![](img/F05-print-preview.png) `F05` *Nyomtatás / PDF*: the same options, *Előnézet és nyomtatás* | ![](img/F06-composer-dialog.png) `F06` AI composer: free-text request, common sheet types as chips, where the tasks go, AI key warning |
| ![](img/F07-worksheets-drawer.png) `F07` *Korábbi dolgozatok* drawer (right side) | ![](img/F08-inbox-drawer.png) `F08` *Beérkezett fotók* drawer | ![](img/F09-import-dialog.png) `F09` *Importálás*: pack / old Word sheet / érettségi PDF |
| ![](img/F10-duplicates.png) `F10` *Duplikátumok* | ![](img/F11-telegram-from-topbar.png) `F11` *Telegram kapcsolat* (opens Settings) | |

---

## 8. Settings

A modal with a left nav and a content area. Some sections have a live sample on the right ("ÍGY FOG KINÉZNI").

| | | |
|---|---|---|
| ![](img/G02-settings-Mesterséges_intelligencia.png) `G02` AI | ![](img/G03-settings-Telegram_kapcsolat.png) `G03` Telegram | ![](img/G04-settings-Források_Könyvek_kezelése.png) `G04` Sources and books |
| ![](img/G05-settings-Témakörök.png) `G05` Topics | ![](img/G06-settings-Nyomtatás.png) `G06` Printing | ![](img/G07-settings-Dokumentumtípusok.png) `G07` Document types (header designer + default answer space) |
| ![](img/G08-settings-Hibakeresés.png) `G08` Debugging | ![](img/G09-settings-Névjegy.png) `G09` About | |

---

## 9. Friction observed while capturing (evidence only)

These notes record what a first-time user hits, with the screenshot that shows it. They are not proposals.

**Figure Studio**
1. **The gallery wastes the modal at 1080p.** The tiles sit in one narrow column with the rest of the width empty,
   and the groups are stacked so far apart that about 3 screens of scrolling are needed to see the 9 kinds
   (`C01`, `C01-scroll1..3`). Presets are plain text links under each tile, with no thumbnails.
2. **Long forms, small preview area.** Every kind's form is longer than the viewport, often 2–3 screens (geometry,
   tree, chart, coordinate). The sections the teacher touches most (for example function parameters, geometry
   points) sit below the fold, while the preview has a lot of empty space (`C10`, `C17-scroll1/2`, `C18-…-scroll1`).
3. **Many control idioms for "choose one".** Segmented controls (full-width in the triangle type, compact in special
   lines), native selects (function family, chart type, line style, more geometry tools), toggle-like buttons
   (geometry tool palette), icon tiles (shapes), radio cards (answer default), and chips (quick ranges, Venn quick
   shading). Compare `C45`, `C12`, `C17`, `C15`.
4. **Native `<select>` for important choices** (function family, chart type, *További eszközök*) hides the options.
   The geometry tool palette is split: some tools are buttons, others are in a select (`C17`, `C54-geo-tool-more-Korív`).
5. **Direct manipulation exists but is hard to find.** You can click Venn regions, click two graph vertices to add an
   edge, and drag geometry points, but only a small grey line under the preview mentions it (`C13`, `C16`, `C17`,
   `C53`, `C55`).
6. **Error feedback appears twice** (inline above the field, and a red card over the preview), and the preview is
   greyed out (`C43`).
7. **The probability-tree editor is a long flat list** of label/probability input pairs (`C18-…-PATCHED*`), with no
   visual mapping to the branches in the preview.
8. **"Szabad szerkesztésként folytatom"** (convert to free geometry) is in the sub-header, away from the form, and
   doesn't say what will change until it is clicked (`C45`).

**Problem editing**
9. **Two "done" buttons:** the ribbon's **Kész** and the block's *Szerkesztés befejezése* both end editing (`B06`).
10. **The ribbon grows to three rows** (plus a fourth when the table bar shows). In the split view row 1 wraps, so the
    paper area shrinks a lot (`B12`, `B19`, `B20`). Math tiles can be shown while disabled (`B08`).
11. **Tables look different in edit and static mode:** full width while editing, content width after *Kész* (`B12` vs
    `B13`).
12. **Entering figure settings starts statement editing too.** Clicking a figure opens the whole ribbon as well as the
    figure toolbar (`D04`).
13. The figure toolbar has 13 text buttons on two rows, with mixed toggles, presets, a stepper and a destructive
    action. *Kép törlése* is plain red text and deletes immediately, with no confirmation; only undo brings the figure back (`D04`, `D08`, `D12`).

**Answer spaces**
14. **The chooser popover can cover the app chrome.** It opened over the top bar in `E01`, `E06` and `E09`, and over
    the bank pane in split view (`E34`). It changes width between kinds (27 ↔ 44 rem), so it jumps position while you
    browse kinds.
15. **Tiles change size after the first choice:** descriptions disappear, the layout reflows, and the tile you just
    clicked moves (`E01` → `E06`).
16. **The per-part bar wraps onto two lines** (*a) … b) … c) … A feladat végén … Egy közös hely*), and "Egy közös hely"
    looks like a label rather than a button (`E20`, `E23`).
17. Answer-key ("megoldókulcs") editing is inside the floating panel and is easy to miss. Text such as "Megoldókulcs
    nélkül a megoldólapon nem jelenik meg" is small and grey (`E10`, `E22`).

**General**
18. During the run, *Új feladat* (new bank problem) only shows a "coming in a later update" toast (`A07`).
19. A red toast, "…nem sikerült elérni a feladatbankot. Próbáld újra…", appeared once while the Settings dialog was
    open (`G06`). It was not reproduced.

---

## 10. Bugs found while capturing

1. **The probability-tree editor crashes when opened** (*Valószínűségi fa* tile and all three tree presets: coin, balls,
   dice).
   - Symptom: clicking the tile does nothing; the studio stays on the gallery (`C18-studio-tree-CRASH-stays-on-gallery`).
     The console shows `Failed to execute 'structuredClone' on 'Window': #<Object> could not be cloned` (in
     `TreeForm.svelte`).
     After that error the whole studio stays broken until the page is reloaded. Every later preset in the same session
     also failed to open.
   - Cause (likely): `apps/desktop/src/lib/diagrams/treeForms.ts` uses `structuredClone(spec)` in `clone()`, and
     `TreeForm.svelte` calls `canAddLevel(spec)` / `canAddBranch(spec, …)` from the template with the reactive Svelte 5
     `$state` proxy. A proxy cannot be structured-cloned. Passing `$state.snapshot(spec)` or using a JSON clone avoids
     it. A JSON clone was used locally, **without committing it**, to capture the `-PATCHED` screenshots.
2. **Új feladat** in the bank has no editor yet; it only shows a toast (`A07`). This may be intentional for this phase.

---

## 11. Appendix: full screenshot index

The Playwright scripts that produced the screenshots are in [`scripts/`](scripts/). Re-run them after the redesign to
get before/after pairs; [`scripts/NOTES.md`](scripts/NOTES.md) explains how.

See [`INDEX.md`](INDEX.md) for every file, grouped by prefix, with inline thumbnails.
