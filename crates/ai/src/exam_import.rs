//! Érettségi PDF import (ADR-020): vision prompts, strict answer schemas and calls for the official *feladatlap*
//! (task sheet) and *javítási-értékelési útmutató* (scoring guide) of the Oktatási Hivatal.
//!
//! The PDF text layer is lossy for math (MathType/Symbol glyphs vanish), so the model reads rendered page images.
//! Three call kinds, all on the Fast tier with vision (`Task::Ocr`):
//! * [`index_document`] — every page at low resolution: page kinds, exam metadata, task → pages map;
//! * [`extract_tasks`] / [`extract_guide`] — at most a few pages at a time, only the requested task numbers;
//! * [`transcribe_notes`] — the útmutató's general grading rules.
//!
//! Every answer is untrusted: the caller (`hm-app`) normalizes math, clamps boxes, cross-checks points.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::prompts::{MARKDOWN_MATH_RULES, NOTATION_RULES};
use crate::settings::TierConfig;
use crate::{AiError, AiRequest, Router, Task, Thinking, Usage};

/// Seconds allowed for one extraction call (large structured answers over several page images).
pub const EXAM_CALL_TIMEOUT_SECS: u32 = 300;

/// A rendered PDF page sent to the model.
#[derive(Debug, Clone, PartialEq)]
pub struct PageImage {
    /// 1-based page number in the PDF.
    pub page: u32,
    pub png: Vec<u8>,
}

/// Which official document is being read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExamDoc {
    /// Feladatlap (tasks only).
    Feladatlap,
    /// Javítási-értékelési útmutató (official solutions).
    Utmutato,
}

// ------------------------------------------------------------------ answer types

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ExamIndex {
    /// From the cover / footer, e.g. 2026; 0 when not visible.
    pub exam_year: u32,
    /// `majus` | `oktober` | `februar` | `` (unknown).
    pub exam_session: String,
    /// `kozep` | `emelt` | ``.
    pub exam_level: String,
    pub pages: Vec<IndexedPage>,
    pub tasks: Vec<IndexedTask>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct IndexedPage {
    pub page: u32,
    /// `cover` | `rules` | `tasks` | `summary` | `blank` | `sources` | `other`.
    pub kind: String,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct IndexedTask {
    pub number: u32,
    /// `I` | `II/A` | `II/B`.
    pub part: String,
    /// Every page the task (incl. its point table / solution rows) appears on.
    pub pages: Vec<u32>,
}

/// A figure on a page: `box_2d = [ymin, xmin, ymax, xmax]`, each 0–1000 relative to the page image.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct RawFigure {
    /// Referenced from the Markdown as `![…](asset:<id>)`.
    pub id: String,
    pub page: u32,
    pub box_2d: Vec<f32>,
    /// Short Hungarian description (alt text).
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct RawPartPoints {
    /// `a)`, `b)` …
    pub label: String,
    pub points: u32,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct RawTopic {
    pub temakor_fo: String,
    pub temakor_al: String,
    pub evfolyam: u32,
    pub nehezseg: u32,
}

/// One feladatlap task as read by the model.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct RawTask {
    pub number: u32,
    pub part: String,
    pub statement_md: String,
    /// Official points per sub-part (empty for a task without sub-parts).
    pub parts: Vec<RawPartPoints>,
    /// Official maximum of the whole task.
    pub points: u32,
    /// Labels of the framed answer boxes (`B =`, `A másik befogó hossza … cm.`).
    pub answer_labels: Vec<String>,
    pub figures: Vec<RawFigure>,
    pub topic: RawTopic,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct RawGuideRow {
    pub content_md: String,
    /// Points the row is worth in total (`1-1 pont` for 3 items → 3); 0 when the cell is empty.
    pub points: u32,
    /// Verbatim points cell (`2 pont`, `1-1 pont`, `1 pont*`), empty when none.
    pub points_text: String,
    pub note_md: String,
    pub unit_break: bool,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct RawGuideSolution {
    /// `első megoldás` … or empty.
    pub title: String,
    pub rows: Vec<RawGuideRow>,
    pub remarks_md: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct RawGuidePart {
    /// `a)` … or empty for a task without sub-parts.
    pub label: String,
    pub total_points: u32,
    pub solutions: Vec<RawGuideSolution>,
}

/// One útmutató task as read by the model.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct RawGuideTask {
    pub number: u32,
    pub parts: Vec<RawGuidePart>,
    /// `Megjegyzés` paragraphs that belong to the whole task.
    pub notes_md: Vec<String>,
    pub figures: Vec<RawFigure>,
}

/// An answer plus what it cost.
#[derive(Debug, Clone, PartialEq)]
pub struct Called<T> {
    pub value: T,
    pub model: String,
    pub usage: Usage,
}

// ------------------------------------------------------------------ prompts

const COMMON_ROLE: &str = "\
You read pages of an official Hungarian matriculation exam in mathematics (érettségi, published by the Oktatási
Hivatal) from page images. Your transcription is imported into a teachers' problem bank and printed again, so it must
be EXACT: copy the Hungarian wording verbatim (no paraphrase, no shortening, no corrections, no added words), keep every
number, unit and symbol, and never solve or explain anything. Write every piece of mathematics in LaTeX inside $...$.
Answer with JSON only.";

const INDEX_ROLE_FL: &str = "\
TASK: INDEX the exam's FELADATLAP (task sheet). You get every page at low resolution, labelled with its page number.
For each page give its kind: cover (title page: MATEMATIKA, vizsga, dátum, Időtartam), rules (\"Fontos tudnivalók\"),
tasks (contains at least part of a numbered task, including pages that only hold the grey point table of a task),
summary (the score summary tables at the end of a part), blank (only the \"Név … osztály …\" header and footer), other.
Read the exam metadata from the cover or the footer: year, session (majus for május, oktober for október, februar for
február) and level (kozep for középszintű, emelt for emelt szintű). List every task number with its exam part
(I for the first booklet; II/A for tasks under the big \"A\" heading of the second booklet; II/B for tasks under the
\"B\" heading, where the candidate chooses 2 of 3) and EVERY page on which any piece of that task appears (statement,
figures, answer boxes, its point table).";

const INDEX_ROLE_UT: &str = "\
TASK: INDEX the exam's JAVÍTÁSI-ÉRTÉKELÉSI ÚTMUTATÓ (official scoring guide). You get every page at low resolution,
labelled with its page number. For each page give its kind: cover, rules (the general \"Fontos tudnivalók\" grading
rules, also their continuation pages), tasks (point tables of numbered tasks), sources (\"Forrásjegyzék\" only), other.
Read the exam metadata from the cover or the footer: year, session (majus | oktober | februar) and level (kozep |
emelt). List every task number with its part (I, II/A, II/B — the guide uses the headings I., II. A, II. B) and EVERY
page on which any row, figure or remark (Megjegyzés) of that task's tables appears.";

const TASKS_ROLE: &str = "\
TASK: TRANSCRIBE the listed tasks of the exam's FELADATLAP from the page images (150 dpi, labelled with page numbers).
Ignore every task that is not listed. For each task:
- statement_md: the complete statement in Markdown-math. Sub-parts are lines starting with the sub-part label
  (\"a) \", \"b) \" …); context paragraphs that stand between sub-parts stay as separate paragraphs in their place.
  Multiple-choice options go on one line each (\"A) $[1; \\infty[$\"). Display equations as $$...$$ on their own line.
  A small data table is written as display math without rules: $$\\begin{array}{lr} \\text{Év} & \\text{Csapatok
  száma} \\\\ 2000 & 2272 \\\\ 2005 & 2135 \\end{array}$$ (text cells in \\text{...}; no \\hline, no vertical bars).
  DO NOT transcribe: the task number itself, the grey point boxes/tables (\"2 pont\", \"a) 5 pont … Ö.: 11 pont\"),
  the empty framed answer boxes, the \"Név: … osztály: …\" header, page footers, \"A 16–18. feladatok közül …\"
  instructions, blank grids.
- figures: every drawing, graph, chart, diagram, photo or figure table that belongs to the statement (NOT the point
  boxes, NOT the answer boxes, NOT an empty grid/coordinate system meant for the student's own drawing — mention such
  a grid in the statement only if the text refers to it). Give a TIGHT box around the whole figure including its
  labels/captions (e.g. \"1. ábra\"), as box_2d = [ymin, xmin, ymax, xmax] in 0-1000 relative to that page image, the
  page number, an id fig1, fig2 … (unique within the task) and a short Hungarian description. Put
  ![description](asset:figN) on its own line in statement_md exactly where the figure stands. Several graphs printed
  side by side as one table (e.g. four labelled graphs A–D) are ONE figure.
- parts: official points per sub-part from the grey point table (label + points); empty for a task without sub-parts.
- points: the official maximum of the whole task (for part I tasks: the sum of all grey point boxes of the task,
  e.g. 2 pont + 1 pont = 3).
- answer_labels: the printed text inside the framed answer boxes (e.g. \"B =\", \"A másik befogó hossza\" … \"cm.\"
  → \"A másik befogó hossza: … cm\"); empty when the boxes are blank.
- topic: temakor_fo (one of: gondolkodasi_modszerek, szamelmelet_algebra, fuggvenyek_analizis, geometria,
  valoszinuseg_statisztika — the main topic of the task), temakor_al (a short Hungarian sub-topic; prefer one of the
  listed ones), evfolyam (the grade 9-12 where the topic is taught), nehezseg (1-5; part I tasks are usually 1-2,
  part II 2-4).";

const GUIDE_ROLE: &str = "\
TASK: TRANSCRIBE the official scoring tables of the listed tasks from the page images of the JAVÍTÁSI-ÉRTÉKELÉSI
ÚTMUTATÓ (150 dpi, labelled with page numbers). Ignore tasks that are not listed. Each task has one table per
sub-part (header like \"13. a)\") and possibly several alternative solutions (\"13. a) első megoldás\", \"második
megoldás\" …). Structure:
- parts: one per sub-part in order (label \"a)\", \"b)\" …; label \"\" when the task has no sub-parts). total_points =
  the \"Összesen: N pont\" of that table (identical for every alternative solution).
- solutions: one per alternative (title \"első megoldás\", \"második megoldás\" … exactly as printed, or \"\" when there is
  only one). rows: every table row in order (EXCEPT the Összesen row):
  - content_md: the left cell verbatim in Markdown-math. Keep parenthesized intermediate results exactly, e.g.
    \"A harmadik szög $(180 - 45 - 70 =)\\ 65^\\circ$-os.\". Line breaks inside a cell become separate lines.
    A figure inside the cell: put ![description](asset:gfigN) on its own line where it stands.
  - points_text: the middle cell verbatim (\"2 pont\", \"1-1 pont\", \"1 pont*\"), \"\" when empty.
  - points: the integer number of points the row is worth in total (\"2 pont\" → 2; \"1-1 pont\" next to three listed items
    → 3, so that the rows add up to Összesen; empty cell → 0).
  - note_md: the right (italic) cell verbatim in Markdown-math without italics markers, \"\" when empty.
  - unit_break: true when a DOUBLE horizontal line is drawn directly above this row (start of a new \"gondolati
    egység\"), else false.
  - remarks_md: the \"Megjegyzés:\" / \"Megjegyzések:\" paragraphs printed after that solution's table (without the word
    \"Megjegyzés:\"), each paragraph one string.
- notes_md: remarks that clearly belong to the whole task rather than to one sub-part (usually empty).
- figures: every drawing/graph/grid inside a cell, with a TIGHT box_2d = [ymin, xmin, ymax, xmax] in 0-1000 relative to
  that page image, its page number, id gfig1, gfig2 … (unique within the task) and a short Hungarian description.
Do not invent rows, points or remarks; do not merge rows.";

const NOTES_ROLE: &str = "\
TASK: TRANSCRIBE the general grading rules (\"Fontos tudnivalók\": \"Formai előírások\", \"Tartalmi kérések\") of the
JAVÍTÁSI-ÉRTÉKELÉSI ÚTMUTATÓ verbatim into Markdown-math: headings as **bold** paragraphs, numbered rules as
\"1. \", \"2. \" lines (one line per rule, the whole rule text joined into that line), bullet lists with \"- \".
Skip the page header/footer and the title \"Fontos tudnivalók\".";

fn system(role: &str) -> String {
    format!("{COMMON_ROLE}\n\n{role}\n\n{NOTATION_RULES}\n\n{MARKDOWN_MATH_RULES}")
}

// ------------------------------------------------------------------ schemas

fn obj(props: Value) -> Value {
    let required: Vec<String> = props
        .as_object()
        .map(|m| m.keys().cloned().collect())
        .unwrap_or_default();
    json!({"type": "object", "properties": props, "required": required, "additionalProperties": false})
}

fn arr(items: Value) -> Value {
    json!({"type": "array", "items": items})
}

fn s() -> Value {
    json!({"type": "string"})
}

fn int() -> Value {
    json!({"type": "integer"})
}

fn figure_schema() -> Value {
    obj(json!({
        "id": s(),
        "page": int(),
        "box_2d": {"type": "array", "items": {"type": "number"}, "minItems": 4, "maxItems": 4},
        "description": s()
    }))
}

pub fn index_schema() -> Value {
    obj(json!({
        "exam_year": int(),
        "exam_session": s(),
        "exam_level": s(),
        "pages": arr(obj(json!({"page": int(), "kind": s()}))),
        "tasks": arr(obj(json!({"number": int(), "part": s(), "pages": arr(int())})))
    }))
}

pub fn tasks_schema() -> Value {
    obj(json!({
        "tasks": arr(obj(json!({
            "number": int(),
            "part": s(),
            "statement_md": s(),
            "parts": arr(obj(json!({"label": s(), "points": int()}))),
            "points": int(),
            "answer_labels": arr(s()),
            "figures": arr(figure_schema()),
            "topic": obj(json!({"temakor_fo": s(), "temakor_al": s(), "evfolyam": int(), "nehezseg": int()}))
        })))
    }))
}

pub fn guide_schema() -> Value {
    let row = obj(json!({
        "content_md": s(),
        "points": int(),
        "points_text": s(),
        "note_md": s(),
        "unit_break": {"type": "boolean"}
    }));
    let solution = obj(json!({"title": s(), "rows": arr(row), "remarks_md": arr(s())}));
    let part = obj(json!({"label": s(), "total_points": int(), "solutions": arr(solution)}));
    obj(json!({
        "tasks": arr(obj(json!({
            "number": int(),
            "parts": arr(part),
            "notes_md": arr(s()),
            "figures": arr(figure_schema())
        })))
    }))
}

pub fn notes_schema() -> Value {
    obj(json!({"notes_md": s()}))
}

// ------------------------------------------------------------------ calls

/// The router with a long timeout on the Fast tier (these answers are large).
pub fn exam_router(router: &Router) -> Router {
    let mut settings = router.settings().clone();
    let bump = |c: &mut TierConfig| c.timeout_secs = c.timeout_secs.max(EXAM_CALL_TIMEOUT_SECS);
    bump(&mut settings.fast);
    if let Some(f) = settings.fast_fallback.as_mut() {
        bump(f);
    }
    router.with_settings(settings)
}

fn with_pages(mut req: AiRequest, pages: &[PageImage]) -> AiRequest {
    for p in pages {
        req = req
            .text(format!("Page {}:", p.page))
            .image("image/png", p.png.clone());
    }
    req
}

async fn call<T: serde::de::DeserializeOwned>(router: &Router, req: AiRequest) -> Result<Called<T>, AiError> {
    let resp = router.complete(req).await?;
    let mut json = resp.json.ok_or(AiError::BadResponse)?;
    repair_strings(&mut json);
    let value = serde_json::from_value(json).map_err(|_| AiError::BadResponse)?;
    Ok(Called {
        value,
        model: resp.model,
        usage: resp.usage,
    })
}

/// Page kinds, metadata and the task → pages map of one document.
pub async fn index_document(
    router: &Router,
    doc: ExamDoc,
    pages: &[PageImage],
) -> Result<Called<ExamIndex>, AiError> {
    let role = match doc {
        ExamDoc::Feladatlap => INDEX_ROLE_FL,
        ExamDoc::Utmutato => INDEX_ROLE_UT,
    };
    let req = AiRequest::new(Task::Ocr, system(role))
        .schema(index_schema())
        .thinking(Thinking::Low)
        .text(format!("The document has {} pages:", pages.len()));
    call(router, with_pages(req, pages)).await
}

#[derive(Deserialize)]
struct TasksAnswer {
    tasks: Vec<RawTask>,
}

#[derive(Deserialize)]
struct GuideAnswer {
    tasks: Vec<RawGuideTask>,
}

#[derive(Deserialize)]
struct NotesAnswer {
    notes_md: String,
}

/// Transcribes the feladatlap tasks `numbers` from `pages`. `subtopics` is the NAT 2020 subtopic list offered for
/// `temakor_al` (one line per branch).
pub async fn extract_tasks(
    router: &Router,
    pages: &[PageImage],
    numbers: &[u32],
    subtopics: &str,
) -> Result<Called<Vec<RawTask>>, AiError> {
    let list = numbers.iter().map(u32::to_string).collect::<Vec<_>>().join(", ");
    let req = AiRequest::new(
        Task::Ocr,
        format!("{}\n\nSUBTOPICS (temakor_al):\n{subtopics}", system(TASKS_ROLE)),
    )
    .schema(tasks_schema())
    .thinking(Thinking::Low)
    .text(format!("Transcribe these tasks: {list}."));
    let c: Called<TasksAnswer> = call(router, with_pages(req, pages)).await?;
    Ok(Called {
        value: c.value.tasks,
        model: c.model,
        usage: c.usage,
    })
}

/// Transcribes the útmutató tables of tasks `numbers` from `pages`.
pub async fn extract_guide(
    router: &Router,
    pages: &[PageImage],
    numbers: &[u32],
) -> Result<Called<Vec<RawGuideTask>>, AiError> {
    let list = numbers.iter().map(u32::to_string).collect::<Vec<_>>().join(", ");
    let req = AiRequest::new(Task::Ocr, system(GUIDE_ROLE))
        .schema(guide_schema())
        .thinking(Thinking::Low)
        .text(format!("Transcribe the scoring tables of these tasks: {list}."));
    let c: Called<GuideAnswer> = call(router, with_pages(req, pages)).await?;
    Ok(Called {
        value: c.value.tasks,
        model: c.model,
        usage: c.usage,
    })
}

/// Transcribes the general grading rules pages.
pub async fn transcribe_notes(router: &Router, pages: &[PageImage]) -> Result<Called<String>, AiError> {
    let req = AiRequest::new(Task::Ocr, system(NOTES_ROLE))
        .schema(notes_schema())
        .thinking(Thinking::Low);
    let c: Called<NotesAnswer> = call(router, with_pages(req, pages)).await?;
    Ok(Called {
        value: c.value.notes_md,
        model: c.model,
        usage: c.usage,
    })
}

// ------------------------------------------------------------------ JSON string repair

/// LaTeX commands whose leading backslash + letter a model may leave unescaped inside a JSON string, so the JSON
/// parser turns `\f`, `\b`, `\t`, `\r`, `\n` into control characters (`"\frac"` → form feed + `rac`).
/// The listed names are what follows the swallowed letter (`\neq` → newline + `eq`).
const AFTER_N: &[&str] = &[
    "eq", "e", "ot", "otin", "abla", "u", "i", "mid", "geq", "leq", "ewline", "exists",
];
const AFTER_R: &[&str] = &["ightarrow", "ight", "ho", "angle", "floor", "ceil", "m"];

/// Restores LaTeX commands mangled into control characters inside every string of `v` (form feed, backspace, tab
/// always; carriage return / newline only when followed by a known command name).
// TODO(merge): use shared repair from the AI-layer track (robust JSON parsing of LaTeX backslash escapes).
pub fn repair_strings(v: &mut Value) {
    match v {
        Value::String(s) => {
            if s.chars()
                .any(|c| matches!(c, '\u{8}' | '\u{c}' | '\t' | '\r' | '\n'))
            {
                *s = repair_latex_controls(s);
            }
            if s.contains("\\n") {
                *s = unescape_literal_newlines(s);
            }
        }
        Value::Array(a) => a.iter_mut().for_each(repair_strings),
        Value::Object(o) => o.values_mut().for_each(repair_strings),
        _ => {}
    }
}

fn repair_latex_controls(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for (i, c) in s.char_indices() {
        let rest = &s[i + c.len_utf8()..];
        let followed_by = |names: &[&str]| {
            names.iter().any(|n| {
                rest.starts_with(n) && !rest[n.len()..].starts_with(|ch: char| ch.is_ascii_alphabetic())
            })
        };
        match c {
            '\u{c}' => out.push_str("\\f"),
            '\u{8}' => out.push_str("\\b"),
            '\t' => out.push_str("\\t"),
            '\r' if followed_by(AFTER_R) => out.push_str("\\r"),
            '\n' if followed_by(AFTER_N) && in_math(&out) => out.push_str("\\n"),
            _ => out.push(c),
        }
    }
    out
}

/// Some answers double-escape line breaks (a literal backslash + `n` in the decoded string). Outside math that is
/// always a line break; inside math only when no letter follows (`\\neq` stays a command).
fn unescape_literal_newlines(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    let mut prev = ' ';
    while let Some(c) = chars.next() {
        if c == '\\' && prev != '\\' && chars.peek() == Some(&'n') {
            let mut ahead = chars.clone();
            ahead.next();
            let letter_follows = ahead.peek().is_some_and(char::is_ascii_alphabetic);
            if !in_math(&out) || !letter_follows {
                chars.next();
                out.push('\n');
                prev = '\n';
                continue;
            }
        }
        out.push(c);
        prev = if c == '\\' && prev == '\\' { ' ' } else { c };
    }
    out
}

/// True when the text so far has an odd number of unescaped `$` (we are inside inline math).
fn in_math(prefix: &str) -> bool {
    let mut n = 0;
    let mut prev = ' ';
    for c in prefix.chars() {
        if c == '$' && prev != '\\' {
            n += 1;
        }
        prev = c;
    }
    n % 2 == 1
}

/// `box_2d` ([ymin, xmin, ymax, xmax], 0–1000) → `[x0, y0, x1, y1]` fractions, `None` when malformed.
pub fn box_to_fractions(b: &[f32]) -> Option<[f32; 4]> {
    if b.len() != 4 || b.iter().any(|v| !v.is_finite()) {
        return None;
    }
    let f = |v: f32| (v / 1000.0).clamp(0.0, 1.0);
    let (y0, x0, y1, x1) = (
        f(b[0].min(b[2])),
        f(b[1].min(b[3])),
        f(b[0].max(b[2])),
        f(b[1].max(b[3])),
    );
    (x1 - x0 > 0.01 && y1 - y0 > 0.01).then_some([x0, y0, x1, y1])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::validate;

    #[test]
    fn control_characters_from_unescaped_latex_are_restored() {
        let mut v: Value =
            serde_json::from_str(r#"{"a": "$\frac{1}{2} \times \beta$", "b": ["x\neq y", "line\nnext"]}"#)
                .unwrap();
        repair_strings(&mut v);
        assert_eq!(v["a"], "$\\frac{1}{2} \\times \\beta$");
        // `\n` + `eq` is restored only inside math; a real line break in prose stays.
        assert_eq!(v["b"][1], "line\nnext");
        let mut w = json!("$x\neq y$");
        repair_strings(&mut w);
        assert_eq!(w, "$x\\neq y$");
    }

    #[test]
    fn double_escaped_line_breaks_are_restored() {
        let mut v = json!("Szöveg!\\n\\n![ábra](asset:fig1) és $x \\neq 1$\\nújra");
        repair_strings(&mut v);
        assert_eq!(v, "Szöveg!\n\n![ábra](asset:fig1) és $x \\neq 1$\nújra");
    }

    #[test]
    fn boxes_are_converted_and_validated() {
        assert_eq!(
            box_to_fractions(&[100.0, 200.0, 500.0, 800.0]),
            Some([0.2, 0.1, 0.8, 0.5])
        );
        assert_eq!(box_to_fractions(&[1.0, 2.0]), None);
        assert_eq!(box_to_fractions(&[100.0, 100.0, 100.0, 100.0]), None);
    }

    #[test]
    fn schemas_accept_minimal_answers() {
        let t = json!({"tasks": [{"number": 1, "part": "I", "statement_md": "x", "parts": [], "points": 2,
            "answer_labels": ["B ="], "figures": [], "topic": {"temakor_fo": "geometria", "temakor_al": "",
            "evfolyam": 9, "nehezseg": 1}}]});
        assert!(validate(&tasks_schema(), &t).is_ok());
        let g = json!({"tasks": [{"number": 1, "parts": [{"label": "", "total_points": 2, "solutions": [
            {"title": "", "rows": [{"content_md": "x", "points": 2, "points_text": "2 pont", "note_md": "",
              "unit_break": false}], "remarks_md": []}]}], "notes_md": [], "figures": []}]});
        assert!(validate(&guide_schema(), &g).is_ok());
        let i = json!({"exam_year": 2026, "exam_session": "majus", "exam_level": "kozep",
            "pages": [{"page": 1, "kind": "cover"}], "tasks": [{"number": 1, "part": "I", "pages": [3]}]});
        assert!(validate(&index_schema(), &i).is_ok());
        assert!(crate::schema::to_gemini_schema(&guide_schema()).is_some());
    }
}
