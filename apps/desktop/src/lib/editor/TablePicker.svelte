<!--
  Visual grid picker for inserting a table from the Eszköztár: hover/click up to 6×6 cells with live Hungarian
  dimensions, quick presets for common math tables, and a header-row checkbox. Never steals editor focus.
-->
<script lang="ts">
  import Table2 from "@lucide/svelte/icons/table-2";

  import Checkbox from "../components/Checkbox.svelte";
  import { hu } from "../i18n/hu";
  import ToolButton from "./ui/ToolButton.svelte";

  interface Props {
    active?: boolean;
    oninsert: (rows: number, cols: number, withHeaderRow: boolean) => void;
  }

  let { active = false, oninsert }: Props = $props();

  const t = hu.editor.editing;
  const MAX = 6;
  const GRID = Array.from({ length: MAX }, (_, i) => i + 1);
  const PRESETS = [
    { rows: 2, cols: 4 },
    { rows: 3, cols: 3 },
    { rows: 4, cols: 4 },
  ] as const;

  let open = $state(false);
  let hoverRows = $state(3);
  let hoverCols = $state(3);
  let withHeader = $state(true);
  let root: HTMLSpanElement | undefined = $state();

  function pick(rows: number, cols: number): void {
    open = false;
    oninsert(rows, cols, withHeader);
  }

  function onWindowPointer(e: PointerEvent): void {
    if (open && root && !root.contains(e.target as Node)) open = false;
  }

  function onKey(e: KeyboardEvent): void {
    if (e.key === "Escape" && open) {
      e.stopPropagation();
      open = false;
    }
  }
</script>

<svelte:window onpointerdown={onWindowPointer} />

<span bind:this={root} class="relative inline-flex" role="presentation" onkeydown={onKey}>
  <ToolButton
    icon={Table2}
    label={t.table}
    title={t.tableTitle}
    pressed={active || open}
    onclick={() => (open = !open)}
  />

  {#if open}
    <div
      role="dialog"
      tabindex="-1"
      aria-label={t.tablePickerLabel}
      class="absolute top-full left-0 z-40 mt-1 flex w-60 flex-col gap-2.5 rounded-card border border-line-strong bg-paper p-3 text-ink shadow-paper"
      onmousedown={(e) => e.preventDefault()}
    >
      <div class="flex items-center justify-between">
        <span class="text-sm font-semibold text-ink">{t.tablePickerLabel}</span>
        <span class="text-sm font-semibold text-primary tabular-nums">{t.tableSize(hoverRows, hoverCols)}</span>
      </div>

      <div class="grid grid-cols-6 gap-1" role="grid" aria-label={t.tablePickerLabel}>
        {#each GRID as r (r)}
          {#each GRID as c (c)}
            {@const lit = r <= hoverRows && c <= hoverCols}
            <button
              type="button"
              class="h-7 w-full rounded-control border transition-colors {lit
                ? 'border-primary bg-primary-subtle'
                : 'border-line bg-paper hover:border-line-strong'}"
              aria-label={t.tableSize(r, c)}
              onmouseenter={() => {
                hoverRows = r;
                hoverCols = c;
              }}
              onfocus={() => {
                hoverRows = r;
                hoverCols = c;
              }}
              onclick={() => pick(r, c)}
            ></button>
          {/each}
        {/each}
      </div>

      <div class="flex flex-wrap gap-1">
        {#each PRESETS as p (`${p.rows}x${p.cols}`)}
          <button
            type="button"
            class="rounded-control border border-line bg-archive px-2 py-1 text-sm text-ink hover:border-primary hover:bg-primary-subtle hover:text-primary"
            onclick={() => pick(p.rows, p.cols)}
          >
            {p.rows} × {p.cols}
          </button>
        {/each}
      </div>

      <div class="border-t border-line pt-2">
        <Checkbox label={t.tableHeader} checked={withHeader} onchange={(v) => (withHeader = v)} />
      </div>
    </div>
  {/if}
</span>
