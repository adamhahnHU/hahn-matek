//! AI review pass for Word imports (ADR-029).
//!
//! The coded Word parser (ADR-012) stays the primary reader. This module decides, deterministically, whether its
//! output looks broken ([`triage`]: suspicion signals + near-duplicate shingles), cuts the suspicious windows into a
//! few size-capped batches ([`batches`]) and asks the Fast tier for a constrained **edit plan** ([`review_batch`]):
//! merges, splits, figure moves, sub-part relisting, duplicate pairs, figure classification and plain-text math
//! spans — indices only, never rewritten text. [`validate_plan`] checks every index against what was sent; the
//! caller (`hm-app`) applies the plan and verifies that no character was lost.
//!
//! A clean import makes no call at all. Figures travel as `[FIGURE id]` placeholders with a short descriptor, never
//! as image bytes.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::exam_import::{Called, arr, call, int, obj, s};
use crate::{AiError, AiRequest, Router, Task, Thinking, Tier};

/// Upper bound of one request's payload (problem text + figure list), in characters.
pub const MAX_BATCH_CHARS: usize = 12_000;
/// Each block is cut to this many characters in the payload (the plan is index-based, so this loses nothing).
pub const MAX_BLOCK_CHARS: usize = 500;
/// At most this many review calls per file.
pub const MAX_CALLS: usize = 3;
/// A merge joins at most this many consecutive problems.
pub const MAX_MERGE: usize = 8;
/// Similarity from which a pair is sent to the model as a possible duplicate.
pub const NEAR_DUP_REVIEW: f32 = 0.6;
/// Similarity from which a pair is flagged as a duplicate without the model.
pub const NEAR_DUP_SURE: f32 = 0.9;
/// Fewer visible characters than this (and no figure) = a fragment.
const FRAGMENT_CHARS: usize = 25;
/// Problems with less folded text than this take no part in the duplicate search.
const MIN_DUP_CHARS: usize = 40;
const SHINGLE: usize = 5;
/// Prompt id in the debug log.
pub const PROMPT_ID: &str = "import_review";

/// Figure kinds the program can draw itself (`hm_diagrams::default_spec` kinds).
pub const FIGURE_KINDS: &[&str] = &[
    "coordinate",
    "triangle",
    "shape",
    "venn",
    "number_line",
    "chart",
    "graph",
    "geometry",
    "tree",
];

// ------------------------------------------------------------------ review model

/// A figure of a staged problem, described for the model without its bytes.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ReviewFigure {
    pub id: String,
    /// Top-level block of the problem that holds the figure.
    pub block: usize,
    /// Short descriptor: kind, file type, size, alt text / caption.
    pub descriptor: String,
}

/// One problem as the coded parser staged it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ReviewProblem {
    pub label: String,
    /// Markdown-math of each top-level block; a figure block is `[FIGURE id]` (`[FIGURE a, b]` for a figure row).
    pub blocks: Vec<String>,
    pub figures: Vec<ReviewFigure>,
}

impl ReviewProblem {
    fn text_blocks(&self) -> impl Iterator<Item = (usize, &str)> {
        self.blocks
            .iter()
            .enumerate()
            .filter(|(_, b)| !is_figure_block(b))
            .map(|(i, b)| (i, b.as_str()))
    }

    /// Letters and digits of the text (math included).
    fn visible_chars(&self) -> usize {
        self.text_blocks()
            .map(|(_, b)| b.chars().filter(|c| c.is_alphanumeric()).count())
            .sum()
    }
}

fn is_figure_block(b: &str) -> bool {
    b.starts_with("[FIGURE")
}

// ------------------------------------------------------------------ triage

/// Why a problem looks broken.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Signal {
    Empty,
    FigureOnly,
    Fragment,
    Continuation,
    OrphanSubpart,
    EmbeddedLabel,
    SequenceBreak,
    PlainMath,
    NearDuplicate,
}

impl Signal {
    pub fn code(self) -> &'static str {
        match self {
            Signal::Empty => "empty",
            Signal::FigureOnly => "figure_only",
            Signal::Fragment => "fragment",
            Signal::Continuation => "continuation",
            Signal::OrphanSubpart => "orphan_subpart",
            Signal::EmbeddedLabel => "embedded_label",
            Signal::SequenceBreak => "sequence_break",
            Signal::PlainMath => "plain_math",
            Signal::NearDuplicate => "near_duplicate",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NearDuplicate {
    pub a: usize,
    pub b: usize,
    pub similarity: f32,
}

/// The deterministic verdict on a whole import.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Triage {
    /// Problem index → its signals (sorted). Absent = looks fine.
    pub signals: BTreeMap<usize, Vec<Signal>>,
    /// Pairs with similarity ≥ [`NEAR_DUP_REVIEW`], `a < b`.
    pub near_duplicates: Vec<NearDuplicate>,
}

impl Triage {
    /// Nothing suspicious: no AI call.
    pub fn is_clean(&self) -> bool {
        self.signals.is_empty()
    }

    /// Pairs similar enough to flag without the model.
    pub fn sure_duplicates(&self) -> impl Iterator<Item = &NearDuplicate> {
        self.near_duplicates
            .iter()
            .filter(|d| d.similarity >= NEAR_DUP_SURE)
    }
}

/// Strips leading Markdown emphasis / heading markers and whitespace.
fn strip_markers(s: &str) -> &str {
    s.trim_start_matches(|c: char| c == '*' || c == '_' || c == '#' || c.is_whitespace())
}

/// `b)`, `c,`, `a.)`, `zs)` at the start of `s` → the letters. Only ASCII letters (Hungarian `cs`/`zs` included).
pub fn subpart_label(s: &str) -> Option<&str> {
    let s = strip_markers(s);
    let letters = s.bytes().take_while(u8::is_ascii_lowercase).count();
    if letters == 0 || letters > 2 {
        return None;
    }
    let rest = &s[letters..];
    let rest = rest
        .strip_prefix(".)")
        .or_else(|| rest.strip_prefix(')'))
        .or_else(|| rest.strip_prefix(','))?
        .trim_start_matches('*');
    (rest.is_empty() || rest.starts_with(char::is_whitespace)).then_some(&s[..letters])
}

/// The leading number of a label (`3.`, `2. feladat`, `3/050528/7.)` → 3).
fn label_number(label: &str) -> Option<u32> {
    let s = strip_markers(label);
    let digits: String = s.chars().take_while(char::is_ascii_digit).collect();
    if digits.is_empty() || digits.len() > 4 {
        return None;
    }
    digits.parse().ok()
}

/// A problem label the parser missed at the start of a block: `4/050528/9.)`, `7/17M3/12.)`, `5. feladat`.
/// Returns the label text.
pub fn leading_label(block: &str) -> Option<String> {
    let s = strip_markers(block);
    let mut parts = s.splitn(2, char::is_whitespace);
    let head = parts.next().unwrap_or_default().trim_end_matches('*');
    let tail = parts.next().unwrap_or_default();
    let segs: Vec<&str> = head.split('/').collect();
    let coded = segs.len() == 3
        && segs[0].chars().all(|c| c.is_ascii_digit())
        && !segs[0].is_empty()
        && segs[1].len() >= 2
        && segs[1].chars().all(|c| c.is_ascii_alphanumeric())
        && segs[2].starts_with(|c: char| c.is_ascii_digit());
    if coded {
        return Some(head.to_string());
    }
    let numbered = head.len() <= 4
        && head.ends_with('.')
        && head[..head.len() - 1].chars().all(|c| c.is_ascii_digit())
        && head.len() > 1
        && strip_markers(tail).to_lowercase().starts_with("feladat");
    numbered.then(|| head.to_string())
}

/// Text with every `$…$` / `$$…$$` formula removed (unescaped dollars only).
fn strip_math(md: &str) -> String {
    let mut out = String::with_capacity(md.len());
    let mut in_math = false;
    let mut prev = ' ';
    for c in md.chars() {
        if c == '$' && prev != '\\' {
            in_math = !in_math;
            out.push(' ');
        } else if !in_math {
            out.push(c);
        }
        prev = c;
    }
    out
}

/// Typed mathematics left as plain text: `x^2`, `a_n`, `x²`, `√`, `≤`.
fn has_plain_math(md: &str) -> bool {
    let text = strip_math(md);
    let chars: Vec<char> = text.chars().collect();
    chars.iter().enumerate().any(|(i, &c)| match c {
        '²' | '³' | '√' | '≤' | '≥' | '≠' => true,
        '^' => i > 0 && (chars[i - 1].is_alphanumeric() || chars[i - 1] == ')'),
        '_' => {
            i > 0 && chars[i - 1].is_alphanumeric() && chars.get(i + 1).is_some_and(|n| n.is_alphanumeric())
        }
        _ => false,
    })
}

fn shingles(p: &ReviewProblem) -> HashSet<String> {
    let folded: Vec<char> = p
        .text_blocks()
        .flat_map(|(_, b)| hm_math_core::fold(b).chars().collect::<Vec<_>>())
        .filter(|c| c.is_alphanumeric())
        .collect();
    if folded.len() < MIN_DUP_CHARS {
        return HashSet::new();
    }
    folded.windows(SHINGLE).map(|w| w.iter().collect()).collect()
}

/// The digits of a problem's text, sorted (number multiset, cheap).
fn digits(p: &ReviewProblem) -> Vec<char> {
    let mut d: Vec<char> = p
        .text_blocks()
        .flat_map(|(_, b)| b.chars().filter(char::is_ascii_digit).collect::<Vec<_>>())
        .collect();
    d.sort_unstable();
    d
}

fn jaccard(a: &HashSet<String>, b: &HashSet<String>) -> f32 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let inter = a.intersection(b).count();
    let union = a.len() + b.len() - inter;
    if union == 0 {
        0.0
    } else {
        // Shingle counts are far below f32's exact-integer range.
        #[allow(clippy::cast_precision_loss)]
        let r = inter as f32 / union as f32;
        r
    }
}

/// The deterministic suspicion score of an import.
pub fn triage(problems: &[ReviewProblem]) -> Triage {
    let mut signals: BTreeMap<usize, BTreeSet<Signal>> = BTreeMap::new();
    let mut flag = |i: usize, s: Signal| {
        signals.entry(i).or_default().insert(s);
    };
    let mut prev_number: Option<u32> = None;
    for (i, p) in problems.iter().enumerate() {
        let visible = p.visible_chars();
        let has_figures = !p.figures.is_empty() || p.blocks.iter().any(|b| is_figure_block(b));
        if visible == 0 && !has_figures {
            flag(i, Signal::Empty);
        } else if visible < 5 && has_figures {
            flag(i, Signal::FigureOnly);
        } else if visible < FRAGMENT_CHARS && !has_figures && !p.text_blocks().any(|(_, b)| b.contains('$')) {
            // A short task with a formula (`Számítsd ki: $2^{10}$!`) is complete, not a fragment.
            flag(i, Signal::Fragment);
        }
        if let Some((_, first)) = p.text_blocks().next() {
            let t = strip_markers(first);
            let sub = subpart_label(t);
            if sub.is_some_and(|l| l != "a") {
                flag(i, Signal::OrphanSubpart);
            } else if sub.is_none() {
                let c = t.chars().next();
                if c.is_some_and(|c| c.is_lowercase() || ",;:)".contains(c)) {
                    flag(i, Signal::Continuation);
                }
            }
        }
        if subpart_label(&p.label).is_some_and(|l| l != "a") {
            flag(i, Signal::OrphanSubpart);
        }
        if p.text_blocks().skip(1).any(|(_, b)| leading_label(b).is_some())
            || p.text_blocks()
                .next()
                .is_some_and(|(k, b)| k > 0 && leading_label(b).is_some())
        {
            flag(i, Signal::EmbeddedLabel);
        }
        if p.text_blocks().any(|(_, b)| has_plain_math(b)) {
            flag(i, Signal::PlainMath);
        }
        let number = label_number(&p.label);
        if let (Some(n), Some(prev)) = (number, prev_number)
            && n != prev + 1
            && n != 1
        {
            flag(i, Signal::SequenceBreak);
        }
        if number.is_some() {
            prev_number = number;
        }
    }
    let sh: Vec<HashSet<String>> = problems.iter().map(shingles).collect();
    let nums: Vec<Vec<char>> = problems.iter().map(digits).collect();
    let mut near_duplicates = Vec::new();
    for a in 0..sh.len() {
        for b in a + 1..sh.len() {
            // A duplicate has the same numbers too; parallel practice tasks (same wording, other numbers) are not.
            if nums[a] != nums[b] {
                continue;
            }
            let similarity = jaccard(&sh[a], &sh[b]);
            if similarity >= NEAR_DUP_REVIEW {
                near_duplicates.push(NearDuplicate { a, b, similarity });
                flag(a, Signal::NearDuplicate);
                flag(b, Signal::NearDuplicate);
            }
        }
    }
    Triage {
        signals: signals
            .into_iter()
            .map(|(i, s)| (i, s.into_iter().collect()))
            .collect(),
        near_duplicates,
    }
}

// ------------------------------------------------------------------ windows and batches

/// Problem indices per call: every flagged problem with one neighbour on each side, overlapping windows merged,
/// packed into batches of at most [`MAX_BATCH_CHARS`]; at most [`MAX_CALLS`] batches. Also returns how many windows
/// did not fit.
pub fn batches(problems: &[ReviewProblem], triage: &Triage) -> (Vec<Vec<usize>>, usize) {
    let n = problems.len();
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    for &i in triage.signals.keys().filter(|&&i| i < n) {
        let (lo, hi) = (i.saturating_sub(1), (i + 1).min(n.saturating_sub(1)));
        match ranges.last_mut() {
            Some(last) if lo <= last.1 => last.1 = last.1.max(hi),
            _ => ranges.push((lo, hi)),
        }
    }
    let size = |i: usize| render_problem(problems, i).chars().count();
    let mut out: Vec<Vec<usize>> = Vec::new();
    let mut current: Vec<usize> = Vec::new();
    let mut current_size = 0;
    let mut dropped = 0;
    for (lo, hi) in ranges {
        let window: Vec<usize> = (lo..=hi).collect();
        let window_size: usize = window.iter().map(|&i| size(i)).sum();
        if current_size + window_size > MAX_BATCH_CHARS && !current.is_empty() {
            out.push(std::mem::take(&mut current));
            current_size = 0;
        }
        // A window larger than a batch is cut at problem boundaries (no overlap: one problem, one call).
        for i in window {
            let s = size(i);
            if current_size + s > MAX_BATCH_CHARS && !current.is_empty() {
                out.push(std::mem::take(&mut current));
                current_size = 0;
            }
            current.push(i);
            current_size += s;
        }
    }
    if !current.is_empty() {
        out.push(current);
    }
    if out.len() > MAX_CALLS {
        dropped = out.len() - MAX_CALLS;
        out.truncate(MAX_CALLS);
    }
    (out, dropped)
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let mut t: String = s.chars().take(max).collect();
    t.push('…');
    t
}

fn render_problem(problems: &[ReviewProblem], i: usize) -> String {
    let Some(p) = problems.get(i) else {
        return String::new();
    };
    let mut out = format!("#{i} label {:?}\n", p.label);
    for (k, b) in p.blocks.iter().enumerate() {
        let one_line = truncate(b, MAX_BLOCK_CHARS).replace('\n', " / ");
        out.push_str(&format!("  [{k}] {one_line}\n"));
    }
    out
}

/// The per-request payload of one batch.
pub fn render_batch(problems: &[ReviewProblem], batch: &[usize], triage: &Triage) -> String {
    let mut out = String::from("PROBLEMS (index, label, numbered top-level blocks):\n");
    for &i in batch {
        out.push_str(&render_problem(problems, i));
    }
    let figures: Vec<String> = batch
        .iter()
        .filter_map(|&i| problems.get(i).map(|p| (i, p)))
        .flat_map(|(i, p)| {
            p.figures
                .iter()
                .map(move |f| format!("  {} (problem #{i}, block {}): {}", f.id, f.block, f.descriptor))
        })
        .collect();
    if !figures.is_empty() {
        out.push_str("\nFIGURES:\n");
        out.push_str(&figures.join("\n"));
        out.push('\n');
    }
    let sent: BTreeSet<usize> = batch.iter().copied().collect();
    let mut flags: Vec<String> = triage
        .signals
        .iter()
        .filter(|(i, _)| sent.contains(i))
        .map(|(i, s)| {
            let codes: Vec<&str> = s
                .iter()
                .filter(|s| **s != Signal::NearDuplicate)
                .map(|s| s.code())
                .collect();
            format!("  #{i}: {}", codes.join(", "))
        })
        .filter(|l| !l.ends_with(": "))
        .collect();
    flags.extend(
        triage
            .near_duplicates
            .iter()
            .filter(|d| sent.contains(&d.a) && sent.contains(&d.b))
            .map(|d| format!("  #{} ~ #{}: near_duplicate {:.2}", d.a, d.b, d.similarity)),
    );
    if !flags.is_empty() {
        out.push_str("\nSUSPICIONS (from simple checks, may be wrong):\n");
        out.push_str(&flags.join("\n"));
        out.push('\n');
    }
    out
}

// ------------------------------------------------------------------ plan

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct MergeOp {
    pub first: usize,
    pub last: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SplitOp {
    pub problem: usize,
    pub at_block: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct AttachOp {
    pub figure: String,
    pub to_problem: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct DuplicateOp {
    pub a: usize,
    pub b: usize,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct FigureVerdict {
    pub figure: String,
    /// `native` | `image`.
    pub verdict: String,
    /// One of [`FIGURE_KINDS`] or `""`.
    pub kind: String,
}

impl FigureVerdict {
    /// The drawable kind, when the verdict is `native` with a known kind.
    pub fn native_kind(&self) -> Option<&str> {
        (self.verdict == "native")
            .then_some(self.kind.as_str())
            .filter(|k| FIGURE_KINDS.contains(k))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct MathSpan {
    pub problem: usize,
    pub block: usize,
    pub text: String,
}

/// The model's answer: index-based edits only.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct EditPlan {
    pub merges: Vec<MergeOp>,
    pub splits: Vec<SplitOp>,
    pub attach_figures: Vec<AttachOp>,
    pub subparts: Vec<usize>,
    pub duplicates: Vec<DuplicateOp>,
    pub figures: Vec<FigureVerdict>,
    pub math_spans: Vec<MathSpan>,
}

impl EditPlan {
    /// Appends another (validated) plan.
    pub fn extend(&mut self, o: EditPlan) {
        self.merges.extend(o.merges);
        self.splits.extend(o.splits);
        self.attach_figures.extend(o.attach_figures);
        self.subparts.extend(o.subparts);
        self.duplicates.extend(o.duplicates);
        self.figures.extend(o.figures);
        self.math_spans.extend(o.math_spans);
    }
}

pub fn plan_schema() -> Value {
    let kinds: Vec<&str> = FIGURE_KINDS.iter().copied().chain([""]).collect();
    obj(json!({
        "merges": arr(obj(json!({"first": int(), "last": int()}))),
        "splits": arr(obj(json!({"problem": int(), "at_block": int()}))),
        "attach_figures": arr(obj(json!({"figure": s(), "to_problem": int()}))),
        "subparts": arr(int()),
        "duplicates": arr(obj(json!({"a": int(), "b": int(), "reason": s()}))),
        "figures": arr(obj(json!({
            "figure": s(),
            "verdict": {"type": "string", "enum": ["native", "image"]},
            "kind": {"type": "string", "enum": kinds}
        }))),
        "math_spans": arr(obj(json!({"problem": int(), "block": int(), "text": s()})))
    }))
}

/// Why a plan was rejected (whole plan, ADR-029 §4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlanError {
    /// An index outside the problems sent in this call.
    UnknownProblem(usize),
    BadMerge,
    BadSplit,
    /// A problem touched by two structural edits that cannot be combined.
    Conflict(usize),
    UnknownFigure(String),
    BadAttach,
    BadDuplicate,
    BadMathSpan,
}

/// Index-level validation of a plan against the problems sent in its call.
pub fn validate_plan(plan: &EditPlan, problems: &[ReviewProblem], sent: &[usize]) -> Result<(), PlanError> {
    let sent: BTreeSet<usize> = sent.iter().copied().filter(|&i| i < problems.len()).collect();
    let known = |i: usize| {
        if sent.contains(&i) {
            Ok(())
        } else {
            Err(PlanError::UnknownProblem(i))
        }
    };
    let mut merged: BTreeSet<usize> = BTreeSet::new();
    for m in &plan.merges {
        if m.first >= m.last || m.last - m.first + 1 > MAX_MERGE {
            return Err(PlanError::BadMerge);
        }
        for i in m.first..=m.last {
            known(i)?;
            if !merged.insert(i) {
                return Err(PlanError::Conflict(i));
            }
        }
    }
    let mut split: BTreeSet<usize> = BTreeSet::new();
    for sp in &plan.splits {
        known(sp.problem)?;
        let blocks = problems[sp.problem].blocks.len();
        if sp.at_block == 0 || sp.at_block >= blocks {
            return Err(PlanError::BadSplit);
        }
        if merged.contains(&sp.problem) || !split.insert(sp.problem) {
            return Err(PlanError::Conflict(sp.problem));
        }
    }
    let owner = |id: &str| -> Option<usize> {
        sent.iter()
            .copied()
            .find(|&i| problems[i].figures.iter().any(|f| f.id == id))
    };
    let mut attached: BTreeSet<&str> = BTreeSet::new();
    for a in &plan.attach_figures {
        let from = owner(&a.figure).ok_or_else(|| PlanError::UnknownFigure(a.figure.clone()))?;
        known(a.to_problem)?;
        if from == a.to_problem || from.abs_diff(a.to_problem) > 2 || !attached.insert(a.figure.as_str()) {
            return Err(PlanError::BadAttach);
        }
        // Splits use the block numbers the model saw; moving a block in or out would shift them.
        if split.contains(&from) || split.contains(&a.to_problem) {
            return Err(PlanError::Conflict(from));
        }
    }
    for &p in &plan.subparts {
        known(p)?;
    }
    for d in &plan.duplicates {
        known(d.a)?;
        known(d.b)?;
        if d.a == d.b {
            return Err(PlanError::BadDuplicate);
        }
    }
    for f in &plan.figures {
        owner(&f.figure).ok_or_else(|| PlanError::UnknownFigure(f.figure.clone()))?;
    }
    for m in &plan.math_spans {
        known(m.problem)?;
        let ok = problems[m.problem]
            .blocks
            .get(m.block)
            .is_some_and(|b| !is_figure_block(b))
            && !m.text.trim().is_empty()
            && m.text.chars().count() <= 80;
        if !ok {
            return Err(PlanError::BadMathSpan);
        }
    }
    Ok(())
}

// ------------------------------------------------------------------ prompt and call

const ROLE: &str = "\
You check how an automatic parser split a Hungarian teacher's old Word worksheet (mathematics) into problems. The
parser is usually right; you only see the windows its simple checks found suspicious, with a neighbour problem on
each side for context. Each problem has an index (#n), the label found in the file and its top-level blocks [k] in
Markdown-math ($...$ is a formula; [FIGURE id] is a picture, described in the FIGURES list).
Return an EDIT PLAN with indices only. Never rewrite, translate, solve or shorten anything: the program applies your
plan mechanically and rejects it if any text would be lost. Leave every array empty when nothing is needed.
- merges {first, last}: consecutive problems first..last (inclusive) are pieces of ONE problem: a statement that
  continues in the next \"problem\" (starts lowercase or mid-sentence), sub-parts b), c) split off from their a), a
  lone figure, table or fragment that belongs to the problem before it.
- splits {problem, at_block}: one problem contains the start of another, e.g. block at_block starts with a new problem
  label such as \"4/050528/9.)\" (my problem 4 = érettségi 2005-05-28, task 9) or \"5. feladat\". at_block >= 1.
- attach_figures {figure, to_problem}: a figure sits in the wrong (neighbouring) problem while the rest is right.
  If a whole problem is just a figure belonging to its neighbour, prefer a merge.
- subparts [problem]: problems whose a), b), c) parts stand as separate paragraphs and should form a sub-part list.
- duplicates {a, b, reason}: the same exercise twice (same wording and numbers), not merely the same type of task.
  reason: a few Hungarian words.
- figures {figure, verdict, kind}: for EVERY listed figure: verdict native when the program could draw it itself as
  one of the kinds coordinate (function graphs, points, lines in a coordinate system), triangle, shape (quadrilaterals,
  solids), venn, number_line (intervals), chart (bar/pie/box plot/histogram), graph (vertices and edges), geometry
  (plane construction: circles, polygons, angles), tree (probability tree); else verdict image with kind \"\" (photos,
  scans, screenshots of text, complex or decorative drawings). Decide from the descriptor and the text; if unsure:
  image.
- math_spans {problem, block, text}: typed mathematics left as plain text OUTSIDE $...$ (e.g. \"x^2-5x+6=0\", \"a_n\",
  \"3x²\"); text is copied exactly, character for character, from that block. At most 10.
Normal and not to be changed: numbering that restarts at 1 in a new section, a), b) sub-parts inside one problem,
short problems that are complete (\"Számítsd ki: $2^{10}$!\"), section headings already inside a problem.
Answer with JSON only.";

/// Whether the Fast tier can be called at all (a key for its model or its second-vendor model). No network.
pub fn is_available(router: &Router) -> bool {
    let s = router.settings();
    let secrets = router.secrets();
    let primary = s.tier(Tier::Fast);
    secrets.has_key_for(primary.provider, &primary.base_url)
        || s.effective_fallback(Tier::Fast)
            .is_some_and(|f| secrets.has_key_for(f.provider, &f.base_url))
}

/// One review call for the problems `batch` (text only, Fast tier, thinking LOW). The answer is untrusted: run
/// [`validate_plan`] before applying it.
pub async fn review_batch(
    router: &Router,
    problems: &[ReviewProblem],
    batch: &[usize],
    triage: &Triage,
) -> Result<Called<EditPlan>, AiError> {
    let req = AiRequest::new(Task::Ocr, ROLE)
        .prompt_id(PROMPT_ID)
        .schema(plan_schema())
        .thinking(Thinking::Low)
        .text(render_batch(problems, batch, triage));
    call(router, req).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::validate;

    fn p(label: &str, blocks: &[&str]) -> ReviewProblem {
        ReviewProblem {
            label: label.into(),
            blocks: blocks.iter().map(|b| (*b).to_string()).collect(),
            figures: Vec::new(),
        }
    }

    #[test]
    fn labels_and_subparts() {
        assert_eq!(subpart_label("b) Mennyi"), Some("b"));
        assert_eq!(subpart_label("**c,** valami"), Some("c"));
        assert_eq!(subpart_label("zs)"), Some("zs"));
        assert_eq!(subpart_label("az egyik"), None);
        assert_eq!(
            leading_label("**4/050528/9.)** Egy sorozat"),
            Some("4/050528/9.)".into())
        );
        assert_eq!(leading_label("7/17M3/12.) Adott"), Some("7/17M3/12.)".into()));
        assert_eq!(leading_label("5. feladat: Oldd meg"), Some("5.".into()));
        assert_eq!(leading_label("1/2 része a tortának"), None);
        assert_eq!(label_number("3/050528/7.)"), Some(3));
        assert!(has_plain_math("Oldd meg: 27x–3x²–42=0"));
        assert!(has_plain_math("az a_n sorozat"));
        assert!(!has_plain_math("Oldd meg: $x^2 = 4$"));
    }

    #[test]
    fn clean_import_has_no_signals_and_no_batches() {
        let ps = vec![
            p("1.", &["Oldd meg a valós számok halmazán: $x^2 - 5x + 6 = 0$!"]),
            p(
                "2.",
                &["Egy számtani sorozat első tagja $3$, különbsége $4$. Mennyi a tizedik tag?"],
            ),
            p(
                "3.",
                &["Ábrázold a függvényt!", "a) $f(x) = 2x - 1$", "b) $g(x) = x^2$"],
            ),
        ];
        let t = triage(&ps);
        assert!(t.is_clean(), "{t:?}");
        assert!(batches(&ps, &t).0.is_empty());
    }

    #[test]
    fn broken_import_is_flagged_and_windowed() {
        let ps = vec![
            p(
                "1.",
                &["Egy mértani sorozat második tagja $6$, ötödik tagja $48$."],
            ),
            p("2.", &["Mennyi a sorozat hányadosa és a harmadik tagja?"]),
            p("b)", &["Mennyi az első öt tag összege?"]),
            p("3.", &["folytatás: és a hatodik tag?"]),
            p("4.", &["[FIGURE f1]"]),
            p(
                "9.",
                &["Egy derékszögű háromszög befogói $3$ és $4$ cm. Mekkora az átfogó?"],
            ),
            p("10.", &["Oldd meg: x^2 = 9"]),
        ];
        let t = triage(&ps);
        assert!(t.signals[&2].contains(&Signal::OrphanSubpart));
        assert!(t.signals[&3].contains(&Signal::Continuation));
        assert!(t.signals[&4].contains(&Signal::FigureOnly));
        assert!(t.signals[&5].contains(&Signal::SequenceBreak));
        assert!(t.signals[&6].contains(&Signal::PlainMath));
        assert!(!t.signals.contains_key(&0));
        let (b, dropped) = batches(&ps, &t);
        assert_eq!(dropped, 0);
        assert_eq!(b, vec![vec![1, 2, 3, 4, 5, 6]]);
        let payload = render_batch(&ps, &b[0], &t);
        assert!(payload.contains("#2 label \"b)\""));
        assert!(
            payload
                .lines()
                .any(|l| l.starts_with("  #3: ") && l.contains("continuation"))
        );
        assert!(!payload.contains("#0 "));
    }

    #[test]
    fn near_duplicates_by_shingles() {
        let text = "Egy számtani sorozat első tagja 3, különbsége 4. Számítsd ki a sorozat első húsz tagjának összegét!";
        let ps = vec![
            p("1.", &[text]),
            p(
                "2.",
                &["Teljesen más feladat a háromszögekről és a szögekről, hosszabban."],
            ),
            p("3.", &[text]),
        ];
        let t = triage(&ps);
        assert_eq!(t.near_duplicates.len(), 1);
        assert_eq!((t.near_duplicates[0].a, t.near_duplicates[0].b), (0, 2));
        assert_eq!(t.sure_duplicates().count(), 1);
        // Same wording, other numbers: a parallel practice task, not a duplicate.
        let other = text.replace("3, különbsége 4", "5, különbsége 7");
        assert!(
            triage(&[p("1.", &[text]), p("2.", &[&other])])
                .near_duplicates
                .is_empty()
        );
        // A short task with a formula is complete, not a fragment.
        assert!(triage(&[p("1.", &["Számítsd ki: $2^{10}$!"])]).is_clean());
    }

    #[test]
    fn plan_validation() {
        let mut ps = vec![
            p("1.", &["a", "b"]),
            p("2.", &["c"]),
            p("3.", &["d"]),
            p("4.", &["e"]),
        ];
        ps[1].figures.push(ReviewFigure {
            id: "f1".into(),
            block: 0,
            descriptor: "kép".into(),
        });
        let sent = [0, 1, 2];
        let ok = EditPlan {
            merges: vec![MergeOp { first: 1, last: 2 }],
            splits: vec![SplitOp {
                problem: 0,
                at_block: 1,
            }],
            ..EditPlan::default()
        };
        assert_eq!(validate_plan(&ok, &ps, &sent), Ok(()));
        let unsent = EditPlan {
            merges: vec![MergeOp { first: 2, last: 3 }],
            ..EditPlan::default()
        };
        assert_eq!(
            validate_plan(&unsent, &ps, &sent),
            Err(PlanError::UnknownProblem(3))
        );
        let bad_split = EditPlan {
            splits: vec![SplitOp {
                problem: 1,
                at_block: 1,
            }],
            ..EditPlan::default()
        };
        assert_eq!(validate_plan(&bad_split, &ps, &sent), Err(PlanError::BadSplit));
        let conflict = EditPlan {
            merges: vec![MergeOp { first: 0, last: 1 }],
            splits: vec![SplitOp {
                problem: 0,
                at_block: 1,
            }],
            ..EditPlan::default()
        };
        assert_eq!(validate_plan(&conflict, &ps, &sent), Err(PlanError::Conflict(0)));
        let ghost = EditPlan {
            attach_figures: vec![AttachOp {
                figure: "f9".into(),
                to_problem: 0,
            }],
            ..EditPlan::default()
        };
        assert_eq!(
            validate_plan(&ghost, &ps, &sent),
            Err(PlanError::UnknownFigure("f9".into()))
        );
    }

    #[test]
    fn schema_accepts_an_empty_plan_and_converts_for_gemini() {
        let v = serde_json::to_value(EditPlan::default()).unwrap();
        assert!(validate(&plan_schema(), &v).is_ok());
        assert!(crate::schema::to_gemini_schema(&plan_schema()).is_some());
    }
}
