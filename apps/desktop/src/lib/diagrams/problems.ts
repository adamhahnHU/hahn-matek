/**
 * Turns a renderer refusal (`CommandError::Diagram { reason }`) into a Hungarian explanation plus the form fields
 * to highlight. The backend decides validity; this only points at the likely culprits.
 */
import type { CommandError } from "../bindings/CommandError";
import type { DiagramError } from "../bindings/DiagramError";
import type { DiagramSpec } from "../bindings/DiagramSpec";
import { errorText } from "../errors";
import { hu } from "../i18n/hu";
import { coordinateProblem } from "./coordForms";
import { SHAPES, dimValue, sidesFromInputs, triangleProblem, type SpecOf } from "./model";
import { objectName, pointTitle, stepIndex } from "./geometry";
import { fill } from "./num";

export interface Problem {
  message: string;
  /** Field ids the forms highlight: `x`, `y`, `sides`, `a`/`b`/`c`/`h`/`r`/`angle_deg`, `axis`, `interval0` … */
  fields: string[];
}

const P = hu.diagrams.problems;

export function describeProblem(err: unknown, spec: DiagramSpec): Problem {
  const e = err as CommandError | null;
  if (!e || typeof e !== "object" || e.code !== "diagram")
    return { message: errorText(err), fields: [] };
  const reason = e.reason.code;

  switch (spec.kind) {
    case "coordinate":
      return coordinateProblem(spec, reason);
    case "triangle": {
      const sides = sidesFromInputs(spec.template, {
        a: spec.sides[0],
        b: spec.sides[1],
        c: spec.sides[2],
      });
      const kind = triangleProblem(sides);
      return {
        message:
          kind === "non_positive" ? P.nonPositiveSide : P.invalid_triangle,
        fields: ["sides"],
      };
    }
    case "shape": {
      const info = SHAPES[spec.shape];
      const topKey =
        spec.shape === "truncated_cone"
          ? "r2"
          : spec.shape === "truncated_pyramid"
            ? "a2"
            : null;
      const baseKey = spec.shape === "truncated_cone" ? "r" : "a";
      if (
        topKey &&
        dimValue(spec, topKey) > 0 &&
        dimValue(spec, baseKey) > 0 &&
        dimValue(spec, topKey) >= dimValue(spec, baseKey)
      )
        return { message: P.frustumTop, fields: [topKey] };
      const angleBad =
        info.dims.some((d) => d.key === "angle_deg") &&
        !(spec.angle_deg > 0 && spec.angle_deg < 180);
      const bad = info.dims
        .filter((d) => (d.key === "angle_deg" ? angleBad : !(dimValue(spec, d.key) > 0)))
        .map((d) => d.key as string);
      return {
        message:
          angleBad && bad.length === 1 ? P.angleRange : P.invalid_dimension,
        fields: bad.length ? bad : info.dims.map((d) => d.key),
      };
    }
    case "venn":
      return {
        message: reason === "invalid_count" ? P.setCount : P.generic,
        fields: [],
      };
    case "number_line": {
      if (reason === "invalid_count")
        return spec.points && spec.points.length > 12
          ? { message: P.pointCount, fields: ["points"] }
          : { message: P.intervalCount, fields: ["intervals"] };
      if (spec.min >= spec.max || !(spec.step > 0))
        return { message: P.numberLineRange, fields: ["axis"] };
      const bad = spec.intervals.flatMap((iv, i) =>
        iv.from && iv.to && iv.from.value > iv.to.value ? [`interval${i}`] : [],
      );
      if (bad.length) return { message: P.intervalOrder, fields: bad };
      return { message: P.numberLineRange, fields: ["axis"] };
    }
    case "chart": {
      if (reason === "invalid_count")
        return { message: P.chartCount, fields: ["data"] };
      if (reason === "invalid_range") {
        const bars =
          spec.chart === "bar" ||
          spec.chart === "grouped_bar" ||
          spec.chart === "histogram";
        const min = spec.y_min ?? 0;
        const max = spec.y_max ?? 0;
        const ordered =
          spec.y_max === undefined || spec.y_min === undefined || min < max;
        if (bars && ordered && (min > 0 || max < 0))
          return { message: P.chartBarsFromZero, fields: ["axis"] };
        return { message: P.chartAxis, fields: ["axis"] };
      }
      return { message: P.chartData, fields: ["data"] };
    }
    case "graph": {
      if (reason === "invalid_count")
        return { message: P.graphCount, fields: ["data"] };
      return { message: P.graphData, fields: ["data"] };
    }
    case "tree":
      return reason === "invalid_count"
        ? { message: P.treeCount, fields: ["data"] }
        : { message: P.treeData, fields: ["data"] };
    case "geometry":
      return geometryProblem(spec, e.reason);
  }
}

/** Names the failing construction step the way the teacher sees it in the point and object lists. */
export function geometryStepName(spec: SpecOf<"geometry">, id: string): string {
  const step = stepIndex(spec, id);
  if (step && "point" in step) return pointTitle(spec.points[step.point]!);
  if (step && "object" in step) return objectName(spec, step.object);
  return fill(P.geometryNamedObject, { name: id });
}

function geometryProblem(
  spec: SpecOf<"geometry">,
  reason: DiagramError,
): Problem {
  switch (reason.code) {
    case "invalid_count":
      return { message: P.geometryCount, fields: ["data"] };
    case "unknown_reference":
      return {
        message: fill(P.geometryUnknown, {
          name: geometryStepName(spec, reason.id),
        }),
        fields: ["data", reason.id],
      };
    case "construction_failed":
      return {
        message: fill(P.geometryFailed[reason.reason], {
          name: geometryStepName(spec, reason.id),
        }),
        fields: ["data", reason.id],
      };
    default:
      return { message: P.geometryData, fields: ["data"] };
  }
}
