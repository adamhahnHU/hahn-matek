//! How an AI variant may change each parametric figure (ADR-032).
//!
//! ADR-017 hands a figure to the model as its *leaves*: every number and label with an exact type, the structure
//! fixed by construction. That is the most reliable channel, but it cannot add a bar to a chart, a vertex to a
//! graph, a count to an empty Venn region or a branch to a tree, so a variant whose new data needs one of those kept
//! the old picture. A figure can therefore also travel **whole** ([`EditLevel::Full`]): the model returns the
//! complete spec of the same kind as JSON text, guided by the kind's type reference (generated from the ts-rs
//! declarations by [`crate::figure_redraw::kind_reference`], so every drawing feature of the kind is available and
//! the reference never drifts from the code).
//!
//! The whole figure is a JSON *string* in the answer schema, not a free-form object: one free-form object anywhere
//! downgrades the whole variant request (Gemini answers it with `{}`, strict modes switch off; ADR-017 §2).
//!
//! What may not change is what makes the figure the *same type of question*: [`structure_signature`] per kind (the
//! function types of a graph plot, the chart type, the Venn set count and shading, the tree's depth …). A whole
//! figure whose signature differs from the original's is rejected and fed back like any other failed check.

use serde_json::{Map, Value, json};

use crate::pipeline::MutationMode;

/// How one figure is handed to the variant model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EditLevel {
    /// Exact per-leaf schema; the structure stays by construction (ADR-017 §2).
    Leaves,
    /// The complete spec of the same kind as JSON text, checked against [`structure_signature`].
    Full,
}

/// The single policy table. Triangles and solids always go as leaves: every field that is not structure is already
/// a leaf. „Számok cseréje” keeps the wording, so only kinds whose *size* is problem data (the number of values of a
/// data set, the vertices and edges of a graph) go whole; „Új szöveges keret” may need any feature of the kind.
pub(crate) fn edit_level(kind: &str, mode: MutationMode) -> EditLevel {
    match (kind, mode) {
        ("triangle" | "shape", _) => EditLevel::Leaves,
        ("chart" | "graph", _) => EditLevel::Full,
        (_, MutationMode::StoryAndNumbers) => EditLevel::Full,
        (_, MutationMode::NumbersOnly) => EditLevel::Leaves,
    }
}

/// Answer schema of a whole figure: JSON text.
pub(crate) fn full_schema() -> Value {
    json!({"type": "string"})
}

/// The prompt block of one whole figure. The type reference is sent separately, once per kind
/// ([`type_references`]).
pub(crate) fn full_prompt(key: &str, id: &str, kind: &str, spec: &Value) -> String {
    let mut current = spec.clone();
    if let Some(m) = current.as_object_mut() {
        m.remove("kind");
    }
    format!(
        "\nFIGURE `{key}` = diagram `{id}` ({kind}, shown where the statement has ![...](diagram:{id})). Return under \
         figures.{key} the COMPLETE figure of your version as JSON TEXT: one string holding a JSON object of the \
         `{kind}` type reference below, without `kind` (quotes inside the string escaped as \\\"). Start from the \
         current figure and change everything your version needs; you may use every field of the type (add or \
         remove data, points, bars, vertices, edges, branches, region texts), but {}. Current figure:\n{}\n",
        keep_rule(kind),
        current
    )
}

/// What a whole figure of `kind` must keep, for the prompt (mirrors [`structure_signature`]).
fn keep_rule(kind: &str) -> &'static str {
    match kind {
        "coordinate" => {
            "keep the same function types in the same order (a line stays a line, a parabola a parabola, a curve \
             through points a curve through points)"
        }
        "venn" => "keep the number of sets, the layout and the shaded regions",
        "number_line" => {
            "keep the number of intervals and of marked points, the student-draws setting and the number of blank labels"
        }
        "chart" => {
            "keep the chart type, the number of series, the student-draws setting and which data fields are used \
             (categories and series, raw data, points or five numbers)"
        }
        "graph" => {
            "keep whether the edges are directed, the student-draws setting and whether degrees are shown"
        }
        "geometry" => {
            "keep the same drawn objects (the same number of polygons, circles, segments, angle marks …) and the \
             number of blank labels; positions and labels may change"
        }
        "tree" => "keep the depth of the tree and whether the leaf products are printed",
        _ => "keep its structure",
    }
}

/// The type references of the kinds that travel whole, once each.
pub(crate) fn type_references<'a>(kinds: impl IntoIterator<Item = &'a str>) -> String {
    let mut seen = Vec::new();
    let mut out = String::new();
    for kind in kinds {
        if seen.contains(&kind) {
            continue;
        }
        seen.push(kind);
        if let Some(r) = crate::figure_redraw::kind_reference(kind) {
            out.push_str(&format!(
                "\nTYPE REFERENCE of `{kind}` figures (TypeScript; `?` = optional field):\n{r}\n"
            ));
        }
    }
    out
}

/// Reads the model's whole figure (JSON text; an object is accepted as well) onto the original's kind. Top-level
/// fields the model left out keep the original's value. `Err` = English reason for the model.
pub(crate) fn apply_full(key: &str, original: &Value, answer: Option<&Value>) -> Result<Value, String> {
    let parsed = match answer {
        Some(Value::String(text)) => crate::schema::parse_model_json(text).map_err(|e| {
            format!("`figures.{key}` is not valid JSON text of the figure ({e:?}); return one JSON object as a string")
        })?,
        Some(v @ Value::Object(_)) => v.clone(),
        _ => return Err(format!("`figures.{key}` is missing")),
    };
    let Value::Object(mut new) = parsed else {
        return Err(format!(
            "`figures.{key}` must hold one JSON object (the whole figure)"
        ));
    };
    let Some(orig) = original.as_object() else {
        return Err(format!("`figures.{key}`: the original figure is not an object"));
    };
    for (k, v) in orig {
        if !new.contains_key(k) {
            new.insert(k.clone(), v.clone());
        }
    }
    new.insert("kind".into(), orig.get("kind").cloned().unwrap_or(Value::Null));
    let mut out = Value::Object(new);
    comma_labels(&mut out);
    Ok(out)
}

/// Plain-text labels get the Hungarian decimal comma (`2.5 cm` → `2,5 cm`); ids, tags and numbers are untouched.
fn comma_labels(v: &mut Value) {
    fn comma(s: &str) -> String {
        let chars: Vec<char> = s.chars().collect();
        chars
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let between = i > 0
                    && i + 1 < chars.len()
                    && chars[i - 1].is_ascii_digit()
                    && chars[i + 1].is_ascii_digit();
                if *c == '.' && between { ',' } else { *c }
            })
            .collect()
    }
    const LABELS: &[&str] = &[
        "label",
        "labels",
        "side_labels",
        "angle_labels",
        "vertex_labels",
        "set_labels",
        "universe_label",
        "region_texts",
        "categories",
        "x_title",
        "y_title",
        "name",
        "prob",
        "result",
        "root",
    ];
    fn walk(v: &mut Value, in_label: bool) {
        match v {
            Value::String(s) if in_label => *s = comma(s),
            Value::Array(a) => a.iter_mut().for_each(|x| walk(x, in_label)),
            Value::Object(m) => {
                for (k, x) in m.iter_mut() {
                    walk(x, in_label || LABELS.contains(&k.as_str()));
                }
            }
            _ => {}
        }
    }
    walk(v, false);
}

fn len(v: &Value, key: &str) -> usize {
    v.get(key).and_then(Value::as_array).map_or(0, Vec::len)
}

fn flag(v: &Value, key: &str) -> bool {
    v.get(key).and_then(Value::as_bool).unwrap_or(false)
}

fn tag(v: &Value, key: &str) -> String {
    v.get(key).and_then(Value::as_str).unwrap_or("").to_string()
}

/// The function types of a coordinate figure, a piecewise function as `piecewise(linear,quadratic)`.
fn function_types(spec: &Value) -> Vec<String> {
    let family_type = |f: &Value| -> String {
        let t = tag(f, "type");
        if t == "piecewise" {
            let pieces: Vec<String> = f
                .get("pieces")
                .and_then(Value::as_array)
                .map(|ps| {
                    ps.iter()
                        .map(|p| p.get("family").map(|f| tag(f, "type")).unwrap_or_default())
                        .collect()
                })
                .unwrap_or_default();
            format!("piecewise({})", pieces.join(","))
        } else {
            t
        }
    };
    spec.get("functions")
        .and_then(Value::as_array)
        .map(|fs| {
            fs.iter()
                .map(|f| f.get("family").map(family_type).unwrap_or_default())
                .collect()
        })
        .unwrap_or_default()
}

fn tree_depth(nodes: Option<&Value>) -> usize {
    nodes
        .and_then(Value::as_array)
        .filter(|a| !a.is_empty())
        .map_or(0, |a| {
            1 + a.iter().map(|n| tree_depth(n.get("children"))).max().unwrap_or(0)
        })
}

/// Shape types of the drawn geometry objects, sorted; annotations (texts, dimensions, ticks, hatching) and hidden
/// construction objects are free.
fn geometry_objects(spec: &Value) -> Vec<String> {
    let mut out: Vec<String> = spec
        .get("objects")
        .and_then(Value::as_array)
        .map(|os| {
            os.iter()
                .filter(|o| !flag(o, "hidden") && tag(o, "style") != "hidden")
                .filter_map(|o| o.get("shape").map(|s| tag(s, "type")))
                .filter(|t| {
                    !matches!(
                        t.as_str(),
                        "text" | "dimension" | "equal_ticks" | "parallel_marks" | "hatch"
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    out.sort();
    out
}

fn blank_count(spec: &Value) -> usize {
    len(spec, "blank_labels")
}

/// What a whole figure must keep to stay the same type of question (see the module docs).
pub(crate) fn structure_signature(spec: &Value) -> Value {
    let kind = tag(spec, "kind");
    let mut m = Map::new();
    match kind.as_str() {
        "coordinate" => {
            m.insert("function types".into(), json!(function_types(spec)));
        }
        "venn" => {
            let mut shaded: Vec<String> = spec
                .get("shaded")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect())
                .unwrap_or_default();
            shaded.sort();
            m.insert(
                "set_count".into(),
                spec.get("set_count").cloned().unwrap_or(Value::Null),
            );
            m.insert("layout".into(), json!(tag(spec, "layout")));
            m.insert("shaded".into(), json!(shaded));
        }
        "number_line" => {
            m.insert("intervals".into(), json!(len(spec, "intervals")));
            m.insert("points".into(), json!(len(spec, "points")));
            m.insert("blank".into(), json!(tag(spec, "blank")));
            m.insert("blank labels".into(), json!(blank_count(spec)));
        }
        "chart" => {
            let used: Vec<&str> = [
                ("categories", len(spec, "categories") > 0),
                ("raw", len(spec, "raw") > 0),
                ("points", len(spec, "points") > 0),
                (
                    "five_number",
                    spec.get("five_number").is_some_and(|v| !v.is_null()),
                ),
            ]
            .into_iter()
            .filter_map(|(k, used)| used.then_some(k))
            .collect();
            m.insert("chart".into(), json!(tag(spec, "chart")));
            m.insert("series".into(), json!(len(spec, "series")));
            m.insert("blank".into(), json!(tag(spec, "blank")));
            m.insert("data fields".into(), json!(used));
        }
        "graph" => {
            let directed = spec
                .get("edges")
                .and_then(Value::as_array)
                .is_some_and(|es| es.iter().any(|e| flag(e, "directed")));
            m.insert("directed".into(), json!(directed));
            m.insert("blank".into(), json!(tag(spec, "blank")));
            m.insert("show_degrees".into(), json!(flag(spec, "show_degrees")));
        }
        "geometry" => {
            m.insert("objects".into(), json!(geometry_objects(spec)));
            m.insert("blank labels".into(), json!(blank_count(spec)));
        }
        "tree" => {
            m.insert("depth".into(), json!(tree_depth(spec.get("branches"))));
            m.insert("show_product".into(), json!(flag(spec, "show_product")));
        }
        _ => {
            // Leaves-only kinds keep their structure by construction.
        }
    }
    Value::Object(m)
}

/// `Some(English reason)` when a whole figure changed what makes it the same type of question.
pub(crate) fn structure_change(key: &str, original: &Value, new: &Value) -> Option<String> {
    let (a, b) = (structure_signature(original), structure_signature(new));
    (a != b).then(|| {
        format!(
            "`figures.{key}` changed the structure that makes it the same type of question: the original has {a}, \
             yours has {b}; {}",
            keep_rule(&tag(original, "kind"))
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(kind: &str) -> Value {
        serde_json::to_value(hm_diagrams::default_spec(kind).unwrap_or_else(|| panic!("{kind}"))).unwrap()
    }

    #[test]
    fn policy_table() {
        use MutationMode::*;
        for kind in crate::figure_redraw::REDRAW_KINDS {
            let story = edit_level(kind, StoryAndNumbers);
            let numbers = edit_level(kind, NumbersOnly);
            match kind {
                "triangle" | "shape" => assert_eq!((numbers, story), (EditLevel::Leaves, EditLevel::Leaves)),
                "chart" | "graph" => assert_eq!((numbers, story), (EditLevel::Full, EditLevel::Full)),
                _ => assert_eq!((numbers, story), (EditLevel::Leaves, EditLevel::Full), "{kind}"),
            }
        }
    }

    #[test]
    fn whole_figure_as_text_or_object_keeps_kind_and_missing_fields() {
        let original = spec("chart");
        let mut answer = original.clone();
        let m = answer.as_object_mut().unwrap();
        m.remove("kind");
        m.remove("y_title");
        m.insert("categories".into(), json!(["H", "K", "Sz", "Cs", "P", "Szo"]));
        m.insert("x_title".into(), json!("nap (2.5 óra)"));
        let text = Value::String(answer.to_string());
        for a in [&text, &answer] {
            let out = apply_full("figure_1", &original, Some(a)).unwrap();
            assert_eq!(out["kind"], "chart");
            assert_eq!(
                out["y_title"], original["y_title"],
                "a field left out keeps its value"
            );
            assert_eq!(len(&out, "categories"), 6);
            assert_eq!(out["x_title"], "nap (2,5 óra)", "labels get the decimal comma");
        }
        let fenced = Value::String(format!("```json\n{answer}\n```"));
        assert!(apply_full("figure_1", &original, Some(&fenced)).is_ok());
        assert!(
            apply_full("figure_1", &original, None)
                .unwrap_err()
                .contains("missing")
        );
        let err = apply_full("figure_1", &original, Some(&json!("{\"chart\": "))).unwrap_err();
        assert!(err.contains("not valid JSON"), "{err}");
        assert!(apply_full("figure_1", &original, Some(&json!("[1, 2]"))).is_err());
    }

    #[test]
    fn ids_and_numbers_keep_their_points() {
        let original = spec("graph");
        let mut v = json!({"vertices": [{"id": "1.5", "label": "A 2.5"}], "edges": []});
        comma_labels(&mut v);
        assert_eq!(v["vertices"][0]["id"], "1.5");
        assert_eq!(v["vertices"][0]["label"], "A 2,5");
        assert!(apply_full("f", &original, Some(&v)).is_ok());
    }

    #[test]
    fn signature_of_every_kind_is_stable_on_its_own_default() {
        for kind in crate::figure_redraw::REDRAW_KINDS {
            let s = spec(kind);
            assert_eq!(structure_change("f", &s, &s), None, "{kind}");
        }
    }

    #[test]
    fn structure_changes_are_named() {
        let original = spec("coordinate");
        let mut new = original.clone();
        new["functions"][0]["family"] = json!({"type": "quadratic", "a": 1.0, "b": 0.0, "c": 0.0});
        assert_eq!(function_types(&original), vec!["linear".to_string()]);
        let why = structure_change("figure_1", &original, &new).unwrap();
        assert!(
            why.contains("function types") && why.contains("quadratic"),
            "{why}"
        );
        let mut moved = original.clone();
        moved["functions"][0]["family"]["m"] = json!(-0.5);
        moved["points"] = json!([{"x": 1.0, "y": 2.0, "label": "P", "show_coords": true}]);
        assert_eq!(
            structure_change("f", &original, &moved),
            None,
            "new numbers and points are fine"
        );

        let tree = json!({"kind": "tree", "branches": [{"label": "P", "prob": "0,5", "children": [
            {"label": "P", "prob": "0,5"}]}, {"label": "K", "prob": "0,5"}]});
        let mut wider = tree.clone();
        wider["branches"]
            .as_array_mut()
            .unwrap()
            .push(json!({"label": "Z", "prob": "0"}));
        assert_eq!(
            structure_change("f", &tree, &wider),
            None,
            "more branches: same question type"
        );
        let mut deeper = tree.clone();
        deeper["branches"][1]["children"] =
            json!([{"label": "x", "prob": "1", "children": [{"label": "y", "prob": "1"}]}]);
        assert!(structure_change("f", &tree, &deeper).unwrap().contains("depth"));

        let chart = spec("chart");
        let mut pie = chart.clone();
        pie["chart"] = json!(if tag(&chart, "chart") == "pie" {
            "bar"
        } else {
            "pie"
        });
        assert!(structure_change("f", &chart, &pie).is_some());

        let geo = json!({"kind": "geometry", "points": [], "objects": [
            {"shape": {"type": "polygon", "points": ["A", "B", "C"]}},
            {"shape": {"type": "dimension", "a": "A", "b": "B"}, "label": "5 cm"}]});
        let mut annotated = geo.clone();
        annotated["objects"]
            .as_array_mut()
            .unwrap()
            .push(json!({"shape": {"type": "text", "x": 0, "y": 0}}));
        assert_eq!(
            structure_change("f", &geo, &annotated),
            None,
            "annotations are free"
        );
        let mut circle = geo.clone();
        circle["objects"]
            .as_array_mut()
            .unwrap()
            .push(json!({"shape": {"type": "circle", "center": "A", "r": 2.0}}));
        assert!(structure_change("f", &geo, &circle).is_some());
    }

    #[test]
    fn references_once_per_kind() {
        let r = type_references(["chart", "chart", "tree"]);
        assert_eq!(r.matches("TYPE REFERENCE of `chart`").count(), 1);
        assert!(r.contains("TYPE REFERENCE of `tree`") && r.contains("TreeSpec"));
        assert!(full_prompt("figure_1", "d1", "graph", &spec("graph")).contains("directed"));
    }
}
