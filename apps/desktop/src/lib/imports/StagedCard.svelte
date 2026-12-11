<!-- One problem split out of a Word file: include checkbox, label, points, editable statement, figures, warnings. -->
<script lang="ts">
  import CircleHelp from "@lucide/svelte/icons/circle-help";
  import CopyCheck from "@lucide/svelte/icons/copy-check";
  import TriangleAlert from "@lucide/svelte/icons/triangle-alert";
  import ListChecks from "@lucide/svelte/icons/list-checks";

  import FolderTree from "@lucide/svelte/icons/folder-tree";

  import Button from "../components/Button.svelte";
  import Checkbox from "../components/Checkbox.svelte";
  import TopicPicker from "../topics/TopicPicker.svelte";
  import { pathOf } from "../topics/tree";
  import type { TemakorFo } from "../bindings/TemakorFo";
  import type { TopicNode } from "../bindings/TopicNode";
  import type { TopicPathPreview } from "../bindings/TopicPathPreview";
  import Select from "../components/Select.svelte";
  import DocEditor from "../capture/DocEditor.svelte";
  import DocFigure from "../doc/DocFigure.svelte";
  import { parsePoints } from "../editor/sheet-logic";
  import { hu } from "../i18n/hu";
  import { stagedDuplicateText } from "../bank/dedup-logic";
  import { topicSegments, type StagedRow } from "./imports-logic";

  interface Props {
    row: StagedRow;
    onupdate: (patch: Partial<StagedRow>) => void;
    /** The NAT branch chosen for the import. */
    branch: TemakorFo;
    /** Where `row.topic_path` lands under `branch` (null while loading or without a path). */
    topicPreview: TopicPathPreview | null;
    /** The topic tree, for the picker. */
    topics: TopicNode[];
  }

  let { row, onupdate, branch, topicPreview, topics }: Props = $props();
  let picking = $state(false);
  const byHand = $derived(row.topic_ids?.length && row.topic_branch === branch ? row.topic_ids : null);
  const segments = $derived(
    byHand ? pathOf(topics, byHand[0]!).slice(1).map((name) => ({ name, isNew: false })) : topicSegments(topicPreview),
  );
  const t = hu.imports.staged;
  let pointsText = $state("");
  const ref = $derived(row.exam_ref);
  const paperItems = $derived(
    ref
      ? [
          ...(row.paper === null ? [{ value: "?", label: t.examPickOption }] : []),
          ...ref.candidates.map((c) => ({
            value: c.paper.id,
            label: c.listed ? c.paper.title : `${c.paper.title} ${t.examNotListed}`,
          })),
          { value: "", label: t.examNone },
        ]
      : [],
  );

  const dupeText = $derived(row.status === "saved" ? null : stagedDuplicateText(row.dupes));

  let focused = $state(false);

  $effect(() => {
    if (!focused) pointsText = row.points == null ? "" : String(row.points);
  });
</script>

<article class="rounded-card border border-line bg-paper p-3 {row.status === 'saved' ? 'opacity-70' : ''}" data-staged={row.key}>
  <header class="flex flex-wrap items-center gap-3">
    <Checkbox checked={row.include && row.status !== "saved"} disabled={row.status === "saved"} label={t.include(t.label(row.label))} hideLabel onchange={(v) => onupdate({ include: v })} />
    <label class="flex items-baseline gap-2 text-lg font-bold text-ink">
      <span class="sr-only">{hu.imports.staged.label(row.label)}</span>
      <input
        class="w-28 rounded-control border border-transparent bg-transparent px-1 text-lg font-bold text-ink hover:border-line focus:border-line-strong"
        aria-label={t.label(row.label)}
        value={row.label}
        onchange={(e) => onupdate({ label: e.currentTarget.value })}
      />
    </label>
    <label class="ml-auto flex items-center gap-2 text-base text-ink">
      {t.points}
      <input
        class="h-8 w-16 rounded-control border border-line-strong bg-paper px-2 text-center text-base tabular-nums"
        inputmode="numeric"
        bind:value={pointsText}
        onfocus={() => (focused = true)}
        onblur={() => {
          focused = false;
          onupdate({ points: parsePoints(pointsText) });
        }}
      />
      <span class="text-ink-muted">{t.pointsUnit}</span>
    </label>
    {#if row.status === "saved"}<span class="text-base font-semibold text-ok">{t.saved}</span>{/if}
    {#if row.status === "failed"}<span class="text-base text-danger">{t.failedOne}</span>{/if}
  </header>

  {#if ref}
    <div class="mt-2 flex flex-wrap items-center gap-x-3 gap-y-2 text-base text-ink">
      <span class="font-semibold">{t.examFrom}:</span>
      {#if ref.candidates.length === 0}
        <span class="text-ink-muted">{t.examUnknown(ref.code)}</span>
      {:else}
        <Select
          value={row.paper ?? "?"}
          items={paperItems}
          label={t.examPick}
          class="min-w-96"
          onchange={(v) => onupdate({ paper: v === "?" ? null : v })}
        />
        {#if row.paper}<span class="text-ink-muted">{t.examNumber(ref.number, ref.sub_part ?? null)}</span>{/if}
      {/if}
    </div>
    {#if row.paper === null && ref.candidates.length > 0}
      <p class="mt-1 flex items-start gap-2 rounded-control border border-line-strong bg-archive px-2.5 py-1 text-base text-ink">
        <CircleHelp size={15} class="mt-0.5 shrink-0" aria-hidden="true" /><span>{t.examAmbiguous}</span>
      </p>
    {/if}
  {/if}

  <div class="mt-2 flex flex-wrap items-center gap-x-2 gap-y-1 text-base text-ink">
    <FolderTree size={15} class="shrink-0 text-ink-muted" aria-hidden="true" />
    <span class="font-semibold">{t.topic}:</span>
    {#if segments.length === 0}
      <span class="text-ink-muted">{t.topicNone}</span>
    {:else}
      <span class="min-w-0">
        {#each segments as seg, i (i)}{#if i > 0}<span class="px-1 text-ink-muted" aria-hidden="true">›</span>{/if}<span>{seg.name}</span>{#if seg.isNew}<span class="ml-1 text-sm text-ink-muted" title={t.topicNewHint}>({t.topicNew})</span>{/if}{/each}
      </span>
    {/if}
    {#if byHand}<span class="text-sm text-ink-muted">({t.topicByHand})</span>{/if}
    {#if row.status !== "saved"}
      <span class="ml-auto flex gap-2">
        {#if byHand}<Button variant="ghost" label={t.topicReset} onclick={() => onupdate({ topic_ids: null, topic_branch: null })} />{/if}
        <Button variant="ghost" label={picking ? t.topicDone : t.topicChange} aria-expanded={picking} onclick={() => (picking = !picking)} />
      </span>
    {/if}
  </div>
  {#if picking}
    <div class="mt-2">
      <TopicPicker
        nodes={topics}
        {branch}
        value={byHand ? [byHand[0]!] : topicPreview?.node_id != null ? [topicPreview.node_id] : []}
        label={t.topicPickerLabel}
        onchange={(ids) => onupdate({ topic_ids: ids.slice(0, 1), topic_branch: branch })}
      />
    </div>
  {/if}

  {#if dupeText}
    <p class="mt-2 flex items-start gap-2 rounded-control border border-line-strong bg-archive px-2.5 py-1 text-base text-ink">
      <CopyCheck size={15} class="mt-0.5 shrink-0" aria-hidden="true" /><span>{dupeText}</span>
    </p>
  {/if}

  <div class="mt-2">
    <DocEditor
      doc={row.content_doc}
      figures={row.diagrams}
      label={t.label(row.label)}
      placeholder={t.emptyStatement}
      onchange={(d) => onupdate({ content_doc: d })}
    />
  </div>

  {#if row.diagrams.length}
    <div class="mt-2 flex flex-wrap items-center gap-3">
      <span class="text-sm text-ink-muted">{t.figures(row.diagrams.length)}</span>
      {#each row.diagrams as f (f.id)}<DocFigure figure={f} variant="card" />{/each}
    </div>
  {/if}
  {#if row.solution_doc}<p class="mt-1 text-sm text-ink-muted">{t.solution}</p>{/if}
  {#if row.review_hu.length}
    <ul class="mt-2 flex flex-col gap-1">
      {#each row.review_hu as n, i (i)}
        <li class="flex items-start gap-2 text-base text-ink-muted">
          <ListChecks size={15} class="mt-1 shrink-0" aria-hidden="true" /><span><strong class="font-semibold">{t.review}:</strong> {n}</span>
        </li>
      {/each}
    </ul>
  {/if}
  {#if row.warnings_hu.length}
    <ul class="mt-2 flex flex-col gap-1">
      {#each row.warnings_hu as w, i (i)}
        <li class="flex items-start gap-2 rounded-control border border-warn-line bg-warn-bg px-2.5 py-1 text-base text-warn-ink">
          <TriangleAlert size={15} class="mt-0.5 shrink-0" aria-hidden="true" /><span><strong class="font-semibold">{t.warnings}:</strong> {w}</span>
        </li>
      {/each}
    </ul>
  {/if}
</article>
