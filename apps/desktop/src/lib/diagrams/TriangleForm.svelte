<!-- Builder B: triangles. Side inputs adapt to the template (right: two legs + computed hypotenuse). -->
<script lang="ts">
  import type { TriangleTemplate } from "../bindings/TriangleTemplate";
  import type { Vertex } from "../bindings/Vertex";
  import Button from "../components/Button.svelte";
  import Checkbox from "../components/Checkbox.svelte";
  import SegmentedControl from "../components/SegmentedControl.svelte";
  import TextField from "../components/TextField.svelte";
  import { hu } from "../i18n/hu";
  import Group from "./Group.svelte";
  import StudentBlanks from "./StudentBlanks.svelte";
  import NumberField from "./NumberField.svelte";
  import { inputsFromSides, sidesFromInputs, switchTemplate, type SpecOf, type TriangleInputs } from "./model";
  import { fill, formatHu } from "./num";
  import type { Problem } from "./problems";

  let { spec = $bindable(), problem }: { spec: SpecOf<"triangle">; problem: Problem | null } = $props();

  const T = hu.diagrams.triangle;
  const VERTS = ["A", "B", "C"] as const;
  const SIDES = ["a", "b", "c"] as const;
  const GREEK: { glyph: string; name: keyof typeof T.greek }[] = [
    { glyph: "α", name: "alpha" },
    { glyph: "β", name: "beta" },
    { glyph: "γ", name: "gamma" },
    { glyph: "δ", name: "delta" },
    { glyph: "ε", name: "epsilon" },
    { glyph: "φ", name: "phi" },
    { glyph: "ω", name: "omega" },
  ];

  const templates = (["right", "general", "isosceles", "equilateral"] as TriangleTemplate[]).map((t) => ({ value: t, label: T.templates[t] }));
  const vertexOptions = [
    { value: "none", label: hu.diagrams.common.none },
    ...VERTS.map((v) => ({ value: v.toLowerCase(), label: fill(T.fromVertex, { v }) })),
  ];

  const sidesBad = $derived(problem?.fields.includes("sides") ?? false);
  let angleFocus = $state(0);

  const inputs = $derived(inputsFromSides(spec.template, spec.sides));
  function setInput(key: keyof TriangleInputs, v: number) {
    const next: TriangleInputs = { ...inputsFromSides(spec.template, spec.sides), [key]: v };
    spec.sides = sidesFromInputs(spec.template, next);
  }

  function setTemplate(t: TriangleTemplate) {
    spec.sides = switchTemplate(spec.sides, t);
    spec.template = t;
  }

  type LineKey = "altitude" | "median" | "bisector";
  const lines: { key: LineKey; label: string }[] = [
    { key: "altitude", label: T.altitude },
    { key: "median", label: T.median },
    { key: "bisector", label: T.bisector },
  ];
</script>

<Group legend={T.templateGroup}>
  <SegmentedControl label={T.templateGroup} options={templates} value={spec.template} onchange={setTemplate} fill />
</Group>

<Group legend={T.sidesGroup} problem={sidesBad ? (problem?.message ?? null) : null} hint={spec.template === "right" ? T.rightNote : undefined}>
  <div class="grid grid-cols-3 gap-3">
    {#if spec.template === "right"}
      <NumberField label={T.legA} bind:value={() => inputs.a, (v) => setInput("a", v)} invalid={sidesBad} step={0.5} />
      <NumberField label={T.legB} bind:value={() => inputs.b, (v) => setInput("b", v)} invalid={sidesBad} step={0.5} />
      <div class="flex flex-col gap-1">
        <span class="text-base font-semibold text-ink">{T.hypotenuse}</span>
        <output class="flex h-9 items-center rounded-control border border-line bg-archive px-2.5 text-base text-ink tabular-nums"
          >{formatHu(Math.hypot(inputs.a, inputs.b), { maxDecimals: 2 })}</output
        >
      </div>
    {:else if spec.template === "general"}
      <NumberField label={T.sideA} bind:value={() => inputs.a, (v) => setInput("a", v)} invalid={sidesBad} step={0.5} />
      <NumberField label={T.sideB} bind:value={() => inputs.b, (v) => setInput("b", v)} invalid={sidesBad} step={0.5} />
      <NumberField label={T.sideC} bind:value={() => inputs.c, (v) => setInput("c", v)} invalid={sidesBad} step={0.5} />
    {:else if spec.template === "isosceles"}
      <NumberField label={T.isoLeg} bind:value={() => inputs.a, (v) => setInput("a", v)} invalid={sidesBad} step={0.5} />
      <NumberField label={T.isoBase} bind:value={() => inputs.c, (v) => setInput("c", v)} invalid={sidesBad} step={0.5} />
    {:else}
      <NumberField label={T.eqSide} bind:value={() => inputs.a, (v) => setInput("a", v)} invalid={sidesBad} step={0.5} />
    {/if}
  </div>
</Group>

<Group legend={T.namesGroup}>
  <div class="grid grid-cols-3 gap-3">
    {#each VERTS as v, i (v)}
      <TextField label={fill(T.vertexAt, { v })} bind:value={() => spec.vertex_labels[i] ?? "", (v) => (spec.vertex_labels[i] = v)} maxlength={4} />
    {/each}
    {#each SIDES as s, i (s)}
      <TextField label={fill(T.sideAt, { s })} bind:value={() => spec.side_labels[i] ?? "", (v) => (spec.side_labels[i] = v)} maxlength={16} />
    {/each}
    {#each VERTS as v, i (v)}
      <TextField label={fill(T.angleAt, { v })} bind:value={() => spec.angle_labels[i] ?? "", (v) => (spec.angle_labels[i] = v)} maxlength={8} onfocus={() => (angleFocus = i)} />
    {/each}
  </div>
  <div class="flex flex-wrap items-center gap-1.5">
    <span class="mr-1 text-base text-ink-muted">{T.greekHint}</span>
    {#each GREEK as g (g.glyph)}
      <Button
        label={g.glyph}
        title={T.greek[g.name]}
        aria-label={fill(T.greekInsert, { name: T.greek[g.name] })}
        onclick={() => (spec.angle_labels[angleFocus] = g.glyph)}
      />
    {/each}
  </div>
</Group>

<Group legend={T.arcsGroup}>
  <div class="flex flex-wrap gap-x-6 gap-y-2">
    {#each VERTS as v, i (v)}
      <Checkbox label={fill(T.arcAt, { v })} checked={spec.angle_arcs[i] ?? false} onchange={(c) => (spec.angle_arcs[i] = c)} />
    {/each}
  </div>
  {#if spec.template === "right"}
    <Checkbox label={T.rightMark} checked={spec.right_angle_mark} onchange={(c) => (spec.right_angle_mark = c)} />
  {/if}
</Group>

<Group legend={T.linesGroup}>
  {#each lines as l (l.key)}
    <div class="flex flex-wrap items-center gap-3">
      <span class="w-48 text-base font-semibold text-ink">{l.label}</span>
      <SegmentedControl
        label={l.label}
        options={vertexOptions}
        value={spec[l.key] ?? "none"}
        onchange={(v) => (spec[l.key] = v === "none" ? null : (v as Vertex))}
      />
    </div>
  {/each}
</Group>

<Group legend={T.circlesGroup}>
  <div class="flex flex-wrap gap-x-6 gap-y-2">
    <Checkbox label={T.circumcircle} checked={spec.circumcircle} onchange={(c) => (spec.circumcircle = c)} />
    <Checkbox label={T.incircle} checked={spec.incircle} onchange={(c) => (spec.incircle = c)} />
  </div>
</Group>

<StudentBlanks {spec} />
