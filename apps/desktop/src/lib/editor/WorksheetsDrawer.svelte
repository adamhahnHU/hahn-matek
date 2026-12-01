<!--
  Korábbi dolgozatok (SPEC §5.3 Workspace Persistence): side drawer with every saved sheet — open, copy, delete
  (with confirmation) — and "+ Új dolgozat".
-->
<script lang="ts">
  import Copy from "@lucide/svelte/icons/copy";
  import FilePlus from "@lucide/svelte/icons/file-plus";
  import FolderOpen from "@lucide/svelte/icons/folder-open";
  import Trash2 from "@lucide/svelte/icons/trash-2";

  import { api } from "../api/commands";
  import type { WorksheetSummary } from "../bindings/WorksheetSummary";
  import Button from "../components/Button.svelte";
  import { errorText } from "../errors";
  import { hu } from "../i18n/hu";
  import { resolveDocType } from "../settings/header-logic";
  import { printPrefs } from "../state/print-prefs.svelte";
  import { sheet } from "../state/sheet.svelte";
  import { ui } from "../state/ui.svelte";
  import { huDate } from "./sheet-logic";
  import Modal from "./ui/Modal.svelte";

  const d = hu.editor.drawer;
  let rows: WorksheetSummary[] | null = $state(null);
  let confirmId: number | null = $state(null);
  let busy = $state(false);

  async function load(): Promise<void> {
    try {
      await sheet.flush();
      rows = await api.listWorksheets();
    } catch (err) {
      rows = [];
      ui.toast("error", errorText(err));
    }
  }

  $effect(() => {
    if (ui.worksheetsDrawerOpen) {
      confirmId = null;
      void load();
    }
  });

  const close = () => (ui.worksheetsDrawerOpen = false);

  async function run(fn: () => Promise<void>): Promise<void> {
    if (busy) return;
    busy = true;
    try {
      await fn();
    } catch (err) {
      ui.toast("error", errorText(err));
    } finally {
      busy = false;
    }
  }

  const titleOf = (r: { title: string }) => r.title.trim() || d.untitled;
</script>

<Modal open={ui.worksheetsDrawerOpen} kind="drawer" width="560px" title={d.title} description={d.description} onclose={close}>
  <div class="flex flex-col">
    <div class="border-b border-line px-5 py-3">
      <Button
        variant="primary"
        icon={FilePlus}
        label={d.newSheet}
        disabled={busy}
        onclick={() =>
          run(async () => {
            await sheet.newSheet();
            close();
          })}
      />
    </div>

    {#if rows === null}
      <p class="px-5 py-6 text-base text-ink-muted" role="status">{d.loading}</p>
    {:else if rows.length === 0}
      <p class="px-5 py-8 text-base text-ink-muted">{d.empty}</p>
    {:else}
      <ul class="divide-y divide-line">
        {#each rows as r (r.id)}
          {@const current = r.id === sheet.ws.id}
          <li class="px-5 py-3" class:bg-primary-subtle={current}>
            <div class="flex items-baseline gap-2">
              <h3 class="min-w-0 flex-1 truncate text-lg font-semibold text-ink" title={titleOf(r)}>{titleOf(r)}</h3>
              {#if current}<span class="shrink-0 text-sm font-semibold text-primary">{d.current}</span>{/if}
            </div>
            <p class="mt-0.5 text-base text-ink-muted">
              {resolveDocType(printPrefs.prefs, r.doc_type).name} · {d.tasks(r.item_count)} · {d.points(r.total_points)}{r.has_group_b
                ? ` · ${d.withB}`
                : ""} · {huDate(r.updated_at)}
            </p>
            <div class="mt-2 flex flex-wrap items-center gap-1.5">
              {#if confirmId === r.id}
                <span class="mr-1 text-base text-danger" role="alert">{d.confirmDelete}</span>
                <Button
                  variant="danger"
                  icon={Trash2}
                  label={d.confirmYes}
                  disabled={busy}
                  onclick={() =>
                    run(async () => {
                      await sheet.remove(r.id);
                      confirmId = null;
                      ui.toast("info", d.deleted);
                      await load();
                    })}
                />
                <Button variant="ghost" label={hu.actions.cancel} onclick={() => (confirmId = null)} />
              {:else}
                <Button
                  variant="secondary"
                  icon={FolderOpen}
                  label={d.open}
                  disabled={busy || current}
                  onclick={() =>
                    run(async () => {
                      const w = await sheet.open(r.id);
                      ui.toast("ok", d.opened(titleOf(w)));
                      close();
                    })}
                />
                <Button
                  variant="secondary"
                  icon={Copy}
                  label={d.duplicate}
                  disabled={busy}
                  onclick={() =>
                    run(async () => {
                      const w = await sheet.duplicate(r.id);
                      ui.toast("ok", d.duplicated(titleOf(w)));
                      close();
                    })}
                />
                <span class="ml-auto"></span>
                <Button variant="ghost" icon={Trash2} label={d.delete} disabled={busy} onclick={() => (confirmId = r.id)} />
              {/if}
            </div>
          </li>
        {/each}
      </ul>
    {/if}
  </div>
</Modal>
