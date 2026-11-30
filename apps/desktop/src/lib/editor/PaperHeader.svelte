<!--
  The printed header of the sheet (SPEC §5.3): title, then the fields chosen in Beállítások → Nyomtatás (or on this
  sheet) in their order — "Név: ____ Osztály: ___ Dátum: ____ Csoport: A". Gyakorló sheets also show the topic
  subtitle. Solution sheets get a "Modellmegoldás" line instead of the blanks.
-->
<script lang="ts">
  import type { HeaderField } from "../bindings/HeaderField";
  import type { Worksheet } from "../bindings/Worksheet";
  import { hu } from "../i18n/hu";
  import { printPrefs } from "../state/print-prefs.svelte";
  import { effectiveHeaderFields } from "../settings/print-logic";
  import { totalPoints } from "./sheet-logic";

  interface Props {
    ws: Worksheet;
    /** Version label ("A", "B" …); `null` while there is a single version. */
    label: string | null;
    /** Index of the version shown (for the point total). */
    group: number;
    solutions?: boolean;
  }

  let { ws, label, group, solutions = false }: Props = $props();

  const p = hu.editor.paper;
  const title = $derived(ws.title.trim() || p.untitled);
  const prefs = $derived(printPrefs.prefs);
  const fields = $derived(
    effectiveHeaderFields(ws.doc.header_fields, ws.doc_type, prefs).filter((f) => f !== "group" || label != null),
  );
  const total = $derived(totalPoints(ws.doc.groups[group]?.items ?? []));
  const showRow = $derived(!solutions && fields.length > 0);

  /** Fields that print as `Label ______` (a blank line to fill in). */
  const BLANK: Partial<Record<HeaderField, { label: string; grow: number; min: string }>> = {
    name: { label: p.name, grow: 3, min: "9em" },
    class: { label: p.class, grow: 1, min: "3.5em" },
    score: { label: p.score, grow: 1.4, min: "3em" },
    grade: { label: p.grade, grow: 1.2, min: "3em" },
  };
</script>

<header class="hm-paper-header font-paper text-ink">
  {#if prefs.school_name.trim() && fields.includes("school")}
    <p class="mb-0.5 text-center text-base">{prefs.school_name}</p>
  {/if}
  <h2 class="text-center text-xl leading-snug font-bold" class:text-ink-muted={!ws.title.trim()}>{title}</h2>
  {#if ws.doc_type === "gyakorlo" && ws.doc.subtitle.trim()}
    <p class="mt-0.5 text-center text-lg italic">{ws.doc.subtitle}</p>
  {/if}
  {#if solutions}
    <p class="mt-0.5 text-center text-lg italic">{p.solutionsTitle(label)}</p>
  {/if}

  {#if showRow}
    <div class="mt-5 flex flex-wrap items-end gap-x-6 gap-y-2 text-lg">
      {#each fields as f (f)}
        {@const b = BLANK[f]}
        {#if b}
          <span class="flex items-end gap-1.5 whitespace-nowrap" style="flex: {b.grow} 1 0">
            {b.label}<span class="hm-blank flex-1" style="min-width: {b.min}"></span>{#if f === "score"}<span>{p.scoreOf(total)}</span>{/if}
          </span>
        {:else if f === "date"}
          <span class="flex flex-[1.6] items-end gap-1.5 whitespace-nowrap">
            {p.date}
            {#if ws.doc.date.trim()}<span>{ws.doc.date}</span>{:else}<span class="hm-blank min-w-[5.5em] flex-1"></span>{/if}
          </span>
        {:else if f === "group"}
          <span class="whitespace-nowrap">{p.group} <strong class="font-bold">{label}</strong></span>
        {:else if f === "time"}
          <span class="whitespace-nowrap">{p.time} {prefs.time_minutes > 0 ? p.minutes(prefs.time_minutes) : "………"}</span>
        {:else if f === "teacher"}
          {#if prefs.teacher_name.trim()}<span class="whitespace-nowrap">{prefs.teacher_name}</span>{/if}
        {:else if f === "total_points"}
          <span class="ml-auto whitespace-nowrap">{p.total(total)}</span>
        {/if}
      {/each}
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
