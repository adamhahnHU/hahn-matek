<!-- Compact − / + stepper with a visible value. The buttons carry Hungarian accessible names (e.g. "Kevesebb"). -->
<script lang="ts">
  interface Props {
    value: number;
    /** Text shown between the buttons (defaults to the number). */
    text?: string;
    lessLabel: string;
    moreLabel: string;
    onstep: (delta: -1 | 1) => void;
    min?: number;
    max?: number;
  }

  let { value, text, lessLabel, moreLabel, onstep, min = -Infinity, max = Infinity }: Props = $props();

  const btn =
    "inline-flex size-8 items-center justify-center rounded-control border border-line-strong bg-paper text-lg leading-none text-ink hover:bg-archive active:bg-desk disabled:opacity-40";
</script>

<span class="inline-flex items-center gap-1.5">
  <button type="button" class={btn} aria-label={lessLabel} title={lessLabel} disabled={value <= min} onclick={() => onstep(-1)}>−</button>
  <output class="min-w-[3.2em] text-center text-base font-semibold text-ink tabular-nums">{text ?? value}</output>
  <button type="button" class={btn} aria-label={moreLabel} title={moreLabel} disabled={value >= max} onclick={() => onstep(1)}>+</button>
</span>
