// @vitest-environment jsdom
/**
 * Component-level guard for the crash in the UX audit (§10): the tree form calls the limit checks from its template
 * with the reactive `$state` proxy, which `structuredClone` cannot copy. Mounts the real form with a proxied spec.
 */
import { flushSync, mount, unmount } from "svelte";
import { afterEach, describe, expect, it } from "vitest";

import TreeForm from "./TreeForm.svelte";
import { addLevel, ballsWithoutReplacement, canAddBranch, canAddLevel, coinTwice, diceSixThrice, type TreeSpecT } from "./treeForms";

afterEach(() => {
  document.body.innerHTML = "";
});

describe("TreeForm on a reactive spec", () => {
  it("the limit checks read a $state proxy without copying or changing it", () => {
    const spec = $state(coinTwice());
    const before = JSON.stringify($state.snapshot(spec));
    expect(canAddLevel(spec)).toBe(true);
    expect(canAddBranch(spec, [])).toBe(true);
    expect(canAddBranch(spec, [0, 1])).toBe(true);
    expect(JSON.stringify($state.snapshot(spec))).toBe(before);
    // The editing helpers also accept the proxy (they copy it first).
    expect(addLevel(spec).branches[0]?.children?.[0]?.children).toHaveLength(2);
  });

  it.each([
    ["coin", coinTwice],
    ["balls", ballsWithoutReplacement],
    ["dice", diceSixThrice],
  ] as const)("opens on the %s preset and adds a level", (_name, preset) => {
    const target = document.createElement("div");
    document.body.append(target);
    const state = $state({ spec: preset() as TreeSpecT });
    const app = mount(TreeForm, {
      target,
      props: {
        get spec() {
          return state.spec;
        },
        problem: null,
        onChange: (next: TreeSpecT) => (state.spec = next),
      },
    });
    flushSync();
    const rowsBefore = target.querySelectorAll("input[id^='n-']").length;
    expect(rowsBefore).toBeGreaterThan(0);
    const add = [...target.querySelectorAll("button")].find((b) => b.textContent?.includes("Szint hozzáadása"));
    expect(add).toBeDefined();
    if (!add!.disabled) {
      add!.click();
      flushSync();
      expect(target.querySelectorAll("input[id^='n-']").length).toBeGreaterThan(rowsBefore);
    }
    // Leaf rows carry the result field while the product column is on (all presets have it on).
    expect(target.querySelectorAll("input[id^='r-']").length).toBeGreaterThan(0);
    unmount(app);
  });
});
