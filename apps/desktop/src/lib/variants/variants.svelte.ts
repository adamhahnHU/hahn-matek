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
import { entryOf, pushVariant, redo, revert, shownItem, startTrack, withId, type VariantTrack } from "./variants-logic";

interface Stored {
  wsUuid: string;
  track: VariantTrack;
}

class VariantState {
  #tracks: Record<string, Stored> = $state({});
  /** Item ids with a request in flight. */
  busy: Record<string, boolean> = $state({});
  savingBank: Record<string, boolean> = $state({});

  track(itemId: string): VariantTrack | undefined {
    const s = this.#tracks[itemId];
    return s && s.wsUuid === sheet.ws.uuid ? s.track : undefined;
  }

  /** Makes a variant (from the original when one exists) and swaps it into the sheet. */
  async make(group: number, itemId: string, mode: VariantMode): Promise<void> {
    if (this.busy[itemId]) return;
    const live = sheet.find(group, itemId);
    if (!live) return;
    const prior = this.track(itemId);
    const source = plain<SheetItem>(prior ? prior.original : live);
    this.busy[itemId] = true;
    try {
      const result = await api.mutateItem(source, mode);
      const entry = entryOf(result);
      entry.item = withId(entry.item, itemId);
      const next = prior ? pushVariant(prior, mode, entry) : startTrack(plain<SheetItem>(live), mode, entry);
      this.#tracks[itemId] = { wsUuid: sheet.ws.uuid, track: next };
      if (sheet.replaceItem(sheet.locate(itemId)?.group ?? group, itemId, shownItem(next))) ui.toast("warn", hu.editor.versions.stalePair);
    } catch (err) {
      ui.toast("error", errorText(err) || hu.variant.failed);
    } finally {
      delete this.busy[itemId];
    }
  }

  #apply(itemId: string, next: VariantTrack): void {
    const s = this.#tracks[itemId];
    if (!s) return;
    this.#tracks[itemId] = { ...s, track: next };
    if (sheet.replaceItem(sheet.locate(itemId)?.group ?? 0, itemId, shownItem(next))) ui.toast("warn", hu.editor.versions.stalePair);
  }

  revert(itemId: string): void {
    const t = this.track(itemId);
    if (!t) return;
    this.#apply(itemId, revert(t));
    ui.toast("info", hu.variant.reverted);
  }

  redo(itemId: string): void {
    const t = this.track(itemId);
    if (t) this.#apply(itemId, redo(t));
  }

  async saveToBank(itemId: string): Promise<void> {
    const s = this.#tracks[itemId];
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
