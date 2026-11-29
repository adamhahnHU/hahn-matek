<!--
  Native dropdown with desktop styling (familiar Windows behavior, full keyboard support, grouped options).
  Values are strings; "" is a valid value (e.g. "Összes").
-->
<script lang="ts">
  import ChevronDown from "@lucide/svelte/icons/chevron-down";

  export interface SelectOption {
    value: string;
    label: string;
  }
  export interface SelectGroup {
    group: string;
    options: SelectOption[];
  }

  interface Props {
    value: string;
    items: (SelectOption | SelectGroup)[];
    onchange: (value: string) => void;
    /** Accessible name (when no visible <label for>). */
    label?: string;
    id?: string;
    disabled?: boolean;
    class?: string;
  }

  let { value, items, onchange, label, id, disabled = false, class: cls = "" }: Props = $props();
</script>

<div class="relative min-w-0 {cls}">
  <select
    {id}
    {disabled}
    aria-label={label}
    class="h-8 w-full min-w-0 appearance-none truncate rounded-control border border-line-strong bg-paper pr-8 pl-2.5 text-base text-ink hover:border-ink-muted disabled:opacity-50"
    {value}
    onchange={(e) => onchange(e.currentTarget.value)}
  >
    {#each items as it, i (i)}
      {#if "group" in it}
        <optgroup label={it.group}>
          {#each it.options as o (o.value)}<option value={o.value} selected={o.value === value}>{o.label}</option>{/each}
        </optgroup>
      {:else}
        <option value={it.value} selected={it.value === value}>{it.label}</option>
      {/if}
    {/each}
  </select>
  <ChevronDown size={16} aria-hidden="true" class="pointer-events-none absolute top-1/2 right-2.5 -translate-y-1/2 text-ink-muted" />
</div>
