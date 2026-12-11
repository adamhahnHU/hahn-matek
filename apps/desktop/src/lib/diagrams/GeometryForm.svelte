<!--
  Builder H: plane geometry construction scene (ADR-023 §4). Standalone form with the `{ spec, problem, onChange }`
  API: ready-made scenes first, then text-labelled construction tools, the point and object lists (Hungarian names,
  text-labelled show/hide and delete), student blanks and the "not to scale" note. Free points are also dragged in
  the preview (handled by the Studio with `moveFreePoint`); the preview's selection highlights the matching row.
-->
<script lang="ts">
  import { untrack } from "svelte";
  import Eye from "@lucide/svelte/icons/eye";
  import EyeOff from "@lucide/svelte/icons/eye-off";
  import Plus from "@lucide/svelte/icons/plus";
  import Trash2 from "@lucide/svelte/icons/trash-2";

  import type { GeoStyle } from "../bindings/GeoStyle";
  import type { GeometryPreset } from "../bindings/GeometryPreset";
  import Button from "../components/Button.svelte";
  import Checkbox from "../components/Checkbox.svelte";
  import Select from "../components/Select.svelte";
  import ToggleChip from "../components/ToggleChip.svelte";
  import { hu } from "../i18n/hu";
  import {
    TOOLS,
    applyTool,
    deleteObject,
    deletePoint,
    pruneGeometryBlanks,
    describePoint,
    geometryBlankChoices,
    isBlank,
    objectChoices,
    objectName,
    pointChoices,
    pointName,
    pointTitle,
    renamePoint,
    setBlank,
    stepIndex,
    toolDefaults,
    usedIds,
    usersOf,
    type Geo,
    type Tool,
    type ToolError,
    type ToolField,
    type ToolValues,
  } from "./geometry";
  import { GEOMETRY_PRESETS, REGULAR_POLYGONS } from "./geometryPresets";
  import Group from "./Group.svelte";
  import NumberField from "./NumberField.svelte";
  import { fill } from "./num";
  import type { Problem } from "./problems";

  interface Props {
    spec: Geo;
    problem: Problem | null;
    onChange: (next: Geo) => void;
    /** Hit-region id selected in the preview (`point:A`, `object:3`). */
    selected?: string | null;
    /** Snap dragged points to a half-unit grid. */
    snap?: boolean;
  }

  let { spec, problem, onChange, selected = null, snap = $bindable(true) }: Props = $props();
  const T = hu.diagrams.geometry;
  const uid = $props.id();

  function patch(change: (g: Geo) => void) {
    const next = structuredClone($state.snapshot(spec) as Geo);
    change(next);
    pruneGeometryBlanks(next);
    onChange(next);
  }

  // ---------------------------------------------------------------- presets
  const PRESET_IDS = Object.keys(GEOMETRY_PRESETS) as GeometryPreset[];
  let regularN = $state(6);

  function load(next: Omit<Geo, "kind">) {
    onChange({ ...structuredClone(next), kind: "geometry" });
    toolMessage = null;
  }

  // ---------------------------------------------------------------- tools
  let toolId: Tool["id"] = $state("segment");
  const tool = $derived(TOOLS.find((t) => t.id === toolId) ?? TOOLS[1]!);
  let values: ToolValues = $state({});
  let toolError: ToolError | null = $state(null);
  let toolMessage: string | null = $state(null);
  const mainTools = TOOLS.filter((t) => t.main);
  const moreItems = [
    { value: "", label: T.moreTools },
    ...TOOLS.filter((t) => !t.main).map((t) => ({ value: t.id, label: T.tools[t.id] })),
  ];

  function pickTool(id: Tool["id"]) {
    toolId = id;
    const t = TOOLS.find((x) => x.id === id);
    if (t) values = toolDefaults($state.snapshot(spec) as Geo, t);
    toolError = null;
    toolMessage = null;
  }

  // Fresh defaults at start; afterwards only fields whose point or object no longer exists (or that were empty
  // because nothing suitable existed yet) are refreshed, so the teacher's other choices stay.
  $effect(() => {
    const g = $state.snapshot(spec) as Geo;
    const t = tool;
    const cur = untrack(() => $state.snapshot(values) as ToolValues);
    if (Object.keys(cur).length === 0) {
      values = toolDefaults(g, t);
      return;
    }
    const fresh = toolDefaults(g, t);
    const ids = new Set(g.points.map((p) => p.id));
    let changed = false;
    const next = { ...cur };
    for (const f of t.fields) {
      const v = String(cur[f.key] ?? "");
      const ok =
        f.kind === "point"
          ? ids.has(v)
          : f.kind === "line" || f.kind === "circle" || f.kind === "curve"
            ? objectChoices(g, f.kind).some((c) => c.value === v)
            : cur[f.key] !== undefined;
      if (!ok && next[f.key] !== fresh[f.key]) {
        next[f.key] = fresh[f.key] ?? "";
        changed = true;
      }
    }
    if (changed) values = next;
  });

  function add() {
    const next = structuredClone($state.snapshot(spec) as Geo);
    const before = { points: next.points.length, objects: next.objects.length };
    const err = applyTool(next, tool, $state.snapshot(values) as ToolValues);
    toolError = err;
    if (err) return;
    onChange(next);
    const name =
      next.points.length > before.points
        ? pointTitle(next.points[next.points.length - 1]!)
        : next.objects.length > before.objects
          ? objectName(next, next.objects.length - 1)
          : "";
    toolMessage = fill(T.added, { name });
    // Keep the fields; a new point needs a fresh name next time.
    if (tool.makesPoint) values = { ...values };
  }

  function toolErrorText(e: ToolError): string {
    return e.code === "unknown_point" ? fill(T.toolErrors.unknown_point, { name: e.name }) : T.toolErrors[e.code];
  }

  function emptyChoices(f: ToolField): string | null {
    if (f.kind === "point" && spec.points.length === 0) return T.noPoints;
    if (f.kind === "line" && objectChoices(spec, "line").length === 0) return T.noLine;
    if (f.kind === "circle" && objectChoices(spec, "circle").length === 0) return T.noCircle;
    if (f.kind === "curve" && objectChoices(spec, "curve").length < 2) return T.noLine;
    return null;
  }

  // ---------------------------------------------------------------- rows
  const failing = $derived.by(() => {
    const id = problem?.fields.find((f) => f !== "data");
    return id ? stepIndex(spec, id) : null;
  });
  const selectedRow = $derived.by(() => {
    if (!selected) return null;
    if (selected.startsWith("point:")) {
      const i = spec.points.findIndex((p) => p.id === selected.slice(6));
      return i >= 0 ? { point: i } : null;
    }
    const m = /^object:(\d+)$/u.exec(selected);
    return m ? { object: Number(m[1]) } : null;
  });

  let rows: Record<string, HTMLElement | undefined> = $state({});
  $effect(() => {
    const r = selectedRow;
    if (!r) return;
    const key = "point" in r ? `p${r.point}` : `o${r.object}`;
    rows[key]?.scrollIntoView({ block: "nearest", behavior: "smooth" });
  });

  const rowClass = (on: boolean, bad: boolean) =>
    `flex flex-wrap items-end gap-3 rounded-control border px-2 py-2 ${bad ? "border-danger bg-danger-bg" : on ? "border-primary bg-primary-subtle" : "border-transparent"}`;

  let nameProblem: Record<string, boolean> = $state({});
  let removeProblem: string | null = $state(null);

  function commitName(i: number, value: string) {
    const p = spec.points[i];
    if (!p) return;
    const v = value.trim();
    if (!v || v === pointName(p)) {
      nameProblem[p.id] = false;
      return;
    }
    if (p.label && p.label.trim() !== "") {
      // A printed name differs from the id: edit the printed name only.
      patch((g) => {
        const q = g.points[i]!;
        if (v === q.id) delete q.label;
        else q.label = v;
      });
      nameProblem[p.id] = false;
      return;
    }
    if (usedIds(spec).has(v)) {
      nameProblem[p.id] = true;
      return;
    }
    nameProblem[p.id] = false;
    patch((g) => renamePoint(g, p.id, v));
  }

  function removePoint(i: number) {
    const p = spec.points[i];
    if (!p) return;
    const users = usersOf(spec, p.id);
    if (users.length > 0) {
      removeProblem = fill(T.cannotRemove, { names: users.join(", ") });
      return;
    }
    removeProblem = null;
    patch((g) => deletePoint(g, p.id));
  }

  function removeObject(i: number) {
    const o = spec.objects[i];
    if (!o) return;
    const users = o.id.trim() ? usersOf(spec, o.id.trim()) : [];
    if (users.length > 0) {
      removeProblem = fill(T.cannotRemove, { names: users.join(", ") });
      return;
    }
    removeProblem = null;
    patch((g) => deleteObject(g, i));
  }

  const styleItems = (["main", "thin", "dashed"] as GeoStyle[]).map((s) => ({ value: s, label: T.styles[s] }));
  const LABELLED = new Set(["segment", "ray", "line", "polygon", "circle", "arc", "sector", "vector", "angle_mark", "right_angle", "dimension", "text"]);
  const STROKED = new Set(["segment", "ray", "line", "polygon", "circle", "arc", "sector", "vector"]);

  const blanks = $derived(geometryBlankChoices(spec));
</script>

<Group legend={T.presetsGroup} hint={T.presetsHint} wide>
  <div class="flex flex-wrap gap-2">
    {#each PRESET_IDS as id (id)}
      <Button label={hu.diagrams.gallery.presets[id]} onclick={() => load(GEOMETRY_PRESETS[id])} />
    {/each}
  </div>
  <div class="flex flex-wrap items-end gap-3">
    <NumberField label={T.regularN} bind:value={regularN} integer min={3} max={12} compact />
    <Button label={T.regularApply} onclick={() => load(REGULAR_POLYGONS[Math.min(12, Math.max(3, Math.round(regularN)))]!)} />
  </div>
</Group>

<Group legend={T.toolsGroup} hint={T.toolsHint} wide>
  <div class="flex flex-wrap items-center gap-2" role="group" aria-label={T.toolsLabel}>
    {#each mainTools as t (t.id)}
      <ToggleChip label={T.tools[t.id]} pressed={toolId === t.id} onclick={() => pickTool(t.id)} />
    {/each}
    <Select
      label={T.moreTools}
      value={tool.main ? "" : tool.id}
      items={moreItems}
      onchange={(v) => {
        if (v) pickTool(v as Tool["id"]);
      }}
      class="w-56"
    />
  </div>
  <div class="flex flex-wrap items-end gap-3 rounded-control border border-line bg-archive px-3 py-3">
    {#each tool.fields as f (f.key)}
      {@const empty = emptyChoices(f)}
      {#if f.kind === "number"}
        <NumberField
          label={T.fields[f.key as keyof typeof T.fields]}
          bind:value={() => Number(values[f.key] ?? f.value ?? 0), (v) => (values[f.key] = v)}
          {...f.min === undefined ? {} : { min: f.min }}
          {...f.max === undefined ? {} : { max: f.max }}
          integer={f.integer ?? false}
          step={f.key === "t" ? 0.1 : f.integer ? 1 : 0.5}
          class={f.key === "t" || f.key === "degrees" ? "w-72" : "w-28"}
        />
      {:else if empty}
        <p class="pb-2 text-base text-ink-muted">{empty}</p>
      {:else if f.kind === "point" || f.kind === "line" || f.kind === "circle" || f.kind === "curve" || f.kind === "which" || f.kind === "dimension"}
        {@const items =
          f.kind === "point"
            ? pointChoices(spec)
            : f.kind === "which"
              ? [
                  { value: "0", label: T.whichFirst },
                  { value: "1", label: T.whichSecond },
                ]
              : f.kind === "dimension"
                ? [
                    { value: "arrow", label: T.dimensionKinds.arrow },
                    { value: "brace", label: T.dimensionKinds.brace },
                  ]
                : objectChoices(spec, f.kind)}
        <div class="flex flex-col gap-1 {f.kind === 'point' || f.kind === 'which' ? 'w-36' : 'w-60'}">
          <span class="text-base font-semibold text-ink" aria-hidden="true">{T.fields[f.key as keyof typeof T.fields]}</span>
          <Select
            label={T.fields[f.key as keyof typeof T.fields]}
            value={String(values[f.key] ?? "")}
            {items}
            onchange={(v) => (values[f.key] = f.kind === "which" ? Number(v) : v)}
          />
        </div>
      {:else}
        <div class="flex flex-col gap-1 {f.kind === 'points' ? 'w-60' : 'w-40'}">
          <label for="tf-{uid}-{f.key}" class="text-base font-semibold text-ink">{T.fields[f.key as keyof typeof T.fields]}</label>
          <input
            id="tf-{uid}-{f.key}"
            value={String(values[f.key] ?? "")}
            placeholder={f.kind === "points" ? T.pointsPlaceholder : undefined}
            maxlength={f.kind === "points" ? 80 : 24}
            oninput={(e) => (values[f.key] = e.currentTarget.value)}
            onkeydown={(e) => {
              if (e.key === "Enter") {
                e.preventDefault();
                add();
              }
            }}
            class="h-9 w-full rounded-control border border-line-strong bg-paper px-2.5 text-base text-ink hover:border-ink-muted"
          />
        </div>
      {/if}
    {/each}
    <Button icon={Plus} label={T.add} onclick={add} />
  </div>
  {#if toolError}
    <p class="text-base text-danger" role="status">{toolErrorText(toolError)}</p>
  {:else if toolMessage}
    <p class="text-base text-ink-muted" role="status">{toolMessage}</p>
  {:else if tool.id === "intersection"}
    <p class="text-base text-ink-muted">{T.whichHint}</p>
  {:else if tool.fields.some((f) => f.key === "label")}
    <p class="text-base text-ink-muted">{T.labelHint}</p>
  {/if}
</Group>

{#if removeProblem}
  <p class="rounded-control border border-danger bg-danger-bg px-3 py-2 text-base text-danger wide:col-span-2" role="alert">{removeProblem}</p>
{/if}

<Group legend={T.pointsGroup} hint={T.pointsHint} problem={failing && "point" in failing ? (problem?.message ?? null) : null} wide>
  {#each spec.points as p, i (i)}
    {@const on = !!selectedRow && "point" in selectedRow && selectedRow.point === i}
    {@const bad = !!failing && "point" in failing && failing.point === i}
    <div class={rowClass(on, bad)} bind:this={rows[`p${i}`]}>
      <div class="flex w-20 flex-col gap-1">
        <label for="pn-{uid}-{i}" class="text-base font-semibold text-ink">{T.id}</label>
        <input
          id="pn-{uid}-{i}"
          value={pointName(p)}
          maxlength="8"
          aria-invalid={nameProblem[p.id] ? true : undefined}
          onchange={(e) => commitName(i, e.currentTarget.value)}
          class="h-9 w-full rounded-control border bg-paper px-2 text-center text-base text-ink {nameProblem[p.id]
            ? 'border-danger bg-danger-bg'
            : 'border-line-strong hover:border-ink-muted'}"
        />
      </div>
      {#if p.def.type === "free"}
        {@const def = p.def}
        <NumberField
          label={T.x}
          bind:value={() => def.x, (v) => patch((g) => (g.points[i]!.def = { type: "free", x: v, y: def.y }))}
          step={0.5}
          compact
          class="w-24"
        />
        <NumberField
          label={T.y}
          bind:value={() => def.y, (v) => patch((g) => (g.points[i]!.def = { type: "free", x: def.x, y: v }))}
          step={0.5}
          compact
          class="w-24"
        />
      {:else}
        <span class="min-w-40 flex-1 pb-2 text-base text-ink-muted">{describePoint(spec, p)}</span>
      {/if}
      <div class="flex flex-wrap items-center gap-x-4 gap-y-1 pb-2">
        <Checkbox label={T.hideName} checked={p.label === ""} onchange={(c) => patch((g) => {
          if (c) g.points[i]!.label = "";
          else delete g.points[i]!.label;
        })} />
        <Checkbox label={T.dot} checked={p.dot} onchange={(c) => patch((g) => (g.points[i]!.dot = c))} />
      </div>
      <div class="ml-auto pb-0.5">
        <Button
          variant="ghost"
          icon={Trash2}
          label={T.remove}
          aria-label={fill(T.removeNamed, { name: pointTitle(p) })}
          onclick={() => removePoint(i)}
        />
      </div>
      {#if nameProblem[p.id]}<p class="w-full text-sm text-danger" role="status">{T.idTaken}</p>{/if}
    </div>
  {/each}
</Group>

<Group legend={T.objectsGroup} problem={failing && "object" in failing ? (problem?.message ?? null) : null} wide>
  {#if spec.objects.length === 0}
    <p class="text-base text-ink-muted">{T.objectsEmpty}</p>
  {/if}
  {#each spec.objects as o, i (i)}
    {@const on = !!selectedRow && "object" in selectedRow && selectedRow.object === i}
    {@const bad = !!failing && "object" in failing && failing.object === i}
    {@const name = objectName(spec, i)}
    {@const hidden = !!o.hidden || o.style === "hidden"}
    <div class={rowClass(on, bad)} bind:this={rows[`o${i}`]}>
      <span class="w-full text-base font-semibold {hidden ? 'text-ink-muted' : 'text-ink'}">{name}</span>
      {#if LABELLED.has(o.shape.type)}
        <div class="flex w-36 flex-col gap-1">
          <label for="ol-{uid}-{i}" class="text-base font-semibold text-ink">{T.label}</label>
          <input
            id="ol-{uid}-{i}"
            value={o.label}
            maxlength="24"
            oninput={(e) => {
              const v = e.currentTarget.value;
              patch((g) => (g.objects[i]!.label = v));
            }}
            class="h-9 w-full rounded-control border border-line-strong bg-paper px-2.5 text-base text-ink hover:border-ink-muted"
          />
        </div>
      {/if}
      {#if STROKED.has(o.shape.type) && !hidden}
        <div class="flex w-36 flex-col gap-1">
          <span class="text-base font-semibold text-ink" aria-hidden="true">{T.style}</span>
          <Select label={T.style} value={o.style} items={styleItems} onchange={(v) => patch((g) => (g.objects[i]!.style = v as GeoStyle))} />
        </div>
      {/if}
      {#if o.shape.type === "angle_mark"}
        {@const arcs = o.shape.arcs}
        <NumberField
          label={T.fields.arcs}
          bind:value={() => arcs, (v) => patch((g) => {
            const s = g.objects[i]!.shape;
            if (s.type === "angle_mark") s.arcs = Math.min(3, Math.max(1, Math.round(v)));
          })}
          integer
          min={1}
          max={3}
          compact
          class="w-24"
        />
      {:else if o.shape.type === "equal_ticks" || o.shape.type === "parallel_marks"}
        {@const count = o.shape.count}
        <NumberField
          label={T.fields.count}
          bind:value={() => count, (v) => patch((g) => {
            const s = g.objects[i]!.shape;
            if (s.type === "equal_ticks" || s.type === "parallel_marks") s.count = Math.min(3, Math.max(1, Math.round(v)));
          })}
          integer
          min={1}
          max={3}
          compact
          class="w-24"
        />
      {:else if o.shape.type === "text"}
        {@const pos = o.shape}
        <NumberField
          label={T.x}
          bind:value={() => pos.x, (v) => patch((g) => {
            const s = g.objects[i]!.shape;
            if (s.type === "text") s.x = v;
          })}
          step={0.5}
          compact
          class="w-24"
        />
        <NumberField
          label={T.y}
          bind:value={() => pos.y, (v) => patch((g) => {
            const s = g.objects[i]!.shape;
            if (s.type === "text") s.y = v;
          })}
          step={0.5}
          compact
          class="w-24"
        />
      {:else if o.shape.type === "dimension"}
        {@const dim = o.shape}
        <div class="flex w-48 flex-col gap-1">
          <span class="text-base font-semibold text-ink" aria-hidden="true">{T.fields.kind}</span>
          <Select
            label={T.fields.kind}
            value={dim.kind}
            items={[
              { value: "arrow", label: T.dimensionKinds.arrow },
              { value: "brace", label: T.dimensionKinds.brace },
            ]}
            onchange={(v) => patch((g) => {
              const s = g.objects[i]!.shape;
              if (s.type === "dimension") s.kind = v === "brace" ? "brace" : "arrow";
            })}
          />
        </div>
        <div class="pb-2">
          <Checkbox label={T.flip} checked={dim.flip} onchange={(c) => patch((g) => {
            const s = g.objects[i]!.shape;
            if (s.type === "dimension") s.flip = c;
          })} />
        </div>
      {/if}
      <div class="ml-auto flex items-center gap-1 pb-0.5">
        <Button
          variant="ghost"
          icon={hidden ? Eye : EyeOff}
          label={hidden ? T.show : T.hide}
          aria-label={fill(hidden ? T.showNamed : T.hideNamed, { name })}
          onclick={() => patch((g) => {
            const q = g.objects[i]!;
            // Visibility is separate from the line style, so showing it again restores dashed or thin lines.
            if (q.style === "hidden") q.style = "main";
            if (hidden) delete q.hidden;
            else q.hidden = true;
          })}
        />
        <Button variant="ghost" icon={Trash2} label={T.remove} aria-label={fill(T.removeNamed, { name })} onclick={() => removeObject(i)} />
      </div>
    </div>
  {/each}
</Group>

{#if blanks.length > 0}
  <Group legend={T.blanksGroup} hint={T.blanksHint}>
    <div class="flex flex-wrap gap-x-5 gap-y-1.5">
      {#each blanks as b (b.value)}
        <Checkbox label={b.label} checked={isBlank(spec, b.value)} onchange={(c) => patch((g) => setBlank(g, b.value, c))} />
      {/each}
    </div>
  </Group>
{/if}

<Group legend={T.displayGroup}>
  <Checkbox label={T.schematic} checked={spec.schematic} onchange={(c) => patch((g) => (g.schematic = c))} />
  <Checkbox label={T.snap} checked={snap} onchange={(c) => (snap = c)} />
</Group>
