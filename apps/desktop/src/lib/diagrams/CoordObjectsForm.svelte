<!-- Lines, segments, polygons, circles and vectors drawn in the coordinate system (ADR-021 extensions). -->
<script lang="ts">
  import Plus from "@lucide/svelte/icons/plus";
  import Trash2 from "@lucide/svelte/icons/trash-2";

  import type { LineStyle } from "../bindings/LineStyle";
  import Button from "../components/Button.svelte";
  import Checkbox from "../components/Checkbox.svelte";
  import Select from "../components/Select.svelte";
  import TextField from "../components/TextField.svelte";
  import { hu } from "../i18n/hu";
  import {
    LINE_STYLES,
    MAX_OBJECTS,
    MAX_POLYGON,
    OBJECT_KINDS,
    addObject,
    nextVertexLabel,
    objectCount,
  } from "./coordForms";
  import Group from "./Group.svelte";
  import type { SpecOf } from "./model";
  import NumberField from "./NumberField.svelte";
  import { fill } from "./num";

  let { spec = $bindable(), problem }: { spec: SpecOf<"coordinate">; problem: string | null } = $props();

  const T = hu.diagrams.coordinate;
  const K = T.objectKinds;
  const styleItems = LINE_STYLES.map((s) => ({ value: s, label: T.lineStyles[s] }));
  const empty = $derived(OBJECT_KINDS.every((k) => objectCount(spec, k) === 0));
  const removeLabel = (kind: string, name: string, i: number) => fill(T.removeObjectNamed, { kind, name: name || String(i + 1) });
</script>

{#snippet xy(label: string, value: [number, number], set: (v: [number, number]) => void)}
  <fieldset class="flex items-end gap-2">
    <legend class="mb-1 text-base font-semibold text-ink">{label}</legend>
    <NumberField label={T.pointX} compact class="w-24" bind:value={() => value[0], (v) => set([v, value[1]])} />
    <NumberField label={T.pointY} compact class="w-24" bind:value={() => value[1], (v) => set([value[0], v])} />
  </fieldset>
{/snippet}

{#snippet style(id: string, value: LineStyle, set: (s: LineStyle) => void)}
  <div class="flex w-40 flex-col gap-1">
    <label for={id} class="text-base font-semibold text-ink">{T.lineStyle}</label>
    <Select {id} {value} items={styleItems} onchange={(v) => set(v as LineStyle)} />
  </div>
{/snippet}

{#snippet row(kind: string, name: string, i: number, remove: () => void)}
  <Button variant="ghost" icon={Trash2} label={T.removeObject} aria-label={removeLabel(kind, name, i)} onclick={remove} />
{/snippet}

<Group legend={T.objectsGroup} wide {problem}>
  {#if empty}
    <p class="text-base text-ink-muted">{T.objectsEmpty}</p>
  {/if}

  {#each spec.lines ?? [] as l, i (i)}
    <div class="flex flex-col gap-2 rounded-card border border-line bg-paper p-3">
      <span class="text-base text-ink-muted">{K.lines} · {T.lineEquation}</span>
      <div class="flex flex-wrap items-end gap-3">
        <TextField label={T.objectLabel} bind:value={l.label} class="w-20" maxlength={6} />
        <NumberField label="a" compact class="w-24" bind:value={l.a} />
        <NumberField label="b" compact class="w-24" bind:value={l.b} />
        <NumberField label="c" compact class="w-24" bind:value={l.c} />
        {@render style(`line-${i}`, l.style, (s) => (l.style = s))}
        {@render row(K.lines, l.label, i, () => spec.lines?.splice(i, 1))}
      </div>
    </div>
  {/each}

  {#each spec.segments ?? [] as g, i (i)}
    <div class="flex flex-col gap-2 rounded-card border border-line bg-paper p-3">
      <span class="text-base text-ink-muted">{K.segments}</span>
      <div class="flex flex-wrap items-end gap-4">
        <TextField label={T.objectLabel} bind:value={g.label} class="w-20" maxlength={6} />
        {@render xy(T.segmentFrom, g.from, (v) => (g.from = v))}
        {@render xy(T.segmentTo, g.to, (v) => (g.to = v))}
      </div>
      <div class="flex flex-wrap items-end gap-4">
        {@render style(`seg-${i}`, g.style, (s) => (g.style = s))}
        <div class="pb-2"><Checkbox label={T.endpointDots} checked={g.endpoints} onchange={(v) => (g.endpoints = v)} /></div>
        {@render row(K.segments, g.label, i, () => spec.segments?.splice(i, 1))}
      </div>
    </div>
  {/each}

  {#each spec.polygons ?? [] as g, i (i)}
    <div class="flex flex-col gap-2 rounded-card border border-line bg-paper p-3">
      <span class="text-base text-ink-muted">{K.polygons} · {T.polygonVertices}</span>
      <ol class="flex flex-wrap gap-x-5 gap-y-2">
        {#each g.points as q, j (j)}
          <li class="flex items-end gap-2">
            <TextField
              label={T.objectLabel}
              class="w-16"
              maxlength={4}
              bind:value={() => g.vertex_labels[j] ?? "", (v) => (g.vertex_labels[j] = v)}
            />
            <NumberField label={T.pointX} compact class="w-20" bind:value={() => q[0], (v) => (g.points[j] = [v, q[1]])} />
            <NumberField label={T.pointY} compact class="w-20" bind:value={() => q[1], (v) => (g.points[j] = [q[0], v])} />
          </li>
        {/each}
      </ol>
      <div class="flex flex-wrap items-center gap-3">
        <Button
          icon={Plus}
          label={T.addVertex}
          disabled={g.points.length >= MAX_POLYGON}
          onclick={() => {
            const last = g.points.at(-1) ?? [0, 0];
            g.points.push([last[0] + 1, last[1] + 1]);
            g.vertex_labels.push(nextVertexLabel(g.vertex_labels));
          }}
        />
        <Button
          variant="ghost"
          label={T.removeVertex}
          disabled={g.points.length <= 3}
          onclick={() => {
            g.points.pop();
            g.vertex_labels.length = Math.min(g.vertex_labels.length, g.points.length);
          }}
        />
        <Checkbox label={T.hatch} checked={g.hatch} onchange={(v) => (g.hatch = v)} />
        {@render row(K.polygons, g.vertex_labels.join(""), i, () => spec.polygons?.splice(i, 1))}
      </div>
    </div>
  {/each}

  {#each spec.circles ?? [] as k, i (i)}
    <div class="flex flex-col gap-2 rounded-card border border-line bg-paper p-3">
      <span class="text-base text-ink-muted">{K.circles}</span>
      <div class="flex flex-wrap items-end gap-4">
        <TextField label={T.objectLabel} bind:value={k.label} class="w-20" maxlength={6} />
        {@render xy(T.circleCenter, k.center, (v) => (k.center = v))}
        <NumberField label={T.radius} compact class="w-24" min={0} bind:value={k.r} />
      </div>
      <div class="flex flex-wrap items-end gap-4">
        {@render style(`circle-${i}`, k.style, (s) => (k.style = s))}
        <div class="pb-2"><Checkbox label={T.showCenter} checked={k.show_center} onchange={(v) => (k.show_center = v)} /></div>
        {@render row(K.circles, k.label, i, () => spec.circles?.splice(i, 1))}
      </div>
    </div>
  {/each}

  {#each spec.vectors ?? [] as v, i (i)}
    <div class="flex flex-col gap-2 rounded-card border border-line bg-paper p-3">
      <span class="text-base text-ink-muted">{K.vectors}</span>
      <div class="flex flex-wrap items-end gap-4">
        <TextField label={T.objectLabel} bind:value={v.label} class="w-20" maxlength={6} />
        {#if v.from}
          {@render xy(T.segmentFrom, v.from, (q) => (v.from = q))}
        {/if}
        {@render xy(T.vectorTo, v.to, (q) => (v.to = q))}
      </div>
      <div class="flex flex-wrap items-end gap-4">
        <div class="pb-2">
          <Checkbox
            label={T.vectorFromOrigin}
            checked={!v.from}
            onchange={(on) => {
              if (on) delete v.from;
              else v.from = [0, 0];
            }}
          />
        </div>
        {@render row(K.vectors, v.label, i, () => spec.vectors?.splice(i, 1))}
      </div>
    </div>
  {/each}

  <div class="flex flex-wrap gap-2">
    {#each OBJECT_KINDS as kind (kind)}
      <Button
        icon={Plus}
        label={fill(T.addObject, { kind: K[kind] })}
        disabled={objectCount(spec, kind) >= MAX_OBJECTS}
        onclick={() => addObject(spec, kind)}
      />
    {/each}
  </div>
</Group>
