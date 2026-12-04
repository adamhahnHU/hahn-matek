/**
 * „Másik változat” bookkeeping (pure, unit-tested). A track remembers the original sheet item and every variant made
 * from it; `cursor = -1` means the original is on the sheet, `0..variants.length-1` selects any generated variant.
 * Generating a new variant ALWAYS appends to `variants` without discarding earlier ones so the teacher can switch
 * freely between the original and every generated variant.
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

/** Appends a new variant without discarding any earlier generated variants, and switches to it. */
export function pushVariant(t: VariantTrack, mode: VariantMode, entry: VariantEntry): VariantTrack {
  const variants = [...t.variants, entry];
  return { ...t, variants, cursor: variants.length - 1, parked: -1, mode };
}

export const isOnVariant = (t: VariantTrack): boolean => t.cursor >= 0;
export const canRedo = (t: VariantTrack): boolean => t.cursor === -1 && t.parked >= 0 && t.parked < t.variants.length;
export const current = (t: VariantTrack): VariantEntry | null => (t.cursor >= 0 ? (t.variants[t.cursor] ?? null) : null);

/** Jumps directly to the original (`index = -1`) or any generated variant (`0 <= index < variants.length`). */
export function selectVariant(t: VariantTrack, index: number): VariantTrack {
  if (index === t.cursor) return t;
  if (index < 0) return { ...t, parked: t.cursor >= 0 ? t.cursor : t.parked, cursor: -1 };
  if (index >= t.variants.length) return t;
  return { ...t, cursor: index, parked: -1 };
}

/** Steps backward (`-1`) or forward (`1`) across `[original, v1, v2, ...]`. */
export function stepVariant(t: VariantTrack, delta: -1 | 1): VariantTrack {
  const next = Math.max(-1, Math.min(t.variants.length - 1, t.cursor + delta));
  return selectVariant(t, next);
}

/** Removes one generated variant; returns `null` when no generated variants remain. */
export function removeVariant(t: VariantTrack, index: number): VariantTrack | null {
  if (index < 0 || index >= t.variants.length) return t;
  const variants = t.variants.filter((_, i) => i !== index);
  if (variants.length === 0) return null;
  let cursor = t.cursor;
  if (cursor === index) cursor = Math.min(index, variants.length - 1);
  else if (cursor > index) cursor -= 1;
  let parked = t.parked;
  if (parked === index) parked = -1;
  else if (parked > index) parked -= 1;
  return { ...t, variants, cursor, parked };
}

/** Syncs manual teacher edits on the active sheet item back into the track before switching away. */
export function updateCurrentItem(t: VariantTrack, item: SheetItem): VariantTrack {
  if (t.cursor < 0) return { ...t, original: item };
  const cur = t.variants[t.cursor];
  if (!cur) return t;
  const variants = t.variants.slice();
  variants[t.cursor] = { ...cur, item };
  return { ...t, variants };
}

export function revert(t: VariantTrack): VariantTrack {
  return t.cursor < 0 ? t : selectVariant(t, -1);
}

export function redo(t: VariantTrack): VariantTrack {
  return canRedo(t) ? selectVariant(t, t.parked) : t;
}

/** The item that belongs on the sheet for this track state. */
export const shownItem = (t: VariantTrack): SheetItem => current(t)?.item ?? t.original;

/** Keeps the sheet-side `id` even if the backend returned another one. */
export const withId = (item: SheetItem, id: string): SheetItem => (item.id === id ? item : { ...item, id });
