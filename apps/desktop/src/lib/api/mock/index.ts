/**
 * In-browser mock back-end (only when neither Tauri nor the dev bridge is reachable — "Bemutató mód").
 * Handlers are split per area so parallel work never collides:
 *   bank.ts (status, sources, problems, facets, normalize, AI settings) · sheet.ts (worksheets, export, AI pipelines)
 *   · diagrams.ts (render_diagram, venn_regions, default_diagram).
 */
import type { Args } from "../transport";
import { bankHandlers } from "./bank";
import { diagramHandlers } from "./diagrams";
import { sheetHandlers } from "./sheet";

export type Handler = (args: Args) => unknown;
export type Handlers = Record<string, Handler>;

const handlers: Handlers = { ...bankHandlers, ...sheetHandlers, ...diagramHandlers };

export async function mockBackend(cmd: string, args: Args): Promise<unknown> {
  const h = handlers[cmd];
  if (!h) throw { code: "unknown_command" };
  // Small delay so loading states are visible and realistic.
  await new Promise((r) => setTimeout(r, 40));
  return structuredClone(await h(args));
}
