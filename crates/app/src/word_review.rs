//! AI review of Word imports (ADR-029): staged problems → the review model of [`hm_ai::import_review`], the
//! deterministic application of a validated edit plan to the Tiptap documents, and the Hungarian notes.
//!
//! Safety net: after the structural edits (figure moves, splits, merges, sub-part relisting) the multiset of
//! non-whitespace characters of the whole import's plain text and the multiset of figure references must be
//! unchanged; otherwise the coded result is kept. The only text change is a plain-text math span turned into a
//! formula by `hm_math_core::from_plain_text` (deterministic; the model only points at the span).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use hm_ai::Router;
use hm_ai::import_review::{self as ir, EditPlan, ReviewFigure, ReviewProblem};
use hm_math_core::doc::{from_markdown_math, plain_text, to_markdown_math};
use hm_store::model::Figure;
use serde_json::{Value, json};

use crate::AppService;
use crate::CommandError;
use crate::contracts::{FigureHint, StagedProblem, WordImportResult, WordReview, WordReviewStatus};

#[cfg(test)]
#[path = "word_review_tests.rs"]
mod tests;

/// The `cmd_import` hook: runs the review unless the caller opted out (`ai_review: false`).
pub(crate) async fn reviewed(
    svc: &AppService,
    mut result: WordImportResult,
    enabled: bool,
) -> WordImportResult {
    if enabled && let Ok(router) = svc.router() {
        review(&router, &svc.assets_dir, &mut result).await;
    }
    result
}

// ------------------------------------------------------------------ document helpers

fn blocks(doc: &Value) -> &[Value] {
    doc.get("content")
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

fn node_type(v: &Value) -> &str {
    v.get("type").and_then(Value::as_str).unwrap_or_default()
}

/// Figure ids referenced anywhere under `v`, in document order.
fn figure_refs(v: &Value, out: &mut Vec<String>) {
    if matches!(node_type(v), "figure" | "figureRowItem")
        && let Some(r) = v.pointer("/attrs/ref").and_then(Value::as_str)
    {
        out.push(r.to_string());
    }
    if let Some(Value::Array(c)) = v.get("content") {
        for x in c {
            figure_refs(x, out);
        }
    }
}

fn refs_of(v: &Value) -> Vec<String> {
    let mut out = Vec::new();
    figure_refs(v, &mut out);
    out
}

fn texts(v: &Value, out: &mut String) {
    if let Some(t) = v.get("text").and_then(Value::as_str) {
        out.push_str(t);
        out.push(' ');
    }
    if let Some(Value::Array(c)) = v.get("content") {
        for x in c {
            texts(x, out);
        }
    }
}

fn doc_of(content: Vec<Value>) -> Value {
    json!({"type": "doc", "content": content})
}

fn descriptor(fig: Option<&Figure>, caption: &str, assets_dir: &Path) -> String {
    let mut d = match fig {
        Some(Figure::Asset {
            path, mime, alt_hu, ..
        }) => {
            let kind = mime.rsplit('/').next().unwrap_or("kép");
            let mut d = format!("kép ({kind}");
            if let Ok((w, h)) = image::image_dimensions(assets_dir.join(path)) {
                d.push_str(&format!(", {w}×{h} px"));
            }
            d.push(')');
            if let Some(alt) = alt_hu.as_deref().filter(|a| !a.trim().is_empty()) {
                d.push_str(&format!(", leírás: {alt:?}"));
            }
            d
        }
        Some(Figure::Parametric { spec, .. }) => {
            let kind = serde_json::to_value(spec)
                .ok()
                .and_then(|v| v.get("kind").and_then(Value::as_str).map(str::to_string))
                .unwrap_or_default();
            format!("already a native figure ({kind})")
        }
        None => "kép".to_string(),
    };
    if !caption.trim().is_empty() {
        d.push_str(&format!(", felirat: {:?}", caption.trim()));
    }
    d
}

/// A staged problem as the review model sees it.
fn to_review(p: &StagedProblem, assets_dir: &Path) -> ReviewProblem {
    let mut out = ReviewProblem {
        label: p.label.clone(),
        ..ReviewProblem::default()
    };
    for (k, b) in blocks(&p.content_doc).iter().enumerate() {
        let refs = refs_of(b);
        let md = if matches!(node_type(b), "figure" | "figureRow") {
            format!("[FIGURE {}]", refs.join(", "))
        } else {
            to_markdown_math(&doc_of(vec![b.clone()]))
        };
        out.blocks.push(md);
        let mut caption = String::new();
        if node_type(b) == "figure" {
            texts(b, &mut caption);
        }
        for id in refs {
            let fig = p.diagrams.iter().find(|f| f.id() == id);
            out.figures.push(ReviewFigure {
                descriptor: descriptor(fig, &caption, assets_dir),
                id,
                block: k,
            });
        }
    }
    out
}

/// Multisets of the non-whitespace plain-text characters and of the figure references of `problems`.
type Fingerprint = (BTreeMap<char, usize>, BTreeMap<String, usize>);

fn fingerprint<'a>(docs: impl Iterator<Item = &'a Value>) -> Fingerprint {
    let mut chars = BTreeMap::new();
    let mut refs = BTreeMap::new();
    for d in docs {
        for c in plain_text(d).chars().filter(|c| !c.is_whitespace()) {
            *chars.entry(c).or_insert(0) += 1;
        }
        for r in refs_of(d) {
            *refs.entry(r).or_insert(0) += 1;
        }
    }
    (chars, refs)
}

fn docs_of(problems: &[StagedProblem]) -> impl Iterator<Item = &Value> {
    problems
        .iter()
        .flat_map(|p| std::iter::once(&p.content_doc).chain(p.solution_doc.as_ref()))
}

// ------------------------------------------------------------------ math spans

fn looks_like_math(span: &str) -> bool {
    span.chars()
        .any(|c| matches!(c, '^' | '_' | '=' | '²' | '³' | '√' | '≤' | '≥' | '≠' | '<' | '>'))
        && span.chars().any(|c| c.is_alphanumeric())
}

/// Replaces the first verbatim occurrence of `span` inside one text node under `node` by a formula.
fn replace_span(node: &mut Value, span: &str, latex: &str) -> bool {
    let Some(Value::Array(content)) = node.get_mut("content") else {
        return false;
    };
    for k in 0..content.len() {
        let hit = node_type(&content[k]) == "text"
            && content[k]
                .get("text")
                .and_then(Value::as_str)
                .is_some_and(|t| t.contains(span));
        if hit {
            let text = content[k]
                .get("text")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            let Some(pos) = text.find(span) else {
                return false;
            };
            let marks = content[k].get("marks").cloned();
            let piece = |t: &str| {
                let mut v = json!({"type": "text", "text": t});
                if let Some(m) = &marks {
                    v["marks"] = m.clone();
                }
                v
            };
            let mut new_nodes = Vec::new();
            if pos > 0 {
                new_nodes.push(piece(&text[..pos]));
            }
            new_nodes.push(json!({"type": "mathInline", "attrs": {"latex": latex}}));
            let rest = &text[pos + span.len()..];
            if !rest.is_empty() {
                new_nodes.push(piece(rest));
            }
            content.splice(k..=k, new_nodes);
            return true;
        }
        if replace_span(&mut content[k], span, latex) {
            return true;
        }
    }
    false
}

fn apply_math_span(p: &mut StagedProblem, block: usize, span: &str) -> bool {
    let span = span.trim();
    if !looks_like_math(span) {
        return false;
    }
    let latex = hm_math_core::from_plain_text(span);
    if latex.trim().is_empty() {
        return false;
    }
    let Some(b) = p
        .content_doc
        .get_mut("content")
        .and_then(Value::as_array_mut)
        .and_then(|c| c.get_mut(block))
    else {
        return false;
    };
    replace_span(b, span, &latex)
}

// ------------------------------------------------------------------ structure

#[derive(Debug, Default)]
struct Changes {
    /// (pieces, resulting problems) per merge.
    merged_pieces: usize,
    merges: usize,
    splits: usize,
    attached: usize,
    relisted: usize,
    dropped_empty: usize,
}

fn content_mut(p: &mut StagedProblem) -> Option<&mut Vec<Value>> {
    p.content_doc.get_mut("content").and_then(Value::as_array_mut)
}

fn take_figures(p: &mut StagedProblem, ids: &[String]) -> Vec<Figure> {
    let (moved, kept): (Vec<Figure>, Vec<Figure>) = std::mem::take(&mut p.diagrams)
        .into_iter()
        .partition(|f| ids.iter().any(|i| i == f.id()));
    p.diagrams = kept;
    moved
}

/// Moves the top-level block holding figure `id` to problem `to`; `false` when the figure was not found.
fn attach(problems: &mut [StagedProblem], id: &str, to: usize) -> bool {
    let Some((from, k)) = problems.iter().enumerate().find_map(|(i, p)| {
        blocks(&p.content_doc)
            .iter()
            .position(|b| refs_of(b).iter().any(|r| r == id))
            .map(|k| (i, k))
    }) else {
        return false;
    };
    if from == to || to >= problems.len() {
        return false;
    }
    let Some(block) = content_mut(&mut problems[from]).map(|c| c.remove(k)) else {
        return false;
    };
    let figs = take_figures(&mut problems[from], &refs_of(&block));
    let target = &mut problems[to];
    let Some(c) = content_mut(target) else {
        return false;
    };
    if to < from {
        c.push(block);
    } else {
        c.insert(0, block);
    }
    target.diagrams.extend(figs);
    true
}

fn merge(group: Vec<StagedProblem>) -> StagedProblem {
    let mut it = group.into_iter();
    let Some(mut out) = it.next() else {
        return empty_problem();
    };
    for p in it {
        if out.label.trim().is_empty() {
            out.label = p.label;
        }
        if let Some(c) = content_mut(&mut out) {
            c.extend(blocks(&p.content_doc).iter().cloned());
        }
        out.solution_doc = match (out.solution_doc.take(), p.solution_doc) {
            (Some(a), Some(b)) => Some(doc_of(blocks(&a).iter().chain(blocks(&b)).cloned().collect())),
            (a, b) => a.or(b),
        };
        for f in p.diagrams {
            if !out.diagrams.iter().any(|g| g.id() == f.id()) {
                out.diagrams.push(f);
            }
        }
        out.points = match (out.points, p.points) {
            (Some(a), Some(b)) => Some(a + b),
            (a, b) => a.or(b),
        };
        for w in p.warnings_hu {
            if !out.warnings_hu.contains(&w) {
                out.warnings_hu.push(w);
            }
        }
        out.exam_ref = out.exam_ref.or(p.exam_ref);
        if out.topic_path.is_empty() {
            out.topic_path = p.topic_path;
        }
        out.grade_hint = out.grade_hint.or(p.grade_hint);
        out.review_hu.extend(p.review_hu);
        out.figure_hints.extend(p.figure_hints);
    }
    out
}

fn empty_problem() -> StagedProblem {
    StagedProblem {
        label: String::new(),
        content_doc: doc_of(Vec::new()),
        solution_doc: None,
        diagrams: Vec::new(),
        points: None,
        warnings_hu: Vec::new(),
        exam_ref: None,
        topic_path: Vec::new(),
        grade_hint: None,
        review_hu: Vec::new(),
        figure_hints: Vec::new(),
    }
}

fn split(mut p: StagedProblem, at: usize) -> (StagedProblem, StagedProblem) {
    let tail: Vec<Value> = content_mut(&mut p)
        .map(|c| c.split_off(at.min(c.len())))
        .unwrap_or_default();
    let tail_doc = doc_of(tail);
    let figs = take_figures(&mut p, &refs_of(&tail_doc));
    let label = blocks(&tail_doc)
        .first()
        .map(|b| to_markdown_math(&doc_of(vec![b.clone()])))
        .and_then(|md| ir::leading_label(&md))
        .unwrap_or_default();
    let second = StagedProblem {
        label,
        content_doc: tail_doc,
        diagrams: figs,
        topic_path: p.topic_path.clone(),
        grade_hint: p.grade_hint,
        ..empty_problem()
    };
    (p, second)
}

/// Turns `a) … b) …` paragraphs into a sub-part list through a Markdown-math round trip, only when that keeps every
/// character and figure.
fn relist(p: &mut StagedProblem) -> bool {
    let has_labels = blocks(&p.content_doc)
        .iter()
        .filter(|b| match node_type(b) {
            "paragraph" => ir::subpart_label(&to_markdown_math(&doc_of(vec![(*b).clone()]))).is_some(),
            "orderedList" => b.pointer("/attrs/type").and_then(Value::as_str) == Some("a"),
            _ => false,
        })
        .count()
        >= 2;
    if !has_labels {
        return false;
    }
    // Consecutive sub-part blocks are joined by single line breaks so that they form one list.
    let mut md = String::new();
    let mut prev_sub = false;
    for b in blocks(&p.content_doc) {
        let piece = to_markdown_math(&doc_of(vec![b.clone()]));
        let sub = ir::subpart_label(&piece).is_some();
        if !md.is_empty() {
            md.push_str(if sub && prev_sub { "\n" } else { "\n\n" });
        }
        md.push_str(&piece);
        prev_sub = sub;
    }
    let new = from_markdown_math(&md).doc;
    if blocks(&new).len() >= blocks(&p.content_doc).len()
        || fingerprint(std::iter::once(&new)) != fingerprint(std::iter::once(&p.content_doc))
        || format_fingerprint(&new) != format_fingerprint(&p.content_doc)
    {
        return false;
    }
    p.content_doc = new;
    true
}

/// Every text mark (bold, underline, …) and every attribute of non-list nodes (figure width/align, figure-row gap,
/// formulas, tables), as a sorted list: the Markdown round trip of [`relist`] must not change any of them.
fn format_fingerprint(doc: &Value) -> Vec<String> {
    fn walk(v: &Value, out: &mut Vec<String>) {
        let ty = node_type(v);
        if !matches!(
            ty,
            "doc" | "paragraph" | "orderedList" | "bulletList" | "listItem"
        ) && let Some(attrs) = v.get("attrs")
        {
            out.push(format!("{ty}{attrs}"));
        }
        if let Some(marks) = v.get("marks").and_then(Value::as_array) {
            let text_len = v
                .get("text")
                .and_then(Value::as_str)
                .map_or(0, |t| t.chars().count());
            for m in marks {
                out.push(format!(
                    "mark{}{}x{text_len}",
                    node_type(m),
                    m.get("attrs").unwrap_or(&Value::Null)
                ));
            }
        }
        if let Some(children) = v.get("content").and_then(Value::as_array) {
            for c in children {
                walk(c, out);
            }
        }
    }
    let mut out = Vec::new();
    walk(doc, &mut out);
    out.sort();
    out
}

/// Applies the structural part of a (validated) plan. Returns the new problems and, per original index, its new
/// index; `None` when the result would lose or add text.
fn apply_structure(
    mut problems: Vec<StagedProblem>,
    plan: &EditPlan,
    changes: &mut Changes,
) -> Option<(Vec<StagedProblem>, Vec<Option<usize>>)> {
    let before = fingerprint(docs_of(&problems));
    let was_empty: Vec<bool> = problems
        .iter()
        .map(|p| blocks(&p.content_doc).is_empty())
        .collect();
    for a in &plan.attach_figures {
        if !attach(&mut problems, &a.figure, a.to_problem) {
            return None;
        }
        changes.attached += 1;
    }
    let merges: BTreeMap<usize, usize> = plan.merges.iter().map(|m| (m.first, m.last)).collect();
    let splits: BTreeMap<usize, usize> = plan.splits.iter().map(|s| (s.problem, s.at_block)).collect();
    let subparts: BTreeSet<usize> = plan.subparts.iter().copied().collect();
    let n = problems.len();
    let mut map: Vec<Option<usize>> = vec![None; n];
    let mut out: Vec<StagedProblem> = Vec::with_capacity(n);
    let mut relist_at: BTreeSet<usize> = BTreeSet::new();
    let mut slots: Vec<Option<StagedProblem>> = problems.into_iter().map(Some).collect();
    let mut i = 0;
    while i < n {
        if let Some(&last) = merges.get(&i) {
            let group: Vec<StagedProblem> = (i..=last.min(n - 1)).filter_map(|j| slots[j].take()).collect();
            changes.merges += 1;
            changes.merged_pieces += group.len();
            let mut m = merge(group);
            m.review_hu.push(format!(
                "Ezt a feladatot {} szétszakadt részből vontuk össze.",
                last.min(n - 1) - i + 1
            ));
            for slot in map.iter_mut().take(last.min(n - 1) + 1).skip(i) {
                *slot = Some(out.len());
            }
            relist_at.insert(out.len());
            out.push(m);
            i = last + 1;
            continue;
        }
        let Some(p) = slots[i].take() else {
            i += 1;
            continue;
        };
        map[i] = Some(out.len());
        if subparts.contains(&i) {
            relist_at.insert(out.len());
        }
        if let Some(&at) = splits.get(&i) {
            let (mut a, mut b) = split(p, at);
            a.review_hu
                .push("A feladat végéről leválasztottunk egy külön feladatot.".to_string());
            b.review_hu.push(
                "Ezt a feladatot az előzőből választottuk le, mert két feladat volt egyben.".to_string(),
            );
            changes.splits += 1;
            out.push(a);
            out.push(b);
        } else {
            out.push(p);
        }
        i += 1;
    }
    for &k in &relist_at {
        if let Some(p) = out.get_mut(k)
            && relist(p)
        {
            p.review_hu
                .push("A részfeladatokat (a), b), …) listába rendeztük.".to_string());
            changes.relisted += 1;
        }
    }
    if fingerprint(docs_of(&out)) != before {
        return None;
    }
    // A problem emptied by a figure move carries nothing any more (problems that were empty already stay).
    let mut origin: Vec<usize> = vec![0; out.len()];
    for (i, m) in map.iter().enumerate() {
        if let Some(k) = m
            && let Some(o) = origin.get_mut(*k)
        {
            *o = i;
        }
    }
    let keep: Vec<bool> = out
        .iter()
        .zip(&origin)
        .map(|(p, &o)| {
            !blocks(&p.content_doc).is_empty()
                || p.solution_doc.is_some()
                || was_empty.get(o).copied().unwrap_or(true)
        })
        .collect();
    let mut renumber: Vec<Option<usize>> = Vec::with_capacity(out.len());
    let mut next = 0;
    for &k in &keep {
        renumber.push(k.then_some(next));
        next += usize::from(k);
    }
    changes.dropped_empty = keep.iter().filter(|k| !**k).count();
    let out: Vec<StagedProblem> = out
        .into_iter()
        .zip(&keep)
        .filter_map(|(p, k)| k.then_some(p))
        .collect();
    let map = map
        .into_iter()
        .map(|m| m.and_then(|k| renumber.get(k).copied().flatten()))
        .collect();
    Some((out, map))
}

// ------------------------------------------------------------------ notes

fn kind_hu(kind: &str) -> &'static str {
    match kind {
        "coordinate" => "koordináta-rendszer",
        "triangle" => "háromszög",
        "shape" => "négyszög vagy test",
        "venn" => "halmazábra",
        "number_line" => "számegyenes",
        "chart" => "statisztikai diagram",
        "graph" => "gráf",
        "geometry" => "síkgeometriai szerkesztés",
        "tree" => "valószínűségi fa",
        _ => "ábra",
    }
}

fn label_or_place(problems: &[StagedProblem], k: usize) -> String {
    match problems.get(k).map(|p| p.label.trim()) {
        Some(l) if !l.is_empty() => format!("a(z) {l}"),
        _ => format!("a(z) {}. helyen álló", k + 1),
    }
}

/// Amber warnings on the later problem of each duplicate pair (original indices, mapped through `map`).
fn flag_duplicates(
    problems: &mut [StagedProblem],
    map: &[Option<usize>],
    pairs: &BTreeSet<(usize, usize)>,
    notes: &mut Vec<String>,
) {
    let mut flagged = BTreeSet::new();
    for &(a, b) in pairs {
        let (Some(Some(na)), Some(Some(nb))) = (map.get(a), map.get(b)) else {
            continue;
        };
        let (na, nb) = ((*na).min(*nb), (*na).max(*nb));
        if na == nb || !flagged.insert((na, nb)) {
            continue;
        }
        let other = label_or_place(problems, na);
        if let Some(p) = problems.get_mut(nb) {
            p.warnings_hu.push(format!(
                "Nagyon hasonlít {other} feladatra – lehet, hogy kétszer szerepel a fájlban."
            ));
        }
    }
    if !flagged.is_empty() {
        notes.push(format!(
            "{} feladatpár nagyon hasonló, lehet, hogy ismétlődés. A feladatoknál jelöltük.",
            flagged.len()
        ));
    }
}

fn change_notes(c: &Changes, math: usize, notes: &mut Vec<String>) {
    if c.merges > 0 {
        notes.push(format!(
            "A mesterséges intelligencia összevont {} szétszakadt részt {} feladattá.",
            c.merged_pieces, c.merges
        ));
    }
    if c.splits > 0 {
        notes.push(format!(
            "A mesterséges intelligencia {} helyen kettévágott egy feladatot, mert két feladat volt egyben.",
            c.splits
        ));
    }
    if c.attached > 0 {
        notes.push(format!(
            "{} ábrát áttettünk ahhoz a feladathoz, amelyikhez tartozik.",
            c.attached
        ));
    }
    if c.relisted > 0 {
        notes.push(format!(
            "{} feladat részfeladatait listába rendeztük.",
            c.relisted
        ));
    }
    if c.dropped_empty > 0 {
        notes.push(format!(
            "{} üresen maradt feladatot elhagytunk (a tartalmuk átkerült máshová).",
            c.dropped_empty
        ));
    }
    if math > 0 {
        notes.push(format!(
            "{math} helyen sima szövegként írt képletet alakítottunk át képletté."
        ));
    }
}

// ------------------------------------------------------------------ the pass

/// Reviews `result` in place (ADR-029). Never fails: every problem ends in `result.review` and the notes.
pub(crate) async fn review(router: &Router, assets_dir: &Path, result: &mut WordImportResult) {
    let models: Vec<ReviewProblem> = result.problems.iter().map(|p| to_review(p, assets_dir)).collect();
    let triage = ir::triage(&models);
    let mut review = WordReview {
        status: WordReviewStatus::Clean,
        ai_calls: 0,
        notes_hu: Vec::new(),
        error: None,
    };
    if triage.is_clean() {
        result.review = Some(review);
        return;
    }
    let identity: Vec<Option<usize>> = (0..result.problems.len()).map(Some).collect();
    let mut dup_pairs: BTreeSet<(usize, usize)> = triage.sure_duplicates().map(|d| (d.a, d.b)).collect();

    if !ir::is_available(router) {
        review.status = WordReviewStatus::SkippedNoAi;
        review.notes_hu.push(
            "Néhány feladat felosztása gyanús, de a mesterséges intelligencia nincs beállítva, ezért nem \
             ellenőriztük. Mentés előtt érdemes átnézni a feladatokat."
                .to_string(),
        );
        flag_duplicates(&mut result.problems, &identity, &dup_pairs, &mut review.notes_hu);
        result.review = Some(review);
        return;
    }

    let (batches, dropped) = ir::batches(&models, &triage);
    let mut plan = EditPlan::default();
    let mut rejected = 0;
    for batch in &batches {
        review.ai_calls += 1;
        match ir::review_batch(router, &models, batch, &triage).await {
            Ok(c) => match ir::validate_plan(&c.value, &models, batch) {
                Ok(()) => plan.extend(c.value),
                Err(_) => rejected += 1,
            },
            Err(e) => {
                review.error = Some(CommandError::from(e));
                break;
            }
        }
    }
    if review.error.is_some() {
        review.status = WordReviewStatus::Failed;
        review.notes_hu.push(
            "Az automatikus ellenőrzés most nem futott le, ezért a feladatokat a fájl szerkezete szerint hagytuk."
                .to_string(),
        );
        flag_duplicates(&mut result.problems, &identity, &dup_pairs, &mut review.notes_hu);
        result.review = Some(review);
        return;
    }

    let originals = result.problems.clone();
    let mut problems = std::mem::take(&mut result.problems);
    let mut math = 0;
    for m in &plan.math_spans {
        if let Some(p) = problems.get_mut(m.problem)
            && apply_math_span(p, m.block, &m.text)
        {
            math += 1;
        }
    }
    let mut changes = Changes::default();
    let (mut problems, map) = match apply_structure(problems, &plan, &mut changes) {
        Some(ok) => ok,
        None => {
            rejected += 1;
            changes = Changes::default();
            math = 0;
            plan = EditPlan {
                duplicates: plan.duplicates,
                figures: plan.figures,
                ..EditPlan::default()
            };
            (originals, identity)
        }
    };
    let changed = changes.merges + changes.splits + changes.attached + changes.relisted + math > 0;
    review.status = if rejected > 0 && !changed {
        WordReviewStatus::Rejected
    } else {
        WordReviewStatus::Reviewed
    };
    if rejected > 0 {
        review.notes_hu.push(
            "A mesterséges intelligencia javaslatának egy része nem volt biztonságosan alkalmazható (szöveg \
             veszett volna el), ezért ott a fájl szerinti felosztás maradt."
                .to_string(),
        );
    }
    change_notes(&changes, math, &mut review.notes_hu);

    // Figure classification: advisory metadata only.
    let mut hinted = 0;
    for f in &plan.figures {
        let Some(kind) = f.native_kind() else {
            continue;
        };
        if let Some(p) = problems
            .iter_mut()
            .find(|p| refs_of(&p.content_doc).contains(&f.figure))
            && !p.figure_hints.iter().any(|h| h.figure_id == f.figure)
        {
            p.figure_hints.push(FigureHint {
                figure_id: f.figure.clone(),
                native_kind: kind.to_string(),
            });
            p.review_hu.push(format!(
                "Az egyik kép valószínűleg megrajzolható a programmal is ({}); egyelőre képként maradt.",
                kind_hu(kind)
            ));
            hinted += 1;
        }
    }
    if hinted > 0 {
        review.notes_hu.push(format!(
            "{hinted} képet a program valószínűleg maga is meg tudna rajzolni; ezek egyelőre képként maradtak."
        ));
    }

    dup_pairs.extend(plan.duplicates.iter().map(|d| (d.a.min(d.b), d.a.max(d.b))));
    flag_duplicates(&mut problems, &map, &dup_pairs, &mut review.notes_hu);
    if dropped > 0 {
        review.notes_hu.push(
            "A fájlban nagyon sok a gyanús rész; csak az elejét ellenőriztük, a többit érdemes kézzel átnézni."
                .to_string(),
        );
    }
    if review.notes_hu.is_empty() {
        review.notes_hu.push(
            "A mesterséges intelligencia átnézte a gyanús részeket, és nem talált javítanivalót.".to_string(),
        );
    }
    result.problems = problems;
    result.review = Some(review);
}
