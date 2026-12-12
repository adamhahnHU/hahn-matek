// @vitest-environment jsdom
/**
 * „Ábra fotóról” placeholder: waits on the claim, hands over the figure once, and releases the claim when closed.
 */
import { flushSync, mount, unmount } from "svelte";
import { afterEach, describe, expect, it, vi } from "vitest";

import { setBackendForTests } from "../api/transport";
import type { Figure } from "../bindings/Figure";
import type { FigureListenStatus } from "../bindings/FigureListenStatus";
import PhotoFigurePlaceholder from "./PhotoFigurePlaceholder.svelte";

const FIG: Figure = { kind: "asset", id: "p1", path: "photos/p1.png", mime: "image/png", alt_hu: null, width_mm: 70 };

function fakeBackend(statuses: FigureListenStatus[]) {
  const calls: [string, Record<string, unknown>][] = [];
  setBackendForTests(async (cmd, args) => {
    calls.push([cmd, args]);
    switch (cmd) {
      case "figure_listen_start":
        return { claim_id: "c1" };
      case "figure_listen_status":
        return statuses.length > 1 ? statuses.shift() : statuses[0];
      case "telegram_status":
        return { token_configured: true, bot_username: "hm_bot", paired_user_id: 1, paired_name: "Éva", polling: "running", pairing_pending: false };
      default:
        return null;
    }
  });
  return calls;
}

const tick = () => new Promise((r) => setTimeout(r, 15));

afterEach(() => {
  setBackendForTests(null);
  document.body.innerHTML = "";
});

describe("PhotoFigurePlaceholder", () => {
  it("shows the bot to send to, then inserts the figure once and releases the claim", async () => {
    const calls = fakeBackend([{ state: "waiting" }, { state: "working" }, { state: "ready", figure: FIG, fallback: "offline" }]);
    const onfigure = vi.fn();
    const onclose = vi.fn();
    const target = document.createElement("div");
    document.body.append(target);
    const app = mount(PhotoFigurePlaceholder, { target, props: { onfigure, onclose, pollMs: 40 } });
    await tick();
    flushSync();
    expect(target.textContent).toContain("@hm_bot");
    for (let i = 0; i < 40 && onfigure.mock.calls.length === 0; i++) await tick();
    expect(onfigure).toHaveBeenCalledTimes(1);
    expect(onfigure).toHaveBeenCalledWith(FIG, "offline");
    expect(calls.some(([c, a]) => c === "figure_listen_cancel" && a["claim_id"] === "c1")).toBe(true);
    await tick();
    expect(onfigure).toHaveBeenCalledTimes(1);
    expect(onclose).not.toHaveBeenCalled();
    unmount(app);
  });

  it("Mégse releases the waiting claim", async () => {
    const calls = fakeBackend([{ state: "waiting" }]);
    const onclose = vi.fn();
    const target = document.createElement("div");
    document.body.append(target);
    const app = mount(PhotoFigurePlaceholder, { target, props: { onfigure: vi.fn(), onclose, pollMs: 5 } });
    await tick();
    flushSync();
    const cancel = [...target.querySelectorAll("button")].find((b) => b.textContent?.includes("Mégse"));
    cancel?.click();
    expect(onclose).toHaveBeenCalledTimes(1);
    expect(calls.some(([c]) => c === "figure_listen_cancel")).toBe(true);
    unmount(app);
  });
});

describe("PhotoFigurePlaceholder closed early", () => {
  it("releases a claim that arrives after it was closed", async () => {
    let release: (v: unknown) => void = () => {};
    const calls: string[] = [];
    setBackendForTests(async (cmd) => {
      calls.push(cmd);
      if (cmd === "figure_listen_start") return new Promise((r) => (release = r));
      if (cmd === "telegram_status") return { token_configured: false, bot_username: null, paired_user_id: null, paired_name: null, polling: "stopped", pairing_pending: false };
      return null;
    });
    const target = document.createElement("div");
    document.body.append(target);
    const app = mount(PhotoFigurePlaceholder, { target, props: { onfigure: vi.fn(), onclose: vi.fn(), pollMs: 5 } });
    await tick();
    unmount(app);
    release({ claim_id: "late" });
    await tick();
    expect(calls).toContain("figure_listen_cancel");
    expect(calls).not.toContain("figure_listen_status");
  });
});
