<!--
  In-place expansion of a bank card (SPEC §5.2): full statement with full-size figures, source + reference,
  chapter, tags and the stored Modellmegoldás. No modal; a 1 px divider separates it from the card header.
-->
<script lang="ts">
  import BookOpenCheck from "@lucide/svelte/icons/book-open-check";
  import ChevronUp from "@lucide/svelte/icons/chevron-up";
  import RotateCcw from "@lucide/svelte/icons/rotate-ccw";
  import Split from "@lucide/svelte/icons/split";
  import FolderTree from "@lucide/svelte/icons/folder-tree";
  import Tag from "@lucide/svelte/icons/tag";
  import { slide } from "svelte/transition";

  import Button from "../components/Button.svelte";
  import DocView from "../doc/DocView.svelte";
  import GuideTable from "../erettsegi/GuideTable.svelte";
  import { hu } from "../i18n/hu";
  import { api } from "../api/commands";
  import type { MergedVariant } from "../bindings/MergedVariant";
  import { errorText } from "../errors";
  import { ui } from "../state/ui.svelte";
  import { pathLabel } from "../topics/tree";
  import TopicPicker from "../topics/TopicPicker.svelte";
  import { examDate, sourceLine } from "./format";
  import { bank } from "./store.svelte";

  interface Props {
    id: number;
  }

  let { id }: Props = $props();

  const p = $derived(bank.details.get(id));
  const failed = $derived(bank.detailErrors.has(id));
  const source = $derived(p?.source_id ? bank.sources.find((s) => s.id === p.source_id) : undefined);
  const solutionOpen = $derived(bank.solutionOpen.has(id));
  const isExam = $derived(p?.source?.kind === "erettsegi");
  const examLine = $derived.by(() => {
    const s = p?.source;
    if (!p || !s || s.kind !== "erettsegi") return null;
    const parts = [examDate(s), s.exam_level ? hu.bank.exam.levels[s.exam_level] : null];
    if (p.exam_part) parts.push(hu.bank.exam.partDivider(p.exam_part));
    if (p.exam_number != null) parts.push(hu.bank.exam.taskNumber(p.exam_number));
    return parts.filter(Boolean).join(", ");
  });

  // Összevont változatok (ADR-024 §5)
  let variants: MergedVariant[] = $state([]);
  let splitting = $state(false);

  async function loadVariants(): Promise<void> {
    try {
      variants = await api.mergedVariants(id);
    } catch {
      variants = [];
    }
  }

  $effect(() => {
    if (p) void loadVariants();
  });

  async function split(mergedId: number): Promise<void> {
    splitting = true;
    try {
      await api.splitMerge(mergedId);
      ui.toast("ok", hu.dedup.splitDone);
      await loadVariants();
      await bank.problemsChanged();
    } catch (e) {
      ui.toast("error", errorText(e));
    } finally {
      splitting = false;
    }
  }

  // Témakörök (ADR-025)
  let editingTopics = $state(false);
  let picked: number[] = $state([]);
  let savingTopics = $state(false);

  function startTopics(): void {
    picked = (p?.topics ?? []).map((r) => r.id);
    editingTopics = true;
    if (!bank.topicsLoaded) void bank.loadTopics();
  }

  async function saveTopics(): Promise<void> {
    if (picked.length === 0) return;
    savingTopics = true;
    try {
      await api.setProblemTopics(id, picked);
      bank.patchProblem(await api.getProblem(id));
      void bank.loadTopics();
      editingTopics = false;
      ui.toast("ok", hu.topics.problem.saved);
    } catch (e) {
      ui.toast("error", errorText(e));
    } finally {
      savingTopics = false;
    }
  }

  function toggleSolution() {
    if (solutionOpen) bank.solutionOpen.delete(id);
    else bank.solutionOpen.add(id);
  }

  function filterTag(tag: string) {
    bank.setFilters({ ...bank.filters, tag });
  }
</script>

<div class="mt-3 border-t border-line pt-3" transition:slide={{ duration: 120 }}>
  {#if p}
    <DocView doc={p.content_doc} figures={p.diagrams} variant="paper" />

    <dl class="mt-4 grid grid-cols-[max-content_1fr] gap-x-5 gap-y-1.5 text-base">
      <dt class="text-ink-muted">{hu.bank.details.source}</dt>
      <dd class="text-ink">
        {#if examLine}
          {examLine}
        {:else}
          {source?.title ?? p.source?.short_label ?? hu.bank.card.noSource}{#if p.source_ref}<span class="mx-1.5 text-ink-muted">•</span>{p.source_ref}{/if}
        {/if}
        {#if isExam && source?.authors}<span class="block text-sm text-ink-muted">{source.authors}</span>{/if}
      </dd>
      {#if p.chapter_hint}
        <dt class="text-ink-muted">{hu.bank.details.chapter}</dt>
        <dd>{p.chapter_hint}</dd>
      {/if}
      <dt class="text-ink-muted">{hu.topics.problem.heading}</dt>
      <dd>
        {#if p.topics?.length}
          <ul class="flex flex-col gap-0.5">
            {#each p.topics as r, i (r.id)}
              <li>{pathLabel(r.path)}{#if i === 0 && p.topics.length > 1}<span class="ml-2 text-sm text-ink-muted">({hu.topics.problem.primary})</span>{/if}</li>
            {/each}
          </ul>
        {:else if p.temakor_al}
          {hu.bank.branchShort[p.temakor_fo]} • {p.temakor_al}
        {:else}
          <span class="text-ink-muted">{hu.topics.problem.none}</span>
        {/if}
        {#if !editingTopics && p.topics?.length}
          <div class="mt-1"><Button variant="ghost" icon={FolderTree} label={hu.topics.problem.change} onclick={startTopics} /></div>
        {/if}
        {#if editingTopics}
          <div class="mt-2 flex max-w-xl flex-col gap-2" transition:slide={{ duration: 120 }}>
            <p class="text-sm text-ink-muted">{hu.topics.problem.pickerIntro}</p>
            <TopicPicker nodes={bank.topics} branch={p.temakor_fo} multi value={picked} onchange={(v) => (picked = v)} label={hu.topics.problem.pickerHeading} />
            <div class="flex items-center gap-2">
              <Button variant="primary" label={hu.topics.problem.save} disabled={savingTopics || picked.length === 0} onclick={saveTopics} />
              <Button variant="ghost" label={hu.actions.cancel} onclick={() => (editingTopics = false)} />
              <span class="text-sm text-ink-muted">{picked.length === 0 ? hu.topics.problem.needOne : hu.topics.problem.selectedCount(picked.length)}</span>
            </div>
          </div>
        {/if}
      </dd>
      <dt class="text-ink-muted">{hu.bank.details.type}</dt>
      <dd>{hu.bank.tipus[p.tipus]}</dd>
      {#if p.official_points != null || p.ajanlott_pontszam != null}
        <dt class="text-ink-muted">{p.official_points != null ? hu.bank.details.officialPoints : hu.bank.details.points}</dt>
        <dd>{hu.bank.card.points(p.official_points ?? p.ajanlott_pontszam ?? 0)}</dd>
      {/if}
      {#if p.cimkek.length}
        <dt class="self-center text-ink-muted">{hu.bank.details.tags}</dt>
        <dd class="flex flex-wrap gap-1.5">
          {#each p.cimkek as tag (tag)}
            <Button variant="ghost" icon={Tag} label={tag} title={hu.bank.details.tagTitle(tag)} onclick={() => filterTag(tag)} />
          {/each}
        </dd>
      {/if}
    </dl>

    <div class="mt-3">
      {#if p.scoring_guide}
        <Button
          variant="secondary"
          icon={solutionOpen ? ChevronUp : BookOpenCheck}
          label={solutionOpen ? hu.bank.details.hideSolution : hu.bank.details.showSolution}
          aria-expanded={solutionOpen}
          onclick={toggleSolution}
        />
        {#if solutionOpen}
          <section class="mt-3 border-l-2 border-primary pl-4" transition:slide={{ duration: 120 }} aria-label={hu.erettsegi.officialHeading}>
            <h4 class="mb-2 text-sm font-bold tracking-caps text-primary uppercase">{hu.erettsegi.officialHeading}</h4>
            <GuideTable guide={p.scoring_guide} figures={p.diagrams} variant="paper" />
          </section>
        {/if}
      {:else if p.solution_doc}
        <Button
          variant="secondary"
          icon={solutionOpen ? ChevronUp : BookOpenCheck}
          label={solutionOpen ? hu.bank.details.hideSolution : hu.bank.details.showSolution}
          aria-expanded={solutionOpen}
          onclick={toggleSolution}
        />
        {#if solutionOpen}
          <section class="mt-3 border-l-2 border-primary pl-4" transition:slide={{ duration: 120 }} aria-label={hu.bank.details.solutionHeading}>
            <h4 class="mb-1 text-sm font-bold tracking-caps text-primary uppercase">{hu.bank.details.solutionHeading}</h4>
            <DocView doc={p.solution_doc} figures={p.diagrams} variant="paper" normalizeSolution />
          </section>
        {/if}
      {:else}
        <p class="text-base text-ink-muted">{hu.bank.details.noSolution}</p>
      {/if}
    </div>
    {#if variants.length}
      <section class="mt-4 border-t border-line pt-3" aria-label={hu.dedup.variantsHeading}>
        <h4 class="mb-2 text-sm font-bold tracking-caps text-ink-muted uppercase">{hu.dedup.variantsHeading}</h4>
        <ul class="flex flex-col gap-3">
          {#each variants as v (v.card.id)}
            <li class="flex items-start gap-3">
              <div class="min-w-0 flex-1">
                <p class="text-base text-ink">
                  <span class="font-semibold">#{v.card.id}</span><span class="mx-1.5 text-ink-muted">•</span>{sourceLine(v.card)}{#if v.subset_part}<span class="mx-1.5 text-ink-muted">•</span>{hu.dedup.variantSubset(v.subset_part)}{/if}
                </p>
                <DocView doc={v.card.content_doc} clamp={2} hideFigures />
              </div>
              <Button variant="secondary" icon={Split} label={hu.dedup.split} title={hu.dedup.splitTitle} disabled={splitting} onclick={() => split(v.card.id)} />
            </li>
          {/each}
        </ul>
      </section>
    {/if}
  {:else if failed}
    <div class="flex items-center gap-3 text-base text-ink">
      <span>{hu.bank.details.failed}</span>
      <Button variant="secondary" icon={RotateCcw} label={hu.bank.states.errorRetry} onclick={() => { bank.expanded.delete(id); bank.toggleExpanded(id); }} />
    </div>
  {:else}
    <div class="flex flex-col gap-2" role="status" aria-label={hu.bank.details.loading}>
      <span class="h-4 w-[90%] rounded-control bg-desk"></span>
      <span class="h-4 w-[70%] rounded-control bg-desk"></span>
      <span class="h-4 w-[40%] rounded-control bg-desk"></span>
    </div>
  {/if}
</div>
