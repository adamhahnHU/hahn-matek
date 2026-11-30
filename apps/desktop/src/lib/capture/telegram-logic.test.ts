import { describe, expect, it } from "vitest";

import { currentStep, formatCountdown, pairingSecondsLeft } from "./telegram-logic";

describe("Telegram wizard", () => {
  it("moves through the three steps", () => {
    expect(currentStep({ token_configured: false, paired_user_id: null })).toBe(1);
    expect(currentStep({ token_configured: true, paired_user_id: null })).toBe(2);
    expect(currentStep({ token_configured: true, paired_user_id: 42 })).toBe(3);
  });

  it("counts the pairing code down and never below zero", () => {
    const now = Date.parse("2026-11-29T10:00:00Z");
    expect(pairingSecondsLeft("2026-11-29T10:10:00Z", now)).toBe(600);
    expect(pairingSecondsLeft("2026-11-29T09:59:00Z", now)).toBe(0);
    expect(pairingSecondsLeft("nonsense", now)).toBe(0);
    expect(formatCountdown(545)).toBe("9:05");
    expect(formatCountdown(-3)).toBe("0:00");
  });
});
