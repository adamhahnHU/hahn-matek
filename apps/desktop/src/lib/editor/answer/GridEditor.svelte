<!--
  Kitöltendő táblázat editor (ADR-027 §3): the table looks like the printed one. Every cell has a small switch under
  it: *Adott* cells are printed with their value, *Kitöltendő* cells (hatched) stay empty for the student and their
  value here is the answer key. Values are math, typed through TableCell (never shown as code).
-->
<script lang="ts">
  import type { AnswerSpace } from "../../bindings/AnswerSpace";
  import Button from "../../components/Button.svelte";
  import Checkbox from "../../components/Checkbox.svelte";
  import { hu } from "../../i18n/hu";
  import { MAX_GRID, MIN_GRID, addGridCol, addGridRow, gridCols, gridRows, removeGridCol, removeGridRow, setGridValue, toggleGridCell } from "../answer-space";
  import TableCell from "./TableCell.svelte";

  type Grid = Extract<AnswerSpace, { kind: "table" }>;

  let { table, onchange }: { table: Grid; onchange: (table: Grid) => void } = $props();
  const a = hu.editor.answer;

  const rows = $derived(gridRows(table));
  const cols = $derived(gridCols(table));
  const isHeader = (r: number, c: number): boolean => (table.header_row && r === 0) || (table.header_col && c === 0);
</script>

<div class="flex flex-col gap-2">
  <p class="text-sm text-ink-muted">{a.gridHint}</p>
  <div class="flex flex-wrap items-center gap-x-4 gap-y-1">
    <Checkbox label={a.headerRow} checked={table.header_row} onchange={(v) => onchange({ ...table, header_row: v })} />
    <Checkbox label={a.headerCol} checked={table.header_col} onchange={(v) => onchange({ ...table, header_col: v })} />
  </div>
  <div class="flex items-start gap-2">
    <div class="min-w-0 flex-1 overflow-x-auto pb-1">
      <table class="w-max border-collapse bg-paper" aria-label={a.gridCaption}>
        <tbody>
          {#each table.cells as row, r (r)}
            <tr>
              {#each row as cell, c (c)}
                {@const blank = cell.given === null}
                <td
                  class="w-16 min-w-16 border border-ink p-0.5 align-top {blank
                    ? 'bg-[repeating-linear-gradient(135deg,transparent_0_5px,var(--color-line)_5px_6px)]'
                    : isHeader(r, c)
                      ? 'bg-archive font-semibold'
                      : ''}"
                >
                  <TableCell
                    value={blank ? (cell.key ?? "") : (cell.given ?? "")}
                    label={blank ? a.gridKeyAria(r + 1, c + 1) : a.gridCellAria(r + 1, c + 1)}
                    class={blank ? "text-primary" : ""}
                    onchange={(v) => onchange(setGridValue(table, r, c, v))}
                  />
                  <button
                    type="button"
                    data-grid-toggle
                    aria-pressed={blank}
                    title={a.gridToggleTitle(r + 1, c + 1)}
                    class="mt-0.5 w-full rounded-control border px-1 text-xs leading-5 whitespace-nowrap {blank
                      ? 'border-primary bg-primary-subtle text-primary'
                      : 'border-line text-ink-muted hover:bg-archive'}"
                    onclick={() => onchange(toggleGridCell(table, r, c))}>{blank ? a.gridBlank : a.gridGiven}</button
                  >
                </td>
              {/each}
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
    <div class="flex shrink-0 flex-col gap-1">
      <Button variant="secondary" label={a.addColumn} title={a.addColumnTitle} disabled={cols >= MAX_GRID} onclick={() => onchange(addGridCol(table))} />
      <Button variant="secondary" label={a.removeColumn} title={a.removeColumnTitle} disabled={cols <= MIN_GRID} onclick={() => onchange(removeGridCol(table))} />
      <Button variant="secondary" label={a.addRow} title={a.addRowTitle} disabled={rows >= MAX_GRID} onclick={() => onchange(addGridRow(table))} />
      <Button variant="secondary" label={a.removeRow} title={a.removeRowTitle} disabled={rows <= MIN_GRID} onclick={() => onchange(removeGridRow(table))} />
    </div>
  </div>
  {#if rows >= MAX_GRID || cols >= MAX_GRID}<p class="text-sm text-ink-muted">{a.gridLimit}</p>{/if}
</div>
