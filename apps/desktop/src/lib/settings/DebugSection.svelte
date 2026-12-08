<!--
  Beállítások → Hibakeresés: the last AI calls of this app run (router ring buffer, ADR-017) for testing prompts and
  response formats. Developer-facing, but still Hungarian copy; nothing here is needed in normal work.
-->
<script lang="ts">
  import ChevronDown from "@lucide/svelte/icons/chevron-down";
  import ChevronRight from "@lucide/svelte/icons/chevron-right";
  import RefreshCw from "@lucide/svelte/icons/refresh-cw";
  import Trash2 from "@lucide/svelte/icons/trash-2";
  import { onDestroy, onMount } from "svelte";

  import { api } from "../api/commands";
  import type { AiCallRecord } from "../bindings/AiCallRecord";
  import Button from "../components/Button.svelte";
  import Checkbox from "../components/Checkbox.svelte";
  import { hu } from "../i18n/hu";
  import { callSummary, formatDuration, formatTime, prettyData } from "./debug-logic";

  const t = hu.settings.debug;

  let records: AiCallRecord[] = $state([]);
  let loading = $state(false);
  let failed = $state(false);
  let auto = $state(true);
  let open: Record<string, boolean> = $state({});

  async function load(): Promise<void> {
    loading = true;
    try {
      // Newest first.
      records = (await api.aiDebugLog()).slice().reverse();
      failed = false;
    } catch {
      failed = true;
    } finally {
      loading = false;
    }
  }

  async function clear(): Promise<void> {
    try {
      await api.aiDebugClear();
      records = [];
      open = {};
    } catch {
      failed = true;
    }
  }

  let timer: ReturnType<typeof setInterval> | undefined;
  onMount(() => {
    void load();
    timer = setInterval(() => {
      if (auto && !loading) void load();
    }, 3000);
  });
  onDestroy(() => clearInterval(timer));

  const summary = $derived(callSummary(records));
</script>

<section class="flex flex-col gap-4 px-8 py-6">
  <div>
    <h3 class="text-2xl font-bold text-ink">{t.title}</h3>
    <p class="mt-1 max-w-3xl text-base text-ink-muted">{t.intro}</p>
  </div>

  <div class="flex flex-wrap items-center gap-3">
    <Button variant="secondary" icon={RefreshCw} label={t.refresh} onclick={() => void load()} />
    <Button variant="secondary" icon={Trash2} label={t.clear} disabled={records.length === 0} onclick={() => void clear()} />
    <Checkbox label={t.auto} checked={auto} onchange={(v) => (auto = v)} />
    <span class="ml-auto text-base text-ink-muted tabular-nums" aria-live="polite">
      {t.summary(summary.calls, summary.failed, summary.input, summary.output, summary.thinking)}
    </span>
  </div>

  {#if failed}
    <p class="rounded-control border border-warn-ink px-3 py-2 text-base text-warn-ink">{t.loadFailed}</p>
  {/if}

  {#if records.length === 0}
    <p class="rounded-card border border-line bg-archive px-4 py-6 text-center text-base text-ink-muted">{t.empty}</p>
  {:else}
    <div class="overflow-hidden rounded-card border border-line">
      <table class="w-full table-fixed border-collapse text-sm text-ink">
        <thead class="bg-archive text-left">
          <tr>
            <th class="w-8 px-2 py-2"><span class="sr-only">{t.expand}</span></th>
            <th class="w-20 px-2 py-2 font-semibold">{t.col.time}</th>
            <th class="w-44 px-2 py-2 font-semibold">{t.col.task}</th>
            <th class="px-2 py-2 font-semibold">{t.col.model}</th>
            <th class="w-20 px-2 py-2 text-right font-semibold">{t.col.duration}</th>
            <th class="w-48 px-2 py-2 text-right font-semibold">{t.col.tokens}</th>
            <th class="w-32 px-2 py-2 font-semibold">{t.col.result}</th>
          </tr>
        </thead>
        <tbody>
          {#each records as r (String(r.id))}
            {@const key = String(r.id)}
            {@const isOpen = open[key] ?? false}
            <tr class="border-t border-line align-top hover:bg-archive">
              <td class="px-2 py-1.5">
                <button
                  type="button"
                  class="inline-flex size-6 items-center justify-center rounded-control text-ink-muted hover:bg-desk"
                  aria-expanded={isOpen}
                  aria-label={isOpen ? t.collapse : t.expand}
                  title={isOpen ? t.collapse : t.expand}
                  onclick={() => (open[key] = !isOpen)}
                >
                  {#if isOpen}<ChevronDown size={15} aria-hidden="true" />{:else}<ChevronRight size={15} aria-hidden="true" />{/if}
                </button>
              </td>
              <td class="px-2 py-1.5 tabular-nums">{formatTime(r.started_at_ms)}</td>
              <td class="truncate px-2 py-1.5" title={r.prompt_id}>
                {t.tasks[r.task as keyof typeof t.tasks] ?? r.task}{#if r.kind !== "complete"} · {t.kinds[r.kind]}{/if}{#if r.attempt != null} · {t.attempt(r.attempt)}{/if}
              </td>
              <td class="truncate px-2 py-1.5" title={r.model}>{r.model}{#if r.fallback} · {t.fallback}{/if}</td>
              <td class="px-2 py-1.5 text-right tabular-nums">{formatDuration(r.duration_ms)}</td>
              <td class="px-2 py-1.5 text-right tabular-nums" title={t.tokensTitle}>
                {r.input_tokens} / {r.output_tokens}{#if r.thinking_tokens > 0} / {r.thinking_tokens}{/if}{#if r.cached_input_tokens > 0} ({t.cached(r.cached_input_tokens)}){/if}
              </td>
              <td class="px-2 py-1.5">
                {#if r.error}
                  <span class="font-semibold text-warn-ink">{r.error}</span>
                {:else}
                  <span class="text-ok">{t.ok}</span>{#if r.validation_errors.length > 0}<span class="text-warn-ink"> · {t.invalid}</span>{/if}
                {/if}
              </td>
            </tr>
            {#if isOpen}
              <tr class="border-t border-line bg-paper">
                <td></td>
                <td colspan="6" class="px-2 pt-2 pb-4">
                  <dl class="grid grid-cols-[10rem_minmax(0,1fr)] gap-x-3 gap-y-1 text-sm">
                    <dt class="text-ink-muted">{t.detail.prompt}</dt><dd class="font-mono">{r.prompt_id}</dd>
                    <dt class="text-ink-muted">{t.detail.thinking}</dt><dd>{r.thinking}</dd>
                    <dt class="text-ink-muted">{t.detail.finish}</dt><dd>{r.finish_reason ?? "–"}{#if r.http_status} · {r.http_status}{/if}</dd>
                  </dl>
                  {#if r.validation_errors.length > 0}
                    <h4 class="mt-3 text-sm font-semibold text-warn-ink">{t.detail.validation}</h4>
                    <ul class="ml-5 list-disc text-sm">
                      {#each r.validation_errors as v, i (i)}<li class="font-mono">{v}</li>{/each}
                    </ul>
                  {/if}
                  {#each [{ label: t.detail.request, text: r.user_text }, { label: t.detail.response, text: r.response_text }, { label: t.detail.parsed, text: prettyData(r.parsed_json) }] as part (part.label)}
                    {#if part.text}
                      <h4 class="mt-3 text-sm font-semibold">{part.label}</h4>
                      <pre class="mt-1 max-h-72 overflow-auto rounded-control border border-line bg-archive p-2 font-mono text-xs whitespace-pre-wrap break-words">{part.text}</pre>
                    {/if}
                  {/each}
                </td>
              </tr>
            {/if}
          {/each}
        </tbody>
      </table>
    </div>
  {/if}
</section>
