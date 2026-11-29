<!-- Source (Könyv / Forrás) picker shared by the inbox review and the Word import. "" = no source. -->
<script lang="ts">
  import { onMount } from "svelte";

  import { api } from "../api/commands";
  import type { Source } from "../bindings/Source";
  import { bank } from "../bank/store.svelte";
  import Select, { type SelectGroup, type SelectOption } from "../components/Select.svelte";
  import { hu } from "../i18n/hu";

  interface Props {
    value: string | null;
    onchange: (id: string | null) => void;
    label: string;
    noneLabel: string;
    id?: string;
    /** Options that do not exist yet (e.g. a source created on approval); shown after the "none" option. */
    extra?: SelectOption[];
  }

  let { value, onchange, label, noneLabel, id, extra = [] }: Props = $props();
  let sources: Source[] = $state(bank.sources);

  onMount(() => {
    if (sources.length === 0) void api.listSources().then((s) => (sources = s), () => {});
  });

  const g = hu.settings.sources.groups;
  const items = $derived.by<(SelectOption | SelectGroup)[]>(() => {
    const groups: [string, Source[]][] = [
      [g.textbook, sources.filter((s) => s.kind === "textbook")],
      [g.erettsegi, sources.filter((s) => s.kind === "erettsegi")],
      [g.own, sources.filter((s) => s.kind === "own")],
      [g.worksheet, sources.filter((s) => s.kind === "worksheet")],
    ];
    return [
      { value: "", label: noneLabel },
      ...extra.filter((x) => !sources.some((s) => s.id === x.value)),
      ...groups.filter(([, list]) => list.length).map(([group, list]) => ({ group, options: list.map((s) => ({ value: s.id, label: s.title })) })),
    ];
  });
</script>

<Select {...(id ? { id } : {})} {label} {items} value={value ?? ""} onchange={(v) => onchange(v === "" ? null : v)} />
