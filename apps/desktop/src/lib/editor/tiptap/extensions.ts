/**
 * The Tiptap schema of a sheet document — exactly the `hm_math_core::doc` vocabulary (ADR-015 §3):
 * paragraph, text (bold / italic / underline), hardBreak, mathInline, mathDisplay, orderedList, bulletList,
 * listItem, figure (with caption, text wrap ADR-026), figureRow + figureRowItem (ADR-028), table (tableRow, tableHeader, tableCell). Everything else from StarterKit is switched off.
 */
import type { AnyExtension } from "@tiptap/core";
import { Table, TableCell, TableHeader, TableRow } from "@tiptap/extension-table";
import StarterKit from "@tiptap/starter-kit";

import { InlineAnswerSpaces, type InlineAnswerState } from "./answer-preview-ext";
import { FigureNode } from "./figure-node";
import { FigureRowItemNode, FigureRowNode } from "./figure-row-node";
import { MathDisplay, MathInline } from "./math-node";
import { FigureWrap } from "./wrap-ext";

/** Cells hold paragraphs (with text + inline math), disallowing nested tables or figures so tables stay rock-solid. */
const SimpleTableCell = TableCell.extend({ content: "paragraph+" });
const SimpleTableHeader = TableHeader.extend({ content: "paragraph+" });

export function sheetExtensions(inlineAnswers?: InlineAnswerState): AnyExtension[] {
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
    FigureRowNode,
    FigureRowItemNode,
    Table.configure({ resizable: false, HTMLAttributes: { class: "hm-table" } }),
    TableRow,
    SimpleTableHeader,
    SimpleTableCell,
    InlineAnswerSpaces.configure(inlineAnswers ?? { visible: false, blocks: [] }),
    FigureWrap,
  ];
}
