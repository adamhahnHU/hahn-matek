/**
 * Active worksheet store (owner: editor workstream).
 *
 * The Feladatbank uses ONLY `addFromBank` / `addManyFromBank` / `itemCount` / `originIds` (Total Commander copy:
 * a snapshot of the bank problem becomes a sheet item, ADR-005 §6). Everything else is the editor's API:
 * the worksheet (title, type, header, layout, versions), the active tab, editing state, reorder/delete with undo,
 * version generation + Modellmegoldás actions and the debounced autosave. Pure logic lives in `editor/sheet-logic.ts`.
 *
 * A worksheet has ≥ 1 versions (`doc.groups`); they are addressed by position everywhere in the UI.
 */
import { api } from "../api/commands";
import type { AnswerBlock } from "../bindings/AnswerBlock";
import type { AnswerSpace } from "../bindings/AnswerSpace";
import type { DocType } from "../bindings/DocType";
import type { Figure } from "../bindings/Figure";
import type { HeaderFlags } from "../bindings/HeaderFlags";
import type { HeaderLayout } from "../bindings/HeaderLayout";
import type { LayoutOptions } from "../bindings/LayoutOptions";
import type { ParityReport } from "../bindings/ParityReport";
import type { Problem } from "../bindings/Problem";
import type { JsonValue } from "../bindings/serde_json/JsonValue";
import type { SheetGroup } from "../bindings/SheetGroup";
import type { SheetItem } from "../bindings/SheetItem";
import type { Worksheet } from "../bindings/Worksheet";
import {
  addGroup,
  alignGroup,
  appendFigureRef,
  blankItem,
  figureRefs,
  groupLabel,
  insertAt,
  isGenerated,
  itemFromProblem,
  moveItem,
  moveToGap,
  newGroup,
  newId,
  newWorksheet,
  removeGroup,
  tabAfterRemoval,
  totalPoints,
  type GroupKey,
} from "../editor/sheet-logic";
import { effectiveLayout, resolveDocType } from "../settings/header-logic";
import { printPrefs } from "./print-prefs.svelte";

/** A version's position, or the Modellmegoldás tab. */
export type SheetTab = number | "solutions";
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
  /** The shown version (by position) or the Modellmegoldás tab. */
  tab: SheetTab = $state(0);
  /** Which version the Modellmegoldás tab shows. */
  solutionsGroup: GroupKey = $state(0);
  /** The one block being edited on the sheet (one Tiptap editor at a time, ADR-003). */
  editing: EditTarget | null = $state(null);
  /** Last generation parity report per version id (not persisted; shown until the next generation). */
  parity: Record<string, ParityReport> = $state({});
  saveStatus: SaveStatus = $state("idle");
  lastSavedAt: string | null = $state(null);
  /** Set by the last delete, for the "Visszavonás" bar. */
  lastRemoved: RemovedItem | null = $state(null);
  /** Tasks whose statement the teacher changed by hand (swap/variants must not overwrite them silently). Session only. */
  edited: Record<string, true> = $state({});
  /** Source tasks whose generated partner was dropped because the task changed underneath it. Session only. */
  stalePairs: Record<string, true> = $state({});
  /** True once the launch restore has finished (avoids flashing the empty state). */
  ready = $state(false);

  groups: SheetGroup[] = $derived(this.ws.doc.groups);
  /** The version new tasks go to (the shown version; on the Modellmegoldás tab the one being shown there). */
  activeIndex: GroupKey = $derived(
    Math.max(0, Math.min(this.groups.length - 1, typeof this.tab === "number" ? this.tab : this.solutionsGroup)),
  );
  activeItems: SheetItem[] = $derived(this.groups[this.activeIndex]?.items ?? []);

  /** Number of tasks on the shown version — the bank uses it for the "már a lapon" hint. */
  itemCount = $derived(this.activeItems.length);
  /** Bank problem ids already copied to the shown version. */
  originIds: Set<number> = $derived(new Set(this.activeItems.map((i) => i.origin_problem_id).filter((x): x is number => x != null)));
  totalItems = $derived(this.groups.reduce((n, g) => n + g.items.length, 0));

  #saveTimer: ReturnType<typeof setTimeout> | null = null;
  #saving: Promise<void> | null = null;
  #dirty = false;
  #restoreStarted = false;

  // ---------------------------------------------------------------------------------------------------------------
  // Versions

  /** `null` for a single version, else "A", "B" … */
  label(index: GroupKey): string | null {
    return groupLabel(index, this.groups.length);
  }

  isGenerated(index: GroupKey): boolean {
    return isGenerated(this.groups, index);
  }

  total(index: GroupKey): number {
    return totalPoints(this.groups[index]?.items ?? []);
  }

  selectTab(tab: SheetTab): void {
    // The Modellmegoldás tab starts on the version that was shown.
    if (tab === "solutions" && typeof this.tab === "number") this.solutionsGroup = this.activeIndex;
    this.tab = tab === "solutions" ? tab : Math.max(0, Math.min(this.groups.length - 1, tab));
  }

  /** Adds an empty version (the teacher fills it) and shows it. */
  addEmptyVersion(): number {
    const r = addGroup(this.ws.doc.groups, newGroup());
    this.ws.doc.groups = r.groups;
    this.tab = r.index;
    this.touch();
    return r.index;
  }

  /** Adds a version generated from version `from` (its items carry `pair_id`s) and shows it. */
  addGeneratedVersion(from: GroupKey, items: SheetItem[], parity: ParityReport | null): number {
    const src = this.groups[from];
    const group = newGroup(alignGroup(src?.items ?? [], items), src?.id ?? null);
    const r = addGroup(this.ws.doc.groups, group);
    this.ws.doc.groups = r.groups;
    if (parity) this.parity[group.id] = parity;
    this.tab = r.index;
    this.touch();
    return r.index;
  }

  /** Replaces the items of a generated version with a freshly generated set. */
  setGeneratedItems(index: GroupKey, items: SheetItem[], parity: ParityReport | null): void {
    const g = this.groups[index];
    if (!g) return;
    const src = this.groups.find((x) => x.id === g.generated_from);
    g.items = alignGroup(src?.items ?? [], items);
    for (const it of g.items) if (it.pair_id) delete this.stalePairs[it.pair_id];
    if (parity) this.parity[g.id] = parity;
    else delete this.parity[g.id];
    this.touch();
  }

  /** Removes a version (never the last one); versions generated from it become independent. */
  removeVersion(index: GroupKey): boolean {
    const gone = this.groups[index];
    if (this.groups.length <= 1 || !gone) return false;
    this.editing = null;
    this.lastRemoved = null;
    this.ws.doc.groups = removeGroup(this.ws.doc.groups, index);
    delete this.parity[gone.id];
    this.tab = tabAfterRemoval(index, this.groups.length);
    this.solutionsGroup = Math.min(this.solutionsGroup, this.groups.length - 1);
    this.touch();
    return true;
  }

  /** Inserts or replaces the partner of one source task inside generated version `index`. */
  upsertPair(index: GroupKey, item: SheetItem): void {
    const g = this.groups[index];
    if (!g) return;
    const i = g.items.findIndex((b) => b.pair_id != null && b.pair_id === item.pair_id);
    const src = this.groups.find((x) => x.id === g.generated_from);
    g.items = alignGroup(src?.items ?? [], i >= 0 ? g.items.map((b, j) => (j === i ? item : b)) : [...g.items, item]);
    if (item.pair_id) delete this.stalePairs[item.pair_id];
    this.touch();
  }

  /** The partner of source task `sourceId` inside generated version `index`. */
  pairIn(index: GroupKey, sourceId: string): SheetItem | undefined {
    return this.groups[index]?.items.find((b) => b.pair_id === sourceId);
  }

  /** Versions generated from version `index`. */
  #dependents(index: GroupKey): SheetGroup[] {
    const id = this.groups[index]?.id;
    return id ? this.groups.filter((g) => g.generated_from === id) : [];
  }

  #realign(index: GroupKey): void {
    const src = this.groups[index];
    if (!src) return;
    for (const d of this.#dependents(index)) d.items = alignGroup(src.items, d.items);
  }

  /** Finds the version and position of an item by its id. */
  locate(itemId: string): { group: GroupKey; index: number } | null {
    for (let g = 0; g < this.groups.length; g++) {
      const index = this.groups[g]!.items.findIndex((i) => i.id === itemId);
      if (index >= 0) return { group: g, index };
    }
    return null;
  }

  // ---------------------------------------------------------------------------------------------------------------
  // Bank contract

  addFromBank(problem: Problem): void {
    this.addManyFromBank([problem]);
  }

  addManyFromBank(problems: Problem[], at?: number, group: GroupKey = this.activeIndex): void {
    if (!problems.length) return;
    const items = problems.map(itemFromProblem);
    const g = this.groups[group];
    if (!g) return;
    g.items = insertAt(g.items, at ?? g.items.length, items);
    this.#realign(group);
    this.tab = group;
    this.touch();
  }

  /** Appends ready-made items (inbox approval, composer) to the shown version with fresh ids; returns the first 1-based number and the ids. */
  addItems(items: SheetItem[]): { first: number; ids: string[] } {
    const group = this.activeIndex;
    const g = this.groups[group]!;
    const first = g.items.length + 1;
    const fresh = items.map((i) => ({ ...(JSON.parse(JSON.stringify(i)) as SheetItem), id: newId() }));
    g.items = insertAt(g.items, g.items.length, fresh);
    this.#realign(group);
    this.tab = group;
    this.touch();
    return { first, ids: fresh.map((i) => i.id) };
  }

  /**
   * Swaps one item for another in place, keeping its position (variants, composer swaps). The id of `item` is kept.
   * Replacing a task makes its generated partners stale: they are dropped (and remembered in `stalePairs` for a
   * Hungarian note on the generated versions). Returns true when a partner was dropped.
   */
  replaceItem(group: GroupKey, id: string, item: SheetItem): boolean {
    const g = this.groups[group];
    const i = this.indexOf(group, id);
    if (!g || i < 0) return false;
    const list = [...g.items];
    list[i] = JSON.parse(JSON.stringify(item)) as SheetItem;
    g.items = list;
    if (this.editing?.itemId === id) this.editing = null;
    delete this.edited[id];
    let dropped = false;
    for (const d of this.#dependents(group)) {
      if (d.items.some((b) => b.pair_id === id)) {
        d.items = d.items.filter((b) => b.pair_id !== id);
        dropped = true;
      }
    }
    if (dropped) this.stalePairs[id] = true;
    this.touch();
    return dropped;
  }

  #markEdited(group: GroupKey, id: string): void {
    if (!this.isGenerated(group)) this.edited[id] = true;
  }

  // ---------------------------------------------------------------------------------------------------------------
  // Items

  items(group: GroupKey): SheetItem[] {
    return this.groups[group]?.items ?? [];
  }

  find(group: GroupKey, id: string): SheetItem | undefined {
    return this.items(group).find((i) => i.id === id);
  }

  indexOf(group: GroupKey, id: string): number {
    return this.items(group).findIndex((i) => i.id === id);
  }

  #set(group: GroupKey, items: SheetItem[]): void {
    const g = this.groups[group];
    if (g) g.items = items;
  }

  /** Adds an empty task (at the end or at a gap) and opens it for editing. */
  addBlank(group: GroupKey = this.activeIndex, at?: number): SheetItem {
    const it = blankItem();
    const list = this.items(group);
    this.#set(group, insertAt(list, at ?? list.length, [it]));
    this.#realign(group);
    this.editing = { group, itemId: it.id, field: "content_doc" };
    this.touch();
    return it;
  }

  move(group: GroupKey, id: string, delta: -1 | 1): void {
    const i = this.indexOf(group, id);
    if (i < 0) return;
    this.#set(group, moveItem(this.items(group), i, i + delta));
    this.#afterReorder(group);
  }

  /** Drag-reorder: move an item to an insertion gap (0 … length). */
  moveToGap(group: GroupKey, id: string, gap: number): void {
    const i = this.indexOf(group, id);
    if (i < 0) return;
    this.#set(group, moveToGap(this.items(group), i, gap));
    this.#afterReorder(group);
  }

  #afterReorder(group: GroupKey): void {
    this.#realign(group);
    this.touch();
  }

  removeItem(group: GroupKey, id: string): void {
    const index = this.indexOf(group, id);
    if (index < 0) return;
    const item = this.items(group)[index]!;
    this.#set(
      group,
      this.items(group).filter((i) => i.id !== id),
    );
    if (this.editing?.itemId === id) this.editing = null;
    this.lastRemoved = { group, index, item: JSON.parse(JSON.stringify(item)) as SheetItem, number: index + 1 };
    this.touch();
  }

  undoRemove(): void {
    const r = this.lastRemoved;
    if (!r || !this.groups[r.group]) return;
    this.#set(r.group, insertAt(this.items(r.group), r.index, [r.item]));
    this.#realign(r.group);
    this.lastRemoved = null;
    this.touch();
  }

  setPoints(group: GroupKey, id: string, points: number | null): void {
    const it = this.find(group, id);
    if (!it || it.points === points) return;
    it.points = points;
    this.touch();
  }

  /** One common answer space of a task, at its end (`null` = follow the sheet's default). */
  setAnswer(group: GroupKey, id: string, answer: AnswerSpace | null): void {
    this.setAnswers(group, id, answer ? [{ part: null, space: answer }] : null);
  }

  /** The answer layout of a task: spaces under its sub-parts and/or at its end (`null` = the sheet's default). */
  setAnswers(group: GroupKey, id: string, answers: AnswerBlock[] | null): void {
    const it = this.find(group, id);
    if (!it) return;
    it.answers = answers;
    this.touch();
  }

  setDoc(group: GroupKey, id: string, field: "content_doc" | "solution_doc", doc: JsonValue): void {
    const it = this.find(group, id);
    if (!it) return;
    if (field === "content_doc" && JSON.stringify(it[field]) !== JSON.stringify(doc)) this.#markEdited(group, id);
    it[field] = doc;
    this.touch();
  }

  /** The teacher replaced the official solution by an AI one on this sheet (ADR-020); the bank keeps the original. */
  dropOfficialGuide(group: GroupKey, id: string): void {
    const it = this.find(group, id);
    if (!it) return;
    delete it.scoring_guide;
    it.solution_origin = "ai";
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

  /** Drops diagrams no longer referenced in content_doc, solution_doc, or scoring_guide (called on edit commit). */
  pruneUnusedFigures(group: GroupKey, id: string): void {
    const it = this.find(group, id);
    if (!it || it.diagrams.length === 0) return;
    const refs: string[] = [...figureRefs(it.content_doc), ...figureRefs(it.solution_doc)];
    const guide = it.scoring_guide;
    if (guide) {
      const scanMd = (md: string | null | undefined) => {
        if (!md) return;
        for (const m of md.matchAll(/(?:asset|diagram):([A-Za-z0-9_.:/-]+)/g)) {
          if (m[1]) refs.push(m[1]);
        }
      };
      for (const note of guide.notes_md) scanMd(note);
      for (const part of guide.parts) {
        for (const sol of part.solutions) {
          for (const row of sol.rows) {
            scanMd(row.content_md);
            scanMd(row.note_md);
          }
          for (const rem of sol.remarks_md) scanMd(rem);
        }
      }
    }
    const used = new Set(refs);
    const next = it.diagrams.filter((f) => used.has(f.id));
    if (next.length !== it.diagrams.length) {
      it.diagrams = next;
      this.touch();
    }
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

  /** The header printed on this sheet: its own layout, else the document type's (ADR-018). */
  headerLayout: HeaderLayout = $derived(effectiveLayout(this.ws.doc.header_layout, printPrefs.prefs, this.ws.doc_type));

  /** Whether this sheet has its own header ("csak ennél a lapnál"). */
  hasOwnHeader: boolean = $derived(this.ws.doc.header_layout != null);

  /** Sets this sheet's own header (`null` = back to the document type's). */
  setHeaderLayout(layout: HeaderLayout | null): void {
    this.ws.doc.header_layout = layout ? JSON.parse(JSON.stringify(layout)) : null;
    this.touch();
  }

  setLayout(key: keyof LayoutOptions, on: boolean): void {
    if (this.ws.doc.layout[key] === on) return;
    this.ws.doc.layout[key] = on;
    this.touch();
  }

  /** The sheet's own default answer space (`null` = the document type's preference). */
  setDefaultAnswer(space: AnswerSpace | null): void {
    this.ws.doc.default_answer = space;
    this.touch();
  }

  /** The default answer space in effect for tasks without their own setting. */
  defaultAnswer: AnswerSpace = $derived(this.ws.doc.default_answer ?? resolveDocType(printPrefs.prefs, this.ws.doc_type).default_answer);

  setSubtitle(s: string): void {
    this.ws.doc.subtitle = s;
    this.touch();
  }

  setDate(s: string): void {
    this.ws.doc.date = s;
    this.touch();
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
      if (draft && !this.#dirty && this.ws.id == null && this.totalItems === 0) this.#load(draft);
    } catch (err) {
      console.warn("latest_draft failed", err);
    } finally {
      this.ready = true;
    }
  }

  #load(w: Worksheet): void {
    if (w.doc.groups.length === 0) w.doc.groups = [newGroup()];
    this.ws = w;
    for (let i = 0; i < w.doc.groups.length; i++) this.#realign(i);
    this.tab = 0;
    this.solutionsGroup = 0;
    this.editing = null;
    this.parity = {};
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
