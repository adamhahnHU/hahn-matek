<!--
  The official scoring guide (javítási-értékelési útmutató, ADR-020) as on paper: per sub-part and alternative a heading
  and a table (lépés | pont | megjegyzés), a heavier rule where a new gondolati egység starts, an `Összesen` row and the
  `Megjegyzés:` paragraphs. Read-only; used by the bank, the import review and the Modellmegoldás tab.
-->
<script lang="ts">
  import type { Figure } from "../bindings/Figure";
  import type { ScoringGuide } from "../bindings/ScoringGuide";
  import { hu } from "../i18n/hu";
  import GuideCell from "./GuideCell.svelte";

  interface Props {
    guide: ScoringGuide;
    figures?: Figure[];
    /** `card`: UI font (bank/import review); `paper`: serif paper font matching regular solutions in Modellmegoldás. */
    variant?: "card" | "paper";
  }

  let { guide, figures = [], variant = "card" }: Props = $props();
  const t = hu.erettsegi.guide;
</script>

<div class="hm-guide flex flex-col gap-3 text-ink {variant === 'paper' ? 'font-paper text-[16.5px] leading-relaxed' : 'text-base'}">
  {#each guide.parts as part, pi (pi)}
    {#each part.solutions as sol, si (si)}
      {@const label = si === 0 || part.solutions.length > 1 ? part.label : null}
      {@const notes = sol.rows.some((r) => !!r.note_md)}
      <section class="flex flex-col gap-1">
        {#if label || sol.title}
          <h5 class={variant === "paper" ? "font-paper text-[17px]" : "text-base"}>
            {#if label}<span class="font-bold">{label}</span>{/if}
            {#if sol.title}<span class="italic"> {sol.title}</span>{/if}
          </h5>
        {/if}
        <table class="w-full border-collapse border-y border-ink text-left align-top">
          <thead class="sr-only">
            <tr><th>{t.step}</th><th>{t.points}</th>{#if notes}<th>{t.note}</th>{/if}</tr>
          </thead>
          <tbody>
            {#each sol.rows as row, ri (ri)}
              <tr class="align-top {ri > 0 ? (row.unit_break ? 'border-t-2 border-ink-muted' : 'border-t border-line') : ''}">
                <td class="px-2 py-1.5"><GuideCell md={row.content_md} {figures} /></td>
                <td class="w-24 border-l border-line px-2 py-1.5 text-right whitespace-nowrap">{row.points_text}</td>
                {#if notes}
                  <td class="w-56 border-l border-line px-2 py-1.5 text-sm text-ink-muted italic"><GuideCell md={row.note_md} {figures} /></td>
                {/if}
              </tr>
            {/each}
            {#if part.total_points > 0}
              <tr class="border-t border-ink">
                <td class="px-2 py-1 text-right">{t.total}</td>
                <td class="border-l border-line px-2 py-1 text-right font-bold whitespace-nowrap">{t.totalPoints(part.total_points)}</td>
                {#if notes}<td class="border-l border-line"></td>{/if}
              </tr>
            {/if}
          </tbody>
        </table>
        {#each sol.remarks_md as remark, ri (ri)}
          <div class="flex gap-1 text-sm"><span class="shrink-0 italic">{t.remark}</span><div class="min-w-0"><GuideCell md={remark} {figures} /></div></div>
        {/each}
      </section>
    {/each}
  {/each}
  {#each guide.notes_md as note, ni (ni)}
    <div class="flex gap-1 text-sm"><span class="shrink-0 italic">{t.remark}</span><div class="min-w-0"><GuideCell md={note} {figures} /></div></div>
  {/each}
</div>
