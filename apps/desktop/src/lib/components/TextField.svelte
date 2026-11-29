<!-- Labeled text input for forms (Settings). Optional hint, live character counter and error text. -->
<script lang="ts">
  import type { HTMLInputAttributes } from "svelte/elements";

  interface Props extends Omit<HTMLInputAttributes, "value" | "children"> {
    label: string;
    value: string;
    hint?: string;
    error?: string | null;
    /** Show "12 / 24" when set (also enforces maxlength). */
    counterMax?: number;
  }

  let { label, value = $bindable(), hint, error = null, counterMax, id, class: cls = "", ...rest }: Props = $props();
  const uid = $props.id();
  const inputId = $derived(id ?? `tf-${uid}`);
</script>

<div class="flex min-w-0 flex-col gap-1 {cls}">
  <div class="flex items-baseline justify-between gap-2">
    <label for={inputId} class="text-base font-semibold text-ink">{label}</label>
    {#if counterMax}<span class="text-sm text-ink-muted tabular-nums" aria-live="polite">{value.length} / {counterMax}</span>{/if}
  </div>
  <input
    id={inputId}
    bind:value
    maxlength={counterMax}
    aria-invalid={error ? true : undefined}
    class="h-9 w-full min-w-0 rounded-control border bg-paper px-2.5 text-base text-ink {error ? 'border-danger' : 'border-line-strong hover:border-ink-muted'}"
    {...rest}
  />
  {#if error}<p class="text-sm text-danger">{error}</p>{:else if hint}<p class="text-sm text-ink-muted">{hint}</p>{/if}
</div>
