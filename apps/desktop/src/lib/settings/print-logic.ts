/**
 * Print preferences logic (Beállítások → Nyomtatás): the defaults (generated from the backend, so the built-in
 * document types cannot drift), font-size steps and the working-time parser. Document types and header layouts live
 * in `header-logic.ts`.
 */
import type { PrintPrefs } from "../bindings/PrintPrefs";
import defaults from "../bindings/defaultPrintPrefs.json";

/** Built-in defaults, identical to `hm_store::PrintPrefs::default()` (exported by `cargo test`). */
export function defaultPrintPrefs(): PrintPrefs {
  return structuredClone(defaults) as PrintPrefs;
}

export const FONT_SIZES = [
  { id: "small", pt: 10 },
  { id: "normal", pt: 11 },
  { id: "large", pt: 12 },
] as const;
export type FontSizeId = (typeof FONT_SIZES)[number]["id"];

/** The closest named font size for a stored point size (10–13). */
export function fontSizeId(pt: number): FontSizeId {
  if (pt <= 10) return "small";
  if (pt >= 12) return "large";
  return "normal";
}

export function fontSizePt(id: FontSizeId): number {
  return FONT_SIZES.find((f) => f.id === id)?.pt ?? 11;
}

/** Working time field: whole minutes 0–300 (0 = blank line). */
export function parseMinutes(text: string): number {
  const n = Number.parseInt(text.replace(/\D/g, ""), 10);
  return Number.isFinite(n) ? Math.min(300, Math.max(0, n)) : 0;
}
