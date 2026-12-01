<!-- Small live sample for Beállítások → Nyomtatás: one task heading as it will print (points placement, numbering). -->
<script lang="ts">
  import { hu } from "../i18n/hu";
  import { printPrefs } from "../state/print-prefs.svelte";

  const t = hu.settings.print;
  const prefs = $derived(printPrefs.prefs);
  const scale = $derived(prefs.font_size_pt / 11);
  const POINTS = 7;

  const heading = $derived(prefs.number_style === "feladat" ? `1. ${t.sampleTask}` : prefs.number_style === "number" ? "1." : "1)");
  const placement = $derived(prefs.points_placement);
</script>

<div class="rounded-card border border-line bg-paper p-4 font-paper text-ink shadow-paper" style="font-size: {15 * scale}px">
  <p class="flex items-baseline gap-2 font-bold">
    <span>{heading}</span>
    {#if placement === "after_number"}<span class="font-normal">({t.samplePoints(POINTS)})</span>{/if}
    {#if placement === "right"}<span class="ml-auto font-normal">({t.samplePoints(POINTS)})</span>{/if}
    {#if placement === "score_box"}<span class="ml-auto inline-flex items-baseline gap-1 border border-ink px-1.5 font-normal text-[0.85em]">{t.sampleBox(POINTS)}</span>{/if}
  </p>
  <p class="mt-1">{t.sampleTaskText}</p>
</div>
