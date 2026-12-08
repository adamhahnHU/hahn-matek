/**
 * Mock handlers for diagrams ("Bemutató mód" only). The demo renderer in `lib/diagrams/mock/` is a simplified
 * TypeScript stand-in for `crates/diagrams`; it follows the same contract (spec in, print-safe SVG out, stable
 * `{ code: "diagram", reason: { code } }` refusals) so the Diagram Studio behaves the same in the browser.
 */
import type { DiagramSpec } from "../../bindings/DiagramSpec";
import type { RenderedDiagram } from "../../bindings/RenderedDiagram";
import type { HitRegion } from "../../bindings/HitRegion";
import type { VennRegion } from "../../bindings/VennRegion";
import { KINDS, defaultSpec, type DiagramKind } from "../../diagrams/model";
import { renderCoordinate } from "../../diagrams/mock/coordinate";
import { renderNumberLine } from "../../diagrams/mock/numberLine";
import { renderShape } from "../../diagrams/mock/shape";
import { renderTriangle } from "../../diagrams/mock/triangle";
import { renderVenn, vennRegions } from "../../diagrams/mock/venn";
import type { Handlers } from "./index";

export function renderMock(spec: DiagramSpec): RenderedDiagram {
  switch (spec.kind) {
    case "coordinate":
      return renderCoordinate(spec);
    case "triangle":
      return renderTriangle(spec);
    case "shape":
      return renderShape(spec);
    case "venn":
      return renderVenn(spec);
    case "number_line":
      return renderNumberLine(spec);
  }
}

export const diagramHandlers: Handlers = {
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
    return spec.kind === "venn" ? vennRegions(spec).map((r) => ({ id: r.id, kind: "region", path: r.path })) : [];
  },
};
