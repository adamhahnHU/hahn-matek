/**
 * The one active editing session on the sheet (ADR-003: one Tiptap editor, at most one live `<math-field>`).
 * Shared by `BlockEditor.svelte` (owns the Tiptap instance), the math/figure node views and `MathRibbon.svelte`.
 */
import type { Editor } from "@tiptap/core";
import type { MathfieldElement } from "mathlive";

import type { Figure } from "../bindings/Figure";

/** What a math node view exposes to the controller. */
export interface MathViewHandle {
  field: MathfieldElement | null;
  /** Closes the live field; `restoreFocus` puts the text cursor next to the formula. */
  close(restoreFocus: boolean): void;
  open(template?: string): void;
  pos(): number | undefined;
}

export interface Marks {
  bold: boolean;
  italic: boolean;
  underline: boolean;
  orderedList: boolean;
  bulletList: boolean;
  canUndo: boolean;
  canRedo: boolean;
}

const NO_MARKS: Marks = { bold: false, italic: false, underline: false, orderedList: false, bulletList: false, canUndo: false, canRedo: false };

class EditingController {
  editor: Editor | null = $state.raw(null);
  /** The math node view whose live field is open. */
  activeMath: MathViewHandle | null = $state.raw(null);
  marks: Marks = $state(NO_MARKS);
  /** Remembered ribbon group. */
  ribbonGroup = $state("structures");
  /** Figures of the item being edited (lookup for figure node views). */
  figures: Figure[] = $state.raw([]);
  /** Called by the host when the session should end (Kész / Esc / click outside). */
  onCommit: (() => void) | null = null;
  /** Called by figure node views on click: re-open a parametric figure in the Diagram Studio. */
  onEditFigure: ((ref: string) => void) | null = null;

  /** A ribbon insert waiting for the freshly created empty formula to open. */
  #pendingTemplate: string | null = null;
  #figureListeners = new Set<() => void>();
  readonly views = new Set<MathViewHandle>();

  attach(editor: Editor): void {
    this.editor = editor;
    this.refresh();
  }

  detach(editor: Editor): void {
    if (this.editor !== editor) return;
    this.activeMath?.close(false);
    this.activeMath = null;
    this.editor = null;
    this.onCommit = null;
    this.onEditFigure = null;
    this.views.clear();
    this.marks = NO_MARKS;
  }

  refresh(): void {
    const e = this.editor;
    if (!e) return;
    this.marks = {
      bold: e.isActive("bold"),
      italic: e.isActive("italic"),
      underline: e.isActive("underline"),
      orderedList: e.isActive("orderedList"),
      bulletList: e.isActive("bulletList"),
      canUndo: e.can().undo(),
      canRedo: e.can().redo(),
    };
  }

  setActiveMath(view: MathViewHandle): void {
    if (this.activeMath && this.activeMath !== view) this.activeMath.close(false);
    this.activeMath = view;
  }

  clearActiveMath(view: MathViewHandle): void {
    if (this.activeMath === view) this.activeMath = null;
  }

  /** Ribbon: insert a template into the open formula, or create a new formula with it. */
  insertMath(template: string, display = false): void {
    const mf = this.activeMath?.field;
    if (mf) {
      mf.executeCommand(["insert", template, { selectionMode: "placeholder", focus: true }]);
      mf.focus();
      return;
    }
    this.newFormula(display, template);
  }

  /** `[ + Képlet ]` / `[ + Kiemelt képlet ]`: inserts an empty formula at the cursor and opens it. */
  newFormula(display: boolean, template?: string): void {
    const e = this.editor;
    if (!e) return;
    this.#pendingTemplate = template ?? "";
    const ok = e
      .chain()
      .focus()
      .insertContent({ type: display ? "mathDisplay" : "mathInline", attrs: { latex: "" } })
      .run();
    if (!ok) this.#pendingTemplate = null;
  }

  /** Node views: a new empty formula claims the pending ribbon insert (opens itself with it). */
  claimPending(): string | null {
    const t = this.#pendingTemplate;
    this.#pendingTemplate = null;
    return t;
  }

  /** Inserts a figure reference at the cursor of the open editor (returns false when no editor is open). */
  insertFigure(ref: string): boolean {
    const e = this.editor;
    if (!e) return false;
    return e.chain().focus().insertContent({ type: "figure", attrs: { ref } }).run();
  }

  command(name: "bold" | "italic" | "underline" | "orderedList" | "bulletList" | "undo" | "redo"): void {
    const e = this.editor;
    if (!e) return;
    this.activeMath?.close(false);
    const c = e.chain().focus();
    if (name === "bold") c.toggleBold().run();
    else if (name === "italic") c.toggleItalic().run();
    else if (name === "underline") c.toggleUnderline().run();
    else if (name === "orderedList") c.toggleOrderedList().run();
    else if (name === "bulletList") c.toggleBulletList().run();
    else if (name === "undo") c.undo().run();
    else c.redo().run();
    this.refresh();
  }

  figureFor(ref: string): Figure | undefined {
    return this.figures.find((f) => f.id === ref);
  }

  setFigures(figs: Figure[]): void {
    this.figures = figs;
    for (const l of this.#figureListeners) l();
  }

  onFiguresChanged(cb: () => void): () => void {
    this.#figureListeners.add(cb);
    return () => this.#figureListeners.delete(cb);
  }

  commit(): void {
    this.activeMath?.close(false);
    this.onCommit?.();
  }
}

export const editing = new EditingController();
