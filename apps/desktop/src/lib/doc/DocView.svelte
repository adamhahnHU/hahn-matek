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
  import { children, docBlocks, hasMark, latexOf, listMarker, type DocNode } from "./doc";
  import { mathMarkup } from "./math";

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
    /** Rendered inside item `i` of the task's first `a) b) c)` list (answer spaces under their sub-part, ADR-019). */
    partSlot?: Snippet<[number]> | undefined;
  }

  let { doc, figures = [], clamp = 0, variant = "card", hideFigures = false, partSlot }: Props = $props();

  const blocks = $derived(docBlocks(doc));
  const partNode = $derived(partSlot ? (blocks.find((b) => b.type === "orderedList" && b.attrs?.["type"] === "a") ?? null) : null);
  const figureById = $derived(new Map(figures.map((f) => [f.id, f] as const)));

  function figureFor(n: DocNode): Figure | undefined {
    const ref = n.attrs?.["ref"];
    return typeof ref === "string" ? figureById.get(ref) : undefined;
  }

  function widthOf(n: DocNode): number | null {
    const w = n.attrs?.["widthMm"];
    return typeof w === "number" && w > 0 ? w : null;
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

{#snippet blockList(nodes: DocNode[])}
  {#each nodes as n, i (i)}
    {#if n.type === "paragraph"}
      <p>{@render inline(children(n))}</p>
    {:else if n.type === "mathDisplay"}
      <div class="hm-display">{@render math(latexOf(n), true)}</div>
    {:else if n.type === "orderedList"}
      <ol class="hm-list">
        {#each children(n) as li, j (j)}
          <li>
            <span class="hm-marker" aria-hidden="true">{listMarker(n.attrs?.["type"], n.attrs?.["start"], j)}</span>{@render blockList(children(li))}{#if partSlot && n === partNode}{@render partSlot(j)}{/if}
          </li>
        {/each}
      </ol>
    {:else if n.type === "bulletList"}
      <ul class="hm-list">
        {#each children(n) as li, j (j)}
          <li><span class="hm-marker" aria-hidden="true">•</span>{@render blockList(children(li))}</li>
        {/each}
      </ul>
    {:else if n.type === "figure"}
      {@const fig = figureFor(n)}
      {#if fig && !hideFigures}<DocFigure figure={fig} widthMm={widthOf(n)} {variant} />{/if}
    {/if}
  {/each}
{/snippet}

<div
  class="hm-doc text-ink"
  class:hm-paper={variant === "paper"}
  class:hm-card={variant === "card"}
  class:hm-clamped={clamp > 0}
  style:-webkit-line-clamp={clamp > 0 ? clamp : null}
>
  {@render blockList(blocks)}
</div>

<style>
  .hm-doc {
    overflow-wrap: anywhere;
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
    margin-top: 0.15em;
  }
  .hm-marker {
    position: absolute;
    left: 0.2em;
    font-weight: 600;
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
