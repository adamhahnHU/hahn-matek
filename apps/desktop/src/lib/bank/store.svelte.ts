/**
 * Feladatbank state (owner: bank workstream). Module-level so filters, scroll data and selection survive the
 * `[ Teljes ]` ↔ split remount of BankPane. Results are paged (100 rows) and loaded on demand by the virtual list.
 */
import { SvelteMap, SvelteSet } from "svelte/reactivity";

import { api } from "../api/commands";
import type { Ordering } from "../bindings/Ordering";
import type { Problem } from "../bindings/Problem";
import type { ProblemCard } from "../bindings/ProblemCard";
import type { Source } from "../bindings/Source";
import type { TopicNode } from "../bindings/TopicNode";
import { errorText } from "../errors";
import { hu } from "../i18n/hu";
import { sheet } from "../state/sheet.svelte";
import { ui } from "../state/ui.svelte";
import { defaultExpanded, pathLabel, pathOf } from "../topics/tree";
import { activeFilters, buildQuery, defaultFilters, PAGE_SIZE, type FilterState } from "./filters";
import { examPaperRows, type Row } from "./rows";

const SEARCH_DEBOUNCE_MS = 150;
const COPIED_FLASH_MS = 2600;

class BankStore {
  filters: FilterState = $state(defaultFilters());
  sources: Source[] = $state([]);
  examYears: number[] = $state([]);

  total = $state(0);
  ordering: Ordering = $state("newest");
  /** `loading` only before the first result set (skeleton rows); later refreshes keep the old list until replaced. */
  phase: "loading" | "ready" | "error" = $state("loading");
  error: unknown = $state(null);
  /** Sparse: `undefined` = page not loaded yet. Replaced (not mutated) on every page load. */
  items: (ProblemCard | undefined)[] = $state.raw([]);
  /** Bumps on every new result set so the list can reset measurements and scroll. */
  resultVersion = $state(0);

  readonly selected = new SvelteSet<number>();
  readonly expanded = new SvelteSet<number>();
  readonly details = new SvelteMap<number, Problem>();
  readonly detailErrors = new SvelteSet<number>();
  readonly copying = new SvelteSet<number>();
  /** Cards whose stored Modellmegoldás is unfolded. */
  readonly solutionOpen = new SvelteSet<number>();
  /** Filter panel open (Érettségi bar and search are always visible). `null` = decide from the pane width. */
  filtersOpen: boolean | null = $state(null);
  /** Témakörfa (ADR-025): all nodes with counts for the current query; refreshed with every result set. */
  topics: TopicNode[] = $state([]);
  topicsLoaded = $state(false);
  /** Tree panel open in the left pane. */
  topicsOpen = $state(false);
  showEmptyTopics = $state(false);
  /** Expanded nodes survive the session (and the pane remount). */
  readonly topicsExpanded = new SvelteSet<number>();
  /** id → sheet position shown briefly as "A lapra másolva (3.)". */
  readonly copiedAt = new SvelteMap<number, number>();
  batchCopying = $state(false);
  /** Card index with the roving keyboard focus. */
  focusIndex = $state(0);

  /** Rows with exam-part dividers for one exam paper; `null` = one row per card (no allocation for 20 000 rows). */
  rows: Row[] | null = $derived(this.ordering === "exam_paper" ? examPaperRows(this.items) : null);
  rowCount = $derived(this.rows ? this.rows.length : this.total);
  topicLabel = $derived(this.filters.topicId != null ? pathLabel(pathOf(this.topics, this.filters.topicId)) : undefined);
  active = $derived(activeFilters(this.filters, this.sources, this.topicLabel));
  bankEmpty = $derived(this.phase === "ready" && this.total === 0 && this.filters.scope === "all" && this.active.length === 0);

  private generation = 0;
  private topicGeneration = 0;
  private requested = new Set<number>();
  private timer: ReturnType<typeof setTimeout> | undefined;
  private started = false;

  /** First mount: load sources + facets + first page. Later mounts reuse the state. */
  init(): void {
    if (this.started) return;
    this.started = true;
    void this.loadMeta();
    void this.refresh();
  }

  async loadMeta(): Promise<void> {
    try {
      const [sources, facets] = await Promise.all([api.listSources(), api.facets()]);
      this.sources = sources;
      this.examYears = facets.exam_years;
    } catch (err) {
      console.warn("bank meta", err);
    }
  }

  /** Apply new filters; text edits are debounced, chip/select changes apply at once. */
  setFilters(next: FilterState, debounce = false): void {
    this.filters = next;
    clearTimeout(this.timer);
    if (debounce) this.timer = setTimeout(() => void this.refresh(), SEARCH_DEBOUNCE_MS);
    else void this.refresh();
  }

  /** Reload the tree counts for the current query (its own topic selection is ignored by the backend). */
  async loadTopics(): Promise<void> {
    const gen = ++this.topicGeneration;
    try {
      const q = buildQuery(this.filters, 0, PAGE_SIZE);
      delete q.topic_id;
      const nodes = await api.topicTree(q);
      if (gen !== this.topicGeneration) return;
      if (!this.topicsLoaded) defaultExpanded(nodes).forEach((id) => this.topicsExpanded.add(id));
      this.topics = nodes;
      this.topicsLoaded = true;
      const sel = this.filters.topicId;
      if (sel != null && !nodes.some((n) => n.id === sel)) this.setFilters({ ...this.filters, topicId: null });
    } catch (err) {
      console.warn("topic tree", err);
    }
  }

  /** After edits on the Témakörök page: the tree, the cards' topic paths and the list change. */
  async topicsChanged(): Promise<void> {
    this.details.clear();
    await Promise.all([this.loadTopics(), this.refresh()]);
  }

  async refresh(): Promise<void> {
    clearTimeout(this.timer);
    void this.loadTopics();
    const gen = ++this.generation;
    this.requested = new Set([0]);
    try {
      const page = await api.searchProblems(buildQuery(this.filters, 0, PAGE_SIZE));
      if (gen !== this.generation) return;
      const items: (ProblemCard | undefined)[] = new Array(page.total);
      page.items.forEach((it, i) => (items[i] = it));
      this.items = items;
      this.total = page.total;
      this.ordering = page.ordering;
      this.phase = "ready";
      this.error = null;
      this.focusIndex = 0;
      this.collapseAll();
      this.resultVersion++;
      // One exam paper is short: load it whole so the dividers are complete.
      if (page.ordering === "exam_paper" && page.total > PAGE_SIZE) this.ensureRange(0, page.total - 1);
    } catch (err) {
      if (gen !== this.generation) return;
      this.error = err;
      this.phase = "error";
    }
  }

  /** Make sure the cards with indexes `start..=end` are (being) loaded. */
  ensureRange(start: number, end: number): void {
    if (this.total === 0) return;
    const first = Math.max(0, Math.floor(start / PAGE_SIZE));
    const last = Math.min(Math.floor((this.total - 1) / PAGE_SIZE), Math.floor(Math.max(start, end) / PAGE_SIZE));
    for (let p = first; p <= last; p++) if (!this.requested.has(p)) void this.fetchPage(p);
  }

  private async fetchPage(page: number): Promise<void> {
    const gen = this.generation;
    this.requested.add(page);
    try {
      const res = await api.searchProblems(buildQuery(this.filters, page * PAGE_SIZE, PAGE_SIZE));
      if (gen !== this.generation) return;
      const items = this.items.slice();
      res.items.forEach((it, i) => (items[page * PAGE_SIZE + i] = it));
      this.items = items;
    } catch {
      if (gen === this.generation) this.requested.delete(page); // retried when the rows scroll into view again
    }
  }

  cardAt(index: number): ProblemCard | undefined {
    return this.items[index];
  }

  /** Full record (cached). */
  async problem(id: number): Promise<Problem> {
    const hit = this.details.get(id);
    if (hit) return hit;
    const p = await api.getProblem(id);
    this.details.set(id, p);
    this.detailErrors.delete(id);
    return p;
  }

  /** New query / filter: no card of the old result set stays unfolded (rows would be measured against stale content). */
  collapseAll(): void {
    this.expanded.clear();
    this.solutionOpen.clear();
    this.detailErrors.clear();
  }

  toggleExpanded(id: number): void {
    if (this.expanded.has(id)) {
      this.expanded.delete(id);
      return;
    }
    this.expanded.add(id);
    this.problem(id).catch(() => this.detailErrors.add(id));
  }

  toggleSelected(id: number): void {
    if (this.selected.has(id)) this.selected.delete(id);
    else this.selected.add(id);
  }

  async copy(id: number): Promise<void> {
    if (this.copying.has(id)) return;
    this.copying.add(id);
    try {
      const p = await this.problem(id);
      sheet.addFromBank(p);
      this.flashCopied(id, sheet.itemCount);
    } catch (err) {
      ui.toast("error", errorText(err));
    } finally {
      this.copying.delete(id);
    }
  }

  /** Ids in list order (selection may include rows not loaded any more; those keep selection order at the end). */
  orderedSelection(): number[] {
    // eslint-disable-next-line svelte/prefer-svelte-reactivity -- local, non-reactive lookup table
    const pos = new Map<number, number>();
    this.items.forEach((it, i) => {
      if (it && this.selected.has(it.id)) pos.set(it.id, i);
    });
    return [...this.selected].sort((a, b) => (pos.get(a) ?? Infinity) - (pos.get(b) ?? Infinity));
  }

  async copySelected(): Promise<void> {
    if (this.batchCopying || this.selected.size === 0) return;
    this.batchCopying = true;
    const ids = this.orderedSelection();
    try {
      const problems = await Promise.all(ids.map((id) => this.problem(id)));
      sheet.addManyFromBank(problems);
      const end = sheet.itemCount;
      ids.forEach((id, i) => this.flashCopied(id, end - ids.length + i + 1));
      ui.toast("ok", hu.bank.batch.copied(ids.length));
      this.selected.clear();
    } catch (err) {
      ui.toast("error", errorText(err));
    } finally {
      this.batchCopying = false;
    }
  }

  private flashCopied(id: number, position: number): void {
    this.copiedAt.set(id, position);
    setTimeout(() => {
      if (this.copiedAt.get(id) === position) this.copiedAt.delete(id);
    }, COPIED_FLASH_MS);
  }

  /** A problem's record changed in place (e.g. its topics): refresh the cached details and the visible card. */
  patchProblem(p: Problem): void {
    this.details.set(p.id, p);
    this.items = this.items.map((c) => (c && c.id === p.id ? { ...c, temakor_al: p.temakor_al } : c));
  }

  /** After merges or splits: cached records are stale and the list changes. */
  async problemsChanged(): Promise<void> {
    this.details.clear();
    await this.refresh();
  }

  /** After sources change in Settings: reload the list of books and rerun the search. */
  async sourcesChanged(): Promise<void> {
    await this.loadMeta();
    if (this.filters.sourceId && !this.sources.some((s) => s.id === this.filters.sourceId)) {
      this.filters = { ...this.filters, sourceId: null };
    }
    this.details.clear();
    await this.refresh();
  }
}

export const bank = new BankStore();
