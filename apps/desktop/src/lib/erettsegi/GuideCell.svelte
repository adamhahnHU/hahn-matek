<!-- One Markdown-math cell of the official scoring guide (static math, figures from the owner's list). -->
<script lang="ts">
  import type { Figure } from "../bindings/Figure";
  import DocFigure from "../doc/DocFigure.svelte";
  import { mathMarkup } from "../doc/math";
  import { hu } from "../i18n/hu";
  import { parseCell } from "./md";

  interface Props {
    md: string | null | undefined;
    figures?: Figure[];
  }

  let { md, figures = [] }: Props = $props();
  const blocks = $derived(parseCell(md));
  const byId = $derived(new Map(figures.map((f) => [f.id, f] as const)));
</script>

{#snippet math(latex: string, display: boolean)}
  {@const markup = mathMarkup(latex, display)}
  {#if markup}
    <!-- eslint-disable-next-line svelte/no-at-html-tags -- MathLive markup generated locally from normalized math -->
    <span class="hm-math" class:hm-math-display={display}>{@html markup}</span>
  {:else}
    <span class="hm-math-missing" title={hu.bank.doc.formulaPlaceholderTitle}>{hu.bank.doc.formulaPlaceholder}</span>
  {/if}
{/snippet}

{#each blocks as b, i (i)}
  {#if b.kind === "p"}
    <p class="hm-guide-p">
      {#each b.inlines as n, j (j)}
        {#if n.t === "text"}<span class:font-bold={n.bold} class:italic={n.italic}>{n.text}</span>
        {:else if n.t === "math"}{@render math(n.latex, false)}
        {:else}<br />{/if}
      {/each}
    </p>
  {:else if b.kind === "display"}
    <div class="my-1 text-center">{@render math(b.latex, true)}</div>
  {:else}
    {@const fig = byId.get(b.id)}
    {#if fig}<DocFigure figure={fig} variant="card" />{/if}
  {/if}
{/each}

<style>
  .hm-guide-p + .hm-guide-p {
    margin-top: 0.25rem;
  }
</style>
