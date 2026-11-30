<!--
  Sheet settings above the paper (SPEC §5.3): Cím, Típus (Témazáró / Gyakorló), Fejléc flags or subtitle/date,
  and the live point total.
-->
<script lang="ts">
  import type { HeaderField } from "../bindings/HeaderField";
  import Checkbox from "../components/Checkbox.svelte";
  import { hu } from "../i18n/hu";
  import { printPrefs } from "../state/print-prefs.svelte";
  import { sheet } from "../state/sheet.svelte";
  import AnswerSpacePicker from "./answer/AnswerSpacePicker.svelte";

  interface Props {
    total: number;
  }

  let { total }: Props = $props();

  const f = hu.editor.form;
  const uid = $props.id();

  /** Fields a teacher can switch on or off for this one sheet (the full list lives in Beállítások → Nyomtatás). */
  const fieldChoices: [HeaderField, string][] = [
    ["name", f.name],
    ["class", f.class],
    ["date", f.date],
    ["group", f.group],
    ["score", f.score],
    ["grade", f.grade],
  ];
  const fields = $derived(sheet.headerFields);
</script>

<section class="hm-form rounded-card border border-line bg-paper px-4 py-3" aria-label={f.title}>
  <div class="grid grid-cols-[auto_1fr] items-center gap-x-3 gap-y-2.5">
    <label for="title-{uid}" class="text-base font-semibold text-ink">{f.title}</label>
    <input
      id="title-{uid}"
      class="h-9 w-full min-w-0 rounded-control border border-line-strong bg-paper px-2.5 text-base text-ink hover:border-ink-muted"
      placeholder={f.titlePlaceholder}
      value={sheet.ws.title}
      oninput={(e) => sheet.setTitle(e.currentTarget.value)}
    />

    <span class="text-base font-semibold text-ink" id="type-{uid}">{f.type}</span>
    <div class="flex flex-wrap gap-x-5 gap-y-1" role="radiogroup" aria-labelledby="type-{uid}">
      {#each [["temazaro", f.temazaro], ["gyakorlo", f.gyakorlo]] as const as [value, label] (value)}
        <label class="inline-flex cursor-pointer items-center gap-2 text-base text-ink">
          <input
            type="radio"
            class="size-[18px] accent-primary"
            name="doctype-{uid}"
            checked={sheet.ws.doc_type === value}
            onchange={() => sheet.setDocType(value)}
          />
          {label}
        </label>
      {/each}
    </div>

    {#if sheet.ws.doc_type === "temazaro"}
      <span class="text-base font-semibold text-ink">{f.header}</span>
      <div class="flex flex-wrap items-center gap-x-5 gap-y-1.5">
        {#each fieldChoices as [field, text] (field)}
          {@const on = fields.includes(field)}
          <Checkbox
            label={text}
            checked={on}
            disabled={on && fields.length === 1}
            title={on && fields.length === 1 ? f.lastField : ""}
            onchange={(v) => sheet.setHeaderField(field, v)}
          />
        {/each}
        <strong class="ml-auto text-base font-semibold text-ink tabular-nums" aria-live="polite">{f.total(total)}</strong>
      </div>
    {:else}
      <label for="sub-{uid}" class="text-base font-semibold text-ink">{f.subtitle}</label>
      <div class="flex flex-wrap items-center gap-x-4 gap-y-2">
        <input
          id="sub-{uid}"
          class="h-9 min-w-[12em] flex-[2] rounded-control border border-line-strong bg-paper px-2.5 text-base text-ink hover:border-ink-muted"
          placeholder={f.subtitlePlaceholder}
          value={sheet.ws.doc.subtitle}
          oninput={(e) => sheet.setSubtitle(e.currentTarget.value)}
        />
        <label class="flex min-w-[12em] flex-1 items-center gap-2 text-base font-semibold text-ink">
          {f.date}
          <input
            class="h-9 min-w-0 flex-1 rounded-control border border-line-strong bg-paper px-2.5 text-base font-normal text-ink hover:border-ink-muted"
            placeholder={f.datePlaceholder}
            value={sheet.ws.doc.date}
            oninput={(e) => sheet.setDate(e.currentTarget.value)}
          />
        </label>
        <strong class="ml-auto text-base font-semibold text-ink tabular-nums" aria-live="polite">{f.total(total)}</strong>
      </div>
    {/if}

    <span class="text-base font-semibold text-ink">{hu.editor.answer.label}</span>
    <div>
      <AnswerSpacePicker
        label={f.answerDefault}
        title={hu.editor.answer.sheetTitle}
        value={sheet.ws.doc.default_answer}
        fallback={printPrefs.prefs[sheet.ws.doc_type].default_answer}
        allowDefault
        defaultLabel={hu.editor.answer.sheetDefaultOption}
        onchange={(v) => sheet.setDefaultAnswer(v)}
      />
    </div>
  </div>
</section>
