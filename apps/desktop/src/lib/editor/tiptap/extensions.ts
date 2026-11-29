/**
 * The Tiptap schema of a sheet document — exactly the `hm_math_core::doc` vocabulary (ADR-015 §3):
 * paragraph, text (bold / italic / underline), hardBreak, mathInline, mathDisplay, orderedList, bulletList,
 * listItem, figure. Everything else from StarterKit is switched off.
 */
import type { AnyExtension } from "@tiptap/core";
import StarterKit from "@tiptap/starter-kit";

import { FigureNode } from "./figure-node";
import { MathDisplay, MathInline } from "./math-node";

export function sheetExtensions(): AnyExtension[] {
  return [
    StarterKit.configure({
      heading: false,
      blockquote: false,
      code: false,
      codeBlock: false,
      horizontalRule: false,
      strike: false,
      link: false,
      dropcursor: false,
      trailingNode: false,
      undoRedo: { depth: 200, newGroupDelay: 600 },
    }),
    MathInline,
    MathDisplay,
    FigureNode,
  ];
}
