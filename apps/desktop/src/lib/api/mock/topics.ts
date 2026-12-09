/**
 * Mock topic tree ("Bemutató mód", ADR-025): five NAT roots, the NAT anchors, a few of the teacher's own nodes, links
 * to the mock bank's problems, the edit commands and undo. Mirrors the rules of `hm_store::topics`.
 */
import type { SearchQuery } from "../../bindings/SearchQuery";
import type { TemakorFo } from "../../bindings/TemakorFo";
import type { TopicChangeKind } from "../../bindings/TopicChangeKind";
import type { TopicKind } from "../../bindings/TopicKind";
import type { TopicNode } from "../../bindings/TopicNode";
import type { TopicRef } from "../../bindings/TopicRef";
import { sameName } from "../../topics/edit-logic";
import { depthOf, heightOf, MAX_DEPTH, pathOf, subtreeIds } from "../../topics/tree";
import { mockDb, searchDb, topicHooks } from "./bank";
import type { Handlers } from "./index";

const ROOT_NAMES: Record<TemakorFo, string> = {
  gondolkodasi_modszerek: "Gondolkodási módszerek, halmazok, logika, kombinatorika, gráfok",
  szamelmelet_algebra: "Számelmélet és algebra",
  fuggvenyek_analizis: "Függvények és az analízis elemei",
  geometria: "Geometria, trigonometria és koordinátageometria",
  valoszinuseg_statisztika: "Valószínűségszámítás és statisztika",
};

/** NAT anchors per branch (mirrors `nat_subtopics`). */
const NAT: Record<TemakorFo, string[]> = {
  gondolkodasi_modszerek: ["Részhalmazok", "Halmazműveletek", "Venn-ábrák", "Logikai műveletek", "Permutáció", "Variáció", "Kombináció", "Skatulya-elv", "Egyszerű gráfok"],
  szamelmelet_algebra: ["Oszthatóság", "Prímfelbontás", "Lnko, lkkt", "Hatványozás", "Gyökvonás", "Logaritmus azonosságai", "Elsőfokú egyenletek és egyenlőtlenségek", "Másodfokú egyenletek és egyenlőtlenségek", "Egyenletrendszerek", "Törtes egyenletek", "Négyzetgyökös egyenletek", "Abszolútértékes egyenletek", "Exponenciális egyenletek", "Logaritmikus egyenletek"],
  fuggvenyek_analizis: ["Függvénytranszformációk", "Értelmezési tartomány, értékkészlet", "Lineáris függvények", "Másodfokú függvények", "Négyzetgyökfüggvény", "Abszolútérték-függvény", "Exponenciális függvények", "Logaritmusfüggvények", "Szögfüggvények", "Számtani sorozatok", "Mértani sorozatok", "Kamatoskamat-számítás", "Differenciálszámítás", "Integrálszámítás"],
  geometria: ["Háromszögek", "Négyszögek", "Sokszögek", "Nevezetes vonalak", "Területszámítás", "Pitagorasz-tétel", "Thálész-tétel", "Hasonlóság", "Szögfüggvények derékszögű háromszögben", "Szinusztétel", "Koszinusztétel", "Térgeometria", "Vektorok", "Az egyenes egyenlete", "A kör egyenlete"],
  valoszinuseg_statisztika: ["Statisztikai mutatók", "Diagramok", "Klasszikus valószínűségi modell", "Feltételes valószínűség", "Binomiális eloszlás"],
};

/** The teacher's own nodes: [branch, anchor it sits under, name]. */
const CUSTOM: [TemakorFo, string, string][] = [
  ["gondolkodasi_modszerek", "Részhalmazok", "Intervallumok"],
  ["gondolkodasi_modszerek", "Venn-ábrák", "Logikai szita"],
  ["szamelmelet_algebra", "Másodfokú egyenletek és egyenlőtlenségek", "Paraméteres egyenletek"],
  ["geometria", "Térgeometria", "Henger"],
  ["geometria", "Szögfüggvények derékszögű háromszögben", "Trigonometrikus egyenletek"],
];

/** Where the mock bank's `temakor_al` values live in the tree. */
const PLACE: Record<string, string> = {
  Halmazok: "Részhalmazok",
  "Venn-diagram": "Logikai szita",
  Gráfok: "Egyszerű gráfok",
  "Lnko és lkkt": "Lnko, lkkt",
  Logaritmus: "Logaritmus azonosságai",
  Egyenlőtlenségek: "Elsőfokú egyenletek és egyenlőtlenségek",
  "Elsőfokú egyenletek": "Elsőfokú egyenletek és egyenlőtlenségek",
  "Másodfokú egyenletek": "Másodfokú egyenletek és egyenlőtlenségek",
  "Kamatos kamat": "Kamatoskamat-számítás",
  "Lineáris függvény": "Lineáris függvények",
  "Másodfokú függvény": "Másodfokú függvények",
  "Mértani sorozat": "Mértani sorozatok",
  "Számtani sorozat": "Számtani sorozatok",
  "Egyenes egyenlete": "Az egyenes egyenlete",
  "Kör egyenlete": "A kör egyenlete",
  "Háromszög szögei": "Háromszögek",
  "Háromszög-egyenlőtlenségek": "Háromszögek",
  "Klasszikus valószínűség": "Klasszikus valószínűségi modell",
};

interface State {
  nodes: TopicNode[];
  links: Map<number, number[]>;
  nextId: number;
}
interface Snapshot {
  kind: TopicChangeKind;
  nodes: TopicNode[];
  links: [number, number[]][];
}

const BRANCHES = Object.keys(NAT) as TemakorFo[];

function node(id: number, parent: number | null, name: string, fo: TemakorFo, kind: TopicKind, sort: number): TopicNode {
  return { id, parent_id: parent, name, temakor_fo: fo, grade_hint: null, sort, kind, direct_count: 0, total_count: 0 };
}

function seed(): State {
  const nodes: TopicNode[] = [];
  let id = 1;
  BRANCHES.forEach((fo, bi) => {
    const rootId = id++;
    nodes.push(node(rootId, null, ROOT_NAMES[fo], fo, "root", bi));
    for (const [i, name] of NAT[fo].entries()) nodes.push(node(id++, rootId, name, fo, "anchor", i));
  });
  for (const [fo, under, name] of CUSTOM) {
    const parent = nodes.find((n) => n.temakor_fo === fo && n.name === under)!;
    nodes.push(node(id++, parent.id, name, fo, "custom", nodes.filter((n) => n.parent_id === parent.id).length));
  }
  const links = new Map<number, number[]>();
  for (const p of mockDb.problems.values()) {
    const target = PLACE[p.temakor_al ?? ""] ?? p.temakor_al;
    const hit = nodes.find((n) => n.temakor_fo === p.temakor_fo && n.name === target && n.kind !== "root");
    const root = nodes.find((n) => n.temakor_fo === p.temakor_fo && n.kind === "root")!;
    links.set(p.id, [(hit ?? root).id]);
  }
  return { nodes, links, nextId: id };
}

let st = seed();
const undoStack: Snapshot[] = [];

function snap(kind: TopicChangeKind): void {
  undoStack.push({ kind, nodes: structuredClone(st.nodes), links: [...st.links].map(([k, v]) => [k, [...v]]) });
  if (undoStack.length > 50) undoStack.shift();
}

const bad = (field: string): never => {
  throw { code: "invalid_input", field };
};
const notFound = (): never => {
  throw { code: "not_found" };
};
const get = (id: number): TopicNode => st.nodes.find((n) => n.id === id) ?? notFound();
const clean = (s: unknown): string => String(s ?? "").replace(/\s+/g, " ").trim();
const siblings = (parent: number | null) => st.nodes.filter((n) => n.parent_id === parent).sort((a, b) => a.sort - b.sort || a.id - b.id);

function resequence(ids: number[]): void {
  ids.forEach((id, i) => (get(id).sort = i));
}

/** `temakor_al` of a problem = name of its primary node (roots leave it empty). */
function syncAl(problemId: number): void {
  const p = mockDb.problems.get(problemId);
  const primary = st.links.get(problemId)?.[0];
  if (!p || primary == null) return;
  const n = get(primary);
  p.temakor_al = n.kind === "root" ? null : n.name;
}

function problemsIn(ids: Set<number>): number[] {
  return [...st.links].filter(([, v]) => v.some((x) => ids.has(x))).map(([k]) => k);
}

function refsOf(problemId: number): TopicRef[] {
  return (st.links.get(problemId) ?? []).map((id) => ({ id, path: pathOf(st.nodes, id) }));
}

topicHooks.matches = (problemId, topicId) => {
  const tree = subtreeIds(st.nodes, topicId);
  return (st.links.get(problemId) ?? []).some((x) => tree.has(x));
};
topicHooks.refs = refsOf;

function withCounts(query?: SearchQuery): TopicNode[] {
  const q: SearchQuery = { ...(query ?? emptyQuery()), limit: 1_000_000, offset: 0 };
  delete q.topic_id;
  const ids = new Set(searchDb(mockDb, q).items.map((c) => c.id));
  const direct = new Map<number, number>();
  const total = new Map<number, Set<number>>();
  const parent = new Map(st.nodes.map((n) => [n.id, n.parent_id]));
  for (const pid of ids) {
    for (const t of st.links.get(pid) ?? []) {
      direct.set(t, (direct.get(t) ?? 0) + 1);
      let cur: number | null | undefined = t;
      while (cur != null) {
        (total.get(cur) ?? total.set(cur, new Set()).get(cur)!).add(pid);
        cur = parent.get(cur);
      }
    }
  }
  return st.nodes.map((n) => ({ ...n, direct_count: direct.get(n.id) ?? 0, total_count: total.get(n.id)?.size ?? 0 }));
}

function emptyQuery(): SearchQuery {
  return { text: null, scope: "all", evfolyam: [], szint: null, temakor_fo: null, nehezseg: [], source_id: null, tag: null, exam_year: null, exam_session: null, exam_level: null, exam_part: null, offset: 0, limit: 0 };
}

function uniqueSibling(parent: number, name: string, except?: number): void {
  if (siblings(parent).some((s) => s.id !== except && sameName(s.name, name))) bad("name");
}

function mergeRec(from: number, into: number): void {
  for (const [pid, ls] of st.links) {
    if (ls.includes(from)) st.links.set(pid, [...new Set(ls.map((l) => (l === from ? into : l)))]);
  }
  for (const child of siblings(from)) {
    const twin = siblings(into).find((s) => sameName(s.name, child.name));
    if (twin) mergeRec(child.id, twin.id);
    else {
      child.parent_id = into;
      child.sort = siblings(into).length;
    }
  }
  st.nodes = st.nodes.filter((n) => n.id !== from);
}

export const topicHandlers: Handlers = {
  topic_tree: (args) => withCounts(args["query"] as SearchQuery | undefined),

  create_topic: (args) => {
    const name = clean(args["name"]) || bad("name");
    const parent = (() => {
      try {
        return get(args["parent_id"] as number);
      } catch {
        return bad("parent_id");
      }
    })();
    if (depthOf(st.nodes, parent.id) >= MAX_DEPTH) bad("parent_id");
    uniqueSibling(parent.id, name);
    snap("create");
    const n = node(st.nextId++, parent.id, name, parent.temakor_fo, "custom", siblings(parent.id).length);
    n.grade_hint = (args["grade_hint"] as number | undefined) ?? null;
    st.nodes.push(n);
    return n;
  },

  rename_topic: (args) => {
    const n = get(args["id"] as number);
    const name = clean(args["name"]) || bad("name");
    if (n.parent_id == null) bad("id");
    if (n.name === name) return n;
    uniqueSibling(n.parent_id!, name, n.id);
    snap("rename");
    n.name = name;
    for (const [pid, ls] of st.links) if (ls[0] === n.id) syncAl(pid);
    return n;
  },

  move_topic: (args) => {
    const n = get(args["id"] as number);
    const parentId = args["parent_id"] as number;
    const index = args["index"] as number | undefined;
    if (n.parent_id == null) bad("id");
    const target = st.nodes.find((x) => x.id === parentId);
    if (!target || target.temakor_fo !== n.temakor_fo || subtreeIds(st.nodes, n.id).has(parentId)) bad("parent_id");
    if (depthOf(st.nodes, parentId) + heightOf(st.nodes, n.id) > MAX_DEPTH) bad("parent_id");
    if (parentId !== n.parent_id) uniqueSibling(parentId, n.name, n.id);
    snap("move");
    const old = n.parent_id!;
    const list = siblings(parentId).filter((s) => s.id !== n.id).map((s) => s.id);
    list.splice(index == null ? list.length : Math.min(index, list.length), 0, n.id);
    n.parent_id = parentId;
    resequence(list);
    if (old !== parentId) resequence(siblings(old).map((s) => s.id));
    return null;
  },

  merge_topics: (args) => {
    const from = get(args["from"] as number);
    const into = st.nodes.find((x) => x.id === args["into"]) ?? bad("into");
    if (from.kind !== "custom") bad("from");
    if (into.temakor_fo !== from.temakor_fo || subtreeIds(st.nodes, from.id).has(into.id)) bad("into");
    const affected = problemsIn(subtreeIds(st.nodes, from.id));
    snap("merge");
    const oldParent = from.parent_id;
    mergeRec(from.id, into.id);
    affected.forEach(syncAl);
    if (oldParent != null) resequence(siblings(oldParent).map((s) => s.id));
    return null;
  },

  delete_topic: (args) => {
    const n = get(args["id"] as number);
    const tree = subtreeIds(st.nodes, n.id);
    if (n.parent_id == null || st.nodes.some((x) => tree.has(x.id) && x.kind !== "custom")) bad("id");
    const affected = problemsIn(tree);
    const to = args["move_problems_to"] as number | undefined;
    if (affected.length && (to == null || tree.has(to) || !st.nodes.some((x) => x.id === to))) bad("move_problems_to");
    snap("delete");
    for (const pid of affected) st.links.set(pid, [...new Set((st.links.get(pid) ?? []).map((l) => (tree.has(l) ? to! : l)))]);
    st.nodes = st.nodes.filter((x) => !tree.has(x.id));
    resequence(siblings(n.parent_id).map((s) => s.id));
    affected.forEach(syncAl);
    return null;
  },

  undo_topic_change: (): TopicChangeKind | null => {
    const s = undoStack.pop();
    if (!s) return null;
    st = { nodes: s.nodes, links: new Map(s.links), nextId: st.nextId };
    for (const pid of st.links.keys()) syncAl(pid);
    return s.kind;
  },

  can_undo_topic_change: () => undoStack.length > 0,

  set_problem_topics: (args) => {
    const pid = args["problem_id"] as number;
    const p = mockDb.problems.get(pid) ?? notFound();
    const ids = [...new Set(args["topic_ids"] as number[])];
    if (ids.length === 0 || ids.some((i) => !st.nodes.some((n) => n.id === i && n.temakor_fo === p.temakor_fo))) bad("topic_ids");
    st.links.set(pid, ids);
    syncAl(pid);
    return refsOf(pid);
  },

  preview_topic_path: (args) => {
    const fo = args["temakor_fo"] as TemakorFo;
    const path = (args["path"] as string[]).map(clean).filter(Boolean);
    let cur = st.nodes.find((n) => n.temakor_fo === fo && n.kind === "root")!;
    const steps: ("existing" | "new")[] = [];
    let exists = true;
    const out = [cur.name];
    for (const name of path) {
      const hit = exists ? siblings(cur.id).find((s) => sameName(s.name, name)) : undefined;
      if (hit) {
        cur = hit;
        steps.push("existing");
        out.push(hit.name);
      } else {
        exists = false;
        steps.push("new");
        out.push(name);
      }
    }
    return { path: out, node_id: exists ? cur.id : null, steps };
  },
};
