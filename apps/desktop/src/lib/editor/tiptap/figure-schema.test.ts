// @vitest-environment jsdom
import { Node, getSchema } from "@tiptap/core";
import { Node as PMNode } from "@tiptap/pm/model";
import { EditorState, NodeSelection, TextSelection } from "@tiptap/pm/state";
import StarterKit from "@tiptap/starter-kit";
import { describe, expect, it } from "vitest";

import {
  FigureBase,
  FigureRowBase,
  FigureRowItemBase,
  canMergeFigures,
  clearCaptionAt,
  figureRowAt,
  focusCaptionAt,
  mergeFiguresIntoRow,
  splitFigureRow,
} from "./figure-schema";
import type { JsonValue } from "../../bindings/serde_json/JsonValue";
import { toEditorDoc, toStoredDoc } from "../sheet-logic";
import { figureWidthMm } from "./figure-schema";

const MathInline = Node.create({
  name: "mathInline",
  group: "inline",
  inline: true,
  atom: true,
  addAttributes() {
    return { latex: { default: "" } };
  },
});

const schema = getSchema([StarterKit, MathInline, FigureBase, FigureRowBase, FigureRowItemBase]);

function stateOf(content: unknown[]): EditorState {
  return EditorState.create({ doc: PMNode.fromJSON(schema, { type: "doc", content }) });
}

const fig = (ref: string, caption?: string) => ({
  type: "figure",
  attrs: { ref },
  ...(caption ? { content: [{ type: "text", text: caption }] } : {}),
});
const para = (t: string) => ({ type: "paragraph", content: [{ type: "text", text: t }] });

function apply(state: EditorState, cmd: (s: EditorState, d?: (tr: import("@tiptap/pm/state").Transaction) => void) => boolean): EditorState {
  let next = state;
  expect(cmd(state, (tr) => (next = state.apply(tr)))).toBe(true);
  return next;
}

describe("figure captions and rows (ADR-028)", () => {
  it("a figure caption holds text and inline math and round-trips through JSON", () => {
    const doc = {
      type: "doc",
      content: [
        {
          type: "figure",
          attrs: { ref: "a", widthMm: null, align: "center", wrap: false },
          content: [{ type: "text", text: "1. ábra: " }, { type: "mathInline", attrs: { latex: "A \\cup B" } }],
        },
      ],
    };
    expect(PMNode.fromJSON(schema, doc).toJSON()).toEqual(doc);
  });

  it("the text wrap attribute (ADR-026) defaults to off and is stored only when on", () => {
    const wrapped = PMNode.fromJSON(schema, {
      type: "doc",
      content: [
        { type: "figure", attrs: { ref: "a", widthMm: 45, align: "right", wrap: true } },
        { type: "figure", attrs: { ref: "b", align: "left" } },
        { type: "figure", attrs: { ref: "c", align: "center", wrap: true } },
        para("Szöveg"),
      ],
    });
    expect(wrapped.child(0).attrs["wrap"]).toBe(true);
    expect(wrapped.child(1).attrs["wrap"]).toBe(false);
    const stored = toStoredDoc(wrapped.toJSON() as JsonValue) as unknown as { content: { attrs?: unknown }[] };
    expect(stored.content[0]?.attrs).toEqual({ ref: "a", widthMm: 45, align: "right", wrap: true });
    expect(stored.content[1]?.attrs).toEqual({ ref: "b", align: "left" });
    // A centered figure never wraps (the backend normalizes it the same way).
    expect(stored.content[2]?.attrs).toEqual({ ref: "c" });
    // And back: the stored document loads with the same attributes.
    const again = PMNode.fromJSON(schema, stored);
    expect(again.child(0).attrs).toMatchObject({ align: "right", wrap: true, widthMm: 45 });
    expect(again.child(1).attrs["wrap"]).toBe(false);
  });

  it("merges selected consecutive figures into one row and keeps the captions", () => {
    let state = stateOf([para("Szöveg"), fig("a", "A"), fig("b"), fig("c", "C"), para("Vége")]);
    // Selection spanning the captions of the first and the third figure.
    const doc = state.doc;
    const a = 1 + doc.child(0).nodeSize; // start of figure a
    const cStart = a + doc.child(1).nodeSize + doc.child(2).nodeSize;
    state = state.apply(state.tr.setSelection(TextSelection.create(doc, a + 1, cStart + 1)));
    expect(canMergeFigures(state)).toBe(true);
    const next = apply(state, mergeFiguresIntoRow);
    const json = next.doc.toJSON();
    expect(json.content.map((n: { type: string }) => n.type)).toEqual(["paragraph", "figureRow", "paragraph"]);
    const items = json.content[1].content;
    expect(items.map((i: { attrs: { ref: string } }) => i.attrs.ref)).toEqual(["a", "b", "c"]);
    expect(items[0].content[0].text).toBe("A");
    expect(items[1].content).toBeUndefined();
    expect(items[2].content[0].text).toBe("C");
  });

  it("a single selected figure joins the figures right after it", () => {
    let state = stateOf([fig("a"), fig("b"), para("x")]);
    state = state.apply(state.tr.setSelection(NodeSelection.create(state.doc, 0)));
    const next = apply(state, mergeFiguresIntoRow);
    expect(next.doc.child(0).type.name).toBe("figureRow");
    expect(next.doc.child(0).childCount).toBe(2);
  });

  it("is not offered for a lone figure or when a paragraph is between", () => {
    let state = stateOf([fig("a"), para("x"), fig("b")]);
    state = state.apply(state.tr.setSelection(NodeSelection.create(state.doc, 0)));
    expect(canMergeFigures(state)).toBe(false);
    const all = state.apply(state.tr.setSelection(TextSelection.create(state.doc, 1, state.doc.content.size - 1)));
    expect(mergeFiguresIntoRow(all)).toBe(false);
  });

  it("puts at most six figures into one row", () => {
    const state0 = stateOf(["a", "b", "c", "d", "e", "f", "g", "h"].map((r) => fig(r)));
    const state = state0.apply(state0.tr.setSelection(NodeSelection.create(state0.doc, 0)));
    const next = apply(state, mergeFiguresIntoRow);
    expect(next.doc.child(0).childCount).toBe(6);
    expect(next.doc.childCount).toBe(3);
  });

  it("splits a row back into figures with their captions", () => {
    let state = stateOf([
      { type: "figureRow", content: [
        { type: "figureRowItem", attrs: { ref: "a" }, content: [{ type: "text", text: "A" }] },
        { type: "figureRowItem", attrs: { ref: "b" } },
      ] },
    ]);
    state = state.apply(state.tr.setSelection(NodeSelection.create(state.doc, 0)));
    expect(figureRowAt(state)?.node.childCount).toBe(2);
    const next = apply(state, splitFigureRow);
    const json = next.doc.toJSON();
    expect(json.content.map((n: { type: string }) => n.type)).toEqual(["figure", "figure"]);
    expect(json.content[0].content[0].text).toBe("A");
    expect(json.content[1].attrs.ref).toBe("b");
  });

  it("focuses and clears a caption", () => {
    let state = stateOf([fig("a", "Felirat")]);
    const tr = focusCaptionAt(state, 0);
    expect(tr).not.toBeNull();
    state = state.apply(tr!);
    expect(state.selection.$from.parent.type.name).toBe("figure");
    const cleared = state.apply(clearCaptionAt(state, 0)!);
    expect(cleared.doc.child(0).content.size).toBe(0);
    expect(clearCaptionAt(cleared, 0)).toBeNull();
  });
});

describe("loading stored documents", () => {
  it("drops an empty figure row instead of losing the whole document", () => {
    const stored = {
      type: "doc",
      content: [
        { type: "paragraph", content: [{ type: "text", text: "Megmarad" }] },
        { type: "figureRow", attrs: { gapMm: 4 }, content: [] },
        { type: "figureRow" },
      ],
    } as unknown as JsonValue;
    // As stored, the schema refuses it (an editor would open empty).
    expect(() => PMNode.fromJSON(schema, stored as never).check()).toThrow();
    const doc = PMNode.fromJSON(schema, toEditorDoc(stored) as never);
    doc.check();
    expect(doc.childCount).toBe(1);
    expect(doc.textContent).toBe("Megmarad");
    expect(toEditorDoc({ type: "doc", content: [{ type: "figureRow", content: [] }] } as unknown as JsonValue)).toEqual({
      type: "doc",
      content: [{ type: "paragraph" }],
    });
  });

  it("keeps a list item valid when its only child was an empty figure row", () => {
    const stored = {
      type: "doc",
      content: [
        {
          type: "orderedList",
          content: [
            { type: "listItem", content: [{ type: "paragraph", content: [{ type: "text", text: "a) rész" }] }] },
            { type: "listItem", content: [{ type: "figureRow", content: [] }] },
          ],
        },
      ],
    } as unknown as JsonValue;
    const doc = PMNode.fromJSON(schema, toEditorDoc(stored) as never);
    doc.check();
    const list = doc.child(0);
    expect(list.childCount).toBe(2);
    expect(list.child(1).firstChild?.type.name).toBe("paragraph");
    expect(doc.textContent).toBe("a) rész");
  });

  it("gives a table cell an empty paragraph after its empty row is dropped", () => {
    const out = toEditorDoc({
      type: "doc",
      content: [{ type: "table", content: [{ type: "tableRow", content: [{ type: "tableCell", content: [{ type: "figureRow" }] }] }] }],
    } as unknown as JsonValue) as { content: { content: { content: { content: unknown[] }[] }[] }[] };
    expect(out.content[0]!.content[0]!.content[0]!.content).toEqual([{ type: "paragraph" }]);
  });
});

describe("figure width", () => {
  it("follows the print rule: widths from 5 mm count, at most 170 mm", () => {
    expect(figureWidthMm(15, 60)).toBe(15);
    expect(figureWidthMm(3, 60)).toBe(60);
    expect(figureWidthMm(undefined, 12.5)).toBe(12.5);
    expect(figureWidthMm(null, 2)).toBe(75);
    expect(figureWidthMm(400, 60)).toBe(170);
  });
});

