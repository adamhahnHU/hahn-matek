<!--
  Settings → Források / Könyvek kezelése (SPEC §3.3, Addendum A): list grouped by kind with problem counts on the
  left, add/edit form on the right. Deleting keeps the problems (they lose only their source).
-->
<script lang="ts">
  import BookPlus from "@lucide/svelte/icons/book-plus";
  import Save from "@lucide/svelte/icons/save";
  import Trash from "@lucide/svelte/icons/trash";
  import { onMount } from "svelte";

  import { api } from "../api/commands";
  import { bank } from "../bank/store.svelte";
  import type { ExamLevel } from "../bindings/ExamLevel";
  import type { ExamSession } from "../bindings/ExamSession";
  import type { Source } from "../bindings/Source";
  import type { SourceCategory } from "../bindings/SourceCategory";
  import type { SourceKind } from "../bindings/SourceKind";
  import Button from "../components/Button.svelte";
  import Select from "../components/Select.svelte";
  import TextField from "../components/TextField.svelte";
  import { errorText } from "../errors";
  import { hu } from "../i18n/hu";
  import { ui } from "../state/ui.svelte";
  import { CATEGORIES, emptySource, kindFor, prepareSource, SHORT_LABEL_MAX, validateSource, type SourceErrors } from "./sources";

  const t = hu.settings.sources;
  const KINDS: SourceKind[] = ["textbook", "erettsegi", "own", "worksheet"];

  let sources: Source[] = $state([]);
  let draft = $state<Source | null>(null);
  let errors = $state<SourceErrors>({});
  let saving = $state(false);
  let confirmingDelete = $state(false);

  onMount(() => {
    void reload();
    // "+ Új könyv…" from the Feladatbank opens straight onto an empty form.
    startNew();
  });

  async function reload() {
    try {
      sources = await api.listSources();
    } catch (e) {
      ui.toast("error", errorText(e));
    }
  }

  function startNew() {
    draft = emptySource();
    errors = {};
    confirmingDelete = false;
  }

  function edit(s: Source) {
    draft = { ...s };
    errors = {};
    confirmingDelete = false;
  }

  /** Bring the delete confirmation into view (it may open below the fold on small screens). */
  function reveal(node: HTMLElement) {
    node.scrollIntoView({ block: "nearest", behavior: "smooth" });
  }

  const isNew = $derived(!!draft && !draft.id);
  const text = (v: string | null) => v ?? "";

  function fieldError(key: keyof SourceErrors): string | null {
    const e = errors[key];
    return e === "required" ? t.required : e === "year" ? t.examYearInvalid : null;
  }

  async function save() {
    if (!draft) return;
    errors = validateSource(draft);
    if (Object.keys(errors).length) return;
    saving = true;
    try {
      const saved = await api.saveSource(prepareSource(draft, sources.map((s) => s.id)));
      await reload();
      draft = { ...(sources.find((s) => s.id === saved.id) ?? saved) };
      ui.toast("ok", t.saved);
      void bank.sourcesChanged();
    } catch (e) {
      ui.toast("error", errorText(e));
    } finally {
      saving = false;
    }
  }

  async function remove() {
    if (!draft?.id) return;
    try {
      await api.deleteSource(draft.id);
      await reload();
      startNew();
      ui.toast("ok", t.deleted);
      void bank.sourcesChanged();
    } catch (e) {
      ui.toast("error", errorText(e));
    }
  }

  const gradeItems = [{ value: "", label: t.fields.gradeNone }, ...[9, 10, 11, 12].map((g) => ({ value: String(g), label: t.fields.gradeOption(g) }))];
  const categoryItems = CATEGORIES.map((c) => ({ value: c, label: t.categories[c] }));
  const sessionItems = [{ value: "", label: "—" }, ...(["majus", "oktober", "februar"] as const).map((s) => ({ value: s, label: hu.bank.exam.sessions[s] }))];
  const levelItems = [{ value: "", label: "—" }, ...(["kozep", "emelt"] as const).map((l) => ({ value: l, label: hu.bank.exam.levels[l] }))];
</script>

<section class="grid h-full min-h-0 grid-cols-[minmax(15rem,20rem)_minmax(0,1fr)]">
  <!-- List -->
  <div class="flex min-h-0 flex-col border-r border-line">
    <div class="shrink-0 px-5 pt-6 pb-3">
      <h3 class="text-2xl font-bold text-ink">{t.title}</h3>
      <p class="mt-1 text-base text-ink-muted">{t.intro}</p>
      <div class="mt-3"><Button variant="primary" icon={BookPlus} label={t.add} onclick={startNew} /></div>
    </div>
    <div class="min-h-0 flex-1 overflow-y-auto px-3 pb-4">
      {#if sources.length === 0}
        <p class="px-2 text-base text-ink-muted">{t.empty}</p>
      {/if}
      {#each KINDS as kind (kind)}
        {@const group = sources.filter((s) => s.kind === kind)}
        {#if group.length}
          <h4 class="mt-3 mb-1 px-2 text-sm font-bold tracking-caps text-ink-muted uppercase">{t.groups[kind]}</h4>
          {#each group as s (s.id)}
            {@const on = draft?.id === s.id}
            <button
              type="button"
              aria-current={on ? "true" : undefined}
              title={s.title}
              class="flex w-full items-baseline gap-2 rounded-control px-2 py-1.5 text-left transition-colors {on ? 'bg-primary-subtle text-primary' : 'text-ink hover:bg-archive'}"
              onclick={() => edit(s)}
            >
              <span class="min-w-0 flex-1 text-base break-words" class:font-semibold={on}>{s.title}</span>
              <span class="shrink-0 text-sm text-ink-muted tabular-nums">{t.count(s.problem_count)}</span>
            </button>
          {/each}
        {/if}
      {/each}
    </div>
  </div>

  <!-- Form -->
  <div class="min-h-0 overflow-y-auto px-8 py-6">
    {#if draft}
      <h3 class="text-xl font-bold text-ink">{isNew ? t.newTitle : t.editTitle}</h3>
      <form
        class="mt-4 grid max-w-3xl grid-cols-2 gap-x-6 gap-y-4"
        onsubmit={(e) => {
          e.preventDefault();
          void save();
        }}
      >
        <TextField class="col-span-2" label={t.fields.title} hint={t.fields.titleHint} bind:value={draft.title} error={fieldError("title")} />
        <TextField label={t.fields.shortLabel} hint={t.fields.shortLabelHint} bind:value={draft.short_label} counterMax={SHORT_LABEL_MAX} error={fieldError("short_label")} />
        <div class="flex flex-col gap-1">
          <label for="src-cat" class="text-base font-semibold text-ink">{t.fields.category}</label>
          <Select
            id="src-cat"
            class="[&_select]:h-9"
            value={draft.category}
            items={categoryItems}
            onchange={(v) => draft && (draft = { ...draft, category: v as SourceCategory, kind: kindFor(v as SourceCategory) })}
          />
          <p class="text-sm text-ink-muted">{t.kindNote[kindFor(draft.category)]}</p>
        </div>

        {#if draft.category === "erettsegi"}
          <div class="col-span-2 grid grid-cols-3 gap-4">
          <TextField
            label={t.fields.examYear}
            inputmode="numeric"
            value={draft.exam_year != null ? String(draft.exam_year) : ""}
            oninput={(e) => {
              const v = (e.currentTarget as HTMLInputElement).value.trim();
              if (draft) draft.exam_year = v === "" ? null : Number(v);
            }}
            error={fieldError("exam_year")}
          />
            <div class="flex flex-col gap-1">
              <label for="src-session" class="text-base font-semibold text-ink">{t.fields.examSession}</label>
              <Select id="src-session" class="[&_select]:h-9" value={draft.exam_session ?? ""} items={sessionItems} onchange={(v) => draft && (draft.exam_session = (v || null) as ExamSession | null)} />
              {#if fieldError("exam_session")}<p class="text-sm text-danger">{fieldError("exam_session")}</p>{/if}
            </div>
            <div class="flex flex-col gap-1">
              <label for="src-level" class="text-base font-semibold text-ink">{t.fields.examLevel}</label>
              <Select id="src-level" class="[&_select]:h-9" value={draft.exam_level ?? ""} items={levelItems} onchange={(v) => draft && (draft.exam_level = (v || null) as ExamLevel | null)} />
              {#if fieldError("exam_level")}<p class="text-sm text-danger">{fieldError("exam_level")}</p>{/if}
            </div>
          </div>
        {/if}

        {#if draft.category === "erettsegi" && draft.authors}
          <p class="col-span-2 -mt-2 text-sm text-ink-muted">{draft.authors}</p>
        {/if}
        <TextField class="col-span-2" label={t.fields.authors} hint={t.fields.optional} value={text(draft.authors)} oninput={(e) => draft && (draft.authors = (e.currentTarget as HTMLInputElement).value)} />
        <div class="flex flex-col gap-1">
          <label for="src-grade" class="text-base font-semibold text-ink">{t.fields.grade}</label>
          <Select id="src-grade" class="[&_select]:h-9" value={draft.grade_hint != null ? String(draft.grade_hint) : ""} items={gradeItems} onchange={(v) => draft && (draft.grade_hint = v ? Number(v) : null)} />
        </div>
        <TextField label={t.fields.edition} hint={t.fields.optional} value={text(draft.edition_year)} oninput={(e) => draft && (draft.edition_year = (e.currentTarget as HTMLInputElement).value)} />
        <TextField label={t.fields.isbn} hint={t.fields.optional} value={text(draft.isbn)} oninput={(e) => draft && (draft.isbn = (e.currentTarget as HTMLInputElement).value)} />

{#if confirmingDelete && !isNew}
          <div class="col-span-2 mt-2 flex flex-col gap-2 rounded-card border border-danger bg-danger-bg px-4 py-3" role="alertdialog" aria-label={t.delete} use:reveal>
            <p class="text-base font-semibold text-danger">{t.deleteConfirm(draft.title)}</p>
            <p class="text-base text-ink">{t.deleteKeep(draft.problem_count)}</p>
            <div class="flex gap-2">
              <Button variant="danger" icon={Trash} label={t.deleteYes} onclick={remove} />
              <Button variant="ghost" label={hu.actions.cancel} onclick={() => (confirmingDelete = false)} />
            </div>
          </div>
        {:else}
        <div class="col-span-2 mt-2 flex flex-wrap items-center gap-3 border-t border-line pt-4">
          <Button type="submit" variant="primary" icon={Save} label={saving ? t.saving : t.save} disabled={saving} />
          {#if !isNew}
            <Button variant="ghost" label={t.cancel} onclick={startNew} />
            <div class="ml-auto"><Button variant="danger" icon={Trash} label={t.delete} onclick={() => (confirmingDelete = true)} /></div>
          {/if}
        </div>

                {/if}
      </form>
    {:else}
      <p class="text-base text-ink-muted">{t.pick}</p>
    {/if}
  </div>
</section>
