<!--
  Read-only renderer for a content document (Tiptap JSON, ADR-015) with static math (MathLive markup, never raw
  LaTeX — INV-01) and figures. Used by bank cards, the expanded card, the sheet preview and solutions.
  Owner: the bank workstream. The props below are the contract shared with the editor and diagrams workstreams.
-->
<script lang="ts">
  import type { Figure } from "../bindings/Figure";
  import type { JsonValue } from "../bindings/serde_json/JsonValue";
  import type { Snippet } from "svelte";

  import { hu } from "../i18n/hu";
  import DocFigure from "./DocFigure.svelte";
  import {
    alignOf,
    children,
    docBlocks,
    hasMark,
    latexOf,
    listMarker,
    normalizeSolutionBlocks,
    subpartParagraphEnds,
    type DocNode,
  } from "./doc";
  import { mathMarkup } from "./math";
  import { applyWrapDom, layoutsKey, measureWrapLayouts, type RegionDom } from "../editor/wrap-dom";
  import { wrapRegions, type ScanBlock, type UnitRef } from "../editor/wrap-layout";
  import { figureWidthMm } from "../editor/tiptap/figure-schema";

  interface Props {
    doc: JsonValue | null;
    /** Figures referenced by `figure` nodes (`attrs.ref`). */
    figures?: Figure[];
    /** Clamp to N lines (cards); 0 = no clamp. */
    clamp?: number;
    /** `card`: UI font 16px; `paper`: serif paper font 17–18px (sheet preview / print parity). */
    variant?: "card" | "paper";
    /** Hide figures (compact card rows). */
    hideFigures?: boolean;
    /** Rendered under every sub-part `i` (`a)`, `b)`, `c)`, `d)`, …) across all `a)` lists (or paragraph fallback). */
    partSlot?: Snippet<[number]> | undefined;
    /** Group paragraph-based érettségi `a), b), c)` solution sections into a consistent list. */
    normalizeSolution?: boolean;
  }

  let { doc, figures = [], clamp = 0, variant = "card", hideFigures = false, partSlot, normalizeSolution = false }: Props = $props();

  const rawBlocks = $derived(docBlocks(doc));
  const blocks = $derived(normalizeSolution ? normalizeSolutionBlocks(rawBlocks) : rawBlocks);

  /** Cumulative 0-based part offset for every top-level `a)` orderedList (handles split `a), b)` + text + `c), d)` tasks). */
  const partOffsets = $derived.by(() => {
    const entries: [DocNode, number][] = [];
    if (!partSlot) return new Map<DocNode, number>(entries);
    let offset = 0;
    for (const b of blocks) {
      if (b.type === "orderedList" && (b.attrs?.["type"] ?? "a") === "a") {
        const count = children(b).length;
        if (count > 0) {
          entries.push([b, offset]);
          offset += count;
        }
      }
    }
    return new Map(entries);
  });

  /** Fallback when sub-parts are written as top-level `a) …` / `b) …` / `c) …` paragraphs instead of an orderedList. */
  const paraPartEnds = $derived.by(() => {
    if (!partSlot || partOffsets.size > 0) return new Map<number, number>();
    const ends = subpartParagraphEnds(blocks);
    if (!ends) return new Map<number, number>();
    return new Map([...ends].map((blockIdx, idx) => [blockIdx, idx] as const));
  });

  const figureById = $derived(new Map(figures.map((f) => [f.id, f] as const)));

  function figureFor(n: DocNode): Figure | undefined {
    const ref = n.attrs?.["ref"];
    return typeof ref === "string" ? figureById.get(ref) : undefined;
  }

  function widthOf(n: DocNode): number | null {
    const w = n.attrs?.["widthMm"];
    return typeof w === "number" && w > 0 ? w : null;
  }

  /** A caption with visible text or a formula (ADR-028). */
  function hasCaption(n: DocNode): boolean {
    return children(n).some((c) => (c.type === "text" ? (c.text ?? "").trim() !== "" : c.type === "mathInline"));
  }

  /** Same column rule as the print output: up to 4 figures per row, 5–6 wrap to 3 columns. */
  function rowColumns(n: number): number {
    return n <= 4 ? Math.max(1, n) : 3;
  }

  function rowGapMm(n: DocNode): number {
    const g = n.attrs?.["gapMm"];
    return typeof g === "number" && g >= 0 && g <= 30 ? g : 4;
  }

  // ---- Text wrap around figures (ADR-026): the same block-level layout as print and the live editor.
  let root = $state<HTMLDivElement | undefined>(undefined);
  const wraps = $derived(variant === "paper" && !hideFigures && clamp === 0);

  function wrapSideOf(n: DocNode): "left" | "right" | null {
    const a = alignOf(n);
    return n.attrs?.["wrap"] === true && a !== "center" && figureFor(n) ? a : null;
  }

  function topEl(el: HTMLElement, i: number): HTMLElement | null {
    return el.querySelector<HTMLElement>(`:scope > [data-blk="${i}"]`);
  }

  function unitEl(el: HTMLElement, u: UnitRef): HTMLElement | null {
    const b = topEl(el, u.block);
    return u.item === undefined ? b : (b?.querySelector<HTMLElement>(`:scope > li[data-li="${u.item}"]`) ?? null);
  }

  let wrapKey = "[]";
  function layoutWrap(el: HTMLElement, nodes: DocNode[]): void {
    const isAnswer = (x: Element | null | undefined) => !!x && x.hasAttribute("data-part-answer");
    const scan: ScanBlock[] = nodes.map((n, i) => {
      if (n.type === "figure") return { type: n.type, wrapSide: wrapSideOf(n) };
      if (n.type === "orderedList") {
        const items = children(n).length;
        const list = topEl(el, i);
        const itemEnds = Array.from({ length: items }, (_, k) =>
          isAnswer(list?.querySelector(`:scope > li[data-li="${k}"] > [data-part-answer]`)),
        );
        return { type: n.type, items, itemEnds };
      }
      return { type: n.type, endsRegion: isAnswer(topEl(el, i)?.nextElementSibling) };
    });
    const regions = wrapRegions(scan);
    const doms = regions.map((r): RegionDom | null => {
      const figure = topEl(el, r.figure);
      const n = nodes[r.figure];
      if (!figure || !n) return null;
      const units = r.units.map((u) => unitEl(el, u));
      if (units.some((u) => !u)) return null;
      return { figure, widthMm: figureWidthMm(widthOf(n), figureFor(n)?.width_mm), units: units as HTMLElement[] };
    });
    const layouts = measureWrapLayouts(el, regions, doms);
    const key = layoutsKey(layouts);
    if (key === wrapKey && el.querySelector("[data-hm-wrap-fig]")) return;
    wrapKey = key;
    applyWrapDom(el, layouts, (u) => unitEl(el, u));
  }

  $effect(() => {
    const el = root;
    const nodes = blocks;
    if (!el) return;
    if (!wraps || !nodes.some((n) => n.type === "figure" && n.attrs?.["wrap"] === true)) {
      wrapKey = "[]";
      applyWrapDom(el, [], () => null);
      return;
    }
    let frame = 0;
    const schedule = () => {
      if (!frame) frame = requestAnimationFrame(() => {
        frame = 0;
        layoutWrap(el, nodes);
      });
    };
    wrapKey = "";
    schedule();
    const ro = new ResizeObserver(schedule);
    ro.observe(el);
    const onLoad = (e: Event) => {
      if (e.target instanceof HTMLImageElement) schedule();
    };
    el.addEventListener("load", onLoad, true);
    return () => {
      if (frame) cancelAnimationFrame(frame);
      ro.disconnect();
      el.removeEventListener("load", onLoad, true);
    };
  });

  function spanAttr(n: DocNode, key: "colspan" | "rowspan"): number | undefined {
    const v = n.attrs?.[key];
    return typeof v === "number" && v > 1 ? v : undefined;
  }
</script>

{#snippet math(latex: string, display: boolean)}
  {@const markup = mathMarkup(latex, display)}
  {#if markup}
    <!-- eslint-disable-next-line svelte/no-at-html-tags -- MathLive markup generated locally from normalized math, never user HTML -->
    <span class="hm-math" class:hm-math-display={display}>{@html markup}</span>
  {:else}
    <span class="hm-math-missing" title={hu.bank.doc.formulaPlaceholderTitle}>{hu.bank.doc.formulaPlaceholder}</span>
  {/if}
{/snippet}

{#snippet inline(nodes: DocNode[])}
  {#each nodes as n, i (i)}
    {#if n.type === "text"}
      {#if n.marks?.length}
        <span class:font-bold={hasMark(n, "bold")} class:italic={hasMark(n, "italic")} class:underline={hasMark(n, "underline")}>{n.text ?? ""}</span>
      {:else}{n.text ?? ""}{/if}
    {:else if n.type === "hardBreak"}<br />
    {:else if n.type === "mathInline"}{@render math(latexOf(n), false)}
    {/if}
  {/each}
{/snippet}

{#snippet blockList(nodes: DocNode[], topLevel: boolean)}
  {#each nodes as n, i (i)}
    {#if n.type === "paragraph"}
      <p data-blk={topLevel ? i : undefined}>{@render inline(children(n))}</p>
    {:else if n.type === "mathDisplay"}
      <div class="hm-display" data-blk={topLevel ? i : undefined}>{@render math(latexOf(n), true)}</div>
    {:else if n.type === "orderedList"}
      {@const offset = topLevel ? partOffsets.get(n) : undefined}
      <ol class="hm-list" class:hm-subpart-list={offset !== undefined} data-blk={topLevel ? i : undefined}>
        {#each children(n) as li, j (j)}
          <li data-li={topLevel ? j : undefined}>
            <span class="hm-marker" aria-hidden="true">{listMarker(n.attrs?.["type"], n.attrs?.["start"], j)}</span>{@render blockList(children(li), false)}{#if partSlot && offset !== undefined}{@render partSlot(offset + j)}{/if}
          </li>
        {/each}
      </ol>
    {:else if n.type === "bulletList"}
      <ul class="hm-list" data-blk={topLevel ? i : undefined}>
        {#each children(n) as li, j (j)}
          <li><span class="hm-marker" aria-hidden="true">•</span>{@render blockList(children(li), false)}</li>
        {/each}
      </ul>
    {:else if n.type === "figure"}
      {@const fig = figureFor(n)}
      {#if fig && !hideFigures}
        {#if hasCaption(n)}
          <DocFigure figure={fig} widthMm={widthOf(n)} align={alignOf(n)} {variant} blk={topLevel ? i : undefined}>
            {#snippet caption()}{@render inline(children(n))}{/snippet}
          </DocFigure>
        {:else}
          <DocFigure figure={fig} widthMm={widthOf(n)} align={alignOf(n)} {variant} blk={topLevel ? i : undefined} />
        {/if}
      {/if}
    {:else if n.type === "figureRow"}
      {#if !hideFigures}
        <div class="hm-figrow" data-blk={topLevel ? i : undefined} style:--cols={rowColumns(children(n).length)} style:gap="{rowGapMm(n)}mm">
          {#each children(n) as item, k (k)}
            {@const fig = figureFor(item)}
            {#if fig}
              {#if hasCaption(item)}
                <DocFigure figure={fig} {variant}>
                  {#snippet caption()}{@render inline(children(item))}{/snippet}
                </DocFigure>
              {:else}
                <DocFigure figure={fig} {variant} />
              {/if}
            {/if}
          {/each}
        </div>
      {/if}
    {:else if n.type === "table"}
      <div class="hm-table-wrap" data-blk={topLevel ? i : undefined}>
        <table class="hm-table">
          <tbody>
            {#each children(n) as row, r (r)}
              <tr>
                {#each children(row) as cell, c (c)}
                  {#if cell.type === "tableHeader"}
                    <th colspan={spanAttr(cell, "colspan")} rowspan={spanAttr(cell, "rowspan")}>{@render blockList(children(cell), false)}</th>
                  {:else}
                    <td colspan={spanAttr(cell, "colspan")} rowspan={spanAttr(cell, "rowspan")}>{@render blockList(children(cell), false)}</td>
                  {/if}
                {/each}
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    {/if}
    {#if topLevel && partSlot && paraPartEnds.has(i)}
      {@render partSlot(paraPartEnds.get(i)!)}
    {/if}
  {/each}
{/snippet}

<div
  bind:this={root}
  class="hm-doc text-ink"
  class:hm-wrap-root={wraps}
  class:hm-paper={variant === "paper"}
  class:hm-card={variant === "card"}
  class:hm-clamped={clamp > 0}
  style:-webkit-line-clamp={clamp > 0 ? clamp : null}
>
  {@render blockList(blocks, true)}
</div>

<style>
  .hm-doc {
    overflow-wrap: anywhere;
  }
  .hm-figrow {
    display: grid;
    grid-template-columns: repeat(var(--cols, 2), minmax(0, 1fr));
    align-items: start;
  }
  .hm-card {
    font-size: 16px;
    line-height: 1.5;
  }
  .hm-paper {
    font-family: var(--font-paper);
    font-size: 17.5px;
    line-height: 1.55;
  }
  .hm-paper p + p,
  .hm-paper p + .hm-list,
  .hm-paper .hm-list + p {
    margin-top: 0.45em;
  }
  .hm-card p + p {
    margin-top: 0.2em;
  }
  .hm-clamped {
    display: -webkit-box;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  /* In a clamped card, display math flows like a line so the clamp counts it. */
  .hm-clamped .hm-display {
    display: inline;
  }
  .hm-clamped .hm-display::before,
  .hm-clamped .hm-display::after {
    content: " ";
  }
  .hm-clamped .hm-list,
  .hm-clamped .hm-list li,
  .hm-clamped .hm-list p {
    display: inline;
    padding: 0;
  }
  .hm-clamped .hm-marker {
    position: static;
    margin: 0 0.3em 0 0.6em;
  }
  .hm-clamped .hm-table-wrap {
    display: none;
  }
  .hm-display {
    margin: 0.35em 0;
    text-align: center;
    overflow-x: auto;
    overflow-y: hidden;
  }
  .hm-list {
    margin: 0.25em 0;
  }
  .hm-list > li {
    position: relative;
    padding-left: 1.9em;
  }
  .hm-list > li + li {
    margin-top: 0.25em;
  }
  .hm-subpart-list > li + li {
    margin-top: 0.45em;
  }
  .hm-marker {
    position: absolute;
    left: 0.2em;
    font-weight: 700;
  }
  .hm-table-wrap {
    margin: 0.5em 0;
    overflow-x: auto;
  }
  .hm-table {
    width: auto;
    min-width: 45%;
    max-width: 100%;
    border-collapse: collapse;
    font-size: 0.94em;
  }
  .hm-table th,
  .hm-table td {
    border: 1px solid var(--color-line-strong);
    padding: 0.3em 0.55em;
    vertical-align: top;
    text-align: left;
  }
  .hm-table th {
    background: var(--color-archive);
    font-weight: 700;
  }
  .hm-table td p,
  .hm-table th p {
    margin: 0;
  }
  .hm-math {
    font-size: 1.125em; /* 18px math in 16px card text */
  }
  .hm-paper .hm-math {
    font-size: 1.03em;
  }
  .hm-math :global(.ML__latex) {
    vertical-align: baseline;
  }
  .hm-math-missing {
    display: inline-block;
    padding: 0 0.35em;
    border: 1px dashed var(--color-line-strong);
    border-radius: var(--radius-control);
    color: var(--color-ink-muted);
    font-size: 0.85em;
    font-style: italic;
  }
</style>
