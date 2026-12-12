/**
 * The one active editing session on the sheet (ADR-003: one Tiptap editor, at most one live `<math-field>`).
 * Shared by `BlockEditor.svelte` (owns the Tiptap instance), the math/figure node views and `MathRibbon.svelte`.
 */
import type { Editor } from "@tiptap/core";
import type { MathfieldElement } from "mathlive";

import type { Figure } from "../bindings/Figure";
import { resolveTarget, type InsertTarget } from "./target";

/** What a math node view exposes to the controller. */
export interface MathViewHandle {
  field: MathfieldElement | null;
  /** The text editor this formula lives in. */
  owner: Editor | null;
  /** `true` for block `Kiemelt képlet`, `false` for inline `Képlet`. */
  readonly display: boolean;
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
  inTable: boolean;
  tableHeader: boolean;
  canDeleteRow: boolean;
  canDeleteCol: boolean;
  canUndo: boolean;
  canRedo: boolean;
}

const NO_MARKS: Marks = {
  bold: false,
  italic: false,
  underline: false,
  orderedList: false,
  bulletList: false,
  inTable: false,
  tableHeader: false,
  canDeleteRow: false,
  canDeleteCol: false,
  canUndo: false,
  canRedo: false,
};

function currentTableInfo(e: Editor): { rows: number; cols: number; hasHeader: boolean } | null {
  const from = e.state?.selection?.$from;
  if (!from) return null;
  for (let d = from.depth; d > 0; d--) {
    const node = from.node(d);
    if (node.type.name === "table") {
      const rows = node.childCount;
      const firstRow = rows > 0 ? node.child(0) : null;
      const cols = firstRow ? firstRow.childCount : 0;
      const hasHeader = !!firstRow && cols > 0 && firstRow.child(0).type.name === "tableHeader";
      return { rows, cols, hasHeader };
    }
  }
  return null;
}

class EditingController {
  editor: Editor | null = $state.raw(null);
  /** The math node view whose live field is open. */
  activeMath: MathViewHandle | null = $state.raw(null);
  marks: Marks = $state(NO_MARKS);
  /** True while the open formula field has the keyboard focus. */
  mathFocused = $state(false);
  /** The teacher explicitly opened the formula tools (Jelek). */
  toolsOpen = $state(false);
  /** Remembered ribbon group. */
  ribbonGroup = $state("structures");
  /** Figures of the item being edited (lookup for figure node views). */
  figures: Figure[] = $state.raw([]);
  /** Called by the host when the session should end (Kész / Esc / click outside). */
  onCommit: (() => void) | null = null;
  /** Called by figure node views on click: re-open a parametric figure in the Diagram Studio. */
  onEditFigure: ((ref: string) => void) | null = null;
  /** „Átrajzolás szerkeszthető ábrává” on a picture (ADR-031 §4). */
  onRedrawFigure: ((ref: string) => void) | null = null;
  /** Called by the Eszköztár "Kép" button to pick, upload and insert an external image at cursor. */
  onUploadImage: (() => void) | null = $state.raw(null);

  /** A ribbon insert waiting for the freshly created empty formula to open. */
  #pendingTemplate: string | null = null;
  #figureListeners = new Set<() => void>();
  readonly views = new Set<MathViewHandle>();

  /** What a ribbon action would apply to right now. */
  get target(): InsertTarget {
    const m = this.activeMath;
    return resolveTarget({
      editor: this.editor,
      math: m ? { owner: m.owner, connected: !!m.field?.isConnected } : null,
      mathFocused: this.mathFocused,
    });
  }

  /** Whether the currently focused formula is display (`true`), inline (`false`), or none (`null`). */
  get activeMathDisplay(): boolean | null {
    return this.target === "math" && this.activeMath ? this.activeMath.display : null;
  }

  attach(editor: Editor): void {
    // Another editor was still attached (the new one mounted first): nothing of it may stay reachable.
    if (this.editor && this.editor !== editor) this.#reset();
    this.editor = editor;
    this.refresh();
  }

  detach(editor: Editor): void {
    if (this.editor !== editor) {
      // A late cleanup of an editor that was already replaced: drop only what still points at it.
      if (this.activeMath?.owner === editor) this.#dropMath();
      for (const v of [...this.views]) if (v.owner === editor) this.views.delete(v);
      return;
    }
    this.#reset();
    this.editor = null;
    this.toolsOpen = false;
  }

  #dropMath(): void {
    const m = this.activeMath;
    this.activeMath = null;
    this.mathFocused = false;
    m?.close(false);
  }

  #reset(): void {
    this.#dropMath();
    this.#pendingTemplate = null;
    this.onCommit = null;
    this.onEditFigure = null;
    this.onRedrawFigure = null;
    this.onUploadImage = null;
    this.views.clear();
    this.marks = NO_MARKS;
  }

  refresh(): void {
    const e = this.editor;
    if (!e) return;
    const tbl = currentTableInfo(e);
    this.marks = {
      bold: e.isActive("bold"),
      italic: e.isActive("italic"),
      underline: e.isActive("underline"),
      orderedList: e.isActive("orderedList"),
      bulletList: e.isActive("bulletList"),
      inTable: tbl !== null,
      tableHeader: tbl?.hasHeader ?? false,
      canDeleteRow: !!tbl && tbl.rows > 1,
      canDeleteCol: !!tbl && tbl.cols > 1,
      canUndo: e.can().undo(),
      canRedo: e.can().redo(),
    };
  }

  setActiveMath(view: MathViewHandle): void {
    if (this.activeMath && this.activeMath !== view) this.activeMath.close(false);
    this.activeMath = view;
    this.mathFocused = true;
  }

  clearActiveMath(view: MathViewHandle): void {
    if (this.activeMath === view) {
      this.activeMath = null;
      this.mathFocused = false;
    }
  }

  /** Focus events of the open `<math-field>`; the ribbon never takes focus, so a blur means "somewhere else". */
  setMathFocus(view: MathViewHandle, focused: boolean): void {
    if (this.activeMath === view) this.mathFocused = focused;
  }

  /** Ribbon: insert a template into the open formula, or create a new formula with it. */
  insertMath(template: string, display = false): void {
    const target = this.target;
    if (target === "none") return;
    const mf = target === "math" ? this.activeMath?.field : null;
    if (mf) {
      mf.executeCommand(["insert", template, { selectionMode: "placeholder", focus: true }]);
      mf.focus();
      return;
    }
    this.newFormula(display, template);
  }

  /** `[ Képlet ]` / `[ Kiemelt képlet ]`: inserts an empty formula at the cursor and opens it. */
  newFormula(display: boolean, template?: string): void {
    const e = this.editor;
    if (!e) return;
    // Display math is a block node; inside a table cell fall back to inline math so tables never break.
    const actualDisplay = display && !this.marks.inTable;
    if (!template && this.target === "math" && this.activeMath) {
      if (this.activeMath.display === actualDisplay) {
        this.activeMath.field?.focus();
        return;
      }
      this.activeMath.close(true);
    }
    this.#pendingTemplate = template ?? "";
    const ok = e
      .chain()
      .focus()
      .insertContent({ type: actualDisplay ? "mathDisplay" : "mathInline", attrs: { latex: "" } })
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
  insertFigure(ref: string, widthMm?: number | null): boolean {
    const e = this.editor;
    if (!e) return false;
    this.activeMath?.close(false);
    const attrs: Record<string, unknown> = { ref };
    if (typeof widthMm === "number") attrs["widthMm"] = widthMm;
    return e.chain().focus().insertContent({ type: "figure", attrs }).run();
  }

  /** Inserts a clean table and guarantees a trailing paragraph after it so the cursor never gets trapped. */
  insertTable(rows: number, cols: number, withHeaderRow: boolean): void {
    const e = this.editor;
    if (!e) return;
    this.activeMath?.close(false);
    const r = Math.max(1, Math.min(12, Math.round(rows)));
    const c = Math.max(1, Math.min(8, Math.round(cols)));
    e.chain().focus().insertTable({ rows: r, cols: c, withHeaderRow }).run();
    const doc = e.state.doc;
    if (doc.lastChild?.type.name === "table") {
      const endPos = doc.content.size;
      const para = e.schema.nodes["paragraph"]?.create();
      if (para) e.view.dispatch(e.state.tr.insert(endPos, para));
    }
    this.refresh();
  }

  /** Safe table editing commands from the contextual table bar. */
  tableCommand(
    action: "addRowAfter" | "deleteRow" | "addColumnAfter" | "deleteColumn" | "toggleHeaderRow" | "deleteTable",
  ): void {
    const e = this.editor;
    if (!e) return;
    this.activeMath?.close(false);
    const tbl = currentTableInfo(e);
    if (!tbl) return;
    if (action === "deleteRow" && tbl.rows <= 1) return;
    if (action === "deleteColumn" && tbl.cols <= 1) return;
    const ch = e.chain().focus();
    if (action === "addRowAfter") ch.addRowAfter().run();
    else if (action === "deleteRow") ch.deleteRow().run();
    else if (action === "addColumnAfter") ch.addColumnAfter().run();
    else if (action === "deleteColumn") ch.deleteColumn().run();
    else if (action === "toggleHeaderRow") ch.toggleHeaderRow().run();
    else ch.deleteTable().run();
    this.refresh();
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
