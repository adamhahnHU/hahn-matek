<!-- Difficulty as 5 small stars (decorative; the text label next to it carries the meaning). -->
<script lang="ts">
  import Star from "@lucide/svelte/icons/star";

  interface Props {
    value: number;
    size?: number;
  }

  let { value, size = 13 }: Props = $props();
</script>

<span class="inline-flex items-center gap-px text-ink" aria-hidden="true">
  {#each [1, 2, 3, 4, 5] as i (i)}
    <Star {size} strokeWidth={1.75} fill={i <= value ? "currentColor" : "none"} class={i <= value ? "" : "text-line-strong"} />
  {/each}
</span>
