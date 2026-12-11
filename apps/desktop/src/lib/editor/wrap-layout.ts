/**
 * Text wrap around figures (ADR-026, block-level, Option 2): the TypeScript twin of the print template's `hm-wrap`
 * (`crates/export/src/template.typ`) and of the candidate scan `wrap_units` (`crates/export/src/typst_markup.rs`).
 * Pure functions only; the DOM measuring lives in `wrap-dom.ts`. Shared test vectors:
 * `crates/export/tests/fixtures/wrap_vectors.json`.
 */

/** Gap between a wrapped figure and the text beside it (same as `hm-wrap`). */
export const WRAP_GAP_MM = 4;
/** Narrowest text column beside a wrapped figure (same as `hm-wrap`). */
export const WRAP_MIN_TEXT_MM = 60;
/** Text width of a single-column A4 sheet (20 mm margins) and of one column of a two-column sheet (8 mm gutter). */
export const ONE_COLUMN_MM = 170;
export const TWO_COLUMN_MM = (ONE_COLUMN_MM - 8) / 2;
/** Narrowest figure the toolbar allows (same as the figure node). */
const MIN_FIGURE_MM = 25;
/** The width the "Kisebb ábra" button sets. */
export const WRAP_SHRINK_MM = 55;

export interface WrapBlock {
  /** Height of the block measured at the width of the column beside the figure. */
  height: number;
  /** The block carries an answer space: nothing after it goes beside the figure. */
  endsRegion?: boolean;
}

export interface WrapInput {
  textWidth: number;
  figWidth: number;
  figHeight: number;
  gap: number;
  minText: number;
  /** Font size (1 em). */
  em: number;
  /** Spacing between blocks. */
  parSpacing: number;
  blocks: readonly WrapBlock[];
}

export interface WrapSplit {
  /** False: the figure is shown on its own line (column too narrow, or nothing follows it). */
  wrapped: boolean;
  /** How many of the blocks go beside the figure; the rest continue at full width below. */
  beside: number;
}

/**
 * The greedy rule of `hm-wrap`: blocks go beside the figure while the text so far is lower than the figure; a later
 * block that would end more than `max(¼ figure height, 2,4 em)` below the figure continues at full width, and a block
 * with an answer space is the last one beside. Any consistent length unit works (pt in the vectors, px in the editor).
 */
export function wrapSplit(input: WrapInput): WrapSplit {
  const { textWidth, figWidth, figHeight, gap, minText, em, parSpacing, blocks } = input;
  const col = textWidth - figWidth - gap;
  if (col < minText || blocks.length === 0) return { wrapped: false, beside: 0 };
  const slack = Math.max(figHeight * 0.25, 2.4 * em);
  let acc = 0;
  let n = 0;
  while (n < blocks.length && acc < figHeight) {
    const h = blocks[n]!.height;
    if (n > 0 && acc + h > figHeight + slack) break;
    acc += h + parSpacing;
    n += 1;
    if (blocks[n - 1]!.endsRegion) break;
  }
  return { wrapped: true, beside: n };
}

// ---------------------------------------------------------------------------------------------------------------
// Candidates (the print side's `wrap_units`)

export type FigureSide = "left" | "right";

/** One top-level block of a task, as far as wrapping cares. */
export interface ScanBlock {
  type: string;
  /** `figure`: the side it wraps on, or `null` when it does not wrap (centered, wrap off, or not shown). */
  wrapSide?: FigureSide | null;
  /** `orderedList`: number of items. */
  items?: number;
  /** Paragraph-like block: it carries an answer space. */
  endsRegion?: boolean;
  /** `orderedList`: item `k` carries an answer space. */
  itemEnds?: readonly boolean[];
}

/** A block, or one item of an ordered list. */
export interface UnitRef {
  block: number;
  item?: number;
}

export interface WrapUnitRef extends UnitRef {
  endsRegion: boolean;
}

export interface WrapRegion {
  figure: number;
  side: FigureSide;
  /** The blocks / list items that may go beside the figure, in order. */
  units: WrapUnitRef[];
  /** What follows the last candidate (it always starts below the figure), or `null` at the end of the task. */
  after: UnitRef | null;
}

/** Blocks that never go beside a figure and end the candidates (display maths, another figure, a figure row). */
const STOPPERS = new Set(["mathDisplay", "figure", "figureRow"]);

/**
 * The wrap regions of a task: for every wrapped left/right figure with at least one candidate after it, the
 * candidates in order — paragraphs, bullet lists and tables whole, ordered lists item by item — up to and including the
 * first one with an answer space; display maths, another figure or a figure row end them.
 */
export function wrapRegions(blocks: readonly ScanBlock[]): WrapRegion[] {
  const out: WrapRegion[] = [];
  for (let i = 0; i < blocks.length; i++) {
    const b = blocks[i]!;
    if (b.type !== "figure" || !b.wrapSide) continue;
    const units: WrapUnitRef[] = [];
    let after: UnitRef | null = null;
    scan: for (let j = i + 1; j < blocks.length; j++) {
      const c = blocks[j]!;
      if (STOPPERS.has(c.type)) {
        after = { block: j };
        break;
      }
      if (c.type === "orderedList") {
        const n = c.items ?? 0;
        for (let k = 0; k < n; k++) {
          const endsRegion = c.itemEnds?.[k] === true;
          units.push({ block: j, item: k, endsRegion });
          if (endsRegion) {
            after = k + 1 < n ? { block: j, item: k + 1 } : j + 1 < blocks.length ? { block: j + 1 } : null;
            break scan;
          }
        }
        continue;
      }
      const endsRegion = c.endsRegion === true;
      units.push({ block: j, endsRegion });
      if (endsRegion) {
        after = j + 1 < blocks.length ? { block: j + 1 } : null;
        break;
      }
    }
    if (units.length > 0) out.push({ figure: i, side: b.wrapSide, units, after });
  }
  return out;
}

/** The unit right after the first `beside` candidates of a region: it starts below the figure. */
export function firstBelow(region: WrapRegion, beside: number): UnitRef | null {
  const u = region.units[beside];
  return u ? { block: u.block, ...(u.item !== undefined ? { item: u.item } : {}) } : region.after;
}

// ---------------------------------------------------------------------------------------------------------------
// Figure attributes and toolbar state

/** The text width a figure sits in: one column of a two-column sheet, or the whole single-column width. */
export function snapTextWidthMm(measuredMm: number): number {
  return measuredMm > 0 && measuredMm < (ONE_COLUMN_MM + TWO_COLUMN_MM) / 2 ? TWO_COLUMN_MM : ONE_COLUMN_MM;
}

/** Widest figure that still leaves a 60 mm text column beside it. */
export function maxWrapWidthMm(textWidthMm: number): number {
  return textWidthMm - WRAP_MIN_TEXT_MM - WRAP_GAP_MM;
}

/** A figure attribute change, normalized: centering a figure (or any non-left/right alignment) turns wrapping off. */
export function figureAttrsPatch(
  attrs: Record<string, unknown>,
  patch: Record<string, unknown>,
): Record<string, unknown> {
  const next = { ...attrs, ...patch };
  if (next["align"] !== "left" && next["align"] !== "right") next["wrap"] = false;
  return next;
}

export interface WrapControls {
  /** The "Szöveg körbefuttatása" toggle is shown (left/right figures). */
  showToggle: boolean;
  /** Wrapping is on (stored attribute). */
  on: boolean;
  /** The figure is too wide for a 60 mm text column: the toggle is disabled and a hint shows. */
  tooWide: boolean;
  /** "Kisebb ábra (55 mm)" is offered (too wide, and 55 mm would fit). */
  offerShrink: boolean;
  /** The "Ábra jobbra, szöveg mellette" preset is already in effect. */
  presetActive: boolean;
  /** Widest figure that allows wrapping here. */
  maxWidthMm: number;
  /** Not even the smallest figure leaves 60 mm (one column of a two-column sheet): wrapping is not offered. */
  noRoom: boolean;
  /** Inside a list item or table cell: wrap is task-level only (as in print), so nothing is offered. */
  nested: boolean;
}

export function wrapControls(opts: {
  align: string;
  wrap: boolean;
  widthMm: number;
  textWidthMm: number;
  nested?: boolean;
}): WrapControls {
  const nested = opts.nested === true;
  const side = opts.align === "left" || opts.align === "right";
  const maxWidthMm = maxWrapWidthMm(opts.textWidthMm);
  const tooWide = opts.widthMm > maxWidthMm;
  const noRoom = maxWidthMm < MIN_FIGURE_MM || nested;
  const on = side && opts.wrap;
  return {
    showToggle: side && !noRoom,
    on,
    tooWide,
    offerShrink: tooWide && WRAP_SHRINK_MM <= maxWidthMm,
    presetActive: opts.align === "right" && on && !tooWide,
    maxWidthMm,
    noRoom,
    nested,
  };
}
