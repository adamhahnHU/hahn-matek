<!--
  The student-sheet header drawn from a layout (ADR-018 §3/§4): title block, rows of cells, rule. One component for
  the editor paper, the Nyomtatás sample and the designer, so what the teacher sees is what prints. Sizes are
  millimetres of the 170 mm text width expressed in container units, so proportions match the PDF at any zoom.
  With `design`, every cell is a focusable button (select / drag / resize) and empty cells stay visible.
-->
<script lang="ts">
  import type { Snippet } from "svelte";

  import type { HeaderLayout } from "../bindings/HeaderLayout";
  import { rowModels, scoreColumns, titleMm, type CellView, type HeaderCtx, type RowModel } from "./header-view";

  export interface Design {
    selected: string | null;
    onselect: (id: string) => void;
    onresize: (id: string, width: number) => void;
    /** Drop: put the cell at `index` of `row`. */
    onmove: (id: string, row: number, index: number) => void;
    cellLabel: (kindLabel: string) => string;
    emptyLabel: string;
    /** Rendered under each row (toolbar). */
    rowFooter?: Snippet<[number]>;
  }

  interface Props {
    layout: HeaderLayout;
    ctx: HeaderCtx;
    /** Body font size in points (prefs). */
    fontPt?: number;
    /** Solution sheet: `Modellmegoldás` title, no cells. */
    solutionsTitle?: string | null;
    design?: Design;
  }

  let { layout, ctx, fontPt = 11, solutionsTitle = null, design }: Props = $props();

  const models = $derived(rowModels(layout, ctx, !!design));
  const title = $derived(ctx.title.trim() || "");
  const titleAlign = $derived(layout.title.align === "left" ? "left" : "center");

  function tableCols(): number {
    return scoreColumns(ctx)[0]?.length ?? 1;
  }
  const colMm = $derived(Math.min(11, 155 / Math.max(1, tableCols())));

  // ---------------------------------------------------------------- pointer interaction (design only)
  let drag: { id: string; startX: number; startY: number; active: boolean } | null = $state(null);
  let drop: { row: number; index: number; side: "before" | "after" | "end" } | null = $state(null);
  let resize: { id: string; startX: number; startW: number; unit: number } | null = null;

  function down(e: PointerEvent, id: string): void {
    if (!design || e.button !== 0) return;
    design.onselect(id);
    drag = { id, startX: e.clientX, startY: e.clientY, active: false };
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
  }

  function dropTarget(x: number, y: number): typeof drop {
    const el = document.elementFromPoint(x, y);
    const cell = el?.closest<HTMLElement>("[data-cell]");
    if (cell) {
      const r = cell.getBoundingClientRect();
      const index = Number(cell.dataset.index);
      return { row: Number(cell.dataset.row), index: x < r.left + r.width / 2 ? index : index + 1, side: x < r.left + r.width / 2 ? "before" : "after" };
    }
    const grid = el?.closest<HTMLElement>("[data-rowgrid]");
    if (grid) return { row: Number(grid.dataset.row), index: Number(grid.dataset.count), side: "end" };
    return null;
  }

  function move(e: PointerEvent): void {
    if (resize && design) {
      const w = Math.round(resize.startW + (e.clientX - resize.startX) / resize.unit);
      design.onresize(resize.id, w);
      return;
    }
    if (!drag) return;
    if (!drag.active && Math.hypot(e.clientX - drag.startX, e.clientY - drag.startY) > 5) drag.active = true;
    if (drag.active) drop = dropTarget(e.clientX, e.clientY);
  }

  function up(): void {
    if (resize) {
      resize = null;
      return;
    }
    if (drag?.active && drop && design) design.onmove(drag.id, drop.row, drop.index);
    drag = null;
    drop = null;
  }

  function startResize(e: PointerEvent, id: string, width: number): void {
    if (!design) return;
    e.stopPropagation();
    e.preventDefault();
    const cell = (e.currentTarget as HTMLElement).closest<HTMLElement>("[data-cell]");
    const unit = cell ? cell.getBoundingClientRect().width / Math.max(1, width) : 20;
    resize = { id, startX: e.clientX, startW: width, unit };
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
  }

  function keydown(e: KeyboardEvent, id: string): void {
    if (design && (e.key === "Enter" || e.key === " ")) {
      e.preventDefault();
      design.onselect(id);
    }
  }

  const hasBox = (r: RowModel): boolean => r.cells.some((c) => c.view.type === "field" && c.view.style === "box");
  const weights = (r: RowModel): string => r.cells.map((c) => `minmax(0, ${c.cell.width}fr)`).join(" ");
</script>

{#snippet field(v: CellView)}
  {#if v.type === "field"}
    {#if v.style === "text"}
      <span class="hv-text" style:text-align={v.align}
        >{#if v.label}{v.label + " "}{/if}{#if v.strong}<b>{v.value}</b>{:else}{v.value ?? ""}{/if}{#if v.suffix}{" " + v.suffix}{/if}</span
      >
    {:else if v.style === "line"}
      <span class="hv-line">
        {#if v.label}<span class="hv-label">{v.label}</span>{/if}
        <span class="hv-fill">{#if v.strong}<b>{v.value}</b>{:else}{v.value ?? ""}{/if}</span>
        {#if v.suffix}<span class="hv-label">{v.suffix}</span>{/if}
      </span>
    {:else}
      <span class="hv-line hv-boxed">
        {#if v.label}<span class="hv-label">{v.label}</span>{/if}
        <span class="hv-box" class:hv-square={v.square}>
          <span>{#if v.strong}<b>{v.value}</b>{:else}{v.value ?? ""}{/if}</span>
          {#if v.suffix && !v.square}<span>{v.suffix}</span>{/if}
        </span>
      </span>
    {/if}
  {:else if v.type === "table"}
    {#each scoreColumns(ctx) as chunk, ci (ci)}
      <table class="hv-table" style:--col="{colMm}">
        <tbody>
          <tr>
            <td class="hv-first"></td>
            {#each chunk as c (c.head)}<th>{c.head}</th>{/each}
          </tr>
          <tr>
            <td class="hv-first">Max.</td>
            {#each chunk as c (c.head)}<td>{c.max}</td>{/each}
          </tr>
          <tr class="hv-got">
            <td class="hv-first">Elért</td>
            {#each chunk as c (c.head)}<td></td>{/each}
          </tr>
        </tbody>
      </table>
    {/each}
  {/if}
{/snippet}

{#snippet rowBlock(r: RowModel)}
  {#if r.cells.some((c) => c.view.type === "table")}
    <div class="hv-row" data-row={r.index}>
      {#each r.cells as c (c.cell.id)}
        {#if c.view.type === "table"}
          {#if design}
            <div
              class="hv-cell hv-design"
              class:hv-sel={design.selected === c.cell.id}
              data-cell
              data-row={r.index}
              data-index={r.cells.indexOf(c)}
              role="button"
              tabindex="0"
              aria-label={design.cellLabel("Pontozótábla")}
              aria-pressed={design.selected === c.cell.id}
              onpointerdown={(e) => down(e, c.cell.id)}
              onkeydown={(e) => keydown(e, c.cell.id)}
            >
              {@render field(c.view)}
            </div>
          {:else}
            {@render field(c.view)}
          {/if}
        {/if}
      {/each}
    </div>
  {:else}
    <div class="hv-row hv-grid" data-rowgrid data-row={r.index} data-count={r.cells.length} style:grid-template-columns={weights(r)} style:align-items={hasBox(r) ? "center" : "end"}>
      {#each r.cells as c, i (c.cell.id)}
        {#if design}
          {@const sel = design.selected === c.cell.id}
          <div
            class="hv-cell hv-design"
            class:hv-sel={sel}
            class:hv-dragging={drag?.active && drag.id === c.cell.id}
            class:hv-drop-before={drop && drop.row === r.index && drop.index === i && drop.side === "before"}
            class:hv-drop-after={drop && drop.row === r.index && drop.index === i + 1 && drop.side === "after"}
            data-cell
            data-row={r.index}
            data-index={i}
            role="button"
            tabindex="0"
            aria-label={design.cellLabel(c.cell.label.trim() || c.cell.kind)}
            aria-pressed={sel}
            onpointerdown={(e) => down(e, c.cell.id)}
            onkeydown={(e) => keydown(e, c.cell.id)}
          >
            {#if c.view.type === "empty"}
              <span class="hv-empty">{design.emptyLabel}</span>
            {:else}
              {@render field(c.view)}
            {/if}
            {#if sel}
              <span class="hv-handle" aria-hidden="true" onpointerdown={(e) => startResize(e, c.cell.id, c.cell.width)}></span>
            {/if}
          </div>
        {:else}
          <div class="hv-cell">{@render field(c.view)}</div>
        {/if}
      {/each}
      {#if design && drop && drop.row === r.index && drop.side === "end"}
        <span class="hv-end-marker" aria-hidden="true"></span>
      {/if}
    </div>
  {/if}
  {#if design?.rowFooter}{@render design.rowFooter(r.index)}{/if}
{/snippet}

<svelte:window onpointermove={move} onpointerup={up} onpointercancel={up} />

<div class="hv-outer">
  <header class="hv" style:font-size="calc(var(--mm) * {fontPt * 0.3528})">
    {#if solutionsTitle != null}
      <p class="hv-title" style:font-size="calc(var(--mm) * {titleMm('medium')})">{solutionsTitle}</p>
      {#if title}<p class="hv-sub" style:font-size="calc(var(--mm) * {titleMm('medium') * 0.75})">{title}</p>{/if}
      {#if ctx.total > 0}<p class="hv-total">Összesen: <b>{ctx.total}</b> pont</p>{/if}
      <div class="hv-rule"></div>
    {:else}
      {#each models.above as r (r.index)}{@render rowBlock(r)}{/each}
      {#if layout.title.show}
        <p class="hv-title" class:hv-muted={!title} style:text-align={titleAlign} style:font-size="calc(var(--mm) * {titleMm(layout.title.size)})">
          {title || "Névtelen dolgozat"}
        </p>
        {#if layout.title.show_subtitle && ctx.subtitle.trim()}
          <p class="hv-sub" style:text-align={titleAlign} style:font-size="calc(var(--mm) * {titleMm(layout.title.size) * 0.75})">{ctx.subtitle}</p>
        {/if}
      {/if}
      {#each models.below as r (r.index)}{@render rowBlock(r)}{/each}
      {#if layout.rule_below}<div class="hv-rule"></div>{:else}<div class="hv-gap"></div>{/if}
    {/if}
  </header>
</div>

<style>
  .hv-outer {
    container-type: inline-size;
    width: 100%;
  }
  .hv {
    --mm: calc(100cqw / 170);
    font-family: var(--font-paper, "Libertinus Serif", serif);
    color: var(--color-ink);
    line-height: 1.25;
  }
  .hv-title {
    margin: calc(var(--mm) * 2) 0 0;
    font-weight: 700;
    text-align: center;
  }
  .hv-sub {
    margin: calc(var(--mm) * -1.2) 0 0;
    font-style: italic;
    text-align: center;
  }
  .hv-muted {
    color: var(--color-ink-muted);
  }
  .hv-total {
    margin: calc(var(--mm) * 2) 0 0;
    text-align: right;
  }
  .hv-rule {
    margin: calc(var(--mm) * 3) 0 calc(var(--mm) * 2);
    border-bottom: 0.8pt solid var(--color-ink);
  }
  .hv-gap {
    height: calc(var(--mm) * 4);
  }
  .hv-row {
    margin-top: calc(var(--mm) * 2.6);
  }
  .hv-grid {
    display: grid;
    column-gap: calc(var(--mm) * 6);
    position: relative;
  }
  .hv-cell {
    min-width: 0;
    position: relative;
  }
  .hv-line {
    display: flex;
    align-items: flex-end;
    gap: calc(var(--mm) * 1.5);
    white-space: nowrap;
  }
  .hv-boxed {
    align-items: center;
  }
  .hv-fill {
    flex: 1;
    min-width: 0;
    min-height: 1.2em;
    padding-bottom: 1.5pt;
    border-bottom: 0.6pt dotted var(--color-ink-muted);
  }
  .hv-box {
    flex: 1;
    min-width: 0;
    height: calc(var(--mm) * 8);
    box-sizing: border-box;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: calc(var(--mm) * 1.5);
    padding: 0 calc(var(--mm) * 2);
    border: 0.6pt solid var(--color-ink);
  }
  .hv-square {
    flex: none;
    width: calc(var(--mm) * 10);
    height: calc(var(--mm) * 10);
    justify-content: center;
    padding: 0;
  }
  .hv-text {
    display: block;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .hv-table {
    margin: calc(var(--mm) * 2.6) auto 0;
    border-collapse: collapse;
    font-size: 0.9em;
    text-align: center;
  }
  .hv-table td,
  .hv-table th {
    border: 0.6pt solid var(--color-ink);
    width: calc(var(--mm) * var(--col));
    padding: calc(var(--mm) * 1.2) calc(var(--mm) * 0.5);
    font-weight: 400;
  }
  .hv-table th {
    font-weight: 700;
  }
  .hv-table .hv-first {
    width: calc(var(--mm) * 15);
  }
  .hv-got td {
    height: calc(var(--mm) * 8);
  }

  /* designer */
  .hv-design {
    cursor: pointer;
    touch-action: none;
    padding: calc(var(--mm) * 1) calc(var(--mm) * 1);
    margin: calc(var(--mm) * -1);
    border-radius: 3px;
    outline: 1px dashed transparent;
    outline-offset: 0;
    user-select: none;
  }
  .hv-design:hover {
    outline-color: var(--color-line-strong);
    background: var(--color-archive);
  }
  .hv-design:focus-visible {
    outline: 2px solid var(--color-primary);
  }
  .hv-sel,
  .hv-sel:hover {
    outline: 2px solid var(--color-primary);
    background: var(--color-primary-subtle);
  }
  .hv-dragging {
    opacity: 0.45;
  }
  .hv-drop-before {
    box-shadow: inset 3px 0 0 var(--color-primary);
  }
  .hv-drop-after {
    box-shadow: inset -3px 0 0 var(--color-primary);
  }
  .hv-end-marker {
    position: absolute;
    right: -4px;
    top: 0;
    bottom: 0;
    width: 3px;
    background: var(--color-primary);
  }
  .hv-empty {
    display: block;
    min-height: 1.6em;
    border: 1px dashed var(--color-line-strong);
    border-radius: 3px;
    color: var(--color-ink-muted);
    font-family: var(--font-sans, sans-serif);
    font-size: 0.7em;
    text-align: center;
    line-height: 2.4;
  }
  .hv-handle {
    position: absolute;
    top: 50%;
    right: -7px;
    width: 10px;
    height: 24px;
    transform: translateY(-50%);
    border-radius: 2px;
    background: var(--color-primary);
    cursor: col-resize;
    touch-action: none;
  }
  .hv-handle::after {
    content: "";
    position: absolute;
    inset: 5px 4px;
    border-left: 1px solid var(--color-on-primary);
    border-right: 1px solid var(--color-on-primary);
    opacity: 0.0;
  }
</style>
