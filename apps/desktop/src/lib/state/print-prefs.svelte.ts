/**
 * The teacher's print preferences ("set once, keep forever", Beállítások → Nyomtatás). Loaded once at launch; until
 * then (and in the demo mode) the built-in defaults apply. Edits are saved after a short pause.
 */
import { api } from "../api/commands";
import type { PrintPrefs } from "../bindings/PrintPrefs";
import { defaultPrintPrefs } from "../settings/print-logic";

export type PrefsStatus = "idle" | "saving" | "saved" | "error";

const SAVE_MS = 600;

class PrintPrefsState {
  prefs: PrintPrefs = $state(defaultPrintPrefs());
  loaded = $state(false);
  status: PrefsStatus = $state("idle");
  #timer: ReturnType<typeof setTimeout> | null = null;
  #loading: Promise<void> | null = null;

  /** Loads the saved preferences (once). */
  load(): Promise<void> {
    if (!this.#loading) {
      this.#loading = api
        .getPrintPrefs()
        .then((p) => {
          this.prefs = { ...defaultPrintPrefs(), ...p };
        })
        .catch((err) => console.warn("get_print_prefs failed", err))
        .finally(() => {
          this.loaded = true;
        });
    }
    return this.#loading;
  }

  /** Applies a change and schedules the save. */
  update(change: (p: PrintPrefs) => void): void {
    change(this.prefs);
    this.status = "saving";
    if (this.#timer) clearTimeout(this.#timer);
    this.#timer = setTimeout(() => void this.save(), SAVE_MS);
  }

  async save(): Promise<void> {
    if (this.#timer) clearTimeout(this.#timer);
    this.#timer = null;
    this.status = "saving";
    try {
      await api.savePrintPrefs(JSON.parse(JSON.stringify(this.prefs)) as PrintPrefs);
      if (this.#timer == null) this.status = "saved";
    } catch (err) {
      console.warn("save_print_prefs failed", err);
      this.status = "error";
    }
  }
}

export const printPrefs = new PrintPrefsState();
