/** Beérkezett fotók state: the job list (live via `inbox_changed`), the drawer and the open review. */
import { api } from "../api/commands";
import { transportKind } from "../api/transport";
import type { InboxJob } from "../bindings/InboxJob";
import { errorText } from "../errors";
import { hu } from "../i18n/hu";
import { ui } from "../state/ui.svelte";
import { fileToBase64, groupJobs, isImageFile, reviewCount } from "./inbox-logic";

class InboxState {
  jobs: InboxJob[] = $state([]);
  loaded = $state(false);
  drawerOpen = $state(false);
  includeDone = $state(false);
  /** Job being reviewed (side-by-side view). */
  reviewId: string | null = $state(null);
  busy: Record<string, boolean> = $state({});

  groups = $derived(groupJobs(this.jobs));
  badge = $derived(reviewCount(this.jobs));
  review = $derived(this.jobs.find((j) => j.job_id === this.reviewId) ?? null);

  #started = false;

  /** Starts the live subscription (call once at startup). */
  init(): () => void {
    if (this.#started) return () => {};
    this.#started = true;
    void this.refresh();
    let off: (() => void) | undefined;
    void api.onInboxChanged(() => void this.refresh()).then((u) => (off = u));
    // Without a push channel (browser + dev bridge) a calm poll keeps the list fresh.
    const poll = setInterval(() => {
      if (transportKind() === "bridge" && !document.hidden) void this.refresh();
    }, 8000);
    return () => {
      off?.();
      clearInterval(poll);
      this.#started = false;
    };
  }

  async refresh(): Promise<void> {
    try {
      this.jobs = await api.listInbox(this.includeDone);
      if (this.reviewId && !this.jobs.some((j) => j.job_id === this.reviewId)) this.reviewId = null;
    } catch (err) {
      console.warn("list_inbox failed", err);
    } finally {
      this.loaded = true;
    }
  }

  openDrawer(): void {
    this.drawerOpen = true;
    void this.refresh();
  }

  closeDrawer(): void {
    this.drawerOpen = false;
    this.reviewId = null;
  }

  async setIncludeDone(on: boolean): Promise<void> {
    this.includeDone = on;
    await this.refresh();
  }

  async drop(files: File[]): Promise<void> {
    const images = files.filter((f) => isImageFile(f.name, f.type));
    if (images.length === 0) {
      if (files.length) ui.toast("warn", hu.inbox.dropWrongType);
      return;
    }
    try {
      for (const f of images) await api.inboxDropPhoto(f.name, await fileToBase64(f));
      ui.toast("ok", hu.inbox.dropAccepted(images.length));
    } catch (err) {
      ui.toast("error", errorText(err));
    }
    await this.refresh();
  }

  async retry(jobId: string): Promise<void> {
    if (this.busy[jobId]) return;
    this.busy[jobId] = true;
    try {
      await api.inboxRetry(jobId);
      ui.toast("info", hu.inbox.retried);
    } catch (err) {
      ui.toast("error", errorText(err));
    } finally {
      delete this.busy[jobId];
      await this.refresh();
    }
  }

  async discard(jobId: string): Promise<void> {
    try {
      await api.inboxDiscard(jobId);
      if (this.reviewId === jobId) this.reviewId = null;
      ui.toast("info", hu.inbox.discarded);
    } catch (err) {
      ui.toast("error", errorText(err));
    }
    await this.refresh();
  }
}

export const inbox = new InboxState();
