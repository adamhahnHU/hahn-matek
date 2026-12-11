/**
 * Fill-in diagrams ("Tanulói kitöltésre"): the teacher marks values of a figure that stay empty on the printed sheet.
 *
 * The spec carries the marked values in `blank_labels` (hm-diagrams). Keys are the renderer's ids:
 * triangle `side_a|side_b|side_c` and `angle_a|angle_b|angle_c`; number line `tick:<value>` for an interval endpoint.
 */
import type { DiagramSpec } from "../bindings/DiagramSpec";
import { hu } from "../i18n/hu";

type Carrier = { blank_labels?: string[] | null };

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
  return [...(c.blank_labels ?? [])];
}

/** Writes the list (an empty list removes the field's content). */
export function setBlanks(spec: DiagramSpec, keys: readonly string[]): void {
  const c = carrier(spec);
  if (keys.length === 0) delete c.blank_labels;
  else c.blank_labels = [...keys];
}

/** Toggles one value; keys keep the order of `choices`. */
export function toggleBlank(
  current: readonly string[],
  key: string,
  on: boolean,
  choices: readonly BlankChoice[],
): string[] {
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
      if (l.trim() !== "")
        out.push({
          key: `side_${sideNames[i] ?? "a"}`,
          label: b.side(sideNames[i] ?? ""),
          group: "sides",
        });
    });
    spec.angle_labels.forEach((l, i) => {
      if (l.trim() !== "")
        out.push({
          key: `angle_${sideNames[i] ?? "a"}`,
          label: b.angle(
            spec.vertex_labels[i]?.trim() || ["A", "B", "C"][i] || "",
          ),
          group: "angles",
        });
    });
    return out;
  }
  if (spec.kind === "number_line") {
    const out: BlankChoice[] = [];
    let n = 0;
    for (const iv of spec.intervals) {
      for (const end of [iv.from, iv.to]) {
        if (end) {
          out.push({
            key: `tick:${end.value}`,
            label: b.point(n + 1),
            group: "points",
          });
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
