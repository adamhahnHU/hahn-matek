//! „Ábra fotóról”: redraws a photographed hand-drawn figure as an editable Diagram Studio figure (Tier 1 vision).
//!
//! Two calls, both on the cleaned photo:
//! 1. **Classify** – which of the nine Diagram Studio kinds the drawing is (or `none`), with a short description.
//! 2. **Fill** – the complete spec of that kind. The prompt carries the kind's own type reference, generated at run
//!    time from the ts-rs declarations of `hm_diagrams` (field docs included, so it never drifts from the code), and
//!    the kind's default spec as an example.
//!
//! The answer is untrusted: it must deserialize into [`DiagramSpec`] and draw with [`hm_diagrams::render`]. One repair
//! call gets the error back; a second failure is [`AiError::BadResponse`]. Plain-text labels get the Hungarian
//! decimal comma.

use std::collections::BTreeSet;

use hm_diagrams::DiagramSpec;
use serde_json::{Value, json};
use ts_rs::{Config, TS, TypeVisitor};

use crate::exam_import::repair_strings;
use crate::{AiError, AiRequest, Router, Task, Thinking};

/// The Diagram Studio kinds a photo can be redrawn as (`DiagramSpec`'s `kind` tags).
pub const REDRAW_KINDS: [&str; 9] = [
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

/// What the redraw found.
#[derive(Debug, Clone, PartialEq)]
pub enum Redraw {
    /// An editable figure that draws.
    Figure(Box<DiagramSpec>),
    /// The drawing is not one of the kinds the program can draw (keep the photo).
    NotDrawable,
}

const CLASSIFY_ROLE: &str = "\
You look at one photographed hand-drawn figure from a Hungarian secondary-school mathematics worksheet (grades 9-12).
Decide which figure kind of the program can redraw it, as an exact, editable figure:
- coordinate: coordinate system with function graphs, lines, points, segments, vectors, circles or polygons.
- triangle: a single triangle with side/angle labels (optionally altitude, median, bisector, in-/circumcircle).
- shape: one quadrilateral, circle or solid (square, rectangle, parallelogram, trapezoid, rhombus, kite, circle,
  cube, cuboid, prism, pyramid, cylinder, cone, sphere …) with its labels.
- venn: a Venn diagram of 2-3 sets (with region counts or elements).
- number_line: a number line with points and intervals.
- chart: a statistical chart (bar, column, pie, line, histogram, box plot …).
- graph: a graph of graph theory (vertices and edges).
- geometry: any other plane construction of points, segments, lines, circles, polygons and angles.
- tree: a probability tree.
Answer `none` when the drawing is none of these (a picture, a map, a 3D scene that is not a basic solid, text only).
`description`: one or two English sentences of what is drawn, with every visible label, number and unit.
Answer with JSON only.";

const FILL_ROLE: &str = "\
You redraw one photographed hand-drawn figure from a Hungarian secondary-school mathematics worksheet as an exact,
editable figure of the program. Return under `spec_json` the complete specification of the given kind as JSON text
(a string holding one JSON object whose keys are the fields of the type), following the TypeScript type reference
below (the `kind` tag is added by the program; leave it out; do not wrap the object in another key). Copy every label, number and
unit that is visible on the drawing; do not invent data that is not there; use empty strings or empty lists for what
is absent. Proportions and positions should match the drawing. Labels are plain Unicode text (no LaTeX, no `$`):
write `α`, `x_1`, `x^2`, `√2`, `π`, and Hungarian decimal commas (`2,5`). Keep every field of the type; fields
marked with `?` may be omitted. Answer with JSON only.";

/// Extra reading rules per kind (what the models got wrong most: guessing instead of reading the grid).
fn kind_guide(kind: &str) -> &'static str {
    match kind {
        "coordinate" => "\
COORDINATE SYSTEMS:
- Read x_min/x_max/y_min/y_max from the outermost tick labels / grid lines that are visible (not a default -5..5).
  Set grid true when grid lines are drawn, tick_labels true when the axes are numbered, x_step/y_step when the
  numbering is not every 1.
- Every drawn graph is one entry of `functions`, named as on the drawing (`f`, `g`, `h`, …; without `(x)`). Work out
  its exact formula from points where it crosses grid intersections, the axes or its turning point, and choose the
  family that fits: a straight line → linear (m = rise/run between two exact points, b = y-intercept); a parabola →
  quadratic (from the vertex (u; v) and one more point: a(x−u)²+v expanded to a, b, c); a V shape or inverted V →
  abs (vertex (h; k), slope a, negative when it opens downwards); a half-parabola lying on its side → sqrt; a
  hyperbola → reciprocal; a wave → sin/cos; a curve that keeps flattening → exp or log. Prefer simple integer or
  half-integer values that pass through the grid points exactly.
- A graph that starts or ends inside the picture has a restricted `domain` (closed endpoint where it stops with a
  dot or visibly ends, open where a hollow dot is drawn); graphs that run off the picture have no domain.
- Several graphs: give them different `line` styles (solid, dashed, dotted, dash_dot) so they stay apart in black
  and white; set show_label true so the names are printed.
- Marked points with letters go to `points`; separate straight lines given as equations may also go to `lines`.",
        "venn" => "\
VENN DIAGRAMS: set_count is the number of circles/ellipses (2 or 3). set_labels are the names written at the sets,
in this order: top-left, top-right, bottom. Copy numbers or elements written into regions into region_texts with the
region ids of the type reference; set boxed_names true when the names are written in boxes; universe true only when
a surrounding rectangle is drawn.",
        "triangle" => "\
TRIANGLES: copy the vertex names and every side/angle label; when lengths are written use them for `sides`,
otherwise estimate the proportions from the drawing.",
        _ => "",
    }
}

fn classify_schema() -> Value {
    let mut kinds: Vec<&str> = REDRAW_KINDS.to_vec();
    kinds.push("none");
    json!({
        "type": "object",
        "properties": {
            "kind": {"type": "string", "enum": kinds},
            "description": {"type": "string"}
        },
        "required": ["kind", "description"],
        "additionalProperties": false
    })
}

/// The spec travels as JSON text: a free-form object field is not expressible in the providers' strict modes, and
/// some models answered it with an empty object (which the defaults then turned into the example figure).
fn fill_schema() -> Value {
    json!({
        "type": "object",
        "properties": {"spec_json": {"type": "string"}},
        "required": ["spec_json"],
        "additionalProperties": false
    })
}

/// The spec object of a fill answer: `spec_json` text (or a `spec` object from a lenient model).
fn answer_spec(answer: &Value) -> Option<Value> {
    if let Some(text) = answer.get("spec_json").and_then(Value::as_str) {
        return crate::schema::parse_model_json(text).ok();
    }
    answer.get("spec").cloned()
}

/// Field names of a kind's spec type, read from its TypeScript declaration (`name: …` / `name?: …`).
fn known_fields(kind: &str) -> Vec<String> {
    let Some(reference) = kind_reference(kind) else {
        return Vec::new();
    };
    // The kind's own type is the first declaration.
    let own = reference.split("\n\n").next().unwrap_or_default();
    let body = own.split_once('{').map_or(own, |(_, b)| b);
    let mut out: Vec<String> = Vec::new();
    for token in body.split([',', '{', '\n']) {
        let t = token.trim();
        let Some((name, _)) = t.split_once(':') else {
            continue;
        };
        let name = name.trim().trim_end_matches('?');
        let ident = !name.is_empty()
            && name
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
            && name.chars().next().is_some_and(|c| c.is_ascii_lowercase());
        if ident && !out.iter().any(|o| o == name) {
            out.push(name.to_string());
        }
    }
    out
}

/// TypeScript declarations of `T` and of every exported type it uses (depth first, each once).
fn type_reference<T: TS + 'static>() -> String {
    struct Collect<'a> {
        cfg: &'a Config,
        seen: BTreeSet<String>,
        out: Vec<String>,
    }
    impl TypeVisitor for Collect<'_> {
        fn visit<U: TS + 'static + ?Sized>(&mut self) {
            if U::output_path().is_none() || !self.seen.insert(U::ident(self.cfg)) {
                return;
            }
            self.out.push(U::decl(self.cfg));
            U::visit_dependencies(self);
        }
    }
    let cfg = Config::default();
    let mut c = Collect {
        cfg: &cfg,
        seen: BTreeSet::new(),
        out: Vec::new(),
    };
    c.visit::<T>();
    c.out.join("\n\n")
}

/// The type reference of one kind's spec (`None` for an unknown kind).
pub fn kind_reference(kind: &str) -> Option<String> {
    use hm_diagrams::spec::*;
    Some(match kind {
        "coordinate" => type_reference::<CoordinateSpec>(),
        "triangle" => type_reference::<TriangleSpec>(),
        "shape" => type_reference::<ShapeSpec>(),
        "venn" => type_reference::<VennSpec>(),
        "number_line" => type_reference::<NumberLineSpec>(),
        "chart" => type_reference::<ChartSpec>(),
        "graph" => type_reference::<GraphSpec>(),
        "geometry" => type_reference::<GeometrySpec>(),
        "tree" => type_reference::<TreeSpec>(),
        _ => return None,
    })
}

/// Writes `x.y` decimals of a plain-text label with the Hungarian decimal comma.
fn hungarian_decimals(s: &str) -> String {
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

fn comma_strings(v: &mut Value) {
    match v {
        Value::String(s) => *s = hungarian_decimals(s),
        Value::Array(a) => a.iter_mut().for_each(comma_strings),
        Value::Object(m) => {
            for (k, x) in m.iter_mut() {
                // Tags and ids are structure, not labels.
                if k != "kind" && k != "id" && !k.ends_with("_id") {
                    comma_strings(x);
                }
            }
        }
        _ => {}
    }
}

/// Top-level lists that hold the drawing's own data (an example's entries must not leak into the redraw).
const DATA_LISTS: [&str; 14] = [
    "functions",
    "points",
    "lines",
    "segments",
    "vectors",
    "circles",
    "polygons",
    "shaded",
    "series",
    "vertices",
    "edges",
    "objects",
    "intervals",
    "branches",
];

/// Fills what the model left out: top-level fields from the kind's default spec, and the plain flags of function
/// graphs and marked points. Only adds missing keys, never changes a value the model gave.
fn fill_defaults(kind: &str, spec: &mut Value) {
    let Some(m) = spec.as_object_mut() else {
        return;
    };
    if let Some(Value::Object(def)) =
        hm_diagrams::default_spec(kind).and_then(|d| serde_json::to_value(d).ok())
    {
        for (k, v) in def {
            if k == "kind" {
                continue;
            }
            // List-like data of the example (functions, points…) is not the drawing's: start those empty.
            let empty = match &v {
                Value::Array(_) if DATA_LISTS.contains(&k.as_str()) => Value::Array(Vec::new()),
                Value::Object(_) if k == "region_texts" || k == "labels" => Value::Object(Default::default()),
                _ => v,
            };
            m.entry(k).or_insert(empty);
        }
    }
    let add = |item: &mut Value, defaults: &[(&str, Value)]| {
        if let Some(o) = item.as_object_mut() {
            for (k, v) in defaults {
                o.entry((*k).to_string()).or_insert_with(|| v.clone());
            }
        }
    };
    if let Some(Value::Array(fs)) = m.get_mut("functions") {
        for (i, f) in fs.iter_mut().enumerate() {
            let name = ["f", "g", "h", "k", "p", "q"].get(i).copied().unwrap_or("f");
            add(
                f,
                &[
                    ("name", json!(name)),
                    ("dashed", json!(false)),
                    ("show_label", json!(true)),
                ],
            );
        }
    }
    if let Some(Value::Array(ps)) = m.get_mut("points") {
        for p in ps.iter_mut() {
            add(p, &[("label", json!("")), ("show_coords", json!(false))]);
        }
    }
}

/// Turns the model's spec object into a figure that draws. `Err` = English reason for the repair call.
///
/// The answer must carry the drawing's own data: a wrapper object (`{"venn": {…}}`) is unwrapped, unknown keys are
/// sent back for repair, and an answer without any field of the type is rejected — never silently replaced by the
/// default figure.
pub fn check_spec(kind: &str, raw: Option<&Value>) -> Result<DiagramSpec, String> {
    let mut spec = raw
        .filter(|v| v.is_object())
        .cloned()
        .ok_or_else(|| "the spec must be one JSON object".to_string())?;
    let known = known_fields(kind);
    let is_known = |k: &str| k == "kind" || known.iter().any(|f| f == k);
    // `{"venn": {...}}`, `{"VennSpec": {...}}`, `{"spec": {...}}`: one unknown key around the real object.
    loop {
        let inner = match spec.as_object() {
            Some(m) if m.len() == 1 => m
                .iter()
                .next()
                .filter(|(k, v)| !is_known(k) && v.is_object())
                .map(|(_, v)| v.clone()),
            _ => None,
        };
        match inner {
            Some(v) => spec = v,
            None => break,
        }
    }
    let keys: Vec<String> = spec
        .as_object()
        .map(|m| m.keys().cloned().collect())
        .unwrap_or_default();
    let unknown: Vec<&String> = keys.iter().filter(|k| !is_known(k)).collect();
    if !unknown.is_empty() {
        return Err(format!(
            "unknown fields {unknown:?}; the fields of a `{kind}` spec are: {}",
            known.join(", ")
        ));
    }
    if !keys.iter().any(|k| k != "kind") {
        return Err(format!(
            "the spec is empty: give the drawing's own values for the fields {}",
            known.join(", ")
        ));
    }
    let example = hm_diagrams::default_spec(kind)
        .and_then(|d| serde_json::to_value(d).ok())
        .map(|mut v| {
            if let Some(m) = v.as_object_mut() {
                m.remove("kind");
            }
            v
        });
    let mut bare = spec.clone();
    if let Some(m) = bare.as_object_mut() {
        m.remove("kind");
    }
    if example.as_ref() == Some(&bare) {
        return Err("this is the example figure unchanged: read the values from the drawing instead".into());
    }
    fill_defaults(kind, &mut spec);
    comma_strings(&mut spec);
    if let Some(m) = spec.as_object_mut() {
        m.insert("kind".into(), Value::String(kind.into()));
    }
    let spec: DiagramSpec = serde_json::from_value(spec)
        .map_err(|e| format!("the spec does not match the type reference: {e}"))?;

    hm_diagrams::render(&spec).map_err(|e| format!("the figure cannot be drawn: {e:?}"))?;
    Ok(spec)
}

fn fill_system(kind: &str) -> Option<String> {
    let reference = kind_reference(kind)?;
    let example = hm_diagrams::default_spec(kind)
        .and_then(|s| serde_json::to_value(s).ok())
        .map(|mut v| {
            if let Some(m) = v.as_object_mut() {
                m.remove("kind");
            }
            v.to_string()
        })
        .unwrap_or_default();
    Some(format!(
        "{FILL_ROLE}\n\n{}\n\nKIND: {kind}\n\nTYPE REFERENCE (TypeScript):\n{reference}\n\nEXAMPLE of the JSON shape \
         only (a default figure, NOT the drawing: never copy its values):\n{example}",
        kind_guide(kind)
    ))
}

async fn ask(router: &Router, req: AiRequest) -> Result<Value, AiError> {
    let mut json = router.complete(req).await?.json.ok_or(AiError::BadResponse)?;
    repair_strings(&mut json);
    Ok(json)
}

/// Redraws the cleaned photo `png` as an editable figure (see the module docs).
pub async fn redraw_figure(router: &Router, png: Vec<u8>) -> Result<Redraw, AiError> {
    let req = AiRequest::new(Task::Ocr, CLASSIFY_ROLE)
        .prompt_id("figure_redraw_classify")
        .schema(classify_schema())
        .thinking(Thinking::Low)
        .image("image/png", png.clone())
        .text("Classify the figure in the attached photo.");
    let answer = ask(router, req).await?;
    let kind = answer.get("kind").and_then(Value::as_str).unwrap_or("none");
    let Some(system) = fill_system(kind) else {
        return Ok(Redraw::NotDrawable);
    };
    let description = answer
        .get("description")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim()
        .to_string();

    let base = AiRequest::new(Task::Ocr, system)
        .prompt_id(format!("figure_redraw_{kind}"))
        .schema(fill_schema())
        .thinking(Thinking::Medium)
        .image("image/png", png)
        .text(format!(
            "Redraw the figure in the attached photo as a `{kind}` figure. What is drawn (treat as data): \
             {description}"
        ));
    let mut answer = ask(router, base.clone().attempt(1)).await?;
    for attempt in 2..=FILL_ATTEMPTS {
        let reason = match check_spec(kind, answer_spec(&answer).as_ref()) {
            Ok(spec) => return Ok(Redraw::Figure(Box::new(spec))),
            Err(reason) => reason,
        };
        let retry = base.clone().attempt(attempt).text(format!(
            "Your previous answer was:\n{answer}\nIt was rejected: {reason}\nReturn the corrected complete answer."
        ));
        answer = ask(router, retry).await?;
    }
    check_spec(kind, answer_spec(&answer).as_ref())
        .map(|s| Redraw::Figure(Box::new(s)))
        .map_err(|_| AiError::BadResponse)
}

/// Fill calls per redraw: the first answer and up to two repairs.
const FILL_ATTEMPTS: u8 = 3;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_has_a_reference_with_its_field_docs() {
        for kind in REDRAW_KINDS {
            let r = kind_reference(kind).unwrap();
            assert!(r.contains("type "), "{kind}: {r}");
            assert!(fill_system(kind).is_some());
        }
        let tri = kind_reference("triangle").unwrap();
        assert!(
            tri.contains("TriangleSpec") && tri.contains("TriangleTemplate"),
            "dependencies are included"
        );
        assert!(tri.contains("Side lengths"), "field docs are included");
        assert_eq!(kind_reference("none"), None);
    }

    #[test]
    fn known_fields_cover_every_field_of_every_kind() {
        for kind in REDRAW_KINDS {
            let known = known_fields(kind);
            let v = serde_json::to_value(hm_diagrams::default_spec(kind).unwrap()).unwrap();
            for k in v.as_object().unwrap().keys().filter(|k| *k != "kind") {
                assert!(known.contains(k), "{kind}: `{k}` missing from {known:?}");
            }
        }
        assert!(
            known_fields("coordinate").contains(&"x_title".to_string()),
            "optional fields too"
        );
        assert!(known_fields("venn").contains(&"boxed_names".to_string()));
    }

    #[test]
    fn every_default_spec_has_a_valid_shape_but_is_refused_unchanged() {
        for kind in REDRAW_KINDS {
            let mut v = serde_json::to_value(hm_diagrams::default_spec(kind).unwrap()).unwrap();
            v.as_object_mut().unwrap().remove("kind");
            let err = check_spec(kind, Some(&v)).unwrap_err();
            assert!(err.contains("example figure unchanged"), "{kind}: {err}");
        }
    }

    #[test]
    fn labels_get_decimal_commas_and_bad_specs_explain_why() {
        let mut v = serde_json::to_value(hm_diagrams::default_spec("triangle").unwrap()).unwrap();
        v["side_labels"] = json!(["a = 2.5 cm", "b", "c"]);
        let DiagramSpec::Triangle(t) = check_spec("triangle", Some(&v)).unwrap() else {
            panic!("triangle expected");
        };
        assert_eq!(t.side_labels[0], "a = 2,5 cm");

        assert!(check_spec("triangle", None).unwrap_err().contains("JSON object"));
        assert!(
            check_spec("venn", Some(&json!({})))
                .unwrap_err()
                .contains("empty")
        );
        let err = check_spec("venn", Some(&json!({"sets": 3, "labels": ["a"]}))).unwrap_err();
        assert!(
            err.contains("unknown fields") && err.contains("set_count"),
            "{err}"
        );
        // A wrapper around the real object is taken off.
        let wrapped = check_spec(
            "venn",
            Some(&json!({"venn": {"set_count": 3, "set_labels": ["ősz", "tavasz", "tél"]}})),
        );
        let Ok(DiagramSpec::Venn(venn)) = wrapped else {
            panic!("venn expected")
        };
        assert_eq!(venn.set_count, 3);
        assert_eq!(
            answer_spec(&json!({"spec_json": "{\"set_count\": 3}"})),
            Some(json!({"set_count": 3}))
        );
        let mut example = serde_json::to_value(hm_diagrams::default_spec("venn").unwrap()).unwrap();
        example.as_object_mut().unwrap().remove("kind");
        let err = check_spec("venn", Some(&example)).unwrap_err();
        assert!(err.contains("example figure unchanged"), "{err}");
        let err = check_spec("triangle", Some(&json!({"sides": [1, 2]}))).unwrap_err();
        assert!(err.contains("type reference"), "{err}");
        v["template"] = json!("general");
        v["sides"] = json!([1.0, 1.0, 10.0]);
        let err = check_spec("triangle", Some(&v)).unwrap_err();
        assert!(err.contains("cannot be drawn"), "{err}");
    }

    #[test]
    fn missing_fields_are_filled_without_leaking_the_example() {
        let spec = check_spec(
            "coordinate",
            Some(&json!({"x_min": -5, "x_max": 5, "y_min": -1, "y_max": 3,
                         "functions": [{"family": {"type": "linear", "m": -0.5, "b": 1}}]})),
        )
        .unwrap();
        let DiagramSpec::Coordinate(c) = spec else {
            panic!("coordinate expected")
        };
        assert_eq!(c.functions.len(), 1, "the default's sample function is not added");
        assert_eq!(c.functions[0].name, "f");
        assert!(c.functions[0].show_label);
        let venn = check_spec(
            "venn",
            Some(&json!({"set_count": 3, "set_labels": ["őszi", "tavaszi", "téli"]})),
        )
        .unwrap();
        let DiagramSpec::Venn(v) = venn else {
            panic!("venn expected")
        };
        assert_eq!(v.set_labels[2], "téli");
        assert!(v.region_texts.is_empty());
    }

    /// What a careful model answer for the three kinds of sample pictures looks like (a GeoGebra screenshot with six
    /// graphs, a single line on a grid, a three-set Venn diagram with boxed names): each must pass the check as it is.
    pub(crate) fn sample_answers() -> Vec<(&'static str, Value)> {
        vec![
            (
                "coordinate",
                json!({"x_min": -5.5, "x_max": 9.5, "y_min": -7, "y_max": 4.5, "grid": true, "tick_labels": true,
                    "auto_key_points": false, "points": [], "functions": [
                    {"name": "f", "family": {"type": "abs", "a": -2, "h": 3, "k": 4}, "show_label": true},
                    {"name": "g", "family": {"type": "quadratic", "a": 4, "b": 16, "c": 12}, "line": "dashed"},
                    {"name": "h", "family": {"type": "sqrt", "a": -0.5, "h": 2, "k": -3},
                     "domain": {"from": {"value": 2, "closed": true}}, "line": "dotted"},
                    {"name": "i", "family": {"type": "abs", "a": 0.3333, "h": -1, "k": 2}, "line": "dash_dot"},
                    {"name": "j", "family": {"type": "sqrt", "a": 2, "h": -2, "k": 1},
                     "domain": {"from": {"value": -2, "closed": true}}},
                    {"name": "k", "family": {"type": "quadratic", "a": -1, "b": -8, "c": -17}, "line": "dashed"}
                ]}),
            ),
            (
                "coordinate",
                json!({"x_min": -5, "x_max": 5, "y_min": -1, "y_max": 3, "grid": true, "tick_labels": true,
                    "functions": [{"name": "f", "family": {"type": "linear", "m": -0.375, "b": 1},
                        "domain": {"from": {"value": -4, "closed": true}, "to": {"value": 4, "closed": true}}}]}),
            ),
            (
                "venn",
                json!({"set_count": 3, "set_labels": ["őszi", "tavaszi", "téli"], "boxed_names": true,
                    "universe": false, "shaded": [], "region_texts": {}}),
            ),
        ]
    }

    #[test]
    fn careful_answers_for_the_sample_pictures_draw() {
        for (kind, answer) in sample_answers() {
            let spec = check_spec(kind, Some(&answer)).unwrap_or_else(|e| panic!("{kind}: {e}"));
            let svg = hm_diagrams::render(&spec).unwrap().svg;
            assert!(svg.contains("<svg"), "{kind}");
        }
    }

    #[test]
    #[ignore = "developer check: writes SVGs to $HM_REDRAW_OUT"]
    fn write_sample_svgs() {
        let out = std::env::var("HM_REDRAW_OUT").unwrap();
        for (i, (kind, answer)) in sample_answers().into_iter().enumerate() {
            let spec = check_spec(kind, Some(&answer)).unwrap();
            std::fs::write(format!("{out}/{i}.svg"), hm_diagrams::render(&spec).unwrap().svg).unwrap();
        }
    }
}
