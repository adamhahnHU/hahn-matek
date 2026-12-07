/**
 * `figure { ref, widthMm?, align? }` block atom: shows the item's figure (parametric SVG or uploaded image),
 * aligned left / center / right (default center, matching PDF & Word). Clicking selects the figure and reveals
 * intuitive size presets, mm −/+ controls, corner drag-resize, alignment buttons, parametric edit, and delete.
 */
import { Node, type NodeViewRendererProps } from "@tiptap/core";
import type { Node as PMNode } from "@tiptap/pm/model";
import type { NodeView } from "@tiptap/pm/view";

import type { Figure } from "../../bindings/Figure";
import type { FigureAlign } from "../../doc/doc";
import { loadFigure } from "../../doc/figures";
import { hu } from "../../i18n/hu";
import { editing } from "../editing.svelte";

const MM = 96 / 25.4;
const MIN_WIDTH_MM = 25;
const MAX_WIDTH_MM = 170;
const PRESETS: { id: "small" | "medium" | "large" | "full"; mm: number }[] = [
  { id: "small", mm: 45 },
  { id: "medium", mm: 75 },
  { id: "large", mm: 115 },
  { id: "full", mm: 165 },
];

function clampMm(v: number): number {
  return Math.max(MIN_WIDTH_MM, Math.min(MAX_WIDTH_MM, Math.round(v)));
}

class FigureView implements NodeView {
  dom: HTMLElement;
  #box: HTMLElement;
  #imgHost: HTMLElement;
  #toolbar: HTMLElement;
  #sizeLabel: HTMLElement;
  #node: PMNode;
  #props: NodeViewRendererProps;
  #off: () => void;
  #shown: Figure | undefined | null = null;
  #selected = false;

  constructor(props: NodeViewRendererProps) {
    this.#props = props;
    this.#node = props.node;
    this.dom = document.createElement("div");
    this.dom.className = "hm-figwrap";
    this.dom.contentEditable = "false";

    this.#box = document.createElement("figure");
    this.#box.className = "hm-fignode";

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

    this.dom.appendChild(this.#box);
    this.dom.appendChild(this.#toolbar);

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
    const attrW = this.#node.attrs["widthMm"];
    if (typeof attrW === "number" && Number.isFinite(attrW) && attrW >= MIN_WIDTH_MM) return clampMm(attrW);
    const figW = this.#figure()?.width_mm;
    if (typeof figW === "number" && Number.isFinite(figW) && figW >= MIN_WIDTH_MM) return clampMm(figW);
    return 75;
  }

  #align(): FigureAlign {
    const a = this.#node.attrs["align"];
    return a === "left" || a === "right" ? a : "center";
  }

  #updateAttrs(patch: Record<string, unknown>): void {
    const pos = this.#props.getPos();
    if (typeof pos !== "number") return;
    const { state, dispatch } = this.#props.editor.view;
    const tr = state.tr.setNodeMarkup(pos, undefined, { ...this.#node.attrs, ...patch });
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

  #startDragResize(e: MouseEvent): void {
    e.preventDefault();
    e.stopPropagation();
    const startX = e.clientX;
    const startPx = this.#box.getBoundingClientRect().width;
    const align = this.#align();
    const dir = align === "right" ? -1 : 1;
    const mult = align === "center" ? 2 : 1;

    const onMove = (ev: MouseEvent) => {
      const dx = (ev.clientX - startX) * dir * mult;
      const nextPx = Math.max(MIN_WIDTH_MM * MM, Math.min(520, startPx + dx));
      const nextMm = clampMm(nextPx / MM);
      this.#box.style.width = `${Math.min(520, nextMm * MM)}px`;
      this.#sizeLabel.textContent = `${nextMm} mm`;
    };
    const onUp = (ev: MouseEvent) => {
      window.removeEventListener("mousemove", onMove);
      window.removeEventListener("mouseup", onUp);
      const dx = (ev.clientX - startX) * dir * mult;
      const nextPx = Math.max(MIN_WIDTH_MM * MM, Math.min(520, startPx + dx));
      const nextMm = clampMm(Math.round(nextPx / MM / 5) * 5);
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

    const makeBtn = (label: string, active: boolean, onClick: () => void, danger = false, title = ""): HTMLButtonElement => {
      const btn = document.createElement("button");
      btn.type = "button";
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

    this.#toolbar.appendChild(sep());

    if (fig?.kind === "parametric") {
      this.#toolbar.appendChild(
        makeBtn(b.figureEdit, false, () => editing.onEditFigure?.(fig.id)),
      );
    }
    this.#toolbar.appendChild(makeBtn(b.figureDelete, false, () => this.#deleteFigure(), true));
  }

  #applyLayout(): void {
    const w = this.#widthMm();
    const align = this.#align();
    this.#box.style.width = `${Math.min(520, w * MM)}px`;
    this.dom.dataset["align"] = align;
    this.dom.classList.toggle("hm-figwrap-selected", this.#selected);
    this.#box.classList.toggle("hm-fignode-selected", this.#selected);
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

  ignoreMutation(): boolean {
    return true;
  }

  destroy(): void {
    this.#off();
  }
}

export const FigureNode = Node.create({
  name: "figure",
  group: "block",
  atom: true,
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
    };
  },
  parseHTML() {
    return [{ tag: "figure[data-ref]" }];
  },
  renderHTML({ HTMLAttributes }) {
    return ["figure", HTMLAttributes];
  },
  addNodeView() {
    return (props) => new FigureView(props);
  },
});
