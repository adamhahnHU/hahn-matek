/**
 * Every teacher-facing string (INV-09), split per feature area so parallel work never collides.
 * Components import `hu` from here; no ad-hoc UI copy elsewhere. `hu.test.ts` rejects developer jargon.
 */
import { bank } from "./parts/bank";
import { inbox, telegram } from "./parts/capture";
import { common } from "./parts/common";
import { composer, variant } from "./parts/composer";
import { dedup } from "./parts/dedup";
import { diagrams } from "./parts/diagrams";
import { editor } from "./parts/editor";
import { erettsegi } from "./parts/erettsegi";
import { imports } from "./parts/imports";
import { settings } from "./parts/settings";
import { topics } from "./parts/topics";

export const hu = {
  ...common,
  bank,
  editor,
  diagrams,
  settings,
  telegram,
  inbox,
  imports,
  variant,
  composer,
  erettsegi,
  dedup,
  topics,
} as const;
