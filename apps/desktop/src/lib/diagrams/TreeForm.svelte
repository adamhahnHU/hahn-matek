<!--
  Builder I: probability trees. Standalone form with a stable `{ spec, problem, onChange }` API. The tree is edited
  as an outline (one row per branch); "Szint hozzáadása" repeats the first level under every end, which is all a
  repeated experiment needs. Presets live in the gallery.
-->
<script lang="ts">
  import Plus from "@lucide/svelte/icons/plus";
  import Trash2 from "@lucide/svelte/icons/trash-2";

  import type { TreeOrientation } from "../bindings/TreeOrientation";
  import Button from "../components/Button.svelte";
  import Checkbox from "../components/Checkbox.svelte";
  import SegmentedControl from "../components/SegmentedControl.svelte";
  import { hu } from "../i18n/hu";
  import Group from "./Group.svelte";
  import { fill, formatHu } from "./num";
  import type { Problem } from "./problems";
  import {
    MAX_BRANCHES,
    MAX_LABEL,
    MAX_LEVELS,
    MAX_PROB,
    addBranch,
    addLevel,
    canAddBranch,
    canAddLevel,
    leafCount,
    levelCount,
    pathName,
    removeLevel,
    removeNode,
    rows,
    setField,
    unbalanced,
    type TreePath,
    type TreeSpecT,
  } from "./treeForms";

  interface Props {
    spec: TreeSpecT;
    problem: Problem | null;
    onChange: (next: TreeSpecT) => void;
  }

  let { spec, problem, onChange }: Props = $props();
  const T = hu.diagrams.tree;
  const uid = $props.id();
  const has = (f: string) => problem?.fields.includes(f) ?? false;

  /** Left margin per level (static class names for Tailwind). */
  const INDENT = ["ml-0", "ml-6", "ml-12", "ml-[4.5rem]"];

  const snapshot = () => $state.snapshot(spec) as TreeSpecT;
  function patch(change: (s: TreeSpecT) => void) {
    const next = snapshot();
    change(next);
    onChange(next);
  }

  const list = $derived(rows(spec));
  const levels = $derived(levelCount(spec.branches));
  const full = $derived(leafCount(spec.branches) >= 64 || levels >= MAX_LEVELS);
  const sums = $derived(unbalanced(spec));
  const id = (path: TreePath) => path.join("-");
  const inputClass =
    "h-9 w-full rounded-control border border-line-strong bg-paper px-2.5 text-base text-ink hover:border-ink-muted";
</script>

<Group legend={T.levelsGroup} hint={T.levelsHint}>
  <p class="text-base text-ink">{fill(T.levels, { n: levels })}</p>
  <div class="flex flex-wrap items-center gap-2">
    <Button icon={Plus} label={T.addLevel} disabled={!canAddLevel(spec)} onclick={() => onChange(addLevel(snapshot()))} />
    <Button
      variant="ghost"
      icon={Trash2}
      label={T.removeLevel}
      disabled={levels <= 1}
      onclick={() => onChange(removeLevel(snapshot()))}
    />
    {#if full}<span class="text-base text-ink-muted">{T.maxLevels}</span>{/if}
  </div>
</Group>

<Group legend={T.lookGroup}>
  <SegmentedControl
    label={T.orientation}
    options={(["left_to_right", "top_down"] as const).map((v) => ({ value: v, label: T.orientations[v] }))}
    value={spec.orientation ?? "left_to_right"}
    onchange={(v: TreeOrientation) => patch((s) => (s.orientation = v))}
  />
  <div class="flex flex-col gap-1">
    <label for="root-{uid}" class="text-base font-semibold text-ink">{T.rootLabel}</label>
    <input
      id="root-{uid}"
      value={spec.root ?? ""}
      maxlength={MAX_LABEL}
      oninput={(e) => {
        const v = e.currentTarget.value;
        patch((s) => (s.root = v));
      }}
      class="max-w-60 {inputClass}"
    />
  </div>
  <Checkbox label={T.showOutcomes} checked={!!spec.show_outcomes} onchange={(on) => patch((s) => (s.show_outcomes = on))} />
  <Checkbox label={T.showProduct} checked={!!spec.show_product} onchange={(on) => patch((s) => (s.show_product = on))} />
  {#if spec.show_product}<p class="text-sm text-ink-muted">{T.showProductHint}</p>{/if}
</Group>

<Group legend={T.branchesGroup} hint={T.branchesHint} problem={has("data") ? (problem?.message ?? null) : null} wide>
  {#if list.length > 0}
    <div class="flex items-end gap-2 text-base font-semibold text-ink" aria-hidden="true">
      <span class="w-12"></span>
      <span class="w-40">{T.outcomeHeader}</span>
      <span class="w-32">{T.probHeader}</span>
      {#if spec.show_product}<span class="w-40">{T.resultHeader}</span>{/if}
    </div>
  {/if}
  {#each list as row (id(row.path))}
    <div class="flex flex-wrap items-center gap-2 {INDENT[row.depth - 1] ?? ''}">
      <span class="w-12 text-base text-ink-muted tabular-nums" aria-hidden="true">{pathName(row.path)}</span>
      <label class="sr-only" for="n-{uid}-{id(row.path)}">{fill(T.nodeName, { path: pathName(row.path) })}</label>
      <input
        id="n-{uid}-{id(row.path)}"
        value={row.node.label}
        maxlength={MAX_LABEL}
        oninput={(e) => onChange(setField(snapshot(), row.path, "label", e.currentTarget.value))}
        class="w-40 {inputClass}"
      />
      <label class="sr-only" for="p-{uid}-{id(row.path)}">{fill(T.nodeProb, { path: pathName(row.path) })}</label>
      <input
        id="p-{uid}-{id(row.path)}"
        value={row.node.prob}
        maxlength={MAX_PROB}
        oninput={(e) => onChange(setField(snapshot(), row.path, "prob", e.currentTarget.value))}
        class="w-32 {inputClass}"
      />
      {#if spec.show_product && !row.node.children?.length}
        <label class="sr-only" for="r-{uid}-{id(row.path)}">{fill(T.nodeResult, { path: pathName(row.path) })}</label>
        <input
          id="r-{uid}-{id(row.path)}"
          value={row.node.result ?? ""}
          placeholder={T.resultPlaceholder}
          maxlength={MAX_LABEL}
          oninput={(e) => onChange(setField(snapshot(), row.path, "result", e.currentTarget.value))}
          class="w-40 {inputClass}"
        />
      {:else if spec.show_product}
        <span class="w-40" aria-hidden="true"></span>
      {/if}
      <Button
        variant="ghost"
        icon={Plus}
        label={T.addBranch}
        aria-label={fill(T.addBranchTo, { path: pathName(row.path) })}
        disabled={!canAddBranch(spec, row.path)}
        onclick={() => onChange(addBranch(snapshot(), row.path))}
      />
      <Button
        variant="ghost"
        icon={Trash2}
        label={T.removeNode}
        aria-label={fill(T.removeNodeNamed, { path: pathName(row.path) })}
        disabled={list.filter((r) => r.depth === 1).length <= 1 && row.depth === 1}
        onclick={() => onChange(removeNode(snapshot(), row.path))}
      />
    </div>
  {/each}
  {#if sums.length > 0}
    <ul class="flex flex-col gap-1 text-base text-ink-muted" aria-live="polite">
      {#each sums as u (id(u.path))}
        <li>
          {u.path.length
            ? fill(T.sumUnder, { path: pathName(u.path), sum: formatHu(u.sum) })
            : fill(T.sumStart, { sum: formatHu(u.sum) })}
        </li>
      {/each}
    </ul>
  {/if}
  <div class="flex flex-wrap items-center gap-2">
    <Button
      icon={Plus}
      label={T.addFirstBranch}
      disabled={!canAddBranch(spec, [])}
      onclick={() => onChange(addBranch(snapshot(), []))}
    />
    {#if spec.branches.length >= MAX_BRANCHES}<span class="text-base text-ink-muted">{T.maxBranches}</span>{/if}
  </div>
</Group>
