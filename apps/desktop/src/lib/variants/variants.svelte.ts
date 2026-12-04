/**
 * „Másik változat” state: per sheet item the original stays in memory; only the sheet copy is replaced.
 * Tracks belong to one worksheet (`uuid`) and silently disappear when another sheet is opened.
 */
import { api } from "../api/commands";
import type { SheetItem } from "../bindings/SheetItem";
import type { VariantMode } from "../bindings/VariantMode";
import { errorText } from "../errors";
import { hu } from "../i18n/hu";
import { plain } from "../editor/sheet-logic";
import { sheet } from "../state/sheet.svelte";
import { ui } from "../state/ui.svelte";
import {
  entryOf,
  pushVariant,
  redo,
  removeVariant,
  revert,
  selectVariant,
  shownItem,
  startTrack,
  stepVariant,
  updateCurrentItem,
  withId,
  type VariantTrack,
} from "./variants-logic";

class VariantState {
  #tracks: Record<string, VariantTrack> = $state({});
  /** Item ids with a request in flight. */
  busy: Record<string, boolean> = $state({});
  savingBank: Record<string, boolean> = $state({});

  #key(itemId: string): string {
    return `${sheet.ws.uuid}:${itemId}`;
  }

  track(itemId: string): VariantTrack | undefined {
    return this.#tracks[this.#key(itemId)];
  }

  /** Syncs any live edits on the sheet back into the currently selected slot before changing selection. */
  #synced(itemId: string): VariantTrack | undefined {
    const t = this.track(itemId);
    if (!t) return undefined;
    const at = sheet.locate(itemId);
    const live = at ? sheet.find(at.group, itemId) : undefined;
    return live ? updateCurrentItem(t, plain<SheetItem>(live)) : t;
  }

  /** Makes a variant (from the original when one exists) and swaps it into the sheet. */
  async make(group: number, itemId: string, mode: VariantMode): Promise<void> {
    if (this.busy[itemId]) return;
    const live = sheet.find(group, itemId);
    if (!live) return;
    const prior = this.#synced(itemId);
    const source = plain<SheetItem>(prior ? prior.original : live);
    this.busy[itemId] = true;
    try {
      const result = await api.mutateItem(source, mode);
      const entry = entryOf(result);
      entry.item = withId(entry.item, itemId);
      const next = prior ? pushVariant(prior, mode, entry) : startTrack(plain<SheetItem>(live), mode, entry);
      this.#tracks[this.#key(itemId)] = next;
      if (sheet.replaceItem(sheet.locate(itemId)?.group ?? group, itemId, shownItem(next))) ui.toast("warn", hu.editor.versions.stalePair);
    } catch (err) {
      ui.toast("error", errorText(err) || hu.variant.failed);
    } finally {
      delete this.busy[itemId];
    }
  }

  #apply(itemId: string, next: VariantTrack): void {
    this.#tracks[this.#key(itemId)] = next;
    if (sheet.replaceItem(sheet.locate(itemId)?.group ?? 0, itemId, shownItem(next))) ui.toast("warn", hu.editor.versions.stalePair);
  }

  select(itemId: string, index: number): void {
    const t = this.#synced(itemId);
    if (!t || t.cursor === index) return;
    this.#apply(itemId, selectVariant(t, index));
  }

  step(itemId: string, delta: -1 | 1): void {
    const t = this.#synced(itemId);
    if (!t) return;
    const next = stepVariant(t, delta);
    if (next !== t) this.#apply(itemId, next);
  }

  remove(itemId: string, index: number): void {
    const t = this.#synced(itemId);
    if (!t) return;
    const next = removeVariant(t, index);
    if (!next) {
      delete this.#tracks[this.#key(itemId)];
      if (sheet.replaceItem(sheet.locate(itemId)?.group ?? 0, itemId, t.original)) ui.toast("warn", hu.editor.versions.stalePair);
    } else {
      this.#apply(itemId, next);
    }
    ui.toast("info", hu.variant.removedVariant);
  }

  revert(itemId: string): void {
    const t = this.#synced(itemId);
    if (!t) return;
    this.#apply(itemId, revert(t));
    ui.toast("info", hu.variant.reverted);
  }

  redo(itemId: string): void {
    const t = this.#synced(itemId);
    if (t) this.#apply(itemId, redo(t));
  }

  async saveToBank(itemId: string): Promise<void> {
    const s = this.track(itemId);
    const at = sheet.locate(itemId);
    const item = s && at ? sheet.find(at.group, itemId) : undefined;
    if (!s || !item || this.savingBank[itemId]) return;
    this.savingBank[itemId] = true;
    try {
      await api.saveItemToBank(plain<SheetItem>(item));
      ui.toast("ok", hu.variant.savedBank);
    } catch (err) {
      ui.toast("error", errorText(err));
    } finally {
      delete this.savingBank[itemId];
    }
  }
}

export const variants = new VariantState();
