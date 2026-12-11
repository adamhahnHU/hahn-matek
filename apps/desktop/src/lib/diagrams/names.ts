/** Readable Hungarian names for Venn regions and presets (uses the teacher's own set names). */
import { hu } from "../i18n/hu";
import type { VennPreset } from "./model";
import { fill } from "./num";

const V = hu.diagrams.venn;

function vars(labels: readonly string[]): Record<string, string> {
  return { a: labels[0] || "A", b: labels[1] || "B", c: labels[2] || "C" };
}

/** `a` → "Csak A", `ab` (2 sets) → "A és B közös része (A ∩ B)", `out` → "Egyik halmazban sem". */
export function regionName(
  id: string,
  labels: readonly string[],
  setCount: number,
): string {
  const v = vars(labels);
  if (id === "out") return V.regions.out;
  const letters = id.split("").map((ch) => v[ch] ?? ch);
  if (letters.length === 1)
    return fill(V.regions.only, { a: letters[0] ?? "" });
  if (letters.length === 3) return fill(V.regions.all3, v);
  if (setCount === 2)
    return fill(V.regions.pair2, { a: letters[0] ?? "", b: letters[1] ?? "" });
  const missing = ["a", "b", "c"].find((ch) => !id.includes(ch)) ?? "c";
  return fill(V.regions.pair3, {
    a: letters[0] ?? "",
    b: letters[1] ?? "",
    c: v[missing] ?? "",
  });
}

export function presetLabel(p: VennPreset, labels: readonly string[]): string {
  return fill(
    V.presetLabels[p.id as keyof typeof V.presetLabels],
    vars(labels),
  );
}
