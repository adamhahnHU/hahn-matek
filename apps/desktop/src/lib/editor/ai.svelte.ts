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
import { plain, type GroupKey } from "./sheet-logic";

export interface AiError {
  text: string;
  /** Offer "Beállítás most" (missing / rejected key). */
  settings: boolean;
}

class AiActions {
  /** At least one AI provider key is configured (from `app_status`). */
  configured = $state(true);
  groupBBusy = $state(false);
  progress: { done: number; total: number } | null = $state(null);
  /** A ids whose B pair is being regenerated. */
  pairBusy = new SvelteSet<string>();
  /** Item ids whose solution is being generated. */
  solutionBusy = new SvelteSet<string>();
  solutionsRun: { done: number; total: number } | null = $state(null);
  error: AiError | null = $state(null);
  confirmRegenerate = $state(false);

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

  async generateGroupB(): Promise<void> {
    const a = plain<SheetItem[]>(sheet.ws.doc.group_a);
    if (!a.length || this.groupBBusy) return;
    this.confirmRegenerate = false;
    this.error = null;
    this.groupBBusy = true;
    this.progress = { done: 0, total: a.length };
    const off = await api.onGroupBProgress((p) => (this.progress = { done: p.done, total: p.total }));
    try {
      const r = await api.generateGroupB(a);
      sheet.setGroupB(r.items, r.parity);
      const warn = r.items.filter((i) => i.verification?.status === "manual_check").length;
      ui.toast(warn ? "warn" : "ok", warn ? hu.editor.groupB.doneWithWarnings(warn) : hu.editor.groupB.done(r.items.length));
    } catch (err) {
      this.#fail(err);
    } finally {
      off();
      this.groupBBusy = false;
      this.progress = null;
    }
  }

  /** New B version of one A item (generate_group_b with that single item). */
  async regeneratePair(aId: string): Promise<void> {
    const a = sheet.find("group_a", aId);
    if (!a || this.pairBusy.has(aId)) return;
    this.error = null;
    this.pairBusy.add(aId);
    try {
      const r = await api.generateGroupB([plain<SheetItem>(a)]);
      const b = r.items[0];
      if (b) {
        sheet.upsertPair({ ...b, pair_id: aId });
        ui.toast("ok", hu.editor.groupB.regenerated);
      }
    } catch (err) {
      this.#fail(err);
    } finally {
      this.pairBusy.delete(aId);
    }
  }

  async generateSolution(group: GroupKey, id: string): Promise<boolean> {
    const it = sheet.find(group, id);
    if (!it || this.solutionBusy.has(id)) return false;
    this.error = null;
    this.solutionBusy.add(id);
    try {
      const r = await api.generateModelSolution(plain<SheetItem>(it));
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
    const ids = sheet.items(group).filter((i) => i.solution_doc == null).map((i) => i.id);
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
