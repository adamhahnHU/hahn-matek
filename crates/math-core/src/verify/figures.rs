//! Figure ↔ text consistency for AI variants (plan A.9, ADR-021 §8).
//!
//! A variant changes the numbers of a problem and of its parametric figure together. When a number of the original
//! figure is also written in the original statement (a chart value, an edge weight, a length printed on a geometry
//! figure, a total), the new figure value must appear in the new statement too; otherwise the text and the picture
//! disagree. The rule is deterministic and model-agnostic: the caller lists the `(old, new)` pairs of figure
//! quantities, this module reads the numbers written in both statements.

use super::FailReason;
use super::util::reason;

/// One figure quantity before and after the variant, with a short English name for the model ("series 1 value 3").
#[derive(Debug, Clone, PartialEq)]
pub struct FigureNumber {
    pub what: String,
    pub old: f64,
    pub new: f64,
}

/// A number written in a text, with the tolerance its written precision allows (`3,5` → ±0,05).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WrittenNumber {
    pub value: f64,
    pub tol: f64,
}

/// Numbers written in Markdown with inline LaTeX: `3{,}5`, `3,5`, `3.5`, `1\,200`, `12 000`, `−4`, `\frac{1}{6}`, `1/6`
/// and `30\%` (as 30). Digits inside words or identifiers (`x_1`, `A2`) are skipped.
pub fn numbers_in_text(text: &str) -> Vec<WrittenNumber> {
    // Normalize the notations that split a number: decimal comma in braces, thin spaces in thousands groups.
    let t = text
        .replace("{,}", ",")
        .replace("\\,", "\u{2009}")
        .replace("\\ ", "\u{2009}")
        .replace('−', "-")
        .replace("\\cdot", "·");
    let chars: Vec<char> = t.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        // \frac{a}{b}
        if t_starts(&chars, i, "\\frac{")
            || t_starts(&chars, i, "\\dfrac{")
            || t_starts(&chars, i, "\\tfrac{")
        {
            let start = i + if chars[i + 1] == 'f' { 6 } else { 7 };
            if let Some((a, j)) = braced_number(&chars, start)
                && let Some((b, k)) = (chars.get(j) == Some(&'{'))
                    .then(|| braced_number(&chars, j + 1))
                    .flatten()
                && b != 0.0
            {
                out.push(WrittenNumber {
                    value: a / b,
                    tol: 1e-9,
                });
                i = k;
                continue;
            }
        }
        let c = chars[i];
        let prev = i.checked_sub(1).map(|p| chars[p]);
        let glued = prev.is_some_and(|p| p.is_alphanumeric() || p == '_' || p == '^' || p == '.' || p == ',');
        if c.is_ascii_digit() && !glued {
            let negative = prev == Some('-') && i.checked_sub(2).is_none_or(|q| !chars[q].is_alphanumeric());
            let (value, decimals, end) = read_number(&chars, i);
            let mut value = if negative { -value } else { value };
            let mut tol = 0.5 * 10f64.powi(-(decimals as i32));
            let mut next = end;
            // a/b with plain digits.
            if chars.get(end) == Some(&'/') && chars.get(end + 1).is_some_and(char::is_ascii_digit) {
                let (b, _, e2) = read_number(&chars, end + 1);
                if b != 0.0 {
                    value /= b;
                    tol = 1e-9;
                    next = e2;
                }
            }
            if decimals == 0 && tol > 1e-9 {
                // An integer is exact: a written 7 does not stand for 6,6.
                tol = 1e-9;
            }
            if is_marker(&chars, i, next) {
                i = next;
                continue;
            }
            out.push(WrittenNumber { value, tol });
            i = next;
            continue;
        }
        i += 1;
    }
    out
}

/// A numbering rather than data: `1.` / `2)` at the start of a line, `1. ábra`, `3. feladat`, `4 pont`.
fn is_marker(chars: &[char], start: usize, end: usize) -> bool {
    let line_start = chars[..start]
        .iter()
        .rev()
        .take_while(|c| **c != '\n')
        .all(|c| c.is_whitespace() || matches!(c, '*' | '#' | '-' | '>'));
    let after: String = chars[end..chars.len().min(end + 10)].iter().collect();
    let dotted = after.starts_with('.') || after.starts_with(')');
    let rest = after.trim_start_matches(['.', ')']).trim_start().to_lowercase();
    (dotted && line_start)
        || (after.starts_with('.') && (rest.starts_with("ábr") || rest.starts_with("feladat")))
        || after.trim_start().to_lowercase().starts_with("pont")
}

fn t_starts(chars: &[char], i: usize, pat: &str) -> bool {
    pat.chars().enumerate().all(|(k, p)| chars.get(i + k) == Some(&p))
}

/// `{12}` content (digits, comma or point) → (value, index after the closing brace).
fn braced_number(chars: &[char], start: usize) -> Option<(f64, usize)> {
    let close = (start..chars.len()).find(|&k| chars[k] == '}')?;
    let inner: String = chars[start..close].iter().collect();
    let v = inner.trim().replace(',', ".").parse::<f64>().ok()?;
    Some((v, close + 1))
}

/// Reads digits with thousands groups (thin space or plain space followed by exactly three digits) and a decimal
/// comma or point. Returns (value, decimals, end index).
fn read_number(chars: &[char], start: usize) -> (f64, usize, usize) {
    let mut s = String::new();
    let mut i = start;
    let mut decimals = 0;
    let mut in_fraction = false;
    while i < chars.len() {
        let c = chars[i];
        if c.is_ascii_digit() {
            s.push(c);
            if in_fraction {
                decimals += 1;
            }
            i += 1;
        } else if (c == ',' || c == '.') && !in_fraction && chars.get(i + 1).is_some_and(char::is_ascii_digit)
        {
            s.push('.');
            in_fraction = true;
            i += 1;
        } else if (c == '\u{2009}' || c == ' ' || c == '\u{a0}')
            && !in_fraction
            && (1..=3).all(|k| chars.get(i + k).is_some_and(char::is_ascii_digit))
            && !chars.get(i + 4).is_some_and(char::is_ascii_digit)
        {
            i += 1; // thousands separator
        } else {
            break;
        }
    }
    (s.parse::<f64>().unwrap_or(0.0), decimals, i)
}

fn written(nums: &[WrittenNumber], v: f64) -> bool {
    nums.iter()
        .any(|w| (w.value - v).abs() <= w.tol.max(1e-9 * v.abs().max(1.0)))
}

fn fmt(v: f64) -> String {
    let r = (v * 1e6).round() / 1e6;
    let s = format!("{r}");
    s.replace('.', ",")
}

/// Checks that every changed figure number that the original statement quoted is quoted in the new statement as
/// well. Unchanged numbers and numbers the original text never mentioned are not checked (a chart that is the only
/// source of its data may change freely).
pub fn check_figure_text(
    figure: &str,
    old_text: &str,
    new_text: &str,
    numbers: &[FigureNumber],
) -> Vec<FailReason> {
    let old_nums = numbers_in_text(old_text);
    let new_nums = numbers_in_text(new_text);
    let mut out = Vec::new();
    for n in numbers {
        if !n.old.is_finite() || !n.new.is_finite() || (n.old - n.new).abs() < 1e-12 {
            continue;
        }
        if written(&old_nums, n.old) && !written(&new_nums, n.new) {
            out.push(reason(
                "figure_text_mismatch",
                format!(
                    "figure `{figure}`: {} is {} in the new figure, but the new statement does not mention it \
                     (the original statement quoted the figure's value {}); write the same number in the text and \
                     in the figure",
                    n.what,
                    fmt(n.new),
                    fmt(n.old)
                ),
                "Az ábra egyik adata nem egyezik a feladat szövegével.",
            ));
        }
    }
    out
}

/// A dimension label and the dimension it names, before and after the variant (`"a = 7 cm"` ↔ `a = 7`).
#[derive(Debug, Clone, PartialEq)]
pub struct LabelledDimension {
    pub what: String,
    pub old_label: String,
    pub old_value: f64,
    pub new_label: String,
    pub new_value: f64,
}

/// A label printed on a solid or a triangle must state the dimension the figure is drawn with. Only labels with one
/// number are checked, and only where the original agreed (a teacher may label a figure that is not to scale, e.g.
/// "120 m" on a 5 unit side): then the new label must name the new value.
pub fn check_label_dimensions(figure: &str, dims: &[LabelledDimension]) -> Vec<FailReason> {
    let one = |l: &str| match numbers_in_text(l).as_slice() {
        [w] => Some(*w),
        _ => None,
    };
    let mut out = Vec::new();
    for d in dims {
        let (Some(o), Some(n)) = (one(&d.old_label), one(&d.new_label)) else {
            continue;
        };
        if !d.old_value.is_finite() || !d.new_value.is_finite() || !written(&[o], d.old_value) {
            continue;
        }
        if !written(&[n], d.new_value) {
            out.push(reason(
                "figure_label_mismatch",
                format!(
                    "figure `{figure}`: the label of {} says \"{}\" but the figure is drawn with {} = {}; the label \
                     must state the dimension's value",
                    d.what,
                    d.new_label,
                    d.what,
                    fmt(d.new_value)
                ),
                "Az ábra egyik felirata nem egyezik az ábra méretével.",
            ));
        }
    }
    out
}

/// Probability tree (plan A.8): the probabilities on the branches under one node add up to 1, and a leaf's own
/// `result` equals the product along its path. A group with a non-numeric probability (`p`, `1 − p`) is skipped, as
/// is a leaf whose path has one. `branches` is the tree's first level (`TreeSpec.branches`, nodes with `prob`,
/// `children`, `result`).
pub fn check_tree(figure: &str, branches: &serde_json::Value) -> Vec<FailReason> {
    use super::util::parse_num;
    use serde_json::Value as Json;
    fn prob(n: &Json) -> Option<(f64, f64)> {
        let s = n.get("prob")?.as_str()?.trim();
        if s.is_empty() {
            return None;
        }
        let num = parse_num(&Json::String(s.to_string()))?;
        let v = num.f();
        v.is_finite().then_some((v, num.tol))
    }
    fn walk(
        figure: &str,
        nodes: &[Json],
        path: &str,
        product: Option<(f64, f64)>,
        out: &mut Vec<FailReason>,
    ) {
        let probs: Vec<Option<(f64, f64)>> = nodes.iter().map(prob).collect();
        if !nodes.is_empty() && probs.iter().all(Option::is_some) {
            let (sum, tol) = probs
                .iter()
                .flatten()
                .fold((0.0, 0.0), |(s, t), (v, e)| (s + v, t + e));
            // Rounded decimals (`0,33` three times) may miss 1 by their rounding, but never by more than 0,02.
            if (sum - 1.0).abs() > tol.min(0.02) + 1e-9 {
                out.push(reason(
                    "tree_probabilities_sum",
                    format!(
                        "figure `{figure}`: the probabilities on the branches {} add up to {}, not 1",
                        if path.is_empty() {
                            "from the start".to_string()
                        } else {
                            format!("after {path}")
                        },
                        fmt(sum)
                    ),
                    "A valószínűségi fa egyik elágazásán a valószínűségek összege nem 1.",
                ));
            }
        }
        for (n, p) in nodes.iter().zip(&probs) {
            let label = n.get("label").and_then(Json::as_str).unwrap_or("?");
            let here = if path.is_empty() {
                label.to_string()
            } else {
                format!("{path} → {label}")
            };
            let prod = match (product, p) {
                (Some((a, ea)), Some((b, eb))) => Some((a * b, ea * b.abs() + eb * a.abs() + ea * eb)),
                _ => None,
            };
            let children = n
                .get("children")
                .and_then(Json::as_array)
                .map_or(&[][..], Vec::as_slice);
            if children.is_empty() {
                let result = n.get("result").and_then(Json::as_str).unwrap_or("").trim();
                if let (Some((want, tol)), false) = (prod, result.is_empty())
                    && let Some(got) = parse_num(&Json::String(result.to_string()))
                    && (got.f() - want).abs() > (got.tol + tol).min(0.02) + 1e-9
                {
                    out.push(reason(
                        "tree_product_mismatch",
                        format!(
                            "figure `{figure}`: the leaf {here} shows {result}, but the product along its path is {}",
                            fmt(want)
                        ),
                        "A valószínűségi fa egyik végpontjánál a szorzat nem egyezik az ágak valószínűségével.",
                    ));
                }
            } else {
                walk(figure, children, &here, prod, out);
            }
        }
    }
    let mut out = Vec::new();
    if let Some(nodes) = branches.as_array() {
        walk(figure, nodes, "", Some((1.0, 0.0)), &mut out);
    }
    out
}

/// The numbers written in a figure label (`c = 13 cm`, `0,3`, `12 km`) in order.
pub fn label_numbers(label: &str) -> Vec<f64> {
    numbers_in_text(label).into_iter().map(|w| w.value).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probability_trees_sum_to_one_and_leaves_show_their_product() {
        let ok = serde_json::json!([
            {"label": "F", "prob": "0,3", "children": [
                {"label": "F", "prob": "0,3", "result": "0,09"}, {"label": "I", "prob": "0,7"}]},
            {"label": "I", "prob": "0,7"}
        ]);
        assert!(check_tree("t", &ok).is_empty());
        let fractions = serde_json::json!([{"prob": "1/6"}, {"prob": "5/6"}]);
        assert!(check_tree("t", &fractions).is_empty());
        let bad_sum = serde_json::json!([{"label": "F", "prob": "0,3"}, {"label": "I", "prob": "0,6"}]);
        assert_eq!(check_tree("t", &bad_sum)[0].code, "tree_probabilities_sum");
        let bad_leaf = serde_json::json!([
            {"label": "F", "prob": "0,5", "children": [{"prob": "0,5", "result": "0,5"}, {"prob": "0,5"}]},
            {"prob": "0,5"}
        ]);
        assert_eq!(check_tree("t", &bad_leaf)[0].code, "tree_product_mismatch");
        // Symbols are not checked.
        assert!(check_tree("t", &serde_json::json!([{"prob": "p"}, {"prob": "1 - p"}])).is_empty());
    }

    #[test]
    fn labels_must_state_the_drawn_dimension_where_the_original_did() {
        let d = |old_label: &str, old_value: f64, new_label: &str, new_value: f64| LabelledDimension {
            what: "a".into(),
            old_label: old_label.into(),
            old_value,
            new_label: new_label.into(),
            new_value,
        };
        assert!(check_label_dimensions("f", &[d("a = 7 cm", 7.0, "a = 9 cm", 9.0)]).is_empty());
        assert!(check_label_dimensions("f", &[d("a = 7{,}5 cm", 7.5, "a = 9,5 cm", 9.5)]).is_empty());
        let bad = check_label_dimensions("f", &[d("a = 7 cm", 7.0, "a = 7 cm", 9.0)]);
        assert_eq!(bad[0].code, "figure_label_mismatch");
        // Not to scale in the original: not checked. No number: not checked.
        assert!(check_label_dimensions("f", &[d("120 m", 5.0, "150 m", 5.0)]).is_empty());
        assert!(check_label_dimensions("f", &[d("a", 7.0, "a", 9.0)]).is_empty());
    }

    fn vals(t: &str) -> Vec<f64> {
        numbers_in_text(t).into_iter().map(|w| w.value).collect()
    }

    #[test]
    fn reads_hungarian_and_latex_numbers() {
        assert_eq!(vals("Az átlag $3{,}5$, a medián 4."), vec![3.5, 4.0]);
        assert_eq!(
            vals("összesen 1\\,200 Ft, azaz 12 000 forint"),
            vec![1200.0, 12000.0]
        );
        assert_eq!(vals("$P = \\frac{1}{6}$ és 2/4"), vec![1.0 / 6.0, 0.5]);
        assert_eq!(vals("$x_1 = -4$, $A_2$ pont"), vec![-4.0]);
        assert_eq!(vals("−2,25 és 30\\%"), vec![-2.25, 30.0]);
        assert_eq!(vals("12 cm és 5cm"), vec![12.0, 5.0]);
    }

    #[test]
    fn numbering_is_not_data() {
        assert_eq!(vals("1. Az ábrán…\n2) Számold ki: 7"), vec![7.0]);
        assert_eq!(
            vals("Lásd az 1. ábrát és a 3. feladatot; 4 pont"),
            Vec::<f64>::new()
        );
        assert_eq!(vals("A 2. sorban 5 tanuló van."), vec![2.0, 5.0]);
        // Integers are exact.
        assert!(!written(&numbers_in_text("7 tanuló"), 6.6));
    }

    #[test]
    fn precision_gives_tolerance() {
        let n = numbers_in_text("kb. 3,33 cm");
        assert!(written(&n, 10.0 / 3.0));
        assert!(!written(&n, 3.34));
    }

    fn num(what: &str, old: f64, new: f64) -> FigureNumber {
        FigureNumber {
            what: what.into(),
            old,
            new,
        }
    }

    #[test]
    fn quoted_numbers_must_follow_the_figure() {
        let old = "Az ábrán 12 km hosszú út látható; a többi út hossza az ábráról olvasható le.";
        let ok = "Az ábrán 15 km hosszú út látható; a többi út hossza az ábráról olvasható le.";
        let bad = "Az ábrán 12 km hosszú út látható; a többi út hossza az ábráról olvasható le.";
        let nums = [num("edge 1 label", 12.0, 15.0), num("edge 2 label", 9.0, 7.0)];
        assert!(check_figure_text("f", old, ok, &nums).is_empty());
        let r = check_figure_text("f", old, bad, &nums);
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].code, "figure_text_mismatch");
        assert!(
            r[0].detail_en.contains("edge 1 label is 15"),
            "{}",
            r[0].detail_en
        );
        // An unchanged value never fails.
        assert!(check_figure_text("f", old, bad, &[num("x", 12.0, 12.0)]).is_empty());
    }

    #[test]
    fn decimals_compare_by_written_precision() {
        let old = "A valószínűség $0{,}3$.";
        let new = "A valószínűség $0{,}35$.";
        assert!(check_figure_text("t", old, new, &[num("p", 0.3, 0.35)]).is_empty());
        assert!(!check_figure_text("t", old, new, &[num("p", 0.3, 0.4)]).is_empty());
    }

    #[test]
    fn label_numbers_in_order() {
        assert_eq!(label_numbers("c = 13 cm"), vec![13.0]);
        assert_eq!(label_numbers("α = 30°"), vec![30.0]);
        assert_eq!(label_numbers("m_a"), Vec::<f64>::new());
        assert_eq!(label_numbers("0,3"), vec![0.3]);
    }
}
