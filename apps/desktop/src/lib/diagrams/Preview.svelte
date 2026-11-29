<!--
  Live preview on a white paper tile. Keeps the last good drawing (dimmed when the current data cannot be drawn).
  For Venn diagrams an invisible click layer — same viewBox as the rendered drawing — toggles region shading.
-->
<script lang="ts">
  import CircleAlert from "@lucide/svelte/icons/circle-alert";

  import type { RenderedDiagram } from "../bindings/RenderedDiagram";
  import type { VennRegion } from "../bindings/VennRegion";
  import { hu } from "../i18n/hu";
  import { fill } from "./num";

  interface Props {
    rendered: RenderedDiagram | null;
    regions: VennRegion[];
    shaded: string[];
    regionLabel: (id: string) => string;
    onToggle: (id: string) => void;
    problem: string | null;
    busy: boolean;
  }

  let { rendered, regions, shaded, regionLabel, onToggle, problem, busy }: Props = $props();
  const T = hu.diagrams.preview;

  let boxW = $state(0);
  let boxH = $state(0);
  let hovered: string | null = $state(null);

  const viewBox = $derived(rendered ? (/viewBox="([^"]+)"/.exec(rendered.svg)?.[1] ?? `0 0 ${rendered.width} ${rendered.height}`) : "");
  const scale = $derived(rendered && boxW > 0 && boxH > 0 ? Math.min(boxW / rendered.width, boxH / rendered.height, 2.4) : 1);
  const interactive = $derived(regions.length > 0 && !problem);

  function onKey(e: KeyboardEvent, id: string) {
    if (e.key === "Enter" || e.key === " ") {
      e.preventDefault();
      onToggle(id);
    }
  }
</script>

<div class="flex min-h-0 flex-1 flex-col gap-3">
  <div class="relative flex min-h-0 flex-1 items-center justify-center rounded-card border border-line bg-paper p-6 shadow-paper">
    <div class="flex h-full w-full items-center justify-center" bind:clientWidth={boxW} bind:clientHeight={boxH}>
      {#if rendered}
        <div
          class="relative transition-opacity"
          class:opacity-35={!!problem}
          style:width="{rendered.width * scale}px"
          style:height="{rendered.height * scale}px"
        >
          <div class="diagram absolute inset-0" role="img" aria-label={rendered.alt_hu}>
            <!-- eslint-disable-next-line svelte/no-at-html-tags -- trusted output of our own renderer (text is escaped there) -->
            {@html rendered.svg}
          </div>
          {#if interactive}
            <svg class="absolute inset-0 h-full w-full" {viewBox} aria-label={T.vennHint} role="group">
              {#each regions as r (r.id)}
                {@const on = shaded.includes(r.id)}
                <path
                  d={r.path}
                  fill-rule="evenodd"
                  class="region"
                  role="checkbox"
                  tabindex="0"
                  aria-checked={on}
                  aria-label={regionLabel(r.id)}
                  onclick={() => onToggle(r.id)}
                  onkeydown={(e) => onKey(e, r.id)}
                  onpointerenter={() => (hovered = r.id)}
                  onpointerleave={() => (hovered = hovered === r.id ? null : hovered)}
                  onfocus={() => (hovered = r.id)}
                  onblur={() => (hovered = hovered === r.id ? null : hovered)}
                />
              {/each}
            </svg>
          {/if}
        </div>
      {:else}
        <p class="text-base text-ink-muted" role="status">{T.loading}</p>
      {/if}
    </div>
    {#if problem}
      <div role="alert" class="absolute inset-x-6 bottom-6 flex items-start gap-2 rounded-control border border-danger bg-danger-bg px-4 py-3 text-body text-danger">
        <CircleAlert size={20} aria-hidden="true" class="mt-0.5 shrink-0" />
        <div class="flex flex-col gap-0.5">
          <span class="font-semibold">{problem}</span>
          {#if rendered}<span class="text-base text-ink">{T.stale}</span>{/if}
        </div>
      </div>
    {/if}
    {#if busy && rendered}<span class="sr-only" role="status">{T.loading}</span>{/if}
  </div>
  {#if regions.length > 0}
    <p class="min-h-6 text-base text-ink-muted" aria-live="polite">
      {#if hovered}
        <span class="font-semibold text-ink">{fill(shaded.includes(hovered) ? T.vennHoverOff : T.vennHover, { name: regionLabel(hovered) })}</span>
      {:else}
        {T.vennHint}
      {/if}
    </p>
  {/if}
</div>

<style>
  .diagram :global(svg) {
    display: block;
    width: 100%;
    height: 100%;
  }
  .region {
    fill: transparent;
    stroke: transparent;
    cursor: pointer;
    outline: none;
  }
  .region:hover,
  .region:focus-visible {
    fill: color-mix(in srgb, var(--color-primary) 12%, transparent);
    stroke: var(--color-primary);
    stroke-width: 3px;
    vector-effect: non-scaling-stroke;
  }
  .region:focus-visible {
    stroke: var(--color-focus);
    stroke-dasharray: 6 3;
  }
</style>
