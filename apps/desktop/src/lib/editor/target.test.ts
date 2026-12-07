import { describe, expect, it } from "vitest";

import { editing, type MathViewHandle } from "./editing.svelte";
import { resolveTarget } from "./target";

const ed = (): never => ({ isActive: () => false, can: () => ({ undo: () => false, redo: () => false }) }) as never;

function view(owner: unknown, connected = true, display = false): MathViewHandle {
  return {
    field: { isConnected: connected } as never,
    owner: owner as never,
    display,
    close: () => {},
    open: () => {},
    pos: () => 1,
  };
}

describe("resolveTarget", () => {
  const A = {};
  const B = {};
  it("no editor means no target", () => {
    expect(resolveTarget({ editor: null, math: null, mathFocused: false })).toBe("none");
  });
  it("the focused formula of the active editor wins", () => {
    expect(resolveTarget({ editor: A, math: { owner: A, connected: true }, mathFocused: true })).toBe("math");
  });
  it("a formula of another editor is never a target", () => {
    expect(resolveTarget({ editor: B, math: { owner: A, connected: true }, mathFocused: true })).toBe("text");
  });
  it("a blurred or detached formula falls back to the text caret", () => {
    expect(resolveTarget({ editor: A, math: { owner: A, connected: true }, mathFocused: false })).toBe("text");
    expect(resolveTarget({ editor: A, math: { owner: A, connected: false }, mathFocused: true })).toBe("text");
  });
});

describe("editing controller target tracking", () => {
  it("drops the old formula when a new editor attaches before the old one is detached", () => {
    const a = ed();
    const b = ed();
    editing.attach(a);
    editing.setActiveMath(view(a));
    expect(editing.target).toBe("math");
    editing.attach(b);
    expect(editing.activeMath).toBeNull();
    expect(editing.target).toBe("text");
    editing.detach(a);
    expect(editing.editor).toBe(b);
    editing.detach(b);
    expect(editing.target).toBe("none");
  });
  it("blur clears the formula target, detach clears the tools", () => {
    const a = ed();
    editing.attach(a);
    const va = view(a);
    editing.setActiveMath(va);
    editing.setMathFocus(va, false);
    expect(editing.target).toBe("text");
    editing.toolsOpen = true;
    editing.detach(a);
    expect(editing.toolsOpen).toBe(false);
  });
});
