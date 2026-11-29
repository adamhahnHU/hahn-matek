<!--
  Toggle chip for filter groups (ADR-013): text label is mandatory, 4 px radius (not a pill), `aria-pressed`.
-->
<script lang="ts">
  import type { Snippet } from "svelte";

  interface Props {
    label: string;
    pressed: boolean;
    onclick: () => void;
    title?: string;
    /** Optional leading visual (e.g. difficulty stars); the label is always shown. */
    lead?: Snippet;
  }

  let { label, pressed, onclick, title, lead }: Props = $props();
</script>

<button
  type="button"
  aria-pressed={pressed}
  {title}
  class="inline-flex h-8 items-center gap-1.5 rounded-control border px-2.5 text-base whitespace-nowrap transition-colors {pressed
    ? 'border-primary bg-primary-subtle font-semibold text-primary'
    : 'border-line-strong bg-paper text-ink hover:bg-archive'}"
  {onclick}
>
  {@render lead?.()}
  <span>{label}</span>
</button>
