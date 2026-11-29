/** Pure helpers for the Telegram wizard (unit-tested). */
import type { TelegramStatus } from "../bindings/TelegramStatus";

/** 1 = bot key, 2 = pair the phone, 3 = done. */
export function currentStep(s: Pick<TelegramStatus, "token_configured" | "paired_user_id">): 1 | 2 | 3 {
  if (!s.token_configured) return 1;
  return s.paired_user_id == null ? 2 : 3;
}

export function pairingSecondsLeft(expiresAt: string, nowMs: number): number {
  const t = Date.parse(expiresAt);
  return Number.isNaN(t) ? 0 : Math.max(0, Math.ceil((t - nowMs) / 1000));
}

/** `9:05` */
export function formatCountdown(seconds: number): string {
  const s = Math.max(0, Math.floor(seconds));
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
}
