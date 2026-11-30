<!--
  Header designer (ADR-018 §4): a white strip that shows the header exactly as printed. Every field is a button —
  click or Enter selects it, drag moves it (between rows too), the right edge of the selected field resizes it.
  Under each row a slim toolbar adds fields and moves / removes the row; under the strip the inspector edits the
  selected field (label, look, width, alignment, fixed text, move buttons — the keyboard-friendly alternatives to
  dragging). Controlled component: `layout` in, `onchange` out.
-->
<script lang="ts">
  import ArrowDown from "@lucide/svelte/icons/arrow-down";
  import ArrowLeft from "@lucide/svelte/icons/arrow-left";
  import ArrowRight from "@lucide/svelte/icons/arrow-right";
  import ArrowUp from "@lucide/svelte/icons/arrow-up";
  import Minus from "@lucide/svelte/icons/minus";
  import Plus from "@lucide/svelte/icons/plus";
  import Trash2 from "@lucide/svelte/icons/trash-2";

  import type { CellStyle } from "../bindings/CellStyle";
  import type { HAlign } from "../bindings/HAlign";
  import type { HeaderCellKind } from "../bindings/HeaderCellKind";
  import type { HeaderLayout } from "../bindings/HeaderLayout";
  import type { TitleSize } from "../bindings/TitleSize";
  import Button from "../components/Button.svelte";
  import Checkbox from "../components/Checkbox.svelte";
  import SegmentedControl from "../components/SegmentedControl.svelte";
  import Select from "../components/Select.svelte";
  import TextField from "../components/TextField.svelte";
  import { hu } from "../i18n/hu";
  import {
    KIND_ORDER,
    MAX_LABEL,
    MAX_ROWS,
    MAX_ROW_CELLS,
    MAX_TEXT,
    MAX_WIDTH,
    MIN_WIDTH,
    addCell,
    addRow,
    canAddKind,
    canMove,
    changeKind,
    defaultLabel,
    findCell,
    hasLabel,
    hasStyle,
    hasText,
    moveCell,
    moveCellTo,
    moveRow,
    removeCell,
    removeRow,
    setAboveTitle,
    setWidth,
    updateCell,
  } from "./header-logic";
  import type { HeaderCtx } from "./header-view";
  import HeaderView from "./HeaderView.svelte";

  interface Props {
    layout: HeaderLayout;
    onchange: (layout: HeaderLayout) => void;
    ctx: HeaderCtx;
    fontPt?: number;
  }

  let { layout, onchange, ctx, fontPt = 11 }: Props = $props();

  const t = hu.settings.docTypes;
  const uid = $props.id();

  let selected: string | null = $state(null);
  let menuRow: number | null = $state(null);
  let note: string | null = $state(null);

  const at = $derived(findCell(layout, selected));
  const cell = $derived(at?.cell ?? null);

  $effect(() => {
    if (selected != null && !findCell(layout, selected)) selected = null;
  });

  function apply(next: HeaderLayout, id: string | null = selected): void {
    if (next === layout) return;
    note = null;
    onchange(next);
    selected = id;
  }

  function add(row: number, kind: HeaderCellKind): void {
    const r = addCell(layout, row, kind);
    menuRow = null;
    if (r.id == null) {
      note = t.rowFull;
      return;
    }
    apply(r.layout, r.id);
  }

  function newRow(): void {
    const r = addRow(layout);
    if (r.id == null) {
      note = t.rowsFull;
      return;
    }
    apply(r.layout, r.id);
  }

  const kindItems = KIND_ORDER.map((k) => ({ value: k as string, label: t.kinds[k].label }));
  const styleOptions = (["line", "box", "text"] as CellStyle[]).map((v) => ({ value: v, label: t.styles[v] }));
  const alignOptions = (["left", "center", "right"] as HAlign[]).map((v) => ({ value: v, label: t.aligns[v] }));
  const titleSizeOptions = (["small", "medium", "large"] as TitleSize[]).map((v) => ({ value: v, label: t.titleSizes[v] }));
  const titleAlignOptions = (["left", "center"] as const).map((v) => ({ value: v, label: t.aligns[v] }));
</script>

<div class="flex flex-col gap-3">
  <!-- Canvas -->
  <div class="rounded-card border border-line-strong bg-paper px-6 pt-3 pb-3 shadow-paper" role="group" aria-label={t.canvasLabel}>
    <HeaderView
      {layout}
      {ctx}
      {fontPt}
      design={{
        selected,
        onselect: (id) => {
          selected = id;
          menuRow = null;
        },
        onresize: (id, w) => apply(setWidth(layout, id, w), id),
        onmove: (id, row, index) => apply(moveCellTo(layout, id, row, index), id),
        cellLabel: (k) => t.cellAria(k),
        emptyLabel: t.emptyCell,
        rowFooter,
      }}
    />
  </div>

  {#if note}<p class="text-base text-warn-ink" role="status">{note}</p>{/if}

  <!-- Inspector -->
  <section class="rounded-card border border-line bg-archive p-4" aria-label={t.inspector} aria-live="polite">
    <h5 class="mb-2 text-lg font-bold text-ink">{t.inspector}</h5>
    {#if !cell}
      <p class="text-base text-ink-muted">{t.nothingSelected}</p>
    {:else}
      {@const k = cell.kind}
      <div class="grid grid-cols-[repeat(auto-fit,minmax(15rem,1fr))] gap-x-6 gap-y-4">
        <div class="flex flex-col gap-1">
          <label for="kind-{uid}" class="text-base font-semibold text-ink">{t.kind}</label>
          <Select id="kind-{uid}" value={k} items={kindItems} onchange={(v) => apply(changeKind(layout, cell.id, v as HeaderCellKind))} />
          <p class="text-sm text-ink-muted">{t.kinds[k].desc}</p>
        </div>

        {#if hasLabel(k)}
          <div class="flex flex-col gap-1">
            <TextField
              label={t.label}
              counterMax={MAX_LABEL}
              bind:value={() => cell.label, (v) => apply(updateCell(layout, cell.id, { label: v }))}
            />
            {#if cell.label !== defaultLabel(k)}
              <div><Button variant="ghost" label={t.labelReset} onclick={() => apply(updateCell(layout, cell.id, { label: defaultLabel(k) }))} /></div>
            {/if}
          </div>
        {/if}

        {#if hasStyle(k)}
          <div class="flex flex-col gap-1">
            <span class="text-base font-semibold text-ink">{t.style}</span>
            <div><SegmentedControl label={t.style} value={cell.style} options={styleOptions} onchange={(v) => apply(updateCell(layout, cell.id, { style: v }))} /></div>
          </div>
        {/if}

        <div class="flex flex-col gap-1">
          <label for="width-{uid}" class="text-base font-semibold text-ink">{t.width}</label>
          <div class="flex items-center gap-2">
            <Button variant="secondary" icon={Minus} label={t.narrower} disabled={cell.width <= MIN_WIDTH} onclick={() => apply(setWidth(layout, cell.id, cell.width - 1))} />
            <Button variant="secondary" icon={Plus} label={t.wider} disabled={cell.width >= MAX_WIDTH} onclick={() => apply(setWidth(layout, cell.id, cell.width + 1))} />
          </div>
          <input
            id="width-{uid}"
            type="range"
            class="mt-1 w-full max-w-xs accent-primary"
            min={MIN_WIDTH}
            max={MAX_WIDTH}
            step="1"
            value={cell.width}
            aria-valuetext="{cell.width} / {MAX_WIDTH}"
            oninput={(e) => apply(setWidth(layout, cell.id, Number(e.currentTarget.value)))}
          />
        </div>

        {#if hasStyle(k)}
          <div class="flex flex-col gap-1">
            <span class="text-base font-semibold text-ink">{t.align}</span>
            <div><SegmentedControl label={t.align} value={cell.align} options={alignOptions} onchange={(v) => apply(updateCell(layout, cell.id, { align: v }))} /></div>
          </div>
        {/if}

        {#if hasText(k)}
          <TextField
            label={t.fixedText}
            hint={t.fixedTextHint}
            counterMax={MAX_TEXT}
            bind:value={() => cell.text ?? "", (v) => apply(updateCell(layout, cell.id, { text: v }))}
          />
        {/if}

        {#if k === "score_table"}<p class="text-base text-ink-muted">{t.tableNote}</p>{/if}
        {#if k === "spacer"}<p class="text-base text-ink-muted">{t.spacerNote}</p>{/if}
      </div>

      <div class="mt-4 flex flex-wrap items-center gap-2 border-t border-line pt-3">
        <Button variant="secondary" icon={ArrowLeft} label={t.moveLeft} disabled={!canMove(layout, cell.id, "left")} onclick={() => apply(moveCell(layout, cell.id, "left"))} />
        <Button variant="secondary" icon={ArrowRight} label={t.moveRight} disabled={!canMove(layout, cell.id, "right")} onclick={() => apply(moveCell(layout, cell.id, "right"))} />
        <Button variant="secondary" icon={ArrowUp} label={t.moveUp} disabled={!canMove(layout, cell.id, "up")} onclick={() => apply(moveCell(layout, cell.id, "up"))} />
        <Button variant="secondary" icon={ArrowDown} label={t.moveDown} disabled={!canMove(layout, cell.id, "down")} onclick={() => apply(moveCell(layout, cell.id, "down"))} />
        <span class="ml-auto"></span>
        <Button variant="danger" icon={Trash2} label={t.removeField} onclick={() => apply(removeCell(layout, cell.id), null)} />
      </div>
    {/if}
  </section>

  <div class="flex flex-wrap items-center gap-x-5 gap-y-2">
    <Button variant="secondary" icon={Plus} label={t.addRow} disabled={layout.rows.length >= MAX_ROWS} onclick={newRow} />
    <Checkbox label={t.titleShow} checked={layout.title.show} onchange={(v) => apply({ ...layout, title: { ...layout.title, show: v } })} />
    <Checkbox label={t.rule} checked={layout.rule_below} onchange={(v) => apply({ ...layout, rule_below: v })} />
  </div>

  {#if layout.title.show}
    <div class="flex flex-wrap items-end gap-x-6 gap-y-2">
      <div class="flex flex-col gap-1">
        <span class="text-base font-semibold text-ink">{t.titleSize}</span>
        <SegmentedControl label={t.titleSize} value={layout.title.size} options={titleSizeOptions} onchange={(v) => apply({ ...layout, title: { ...layout.title, size: v } })} />
      </div>
      <div class="flex flex-col gap-1">
        <span class="text-base font-semibold text-ink">{t.titleAlign}</span>
        <SegmentedControl label={t.titleAlign} value={layout.title.align === "left" ? "left" : "center"} options={titleAlignOptions} onchange={(v) => apply({ ...layout, title: { ...layout.title, align: v } })} />
      </div>
      <Checkbox label={t.showSubtitle} checked={layout.title.show_subtitle} onchange={(v) => apply({ ...layout, title: { ...layout.title, show_subtitle: v } })} />
    </div>
  {/if}
</div>

{#snippet rowFooter(row: number)}
  {@const r = layout.rows[row]}
  {#if r}
    <div class="mt-1 flex flex-wrap items-center gap-x-1 gap-y-1 font-sans text-base" style="font-size: 15px; font-family: var(--font-ui)">
      <Button variant="ghost" icon={Plus} label={t.addField} title={t.addFieldTitle} aria-expanded={menuRow === row} disabled={r.cells.length >= MAX_ROW_CELLS} onclick={() => (menuRow = menuRow === row ? null : row)} />
      <Button variant="ghost" icon={ArrowUp} label={t.rowUp} disabled={moveRow(layout, row, -1) === layout} onclick={() => apply(moveRow(layout, row, -1))} />
      <Button variant="ghost" icon={ArrowDown} label={t.rowDown} disabled={moveRow(layout, row, 1) === layout} onclick={() => apply(moveRow(layout, row, 1))} />
      <Button variant="ghost" label={r.above_title ? t.rowBelow : t.rowAbove} onclick={() => apply(setAboveTitle(layout, row, !r.above_title))} />
      <Button variant="ghost" icon={Trash2} label={t.rowRemove} onclick={() => apply(removeRow(layout, row), null)} />
    </div>
    {#if menuRow === row}
      <ul class="mt-1 grid grid-cols-[repeat(auto-fill,minmax(15rem,1fr))] gap-1.5 rounded-card border border-line bg-archive p-2 " style="font-family: var(--font-ui)" aria-label={t.addFieldTitle}>
        {#each KIND_ORDER as kind (kind)}
          {@const ok = canAddKind(layout, kind, row)}
          <li>
            <button
              type="button"
              class="flex h-full w-full flex-col items-start rounded-control border border-line bg-paper px-3 py-2 text-left hover:border-primary hover:bg-primary-subtle disabled:opacity-45"
              disabled={!ok}
              onclick={() => add(row, kind)}
            >
              <span class="text-base font-semibold text-ink">{t.kinds[kind].label}</span>
              <span class="text-sm text-ink-muted">{t.kinds[kind].desc}</span>
            </button>
          </li>
        {/each}
      </ul>
    {/if}
  {/if}
{/snippet}
