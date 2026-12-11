<!--
  The student's answer space as it prints under a task (sheet preview): dotted lines, square grid, coordinate
  system, value table, short answer. Drawn in paper millimetres (viewBox 170 mm wide = the text width of the A4
  sheet), so the proportions match the printed page.
-->
<script lang="ts">
  import type { AnswerSpace } from "../../bindings/AnswerSpace";
  import DocFigure from "../../doc/DocFigure.svelte";
  import { mathMarkup } from "../../doc/math";
  import { formatHu } from "../../diagrams/num";
  import { hu } from "../../i18n/hu";
  import { FIGURE_DEFAULT_MM, boxTicks, statementLetter } from "../answer-space";

  /** `filled`: the Modellmegoldás view — the teacher's key is written into the space (same layout as print). */
  let { space, filled = false }: { space: AnswerSpace; filled?: boolean } = $props();

  const W = 170;
  const a = hu.editor.answer;

  const coord = $derived.by(() => {
    if (space.kind !== "coordinate") return null;
    const xr = Math.max(1, space.x_max - space.x_min);
    const yr = Math.max(1, space.y_max - space.y_min);
    const unit = Math.min(10, (W - 14) / xr, 150 / yr);
    const left = (W - xr * unit) / 2;
    return { xr, yr, unit, left, top: 4, h: yr * unit + 8, x0: left + -space.x_min * unit, y0: 4 + space.y_max * unit };
  });

  const range = (from: number, to: number): number[] => Array.from({ length: Math.max(0, to - from + 1) }, (_, i) => from + i);

  /** Box plot template axis: ticks across 150 mm, numbers thinned so they stay at least 7 mm apart. */
  const box = $derived.by(() => {
    if (space.kind !== "box_plot_template") return null;
    const values = boxTicks(space.min, space.max, space.step);
    if (values.length < 2) return null;
    const x0 = 8;
    const x1 = W - 10;
    const span = space.max - space.min;
    const ticks = values.map((v) => ({ v, x: x0 + ((v - space.min) / span) * (x1 - x0) }));
    const gap = (x1 - x0) / (values.length - 1);
    return { x0, x1, ticks, every: Math.max(1, Math.ceil(7 / gap)) };
  });

  /** The keyed box plot drawn over the axis (x positions of min, Q1, median, Q3, max). */
  const keyBox = $derived.by(() => {
    if (!filled || !box || space.kind !== "box_plot_template" || !space.key || space.key.length !== 5) return null;
    const span = space.max - space.min;
    if (span <= 0) return null;
    const { min } = space;
    const x = (v: number) => box.x0 + ((Math.min(space.max, Math.max(min, v)) - min) / span) * (box.x1 - box.x0);
    const [lo = 0, q1 = 0, med = 0, q3 = 0, hi = 0] = space.key.map(x);
    return [lo, q1, med, q3, hi] as const;
  });
</script>

{#snippet math(latex: string)}
  {@const markup = mathMarkup(latex, false)}
  {#if markup}
    <!-- eslint-disable-next-line svelte/no-at-html-tags -- MathLive markup generated locally from normalized math, never user HTML -->
    {@html markup}
  {/if}
{/snippet}

{#if space.kind === "lines"}
  <svg class="mt-3 block w-full" viewBox="0 0 {W} {space.count * 8}" role="img" aria-label={a.rows(space.count)}>
    {#each range(1, space.count) as n (n)}
      <line x1="0" x2={W} y1={n * 8 - 0.6} y2={n * 8 - 0.6} stroke="var(--color-ink-muted)" stroke-width="0.3" stroke-dasharray="0.4 1.2" stroke-linecap="round" />
    {/each}
  </svg>
{:else if space.kind === "grid"}
  <svg class="mt-3 block w-full" viewBox="0 0 {W} {space.height_mm}" role="img" aria-label={a.kinds.grid}>
    {#each range(0, Math.floor(W / 5)) as i (i)}
      <line x1={i * 5} x2={i * 5} y1="0" y2={space.height_mm} stroke="var(--color-line-strong)" stroke-width="0.18" />
    {/each}
    {#each range(0, Math.floor(space.height_mm / 5)) as i (i)}
      <line x1="0" x2={W} y1={i * 5} y2={i * 5} stroke="var(--color-line-strong)" stroke-width="0.18" />
    {/each}
  </svg>
{:else if space.kind === "blank"}
  <!-- Empty paper: only a faint frame on screen so the teacher sees how much room is left (it does not print). -->
  <div
    class="mt-3 w-full rounded-control border border-dashed border-line"
    style="aspect-ratio: {W} / {space.height_mm}"
    role="img"
    aria-label={a.kinds.blank}
  ></div>
{:else if space.kind === "coordinate" && coord}
  {#if !filled}<p class="mt-3 -mb-2 font-paper text-body text-ink-muted">{a.shortAnswer}</p>{/if}
  <svg class="mt-3 block w-full" viewBox="0 0 {W} {coord.h}" role="img" aria-label={a.kinds.coordinate}>
    {#each range(space.x_min, space.x_max) as x (x)}
      <line x1={coord.left + (x - space.x_min) * coord.unit} x2={coord.left + (x - space.x_min) * coord.unit} y1={coord.top} y2={coord.top + coord.yr * coord.unit} stroke="var(--color-line-strong)" stroke-width="0.15" />
    {/each}
    {#each range(space.y_min, space.y_max) as y (y)}
      <line x1={coord.left} x2={coord.left + coord.xr * coord.unit} y1={coord.top + (space.y_max - y) * coord.unit} y2={coord.top + (space.y_max - y) * coord.unit} stroke="var(--color-line-strong)" stroke-width="0.15" />
    {/each}
    <g stroke="var(--color-ink)" stroke-width="0.4" fill="none">
      <line x1={coord.left - 1} x2={coord.left + coord.xr * coord.unit + 2} y1={coord.y0} y2={coord.y0} />
      <line x1={coord.x0} x2={coord.x0} y1={coord.top - 2} y2={coord.top + coord.yr * coord.unit + 1} />
      <path d="M{coord.left + coord.xr * coord.unit + 0.4} {coord.y0 - 1}L{coord.left + coord.xr * coord.unit + 2} {coord.y0}L{coord.left + coord.xr * coord.unit + 0.4} {coord.y0 + 1}" />
      <path d="M{coord.x0 - 1} {coord.top - 0.6}L{coord.x0} {coord.top - 2}L{coord.x0 + 1} {coord.top - 0.6}" />
    </g>
    <g fill="var(--color-ink)" font-size="3.4" font-style="italic" font-family="var(--font-paper)">
      <text x={coord.left + coord.xr * coord.unit - 1} y={coord.y0 + 4.4}>x</text>
      <text x={coord.x0 + 1.6} y={coord.top + 2.2}>y</text>
      <text x={coord.x0 - 3.6} y={coord.y0 + 4}>O</text>
    </g>
  </svg>
{:else if space.kind === "value_table"}
  <table class="mt-3 border-collapse font-paper text-math text-ink" aria-label={a.kinds.value_table}>
    <tbody>
      <tr>
        <td class="h-9 min-w-14 border border-ink px-2 text-center">{@render math(space.header)}</td>
        {#each space.values as v, i (i)}
          <td class="h-9 min-w-14 border border-ink px-2 text-center">{@render math(v)}</td>
        {/each}
      </tr>
      <tr>
        <td class="h-9 min-w-14 border border-ink px-2 text-center">{@render math(space.row_label)}</td>
        {#each space.values as _v, i (i)}
          <td class="h-9 min-w-14 border border-ink"></td>
        {/each}
      </tr>
    </tbody>
  </table>
{:else if space.kind === "short_answer"}
  <div class="mt-3 flex {space.boxed ? 'justify-end' : ''}">
    <p
      class="flex items-end gap-2 font-paper text-body text-ink {space.boxed ? 'w-[50%] min-w-60 border border-ink px-3 pt-4 pb-1.5' : 'w-full'}"
    >
      <span>{space.label || a.shortAnswer}</span>
      <span class="min-w-16 flex-1 border-b border-dotted border-ink-muted">&nbsp;</span>
      {#if space.unit}<span>{space.unit}</span>{/if}
    </p>
  </div>
{:else if space.kind === "choice"}
  <div class="mt-3 flex items-end justify-end gap-3 font-paper text-body text-ink" role="img" aria-label={a.kinds.choice}>
    <span class="pb-1">{space.label || a.choiceDefault}</span>
    <span class="inline-flex h-11 min-w-11 items-center justify-center border border-ink px-1 font-semibold text-primary"
      >{filled && space.key ? space.key : ""}</span
    >
  </div>
{:else if space.kind === "true_false"}
  <table class="mt-3 border-collapse font-paper text-body text-ink" aria-label={a.kinds.true_false}>
    <tbody>
      <tr>
        {#each range(0, space.count - 1) as i (i)}
          <td class="h-8 min-w-14 border border-ink px-2 text-center font-semibold">{statementLetter(i)}</td>
        {/each}
      </tr>
      <tr>
        {#each range(0, space.count - 1) as i (i)}
          {@const k = filled ? space.key?.[i] : undefined}
          <td class="h-9 min-w-14 border border-ink px-3 text-center whitespace-nowrap">
            <span class="inline-flex gap-5">
              <span class={k === true ? "hm-key-mark" : ""}>{a.trueShort}</span><span class={k === false ? "hm-key-mark" : ""}>{a.falseShort}</span>
            </span>
          </td>
        {/each}
      </tr>
    </tbody>
  </table>
{:else if space.kind === "table"}
  <table class="mt-3 border-collapse font-paper text-math text-ink" aria-label={a.kinds.table}>
    <tbody>
      {#each space.cells as row, r (r)}
        <tr>
          {#each row as cell, c (c)}
            <td
              class="h-9 min-w-14 border border-ink px-2 text-center {(space.header_row && r === 0) || (space.header_col && c === 0) ? 'font-semibold' : ''}"
            >
              {#if cell.given !== null}{@render math(cell.given)}{:else if filled && cell.key}<span class="text-primary">{@render math(cell.key)}</span>{/if}
            </td>
          {/each}
        </tr>
      {/each}
    </tbody>
  </table>
{:else if space.kind === "box_plot_template"}
  <div class="mt-3 flex flex-col gap-2" role="img" aria-label={a.kinds.box_plot_template}>
    <table class="w-full table-fixed border-collapse font-paper text-sm text-ink">
      <tbody>
        <tr>
          {#each a.boxFields as name (name)}
            <td class="border border-ink px-1 py-1 text-center">{name}</td>
          {/each}
        </tr>
        <tr>
          {#each a.boxFields as name, i (name)}
            <td class="h-8 border border-ink text-center text-primary">{filled && space.key ? formatHu(space.key[i] ?? 0) : ""}</td>
          {/each}
        </tr>
      </tbody>
    </table>
    {#if box}
      <svg class="block w-full" viewBox="0 0 {W} 30" aria-hidden="true">
        <g stroke="var(--color-ink)" stroke-width="0.35" fill="none">
          <line x1={box.x0 - 2} x2={box.x1 + 3} y1="22" y2="22" />
          <path d="M{box.x1 + 1.6} 21L{box.x1 + 3} 22L{box.x1 + 1.6} 23" />
          {#each box.ticks as t (t.v)}
            <line x1={t.x} x2={t.x} y1="20.8" y2="23.2" />
          {/each}
        </g>
        {#if keyBox}
          <g stroke="var(--color-primary)" stroke-width="0.45" fill="none">
            <line x1={keyBox[0]} x2={keyBox[1]} y1="11" y2="11" />
            <line x1={keyBox[3]} x2={keyBox[4]} y1="11" y2="11" />
            <line x1={keyBox[0]} x2={keyBox[0]} y1="8" y2="14" />
            <line x1={keyBox[4]} x2={keyBox[4]} y1="8" y2="14" />
            <rect x={keyBox[1]} y="5" width={keyBox[3] - keyBox[1]} height="12" />
            <line x1={keyBox[2]} x2={keyBox[2]} y1="5" y2="17" />
          </g>
        {/if}
        <g fill="var(--color-ink)" font-size="3.2" font-family="var(--font-paper)" text-anchor="middle">
          {#each box.ticks as t, i (t.v)}
            {#if i % box.every === 0}<text x={t.x} y="27.4">{formatHu(t.v)}</text>{/if}
          {/each}
        </g>
      </svg>
    {/if}
  </div>
{:else if space.kind === "figure"}
  <div class="mt-3">
    {#if !filled}<p class="mb-1 font-paper text-body text-ink-muted">{a.shortAnswer}</p>{/if}
    <DocFigure figure={{ kind: "parametric", id: "answer-figure", spec: filled && space.solution_spec ? space.solution_spec : space.spec, width_mm: null }} widthMm={space.width_mm ?? FIGURE_DEFAULT_MM} variant="paper" />
  </div>
{/if}

<style>
  /* The right answer in a true/false cell on the solution sheet: circled, as a teacher marks it. */
  .hm-key-mark {
    color: var(--color-primary);
    font-weight: 700;
    outline: 0.12em solid var(--color-primary);
    outline-offset: 0.12em;
    border-radius: 50%;
  }
</style>
