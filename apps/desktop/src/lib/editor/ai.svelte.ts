/**
 * B Csoport (SPEC §5.6 Pipeline A) and Modellmegoldás (Pipeline B) actions for the editor, with calm progress
 * state and Hungarian errors. The backend runs the deterministic sanity gate; the UI only shows its verdict.
 */
import { SvelteSet } from "svelte/reactivity";
import { api } from "../api/commands";
import type { CommandError } from "../bindings/CommandError";
import type { SheetItem } from "../bindings/SheetItem";
import type { SolutionLevel } from "../bindings/SolutionLevel";
import { errorText } from "../errors";
import { hu } from "../i18n/hu";
import { sheet } from "../state/sheet.svelte";
import { ui } from "../state/ui.svelte";
import { plain, sourceIndex, type GroupKey } from "./sheet-logic";

/** What „Megoldás készítése” is about to do once the teacher picks a level (ADR-032). */
export type SolutionChoice =
  | { kind: "all"; group: GroupKey }
  | { kind: "one"; group: GroupKey; id: string; force: boolean };

const LEVEL_KEY = "hm.solutionLevel";
const LEVELS: readonly SolutionLevel[] = ["brief", "grading", "detailed"];

/** The level picked last time (the choice opens on it); érettségi-style grading guide by default. */
export function rememberedLevel(storage: Pick<Storage, "getItem"> | null = globalThis.localStorage ?? null): SolutionLevel {
  try {
    const v = storage?.getItem(LEVEL_KEY);
    return LEVELS.includes(v as SolutionLevel) ? (v as SolutionLevel) : "grading";
  } catch {
    return "grading";
  }
}

function rememberLevel(level: SolutionLevel, storage: Pick<Storage, "setItem"> | null = globalThis.localStorage ?? null): void {
  try {
    storage?.setItem(LEVEL_KEY, level);
  } catch {
    /* private mode: the choice simply opens on the default next time */
  }
}

export interface AiError {
  text: string;
  /** Offer "Beállítás most" (missing / rejected key). */
  settings: boolean;
}

class AiActions {
  /** At least one AI provider key is configured (from `app_status`). */
  configured = $state(true);
  /** A version is being generated (from `source`, into a new version or, with `target`, over an existing one). */
  versionRun: { source: number; target: number | null } | null = $state(null);
  progress: { done: number; total: number } | null = $state(null);
  /** `"<version position>:<source item id>"` of generated partners being regenerated. */
  pairBusy = new SvelteSet<string>();
  /** Item ids whose solution is being generated. */
  solutionBusy = new SvelteSet<string>();
  solutionsRun: { done: number; total: number } | null = $state(null);
  error: AiError | null = $state(null);
  /** Position of the generated version whose "Újragenerálás" awaits a yes. */
  confirmRegenerate: number | null = $state(null);
  /** The open level choice of „Megoldás készítése” (null = closed). */
  solutionChoice: SolutionChoice | null = $state(null);
  /** Level the choice opens on. */
  solutionLevel: SolutionLevel = $state(rememberedLevel());

  get versionBusy(): boolean {
    return this.versionRun !== null;
  }

  /** Why AI buttons are disabled right now (null = available). */
  get unavailable(): string | null {
    if (!ui.online) return hu.editor.actions.offlineReason;
    if (!this.configured) return hu.editor.actions.noKeyReason;
    return null;
  }

  async refreshStatus(): Promise<void> {
    try {
      this.configured = (await api.appStatus()).ai_configured;
    } catch {
      /* keep the last known state */
    }
  }

  #fail(err: unknown): void {
    const code = (err as CommandError | null)?.code;
    if (code === "ai_key_missing") this.configured = false;
    this.error = { text: errorText(err), settings: code === "ai_key_missing" || code === "ai_invalid_key" || code === "ai_quota" };
  }

  /** Runs the verifier-backed generator over the items of version `source`. */
  async #generate(source: number, target: number | null): Promise<void> {
    const items = plain<SheetItem[]>(sheet.items(source));
    if (!items.length || this.versionRun) return;
    this.confirmRegenerate = null;
    this.error = null;
    this.versionRun = { source, target };
    this.progress = { done: 0, total: items.length };
    const off = await api.onGroupBProgress((p) => (this.progress = { done: p.done, total: p.total }));
    try {
      const r = await api.generateGroup(items);
      if (target == null) sheet.addGeneratedVersion(source, r.items, r.parity);
      else sheet.setGeneratedItems(target, r.items, r.parity);
      const warn = r.items.filter((i) => i.verification?.status === "manual_check").length;
      ui.toast(warn ? "warn" : "ok", warn ? hu.editor.versions.doneWithWarnings(warn) : hu.editor.versions.done(r.items.length));
    } catch (err) {
      this.#fail(err);
    } finally {
      off();
      this.versionRun = null;
      this.progress = null;
    }
  }

  /** `[ + Új változat ] → Generálás a(z) … változatból (AI)`: a new version next to the others. */
  generateVersion(source: number): Promise<void> {
    return this.#generate(source, null);
  }

  /** New items for a whole generated version (same source). */
  regenerateVersion(index: number): Promise<void> {
    const source = sourceIndex(sheet.groups, index);
    return source < 0 ? Promise.resolve() : this.#generate(source, index);
  }

  /** New partner of one source task inside the generated version `index`. */
  async regeneratePair(index: number, sourceId: string): Promise<void> {
    const key = `${index}:${sourceId}`;
    const src = sourceIndex(sheet.groups, index);
    const a = src >= 0 ? sheet.find(src, sourceId) : undefined;
    if (!a || this.pairBusy.has(key)) return;
    this.error = null;
    this.pairBusy.add(key);
    try {
      const r = await api.generateGroup([plain<SheetItem>(a)]);
      const b = r.items[0];
      if (b) {
        sheet.upsertPair(index, { ...b, pair_id: sourceId });
        ui.toast("ok", hu.editor.versions.regenerated);
      }
    } catch (err) {
      this.#fail(err);
    } finally {
      this.pairBusy.delete(key);
    }
  }

  /** Opens the level choice for one task or for every task without a solution. */
  chooseSolutionLevel(choice: SolutionChoice): void {
    this.error = null;
    this.solutionChoice = choice;
  }

  /** Runs the open choice at `level` (remembered for next time). */
  async runSolutionChoice(level: SolutionLevel): Promise<void> {
    const c = this.solutionChoice;
    if (!c) return;
    this.solutionChoice = null;
    this.solutionLevel = level;
    rememberLevel(level);
    if (c.kind === "all") await this.generateAllSolutions(c.group, level);
    else await this.generateSolution(c.group, c.id, level, c.force);
  }

  /** `force`: the teacher confirmed replacing the official solution (ADR-020). */
  async generateSolution(group: GroupKey, id: string, level: SolutionLevel, force = false): Promise<boolean> {
    const it = sheet.find(group, id);
    if (!it || this.solutionBusy.has(id)) return false;
    this.error = null;
    this.solutionBusy.add(id);
    try {
      const r = await api.generateModelSolution(plain<SheetItem>(it), level, force);
      if (force) sheet.dropOfficialGuide(group, id);
      sheet.setDoc(group, id, "solution_doc", r.solution_doc);
      for (const note of r.notes_hu) ui.toast("warn", note);
      return true;
    } catch (err) {
      this.#fail(err);
      return false;
    } finally {
      this.solutionBusy.delete(id);
    }
  }

  /** Solutions for every item of a group that has none yet (one after the other, with progress). */
  async generateAllSolutions(group: GroupKey, level: SolutionLevel): Promise<void> {
    if (this.solutionsRun) return;
    // Tasks with the official solution are never sent (ADR-020).
    const ids = sheet.items(group).filter((i) => i.solution_doc == null && i.scoring_guide == null).map((i) => i.id);
    if (!ids.length) return;
    this.solutionsRun = { done: 0, total: ids.length };
    try {
      for (const id of ids) {
        const ok = await this.generateSolution(group, id, level);
        if (!ok) break;
        this.solutionsRun = { done: this.solutionsRun.done + 1, total: ids.length };
      }
    } finally {
      this.solutionsRun = null;
    }
  }
}

export const ai = new AiActions();
