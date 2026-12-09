<!--
  Beállítások → Témakörök (ADR-025 §4): the whole tree on the left (drag-and-drop within a NAT branch), the actions of
  the selected topic on the right. Every change can be undone. Text-labelled actions only; no ids or technical words.
-->
<script lang="ts">
  import ChevronDown from "@lucide/svelte/icons/chevron-down";
  import ChevronRight from "@lucide/svelte/icons/chevron-right";
  import FolderInput from "@lucide/svelte/icons/folder-input";
  import FolderPlus from "@lucide/svelte/icons/folder-plus";
  import Merge from "@lucide/svelte/icons/merge";
  import PencilLine from "@lucide/svelte/icons/pencil-line";
  import Trash from "@lucide/svelte/icons/trash";
  import Undo2 from "@lucide/svelte/icons/undo-2";
  import { onMount, tick } from "svelte";
  import { SvelteSet } from "svelte/reactivity";

  import { api } from "../api/commands";
  import { bank } from "../bank/store.svelte";
  import type { TopicNode } from "../bindings/TopicNode";
  import Button from "../components/Button.svelte";
  import TextField from "../components/TextField.svelte";
  import { errorText } from "../errors";
  import { hu } from "../i18n/hu";
  import { dropPlacement, moveBlocked, nodeActions, subtreeBlocked, topicErrorText, zoneAt, type DropZone } from "../topics/edit-logic";
  import TopicPicker from "../topics/TopicPicker.svelte";
  import { buildTree, defaultExpanded, flattenRows, pathLabel, pathOf, treeKey } from "../topics/tree";

  const t = hu.topics.settings;

  type Mode = "rename" | "add" | "move" | "merge" | "delete" | null;

  let nodes: TopicNode[] = $state([]);
  let loaded = $state(false);
  let canUndo = $state(false);
  let selectedId: number | null = $state(null);
  let focusId: number | null = $state(null);
  const expanded = new SvelteSet<number>();
  let mode: Mode = $state(null);
  let text = $state("");
  let targets: number[] = $state([]);
  let formError: string | null = $state(null);
  let busy = $state(false);
  let status: { text: string; undoable: boolean } | null = $state(null);
  let drag: { id: number } | null = $state(null);
  let over: { id: number; zone: DropZone } | null = $state(null);
  let treeEl: HTMLDivElement | undefined = $state();

  const tree = $derived(buildTree(nodes));
  const rows = $derived(flattenRows(tree, expanded));
  const selected = $derived(selectedId != null ? (nodes.find((n) => n.id === selectedId) ?? null) : null);
  const actions = $derived(selected ? nodeActions(nodes, selected) : null);
  const reasons = $derived.by(() => {
    if (!actions) return [];
    const out: string[] = [];
    for (const g of [actions.rename, actions.move, actions.merge, actions.delete, actions.addChild]) if (!g.ok && !out.includes(g.reason)) out.push(g.reason);
    return out;
  });
  const tabId = $derived([focusId, selectedId].find((id) => id != null && rows.some((r) => r.item.node.id === id)) ?? rows[0]?.item.node.id ?? null);
  const parentOf = $derived(selected?.parent_id != null ? nodes.find((n) => n.id === selected.parent_id) : undefined);

  onMount(() => void reload(true));

  async function reload(first = false) {
    try {
      nodes = await api.topicTree();
      canUndo = await api.canUndoTopicChange();
      if (first) defaultExpanded(nodes).forEach((id) => expanded.add(id));
      if (selectedId != null && !nodes.some((n) => n.id === selectedId)) selectedId = null;
      loaded = true;
    } catch (e) {
      status = { text: errorText(e), undoable: false };
    }
  }

  function toggle(id: number) {
    if (expanded.has(id)) expanded.delete(id);
    else expanded.add(id);
  }

  function select(id: number) {
    if (selectedId !== id) closeForm();
    selectedId = id;
  }

  function closeForm() {
    mode = null;
    formError = null;
    text = "";
    targets = [];
  }

  function open(m: Exclude<Mode, null>) {
    if (!selected) return;
    closeForm();
    mode = m;
    if (m === "rename") text = selected.name;
    if (m === "delete" && selected.parent_id != null) targets = [selected.parent_id];
  }

  /** Run one tree edit; on success reload, refresh the bank and show the status with "Visszavonás". */
  async function run(op: () => Promise<unknown>, done: string, after?: () => void): Promise<boolean> {
    busy = true;
    formError = null;
    try {
      await op();
      await reload();
      after?.();
      status = { text: done, undoable: true };
      void bank.topicsChanged();
      return true;
    } catch (e) {
      const msg = topicErrorText(e, errorText);
      if (mode) formError = msg;
      else status = { text: msg, undoable: false };
      return false;
    } finally {
      busy = false;
    }
  }

  async function submit() {
    const n = selected;
    if (!n || busy) return;
    if (mode === "rename") {
      const name = text.trim();
      if (await run(() => api.renameTopic(n.id, name), t.done.rename(name))) closeForm();
    } else if (mode === "add") {
      const name = text.trim();
      let created: number | null = null;
      const ok = await run(
        async () => {
          created = (await api.createTopic(n.id, name)).id;
        },
        t.done.create(name),
        () => {
          expanded.add(n.id);
          if (created != null) selectedId = created;
        },
      );
      if (ok) closeForm();
    } else if (mode === "move" && targets[0] != null) {
      const to = targets[0];
      if (await run(() => api.moveTopic(n.id, to), t.done.move(n.name), () => expanded.add(to))) closeForm();
    } else if (mode === "merge" && targets[0] != null) {
      const into = targets[0];
      const intoName = nodes.find((x) => x.id === into)?.name ?? "";
      if (await run(() => api.mergeTopics(n.id, into), t.done.merge(n.name, intoName), () => (selectedId = into))) closeForm();
    } else if (mode === "delete") {
      const to = n.total_count > 0 ? targets[0] : undefined;
      if (n.total_count > 0 && to == null) {
        formError = t.errors.moveProblems;
        return;
      }
      if (await run(() => api.deleteTopic(n.id, to), t.done.delete(n.name), () => (selectedId = n.parent_id))) closeForm();
    }
  }

  async function undo() {
    if (busy) return;
    busy = true;
    try {
      const kind = await api.undoTopicChange();
      await reload();
      closeForm();
      status = { text: kind ? t.undone[kind] : t.nothingToUndo, undoable: false };
      void bank.topicsChanged();
    } catch (e) {
      status = { text: errorText(e), undoable: false };
    } finally {
      busy = false;
    }
  }

  // ---- keyboard on the tree
  async function focusRow(id: number) {
    focusId = id;
    await tick();
    treeEl?.querySelector<HTMLElement>(`[data-topic="${id}"]`)?.focus();
  }

  function onKey(e: KeyboardEvent, id: number) {
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    const r = treeKey(rows, expanded, id, e.key);
    if (!r) return;
    e.preventDefault();
    if (r.kind === "focus") void focusRow(r.id);
    else if (r.kind === "expand" || r.kind === "collapse") toggle(r.id);
    else select(r.id);
  }

  // ---- drag and drop (same NAT branch only)
  function onDragStart(e: DragEvent, n: TopicNode) {
    drag = { id: n.id };
    e.dataTransfer?.setData("text/plain", n.name);
    if (e.dataTransfer) e.dataTransfer.effectAllowed = "move";
  }

  function onDragOver(e: DragEvent, n: TopicNode) {
    if (!drag) return;
    const el = e.currentTarget as HTMLElement;
    const zone = zoneAt(e.clientY - el.getBoundingClientRect().top, el.offsetHeight);
    if (dropPlacement(nodes, drag.id, n.id, zone)) {
      e.preventDefault();
      if (e.dataTransfer) e.dataTransfer.dropEffect = "move";
      if (over?.id !== n.id || over.zone !== zone) over = { id: n.id, zone };
    } else over = null;
  }

  async function onDrop(e: DragEvent, n: TopicNode) {
    e.preventDefault();
    const d = drag;
    const o = over;
    drag = null;
    over = null;
    if (!d || !o) return;
    const p = dropPlacement(nodes, d.id, n.id, o.zone);
    const moved = nodes.find((x) => x.id === d.id);
    if (!p || !moved) return;
    const same = p.parentId === moved.parent_id;
    await run(() => api.moveTopic(d.id, p.parentId, p.index), same ? t.done.reorder(moved.name) : t.done.move(moved.name), () => expanded.add(p.parentId));
  }

  const submitLabel = $derived(
    mode === "rename" ? t.rename.save : mode === "add" ? t.add.save : mode === "move" ? t.move.save : mode === "merge" ? t.merge.save : t.remove.save,
  );
  const submitDisabled = $derived(busy || ((mode === "rename" || mode === "add") && text.trim() === "") || ((mode === "move" || mode === "merge") && targets.length === 0));
</script>

<section class="flex h-full min-h-0 flex-col">
  <div class="shrink-0 border-b border-line px-8 pt-6 pb-3">
    <h3 class="text-2xl font-bold text-ink">{t.title}</h3>
    <p class="mt-1 max-w-3xl text-base text-ink-muted">{t.intro}</p>
    <div class="mt-3 flex min-h-8 flex-wrap items-center gap-3">
      <Button variant="secondary" icon={Undo2} label={t.undo} title={t.undoTitle} disabled={!canUndo || busy} onclick={undo} />
      <div class="flex min-w-0 items-center gap-2 text-base" role="status" aria-live="polite">
        {#if status}
          <span class="text-ink">{status.text}</span>
          {#if status.undoable && canUndo}
            <button type="button" class="rounded-control px-1.5 font-semibold text-primary underline hover:bg-primary-subtle" onclick={undo}>{t.undo}</button>
          {/if}
        {/if}
      </div>
    </div>
  </div>

  <div class="grid min-h-0 flex-1 grid-cols-[minmax(0,1fr)_minmax(20rem,25rem)]">
    <!-- Tree -->
    <div class="min-h-0 overflow-y-auto px-4 py-3">
      {#if !loaded}
        <p class="px-4 text-base text-ink-muted">{t.loading}</p>
      {/if}
      <div bind:this={treeEl} role="tree" aria-label={t.treeLabel}>
        {#each rows as row (row.item.node.id)}
          {@const n = row.item.node}
          {@const kids = row.item.children.length > 0}
          {@const isOver = over?.id === n.id}
          <div
            role="treeitem"
            data-topic={n.id}
            tabindex={tabId === n.id ? 0 : -1}
            aria-level={row.item.depth}
            aria-posinset={row.pos}
            aria-setsize={row.size}
            aria-selected={selectedId === n.id}
            aria-expanded={kids ? expanded.has(n.id) : undefined}
            draggable={n.kind !== "root"}
            class="relative flex min-h-9 cursor-pointer items-center gap-1 rounded-control pr-3 text-base transition-colors {selectedId === n.id
              ? 'bg-primary-subtle text-primary'
              : 'text-ink hover:bg-archive'} {isOver && over?.zone === 'inside' ? 'outline-2 -outline-offset-2 outline-primary' : ''} {drag?.id === n.id ? 'opacity-50' : ''}"
            style:padding-left="{0.25 + (row.item.depth - 1) * 1.4}rem"
            onclick={() => select(n.id)}
            onfocus={() => (focusId = n.id)}
            onkeydown={(e) => onKey(e, n.id)}
            ondragstart={(e) => onDragStart(e, n)}
            ondragend={() => ((drag = null), (over = null))}
            ondragover={(e) => onDragOver(e, n)}
            ondragleave={() => over?.id === n.id && (over = null)}
            ondrop={(e) => onDrop(e, n)}
          >
            {#if isOver && over?.zone === "before"}<span class="pointer-events-none absolute inset-x-0 top-0 h-0.5 bg-primary"></span>{/if}
            {#if isOver && over?.zone === "after"}<span class="pointer-events-none absolute inset-x-0 bottom-0 h-0.5 bg-primary"></span>{/if}
            {#if kids}
              <button
                type="button"
                tabindex="-1"
                class="inline-flex size-6 shrink-0 items-center justify-center rounded-control text-ink-muted hover:bg-desk"
                aria-label={expanded.has(n.id) ? hu.topics.filter.collapse(n.name) : hu.topics.filter.expand(n.name)}
                onclick={(e) => {
                  e.stopPropagation();
                  toggle(n.id);
                }}
              >
                {#if expanded.has(n.id)}<ChevronDown size={16} aria-hidden="true" />{:else}<ChevronRight size={16} aria-hidden="true" />{/if}
              </button>
            {:else}
              <span class="size-6 shrink-0" aria-hidden="true"></span>
            {/if}
            <span class="min-w-0 flex-1 truncate {n.kind === 'root' ? 'font-bold' : ''}" title={n.name}>{n.name}</span>
            {#if n.kind === "custom"}
              <span class="shrink-0 rounded-control border border-line-strong px-1.5 text-sm text-ink-muted" title={t.badgeOwnTitle}>{t.badgeOwn}</span>
            {:else if n.kind === "anchor"}
              <span class="shrink-0 text-sm text-ink-muted" title={t.badgeOfficialTitle}>{t.badgeOfficial}</span>
            {/if}
            <span class="w-24 shrink-0 text-right text-sm text-ink-muted tabular-nums">{t.problemCount(n.total_count)}</span>
          </div>
        {/each}
      </div>
      <p class="mt-3 px-2 text-sm text-ink-muted">{t.dragHint}</p>
    </div>

    <!-- Actions -->
    <div class="min-h-0 overflow-y-auto border-l border-line px-5 py-4">
      {#if selected && actions}
        <h4 class="text-lg font-bold break-words text-ink">{selected.name}</h4>
        {#if selected.parent_id != null}
          <p class="mt-0.5 text-sm text-ink-muted">{pathLabel(pathOf(nodes, selected.id), true)}</p>
        {/if}
        <p class="mt-1 text-sm text-ink-muted">{t.problemCount(selected.total_count)}</p>

        <div class="mt-4 flex flex-col items-stretch gap-1.5" role="group" aria-label={t.actionsFor(selected.name)}>
          {#each [{ key: "rename", icon: PencilLine, label: t.actions.rename, gate: actions.rename, m: "rename" }, { key: "add", icon: FolderPlus, label: t.actions.addChild, gate: actions.addChild, m: "add" }, { key: "move", icon: FolderInput, label: t.actions.move, gate: actions.move, m: "move" }, { key: "merge", icon: Merge, label: t.actions.merge, gate: actions.merge, m: "merge" }] as a (a.key)}
            <Button
              variant="secondary"
              icon={a.icon}
              label={a.label}
              aria-pressed={mode === a.m}
              disabled={!a.gate.ok}
              title={a.gate.ok ? undefined : a.gate.reason}
              onclick={() => open(a.m as Exclude<Mode, null>)}
            />
          {/each}
          <Button
            variant="danger"
            icon={Trash}
            label={t.actions.delete}
            aria-pressed={mode === "delete"}
            disabled={!actions.delete.ok}
            title={actions.delete.ok ? undefined : actions.delete.reason}
            onclick={() => open("delete")}
          />
        </div>

        {#if reasons.length && !mode}
          <ul class="mt-3 flex flex-col gap-1 text-sm text-ink-muted">
            {#each reasons as r (r)}<li>{r}</li>{/each}
          </ul>
        {/if}

        {#if mode}
          <form
            class="mt-5 flex flex-col gap-3 border-t border-line pt-4"
            onsubmit={(e) => {
              e.preventDefault();
              void submit();
            }}
          >
            {#if mode === "rename"}
              <h5 class="text-base font-bold text-ink">{t.rename.heading(selected.name)}</h5>
              <TextField label={t.rename.label} bind:value={text} error={formError} autocomplete="off" />
            {:else if mode === "add"}
              <h5 class="text-base font-bold text-ink">{t.add.heading(selected.name)}</h5>
              <TextField label={t.add.label} bind:value={text} error={formError} autocomplete="off" />
            {:else if mode === "move"}
              <h5 class="text-base font-bold text-ink">{t.move.heading(selected.name)}</h5>
              <p class="text-sm text-ink-muted">{t.move.intro}</p>
              <TopicPicker {nodes} branch={selected.temakor_fo} label={t.move.heading(selected.name)} disabled={moveBlocked(nodes, selected)} value={targets} onchange={(v) => (targets = v)} currentId={selected.parent_id} currentNote={t.move.current} />
            {:else if mode === "merge"}
              <h5 class="text-base font-bold text-ink">{t.merge.heading(selected.name)}</h5>
              <p class="text-sm text-ink-muted">{t.merge.intro}</p>
              <TopicPicker {nodes} branch={selected.temakor_fo} label={t.merge.heading(selected.name)} disabled={subtreeBlocked(nodes, selected)} value={targets} onchange={(v) => (targets = v)} />
            {:else if mode === "delete"}
              <h5 class="text-base font-bold text-ink">{t.remove.heading(selected.name)}</h5>
              {#if selected.total_count === 0}
                <p class="text-sm text-ink-muted">{t.remove.emptyNote}</p>
              {:else}
                <p class="text-sm text-ink-muted">{t.remove.withProblems(selected.total_count)}</p>
                <p class="text-base font-semibold text-ink" id="topic-del-to">{t.remove.moveTo}</p>
                <TopicPicker {nodes} branch={selected.temakor_fo} label={t.remove.moveTo} disabled={subtreeBlocked(nodes, selected)} value={targets} onchange={(v) => (targets = v)} currentId={parentOf?.id ?? null} />
              {/if}
            {/if}
            {#if formError && (mode === "move" || mode === "merge" || mode === "delete")}
              <p class="text-sm text-danger" role="alert">{formError}</p>
            {/if}
            <div class="flex gap-2">
              <Button type="submit" variant={mode === "delete" ? "danger" : "primary"} label={submitLabel} disabled={submitDisabled} />
              <Button variant="ghost" label={t.cancel} onclick={closeForm} />
            </div>
          </form>
        {/if}
      {:else}
        <p class="text-base text-ink-muted">{t.selectHint}</p>
      {/if}
    </div>
  </div>
</section>
