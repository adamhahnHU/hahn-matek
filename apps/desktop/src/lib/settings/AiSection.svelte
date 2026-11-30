<!--
  Settings → Mesterséges intelligencia (ADR-009). Owner-facing: one model select per tier (exact model ids), a
  fallback select, an inline "Új modell hozzáadása" form for any vendor, and key fields per vendor/host.
  Changes save immediately.
-->
<script lang="ts">
  import Check from "@lucide/svelte/icons/check";
  import KeyRound from "@lucide/svelte/icons/key-round";
  import Plus from "@lucide/svelte/icons/plus";
  import PlugZap from "@lucide/svelte/icons/plug-zap";
  import RefreshCw from "@lucide/svelte/icons/refresh-cw";
  import Trash from "@lucide/svelte/icons/trash";
  import { onMount } from "svelte";
  import { SvelteMap } from "svelte/reactivity";

  import { api } from "../api/commands";
  import type { AiSettings } from "../bindings/AiSettings";
  import type { AiSettingsView } from "../bindings/AiSettingsView";
  import type { ConnectionResult } from "../bindings/ConnectionResult";
  import type { KeyStatus } from "../bindings/KeyStatus";
  import type { Tier } from "../bindings/Tier";
  import type { TierConfig } from "../bindings/TierConfig";
  import Button from "../components/Button.svelte";
  import Checkbox from "../components/Checkbox.svelte";
  import Select from "../components/Select.svelte";
  import TextField from "../components/TextField.svelte";
  import { errorText } from "../errors";
  import { hu } from "../i18n/hu";
  import { ui } from "../state/ui.svelte";
  import { type DraftErrors, type ModelDraft, type ModelEntry, VENDOR_URL, VENDORS, type Vendor, emptyDraft, entryKey, modelEntries, newId, slotId, toCustomModel, validateDraft } from "./ai";

  const t = hu.settings.ai;

  let view = $state<AiSettingsView | null>(null);
  let loadError = $state<unknown>(null);
  let savedFlash = $state(false);
  let draft = $state<ModelDraft | null>(null);
  let submitted = $state(false);
  let deleteNote = $state<string | null>(null);
  const testing = new SvelteMap<Tier, boolean>();
  const results = new SvelteMap<Tier, ConnectionResult>();
  const keyDrafts = new SvelteMap<string, string>();
  const replacing = new SvelteMap<string, boolean>();
  const confirmDelete = new SvelteMap<string, boolean>();
  let flashTimer: ReturnType<typeof setTimeout> | undefined;

  onMount(() => {
    api.getAiSettings().then(
      (v) => (view = v),
      (e) => (loadError = e),
    );
  });

  const customModels = $derived(view?.settings.custom_models ?? []);
  const entries = $derived<ModelEntry[]>(view ? modelEntries(view) : []);
  const byKey = $derived(new Map(entries.map((e) => [e.key, e])));
  const errors = $derived<DraftErrors>(draft ? validateDraft(draft, entries) : {});
  const hasErrors = $derived(Object.keys(errors).length > 0);

  const tiers = $derived<{ tier: Tier; title: string; hint: string }[]>([
    { tier: "fast", title: t.tierFast, hint: t.tierFastHint },
    { tier: "reasoning", title: t.tierReasoning, hint: t.tierReasoningHint },
  ]);

  function current(tier: Tier): TierConfig | undefined {
    return view ? (tier === "fast" ? view.settings.fast : view.settings.reasoning) : undefined;
  }
  function explicitFallback(tier: Tier): TierConfig | undefined {
    return view ? (tier === "fast" ? view.settings.fast_fallback : view.settings.reasoning_fallback) : undefined;
  }
  const keyOf = (c: TierConfig | undefined): string => (c ? entryKey(c.provider, c.base_url, c.model) : "");

  const vendorName = (e: ModelEntry): string => t.add.vendors[e.vendor];
  const optionLabel = (e: ModelEntry): string => `${e.model} (${vendorName(e)}${e.vision ? "" : `, ${t.visionNo}`})`;
  const selectItems = $derived(entries.map((e) => ({ value: e.key, label: optionLabel(e) })));
  const fallbackItems = $derived([{ value: "", label: t.fallbackAuto }, ...selectItems]);

  function detail(key: string): string {
    const e = byKey.get(key);
    return e ? `${vendorName(e)} · ${e.base_url}${e.label ? ` · ${e.label}` : ""}` : "";
  }

  const keyName = (k: KeyStatus): string => (k.host ? t.keyHostLabel(k.host) : t.providers[k.provider]);

  async function save(next: AiSettings, flash = true): Promise<boolean> {
    if (!view) return false;
    const prev = view;
    view = { ...view, settings: next };
    try {
      view = await api.saveAiSettings(next);
      results.clear();
      if (flash) {
        savedFlash = true;
        clearTimeout(flashTimer);
        flashTimer = setTimeout(() => (savedFlash = false), 1800);
      }
      return true;
    } catch (e) {
      view = prev;
      ui.toast("error", errorText(e));
      return false;
    }
  }

  function cfgFor(key: string, timeout: number): TierConfig | undefined {
    const e = byKey.get(key);
    return e ? { provider: e.provider, base_url: e.base_url, model: e.model, timeout_secs: timeout } : undefined;
  }

  function pick(tier: Tier, key: string) {
    const c = current(tier);
    if (!view || !c || key === keyOf(c)) return;
    const cfg = cfgFor(key, c.timeout_secs);
    if (!cfg) return;
    void save(tier === "fast" ? { ...view.settings, fast: cfg } : { ...view.settings, reasoning: cfg });
  }

  function pickFallback(tier: Tier, key: string) {
    const c = current(tier);
    if (!view || !c) return;
    const field = tier === "fast" ? "fast_fallback" : "reasoning_fallback";
    const next: AiSettings = { ...view.settings };
    const cfg = key ? cfgFor(key, c.timeout_secs) : undefined;
    if (cfg) next[field] = cfg;
    else delete next[field];
    void save(next);
  }

  function inUse(customId: string): boolean {
    const e = entries.find((m) => m.customId === customId);
    if (!view || !e) return false;
    const s = view.settings;
    return [s.fast, s.reasoning, s.fast_fallback, s.reasoning_fallback].some((c) => keyOf(c) === e.key);
  }

  async function removeCustom(id: string) {
    if (!view) return;
    if (inUse(id)) {
      deleteNote = id;
      return;
    }
    deleteNote = null;
    if (await save({ ...view.settings, custom_models: customModels.filter((m) => m.id !== id) }, false)) ui.toast("ok", t.customRemoved);
  }

  function openForm() {
    draft = emptyDraft();
    submitted = false;
  }

  function setVendor(v: string) {
    if (!draft) return;
    const vendor = v as Vendor;
    draft = { ...draft, vendor, base_url: VENDOR_URL[vendor], vision: vendor !== "other" };
  }

  async function addModel() {
    if (!view || !draft) return;
    submitted = true;
    if (hasErrors) return;
    const model = toCustomModel(draft, newId());
    if (await save({ ...view.settings, custom_models: [...customModels, model] }, false)) {
      draft = null;
      ui.toast("ok", t.customAdded);
    }
  }

  const errText = (e: string | undefined, kind: "model" | "url"): string | null => {
    if (!submitted || !e) return null;
    if (kind === "model") return e === "duplicate" ? t.add.errors.modelDuplicate : t.add.errors.modelRequired;
    return e === "invalid" ? t.add.errors.urlInvalid : t.add.errors.urlRequired;
  };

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

  async function setKey(k: KeyStatus, key: string | null) {
    const id = slotId(k);
    try {
      view = await api.setApiKey(k.provider, key, k.host);
      keyDrafts.delete(id);
      replacing.delete(id);
      confirmDelete.delete(id);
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
      {@const cur = keyOf(current(tr.tier))}
      {@const fb = keyOf(explicitFallback(tr.tier))}
      <div class="mt-6 border-t border-line pt-5">
        <h4 class="text-lg font-bold text-ink">{tr.title}</h4>
        <p class="mt-0.5 text-base text-ink-muted">{tr.hint}</p>

        <div class="mt-3 grid gap-x-6 gap-y-3 sm:grid-cols-2">
          <div>
            <span class="text-base font-semibold text-ink">{t.modelLabel}</span>
            <Select class="mt-1" value={cur} items={selectItems} label="{tr.title}: {t.modelLabel}" onchange={(v) => pick(tr.tier, v)} />
            <p class="mt-1 truncate text-sm text-ink-muted">{detail(cur)}</p>
          </div>
          <div>
            <span class="text-base font-semibold text-ink">{t.fallbackLabel}</span>
            <Select class="mt-1" value={fb} items={fallbackItems} label="{tr.title}: {t.fallbackLabel}" onchange={(v) => pickFallback(tr.tier, v)} />
            <p class="mt-1 truncate text-sm text-ink-muted">{fb ? detail(fb) : t.fallbackInfo}</p>
          </div>
        </div>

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

    <details class="mt-6 border-t border-line pt-5" open={customModels.length > 0 || draft !== null}>
      <summary class="cursor-pointer text-lg font-bold text-ink">{t.advanced}</summary>
      <h4 class="mt-3 text-base font-bold text-ink">{t.customTitle}</h4>
      <p class="mt-0.5 text-base text-ink-muted">{t.customIntro}</p>

      {#if customModels.length === 0}
        <p class="mt-3 text-base text-ink-muted">{t.customEmpty}</p>
      {:else}
        <ul class="mt-3 flex flex-col">
          {#each customModels as m (m.id)}
            <li class="flex flex-wrap items-center gap-x-4 gap-y-1 border-b border-line py-2 last:border-b-0">
              <span class="min-w-0 flex-1">
                <span class="block truncate text-base font-semibold text-ink">{m.model}</span>
                <span class="block truncate text-sm text-ink-muted">{t.add.vendors[byKey.get(entryKey(m.provider, m.base_url, m.model))?.vendor ?? "other"]} · {m.base_url} · {m.vision ? t.add.vision : t.visionNo}{m.label ? ` · ${m.label}` : ""}</span>
              </span>
              <Button variant="secondary" icon={Trash} label={t.customDelete} onclick={() => removeCustom(m.id)} />
              {#if deleteNote === m.id}<p class="w-full text-sm text-ink" role="status">{t.customInUse}</p>{/if}
            </li>
          {/each}
        </ul>
      {/if}

      {#if draft}
        <form
          class="mt-3 flex flex-col gap-3 rounded-card border border-line-strong bg-paper p-4"
          aria-label={t.add.title}
          onsubmit={(e) => {
            e.preventDefault();
            void addModel();
          }}
        >
          <h5 class="text-base font-bold text-ink">{t.add.title}</h5>
          <div class="flex flex-col gap-1">
            <span class="text-base font-semibold text-ink">{t.add.vendor}</span>
            <Select value={draft.vendor} items={VENDORS.map((v) => ({ value: v, label: t.add.vendors[v] }))} label={t.add.vendor} onchange={setVendor} />
          </div>
          <TextField label={t.add.model} bind:value={draft.model} hint={t.add.modelHint} error={errText(errors.model, "model")} autocomplete="off" spellcheck={false} />
          <TextField label={t.add.baseUrl} bind:value={draft.base_url} hint={draft.vendor === "other" ? t.add.baseUrlHintOther : t.add.baseUrlHint} error={errText(errors.base_url, "url")} autocomplete="off" spellcheck={false} />
          <Checkbox checked={draft.vision} label={t.add.vision} onchange={(v) => draft && (draft = { ...draft, vision: v })} />
          <TextField label={t.add.label} bind:value={draft.label} autocomplete="off" />
          <div class="flex gap-2">
            <Button type="submit" variant="primary" icon={Check} label={t.add.save} />
            <Button variant="ghost" label={hu.actions.cancel} onclick={() => (draft = null)} />
          </div>
        </form>
      {:else}
        <div class="mt-3"><Button variant="secondary" icon={Plus} label={t.customAdd} onclick={openForm} /></div>
      {/if}
    </details>

    <div class="mt-6 border-t border-line pt-5">
      <h4 class="text-lg font-bold text-ink">{t.keys}</h4>
      <p class="mt-0.5 text-base text-ink-muted">{t.keysIntro}</p>
      {#if !view.keyring_available}
        <p class="mt-2 rounded-control border border-line-strong bg-archive px-3 py-2 text-base text-ink" role="note">{t.keyringMissing}</p>
      {/if}

      <div class="mt-3 flex flex-col">
        {#each view.keys as k (slotId(k))}
          {@const id = slotId(k)}
          {@const name = keyName(k)}
          <div class="flex flex-wrap items-center gap-x-4 gap-y-2 border-b border-line py-3 last:border-b-0">
            <span class="w-48 shrink-0 text-base font-semibold text-ink">{name}</span>
            {#if k.configured && !replacing.get(id)}
              <span class="inline-flex items-center gap-1.5 text-base text-ok"><Check size={16} aria-hidden="true" />{t.keySaved}</span>
              {#if confirmDelete.get(id)}
                <div class="flex w-full flex-wrap items-center gap-3 rounded-control border border-danger bg-danger-bg px-3 py-2">
                  <p class="flex-1 text-base text-danger">{t.keyDeleteConfirm}</p>
                  <Button variant="danger" icon={Trash} label={t.keyDeleteYes} onclick={() => setKey(k, null)} />
                  <Button variant="ghost" label={hu.actions.cancel} onclick={() => confirmDelete.delete(id)} />
                </div>
              {:else}
                <div class="ml-auto flex gap-2">
                  <Button variant="secondary" icon={RefreshCw} label={t.keyReplace} onclick={() => replacing.set(id, true)} />
                  <Button variant="danger" icon={Trash} label={t.keyDelete} onclick={() => confirmDelete.set(id, true)} />
                </div>
              {/if}
            {:else}
              <form
                class="flex min-w-[18rem] flex-1 items-center gap-2"
                onsubmit={(e) => {
                  e.preventDefault();
                  const v = keyDrafts.get(id)?.trim();
                  if (v) void setKey(k, v);
                }}
              >
                <input
                  type="password"
                  autocomplete="off"
                  spellcheck="false"
                  aria-label={t.keyLabel(name)}
                  placeholder={k.configured ? t.keyPlaceholder : `${t.keyMissing} — ${t.keyPlaceholder.toLowerCase()}`}
                  class="h-9 min-w-0 flex-1 rounded-control border border-line-strong bg-paper px-2.5 text-base text-ink placeholder:text-ink-muted hover:border-ink-muted"
                  value={keyDrafts.get(id) ?? ""}
                  oninput={(e) => keyDrafts.set(id, e.currentTarget.value)}
                />
                <Button type="submit" variant="secondary" icon={KeyRound} label={t.keySave} disabled={!keyDrafts.get(id)?.trim()} />
                {#if replacing.get(id)}<Button variant="ghost" label={hu.actions.cancel} onclick={() => { replacing.delete(id); keyDrafts.delete(id); }} />{/if}
              </form>
            {/if}
          </div>
        {/each}
      </div>
    </div>
  {/if}
</section>
