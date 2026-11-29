/** AI Feladatsor Összeállító: session/pool bookkeeping and request helpers (pure, unit-tested). */
import type { ComposeRequest } from "../bindings/ComposeRequest";
import type { ComposerPreset } from "../bindings/ComposerPreset";
import type { SheetItem } from "../bindings/SheetItem";
import type { SwapResult } from "../bindings/SwapResult";

/** Which cards on the sheet were picked automatically, and what is left to swap in. */
export interface ComposerSession {
  wsUuid: string;
  /** Sheet item ids that came from the composer. */
  autoIds: string[];
  /** Remaining backup problem ids (zero-network swapping). */
  pool: number[];
}

export const PRESETS: ComposerPreset[] = ["beugro", "orai_gyakorlo", "temazaro", "erettsegi_gyakorlo"];

export function newSession(wsUuid: string, itemIds: string[], pool: number[]): ComposerSession {
  return { wsUuid, autoIds: [...itemIds], pool: [...pool] };
}

/** A second composition onto the same sheet adds to what is known; the pool never lists a problem twice. */
export function mergeSession(prev: ComposerSession | undefined, wsUuid: string, itemIds: string[], pool: number[]): ComposerSession {
  if (!prev || prev.wsUuid !== wsUuid) return newSession(wsUuid, itemIds, pool);
  return { wsUuid, autoIds: [...new Set([...prev.autoIds, ...itemIds])], pool: [...new Set([...prev.pool, ...pool])] };
}

export const isAuto = (s: ComposerSession | undefined, wsUuid: string, itemId: string): boolean =>
  !!s && s.wsUuid === wsUuid && s.autoIds.includes(itemId);

export const canSwap = (s: ComposerSession | undefined, wsUuid: string, itemId: string): boolean => isAuto(s, wsUuid, itemId) && s!.pool.length > 0;

/** Problem ids already on the sheet (the backend must not hand them out again). */
export function usedOriginIds(items: readonly SheetItem[]): number[] {
  return [...new Set(items.map((i) => i.origin_problem_id).filter((x): x is number => x != null))];
}

/** After `composer_swap`: the pool shrinks to what the backend returned; an empty answer exhausts it. */
export function afterSwap(s: ComposerSession, result: SwapResult): ComposerSession {
  return { ...s, pool: result.item ? [...result.backup_pool_ids] : [] };
}

/** The request text actually sent: the typed text, or the preset's sentence when nothing was typed. */
export function requestText(text: string, preset: ComposerPreset | null, presetFill: Record<ComposerPreset, string>): string {
  const typed = text.trim();
  return typed || (preset ? presetFill[preset] : "");
}

export function buildRequest(text: string, preset: ComposerPreset | null, presetFill: Record<ComposerPreset, string>): ComposeRequest | null {
  const request_hu = requestText(text, preset, presetFill);
  return request_hu ? { request_hu, preset } : null;
}

/** Toggle: clicking the active preset clears it. */
export const togglePreset = (current: ComposerPreset | null, clicked: ComposerPreset): ComposerPreset | null => (current === clicked ? null : clicked);
