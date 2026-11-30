<!--
  A version generated from another one (SPEC §5.6 Pipeline A): progress, then blocks mirroring the source tasks,
  each with its verification badge ("Ellenőrizve" / amber "Kézi ellenőrzés javasolt"), per-task regeneration and
  the parity badge.
-->
<script lang="ts">
  import CircleCheck from "@lucide/svelte/icons/circle-check";
  import LoaderCircle from "@lucide/svelte/icons/loader-circle";
  import Sparkles from "@lucide/svelte/icons/sparkles";
  import TriangleAlert from "@lucide/svelte/icons/triangle-alert";

  import Button from "../components/Button.svelte";
  import { hu } from "../i18n/hu";
  import { sheet } from "../state/sheet.svelte";
  import { ai } from "./ai.svelte";
  import AiNotice from "./AiNotice.svelte";
  import PaperHeader from "./PaperHeader.svelte";
  import ProblemBlock from "./ProblemBlock.svelte";
  import { sourceIndex } from "./sheet-logic";
  import VersionBar from "./VersionBar.svelte";

  let { group }: { group: number } = $props();

  const g = hu.editor.versions;
  const label = $derived(sheet.label(group));
  const self = $derived(sheet.groups[group]);
  const src = $derived(sourceIndex(sheet.groups, group));
  const a = $derived(sheet.items(src));
  const b = $derived(self?.items ?? []);
  const orphans = $derived(b.filter((x) => !x.pair_id || !a.some((y) => y.id === x.pair_id)));
  const parity = $derived(self ? sheet.parity[self.id] : undefined);
  const outlierNumbers = $derived(
    parity
      ? parity.outliers
          .map((id) => b.findIndex((x) => x.id === id))
          .filter((i) => i >= 0)
          .map((i) => `${i + 1}.`)
      : [],
  );
  const reason = $derived(ai.unavailable);
  const running = $derived(ai.versionRun?.target === group);
</script>

<div class="hm-sheet-width mb-4 flex flex-col gap-3">
  <AiNotice />

  {#if running}
    <div class="flex items-center gap-3 rounded-card border border-line bg-paper px-4 py-3" role="status" aria-live="polite">
      <LoaderCircle size={20} class="hm-spin shrink-0 text-primary" aria-hidden="true" />
      <div class="flex-1">
        <p class="text-base font-semibold text-ink">{g.generating(label)}</p>
        <p class="text-sm text-ink-muted">
          {ai.progress && ai.progress.done > 0 ? g.progress(ai.progress.done, ai.progress.total) : g.progressStart(a.length)}
        </p>
      </div>
      {#if ai.progress}
        <div class="h-1.5 w-40 overflow-hidden rounded-control bg-desk" aria-hidden="true">
          <div class="h-full bg-primary transition-[width]" style:width="{Math.max(6, (ai.progress.done / Math.max(1, ai.progress.total)) * 100)}%"></div>
        </div>
      {/if}
    </div>
  {/if}

  <VersionBar {group}>
    {#if !running && b.length > 0}
      {#if parity}
        {#if parity.balanced && outlierNumbers.length === 0}
          <span class="inline-flex items-center gap-2 rounded-control border border-ok bg-ok-bg px-3 py-1.5 text-base text-ok" role="status">
            <CircleCheck size={17} aria-hidden="true" />{g.parityOk}
          </span>
        {:else}
          <span class="inline-flex flex-1 items-start gap-2 rounded-control border border-warn-line bg-warn-bg px-3 py-1.5 text-base text-warn-ink" role="status">
            <TriangleAlert size={17} class="mt-0.5 shrink-0" aria-hidden="true" />
            {outlierNumbers.length ? g.parityWarn(outlierNumbers.join(", ")) : g.parityWarnGeneric}
          </span>
        {/if}
      {/if}
      {#if ai.confirmRegenerate === group}
        <span class="text-base text-ink" role="alert">{g.confirmRegenerateAll}</span>
        <Button variant="primary" icon={Sparkles} label={g.confirmYes} title={reason ?? undefined} disabled={!!reason} onclick={() => void ai.regenerateVersion(group)} />
        <Button variant="ghost" label={hu.actions.cancel} onclick={() => (ai.confirmRegenerate = null)} />
      {:else}
        <Button variant="secondary" icon={Sparkles} label={g.regenerateAll} title={reason ?? undefined} disabled={!!reason || a.length === 0 || ai.versionBusy} onclick={() => (ai.confirmRegenerate = group)} />
      {/if}
    {/if}
  </VersionBar>
</div>

<div class="hm-sheet" role="region" aria-label={label ? hu.editor.tabs.version(label) : hu.editor.tabs.sheet}>
  <PaperHeader ws={sheet.ws} {label} {group} />

  {#if b.length === 0 && !running}
    <div class="mt-10 flex flex-col items-center gap-4 rounded-card border border-dashed border-line-strong px-6 py-12 text-center">
      <h3 class="text-lg font-semibold text-ink">{g.emptyTitle}</h3>
      {#if a.length}
        <Button
          variant="primary"
          icon={Sparkles}
          label={g.regenerateAll}
          title={reason ?? undefined}
          disabled={!!reason || ai.versionBusy}
          onclick={() => void ai.regenerateVersion(group)}
        />
        {#if reason}<p class="text-sm text-ink-muted">{reason}</p>{/if}
      {/if}
    </div>
  {:else}
    <div class="mt-6 flex flex-col gap-7" class:hm-two-col={sheet.ws.doc.layout.two_columns} class:block={sheet.ws.doc.layout.two_columns}>
      {#each a as aItem, i (aItem.id)}
        {@const pair = sheet.pairIn(group, aItem.id)}
        {@const busyKey = `${group}:${aItem.id}`}
        <div class:mb-7={sheet.ws.doc.layout.two_columns}>
          {#if pair}
            <ProblemBlock
              {group}
              item={pair}
              index={i}
              total={a.length}
              reorderable={false}
              regenerating={ai.pairBusy.has(busyKey)}
              onregenerate={reason ? undefined : () => void ai.regeneratePair(group, aItem.id)}
            />
          {:else}
            <section class="rounded-card border border-dashed border-line-strong px-4 py-3" data-item-id={aItem.id}>
              <h3 class="font-paper text-lg font-bold text-ink">{hu.editor.paper.task(i + 1)}</h3>
              <p class="mt-1 text-base {sheet.stalePairs[aItem.id] ? 'text-warn-ink' : 'text-ink-muted'}">
                {sheet.stalePairs[aItem.id] ? g.stalePair : g.missingPair}
              </p>
              <div class="mt-2">
                <Button
                  variant="secondary"
                  icon={ai.pairBusy.has(busyKey) ? LoaderCircle : Sparkles}
                  label={g.makePair}
                  title={reason ?? undefined}
                  disabled={!!reason || ai.pairBusy.has(busyKey)}
                  onclick={() => void ai.regeneratePair(group, aItem.id)}
                />
              </div>
            </section>
          {/if}
        </div>
      {/each}
      {#each orphans as o, j (o.id)}
        <ProblemBlock {group} item={o} index={a.length + j} total={a.length + orphans.length} reorderable={false}>
          {#snippet notice()}
            <p class="mt-1 text-sm text-ink-muted">{g.orphan}</p>
          {/snippet}
        </ProblemBlock>
      {/each}
    </div>
  {/if}
</div>
