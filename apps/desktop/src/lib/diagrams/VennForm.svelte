<!-- Builder D: Venn diagrams. Shading is toggled by clicking the preview or with the region checklist here. -->
<script lang="ts">
  import Eraser from "@lucide/svelte/icons/eraser";
  import SquaresExclude from "@lucide/svelte/icons/squares-exclude";
  import SquaresIntersect from "@lucide/svelte/icons/squares-intersect";
  import SquaresSubtract from "@lucide/svelte/icons/squares-subtract";
  import SquaresUnite from "@lucide/svelte/icons/squares-unite";
  import Square from "@lucide/svelte/icons/square";

  import Button from "../components/Button.svelte";
  import Checkbox from "../components/Checkbox.svelte";
  import SegmentedControl from "../components/SegmentedControl.svelte";
  import TextField from "../components/TextField.svelte";
  import type { VennLayout } from "../bindings/VennLayout";
  import { hu } from "../i18n/hu";
  import Group from "./Group.svelte";
  import {
    VENN_PRESETS,
    presetRegions,
    pruneRegions,
    regionIds,
    switchVennLayout,
    toggleRegion,
    type SpecOf,
    type VennLayoutStash,
    type VennPreset,
  } from "./model";
  import { presetLabel, regionName } from "./names";
  import { fill } from "./num";
  import type { Problem } from "./problems";

  let { spec = $bindable(), problem }: { spec: SpecOf<"venn">; problem: Problem | null } = $props();

  const T = hu.diagrams.venn;
  const layout = $derived(spec.layout ?? "standard");
  const ids = $derived(regionIds(spec.set_count, spec.universe, layout));
  const presets = $derived(VENN_PRESETS.filter((p) => p.sets === spec.set_count));

  const ICONS = {
    intersect: SquaresIntersect,
    union: SquaresUnite,
    minus: SquaresSubtract,
    sym: SquaresExclude,
    complement: Square,
  };
  function iconFor(p: VennPreset) {
    if (p.id.startsWith("complement")) return ICONS.complement;
    if (p.id.startsWith("union")) return ICONS.union;
    if (p.id === "symDiff") return ICONS.sym;
    if (p.id.includes("Minus") || p.id === "abNotC" || p.id === "onlyA3") return ICONS.minus;
    return ICONS.intersect;
  }

  function setCount(n: "2" | "3") {
    spec.set_count = Number(n);
    while (spec.set_labels.length < 3) spec.set_labels.push(["A", "B", "C"][spec.set_labels.length] ?? "");
    spec.shaded = pruneRegions(spec.shaded, spec.set_count, spec.universe, layout);
  }

  function setUniverse(on: boolean) {
    spec.universe = on;
    spec.shaded = pruneRegions(spec.shaded, spec.set_count, on, layout);
  }

  function applyPreset(p: VennPreset) {
    if (p.needsUniverse) spec.universe = true;
    spec.shaded = pruneRegions(presetRegions(p, spec.set_count), spec.set_count, spec.universe, layout);
  }

  // What the last layout switch pruned (not saved with the figure): switching straight back restores it.
  let layoutStash: VennLayoutStash | null = null;

  function setLayout(v: VennLayout) {
    const r = switchVennLayout(spec.shaded, spec.set_count, spec.universe, layout, v, layoutStash);
    layoutStash = r.stash;
    if (v === "standard") delete spec.layout;
    else spec.layout = v;
    spec.shaded = r.shaded;
  }

  function setBoxed(on: boolean) {
    if (on) spec.boxed_names = true;
    else delete spec.boxed_names;
  }

  function setText(id: string, v: string) {
    const next = { ...spec.region_texts };
    if (v) next[id] = v;
    else delete next[id];
    spec.region_texts = next;
  }
</script>

<Group legend={T.countGroup} problem={problem?.message ?? null}>
  <SegmentedControl
    label={T.countGroup}
    options={[
      { value: "2", label: T.two },
      { value: "3", label: T.three },
    ]}
    value={String(spec.set_count) as "2" | "3"}
    onchange={setCount}
    fill
  />
</Group>

<Group legend={T.layoutGroup} hint={layout === "nested" ? T.layoutNestedHint : layout === "disjoint" ? T.layoutDisjointHint : undefined}>
  <SegmentedControl
    label={T.layoutGroup}
    options={[
      { value: "standard", label: T.layoutStandard },
      { value: "nested", label: T.layoutNested },
      { value: "disjoint", label: T.layoutDisjoint },
    ]}
    value={layout}
    onchange={setLayout}
    fill
  />
</Group>

<Group legend={T.namesGroup}>
  <div class="grid grid-cols-3 gap-3">
    {#each Array.from({ length: spec.set_count }, (_, i) => i) as i (i)}
      <TextField label={fill(T.setName, { n: i + 1 })} bind:value={() => spec.set_labels[i] ?? "", (v) => (spec.set_labels[i] = v)} maxlength={6} />
    {/each}
  </div>
  <div class="flex flex-wrap items-end gap-4">
    <div class="pb-2"><Checkbox label={T.universe} checked={spec.universe} onchange={setUniverse} /></div>
    {#if spec.universe}
      <TextField label={T.universeName} bind:value={spec.universe_label} maxlength={6} class="w-40" />
      <div class="flex items-center gap-2 pb-0.5">
        <span class="text-base text-ink-muted">{T.universeQuick}</span>
        <Button label="H" disabled={spec.universe_label === "H"} onclick={() => (spec.universe_label = "H")} />
        <Button label="U" disabled={spec.universe_label === "U"} onclick={() => (spec.universe_label = "U")} />
      </div>
    {/if}
  </div>
  <Checkbox label={T.boxedNames} checked={spec.boxed_names ?? false} onchange={setBoxed} />
</Group>

<Group legend={T.shadeGroup} hint={T.shadeHint} wide>
  <div class="flex flex-wrap items-center gap-2">
    <span class="text-base text-ink-muted">{T.presets}</span>
    {#each presets as p (p.id)}
      {@const label = presetLabel(p, spec.set_labels)}
      <Button icon={iconFor(p)} {label} title={fill(T.presetTitle, { label })} onclick={() => applyPreset(p)} />
    {/each}
    <Button variant="ghost" icon={Eraser} label={T.clear} disabled={spec.shaded.length === 0} onclick={() => (spec.shaded = [])} />
  </div>
  <div class="grid grid-cols-1 gap-x-6 gap-y-2 wide:grid-cols-2">
    {#each ids as id (id)}
      <Checkbox
        label={regionName(id, spec.set_labels, spec.set_count)}
        checked={spec.shaded.includes(id)}
        onchange={() => (spec.shaded = toggleRegion(spec.shaded, id, spec.set_count))}
      />
    {/each}
  </div>
</Group>

<Group legend={T.textsGroup} hint={T.textsHint} wide>
  <div class="grid grid-cols-2 gap-3">
    {#each ids as id (id)}
      <TextField
        label={fill(T.regionText, { name: regionName(id, spec.set_labels, spec.set_count) })}
        bind:value={() => spec.region_texts[id] ?? "", (v) => setText(id, v)}
        maxlength={24}
      />
    {/each}
  </div>
</Group>
