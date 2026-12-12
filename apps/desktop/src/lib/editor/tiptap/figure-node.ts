/**
 * `figure { ref, widthMm?, align?, wrap? }` block atom: shows the item's figure (parametric SVG or uploaded image),
 * aligned left / center / right (default center, matching PDF & Word). Clicking selects the figure and reveals
 * intuitive size presets, mm −/+ controls, corner drag-resize, alignment buttons, parametric edit, and delete.
 */
import type { NodeViewRendererProps } from "@tiptap/core";
import type { Node as PMNode } from "@tiptap/pm/model";
import { NodeSelection, Plugin, Selection, type EditorState, type Transaction } from "@tiptap/pm/state";
import type { EditorView, NodeView, ViewMutationRecord } from "@tiptap/pm/view";

import type { Figure } from "../../bindings/Figure";
import type { FigureAlign } from "../../doc/doc";
import { loadFigure } from "../../doc/figures";
import { hu } from "../../i18n/hu";
import { editing } from "../editing.svelte";
import { textWidthMmOf } from "../wrap-dom";
import { ONE_COLUMN_MM, WRAP_SHRINK_MM, figureAttrsPatch, wrapControls } from "../wrap-layout";
import {
  FIGURE_MIN_WIDTH_MM,
  FigureBase,
  clampFigureMm,
  figureWidthMm,
  canMergeFigures,
  clearCaptionAt,
  focusCaptionAt,
  mergeFiguresIntoRow,
} from "./figure-schema";

const MM = 96 / 25.4;
const MIN_WIDTH_MM = FIGURE_MIN_WIDTH_MM;
const PRESETS: { id: "small" | "medium" | "large" | "full"; mm: number }[] = [
  { id: "small", mm: 45 },
  { id: "medium", mm: 75 },
  { id: "large", mm: 115 },
  { id: "full", mm: 165 },
];

const clampMm = clampFigureMm;

class FigureView implements NodeView {
  dom: HTMLElement;
  /** The caption line under the figure: the node's own editable content (ADR-028). */
  contentDOM: HTMLElement;
  #box: HTMLElement;
  #imgHost: HTMLElement;
  #toolbar: HTMLElement;
  #sizeLabel: HTMLElement;
  #node: PMNode;
  #props: NodeViewRendererProps;
  #off: () => void;
  #shown: Figure | undefined | null = null;
  #selected = false;
  /** The figure is selected or the text cursor is in its caption: controls and the caption line show. */
  #active = false;
  /** The text cursor is inside the caption line (the "Ábrafelirat" button puts it there). */
  #caretIn = false;
  #offSelection: () => void;

  constructor(props: NodeViewRendererProps) {
    this.#props = props;
    this.#node = props.node;
    this.dom = document.createElement("div");
    this.dom.className = "hm-figwrap";

    this.#box = document.createElement("figure");
    this.#box.className = "hm-fignode";
    this.#box.contentEditable = "false";

    this.#imgHost = document.createElement("div");
    this.#imgHost.className = "hm-figimg";
    this.#box.appendChild(this.#imgHost);

    // Corner drag-to-resize handle
    const handle = document.createElement("button");
    handle.type = "button";
    handle.className = "hm-figresize";
    handle.title = hu.editor.block.figureResizeHint;
    handle.setAttribute("aria-label", hu.editor.block.figureResizeHint);
    handle.addEventListener("mousedown", (e) => this.#startDragResize(e));
    this.#box.appendChild(handle);
    // A click on the picture selects the figure (its toolbar shows). Without this ProseMirror puts the text cursor
    // into the nearest text position, the empty caption, and its grey hint would appear on every click.
    this.#box.addEventListener("mousedown", (e) => {
      if (e.button !== 0 || (e.target as HTMLElement | null)?.closest(".hm-figresize")) return;
      const pos = this.#props.getPos();
      if (typeof pos !== "number") return;
      const { state, dispatch } = this.#props.editor.view;
      // Already selected: leave the press to ProseMirror, so the figure can be dragged to another place.
      if (state.selection instanceof NodeSelection && state.selection.from === pos) return;
      e.preventDefault();
      dispatch(state.tr.setSelection(NodeSelection.create(state.doc, pos)));
      this.#props.editor.view.focus();
    });

    this.#sizeLabel = document.createElement("span");
    this.#sizeLabel.className = "hm-figbar-mm";

    this.#toolbar = document.createElement("div");
    this.#toolbar.className = "hm-figbar";
    this.#toolbar.setAttribute("role", "toolbar");
    this.#toolbar.setAttribute("aria-label", hu.editor.block.figureToolbar);
    this.#toolbar.addEventListener("mousedown", (e) => {
      e.preventDefault();
      e.stopPropagation();
    });

    this.#toolbar.contentEditable = "false";

    this.contentDOM = document.createElement("div");
    this.contentDOM.className = "hm-figcap";
    this.contentDOM.setAttribute("data-placeholder", hu.editor.block.figureCaptionPlaceholder);

    this.dom.appendChild(this.#box);
    this.dom.appendChild(this.contentDOM);
    this.dom.appendChild(this.#toolbar);

    const onSel = () => this.#syncActive();
    props.editor.on("selectionUpdate", onSel);
    this.#offSelection = () => props.editor.off("selectionUpdate", onSel);

    this.#off = editing.onFiguresChanged(() => {
      this.#shown = null;
      this.#render();
    });
    this.#render();
  }

  #figure(): Figure | undefined {
    return editing.figureFor(String(this.#node.attrs["ref"] ?? ""));
  }

  #widthMm(): number {
    return figureWidthMm(this.#node.attrs["widthMm"], this.#figure()?.width_mm);
  }

  #align(): FigureAlign {
    const a = this.#node.attrs["align"];
    return a === "left" || a === "right" ? a : "center";
  }

  #updateAttrs(patch: Record<string, unknown>): void {
    const pos = this.#props.getPos();
    if (typeof pos !== "number") return;
    const { state, dispatch } = this.#props.editor.view;
    const tr = state.tr.setNodeMarkup(pos, undefined, figureAttrsPatch(this.#node.attrs, patch));
    dispatch(tr);
  }

  #deleteFigure(): void {
    const pos = this.#props.getPos();
    if (typeof pos !== "number") return;
    const { state, dispatch } = this.#props.editor.view;
    const tr = state.tr.delete(pos, pos + this.#node.nodeSize);
    dispatch(tr);
    this.#props.editor.commands.focus();
  }

  #focusCaption(): void {
    const pos = this.#props.getPos();
    if (typeof pos !== "number") return;
    const { state, dispatch } = this.#props.editor.view;
    const tr = focusCaptionAt(state, pos);
    if (tr) dispatch(tr);
    this.#props.editor.view.focus();
  }

  #clearCaption(): void {
    const pos = this.#props.getPos();
    if (typeof pos !== "number") return;
    const { state, dispatch } = this.#props.editor.view;
    const tr = clearCaptionAt(state, pos);
    if (tr) dispatch(tr);
  }

  #sideBySide(): void {
    const { state, dispatch } = this.#props.editor.view;
    mergeFiguresIntoRow(state, dispatch);
    this.#props.editor.view.focus();
  }

  /** Selected, or the cursor is inside the caption. */
  #syncActive(): void {
    const pos = this.#props.getPos();
    if (typeof pos !== "number") return;
    const { from, to } = this.#props.editor.state.selection;
    const active = from >= pos && to <= pos + this.#node.nodeSize;
    // Strictly inside the node: a NodeSelection of the figure spans pos..pos+nodeSize exactly.
    const caretIn = from > pos && to < pos + this.#node.nodeSize;
    if (active === this.#active && caretIn === this.#caretIn) return;
    this.#active = active;
    this.#caretIn = caretIn;
    this.#applyLayout();
  }

  #startDragResize(e: MouseEvent): void {
    e.preventDefault();
    e.stopPropagation();
    const startX = e.clientX;
    const startPx = this.#box.getBoundingClientRect().width;
    // A wrapped figure is drawn at the sheet's scale (ADR-026), the others at 96 dpi.
    const wrapped = this.dom.hasAttribute("data-hm-wrap-fig");
    const k = wrapped ? startPx / this.#widthMm() : MM;
    const align = this.#align();
    const dir = align === "right" ? -1 : 1;
    const mult = align === "center" ? 2 : 1;

    const onMove = (ev: MouseEvent) => {
      const dx = (ev.clientX - startX) * dir * mult;
      const nextPx = Math.max(MIN_WIDTH_MM * k, Math.min(520, startPx + dx));
      const nextMm = clampMm(nextPx / k);
      if (!wrapped) this.#box.style.width = `${Math.min(520, nextMm * MM)}px`;
      this.#sizeLabel.textContent = `${nextMm} mm`;
    };
    const onUp = (ev: MouseEvent) => {
      window.removeEventListener("mousemove", onMove);
      window.removeEventListener("mouseup", onUp);
      const dx = (ev.clientX - startX) * dir * mult;
      const nextPx = Math.max(MIN_WIDTH_MM * k, Math.min(520, startPx + dx));
      const nextMm = clampMm(Math.round(nextPx / k / 5) * 5);
      this.#updateAttrs({ widthMm: nextMm });
    };
    window.addEventListener("mousemove", onMove);
    window.addEventListener("mouseup", onUp);
  }

  #buildToolbar(): void {
    const b = hu.editor.block;
    const w = this.#widthMm();
    const align = this.#align();
    const fig = this.#figure();
    this.#toolbar.replaceChildren();

    const makeBtn = (
      label: string,
      active: boolean,
      onClick: () => void,
      danger = false,
      title = "",
      disabled = false,
    ): HTMLButtonElement => {
      const btn = document.createElement("button");
      btn.type = "button";
      btn.disabled = disabled;
      btn.className = `hm-figbtn${active ? " hm-figbtn-on" : ""}${danger ? " hm-figbtn-danger" : ""}`;
      btn.textContent = label;
      if (title) btn.title = title;
      btn.setAttribute("aria-pressed", String(active));
      btn.addEventListener("click", (ev) => {
        ev.preventDefault();
        ev.stopPropagation();
        onClick();
      });
      return btn;
    };

    const sep = () => {
      const s = document.createElement("span");
      s.className = "hm-figsep";
      return s;
    };

    // Size presets + −/+ mm
    for (const p of PRESETS) {
      this.#toolbar.appendChild(
        makeBtn(b.figurePresets[p.id], Math.abs(w - p.mm) <= 2, () => this.#updateAttrs({ widthMm: p.mm })),
      );
    }
    this.#toolbar.appendChild(
      makeBtn("−", false, () => this.#updateAttrs({ widthMm: clampMm(w - 10) }), false, b.figureSmaller),
    );
    this.#sizeLabel.textContent = `${w} mm`;
    this.#toolbar.appendChild(this.#sizeLabel);
    this.#toolbar.appendChild(
      makeBtn("+", false, () => this.#updateAttrs({ widthMm: clampMm(w + 10) }), false, b.figureLarger),
    );

    this.#toolbar.appendChild(sep());

    // Alignment
    const aligns: [FigureAlign, string][] = [
      ["left", b.figureAlignLeft],
      ["center", b.figureAlignCenter],
      ["right", b.figureAlignRight],
    ];
    for (const [val, lbl] of aligns) {
      this.#toolbar.appendChild(makeBtn(lbl, align === val, () => this.#updateAttrs({ align: val })));
    }

    // Text wrap (ADR-026): a toggle for left/right figures, the one-click érettségi preset, and the 60 mm guard-rail.
    const editorRoot = this.dom.closest(".hm-editor");
    const pos = this.#props.getPos();
    const nested = typeof pos === "number" && this.#props.editor.state.doc.resolve(pos).depth > 0;
    const wc = wrapControls({
      nested,
      align,
      wrap: this.#node.attrs["wrap"] === true,
      widthMm: w,
      textWidthMm: editorRoot ? textWidthMmOf(editorRoot) : ONE_COLUMN_MM,
    });
    this.#toolbar.appendChild(sep());
    if (wc.showToggle) {
      this.#toolbar.appendChild(
        makeBtn(
          b.figureWrap,
          wc.on && !wc.tooWide,
          () => this.#updateAttrs({ wrap: !wc.on }),
          false,
          wc.tooWide ? b.figureWrapTooWide(wc.maxWidthMm) : b.figureWrapTitle,
          wc.tooWide,
        ),
      );
    }
    // With the guard-rail showing, "Kisebb ábra" below does the same; the preset would only repeat it.
    if (!wc.presetActive && !wc.noRoom && !(wc.showToggle && wc.tooWide)) {
      const shrink = wc.tooWide && wc.offerShrink;
      this.#toolbar.appendChild(
        makeBtn(
          b.figureWrapPreset,
          false,
          () => this.#updateAttrs({ align: "right", wrap: true, ...(shrink ? { widthMm: WRAP_SHRINK_MM } : {}) }),
          false,
          b.figureWrapPresetTitle,
        ),
      );
    }
    const hint = (text: string) => {
      const el = document.createElement("span");
      el.className = "hm-figbar-hint";
      el.textContent = text;
      this.#toolbar.appendChild(el);
    };
    if (wc.noRoom && wc.on) hint(wc.nested ? b.figureWrapNested : b.figureWrapNoRoom);
    if (wc.showToggle && wc.tooWide) {
      hint(b.figureWrapTooWide(wc.maxWidthMm));
      if (wc.offerShrink) {
        this.#toolbar.appendChild(
          makeBtn(
            b.figureWrapShrink,
            false,
            () => this.#updateAttrs({ widthMm: WRAP_SHRINK_MM, wrap: true }),
            false,
            b.figureWrapShrinkTitle,
          ),
        );
      }
    }

    this.#toolbar.appendChild(sep());

    // Caption (ADR-028) and side-by-side
    const hasCaption = this.#node.content.size > 0;
    this.#toolbar.appendChild(makeBtn(b.figureCaption, hasCaption, () => this.#focusCaption(), false, b.figureCaptionTitle));
    if (hasCaption) {
      this.#toolbar.appendChild(makeBtn(b.figureCaptionRemove, false, () => this.#clearCaption()));
    }
    if (canMergeFigures(this.#props.editor.state)) {
      this.#toolbar.appendChild(
        makeBtn(b.figureSideBySide, false, () => this.#sideBySide(), false, b.figureSideBySideTitle),
      );
    }
    this.#toolbar.appendChild(sep());

    if (fig?.kind === "parametric") {
      this.#toolbar.appendChild(
        makeBtn(b.figureEdit, false, () => editing.onEditFigure?.(fig.id)),
      );
    } else if (fig?.kind === "asset" && editing.onRedrawFigure) {
      this.#toolbar.appendChild(
        makeBtn(b.figureRedraw, false, () => editing.onRedrawFigure?.(fig.id), false, b.figureRedrawTitle),
      );
    }
    this.#toolbar.appendChild(makeBtn(b.figureDelete, false, () => this.#deleteFigure(), true));
  }

  #applyLayout(): void {
    const w = this.#widthMm();
    const align = this.#align();
    this.#box.style.width = `${Math.min(520, w * MM)}px`;
    this.dom.dataset["align"] = align;
    const on = this.#selected || this.#active;
    this.dom.classList.toggle("hm-figwrap-selected", on);
    this.#box.classList.toggle("hm-fignode-selected", this.#selected);
    this.contentDOM.style.width = `${Math.min(520, w * MM)}px`;
    // An empty caption line (and its grey hint) shows only once the teacher asks for it with "Ábrafelirat".
    this.contentDOM.classList.toggle("hm-figcap-show", this.#caretIn || this.#node.content.size > 0);
    this.#buildToolbar();
  }

  #render(): void {
    const fig = this.#figure();
    this.#applyLayout();
    if (fig === this.#shown) return;
    this.#shown = fig;
    this.#box.classList.toggle("hm-fignode-editable", true);
    this.#box.title = hu.editor.block.figureEditTitle;
    if (!fig) {
      this.#imgHost.textContent = hu.editor.block.figureMissing;
      return;
    }
    this.#imgHost.replaceChildren();
    void loadFigure(fig).then((img) => {
      if (this.#shown !== fig) return;
      if (!img) {
        this.#imgHost.textContent = hu.editor.block.figureMissing;
        return;
      }
      const el = document.createElement("img");
      el.src = img.src;
      el.alt = img.alt ?? "";
      el.draggable = false;
      this.#imgHost.replaceChildren(el);
    });
  }

  update(node: PMNode): boolean {
    if (node.type !== this.#node.type) return false;
    const refChanged = node.attrs["ref"] !== this.#node.attrs["ref"];
    this.#node = node;
    if (refChanged) this.#shown = null;
    this.#render();
    return true;
  }

  selectNode(): void {
    this.#selected = true;
    this.#applyLayout();
  }

  deselectNode(): void {
    this.#selected = false;
    this.#applyLayout();
  }

  stopEvent(e: Event): boolean {
    const target = e.target as HTMLElement | null;
    if (target?.closest(".hm-figbar") || target?.closest(".hm-figresize")) return true;
    return false;
  }

  /** Edits inside the caption belong to ProseMirror; everything else in the view is ours. */
  ignoreMutation(m: ViewMutationRecord): boolean {
    if (m.type === "attributes" && m.target === this.contentDOM) return true;
    return !this.contentDOM.contains(m.target);
  }

  destroy(): void {
    this.#off();
    this.#offSelection();
  }
}

/** Enter in a caption leaves it (next block, or a new paragraph); Backspace/Delete never remove the figure. */
export function leaveCaption(editor: { state: EditorState; view: EditorView }): boolean {
  const { state, view } = editor;
  const { $from, empty } = state.selection;
  if (!empty) return false;
  const holder = $from.parent.type.name;
  if (holder !== "figure" && holder !== "figureRowItem") return false;
  // The block to leave: the figure itself, or the whole row.
  const depth = holder === "figure" ? $from.depth : $from.depth - 1;
  const after = $from.after(depth);
  const parent = $from.node(depth - 1);
  let tr = state.tr;
  if ($from.indexAfter(depth - 1) >= parent.childCount) {
    const p = state.schema.nodes["paragraph"];
    if (!p) return true;
    tr = tr.insert(after, p.create());
  }
  tr = tr.setSelection(Selection.near(tr.doc.resolve(after), 1));
  view.dispatch(tr.scrollIntoView());
  return true;
}

/** True when the cursor is at a caption edge where Backspace (`start`) or Delete (`end`) would damage the figure. */
export function captionEdge(state: EditorState, which: "start" | "end"): boolean {
  const sel = state.selection;
  if (!sel.empty || sel instanceof NodeSelection) return false;
  const holder = sel.$from.parent.type.name;
  if (holder !== "figure" && holder !== "figureRowItem") return false;
  return which === "start" ? sel.$from.parentOffset === 0 : sel.$from.parentOffset === sel.$from.parent.content.size;
}

/**
 * Typing while a figure is selected (one click on it) writes into its caption instead of replacing the figure with
 * the typed letter. Returns the transaction, or null when the selection is not a selected figure.
 */
export function typeIntoCaption(state: EditorState, text: string): Transaction | null {
  const sel = state.selection;
  if (!(sel instanceof NodeSelection) || sel.node.type.name !== "figure") return null;
  const tr = focusCaptionAt(state, sel.from);
  return tr ? tr.insertText(text) : null;
}

export const FigureNode = FigureBase.extend({
  addNodeView() {
    return (props) => new FigureView(props);
  },
  addProseMirrorPlugins() {
    return [
      new Plugin({
        props: {
          handleTextInput(view, _from, _to, text) {
            const tr = typeIntoCaption(view.state, text);
            if (!tr) return false;
            view.dispatch(tr);
            return true;
          },
        },
      }),
    ];
  },
  addKeyboardShortcuts() {
    return {
      Enter: ({ editor }) => leaveCaption(editor),
      Backspace: ({ editor }) => captionEdge(editor.state, "start"),
      Delete: ({ editor }) => captionEdge(editor.state, "end"),
    };
  },
});
