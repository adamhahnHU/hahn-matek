/**
 * Mock handlers for diagrams ("Bemutató mód" only). The demo renderer in `lib/diagrams/mock/` is a simplified
 * TypeScript stand-in for `crates/diagrams`; it follows the same contract (spec in, print-safe SVG out, stable
 * `{ code: "diagram", reason: { code } }` refusals) so the Diagram Studio behaves the same in the browser.
 */
import type { DegreeSequenceResult } from "../../bindings/DegreeSequenceResult";
import type { DiagramSpec } from "../../bindings/DiagramSpec";
import type { RenderedDiagram } from "../../bindings/RenderedDiagram";
import type { HitRegion } from "../../bindings/HitRegion";
import type { VennRegion } from "../../bindings/VennRegion";
import { DEMO_SAMPLE_SHAPES, KINDS, defaultSpec, type DiagramKind } from "../../diagrams/model";
import { renderCoordinate } from "../../diagrams/mock/coordinate";
import { renderNumberLine } from "../../diagrams/mock/numberLine";
import { renderShape } from "../../diagrams/mock/shape";
import { renderTriangle } from "../../diagrams/mock/triangle";
import { SAMPLES, SOLID_SAMPLES } from "../../diagrams/mock/samples";
import { renderVenn, vennRegions } from "../../diagrams/mock/venn";
import type { Handlers } from "./index";

export function renderMock(spec: DiagramSpec): RenderedDiagram {
  switch (spec.kind) {
    case "coordinate":
      return renderCoordinate(spec);
    case "triangle":
      return renderTriangle(spec);
    case "shape": {
      // The solids added with A.6 have no demo renderer: show the real renderer's sample of that solid.
      if (DEMO_SAMPLE_SHAPES.includes(spec.shape)) {
        const sample = SOLID_SAMPLES[spec.shape];
        if (!sample) throw { code: "render_failed" };
        return sample;
      }
      return renderShape(spec);
    }
    case "venn":
      return renderVenn(spec);
    case "number_line":
      return renderNumberLine(spec);
    case "chart":
      // No demo renderer for the new kinds (ADR-021 §7): show the real renderer's sample of the default spec.
      if (!SAMPLES.chart) throw { code: "render_failed" };
      return SAMPLES.chart;
    case "graph":
      if (!SAMPLES.graph) throw { code: "render_failed" };
      return SAMPLES.graph;
    case "geometry":
      if (!SAMPLES.geometry) throw { code: "render_failed" };
      return SAMPLES.geometry;
    case "tree":
      if (!SAMPLES.tree) throw { code: "render_failed" };
      return SAMPLES.tree;
  }
}

/** Havel–Hakimi, mirroring `hm_math_core::graph::havel_hakimi` (demo mode only). */
export function havelHakimi(seq: number[]): DegreeSequenceResult {
  const n = seq.length;
  if (seq.reduce((a, b) => a + b, 0) % 2 === 1) return { status: "odd_sum" };
  const big = seq.find((d) => d >= Math.max(1, n));
  if (big !== undefined) return { status: "degree_too_large", degree: big };
  const rest = [...seq];
  const edges: [number, number][] = [];
  for (;;) {
    const order = rest.map((_, i) => i).filter((i) => rest[i]! > 0);
    if (order.length === 0) break;
    order.sort((x, y) => rest[y]! - rest[x]! || x - y);
    const v = order[0]!;
    const d = rest[v]!;
    if (d > order.length - 1) return { status: "not_graphic" };
    rest[v] = 0;
    for (const u of order.slice(1, d + 1)) {
      rest[u]! -= 1;
      edges.push([Math.min(u, v), Math.max(u, v)]);
    }
  }
  edges.sort((a, b) => a[0] - b[0] || a[1] - b[1]);
  return { status: "graph", edges };
}

export const diagramHandlers: Handlers = {
  graph_from_degrees: (args) => {
    const degrees = args.degrees as number[];
    if (!Array.isArray(degrees) || degrees.length === 0 || degrees.length > 20)
      throw { code: "invalid_input", field: "degrees" };
    return havelHakimi(degrees);
  },
  default_diagram: (args) => {
    const kind = args.kind as DiagramKind;
    if (!KINDS.includes(kind)) throw { code: "invalid_args" };
    return defaultSpec(kind);
  },
  render_diagram: (args) => renderMock(args.spec as DiagramSpec),
  venn_regions: (args): VennRegion[] => {
    const spec = args.spec as DiagramSpec;
    return spec.kind === "venn" ? vennRegions(spec) : [];
  },
  diagram_hit_regions: (args): HitRegion[] => {
    const spec = args.spec as DiagramSpec;
    return spec.kind === "venn"
      ? vennRegions(spec).map((r) => ({
          id: r.id,
          kind: "region",
          path: r.path,
        }))
      : [];
  },
  // Demo mode shows a fixed sample picture for geometry, so there is nothing to drag or convert.
  geometry_frame: () => null,
  diagram_to_geometry: () => {
    throw { code: "not_implemented" };
  },
};
