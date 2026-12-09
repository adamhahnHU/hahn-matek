//! AI Feladatsor Összeállító — natural-language worksheet composer (SPEC Addendum C, ADR-009 Phase 4 notes).
//!
//! Native function calling, no MCP, no new tables: the model gets the teacher's Hungarian request, the NAT 2020
//! branch list and one read-only tool, `search_bank`, which Rust executes through the [`BankSearch`] trait (`hm-app`
//! implements it over `hm-store`'s SQLite/FTS5 search). At most [`MAX_TOOL_ROUNDS`] tool rounds; the round after the
//! last one is sent with tool calls disabled so the model must answer.
//!
//! The final answer (JSON, validated locally against [`final_schema`], one repair retry) lists problem ids only.
//! **`INV-AI-NO-FABRICATION`** is enforced here: every id in `selected_ids` / `backup_pool_ids` must have been
//! returned by a `search_bank` call of *this* session. Unknown ids trigger one corrective message; whatever is still
//! unknown afterwards is dropped, and an empty selection is [`ComposerError::NoMatch`]. The model never supplies
//! problem text: the app builds the sheet from the bank records.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;
use serde_json::{Value, json};

use crate::schema::{extract_json, schema_instruction, validate};
use crate::tools::{Message, ModelTurn, Route, ToolCall, ToolChoice, ToolDecl, ToolRequest, ToolResult};
use crate::{AiError, Part, Router, Task};

/// Max model rounds whose tool calls are executed (Addendum C.2).
pub const MAX_TOOL_ROUNDS: u8 = 3;
/// Max candidate summaries returned by one `search_bank` call.
pub const MAX_RESULTS: usize = 35;
/// Default `limit` when the model sends none.
pub const DEFAULT_LIMIT: usize = 20;
/// Statement preview length (characters) in a candidate summary.
pub const STATEMENT_CHARS: usize = 200;
/// Name of the only tool.
pub const SEARCH_BANK: &str = "search_bank";

pub const SZINT_CODES: &[&str] = &["kozepszint", "emelt"];
pub const TEMAKOR_CODES: &[&str] = &[
    "gondolkodasi_modszerek",
    "szamelmelet_algebra",
    "fuggvenyek_analizis",
    "geometria",
    "valoszinuseg_statisztika",
];
pub const TIPUS_CODES: &[&str] = &["gyakorlo", "temazaro", "beugro"];
pub const SOURCE_KIND_CODES: &[&str] = &["textbook", "erettsegi", "own", "worksheet"];
pub const EXAM_PART_CODES: &[&str] = &["I.", "II.", "II/A.", "II/B."];

/// Mirrors `hm_app::contracts::ComposerPreset`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComposePreset {
    /// „Beugró (3 db)”.
    Beugro,
    /// „Órai gyakorló (6–8 db)”.
    OraiGyakorlo,
    /// „Témazáró (45 perc)”.
    Temazaro,
    /// „Érettségi gyakorló (I. rész)”.
    ErettsegiGyakorlo,
}

impl ComposePreset {
    fn instruction(self) -> &'static str {
        match self {
            ComposePreset::Beugro => {
                "Preset: Beugró — exactly 3 short warm-up problems (document_type gyakorlo)."
            }
            ComposePreset::OraiGyakorlo => {
                "Preset: Órai gyakorló — 6 to 8 practice problems (document_type gyakorlo)."
            }
            ComposePreset::Temazaro => {
                "Preset: Témazáró (45 perc) — a 45-minute topic test of about 5 to 7 problems (document_type temazaro)."
            }
            ComposePreset::ErettsegiGyakorlo => {
                "Preset: Érettségi gyakorló (I. rész) — past Érettségi part I problems only: search with \
                 source_kind \"erettsegi\" and exam_part \"I.\" (document_type gyakorlo)."
            }
        }
    }
}

/// The teacher's request.
#[derive(Debug, Clone, PartialEq)]
pub struct ComposeInput {
    pub request_hu: String,
    pub preset: Option<ComposePreset>,
}

/// Parsed `search_bank` arguments. Codes are the database codes listed in the tool schema.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct SearchBankArgs {
    pub evfolyam: Option<u8>,
    pub szint: Option<String>,
    pub temakor_fo: Option<String>,
    pub nehezseg_max: Option<u8>,
    pub tipus: Option<String>,
    /// `sources.kind`: `textbook` | `erettsegi` | `own` | `worksheet` (strict filter).
    pub source_kind: Option<String>,
    pub exam_year_min: Option<u16>,
    pub exam_year_max: Option<u16>,
    /// `I.` | `II.` | `II/A.` | `II/B.` (strict filter).
    pub exam_part: Option<String>,
    pub keywords: Option<String>,
    /// Position in the teacher's topic tree below the NAT branch, e.g. `["Sorozatok", "Mértani sorozat"]`.
    pub topic_path: Option<Vec<String>>,
    /// 1..=[`MAX_RESULTS`].
    pub limit: usize,
}

fn int_arg(args: &Value, key: &str, min: i64, max: i64) -> Result<Option<i64>, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => {
            let n = v
                .as_i64()
                .or_else(|| v.as_f64().filter(|f| f.fract() == 0.0).map(|f| f as i64))
                .or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
                .ok_or_else(|| format!("`{key}` must be an integer"))?;
            if (min..=max).contains(&n) {
                Ok(Some(n))
            } else {
                Err(format!("`{key}` must be between {min} and {max}"))
            }
        }
    }
}

fn code_arg(args: &Value, key: &str, allowed: &[&str]) -> Result<Option<String>, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) if s.trim().is_empty() => Ok(None),
        Some(Value::String(s)) if allowed.contains(&s.trim()) => Ok(Some(s.trim().to_string())),
        Some(_) => Err(format!("`{key}` must be one of {allowed:?}")),
    }
}

/// `topic_path`: a list of names (a single string is accepted as a one-element path); blanks are dropped.
fn topic_path_arg(args: &Value) -> Option<Vec<String>> {
    let names: Vec<String> = match args.get("topic_path")? {
        Value::Array(a) => a.iter().filter_map(Value::as_str).map(str::to_string).collect(),
        Value::String(s) => vec![s.clone()],
        _ => return None,
    };
    let names: Vec<String> = names
        .into_iter()
        .map(|n| n.trim().to_string())
        .filter(|n| !n.is_empty())
        .take(5)
        .collect();
    (!names.is_empty()).then_some(names)
}

impl SearchBankArgs {
    /// Lenient parse of the model's arguments (integral floats and numeric strings accepted). `Err` is an English
    /// message returned to the model as the tool result.
    pub fn from_json(args: &Value) -> Result<Self, String> {
        let u8_of = |k: &str, lo: i64, hi: i64| -> Result<Option<u8>, String> {
            Ok(int_arg(args, k, lo, hi)?.and_then(|n| u8::try_from(n).ok()))
        };
        let u16_of = |k: &str| -> Result<Option<u16>, String> {
            Ok(int_arg(args, k, 1990, 2100)?.and_then(|n| u16::try_from(n).ok()))
        };
        let limit = int_arg(args, "limit", 1, 1000)?
            .and_then(|n| usize::try_from(n).ok())
            .unwrap_or(DEFAULT_LIMIT)
            .clamp(1, MAX_RESULTS);
        Ok(Self {
            evfolyam: u8_of("evfolyam", 9, 12)?,
            szint: code_arg(args, "szint", SZINT_CODES)?,
            temakor_fo: code_arg(args, "temakor_fo", TEMAKOR_CODES)?,
            nehezseg_max: u8_of("nehezseg_max", 1, 5)?,
            tipus: code_arg(args, "tipus", TIPUS_CODES)?,
            source_kind: code_arg(args, "source_kind", SOURCE_KIND_CODES)?,
            exam_year_min: u16_of("exam_year_min")?,
            exam_year_max: u16_of("exam_year_max")?,
            exam_part: code_arg(args, "exam_part", EXAM_PART_CODES)?,
            keywords: args
                .get("keywords")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|k| !k.is_empty())
                .map(str::to_string),
            topic_path: topic_path_arg(args),
            limit,
        })
    }
}

/// Compact candidate returned to the model (no full statement, never shown to the teacher).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CandidateSummary {
    pub id: i32,
    pub evfolyam: u8,
    pub szint: String,
    pub temakor_fo: String,
    pub temakor_al: Option<String>,
    pub nehezseg: u8,
    pub tipus: String,
    /// Source label, e.g. `Érettségi 2011. május • I/3`.
    pub source: Option<String>,
    pub source_kind: Option<String>,
    pub exam_year: Option<u16>,
    pub exam_part: Option<String>,
    pub points: Option<u32>,
    /// Statement preview, at most [`STATEMENT_CHARS`] characters.
    pub statement: String,
}

/// Cuts a statement preview to [`STATEMENT_CHARS`] characters (whitespace collapsed, `…` appended when cut).
pub fn truncate_statement(text: &str) -> String {
    let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.chars().count() <= STATEMENT_CHARS {
        return collapsed;
    }
    let mut out: String = collapsed.chars().take(STATEMENT_CHARS - 1).collect();
    out.push('…');
    out
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum BankSearchError {
    /// Arguments the bank cannot apply (English, returned to the model).
    #[error("invalid search arguments: {0}")]
    InvalidArgs(String),
    /// The local database failed.
    #[error("storage error")]
    Storage,
}

/// Executes `search_bank` against the local bank (read-only). Implemented in `hm-app` over `hm-store`.
pub trait BankSearch: Send + Sync {
    /// At most `args.limit` (≤ [`MAX_RESULTS`]) candidates.
    fn search(&self, args: &SearchBankArgs) -> Result<Vec<CandidateSummary>, BankSearchError>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocumentType {
    Gyakorlo,
    Temazaro,
}

/// Validated composer answer: every id was returned by `search_bank` in this session.
#[derive(Debug, Clone, PartialEq)]
pub struct ComposeOutcome {
    pub suggested_title: String,
    pub document_type: DocumentType,
    /// Easiest → hardest (stable-sorted by `nehezseg`, model order within a level).
    pub selected_ids: Vec<i32>,
    /// Remaining relevant candidates (disjoint from `selected_ids`).
    pub backup_pool_ids: Vec<i32>,
    pub note_hu: String,
    /// Tool rounds executed (0–3).
    pub tool_rounds: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ComposerError {
    #[error(transparent)]
    Ai(#[from] AiError),
    /// Nothing usable in the bank (no valid id left after validation).
    #[error("no matching problems")]
    NoMatch,
    /// The local search failed.
    #[error("storage error")]
    Storage,
    /// The model kept calling tools after the round budget (tool calls disabled) — stopped without a result.
    #[error("tool round limit exceeded")]
    RoundLimit,
}

const COMPOSER_ROLE: &str = "\
You are the worksheet composer of a Hungarian secondary-school mathematics teacher's desktop app (NAT 2020, grades
9-12). Task: build a worksheet for the teacher's Hungarian request by SELECTING EXISTING PROBLEMS from the local problem
bank. You can only see the bank through the `search_bank` tool.
HARD RULES:
- Never invent, write or rephrase problems. Your answer contains problem ids only, and only ids that `search_bank`
  returned in this conversation. Any other id is rejected.
- Use at most 3 search rounds (several calls in one round are allowed). Prefer one well-targeted search first.
- If a search returns 0 problems, relax exactly ONE filter (e.g. evfolyam 9 -> 10, drop nehezseg_max, or drop
  keywords) and search again; explain the relaxation in note_hu.
- Map the request to filters: grade -> evfolyam; \"középszint\"/\"emelt\" -> szint; topic -> temakor_fo (+ keywords for
  the subtopic, e.g. \"szögfüggvény\", \"másodfokú\"); \"érettségi\" -> source_kind \"erettsegi\" (with exam years / exam
  part when the teacher names them); \"saját\" -> source_kind \"own\"; \"tankönyv\" -> source_kind \"textbook\".
- selected_ids: ordered easiest -> hardest (by nehezseg); size per the preset or the request (default 6-8 for a
  lesson, 5-7 for a 45-minute test). Avoid near-duplicates. Points should suit the document type.
- backup_pool_ids: the remaining relevant candidates (not selected), best first, for one-click swapping.
- suggested_title: short Hungarian worksheet title (e.g. \"Trigonometria – bevezető gyakorló\").
- document_type: \"temazaro\" for a test/dolgozat/témazáró, otherwise \"gyakorlo\".
- note_hu: 1-2 natural Hungarian sentences for the teacher explaining the selection and any relaxed filter (e.g.
  \"9. évfolyamos trigonometria nincs a bankban, ezért 10. évfolyamos alapfeladatokból válogattam.\"). No ids, no
  technical words.

NAT 2020 BRANCHES (temakor_fo code: Hungarian name):
- gondolkodasi_modszerek: Gondolkodási módszerek, halmazok, logika, kombinatorika, gráfok
- szamelmelet_algebra: Számelmélet és algebra
- fuggvenyek_analizis: Függvények és az analízis elemei
- geometria: Geometria, trigonometria és koordinátageometria
- valoszinuseg_statisztika: Valószínűségszámítás és statisztika

PRESETS:
- Beugró (3 db): exactly 3 short warm-up problems, nehezseg mostly 1-2.
- Órai gyakorló (6-8 db): 6-8 practice problems with a gentle difficulty ramp.
- Témazáró (45 perc): about 5-7 problems for a 45-minute test, document_type temazaro.
- Érettségi gyakorló (I. rész): source_kind erettsegi + exam_part \"I.\" only.

When you are done searching, reply with the final JSON only (no tool call).";

const REPAIR_FINAL: &str = "\
Your final answer did not match the required JSON format. Reply with exactly one JSON object that satisfies the schema
(no prose, no tool call). Problems:";

const ROUND_BUDGET_SPENT: &str = "\
The search budget is used up. Do not call any tool. Reply now with the final JSON built only from ids that the
searches above returned.";

/// System prompt (stable prefix: role → branches → presets → output schema).
pub fn composer_system() -> String {
    format!("{COMPOSER_ROLE}{}", schema_instruction(&final_schema()))
}

/// JSON Schema of `search_bank`'s parameters (Gemini `parameters`, OpenAI `function.parameters`, Anthropic
/// `input_schema`).
pub fn search_bank_parameters() -> Value {
    json!({
        "type": "object",
        "properties": {
            "evfolyam": {"type": "integer", "description": "Grade 9-12.", "minimum": 9, "maximum": 12},
            "szint": {"type": "string", "enum": SZINT_CODES},
            "temakor_fo": {"type": "string", "enum": TEMAKOR_CODES, "description": "NAT 2020 branch code."},
            "nehezseg_max": {"type": "integer", "description": "Maximum difficulty 1-5 (★).", "minimum": 1, "maximum": 5},
            "tipus": {"type": "string", "enum": TIPUS_CODES},
            "source_kind": {"type": "string", "enum": SOURCE_KIND_CODES,
                "description": "Strict source filter: erettsegi = past Hungarian final exams only."},
            "exam_year_min": {"type": "integer", "minimum": 1990, "maximum": 2100},
            "exam_year_max": {"type": "integer", "minimum": 1990, "maximum": 2100},
            "exam_part": {"type": "string", "enum": EXAM_PART_CODES, "description": "Érettségi paper part (strict)."},
            "keywords": {"type": "string", "description": "Hungarian keywords, accent-insensitive prefix search."},
            "topic_path": {"type": "array", "items": {"type": "string"},
                "description": "Position in the teacher's topic tree below the NAT branch, outermost first, e.g. [\"Sorozatok\", \"Mértani sorozat\"]. Names must match existing topics; includes all sub-topics. Combine with temakor_fo to pick the branch."},
            "limit": {"type": "integer", "description": "Max results (1-35).", "minimum": 1, "maximum": 35}
        },
        "required": ["limit"]
    })
}

pub fn search_bank_decl() -> ToolDecl {
    ToolDecl {
        name: SEARCH_BANK.to_string(),
        description: "Read-only search of the teacher's local problem bank. Returns up to 35 compact candidates \
                      (id, metadata, source, points, statement preview). All filters are optional and combined \
                      with AND."
            .to_string(),
        parameters: search_bank_parameters(),
    }
}

/// Final answer schema (validated locally).
pub fn final_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "suggested_title": {"type": "string", "minLength": 1},
            "document_type": {"type": "string", "enum": ["gyakorlo", "temazaro"]},
            "selected_ids": {"type": "array", "items": {"type": "integer"}},
            "backup_pool_ids": {"type": "array", "items": {"type": "integer"}},
            "note_hu": {"type": "string", "minLength": 1}
        },
        "required": ["suggested_title", "document_type", "selected_ids", "backup_pool_ids", "note_hu"]
    })
}

fn user_text(input: &ComposeInput) -> String {
    let mut t = format!("TEACHER REQUEST (Hungarian):\n{}\n", input.request_hu.trim());
    if let Some(p) = input.preset {
        t.push_str(&format!("\n{}\n", p.instruction()));
    }
    t
}

/// Runs one tool call; returns the tool result and the candidates it surfaced.
fn execute(
    bank: &dyn BankSearch,
    call: &ToolCall,
) -> Result<(ToolResult, Vec<CandidateSummary>), ComposerError> {
    let result = |content: Value| ToolResult {
        call_id: call.id.clone(),
        name: call.name.clone(),
        content,
    };
    if call.name != SEARCH_BANK {
        return Ok((
            result(json!({"error": format!("unknown tool `{}`; the only tool is `search_bank`", call.name)})),
            Vec::new(),
        ));
    }
    let args = match SearchBankArgs::from_json(&call.args) {
        Ok(a) => a,
        Err(msg) => return Ok((result(json!({"error": msg})), Vec::new())),
    };
    match bank.search(&args) {
        Ok(mut found) => {
            found.truncate(args.limit.min(MAX_RESULTS));
            for c in &mut found {
                c.statement = truncate_statement(&c.statement);
            }
            let mut content = json!({"count": found.len(), "problems": found});
            if found.is_empty() {
                content["hint"] = json!(
                    "No problems match. Relax exactly ONE filter (e.g. evfolyam +/- 1, drop nehezseg_max or keywords) \
                     and search again, and mention it in note_hu."
                );
            }
            Ok((result(content), found))
        }
        Err(BankSearchError::InvalidArgs(msg)) => Ok((result(json!({"error": msg})), Vec::new())),
        Err(BankSearchError::Storage) => Err(ComposerError::Storage),
    }
}

fn ids_of(v: &Value, key: &str) -> Vec<i64> {
    v.get(key)
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_i64).collect())
        .unwrap_or_default()
}

/// The final-answer step after a text turn: done, or one corrective message to send.
enum FinalCheck {
    Done(ComposeOutcome),
    Retry(String),
}

fn check_final(
    turn: &ModelTurn,
    seen: &BTreeMap<i32, u8>,
    corrective_used: bool,
    tool_rounds: u8,
) -> Result<FinalCheck, Option<Vec<String>>> {
    let schema = final_schema();
    let Some(v) = extract_json(&turn.text) else {
        return Err(Some(vec!["the answer is not valid JSON".to_string()]));
    };
    validate(&schema, &v).map_err(Some)?;
    let selected = ids_of(&v, "selected_ids");
    let backup = ids_of(&v, "backup_pool_ids");
    let known = |id: &i64| i32::try_from(*id).ok().filter(|i| seen.contains_key(i));
    let unknown: Vec<i64> = selected
        .iter()
        .chain(backup.iter())
        .filter(|id| known(id).is_none())
        .copied()
        .collect();
    if !unknown.is_empty() && !corrective_used {
        return Ok(FinalCheck::Retry(format!(
            "REJECTED: these ids were never returned by search_bank in this conversation: {unknown:?}. You must not \
             invent ids. Use only ids from the search results above (or search again if rounds remain) and reply \
             with the corrected final JSON."
        )));
    }
    // Drop unknown ids (after the corrective retry) and duplicates.
    let mut used = BTreeSet::new();
    let mut selected_ids: Vec<i32> = selected
        .iter()
        .filter_map(known)
        .filter(|id| used.insert(*id))
        .collect();
    let backup_pool_ids: Vec<i32> = backup
        .iter()
        .filter_map(known)
        .filter(|id| used.insert(*id))
        .collect();
    if selected_ids.is_empty() {
        return Err(None);
    }
    // Easiest → hardest, deterministically (stable: the model's order within one difficulty level).
    selected_ids.sort_by_key(|id| seen.get(id).copied().unwrap_or(u8::MAX));
    let s = |k: &str| {
        v.get(k)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim()
            .to_string()
    };
    let document_type = if s("document_type") == "temazaro" {
        DocumentType::Temazaro
    } else {
        DocumentType::Gyakorlo
    };
    Ok(FinalCheck::Done(ComposeOutcome {
        suggested_title: s("suggested_title"),
        document_type,
        selected_ids,
        backup_pool_ids,
        note_hu: s("note_hu"),
        tool_rounds,
    }))
}

/// Runs the composer loop (Tier 1, `Task::Compose`, thinking MEDIUM, text only). Every model round goes to the same
/// model (pinned after the first answer). Bounded: ≤ [`MAX_TOOL_ROUNDS`] executed tool rounds + one forced answer +
/// one schema repair + one fabrication correction.
pub async fn compose(
    router: &Router,
    bank: &dyn BankSearch,
    input: &ComposeInput,
) -> Result<ComposeOutcome, ComposerError> {
    let mut req = ToolRequest {
        task: Task::Compose,
        system: composer_system(),
        messages: vec![Message::User(vec![Part::Text(user_text(input))])],
        tools: vec![search_bank_decl()],
        choice: ToolChoice::Auto,
        thinking: None,
    };
    let mut pin: Option<Route> = None;
    let mut seen: BTreeMap<i32, u8> = BTreeMap::new();
    let mut tool_rounds: u8 = 0;
    let mut repair_used = false;
    let mut corrective_used = false;
    loop {
        req.choice = if tool_rounds < MAX_TOOL_ROUNDS {
            ToolChoice::Auto
        } else {
            ToolChoice::None
        };
        let resp = router.complete_tools(&req, pin.as_ref()).await?;
        pin.get_or_insert(resp.route);
        let turn = resp.turn;

        if !turn.calls.is_empty() {
            if tool_rounds >= MAX_TOOL_ROUNDS {
                return Err(ComposerError::RoundLimit);
            }
            tool_rounds += 1;
            let mut results = Vec::with_capacity(turn.calls.len());
            for call in &turn.calls {
                let (result, found) = execute(bank, call)?;
                for c in found {
                    seen.insert(c.id, c.nehezseg);
                }
                results.push(result);
            }
            req.messages.push(Message::Model(turn));
            req.messages.push(Message::ToolResults(results));
            if tool_rounds >= MAX_TOOL_ROUNDS {
                req.messages
                    .push(Message::User(vec![Part::Text(ROUND_BUDGET_SPENT.to_string())]));
            }
            continue;
        }

        match check_final(&turn, &seen, corrective_used, tool_rounds) {
            Ok(FinalCheck::Done(outcome)) => return Ok(outcome),
            Ok(FinalCheck::Retry(msg)) => {
                corrective_used = true;
                req.messages.push(Message::Model(turn));
                req.messages.push(Message::User(vec![Part::Text(msg)]));
            }
            Err(Some(errors)) if !repair_used => {
                repair_used = true;
                let msg = format!("{REPAIR_FINAL}\n- {}", errors.join("\n- "));
                req.messages.push(Message::Model(turn));
                req.messages.push(Message::User(vec![Part::Text(msg)]));
            }
            Err(Some(_)) => return Err(ComposerError::Ai(AiError::BadResponse)),
            Err(None) => return Err(ComposerError::NoMatch),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn args_parse_leniently_and_validate_codes() {
        let a = SearchBankArgs::from_json(&json!({"evfolyam": 9.0, "temakor_fo": "geometria", "limit": 99,
            "source_kind": "erettsegi", "exam_part": "I.", "exam_year_min": "2015"}))
        .unwrap();
        assert_eq!(a.evfolyam, Some(9));
        assert_eq!(a.limit, MAX_RESULTS);
        assert_eq!(a.exam_year_min, Some(2015));
        assert_eq!(a.exam_part.as_deref(), Some("I."));
        assert_eq!(
            SearchBankArgs::from_json(&json!({})).unwrap().limit,
            DEFAULT_LIMIT
        );
        assert!(SearchBankArgs::from_json(&json!({"temakor_fo": "trigonometria"})).is_err());
        assert!(SearchBankArgs::from_json(&json!({"evfolyam": 7})).is_err());
    }

    #[test]
    fn topic_path_argument_is_lenient() {
        let a = SearchBankArgs::from_json(&json!({"topic_path": [" Sorozatok ", "", "Mértani sorozat"]}))
            .unwrap();
        assert_eq!(
            a.topic_path,
            Some(vec!["Sorozatok".to_string(), "Mértani sorozat".to_string()])
        );
        let one = SearchBankArgs::from_json(&json!({"topic_path": "Halmazok"})).unwrap();
        assert_eq!(one.topic_path, Some(vec!["Halmazok".to_string()]));
        assert_eq!(
            SearchBankArgs::from_json(&json!({"topic_path": []}))
                .unwrap()
                .topic_path,
            None
        );
        assert_eq!(SearchBankArgs::from_json(&json!({})).unwrap().topic_path, None);
    }

    #[test]
    fn statement_preview_is_cut() {
        let long = "a ".repeat(300);
        let t = truncate_statement(&long);
        assert_eq!(t.chars().count(), STATEMENT_CHARS);
        assert!(t.ends_with('…'));
        assert_eq!(truncate_statement("  rövid   szöveg "), "rövid szöveg");
    }

    #[test]
    fn tool_schema_is_gemini_expressible_and_prompt_lists_branches() {
        assert!(crate::schema::to_gemini_schema(&search_bank_parameters()).is_some());
        let sys = composer_system();
        for code in TEMAKOR_CODES {
            assert!(sys.contains(code));
        }
        assert!(sys.contains("Beugró") && sys.contains("45") && sys.contains("exam_part"));
    }

    #[test]
    fn final_check_rejects_unknown_then_drops() {
        let seen: BTreeMap<i32, u8> = [(1, 3), (2, 1), (3, 2)].into_iter().collect();
        let turn = |v: Value| ModelTurn {
            text: v.to_string(),
            ..ModelTurn::default()
        };
        let answer = json!({"suggested_title": "T", "document_type": "gyakorlo", "selected_ids": [1, 99, 2],
            "backup_pool_ids": [3, 98], "note_hu": "Jegyzet."});
        assert!(matches!(
            check_final(&turn(answer.clone()), &seen, false, 1),
            Ok(FinalCheck::Retry(_))
        ));
        let Ok(FinalCheck::Done(o)) = check_final(&turn(answer), &seen, true, 1) else {
            panic!("expected outcome");
        };
        assert_eq!(
            o.selected_ids,
            vec![2, 1],
            "sorted easiest first, unknown dropped"
        );
        assert_eq!(o.backup_pool_ids, vec![3]);
        let none = json!({"suggested_title": "T", "document_type": "gyakorlo", "selected_ids": [99],
            "backup_pool_ids": [], "note_hu": "x"});
        assert!(matches!(check_final(&turn(none), &seen, true, 1), Err(None)));
    }
}
