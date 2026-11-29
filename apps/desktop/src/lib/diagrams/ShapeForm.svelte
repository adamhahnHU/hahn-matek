<!-- Builder C: quadrilaterals and solids. Only the dimension/label fields the chosen shape uses are shown. -->
<script lang="ts">
  import type { ShapeKind } from "../bindings/ShapeKind";
  import Checkbox from "../components/Checkbox.svelte";
  import TextField from "../components/TextField.svelte";
  import { hu } from "../i18n/hu";
  import Group from "./Group.svelte";
  import NumberField from "./NumberField.svelte";
  import ShapeIcon from "./ShapeIcon.svelte";
  import { PLANE_SHAPES, SHAPES, SOLID_SHAPES, switchShape, type SpecOf } from "./model";
  import type { Problem } from "./problems";

  let { spec = $bindable(), problem }: { spec: SpecOf<"shape">; problem: Problem | null } = $props();

  const T = hu.diagrams.shape;
  const uid = $props.id();
  const info = $derived(SHAPES[spec.shape]);
  const dimProblem = $derived(problem && info.dims.some((d) => problem.fields.includes(d.key)) ? problem.message : null);

  function pick(to: ShapeKind) {
    spec = { ...switchShape(spec, to), kind: "shape" };
  }
</script>

{#snippet tiles(list: ShapeKind[], heading: string)}
  <div class="flex flex-col gap-2">
    <span class="text-base font-semibold text-ink">{heading}</span>
    <div class="grid grid-cols-3 gap-2 wide:grid-cols-6">
      {#each list as s (s)}
        {@const on = spec.shape === s}
        <label
          class="flex min-h-12 cursor-pointer items-center gap-2 rounded-control border px-2.5 py-1.5 text-base leading-tight transition-colors has-[:focus-visible]:outline-2 has-[:focus-visible]:outline-offset-2 has-[:focus-visible]:outline-focus {on
            ? 'border-primary bg-primary-subtle font-semibold text-primary'
            : 'border-line-strong bg-paper text-ink hover:bg-archive'}"
        >
          <input type="radio" name="shape-{uid}" class="sr-only" value={s} checked={on} onchange={() => pick(s)} />
          <ShapeIcon shape={s} />
          <span>{T.shapes[s]}</span>
        </label>
      {/each}
    </div>
  </div>
{/snippet}

<Group legend={T.pickerGroup} wide>
  <div role="radiogroup" aria-label={T.pickerGroup} class="flex flex-col gap-3">
    {@render tiles(PLANE_SHAPES, T.planeGroup)}
    {@render tiles(SOLID_SHAPES, T.solidGroup)}
  </div>
</Group>

<Group legend={T.dimsGroup} hint={T.dimsHint} problem={dimProblem}>
  <div class="grid grid-cols-3 gap-3">
    {#each info.dims as d (d.key + d.label)}
      <NumberField
        label={T.dims[d.label]}
        bind:value={spec[d.key]}
        invalid={problem?.fields.includes(d.key) ?? false}
        step={d.key === "angle_deg" ? 5 : 0.5}
      />
    {/each}
  </div>
</Group>

<Group legend={T.labelsGroup} hint={T.labelsHint}>
  <div class="grid grid-cols-2 gap-3 wide:grid-cols-3">
    {#each info.labels as k (k)}
      <TextField
        label={T.labels[k]}
        bind:value={() => spec.labels[k] ?? "", (v) => (spec.labels = { ...spec.labels, [k]: v })}
        maxlength={16}
      />
    {/each}
  </div>
</Group>

<Group legend={T.optionsGroup}>
  <Checkbox label={T.vertexLabels} checked={spec.vertex_labels} onchange={(v) => (spec.vertex_labels = v)} />
  {#if info.height}
    <Checkbox label={T.showHeight} checked={spec.show_height} onchange={(v) => (spec.show_height = v)} />
  {/if}
  {#if info.radius}
    <Checkbox label={T.showRadius} checked={spec.show_radius} onchange={(v) => (spec.show_radius = v)} />
  {/if}
</Group>
