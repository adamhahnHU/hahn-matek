<!--
  Value table editor (ADR-019): the table looks like the printed one — row 1 holds the given values (x: −2, −1, 0 …),
  row 2 the cells the student fills in (f(x)). Click a cell to type; columns are added / removed with labelled buttons.
-->
<script lang="ts">
  import type { AnswerSpace } from "../../bindings/AnswerSpace";
  import Button from "../../components/Button.svelte";
  import { hu } from "../../i18n/hu";
  import { MAX_TABLE_COLUMNS, MIN_TABLE_COLUMNS, stepTableColumns } from "../answer-space";
  import TableCell from "./TableCell.svelte";

  type Table = Extract<AnswerSpace, { kind: "value_table" }>;

  interface Props {
    table: Table;
    onchange: (table: Table) => void;
  }

  let { table, onchange }: Props = $props();
  const a = hu.editor.answer;

  function setValue(i: number, latex: string): void {
    const values = table.values.slice();
    values[i] = latex;
    onchange({ ...table, values });
  }
</script>

<div class="flex flex-col gap-2">
  <p class="text-sm text-ink-muted">{a.tableHint}</p>
  <div class="flex items-start gap-2">
    <div class="min-w-0 flex-1 overflow-x-auto pb-1">
      <table class="w-max border-collapse bg-paper" aria-label={a.tableCaption}>
        <tbody>
          <tr>
            <td class="w-16 min-w-16 border border-ink bg-archive p-0.5"><TableCell value={table.header} label={a.headerCell} onchange={(v) => onchange({ ...table, header: v })} /></td>
            {#each table.values as v, i (i)}
              <td class="w-14 min-w-14 border border-ink p-0.5"><TableCell value={v} label={a.cellAria(i + 1)} onchange={(l) => setValue(i, l)} /></td>
            {/each}
          </tr>
          <tr>
            <td class="w-16 min-w-16 border border-ink bg-archive p-0.5"><TableCell value={table.row_label} label={a.rowCell} onchange={(v) => onchange({ ...table, row_label: v })} /></td>
            {#each table.values as _v, i (i)}
              <td class="h-11 border border-ink bg-[repeating-linear-gradient(135deg,transparent_0_5px,var(--color-line)_5px_6px)]" title={a.studentCell}></td>
            {/each}
          </tr>
        </tbody>
      </table>
    </div>
    <div class="flex shrink-0 flex-col gap-1">
      <Button variant="secondary" label={a.addColumn} title={a.addColumnTitle} disabled={table.values.length >= MAX_TABLE_COLUMNS} onclick={() => onchange(stepTableColumns(table, 1))} />
      <Button variant="secondary" label={a.removeColumn} title={a.removeColumnTitle} disabled={table.values.length <= MIN_TABLE_COLUMNS} onclick={() => onchange(stepTableColumns(table, -1))} />
    </div>
  </div>
</div>
