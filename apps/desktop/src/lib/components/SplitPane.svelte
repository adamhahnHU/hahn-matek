<!--
  Total Commander style resizable dual pane (SPEC §5.2–5.3, ADR-013). 50/50 by default,
  pointer drag or arrow keys on the 1px divider (6px grab zone).
-->
<script lang="ts">
  import type { Snippet } from "svelte";

  import { hu } from "../i18n/hu";

  interface Props {
    left: Snippet;
    right: Snippet;
    /** Left pane share in percent. */
    ratio?: number;
  }

  let { left, right, ratio = $bindable(50) }: Props = $props();

  const MIN = 25;
  const MAX = 75;
  let container: HTMLDivElement | undefined = $state();
  let dragging = $state(false);

  const clamp = (v: number) => Math.min(MAX, Math.max(MIN, v));

  function onPointerDown(e: PointerEvent) {
    dragging = true;
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
  }

  function onPointerMove(e: PointerEvent) {
    if (!dragging || !container) return;
    const rect = container.getBoundingClientRect();
    ratio = clamp(((e.clientX - rect.left) / rect.width) * 100);
  }

  function onKeyDown(e: KeyboardEvent) {
    if (e.key === "ArrowLeft") ratio = clamp(ratio - 2);
    else if (e.key === "ArrowRight") ratio = clamp(ratio + 2);
    else if (e.key === "Home") ratio = 50;
    else return;
    e.preventDefault();
  }
</script>

<div bind:this={container} class="flex h-full min-h-0 w-full" class:select-none={dragging}>
  <section class="min-w-0 overflow-hidden bg-archive" style:width="{ratio}%">
    {@render left()}
  </section>

  <!-- A focusable separator is an ARIA widget (window splitter pattern); Svelte's a11y lint does not know that. -->
  <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
  <div
    role="separator"
    tabindex="0"
    aria-orientation="vertical"
    aria-valuemin={MIN}
    aria-valuemax={MAX}
    aria-valuenow={Math.round(ratio)}
    aria-label={hu.split.divider}
    title={hu.split.divider}
    class="group relative w-px shrink-0 cursor-col-resize bg-line"
    onpointerdown={onPointerDown}
    onpointermove={onPointerMove}
    onpointerup={() => (dragging = false)}
    onkeydown={onKeyDown}
  >
    <span class="absolute inset-y-0 -left-1 w-1.5 group-hover:bg-primary-subtle" aria-hidden="true"></span>
  </div>

  <section class="min-w-0 flex-1 overflow-hidden bg-desk">
    {@render right()}
  </section>
</div>
