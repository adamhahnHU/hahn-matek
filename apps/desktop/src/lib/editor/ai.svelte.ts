/**
 * B Csoport (SPEC §5.6 Pipeline A) and Modellmegoldás (Pipeline B) actions for the editor, with calm progress
 * state and Hungarian errors. The backend runs the deterministic sanity gate; the UI only shows its verdict.
 */
import { SvelteSet } from "svelte/reactivity";
import { api } from "../api/commands";
import type { CommandError } from "../bindings/CommandError";
import type { SheetItem } from "../bindings/SheetItem";
import { errorText } from "../errors";
import { hu } from "../i18n/hu";
import { sheet } from "../state/sheet.svelte";
import { ui } from "../state/ui.svelte";
import { plain, sourceIndex, type GroupKey } from "./sheet-logic";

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

  /** `force`: the teacher confirmed replacing the official solution (ADR-020). */
  async generateSolution(group: GroupKey, id: string, force = false): Promise<boolean> {
    const it = sheet.find(group, id);
    if (!it || this.solutionBusy.has(id)) return false;
    this.error = null;
    this.solutionBusy.add(id);
    try {
      const r = await api.generateModelSolution(plain<SheetItem>(it), force);
      if (force) sheet.dropOfficialGuide(group, id);
      sheet.setDoc(group, id, "solution_doc", r.solution_doc);
      return true;
    } catch (err) {
      this.#fail(err);
      return false;
    } finally {
      this.solutionBusy.delete(id);
    }
  }

  /** Solutions for every item of a group that has none yet (one after the other, with progress). */
  async generateAllSolutions(group: GroupKey): Promise<void> {
    if (this.solutionsRun) return;
    // Tasks with the official solution are never sent (ADR-020).
    const ids = sheet.items(group).filter((i) => i.solution_doc == null && i.scoring_guide == null).map((i) => i.id);
    if (!ids.length) return;
    this.solutionsRun = { done: 0, total: ids.length };
    try {
      for (const id of ids) {
        const ok = await this.generateSolution(group, id);
        if (!ok) break;
        this.solutionsRun = { done: this.solutionsRun.done + 1, total: ids.length };
      }
    } finally {
      this.solutionsRun = null;
    }
  }
}

export const ai = new AiActions();
