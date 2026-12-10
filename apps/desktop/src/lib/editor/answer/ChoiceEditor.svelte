<!-- Betűjel (ADR-027): optional text before the box and the correct letter (A–E buttons or any short text). -->
<script lang="ts">
  import type { AnswerSpace } from "../../bindings/AnswerSpace";
  import SegmentedControl from "../../components/SegmentedControl.svelte";
  import TextField from "../../components/TextField.svelte";
  import { hu } from "../../i18n/hu";
  import { CHOICE_LETTERS, choiceKey } from "../answer-space";

  type Choice = Extract<AnswerSpace, { kind: "choice" }>;

  let { space, onchange }: { space: Choice; onchange: (space: Choice) => void } = $props();
  const a = hu.editor.answer;

  const NONE = "-";
  const options = [{ value: NONE, label: a.choiceKeyClear }, ...CHOICE_LETTERS.map((l) => ({ value: l as string, label: l, title: a.choiceKeyTitle(l) }))];
  const picked = $derived(space.key === null ? NONE : (CHOICE_LETTERS as readonly string[]).includes(space.key) ? space.key : "");
  const other = $derived(space.key !== null && picked === "" ? space.key : "");
</script>

<div class="flex flex-col gap-2.5">
  <TextField
    label={a.choiceLabel}
    placeholder={a.choiceDefault}
    maxlength={60}
    bind:value={() => space.label ?? "", (v) => onchange({ ...space, label: v.trim() === "" ? null : v })}
  />
  <div class="flex flex-col gap-1.5">
    <span class="text-base font-semibold">{a.choiceKey}</span>
    <div class="flex flex-wrap items-end gap-3">
      <SegmentedControl label={a.choiceKey} {options} value={picked} onchange={(v) => onchange({ ...space, key: v === NONE ? null : v })} />
      <div class="w-28">
        <TextField label={a.choiceKeyOther} maxlength={3} bind:value={() => other, (v) => onchange({ ...space, key: choiceKey(v) })} />
      </div>
    </div>
  </div>
</div>
