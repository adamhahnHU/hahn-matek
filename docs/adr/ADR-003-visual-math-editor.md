# ADR-003 — Visual math editor: Tiptap 3 + MathLive with a custom Hungarian ribbon

- Status: Accepted
- Date: 2026-11-28
- Spec: INV-01, INV-02, §5.3 (Matematikai Eszköztár), §2.2 zone 2

## Context
The teacher's mental model is the Word equation editor: palette buttons insert structures with dotted placeholder
boxes. There is no maintained official Tiptap/MathLive extension; community reports show focus and selection fights
between ProseMirror and `<math-field>` when every formula is a live field.

## Decision
1. **Tiptap 3.35 (core, vanilla)** for rich text; **MathLive 0.111** for math.
2. Two custom nodes: `mathInline` (inline, `atom: true`) and `mathDisplay` (block, `atom: true`), attribute `latex`
   holding *normalized canonical LaTeX* (ADR-004). The document JSON stored in SQLite is the Tiptap/ProseMirror JSON.
3. **One live math field at a time.** Unfocused math nodes render static markup (`convertLatexToMarkup`), which is
   cheap and lets a sheet with hundreds of formulas scroll smoothly. Clicking a formula swaps in a single
   `<math-field>`; `Esc`, clicking outside, or arrowing past the edge commits and swaps back. This removes the
   ProseMirror/MathLive focus conflict at its root (ProseMirror never sees a focused child field it must track).
4. **Synchronization:** on `input` → debounce 150 ms → normalize via IPC → `tr.setNodeMarkup(getPos(), …)` with
   `addToHistory` grouping so one formula edit = one undo step. ProseMirror ignores DOM mutations inside the node view
   (`ignoreMutation: () => true`, `stopEvent` for events targeting the field).
5. **Ribbon (Matematikai Eszköztár):** MathLive's virtual keyboard is disabled
   (`mathVirtualKeyboardPolicy = "manual"`, never shown) and its menu toggle hidden (`::part(menu-toggle)`). Our own
   Svelte ribbon, anchored above the paper (never covering the active formula), calls
   `mf.executeCommand(["insert", template])` with placeholder templates (`\frac{#@}{#?}`, `\sqrt{#0}`, …), grouped as in
   SPEC §5.3: *Szerkezetek*, *Függvények & Jelölések*, *Görög betűk*, *Műveletek, Relációk & Halmazok*.
   Every button = icon/glyph preview + Hungarian label + tooltip.
6. **Hungarian behavior inside the field:**
   - decimal comma: MathLive's `decimalSeparator = ","` setting, plus a keystroke hook turning `.` between digits into `{,}`;
   - `tg`/`ctg` registered as operator macros and inline shortcuts; `tan`/`cot` shortcuts removed;
   - `*` keystroke inserts `\cdot`; `<=`, `>=`, `!=` inline shortcuts produce `\le`, `\ge`, `\neq`.
7. **INV-01 guard:** typing `\` (MathLive's LaTeX mode) is intercepted and swallowed; MathLive's context menu
   entries that reveal LaTeX are removed; clipboard copy places MathML/plain text for external apps and our own
   format internally — the teacher never sees LaTeX source.
8. MathLive UI strings are supplied in Hungarian through `MathfieldElement.strings["hu"]` and `locale = "hu"`.

## Trade-offs
- Static-render-until-click means a formula shows a slightly different (but identical-font) DOM before/after click; acceptable and far faster.
- Owning the ribbon is more code than enabling MathLive's virtual keyboard, but that keyboard is touch-oriented and English.

## Phase 1 acceptance spike
A Playwright test drives: insert fraction from ribbon → type `3.5` → assert stored attr `3{,}5`, undo works, and no
`\` character is ever visible in the DOM text of the editor.
