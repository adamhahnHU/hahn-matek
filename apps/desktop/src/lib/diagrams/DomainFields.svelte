<!-- Domain of a function or piece: each end is closed (filled dot), open (hollow dot) or unbounded. -->
<script lang="ts">
  import type { Domain } from "../bindings/Domain";
  import Select from "../components/Select.svelte";
  import { hu } from "../i18n/hu";
  import { END_KINDS, endKind, setEndKind, setEndValue, type EndKind } from "./coordForms";
  import NumberField from "./NumberField.svelte";
  import { fill } from "./num";

  interface Props {
    domain: Domain;
    onChange: (d: Domain) => void;
    /** Used for unique control ids. */
    idPrefix: string;
    invalid?: boolean;
  }

  let { domain, onChange, idPrefix, invalid = false }: Props = $props();

  const T = hu.diagrams.coordinate;
  const kindItems = END_KINDS.map((k) => ({ value: k, label: T.endKinds[k] }));
  const ends = [
    { which: "from", label: T.domainFrom, fallback: -2 },
    { which: "to", label: T.domainTo, fallback: 2 },
  ] as const;
</script>

<div class="grid grid-cols-2 gap-3">
  {#each ends as end (end.which)}
    {@const kind = endKind(domain[end.which])}
    <div class="flex flex-col gap-2">
      <label for="{idPrefix}-{end.which}" class="text-base font-semibold text-ink">{end.label}</label>
      <Select
        id="{idPrefix}-{end.which}"
        value={kind}
        items={kindItems}
        label={fill(T.endKindLabel, { end: end.label })}
        onchange={(k) => onChange(setEndKind(domain, end.which, k as EndKind, end.fallback))}
      />
      {#if kind !== "none"}
        <NumberField
          label={end.which === "from" ? T.min : T.max}
          compact
          {invalid}
          bind:value={() => domain[end.which]?.value ?? end.fallback, (v) => onChange(setEndValue(domain, end.which, v))}
        />
      {/if}
    </div>
  {/each}
</div>
