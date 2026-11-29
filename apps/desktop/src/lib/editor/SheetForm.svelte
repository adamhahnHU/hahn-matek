<!--
  Sheet settings above the paper (SPEC §5.3): Cím, Típus (Témazáró / Gyakorló), Fejléc flags or subtitle/date,
  and the live point total.
-->
<script lang="ts">
  import Checkbox from "../components/Checkbox.svelte";
  import { hu } from "../i18n/hu";
  import { sheet } from "../state/sheet.svelte";

  interface Props {
    total: number;
  }

  let { total }: Props = $props();

  const f = hu.editor.form;
  const uid = $props.id();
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
        <Checkbox label={f.name} checked={sheet.ws.doc.header.name} onchange={(v) => sheet.setHeader("name", v)} />
        <Checkbox label={f.class} checked={sheet.ws.doc.header.class} onchange={(v) => sheet.setHeader("class", v)} />
        <Checkbox label={f.date} checked={sheet.ws.doc.header.date} onchange={(v) => sheet.setHeader("date", v)} />
        <Checkbox label={f.group} checked={sheet.ws.doc.header.group} onchange={(v) => sheet.setHeader("group", v)} />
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
  </div>
</section>
