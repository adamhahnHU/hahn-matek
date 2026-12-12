/**
 * Shell-level UI state shared across areas (owner: shell). Areas communicate through these entry points only.
 */
import type { DiagramSpec } from "../bindings/DiagramSpec";

export type PaneMode = "split" | "bank" | "editor";
export type ToastKind = "info" | "ok" | "warn" | "error";

export interface Toast {
  id: number;
  kind: ToastKind;
  text: string;
}

export interface DiagramStudioRequest {
  /** Existing spec to re-edit; `null` = new diagram (the studio starts on its first tab). */
  initial: DiagramSpec | null;
  onSave: (spec: DiagramSpec) => void;
  /** The problem's statement, so a chart can take its data from it ("Adatok a feladatból"). */
  context?: unknown;
}

let nextToast = 1;

class UiState {
  /** Split (default) or one pane maximized (`[ Teljes ]`). */
  paneMode: PaneMode = $state("split");
  /** Left pane share in percent. */
  splitRatio = $state(50);
  settingsOpen = $state(false);
  /** Which settings section to open on (e.g. "sources" for "+ Új könyv"). */
  settingsSection:
    | "ai"
    | "telegram"
    | "sources"
    | "topics"
    | "print"
    | "doctypes"
    | "debug"
    | "about" = $state("ai");
  worksheetsDrawerOpen = $state(false);
  /** Importálás dialog. */
  importOpen = $state(false);
  /** Duplikátumok review (ADR-024 §5). */
  dedupOpen = $state(false);
  diagramStudio: DiagramStudioRequest | null = $state(null);
  toasts: Toast[] = $state([]);
  /** `navigator.onLine`, kept live by App.svelte. */
  online = $state(true);

  /** Shows a toast; returns its id (for `dismissToast` of a progress note). */
  toast(kind: ToastKind, text: string, ms = 6000): number {
    const id = nextToast++;
    this.toasts.push({ id, kind, text });
    if (ms > 0) setTimeout(() => this.dismissToast(id), ms);
    return id;
  }

  dismissToast(id: number): void {
    this.toasts = this.toasts.filter((t) => t.id !== id);
  }

  openSettings(section: UiState["settingsSection"] = "ai"): void {
    this.settingsSection = section;
    this.settingsOpen = true;
  }

  openDiagramStudio(request: DiagramStudioRequest): void {
    this.diagramStudio = request;
  }

  togglePane(pane: "bank" | "editor"): void {
    this.paneMode = this.paneMode === pane ? "split" : pane;
  }
}

export const ui = new UiState();
