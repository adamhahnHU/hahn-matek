<!--
  Topic picker: the tree of one NAT branch as an indented list (always expanded). Used for "Áthelyezés…", "Összevonás…",
  the destination of a deleted subtree's problems, and the problem's topics (multi-select, first = primary).
-->
<script lang="ts">
  import Check from "@lucide/svelte/icons/check";

  import type { TemakorFo } from "../bindings/TemakorFo";
  import type { TopicNode } from "../bindings/TopicNode";
  import { hu } from "../i18n/hu";
  import { buildTree, type TreeItem } from "./tree";

  interface Props {
    nodes: TopicNode[];
    branch: TemakorFo;
    /** Ids that cannot be chosen. */
    disabled?: ReadonlySet<number>;
    /** Single: radio-like; multi: checkbox-like with a primary marker on the first id. */
    multi?: boolean;
    value: number[];
    onchange: (ids: number[]) => void;
    label: string;
    /** Shown after the name of this node ("jelenlegi hely"). */
    currentId?: number | null;
    currentNote?: string;
  }

  let { nodes, branch, disabled = new Set<number>(), multi = false, value, onchange, label, currentId = null, currentNote = "" }: Props = $props();

  const flat = $derived.by(() => {
    const out: TreeItem[] = [];
    const walk = (items: TreeItem[]) => items.forEach((i) => (out.push(i), walk(i.children)));
    walk(buildTree(nodes.filter((n) => n.temakor_fo === branch)));
    return out;
  });

  function pick(id: number) {
    if (!multi) return onchange([id]);
    onchange(value.includes(id) ? value.filter((v) => v !== id) : [...value, id]);
  }

  function makePrimary(id: number) {
    onchange([id, ...value.filter((v) => v !== id)]);
  }
</script>

<div class="max-h-72 overflow-y-auto rounded-card border border-line bg-paper py-1" role="group" aria-label={label}>
  {#each flat as it (it.node.id)}
    {@const n = it.node}
    {@const on = value.includes(n.id)}
    <div class="flex items-center gap-2 pr-2 {on ? 'bg-primary-subtle' : ''}" style:padding-left="{0.25 + (it.depth - 1) * 1.1}rem">
      <button
        type="button"
        aria-pressed={on}
        disabled={disabled.has(n.id)}
        class="flex min-h-8 min-w-0 flex-1 items-center gap-2 rounded-control px-2 text-left text-base disabled:opacity-45 {on ? 'font-semibold text-primary' : 'text-ink hover:bg-archive'}"
        onclick={() => pick(n.id)}
      >
        <span style:border-radius={multi ? undefined : "9999px"} class="inline-flex size-4 shrink-0 items-center justify-center rounded-control border {on ? 'border-primary bg-primary text-on-primary' : 'border-line-strong bg-paper'}" aria-hidden="true">
          {#if on}<Check size={12} strokeWidth={3} />{/if}
        </span>
        <span class="min-w-0 flex-1 truncate" title={n.name}>{n.name}</span>
        {#if n.id === currentId && currentNote}<span class="shrink-0 text-sm font-normal text-ink-muted">{currentNote}</span>{/if}
      </button>
      {#if multi && on}
        {#if value[0] === n.id}
          <span class="shrink-0 text-sm font-semibold text-primary">{hu.topics.problem.primary}</span>
        {:else}
          <button type="button" class="shrink-0 rounded-control px-1.5 text-sm text-primary underline hover:bg-paper" onclick={() => makePrimary(n.id)}>{hu.topics.problem.makePrimary}</button>
        {/if}
      {/if}
    </div>
  {/each}
</div>
