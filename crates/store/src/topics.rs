//! Topic tree (témakörfa, ADR-025).
//!
//! One root per NAT 2020 branch (`temakor_fo`), the NAT subtopics beneath as **anchors**, and the teacher's own
//! nodes anywhere below (depth ≤ [`MAX_DEPTH`]). A problem links to one or more nodes; the first is its
//! **primary** node, whose name is kept in `problems.temakor_al` so cards, FTS, packs and the composer work as before.
//!
//! - Seeding: [`ensure_seeded`] runs after migrations (idempotent).
//! - Linking: every problem write goes through [`sync_problem`] (called from `problems::insert_prepared` /
//!   `update_prepared`), so the link table never drifts from `temakor_al`.
//! - Matching headings to the tree: [`Store::preview_topic_path`] / [`resolve_path`] (exact → synonym → fuzzy).
//! - Editing ("Témakörök" settings page): create / rename / move / merge / delete, each journaled for
//!   [`Store::undo_topic_change`].

use std::collections::{BTreeSet, HashMap, HashSet};

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::codes::DbCode;
use crate::model::{SearchQuery, TemakorFo};
use crate::problems::nat_subtopics;
use crate::{Result, Store, StoreError};

/// Deepest allowed level; a branch root is level 1.
pub const MAX_DEPTH: usize = 5;
/// Undo entries kept.
const UNDO_KEEP: i64 = 50;

// ------------------------------------------------------------------ public types

/// What kind of node this is; decides what the settings page allows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum TopicKind {
    /// A NAT branch root: fixed, cannot be renamed, moved or deleted.
    Root,
    /// A NAT subtopic: can be renamed and reordered, not deleted or merged away.
    Anchor,
    /// The teacher's own node.
    Custom,
}

/// One node of the tree, with problem counts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct TopicNode {
    pub id: i32,
    pub parent_id: Option<i32>,
    pub name: String,
    pub temakor_fo: TemakorFo,
    pub grade_hint: Option<u8>,
    /// Order among siblings (0, 1, …).
    pub sort: i32,
    pub kind: TopicKind,
    /// Problems linked to this node itself (bank problems matching the query).
    pub direct_count: u32,
    /// Distinct problems in the whole subtree (what selecting the node shows).
    pub total_count: u32,
}

/// A node a problem sits under, with its display path from the branch root down (root name included).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct TopicRef {
    pub id: i32,
    pub path: Vec<String>,
}

/// How a path element found its place in the tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum TopicAttach {
    /// An existing node with this name.
    Existing,
    /// New node under a NAT subtopic named in the synonym table ("Logikai szita" → Venn-ábrák).
    Synonym,
    /// New node under the most similar NAT subtopic.
    Similar,
    /// New node with no anchor (under the branch root or the previous element).
    New,
}

/// Where a heading path would land, without changing anything (import review).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct TopicPathPreview {
    /// Full display path from the branch root down to the final node.
    pub path: Vec<String>,
    /// The final node, when it already exists.
    pub node_id: Option<i32>,
    /// One entry per (cleaned) input element.
    pub steps: Vec<TopicAttach>,
}

/// What [`Store::undo_topic_change`] reverted (the UI words the toast).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum TopicChangeKind {
    Create,
    Rename,
    Move,
    Merge,
    Delete,
}

// ------------------------------------------------------------------ name matching

/// Accent-folded, lowercase, punctuation-free, leading numbering removed ("II. Mértani sorozatok:" → "mertani sorozatok").
pub fn normalize_name(name: &str) -> String {
    let folded = hm_math_core::fold(name);
    let mut words: Vec<String> = folded
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect();
    // Leading enumeration: "1", "12", roman numerals, "a".
    while let Some(first) = words.first() {
        let is_num = first.chars().all(|c| c.is_ascii_digit());
        let is_roman = first.len() <= 4 && first.chars().all(|c| matches!(c, 'i' | 'v' | 'x'));
        let is_letter = first.len() == 1 && words.len() > 1;
        if words.len() > 1 && (is_num || is_roman || is_letter) {
            words.remove(0);
        } else {
            break;
        }
    }
    words.join(" ")
}

/// Light Hungarian stemming for matching only: plural and a few common endings.
fn stem(word: &str) -> String {
    const SUFFIXES: &[&str] = &["ok", "ek", "ak", "ok", "k", "i"];
    if word.chars().count() > 5 {
        for s in SUFFIXES {
            if let Some(base) = word.strip_suffix(s)
                && base.chars().count() >= 4
            {
                return base.to_string();
            }
        }
    }
    word.to_string()
}

fn stems(name: &str) -> Vec<String> {
    normalize_name(name)
        .split(' ')
        .filter(|w| !w.is_empty() && !matches!(*w, "es" | "a" | "az" | "egy" | "es/vagy"))
        .map(stem)
        .collect()
}

/// Token similarity in 0..=1 (Dice over stems; a shared prefix of ≥ 5 letters counts 0.8).
pub fn similarity(a: &str, b: &str) -> f64 {
    let (ta, tb) = (stems(a), stems(b));
    if ta.is_empty() || tb.is_empty() {
        return 0.0;
    }
    let score = |x: &str, y: &str| -> f64 {
        if x == y {
            1.0
        } else {
            let common = x.chars().zip(y.chars()).take_while(|(p, q)| p == q).count();
            if common >= 5 && (x.starts_with(y) || y.starts_with(x) || common >= 7) {
                0.8
            } else {
                0.0
            }
        }
    };
    let best_a: f64 = ta
        .iter()
        .map(|x| tb.iter().map(|y| score(x, y)).fold(0.0, f64::max))
        .sum();
    let best_b: f64 = tb
        .iter()
        .map(|y| ta.iter().map(|x| score(x, y)).fold(0.0, f64::max))
        .sum();
    (best_a + best_b) / (ta.len() + tb.len()) as f64
}

/// Threshold of [`similarity`] for attaching a heading under an anchor.
pub const SIMILAR_MIN: f64 = 0.6;

/// Bundled synonyms: the teacher's heading wording → NAT anchor (folded heading, branch, anchor name).
const SYNONYMS: &[(&str, TemakorFo, &str)] = &[
    ("logikai szita", TemakorFo::GondolkodasiModszerek, "Venn-ábrák"),
    ("szitaformula", TemakorFo::GondolkodasiModszerek, "Venn-ábrák"),
    ("halmazok", TemakorFo::GondolkodasiModszerek, "Halmazműveletek"),
    (
        "halmazok szamossaga",
        TemakorFo::GondolkodasiModszerek,
        "Venn-ábrák",
    ),
    (
        "intervallumok",
        TemakorFo::GondolkodasiModszerek,
        "Halmazműveletek",
    ),
    ("logika", TemakorFo::GondolkodasiModszerek, "Logikai műveletek"),
    (
        "kijelentesek",
        TemakorFo::GondolkodasiModszerek,
        "Logikai műveletek",
    ),
    ("kombinatorika", TemakorFo::GondolkodasiModszerek, "Permutáció"),
    ("graf", TemakorFo::GondolkodasiModszerek, "Egyszerű gráfok"),
    ("grafok", TemakorFo::GondolkodasiModszerek, "Egyszerű gráfok"),
    ("szamelmelet", TemakorFo::SzamelmeletAlgebra, "Oszthatóság"),
    (
        "oszthatosagi szabalyok",
        TemakorFo::SzamelmeletAlgebra,
        "Oszthatóság",
    ),
    (
        "legnagyobb kozos oszto",
        TemakorFo::SzamelmeletAlgebra,
        "Lnko, lkkt",
    ),
    (
        "logaritmus",
        TemakorFo::SzamelmeletAlgebra,
        "Logaritmus azonosságai",
    ),
    ("hatvanyok", TemakorFo::SzamelmeletAlgebra, "Hatványozás"),
    ("gyokok", TemakorFo::SzamelmeletAlgebra, "Gyökvonás"),
    (
        "masodfoku egyenlet",
        TemakorFo::SzamelmeletAlgebra,
        "Másodfokú egyenletek és egyenlőtlenségek",
    ),
    (
        "elsofoku egyenlet",
        TemakorFo::SzamelmeletAlgebra,
        "Elsőfokú egyenletek és egyenlőtlenségek",
    ),
    (
        "szoveges feladatok",
        TemakorFo::SzamelmeletAlgebra,
        "Elsőfokú egyenletek és egyenlőtlenségek",
    ),
    (
        "mertani sorozat",
        TemakorFo::FuggvenyekAnalizis,
        "Mértani sorozatok",
    ),
    (
        "szamtani sorozat",
        TemakorFo::FuggvenyekAnalizis,
        "Számtani sorozatok",
    ),
    ("sorozatok", TemakorFo::FuggvenyekAnalizis, "Számtani sorozatok"),
    (
        "kamatos kamat",
        TemakorFo::FuggvenyekAnalizis,
        "Kamatoskamat-számítás",
    ),
    (
        "fuggvenyabrazolas",
        TemakorFo::FuggvenyekAnalizis,
        "Függvénytranszformációk",
    ),
    ("derivalas", TemakorFo::FuggvenyekAnalizis, "Differenciálszámítás"),
    ("integralas", TemakorFo::FuggvenyekAnalizis, "Integrálszámítás"),
    (
        "trigonometria",
        TemakorFo::Geometria,
        "Szögfüggvények derékszögű háromszögben",
    ),
    (
        "hegyesszogek szogfuggvenyei",
        TemakorFo::Geometria,
        "Szögfüggvények derékszögű háromszögben",
    ),
    (
        "koordinatageometria",
        TemakorFo::Geometria,
        "Az egyenes egyenlete",
    ),
    ("kor egyenlete", TemakorFo::Geometria, "A kör egyenlete"),
    ("egyenes egyenlete", TemakorFo::Geometria, "Az egyenes egyenlete"),
    ("testek", TemakorFo::Geometria, "Térgeometria"),
    ("terfogat", TemakorFo::Geometria, "Térgeometria"),
    ("felszin es terfogat", TemakorFo::Geometria, "Térgeometria"),
    ("hasonlosagi transzformacio", TemakorFo::Geometria, "Hasonlóság"),
    ("vektor", TemakorFo::Geometria, "Vektorok"),
    ("kerulet terulet", TemakorFo::Geometria, "Területszámítás"),
    (
        "statisztika",
        TemakorFo::ValoszinusegStatisztika,
        "Statisztikai mutatók",
    ),
    (
        "valoszinusegszamitas",
        TemakorFo::ValoszinusegStatisztika,
        "Klasszikus valószínűségi modell",
    ),
    (
        "valoszinuseg",
        TemakorFo::ValoszinusegStatisztika,
        "Klasszikus valószínűségi modell",
    ),
];

fn synonym_anchor(branch: TemakorFo, heading: &str) -> Option<&'static str> {
    let n = normalize_name(heading);
    SYNONYMS
        .iter()
        .find(|(h, b, _)| *b == branch && *h == n)
        .map(|(_, _, a)| *a)
}

// ------------------------------------------------------------------ rows

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct NodeRow {
    id: i32,
    parent_id: Option<i32>,
    name: String,
    temakor_fo: String,
    grade_hint: Option<u8>,
    sort: i32,
    nat_anchor: Option<String>,
}

impl NodeRow {
    fn kind(&self) -> TopicKind {
        match (self.parent_id, &self.nat_anchor) {
            (None, _) => TopicKind::Root,
            (Some(_), Some(_)) => TopicKind::Anchor,
            (Some(_), None) => TopicKind::Custom,
        }
    }
    fn branch(&self) -> Result<TemakorFo> {
        TemakorFo::from_db_code(&self.temakor_fo).ok_or_else(|| StoreError::Corrupt {
            what: "topic branch".into(),
        })
    }
}

const NODE_COLS: &str = "id, parent_id, name, temakor_fo, grade_hint, sort, nat_anchor";

fn node_from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<NodeRow> {
    Ok(NodeRow {
        id: r.get(0)?,
        parent_id: r.get(1)?,
        name: r.get(2)?,
        temakor_fo: r.get(3)?,
        grade_hint: r.get(4)?,
        sort: r.get(5)?,
        nat_anchor: r.get(6)?,
    })
}

fn all_nodes(conn: &Connection) -> Result<Vec<NodeRow>> {
    let mut stmt = conn.prepare(&format!("SELECT {NODE_COLS} FROM topic_nodes ORDER BY sort, id"))?;
    let rows = stmt
        .query_map([], node_from_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

fn branch_nodes(conn: &Connection, branch: TemakorFo) -> Result<Vec<NodeRow>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {NODE_COLS} FROM topic_nodes WHERE temakor_fo = ?1 ORDER BY sort, id"
    ))?;
    let rows = stmt
        .query_map([branch.db_code()], node_from_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

fn get_node(conn: &Connection, id: i32) -> Result<NodeRow> {
    conn.query_row(
        &format!("SELECT {NODE_COLS} FROM topic_nodes WHERE id = ?1"),
        [id],
        node_from_row,
    )
    .optional()?
    .ok_or(StoreError::NotFound)
}

fn root_id(conn: &Connection, branch: TemakorFo) -> Result<i32> {
    conn.query_row(
        "SELECT id FROM topic_nodes WHERE parent_id IS NULL AND temakor_fo = ?1",
        [branch.db_code()],
        |r| r.get(0),
    )
    .optional()?
    .ok_or_else(|| StoreError::Corrupt {
        what: "topic tree root missing".into(),
    })
}

fn children_of(nodes: &[NodeRow], id: i32) -> impl Iterator<Item = &NodeRow> {
    nodes.iter().filter(move |n| n.parent_id == Some(id))
}

fn depth_of(nodes: &HashMap<i32, &NodeRow>, id: i32) -> usize {
    let mut d = 0;
    let mut cur = Some(id);
    while let Some(c) = cur {
        d += 1;
        cur = nodes.get(&c).and_then(|n| n.parent_id);
        if d > 64 {
            break;
        }
    }
    d
}

/// Height of a subtree (1 for a leaf).
fn height(nodes: &[NodeRow], id: i32) -> usize {
    1 + children_of(nodes, id)
        .map(|c| height(nodes, c.id))
        .max()
        .unwrap_or(0)
}

fn subtree(nodes: &[NodeRow], id: i32) -> Vec<i32> {
    let mut out = vec![id];
    let mut i = 0;
    while i < out.len() {
        let cur = out[i];
        out.extend(children_of(nodes, cur).map(|c| c.id));
        i += 1;
    }
    out
}

/// The node and all its descendants (empty when the node does not exist).
pub(crate) fn subtree_ids(conn: &Connection, id: i32) -> Result<Vec<i32>> {
    let nodes = all_nodes(conn)?;
    if !nodes.iter().any(|n| n.id == id) {
        return Ok(Vec::new());
    }
    Ok(subtree(&nodes, id))
}

fn path_names(nodes: &HashMap<i32, &NodeRow>, id: i32) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = Some(id);
    while let Some(c) = cur {
        let Some(n) = nodes.get(&c) else { break };
        out.push(n.name.clone());
        cur = n.parent_id;
        if out.len() > 64 {
            break;
        }
    }
    out.reverse();
    out
}

fn clean_name(name: &str) -> Option<String> {
    let t = name.split_whitespace().collect::<Vec<_>>().join(" ");
    (!t.is_empty() && t.chars().count() <= 120).then_some(t)
}

fn next_sort(conn: &Connection, parent: i32) -> Result<i32> {
    Ok(conn.query_row(
        "SELECT coalesce(max(sort) + 1, 0) FROM topic_nodes WHERE parent_id = ?1",
        [parent],
        |r| r.get(0),
    )?)
}

fn insert_node(conn: &Connection, parent: &NodeRow, name: &str, grade_hint: Option<u8>) -> Result<i32> {
    let sort = next_sort(conn, parent.id)?;
    conn.execute(
        "INSERT INTO topic_nodes (parent_id, name, temakor_fo, grade_hint, sort) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![parent.id, name, parent.temakor_fo, grade_hint, sort],
    )?;
    i32::try_from(conn.last_insert_rowid()).map_err(|_| StoreError::Corrupt {
        what: "topic id out of range".into(),
    })
}

// ------------------------------------------------------------------ seeding

/// Seeds an empty tree (roots + NAT anchors) and links every existing problem by its `temakor_al`. Idempotent.
pub(crate) fn ensure_seeded(conn: &mut Connection) -> Result<()> {
    let n: i64 = conn.query_row("SELECT count(*) FROM topic_nodes", [], |r| r.get(0))?;
    if n > 0 {
        return Ok(());
    }
    let tx = conn.transaction()?;
    for (bi, branch) in TemakorFo::ALL.iter().enumerate() {
        tx.execute(
            "INSERT INTO topic_nodes (parent_id, name, temakor_fo, sort, nat_anchor) VALUES (NULL, ?1, ?2, ?3, ?2)",
            params![branch.label_hu(), branch.db_code(), bi as i32],
        )?;
        let root = i32::try_from(tx.last_insert_rowid()).map_err(|_| StoreError::Corrupt {
            what: "topic id out of range".into(),
        })?;
        for (si, sub) in nat_subtopics(*branch).iter().enumerate() {
            tx.execute(
                "INSERT INTO topic_nodes (parent_id, name, temakor_fo, sort, nat_anchor) VALUES (?1, ?2, ?3, ?4, ?2)",
                params![root, sub, branch.db_code(), si as i32],
            )?;
        }
    }
    let problems: Vec<(i32, String, Option<String>)> = {
        let mut stmt = tx.prepare("SELECT id, temakor_fo, temakor_al FROM problems ORDER BY id")?;
        stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<rusqlite::Result<_>>()?
    };
    for (id, fo, al) in problems {
        let Some(branch) = TemakorFo::from_db_code(&fo) else {
            continue;
        };
        // Existing problems keep their exact subtopic: no synonym/fuzzy re-homing during the migration.
        link_by_name(&tx, id, branch, al.as_deref(), false)?;
    }
    tx.commit()?;
    Ok(())
}

// ------------------------------------------------------------------ resolving names / paths

/// Plans the placement of `path` (names below the branch root). Returns the steps and the final node, or the parent
/// under which the first missing element must be created plus the remaining names.
struct Plan {
    steps: Vec<TopicAttach>,
    /// Deepest existing node reached.
    node: i32,
    /// Names still to be created under `node`, in order.
    missing: Vec<String>,
}

fn plan_path(conn: &Connection, branch: TemakorFo, path: &[String], fuzzy: bool) -> Result<Plan> {
    let nodes = branch_nodes(conn, branch)?;
    let by_id: HashMap<i32, &NodeRow> = nodes.iter().map(|n| (n.id, n)).collect();
    let root = nodes
        .iter()
        .find(|n| n.parent_id.is_none())
        .ok_or_else(|| StoreError::Corrupt {
            what: "topic tree root missing".into(),
        })?;
    let mut elems: Vec<String> = path.iter().filter_map(|p| clean_name(p)).collect();
    // The branch itself named as the first element ("Geometria, trigonometria …" or the code) is the root.
    while let Some(first) = elems.first() {
        let n = normalize_name(first);
        if n == normalize_name(&root.name) || n == normalize_name(branch.db_code()) {
            elems.remove(0);
        } else {
            break;
        }
    }
    let mut plan = Plan {
        steps: Vec::new(),
        node: root.id,
        missing: Vec::new(),
    };
    for (i, el) in elems.iter().enumerate() {
        let depth = depth_of(&by_id, plan.node) + plan.missing.len();
        if !plan.missing.is_empty() {
            if depth < MAX_DEPTH {
                plan.missing.push(el.clone());
                plan.steps.push(TopicAttach::New);
            }
            continue;
        }
        let key = normalize_name(el);
        if let Some(c) = children_of(&nodes, plan.node).find(|c| normalize_name(&c.name) == key) {
            plan.node = c.id;
            plan.steps.push(TopicAttach::Existing);
            continue;
        }
        if i == 0 {
            // Anywhere in the branch: anchors first, then the teacher's own nodes (shallowest first).
            let mut same: Vec<&NodeRow> = nodes
                .iter()
                .filter(|n| n.parent_id.is_some() && normalize_name(&n.name) == key)
                .collect();
            same.sort_by_key(|n| (n.nat_anchor.is_none(), depth_of(&by_id, n.id), n.id));
            if let Some(n) = same.first() {
                plan.node = n.id;
                plan.steps.push(TopicAttach::Existing);
                continue;
            }
            if fuzzy {
                let anchors = nodes.iter().filter(|n| n.kind() == TopicKind::Anchor);
                if let Some(a) = synonym_anchor(branch, el)
                    .and_then(|a| anchors.clone().find(|n| n.nat_anchor.as_deref() == Some(a)))
                {
                    plan.node = a.id;
                    plan.missing.push(el.clone());
                    plan.steps.push(TopicAttach::Synonym);
                    continue;
                }
                let best = anchors
                    .map(|n| (similarity(el, &n.name), n))
                    .filter(|(s, _)| *s >= SIMILAR_MIN)
                    .max_by(|a, b| a.0.total_cmp(&b.0).then(b.1.id.cmp(&a.1.id)));
                if let Some((_, a)) = best {
                    plan.node = a.id;
                    plan.missing.push(el.clone());
                    plan.steps.push(TopicAttach::Similar);
                    continue;
                }
            }
        }
        if depth < MAX_DEPTH {
            plan.missing.push(el.clone());
            plan.steps.push(TopicAttach::New);
        }
    }
    Ok(plan)
}

/// Finds or creates the node for `path` under `branch`'s root (ADR-025 §2). An empty path is the root.
pub(crate) fn resolve_path(
    conn: &Connection,
    branch: TemakorFo,
    path: &[String],
    fuzzy: bool,
) -> Result<i32> {
    let plan = plan_path(conn, branch, path, fuzzy)?;
    let mut cur = get_node(conn, plan.node)?;
    for name in &plan.missing {
        let id = insert_node(conn, &cur, name, None)?;
        cur = get_node(conn, id)?;
    }
    Ok(cur.id)
}

// ------------------------------------------------------------------ problem links

fn links_of(conn: &Connection, problem_id: i32) -> Result<Vec<i32>> {
    let mut stmt =
        conn.prepare("SELECT topic_id FROM problem_topics WHERE problem_id = ?1 ORDER BY pos, topic_id")?;
    let ids = stmt
        .query_map([problem_id], |r| r.get(0))?
        .collect::<rusqlite::Result<Vec<i32>>>()?;
    Ok(ids)
}

fn write_links(conn: &Connection, problem_id: i32, ids: &[i32]) -> Result<()> {
    conn.execute("DELETE FROM problem_topics WHERE problem_id = ?1", [problem_id])?;
    let mut seen = HashSet::new();
    for (pos, id) in ids.iter().filter(|id| seen.insert(**id)).enumerate() {
        conn.execute(
            "INSERT INTO problem_topics (problem_id, topic_id, pos) VALUES (?1, ?2, ?3)",
            params![problem_id, id, pos as i32],
        )?;
    }
    Ok(())
}

/// Keeps `temakor_al` equal to the primary node's name (`NULL` when the primary node is a branch root).
fn sync_temakor_al(conn: &Connection, problem_id: i32) -> Result<()> {
    let primary: Option<(Option<i32>, String)> = conn
        .query_row(
            "SELECT t.parent_id, t.name FROM problem_topics pt JOIN topic_nodes t ON t.id = pt.topic_id
             WHERE pt.problem_id = ?1 ORDER BY pt.pos, pt.topic_id LIMIT 1",
            [problem_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let al = match primary {
        Some((Some(_), name)) => Some(name),
        _ => None,
    };
    conn.execute(
        "UPDATE problems SET temakor_al = ?2 WHERE id = ?1 AND temakor_al IS NOT ?2",
        params![problem_id, al],
    )?;
    Ok(())
}

/// Puts the node named `al` (found or created; the root when `None`) first, keeping other links of the branch.
fn link_by_name(
    conn: &Connection,
    problem_id: i32,
    branch: TemakorFo,
    al: Option<&str>,
    fuzzy: bool,
) -> Result<()> {
    let target = match al.and_then(clean_name) {
        Some(name) => resolve_path(conn, branch, &[name], fuzzy)?,
        None => root_id(conn, branch)?,
    };
    let in_branch: HashSet<i32> = branch_nodes(conn, branch)?.iter().map(|n| n.id).collect();
    let current = links_of(conn, problem_id)?;
    let mut ids = vec![target];
    // The old primary is replaced; secondary links of the same branch stay.
    ids.extend(
        current
            .iter()
            .skip(1)
            .copied()
            .filter(|id| in_branch.contains(id)),
    );
    write_links(conn, problem_id, &ids)?;
    sync_temakor_al(conn, problem_id)
}

/// How a problem write chooses its topic nodes.
pub(crate) enum Assign<'a> {
    /// Follow `temakor_al` (keep the current links when they already agree with it).
    Auto,
    Ids(&'a [i32]),
    Path(&'a [String]),
}

impl<'a> Assign<'a> {
    pub(crate) fn from_input(input: &'a crate::model::ProblemInput) -> Self {
        if let Some(ids) = &input.topic_ids {
            Assign::Ids(ids)
        } else if let Some(path) = input
            .topic_path
            .as_deref()
            .filter(|p| p.iter().any(|s| !s.trim().is_empty()))
        {
            Assign::Path(path)
        } else {
            Assign::Auto
        }
    }
}

/// Brings a problem's links in line after it was written (ADR-025 §1). Updates `temakor_al` to the primary name.
pub(crate) fn sync_problem(
    conn: &Connection,
    problem_id: i32,
    branch: TemakorFo,
    temakor_al: Option<&str>,
    assign: Assign<'_>,
) -> Result<()> {
    match assign {
        Assign::Ids(ids) => {
            let nodes = branch_nodes(conn, branch)?;
            if ids.iter().any(|id| !nodes.iter().any(|n| n.id == *id)) {
                return Err(StoreError::invalid("topic_ids"));
            }
            if ids.is_empty() {
                return link_by_name(conn, problem_id, branch, temakor_al, false);
            }
            write_links(conn, problem_id, ids)?;
            sync_temakor_al(conn, problem_id)
        }
        Assign::Path(path) => {
            let id = resolve_path(conn, branch, path, true)?;
            write_links(conn, problem_id, &[id])?;
            sync_temakor_al(conn, problem_id)
        }
        Assign::Auto => {
            let current = links_of(conn, problem_id)?;
            if let Some(first) = current.first() {
                let node = get_node(conn, *first)?;
                let agrees = node.temakor_fo == branch.db_code()
                    && match temakor_al.and_then(clean_name) {
                        Some(al) => {
                            node.parent_id.is_some() && normalize_name(&node.name) == normalize_name(&al)
                        }
                        None => node.parent_id.is_none(),
                    };
                if agrees {
                    return sync_temakor_al(conn, problem_id);
                }
            }
            link_by_name(conn, problem_id, branch, temakor_al, false)
        }
    }
}

/// Adds `candidates` (the merged duplicate's nodes) to `problem_id` as secondary links, keeping only nodes of the
/// problem's branch it is not linked to yet. Returns the nodes actually added (ADR-024 §5 merge).
pub(crate) fn absorb_links(conn: &Connection, problem_id: i32, candidates: &[i32]) -> Result<Vec<i32>> {
    let fo: String = conn.query_row(
        "SELECT temakor_fo FROM problems WHERE id = ?1",
        [problem_id],
        |r| r.get(0),
    )?;
    let Some(branch) = TemakorFo::from_db_code(&fo) else {
        return Ok(Vec::new());
    };
    let in_branch: HashSet<i32> = branch_nodes(conn, branch)?.iter().map(|n| n.id).collect();
    let mut links = links_of(conn, problem_id)?;
    let mut added = Vec::new();
    for c in candidates {
        if in_branch.contains(c) && !links.contains(c) {
            links.push(*c);
            added.push(*c);
        }
    }
    if !added.is_empty() {
        write_links(conn, problem_id, &links)?;
    }
    Ok(added)
}

/// Removes secondary links added by [`absorb_links`] (never the primary one) — the split of a merge.
pub(crate) fn release_links(conn: &Connection, problem_id: i32, ids: &[i32]) -> Result<()> {
    let links = links_of(conn, problem_id)?;
    let keep: Vec<i32> = links
        .iter()
        .enumerate()
        .filter(|(i, l)| *i == 0 || !ids.contains(l))
        .map(|(_, l)| *l)
        .collect();
    if keep.len() != links.len() {
        write_links(conn, problem_id, &keep)?;
    }
    Ok(())
}

/// The ids of the nodes a problem is linked to, primary first.
pub(crate) fn problem_topic_ids(conn: &Connection, problem_id: i32) -> Result<Vec<i32>> {
    links_of(conn, problem_id)
}

/// The nodes a problem sits under, primary first.
pub(crate) fn problem_topic_refs(conn: &Connection, problem_id: i32) -> Result<Vec<TopicRef>> {
    let links = links_of(conn, problem_id)?;
    if links.is_empty() {
        return Ok(Vec::new());
    }
    let nodes = all_nodes(conn)?;
    let by_id: HashMap<i32, &NodeRow> = nodes.iter().map(|n| (n.id, n)).collect();
    Ok(links
        .into_iter()
        .map(|id| TopicRef {
            id,
            path: path_names(&by_id, id),
        })
        .collect())
}

// ------------------------------------------------------------------ undo journal

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ProblemLinks {
    id: i32,
    temakor_al: Option<String>,
    links: Vec<i32>,
}

/// State before an edit: every node of the branch, the nodes the edit created, and the links of affected problems.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Snapshot {
    kind: TopicChangeKind,
    nodes: Vec<NodeRow>,
    created: Vec<i32>,
    problems: Vec<ProblemLinks>,
}

fn snapshot(
    conn: &Connection,
    kind: TopicChangeKind,
    branch: TemakorFo,
    problem_ids: &[i32],
) -> Result<Snapshot> {
    let mut problems = Vec::new();
    for id in problem_ids {
        let al: Option<String> =
            conn.query_row("SELECT temakor_al FROM problems WHERE id = ?1", [id], |r| {
                r.get(0)
            })?;
        problems.push(ProblemLinks {
            id: *id,
            temakor_al: al,
            links: links_of(conn, *id)?,
        });
    }
    Ok(Snapshot {
        kind,
        nodes: branch_nodes(conn, branch)?,
        created: Vec::new(),
        problems,
    })
}

fn journal(conn: &Connection, snap: &Snapshot) -> Result<()> {
    let json = serde_json::to_string(snap).map_err(|e| StoreError::Corrupt { what: e.to_string() })?;
    conn.execute("INSERT INTO topic_undo (action_json) VALUES (?1)", [json])?;
    conn.execute(
        "DELETE FROM topic_undo WHERE id NOT IN (SELECT id FROM topic_undo ORDER BY id DESC LIMIT ?1)",
        [UNDO_KEEP],
    )?;
    Ok(())
}

/// Problems linked anywhere in the given nodes.
fn problems_in(conn: &Connection, node_ids: &[i32]) -> Result<Vec<i32>> {
    if node_ids.is_empty() {
        return Ok(Vec::new());
    }
    let list = node_ids.iter().map(i32::to_string).collect::<Vec<_>>().join(", ");
    let mut stmt = conn.prepare(&format!(
        "SELECT DISTINCT problem_id FROM problem_topics WHERE topic_id IN ({list}) ORDER BY problem_id"
    ))?;
    let ids = stmt
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<Vec<i32>>>()?;
    Ok(ids)
}

/// Re-numbers siblings 0..n in the given order.
fn resequence(conn: &Connection, ordered: &[i32]) -> Result<()> {
    for (i, id) in ordered.iter().enumerate() {
        conn.execute(
            "UPDATE topic_nodes SET sort = ?2 WHERE id = ?1 AND sort <> ?2",
            params![id, i as i32],
        )?;
    }
    Ok(())
}

fn ensure_unique_sibling(nodes: &[NodeRow], parent: i32, name: &str, except: Option<i32>) -> Result<()> {
    let key = normalize_name(name);
    let lower = name.to_lowercase();
    if children_of(nodes, parent)
        .any(|c| Some(c.id) != except && (c.name.to_lowercase() == lower || normalize_name(&c.name) == key))
    {
        return Err(StoreError::invalid("name"));
    }
    Ok(())
}

// ------------------------------------------------------------------ Store API

impl Store {
    /// The whole tree, ordered by parent then `sort`, with counts of the bank problems matching `query` (its
    /// `topic_id` is ignored for counting, so the tree shows what each node would add).
    pub fn topic_tree(&self, query: &SearchQuery) -> Result<Vec<TopicNode>> {
        let nodes = all_nodes(&self.conn)?;
        let (f, _) = self.match_filter(query, false)?;
        let sql = format!(
            "SELECT pt.problem_id, pt.topic_id FROM problem_topics pt
             WHERE pt.problem_id IN (SELECT p.id {})",
            f.sql()
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let links = stmt
            .query_map(rusqlite::params_from_iter(f.values.iter()), |r| {
                Ok((r.get::<_, i32>(0)?, r.get::<_, i32>(1)?))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let parent: HashMap<i32, Option<i32>> = nodes.iter().map(|n| (n.id, n.parent_id)).collect();
        let mut direct: HashMap<i32, u32> = HashMap::new();
        let mut total: HashMap<i32, BTreeSet<i32>> = HashMap::new();
        for (pid, tid) in links {
            *direct.entry(tid).or_default() += 1;
            let mut cur = Some(tid);
            let mut guard = 0;
            while let Some(c) = cur {
                total.entry(c).or_default().insert(pid);
                cur = parent.get(&c).copied().flatten();
                guard += 1;
                if guard > 64 {
                    break;
                }
            }
        }
        let mut out = Vec::with_capacity(nodes.len());
        for n in &nodes {
            out.push(TopicNode {
                id: n.id,
                parent_id: n.parent_id,
                name: n.name.clone(),
                temakor_fo: n.branch()?,
                grade_hint: n.grade_hint,
                sort: n.sort,
                kind: n.kind(),
                direct_count: direct.get(&n.id).copied().unwrap_or(0),
                total_count: total.get(&n.id).map_or(0, |s| s.len() as u32),
            });
        }
        Ok(out)
    }

    /// Where a heading path would be placed under `branch` (nothing is written).
    pub fn preview_topic_path(&self, branch: TemakorFo, path: &[String]) -> Result<TopicPathPreview> {
        let plan = plan_path(&self.conn, branch, path, true)?;
        let nodes = all_nodes(&self.conn)?;
        let by_id: HashMap<i32, &NodeRow> = nodes.iter().map(|n| (n.id, n)).collect();
        let mut full = path_names(&by_id, plan.node);
        full.extend(plan.missing.iter().cloned());
        Ok(TopicPathPreview {
            path: full,
            node_id: plan.missing.is_empty().then_some(plan.node),
            steps: plan.steps,
        })
    }

    /// Finds or creates the node for a path of names below `branch`'s root (import commit, packs).
    pub fn resolve_topic_path(&mut self, branch: TemakorFo, path: &[String]) -> Result<i32> {
        let tx = self.conn.transaction()?;
        let id = resolve_path(&tx, branch, path, true)?;
        tx.commit()?;
        Ok(id)
    }

    /// Replaces a problem's topic links (primary first; all in the problem's branch).
    pub fn set_problem_topics(&mut self, problem_id: i32, topic_ids: &[i32]) -> Result<Vec<TopicRef>> {
        let tx = self.conn.transaction()?;
        let fo: Option<String> = tx
            .query_row(
                "SELECT temakor_fo FROM problems WHERE id = ?1",
                [problem_id],
                |r| r.get(0),
            )
            .optional()?;
        let branch = fo
            .as_deref()
            .and_then(TemakorFo::from_db_code)
            .ok_or(StoreError::NotFound)?;
        let al: Option<String> = tx.query_row(
            "SELECT temakor_al FROM problems WHERE id = ?1",
            [problem_id],
            |r| r.get(0),
        )?;
        sync_problem(&tx, problem_id, branch, al.as_deref(), Assign::Ids(topic_ids))?;
        let refs = problem_topic_refs(&tx, problem_id)?;
        tx.commit()?;
        Ok(refs)
    }

    /// New node under `parent_id` (appended last among its siblings).
    pub fn create_topic(&mut self, parent_id: i32, name: &str, grade_hint: Option<u8>) -> Result<TopicNode> {
        let name = clean_name(name).ok_or_else(|| StoreError::invalid("name"))?;
        if grade_hint.is_some_and(|g| !(1..=12).contains(&g)) {
            return Err(StoreError::invalid("grade_hint"));
        }
        let tx = self.conn.transaction()?;
        let parent = get_node(&tx, parent_id).map_err(|_| StoreError::invalid("parent_id"))?;
        let branch = parent.branch()?;
        let nodes = branch_nodes(&tx, branch)?;
        let by_id: HashMap<i32, &NodeRow> = nodes.iter().map(|n| (n.id, n)).collect();
        if depth_of(&by_id, parent.id) >= MAX_DEPTH {
            return Err(StoreError::invalid("parent_id"));
        }
        ensure_unique_sibling(&nodes, parent.id, &name, None)?;
        let mut snap = snapshot(&tx, TopicChangeKind::Create, branch, &[])?;
        let id = insert_node(&tx, &parent, &name, grade_hint)?;
        snap.created.push(id);
        journal(&tx, &snap)?;
        tx.commit()?;
        self.topic_node(id)
    }

    /// Renames a node (anchors too; not branch roots). Problems whose primary node it is get the new `temakor_al`.
    pub fn rename_topic(&mut self, id: i32, name: &str) -> Result<TopicNode> {
        let name = clean_name(name).ok_or_else(|| StoreError::invalid("name"))?;
        let tx = self.conn.transaction()?;
        let node = get_node(&tx, id)?;
        let Some(parent) = node.parent_id else {
            return Err(StoreError::invalid("id"));
        };
        if node.name == name {
            drop(tx);
            return self.topic_node(id);
        }
        let branch = node.branch()?;
        let nodes = branch_nodes(&tx, branch)?;
        ensure_unique_sibling(&nodes, parent, &name, Some(id))?;
        let affected = problems_in(&tx, &[id])?;
        let snap = snapshot(&tx, TopicChangeKind::Rename, branch, &affected)?;
        tx.execute(
            "UPDATE topic_nodes SET name = ?2 WHERE id = ?1",
            params![id, name],
        )?;
        for p in &affected {
            sync_temakor_al(&tx, *p)?;
        }
        journal(&tx, &snap)?;
        tx.commit()?;
        self.topic_node(id)
    }

    /// Moves a node (with its subtree) under `parent_id` at `index` among the new siblings (end when `None`).
    /// Also used for reordering within the same parent. Stays within the node's NAT branch.
    pub fn move_topic(&mut self, id: i32, parent_id: i32, index: Option<u32>) -> Result<()> {
        let tx = self.conn.transaction()?;
        let node = get_node(&tx, id)?;
        let Some(old_parent) = node.parent_id else {
            return Err(StoreError::invalid("id"));
        };
        let branch = node.branch()?;
        let nodes = branch_nodes(&tx, branch)?;
        let by_id: HashMap<i32, &NodeRow> = nodes.iter().map(|n| (n.id, n)).collect();
        if !by_id.contains_key(&parent_id) || subtree(&nodes, id).contains(&parent_id) {
            return Err(StoreError::invalid("parent_id"));
        }
        if depth_of(&by_id, parent_id) + height(&nodes, id) > MAX_DEPTH {
            return Err(StoreError::invalid("parent_id"));
        }
        if parent_id != old_parent {
            ensure_unique_sibling(&nodes, parent_id, &node.name, Some(id))?;
        }
        let snap = snapshot(&tx, TopicChangeKind::Move, branch, &[])?;
        let mut siblings: Vec<i32> = children_of(&nodes, parent_id)
            .map(|c| c.id)
            .filter(|c| *c != id)
            .collect();
        let at = index.map_or(siblings.len(), |i| (i as usize).min(siblings.len()));
        siblings.insert(at, id);
        tx.execute(
            "UPDATE topic_nodes SET parent_id = ?2 WHERE id = ?1",
            params![id, parent_id],
        )?;
        resequence(&tx, &siblings)?;
        if parent_id != old_parent {
            let rest: Vec<i32> = children_of(&nodes, old_parent)
                .map(|c| c.id)
                .filter(|c| *c != id)
                .collect();
            resequence(&tx, &rest)?;
        }
        journal(&tx, &snap)?;
        tx.commit()?;
        Ok(())
    }

    /// Merges `from` into `into`: its problems and children move over (same-named children are merged too), then
    /// `from` is removed. `from` must be the teacher's own node; both in the same branch.
    pub fn merge_topics(&mut self, from: i32, into: i32) -> Result<()> {
        let tx = self.conn.transaction()?;
        let src = get_node(&tx, from)?;
        let dst = get_node(&tx, into).map_err(|_| StoreError::invalid("into"))?;
        if src.kind() != TopicKind::Custom {
            return Err(StoreError::invalid("from"));
        }
        if src.temakor_fo != dst.temakor_fo {
            return Err(StoreError::invalid("into"));
        }
        let branch = src.branch()?;
        let nodes = branch_nodes(&tx, branch)?;
        let src_tree = subtree(&nodes, from);
        if src_tree.contains(&into) {
            return Err(StoreError::invalid("into"));
        }
        let affected = problems_in(&tx, &src_tree)?;
        let snap = snapshot(&tx, TopicChangeKind::Merge, branch, &affected)?;
        merge_rec(&tx, from, into)?;
        for p in &affected {
            sync_temakor_al(&tx, *p)?;
        }
        // Depth may now exceed the limit only if `into` is deep; that is refused up front instead of half-merging.
        let after = branch_nodes(&tx, branch)?;
        let by_id: HashMap<i32, &NodeRow> = after.iter().map(|n| (n.id, n)).collect();
        if after.iter().any(|n| depth_of(&by_id, n.id) > MAX_DEPTH) {
            return Err(StoreError::invalid("into"));
        }
        journal(&tx, &snap)?;
        tx.commit()?;
        Ok(())
    }

    /// Deletes a node and its subtree. When problems sit anywhere in it they move to `move_problems_to` (required
    /// then, outside the subtree, same branch). Roots and subtrees containing NAT anchors cannot be deleted.
    pub fn delete_topic(&mut self, id: i32, move_problems_to: Option<i32>) -> Result<()> {
        let tx = self.conn.transaction()?;
        let node = get_node(&tx, id)?;
        let branch = node.branch()?;
        let nodes = branch_nodes(&tx, branch)?;
        let tree = subtree(&nodes, id);
        if node.parent_id.is_none()
            || nodes
                .iter()
                .any(|n| tree.contains(&n.id) && n.kind() != TopicKind::Custom)
        {
            return Err(StoreError::invalid("id"));
        }
        let affected = problems_in(&tx, &tree)?;
        let target = match (affected.is_empty(), move_problems_to) {
            (true, _) => None,
            (false, None) => return Err(StoreError::invalid("move_problems_to")),
            (false, Some(t)) => {
                if tree.contains(&t) || !nodes.iter().any(|n| n.id == t) {
                    return Err(StoreError::invalid("move_problems_to"));
                }
                Some(t)
            }
        };
        let snap = snapshot(&tx, TopicChangeKind::Delete, branch, &affected)?;
        for p in &affected {
            let links = links_of(&tx, *p)?;
            let new: Vec<i32> = links
                .iter()
                .map(|l| {
                    if tree.contains(l) {
                        target.unwrap_or(*l)
                    } else {
                        *l
                    }
                })
                .collect();
            write_links(&tx, *p, &new)?;
        }
        tx.execute("DELETE FROM topic_nodes WHERE id = ?1", [id])?;
        for p in &affected {
            sync_temakor_al(&tx, *p)?;
        }
        let rest: Vec<i32> = node
            .parent_id
            .map(|par| {
                children_of(&nodes, par)
                    .map(|c| c.id)
                    .filter(|c| *c != id)
                    .collect()
            })
            .unwrap_or_default();
        resequence(&tx, &rest)?;
        journal(&tx, &snap)?;
        tx.commit()?;
        Ok(())
    }

    /// Reverts the latest tree edit. `None` when there is nothing to undo.
    pub fn undo_topic_change(&mut self) -> Result<Option<TopicChangeKind>> {
        let tx = self.conn.transaction()?;
        let entry: Option<(i64, String)> = tx
            .query_row(
                "SELECT id, action_json FROM topic_undo ORDER BY id DESC LIMIT 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let Some((entry_id, json)) = entry else {
            return Ok(None);
        };
        let snap: Snapshot =
            serde_json::from_str(&json).map_err(|e| StoreError::Corrupt { what: e.to_string() })?;
        tx.execute("DELETE FROM topic_undo WHERE id = ?1", [entry_id])?;
        // 1. Nodes the edit created: problems linked to them since then go to the parent.
        for id in &snap.created {
            let Ok(node) = get_node(&tx, *id) else { continue };
            if let Some(parent) = node.parent_id {
                let tree = subtree_ids(&tx, *id)?;
                for p in problems_in(&tx, &tree)? {
                    let links: Vec<i32> = links_of(&tx, p)?
                        .into_iter()
                        .map(|l| if tree.contains(&l) { parent } else { l })
                        .collect();
                    write_links(&tx, p, &links)?;
                    sync_temakor_al(&tx, p)?;
                }
            }
            tx.execute("DELETE FROM topic_nodes WHERE id = ?1", [id])?;
        }
        // 2. Restore every node of the branch as it was (re-inserting deleted ones, parents first). Names are
        //    parked first so a swap of sibling names cannot trip the uniqueness index.
        let restored: HashSet<i32> = snap.nodes.iter().map(|n| n.id).collect();
        for n in &snap.nodes {
            tx.execute(
                "UPDATE topic_nodes SET name = '\u{1}' || id WHERE id = ?1",
                [n.id],
            )?;
        }
        let mut pending: Vec<&NodeRow> = snap.nodes.iter().collect();
        let mut present: HashSet<i32> = HashSet::new();
        while !pending.is_empty() {
            let before = pending.len();
            pending.retain(|n| {
                let ready = n.parent_id.is_none_or(|p| present.contains(&p) || !restored.contains(&p));
                if ready {
                    let res = tx.execute(
                        "INSERT INTO topic_nodes (id, parent_id, name, temakor_fo, grade_hint, sort, nat_anchor)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                         ON CONFLICT(id) DO UPDATE SET parent_id = excluded.parent_id, name = excluded.name,
                             grade_hint = excluded.grade_hint, sort = excluded.sort, nat_anchor = excluded.nat_anchor",
                        params![n.id, n.parent_id, n.name, n.temakor_fo, n.grade_hint, n.sort, n.nat_anchor],
                    );
                    if res.is_ok() {
                        present.insert(n.id);
                    }
                    false
                } else {
                    true
                }
            });
            if pending.len() == before {
                break;
            }
        }
        // 3. Problems' links and subtopic names.
        for p in &snap.problems {
            let exists: bool = tx
                .query_row("SELECT 1 FROM problems WHERE id = ?1", [p.id], |_| Ok(true))
                .optional()?
                .unwrap_or(false);
            if !exists {
                continue;
            }
            let links: Vec<i32> = p
                .links
                .iter()
                .copied()
                .filter(|l| get_node(&tx, *l).is_ok())
                .collect();
            write_links(&tx, p.id, &links)?;
            tx.execute(
                "UPDATE problems SET temakor_al = ?2 WHERE id = ?1 AND temakor_al IS NOT ?2",
                params![p.id, p.temakor_al],
            )?;
        }
        tx.commit()?;
        Ok(Some(snap.kind))
    }

    /// Whether there is a tree edit to undo.
    pub fn can_undo_topic_change(&self) -> Result<bool> {
        Ok(self
            .conn
            .query_row("SELECT 1 FROM topic_undo LIMIT 1", [], |_| Ok(true))
            .optional()?
            .unwrap_or(false))
    }

    fn topic_node(&self, id: i32) -> Result<TopicNode> {
        let n = get_node(&self.conn, id)?;
        let tree = subtree_ids(&self.conn, id)?;
        let total = problems_in(&self.conn, &tree)?.len() as u32;
        let direct: u32 = self.conn.query_row(
            "SELECT count(*) FROM problem_topics WHERE topic_id = ?1",
            [id],
            |r| r.get(0),
        )?;
        Ok(TopicNode {
            id: n.id,
            parent_id: n.parent_id,
            name: n.name.clone(),
            temakor_fo: n.branch()?,
            grade_hint: n.grade_hint,
            sort: n.sort,
            kind: n.kind(),
            direct_count: direct,
            total_count: total,
        })
    }
}

fn merge_rec(conn: &Connection, from: i32, into: i32) -> Result<()> {
    // Links: problems on `from` move to `into` (keeping their position).
    for p in problems_in(conn, &[from])? {
        let links: Vec<i32> = links_of(conn, p)?
            .into_iter()
            .map(|l| if l == from { into } else { l })
            .collect();
        write_links(conn, p, &links)?;
    }
    let mut stmt = conn.prepare(&format!(
        "SELECT {NODE_COLS} FROM topic_nodes WHERE parent_id = ?1 ORDER BY sort, id"
    ))?;
    let src_children = stmt
        .query_map([from], node_from_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let dst_children = stmt
        .query_map([into], node_from_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut next = dst_children.iter().map(|c| c.sort + 1).max().unwrap_or(0);
    for c in src_children {
        let same = dst_children.iter().find(|d| {
            normalize_name(&d.name) == normalize_name(&c.name)
                || d.name.to_lowercase() == c.name.to_lowercase()
        });
        match same {
            Some(d) => merge_rec(conn, c.id, d.id)?,
            None => {
                conn.execute(
                    "UPDATE topic_nodes SET parent_id = ?2, sort = ?3 WHERE id = ?1",
                    params![c.id, into, next],
                )?;
                next += 1;
            }
        }
    }
    conn.execute("DELETE FROM topic_nodes WHERE id = ?1", [from])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_headings() {
        assert_eq!(normalize_name("II. Mértani sorozatok:"), "mertani sorozatok");
        assert_eq!(normalize_name("3. Logikai szita"), "logikai szita");
        assert_eq!(normalize_name("  Venn-ábrák "), "venn abrak");
        assert_eq!(normalize_name("1"), "1");
    }

    #[test]
    fn similarity_prefers_stem_matches() {
        assert!(similarity("Mértani sorozat", "Mértani sorozatok") > 0.99);
        assert!(similarity("Háromszög", "Háromszögek") > 0.99);
        assert!(similarity("Pitagorasz tétel", "Pitagorasz-tétel") > 0.99);
        assert!(similarity("Kombináció", "Térgeometria") < SIMILAR_MIN);
    }
}
