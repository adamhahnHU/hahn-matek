<!-- Builder C: quadrilaterals and solids. Only the dimension/label fields the chosen shape uses are shown. -->
<script lang="ts">
  import type { ShapeKind } from "../bindings/ShapeKind";
  import Checkbox from "../components/Checkbox.svelte";
  import SegmentedControl from "../components/SegmentedControl.svelte";
  import Select from "../components/Select.svelte";
  import TextField from "../components/TextField.svelte";
  import { hu } from "../i18n/hu";
  import Group from "./Group.svelte";
  import NumberField from "./NumberField.svelte";
  import ShapeIcon from "./ShapeIcon.svelte";
  import { PLANE_SHAPES, SHAPES, SOLID_SHAPES, dimValue, switchShape, type SpecOf } from "./model";
  import type { Problem } from "./problems";

  let { spec = $bindable(), problem }: { spec: SpecOf<"shape">; problem: Problem | null } = $props();

  const T = hu.diagrams.shape;
  const uid = $props.id();
  const info = $derived(SHAPES[spec.shape]);
  const dimProblem = $derived(problem && info.dims.some((d) => problem.fields.includes(d.key)) ? problem.message : null);

  const sideItems = ["3", "4", "5", "6", "7", "8"].map((v) => ({ value: v, label: T.sides[v as "3"] }));
  const sectionItems = [
    { value: "none", label: T.section.none },
    { value: "diagonal", label: T.section.diagonal },
    { value: "midpoints", label: T.section.midpoints },
  ] as const;

  function setSection(v: (typeof sectionItems)[number]["value"]) {
    if (v === "none") {
      const { section: _drop, ...rest } = spec;
      spec = rest;
    } else spec = { ...spec, section: v };
  }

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
  {#if info.sides}
    <div class="mb-3 flex max-w-xs flex-col gap-1">
      <label for="sides-{uid}" class="text-base text-ink">{T.sidesLabel}</label>
      <Select
        id="sides-{uid}"
        value={String(spec.n && spec.n >= 3 && spec.n <= 8 ? spec.n : 3)}
        items={sideItems}
        onchange={(v) => (spec.n = Number(v))}
      />
    </div>
  {/if}
  <div class="grid grid-cols-3 gap-3">
    {#each info.dims as d (d.key + d.label)}
      <NumberField
        label={T.dims[d.label]}
        bind:value={() => dimValue(spec, d.key), (v) => (spec[d.key] = v)}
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
        label={T.labels[info.rename?.[k] ?? k]}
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

{#if info.box || info.insphere}
  <Group legend={T.extrasGroup}>
    {#if info.box}
      <Checkbox label={T.spaceDiagonal} checked={!!spec.space_diagonal} onchange={(v) => (spec.space_diagonal = v)} />
      <Checkbox label={T.faceDiagonal} checked={!!spec.face_diagonal} onchange={(v) => (spec.face_diagonal = v)} />
      <Checkbox label={T.diagonalAngle} checked={!!spec.diagonal_angle} onchange={(v) => (spec.diagonal_angle = v)} />
    {/if}
    {#if info.insphere}
      <Checkbox label={T.inscribedSphere} checked={!!spec.inscribed_sphere} onchange={(v) => (spec.inscribed_sphere = v)} />
    {/if}
    {#if info.box}
      <div class="flex flex-col gap-1.5">
        <span class="text-base text-ink">{T.sectionLabel}</span>
        <SegmentedControl options={[...sectionItems]} value={spec.section ?? "none"} label={T.sectionLabel} onchange={setSection} />
        <span class="text-sm text-ink-muted">{T.sectionHint}</span>
      </div>
    {/if}
  </Group>
{/if}
