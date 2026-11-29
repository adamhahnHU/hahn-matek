<!-- Renders formula segments (normal / superscript / subscript) as readable math text — never raw markup. -->
<script lang="ts">
  import type { Seg } from "./formula";

  let { segs, plain = false }: { segs: Seg[]; plain?: boolean } = $props();
</script>

<span class={plain ? "text-base text-ink-muted" : "font-paper text-math text-ink italic"}
  >{#each segs as s, i (i)}{#if s.kind === "sup"}<sup>{s.text}</sup>{:else if s.kind === "sub"}<sub>{s.text}</sub>{:else}{s.text}{/if}{/each}</span
>
