/**
 * `figure { ref, widthMm? }` block atom: shows the item's figure (parametric SVG re-rendered from its spec, or an
 * asset image). Clicking a parametric figure re-opens it in the Diagram Studio.
 */
import { Node, type NodeViewRendererProps } from "@tiptap/core";
import type { Node as PMNode } from "@tiptap/pm/model";
import type { NodeView } from "@tiptap/pm/view";

import type { Figure } from "../../bindings/Figure";
import { loadFigure } from "../../doc/figures";
import { hu } from "../../i18n/hu";
import { editing } from "../editing.svelte";

const MM = 96 / 25.4;

class FigureView implements NodeView {
  dom: HTMLElement;
  #node: PMNode;
  #off: () => void;
  #shown: Figure | undefined | null = null;

  constructor(props: NodeViewRendererProps) {
    this.#node = props.node;
    this.dom = document.createElement("figure");
    this.dom.className = "hm-fignode";
    this.dom.contentEditable = "false";
    this.dom.addEventListener("mousedown", (e) => {
      const fig = this.#figure();
      if (fig?.kind !== "parametric") return;
      e.preventDefault();
      e.stopPropagation();
      editing.onEditFigure?.(fig.id);
    });
    this.#off = editing.onFiguresChanged(() => this.#render());
    this.#render();
  }

  #figure(): Figure | undefined {
    return editing.figureFor(String(this.#node.attrs["ref"] ?? ""));
  }

  #render(): void {
    const fig = this.#figure();
    if (fig === this.#shown) return;
    this.#shown = fig;
    const widthMm = (this.#node.attrs["widthMm"] as number | null) ?? fig?.width_mm ?? 70;
    this.dom.style.width = `${Math.min(520, widthMm * MM)}px`;
    this.dom.classList.toggle("hm-fignode-editable", fig?.kind === "parametric");
    this.dom.title = fig?.kind === "parametric" ? hu.editor.block.figureEditTitle : "";
    if (!fig) {
      this.dom.textContent = hu.editor.block.figureMissing;
      return;
    }
    this.dom.replaceChildren();
    void loadFigure(fig).then((img) => {
      if (this.#shown !== fig) return;
      if (!img) {
        this.dom.textContent = hu.editor.block.figureMissing;
        return;
      }
      const el = document.createElement("img");
      el.src = img.src;
      el.alt = img.alt ?? "";
      el.draggable = false;
      this.dom.replaceChildren(el);
    });
  }

  update(node: PMNode): boolean {
    if (node.type !== this.#node.type) return false;
    this.#node = node;
    this.#shown = null;
    this.#render();
    return true;
  }

  selectNode(): void {
    this.dom.classList.add("hm-fignode-selected");
  }

  deselectNode(): void {
    this.dom.classList.remove("hm-fignode-selected");
  }

  stopEvent(e: Event): boolean {
    return e.type === "mousedown" && this.#figure()?.kind === "parametric";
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
  draggable: false,
  addAttributes() {
    return {
      ref: { default: "", parseHTML: (el: HTMLElement) => el.getAttribute("data-ref") ?? "", renderHTML: (a: Record<string, unknown>) => ({ "data-ref": a["ref"] }) },
      widthMm: { default: null, renderHTML: () => ({}) },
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
