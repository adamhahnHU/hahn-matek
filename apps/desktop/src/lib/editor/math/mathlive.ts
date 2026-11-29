/**
 * MathLive setup for the visual formula editor (ADR-003 §5–8).
 *
 *  - fonts come from `mathlive/static.css` (imported by `doc/math.ts`, bundled by Vite), so MathLive must not try to
 *    fetch them from its own relative folder; sounds are off;
 *  - Hungarian: decimal comma, `tg`/`ctg` operators and shortcuts (no `tan`/`cot`), `*` → `\cdot`, `<=`/`>=`/`!=`;
 *  - INV-01: typing `\` (LaTeX mode) is swallowed, `Esc` never opens LaTeX mode (it commits instead), the context
 *    menu, menu toggle and virtual keyboard are gone — the teacher never sees source.
 */
import "../../doc/math";

import { MathfieldElement } from "mathlive";

let configured = false;

/** Hungarian strings for the few MathLive texts that can still surface (tooltips, screen reader). */
const HU_STRINGS: Record<string, string> = {
  "tooltip.menu": "Menü",
  "tooltip.toggle virtual keyboard": "Billentyűzet",
  "tooltip.copy to clipboard": "Másolás",
  "tooltip.cut to clipboard": "Kivágás",
  "tooltip.paste from clipboard": "Beillesztés",
  "tooltip.undo": "Visszavonás",
  "tooltip.redo": "Újra",
  "tooltip.bold": "Félkövér",
  "tooltip.italic": "Dőlt",
};

export function configureMathLive(): void {
  if (configured) return;
  configured = true;
  MathfieldElement.fontsDirectory = null;
  MathfieldElement.soundsDirectory = null;
  MathfieldElement.decimalSeparator = ",";
  MathfieldElement.strings = { ...MathfieldElement.strings, hu: { ...(MathfieldElement.strings["en"] ?? {}), ...HU_STRINGS } };
  MathfieldElement.locale = "hu";
}

/** Operator macros: canonical form is `\operatorname{tg}` (ADR-004); `\tg`/`\ctg` are accepted on input. */
const MACROS = { tg: "\\operatorname{tg}", ctg: "\\operatorname{ctg}" };

/** Applies per-field settings. Returns a cleanup function for the listeners it installs. */
export function setupField(mf: MathfieldElement, hooks: { onEscape: () => void; onLeave: (dir: "forward" | "backward") => void }): () => void {
  mf.mathVirtualKeyboardPolicy = "manual";
  mf.menuItems = [];
  mf.smartFence = true;
  mf.macros = { ...mf.macros, ...MACROS };

  const shortcuts: Record<string, unknown> = { ...mf.inlineShortcuts };
  delete shortcuts["tan"];
  delete shortcuts["cot"];
  delete shortcuts["cotg"];
  shortcuts["tg"] = "\\operatorname{tg}";
  shortcuts["ctg"] = "\\operatorname{ctg}";
  shortcuts["<="] = "\\le";
  shortcuts[">="] = "\\ge";
  shortcuts["!="] = "\\neq";
  mf.inlineShortcuts = shortcuts as typeof mf.inlineShortcuts;

  // No keybinding may switch to LaTeX mode.
  mf.keybindings = mf.keybindings.filter((kb) => {
    const cmd = kb.command;
    return !(Array.isArray(cmd) && cmd[0] === "switchMode" && cmd[1] === "latex");
  });

  // Capture phase on the host runs before MathLive's own keyboard sink inside the shadow root.
  const onKeyDown = (e: KeyboardEvent) => {
    if (e.isComposing) return;
    if (e.key === "\\") {
      e.preventDefault();
      e.stopImmediatePropagation();
      return;
    }
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopImmediatePropagation();
      hooks.onEscape();
      return;
    }
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    if (e.key === "*") {
      e.preventDefault();
      e.stopImmediatePropagation();
      mf.executeCommand(["insert", "\\cdot"]);
      return;
    }
    if (e.key === "." || (e.key === "," && precededByDigit(mf))) {
      // Hungarian decimal comma: `.` (or `,`) right after a digit → `{,}`. A `.` elsewhere stays a period.
      if (precededByDigit(mf)) {
        e.preventDefault();
        e.stopImmediatePropagation();
        mf.executeCommand(["insert", "{,}"]);
      }
    }
  };
  const onMoveOut = (e: Event) => {
    const dir = (e as CustomEvent<{ direction: string }>).detail?.direction;
    if (dir === "forward" || dir === "backward") {
      e.preventDefault();
      hooks.onLeave(dir);
    }
  };
  mf.addEventListener("keydown", onKeyDown, { capture: true });
  mf.addEventListener("move-out", onMoveOut);
  return () => {
    mf.removeEventListener("keydown", onKeyDown, { capture: true });
    mf.removeEventListener("move-out", onMoveOut);
  };
}

function precededByDigit(mf: MathfieldElement): boolean {
  const pos = mf.position;
  if (pos <= 0) return false;
  try {
    const before = mf.getValue(pos - 1, pos, "latex");
    return /^\d$/.test(before);
  } catch {
    return false;
  }
}

/** Creates a configured, empty math field element. */
export function createField(): MathfieldElement {
  configureMathLive();
  return new MathfieldElement();
}
