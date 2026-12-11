<!--
  Duplikátumok (ADR-024 §5): one suspected pair at a time, side by side — the fuller version on the left (it stays),
  the other on the right. Three actions: Összevonás (a teljesebb marad) · Mindkettő marad · Nem ugyanaz.
-->
<script lang="ts">
  import Ban from "@lucide/svelte/icons/ban";
  import Combine from "@lucide/svelte/icons/combine";
  import LoaderCircle from "@lucide/svelte/icons/loader-circle";
  import SkipForward from "@lucide/svelte/icons/skip-forward";

  import { api } from "../api/commands";
  import type { DuplicatePair } from "../bindings/DuplicatePair";
  import type { MergePreview } from "../bindings/MergePreview";
  import type { Problem } from "../bindings/Problem";
  import Button from "../components/Button.svelte";
  import Checkbox from "../components/Checkbox.svelte";
  import DocView from "../doc/DocView.svelte";
  import Modal from "../editor/ui/Modal.svelte";
  import { errorText } from "../errors";
  import { hu } from "../i18n/hu";
  import { ui } from "../state/ui.svelte";
  import { ALL_CARRY, type Carry, carriesAnything, mergeRequest, openPairs, solutionLabel } from "./dedup-logic";
  import { sourceLine } from "./format";
  import { bank } from "./store.svelte";

  const t = hu.dedup;

  let pairs: DuplicatePair[] = $state([]);
  let gone = $state(new Set<number>());
  let index = $state(0);
  let loading = $state(false);
  let busy = $state(false);
  let error: string | null = $state(null);
  let preview: MergePreview | null = $state(null);
  let keep: Problem | null = $state(null);
  let other: Problem | null = $state(null);
  let carry: Carry = $state({ ...ALL_CARRY });
  let changed = false;

  const queue = $derived(openPairs(pairs, gone));
  const current = $derived(queue[index] ?? null);

  $effect(() => {
    if (ui.dedupOpen) void start();
  });

  $effect(() => {
    const c = current;
    if (c) void loadPair(c);
  });

  async function start(): Promise<void> {
    loading = true;
    error = null;
    gone = new Set();
    index = 0;
    changed = false;
    try {
      pairs = await api.findAllDuplicates();
    } catch (e) {
      error = errorText(e);
      pairs = [];
    } finally {
      loading = false;
    }
  }

  async function loadPair(c: DuplicatePair): Promise<void> {
    preview = null;
    keep = other = null;
    carry = { ...ALL_CARRY };
    try {
      const pv = await api.mergePreview(c.keep_id, c.other_id);
      const [a, b] = await Promise.all([api.getProblem(pv.keep_id), api.getProblem(pv.other_id)]);
      if (current !== c) return;
      preview = pv;
      keep = a;
      other = b;
    } catch (e) {
      error = errorText(e);
    }
  }

  async function act(kind: "merge" | "both" | "dismiss"): Promise<void> {
    const c = current;
    if (!c || busy) return;
    busy = true;
    error = null;
    try {
      if (kind === "merge" && preview) {
        await api.mergeProblems(mergeRequest(preview, carry));
        gone = new Set([...gone, preview.other_id]);
        changed = true;
        ui.toast("ok", t.merged(preview.keep_id));
      } else {
        if (kind === "dismiss") await api.dismissDuplicate(c.keep_id, c.other_id);
        index += 1;
      }
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = false;
    }
  }

  function close(): void {
    ui.dedupOpen = false;
    if (changed) void bank.problemsChanged();
  }
</script>

{#snippet version(p: Problem, heading: string, primary: boolean)}
  <section class="flex min-w-0 flex-col gap-2 rounded-card border p-4 {primary ? 'border-primary' : 'border-line'}" aria-label={heading}>
    <h3 class="text-sm font-bold tracking-caps uppercase {primary ? 'text-primary' : 'text-ink-muted'}">{heading}</h3>
    <p class="text-base text-ink">
      <span class="font-semibold">{t.problemNo(p.id)}</span>
      <span class="mx-1.5 text-ink-muted">•</span>{sourceLine(p)}
    </p>
    <div class="min-h-0 overflow-auto"><DocView doc={p.content_doc} figures={p.diagrams} variant="paper" /></div>
    <dl class="mt-auto grid grid-cols-[max-content_1fr] gap-x-4 gap-y-1 text-base">
      <dt class="text-ink-muted">{t.solutionLabel}</dt>
      <dd>{solutionLabel(p)}</dd>
      {#if p.official_points != null || p.ajanlott_pontszam != null}
        <dt class="text-ink-muted">{hu.bank.details.points}</dt>
        <dd>{hu.bank.card.points(p.official_points ?? p.ajanlott_pontszam ?? 0)}</dd>
      {/if}
      {#if p.diagrams.length}
        <dt class="text-ink-muted">{t.figuresLabel}</dt>
        <dd>{p.diagrams.length}</dd>
      {/if}
      {#if p.cimkek.length}
        <dt class="text-ink-muted">{t.tagsLabel}</dt>
        <dd>{p.cimkek.join(", ")}</dd>
      {/if}
    </dl>
  </section>
{/snippet}

<Modal open={ui.dedupOpen} title={t.title} description={t.description} width="1180px" onclose={close}>
  <div class="flex min-h-[30rem] flex-col gap-4 px-5 py-4">
    {#if error}
      <p class="rounded-control border border-line-strong bg-archive px-3 py-2 text-base text-ink" role="alert">{error}</p>
    {/if}
    {#if loading}
      <p class="flex items-center gap-2 text-base text-ink-muted" role="status">
        <LoaderCircle size={18} class="animate-spin" aria-hidden="true" />{t.searching}
      </p>
    {:else if !current}
      <p class="text-base text-ink" role="status">{pairs.length ? t.done : t.none}</p>
    {:else}
      <div class="flex flex-wrap items-baseline gap-x-4 gap-y-1">
        <span class="text-base font-semibold text-ink">{t.progress(index + 1, queue.length)}</span>
        <span class="text-base text-ink">{current.signals.map((s) => t.signals[s]).join(" · ")}</span>
        {#if !current.signals.includes("content_hash") && current.similarity > 0}
          <span class="text-base text-ink-muted">{t.similarity(current.similarity)}</span>
        {/if}
      </div>
      {#if current.automatic}<p class="text-base text-ink">{t.automatic}</p>{/if}

      {#if keep && other && preview}
        <div class="grid grid-cols-2 gap-4">
          {@render version(keep, t.keepHeading, true)}
          {@render version(other, t.otherHeading, false)}
        </div>
        <p class="text-base text-ink">{t.reasons[preview.reason]}</p>
        <fieldset class="flex flex-col gap-2">
          {#if carriesAnything(preview)}
            <legend class="mb-1 text-base font-semibold text-ink">{t.carryHeading}</legend>
            {#if preview.tags.length}
              <Checkbox checked={carry.tags} label={t.carryTags(preview.tags.join(", "))} onchange={(v) => (carry.tags = v)} />
            {/if}
            {#if preview.chapter_hint}
              <Checkbox checked={carry.chapter} label={t.carryChapter(preview.chapter_hint)} onchange={(v) => (carry.chapter = v)} />
            {/if}
            {#if preview.figures}
              <Checkbox checked={carry.figures} label={t.carryFigures(preview.figures)} onchange={(v) => (carry.figures = v)} />
            {/if}
          {:else}
            <legend class="text-base text-ink-muted">{t.carryNothing}</legend>
          {/if}
        </fieldset>
      {:else}
        <div class="grid grid-cols-2 gap-4" role="status" aria-label={t.searching}>
          <span class="h-48 rounded-card bg-desk"></span>
          <span class="h-48 rounded-card bg-desk"></span>
        </div>
      {/if}
    {/if}
  </div>

  {#snippet footer()}
    {#if current}
      <Button variant="ghost" icon={Ban} label={t.notSame} title={t.notSameTitle} disabled={busy} onclick={() => act("dismiss")} />
      <Button variant="secondary" icon={SkipForward} label={t.keepBoth} disabled={busy} onclick={() => act("both")} />
      <Button variant="primary" icon={Combine} label={t.merge} disabled={busy || !preview} onclick={() => act("merge")} />
    {:else}
      <Button variant="secondary" label={t.close} onclick={close} />
    {/if}
  {/snippet}
</Modal>
