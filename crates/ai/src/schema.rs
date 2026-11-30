//! Local JSON Schema validation (ADR-009 §3: every structured answer is validated before use) and the per-provider
//! schema dialects.
//!
//! Provider mapping (the local `jsonschema` check against the *original* schema is always the authority):
//!
//! | Provider | Native structured output | Used when |
//! | --- | --- | --- |
//! | Gemini | `responseSchema` (OpenAPI 3.0 subset, see [`to_gemini_schema`]) | schema fully expressible in the subset |
//! | Gemini | `responseJsonSchema` (plain JSON Schema) | otherwise (e.g. free-form objects such as diagram specs) |
//! | OpenAI-compatible | `response_format: json_schema, strict: true` ([`to_openai_strict`]) | every object closed & all props required |
//! | OpenAI-compatible | `response_format: json_object` + schema in the system prompt | otherwise, or after the host 400s on `json_schema` |
//! | Anthropic | `output_config.format: json_schema` ([`to_anthropic_schema`]) | no free-form objects |
//! | Anthropic | schema in the system prompt | otherwise |

use serde_json::{Map, Value, json};

// ------------------------------------------------------------------ robust parsing of model answers (ADR-017)

/// LaTeX commands whose first letter collides with a JSON escape (`\b \f \n \r \t`). A model that writes `"\frac"`
/// inside a JSON string produces a *valid* string with a form feed + `rac`; these lists let us recognize and undo
/// exactly those cases (the whole letter run after the escape must be a known command).
const LATEX_B: &[&str] = &[
    "b",
    "backslash",
    "bar",
    "because",
    "begin",
    "beta",
    "bf",
    "big",
    "bigcap",
    "bigcup",
    "bigg",
    "biggl",
    "biggr",
    "bigl",
    "bigr",
    "binom",
    "blacksquare",
    "bmod",
    "bot",
    "boxed",
    "breve",
    "bullet",
];
const LATEX_F: &[&str] = &["fbox", "flat", "forall", "frac", "frown", "footnotesize"];
const LATEX_N: &[&str] = &[
    "nabla",
    "natural",
    "ne",
    "nearrow",
    "neg",
    "neq",
    "newline",
    "nexists",
    "ngeq",
    "ni",
    "nleq",
    "nmid",
    "nolimits",
    "not",
    "notin",
    "nparallel",
    "nsubseteq",
    "nu",
];
const LATEX_R: &[&str] = &[
    "rangle",
    "rbrace",
    "rbrack",
    "rceil",
    "rfloor",
    "rho",
    "right",
    "rightarrow",
    "rightleftharpoons",
    "rm",
    "rvert",
    "rVert",
];
const LATEX_T: &[&str] = &[
    "tan",
    "tanh",
    "tau",
    "tbinom",
    "text",
    "textbf",
    "textit",
    "textnormal",
    "textrm",
    "textstyle",
    "texttt",
    "textup",
    "tfrac",
    "tg",
    "therefore",
    "theta",
    "thinspace",
    "tilde",
    "times",
    "to",
    "top",
    "triangle",
    "triangleleft",
    "triangleright",
];

/// Whether `\<letter><rest>` (where `<letter>` is one of the JSON escape letters) is a LaTeX command we know.
fn is_latex_command(letter: char, rest: &str) -> bool {
    let list = match letter {
        'b' => LATEX_B,
        'f' => LATEX_F,
        'n' => LATEX_N,
        'r' => LATEX_R,
        't' => LATEX_T,
        _ => return false,
    };
    let name = format!("{letter}{rest}");
    list.contains(&name.as_str())
}

/// Every LaTeX command name the doubled-backslash repair may restore (`\\frac` → `\frac`).
fn is_any_latex_command(name: &str) -> bool {
    let Some(first) = name.chars().next() else {
        return false;
    };
    if is_latex_command(first, &name[first.len_utf8()..]) {
        return true;
    }
    hm_math_core::symbols::lookup(name).is_some()
        || hm_math_core::symbols::is_function(name)
        || matches!(
            name,
            "sqrt"
                | "operatorname"
                | "cdot"
                | "le"
                | "ge"
                | "leq"
                | "geq"
                | "pm"
                | "mp"
                | "circ"
                | "infty"
                | "left"
                | "mathbb"
                | "vec"
                | "overrightarrow"
                | "overline"
                | "dfrac"
                | "approx"
                | "in"
                | "cup"
                | "cap"
                | "emptyset"
                | "angle"
                | "degree"
                | "ldots"
                | "dots"
                | "cdots"
                | "quad"
                | "qquad"
                | "sin"
                | "cos"
                | "log"
                | "lg"
                | "ln"
                | "ctg"
                | "cot"
                | "lim"
                | "sum"
                | "prod"
                | "int"
                | "mid"
                | "parallel"
                | "perp"
                | "sim"
                | "equiv"
                | "subset"
                | "subseteq"
                | "setminus"
                | "lvert"
                | "lfloor"
                | "lceil"
                | "langle"
                | "hat"
                | "dot"
                | "widehat"
                | "displaystyle"
                | "mathrm"
                | "mathbf"
                | "Rightarrow"
                | "Leftrightarrow"
                | "Leftarrow"
                | "leftarrow"
                | "leftrightarrow"
                | "uparrow"
                | "downarrow"
                | "underline"
                | "underbrace"
                | "overbrace"
                | "colon"
                | "div"
                | "%"
        )
}

fn escape_letter(c: char) -> Option<char> {
    Some(match c {
        '\u{8}' => 'b',
        '\u{c}' => 'f',
        '\n' => 'n',
        '\r' => 'r',
        '\t' => 't',
        _ => return None,
    })
}

/// Pre-parse repair of the raw answer text. Inside JSON string literals:
/// * invalid escapes (`\c`, `\s`, `\l`, `\{`, `\,` …, and `\u` without four hex digits) become `\\x` — otherwise the
///   whole answer is unparsable;
/// * `\b \f \n \r \t` directly followed by letters that complete a known LaTeX command (`\frac`, `\text`, `\beta`,
///   `\neq`, `\right`) become `\\…` (a literal backslash). A `\n` is only repaired inside `$…$` math or in a string
///   without any `$` (pure formula fields), because a real line break followed by prose is legitimate.
///
/// Text outside string literals is copied unchanged. Idempotent on already valid LaTeX-in-JSON.
pub fn repair_json_text(raw: &str) -> String {
    let chars: Vec<char> = raw.chars().collect();
    let mut out = String::with_capacity(raw.len() + 16);
    let mut i = 0;
    let mut in_str = false;
    let mut in_math = false;
    let mut string_has_dollar = false;
    while i < chars.len() {
        let c = chars[i];
        if !in_str {
            out.push(c);
            if c == '"' {
                in_str = true;
                in_math = false;
                // Look ahead to the closing quote to know whether the string contains math delimiters.
                let mut j = i + 1;
                string_has_dollar = false;
                while j < chars.len() {
                    match chars[j] {
                        '\\' => j += 1,
                        '"' => break,
                        '$' => string_has_dollar = true,
                        _ => {}
                    }
                    j += 1;
                }
            }
            i += 1;
            continue;
        }
        match c {
            '"' => {
                in_str = false;
                out.push(c);
                i += 1;
            }
            '$' => {
                in_math = !in_math;
                out.push(c);
                i += 1;
            }
            '\\' => {
                let Some(&next) = chars.get(i + 1) else {
                    out.push_str("\\\\");
                    i += 1;
                    continue;
                };
                let run: String = chars[i + 2..]
                    .iter()
                    .take_while(|c| c.is_ascii_alphabetic())
                    .collect();
                match next {
                    '"' | '\\' | '/' => {
                        out.push(c);
                        out.push(next);
                        i += 2;
                    }
                    'b' | 'f' | 'r' | 't' => {
                        if is_latex_command(next, &run) {
                            out.push_str("\\\\");
                        } else {
                            out.push('\\');
                        }
                        out.push(next);
                        i += 2;
                    }
                    'n' => {
                        if is_latex_command('n', &run) && (in_math || !string_has_dollar) {
                            out.push_str("\\\\");
                        } else {
                            out.push('\\');
                        }
                        out.push(next);
                        i += 2;
                    }
                    'u' => {
                        let hex = chars
                            .get(i + 2..i + 6)
                            .is_some_and(|h| h.iter().all(char::is_ascii_hexdigit));
                        out.push_str(if hex { "\\" } else { "\\\\" });
                        out.push('u');
                        i += 2;
                    }
                    _ => {
                        // Invalid JSON escape: a LaTeX command (`\cdot`, `\sqrt`, `\{`, `\,`).
                        out.push_str("\\\\");
                        i += 1;
                    }
                }
            }
            // Raw control characters inside strings are invalid JSON; keep them as escapes.
            '\n' => {
                out.push_str("\\n");
                i += 1;
            }
            '\r' => {
                out.push_str("\\r");
                i += 1;
            }
            '\t' => {
                out.push_str("\\t");
                i += 1;
            }
            _ => {
                out.push(c);
                i += 1;
            }
        }
    }
    out
}

/// Post-parse repair of every string in `v` (also for answers a vendor parsed for us, e.g. Gemini `functionCall`
/// arguments): a control character (`\u{8} \u{c} \n \r \t`) directly followed by letters that complete a known LaTeX
/// command becomes a backslash (`\u{c}rac` → `\frac`; `\n` only in math or `$`-free strings), and an over-escaped
/// `\\frac` (two backslashes before a known command) becomes `\frac`. Returns the number of repairs.
pub fn repair_latex_controls(v: &mut Value) -> usize {
    match v {
        Value::String(s) => {
            let (fixed, n) = repair_string(s);
            if n > 0 {
                *s = fixed;
            }
            n
        }
        Value::Array(a) => a.iter_mut().map(repair_latex_controls).sum(),
        Value::Object(o) => o.values_mut().map(repair_latex_controls).sum(),
        _ => 0,
    }
}

fn repair_string(s: &str) -> (String, usize) {
    let has_dollar = s.contains('$');
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut n = 0;
    let mut in_math = false;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '$' {
            in_math = !in_math;
        }
        let run: String = chars[i + 1..]
            .iter()
            .take_while(|c| c.is_ascii_alphabetic())
            .collect();
        if let Some(letter) = escape_letter(c)
            && is_latex_command(letter, &run)
            && (letter != 'n' || in_math || !has_dollar)
        {
            out.push('\\');
            out.push(letter);
            n += 1;
            i += 1;
            continue;
        }
        // Over-escaped line break: a literal `\n` (backslash + n) that does not start a LaTeX command (`\neq`, `\nu`)
        // is what a model writes when it doubles *every* backslash, including the JSON `\n` escape.
        if c == '\\'
            && chars.get(i + 1) == Some(&'n')
            && (i == 0 || chars[i - 1] != '\\')
            && !is_any_latex_command(&run)
        {
            out.push('\n');
            n += 1;
            i += 2;
            continue;
        }
        if c == '\\' && chars.get(i + 1) == Some(&'\\') && (in_math || !has_dollar) {
            let name: String = chars[i + 2..]
                .iter()
                .take_while(|c| c.is_ascii_alphabetic())
                .collect();
            if !name.is_empty() && is_any_latex_command(&name) {
                out.push('\\');
                n += 1;
                i += 2;
                continue;
            }
        }
        out.push(c);
        i += 1;
    }
    (out, n)
}

/// Why a model answer could not be turned into JSON. Stable codes (debug log, repair prompt), never shown raw.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseFailure {
    /// No `{…}` / `[…]` value found at all (prose, refusal, empty).
    NoJson,
    /// A JSON-looking span was found but stays unparsable after the repairs; `detail` is serde's message.
    Invalid { detail: String },
}

impl ParseFailure {
    pub fn code(&self) -> &'static str {
        match self {
            ParseFailure::NoJson => "no_json",
            ParseFailure::Invalid { .. } => "invalid_json",
        }
    }

    /// English sentence for the repair request.
    pub fn detail_en(&self) -> String {
        match self {
            ParseFailure::NoJson => "the answer contains no JSON object".into(),
            ParseFailure::Invalid { detail } => format!(
                "the answer is not valid JSON ({detail}); inside JSON strings every LaTeX backslash must be written \
                 twice, e.g. \"$\\\\frac{{1}}{{2}}$\""
            ),
        }
    }
}

/// Candidate JSON spans of an answer, best first: the whole text, every ``` fence, the outermost `{…}` span.
fn json_candidates(text: &str) -> Vec<&str> {
    let t = text.trim().trim_start_matches('\u{feff}');
    let mut out = vec![t];
    let mut rest = t;
    while let Some(start) = rest.find("```") {
        let after = &rest[start + 3..];
        let body_start = after.find('\n').map_or(0, |n| n + 1);
        let lang = after[..body_start].trim();
        let body = if lang.chars().all(|c| c.is_ascii_alphanumeric()) {
            &after[body_start..]
        } else {
            after
        };
        match body.find("```") {
            Some(end) => {
                out.push(body[..end].trim());
                rest = &body[end + 3..];
            }
            None => {
                out.push(body.trim());
                break;
            }
        }
    }
    if let (Some(s), Some(e)) = (t.find('{'), t.rfind('}'))
        && e > s
    {
        out.push(&t[s..=e]);
    }
    out
}

/// The one place where a model answer becomes JSON (ADR-017): strips code fences and surrounding prose, repairs
/// LaTeX-in-JSON escapes before parsing ([`repair_json_text`]) and control characters after parsing
/// ([`repair_latex_controls`]). Never panics.
pub fn parse_model_json(text: &str) -> Result<Value, ParseFailure> {
    let mut first_err: Option<String> = None;
    for cand in json_candidates(text) {
        if !(cand.starts_with('{') || cand.starts_with('[')) {
            continue;
        }
        let parsed = serde_json::from_str::<Value>(&repair_json_text(cand))
            .or_else(|_| serde_json::from_str::<Value>(cand));
        match parsed {
            Ok(mut v) => {
                repair_latex_controls(&mut v);
                return Ok(v);
            }
            Err(e) => {
                first_err.get_or_insert_with(|| e.to_string());
            }
        }
    }
    Err(match first_err {
        Some(detail) => ParseFailure::Invalid { detail },
        None => ParseFailure::NoJson,
    })
}

/// Drops top-level keys a closed schema (`additionalProperties: false`) does not declare. Hosts without a strict mode
/// (live: `deepseek-flash`) add empty extras such as `"figures": {}`; nothing reads them, so they are not worth a
/// repair round trip. Returns the dropped key names.
pub fn prune_undeclared(schema: &Value, v: &mut Value) -> Vec<String> {
    let closed = schema.get("additionalProperties") == Some(&Value::Bool(false));
    let (Some(props), Some(obj)) = (
        schema.get("properties").and_then(Value::as_object),
        v.as_object_mut(),
    ) else {
        return Vec::new();
    };
    if !closed {
        return Vec::new();
    }
    let extra: Vec<String> = obj.keys().filter(|k| !props.contains_key(*k)).cloned().collect();
    for k in &extra {
        obj.remove(k);
    }
    extra
}

/// Extracts the JSON value from a model answer (see [`parse_model_json`]). Returns `None` if nothing parses.
pub fn extract_json(text: &str) -> Option<Value> {
    parse_model_json(text).ok()
}

/// Validates `instance` against `schema`. `Err` carries up to 8 human-readable error lines (English, fed back to the
/// model in the repair retry; never shown to the teacher). An invalid schema is reported as an error too.
pub fn validate(schema: &Value, instance: &Value) -> Result<(), Vec<String>> {
    let validator = match jsonschema::validator_for(schema) {
        Ok(v) => v,
        Err(e) => return Err(vec![format!("internal schema error: {e}")]),
    };
    let errors: Vec<String> = validator
        .iter_errors(instance)
        .take(8)
        .map(|e| {
            let path = e.instance_path().to_string();
            let path = if path.is_empty() { "/".to_string() } else { path };
            format!("at {path}: {e}")
        })
        .collect();
    if errors.is_empty() { Ok(()) } else { Err(errors) }
}

fn type_names(schema: &Map<String, Value>) -> Vec<&str> {
    match schema.get("type") {
        Some(Value::String(s)) => vec![s.as_str()],
        Some(Value::Array(a)) => a.iter().filter_map(Value::as_str).collect(),
        _ => Vec::new(),
    }
}

/// True for schemas that accept arbitrary JSON objects/values (`{}`, `{"type":"object"}` without `properties`, or
/// objects with open `additionalProperties`). These cannot be expressed by strict provider modes.
pub fn is_free_form(schema: &Value) -> bool {
    let Some(obj) = schema.as_object() else {
        return true;
    };
    let types = type_names(obj);
    if types.is_empty() {
        return !(obj.contains_key("anyOf")
            || obj.contains_key("oneOf")
            || obj.contains_key("enum")
            || obj.contains_key("const"));
    }
    if types.contains(&"object") {
        let no_props = obj
            .get("properties")
            .and_then(Value::as_object)
            .is_none_or(Map::is_empty);
        let open_extra = matches!(
            obj.get("additionalProperties"),
            Some(Value::Object(_)) | Some(Value::Bool(true))
        );
        return no_props || open_extra;
    }
    false
}

/// True if any sub-schema is free-form.
pub fn contains_free_form(schema: &Value) -> bool {
    if is_free_form(schema) {
        return true;
    }
    children(schema).iter().any(|c| contains_free_form(c))
}

fn children(schema: &Value) -> Vec<&Value> {
    let mut out = Vec::new();
    let Some(obj) = schema.as_object() else {
        return out;
    };
    if let Some(props) = obj.get("properties").and_then(Value::as_object) {
        out.extend(props.values());
    }
    if let Some(items) = obj.get("items")
        && items.is_object()
    {
        out.push(items);
    }
    for k in ["anyOf", "oneOf", "allOf"] {
        if let Some(arr) = obj.get(k).and_then(Value::as_array) {
            out.extend(arr.iter());
        }
    }
    out
}

/// JSON Schema → Gemini `responseSchema` (OpenAPI 3.0 subset). `None` if the schema is not expressible, in which case
/// the adapter sends the original as `responseJsonSchema`.
///
/// Mapping: `type` → upper-case enum (`OBJECT`, `ARRAY`, `STRING`, `INTEGER`, `NUMBER`, `BOOLEAN`);
/// `type: [T, "null"]` → `type: T, nullable: true`; `const: "x"` → `enum: ["x"]`; `oneOf` → `anyOf`; kept as-is:
/// `properties`, `required`, `items`, `enum` (strings only), `description`, `format`, `minItems`, `maxItems`,
/// `minimum`, `maximum`, `anyOf`; `propertyOrdering` is added from the property order; dropped: `$schema`, `title`,
/// `additionalProperties: false`, `default`, `examples`, string length/pattern constraints. Free-form objects,
/// non-string enums/consts, `allOf` and `$ref` make the schema inexpressible.
pub fn to_gemini_schema(schema: &Value) -> Option<Value> {
    let obj = schema.as_object()?;
    if is_free_form(schema) || obj.contains_key("$ref") || obj.contains_key("allOf") {
        return None;
    }
    let mut out = Map::new();
    let mut types: Vec<&str> = type_names(obj);
    let nullable = types.contains(&"null");
    types.retain(|t| *t != "null");
    match types.as_slice() {
        [] => {}
        [t] => {
            let up = match *t {
                "object" => "OBJECT",
                "array" => "ARRAY",
                "string" => "STRING",
                "integer" => "INTEGER",
                "number" => "NUMBER",
                "boolean" => "BOOLEAN",
                _ => return None,
            };
            out.insert("type".into(), json!(up));
        }
        _ => return None,
    }
    if nullable {
        out.insert("nullable".into(), json!(true));
    }
    for (k, v) in obj {
        match k.as_str() {
            "type"
            | "$schema"
            | "title"
            | "default"
            | "examples"
            | "additionalProperties"
            | "minLength"
            | "maxLength"
            | "pattern" => {}
            "description" | "format" | "minItems" | "maxItems" | "minimum" | "maximum" | "required" => {
                out.insert(k.clone(), v.clone());
            }
            "enum" => {
                if !v.as_array()?.iter().all(Value::is_string) {
                    return None;
                }
                out.insert("enum".into(), v.clone());
            }
            "const" => {
                if !v.is_string() {
                    return None;
                }
                out.insert("enum".into(), json!([v]));
                if !out.contains_key("type") {
                    out.insert("type".into(), json!("STRING"));
                }
            }
            "properties" => {
                let props = v.as_object()?;
                let mut conv = Map::new();
                let mut order = Vec::new();
                for (name, sub) in props {
                    conv.insert(name.clone(), to_gemini_schema(sub)?);
                    order.push(json!(name));
                }
                out.insert("properties".into(), Value::Object(conv));
                out.insert("propertyOrdering".into(), Value::Array(order));
            }
            "items" => {
                out.insert("items".into(), to_gemini_schema(v)?);
            }
            "anyOf" | "oneOf" => {
                let arr = v.as_array()?;
                let conv: Option<Vec<Value>> = arr.iter().map(to_gemini_schema).collect();
                out.insert("anyOf".into(), Value::Array(conv?));
            }
            _ => return None,
        }
    }
    Some(Value::Object(out))
}

/// Keywords structured-output modes reject or ignore; enforced locally instead.
const UNSUPPORTED_STRICT: &[&str] = &[
    "minimum",
    "maximum",
    "exclusiveMinimum",
    "exclusiveMaximum",
    "multipleOf",
    "minLength",
    "maxLength",
    "minItems",
    "maxItems",
    "uniqueItems",
    "$schema",
    "default",
    "examples",
];

fn close_objects(schema: &Value, require_all: bool) -> Option<Value> {
    if is_free_form(schema) {
        return None;
    }
    let obj = schema.as_object()?;
    let mut out = Map::new();
    for (k, v) in obj {
        if UNSUPPORTED_STRICT.contains(&k.as_str()) {
            continue;
        }
        let nv = match k.as_str() {
            "properties" => {
                let mut conv = Map::new();
                for (name, sub) in v.as_object()? {
                    conv.insert(name.clone(), close_objects(sub, require_all)?);
                }
                Value::Object(conv)
            }
            "items" => close_objects(v, require_all)?,
            "anyOf" | "oneOf" | "allOf" => {
                let conv: Option<Vec<Value>> = v
                    .as_array()?
                    .iter()
                    .map(|s| close_objects(s, require_all))
                    .collect();
                Value::Array(conv?)
            }
            _ => v.clone(),
        };
        out.insert(k.clone(), nv);
    }
    if type_names(obj).contains(&"object") {
        out.insert("additionalProperties".into(), json!(false));
        if require_all {
            let props: Vec<&String> = obj.get("properties").and_then(Value::as_object)?.keys().collect();
            let required: Vec<&str> = obj
                .get("required")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(Value::as_str).collect())
                .unwrap_or_default();
            if !props.iter().all(|p| required.contains(&p.as_str())) {
                return None;
            }
        }
    }
    Some(Value::Object(out))
}

/// OpenAI `strict: true` dialect: every object closed and every property required. `None` → use `json_object`.
pub fn to_openai_strict(schema: &Value) -> Option<Value> {
    close_objects(schema, true)
}

/// Anthropic `output_config.format` dialect: `additionalProperties: false` on every object, numeric/string/array
/// constraints stripped (validated locally). `None` for free-form objects → schema goes into the system prompt.
pub fn to_anthropic_schema(schema: &Value) -> Option<Value> {
    close_objects(schema, false)
}

/// System-prompt suffix used when a provider cannot enforce the schema natively.
pub fn schema_instruction(schema: &Value) -> String {
    format!(
        "\n\nOUTPUT FORMAT: respond with exactly one JSON object (no prose, no code fence) that validates against this \
         JSON Schema:\n{schema}"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Value {
        json!({
            "type": "object",
            "properties": {
                "a": {"type": "string", "minLength": 1},
                "b": {"type": ["string", "null"]},
                "c": {"type": "array", "items": {"type": "integer"}, "minItems": 1},
                "d": {"const": "fixed"}
            },
            "required": ["a", "b", "c", "d"]
        })
    }

    #[test]
    fn latex_escapes_that_are_valid_json_are_restored() {
        // What a model writes when it forgets to double the backslashes: valid JSON, wrong content.
        let raw = r#"{"s": "Oldd meg: $\frac{1}{2}x \neq \beta$, ahol $\text{cm}$ és $a \times b \right)$"}"#;
        let v = parse_model_json(raw).unwrap();
        assert_eq!(
            v["s"],
            r"Oldd meg: $\frac{1}{2}x \neq \beta$, ahol $\text{cm}$ és $a \times b \right)$"
        );
    }

    #[test]
    fn invalid_latex_escapes_become_parsable() {
        let raw = r#"{"e": "x \cdot \sqrt{2} \le 3 \{1; 2\} \, \lg \underline{u}", "ok": "\u00e9"}"#;
        assert!(serde_json::from_str::<Value>(raw).is_err());
        let v = parse_model_json(raw).unwrap();
        assert_eq!(v["e"], r"x \cdot \sqrt{2} \le 3 \{1; 2\} \, \lg \underline{u}");
        assert_eq!(v["ok"], "é");
    }

    #[test]
    fn real_line_breaks_in_prose_survive() {
        // `\n` + "a)" is a genuine sub-part line break; `\n` + "egyenlet" is not a command; `\n` + "e" in prose too.
        let raw = r#"{"s": "Oldd meg!\na) $x = 1$\negyenlet\ne\nnábla", "f": "x \neq 2"}"#;
        let v = parse_model_json(raw).unwrap();
        assert_eq!(v["s"], "Oldd meg!\na) $x = 1$\negyenlet\ne\nnábla");
        // A pure formula field (no `$`): `\neq` is the command.
        assert_eq!(v["f"], r"x \neq 2");
    }

    #[test]
    fn correctly_escaped_answers_are_unchanged() {
        let good = json!({"s": "Legyen $\\frac{3}{4}$ és $\\text{ cm}$.\n\nb) $\\sqrt{2}$", "n": 3});
        let text = good.to_string();
        assert_eq!(repair_json_text(&text), text);
        assert_eq!(parse_model_json(&text).unwrap(), good);
    }

    #[test]
    fn post_parse_control_characters_and_double_backslashes() {
        let mut v =
            json!({"a": "\u{c}rac{1}{2}", "b": ["$\u{9}ext{ cm}$"], "c": "$\\\\sqrt{2}$", "d": "sor\nalatt"});
        assert_eq!(repair_latex_controls(&mut v), 3);
        assert_eq!(v["a"], r"\frac{1}{2}");
        assert_eq!(v["b"][0], r"$\text{ cm}$");
        assert_eq!(v["c"], r"$\sqrt{2}$");
        assert_eq!(v["d"], "sor\nalatt");
    }

    #[test]
    fn over_escaped_line_breaks_become_line_breaks() {
        // Recorded from gemini-4-hydrogen (2026-11-30): the JSON had `\\\\n` for every paragraph break.
        let raw =
            r#"{"s": "Adott az $f(x) = -2x + 5$ függvény.\\n\\na) Töltsd ki!\\nb) $x \\neq 1$, $\\nu$"}"#;
        let v = parse_model_json(raw).unwrap();
        assert_eq!(
            v["s"],
            "Adott az $f(x) = -2x + 5$ függvény.\n\na) Töltsd ki!\nb) $x \\neq 1$, $\\nu$"
        );
    }

    #[test]
    fn undeclared_top_level_keys_are_pruned_only_for_closed_schemas() {
        let closed = json!({"type": "object", "properties": {"a": {"type": "string"}}, "required": ["a"],
            "additionalProperties": false});
        let mut v = json!({"a": "x", "figures": {}});
        assert_eq!(prune_undeclared(&closed, &mut v), vec!["figures".to_string()]);
        assert_eq!(v, json!({"a": "x"}));
        let open = json!({"type": "object", "properties": {"a": {"type": "string"}}});
        let mut v = json!({"a": "x", "b": 1});
        assert!(prune_undeclared(&open, &mut v).is_empty());
    }

    #[test]
    fn fences_prose_and_failures() {
        assert_eq!(
            parse_model_json("Íme:\n```json\n{\"x\": \"\\frac{1}{2}\"}\n```\nKész.").unwrap(),
            json!({"x": r"\frac{1}{2}"})
        );
        assert_eq!(parse_model_json("Sajnos nem tudom."), Err(ParseFailure::NoJson));
        assert!(matches!(
            parse_model_json("{\"x\": [1, 2"),
            Err(ParseFailure::Invalid { .. })
        ));
        // Raw newlines inside strings (invalid JSON) are tolerated.
        assert_eq!(
            parse_model_json("{\"x\": \"a\nb\"}").unwrap(),
            json!({"x": "a\nb"})
        );
    }

    #[test]
    fn extract_json_variants() {
        assert_eq!(extract_json(r#"{"x":1}"#), Some(json!({"x":1})));
        assert_eq!(extract_json("```json\n{\"x\":2}\n```"), Some(json!({"x":2})));
        assert_eq!(extract_json("Here: {\"x\":3} done"), Some(json!({"x":3})));
        assert_eq!(extract_json("nope"), None);
    }

    #[test]
    fn validate_reports_paths() {
        let s = sample();
        assert!(validate(&s, &json!({"a":"x","b":null,"c":[1],"d":"fixed"})).is_ok());
        let errs = validate(&s, &json!({"a":"x","b":null,"c":["no"],"d":"fixed"})).unwrap_err();
        assert!(errs[0].contains("/c/0"), "{errs:?}");
    }

    #[test]
    fn gemini_mapping() {
        let g = to_gemini_schema(&sample()).unwrap();
        assert_eq!(g["type"], "OBJECT");
        assert_eq!(g["properties"]["b"]["nullable"], true);
        assert_eq!(g["properties"]["b"]["type"], "STRING");
        assert_eq!(g["properties"]["c"]["items"]["type"], "INTEGER");
        assert_eq!(g["properties"]["d"]["enum"], json!(["fixed"]));
        assert!(g["properties"]["a"].get("minLength").is_none());
        assert!(g["propertyOrdering"].is_array());
        assert!(to_gemini_schema(&json!({"type":"object","properties":{"p":{"type":"object"}}})).is_none());
    }

    #[test]
    fn strict_dialects() {
        let o = to_openai_strict(&sample()).unwrap();
        assert_eq!(o["additionalProperties"], false);
        assert!(o["properties"]["c"].get("minItems").is_none());
        let optional = json!({"type":"object","properties":{"a":{"type":"string"}}});
        assert!(to_openai_strict(&optional).is_none());
        assert!(to_anthropic_schema(&optional).is_some());
        let free = json!({"type":"object","properties":{"spec":{"type":"object"}}});
        assert!(to_anthropic_schema(&free).is_none());
        assert!(contains_free_form(&free));
        assert!(!contains_free_form(&sample()));
    }
}
