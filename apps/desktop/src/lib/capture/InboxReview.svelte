<!--
  Side-by-side review of one photo: left the original / enhanced photo (zoom toggle), right the editable problem
  card prefilled from the recognition result. Nothing reaches the Feladatbank before the teacher approves.
-->
<script lang="ts">
  import ArrowLeft from "@lucide/svelte/icons/arrow-left";
  import ChevronsRight from "@lucide/svelte/icons/chevrons-right";
  import Save from "@lucide/svelte/icons/save";
  import Trash2 from "@lucide/svelte/icons/trash-2";
  import ZoomIn from "@lucide/svelte/icons/zoom-in";
  import ZoomOut from "@lucide/svelte/icons/zoom-out";
  import { untrack } from "svelte";

  import { api } from "../api/commands";
  import type { InboxJob } from "../bindings/InboxJob";
  import Button from "../components/Button.svelte";
  import SegmentedControl from "../components/SegmentedControl.svelte";
  import DocFigure from "../doc/DocFigure.svelte";
  import { errorText } from "../errors";
  import { hu } from "../i18n/hu";
  import { sheet } from "../state/sheet.svelte";
  import { ui } from "../state/ui.svelte";
  import DocEditor from "./DocEditor.svelte";
  import { draftFromJob, draftReady, inputFromDraft, type ReviewDraft } from "./inbox-logic";
  import { inbox } from "./inbox.svelte";
  import MetaForm from "./MetaForm.svelte";

  interface Props {
    job: InboxJob;
  }

  let { job }: Props = $props();
  const r = hu.inbox.review_;

  let draft: ReviewDraft = $state(draftFromJob(untrack(() => job)));
  let view: "original" | "enhanced" = $state(untrack(() => (job.enhanced_image_path ? "enhanced" : "original")));
  let zoom = $state(false);
  let photoUrl: string | null | undefined = $state(undefined);
  let saving: "bank" | "sheet" | null = $state(null);
  let confirmDiscard = $state(false);

  const photoPath = $derived(view === "enhanced" && job.enhanced_image_path ? job.enhanced_image_path : job.raw_image_path);
  const confidencePct = $derived(job.ocr ? Math.round(job.ocr.confidence * 100) : null);
  const low = $derived(job.ocr ? job.ocr.confidence < 0.7 : false);
  const warnings = $derived(job.ocr?.notation_warnings ?? []);

  $effect(() => {
    const path = photoPath;
    photoUrl = undefined;
    let alive = true;
    api.assetDataUrl(path).then(
      (u) => alive && (photoUrl = u),
      () => alive && (photoUrl = null),
    );
    return () => {
      alive = false;
    };
  });

  async function save(copyToSheet: boolean): Promise<void> {
    if (saving) return;
    if (!draftReady(draft)) {
      ui.toast("warn", r.statementRequired);
      return;
    }
    saving = copyToSheet ? "sheet" : "bank";
    try {
      const res = await api.inboxCommit(job.job_id, inputFromDraft(draft), true);
      if (copyToSheet) {
        const { first } = sheet.addItems([res.item]);
        ui.toast("ok", r.savedBankAndSheet(first));
      } else ui.toast("ok", r.savedBank);
      inbox.reviewId = null;
      await inbox.refresh();
    } catch (err) {
      ui.toast("error", errorText(err));
    } finally {
      saving = null;
    }
  }
</script>

<div class="flex h-full min-h-0 flex-col">
  <div class="flex shrink-0 flex-wrap items-center gap-2 border-b border-line px-5 py-2.5">
    <Button variant="ghost" icon={ArrowLeft} label={r.back} onclick={() => (inbox.reviewId = null)} />
    {#if job.teacher_hint}<span class="min-w-0 truncate text-base text-ink-muted">{hu.inbox.hint(job.teacher_hint)}</span>{/if}
  </div>

  <div class="grid min-h-0 flex-1 grid-cols-[minmax(0,5fr)_minmax(0,6fr)] divide-x divide-line">
    <!-- Photo -->
    <section class="flex min-h-0 flex-col bg-archive" aria-label={r.photoHeading}>
      <div class="flex shrink-0 flex-wrap items-center gap-2 px-4 py-2.5">
        <h3 class="text-base font-semibold text-ink">{r.photoHeading}</h3>
        {#if job.enhanced_image_path}
          <SegmentedControl
            label={r.photoView}
            value={view}
            options={[
              { value: "enhanced", label: r.enhanced },
              { value: "original", label: r.original },
            ]}
            onchange={(v) => (view = v)}
          />
        {/if}
        <span class="ml-auto"></span>
        <Button variant="secondary" icon={zoom ? ZoomOut : ZoomIn} label={zoom ? r.zoomOut : r.zoomIn} aria-pressed={zoom} onclick={() => (zoom = !zoom)} />
      </div>
      <div class="min-h-0 flex-1 overflow-auto px-4 pb-4">
        {#if photoUrl === undefined}
          <p class="text-base text-ink-muted" role="status">{r.photoLoading}</p>
        {:else if photoUrl === null}
          <p class="text-base text-ink-muted">{r.photoMissing}</p>
        {:else}
          <img
            src={photoUrl}
            alt={hu.inbox.photoAlt}
            class="rounded-control border border-line-strong bg-paper {zoom ? 'max-w-none' : 'w-full'}"
            style:width={zoom ? "1400px" : undefined}
          />
        {/if}
      </div>
    </section>

    <!-- Problem card -->
    <section class="flex min-h-0 flex-col" aria-label={r.cardHeading}>
      <div class="min-h-0 flex-1 overflow-y-auto px-5 py-3">
        <h3 class="text-base font-semibold text-ink">{r.statementHeading}</h3>
        {#if confidencePct != null}
          <p class="mt-0.5 text-sm {low ? 'font-semibold text-warn-ink' : 'text-ink-muted'}">{r.confidence(confidencePct)}</p>
          {#if low}<p class="text-sm text-warn-ink">{r.lowConfidence}</p>{/if}
        {/if}
        <div class="mt-2">
          <DocEditor
            doc={draft.content_doc}
            figures={draft.figures}
            label={r.statementHeading}
            placeholder={r.statementEmpty}
            onchange={(d) => (draft.content_doc = d)}
          />
        </div>

        {#if warnings.length}
          <div class="mt-3 rounded-control border border-line-strong bg-archive px-3 py-2">
            <p class="text-sm font-semibold text-ink">{r.notationHeading}</p>
            <ul class="mt-1 list-disc pl-5 text-base text-ink">
              {#each warnings as w, i (i)}<li>{w}</li>{/each}
            </ul>
          </div>
        {/if}

        {#if draft.figures.length}
          <div class="mt-3">
            <p class="text-sm font-semibold text-ink">{r.figuresHeading}</p>
            <div class="mt-1 flex flex-wrap gap-3">
              {#each draft.figures as f (f.id)}<DocFigure figure={f} variant="card" />{/each}
            </div>
          </div>
        {/if}

        <h3 class="mt-4 mb-2 text-base font-semibold text-ink">{r.meta.heading}</h3>
        <MetaForm bind:draft idPrefix="hm-review-{job.job_id}" />
      </div>

      <div class="flex shrink-0 flex-wrap items-center gap-2 border-t border-line bg-paper px-5 py-3">
        {#if confirmDiscard}
          <span class="mr-1 text-base text-danger" role="alert">{hu.inbox.discardConfirm}</span>
          <Button variant="danger" icon={Trash2} label={hu.inbox.discardYes} onclick={() => void inbox.discard(job.job_id)} />
          <Button variant="ghost" label={hu.actions.cancel} onclick={() => (confirmDiscard = false)} />
        {:else}
          <Button variant="secondary" icon={Save} label={saving === "bank" ? r.saving : r.saveBank} disabled={!!saving} onclick={() => void save(false)} />
          <Button variant="primary" icon={ChevronsRight} label={saving === "sheet" ? r.saving : r.saveBankAndSheet} disabled={!!saving} onclick={() => void save(true)} />
          <span class="ml-auto"></span>
          <Button variant="ghost" icon={Trash2} label={hu.inbox.discard} disabled={!!saving} onclick={() => (confirmDiscard = true)} />
        {/if}
      </div>
    </section>
  </div>
</div>
