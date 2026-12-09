/** Copy for duplicate review and merges (ADR-024 §3–5). Owner: the bank workstream. */
import type { DuplicateSignal } from "../../bindings/DuplicateSignal";
import type { FullerReason } from "../../bindings/FullerReason";

const num = (n: number): string => n.toLocaleString("hu-HU");
/** Letters whose Hungarian name starts with a vowel sound (a, e, ef, i, el, em, en, o, ö, er, es, u, ü, iksz) take "az". */
const article = (letter: string): string =>
  /^[aefilmnoörsuüx]/i.test(letter) ? "az" : "a";

export const dedup = {
  open: "Duplikátumok",
  openTitle: "Azonos vagy szinte azonos feladatok keresése a Feladatbankban",
  title: "Duplikátumok",
  description:
    "Ugyanaz a feladat többször is bekerülhetett a bankba. Összevonáskor a teljesebb változat marad meg, és semmi sem vész el.",
  searching: "Duplikátumok keresése…",
  none: "Nem találtunk duplikátumot a Feladatbankban.",
  done: "Minden duplikátumot átnéztél.",
  progress: (i: number, n: number) => `${num(i)}. pár / ${num(n)}`,
  keepHeading: "Ez marad meg",
  otherHeading: "Ez kerül mellé összevont változatként",
  problemNo: (id: number) => `#${id}`,
  signals: {
    exam_key: "Ugyanaz az érettségi feladat (azonos feladatsor és sorszám)",
    content_hash: "A szövegük azonos",
    near_match: "A szövegük szinte azonos, a számok egyeznek",
  } satisfies Record<DuplicateSignal, string>,
  similarity: (p: number) => `${num(p)}%-ban egyezik`,
  reasons: {
    scoring_guide: "A megmaradó változatnak van hivatalos javítási útmutatója.",
    official_solution: "A megmaradó változat megoldása a hivatalos megoldás.",
    has_solution: "A megmaradó változatnak van megoldása.",
    more_sub_parts: "A megmaradó változatnak több részfeladata van.",
    more_parametric_figures:
      "A megmaradó változatban több szerkeszthető ábra van.",
    more_figures: "A megmaradó változatban több ábra van.",
    official_points: "A megmaradó változatnak hivatalos pontszáma van.",
    longer_statement: "A megmaradó változat szövege teljesebb.",
    older: "A két változat egyformán teljes; a régebbi marad meg.",
  } satisfies Record<FullerReason, string>,
  automatic: "Biztos egyezés: ugyanaz az érettségi feladat, azonos szöveggel.",
  carryHeading: "Átvesszük a másik változatból:",
  carryTags: (tags: string) => `Címkék: ${tags}`,
  carryChapter: (ch: string) => `Fejezet: ${ch}`,
  carryFigures: (n: number) => `${num(n)} ábra`,
  carryNothing: "A másik változatból nincs mit átvenni.",
  solutionLabel: "Megoldás",
  figuresLabel: "Ábrák",
  tagsLabel: "Címkék",
  noSolution: "Nincs megoldás",
  hasSolution: "Van megoldás",
  officialSolution: "Hivatalos megoldás",
  merge: "Összevonás (a teljesebb marad)",
  keepBoth: "Mindkettő marad",
  notSame: "Nem ugyanaz",
  notSameTitle: "Ezt a párt többé nem ajánljuk fel",
  merged: (keep: number) => `Összevonva: a #${keep} feladat maradt meg.`,
  close: "Bezárás",
  // Problem details
  variantsHeading: "Összevont változatok",
  variantFrom: (src: string) => `Forrás: ${src}`,
  variantSubset: (part: string) => `csak ${article(part)} ${part}) rész`,
  split: "Szétválasztás",
  splitTitle: "A két változat újra külön feladat lesz",
  splitDone:
    "A változatot szétválasztottuk, újra külön feladatként szerepel a bankban.",
  // Word import staging
  stagedFuller: (id: number) =>
    `Ez a feladat már megvan a bankban (#${id}) teljesebb változatban. Mentéskor összevonjuk vele: a teljesebbet tartjuk meg.`,
  stagedReplaces: (id: number) =>
    `Ez a feladat már megvan a bankban (#${id}), de ez a változat a teljesebb. Mentéskor összevonjuk: ez marad meg.`,
  stagedSimilar: (id: number) =>
    `Hasonló feladat már van a bankban (#${id}). Mentés után a Duplikátumok között átnézheted.`,
  stagedMerged: (n: number) =>
    `${num(n)} feladatot összevontunk a bankban már meglévő változatával.`,
} as const;
