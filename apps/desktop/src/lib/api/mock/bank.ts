/** Mock handlers for bank/sources/status. PLACEHOLDER — owned by the bank workstream. */
import type { Handlers } from "./index";

export const bankHandlers: Handlers = {
  app_status: () => ({
    version: "0.1.0",
    schema_version: 2,
    counts: { problems: 0, sources: 0, inbox_pending: 0, worksheets: 0 },
    seeded_now: false,
    ai_configured: false,
  }),
};
