/**
 * „Másik változat” bookkeeping (pure, unit-tested). A track remembers the original sheet item and every variant made
 * from it; `cursor = -1` means the original is on the sheet. Reverting parks the cursor so "Mégis a változat" can
 * redo it; making a new variant drops anything that was parked.
 */
import type { SheetItem } from "../bindings/SheetItem";
import type { VariantMode } from "../bindings/VariantMode";
import type { VariantResult } from "../bindings/VariantResult";

export interface VariantEntry {
  item: SheetItem;
  diagramsUpdated: boolean;
  staticFigureWarning: boolean;
}

export interface VariantTrack {
  original: SheetItem;
  variants: VariantEntry[];
  /** Index into `variants` of what is on the sheet; -1 = the original. */
  cursor: number;
  /** Cursor to return to after a revert (redo); -1 = nothing to redo. */
  parked: number;
  mode: VariantMode;
}

export const entryOf = (r: VariantResult): VariantEntry => ({
  item: r.item,
  diagramsUpdated: r.diagrams_updated,
  staticFigureWarning: r.static_figure_warning,
});

export function startTrack(original: SheetItem, mode: VariantMode, first: VariantEntry): VariantTrack {
  return { original, variants: [first], cursor: 0, parked: -1, mode };
}

/** A new variant of the same original: replaces anything parked and becomes the current one. */
export function pushVariant(t: VariantTrack, mode: VariantMode, entry: VariantEntry): VariantTrack {
  const kept = t.variants.slice(0, t.cursor + 1);
  return { ...t, variants: [...kept, entry], cursor: kept.length, parked: -1, mode };
}

export const isOnVariant = (t: VariantTrack): boolean => t.cursor >= 0;
export const canRedo = (t: VariantTrack): boolean => t.cursor === -1 && t.parked >= 0;
export const current = (t: VariantTrack): VariantEntry | null => (t.cursor >= 0 ? (t.variants[t.cursor] ?? null) : null);

export function revert(t: VariantTrack): VariantTrack {
  return t.cursor < 0 ? t : { ...t, parked: t.cursor, cursor: -1 };
}

export function redo(t: VariantTrack): VariantTrack {
  return canRedo(t) ? { ...t, cursor: t.parked, parked: -1 } : t;
}

/** The item that belongs on the sheet for this track state. */
export const shownItem = (t: VariantTrack): SheetItem => current(t)?.item ?? t.original;

/** Keeps the sheet-side `id` even if the backend returned another one. */
export const withId = (item: SheetItem, id: string): SheetItem => (item.id === id ? item : { ...item, id });
