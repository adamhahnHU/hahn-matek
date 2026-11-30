/**
 * Active worksheet store (owner: editor workstream).
 *
 * The Feladatbank uses ONLY `addFromBank` / `addManyFromBank` / `itemCount` / `originIds` (Total Commander copy:
 * a snapshot of the bank problem becomes a sheet item, ADR-005 §6). Everything else is the editor's API:
 * the worksheet (title, type, header, layout, group A/B), the active tab, editing state, reorder/delete with undo,
 * B Csoport + Modellmegoldás actions and the debounced autosave. Pure logic lives in `editor/sheet-logic.ts`.
 */
import { api } from "../api/commands";
import type { DocType } from "../bindings/DocType";
import type { Figure } from "../bindings/Figure";
import type { HeaderFlags } from "../bindings/HeaderFlags";
import type { LayoutOptions } from "../bindings/LayoutOptions";
import type { ParityReport } from "../bindings/ParityReport";
import type { Problem } from "../bindings/Problem";
import type { JsonValue } from "../bindings/serde_json/JsonValue";
import type { SheetItem } from "../bindings/SheetItem";
import type { Worksheet } from "../bindings/Worksheet";
import {
  alignGroupB,
  appendFigureRef,
  blankItem,
  insertAt,
  itemFromProblem,
  moveItem,
  moveToGap,
  newId,
  newWorksheet,
  totalPoints,
  type GroupKey,
} from "../editor/sheet-logic";

export type SheetTab = "A" | "B" | "solutions";
export type SaveStatus = "idle" | "saving" | "saved" | "error";

/** Which document of an item is being edited. */
export interface EditTarget {
  group: GroupKey;
  itemId: string;
  field: "content_doc" | "solution_doc";
}

export interface RemovedItem {
  group: GroupKey;
  index: number;
  item: SheetItem;
  /** 1-based task number it had (for the undo bar). */
  number: number;
}

const AUTOSAVE_MS = 800;

class SheetState {
  /** The active worksheet (always present; unsaved until the first change). */
  ws: Worksheet = $state(newWorksheet());
  tab: SheetTab = $state("A");
  /** Which group the Modellmegoldás tab shows. */
  solutionsGroup: GroupKey = $state("group_a");
  /** The one block being edited on the sheet (one Tiptap editor at a time, ADR-003). */
  editing: EditTarget | null = $state(null);
  /** Last B Csoport parity report (not persisted; shown until the next generation). */
  parity: ParityReport | null = $state(null);
  saveStatus: SaveStatus = $state("idle");
  lastSavedAt: string | null = $state(null);
  /** Set by the last delete, for the "Visszavonás" bar. */
  lastRemoved: RemovedItem | null = $state(null);
  /** A items whose statement the teacher changed by hand (swap/variants must not overwrite them silently). Session only. */
  edited: Record<string, true> = $state({});
  /** A items whose B partner was dropped because the A task changed underneath it. Session only. */
  stalePairs: Record<string, true> = $state({});
  /** True once the launch restore has finished (avoids flashing the empty state). */
  ready = $state(false);

  /** Number of tasks on the active (A) sheet — the bank uses it for the "már a lapon" hint. */
  itemCount = $derived(this.ws.doc.group_a.length);
  /** Bank problem ids already copied to group A. */
  originIds: Set<number> = $derived(
    new Set(this.ws.doc.group_a.map((i) => i.origin_problem_id).filter((x): x is number => x != null)),
  );
  totalA = $derived(totalPoints(this.ws.doc.group_a));
  totalB = $derived(totalPoints(this.ws.doc.group_b));

  #saveTimer: ReturnType<typeof setTimeout> | null = null;
  #saving: Promise<void> | null = null;
  #dirty = false;
  #restoreStarted = false;

  // ---------------------------------------------------------------------------------------------------------------
  // Bank contract

  addFromBank(problem: Problem): void {
    this.addManyFromBank([problem]);
  }

  addManyFromBank(problems: Problem[], at?: number): void {
    if (!problems.length) return;
    const items = problems.map(itemFromProblem);
    const list = this.ws.doc.group_a;
    this.ws.doc.group_a = insertAt(list, at ?? list.length, items);
    if (this.tab !== "A") this.tab = "A";
    this.touch();
  }

  /** Appends ready-made items (inbox approval, composer) to group A with fresh ids; returns the first 1-based number and the ids. */
  addItems(items: SheetItem[]): { first: number; ids: string[] } {
    const list = this.ws.doc.group_a;
    const first = list.length + 1;
    const fresh = items.map((i) => ({ ...(JSON.parse(JSON.stringify(i)) as SheetItem), id: newId() }));
    this.ws.doc.group_a = insertAt(list, list.length, fresh);
    if (this.tab !== "A") this.tab = "A";
    this.touch();
    return { first, ids: fresh.map((i) => i.id) };
  }

  /**
   * Swaps one item for another in place, keeping its position (variants, composer swaps). The id of `item` is kept.
   * Replacing an A task makes its B partner stale: the partner is dropped (and remembered in `stalePairs` for a
   * Hungarian note on the B tab). Returns true when a B partner was dropped.
   */
  replaceItem(group: GroupKey, id: string, item: SheetItem): boolean {
    const i = this.indexOf(group, id);
    if (i < 0) return false;
    const list = [...this.ws.doc[group]];
    list[i] = JSON.parse(JSON.stringify(item)) as SheetItem;
    this.ws.doc[group] = list;
    if (this.editing?.itemId === id) this.editing = null;
    let dropped = false;
    if (group === "group_a") {
      delete this.edited[id];
      if (this.pairOf(id)) {
        this.ws.doc.group_b = this.ws.doc.group_b.filter((b) => b.pair_id !== id);
        this.stalePairs[id] = true;
        dropped = true;
      }
    }
    this.touch();
    return dropped;
  }

  #markEdited(group: GroupKey, id: string): void {
    if (group === "group_a") this.edited[id] = true;
  }

  // ---------------------------------------------------------------------------------------------------------------
  // Items

  items(group: GroupKey): SheetItem[] {
    return this.ws.doc[group];
  }

  find(group: GroupKey, id: string): SheetItem | undefined {
    return this.ws.doc[group].find((i) => i.id === id);
  }

  indexOf(group: GroupKey, id: string): number {
    return this.ws.doc[group].findIndex((i) => i.id === id);
  }

  /** Adds an empty task (at the end or at a gap) and opens it for editing. */
  addBlank(group: GroupKey = "group_a", at?: number): SheetItem {
    const it = blankItem();
    const list = this.ws.doc[group];
    this.ws.doc[group] = insertAt(list, at ?? list.length, [it]);
    this.editing = { group, itemId: it.id, field: "content_doc" };
    this.touch();
    return it;
  }

  move(group: GroupKey, id: string, delta: -1 | 1): void {
    const i = this.indexOf(group, id);
    if (i < 0) return;
    this.ws.doc[group] = moveItem(this.ws.doc[group], i, i + delta);
    this.#afterReorder(group);
  }

  /** Drag-reorder: move an item to an insertion gap (0 … length). */
  moveToGap(group: GroupKey, id: string, gap: number): void {
    const i = this.indexOf(group, id);
    if (i < 0) return;
    this.ws.doc[group] = moveToGap(this.ws.doc[group], i, gap);
    this.#afterReorder(group);
  }

  #afterReorder(group: GroupKey): void {
    if (group === "group_a") this.ws.doc.group_b = alignGroupB(this.ws.doc.group_a, this.ws.doc.group_b);
    this.touch();
  }

  removeItem(group: GroupKey, id: string): void {
    const index = this.indexOf(group, id);
    if (index < 0) return;
    const item = this.ws.doc[group][index]!;
    this.ws.doc[group] = this.ws.doc[group].filter((i) => i.id !== id);
    if (this.editing?.itemId === id) this.editing = null;
    this.lastRemoved = { group, index, item: JSON.parse(JSON.stringify(item)) as SheetItem, number: index + 1 };
    this.touch();
  }

  undoRemove(): void {
    const r = this.lastRemoved;
    if (!r) return;
    this.ws.doc[r.group] = insertAt(this.ws.doc[r.group], r.index, [r.item]);
    if (r.group === "group_a") this.ws.doc.group_b = alignGroupB(this.ws.doc.group_a, this.ws.doc.group_b);
    this.lastRemoved = null;
    this.touch();
  }

  setPoints(group: GroupKey, id: string, points: number | null): void {
    const it = this.find(group, id);
    if (!it || it.points === points) return;
    it.points = points;
    this.touch();
  }

  setDoc(group: GroupKey, id: string, field: "content_doc" | "solution_doc", doc: JsonValue): void {
    const it = this.find(group, id);
    if (!it) return;
    if (field === "content_doc" && JSON.stringify(it[field]) !== JSON.stringify(doc)) this.#markEdited(group, id);
    it[field] = doc;
    this.touch();
  }

  /** Adds a parametric figure to an item and references it at the end of its statement. */
  addFigure(group: GroupKey, id: string, figure: Figure, field: "content_doc" | "solution_doc" = "content_doc"): void {
    const it = this.find(group, id);
    if (!it) return;
    this.#markEdited(group, id);
    it.diagrams = [...it.diagrams, figure];
    it[field] = appendFigureRef(it[field] ?? { type: "doc", content: [] }, figure.id);
    this.touch();
  }

  /** Registers a figure on the item without touching its document (the open editor inserts the node itself). */
  registerFigure(group: GroupKey, id: string, figure: Figure): void {
    const it = this.find(group, id);
    if (!it) return;
    it.diagrams = [...it.diagrams.filter((f) => f.id !== figure.id), figure];
    this.touch();
  }

  replaceFigure(group: GroupKey, id: string, figure: Figure): void {
    const it = this.find(group, id);
    if (!it) return;
    this.#markEdited(group, id);
    it.diagrams = it.diagrams.map((f) => (f.id === figure.id ? figure : f));
    this.touch();
  }

  startEditing(target: EditTarget): void {
    this.editing = target;
  }

  stopEditing(): void {
    this.editing = null;
  }

  isEditing(group: GroupKey, id: string, field: EditTarget["field"] = "content_doc"): boolean {
    const e = this.editing;
    return !!e && e.group === group && e.itemId === id && e.field === field;
  }

  // ---------------------------------------------------------------------------------------------------------------
  // Header form

  setTitle(title: string): void {
    this.ws.title = title;
    this.touch();
  }

  setDocType(t: DocType): void {
    this.ws.doc_type = t;
    this.touch();
  }

  setHeader(key: keyof HeaderFlags, on: boolean): void {
    this.ws.doc.header[key] = on;
    this.touch();
  }

  setLayout(key: keyof LayoutOptions, on: boolean): void {
    if (this.ws.doc.layout[key] === on) return;
    this.ws.doc.layout[key] = on;
    this.touch();
  }

  setSubtitle(s: string): void {
    this.ws.doc.subtitle = s;
    this.touch();
  }

  setDate(s: string): void {
    this.ws.doc.date = s;
    this.touch();
  }

  // ---------------------------------------------------------------------------------------------------------------
  // B Csoport

  /** Replaces group B with a freshly generated set. */
  setGroupB(items: SheetItem[], parity: ParityReport | null): void {
    this.ws.doc.group_b = alignGroupB(this.ws.doc.group_a, items);
    this.stalePairs = {};
    this.parity = parity;
    this.touch();
  }

  /** Inserts or replaces the B pair of one A item. */
  upsertPair(item: SheetItem): void {
    const list = this.ws.doc.group_b;
    const i = list.findIndex((b) => b.pair_id != null && b.pair_id === item.pair_id);
    this.ws.doc.group_b = alignGroupB(this.ws.doc.group_a, i >= 0 ? list.map((b, j) => (j === i ? item : b)) : [...list, item]);
    if (item.pair_id) delete this.stalePairs[item.pair_id];
    this.touch();
  }

  pairOf(aId: string): SheetItem | undefined {
    return this.ws.doc.group_b.find((b) => b.pair_id === aId);
  }

  // ---------------------------------------------------------------------------------------------------------------
  // Worksheet lifecycle & autosave

  /** Launch: restore the latest draft (once). */
  async restore(): Promise<void> {
    if (this.#restoreStarted) return;
    this.#restoreStarted = true;
    try {
      const draft = await api.latestDraft();
      // Only adopt it if the teacher has not started a new sheet meanwhile.
      if (draft && !this.#dirty && this.ws.id == null && this.ws.doc.group_a.length === 0) this.#load(draft);
    } catch (err) {
      console.warn("latest_draft failed", err);
    } finally {
      this.ready = true;
    }
  }

  #load(w: Worksheet): void {
    w.doc.group_b = alignGroupB(w.doc.group_a, w.doc.group_b);
    this.ws = w;
    this.tab = "A";
    this.editing = null;
    this.parity = null;
    this.edited = {};
    this.stalePairs = {};
    this.lastRemoved = null;
    this.saveStatus = w.id != null ? "saved" : "idle";
    this.lastSavedAt = w.updated_at;
    this.#dirty = false;
  }

  async newSheet(): Promise<void> {
    await this.flush();
    this.#load(newWorksheet());
  }

  async open(id: number): Promise<Worksheet> {
    await this.flush();
    const w = await api.getWorksheet(id);
    this.#load(w);
    return w;
  }

  async duplicate(id: number): Promise<Worksheet> {
    await this.flush();
    const w = await api.duplicateWorksheet(id);
    this.#load(w);
    return w;
  }

  async remove(id: number): Promise<void> {
    await api.deleteWorksheet(id);
    if (this.ws.id === id) this.#load(newWorksheet());
  }

  /** Marks the sheet changed and schedules a debounced save. */
  touch(): void {
    this.#dirty = true;
    if (this.#saveTimer) clearTimeout(this.#saveTimer);
    this.#saveTimer = setTimeout(() => void this.save(), AUTOSAVE_MS);
  }

  /** Saves now if there are unsaved changes (before switching sheets, exporting, closing). */
  async flush(): Promise<void> {
    if (this.#saveTimer) {
      clearTimeout(this.#saveTimer);
      this.#saveTimer = null;
    }
    if (this.#saving) await this.#saving;
    if (this.#dirty) await this.save();
  }

  async save(): Promise<void> {
    if (this.#saving) {
      // A save is in flight: the next touch()/flush() picks up what changed meanwhile.
      await this.#saving;
      if (this.#dirty) this.touch();
      return;
    }
    this.#saveTimer = null;
    this.#dirty = false;
    this.saveStatus = "saving";
    const ws = this.ws;
    const snapshot = JSON.parse(JSON.stringify(ws)) as Worksheet;
    this.#saving = (async () => {
      try {
        const saved = await api.saveWorksheet(snapshot);
        // The teacher may have switched sheets meanwhile; only adopt ids for the same sheet.
        if (this.ws.uuid === saved.uuid) {
          this.ws.id = saved.id;
          this.ws.updated_at = saved.updated_at;
        }
        this.lastSavedAt = saved.updated_at;
        this.saveStatus = this.#dirty ? "saving" : "saved";
      } catch (err) {
        console.warn("save_worksheet failed", err);
        this.#dirty = true;
        this.saveStatus = "error";
        if (this.#saveTimer) clearTimeout(this.#saveTimer);
        this.#saveTimer = setTimeout(() => void this.save(), 5000);
      } finally {
        this.#saving = null;
      }
    })();
    await this.#saving;
  }
}

export const sheet = new SheetState();
