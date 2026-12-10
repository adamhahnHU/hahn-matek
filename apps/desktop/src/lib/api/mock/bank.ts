/**
 * Mock handlers for status, sources, problems, facets, normalize and AI settings ("Bemutató mód").
 * Owner: the bank workstream. The data mirrors the real starter bank: 30 NAT 2020 problems (grades 9–12, all five
 * branches, both levels) incl. 8 Érettségi problems from two papers. Append `?bank=20000` to the URL to add synthetic
 * rows for scroll-performance checks.
 */
import type { AiSettings } from "../../bindings/AiSettings";
import type { AiSettingsView } from "../../bindings/AiSettingsView";
import type { AppStatus } from "../../bindings/AppStatus";
import type { ConnectionResult } from "../../bindings/ConnectionResult";
import type { ExamPart } from "../../bindings/ExamPart";
import type { Facets } from "../../bindings/Facets";
import type { Figure } from "../../bindings/Figure";
import type { ModelOption } from "../../bindings/ModelOption";
import type { Ordering } from "../../bindings/Ordering";
import type { Problem } from "../../bindings/Problem";
import type { ProblemCard } from "../../bindings/ProblemCard";
import type { ProblemInput } from "../../bindings/ProblemInput";
import type { ProviderKind } from "../../bindings/ProviderKind";
import type { ScoringGuide } from "../../bindings/ScoringGuide";
import type { SearchPage } from "../../bindings/SearchPage";
import type { SearchQuery } from "../../bindings/SearchQuery";
import type { JsonValue } from "../../bindings/serde_json/JsonValue";
import type { Source } from "../../bindings/Source";
import type { SourceBadge } from "../../bindings/SourceBadge";
import type { Szint } from "../../bindings/Szint";
import type { TemakorFo } from "../../bindings/TemakorFo";
import type { Tier } from "../../bindings/Tier";
import type { Tipus } from "../../bindings/Tipus";
import { inboxPhotoDataUrl } from "./photo";
import type { Handlers } from "./index";

// ---------------------------------------------------------------------------------------------------------------
// Tiny Markdown-math → Tiptap JSON builder (mock data only; the real seed goes through `hm_math_core::doc`).
// Paragraphs are separated by blank lines; `$…$` inline math, `$$…$$` display math, lines `a) …` sub-parts,
// `**bold**`, and `[[fig:<id>]]` a figure reference.

type Node = { type: string; attrs?: Record<string, unknown>; content?: Node[]; text?: string; marks?: { type: string }[] };

function inlines(src: string): Node[] {
  const out: Node[] = [];
  const re = /\$([^$]+)\$|\*\*([^*]+)\*\*/g;
  let last = 0;
  for (let m = re.exec(src); m; m = re.exec(src)) {
    if (m.index > last) out.push({ type: "text", text: src.slice(last, m.index) });
    if (m[1] !== undefined) out.push({ type: "mathInline", attrs: { latex: m[1].trim() } });
    else out.push({ type: "text", text: m[2]!, marks: [{ type: "bold" }] });
    last = m.index + m[0].length;
  }
  if (last < src.length) out.push({ type: "text", text: src.slice(last) });
  return out;
}

function block(par: string): Node {
  const t = par.trim();
  // `[[fig:t1]]`, or with layout: `[[fig:t1 right wrap 45]]` (align, text wrap ADR-026, width in mm).
  const fig = /^\[\[fig:([\w-]+)((?: [\w]+)*)\]\]$/.exec(t);
  if (fig) {
    const attrs: Record<string, unknown> = { ref: fig[1] };
    for (const opt of (fig[2] ?? "").trim().split(" ").filter(Boolean)) {
      if (opt === "left" || opt === "right") attrs["align"] = opt;
      else if (opt === "wrap") attrs["wrap"] = true;
      else if (/^\d+$/.test(opt)) attrs["widthMm"] = Number(opt);
    }
    return { type: "figure", attrs };
  }
  if (t.startsWith("$$") && t.endsWith("$$")) return { type: "mathDisplay", attrs: { latex: t.slice(2, -2).trim() } };
  return { type: "paragraph", content: inlines(t) };
}

export function md(src: string): JsonValue {
  const content: Node[] = [];
  for (const chunk of src.trim().split(/\n\s*\n/)) {
    const lines = chunk.split("\n");
    const lead: string[] = [];
    const parts: string[][] = [];
    let start = 1;
    for (const line of lines) {
      const m = /^([a-z])\)\s+/.exec(line);
      if (m) {
        if (parts.length === 0) start = m[1]!.charCodeAt(0) - 96;
        parts.push([line.slice(m[0].length)]);
      } else if (parts.length) parts[parts.length - 1]!.push(line);
      else lead.push(line);
    }
    if (lead.length) content.push(block(lead.join(" ")));
    if (parts.length) {
      content.push({
        type: "orderedList",
        attrs: { start, type: "a" },
        content: parts.map((p) => ({ type: "listItem", content: [block(p.join(" "))] })),
      });
    }
  }
  return { type: "doc", content } as unknown as JsonValue;
}

function plainText(doc: JsonValue | null): string {
  const out: string[] = [];
  const walk = (n: Node) => {
    if (n.text) out.push(n.text);
    const latex = n.attrs?.["latex"];
    if (typeof latex === "string") out.push(latex.replace(/\\[a-z]+/gi, " ").replace(/[{}]/g, ""));
    n.content?.forEach(walk);
  };
  if (doc) walk(doc as unknown as Node);
  return out.join(" ").replace(/\s+/g, " ").trim();
}

const fold = (s: string) => s.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();

// ---------------------------------------------------------------------------------------------------------------
// Sources

function src(p: Partial<Source> & Pick<Source, "id" | "title" | "short_label" | "category" | "kind">): Source {
  return {
    authors: null,
    grade_hint: null,
    edition_year: null,
    isbn: null,
    exam_year: null,
    exam_session: null,
    exam_level: null,
    problem_count: 0,
    ...p,
  };
}

const SOURCES: Source[] = [
  src({ id: "sajat-feladatok", title: "Saját feladatok", short_label: "Saját", category: "sajat", kind: "own" }),
  src({ id: "sokszinu-mat-9", title: "Sokszínű Matematika 9.", short_label: "Sokszínű 9.", category: "tankonyv", kind: "textbook", authors: "Mozaik Kiadó", grade_hint: 9, edition_year: "2020" }),
  src({ id: "sokszinu-mat-10", title: "Sokszínű Matematika 10.", short_label: "Sokszínű 10.", category: "tankonyv", kind: "textbook", authors: "Mozaik Kiadó", grade_hint: 10, edition_year: "2020" }),
  src({ id: "sokszinu-mat-11", title: "Sokszínű Matematika 11.", short_label: "Sokszínű 11.", category: "tankonyv", kind: "textbook", authors: "Mozaik Kiadó", grade_hint: 11, edition_year: "2021" }),
  src({ id: "sokszinu-mat-12", title: "Sokszínű Matematika 12.", short_label: "Sokszínű 12.", category: "tankonyv", kind: "textbook", authors: "Mozaik Kiadó", grade_hint: 12, edition_year: "2021" }),
  src({ id: "feladatgyujtemeny-1", title: "Matematika feladatgyűjtemény I.", short_label: "Gyűjtemény I.", category: "feladatgyujtemeny", kind: "textbook", authors: "Oktatási Hivatal" }),
  src({ id: "erettsegi-2011-majus-kozep", title: "Érettségi 2011. május – Középszint", short_label: "Érettségi", category: "erettsegi", kind: "erettsegi", authors: "Oktatási Hivatal", exam_year: 2011, exam_session: "majus", exam_level: "kozep" }),
  src({ id: "erettsegi-2024-majus-kozep", title: "Érettségi 2024. május – Középszint", short_label: "Érettségi", category: "erettsegi", kind: "erettsegi", authors: "Oktatási Hivatal", exam_year: 2024, exam_session: "majus", exam_level: "kozep" }),
];

// ---------------------------------------------------------------------------------------------------------------
// Figures (valid DiagramSpec JSON per bindings/DiagramSpec.ts)

const FIG = {
  venn: (id: string, texts: Record<string, string>): Figure => ({
    kind: "parametric",
    id,
    width_mm: 60,
    spec: { kind: "venn", set_count: 2, set_labels: ["A", "B", "C"], universe: true, universe_label: "H", shaded: [], region_texts: texts },
  }),
  line: (id: string): Figure => ({
    kind: "parametric",
    id,
    width_mm: 70,
    spec: {
      kind: "coordinate", x_min: -2, x_max: 4, y_min: -7, y_max: 5, grid: true, tick_labels: true,
      functions: [{ name: "f", family: { type: "linear", m: 2, b: -3 }, dashed: false, show_label: true }],
      points: [], auto_key_points: true,
    },
  }),
  parabola: (id: string): Figure => ({
    kind: "parametric",
    id,
    width_mm: 70,
    spec: {
      kind: "coordinate", x_min: -1, x_max: 5, y_min: -2, y_max: 6, grid: true, tick_labels: true,
      functions: [{ name: "f", family: { type: "quadratic", a: 1, b: -4, c: 3 }, dashed: false, show_label: true }],
      points: [], auto_key_points: true,
    },
  }),
  rightTriangle: (id: string): Figure => ({
    kind: "parametric",
    id,
    width_mm: 70,
    spec: {
      kind: "triangle", template: "right", sides: [5, 8.66, 10], vertex_labels: ["A", "B", "C"],
      side_labels: ["a", "b", "c = 10 cm"], angle_labels: ["α = 30°", "", ""], angle_arcs: [true, false, false],
      right_angle_mark: true, altitude: null, median: null, bisector: null, circumcircle: false, incircle: false,
    },
  }),
  cylinder: (id: string): Figure => ({
    kind: "parametric",
    id,
    width_mm: 50,
    spec: { kind: "shape", shape: "cylinder", a: 0, b: 0, c: 0, h: 10, r: 4, angle_deg: 0, labels: { r: "r = 4 cm", m: "m = 10 cm" }, vertex_labels: false, show_height: true, show_radius: true },
  }),
  numberLine: (id: string): Figure => ({
    kind: "parametric",
    id,
    width_mm: 80,
    spec: { kind: "number_line", min: -5, max: 5, step: 1, label_every: 1, intervals: [{ from: { value: -2, closed: true }, to: { value: 3, closed: false }, label: "" }] },
  }),
  cubeNet: (id: string): Figure => ({ kind: "asset", id, path: "seed/kocka-halo.png", mime: "image/png", alt_hu: "Kocka hálója", width_mm: 55 }),
};

// ---------------------------------------------------------------------------------------------------------------
// Problems

interface Seed {
  id: number;
  ev: number;
  sz: Szint;
  tem: TemakorFo;
  al: string;
  neh: number;
  tip?: Tipus;
  src: string | null;
  ref?: string;
  ch?: string;
  pts?: number;
  tags?: string[];
  q: string;
  sol?: string;
  figs?: Figure[];
  part?: ExamPart;
  num?: number;
  off?: number;
  guide?: ScoringGuide;
}

const SEEDS: Seed[] = [
  { id: 1001, ev: 9, sz: "kozepszint", tem: "gondolkodasi_modszerek", al: "Halmazműveletek", neh: 1, src: "sokszinu-mat-9", ref: "28/3", ch: "I. Halmazok", pts: 3, tags: ["Bemelegítő"],
    q: "Legyen $A = \\{1; 2; 3; 4; 5; 6\\}$ és $B = \\{4; 5; 6; 7; 8\\}$. Add meg a következő halmazokat!\na) $A \\cap B$\nb) $A \\cup B$\nc) $A \\setminus B$",
    sol: "a) $A \\cap B = \\{4; 5; 6\\}$\nb) $A \\cup B = \\{1; 2; 3; 4; 5; 6; 7; 8\\}$\nc) $A \\setminus B = \\{1; 2; 3\\}$" },
  { id: 1002, ev: 9, sz: "kozepszint", tem: "gondolkodasi_modszerek", al: "Venn-diagram", neh: 2, src: "sajat-feladatok", pts: 4, tags: ["9.B", "2026/27 Ősz"],
    q: "Egy 30 fős osztályban 18-an tanulnak angolul, 15-en németül, és 7 diák mindkét nyelvet tanulja. Hányan nem tanulják egyik nyelvet sem?\n\n[[fig:v1]]",
    sol: "Legalább az egyik nyelvet tanulók száma a logikai szita szerint:\n\n$$18 + 15 - 7 = 26$$\n\nTehát $30 - 26 = 4$ diák nem tanulja egyik nyelvet sem.",
    figs: [FIG.venn("v1", { a: "11", ab: "7", b: "8", out: "?" })] },
  { id: 1003, ev: 11, sz: "kozepszint", tem: "gondolkodasi_modszerek", al: "Kombináció", neh: 2, src: "sokszinu-mat-11", ref: "64/5", ch: "II. Kombinatorika", pts: 3,
    q: "Hányféleképpen választhatunk ki egy 12 fős csoportból egy 3 fős küldöttséget, ha a küldöttség tagjai között nincs rangsor?",
    sol: "A sorrend nem számít, ezért kombinációról van szó:\n\n$$\\binom{12}{3} = \\frac{12 \\cdot 11 \\cdot 10}{3 \\cdot 2 \\cdot 1} = 220$$\n\n220-féleképpen." },
  { id: 1004, ev: 11, sz: "emelt", tem: "gondolkodasi_modszerek", al: "Gráfok", neh: 3, src: "feladatgyujtemeny-1", ref: "412. feladat", pts: 5,
    q: "Egy 7 csúcsú egyszerű gráf minden csúcsának fokszáma 4. Hány éle van a gráfnak? Létezik-e 7 csúcsú egyszerű gráf, amelyben minden csúcs fokszáma 3?",
    sol: "A fokszámok összege az élek számának kétszerese: $\\frac{7 \\cdot 4}{2} = 14$ él.\n\nHa minden fokszám 3 lenne, a fokszámok összege $7 \\cdot 3 = 21$ volna, ami páratlan — ilyen gráf nem létezik." },
  { id: 1005, ev: 9, sz: "kozepszint", tem: "szamelmelet_algebra", al: "Lnko és lkkt", neh: 1, src: "sokszinu-mat-9", ref: "57/2", ch: "III. Számelmélet", pts: 2, tags: ["Javító"],
    q: "Határozd meg a 84 és a 126 legnagyobb közös osztóját és legkisebb közös többszörösét!",
    sol: "Prímtényezős felbontás: $84 = 2^2 \\cdot 3 \\cdot 7$ és $126 = 2 \\cdot 3^2 \\cdot 7$.\n\nLegnagyobb közös osztó: $(84; 126) = 2 \\cdot 3 \\cdot 7 = 42$; legkisebb közös többszörös: $[84; 126] = 2^2 \\cdot 3^2 \\cdot 7 = 252$." },
  { id: 1006, ev: 9, sz: "kozepszint", tem: "szamelmelet_algebra", al: "Elsőfokú egyenletek", neh: 2, tip: "temazaro", src: "sokszinu-mat-9", ref: "112/6", ch: "IV. Egyenletek", pts: 4,
    q: "Oldd meg a valós számok halmazán!\n\n$$\\frac{x - 2}{3} + \\frac{x + 1}{4} = 3{,}5$$",
    sol: "Szorozzuk meg mindkét oldalt 12-vel:\n\n$$4(x - 2) + 3(x + 1) = 42$$\n\n$7x - 5 = 42$, ahonnan $x = \\frac{47}{7}$. Ellenőrzés behelyettesítéssel." },
  { id: 1007, ev: 10, sz: "kozepszint", tem: "szamelmelet_algebra", al: "Másodfokú egyenletek", neh: 2, src: "sokszinu-mat-10", ref: "92/4", ch: "III. Másodfokú egyenletek", pts: 3, tags: ["10.B"],
    q: "Oldd meg a következő egyenletet a valós számok halmazán: $x^2 - 5x + 6 = 0$",
    sol: "A diszkrimináns $D = 25 - 24 = 1$, így\n\n$$x_{1;2} = \\frac{5 \\pm 1}{2}$$\n\nA gyökök: $x_1 = 3$ és $x_2 = 2$." },
  { id: 1008, ev: 10, sz: "emelt", tem: "szamelmelet_algebra", al: "Paraméteres egyenletek", neh: 4, src: "sokszinu-mat-10", ref: "101/15", ch: "III. Másodfokú egyenletek", pts: 6,
    q: "Milyen $p$ valós paraméter esetén van az $x^2 + px + 9 = 0$ egyenletnek két különböző valós gyöke? Melyik $p$ értéknél egyenlő a két gyök?",
    sol: "Két különböző valós gyök pontosan akkor van, ha $D = p^2 - 36 > 0$, azaz $p < -6$ vagy $p > 6$.\n\nKét egyenlő gyök: $D = 0$, vagyis $p = 6$ vagy $p = -6$." },
  { id: 1009, ev: 10, sz: "kozepszint", tem: "szamelmelet_algebra", al: "Gyökvonás", neh: 2, src: "sokszinu-mat-10", ref: "34/7", ch: "I. Gyökvonás", pts: 2,
    q: "Számítsd ki a kifejezés pontos értékét: $\\sqrt[3]{27} + \\sqrt{16} \\cdot \\sqrt[3]{-8}$",
    sol: "$\\sqrt[3]{27} = 3$, $\\sqrt{16} = 4$, $\\sqrt[3]{-8} = -2$, így az érték $3 + 4 \\cdot (-2) = -5$." },
  { id: 1010, ev: 11, sz: "kozepszint", tem: "szamelmelet_algebra", al: "Logaritmikus egyenletek", neh: 3, src: "sokszinu-mat-11", ref: "131/9", ch: "IV. Logaritmus", pts: 6, tags: ["Témazáró"],
    q: "Oldd meg a valós számok halmazán: $\\log_2(x + 3) + \\log_2(x - 3) = 4$",
    sol: "Értelmezési tartomány: $x > 3$.\n\nA logaritmus azonosságával $\\log_2\\left((x + 3)(x - 3)\\right) = 4$, tehát $x^2 - 9 = 16$, $x = \\pm 5$.\n\nCsak $x = 5$ felel meg a feltételnek." },
  { id: 1011, ev: 11, sz: "emelt", tem: "szamelmelet_algebra", al: "Exponenciális egyenletek", neh: 3, src: "sokszinu-mat-11", ref: "118/12", ch: "IV. Exponenciális függvény", pts: 6,
    q: "Oldd meg a valós számok halmazán: $4^x - 3 \\cdot 2^x - 4 = 0$",
    sol: "Legyen $y = 2^x > 0$. Ekkor $y^2 - 3y - 4 = 0$, ahonnan $y = 4$ vagy $y = -1$.\n\nA $y = -1$ nem lehetséges, így $2^x = 4$, azaz $x = 2$." },
  { id: 1012, ev: 12, sz: "emelt", tem: "szamelmelet_algebra", al: "Egyenletrendszerek", neh: 3, src: "sajat-feladatok", pts: 5,
    q: "Oldd meg a valós számpárok halmazán a következő egyenletrendszert!\n\n$$\\begin{cases} 2x + 3y = 12 \\\\ x - y = 1 \\end{cases}$$",
    sol: "A második egyenletből $x = y + 1$. Behelyettesítve: $2(y + 1) + 3y = 12$, tehát $y = 2$ és $x = 3$.\n\nA megoldás: $(x; y) = (3; 2)$." },
  { id: 1013, ev: 9, sz: "kozepszint", tem: "fuggvenyek_analizis", al: "Lineáris függvény", neh: 1, src: "sokszinu-mat-9", ref: "176/1", ch: "V. Függvények", pts: 3,
    q: "Ábrázold az $f(x) = 2x - 3$ függvényt a $[-2; 4]$ intervallumon! Hol metszi a grafikon az $x$ tengelyt?\n\n[[fig:c1]]",
    sol: "$2x - 3 = 0$, ahonnan $x = 1{,}5$. A grafikon a $P(1{,}5; 0)$ pontban metszi az $x$ tengelyt.",
    figs: [FIG.line("c1")] },
  { id: 1014, ev: 10, sz: "kozepszint", tem: "fuggvenyek_analizis", al: "Másodfokú függvény", neh: 2, src: "sokszinu-mat-10", ref: "121/3", ch: "IV. Másodfokú függvények", pts: 4,
    q: "Add meg az $f(x) = x^2 - 4x + 3$ függvény minimumhelyét és minimumát! Hol metszi a grafikon az $x$ tengelyt?\n\n[[fig:c2]]",
    sol: "Teljes négyzetté alakítva $f(x) = (x - 2)^2 - 1$.\n\nMinimumhely: $x = 2$, a minimum értéke $-1$. Zérushelyek: $x_1 = 1$, $x_2 = 3$.",
    figs: [FIG.parabola("c2")] },
  { id: 1015, ev: 11, sz: "kozepszint", tem: "fuggvenyek_analizis", al: "Mértani sorozat", neh: 2, src: "sokszinu-mat-11", ref: "201/4", ch: "VI. Sorozatok", pts: 3,
    q: "Egy mértani sorozat első tagja 3, hányadosa 2. Mennyi az első 8 tag összege?",
    sol: "$$S_8 = a_1 \\cdot \\frac{q^8 - 1}{q - 1} = 3 \\cdot \\frac{2^8 - 1}{2 - 1} = 765$$" },
  { id: 1016, ev: 11, sz: "kozepszint", tem: "fuggvenyek_analizis", al: "Kamatos kamat", neh: 3, src: "sokszinu-mat-11", ref: "209/11", ch: "VI. Sorozatok", pts: 4, tags: ["Hétköznapi"],
    q: "Évi 4%-os kamatos kamat mellett mennyi lesz 500 000 Ft betét értéke 5 év múlva? (Az eredményt egész forintra kerekítsd!)",
    sol: "$$500\\,000 \\cdot 1{,}04^5 \\approx 608\\,326$$\n\nKörülbelül 608 326 Ft lesz a betét értéke." },
  { id: 1017, ev: 12, sz: "emelt", tem: "fuggvenyek_analizis", al: "Differenciálszámítás", neh: 4, src: "sokszinu-mat-12", ref: "88/6", ch: "III. Differenciálszámítás", pts: 10,
    q: "Határozd meg az $f(x) = x^3 - 6x^2 + 9x + 1$ függvény helyi szélsőértékeit és monotonitási intervallumait!",
    sol: "$f'(x) = 3x^2 - 12x + 9 = 3(x - 1)(x - 3)$.\n\nHelyi maximum: $x = 1$, $f(1) = 5$; helyi minimum: $x = 3$, $f(3) = 1$.\n\nSzigorúan nő a $]-\\infty; 1]$ és a $[3; \\infty[$ intervallumon, szigorúan csökken az $[1; 3]$ intervallumon." },
  { id: 1018, ev: 10, sz: "kozepszint", tem: "geometria", al: "Szögfüggvények derékszögű háromszögben", neh: 2, src: "sokszinu-mat-10", ref: "145/8", ch: "VI. Hegyesszögek szögfüggvényei", pts: 4, tags: ["10.B", "Témazáró"],
    q: "Egy derékszögű háromszög átfogója $c = 10\\text{ cm}$, egyik hegyesszöge $\\alpha = 30^\\circ$. Számítsd ki a befogók hosszát!\n\n[[fig:t1]]",
    sol: "$a = c \\cdot \\sin\\alpha = 10 \\cdot 0{,}5 = 5\\text{ cm}$\n\n$b = c \\cdot \\cos\\alpha = 5\\sqrt{3} \\approx 8{,}66\\text{ cm}$",
    figs: [FIG.rightTriangle("t1")] },
  { id: 1019, ev: 11, sz: "kozepszint", tem: "geometria", al: "Trigonometrikus egyenletek", neh: 3, src: "sokszinu-mat-11", ref: "77/10", ch: "III. Trigonometria", pts: 5,
    q: "Oldd meg a $[0; 2\\pi]$ intervallumon: $\\operatorname{tg} x = \\sqrt{3}$",
    sol: "A tangens periódusa $\\pi$, és $\\operatorname{tg}\\frac{\\pi}{3} = \\sqrt{3}$.\n\nA megoldások: $x = \\frac{\\pi}{3}$ és $x = \\frac{4\\pi}{3}$." },
  { id: 1020, ev: 11, sz: "emelt", tem: "geometria", al: "Vektorok", neh: 3, src: "sokszinu-mat-11", ref: "251/3", ch: "VII. Koordinátageometria", pts: 4,
    q: "Adottak az $A(1; 2)$ és $B(5; -1)$ pontok. Add meg az $\\overrightarrow{AB}$ vektor koordinátáit és hosszát!",
    sol: "$\\overrightarrow{AB} = (5 - 1; -1 - 2) = (4; -3)$, hossza $|\\overrightarrow{AB}| = \\sqrt{16 + 9} = 5$." },
  { id: 1021, ev: 12, sz: "kozepszint", tem: "geometria", al: "Térgeometria", neh: 3, src: "sokszinu-mat-12", ref: "152/2", ch: "V. Térgeometria", pts: 5,
    q: "Egy kocka éle $a = 4{,}5\\text{ cm}$. Mekkora a felszíne és a térfogata? Az ábrán a kocka hálója látható.\n\n[[fig:k1]]",
    sol: "$A = 6a^2 = 6 \\cdot 20{,}25 = 121{,}5\\text{ cm}^2$\n\n$V = a^3 = 91{,}125\\text{ cm}^3$",
    figs: [FIG.cubeNet("k1")] },
  { id: 1022, ev: 12, sz: "kozepszint", tem: "geometria", al: "Kör egyenlete", neh: 2, src: "sokszinu-mat-12", ref: "61/5", ch: "II. Koordinátageometria", pts: 3,
    q: "Írd fel annak a körnek az egyenletét, amelynek középpontja $K(2; -3)$ és sugara $r = 5$! Rajta van-e a körön a $P(5; 1)$ pont?",
    sol: "$(x - 2)^2 + (y + 3)^2 = 25$.\n\n$P$ behelyettesítve: $3^2 + 4^2 = 25$, tehát a pont rajta van a körön." },
  { id: 1023, ev: 9, sz: "kozepszint", tem: "valoszinuseg_statisztika", al: "Statisztikai mutatók", neh: 1, src: "sajat-feladatok", pts: 3, tags: ["9.B"],
    q: "Egy dolgozat jegyei: 5, 4, 4, 3, 5, 2, 4. Számítsd ki a jegyek átlagát, mediánját és móduszát!",
    sol: "Átlag: $\\frac{27}{7} \\approx 3{,}86$; rendezve 2, 3, 4, 4, 4, 5, 5, így a medián 4, a módusz 4." },
  { id: 1024, ev: 10, sz: "kozepszint", tem: "valoszinuseg_statisztika", al: "Klasszikus valószínűség", neh: 2, src: "sokszinu-mat-10", ref: "233/2", ch: "VIII. Valószínűség", pts: 3,
    q: "Két szabályos dobókockával dobunk. Mennyi a valószínűsége, hogy a dobott számok összege 7?",
    sol: "Az összes eset $6 \\cdot 6 = 36$, a kedvező esetek száma 6, így $P = \\frac{6}{36} = \\frac{1}{6}$." },
  { id: 1025, ev: 12, sz: "emelt", tem: "valoszinuseg_statisztika", al: "Binomiális eloszlás", neh: 4, src: "sokszinu-mat-12", ref: "201/7", ch: "VII. Valószínűségszámítás", pts: 6,
    q: "Egy szabályos érmét 10-szer feldobunk. Mennyi a valószínűsége, hogy pontosan 4 fejet kapunk? Mennyi annak a valószínűsége, hogy legalább egy fejet kapunk?",
    sol: "$P(X = 4) = \\binom{10}{4} \\cdot 0{,}5^{10} = \\frac{210}{1024} \\approx 0{,}205$\n\n$P(X \\ge 1) = 1 - 0{,}5^{10} \\approx 0{,}999$" },
  { id: 1026, ev: 12, sz: "emelt", tem: "geometria", al: "Háromszög-egyenlőtlenségek", neh: 5, src: "feladatgyujtemeny-1", ref: "1093. feladat", pts: 12, tags: ["Szakkör"],
    q: "Bizonyítsd be, hogy bármely háromszögben $a^2 + b^2 + c^2 \\ge 4\\sqrt{3} \\cdot T$, ahol $T$ a háromszög területe! Mikor áll fenn egyenlőség?",
    sol: "Ez a Weitzenböck-egyenlőtlenség. A koszinusztétel és a $T = \\frac{1}{2}ab\\sin\\gamma$ képlet felhasználásával az állítás az $(a - b)^2 + 2ab\\left(1 - \\cos(\\gamma - 60^\\circ)\\right) \\ge 0$ alakra hozható.\n\nEgyenlőség pontosan a szabályos háromszögre teljesül." },
  { id: 1027, ev: 10, sz: "kozepszint", tem: "szamelmelet_algebra", al: "Egyenlőtlenségek", neh: 2, src: "sokszinu-mat-10", ref: "68/3", ch: "II. Egyenlőtlenségek", pts: 3,
    q: "Oldd meg a $-4 \\le 2x < 6$ egyenlőtlenséget, és ábrázold a megoldáshalmazt számegyenesen!\n\n[[fig:n1]]",
    sol: "Kettővel osztva: $-2 \\le x < 3$, vagyis $x \\in [-2; 3[$.", figs: [FIG.numberLine("n1")] },
  { id: 1028, ev: 12, sz: "kozepszint", tem: "geometria", al: "Henger", neh: 2, src: "sokszinu-mat-12", ref: "160/4", ch: "V. Térgeometria", pts: 4,
    q: "Egy henger alakú konzervdoboz alapkörének sugara $r = 4\\text{ cm}$, magassága $m = 10\\text{ cm}$. Hány $\\text{cm}^3$ a térfogata?\n\n[[fig:h1]]",
    sol: "$V = r^2 \\pi \\cdot m = 16\\pi \\cdot 10 = 160\\pi \\approx 502{,}7\\text{ cm}^3$", figs: [FIG.cylinder("h1")] },
  // Text wrap around a figure (ADR-026): the érettségi layout, figure right, statement and sub-parts beside it.
  { id: 1029, ev: 12, sz: "kozepszint", tem: "geometria", al: "Henger", neh: 2, src: "sajat-feladatok", pts: 8, tags: ["12.B"],
    q: "[[fig:h2 right wrap 45]]\n\nEgy henger alakú vizesflakon alapkörének sugara $r = 4\\text{ cm}$, magassága $m = 10\\text{ cm}$. A flakont teletöltjük vízzel.\n\na) Hány $\\text{cm}^3$ víz fér a flakonba?\nb) Mekkora a flakon palástjának területe?\nc) Hány liter víz fér 12 ilyen flakonba?\nd) A vizet egy $8\\text{ cm}$ élű kocka alakú edénybe öntjük. Milyen magasan áll benne a víz?",
    sol: "a) $V = r^2 \\pi \\cdot m = 160\\pi \\approx 502{,}7\\text{ cm}^3$\nb) $P = 2 r \\pi \\cdot m = 80\\pi \\approx 251{,}3\\text{ cm}^2$\nc) $12 \\cdot 502{,}7 \\approx 6032\\text{ cm}^3 \\approx 6{,}03$ liter\nd) $x = \\frac{502{,}7}{64} \\approx 7{,}85\\text{ cm}$",
    figs: [FIG.cylinder("h2")] },

  // Érettségi 2011. május – Középszint
  { id: 1101, ev: 12, sz: "kozepszint", tem: "geometria", al: "Háromszög szögei", neh: 1, src: "erettsegi-2011-majus-kozep", ref: "2011. május I/3", part: "I.", num: 3, off: 2,
    q: "Egy háromszög belső szögeinek aránya $2 : 3 : 4$. Hány fokos a háromszög legnagyobb szöge?",
    sol: "A szögek $2x$, $3x$, $4x$, összegük $9x = 180^\\circ$, így $x = 20^\\circ$. A legnagyobb szög $80^\\circ$." },
  { id: 1102, ev: 12, sz: "kozepszint", tem: "szamelmelet_algebra", al: "Logaritmus", neh: 1, src: "erettsegi-2011-majus-kozep", ref: "2011. május I/7", part: "I.", num: 7, off: 2,
    q: "Adja meg a $\\log_3 81$ kifejezés értékét!",
    sol: "$3^4 = 81$, ezért $\\log_3 81 = 4$." },
  { id: 1103, ev: 12, sz: "kozepszint", tem: "szamelmelet_algebra", al: "Négyzetgyökös egyenletek", neh: 3, src: "erettsegi-2011-majus-kozep", ref: "2011. május II/13", part: "II/A.", num: 13, off: 12,
    q: "a) Oldja meg a valós számok halmazán a $\\sqrt{x + 7} = x + 1$ egyenletet!\nb) Oldja meg a valós számok halmazán a $\\frac{2x - 1}{x + 3} \\le 1$ egyenlőtlenséget!",
    sol: "a) Feltétel: $x \\ge -1$. Négyzetre emelve $x + 7 = x^2 + 2x + 1$, azaz $x^2 + x - 6 = 0$, $x_1 = 2$, $x_2 = -3$. Csak $x = 2$ megoldás.\nb) $\\frac{x - 4}{x + 3} \\le 0$, tehát $-3 < x \\le 4$." },
  { id: 1104, ev: 12, sz: "kozepszint", tem: "valoszinuseg_statisztika", al: "Klasszikus valószínűség", neh: 4, src: "erettsegi-2011-majus-kozep", ref: "2011. május II/16", part: "II/B.", num: 16, off: 17,
    q: "Egy urnában 5 piros és 3 fehér golyó van. Visszatevés nélkül kihúzunk 2 golyót.\na) Mennyi a valószínűsége, hogy mindkét golyó piros?\nb) Mennyi a valószínűsége, hogy a két golyó különböző színű?\nc) Hány golyót kell legalább kihúzni ahhoz, hogy biztosan legyen közöttük fehér?",
    sol: "a) $P = \\frac{\\binom{5}{2}}{\\binom{8}{2}} = \\frac{10}{28} = \\frac{5}{14}$\nb) $P = \\frac{5 \\cdot 3}{28} = \\frac{15}{28}$\nc) A legrosszabb esetben először mind az 5 piros jön ki, így legalább 6 golyót kell kihúzni." },

  // Érettségi 2024. május – Középszint
  { id: 1105, ev: 12, sz: "kozepszint", tem: "gondolkodasi_modszerek", al: "Halmazok", neh: 1, src: "erettsegi-2024-majus-kozep", ref: "2024. május I/2", part: "I.", num: 2, off: 2,
    q: "Az $A$ halmaz elemei a 20-nál kisebb pozitív prímszámok, a $B$ halmaz elemei a 20-nál kisebb pozitív páratlan számok. Adja meg az $A \\setminus B$ halmazt!",
    sol: "$A \\setminus B = \\{2\\}$, mert a 2 az egyetlen páros prímszám." },
  { id: 1106, ev: 12, sz: "kozepszint", tem: "fuggvenyek_analizis", al: "Függvénytranszformációk", neh: 2, src: "erettsegi-2024-majus-kozep", ref: "2024. május I/9", part: "I.", num: 9, off: 3,
    q: "Adja meg az $f(x) = |x - 2| + 1$ függvény értékkészletét és zérushelyeinek számát!",
    sol: "Értékkészlet: $[1; \\infty[$. A függvénynek nincs zérushelye." },
  { id: 1107, ev: 12, sz: "kozepszint", tem: "geometria", al: "Egyenes egyenlete", neh: 3, src: "erettsegi-2024-majus-kozep", ref: "2024. május II/14", part: "II/A.", num: 14, off: 12,
    q: "Az $A(-2; 1)$, $B(4; 3)$ és $C(2; 7)$ pontok egy háromszög csúcsai.\na) Írja fel az $AB$ oldalegyenes egyenletét!\nb) Számítsa ki a háromszög $C$ csúcsnál lévő szögét!",
    sol: "a) $\\overrightarrow{AB} = (6; 2)$, normálvektor $(1; -3)$, így $x - 3y = -5$.\nb) $\\overrightarrow{CA} = (-4; -6)$, $\\overrightarrow{CB} = (2; -4)$, $\\cos\\gamma = \\frac{-8 + 24}{\\sqrt{52} \\cdot \\sqrt{20}} \\approx 0{,}496$, tehát $\\gamma \\approx 60{,}3^\\circ$." },
  { id: 1108, ev: 12, sz: "kozepszint", tem: "fuggvenyek_analizis", al: "Számtani sorozat", neh: 4, src: "erettsegi-2024-majus-kozep", ref: "2024. május II/17", part: "II/B.", num: 17, off: 17,
    q: "Egy színház nézőterén az első sorban 18 szék van, és minden további sorban 2-vel több, mint az előtte lévőben.\na) Hány szék van a 15. sorban?\nb) Hány szék van összesen az első 15 sorban?\n\nA színház bővítésekor további sorokat alakítanak ki ugyanezzel a szabállyal.\nc) Legalább hány sorra van szükség, ha legalább 1000 széket szeretnének elhelyezni?\nd) Hány százalékkal több szék van a 25. sorban, mint az első sorban?",
    sol: "a) $a_{15} = 18 + 14 \\cdot 2 = 46$\nb) $S_{15} = \\frac{18 + 46}{2} \\cdot 15 = 480$\nc) $S_n = n^2 + 17n \\ge 1000$, ahonnan $n \\ge 24{,}5$, tehát legalább 25 sor kell.\nd) $a_{25} = 66$, a növekedés $\\frac{66 - 18}{18} \\approx 266{,}7\\%$.",
    guide: {
      parts: [
        {
          label: "a)",
          total_points: 3,
          solutions: [
            {
              title: null,
              rows: [
                { content_md: "$a_1 = 18$, $d = 2$, így $a_{15} = a_1 + 14d = 18 + 28$", points: 2, points_text: "2 pont", note_md: "A számtani sorozat felismerése és a képlet helyes alkalmazása.", unit_break: false },
                { content_md: "$a_{15} = 46$ szék van a 15. sorban.", points: 1, points_text: "1 pont", note_md: null, unit_break: false },
              ],
              remarks_md: [],
            },
          ],
        },
        {
          label: "b)",
          total_points: 4,
          solutions: [
            {
              title: null,
              rows: [
                { content_md: "$S_{15} = \\frac{18 + 46}{2} \\cdot 15$", points: 2, points_text: "2 pont", note_md: null, unit_break: false },
                { content_md: "$S_{15} = 480$ szék van összesen az első 15 sorban.", points: 2, points_text: "2 pont", note_md: null, unit_break: false },
              ],
              remarks_md: [],
            },
          ],
        },
        {
          label: "c)",
          total_points: 6,
          solutions: [
            {
              title: null,
              rows: [
                { content_md: "$S_n = \\frac{2 \\cdot 18 + (n - 1) \\cdot 2}{2} \\cdot n = n^2 + 17n \\ge 1000$", points: 3, points_text: "3 pont", note_md: null, unit_break: false },
                { content_md: "A másodfokú egyenlőtlenség pozitív gyöke $n \\approx 24{,}49$, így legalább 25 sor kell.", points: 3, points_text: "3 pont", note_md: "Próbálgatással igazolt helyes eredmény is teljes pontot ér.", unit_break: true },
              ],
              remarks_md: [],
            },
          ],
        },
        {
          label: "d)",
          total_points: 4,
          solutions: [
            {
              title: null,
              rows: [
                { content_md: "$a_{25} = 18 + 24 \\cdot 2 = 66$", points: 2, points_text: "2 pont", note_md: null, unit_break: false },
                { content_md: "$\\frac{66 - 18}{18} \\cdot 100\\% \\approx 266{,}7\\%$-kal több szék van.", points: 2, points_text: "2 pont", note_md: null, unit_break: false },
              ],
              remarks_md: [],
            },
          ],
        },
      ],
      notes_md: [],
    },
  },
];

function buildProblem(s: Seed, id = s.id): Problem {
  const source = SOURCES.find((x) => x.id === s.src) ?? null;
  const content = md(s.q);
  return {
    id,
    uuid: `00000000-0000-7000-8000-${String(id).padStart(12, "0")}`,
    evfolyam: s.ev,
    szint: s.sz,
    temakor_fo: s.tem,
    temakor_al: s.al,
    nehezseg: s.neh,
    tipus: s.tip ?? "gyakorlo",
    source_id: source?.id ?? null,
    source: source ? badge(source) : null,
    source_ref: s.ref ?? null,
    chapter_hint: s.ch ?? null,
    ajanlott_pontszam: s.pts ?? s.off ?? null,
    exam_part: s.part ?? null,
    exam_number: s.num ?? null,
    official_points: s.off ?? null,
    cimkek: s.tags ?? [],
    content_doc: content,
    solution_doc: s.sol ? md(s.sol) : null,
    ...(s.guide ? { scoring_guide: s.guide } : {}),
    diagrams: s.figs ?? [],
    plain_text: plainText(content),
    // The Érettségi papers were imported first, so the newest-first default view opens on textbook problems.
    created_at: s.part ? "2026-11-20T08:00:00Z" : "2026-11-28T08:00:00Z",
    updated_at: s.part ? "2026-11-20T08:00:00Z" : "2026-11-28T08:00:00Z",
  };
}

function badge(s: Source): SourceBadge {
  return { id: s.id, short_label: s.short_label, kind: s.kind, exam_year: s.exam_year, exam_session: s.exam_session, exam_level: s.exam_level };
}

// ---------------------------------------------------------------------------------------------------------------
// Store

interface Db {
  sources: Source[];
  problems: Map<number, Problem>;
  haystack: Map<number, string>;
  nextId: number;
}

export function createDb(extra = 0): Db {
  const problems = new Map<number, Problem>();
  for (const s of SEEDS) problems.set(s.id, buildProblem(s));
  // Synthetic textbook rows for performance checks (never Érettségi: those keep their canonical papers).
  const pool = SEEDS.filter((s) => !s.part);
  for (let i = 0; i < extra; i++) {
    const id = 2000 + i;
    const s = pool[i % pool.length]!;
    problems.set(id, buildProblem({ ...s, ref: s.ref ? `${s.ref} (${i + 1})` : String(i + 1) }, id));
  }
  const db: Db = { sources: structuredClone(SOURCES), problems, haystack: new Map(), nextId: 2000 + extra };
  for (const p of problems.values()) index(db, p);
  return db;
}

function index(db: Db, p: Problem): void {
  const s = db.sources.find((x) => x.id === p.source_id);
  db.haystack.set(p.id, fold([p.plain_text, p.temakor_al, p.chapter_hint, p.source_ref, s?.title, s?.short_label, ...p.cimkek].filter(Boolean).join(" ")));
}

function sourceOf(db: Db, p: Problem): Source | undefined {
  return p.source_id ? db.sources.find((s) => s.id === p.source_id) : undefined;
}

export function toCard(db: Db, p: Problem): ProblemCard {
  const s = sourceOf(db, p);
  return {
    id: p.id,
    evfolyam: p.evfolyam,
    szint: p.szint,
    temakor_fo: p.temakor_fo,
    temakor_al: p.temakor_al,
    nehezseg: p.nehezseg,
    tipus: p.tipus,
    points: p.official_points ?? p.ajanlott_pontszam,
    source: s ? badge(s) : null,
    source_ref: p.source_ref,
    exam_part: p.exam_part,
    exam_number: p.exam_number,
    cimkek: p.cimkek,
    content_doc: p.content_doc,
    has_solution: p.solution_doc != null,
    figure_count: p.diagrams.length,
    has_official_solution: p.scoring_guide != null,
  };
}

const SESSION_ORDER = { majus: 0, oktober: 1, februar: 2 } as const;

/** Filled by `topics.ts` (avoids a circular import): topic-subtree match and a problem's topic paths. */
export const topicHooks: {
  matches?: (problemId: number, topicId: number) => boolean;
  refs?: (problemId: number) => import("../../bindings/TopicRef").TopicRef[];
} = {};

/** Mock `search_problems`: same filter/scope/ordering rules as `Store::search` (ADR-005 Addendum A). */
export function searchDb(db: Db, q: SearchQuery): SearchPage {
  const terms = q.text ? fold(q.text).split(/[^\p{L}\p{N}]+/u).filter(Boolean) : [];
  const hits: Problem[] = [];
  for (const p of db.problems.values()) {
    if (p.merged_into != null) continue;
    const s = sourceOf(db, p);
    const kind = s?.kind ?? null;
    if (q.scope === "erettsegi" && kind !== "erettsegi") continue;
    if (q.scope === "library" && kind === "erettsegi") continue;
    if (q.evfolyam.length && !q.evfolyam.includes(p.evfolyam)) continue;
    if (q.szint && p.szint !== q.szint) continue;
    if (q.temakor_fo && p.temakor_fo !== q.temakor_fo) continue;
    if (q.nehezseg.length && !q.nehezseg.includes(p.nehezseg)) continue;
    if (q.source_id && p.source_id !== q.source_id) continue;
    if (q.tag && !p.cimkek.includes(q.tag)) continue;
    if (q.exam_year != null && s?.exam_year !== q.exam_year) continue;
    if (q.exam_session && s?.exam_session !== q.exam_session) continue;
    if (q.exam_level && s?.exam_level !== q.exam_level) continue;
    if (q.exam_part && p.exam_part !== q.exam_part) continue;
    if (q.topic_id != null && topicHooks.matches && !topicHooks.matches(p.id, q.topic_id)) continue;
    if (terms.length) {
      const hay = db.haystack.get(p.id) ?? "";
      if (!terms.every((t) => hay.includes(t))) continue;
    }
    hits.push(p);
  }

  const selected = q.source_id ? db.sources.find((s) => s.id === q.source_id) : undefined;
  const paperByMeta =
    q.exam_year != null && q.exam_session && q.exam_level
      ? db.sources.filter((s) => s.kind === "erettsegi" && s.exam_year === q.exam_year && s.exam_session === q.exam_session && s.exam_level === q.exam_level)
      : [];
  let ordering: Ordering;
  if (selected?.kind === "erettsegi" || paperByMeta.length === 1) ordering = "exam_paper";
  else if (q.scope === "erettsegi") ordering = "exam_chronological";
  else if (terms.length) ordering = "relevance";
  else ordering = "newest";

  const num = (p: Problem) => p.exam_number ?? 99;
  if (ordering === "exam_paper") hits.sort((a, b) => num(a) - num(b) || a.id - b.id);
  else if (ordering === "exam_chronological") {
    hits.sort((a, b) => {
      const sa = sourceOf(db, a);
      const sb = sourceOf(db, b);
      return (
        (sb?.exam_year ?? 0) - (sa?.exam_year ?? 0) ||
        SESSION_ORDER[sa?.exam_session ?? "februar"] - SESSION_ORDER[sb?.exam_session ?? "februar"] ||
        (sa?.exam_level ?? "").localeCompare(sb?.exam_level ?? "") ||
        num(a) - num(b)
      );
    });
  } else hits.sort((a, b) => b.created_at.localeCompare(a.created_at) || b.id - a.id);

  const limit = q.limit > 0 ? q.limit : 100;
  return {
    total: hits.length,
    offset: q.offset,
    items: hits.slice(q.offset, q.offset + limit).map((p) => toCard(db, p)),
    ordering,
  };
}

// ---------------------------------------------------------------------------------------------------------------
// AI settings (mirrors `hm_ai::DEFAULT_MODELS`)

const GOOGLE = "https://generativelanguage.googleapis.com";
const DEEPSEEK = "https://api.deepseek.com";
const ANTHROPIC = "https://api.anthropic.com";

const MODELS: ModelOption[] = [
  { tier: "fast", role: "primary", provider: "gemini", base_url: GOOGLE, model: "gemini-4-hydrogen", vision: true },
  { tier: "fast", role: "fallback", provider: "open_ai_compatible", base_url: DEEPSEEK, model: "deepseek-flash", vision: true },
  { tier: "fast", role: "selectable", provider: "gemini", base_url: GOOGLE, model: "gemini-3.5-flash-lite", vision: true },
  { tier: "fast", role: "selectable", provider: "anthropic", base_url: ANTHROPIC, model: "claude-haiku-5-5", vision: true },
  { tier: "reasoning", role: "primary", provider: "gemini", base_url: GOOGLE, model: "gemini-4-hydrogen", vision: true },
  { tier: "reasoning", role: "fallback", provider: "open_ai_compatible", base_url: DEEPSEEK, model: "deepseek-v4-pro", vision: false },
  { tier: "reasoning", role: "selectable", provider: "gemini", base_url: GOOGLE, model: "gemini-4-carbon", vision: true },
  { tier: "reasoning", role: "selectable", provider: "anthropic", base_url: ANTHROPIC, model: "claude-sonnet-5-5", vision: true },
];

function tierFrom(m: ModelOption) {
  return { provider: m.provider, base_url: m.base_url, model: m.model, timeout_secs: m.tier === "fast" ? 60 : 180 };
}

const pick = (tier: Tier, role: ModelOption["role"]) => MODELS.find((m) => m.tier === tier && m.role === role)!;

function defaultAi(): AiSettings {
  return {
    fast: tierFrom(pick("fast", "primary")),
    reasoning: tierFrom(pick("reasoning", "primary")),
    fast_fallback: tierFrom(pick("fast", "fallback")),
    reasoning_fallback: tierFrom(pick("reasoning", "fallback")),
    budget_mode: false,
    allow_fallback: true,
    custom_models: [],
  };
}

// ---------------------------------------------------------------------------------------------------------------
// Handlers

function extraRows(): number {
  if (typeof location === "undefined") return 0;
  const n = Number(new URLSearchParams(location.search).get("bank") ?? 0);
  return Number.isFinite(n) ? Math.min(Math.max(0, Math.floor(n)), 50_000) : 0;
}

const db = createDb(extraRows());
/** Shared in-memory bank for the other mock areas (composer, inbox, variants). */
export const mockDb = db;
export const mockAiKeyCount = (): number => keys.size;
let ai = defaultAi();
const keys = new Map<string, string>();
const uploadedAssets = new Map<string, string>();
let uploadSeq = 0;
const DEEPSEEK_HOST = "api.deepseek.com";

function hostOf(url: string): string {
  const t = url.trim();
  const rest = t.includes("://") ? t.slice(t.indexOf("://") + 3) : t;
  return (rest.split(/[/?#]/)[0] ?? "").toLowerCase();
}

/** Key slot of an endpoint (mirrors `hm_ai::secrets::key_host`): own host slot only for non-DeepSeek OpenAI-compatible. */
function slotHost(provider: ProviderKind, baseUrl: string): string | undefined {
  if (provider !== "open_ai_compatible") return undefined;
  const h = hostOf(baseUrl);
  return h && h !== DEEPSEEK_HOST ? h : undefined;
}
const slot = (provider: ProviderKind, host?: string): string => `${provider}|${host ?? ""}`;

function aiView(): AiSettingsView {
  const providers: ProviderKind[] = ["gemini", "open_ai_compatible", "anthropic"];
  return {
    settings: ai,
    keys: [
      ...providers.map((provider) => ({ provider, configured: keys.has(slot(provider)) })),
      ...[...new Set([ai.fast, ai.reasoning, ai.fast_fallback, ai.reasoning_fallback, ...(ai.custom_models ?? [])].flatMap((c) => {
        const h = c ? slotHost(c.provider, c.base_url) : undefined;
        return h ? [h] : [];
      }))].map((host) => ({ provider: "open_ai_compatible" as ProviderKind, configured: keys.has(slot("open_ai_compatible", host)), host })),
    ],
    models: MODELS,
    keyring_available: true,
  };
}

function withCounts(sources: Source[]): Source[] {
  const counts = new Map<string, number>();
  for (const p of db.problems.values()) if (p.source_id) counts.set(p.source_id, (counts.get(p.source_id) ?? 0) + 1);
  return sources.map((s) => ({ ...s, problem_count: counts.get(s.id) ?? 0 }));
}

function notFound(): never {
  throw { code: "not_found" };
}

export const bankHandlers: Handlers = {
  app_status: (): AppStatus => ({
    version: "0.1.0",
    schema_version: 2,
    counts: { problems: db.problems.size, sources: db.sources.length, inbox_pending: 0, worksheets: 0 },
    seeded_now: false,
    ai_configured: keys.size > 0,
  }),

  list_sources: () => withCounts(db.sources),
  save_source: (args) => {
    const s = args["source"] as Source;
    if (!s?.id || !s.title?.trim() || !s.short_label?.trim()) throw { code: "invalid_input", field: !s?.title?.trim() ? "title" : "short_label" };
    const i = db.sources.findIndex((x) => x.id === s.id);
    if (i >= 0) db.sources[i] = s;
    else db.sources.push(s);
    for (const p of db.problems.values()) if (p.source_id === s.id) { p.source = badge(s); index(db, p); }
    return withCounts([s])[0];
  },
  delete_source: (args) => {
    const id = args["id"] as string;
    const i = db.sources.findIndex((x) => x.id === id);
    if (i < 0) notFound();
    db.sources.splice(i, 1);
    for (const p of db.problems.values()) {
      if (p.source_id === id) {
        p.source_id = null;
        p.source = null;
        index(db, p);
      }
    }
    return null;
  },

  search_problems: (args) => searchDb(db, args["query"] as SearchQuery),
  get_problem: (args) => {
    const p = db.problems.get(args["id"] as number) ?? notFound();
    return { ...p, topics: topicHooks.refs?.(p.id) ?? [] };
  },
  save_problem: (args) => {
    const input = args["input"] as ProblemInput;
    const id = input.id ?? db.nextId++;
    const s = db.sources.find((x) => x.id === input.source_id) ?? null;
    const p: Problem = {
      ...input,
      id,
      uuid: db.problems.get(id)?.uuid ?? `00000000-0000-7000-8000-${String(id).padStart(12, "0")}`,
      source: s ? badge(s) : null,
      plain_text: plainText(input.content_doc),
      created_at: db.problems.get(id)?.created_at ?? new Date().toISOString(),
      updated_at: new Date().toISOString(),
    };
    db.problems.set(id, p);
    index(db, p);
    return { problem: p, similar_to: null };
  },
  delete_problem: (args) => {
    if (!db.problems.delete(args["id"] as number)) notFound();
    return null;
  },
  facets: (): Facets => {
    const years = new Set<number>();
    for (const s of db.sources) if (s.kind === "erettsegi" && s.exam_year != null) years.add(s.exam_year);
    const subtopics = new Map<string, Facets["subtopics"][number]>();
    const tags = new Set<string>();
    for (const p of db.problems.values()) {
      if (p.temakor_al) subtopics.set(`${p.temakor_fo}|${p.temakor_al}`, { temakor_fo: p.temakor_fo, name: p.temakor_al });
      p.cimkek.forEach((t) => tags.add(t));
    }
    return {
      exam_years: [...years].sort((a, b) => b - a),
      subtopics: [...subtopics.values()],
      tags: [...tags].sort((a, b) => a.localeCompare(b, "hu")),
    };
  },

  normalize_math: (args) => ({ latex: args["latex"] as string, warnings: [] }),
  math_plain_text: (args) =>
    String(args["latex"] ?? "")
      .replace(/\\frac\{([^{}]*)\}\{([^{}]*)\}/g, "$1/$2")
      .replace(/\\sqrt\{([^{}]*)\}/g, "√$1")
      .replace(/\\pi\s*/g, "π")
      .replace(/\{,\}/g, ",")
      .replace(/^-/, "−"),
  math_from_plain: (args) =>
    String(args["text"] ?? "")
      .replace(/−/g, "-")
      .replace(/(-?)(\d+|[a-z])\/(\d+|[a-z])/g, "$1\\frac{$2}{$3}")
      .replace(/√(\d+|[a-z])/g, "\\sqrt{$1}")
      .replace(/π/g, "\\pi "),
  normalize_doc: (args) => ({ doc: args["doc"] as JsonValue, warnings: [] }),

  asset_data_url: (args) => {
    const path = String(args["path"] ?? "");
    const uploaded = uploadedAssets.get(path);
    if (uploaded) return uploaded;
    return path.startsWith("inbox/")
      ? inboxPhotoDataUrl(path)
      : `data:image/svg+xml;charset=utf-8,${encodeURIComponent(
          `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 200 150" width="200" height="150"><g fill="#fff" stroke="#111827" stroke-width="1.5">` +
            `<rect x="60" y="5" width="35" height="35"/><rect x="25" y="40" width="35" height="35"/><rect x="60" y="40" width="35" height="35"/>` +
            `<rect x="95" y="40" width="35" height="35"/><rect x="130" y="40" width="35" height="35"/><rect x="60" y="75" width="35" height="35"/></g></svg>`,
        )}`;
  },
  upload_image: (args): Figure => {
    const raw = String(args["path"] ?? "kep.png");
    const name = raw.split(/[\\/]/).pop() ?? "kep.png";
    const id = `upload-${++uploadSeq}`;
    const path = `uploads/${id}.png`;
    return { kind: "asset", id, path, mime: "image/png", alt_hu: (args["alt_hu"] as string | undefined) ?? name.replace(/\.[^.]+$/, ""), width_mm: 75 };
  },
  upload_image_bytes: (args): Figure => {
    const fileName = String(args["file_name"] ?? "kep.png");
    const b64 = String(args["bytes_base64"] ?? "").trim();
    if (!b64) throw { code: "invalid_input", field: "bytes_base64" };
    const ext = (fileName.split(".").pop() ?? "png").toLowerCase();
    const mime =
      ext === "jpg" || ext === "jpeg"
        ? "image/jpeg"
        : ext === "webp"
          ? "image/webp"
          : ext === "gif"
            ? "image/gif"
            : ext === "svg"
              ? "image/svg+xml"
              : "image/png";
    const id = `upload-${++uploadSeq}`;
    const path = `uploads/${id}.${ext === "jpeg" ? "jpg" : ext}`;
    uploadedAssets.set(path, `data:${mime};base64,${b64}`);
    return {
      kind: "asset",
      id,
      path,
      mime,
      alt_hu: (args["alt_hu"] as string | undefined) ?? fileName.replace(/\.[^.]+$/, ""),
      width_mm: 75,
    };
  },

  get_ai_settings: () => aiView(),
  save_ai_settings: (args) => {
    ai = args["settings"] as AiSettings;
    return aiView();
  },
  set_api_key: (args) => {
    const provider = args["provider"] as ProviderKind;
    const key = args["key"] as string | null;
    const host = (args["host"] as string | undefined)?.trim().toLowerCase() || undefined;
    if (key && key.trim()) keys.set(slot(provider, host), key.trim());
    else keys.delete(slot(provider, host));
    return aiView();
  },
  test_ai_connection: (args): ConnectionResult => {
    const tier = args["tier"] as Tier;
    const cfg = tier === "fast" ? ai.fast : ai.reasoning;
    if (!keys.has(slot(cfg.provider, slotHost(cfg.provider, cfg.base_url)))) return "key_missing";
    if (typeof navigator !== "undefined" && navigator.onLine === false) return "offline";
    return "ok";
  },
  // Demo mode makes no AI calls, so the debug log is always empty.
  ai_debug_log: (): unknown[] => [],
  ai_debug_clear: (): null => null,
};
