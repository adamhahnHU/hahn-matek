/** Pure formatting helpers for the Feladatbank (no DOM, unit-tested). */
import type { ExamPart } from "../bindings/ExamPart";
import type { ProblemCard } from "../bindings/ProblemCard";
import type { SourceBadge } from "../bindings/SourceBadge";
import { hu } from "../i18n/hu";

/** Lowercase + strip all diacritics (Hungarian ő/ű included: NFD splits the double acute). */
export function foldAccents(s: string): string {
  return s.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();
}

/** Stable slug id from a title with Hungarian accent folding: "Sokszínű Matematika 10." → "sokszinu-matematika-10". */
export function slugify(title: string, maxLen = 48): string {
  const slug = foldAccents(title)
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "");
  return slug.slice(0, maxLen).replace(/-+$/g, "");
}

/** `slugify` + numeric suffix until the id is not in `taken`; falls back to "forras" for empty titles. */
export function uniqueSlug(title: string, taken: Iterable<string>): string {
  const used = new Set(taken);
  const base = slugify(title) || "forras";
  if (!used.has(base)) return base;
  for (let i = 2; ; i++) {
    const candidate = `${base}-${i}`;
    if (!used.has(candidate)) return candidate;
  }
}

/** "II/A." → "II", "I." → "I". */
export function partRoman(part: ExamPart): string {
  return part.split("/")[0]!.replace(/\.$/, "");
}

/** "2011. május" from a source badge, or null when the year is unknown. */
export function examDate(source: Pick<SourceBadge, "exam_year" | "exam_session">): string | null {
  if (source.exam_year == null) return null;
  return source.exam_session
    ? `${source.exam_year}. ${hu.bank.exam.sessionsLower[source.exam_session]}`
    : `${source.exam_year}.`;
}

type BadgeInput = Pick<ProblemCard, "source" | "exam_part" | "exam_number" | "points">;

/** Érettségi metadata badge, e.g. `ÉRETTSÉGI • 2011. május • Közép • II/13 • 12 p`. Null for non-Érettségi problems. */
export function erettsegiBadge(card: BadgeInput): string | null {
  const s = card.source;
  if (!s || s.kind !== "erettsegi") return null;
  const parts: string[] = [hu.bank.exam.badge];
  const date = examDate(s);
  if (date) parts.push(date);
  if (s.exam_level) parts.push(hu.bank.exam.levelsShort[s.exam_level]);
  if (card.exam_part && card.exam_number != null) parts.push(`${partRoman(card.exam_part)}/${card.exam_number}`);
  else if (card.exam_number != null) parts.push(String(card.exam_number));
  else if (card.exam_part) parts.push(card.exam_part);
  if (card.points != null) parts.push(hu.bank.exam.points(card.points));
  return parts.join(" • ");
}

/** Muted source line for textbook / own problems, e.g. `Sokszínű 10. • 145/8`. */
export function sourceLine(card: Pick<ProblemCard, "source" | "source_ref">): string {
  const label = card.source?.short_label ?? hu.bank.card.noSource;
  return card.source_ref ? `${label} • ${card.source_ref}` : label;
}

export function difficultyLabel(n: number): string {
  return hu.bank.difficulty[n as 1 | 2 | 3 | 4 | 5] ?? "";
}

export function difficultyHint(n: number): string {
  return hu.bank.difficultyHint[n as 1 | 2 | 3 | 4 | 5] ?? "";
}
