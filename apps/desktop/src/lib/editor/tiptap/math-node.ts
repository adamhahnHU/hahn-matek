/**
 * `mathInline` / `mathDisplay` atom nodes (ADR-003 §2–4). Unfocused: static MathLive markup. On click: ONE live
 * `<math-field>` swaps in; input is normalized over IPC (150 ms debounce) and written back with `setNodeMarkup`,
 * grouped so one formula edit = one undo step. ProseMirror ignores everything inside the node view.
 */
import { mergeAttributes, Node, type Editor, type NodeViewRendererProps } from "@tiptap/core";
import { NodeSelection, TextSelection, type Transaction } from "@tiptap/pm/state";
import { closeHistory } from "@tiptap/pm/history";
import type { Node as PMNode } from "@tiptap/pm/model";
import type { EditorView, NodeView } from "@tiptap/pm/view";
import type { MathfieldElement } from "mathlive";

import { api } from "../../api/commands";
import { mathMarkup } from "../../doc/math";
import { hu } from "../../i18n/hu";
import { editing, type MathViewHandle } from "../editing.svelte";
import { createField, setupField } from "../math/mathlive";

const NORMALIZE_MS = 150;

class MathNodeView implements NodeView, MathViewHandle {
  dom: HTMLElement;
  field: MathfieldElement | null = null;
  owner: Editor | null;
  #node: PMNode;
  #view: EditorView;
  #getPos: () => number | undefined;
  #display: boolean;
  #static: HTMLElement;
  #cleanup: (() => void) | null = null;
  #timer: ReturnType<typeof setTimeout> | null = null;
  /** Last transaction of this editing session (later syncs append to its undo group). */
  #lastTr: Transaction | null = null;
  #seq = 0;

  constructor(props: NodeViewRendererProps, display: boolean) {
    this.#node = props.node;
    this.owner = props.editor;
    this.#view = props.view;
    this.#getPos = props.getPos as () => number | undefined;
    this.#display = display;
    this.dom = document.createElement(display ? "div" : "span");
    this.dom.className = display ? "hm-mnode hm-mnode-display" : "hm-mnode";
    this.dom.contentEditable = "false";
    this.dom.setAttribute("role", "button");
    this.dom.setAttribute("aria-label", hu.editor.editing.formulaAria);
    this.dom.title = hu.editor.block.clickToEdit;
    this.#static = document.createElement("span");
    this.#static.className = "hm-mstatic";
    this.dom.append(this.#static);
    this.#renderStatic();
    this.dom.addEventListener("mousedown", (e) => {
      if (this.field) return;
      e.preventDefault();
      e.stopPropagation();
      this.open();
    });
    editing.views.add(this);
    // A formula just inserted from the ribbon / "+ Képlet" opens right away.
    if (this.#node.attrs["latex"] === "") {
      const pending = editing.claimPending();
      if (pending !== null) queueMicrotask(() => this.open(pending || undefined));
    }
  }

  get display(): boolean {
    return this.#display;
  }

  pos(): number | undefined {
    return this.#getPos();
  }

  #renderStatic(): void {
    const latex = String(this.#node.attrs["latex"] ?? "");
    const markup = latex.trim() ? mathMarkup(latex, this.#display) : null;
    this.#static.classList.toggle("hm-mempty", !markup);
    if (markup) this.#static.innerHTML = markup;
    else this.#static.textContent = hu.editor.editing.emptyFormula;
  }

  open(template?: string): void {
    if (this.field) {
      if (template) this.field.executeCommand(["insert", template, { selectionMode: "placeholder", focus: true }]);
      return;
    }
    editing.setActiveMath(this);
    const mf = createField();
    mf.className = "hm-mfield";
    mf.value = String(this.#node.attrs["latex"] ?? "");
    this.field = mf;
    this.#lastTr = null;
    this.dom.classList.add("hm-mnode-active");
    this.#static.replaceWith(mf);
    this.#cleanup = setupField(mf, {
      onEscape: () => this.close(true),
      onLeave: (dir) => this.close(true, dir === "backward"),
    });
    mf.addEventListener("input", this.#onInput);
    mf.addEventListener("focusin", this.#onFocusIn);
    mf.addEventListener("focusout", this.#onFocusOut);
    requestAnimationFrame(() => {
      mf.focus();
      if (template) mf.executeCommand(["insert", template, { selectionMode: "placeholder", focus: true }]);
      else mf.position = mf.lastOffset;
      this.dom.scrollIntoView({ block: "nearest" });
    });
  }

  #onFocusIn = () => editing.setMathFocus(this, true);

  #onFocusOut = (e: FocusEvent) => {
    const next = e.relatedTarget as HTMLElement | null;
    if (next && this.field?.contains(next)) return;
    editing.setMathFocus(this, false);
  };

  #onInput = () => {
    if (this.#timer) clearTimeout(this.#timer);
    this.#timer = setTimeout(() => this.#sync(), NORMALIZE_MS);
  };

  /** Normalizes the field's value via the backend and stores it in the node. */
  #sync(): void {
    this.#timer = null;
    const mf = this.field;
    if (!mf) return;
    const raw = mf.getValue("latex");
    const seq = ++this.#seq;
    this.#write(raw); // optimistic, keeps autosave current
    void api
      .normalizeMath(raw)
      .then((r) => {
        if (seq === this.#seq) this.#write(r.latex);
      })
      .catch(() => {
        /* keep the raw value; the whole document is normalized again on commit */
      });
  }

  #write(latex: string): void {
    if (latex === this.#node.attrs["latex"]) return;
    const pos = this.#getPos();
    if (pos == null) return;
    const node = this.#view.state.doc.nodeAt(pos);
    if (!node || node.type !== this.#node.type) return;
    let tr = this.#view.state.tr.setNodeMarkup(pos, undefined, { ...node.attrs, latex });
    tr = this.#lastTr ? tr.setMeta("appendedTransaction", this.#lastTr) : closeHistory(tr);
    tr.setMeta("hmMathSync", true);
    this.#lastTr = tr;
    this.#view.dispatch(tr);
  }

  close(restoreFocus: boolean, before = false): void {
    const mf = this.field;
    if (!mf) return;
    if (this.#timer) {
      clearTimeout(this.#timer);
      this.#timer = null;
    }
    const raw = mf.getValue("latex");
    this.#cleanup?.();
    this.#cleanup = null;
    mf.removeEventListener("input", this.#onInput);
    mf.removeEventListener("focusin", this.#onFocusIn);
    mf.removeEventListener("focusout", this.#onFocusOut);
    this.field = null;
    editing.clearActiveMath(this);
    this.dom.classList.remove("hm-mnode-active");
    mf.replaceWith(this.#static);
    if (raw !== this.#node.attrs["latex"]) {
      this.#seq++;
      this.#write(raw);
      void api
        .normalizeMath(raw)
        .then((r) => this.#write(r.latex))
        .catch(() => {});
    }
    this.#renderStatic();
    const pos = this.#getPos();
    if (pos == null) return;
    // An emptied formula disappears (same undo step as its edits).
    if (!raw.trim()) {
      let tr = this.#view.state.tr.delete(pos, pos + this.#node.nodeSize);
      if (this.#lastTr) tr = tr.setMeta("appendedTransaction", this.#lastTr);
      this.#view.dispatch(tr);
      if (restoreFocus) this.#view.focus();
      return;
    }
    if (restoreFocus) {
      const at = before ? pos : pos + this.#node.nodeSize;
      const $pos = this.#view.state.doc.resolve(Math.min(at, this.#view.state.doc.content.size));
      const sel = $pos.parent.inlineContent ? TextSelection.create(this.#view.state.doc, $pos.pos) : NodeSelection.create(this.#view.state.doc, pos);
      this.#view.dispatch(this.#view.state.tr.setSelection(sel));
      this.#view.focus();
    }
    editing.refresh();
  }

  update(node: PMNode): boolean {
    if (node.type !== this.#node.type) return false;
    const changed = node.attrs["latex"] !== this.#node.attrs["latex"];
    this.#node = node;
    if (changed && !this.field) this.#renderStatic();
    return true;
  }

  selectNode(): void {
    this.dom.classList.add("hm-mnode-selected");
  }

  deselectNode(): void {
    this.dom.classList.remove("hm-mnode-selected");
  }

  stopEvent(): boolean {
    return true;
  }

  ignoreMutation(): boolean {
    return true;
  }

  destroy(): void {
    if (this.#timer) clearTimeout(this.#timer);
    this.#cleanup?.();
    if (this.field) editing.clearActiveMath(this);
    this.field = null;
    editing.views.delete(this);
  }
}

function mathNode(name: "mathInline" | "mathDisplay") {
  const display = name === "mathDisplay";
  return Node.create({
    name,
    group: display ? "block" : "inline",
    inline: !display,
    atom: true,
    selectable: true,
    draggable: false,
    addAttributes() {
      return {
        latex: {
          default: "",
          parseHTML: (el: HTMLElement) => el.getAttribute("data-latex") ?? "",
          renderHTML: (attrs: Record<string, unknown>) => ({ "data-latex": attrs["latex"] }),
        },
      };
    },
    parseHTML() {
      return [{ tag: `${display ? "div" : "span"}[data-type="${name}"]` }];
    },
    renderHTML({ HTMLAttributes }) {
      return [display ? "div" : "span", mergeAttributes({ "data-type": name }, HTMLAttributes)];
    },
    renderText() {
      return "▢";
    },
    addNodeView() {
      return (props) => new MathNodeView(props, display);
    },
    addKeyboardShortcuts() {
      return {
        // Enter (or F2) on a selected formula opens it, like double-clicking an equation in Word.
        Enter: () => openSelected(name),
        F2: () => openSelected(name),
      };
    },
  });
}

function openSelected(name: string): boolean {
  const e = editing.editor;
  if (!e) return false;
  const sel = e.state.selection;
  if (!(sel instanceof NodeSelection) || sel.node.type.name !== name) return false;
  for (const v of editing.views) {
    if (v.pos() === sel.from) {
      v.open();
      return true;
    }
  }
  return false;
}

export const MathInline = mathNode("mathInline");
export const MathDisplay = mathNode("mathDisplay");
