<!--
  Importálás: two choices — a ready-made problem pack (.hahnpack.zip: preview → duplicate choice → progress →
  summary) or an old Word test (staged problem cards the teacher edits and approves before anything is saved).
-->
<script lang="ts">
  import ArrowLeft from "@lucide/svelte/icons/arrow-left";
  import FileArchive from "@lucide/svelte/icons/file-archive";
  import FileText from "@lucide/svelte/icons/file-text";
  import LoaderCircle from "@lucide/svelte/icons/loader-circle";
  import Save from "@lucide/svelte/icons/save";
  import { onMount } from "svelte";

  import { api } from "../api/commands";
  import type { DuplicatePolicy } from "../bindings/DuplicatePolicy";
  import type { ImportSummary } from "../bindings/ImportSummary";
  import type { PackPreview } from "../bindings/PackPreview";
  import type { TemakorFo } from "../bindings/TemakorFo";
  import type { TopicNode } from "../bindings/TopicNode";
  import type { TopicPathPreview } from "../bindings/TopicPathPreview";
  import { bank } from "../bank/store.svelte";
  import SourceSelect from "../capture/SourceSelect.svelte";
  import Button from "../components/Button.svelte";
  import Select from "../components/Select.svelte";
  import { errorText } from "../errors";
  import { hu } from "../i18n/hu";
  import { ui } from "../state/ui.svelte";
  import Modal from "../editor/ui/Modal.svelte";
  import {
    DEFAULT_SOURCE_ID,
    defaultSource,
    DUPLICATE_POLICIES,
    effectivePolicy,
    inputFromStaged,
    needsDuplicateChoice,
    packHasWork,
    progressPercent,
    rowsFromResult,
    gradeHint,
    pathKey,
    selectedRows,
    setAll,
    sourceExists,
    type StagedRow,
  } from "./imports-logic";
  import { acceptAttr, fromBrowserFile, pickNative, type ImportKind, type Picked } from "./pick";
  import StagedCard from "./StagedCard.svelte";
  import { ALL_CARRY, autoMergeTarget, mergeRequest } from "../bank/dedup-logic";
  import ErettsegiImport from "../erettsegi/ErettsegiImport.svelte";
  import GraduationCap from "@lucide/svelte/icons/graduation-cap";

  const t = hu.imports;
  type Phase = "choose" | "pack" | "running" | "done" | "word" | "erettsegi";

  let phase: Phase = $state("choose");
  let kind: ImportKind = $state("pack");
  let picked: Picked | null = $state(null);
  let preview: PackPreview | null = $state(null);
  let policy: DuplicatePolicy = $state("skip");
  let progress = $state({ done: 0, total: 0 });
  let summary: ImportSummary | null = $state(null);
  let error: string | null = $state(null);
  let busy = $state(false);
  let fileInput: HTMLInputElement | undefined = $state();

  // Word staging
  let rows: StagedRow[] = $state([]);
  let wordWarnings: string[] = $state([]);
  /** File-level lines of the automatic (AI) review (ADR-029). */
  let reviewNotes: string[] = $state([]);
  let sourceId: string | null = $state(DEFAULT_SOURCE_ID);
  let grade = $state(10);
  let branch: TemakorFo = $state("szamelmelet_algebra");
  let saving = $state(false);
  /** Topic tree for the review's picker, and where each heading path lands (keyed by branch + path). */
  let topicNodes: TopicNode[] = $state([]);
  let topicPreviews: Record<string, TopicPathPreview> = $state({});
  /** Preview requests already sent (not reactive, so the effect below does not re-ask while one is in flight). */
  // eslint-disable-next-line svelte/prefer-svelte-reactivity -- must not trigger the effect that fills it
  const previewAsked = new Set<string>();
  let wordSummary: string | null = $state(null);

  const chosen = $derived(rows.filter((r) => r.include && r.status !== "saved"));

  $effect(() => {
    if (ui.importOpen) reset();
  });

  function reset(): void {
    phase = "choose";
    picked = null;
    preview = null;
    policy = "skip";
    progress = { done: 0, total: 0 };
    summary = null;
    error = null;
    busy = false;
    rows = [];
    wordWarnings = [];
    reviewNotes = [];
    wordSummary = null;
    sourceId = DEFAULT_SOURCE_ID;
    topicPreviews = {};
    previewAsked.clear();
  }

  onMount(() => {
    let off: (() => void) | undefined;
    void api.onImportProgress((p) => (progress = p)).then((u) => (off = u));
    return () => off?.();
  });

  const close = () => (ui.importOpen = false);

  async function choose(k: ImportKind): Promise<void> {
    kind = k;
    error = null;
    try {
      const native = await pickNative(k, k === "pack" ? t.packFilter : t.wordFilter);
      if (native === undefined) fileInput?.click();
      else if (native) await handle(native);
    } catch (e) {
      error = errorText(e);
    }
  }

  async function onBrowserFile(e: Event & { currentTarget: HTMLInputElement }): Promise<void> {
    const file = e.currentTarget.files?.[0];
    e.currentTarget.value = "";
    if (!file) return;
    try {
      await handle(await fromBrowserFile(file));
    } catch (err) {
      error = errorText(err);
    }
  }

  async function loadTopics(): Promise<void> {
    try {
      topicNodes = await api.topicTree();
    } catch {
      topicNodes = [];
    }
  }

  // Where each distinct heading path lands under the chosen branch (asked once per branch + path).
  $effect(() => {
    if (phase !== "word") return;
    const b = branch;
    for (const path of new Set(rows.filter((r) => r.topic_path.length).map((r) => pathKey(r.topic_path)))) {
      const key = `${b}\u001e${path}`;
      if (previewAsked.has(key)) continue;
      previewAsked.add(key);
      api
        .previewTopicPath(b, path.split("\u001f"))
        .then((p) => (topicPreviews = { ...topicPreviews, [key]: p }))
        .catch(() => {});
    }
  });

  async function handle(p: Picked): Promise<void> {
    picked = p;
    busy = true;
    error = null;
    try {
      if (kind === "pack") {
        preview = p.kind === "path" ? await api.previewPack(p.path) : await api.previewPackBytes(p.name, p.base64);
        policy = "skip";
        phase = "pack";
      } else {
        const r = p.kind === "path" ? await api.importWord(p.path) : await api.importWordBytes(p.name, p.base64);
        rows = rowsFromResult(r);
        grade = gradeHint(r) ?? grade;
        void loadTopics();
        wordWarnings = r.warnings_hu;
        reviewNotes = [
          ...(r.review?.notes_hu ?? []),
          ...(r.review?.error ? [t.review.failed(errorText(r.review.error))] : []),
        ];
        phase = "word";
        for (const row of rows) void checkDuplicates(row.key);
      }
    } catch (e) {
      error = errorText(e);
      if (e && typeof e === "object" && "message_hu" in e) error = String((e as { message_hu: string }).message_hu);
    } finally {
      busy = false;
    }
  }

  async function runPack(): Promise<void> {
    if (!picked || busy) return;
    busy = true;
    error = null;
    const p = effectivePolicy(preview, policy);
    progress = { done: 0, total: preview?.problem_count ?? 0 };
    phase = "running";
    try {
      summary = picked.kind === "path" ? await api.importPack(picked.path, p) : await api.importPackBytes(picked.name, picked.base64, p);
      phase = "done";
      void bank.sourcesChanged();
    } catch (e) {
      error = errorText(e);
      phase = "pack";
    } finally {
      busy = false;
    }
  }

  /** Is the staged problem already in the bank? (ADR-024 §5: "a teljesebbet tartjuk meg") */
  async function checkDuplicates(key: number): Promise<void> {
    const row = rows.find((r) => r.key === key);
    if (!row) return;
    const defaults = {
      source_id: sourceExists(bank.sources, sourceId) ? sourceId : null,
      evfolyam: grade,
      temakor_fo: branch,
      fileName: picked?.name ?? "",
    };
    try {
      const dupes = await api.findDuplicates(inputFromStaged(row, defaults));
      rows = rows.map((r) => (r.key === key ? { ...r, dupes } : r));
    } catch (err) {
      console.warn("find_duplicates failed", err);
    }
  }

  /** Merges a just-saved copy with the bank problem it certainly duplicates; the fuller one stays. The check is
   *  repeated on the saved problem, so an edit made during review is never merged on the strength of the old text. */
  async function autoMerge(savedId: number, row: StagedRow): Promise<boolean> {
    if (!autoMergeTarget(row.dupes)) return false;
    try {
      const target = autoMergeTarget(await api.problemDuplicates(savedId));
      if (!target) return false;
      const pv = await api.mergePreview(target.problem_id, savedId);
      const part = row.exam_ref?.sub_part ?? null;
      // A cited sub-part (his c) of the official a)–c)) is recorded only when the official problem stays.
      await api.mergeProblems(mergeRequest(pv, ALL_CARRY, pv.keep_id === target.problem_id ? part : null));
      return true;
    } catch (err) {
      console.warn("merge_problems failed", err);
      return false;
    }
  }

  async function approveWord(): Promise<void> {
    if (saving || chosen.length === 0) return;
    saving = true;
    error = null;
    let saved = 0;
    let failed = 0;
    let merged = 0;
    try {
      if (sourceId === DEFAULT_SOURCE_ID && !sourceExists(bank.sources, DEFAULT_SOURCE_ID)) {
        await api.saveSource(defaultSource(t.staged.sourceDefault, t.staged.sourceDefaultShort));
        await bank.sourcesChanged();
      }
      const defaults = { source_id: sourceId, evfolyam: grade, temakor_fo: branch, fileName: picked?.name ?? "" };
      for (const row of selectedRows(rows)) {
        try {
          const res = await api.saveProblem(inputFromStaged(row, defaults));
          rows = rows.map((r) => (r.key === row.key ? { ...r, status: "saved" } : r));
          saved++;
          if (await autoMerge(res.problem.id, row)) merged++;
        } catch (err) {
          console.warn("save_problem failed", err);
          rows = rows.map((r) => (r.key === row.key ? { ...r, status: "failed" } : r));
          failed++;
        }
      }
      wordSummary = t.staged.approveDone(saved, failed) + (merged ? ` ${hu.dedup.stagedMerged(merged)}` : "");
      if (saved) {
        ui.toast(failed ? "warn" : "ok", wordSummary);
        void (merged ? bank.problemsChanged() : bank.refresh());
      }
    } catch (e) {
      error = errorText(e);
    } finally {
      saving = false;
    }
  }

  const grades = [9, 10, 11, 12].map((g) => ({ value: String(g), label: t.staged.gradeOption(g) }));
  const branches = (Object.keys(hu.bank.branchShort) as TemakorFo[]).map((v) => ({ value: v, label: hu.bank.branchShort[v] }));
  const policyHint: Record<DuplicatePolicy, string> = { skip: t.duplicates.skipHint, update: t.duplicates.updateHint, keep_both: t.duplicates.keepBothHint };
  const policyLabel: Record<DuplicatePolicy, string> = { skip: t.duplicates.skip, update: t.duplicates.update, keep_both: t.duplicates.keepBoth };
</script>

<Modal open={ui.importOpen} title={t.title} description={t.description} width={phase === "erettsegi" ? "1180px" : "860px"} onclose={close}>
  <input bind:this={fileInput} type="file" accept={acceptAttr(kind)} class="sr-only" tabindex="-1" aria-hidden="true" onchange={onBrowserFile} />

  <div class="flex min-h-[32rem] flex-col gap-4 px-5 py-4">
    {#if error}
      <p class="rounded-control border border-line-strong bg-archive px-3 py-2 text-base text-ink" role="alert">{error}</p>
    {/if}

    {#if phase === "choose"}
      <h3 class="text-base font-semibold text-ink">{t.chooseHeading}</h3>
      <div class="flex flex-col gap-3">
        {#each [{ k: "pack" as const, icon: FileArchive, c: t.pack }, { k: "word" as const, icon: FileText, c: t.word }] as opt (opt.k)}
          <div class="flex flex-col items-start gap-1.5 rounded-card border border-line p-3">
            <Button variant="primary" icon={busy && kind === opt.k ? LoaderCircle : opt.icon} label={opt.c.title} disabled={busy} onclick={() => void choose(opt.k)} />
            <p class="text-base text-ink-muted">{opt.c.desc}</p>
          </div>
        {/each}
        <div class="flex flex-col items-start gap-1.5 rounded-card border border-line p-3">
          <Button variant="primary" icon={GraduationCap} label={hu.erettsegi.option.title} disabled={busy} onclick={() => ((error = null), (phase = "erettsegi"))} />
          <p class="text-base text-ink-muted">{hu.erettsegi.option.desc}</p>
        </div>
      </div>
      {#if busy}<p class="inline-flex items-center gap-2 text-base text-ink-muted" role="status"><LoaderCircle size={15} class="hm-spin" aria-hidden="true" />{t.reading}</p>{/if}
    {:else if phase === "pack"}
      <div class="flex flex-wrap items-center gap-2">
        <Button variant="ghost" icon={ArrowLeft} label={t.back} onclick={reset} />
        {#if picked}<span class="text-base text-ink-muted">{t.fileName(picked.name)}</span>{/if}
      </div>
      {#if preview}
        <section class="rounded-card border border-line p-3" aria-label={t.preview.heading}>
          <h3 class="text-base font-semibold text-ink">{t.preview.heading}</h3>
          <p class="mt-1 text-base text-ink">{t.preview.source(preview.source_title)}</p>
          <p class="text-sm text-ink-muted">{preview.source_is_new ? t.preview.sourceNew : t.preview.sourceKnown}</p>
          <ul class="mt-2 flex flex-wrap gap-x-5 gap-y-1 text-base text-ink">
            <li>{t.preview.total(preview.problem_count)}</li>
            <li class="font-semibold">{t.preview.fresh(preview.new_count)}</li>
            {#if preview.duplicate_count > 0}<li>{t.preview.duplicates(preview.duplicate_count)}</li>{/if}
            {#if preview.invalid.length > 0}<li>{t.preview.invalid(preview.invalid.length)}</li>{/if}
          </ul>
          {#if preview.invalid.length > 0}
            <ul class="mt-1 list-disc pl-5 text-sm text-ink-muted">
              {#each preview.invalid.slice(0, 5) as [line, reason] (line)}<li>{t.preview.invalidLine(line, reason)}</li>{/each}
            </ul>
          {/if}
        </section>
      {/if}
      {#if needsDuplicateChoice(preview)}
        <fieldset class="flex flex-col gap-1.5">
          <legend class="mb-1 text-base font-semibold text-ink">{t.duplicates.heading}</legend>
          {#each DUPLICATE_POLICIES as p (p)}
            <label class="flex cursor-pointer items-start gap-3 rounded-control border px-3 py-2 {policy === p ? 'border-primary bg-primary-subtle' : 'border-line bg-paper hover:border-line-strong'}">
              <input type="radio" name="hm-dup" value={p} checked={policy === p} onchange={() => (policy = p)} class="mt-1 size-4 accent-primary" />
              <span>
                <span class="block text-base font-semibold text-ink">{policyLabel[p]}</span>
                <span class="block text-base text-ink-muted">{policyHint[p]}</span>
              </span>
            </label>
          {/each}
        </fieldset>
      {/if}
      {#if preview && !packHasWork(preview, effectivePolicy(preview, policy))}
        <p class="text-base text-ink-muted">{t.preview.nothingNew}</p>
      {/if}
      <div class="flex gap-2">
        <Button variant="primary" icon={Save} label={t.start} disabled={busy || (!!preview && !packHasWork(preview, effectivePolicy(preview, policy)))} onclick={() => void runPack()} />
        <Button variant="ghost" label={hu.actions.cancel} onclick={close} />
      </div>
    {:else if phase === "running"}
      <div role="status" aria-live="polite">
        <p class="text-base text-ink">{progress.total > 0 ? t.progress(progress.done, progress.total) : t.starting}</p>
        <div class="mt-2 h-2.5 w-full overflow-hidden rounded-control border border-line-strong bg-archive" role="progressbar" aria-label={t.progressLabel} aria-valuemin={0} aria-valuemax={100} aria-valuenow={progressPercent(progress.done, progress.total)}>
          <div class="h-full bg-primary transition-[width]" style:width="{progressPercent(progress.done, progress.total)}%"></div>
        </div>
      </div>
    {:else if phase === "done" && summary}
      <section class="rounded-card border border-ok bg-ok-bg p-3" role="status">
        <h3 class="text-base font-semibold text-ok">{t.doneHeading}</h3>
        <p class="mt-1 text-body text-ink">{summary.summary_hu}</p>
      </section>
      {#if summary.warnings.length || summary.invalid.length}
        <section>
          <h4 class="text-base font-semibold text-ink">{t.warningsHeading}</h4>
          <ul class="mt-1 list-disc pl-5 text-base text-ink-muted">
            {#each summary.warnings as [, msg], i (i)}<li>{msg}</li>{/each}
            {#each summary.invalid as [line, reason] (line)}<li>{t.preview.invalidLine(line, reason)}</li>{/each}
          </ul>
        </section>
      {/if}
      <div><Button variant="primary" label={t.closeAfter} onclick={close} /></div>
    {:else if phase === "erettsegi"}
      <ErettsegiImport onback={reset} onclose={close} />
    {:else if phase === "word"}
      <div class="flex flex-wrap items-center gap-2">
        <Button variant="ghost" icon={ArrowLeft} label={t.back} onclick={reset} />
        {#if picked}<span class="text-base text-ink-muted">{t.fileName(picked.name)}</span>{/if}
      </div>
      {#if wordWarnings.length}
        <ul class="list-disc pl-5 text-base text-ink-muted">{#each wordWarnings as w, i (i)}<li>{w}</li>{/each}</ul>
      {/if}
      {#if reviewNotes.length}
        <section class="flex flex-col gap-1" aria-label={t.review.heading}>
          <h3 class="text-base font-semibold text-ink">{t.review.heading}</h3>
          <ul class="list-disc pl-5 text-base text-ink-muted">{#each reviewNotes as n, i (i)}<li>{n}</li>{/each}</ul>
        </section>
      {/if}
      {#if rows.length === 0}
        <p class="text-base text-ink">{t.staged.none}</p>
      {:else}
        <h3 class="text-lg font-bold text-ink">{t.staged.heading(rows.length)}</h3>
        <div class="grid grid-cols-3 gap-3 rounded-card border border-line bg-archive p-3">
          <div class="flex flex-col gap-1">
            <label for="hm-imp-src" class="text-sm font-semibold text-ink">{t.staged.source}</label>
            <SourceSelect id="hm-imp-src" label={t.staged.source} noneLabel={hu.inbox.review_.meta.sourceNone} value={sourceId} onchange={(v) => (sourceId = v)} extra={[{ value: DEFAULT_SOURCE_ID, label: `${t.staged.sourceDefault} ${t.staged.sourceNewHint}` }]} />
          </div>
          <div class="flex flex-col gap-1">
            <label for="hm-imp-grade" class="text-sm font-semibold text-ink">{t.staged.grade}</label>
            <Select id="hm-imp-grade" items={grades} value={String(grade)} onchange={(v) => (grade = Number(v))} />
          </div>
          <div class="flex flex-col gap-1">
            <label for="hm-imp-branch" class="text-sm font-semibold text-ink">{t.staged.branch}</label>
            <Select id="hm-imp-branch" items={branches} value={branch} onchange={(v) => (branch = v as TemakorFo)} />
          </div>
          <p class="col-span-3 text-sm text-ink-muted">{t.staged.defaultsNote}</p>
        </div>
        <div class="flex flex-wrap items-center gap-2">
          <Button variant="secondary" label={t.staged.selectAll} onclick={() => (rows = setAll(rows, true))} />
          <Button variant="ghost" label={t.staged.selectNone} onclick={() => (rows = setAll(rows, false))} />
          <span class="ml-auto text-base text-ink-muted tabular-nums">{t.staged.selected(chosen.length, rows.length)}</span>
        </div>
        <ul class="flex flex-col gap-3">
          {#each rows as row, i (row.key)}
            <li><StagedCard
                {row}
                {branch}
                topics={topicNodes}
                topicPreview={row.topic_path.length ? (topicPreviews[`${branch}\u001e${pathKey(row.topic_path)}`] ?? null) : null}
                onupdate={(patch) => {
                  rows[i] = { ...row, ...patch };
                  if ("paper" in patch) void checkDuplicates(row.key);
                }}
              /></li>
          {/each}
        </ul>
        {#if wordSummary}<p class="text-base font-semibold text-ok" role="status">{wordSummary}</p>{/if}
        <div class="sticky bottom-0 flex flex-wrap items-center gap-2 border-t border-line bg-paper py-3">
          <Button variant="primary" icon={saving ? LoaderCircle : Save} label={saving ? t.staged.approving : t.staged.approve(chosen.length)} disabled={saving || chosen.length === 0} onclick={() => void approveWord()} />
          <Button variant="ghost" label={t.closeAfter} onclick={close} />
        </div>
      {/if}
    {/if}
  </div>
</Modal>
