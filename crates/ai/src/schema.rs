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

/// Extracts the JSON value from a model answer: the whole text, or the content of a ```json fence, or the outermost
/// `{…}` span. Returns `None` if nothing parses.
pub fn extract_json(text: &str) -> Option<Value> {
    let t = text.trim();
    if let Ok(v) = serde_json::from_str::<Value>(t) {
        return Some(v);
    }
    if let Some(start) = t.find("```") {
        let after = &t[start + 3..];
        let after = after.strip_prefix("json").unwrap_or(after);
        if let Some(end) = after.find("```")
            && let Ok(v) = serde_json::from_str::<Value>(after[..end].trim())
        {
            return Some(v);
        }
    }
    let (s, e) = (t.find('{')?, t.rfind('}')?);
    if e > s {
        serde_json::from_str::<Value>(&t[s..=e]).ok()
    } else {
        None
    }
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
