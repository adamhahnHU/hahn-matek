<!-- One photo job in the Beérkezett fotók list: thumbnail, Hungarian status chip, hint, and its actions. -->
<script lang="ts">
  import Eye from "@lucide/svelte/icons/eye";
  import LoaderCircle from "@lucide/svelte/icons/loader-circle";
  import Settings from "@lucide/svelte/icons/settings";
  import RefreshCw from "@lucide/svelte/icons/refresh-cw";
  import Trash2 from "@lucide/svelte/icons/trash-2";

  import { api } from "../api/commands";
  import type { InboxJob } from "../bindings/InboxJob";
  import Button from "../components/Button.svelte";
  import { huDate, huTime } from "../editor/sheet-logic";
  import { hu } from "../i18n/hu";
  import { ui } from "../state/ui.svelte";
  import { awaitingReview, canRetry, chipKey, isWaiting, waitingReason, type ChipKey } from "./inbox-logic";
  import { inbox } from "./inbox.svelte";

  interface Props {
    job: InboxJob;
    inAlbum: boolean;
  }

  let { job, inAlbum }: Props = $props();
  const t = hu.inbox;
  let thumb: string | null = $state(null);
  let confirming = $state(false);

  const key = $derived(chipKey(job));
  const needsKey = $derived(waitingReason(job) === "key");
  const busy = $derived(!!inbox.busy[job.job_id]);
  const running = $derived(job.status === "ocr_running" || busy);

  $effect(() => {
    const path = job.enhanced_image_path ?? job.raw_image_path;
    let alive = true;
    api.assetDataUrl(path).then(
      (u) => alive && (thumb = u),
      () => alive && (thumb = null),
    );
    return () => {
      alive = false;
    };
  });

  const tone: Record<ChipKey, string> = {
    received: "border-line-strong bg-archive text-ink-muted",
    preprocessed: "border-line-strong bg-archive text-ink-muted",
    ocr_running: "border-line-strong bg-archive text-ink-muted",
    awaiting_review: "border-primary bg-primary-subtle font-semibold text-primary",
    committed: "border-ok bg-ok-bg text-ok",
    discarded: "border-line bg-archive text-ink-muted",
    failed: "border-line-strong bg-paper font-semibold text-ink",
    waiting: "border-line-strong bg-archive text-ink",
  };
</script>

<article class="flex gap-3 rounded-card border border-line bg-paper p-3 {inAlbum ? 'ml-5' : ''}" data-job-id={job.job_id}>
  <div class="flex h-[84px] w-28 shrink-0 items-center justify-center overflow-hidden rounded-control border border-line bg-archive">
    {#if thumb}<img src={thumb} alt={t.photoAlt} class="h-full w-full object-cover" />{/if}
  </div>
  <div class="min-w-0 flex-1">
    <div class="flex flex-wrap items-center gap-x-3 gap-y-1">
      <span class="inline-flex items-center gap-1.5 rounded-control border px-2 py-0.5 text-sm {tone[key]}">
        {#if running}<LoaderCircle size={13} class="hm-spin" aria-hidden="true" />{/if}{needsKey ? t.status.waitingKey : t.status[key]}
      </span>
      <span class="text-sm text-ink-muted">{t.receivedAt(`${huDate(job.received_at)} ${huTime(job.received_at)}`)}</span>
    </div>
    {#if job.teacher_hint}<p class="mt-1 truncate text-base text-ink" title={job.teacher_hint}>{t.hint(job.teacher_hint)}</p>{/if}
    {#if job.error_message_hu && !awaitingReview(job)}
      <p class="mt-1 text-base text-ink-muted">{needsKey ? t.needsKey : isWaiting(job) ? t.needsInternet : job.error_message_hu}</p>
    {/if}
    <div class="mt-2 flex flex-wrap items-center gap-1.5">
      {#if confirming}
        <span class="mr-1 text-base text-danger" role="alert">{t.discardConfirm}</span>
        <Button variant="danger" icon={Trash2} label={t.discardYes} onclick={() => void inbox.discard(job.job_id)} />
        <Button variant="ghost" label={hu.actions.cancel} onclick={() => (confirming = false)} />
      {:else}
        {#if awaitingReview(job)}
          <Button variant="primary" icon={Eye} label={t.review} onclick={() => (inbox.reviewId = job.job_id)} />
        {/if}
        {#if needsKey}
          <Button variant="primary" icon={Settings} label={t.openSettings} onclick={() => ui.openSettings("ai")} />
        {/if}
        {#if canRetry(job)}
          <Button
            variant="secondary"
            icon={busy ? LoaderCircle : RefreshCw}
            label={busy ? t.retrying : isWaiting(job) ? t.retryWaiting : t.retryFailed}
            disabled={busy}
            onclick={() => void inbox.retry(job.job_id)}
          />
        {/if}
        {#if job.status !== "committed" && job.status !== "discarded"}
          <span class="ml-auto"></span>
          <Button variant="ghost" icon={Trash2} label={t.discard} onclick={() => (confirming = true)} />
        {/if}
      {/if}
    </div>
  </div>
</article>
