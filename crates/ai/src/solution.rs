//! Megoldás készítése (ADR-032): the AI solution of one task at a level the teacher picks, written the way Hungarian
//! schools teach it, with the task's pictures in front of the model.
//!
//! * [`SolutionLevel::Brief`] — a megoldókulcs: the results per sub-part, a few lines.
//! * [`SolutionLevel::Grading`] — a javítási-értékelési útmutató like the Oktatási Hivatal's: per sub-part a table of
//!   steps with points and partial-credit notes, `Összesen: N pont`. The points are checked deterministically.
//! * [`SolutionLevel::Detailed`] — the step-by-step Modellmegoldás in the four SPEC §5.6 sections.
//!
//! Pictures (raster figures of the task) travel as images after a `PICTURE asset:<id>` label; the model must write
//! what it read from them (`figure_reading`) before solving. When no vision-capable model can be used the request is
//! repeated without them and the teacher is told the pictures were not seen.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use ts_rs::TS;

use crate::pipeline::{ModelSolution, ProblemForAi};
use crate::prompts::{JSON_ESCAPING_RULE, MARKDOWN_MATH_RULES, NOTATION_RULES};
use crate::{AiError, AiRequest, Router, Task};

/// How much the generated solution says (chosen at „Megoldás készítése”).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SolutionLevel {
    /// Megoldókulcs: only the results.
    Brief,
    /// Javítási útmutató: érettségi-style point table with partial-credit notes.
    Grading,
    /// Részletes, lépésenkénti megoldás.
    #[default]
    Detailed,
}

impl SolutionLevel {
    fn code(self) -> &'static str {
        match self {
            SolutionLevel::Brief => "brief",
            SolutionLevel::Grading => "grading",
            SolutionLevel::Detailed => "detailed",
        }
    }
}

/// One raster picture of the task, ready for a vision model (PNG, see `hm_capture::enhance::ai_view`).
#[derive(Debug, Clone, PartialEq)]
pub struct ProblemPicture {
    /// The figure id used in the statement: `![…](asset:<id>)`.
    pub id: String,
    pub png: Vec<u8>,
}

/// At most this many pictures go to the model (an érettségi task rarely has more than three).
pub const MAX_PICTURES: usize = 6;

/// One line of the megoldókulcs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BriefAnswer {
    /// `a)`, `b)` … or `None` for a task without sub-parts.
    pub part: Option<String>,
    /// The result(s), Markdown-math.
    pub result_md: String,
    /// Points of this sub-part; dropped for every line unless all lines carry them and they add up.
    pub points: Option<u32>,
}

/// A javítási útmutató in the shape of `hm_store::model::ScoringGuide` (ADR-020), without the layout-only fields.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct GradingGuide {
    pub parts: Vec<GradingPart>,
    /// Task-level `Megjegyzés` paragraphs.
    pub notes_md: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct GradingPart {
    pub label: Option<String>,
    pub solutions: Vec<GradingSolution>,
    pub total_points: u32,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct GradingSolution {
    /// `első megoldás` … when a sub-part has alternatives.
    pub title: Option<String>,
    pub rows: Vec<GradingRow>,
    pub remarks_md: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct GradingRow {
    pub content_md: String,
    pub points: Option<u32>,
    /// `2 pont`, `1-1 pont`; empty for a row without points.
    pub points_text: String,
    pub note_md: Option<String>,
}

impl GradingGuide {
    pub fn total_points(&self) -> u32 {
        self.parts.iter().map(|p| p.total_points).sum()
    }
}

/// The solution in the shape of its level.
#[derive(Debug, Clone, PartialEq)]
pub enum SolutionBody {
    Brief(Vec<BriefAnswer>),
    Grading(GradingGuide),
    Detailed(ModelSolution),
}

/// Result of [`generate_solution`].
#[derive(Debug, Clone, PartialEq)]
pub struct GeneratedSolution {
    pub body: SolutionBody,
    /// What the model read from the pictures (debugging aid; never shown as solution text).
    pub figure_reading: String,
    /// Hungarian notes for the teacher (pictures not seen, points that do not add up).
    pub notes_hu: Vec<String>,
}

pub const HU_PICTURES_NOT_SEEN: &str = "Az AI most nem látta a feladat képeit, ezért a megoldás csak a szövegből \
készült. Ellenőrizze a megoldást, vagy a Beállításokban adjon meg képeket is értő modellt.";

fn hu_points_mismatch(got: u32, expected: u32) -> String {
    format!(
        "A megoldásban kiosztott pontok összege ({got} pont) eltér a feladat pontszámától ({expected} pont) – \
         ellenőrizze a pontozást!"
    )
}

// ------------------------------------------------------------------ prompts

/// Hungarian school methods (NAT 2020, érettségi követelmények): the methods, wording and layout a Hungarian teacher
/// expects. Kept concrete: the model otherwise falls back to Anglo-American conventions.
pub const HU_METHOD_RULES: &str = "\
HUNGARIAN SCHOOL METHODS (mandatory): solve the way Hungarian secondary schools teach it (NAT 2020, the
érettségi requirements), with Hungarian terminology:
- Equations: equivalent transformations (\"mérlegelv\"); state the conditions first (\"Értelmezési tartomány\",
  e.g. $x \\neq 2$, $x \\ge 0$, argument of log $> 0$). Quadratics with the \"megoldóképlet\"
  $x_{1;2} = \\frac{-b \\pm \\sqrt{b^2 - 4ac}}{2a}$ (or Viète / factoring when that is the natural way); name the
  \"diszkrimináns\". Finish with \"Ellenőrzés\" (substitution, or \"ekvivalens átalakításokat végeztünk\") when the
  steps were not equivalent. Solution sets as $M = \\{\\ldots\\}$ when sets are asked.
- Exponential/logarithmic: \"az exponenciális (logaritmus)függvény szigorú monotonitása miatt\"; lg for base 10.
- Trigonometry: degrees in geometry, radians or degrees for equations as the task uses; general solutions with the
  period: $x = \\frac{\\pi}{6} + 2k\\pi, \\ k \\in \\mathbb{Z}$; tg/ctg, never tan/cot.
- Geometry: name the theorem used (Pitagorasz-tétel, szinusztétel, koszinusztétel, Thalész-tétel,
  szögfelező-tétel, párhuzamos szelők tétele, hasonlóság aránya, kerületi és középponti szögek tétele); triangle
  sides $a, b, c$ opposite $\\alpha, \\beta, \\gamma$; area $T$, perimeter $K$, height $m_a$; volume $V$, surface
  $A$ for solids.
- Coordinate geometry: normal vector equation of a line $A x + B y = C$, slope $m$; circle
  $(x - u)^2 + (y - v)^2 = r^2$; points $P(x; y)$, vectors $\\vec{v}(v_1; v_2)$.
- Sequences: számtani sorozat $a_n = a_1 + (n - 1) d$, $S_n = \\frac{a_1 + a_n}{2} \\cdot n$; mértani sorozat
  $a_n = a_1 \\cdot q^{n-1}$; compound interest as a mértani sorozat.
- Combinatorics/probability: ismétlés nélküli / ismétléses permutáció, variáció, kombináció, $\\binom{n}{k}$;
  classical model $P = \\frac{\\text{kedvező esetek száma}}{\\text{összes eset száma}}$; complementary event
  (\"komplementer esemény\"). A probability may be given as a fraction, decimal or percentage.
- Statistics: átlag, medián, módusz, terjedelem, szórás (population formula), relatív gyakoriság.
- Functions: értelmezési tartomány, értékkészlet, zérushely, szélsőérték (minimum/maximum helye és értéke),
  monotonitás; transformations described as in Hungarian textbooks.
- Percentages: alap, százalékláb, százalékérték; money in Ft.
- Rounding: keep exact values while computing; round only the final result, state it (\"két tizedesjegyre
  kerekítve\", $\\approx$). A calculator may be used for arithmetic, powers, roots, trigonometric and logarithm values.
- Word problems end with a complete Hungarian answer sentence (\"Válasz: …\") that answers the question as asked,
  with the unit.";

/// How to use the attached pictures and parametric figures.
pub const PICTURE_RULES: &str = "\
FIGURES ARE PART OF THE PROBLEM: the task's pictures follow the statement, each right after a line
`PICTURE asset:<id>` (the statement shows it at ![...](asset:<id>)); parametric figures are given as exact specs.
Before solving, read every picture carefully: numbers and letters written on it, marked lengths and angles, right
angle marks, equal-length ticks, parallel marks, axis ranges and tick labels, grid points a graph passes through,
table values, diagram bars, tree branches. Write everything you read into `figure_reading` (one line per picture,
\"asset:<id>: …\"), then solve using it. Data that is only on a picture is real problem data: never ignore it and never
invent a value a picture does not show. A drawing is not to scale unless the statement says so: use the written
data, not measured lengths. When the statement and a picture disagree, follow the statement and say so in a remark.
`figure_reading` is \"\" when the task has no figure.";

pub const BRIEF_ROLE: &str = "\
You are an experienced Hungarian secondary-school mathematics teacher writing the ANSWER KEY (\"megoldókulcs\") of one
exam task, so that another teacher can mark a test quickly. Solve the task fully in your head first, carefully and
correctly, then write ONLY the results:
- `answers`: one entry per sub-part (`part` \"a)\", \"b)\" … exactly as in the statement; null for a task without
  sub-parts) or per asked quantity. `result_md` is the final result in one short line (at most two): the value(s)
  with unit, e.g. \"$x_1 = 2$, $x_2 = -5$\", \"$T \\approx 41{,}6 \\text{ cm}^2$\", \"$P = \\frac{5}{36}$\". Add one
  decisive intermediate result in parentheses only when it is what a marker checks first (e.g. the discriminant
  sign, the common difference). For a proof or a drawing: a few words on what must be shown/drawn.
- `points`: the points of that sub-part when the task's points are known (they must add up to the task's total);
  null otherwise.
No explanations, no theorems, no step lists. Answer with JSON only.";

pub const GRADING_ROLE: &str = "\
You are an experienced Hungarian secondary-school mathematics teacher and érettségi grader. Write the official-style
SCORING GUIDE (\"javítási-értékelési útmutató\") of one task, exactly in the format of the Oktatási Hivatal's
mathematics érettségi útmutatók, so that a teacher can mark students' work consistently. Solve the task completely and
correctly first, then structure it:
- `parts`: one per sub-part (`label` \"a)\", \"b)\" … as in the statement; null for a task without sub-parts), each with
  `total_points` (\"Összesen: N pont\") and usually ONE solution. Add a second solution (`title` \"első megoldás\",
  \"második megoldás\") only when two different standard methods are both common in Hungarian classrooms; every
  alternative is worth the same total. A single solution has `title` null.
- `rows`: the gradable steps in order, each a short Markdown-math line with the expected result of the step
  (intermediate results the student may skip go in parentheses as in the útmutató: \"$(180^\\circ - 45^\\circ -
  70^\\circ =)\\ 65^\\circ$\"). `points` is the integer value of the row, `points_text` its printed form (\"1 pont\",
  \"2 pont\", \"1-1 pont\" when the row has several equally weighted items); a row that only states the problem's data or
  continues the previous step has `points` null and `points_text` \"\". Typical row values are 1 or 2 points, never more
  than 3. Rows of one part add up exactly to its `total_points`.
- `note_md` (the italic third column): the partial-credit rules a grader needs for that row, in the útmutató's
  wording: \"Ez a pont akkor is jár, ha …\", \"Ez a pont jár, ha ez a gondolat csak a megoldásból derül ki.\", \"Ha a
  vizsgázó … , akkor erre a részre 1 pontot kaphat.\", \"Más helyes jelölés (pl. …) is elfogadható.\", \"Helyes
  kerekítéssel kapott érték is elfogadható.\"; null when nothing needs to be said. Give a note wherever students
  typically lose or partly earn the point (a missing condition, one root only, a wrong rounding, a missing unit).
- `remarks_md` (\"Megjegyzés\" after the table, without the word Megjegyzés): typical errors and their consequences in
  the útmutató's terms: a calculation error (\"számolási hiba\") loses the point of that step only and later correct
  steps based on the wrong value still earn points (\"következetes továbbszámolás\") unless the task became essentially
  simpler; a conceptual error (\"elvi hiba\") earns no point inside that unit of thought (\"gondolati egység\");
  answers read from a measured drawing earn no point; other correct methods earn the corresponding points.
  Empty when there is nothing to add.
- `notes_md`: remarks valid for the whole task; usually empty.
- The final answer of a word problem is its own row (\"Válasz: …\", typically 1 point) when the task asks a question in
  words.
- When the task's total points are given, the parts add up exactly to it; otherwise choose érettségi-like points
  (short tasks 2-4 points, sub-parts 2-8 points).
Answer with JSON only.";

pub const DETAILED_ROLE: &str = "\
You are an experienced Hungarian mathematics teacher writing the textbook-quality model solution (\"Modellmegoldás\")
of one exam task, step by step, for secondary-school students, in natural Hungarian pedagogical style. Fill the four
sections (after `figure_reading`):
1. domain_md — \"Értelmezési tartomány / feltételek\": domain restrictions and conditions (denominators, roots,
   logarithms, positivity of lengths); null if none apply.
2. theorems_md — \"Alkalmazott tételek, összefüggések\": the theorems, formulas and identities used, by their Hungarian
   names.
3. steps_md — \"Részletes számítási lépések\": clear, numbered steps, every transformation shown; tasks with
   sub-parts get one block per sub-part, each starting with its label (a), b) …).
4. answer_md — \"Ellenőrzés és szöveges válasz\": check the result(s) against the conditions and the original statement,
   then a complete Hungarian sentence answer with the final result in **bold** (one per sub-part).
Do not copy the statement back. Answer with JSON only.";

fn role(level: SolutionLevel) -> &'static str {
    match level {
        SolutionLevel::Brief => BRIEF_ROLE,
        SolutionLevel::Grading => GRADING_ROLE,
        SolutionLevel::Detailed => DETAILED_ROLE,
    }
}

/// System prompt per level: role → Hungarian methods → figures → notation → dialect → JSON escaping (stable per app
/// version and level, ADR-009 prefix caching).
pub fn solution_system(level: SolutionLevel) -> String {
    format!(
        "{}\n\n{HU_METHOD_RULES}\n\n{PICTURE_RULES}\n\n{NOTATION_RULES}\n\n{MARKDOWN_MATH_RULES}\n\n{JSON_ESCAPING_RULE}",
        role(level)
    )
}

/// Prompt id for the debug log (bump when a level's prompt changes).
fn prompt_id(level: SolutionLevel) -> String {
    format!("solution_{}_v1", level.code())
}

// ------------------------------------------------------------------ schemas

fn s() -> Value {
    json!({"type": "string"})
}
fn s_null() -> Value {
    json!({"type": ["string", "null"]})
}
fn int_null() -> Value {
    json!({"type": ["integer", "null"]})
}
fn arr(items: Value) -> Value {
    json!({"type": "array", "items": items})
}
fn obj(props: Value) -> Value {
    let required: Vec<String> = props
        .as_object()
        .map(|m| m.keys().cloned().collect())
        .unwrap_or_default();
    json!({"type": "object", "properties": props, "required": required})
}

/// The JSON Schema of a level's answer. `figure_reading` is required at every level: the model must state what it read
/// from the figures (`serde_json` keeps keys sorted, so it is not necessarily the first property).
pub fn solution_schema(level: SolutionLevel) -> Value {
    match level {
        SolutionLevel::Brief => obj(json!({
            "figure_reading": s(),
            "answers": arr(obj(json!({"part": s_null(), "result_md": s(), "points": int_null()})))
        })),
        SolutionLevel::Grading => {
            let row = obj(json!({
                "content_md": s(),
                "points": int_null(),
                "points_text": s(),
                "note_md": s_null()
            }));
            let solution = obj(json!({"title": s_null(), "rows": arr(row), "remarks_md": arr(s())}));
            let part = obj(json!({
                "label": s_null(),
                "total_points": {"type": "integer"},
                "solutions": arr(solution)
            }));
            obj(json!({"figure_reading": s(), "parts": arr(part), "notes_md": arr(s())}))
        }
        SolutionLevel::Detailed => obj(json!({
            "figure_reading": s(),
            "domain_md": s_null(),
            "theorems_md": s(),
            "steps_md": s(),
            "answer_md": s()
        })),
    }
}

// ------------------------------------------------------------------ request

/// The per-request text: task metadata, statement, figures and answer spaces. The task's own earlier solution is
/// not sent: a regenerated solution must not copy the one being replaced.
fn solution_user(p: &ProblemForAi, pictures: &[ProblemPicture], pictures_hidden: bool) -> String {
    let mut t = format!(
        "TASK\nÉvfolyam: {}\nTémakör: {}{}\nNehézség (1–5): {}\n",
        p.evfolyam,
        p.temakor_fo,
        p.temakor_al
            .as_deref()
            .map(|a| format!(" / {a}"))
            .unwrap_or_default(),
        p.nehezseg
    );
    match p.points {
        Some(pts) => t.push_str(&format!("Pontszám (the task's total points): {pts}\n")),
        None => t.push_str("Pontszám: not given\n"),
    }
    t.push_str(&format!("\nStatement (Markdown-math):\n{}\n", p.statement_md));
    for d in p.diagrams.iter().chain(&p.static_diagrams) {
        t.push_str(&format!(
            "\nParametric figure `diagram:{}` (exact data of the figure) spec:\n{}\n",
            d.id, d.spec
        ));
    }
    for a in &p.answer_spaces {
        t.push_str(&format!("\nAnswer space {}: {}\n", a.place, a.space));
    }
    if pictures_hidden {
        t.push_str(
            "\nThe task has pictures, but they cannot be shown to you. Solve from the text; where a result depends on \
             data that only a picture shows, say so in the solution instead of inventing the data, and write \
             \"pictures not available\" into `figure_reading`.\n",
        );
    } else if !pictures.is_empty() {
        let ids: Vec<String> = pictures.iter().map(|p| format!("asset:{}", p.id)).collect();
        t.push_str(&format!(
            "\nThe task's pictures follow ({}): read them before solving.\n",
            ids.join(", ")
        ));
    }
    t
}

fn build_request(
    p: &ProblemForAi,
    pictures: &[ProblemPicture],
    level: SolutionLevel,
    hidden: bool,
    retry: Option<&str>,
) -> AiRequest {
    let mut req = AiRequest::new(Task::ModelSolution, solution_system(level))
        .schema(solution_schema(level))
        .prompt_id(prompt_id(level))
        .text(solution_user(p, pictures, hidden));
    if !hidden {
        for pic in pictures.iter().take(MAX_PICTURES) {
            req = req
                .text(format!("PICTURE asset:{}", pic.id))
                .image("image/png", pic.png.clone());
        }
    }
    if let Some(feedback) = retry {
        req = req.text(feedback.to_string());
    }
    req
}

/// One call; repeated without the pictures when no configured model accepts images. The router reports that as
/// `ModelLacksVision`, or as `KeyMissing` when the vision model's key is absent and the keyed model is text-only
/// (a teacher with only a DeepSeek key): both get the text-only retry, which fails again if no key works at all.
async fn call(
    router: &Router,
    p: &ProblemForAi,
    pictures: &[ProblemPicture],
    level: SolutionLevel,
    retry: Option<&str>,
    hidden: &mut bool,
) -> Result<Value, AiError> {
    let first = router
        .complete(build_request(p, pictures, level, *hidden, retry))
        .await;
    let answer = match first {
        Err(AiError::ModelLacksVision | AiError::KeyMissing) if !*hidden && !pictures.is_empty() => {
            *hidden = true;
            router
                .complete(build_request(p, pictures, level, true, retry))
                .await?
        }
        other => other?,
    };
    answer.json.ok_or(AiError::BadResponse)
}

/// Markdown-math cleanup + Hungarian notation for every text the model writes.
fn md(s: &str) -> String {
    hm_math_core::normalize_text(&crate::markdown::tidy(s)).0
}

fn opt_md(v: Option<&Value>) -> Option<String> {
    v.and_then(Value::as_str).filter(|s| !s.trim().is_empty()).map(md)
}

fn label(v: Option<&Value>) -> Option<String> {
    v.and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn uint(v: Option<&Value>) -> Option<u32> {
    v.and_then(Value::as_u64).and_then(|n| u32::try_from(n).ok())
}

fn items(v: &Value, key: &str) -> Vec<Value> {
    v.get(key).and_then(Value::as_array).cloned().unwrap_or_default()
}

fn parse_brief(json: &Value, task_points: Option<u32>) -> Result<Vec<BriefAnswer>, AiError> {
    let mut out: Vec<BriefAnswer> = items(json, "answers")
        .iter()
        .filter_map(|a| {
            Some(BriefAnswer {
                part: label(a.get("part")),
                result_md: opt_md(a.get("result_md"))?,
                points: uint(a.get("points")),
            })
        })
        .collect();
    if out.is_empty() {
        return Err(AiError::BadResponse);
    }
    // Points are shown only when every line has them and they add up to the task's total: a wrong number in an
    // answer key is worse than none.
    let all: Option<Vec<u32>> = out.iter().map(|a| a.points).collect();
    let consistent = match (all, task_points) {
        (Some(v), Some(total)) => v.iter().sum::<u32>() == total,
        _ => false,
    };
    if !consistent {
        for a in &mut out {
            a.points = None;
        }
    }
    Ok(out)
}

fn parse_grading(json: &Value) -> Result<GradingGuide, AiError> {
    let parts: Vec<GradingPart> = items(json, "parts")
        .iter()
        .map(|p| {
            let solutions: Vec<GradingSolution> = items(p, "solutions")
                .iter()
                .map(|s| GradingSolution {
                    title: label(s.get("title")),
                    rows: items(s, "rows")
                        .iter()
                        .filter_map(|r| {
                            let points = uint(r.get("points"));
                            Some(GradingRow {
                                content_md: opt_md(r.get("content_md"))?,
                                points,
                                points_text: points_text(points, r.get("points_text")),
                                note_md: opt_md(r.get("note_md")),
                            })
                        })
                        .collect(),
                    remarks_md: items(s, "remarks_md")
                        .iter()
                        .filter_map(|m| opt_md(Some(m)))
                        .collect(),
                })
                .filter(|s| !s.rows.is_empty())
                .collect();
            GradingPart {
                label: label(p.get("label")),
                total_points: uint(p.get("total_points")).unwrap_or(0),
                solutions,
            }
        })
        .filter(|p| !p.solutions.is_empty())
        .collect();
    if parts.is_empty() {
        return Err(AiError::BadResponse);
    }
    Ok(GradingGuide {
        parts,
        notes_md: items(json, "notes_md")
            .iter()
            .filter_map(|m| opt_md(Some(m)))
            .collect(),
    })
}

/// The printed points cell: the model's text when it names the same value (`1-1 pont` for 2), else `N pont`.
fn points_text(points: Option<u32>, given: Option<&Value>) -> String {
    let given = given.and_then(Value::as_str).map(str::trim).unwrap_or("");
    match points {
        None => String::new(),
        Some(n) if given.ends_with("pont") && given.starts_with(|c: char| c.is_ascii_digit()) => {
            // `1-1 pont` is kept as printed; a bare number that disagrees with `points` is replaced.
            if given.contains('-') || given.trim_end_matches("pont").trim() == n.to_string() {
                given.to_string()
            } else {
                format!("{n} pont")
            }
        }
        Some(n) => format!("{n} pont"),
    }
}

/// Deterministic point checks of a guide. Totals are aligned to the rows (the rows are what a grader awards); the
/// returned text describes a disagreement with the task's total, if any.
fn settle_points(guide: &mut GradingGuide, task_points: Option<u32>) -> Option<String> {
    for part in &mut guide.parts {
        let sums: Vec<u32> = part
            .solutions
            .iter()
            .map(|s| s.rows.iter().filter_map(|r| r.points).sum())
            .collect();
        if let Some(first) = sums.first().copied()
            && first > 0
            && sums.iter().all(|s| *s == first)
        {
            part.total_points = first;
        }
    }
    let mut problems = Vec::new();
    for part in &guide.parts {
        for s in &part.solutions {
            let sum: u32 = s.rows.iter().filter_map(|r| r.points).sum();
            if sum != part.total_points {
                problems.push(format!(
                    "the rows of part {} ({}) add up to {sum}, but its total is {}",
                    part.label.as_deref().unwrap_or("(whole task)"),
                    s.title.as_deref().unwrap_or("solution"),
                    part.total_points
                ));
            }
        }
    }
    if let Some(total) = task_points
        && guide.total_points() != total
    {
        problems.push(format!(
            "the parts add up to {} points, but the task is worth exactly {total} points",
            guide.total_points()
        ));
    }
    (!problems.is_empty()).then(|| problems.join("; "))
}

fn parse_detailed(json: &Value) -> Result<ModelSolution, AiError> {
    Ok(ModelSolution {
        domain_md: opt_md(json.get("domain_md")),
        theorems_md: opt_md(json.get("theorems_md")).ok_or(AiError::BadResponse)?,
        steps_md: opt_md(json.get("steps_md")).ok_or(AiError::BadResponse)?,
        answer_md: opt_md(json.get("answer_md")).ok_or(AiError::BadResponse)?,
    })
}

/// Megoldás készítése (Tier 2, thinking HIGH) at `level`, with the task's pictures.
///
/// A scoring guide whose points do not add up gets one corrective call; if the second answer is still off, it is
/// returned with a note for the teacher (never silently altered beyond aligning part totals to their rows).
pub async fn generate_solution(
    router: &Router,
    problem: &ProblemForAi,
    pictures: &[ProblemPicture],
    level: SolutionLevel,
) -> Result<GeneratedSolution, AiError> {
    let mut hidden = false;
    let json = call(router, problem, pictures, level, None, &mut hidden).await?;
    let reading = |j: &Value| {
        j.get("figure_reading")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string()
    };
    let mut notes_hu = Vec::new();
    let (body, figure_reading) = match level {
        SolutionLevel::Brief => (
            SolutionBody::Brief(parse_brief(&json, problem.points)?),
            reading(&json),
        ),
        SolutionLevel::Detailed => (SolutionBody::Detailed(parse_detailed(&json)?), reading(&json)),
        SolutionLevel::Grading => {
            let mut guide = parse_grading(&json)?;
            let mut figure_reading = reading(&json);
            if let Some(problem_en) = settle_points(&mut guide, problem.points) {
                let feedback = format!(
                    "Your previous scoring guide was REJECTED by our point check: {problem_en}. Return the complete \
                     corrected guide (same solution, points redistributed so that every part's rows add up to its \
                     total and the totals add up to the task's points). Previous answer:\n{json}"
                );
                if let Ok(j2) = call(router, problem, pictures, level, Some(&feedback), &mut hidden).await
                    && let Ok(mut g2) = parse_grading(&j2)
                {
                    let still = settle_points(&mut g2, problem.points);
                    guide = g2;
                    figure_reading = reading(&j2);
                    if still.is_some() {
                        notes_hu.push(hu_points_mismatch(
                            guide.total_points(),
                            problem.points.unwrap_or(guide.total_points()),
                        ));
                    }
                } else {
                    notes_hu.push(hu_points_mismatch(
                        guide.total_points(),
                        problem.points.unwrap_or(guide.total_points()),
                    ));
                }
            }
            (SolutionBody::Grading(guide), figure_reading)
        }
    };
    if hidden {
        notes_hu.insert(0, HU_PICTURES_NOT_SEEN.to_string());
    }
    Ok(GeneratedSolution {
        body,
        figure_reading,
        notes_hu,
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn row(points: Option<u32>) -> GradingRow {
        GradingRow {
            content_md: "x".into(),
            points,
            points_text: points.map(|p| format!("{p} pont")).unwrap_or_default(),
            note_md: None,
        }
    }

    fn guide(parts: &[(u32, &[Option<u32>])]) -> GradingGuide {
        GradingGuide {
            parts: parts
                .iter()
                .map(|(total, rows)| GradingPart {
                    label: None,
                    total_points: *total,
                    solutions: vec![GradingSolution {
                        title: None,
                        rows: rows.iter().map(|p| row(*p)).collect(),
                        remarks_md: vec![],
                    }],
                })
                .collect(),
            notes_md: vec![],
        }
    }

    #[test]
    fn part_totals_follow_their_rows_and_the_task_total_is_checked() {
        let mut g = guide(&[(3, &[Some(1), Some(1), None]), (4, &[Some(2), Some(2)])]);
        // Part 1 claims 3 but its rows give 2: aligned to the rows; then 2 + 4 = 6 ≠ 7.
        let problem = settle_points(&mut g, Some(7)).unwrap();
        assert_eq!(g.parts[0].total_points, 2);
        assert!(problem.contains("exactly 7 points"), "{problem}");
        let mut ok = guide(&[(2, &[Some(1), Some(1)]), (4, &[Some(2), Some(2)])]);
        assert_eq!(settle_points(&mut ok, Some(6)), None);
        assert_eq!(settle_points(&mut ok, None), None);
    }

    #[test]
    fn alternatives_with_different_sums_are_reported() {
        let mut g = guide(&[(3, &[Some(1), Some(2)])]);
        g.parts[0].solutions.push(GradingSolution {
            title: Some("második megoldás".into()),
            rows: vec![row(Some(2))],
            remarks_md: vec![],
        });
        let problem = settle_points(&mut g, None).unwrap();
        assert!(problem.contains("második megoldás"), "{problem}");
    }

    #[test]
    fn points_cell_text() {
        assert_eq!(points_text(Some(2), Some(&json!("1-1 pont"))), "1-1 pont");
        assert_eq!(points_text(Some(2), Some(&json!("2 pont"))), "2 pont");
        assert_eq!(points_text(Some(2), Some(&json!("3 pont"))), "2 pont");
        assert_eq!(points_text(Some(1), Some(&json!("egy"))), "1 pont");
        assert_eq!(points_text(None, Some(&json!("1 pont"))), "");
    }

    #[test]
    fn brief_points_are_kept_only_when_they_add_up() {
        let j = json!({"answers": [
            {"part": "a)", "result_md": "$x = 2$", "points": 2},
            {"part": "b)", "result_md": "$y = 3$", "points": 3}
        ]});
        let ok = parse_brief(&j, Some(5)).unwrap();
        assert_eq!(ok[1].points, Some(3));
        assert!(
            parse_brief(&j, Some(6))
                .unwrap()
                .iter()
                .all(|a| a.points.is_none())
        );
        assert!(parse_brief(&j, None).unwrap().iter().all(|a| a.points.is_none()));
        assert_eq!(
            parse_brief(&json!({"answers": []}), None),
            Err(AiError::BadResponse)
        );
    }

    #[test]
    fn every_level_prompt_carries_the_shared_rules() {
        for level in [
            SolutionLevel::Brief,
            SolutionLevel::Grading,
            SolutionLevel::Detailed,
        ] {
            let sys = solution_system(level);
            for needle in [
                "HUNGARIAN SCHOOL METHODS",
                "FIGURES ARE PART OF THE PROBLEM",
                "HUNGARIAN MATH NOTATION",
            ] {
                assert!(sys.contains(needle), "{level:?}: {needle}");
            }
            let schema = solution_schema(level);
            let required = schema["required"].as_array().unwrap();
            assert!(required.contains(&json!("figure_reading")), "{level:?}");
        }
    }
}
