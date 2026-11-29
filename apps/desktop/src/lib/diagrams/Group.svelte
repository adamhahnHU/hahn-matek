<!-- A labelled form group (fieldset) with optional help text and an inline problem explanation. -->
<script lang="ts">
  import type { Snippet } from "svelte";
  import CircleAlert from "@lucide/svelte/icons/circle-alert";

  interface Props {
    legend: string;
    hint?: string | undefined;
    problem?: string | null;
    wide?: boolean;
    children: Snippet;
  }

  let { legend, hint, problem = null, wide = false, children }: Props = $props();
</script>

<fieldset class="min-w-0 border-t border-line pt-2 pb-4 {wide ? 'wide:col-span-2' : ''}">
  <legend class="pr-2 text-lg font-bold text-ink">{legend}</legend>
  {#if hint}<p class="mb-3 text-base text-ink-muted">{hint}</p>{/if}
  <div class="flex flex-col gap-3">
    {@render children()}
  </div>
  {#if problem}
    <p role="alert" class="mt-3 flex items-start gap-2 rounded-control border border-danger bg-danger-bg px-3 py-2 text-base text-danger">
      <CircleAlert size={18} aria-hidden="true" class="mt-0.5 shrink-0" />
      <span>{problem}</span>
    </p>
  {/if}
</fieldset>
