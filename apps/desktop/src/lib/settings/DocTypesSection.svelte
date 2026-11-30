<!--
  Beállítások → Dokumentumtípusok (ADR-018): the list of document types on the left, the selected type on the right —
  name, file-name code, the header designer, the default answer space, columns and heading overrides. Built-in types
  can be reset, custom ones copied and deleted. Everything is saved by itself ("Mentve").
-->
<script lang="ts">
  import CircleAlert from "@lucide/svelte/icons/circle-alert";
  import CircleCheck from "@lucide/svelte/icons/circle-check";
  import Copy from "@lucide/svelte/icons/copy";
  import LoaderCircle from "@lucide/svelte/icons/loader-circle";
  import Plus from "@lucide/svelte/icons/plus";
  import RotateCcw from "@lucide/svelte/icons/rotate-ccw";
  import Trash2 from "@lucide/svelte/icons/trash-2";
  import { onMount } from "svelte";

  import type { DocTypeDef } from "../bindings/DocTypeDef";
  import type { HeaderLayout } from "../bindings/HeaderLayout";
  import type { PointsPlacement } from "../bindings/PointsPlacement";
  import type { TaskNumberStyle } from "../bindings/TaskNumberStyle";
  import Button from "../components/Button.svelte";
  import Checkbox from "../components/Checkbox.svelte";
  import Select from "../components/Select.svelte";
  import TextField from "../components/TextField.svelte";
  import AnswerSpacePicker from "../editor/answer/AnswerSpacePicker.svelte";
  import { hu } from "../i18n/hu";
  import { printPrefs } from "../state/print-prefs.svelte";
  import { MAX_TYPES, copyName, duplicateType, newBlankType, sanitizeFileCode, uniqueName } from "./header-logic";
  import type { HeaderCtx } from "./header-view";
  import HeaderDesigner from "./HeaderDesigner.svelte";
  import { defaultPrintPrefs } from "./print-logic";

  const t = hu.settings.docTypes;
  const p = hu.settings.print;
  const uid = $props.id();

  onMount(() => void printPrefs.load());

  const prefs = $derived(printPrefs.prefs);
  let selId: string | null = $state(null);
  let confirm: "delete" | "reset" | null = $state(null);

  const def = $derived(prefs.doc_types.find((d) => d.id === selId) ?? prefs.doc_types[0]!);
  const names = $derived(prefs.doc_types.map((d) => d.name));

  const ctx: HeaderCtx = $derived({
    title: t.sampleTitle,
    subtitle: t.sampleSubtitle,
    date: "",
    group: "A",
    total: 40,
    timeMinutes: prefs.time_minutes,
    school: prefs.school_name,
    teacher: prefs.teacher_name,
    tasks: [5, 6, 4, 7, 8, 10].map((points, i) => ({ number: i + 1, points })),
  });

  const GLOBAL = "";
  const styleItems = $derived([
    { value: GLOBAL, label: t.followGlobal },
    ...(Object.keys(p.styles) as TaskNumberStyle[]).map((v) => ({ value: v as string, label: p.styles[v] })),
  ]);
  const placementItems = $derived([
    { value: GLOBAL, label: t.followGlobal },
    ...(Object.keys(p.placements) as PointsPlacement[]).map((v) => ({ value: v as string, label: p.placements[v] })),
  ]);

  function edit(change: (d: DocTypeDef) => void): void {
    const id = def.id;
    printPrefs.update((x) => {
      const d = x.doc_types.find((y) => y.id === id);
      if (d) change(d);
    });
  }

  function pick(id: string): void {
    selId = id;
    confirm = null;
  }

  function add(): void {
    if (prefs.doc_types.length >= MAX_TYPES) return;
    const d = newBlankType(uniqueName(t.newName, names), prefs.doc_types.map((x) => x.id));
    printPrefs.update((x) => void x.doc_types.push(d));
    pick(d.id);
  }

  function duplicate(): void {
    if (prefs.doc_types.length >= MAX_TYPES) return;
    const d = duplicateType(def, copyName(t.copyPrefix, def.name, names), prefs.doc_types.map((x) => x.id));
    printPrefs.update((x) => void x.doc_types.push(d));
    pick(d.id);
  }

  function remove(): void {
    const id = def.id;
    printPrefs.update((x) => {
      x.doc_types = x.doc_types.filter((d) => d.id !== id);
    });
    pick(prefs.doc_types[0]!.id);
  }

  function reset(): void {
    const id = def.id;
    const original = defaultPrintPrefs().doc_types.find((d) => d.id === id);
    if (original)
      printPrefs.update((x) => {
        const i = x.doc_types.findIndex((d) => d.id === id);
        if (i >= 0) x.doc_types[i] = original;
      });
    confirm = null;
  }

  const fallbackName = $derived(prefs.doc_types.find((d) => d.id !== def.id)?.name ?? def.name);
</script>

<section class="flex min-h-full flex-col gap-4 px-8 py-6">
  <div class="flex items-center gap-3">
    <h3 class="text-2xl font-bold text-ink">{t.title}</h3>
    <span class="ml-auto inline-flex items-center gap-1.5 text-base text-ink-muted" role="status" aria-live="polite">
      {#if printPrefs.status === "saving"}
        <LoaderCircle size={15} class="hm-spin" aria-hidden="true" />{t.saving}
      {:else if printPrefs.status === "saved"}
        <CircleCheck size={15} class="text-ok" aria-hidden="true" />{t.saved}
      {:else if printPrefs.status === "error"}
        <CircleAlert size={15} class="text-warn-ink" aria-hidden="true" /><span class="text-warn-ink">{t.failed}</span>
      {/if}
    </span>
  </div>
  <p class="-mt-2 max-w-3xl text-base text-ink-muted">{t.intro}</p>

  <div class="grid grid-cols-[14rem_minmax(0,1fr)] items-start gap-x-6 border-t border-line pt-4">
    <nav class="flex flex-col gap-1" aria-label={t.listLabel}>
      {#each prefs.doc_types as d (d.id)}
        {@const on = d.id === def.id}
        <button
          type="button"
          aria-current={on ? "true" : undefined}
          class="flex min-h-11 flex-col items-start rounded-control border px-3 py-1.5 text-left {on
            ? 'border-primary bg-primary-subtle'
            : 'border-line bg-paper hover:bg-archive'}"
          onclick={() => pick(d.id)}
        >
          <span class="w-full truncate text-base font-semibold {on ? 'text-primary' : 'text-ink'}">{d.name}</span>
          <span class="text-sm text-ink-muted">{d.file_code}{d.builtin ? ` · ${t.builtinTag}` : ""}</span>
        </button>
      {/each}
      <div class="mt-2">
        <Button variant="secondary" icon={Plus} label={t.add} disabled={prefs.doc_types.length >= MAX_TYPES} title={prefs.doc_types.length >= MAX_TYPES ? t.maxTypes : undefined} onclick={add} />
      </div>
    </nav>

    <div class="flex min-w-0 flex-col gap-5">
      <div class="flex flex-wrap items-end gap-x-5 gap-y-3">
        <TextField
          class="min-w-64 flex-1"
          label={t.name}
          placeholder={t.namePlaceholder}
          maxlength={60}
          bind:value={() => def.name, (v) => edit((d) => { d.name = v; })}
        />
        <TextField
          class="w-48"
          label={t.fileCode}
          hint={t.fileCodeHint}
          maxlength={4}
          bind:value={() => def.file_code, (v) => edit((d) => { d.file_code = sanitizeFileCode(v); })}
        />
        <div class="flex gap-2 pb-1">
          <Button variant="secondary" icon={Copy} label={t.duplicate} disabled={prefs.doc_types.length >= MAX_TYPES} onclick={duplicate} />
          {#if def.builtin}
            <Button variant="secondary" icon={RotateCcw} label={t.resetDefault} onclick={() => (confirm = "reset")} />
          {:else}
            <Button variant="danger" icon={Trash2} label={t.remove} onclick={() => (confirm = "delete")} />
          {/if}
        </div>
      </div>

      {#if confirm}
        <div class="flex flex-wrap items-center gap-3 rounded-card border border-line-strong bg-archive px-4 py-3" role="alert">
          <p class="min-w-0 flex-1 text-base text-ink">{confirm === "delete" ? t.removeConfirm(def.name, fallbackName) : t.resetConfirm(def.name)}</p>
          {#if confirm === "delete"}
            <Button variant="danger" icon={Trash2} label={t.removeYes} onclick={remove} />
          {:else}
            <Button variant="primary" icon={RotateCcw} label={t.resetYes} onclick={reset} />
          {/if}
          <Button variant="ghost" label={t.cancel} onclick={() => (confirm = null)} />
        </div>
      {/if}

      <div>
        <h4 class="text-lg font-bold text-ink">{t.headerTitle}</h4>
        <p class="mb-2 text-base text-ink-muted">{t.headerHint}</p>
        {#key def.id}
          <HeaderDesigner
            layout={def.header}
            {ctx}
            fontPt={prefs.font_size_pt}
            onchange={(l: HeaderLayout) => edit((d) => { d.header = l; })}
          />
        {/key}
      </div>

      <div class="flex flex-col gap-4 border-t border-line pt-4">
        <h4 class="text-lg font-bold text-ink">{t.optionsTitle}</h4>
        <div>
          <h5 class="text-base font-semibold text-ink">{t.answerTitle}</h5>
          <p class="mb-2 text-base text-ink-muted">{t.answerHint}</p>
          <AnswerSpacePicker value={def.default_answer} fallback={def.default_answer} onchange={(v) => v && edit((d) => { d.default_answer = v; })} />
        </div>
        <Checkbox label={t.twoColumns} checked={def.two_columns} onchange={(v) => edit((d) => { d.two_columns = v; })} />
        <div class="grid max-w-2xl grid-cols-2 gap-x-6 gap-y-4">
          <div class="flex flex-col gap-1">
            <label for="dt-style-{uid}" class="text-base font-semibold text-ink">{t.numberStyle}</label>
            <Select id="dt-style-{uid}" value={def.number_style ?? GLOBAL} items={styleItems} onchange={(v) => edit((d) => { d.number_style = v === GLOBAL ? null : (v as TaskNumberStyle); })} />
          </div>
          <div class="flex flex-col gap-1">
            <label for="dt-points-{uid}" class="text-base font-semibold text-ink">{t.pointsPlacement}</label>
            <Select id="dt-points-{uid}" value={def.points_placement ?? GLOBAL} items={placementItems} onchange={(v) => edit((d) => { d.points_placement = v === GLOBAL ? null : (v as PointsPlacement); })} />
          </div>
        </div>
      </div>
    </div>
  </div>
</section>
