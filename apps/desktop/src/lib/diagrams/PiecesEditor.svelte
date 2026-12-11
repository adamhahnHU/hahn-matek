<!-- The pieces of a piecewise function: a formula template and a domain per piece (no formula typing, INV-01). -->
<script lang="ts">
  import Plus from "@lucide/svelte/icons/plus";
  import Trash2 from "@lucide/svelte/icons/trash-2";

  import type { Piece } from "../bindings/Piece";
  import Button from "../components/Button.svelte";
  import Select from "../components/Select.svelte";
  import { hu } from "../i18n/hu";
  import { MAX_PIECES } from "./coordForms";
  import DomainFields from "./DomainFields.svelte";
  import FormulaText from "./FormulaText.svelte";
  import {
    FAMILY_FIELDS,
    PIECE_TYPES,
    coefUsesPi,
    defaultFamily,
    formulaRhs,
    getCoef,
    setCoef,
    switchFamily,
    type FamilyType,
  } from "./formula";
  import NumberField from "./NumberField.svelte";
  import { fill } from "./num";

  interface Props {
    pieces: Piece[];
    onChange: (pieces: Piece[]) => void;
    idPrefix: string;
    invalid?: boolean;
  }

  let { pieces, onChange, idPrefix, invalid = false }: Props = $props();

  const T = hu.diagrams.coordinate;
  const familyItems = PIECE_TYPES.map((t) => ({ value: t, label: T.families[t] }));

  function update(i: number, f: (p: Piece) => Piece) {
    onChange(pieces.map((p, j) => (j === i ? f($state.snapshot(p) as Piece) : p)));
  }

  function add() {
    const last = pieces.at(-1);
    const start = last?.domain.to?.value ?? 0;
    onChange([
      ...pieces,
      {
        family: defaultFamily("linear"),
        domain: { from: { value: start, closed: !(last?.domain.to?.closed ?? false) }, to: { value: start + 2, closed: true } },
      },
    ]);
  }
</script>

<div class="flex flex-col gap-3">
  <p class="text-base text-ink-muted">{T.piecesHint}</p>
  {#each pieces as piece, i (i)}
    <fieldset class="flex flex-col gap-3 rounded-control border border-line p-3">
      <legend class="px-1 text-base font-semibold text-ink">{fill(T.pieceTitle, { n: i + 1 })}</legend>
      <div class="flex flex-wrap items-end gap-3">
        <div class="flex min-w-48 flex-1 flex-col gap-1">
          <label for="{idPrefix}-pf{i}" class="text-base font-semibold text-ink">{T.pieceFamily}</label>
          <Select
            id="{idPrefix}-pf{i}"
            value={piece.family.type}
            items={familyItems}
            onchange={(t) => update(i, (p) => ({ ...p, family: switchFamily(p.family, t as FamilyType) }))}
          />
        </div>
        <Button
          variant="ghost"
          icon={Trash2}
          label={T.removePiece}
          aria-label={fill(T.removePieceNamed, { n: i + 1 })}
          disabled={pieces.length <= 1}
          onclick={() => onChange(pieces.filter((_, j) => j !== i))}
        />
      </div>
      <FormulaText segs={[{ text: "y = ", kind: "normal" }, ...formulaRhs(piece.family)]} />
      <div class="grid grid-cols-4 gap-3">
        {#each FAMILY_FIELDS[piece.family.type] as key (key)}
          <NumberField
            label={key === "base" ? T.base : key}
            pi={coefUsesPi(piece.family.type, key)}
            compact
            bind:value={() => getCoef(piece.family, key), (v) => update(i, (p) => ({ ...p, family: setCoef(p.family, key, v) }))}
          />
        {/each}
      </div>
      <DomainFields
        domain={piece.domain}
        idPrefix="{idPrefix}-pd{i}"
        {invalid}
        onChange={(d) => update(i, (p) => ({ ...p, domain: d }))}
      />
    </fieldset>
  {/each}
  <div><Button icon={Plus} label={T.addPiece} disabled={pieces.length >= MAX_PIECES} onclick={add} /></div>
</div>
