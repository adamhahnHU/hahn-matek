// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from "vitest";

import { PRINT_CSS, PRINT_ROOT_ID, buildPrintRoot, printPages, removePrintRoot, type PrintEnv } from "./print";
import { ZOOM_FIT, nextZoom, zoomWidthPx } from "./preview-logic";

const PAGES = ["data:image/png;base64,AAAA", "data:image/png;base64,BBBB"];

function env(print: () => void): { env: PrintEnv; fire: () => void } {
  let handler: (() => void) | null = null;
  const e: PrintEnv = {
    document,
    print,
    addEventListener: (_t, cb) => {
      handler = cb;
    },
    removeEventListener: () => {
      handler = null;
    },
    setTimeout: () => 1,
    clearTimeout: () => undefined,
  };
  return { env: e, fire: () => handler?.() };
}

afterEach(() => {
  document.body.innerHTML = "";
});

describe("print container", () => {
  it("builds one image per page with the print-only rules", () => {
    const root = buildPrintRoot(document, PAGES);
    expect(root.id).toBe(PRINT_ROOT_ID);
    expect(root.querySelectorAll("img")).toHaveLength(2);
    expect(root.querySelector("img")?.getAttribute("src")).toBe(PAGES[0]);
    const css = root.querySelector("style")?.textContent ?? "";
    expect(css).toBe(PRINT_CSS);
    expect(css).toContain("body > *:not(#hm-print)");
    expect(css).toContain("size: A4");
    expect(css).toContain("210mm");
    expect(css).toContain("297mm");
    expect(css).toContain("break-after: page");
  });

  it("is mounted while printing and removed afterwards", async () => {
    const seen: boolean[] = [];
    const { env: e, fire } = env(() => {
      seen.push(!!document.getElementById(PRINT_ROOT_ID));
      queueMicrotask(fire);
    });
    await printPages(PAGES, e);
    expect(seen).toEqual([true]);
    expect(document.getElementById(PRINT_ROOT_ID)).toBeNull();
  });

  it("removes the container even when printing throws", async () => {
    const { env: e } = env(() => {
      throw new Error("no printer");
    });
    await printPages(PAGES, e);
    expect(document.getElementById(PRINT_ROOT_ID)).toBeNull();
  });

  it("replaces a leftover container and prints nothing for an empty document", async () => {
    document.body.appendChild(buildPrintRoot(document, ["x"]));
    const print = vi.fn();
    await printPages([], env(print).env);
    expect(print).not.toHaveBeenCalled();
    removePrintRoot(document);
    expect(document.getElementById(PRINT_ROOT_ID)).toBeNull();
  });
});

describe("preview zoom", () => {
  it("starts at 100 % from fit-width and steps within the limits", () => {
    expect(nextZoom(ZOOM_FIT, 1)).toBe(100);
    expect(nextZoom(100, 1)).toBe(125);
    expect(nextZoom(100, -1)).toBe(75);
    expect(nextZoom(50, -1)).toBe(50);
    expect(nextZoom(200, 1)).toBe(200);
  });

  it("converts the zoom to a page width", () => {
    expect(zoomWidthPx(ZOOM_FIT)).toBeNull();
    expect(zoomWidthPx(100)).toBe(794);
    expect(zoomWidthPx(50)).toBe(397);
  });
});
