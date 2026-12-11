/**
 * Schema and commands of figures with captions and figure rows (ADR-028), free of any node view so they can be unit
 * tested headlessly.
 *
 *   figure        { attrs: ref, widthMm?, align?, wrap? } content: (text | mathInline)*   (the caption; empty = none)
 *   figureRow     { attrs: gapMm? }                 content: figureRowItem+
 *   figureRowItem { attrs: ref }                    content: (text | mathInline)*
 *
 * The caption is the node's own content, so the ordinary text editing, the formula editor (MathLive) and undo all work
 * in it without a second editor.
 */
import { Node } from "@tiptap/core";
import { Fragment, type Node as PMNode } from "@tiptap/pm/model";
import { NodeSelection, TextSelection, type EditorState, type Transaction } from "@tiptap/pm/state";

/** Most figures side by side in one row (ADR-028). */
export const MAX_ROW_ITEMS = 6;

export const FIGURE_MIN_WIDTH_MM = 25;
export const FIGURE_MAX_WIDTH_MM = 170;
/** Width of a figure without an explicit or stored width. */
export const FIGURE_DEFAULT_WIDTH_MM = 75;

export function clampFigureMm(v: number): number {
  return Math.max(FIGURE_MIN_WIDTH_MM, Math.min(FIGURE_MAX_WIDTH_MM, Math.round(v)));
}

/**
 * Smallest width print accepts (`hm-export`: `width_override.filter(|w| w >= 5.0)`). The 25 mm minimum above only
 * limits dragging the resize handle; a narrower stored width (e.g. a small imported picture) is shown as printed.
 */
export const FIGURE_PRINT_MIN_WIDTH_MM = 5;

/**
 * The width a figure is shown at, by the same rule as print: its own `widthMm`, else the figure's stored width
 * (each used when at least 5 mm), else 75 mm; at most 170 mm (the column limit is applied by the layout).
 */
export function figureWidthMm(attrWidth: unknown, figureWidth: unknown): number {
  for (const w of [attrWidth, figureWidth]) {
    if (typeof w === "number" && Number.isFinite(w) && w >= FIGURE_PRINT_MIN_WIDTH_MM) return Math.min(FIGURE_MAX_WIDTH_MM, w);
  }
  return FIGURE_DEFAULT_WIDTH_MM;
}

const CAPTION_CONTENT = "(text | mathInline)*";

export const FigureBase = Node.create({
  name: "figure",
  group: "block",
  content: CAPTION_CONTENT,
  isolating: true,
  selectable: true,
  draggable: true,
  addAttributes() {
    return {
      ref: {
        default: "",
        parseHTML: (el: HTMLElement) => el.getAttribute("data-ref") ?? "",
        renderHTML: (a: Record<string, unknown>) => ({ "data-ref": a["ref"] }),
      },
      widthMm: { default: null, renderHTML: () => ({}) },
      align: { default: "center", renderHTML: () => ({}) },
      // Text wrap (ADR-026): only meaningful with align left/right; stored only when true (`toStoredDoc`).
      wrap: { default: false, renderHTML: () => ({}) },
    };
  },
  parseHTML() {
    return [{ tag: "figure[data-ref]" }];
  },
  renderHTML({ HTMLAttributes }) {
    return ["figure", HTMLAttributes, 0];
  },
});

export const FigureRowBase = Node.create({
  name: "figureRow",
  group: "block",
  content: "figureRowItem+",
  isolating: true,
  defining: true,
  selectable: true,
  draggable: true,
  addAttributes() {
    return { gapMm: { default: null, renderHTML: () => ({}) } };
  },
  parseHTML() {
    return [{ tag: 'div[data-type="figureRow"]' }];
  },
  renderHTML() {
    return ["div", { "data-type": "figureRow" }, 0];
  },
});

export const FigureRowItemBase = Node.create({
  name: "figureRowItem",
  content: CAPTION_CONTENT,
  isolating: true,
  selectable: false,
  addAttributes() {
    return {
      ref: {
        default: "",
        parseHTML: (el: HTMLElement) => el.getAttribute("data-ref") ?? "",
        renderHTML: (a: Record<string, unknown>) => ({ "data-ref": a["ref"] }),
      },
    };
  },
  parseHTML() {
    return [{ tag: 'div[data-type="figureRowItem"]' }];
  },
  renderHTML({ HTMLAttributes }) {
    return ["div", { ...HTMLAttributes, "data-type": "figureRowItem" }, 0];
  },
});

// ---------------------------------------------------------------------------------------------------------------
// Commands

interface Run {
  /** Position of the parent's content start is not needed: `from`/`to` are document positions around the run. */
  from: number;
  to: number;
  figures: PMNode[];
}

/** The nodes of the selection's innermost shared parent, as `[index range]` plus the parent's content start. */
function selectedSiblings(state: EditorState): { parent: PMNode; start: number; first: number; last: number } | null {
  const { selection } = state;
  const { $from, $to } = selection;
  // Inside one figure (caret in its caption) or the figure itself selected: that figure alone.
  if (selection instanceof NodeSelection && selection.node.type.name === "figure") {
    const d = $from.depth;
    const i = $from.index(d);
    return { parent: $from.node(d), start: $from.start(d), first: i, last: i };
  }
  const sd = $from.sharedDepth($to.pos);
  for (let d = sd; d > 0; d--) {
    if ($from.node(d).type.name === "figure") {
      const i = $from.index(d - 1);
      return { parent: $from.node(d - 1), start: $from.start(d - 1), first: i, last: i };
    }
  }
  const parent = $from.node(sd);
  const first = $from.index(sd);
  const count = parent.childCount;
  if (count === 0) return null;
  // A selection ending exactly at the start of the next block does not include that block.
  let last = $to.index(sd);
  if ($to.parentOffset === 0 && $to.depth === sd && last > first) last -= 1;
  return { parent, start: $from.start(sd), first, last: Math.min(last, count - 1) };
}

/** The consecutive figures that "Egymás mellé" would put into one row, or `null`. */
function mergeableRun(state: EditorState): Run | null {
  const sel = selectedSiblings(state);
  if (!sel) return null;
  const { parent, start } = sel;
  let { first, last } = sel;
  const isFigure = (i: number) => i >= 0 && i < parent.childCount && parent.child(i).type.name === "figure";
  for (let i = first; i <= last; i++) if (!isFigure(i)) return null;
  if (first === last) {
    // One figure chosen: join it with the figures right after it, else with the one right before it.
    while (isFigure(last + 1) && last - first + 1 < MAX_ROW_ITEMS) last += 1;
    if (first === last && isFigure(first - 1)) first -= 1;
  }
  if (last - first + 1 > MAX_ROW_ITEMS) last = first + MAX_ROW_ITEMS - 1;
  if (last - first + 1 < 2) return null;
  let from = start;
  for (let i = 0; i < first; i++) from += parent.child(i).nodeSize;
  let to = from;
  const figures: PMNode[] = [];
  for (let i = first; i <= last; i++) {
    figures.push(parent.child(i));
    to += parent.child(i).nodeSize;
  }
  return { from, to, figures };
}

/** `true` when at least two figures can be put side by side from the current selection. */
export function canMergeFigures(state: EditorState): boolean {
  return mergeableRun(state) !== null;
}

/** "Egymás mellé": the selected (or adjacent) figures become one `figureRow`; captions are kept. */
export function mergeFiguresIntoRow(state: EditorState, dispatch?: (tr: Transaction) => void): boolean {
  const run = mergeableRun(state);
  if (!run) return false;
  const { figureRow, figureRowItem } = state.schema.nodes;
  if (!figureRow || !figureRowItem) return false;
  if (dispatch) {
    const items = run.figures.map((f) => figureRowItem.create({ ref: f.attrs["ref"] }, f.content));
    const row = figureRow.create(null, Fragment.from(items));
    const tr = state.tr.replaceWith(run.from, run.to, row);
    tr.setSelection(NodeSelection.create(tr.doc, run.from));
    dispatch(tr.scrollIntoView());
  }
  return true;
}

/** Position and node of the figure row around the selection, if any. */
export function figureRowAt(state: EditorState): { pos: number; node: PMNode } | null {
  const { selection } = state;
  if (selection instanceof NodeSelection && selection.node.type.name === "figureRow") {
    return { pos: selection.from, node: selection.node };
  }
  const { $from } = selection;
  for (let d = $from.depth; d > 0; d--) {
    if ($from.node(d).type.name === "figureRow") return { pos: $from.before(d), node: $from.node(d) };
  }
  return null;
}

/** "Szétbontás": the row becomes separate centered figures again; captions are kept. */
export function splitFigureRow(state: EditorState, dispatch?: (tr: Transaction) => void): boolean {
  const row = figureRowAt(state);
  const figure = state.schema.nodes["figure"];
  if (!row || !figure) return false;
  if (dispatch) {
    const figures: PMNode[] = [];
    row.node.forEach((item) => figures.push(figure.create({ ref: item.attrs["ref"] }, item.content)));
    const tr = state.tr.replaceWith(row.pos, row.pos + row.node.nodeSize, Fragment.from(figures));
    tr.setSelection(NodeSelection.create(tr.doc, row.pos));
    dispatch(tr.scrollIntoView());
  }
  return true;
}

/** Puts the text cursor at the end of the caption of the figure / row item at `pos`. */
export function focusCaptionAt(state: EditorState, pos: number): Transaction | null {
  const node = state.doc.nodeAt(pos);
  if (!node || (node.type.name !== "figure" && node.type.name !== "figureRowItem")) return null;
  return state.tr.setSelection(TextSelection.create(state.doc, pos + 1 + node.content.size));
}

/** Empties the caption of the figure / row item at `pos`. */
export function clearCaptionAt(state: EditorState, pos: number): Transaction | null {
  const node = state.doc.nodeAt(pos);
  if (!node || node.content.size === 0) return null;
  return state.tr.delete(pos + 1, pos + 1 + node.content.size);
}
