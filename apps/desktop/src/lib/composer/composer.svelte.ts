/** Composer state: the modal, the request in flight, and the swap pool of the current sheet. */
import { api } from "../api/commands";
import type { ComposeRequest } from "../bindings/ComposeRequest";
import type { SheetItem } from "../bindings/SheetItem";
import { errorText } from "../errors";
import { plain } from "../editor/sheet-logic";
import { hu } from "../i18n/hu";
import { sheet } from "../state/sheet.svelte";
import { ui } from "../state/ui.svelte";
import { afterSwap, canSwap, mergeSession, usedOriginIds, type ComposerSession } from "./composer-logic";

export type Placement = "new" | "append";

class ComposerState {
  open = $state(false);
  busy = $state(false);
  /** Hungarian message shown inside the modal (offline, missing key, no match …). */
  error: { text: string; code: string } | null = $state(null);
  /** Explanation of the last selection. */
  note: string | null = $state(null);
  /** Sheet the note belongs to (it is hidden on other sheets). */
  noteSheet: string | null = null;
  session: ComposerSession | undefined = $state();
  swapBusy: Record<string, boolean> = $state({});

  /** The note to show above the sheet right now, if the teacher has not dismissed it. */
  get visibleNote(): string | null {
    return this.note && this.noteSheet === sheet.ws.uuid ? this.note : null;
  }

  dismissNote(): void {
    this.note = null;
  }

  show(): void {
    this.error = null;
    this.open = true;
  }

  close(): void {
    this.open = false;
  }

  /** The card came from the composer and the backup pool still has something to offer. */
  offersSwap(itemId: string): boolean {
    return canSwap(this.session, sheet.ws.uuid, itemId);
  }

  /** …and the teacher has not rewritten it by hand (a swap would silently throw those edits away). */
  canSwap(itemId: string): boolean {
    return this.offersSwap(itemId) && !sheet.edited[itemId];
  }

  async compose(request: ComposeRequest, placement: Placement): Promise<boolean> {
    if (this.busy) return false;
    this.busy = true;
    this.error = null;
    try {
      const r = await api.composeWorksheet(request);
      if (placement === "new" && sheet.totalItems > 0) await sheet.newSheet();
      const wasEmpty = sheet.totalItems === 0;
      const { ids } = sheet.addItems(r.items);
      if (wasEmpty) {
        sheet.setTitle(r.suggested_title);
        sheet.setDocType(r.document_type === "temazaro" ? "temazaro" : "gyakorlo");
      }
      this.session = mergeSession(this.session, sheet.ws.uuid, ids, r.backup_pool_ids);
      this.note = r.note_hu.trim() || null;
      this.noteSheet = sheet.ws.uuid;
      this.open = false;
      ui.toast("ok", hu.composer.done(r.items.length), 6000);
      return true;
    } catch (err) {
      const code = err && typeof err === "object" && "code" in err ? String((err as { code: string }).code) : "storage";
      this.error = { code, text: code === "composer_no_match" ? hu.composer.noMatch : errorText(err) };
      return false;
    } finally {
      this.busy = false;
    }
  }

  /** `[ ⇄ Másik hasonlót ]`: local, instant — the next backup problem replaces this card in place. */
  async swap(itemId: string): Promise<void> {
    const s = this.session;
    if (!s || this.swapBusy[itemId] || !this.canSwap(itemId)) return;
    this.swapBusy[itemId] = true;
    try {
      const used = usedOriginIds(sheet.items(sheet.locate(itemId)?.group ?? sheet.activeIndex));
      const result = await api.composerSwap(used, s.pool);
      this.session = afterSwap(s, result);
      if (!result.item) {
        ui.toast("info", hu.composer.swapExhausted);
        return;
      }
      const droppedPair = sheet.replaceItem(sheet.locate(itemId)?.group ?? sheet.activeIndex, itemId, { ...plain<SheetItem>(result.item), id: itemId });
      if (droppedPair) ui.toast("warn", hu.editor.versions.stalePair);
    } catch (err) {
      ui.toast("error", errorText(err));
    } finally {
      delete this.swapBusy[itemId];
    }
  }
}

export const composer = new ComposerState();
