/**
 * Fill-in diagrams ("Tanulói kitöltésre"): the teacher marks values of a figure that stay empty on the printed sheet.
 *
 * Adapter: the backend spec carries the marked values as an additive list of keys (`student_blanks`, or
 * `blank_labels` in the alternative spelling). Until the generated bindings contain it, the field is read and
 * written through this module only, so the forms never depend on the exact binding.
 *
 * Keys: triangle `side:0|1|2` (a, b, c) and `angle:0|1|2` (A, B, C); number line `point:0…` (the bounded endpoints of
 * the intervals, in order).
 */
import type { DiagramSpec } from "../bindings/DiagramSpec";
import { hu } from "../i18n/hu";

type Carrier = { student_blanks?: string[]; blank_labels?: string[] };

export interface BlankChoice {
  key: string;
  /** Hungarian label for the toggle. */
  label: string;
  group: "sides" | "angles" | "points";
}

const carrier = (spec: DiagramSpec): Carrier => spec as unknown as Carrier;

/** Kinds of figure that can have fill-in values. */
export function supportsBlanks(spec: DiagramSpec): boolean {
  return spec.kind === "triangle" || spec.kind === "number_line";
}

/** The values currently left empty for the student. */
export function blanksOf(spec: DiagramSpec): string[] {
  const c = carrier(spec);
  return [...(c.student_blanks ?? c.blank_labels ?? [])];
}

/** Writes the list (an empty list removes the field's content). */
export function setBlanks(spec: DiagramSpec, keys: readonly string[]): void {
  const c = carrier(spec);
  if ("blank_labels" in c && !("student_blanks" in c)) c.blank_labels = [...keys];
  else c.student_blanks = [...keys];
}

/** Toggles one value; keys keep the order of `choices`. */
export function toggleBlank(current: readonly string[], key: string, on: boolean, choices: readonly BlankChoice[]): string[] {
  const set = new Set(current);
  if (on) set.add(key);
  else set.delete(key);
  return choices.map((c) => c.key).filter((k) => set.has(k));
}

/** The values of this figure a teacher can leave empty. */
export function blankChoices(spec: DiagramSpec): BlankChoice[] {
  const b = hu.editor.blanks;
  if (spec.kind === "triangle") {
    const out: BlankChoice[] = [];
    const sideNames = ["a", "b", "c"];
    spec.side_labels.forEach((l, i) => {
      if (l.trim() !== "") out.push({ key: `side:${i}`, label: b.side(sideNames[i] ?? ""), group: "sides" });
    });
    spec.angle_labels.forEach((l, i) => {
      if (l.trim() !== "") out.push({ key: `angle:${i}`, label: b.angle(spec.vertex_labels[i]?.trim() || ["A", "B", "C"][i] || ""), group: "angles" });
    });
    return out;
  }
  if (spec.kind === "number_line") {
    const out: BlankChoice[] = [];
    let n = 0;
    for (const iv of spec.intervals) {
      for (const end of [iv.from, iv.to]) {
        if (end) {
          out.push({ key: `point:${n}`, label: b.point(n + 1), group: "points" });
          n++;
        }
      }
    }
    return out;
  }
  return [];
}

/** Drops marks whose value no longer exists (e.g. a label was cleared). */
export function pruneBlanks(spec: DiagramSpec): string[] {
  const valid = new Set(blankChoices(spec).map((c) => c.key));
  return blanksOf(spec).filter((k) => valid.has(k));
}
