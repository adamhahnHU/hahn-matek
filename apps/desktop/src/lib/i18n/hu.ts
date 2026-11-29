/**
 * Every teacher-facing string (INV-09), split per feature area so parallel work never collides.
 * Components import `hu` from here; no ad-hoc UI copy elsewhere. `hu.test.ts` rejects developer jargon.
 */
import { bank } from "./parts/bank";
import { common } from "./parts/common";
import { diagrams } from "./parts/diagrams";
import { editor } from "./parts/editor";
import { settings } from "./parts/settings";

export const hu = {
  ...common,
  bank,
  editor,
  diagrams,
  settings,
} as const;
