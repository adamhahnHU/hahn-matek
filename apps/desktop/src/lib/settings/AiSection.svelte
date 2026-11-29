<!--
  Settings → Mesterséges intelligencia (ADR-009): per-tier model choice with Hungarian descriptions, connection
  test, Takarékos mód / automatic fallback, and access keys per provider (never echoed back once saved).
  Changes save immediately.
-->
<script lang="ts">
  import Check from "@lucide/svelte/icons/check";
  import KeyRound from "@lucide/svelte/icons/key-round";
  import PlugZap from "@lucide/svelte/icons/plug-zap";
  import RefreshCw from "@lucide/svelte/icons/refresh-cw";
  import Trash from "@lucide/svelte/icons/trash";
  import { onMount } from "svelte";
  import { SvelteMap } from "svelte/reactivity";

  import { api } from "../api/commands";
  import type { AiSettings } from "../bindings/AiSettings";
  import type { AiSettingsView } from "../bindings/AiSettingsView";
  import type { ConnectionResult } from "../bindings/ConnectionResult";
  import type { ModelOption } from "../bindings/ModelOption";
  import type { ProviderKind } from "../bindings/ProviderKind";
  import type { Tier } from "../bindings/Tier";
  import type { TierConfig } from "../bindings/TierConfig";
  import Button from "../components/Button.svelte";
  import Checkbox from "../components/Checkbox.svelte";
  import { errorText } from "../errors";
  import { hu } from "../i18n/hu";
  import { ui } from "../state/ui.svelte";
  import { modelText } from "./ai";

  const t = hu.settings.ai;
  const PROVIDERS: ProviderKind[] = ["gemini", "open_ai_compatible", "anthropic"];

  let view = $state<AiSettingsView | null>(null);
  let loadError = $state<unknown>(null);
  let savedFlash = $state(false);
  const testing = new SvelteMap<Tier, boolean>();
  const results = new SvelteMap<Tier, ConnectionResult>();
  const keyDrafts = new SvelteMap<ProviderKind, string>();
  const replacing = new SvelteMap<ProviderKind, boolean>();
  const confirmDelete = new SvelteMap<ProviderKind, boolean>();
  let flashTimer: ReturnType<typeof setTimeout> | undefined;

  onMount(() => {
    api.getAiSettings().then(
      (v) => (view = v),
      (e) => (loadError = e),
    );
  });

  const tiers = $derived<{ tier: Tier; title: string; hint: string; fallback: TierConfig | undefined }[]>(
    view
      ? [
          { tier: "fast", title: t.tierFast, hint: t.tierFastHint, fallback: view.settings.fast_fallback },
          { tier: "reasoning", title: t.tierReasoning, hint: t.tierReasoningHint, fallback: view.settings.reasoning_fallback },
        ]
      : [],
  );

  function current(tier: Tier): TierConfig | undefined {
    return view ? (tier === "fast" ? view.settings.fast : view.settings.reasoning) : undefined;
  }

  function isCurrent(m: ModelOption): boolean {
    const c = current(m.tier);
    return !!c && c.model === m.model && c.provider === m.provider;
  }

  function keyConfigured(p: ProviderKind): boolean {
    return !!view?.keys.find((k) => k.provider === p)?.configured;
  }

  async function save(next: AiSettings) {
    if (!view) return;
    const prev = view;
    view = { ...view, settings: next };
    try {
      view = await api.saveAiSettings(next);
      results.clear();
      savedFlash = true;
      clearTimeout(flashTimer);
      flashTimer = setTimeout(() => (savedFlash = false), 1800);
    } catch (e) {
      view = prev;
      ui.toast("error", errorText(e));
    }
  }

  function pick(m: ModelOption) {
    if (!view || isCurrent(m)) return;
    const c = current(m.tier)!;
    const cfg: TierConfig = { provider: m.provider, base_url: m.base_url, model: m.model, timeout_secs: c.timeout_secs };
    void save(m.tier === "fast" ? { ...view.settings, fast: cfg } : { ...view.settings, reasoning: cfg });
  }

  async function test(tier: Tier) {
    testing.set(tier, true);
    results.delete(tier);
    try {
      results.set(tier, await api.testAiConnection(tier));
    } catch (e) {
      ui.toast("error", errorText(e));
    } finally {
      testing.delete(tier);
    }
  }

  async function setKey(p: ProviderKind, key: string | null) {
    try {
      view = await api.setApiKey(p, key);
      keyDrafts.delete(p);
      replacing.delete(p);
      confirmDelete.delete(p);
      results.clear();
      ui.toast("ok", key ? t.keyStored : t.keyDeleted);
    } catch (e) {
      ui.toast("error", errorText(e));
    }
  }

  const resultTone: Record<ConnectionResult, string> = {
    ok: "border-ok bg-ok-bg text-ok",
    key_missing: "border-line-strong bg-archive text-ink",
    invalid_key: "border-line-strong bg-archive text-ink",
    offline: "border-line-strong bg-archive text-ink",
    timeout: "border-line-strong bg-archive text-ink",
    model_not_found: "border-line-strong bg-archive text-ink",
    quota: "border-line-strong bg-archive text-ink",
    server_error: "border-line-strong bg-archive text-ink",
  };
</script>

<section class="max-w-4xl px-8 py-6">
  <div class="flex items-baseline gap-4">
    <h3 class="text-2xl font-bold text-ink">{t.title}</h3>
    {#if savedFlash}<span class="inline-flex items-center gap-1 text-base font-semibold text-ok" role="status"><Check size={16} aria-hidden="true" />{t.saved}</span>{/if}
  </div>
  <p class="mt-2 text-base text-ink-muted">{t.intro}</p>
  {#if !ui.online}
    <p class="mt-3 rounded-control border border-warn-line bg-warn-bg px-3 py-2 text-base text-warn-ink" role="status">{t.offlineNote}</p>
  {/if}
  {#if view && !view.keys.some((k) => k.configured)}
    <p class="mt-3 rounded-control border border-line-strong bg-archive px-3 py-2 text-base text-ink" role="note">{t.noKeysNote}</p>
  {/if}

  {#if loadError}
    <div class="mt-5 flex items-center gap-3" role="alert">
      <p class="text-base text-ink">{errorText(loadError)}</p>
      <Button variant="secondary" icon={RefreshCw} label={hu.actions.retry} onclick={() => { loadError = null; api.getAiSettings().then((v) => (view = v), (e) => (loadError = e)); }} />
    </div>
  {:else if !view}
    <p class="mt-5 text-base text-ink-muted" role="status">{t.loading}</p>
  {:else}
    {#each tiers as tr (tr.tier)}
      <div class="mt-6 border-t border-line pt-5">
        <h4 class="text-lg font-bold text-ink">{tr.title}</h4>
        <p class="mt-0.5 text-base text-ink-muted">{tr.hint}</p>

        <div class="mt-3 flex flex-col gap-1.5" role="radiogroup" aria-label={tr.title}>
          {#each view.models.filter((m) => m.tier === tr.tier) as m (m.provider + m.model)}
            {@const on = isCurrent(m)}
            {@const txt = modelText(m.model)}
            {@const locked = m.provider === "open_ai_compatible" && !on && !keyConfigured(m.provider)}
            <button
              type="button"
              role="radio"
              aria-checked={on}
              aria-disabled={locked}
              disabled={locked}
              class="flex items-start gap-3 rounded-control border px-3 py-2 text-left transition-colors disabled:cursor-not-allowed disabled:opacity-60 {on ? 'border-primary bg-primary-subtle' : 'border-line bg-paper hover:border-line-strong'}"
              onclick={() => pick(m)}
            >
              <span style:border-radius="50%" class="mt-1 flex size-4 shrink-0 items-center justify-center border {on ? 'border-primary' : 'border-line-strong'}" aria-hidden="true">
                {#if on}<span class="size-2 bg-primary" style:border-radius="50%"></span>{/if}
              </span>
              <span class="min-w-0 flex-1">
                <span class="flex flex-wrap items-center gap-x-2">
                  <span class="text-base font-semibold text-ink">{txt.name}</span>
                  {#if m.role === "primary"}<span class="rounded-control border border-primary px-1.5 text-sm font-semibold text-primary">{t.recommended}</span>{/if}
                  {#if m.role === "fallback"}<span class="rounded-control border border-line-strong px-1.5 text-sm text-ink-muted">{t.fallbackRole}</span>{/if}
                  {#if !m.vision && tr.tier === "fast"}<span class="text-sm text-ink-muted">{t.noVision}</span>{/if}
                </span>
                <span class="block text-base text-ink-muted">{txt.desc}{!m.vision && tr.tier !== "fast" ? ` (${t.noVision.toLowerCase()})` : ""}{locked ? ` ${t.needsKeyFirst}` : ""}</span>
              </span>
            </button>
          {/each}
        </div>

        {#if tr.fallback}
          <p class="mt-2 text-sm text-ink-muted"><span class="font-semibold">{t.fallbackModel}:</span> {modelText(tr.fallback.model).name}. {t.fallbackInfo}</p>
        {/if}

        <div class="mt-3 flex flex-wrap items-center gap-3">
          <Button variant="secondary" icon={PlugZap} label={testing.get(tr.tier) ? t.testing : t.test} disabled={!!testing.get(tr.tier) || !ui.online} onclick={() => test(tr.tier)} />
          {#if results.has(tr.tier)}
            {@const r = results.get(tr.tier)!}
            <p class="rounded-control border px-3 py-1.5 text-base {resultTone[r]}" role="status">{t.results[r]}</p>
          {/if}
        </div>
      </div>
    {/each}

    <div class="mt-6 border-t border-line pt-5">
      <h4 class="text-lg font-bold text-ink">{t.options}</h4>
      <div class="mt-3 flex flex-col gap-3">
        <div>
          <Checkbox checked={view.settings.budget_mode} label={t.budget} onchange={(v) => view && save({ ...view.settings, budget_mode: v })} />
          <p class="mt-0.5 ml-7 text-base text-ink-muted">{t.budgetHint}</p>
        </div>
        <div>
          <Checkbox checked={view.settings.allow_fallback} label={t.fallback} onchange={(v) => view && save({ ...view.settings, allow_fallback: v })} />
          <p class="mt-0.5 ml-7 text-base text-ink-muted">{t.fallbackHint}</p>
        </div>
      </div>
    </div>

    <div class="mt-6 border-t border-line pt-5">
      <h4 class="text-lg font-bold text-ink">{t.keys}</h4>
      <p class="mt-0.5 text-base text-ink-muted">{t.keysIntro}</p>
      {#if !view.keyring_available}
        <p class="mt-2 rounded-control border border-line-strong bg-archive px-3 py-2 text-base text-ink" role="note">{t.keyringMissing}</p>
      {/if}

      <div class="mt-3 flex flex-col">
        {#each PROVIDERS as p (p)}
          {@const configured = keyConfigured(p)}
          {@const name = t.providers[p]}
          <div class="flex flex-wrap items-center gap-x-4 gap-y-2 border-b border-line py-3 last:border-b-0">
            <span class="w-48 shrink-0 text-base font-semibold text-ink">{name}</span>
            {#if configured && !replacing.get(p)}
              <span class="inline-flex items-center gap-1.5 text-base text-ok"><Check size={16} aria-hidden="true" />{t.keySaved}</span>
              {#if confirmDelete.get(p)}
                <div class="flex w-full flex-wrap items-center gap-3 rounded-control border border-danger bg-danger-bg px-3 py-2">
                  <p class="flex-1 text-base text-danger">{t.keyDeleteConfirm}</p>
                  <Button variant="danger" icon={Trash} label={t.keyDeleteYes} onclick={() => setKey(p, null)} />
                  <Button variant="ghost" label={hu.actions.cancel} onclick={() => confirmDelete.delete(p)} />
                </div>
              {:else}
                <div class="ml-auto flex gap-2">
                  <Button variant="secondary" icon={RefreshCw} label={t.keyReplace} onclick={() => replacing.set(p, true)} />
                  <Button variant="danger" icon={Trash} label={t.keyDelete} onclick={() => confirmDelete.set(p, true)} />
                </div>
              {/if}
            {:else}
              <form
                class="flex min-w-[18rem] flex-1 items-center gap-2"
                onsubmit={(e) => {
                  e.preventDefault();
                  const k = keyDrafts.get(p)?.trim();
                  if (k) void setKey(p, k);
                }}
              >
                <input
                  type="password"
                  autocomplete="off"
                  spellcheck="false"
                  aria-label={t.keyLabel(name)}
                  placeholder={configured ? t.keyPlaceholder : `${t.keyMissing} — ${t.keyPlaceholder.toLowerCase()}`}
                  class="h-9 min-w-0 flex-1 rounded-control border border-line-strong bg-paper px-2.5 text-base text-ink placeholder:text-ink-muted hover:border-ink-muted"
                  value={keyDrafts.get(p) ?? ""}
                  oninput={(e) => keyDrafts.set(p, e.currentTarget.value)}
                />
                <Button type="submit" variant="secondary" icon={KeyRound} label={t.keySave} disabled={!keyDrafts.get(p)?.trim()} />
                {#if replacing.get(p)}<Button variant="ghost" label={hu.actions.cancel} onclick={() => { replacing.delete(p); keyDrafts.delete(p); }} />{/if}
              </form>
            {/if}
          </div>
        {/each}
      </div>
    </div>
  {/if}
</section>
