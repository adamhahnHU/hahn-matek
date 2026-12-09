/**
 * In-browser mock back-end (only when neither Tauri nor the dev bridge is reachable — "Bemutató mód").
 * Handlers are split per area so parallel work never collides:
 *   bank.ts (status, sources, problems, facets, normalize, AI settings) · sheet.ts (worksheets, export, AI pipelines)
 *   · diagrams.ts (render_diagram, venn_regions, diagram_hit_regions, default_diagram) · capture.ts (Telegram, Beérkezett fotók)
 * · imports.ts (feladatcsomag, Word) · composer.ts (Másik változat, Összeállítás kérés alapján) · dedup.ts (duplikátumok) · topics.ts (témakörfa).
 */
import type { Args } from "../transport";
import { bankHandlers } from "./bank";
import { captureHandlers } from "./capture";
import { composerHandlers } from "./composer";
import { dedupHandlers } from "./dedup";
import { diagramHandlers } from "./diagrams";
import { erettsegiHandlers } from "./erettsegi";
import { importHandlers } from "./imports";
import { sheetHandlers } from "./sheet";
import { topicHandlers } from "./topics";

export type Handler = (args: Args) => unknown;
export type Handlers = Record<string, Handler>;

const handlers: Handlers = {
  ...bankHandlers,
  ...sheetHandlers,
  ...diagramHandlers,
  ...captureHandlers,
  ...importHandlers,
  ...composerHandlers,
  ...erettsegiHandlers,
  ...dedupHandlers,
  ...topicHandlers,
};

export async function mockBackend(cmd: string, args: Args): Promise<unknown> {
  const h = handlers[cmd];
  if (!h) throw { code: "unknown_command" };
  // Small delay so loading states are visible and realistic.
  await new Promise((r) => setTimeout(r, 40));
  return structuredClone(await h(args));
}
