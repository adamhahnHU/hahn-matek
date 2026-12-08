<!--
  Érettségi feladatsor (PDF) import (ADR-020): pick the official feladatlap (+ javítási-értékelési útmutató), let the
  model read the pages (progress per step), then review every task side by side — statement with figures | official
  solution table — with a points check, editable topic and "Kihagyás", and save everything to the bank in one go.
-->
<script lang="ts">
  import ArrowLeft from "@lucide/svelte/icons/arrow-left";
  import CircleAlert from "@lucide/svelte/icons/circle-alert";
  import CircleCheck from "@lucide/svelte/icons/circle-check";
  import FileText from "@lucide/svelte/icons/file-text";
  import LoaderCircle from "@lucide/svelte/icons/loader-circle";
  import Save from "@lucide/svelte/icons/save";
  import ScanText from "@lucide/svelte/icons/scan-text";
  import { onMount } from "svelte";

  import { api } from "../api/commands";
  import type { DraftTask } from "../bindings/DraftTask";
  import type { ExamDraft } from "../bindings/ExamDraft";
  import type { ExamImportProgress } from "../bindings/ExamImportProgress";
  import type { ExamLevel } from "../bindings/ExamLevel";
  import type { ExamSession } from "../bindings/ExamSession";
  import type { Figure } from "../bindings/Figure";
  import type { ImportSummary } from "../bindings/ImportSummary";
  import type { TemakorFo } from "../bindings/TemakorFo";
  import { bank } from "../bank/store.svelte";
  import { fileToBase64 } from "../capture/inbox-logic";
  import Button from "../components/Button.svelte";
  import Checkbox from "../components/Checkbox.svelte";
  import Select from "../components/Select.svelte";
  import DocView from "../doc/DocView.svelte";
  import { errorText } from "../errors";
  import { hu } from "../i18n/hu";
  import GuideCell from "./GuideCell.svelte";
  import GuideTable from "./GuideTable.svelte";

  interface Props {
    onback: () => void;
    onclose: () => void;
  }

  let { onback, onclose }: Props = $props();

  const t = hu.erettsegi;
  type Phase = "pick" | "running" | "review" | "saving" | "done";
  type Picked = { name: string; base64: string };

  let phase = $state<Phase>("pick");
  let fl = $state<Picked | null>(null);
  let ut = $state<Picked | null>(null);
  let progress = $state<ExamImportProgress | null>(null);
  let draft = $state<ExamDraft | null>(null);
  let summary = $state<ImportSummary | null>(null);
  let error = $state<string | null>(null);
  let notesOpen = $state(false);
  let flInput: HTMLInputElement | undefined = $state();
  let utInput: HTMLInputElement | undefined = $state();

  onMount(() => {
    let off: (() => void) | undefined;
    void api.onErettsegiProgress((p) => (progress = p)).then((u) => (off = u));
    return () => off?.();
  });

  async function pickFile(e: Event & { currentTarget: HTMLInputElement }, which: "fl" | "ut"): Promise<void> {
    const file = e.currentTarget.files?.[0];
    e.currentTarget.value = "";
    if (!file) return;
    const picked = { name: file.name, base64: await fileToBase64(file) };
    if (which === "fl") fl = picked;
    else ut = picked;
  }

  async function analyze(): Promise<void> {
    if (!fl) return;
    error = null;
    progress = null;
    phase = "running";
    try {
      draft = await api.erettsegiAnalyze(fl.base64, ut?.base64 ?? null);
      phase = "review";
    } catch (e) {
      error = errorText(e);
      phase = "pick";
    }
  }

  async function save(): Promise<void> {
    if (!draft) return;
    error = null;
    phase = "saving";
    try {
      summary = await api.erettsegiSave(JSON.parse(JSON.stringify(draft)) as ExamDraft);
      phase = "done";
      void bank.sourcesChanged();
    } catch (e) {
      error = errorText(e);
      if (e && typeof e === "object" && "message_hu" in e) error = String((e as { message_hu: string }).message_hu);
      phase = "review";
    }
  }

  const stepText = $derived.by(() => {
    if (!progress) return t.steps.pages;
    switch (progress.step) {
      case "pages":
        return t.steps.pages;
      case "index":
        return t.steps.index;
      case "read":
        return t.steps.read(progress.done, progress.total);
      default:
        return t.steps.check;
    }
  });
  const stepOrder = ["pages", "index", "read", "check"] as const;
  const stepIndex = $derived(progress ? stepOrder.indexOf(progress.step) : 0);

  const figuresOf = (task: DraftTask): Figure[] =>
    task.figures.map((f) => ({
      kind: "asset",
      id: f.id,
      path: `data:image/png;base64,${f.png_base64}`,
      mime: "image/png",
      alt_hu: f.alt_hu,
      width_mm: f.width_mm,
    }));

  const kept = $derived(draft ? draft.tasks.filter((x) => !x.skip) : []);
  const warnCount = $derived(kept.filter((x) => x.checks.some((c) => !c.ok)).length);
  const years = $derived(
    Array.from({ length: 30 }, (_, i) => 2030 - i).map((y) => ({ value: String(y), label: String(y) })),
  );
  const sessions = (["majus", "oktober", "februar"] as ExamSession[]).map((v) => ({ value: v, label: t.review.sessions[v] ?? v }));
  const levels = (["kozep", "emelt"] as ExamLevel[]).map((v) => ({ value: v, label: t.review.levels[v] ?? v }));
  const branches = (Object.keys(hu.bank.branchShort) as TemakorFo[]).map((v) => ({ value: v, label: hu.bank.branchShort[v] }));
  const grades = [9, 10, 11, 12].map((g) => ({ value: String(g), label: t.review.gradeOption(g) }));
  const levelsNum = [1, 2, 3, 4, 5].map((n) => ({ value: String(n), label: String(n) }));
</script>

<input bind:this={flInput} type="file" accept=".pdf,application/pdf" class="sr-only" tabindex="-1" aria-hidden="true" onchange={(e) => void pickFile(e, "fl")} />
<input bind:this={utInput} type="file" accept=".pdf,application/pdf" class="sr-only" tabindex="-1" aria-hidden="true" onchange={(e) => void pickFile(e, "ut")} />

{#if error}
  <p class="rounded-control border border-line-strong bg-archive px-3 py-2 text-base text-ink" role="alert">{error}</p>
{/if}

{#if phase === "pick"}
  <div class="flex flex-wrap items-center gap-2">
    <Button variant="ghost" icon={ArrowLeft} label={hu.imports.back} onclick={onback} />
  </div>
  <h3 class="text-base font-semibold text-ink">{t.pickHeading}</h3>
  <div class="grid grid-cols-2 gap-3">
    {#each [{ key: "fl" as const, title: t.feladatlap, hint: t.feladatlapHint, file: fl, input: () => flInput }, { key: "ut" as const, title: t.utmutato, hint: t.utmutatoHint, file: ut, input: () => utInput }] as slot (slot.key)}
      <section class="flex flex-col gap-2 rounded-card border border-line p-3">
        <h4 class="text-base font-semibold text-ink">{slot.title}</h4>
        <p class="text-sm text-ink-muted">{slot.hint}</p>
        <p class="inline-flex min-w-0 items-center gap-1.5 text-base {slot.file ? 'text-ink' : 'text-ink-muted'}">
          <FileText size={16} aria-hidden="true" /><span class="truncate">{slot.file?.name ?? t.noFile}</span>
        </p>
        <div class="flex flex-wrap gap-2">
          <Button variant="secondary" label={slot.file ? t.pickAgain : t.pick} onclick={() => slot.input()?.click()} />
          {#if slot.key === "ut" && ut}<Button variant="ghost" label={t.remove} onclick={() => (ut = null)} />{/if}
        </div>
      </section>
    {/each}
  </div>
  <p class="text-sm text-ink-muted">{t.aiNote}</p>
  <div class="flex gap-2">
    <Button variant="primary" icon={ScanText} label={t.start} disabled={!fl} onclick={() => void analyze()} />
    <Button variant="ghost" label={hu.actions.cancel} onclick={onclose} />
  </div>
{:else if phase === "running"}
  <div role="status" aria-live="polite" class="flex flex-col gap-3">
    <ol class="flex flex-col gap-1.5">
      {#each stepOrder as s, i (s)}
        <li class="inline-flex items-center gap-2 text-base {i < stepIndex ? 'text-ink-muted' : i === stepIndex ? 'font-semibold text-ink' : 'text-ink-muted'}">
          {#if i < stepIndex}<CircleCheck size={16} class="text-ok" aria-hidden="true" />
          {:else if i === stepIndex}<LoaderCircle size={16} class="hm-spin text-primary" aria-hidden="true" />
          {:else}<span class="inline-block size-4" aria-hidden="true"></span>{/if}
          {i === stepIndex ? stepText : s === "read" ? t.steps.readIdle : t.steps[s]}
        </li>
      {/each}
    </ol>
    <div class="h-2.5 w-full overflow-hidden rounded-control border border-line-strong bg-archive" role="progressbar" aria-label={t.progressLabel} aria-valuemin={0} aria-valuemax={4} aria-valuenow={stepIndex}>
      <div class="h-full bg-primary transition-[width]" style:width="{((stepIndex + (progress && progress.total ? progress.done / progress.total : 0)) / 4) * 100}%"></div>
    </div>
  </div>
{:else if (phase === "review" || phase === "saving") && draft}
  <section class="flex flex-wrap items-end gap-3 rounded-card border border-line bg-archive p-3" aria-label={t.review.meta}>
    <h3 class="w-full text-lg font-bold text-ink">{t.review.heading(draft.tasks.length)}</h3>
    <div class="flex w-28 flex-col gap-1">
      <span class="text-sm font-semibold text-ink">{t.review.year}</span>
      <Select label={t.review.year} items={years} value={String(draft.meta.exam_year)} onchange={(v) => draft && (draft.meta.exam_year = Number(v))} />
    </div>
    <div class="flex w-36 flex-col gap-1">
      <span class="text-sm font-semibold text-ink">{t.review.session}</span>
      <Select label={t.review.session} items={sessions} value={draft.meta.exam_session} onchange={(v) => draft && (draft.meta.exam_session = v as ExamSession)} />
    </div>
    <div class="flex w-40 flex-col gap-1">
      <span class="text-sm font-semibold text-ink">{t.review.level}</span>
      <Select label={t.review.level} items={levels} value={draft.meta.exam_level} onchange={(v) => draft && (draft.meta.exam_level = v as ExamLevel)} />
    </div>
    <p class="ml-auto inline-flex items-center gap-1.5 text-base {warnCount ? 'text-warn-ink' : 'text-ok'}" role="status">
      {#if warnCount}<CircleAlert size={16} aria-hidden="true" />{t.review.checksWarn(warnCount)}
      {:else}<CircleCheck size={16} aria-hidden="true" />{t.review.checksOk(kept.length)}{/if}
    </p>
    {#if !draft.has_guide}<p class="w-full text-sm text-ink-muted">{t.review.noGuide}</p>{/if}
    {#each draft.warnings_hu as w, i (i)}<p class="w-full text-sm text-warn-ink">{w}</p>{/each}
    {#if draft.grading_notes_md}
      <div class="w-full">
        <Button variant="ghost" label={notesOpen ? t.review.hideNotes : t.review.showNotes} aria-expanded={notesOpen} onclick={() => (notesOpen = !notesOpen)} />
        <span class="text-sm text-ink-muted">{t.review.notesSaved}</span>
        {#if notesOpen}
          <div class="mt-2 max-h-64 overflow-auto rounded-control border border-line bg-paper p-3 text-sm text-ink">
            <GuideCell md={draft.grading_notes_md} />
          </div>
        {/if}
      </div>
    {/if}
  </section>

  <ul class="flex flex-col gap-4">
    {#each draft.tasks as task (task.number)}
      {@const warn = task.checks.filter((c) => !c.ok)}
      <li class="rounded-card border {task.skip ? 'border-line opacity-60' : warn.length ? 'border-warn-line' : 'border-line'} bg-paper">
        <header class="flex flex-wrap items-center gap-x-3 gap-y-1 border-b border-line px-3 py-2">
          <h4 class="text-base font-bold text-ink">{t.review.taskTitle(task.number)}</h4>
          <span class="text-sm text-ink-muted">{t.review.part(task.exam_part)} · {t.review.points(task.points)}</span>
          {#if warn.length}
            <span class="inline-flex items-center gap-1 text-sm text-warn-ink"><CircleAlert size={14} aria-hidden="true" />{warn.map((c) => c.message_hu).join(" ")}</span>
          {:else if task.checks.length}
            <span class="inline-flex items-center gap-1 text-sm text-ok"><CircleCheck size={14} aria-hidden="true" />{task.checks[0]?.message_hu}</span>
          {/if}
          <span class="ml-auto"></span>
          <Checkbox label={t.review.skip} checked={task.skip} onchange={(v) => (task.skip = v)} />
        </header>
        {#if !task.skip}
          <div class="grid grid-cols-2 gap-4 p-3">
            <div class="min-w-0">
              <p class="mb-1 text-sm font-semibold tracking-caps text-ink-muted uppercase">{t.review.statement}</p>
              <DocView doc={task.content_doc} figures={figuresOf(task)} variant="card" />
              {#if task.answer_labels.length}<p class="mt-2 text-sm text-ink-muted">{t.review.answerHint(task.answer_labels.join(" · "))}</p>{/if}
            </div>
            <div class="min-w-0">
              <p class="mb-1 text-sm font-semibold tracking-caps text-ink-muted uppercase">{t.review.solution}</p>
              {#if task.scoring_guide}
                <GuideTable guide={task.scoring_guide} figures={figuresOf(task)} />
              {:else}
                <p class="text-base text-ink-muted">{t.review.noSolution}</p>
              {/if}
            </div>
          </div>
          <div class="grid grid-cols-[2fr_2fr_1fr_1fr] gap-3 border-t border-line px-3 py-2">
            <div class="flex min-w-0 flex-col gap-1">
              <span class="text-sm font-semibold text-ink">{t.review.branch}</span>
              <Select label={t.review.branch} items={branches} value={task.temakor_fo} onchange={(v) => (task.temakor_fo = v as TemakorFo)} />
            </div>
            <label class="flex min-w-0 flex-col gap-1">
              <span class="text-sm font-semibold text-ink">{t.review.subtopic}</span>
              <input
                class="h-9 rounded-control border border-line-strong bg-paper px-2 text-base text-ink focus-visible:outline-2 focus-visible:outline-primary"
                value={task.temakor_al ?? ""}
                oninput={(e) => (task.temakor_al = e.currentTarget.value.trim() || null)}
              />
            </label>
            <div class="flex min-w-0 flex-col gap-1">
              <span class="text-sm font-semibold text-ink">{t.review.grade}</span>
              <Select label={t.review.grade} items={grades} value={String(task.evfolyam)} onchange={(v) => (task.evfolyam = Number(v))} />
            </div>
            <div class="flex min-w-0 flex-col gap-1">
              <span class="text-sm font-semibold text-ink">{t.review.difficulty}</span>
              <Select label={t.review.difficulty} items={levelsNum} value={String(task.nehezseg)} onchange={(v) => (task.nehezseg = Number(v))} />
            </div>
          </div>
        {/if}
      </li>
    {/each}
  </ul>
  <div class="sticky bottom-0 flex flex-wrap items-center gap-2 border-t border-line bg-paper py-3">
    <Button
      variant="primary"
      icon={phase === "saving" ? LoaderCircle : Save}
      label={phase === "saving" ? t.review.saving : t.review.save(kept.length)}
      disabled={phase === "saving" || kept.length === 0}
      onclick={() => void save()}
    />
    <Button variant="ghost" label={t.review.again} disabled={phase === "saving"} onclick={() => ((phase = "pick"), (draft = null))} />
  </div>
{:else if phase === "done" && summary}
  <section class="rounded-card border border-ok bg-ok-bg p-3" role="status">
    <h3 class="text-base font-semibold text-ok">{hu.imports.doneHeading}</h3>
    <p class="mt-1 text-body text-ink">{summary.summary_hu}</p>
  </section>
  <div><Button variant="primary" label={hu.imports.closeAfter} onclick={onclose} /></div>
{/if}
