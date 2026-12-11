<!-- One figure inside DocView: cached image, calm skeleton while loading, neutral notice if it cannot be shown. -->
<script lang="ts">
  import ImageOff from "@lucide/svelte/icons/image-off";
  import type { Snippet } from "svelte";

  import type { Figure } from "../bindings/Figure";
  import { hu } from "../i18n/hu";
  import { mmToPx, type FigureAlign } from "./doc";
  import { loadFigure, peekFigure, type FigureImage } from "./figures";

  interface Props {
    figure: Figure;
    widthMm?: number | null;
    align?: FigureAlign;
    variant: "card" | "paper";
    /** Caption printed under the figure (ADR-028). */
    caption?: Snippet;
    /** Index of the block in its document (text wrap, ADR-026). */
    blk?: number | undefined;
  }

  let { figure, widthMm = null, align = "center", variant, caption, blk }: Props = $props();

  // `undefined` = loading, `null` = failed.
  let img = $state<FigureImage | null | undefined>(undefined);

  $effect(() => {
    const f = figure;
    const cached = peekFigure(f);
    if (cached !== undefined) {
      img = cached;
      return;
    }
    img = undefined;
    let alive = true;
    void loadFigure(f).then((r) => {
      if (alive) img = r;
    });
    return () => {
      alive = false;
    };
  });

  const maxPx = $derived(variant === "paper" ? 520 : 320);
  const widthPx = $derived(Math.min(maxPx, mmToPx(widthMm ?? figure.width_mm ?? 70)));
  const alt = $derived(img?.alt ?? (figure.kind === "asset" ? figure.alt_hu : null) ?? hu.bank.doc.figureAlt);
  const alignClass = $derived(
    variant === "card" ? "" : align === "left" ? "mr-auto" : align === "right" ? "ml-auto" : "mx-auto",
  );
</script>

<figure class="my-2 {alignClass}" data-blk={blk} style:width="{widthPx}px" style:max-width="100%">
  {#if img}
    <img src={img.src} {alt} class="block h-auto w-full" draggable="false" />
  {:else if img === undefined}
    <div class="aspect-[4/3] w-full hm-pulse rounded-control bg-desk" role="img" aria-label={hu.bank.doc.figureLoading}></div>
  {:else}
    <div class="flex aspect-[4/3] w-full flex-col items-center justify-center gap-2 rounded-control border border-line bg-archive px-3 text-center text-sm text-ink-muted" role="img" aria-label={alt}>
      <ImageOff size={20} aria-hidden="true" />
      <span>{hu.bank.doc.figureMissing}</span>
    </div>
  {/if}
  {#if caption}<figcaption class="hm-figcaption">{@render caption()}</figcaption>{/if}
</figure>

<style>
  .hm-figcaption {
    margin-top: 0.3em;
    text-align: center;
    font-size: 0.88em;
    line-height: 1.35;
  }
  .hm-pulse {
    animation: hm-pulse 1.4s ease-in-out infinite;
  }
  @keyframes hm-pulse {
    50% {
      opacity: 0.55;
    }
  }
</style>
