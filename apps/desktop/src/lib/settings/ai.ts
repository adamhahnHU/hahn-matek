/** Pure helpers for Settings → Mesterséges intelligencia (unit-tested). */
import { hu } from "../i18n/hu";

const MODELS = hu.settings.ai.models as Record<string, { name: string; desc: string }>;

/** Hungarian name + description of a model; unknown ids get a neutral label (the raw id is never shown). */
export function modelText(model: string): { name: string; desc: string } {
  return MODELS[model] ?? { name: hu.settings.ai.customModel, desc: "" };
}
