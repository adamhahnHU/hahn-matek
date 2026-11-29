<!--
  Settings → Telegram kapcsolat: a guided three-step wizard (bot key → pair the phone → done).
  The state follows `telegram_status` (event + a calm poll while a pairing code is waiting).
-->
<script lang="ts">
  import Check from "@lucide/svelte/icons/check";
  import Inbox from "@lucide/svelte/icons/inbox";
  import KeyRound from "@lucide/svelte/icons/key-round";
  import RefreshCw from "@lucide/svelte/icons/refresh-cw";
  import Smartphone from "@lucide/svelte/icons/smartphone";
  import Trash from "@lucide/svelte/icons/trash";
  import Unplug from "@lucide/svelte/icons/unplug";
  import { onMount } from "svelte";

  import { api } from "../api/commands";
  import type { PairingInfo } from "../bindings/PairingInfo";
  import type { TelegramStatus } from "../bindings/TelegramStatus";
  import Button from "../components/Button.svelte";
  import { errorText } from "../errors";
  import { hu } from "../i18n/hu";
  import { inbox } from "./inbox.svelte";
  import { ui } from "../state/ui.svelte";
  import { currentStep, pairingSecondsLeft, formatCountdown } from "./telegram-logic";

  const t = hu.telegram;
  let status = $state<TelegramStatus | null>(null);
  let loadError = $state<unknown>(null);
  let tokenDraft = $state("");
  let tokenBusy = $state(false);
  let tokenError = $state<string | null>(null);
  let replacing = $state(false);
  let confirmForget = $state(false);
  let confirmUnpair = $state(false);
  let pairing = $state<PairingInfo | null>(null);
  let pairBusy = $state(false);
  let pairError = $state<string | null>(null);
  let nowMs = $state(Date.now());

  const step = $derived(status ? currentStep(status) : 1);
  const left = $derived(pairing ? pairingSecondsLeft(pairing.expires_at, nowMs) : 0);
  const expired = $derived(!!pairing && left <= 0);
  const qrUrl = $derived(pairing ? `data:image/svg+xml;charset=utf-8,${encodeURIComponent(pairing.qr_svg)}` : "");
  const pollingNote = $derived(status && status.token_configured && status.polling !== "stopped" ? status.polling : null);

  function adopt(next: TelegramStatus): void {
    const wasPaired = status?.paired_user_id != null;
    status = next;
    if (next.paired_user_id != null) {
      pairing = null;
      if (!wasPaired && status) ui.toast("ok", t.step3.justConnected(next.paired_name ?? ""));
    }
    if (!next.token_configured) pairing = null;
  }

  async function refresh(): Promise<void> {
    try {
      adopt(await api.telegramStatus());
      loadError = null;
    } catch (e) {
      loadError = e;
    }
  }

  onMount(() => {
    void refresh();
    let off: (() => void) | undefined;
    void api.onTelegramStatus(adopt).then((u) => (off = u));
    const tick = setInterval(() => {
      nowMs = Date.now();
    }, 1000);
    const poll = setInterval(() => {
      if (status?.pairing_pending) void refresh();
    }, 3000);
    return () => {
      off?.();
      clearInterval(tick);
      clearInterval(poll);
    };
  });

  async function saveToken(): Promise<void> {
    const token = tokenDraft.trim();
    if (!token || tokenBusy) return;
    tokenBusy = true;
    tokenError = null;
    try {
      adopt(await api.telegramSetToken(token));
      tokenDraft = "";
      replacing = false;
      ui.toast("ok", t.step1.saved);
    } catch (e) {
      tokenError = errorText(e);
    } finally {
      tokenBusy = false;
    }
  }

  async function forget(): Promise<void> {
    try {
      adopt(await api.telegramSetToken(null));
      confirmForget = false;
      pairing = null;
      ui.toast("info", t.step1.forgotten);
    } catch (e) {
      ui.toast("error", errorText(e));
    }
  }

  async function startPairing(): Promise<void> {
    if (pairBusy) return;
    pairBusy = true;
    pairError = null;
    try {
      pairing = await api.telegramStartPairing();
      nowMs = Date.now();
      await refresh();
    } catch (e) {
      pairError = errorText(e);
    } finally {
      pairBusy = false;
    }
  }

  async function unpair(): Promise<void> {
    try {
      adopt(await api.telegramUnpair());
      confirmUnpair = false;
      ui.toast("info", t.step3.disconnected);
    } catch (e) {
      ui.toast("error", errorText(e));
    }
  }

  function openInbox(): void {
    ui.settingsOpen = false;
    inbox.openDrawer();
  }
</script>

<section class="max-w-3xl px-8 py-6">
  <h3 class="text-2xl font-bold text-ink">{t.title}</h3>
  <p class="mt-2 text-base text-ink-muted">{t.intro}</p>

  {#if loadError}
    <div class="mt-5 flex items-center gap-3" role="alert">
      <p class="text-base text-ink">{errorText(loadError)}</p>
      <Button variant="secondary" icon={RefreshCw} label={hu.actions.retry} onclick={() => void refresh()} />
    </div>
  {:else if !status}
    <p class="mt-5 text-base text-ink-muted" role="status">{hu.status.loading}</p>
  {:else}
    <ol class="mt-5 flex flex-wrap gap-2" aria-label={t.stepsLabel}>
      {#each t.steps as name, i (name)}
        {@const n = i + 1}
        <li
          class="flex items-center gap-2 rounded-control border px-3 py-1.5 text-base {n === step
            ? 'border-primary bg-primary-subtle font-semibold text-primary'
            : n < step
              ? 'border-line bg-paper text-ink'
              : 'border-line bg-archive text-ink-muted'}"
          aria-current={n === step ? "step" : undefined}
        >
          {#if n < step}<Check size={15} class="text-ok" aria-hidden="true" />{:else}<span class="tabular-nums">{n}.</span>{/if}
          {name}
          <span class="sr-only">{n < step ? t.stepDone : n === step ? t.stepCurrent : ""}</span>
        </li>
      {/each}
    </ol>

    {#if pollingNote && pollingNote !== "running"}
      <p class="mt-4 rounded-control border border-warn-line bg-warn-bg px-3 py-2 text-base text-warn-ink" role="status">{t.polling[pollingNote]}</p>
    {/if}

    <!-- 1 -->
    <div class="mt-6 border-t border-line pt-5">
      <h4 class="text-lg font-bold text-ink">{t.step1.title}</h4>
      {#if status.token_configured && !replacing}
        <p class="mt-2 inline-flex items-center gap-2 text-base text-ok">
          <Check size={16} aria-hidden="true" />{status.bot_username ? t.step1.botReady(status.bot_username) : t.step1.botReadyNoName}
        </p>
        {#if confirmForget}
          <div class="mt-2 flex flex-wrap items-center gap-3 rounded-control border border-danger bg-danger-bg px-3 py-2">
            <p class="flex-1 text-base text-danger">{t.step1.forgetConfirm}</p>
            <Button variant="danger" icon={Trash} label={t.step1.forgetYes} onclick={() => void forget()} />
            <Button variant="ghost" label={hu.actions.cancel} onclick={() => (confirmForget = false)} />
          </div>
        {:else}
          <div class="mt-2 flex flex-wrap gap-2">
            <Button variant="secondary" icon={RefreshCw} label={t.step1.replace} onclick={() => (replacing = true)} />
            <Button variant="ghost" icon={Trash} label={t.step1.forget} onclick={() => (confirmForget = true)} />
          </div>
        {/if}
      {:else}
        <p class="mt-1 text-base text-ink-muted">{t.step1.help}</p>
        <form
          class="mt-3 flex flex-wrap items-center gap-2"
          onsubmit={(e) => {
            e.preventDefault();
            void saveToken();
          }}
        >
          <input
            type="password"
            autocomplete="off"
            spellcheck="false"
            aria-label={t.step1.label}
            placeholder={t.step1.placeholder}
            aria-invalid={tokenError ? true : undefined}
            class="h-9 min-w-[18rem] flex-1 rounded-control border bg-paper px-2.5 text-base text-ink placeholder:text-ink-muted hover:border-ink-muted {tokenError ? 'border-danger' : 'border-line-strong'}"
            bind:value={tokenDraft}
          />
          <Button type="submit" variant="primary" icon={KeyRound} label={tokenBusy ? t.step1.saving : t.step1.save} disabled={!tokenDraft.trim() || tokenBusy} />
          {#if replacing}<Button variant="ghost" label={hu.actions.cancel} onclick={() => { replacing = false; tokenDraft = ""; tokenError = null; }} />{/if}
        </form>
        {#if tokenError}<p class="mt-2 text-base text-danger" role="alert">{tokenError}</p>{/if}
      {/if}
    </div>

    <!-- 2 -->
    <div class="mt-6 border-t border-line pt-5" class:opacity-60={step < 2}>
      <h4 class="text-lg font-bold text-ink">{t.step2.title}</h4>
      {#if step < 2}
        <p class="mt-1 text-base text-ink-muted">{t.step2.needKey}</p>
      {:else if step === 2}
        <p class="mt-1 text-base text-ink-muted">{t.step2.help}</p>
        {#if !ui.online}<p class="mt-2 text-base text-warn-ink" role="status">{t.step2.offlineHint}</p>{/if}
        {#if pairing && !expired}
          <div class="mt-3 flex flex-wrap items-start gap-5 rounded-card border border-line bg-paper p-4">
            <img src={qrUrl} alt={t.step2.qrAlt} width="168" height="168" class="size-[168px] shrink-0 border border-line" />
            <div class="min-w-0 flex-1">
              <p class="text-base text-ink">{t.step2.typedLabel}</p>
              <p class="mt-1 w-fit rounded-control border border-line-strong bg-archive px-3 py-1.5 text-lg font-semibold text-ink tabular-nums select-all">{pairing.fallback_command}</p>
              <p class="mt-3 text-base text-ink-muted tabular-nums">{t.step2.expiresIn(formatCountdown(left))}</p>
              <p class="mt-1 inline-flex items-center gap-2 text-base text-ink-muted" role="status"><Smartphone size={16} aria-hidden="true" />{t.step2.waiting}</p>
            </div>
          </div>
        {:else}
          {#if expired}<p class="mt-2 text-base text-warn-ink" role="status">{t.step2.expired}</p>{/if}
          <div class="mt-3">
            <Button
              variant="primary"
              icon={Smartphone}
              label={pairBusy ? t.step2.starting : expired ? t.step2.newCode : t.step2.start}
              disabled={pairBusy || !ui.online}
              onclick={() => void startPairing()}
            />
          </div>
        {/if}
        {#if pairError}<p class="mt-2 text-base text-danger" role="alert">{pairError}</p>{/if}
      {:else}
        <p class="mt-2 inline-flex items-center gap-2 text-base text-ok"><Check size={16} aria-hidden="true" />{t.step2.paired}</p>
      {/if}
    </div>

    <!-- 3 -->
    <div class="mt-6 border-t border-line pt-5" class:opacity-60={step < 3}>
      <h4 class="text-lg font-bold text-ink">{t.step3.title}</h4>
      {#if step === 3 && status.paired_user_id != null}
        <p class="mt-2 inline-flex items-center gap-2 text-base font-semibold text-ok">
          <Check size={16} aria-hidden="true" />{status.paired_name ? t.step3.connectedAs(status.paired_name, status.paired_user_id) : t.step3.connectedPlain(status.paired_user_id)}
        </p>
        <p class="mt-1 text-base text-ink-muted">{t.step3.howTo}</p>
        {#if confirmUnpair}
          <div class="mt-3 flex flex-wrap items-center gap-3 rounded-control border border-danger bg-danger-bg px-3 py-2">
            <p class="flex-1 text-base text-danger">{t.step3.disconnectConfirm}</p>
            <Button variant="danger" icon={Unplug} label={t.step3.disconnectYes} onclick={() => void unpair()} />
            <Button variant="ghost" label={hu.actions.cancel} onclick={() => (confirmUnpair = false)} />
          </div>
        {:else}
          <div class="mt-3 flex flex-wrap gap-2">
            <Button variant="secondary" icon={Inbox} label={t.step3.openInbox} onclick={openInbox} />
            <Button variant="ghost" icon={Unplug} label={t.step3.disconnect} onclick={() => (confirmUnpair = true)} />
          </div>
        {/if}
      {/if}
    </div>
  {/if}
</section>
