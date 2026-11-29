<!-- Checkbox with a visible 20 px box and an optional visible label (ADR-013 focus ring via :focus-visible). -->
<script lang="ts">
  import Check from "@lucide/svelte/icons/check";

  interface Props {
    checked: boolean;
    onchange: (checked: boolean) => void;
    /** Visible label; when `hideLabel` it is the accessible name only (e.g. card selection). */
    label: string;
    hideLabel?: boolean;
    disabled?: boolean;
    title?: string;
  }

  let { checked, onchange, label, hideLabel = false, disabled = false, title }: Props = $props();
</script>

<label class="inline-flex cursor-pointer items-center gap-2 text-base text-ink select-none" class:opacity-50={disabled} {title}>
  <span class="relative inline-flex size-5 shrink-0">
    <input
      type="checkbox"
      class="peer absolute inset-0 m-0 cursor-pointer appearance-none rounded-control border border-line-strong bg-paper checked:border-primary checked:bg-primary"
      {checked}
      {disabled}
      aria-label={hideLabel ? label : undefined}
      onchange={(e) => onchange(e.currentTarget.checked)}
      onclick={(e) => e.stopPropagation()}
    />
    <Check size={14} strokeWidth={3} aria-hidden="true" class="pointer-events-none absolute top-[3px] left-[3px] text-on-primary opacity-0 peer-checked:opacity-100" />
  </span>
  {#if !hideLabel}<span>{label}</span>{/if}
</label>
