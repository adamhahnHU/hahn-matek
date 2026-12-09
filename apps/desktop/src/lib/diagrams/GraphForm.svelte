<!--
  Builder G: graphs (graph theory). Standalone form with a stable `{ spec, problem, onChange }` API. Edges can also be
  toggled by clicking two vertices in the preview (handled by the Studio with `toggleEdge`).
-->
<script lang="ts">
  import Plus from "@lucide/svelte/icons/plus";
  import Trash2 from "@lucide/svelte/icons/trash-2";
  import WandSparkles from "@lucide/svelte/icons/wand-sparkles";

  import { api } from "../api/commands";
  import type { DegreeSequenceResult } from "../bindings/DegreeSequenceResult";
  import type { EdgeStyle } from "../bindings/EdgeStyle";
  import type { GraphLayout } from "../bindings/GraphLayout";
  import type { VertexStyle } from "../bindings/VertexStyle";
  import Button from "../components/Button.svelte";
  import Checkbox from "../components/Checkbox.svelte";
  import SegmentedControl from "../components/SegmentedControl.svelte";
  import Select from "../components/Select.svelte";
  import { hu } from "../i18n/hu";
  import {
    MAX_EDGES,
    MAX_VERTICES,
    addVertex,
    parseDegrees,
    removeLastVertex,
    renameVertex,
    vertexName,
    type GraphSpecT,
  } from "./forms";
  import { completeEdges, cycleEdges, vertexNames } from "./gallery";
  import Group from "./Group.svelte";
  import NumberField from "./NumberField.svelte";
  import { fill } from "./num";
  import type { Problem } from "./problems";

  interface Props {
    spec: GraphSpecT;
    problem: Problem | null;
    onChange: (next: GraphSpecT) => void;
  }

  let { spec, problem, onChange }: Props = $props();
  const T = hu.diagrams.graph;
  const uid = $props.id();
  const has = (f: string) => problem?.fields.includes(f) ?? false;

  let presetCount = $state(5);
  let degreesText = $state("3, 3, 2, 2, 2");
  let degreesProblem = $state(false);
  let degreeResult: DegreeSequenceResult | null = $state(null);

  function patch(change: (s: GraphSpecT) => void) {
    const next: GraphSpecT = structuredClone($state.snapshot(spec) as GraphSpecT);
    change(next);
    onChange(next);
  }

  function preset(kind: "complete" | "cycle") {
    const ids = vertexNames(presetCount);
    patch((s) => {
      s.vertices = ids.map((id) => ({ id, label: "" }));
      s.edges = kind === "complete" ? completeEdges(ids) : cycleEdges(ids);
      if (s.layout === "manual") s.layout = "circle";
      delete s.positions_mm;
    });
    degreeResult = null;
  }

  async function fromDegrees() {
    const seq = parseDegrees(degreesText);
    degreesProblem = seq === null;
    degreeResult = null;
    if (!seq) return;
    try {
      const r = await api.graphFromDegrees(seq);
      degreeResult = r;
      if (r.status === "graph") {
        const ids = vertexNames(seq.length);
        patch((s) => {
          s.vertices = ids.map((id) => ({ id, label: "" }));
          s.edges = r.edges.map(([a, b]) => ({ a: ids[a]!, b: ids[b]!, label: "", directed: false, style: "solid" as const }));
          s.show_degrees = true;
          if (s.layout === "manual") s.layout = "circle";
          delete s.positions_mm;
      delete s.positions_mm;
        });
      }
    } catch {
      degreesProblem = true;
    }
  }

  const vertexItems = $derived(spec.vertices.map((v) => ({ value: v.id, label: vertexName(spec, v.id) })));
  const layouts = $derived<GraphLayout[]>(spec.layout === "manual" ? ["circle", "grid", "auto", "manual"] : ["circle", "grid", "auto"]);
</script>

<Group legend={T.presetsGroup}>
  <div class="flex flex-wrap items-end gap-3">
    <NumberField label={T.vertexCount} bind:value={presetCount} integer min={3} max={MAX_VERTICES} compact />
    <Button label={T.complete} onclick={() => preset("complete")} />
    <Button label={T.cycle} onclick={() => preset("cycle")} />
  </div>
  <div class="flex flex-wrap items-end gap-3">
    <div class="flex min-w-60 flex-1 flex-col gap-1">
      <label for="deg-{uid}" class="text-base font-semibold text-ink">{T.degreesLabel}</label>
      <input
        id="deg-{uid}"
        bind:value={degreesText}
        placeholder={T.degreesPlaceholder}
        aria-invalid={degreesProblem ? true : undefined}
        aria-describedby={degreesProblem ? `deg-${uid}-hint` : undefined}
        onkeydown={(e) => {
          if (e.key === "Enter") {
            e.preventDefault();
            void fromDegrees();
          }
        }}
        class="h-9 w-full rounded-control border bg-paper px-2.5 text-base text-ink {degreesProblem
          ? 'border-danger bg-danger-bg'
          : 'border-line-strong hover:border-ink-muted'}"
      />
    </div>
    <Button icon={WandSparkles} label={T.fromDegrees} onclick={fromDegrees} />
  </div>
  {#if degreesProblem}
    <p id="deg-{uid}-hint" class="text-sm text-danger" role="status">{T.degreesInvalid}</p>
  {:else if degreeResult}
    <p
      role="status"
      class="rounded-control border px-3 py-2 text-base {degreeResult.status === 'graph'
        ? 'border-ok bg-ok-bg text-ok'
        : 'border-warn-line bg-warn-bg text-warn-ink'}"
    >
      {degreeResult.status === "degree_too_large"
        ? fill(T.degreeResult.degree_too_large, { degree: degreeResult.degree })
        : T.degreeResult[degreeResult.status]}
    </p>
  {/if}
</Group>

<Group legend={T.verticesGroup} problem={has("data") ? (problem?.message ?? null) : null}>
  <div class="grid grid-cols-[repeat(auto-fill,minmax(5.5rem,1fr))] gap-2">
    {#each spec.vertices as v, i (i)}
      <div class="flex flex-col gap-1">
        <label for="v-{uid}-{i}" class="sr-only">{fill(T.vertexN, { n: i + 1 })}</label>
        <input
          id="v-{uid}-{i}"
          value={v.id}
          maxlength="12"
          oninput={(e) => onChange(renameVertex($state.snapshot(spec) as GraphSpecT, i, e.currentTarget.value))}
          class="h-9 w-full rounded-control border border-line-strong bg-paper px-2.5 text-center text-base text-ink hover:border-ink-muted"
        />
      </div>
    {/each}
  </div>
  <div class="flex flex-wrap items-center gap-2">
    <Button
      icon={Plus}
      label={T.addVertex}
      disabled={spec.vertices.length >= MAX_VERTICES}
      onclick={() => onChange(addVertex($state.snapshot(spec) as GraphSpecT))}
    />
    <Button
      variant="ghost"
      icon={Trash2}
      label={T.removeVertex}
      disabled={spec.vertices.length <= 1}
      onclick={() => onChange(removeLastVertex($state.snapshot(spec) as GraphSpecT))}
    />
    {#if spec.vertices.length >= MAX_VERTICES}<span class="text-base text-ink-muted">{T.maxVertices}</span>{/if}
  </div>
</Group>

<Group legend={T.edgesGroup} hint={T.edgesHint} wide>
  {#if spec.edges.length === 0}
    <p class="text-base text-ink-muted">{T.noEdges}</p>
  {/if}
  {#each spec.edges as e, i (i)}
    <div class="flex flex-wrap items-end gap-3 border-t border-line pt-2 first:border-t-0 first:pt-0">
      <span class="w-12 pb-2 text-base text-ink-muted">{fill(T.edgeN, { n: i + 1 })}</span>
      <div class="flex w-28 flex-col gap-1">
        <span class="text-base font-semibold text-ink" id="ea-{uid}-{i}">{T.from}</span>
        <Select label={T.from} value={e.a} items={vertexItems} onchange={(v) => patch((s) => (s.edges[i]!.a = v))} />
      </div>
      <div class="flex w-28 flex-col gap-1">
        <span class="text-base font-semibold text-ink">{T.to}</span>
        <Select label={T.to} value={e.b} items={vertexItems} onchange={(v) => patch((s) => (s.edges[i]!.b = v))} />
      </div>
      <div class="flex w-36 flex-col gap-1">
        <label for="el-{uid}-{i}" class="text-base font-semibold text-ink">{T.edgeLabel}</label>
        <input
          id="el-{uid}-{i}"
          value={e.label}
          oninput={(ev) => {
            const v = ev.currentTarget.value;
            patch((s) => (s.edges[i]!.label = v));
          }}
          class="h-9 w-full rounded-control border border-line-strong bg-paper px-2.5 text-base text-ink hover:border-ink-muted"
        />
      </div>
      <div class="flex w-32 flex-col gap-1">
        <span class="text-base font-semibold text-ink">{T.edgeStyle}</span>
        <Select
          label={T.edgeStyle}
          value={e.style}
          items={(["solid", "dashed", "bold"] as const).map((v) => ({ value: v, label: T.styles[v] }))}
          onchange={(v) => patch((s) => (s.edges[i]!.style = v as EdgeStyle))}
        />
      </div>
      <div class="pb-1.5">
        <Checkbox label={T.directed} checked={e.directed} onchange={(on) => patch((s) => (s.edges[i]!.directed = on))} />
      </div>
      <Button
        variant="ghost"
        icon={Trash2}
        label={T.removeEdge}
        aria-label={fill(T.removeEdgeNamed, { a: vertexName(spec, e.a), b: vertexName(spec, e.b) })}
        onclick={() => patch((s) => s.edges.splice(i, 1))}
      />
    </div>
  {/each}
  <div class="flex flex-wrap items-center gap-2">
    <Button
      icon={Plus}
      label={T.addEdge}
      disabled={spec.edges.length >= MAX_EDGES || spec.vertices.length === 0}
      onclick={() =>
        patch((s) => {
          const a = s.vertices[0]?.id ?? "";
          const b = s.vertices[1]?.id ?? a;
          s.edges.push({ a, b, label: "", directed: false, style: "solid" });
        })}
    />
    {#if spec.edges.length >= MAX_EDGES}<span class="text-base text-ink-muted">{T.maxEdges}</span>{/if}
  </div>
</Group>

<Group legend={T.lookGroup}>
  <SegmentedControl
    label={T.layout}
    options={layouts.map((v) => ({ value: v, label: T.layouts[v] }))}
    value={spec.layout}
    onchange={(v: GraphLayout) => patch((s) => (s.layout = v))}
  />
  <SegmentedControl
    label={T.vertexStyle}
    options={(["dot", "ring_label"] as const).map((v) => ({ value: v, label: T.vertexStyles[v] }))}
    value={spec.vertex_style}
    onchange={(v: VertexStyle) => patch((s) => (s.vertex_style = v))}
  />
  <Checkbox label={T.showDegrees} checked={spec.show_degrees} onchange={(on) => patch((s) => (s.show_degrees = on))} />
  <Checkbox
    label={T.verticesOnly}
    checked={spec.blank === "vertices_only"}
    onchange={(on) => patch((s) => (s.blank = on ? "vertices_only" : "none"))}
  />
</Group>
