<!-- Small live sample for Beállítások → Nyomtatás: the header block and one task heading as they will print. -->
<script lang="ts">
  import type { DocType } from "../bindings/DocType";
  import { hu } from "../i18n/hu";
  import { printPrefs } from "../state/print-prefs.svelte";

  let { docType }: { docType: DocType } = $props();

  const t = hu.settings.print;
  const prefs = $derived(printPrefs.prefs);
  const fields = $derived(prefs[docType].header_fields);
  const scale = $derived(prefs.font_size_pt / 11);
  const POINTS = 7;

  const heading = $derived(
    prefs.number_style === "feladat" ? `1. ${t.sampleTask}` : prefs.number_style === "number" ? "1." : "1)",
  );
  const placement = $derived(prefs.points_placement);
</script>

<div class="rounded-card border border-line bg-paper p-4 font-paper text-ink shadow-paper" style="font-size: {15 * scale}px">
  {#if prefs.school_name.trim() && fields.includes("school")}
    <p class="text-center text-[0.9em]">{prefs.school_name}</p>
  {/if}
  <p class="text-center font-bold" style="font-size: 1.15em">{t.sampleTitleText}</p>

  {#if fields.length}
    <div class="mt-3 flex flex-wrap items-end gap-x-4 gap-y-1.5 text-[0.95em]">
      {#each fields as f (f)}
        {#if f === "name" || f === "class" || f === "score" || f === "grade"}
          <span class="flex items-end gap-1 whitespace-nowrap">{t.fields[f]}:<span class="inline-block h-[1em] border-b border-ink" style="width: {f === 'name' ? 5.5 : 2.5}em"></span></span>
        {:else if f === "date"}
          <span class="flex items-end gap-1 whitespace-nowrap">{t.fields.date}:<span class="inline-block h-[1em] w-[4em] border-b border-ink"></span></span>
        {:else if f === "group"}
          <span class="whitespace-nowrap">{t.fields.group}: <strong>A</strong></span>
        {:else if f === "time"}
          <span class="whitespace-nowrap">{t.fields.time}: {prefs.time_minutes > 0 ? t.minutes(prefs.time_minutes) : t.blankLine}</span>
        {:else if f === "school"}
          <span class="whitespace-nowrap">{prefs.school_name.trim() || t.fields.school}</span>
        {:else if f === "teacher"}
          <span class="whitespace-nowrap">{prefs.teacher_name.trim() || t.fields.teacher}</span>
        {:else}
          <span class="ml-auto whitespace-nowrap">{t.fields.total_points}: {t.totalOf(40)}</span>
        {/if}
      {/each}
    </div>
  {/if}
  <div class="mt-3 border-b border-ink"></div>

  <div class="mt-3">
    <p class="flex items-baseline gap-2 font-bold">
      <span>{heading}</span>
      {#if placement === "after_number"}<span class="font-normal">({t.samplePoints(POINTS)})</span>{/if}
      {#if placement === "right"}<span class="ml-auto font-normal">({t.samplePoints(POINTS)})</span>{/if}
      {#if placement === "score_box"}<span class="ml-auto inline-flex items-baseline gap-1 border border-ink px-1.5 font-normal text-[0.85em]">{t.sampleBox(POINTS)}</span>{/if}
    </p>
    <p class="mt-1">{t.sampleTaskText}</p>
  </div>
</div>
