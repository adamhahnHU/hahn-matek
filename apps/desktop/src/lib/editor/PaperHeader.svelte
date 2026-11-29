<!--
  The printed header of the sheet (SPEC §5.3): Témazáró → title + "Név: ____ Osztály: ___ Dátum: ____ Csoport: A";
  Gyakorló → title, topic subtitle, optional date, no name blanks. Solution sheets get a "Modellmegoldás" line.
-->
<script lang="ts">
  import type { Worksheet } from "../bindings/Worksheet";
  import { hu } from "../i18n/hu";

  interface Props {
    ws: Worksheet;
    group: "A" | "B";
    solutions?: boolean;
  }

  let { ws, group, solutions = false }: Props = $props();

  const p = hu.editor.paper;
  const title = $derived(ws.title.trim() || p.untitled);
  const h = $derived(ws.doc.header);
  const showRow = $derived(ws.doc_type === "temazaro" && !solutions && (h.name || h.class || h.date || h.group));
</script>

<header class="hm-paper-header font-paper text-ink">
  <h2 class="text-center text-xl leading-snug font-bold" class:text-ink-muted={!ws.title.trim()}>{title}</h2>
  {#if ws.doc_type === "gyakorlo" && ws.doc.subtitle.trim()}
    <p class="mt-0.5 text-center text-lg italic">{ws.doc.subtitle}</p>
  {/if}
  {#if solutions}
    <p class="mt-0.5 text-center text-lg italic">{p.solutionsTitle(group)}</p>
  {/if}
  {#if ws.doc_type === "gyakorlo" && ws.doc.date.trim() && !solutions}
    <p class="mt-1 text-right text-body">{ws.doc.date}</p>
  {/if}

  {#if showRow}
    <div class="mt-5 flex flex-wrap items-end gap-x-6 gap-y-2 text-lg">
      {#if h.name}<span class="flex flex-[3] items-end gap-1.5 whitespace-nowrap">{p.name}<span class="hm-blank min-w-[9em] flex-1"></span></span>{/if}
      {#if h.class}<span class="flex flex-1 items-end gap-1.5 whitespace-nowrap">{p.class}<span class="hm-blank min-w-[3.5em] flex-1"></span></span>{/if}
      {#if h.date}
        <span class="flex flex-[1.6] items-end gap-1.5 whitespace-nowrap">
          {p.date}
          {#if ws.doc.date.trim()}<span>{ws.doc.date}</span>{:else}<span class="hm-blank min-w-[5.5em] flex-1"></span>{/if}
        </span>
      {/if}
      {#if h.group}<span class="whitespace-nowrap">{p.group} <strong class="font-bold">{group}</strong></span>{/if}
    </div>
  {/if}
  <div class="mt-4 border-b border-ink"></div>
</header>

<style>
  .hm-blank {
    display: inline-block;
    height: 1em;
    border-bottom: 1px solid var(--color-ink);
    transform: translateY(-0.2em);
  }
</style>
