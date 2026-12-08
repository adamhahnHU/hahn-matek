<!-- Builder A: coordinate system, up to six function graphs (templates, pieces or points — no formula typing, INV-01),
     marked points and geometric objects. -->
<script lang="ts">
  import Plus from "@lucide/svelte/icons/plus";
  import Trash2 from "@lucide/svelte/icons/trash-2";

  import Button from "../components/Button.svelte";
  import Checkbox from "../components/Checkbox.svelte";
  import Select from "../components/Select.svelte";
  import TextField from "../components/TextField.svelte";
  import type { FunctionPlot } from "../bindings/FunctionPlot";
  import type { LineStyle } from "../bindings/LineStyle";
  import { hu } from "../i18n/hu";
  import CoordObjectsForm from "./CoordObjectsForm.svelte";
  import {
    LINE_STYLES,
    MAX_FUNCTIONS,
    defaultDomain,
    lineStyleOf,
    nextFunctionName,
    nextLineStyle,
    setLineStyle,
  } from "./coordForms";
  import DomainFields from "./DomainFields.svelte";
  import FormulaText from "./FormulaText.svelte";
  import Group from "./Group.svelte";
  import NumberField from "./NumberField.svelte";
  import {
    FAMILY_FIELDS,
    FAMILY_TYPES,
    coefUsesPi,
    defaultFamily,
    formulaRhs,
    getCoef,
    isNamedOnly,
    markupSegs,
    setCoef,
    switchFamily,
    type FamilyType,
  } from "./formula";
  import type { SpecOf } from "./model";
  import { fill } from "./num";
  import PiecesEditor from "./PiecesEditor.svelte";
  import type { Problem } from "./problems";
  import ThroughPointsEditor from "./ThroughPointsEditor.svelte";

  let { spec = $bindable(), problem }: { spec: SpecOf<"coordinate">; problem: Problem | null } = $props();

  const T = hu.diagrams.coordinate;
  const familyItems = FAMILY_TYPES.map((t) => ({ value: t, label: T.families[t] }));
  const styleItems = LINE_STYLES.map((st) => ({ value: st, label: T.lineStyles[st] }));
  const has = (f: string) => problem?.fields.includes(f) ?? false;
  const rangeProblem = $derived(has("x") || has("y") ? (problem?.message ?? null) : null);

  type Preset = { label: string; min: number; max: number };
  const xPresets: Preset[] = [
    { label: T.presetSym5, min: -5, max: 5 },
    { label: T.presetSym10, min: -10, max: 10 },
    { label: T.presetTwoPi, min: 0, max: 2 * Math.PI },
  ];
  const yPresets: Preset[] = [
    { label: T.presetSym5, min: -5, max: 5 },
    { label: T.presetSym10, min: -10, max: 10 },
    { label: T.presetSym2, min: -2, max: 2 },
  ];

  const STARTERS: FamilyType[] = ["linear", "quadratic", "abs", "sqrt", "reciprocal", "exp"];

  function addFunction() {
    const fn: FunctionPlot = {
      name: nextFunctionName(spec.functions),
      family: defaultFamily(STARTERS[spec.functions.length] ?? "linear"),
      dashed: false,
      show_label: true,
    };
    setLineStyle(fn, nextLineStyle(spec.functions));
    spec.functions.push(fn);
  }

  const ownSteps = $derived(spec.x_step !== undefined || spec.y_step !== undefined);
  function setOwnSteps(on: boolean) {
    if (on) {
      spec.x_step = 1;
      spec.y_step = 1;
    } else {
      delete spec.x_step;
      delete spec.y_step;
    }
  }

  function setXTitle(v: string) {
    if (v.trim()) spec.x_title = v;
    else delete spec.x_title;
  }
  function setYTitle(v: string) {
    if (v.trim()) spec.y_title = v;
    else delete spec.y_title;
  }
  function setDomain(fn: FunctionPlot, on: boolean) {
    if (on) fn.domain = defaultDomain(spec);
    else delete fn.domain;
  }

  const objectsProblem = $derived(has("objects") ? (problem?.message ?? null) : null);

  function addPoint() {
    const used = new Set(spec.points.map((p) => p.label));
    const label = ["P", "Q", "R", "S", "T"].find((n) => !used.has(n)) ?? "";
    spec.points.push({ x: 1, y: 1, label, show_coords: true });
  }

  const coefLabel = (key: string) => (key === "base" ? T.base : key);
</script>

<Group legend={T.rangeGroup} problem={rangeProblem}>
  {#each [{ axis: "x", label: T.xRange, presets: xPresets }, { axis: "y", label: T.yRange, presets: yPresets }] as row (row.axis)}
    <div class="flex flex-col gap-2">
      <div class="grid grid-cols-[7rem_1fr_1fr] items-start gap-3">
        <span class="pt-8 text-base font-semibold text-ink">{row.label}</span>
        {#if row.axis === "x"}
          <NumberField label={T.min} bind:value={spec.x_min} pi invalid={has("x")} />
          <NumberField label={T.max} bind:value={spec.x_max} pi invalid={has("x")} />
        {:else}
          <NumberField label={T.min} bind:value={spec.y_min} pi invalid={has("y")} />
          <NumberField label={T.max} bind:value={spec.y_max} pi invalid={has("y")} />
        {/if}
      </div>
      <div class="flex flex-wrap items-center gap-2 pl-[7.75rem]">
        <span class="text-base text-ink-muted">{T.presets}</span>
        {#each row.presets as p (p.label)}
          <Button
            label={p.label}
            title={fill(T.presetFor, { axis: row.axis, range: p.label })}
            onclick={() => {
              if (row.axis === "x") {
                spec.x_min = p.min;
                spec.x_max = p.max;
              } else {
                spec.y_min = p.min;
                spec.y_max = p.max;
              }
            }}
          />
        {/each}
      </div>
    </div>
  {/each}
  <p class="text-base text-ink-muted">{T.piHint}</p>
</Group>

<Group legend={T.lookGroup}>
  <div class="flex flex-wrap gap-x-6 gap-y-2">
    <Checkbox label={T.grid} checked={spec.grid} onchange={(v) => (spec.grid = v)} />
    <Checkbox label={T.ticks} checked={spec.tick_labels} onchange={(v) => (spec.tick_labels = v)} />
  </div>
  <Checkbox label={T.keyPoints} checked={spec.auto_key_points} onchange={(v) => (spec.auto_key_points = v)} />
  <div class="grid grid-cols-2 gap-3">
    <TextField label={T.xTitle} placeholder={T.xTitlePlaceholder} bind:value={() => spec.x_title ?? "", setXTitle} />
    <TextField label={T.yTitle} placeholder={T.yTitlePlaceholder} bind:value={() => spec.y_title ?? "", setYTitle} />
  </div>
  <Checkbox label={T.ownSteps} checked={ownSteps} onchange={setOwnSteps} />
  {#if ownSteps}
    <div class="grid grid-cols-2 gap-3">
      <NumberField label={T.xStep} min={0} pi invalid={has("steps")} bind:value={() => spec.x_step ?? 1, (v) => (spec.x_step = v)} />
      <NumberField label={T.yStep} min={0} invalid={has("steps")} bind:value={() => spec.y_step ?? 1, (v) => (spec.y_step = v)} />
    </div>
  {/if}
</Group>

<Group legend={T.functionsGroup} wide problem={has("functions") ? (problem?.message ?? null) : null}>
  {#each spec.functions as fn, i (i)}
    {@const fields = FAMILY_FIELDS[fn.family.type]}
    <div class="flex flex-col gap-3 rounded-card border border-line bg-paper p-3">
      <div class="flex flex-wrap items-end gap-3">
        <TextField label={T.name} bind:value={fn.name} class="w-20" maxlength={3} />
        <div class="flex min-w-48 flex-1 flex-col gap-1">
          <label for="fam-{i}" class="text-base font-semibold text-ink">{T.family}</label>
          <Select
            id="fam-{i}"
            value={fn.family.type}
            items={familyItems}
            onchange={(t) => (fn.family = switchFamily(fn.family, t as FamilyType))}
          />
        </div>
        <Button
          variant="ghost"
          icon={Trash2}
          label={T.removeFunction}
          aria-label={fill(T.removeFunctionNamed, { name: fn.name || "y" })}
          onclick={() => spec.functions.splice(i, 1)}
        />
      </div>
      {#if fn.family.type === "piecewise"}
        <PiecesEditor
          pieces={fn.family.pieces}
          idPrefix="fn{i}"
          invalid={has(`fn${i}`)}
          onChange={(pieces) => (fn.family = { type: "piecewise", pieces })}
        />
      {:else if fn.family.type === "through_points"}
        <ThroughPointsEditor
          points={fn.family.points}
          smooth={fn.family.smooth}
          invalid={has(`fn${i}`)}
          onChange={(points, smooth) => (fn.family = { type: "through_points", points, smooth })}
        />
      {:else}
        <div class="flex flex-wrap items-baseline gap-x-4 gap-y-1">
          <span class="text-base text-ink-muted">{T.formula} <FormulaText segs={markupSegs(T.templates[fn.family.type])} plain /></span>
          <FormulaText segs={[{ text: `${fn.name || "y"}${fn.name ? "(x)" : ""} = `, kind: "normal" }, ...formulaRhs(fn.family)]} />
        </div>
        <div class="grid grid-cols-4 gap-3">
          {#each fields as key (key)}
            <NumberField
              label={coefLabel(key)}
              pi={coefUsesPi(fn.family.type, key)}
              invalid={key === "base" && has(`fn${i}`)}
              hint={key === "base" ? T.baseHint : undefined}
              compact
              bind:value={() => getCoef(fn.family, key), (v) => (fn.family = setCoef(fn.family, key, v))}
            />
          {/each}
        </div>
      {/if}
      {#if fn.family.type !== "piecewise"}
        <Checkbox label={T.restrictDomain} checked={fn.domain !== undefined} onchange={(on) => setDomain(fn, on)} />
        {#if fn.domain}
          <DomainFields domain={fn.domain} idPrefix="fn{i}-dom" invalid={has(`fn${i}`)} onChange={(d) => (fn.domain = d)} />
        {/if}
      {/if}
      <div class="flex flex-wrap items-end gap-x-6 gap-y-2">
        <div class="flex w-44 flex-col gap-1">
          <label for="fn{i}-line" class="text-base font-semibold text-ink">{T.lineStyle}</label>
          <Select id="fn{i}-line" value={lineStyleOf(fn)} items={styleItems} onchange={(v) => setLineStyle(fn, v as LineStyle)} />
        </div>
        <div class="pb-2"><Checkbox label={T.showLabel} checked={fn.show_label} onchange={(v) => (fn.show_label = v)} /></div>
        {#if isNamedOnly(fn.family)}<span class="pb-2 text-base text-ink-muted">{T.templates[fn.family.type]}</span>{/if}
      </div>
    </div>
  {/each}
  <div class="flex items-center gap-3">
    <Button icon={Plus} label={T.addFunction} disabled={spec.functions.length >= MAX_FUNCTIONS} onclick={addFunction} />
    {#if spec.functions.length >= MAX_FUNCTIONS}<span class="text-base text-ink-muted">{T.maxFunctions}</span>{/if}
  </div>
</Group>

<Group legend={T.pointsGroup} wide>
  {#if spec.points.length === 0}
    <p class="text-base text-ink-muted">{T.pointsEmpty}</p>
  {/if}
  {#each spec.points as p, i (i)}
    <div class="flex flex-wrap items-end gap-3">
      <TextField label={T.pointName} bind:value={p.label} class="w-20" maxlength={6} />
      <NumberField label={T.pointX} bind:value={p.x} class="w-28" />
      <NumberField label={T.pointY} bind:value={p.y} class="w-28" />
      <div class="pb-2"><Checkbox label={T.pointCoords} checked={p.show_coords} onchange={(v) => (p.show_coords = v)} /></div>
      <Button
        variant="ghost"
        icon={Trash2}
        label={T.removePoint}
        aria-label={fill(T.removePointNamed, { name: p.label || String(i + 1) })}
        onclick={() => spec.points.splice(i, 1)}
      />
    </div>
  {/each}
  <div><Button icon={Plus} label={T.addPoint} onclick={addPoint} /></div>
</Group>

<CoordObjectsForm bind:spec problem={objectsProblem} />
