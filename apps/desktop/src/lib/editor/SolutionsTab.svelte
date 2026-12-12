<!--
  Modellmegoldás (SPEC §5.6 Pipeline B): version picker (with ≥ 2 versions); each task with its number, a compact statement and the
  solution on paper (from the bank copy or generated). Missing solutions get "Megoldás készítése (AI)", which first
  asks for the level (megoldókulcs, javítási útmutató, részletes; ADR-032); solutions are edited with the same visual
  editor.
-->
<script lang="ts">
  import LoaderCircle from "@lucide/svelte/icons/loader-circle";
  import BookCheck from "@lucide/svelte/icons/book-check";
  import Pencil from "@lucide/svelte/icons/pencil";
  import RefreshCw from "@lucide/svelte/icons/refresh-cw";
  import Sparkles from "@lucide/svelte/icons/sparkles";

  import Button from "../components/Button.svelte";
  import SegmentedControl from "../components/SegmentedControl.svelte";
  import DocView from "../doc/DocView.svelte";
  import GuideTable from "../erettsegi/GuideTable.svelte";
  import { hu } from "../i18n/hu";
  import { printPrefs } from "../state/print-prefs.svelte";
  import { sheet } from "../state/sheet.svelte";
  import { ai } from "./ai.svelte";
  import AiNotice from "./AiNotice.svelte";
  import EditableDoc from "./EditableDoc.svelte";
  import PaperHeader from "./PaperHeader.svelte";
  import SolutionLevelChoice from "./SolutionLevelChoice.svelte";
  import { isDocEmpty } from "./sheet-logic";
  import AnswerSpacePreview from "./answer/AnswerSpacePreview.svelte";
  import { keyedBlocks } from "./answer-space";
  import { partLabel } from "./answer-parts";

  const s = hu.editor.solutions;
  const group = $derived(sheet.solutionsGroup);
  const items = $derived(sheet.items(group));
  const missing = $derived(items.filter((i) => isDocEmpty(i.solution_doc) && i.scoring_guide == null).length);
  const reason = $derived(ai.unavailable);
  const compactStatements = $derived(printPrefs.prefs.compact_solution_statements);
  const choice = $derived(ai.solutionChoice);
  const choosingAll = $derived(choice?.kind === "all" && choice.group === group);
  const choosing = (id: string) => choice?.kind === "one" && choice.group === group && choice.id === id;
</script>

<div class="hm-sheet-width mb-4 flex flex-col gap-3">
  <div class="flex flex-wrap items-center gap-3">
    {#if sheet.groups.length > 1}
      <SegmentedControl
        label={s.groupSwitch}
        value={String(group)}
        options={sheet.groups.map((_, i) => ({ value: String(i), label: hu.editor.tabs.version(sheet.label(i) ?? "") }))}
        onchange={(v: string) => {
          sheet.stopEditing();
          sheet.solutionsGroup = Number(v);
        }}
      />
    {/if}
    {#if items.length > 0}
      <SegmentedControl
        label={s.statementSwitch}
        value={compactStatements ? "compact" : "full"}
        options={[
          { value: "full", label: s.statementFull },
          { value: "compact", label: s.statementCompact },
        ]}
        onchange={(v: string) => {
          printPrefs.update((p) => {
            p.compact_solution_statements = v === "compact";
          });
        }}
      />
    {/if}
    <span class="ml-auto"></span>
    {#if ai.solutionsRun}
      <span class="inline-flex items-center gap-2 text-base text-ink" role="status" aria-live="polite">
        <LoaderCircle size={18} class="hm-spin text-primary" aria-hidden="true" />{s.progress(ai.solutionsRun.done, ai.solutionsRun.total)}
      </span>
    {:else if items.length && missing === 0}
      <span class="text-base text-ink-muted">{s.allDone}</span>
    {:else if items.length}
      <Button
        variant="primary"
        icon={Sparkles}
        label={s.generateAll}
        title={reason ?? s.generateAllTitle}
        disabled={!!reason}
        onclick={() => ai.chooseSolutionLevel({ kind: "all", group })}
      />
    {/if}
  </div>
  {#if choosingAll && !ai.solutionsRun && missing > 0}
    <SolutionLevelChoice
      current={ai.solutionLevel}
      count={missing}
      onpick={(level) => void ai.runSolutionChoice(level)}
      oncancel={() => (ai.solutionChoice = null)}
    />
  {/if}
  {#if reason && missing > 0}<p class="text-sm text-ink-muted">{reason}</p>{/if}
  <AiNotice />
</div>

{#snippet levelChoice()}
  <SolutionLevelChoice
    current={ai.solutionLevel}
    onpick={(level) => void ai.runSolutionChoice(level)}
    oncancel={() => (ai.solutionChoice = null)}
  />
{/snippet}

<div class="hm-sheet" role="region" aria-label={hu.editor.tabs.solutions}>
  <PaperHeader ws={sheet.ws} label={sheet.label(group)} {group} solutions />

  {#if items.length === 0}
    <p class="mt-10 text-center text-body text-ink-muted">{s.empty}</p>
  {:else}
    <div class="mt-6 flex flex-col gap-8">
      {#each items as item, i (item.id)}
        {@const busy = ai.solutionBusy.has(item.id)}
        {@const editingIt = sheet.isEditing(group, item.id, "solution_doc")}
        {@const keyed = keyedBlocks(item.answers)}
        <article class="flex flex-col gap-2" data-hm-keep-editing={editingIt ? "" : undefined}>
          <header class="flex items-baseline gap-2">
            <h3 class="shrink-0 whitespace-nowrap font-paper text-lg font-bold text-ink">{hu.editor.paper.task(i + 1)}</h3>
            {#if item.points != null}<span class="font-paper text-lg text-ink">({hu.editor.paper.points(item.points)})</span>{/if}
            {#if item.meta.source_label}<span class="ml-1 truncate text-sm text-ink-muted">{item.meta.source_label}</span>{/if}
          </header>
          <div class="border-l-2 border-line pl-3 {compactStatements ? 'text-ink-muted' : ''}">
            <DocView
              doc={item.content_doc}
              figures={item.diagrams}
              variant={compactStatements ? "card" : "paper"}
              clamp={compactStatements ? 3 : 0}
              hideFigures={compactStatements}
            />
          </div>

          {#if keyed.length}
            <div data-hm-answer-keys>
              <p class="mb-1.5 text-sm font-semibold tracking-caps text-ink-muted uppercase">{s.keys}</p>
              {#each keyed as block, k (k)}
                <div class="flex items-start gap-2">
                  {#if block.part !== null}<span class="mt-3 font-paper text-body font-semibold text-ink">{partLabel(block.part)}</span>{/if}
                  <div class="min-w-0 flex-1"><AnswerSpacePreview space={block.space} filled /></div>
                </div>
              {/each}
            </div>
          {/if}

          {#if item.scoring_guide}
            <div>
              <p class="mb-1.5 inline-flex items-center gap-1.5 text-sm font-semibold tracking-caps text-ink-muted uppercase" title={hu.erettsegi.officialExistsHint}>
                <BookCheck size={15} class="text-primary" aria-hidden="true" />{hu.erettsegi.officialHeading}
              </p>
              <GuideTable guide={item.scoring_guide} figures={item.diagrams} variant="paper" />
            </div>
            <div class="flex flex-wrap gap-1 border-t border-dashed border-line pt-2">
              <Button
                variant="ghost"
                icon={busy ? LoaderCircle : RefreshCw}
                label={hu.erettsegi.override}
                title={reason ?? hu.erettsegi.officialExistsHint}
                disabled={!!reason || busy}
                onclick={() => {
                  if (window.confirm(hu.erettsegi.overrideConfirm)) ai.chooseSolutionLevel({ kind: "one", group, id: item.id, force: true });
                }}
              />
            </div>
            {#if choosing(item.id)}
              {@render levelChoice()}
            {/if}
          {:else if isDocEmpty(item.solution_doc) && !editingIt}
            <div class="flex flex-wrap items-center gap-3 rounded-control border border-dashed border-line-strong px-3 py-2.5">
              {#if choosing(item.id) && !busy}
                {@render levelChoice()}
              {:else if busy}
                <span class="inline-flex items-center gap-2 text-base text-ink" role="status">
                  <LoaderCircle size={18} class="hm-spin text-primary" aria-hidden="true" />{s.generating}
                </span>
              {:else}
                <span class="text-base text-ink-muted">{keyed.length ? s.missingBesidesKeys : s.missing}</span>
                <span class="ml-auto"></span>
                <Button variant="secondary" icon={Pencil} label={s.edit} onclick={() => sheet.startEditing({ group, itemId: item.id, field: "solution_doc" })} />
                <Button
                  variant="secondary"
                  icon={Sparkles}
                  label={s.generateOne}
                  title={reason ?? undefined}
                  disabled={!!reason}
                  onclick={() => ai.chooseSolutionLevel({ kind: "one", group, id: item.id, force: false })}
                />
              {/if}
            </div>
          {:else}
            <div>
              <p class="mb-1.5 text-sm font-semibold tracking-caps text-ink-muted uppercase">{s.solution}</p>
              <EditableDoc {group} {item} field="solution_doc" placeholder={s.missing} label="{s.solution} — {hu.editor.paper.task(i + 1)}" />
            </div>
            <div class="flex flex-wrap gap-1 border-t border-dashed border-line pt-2">
              {#if !editingIt}
                <Button variant="secondary" icon={Pencil} label={s.edit} onclick={() => sheet.startEditing({ group, itemId: item.id, field: "solution_doc" })} />
              {/if}
              <Button
                variant="ghost"
                icon={busy ? LoaderCircle : RefreshCw}
                label={s.regenerateOne}
                title={reason ?? undefined}
                disabled={!!reason || busy}
                onclick={() => ai.chooseSolutionLevel({ kind: "one", group, id: item.id, force: false })}
              />
            </div>
            {#if choosing(item.id) && !busy}
              {@render levelChoice()}
            {/if}
          {/if}
        </article>
      {/each}
    </div>
  {/if}
</div>
