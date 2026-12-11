/**
 * `figureRow` / `figureRowItem` (ADR-028): 2–6 small figures side by side, each with its own editable caption.
 * Selecting the row (click on a figure) shows "Szétbontás" and the delete button; captions are plain editable lines
 * under every figure, with formulas edited like everywhere else (MathLive).
 */
import type { NodeViewRendererProps } from "@tiptap/core";
import type { Node as PMNode } from "@tiptap/pm/model";
import { NodeSelection, TextSelection } from "@tiptap/pm/state";
import type { NodeView, ViewMutationRecord } from "@tiptap/pm/view";

import { loadFigure } from "../../doc/figures";
import { hu } from "../../i18n/hu";
import { editing } from "../editing.svelte";
import { captionEdge, leaveCaption } from "./figure-node";
import { FigureRowBase, FigureRowItemBase, splitFigureRow } from "./figure-schema";

const MM = 96 / 25.4;
const DEFAULT_GAP_MM = 4;

/** Columns per row: up to 4 figures share one row, 5–6 wrap to 3 columns (same rule as the print output). */
export function rowColumns(n: number): number {
  return n <= 4 ? Math.max(1, n) : 3;
}

class RowView implements NodeView {
  dom: HTMLElement;
  contentDOM: HTMLElement;
  #toolbar: HTMLElement;
  #node: PMNode;
  #props: NodeViewRendererProps;
  #selected = false;
  #active = false;
  /** "Ábrafelirat" was pressed while the row was selected: the empty caption lines show their hint. */
  #captionsOpen = false;
  #offSelection: () => void;

  constructor(props: NodeViewRendererProps) {
    this.#props = props;
    this.#node = props.node;
    this.dom = document.createElement("div");
    this.dom.className = "hm-figrow-wrap";

    this.contentDOM = document.createElement("div");
    this.contentDOM.className = "hm-figrow";

    this.#toolbar = document.createElement("div");
    this.#toolbar.className = "hm-figbar";
    this.#toolbar.contentEditable = "false";
    this.#toolbar.setAttribute("role", "toolbar");
    this.#toolbar.setAttribute("aria-label", hu.editor.block.figureRowToolbar);
    this.#toolbar.addEventListener("mousedown", (e) => {
      e.preventDefault();
      e.stopPropagation();
    });

    this.dom.append(this.contentDOM, this.#toolbar);
    const onSel = () => this.#syncActive();
    props.editor.on("selectionUpdate", onSel);
    this.#offSelection = () => props.editor.off("selectionUpdate", onSel);
    this.#layout();
  }

  #button(label: string, onClick: () => void, danger = false, title = ""): HTMLButtonElement {
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = `hm-figbtn${danger ? " hm-figbtn-danger" : ""}`;
    btn.textContent = label;
    if (title) btn.title = title;
    btn.addEventListener("click", (ev) => {
      ev.preventDefault();
      ev.stopPropagation();
      onClick();
    });
    return btn;
  }

  #layout(): void {
    const b = hu.editor.block;
    const gap = this.#node.attrs["gapMm"];
    const gapMm = typeof gap === "number" && gap >= 0 ? gap : DEFAULT_GAP_MM;
    this.contentDOM.style.setProperty("--cols", String(rowColumns(this.#node.childCount)));
    this.contentDOM.style.gap = `${Math.round(gapMm * MM)}px`;
    this.dom.classList.toggle("hm-figwrap-selected", this.#selected || this.#active);
    this.dom.classList.toggle("hm-figrow-caps", this.#captionsOpen && (this.#selected || this.#active));
    this.#toolbar.replaceChildren(
      this.#button(b.figureCaption, () => this.#openCaptions(), false, b.figureRowCaptionTitle),
      this.#button(b.figureSplit, () => this.#split(), false, b.figureSplitTitle),
      this.#button(b.figureRowDelete, () => this.#delete(), true),
    );
  }

  #openCaptions(): void {
    this.#captionsOpen = true;
    const pos = this.#props.getPos();
    if (typeof pos === "number") {
      // Cursor into the first figure's caption: inside the row's first item, after its opening token.
      const { state, dispatch } = this.#props.editor.view;
      const first = this.#node.firstChild;
      if (first) {
        const at = pos + 2 + first.content.size;
        dispatch(state.tr.setSelection(TextSelection.create(state.doc, at)));
      }
    }
    this.#layout();
    this.#props.editor.view.focus();
  }

  #split(): void {
    const { state, dispatch } = this.#props.editor.view;
    splitFigureRow(state, dispatch);
    this.#props.editor.view.focus();
  }

  #delete(): void {
    const pos = this.#props.getPos();
    if (typeof pos !== "number") return;
    const { state, dispatch } = this.#props.editor.view;
    dispatch(state.tr.delete(pos, pos + this.#node.nodeSize));
    this.#props.editor.commands.focus();
  }

  #syncActive(): void {
    const pos = this.#props.getPos();
    if (typeof pos !== "number") return;
    const { from, to } = this.#props.editor.state.selection;
    const active = from >= pos && to <= pos + this.#node.nodeSize;
    if (active === this.#active) return;
    this.#active = active;
    if (!active) this.#captionsOpen = false;
    this.#layout();
  }

  update(node: PMNode): boolean {
    if (node.type !== this.#node.type) return false;
    this.#node = node;
    this.#layout();
    return true;
  }

  selectNode(): void {
    this.#selected = true;
    this.#layout();
  }

  deselectNode(): void {
    this.#selected = false;
    this.#layout();
  }

  stopEvent(e: Event): boolean {
    return !!(e.target as HTMLElement | null)?.closest(".hm-figbar");
  }

  ignoreMutation(m: ViewMutationRecord): boolean {
    if (m.type === "attributes" && m.target === this.contentDOM) return true;
    return !this.contentDOM.contains(m.target);
  }

  destroy(): void {
    this.#offSelection();
  }
}

class ItemView implements NodeView {
  dom: HTMLElement;
  contentDOM: HTMLElement;
  #img: HTMLElement;
  #node: PMNode;
  #props: NodeViewRendererProps;
  #off: () => void;
  #offSelection: () => void;
  #shownRef: string | null = null;

  constructor(props: NodeViewRendererProps) {
    this.#props = props;
    this.#node = props.node;
    this.dom = document.createElement("div");
    this.dom.className = "hm-figitem";

    this.#img = document.createElement("div");
    this.#img.className = "hm-figimg hm-figitem-img";
    this.#img.contentEditable = "false";
    this.#img.title = hu.editor.block.figureEditTitle;
    // Clicking the picture selects the whole row (shows "Szétbontás").
    this.#img.addEventListener("mousedown", (e) => {
      e.preventDefault();
      this.#selectRow();
    });

    this.contentDOM = document.createElement("div");
    this.contentDOM.className = "hm-figcap";
    this.contentDOM.setAttribute("data-placeholder", hu.editor.block.figureRowCaptionPlaceholder);

    this.dom.append(this.#img, this.contentDOM);
    this.#off = editing.onFiguresChanged(() => {
      this.#shownRef = null;
      this.#render();
    });
    const onSel = () => this.#render();
    props.editor.on("selectionUpdate", onSel);
    this.#offSelection = () => props.editor.off("selectionUpdate", onSel);
    this.#render();
  }

  #selectRow(): void {
    const pos = this.#props.getPos();
    if (typeof pos !== "number") return;
    const { state, dispatch } = this.#props.editor.view;
    const $pos = state.doc.resolve(pos);
    dispatch(state.tr.setSelection(NodeSelection.create(state.doc, $pos.before($pos.depth))));
    this.#props.editor.view.focus();
  }

  /** The text cursor is in this figure's own caption: its empty line shows the grey hint. */
  #caretIn(): boolean {
    let pos: number | undefined;
    try {
      pos = this.#props.getPos();
    } catch {
      return false; // not attached yet
    }
    if (typeof pos !== "number") return false;
    const { from, to } = this.#props.editor.state.selection;
    return from > pos && to < pos + this.#node.nodeSize;
  }

  #render(): void {
    this.contentDOM.classList.toggle("hm-figcap-show", this.#node.content.size > 0 || this.#caretIn());
    const ref = String(this.#node.attrs["ref"] ?? "");
    if (this.#shownRef === ref) return;
    this.#shownRef = ref;
    const fig = editing.figureFor(ref);
    if (!fig) {
      this.#img.textContent = hu.editor.block.figureMissing;
      return;
    }
    this.#img.replaceChildren();
    void loadFigure(fig).then((img) => {
      if (this.#shownRef !== ref) return;
      if (!img) {
        this.#img.textContent = hu.editor.block.figureMissing;
        return;
      }
      const el = document.createElement("img");
      el.src = img.src;
      el.alt = img.alt ?? "";
      el.draggable = false;
      const mm = fig.width_mm;
      if (typeof mm === "number" && mm > 0) el.style.maxWidth = `${Math.round(mm * MM)}px`;
      this.#img.replaceChildren(el);
    });
  }

  update(node: PMNode): boolean {
    if (node.type !== this.#node.type) return false;
    this.#node = node;
    this.#render();
    return true;
  }

  stopEvent(): boolean {
    return false;
  }

  ignoreMutation(m: ViewMutationRecord): boolean {
    if (m.type === "attributes" && m.target === this.contentDOM) return true;
    return !this.contentDOM.contains(m.target);
  }

  destroy(): void {
    this.#off();
    this.#offSelection();
  }
}

export const FigureRowNode = FigureRowBase.extend({
  addNodeView() {
    return (props) => new RowView(props);
  },
});

export const FigureRowItemNode = FigureRowItemBase.extend({
  addNodeView() {
    return (props) => new ItemView(props);
  },
  addKeyboardShortcuts() {
    return {
      Enter: ({ editor }) => leaveCaption(editor),
      Backspace: ({ editor }) => captionEdge(editor.state, "start"),
      Delete: ({ editor }) => captionEdge(editor.state, "end"),
    };
  },
});
