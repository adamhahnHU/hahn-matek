<!--
  Ábra mint munkaterület (ADR-027): pick a blank preset (empty Venn diagram, bare number line …) or fine-tune the
  blank drawing in the Diagram Studio; "Megoldás rajza" opens the Studio on the filled figure for the solution sheet,
  starting from a copy of the blank one. The print width is set with a stepper.
-->
<script lang="ts">
  import type { AnswerSpace } from "../../bindings/AnswerSpace";
  import type { DiagramSpec } from "../../bindings/DiagramSpec";
  import Button from "../../components/Button.svelte";
  import DocFigure from "../../doc/DocFigure.svelte";
  import { hu } from "../../i18n/hu";
  import { ui } from "../../state/ui.svelte";
  import { FIGURE_DEFAULT_MM, FIGURE_MAX_MM, FIGURE_MIN_MM, FIGURE_PRESETS, figurePresetOf, figurePresetSpec, solutionStart, stepFigureWidth, type FigurePresetId } from "../answer-space";
  import { plain } from "../sheet-logic";
  import Stepper from "./Stepper.svelte";

  type Fig = Extract<AnswerSpace, { kind: "figure" }>;

  interface Props {
    space: Fig;
    onchange: (space: Fig) => void;
    /** The task text, so a chart can take its data from it in the Studio. */
    context?: unknown;
  }

  let { space, onchange, context }: Props = $props();
  const a = hu.editor.answer;

  const preset = $derived(figurePresetOf(space.spec));
  const width = $derived(space.width_mm ?? FIGURE_DEFAULT_MM);

  function pick(id: FigurePresetId): void {
    onchange({ ...space, spec: figurePresetSpec(id), solution_spec: null });
  }

  // The Studio is modal and this panel closes behind it: the callbacks keep the space as it was when it opened.
  function editBlank(): void {
    const cur = space;
    const save = onchange;
    ui.openDiagramStudio({ initial: cur.spec, context, onSave: (raw: DiagramSpec) => save({ ...cur, spec: plain<DiagramSpec>(raw) }) });
  }

  function editSolution(): void {
    const cur = space;
    const save = onchange;
    ui.openDiagramStudio({
      initial: cur.solution_spec ?? solutionStart(cur.spec),
      context,
      onSave: (raw: DiagramSpec) => save({ ...cur, solution_spec: plain<DiagramSpec>(raw) }),
    });
  }
</script>

<div class="flex flex-col gap-2.5">
  <div class="flex flex-col gap-1.5">
    <span class="text-base font-semibold">{a.figurePreset}</span>
    <div role="radiogroup" aria-label={a.figurePreset} class="grid grid-cols-2 gap-1.5">
      {#each FIGURE_PRESETS as id (id)}
        {@const on = preset === id}
        <button
          type="button"
          role="radio"
          aria-checked={on}
          class="rounded-control border px-2.5 py-1.5 text-left text-base {on ? 'border-primary bg-primary-subtle font-semibold text-primary' : 'border-line text-ink hover:bg-archive'}"
          onclick={() => pick(id)}>{a.figurePresets[id]}</button
        >
      {/each}
    </div>
    {#if !preset}<p class="text-sm text-ink-muted">{a.figureCustom}</p>{/if}
  </div>

  <div class="flex items-start gap-3">
    <div class="w-56 shrink-0 rounded-control border border-line bg-paper p-1.5">
      <DocFigure figure={{ kind: "parametric", id: "answer-figure", spec: space.spec, width_mm: null }} widthMm={width} variant="card" />
    </div>
    <div class="flex min-w-0 flex-col gap-2">
      <div class="flex items-center justify-between gap-3">
        <span class="text-base font-semibold">{a.figureWidth}</span>
        <Stepper
          value={width}
          text={a.mm(width)}
          lessLabel={a.figureNarrower}
          moreLabel={a.figureWider}
          min={FIGURE_MIN_MM}
          max={FIGURE_MAX_MM}
          onstep={(d) => onchange({ ...space, width_mm: stepFigureWidth(space.width_mm, d) })}
        />
      </div>
      <Button variant="secondary" label={a.figureEdit} title={a.figureEditTitle} onclick={editBlank} />
      <Button variant="secondary" label={a.figureSolution} title={a.figureSolutionTitle} onclick={editSolution} />
      {#if space.solution_spec}
        <p class="text-sm text-ink-muted">{a.figureSolutionSet}</p>
        <Button variant="ghost" label={a.figureSolutionClear} onclick={() => onchange({ ...space, solution_spec: null })} />
      {/if}
    </div>
  </div>
</div>
