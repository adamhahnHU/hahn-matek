/**
 * In-browser mock back-end (used only when neither Tauri nor the dev bridge is available).
 * PLACEHOLDER — the bank workstream fills it with realistic in-memory data for every command.
 */
import type { Args } from "./transport";

export async function mockBackend(cmd: string, _args: Args): Promise<unknown> {
  switch (cmd) {
    case "app_status":
      return {
        version: "0.1.0",
        schema_version: 2,
        counts: { problems: 0, sources: 0, inbox_pending: 0, worksheets: 0 },
        seeded_now: false,
        ai_configured: false,
      };
    default:
      throw { code: "unknown_command" };
  }
}
