<!--
  „Ábra fotóról” placeholder (ADR-031). Sits where the figure will go and waits for the next photo the paired phone
  sends to the Telegram bot (or a photo picked on this computer). The backend cleans the photo and has the AI redraw
  it as an editable figure; `onfigure` receives it (the cleaned photo when a redraw is not possible) and the parent
  inserts it in place of this placeholder. Polls `figure_listen_status`; closing the placeholder releases the claim.
-->
<script lang="ts">
  import LoaderCircle from "@lucide/svelte/icons/loader-circle";
  import Send from "@lucide/svelte/icons/send";
  import Smartphone from "@lucide/svelte/icons/smartphone";
  import TriangleAlert from "@lucide/svelte/icons/triangle-alert";
  import Upload from "@lucide/svelte/icons/upload";
  import X from "@lucide/svelte/icons/x";
  import { onDestroy, onMount } from "svelte";

  import { api } from "../api/commands";
  import type { Figure } from "../bindings/Figure";
  import type { FigureListenStatus } from "../bindings/FigureListenStatus";
  import type { RedrawFallback } from "../bindings/RedrawFallback";
  import Button from "../components/Button.svelte";
  import { fileToBase64 } from "../capture/inbox-logic";
  import { hu } from "../i18n/hu";
  import { ui } from "../state/ui.svelte";
  import { pickImage } from "./upload-image";

  interface Props {
    onfigure: (figure: Figure, fallback: RedrawFallback | null) => void;
    onclose: () => void;
    /** Poll interval (tests use a short one). */
    pollMs?: number;
  }

  let { onfigure, onclose, pollMs = 1500 }: Props = $props();

  const t = hu.editor.photoFigure;

  type View = "starting" | "waiting" | "working" | "failed" | "closed";
  let view = $state<View>("starting");
  let claimId: string | null = null;
  let bot = $state<string | null>(null);
  let sending = $state(false);
  let timer: ReturnType<typeof setTimeout> | null = null;
  let done = false;

  async function start(): Promise<void> {
    view = "starting";
    try {
      const id = (await api.figureListenStart()).claim_id;
      if (done) {
        // Closed while starting: release the claim at once, or it would swallow the next photo.
        void api.figureListenCancel(id).catch(() => {});
        return;
      }
      claimId = id;
      view = "waiting";
      schedule();
    } catch {
      ui.toast("error", t.startFailed);
      finish();
    }
  }

  function schedule(): void {
    if (timer) clearTimeout(timer);
    if (!done) timer = setTimeout(() => void poll(), pollMs);
  }

  function apply(s: FigureListenStatus): void {
    if (done) return;
    switch (s.state) {
      case "waiting":
      case "working":
        view = s.state;
        schedule();
        return;
      case "ready":
        if (claimId) void api.figureListenCancel(claimId).catch(() => {});
        claimId = null;
        done = true;
        onfigure(s.figure, s.fallback ?? null);
        return;
      case "failed":
      case "closed":
        if (claimId) void api.figureListenCancel(claimId).catch(() => {});
        claimId = null;
        view = s.state;
        return;
    }
  }

  async function poll(): Promise<void> {
    if (!claimId || done) return;
    try {
      apply(await api.figureListenStatus(claimId));
    } catch {
      schedule(); // a hiccup of the bridge: keep waiting
    }
  }

  function fromComputer(): void {
    const id = claimId;
    if (!id || view !== "waiting") return;
    const send = (photo: Parameters<typeof api.figureListenPhoto>[1]) => {
      sending = true;
      void api
        .figureListenPhoto(id, photo)
        .then(apply, (err: unknown) => {
          // A Telegram photo may have taken the placeholder meanwhile: show what it got instead of an error.
          if ((err as { code?: string } | null)?.code === "invalid_input") void poll();
          else ui.toast("error", hu.editor.block.imageUploadFailed);
        })
        .finally(() => (sending = false));
    };
    pickImage({
      onPath: (path) => send({ path }),
      onFile: (file) => {
        void fileToBase64(file).then(
          (bytesBase64) => send({ fileName: file.name, bytesBase64 }),
          () => ui.toast("error", hu.editor.block.imageUploadFailed),
        );
      },
      onError: () => ui.toast("error", hu.editor.block.imageUploadFailed),
    });
  }

  function finish(): void {
    done = true;
    if (timer) clearTimeout(timer);
    if (claimId) void api.figureListenCancel(claimId).catch(() => {});
    claimId = null;
    onclose();
  }

  onMount(() => {
    void start();
    void api.telegramStatus().then(
      (s) => (bot = s.token_configured && s.paired_user_id != null ? s.bot_username : null),
      () => (bot = null),
    );
  });

  onDestroy(() => {
    done = true;
    if (timer) clearTimeout(timer);
    if (claimId) void api.figureListenCancel(claimId).catch(() => {});
  });
</script>

<section
  class="mt-2 flex items-start gap-3 rounded-card border-2 border-dashed border-primary bg-paper p-3"
  aria-label={t.region}
  aria-live="polite"
  data-photo-figure={view}
>
  <span class="mt-0.5 shrink-0 text-primary" aria-hidden="true">
    {#if view === "failed" || view === "closed"}
      <TriangleAlert size={22} />
    {:else if view === "working" || view === "starting"}
      <LoaderCircle size={22} class="hm-spin" />
    {:else}
      <Smartphone size={22} />
    {/if}
  </span>
  <div class="flex min-w-0 flex-1 flex-col gap-1">
    {#if view === "working"}
      <p class="text-base font-semibold text-ink">{t.workingTitle}</p>
      <p class="text-base text-ink-muted">{t.workingHint}</p>
    {:else if view === "failed"}
      <p class="text-base font-semibold text-ink">{t.failedTitle}</p>
      <p class="text-base text-ink-muted">{t.failedHint}</p>
    {:else if view === "closed"}
      <p class="text-base font-semibold text-ink">{t.closedTitle}</p>
    {:else}
      <p class="text-base font-semibold text-ink">{t.waitingTitle}</p>
      <p class="text-base text-ink-muted">{bot ? t.waitingBot(bot) : t.waitingNoBot}</p>
    {/if}
    <div class="mt-1 flex flex-wrap items-center gap-1">
      {#if view === "waiting" || view === "starting"}
        <Button
          variant="secondary"
          icon={Upload}
          loading={sending}
          label={t.fromComputer}
          title={t.fromComputerTitle}
          disabled={view !== "waiting" || sending}
          onclick={fromComputer}
        />
        {#if !bot}
          <Button variant="ghost" icon={Send} label={t.openTelegram} onclick={() => ui.openSettings("telegram")} />
        {/if}
      {:else if view === "failed" || view === "closed"}
        <Button variant="secondary" icon={Smartphone} label={t.retry} onclick={() => void start()} />
      {/if}
      {#if view !== "working"}
        <Button variant="ghost" icon={X} label={t.cancel} onclick={finish} />
      {/if}
    </div>
  </div>
</section>
