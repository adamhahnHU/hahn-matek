//! OMML → LaTeX: the inverse of `hm_math_core::omml` (ADR-008 §2, ADR-012).
//!
//! Covers what Word's equation editor and our own writer produce: fractions (`m:f`, incl. linear / no-bar),
//! radicals with and without index (`m:rad`), scripts (`m:sSub`, `m:sSup`, `m:sSubSup`, `m:sPre`), delimiters
//! (`m:d`, incl. Hungarian `]a; b[` and separators), n-ary operators (`m:nary`), functions (`m:func`, with `log`
//! bases and `lim` limits), matrices (`m:m`, `pmatrix`/`bmatrix`/`vmatrix` when fenced), equation arrays
//! (`m:eqArr` → `cases` inside a left brace, `aligned` otherwise), accents (`m:acc`, vector arrow → `\vec` /
//! `\overrightarrow`), bars, group characters, `m:limLow` / `m:limUpp`, boxes and phantoms, normal-text runs
//! (`m:nor` → `\text{…}`) and math alphabets (`m:scr` double-struck → `\mathbb`). The result is raw LaTeX; callers
//! normalize it through `hm-math-core`.

use roxmltree::Node;

use super::ns::{Ns, attr, child, children, in_ns, is, on_off, prop_val};
use super::tex;

#[derive(Debug, Clone, Copy, Default)]
struct Ctx {
    /// `&` is an alignment point.
    in_array: bool,
    /// Plain runs are function names (inside `m:fName`).
    fname: bool,
}

/// Converts one `m:oMath` element (or any OMML container) to raw LaTeX.
pub fn omml_to_latex(node: Node<'_, '_>) -> String {
    let s = content(node, Ctx::default());
    s.trim().to_string()
}

/// LaTeX of all element children (properties skipped).
fn content(node: Node<'_, '_>, ctx: Ctx) -> String {
    let mut out = String::new();
    for c in node.children().filter(Node::is_element) {
        let piece = element(c, ctx);
        // keep commands like `\alpha` from gluing to a following letter
        if out.ends_with(|ch: char| ch.is_ascii_alphabetic())
            && ends_with_command(&out)
            && piece.starts_with(|ch: char| ch.is_ascii_alphabetic())
        {
            out.push(' ');
        }
        out.push_str(&piece);
    }
    out
}

fn ends_with_command(s: &str) -> bool {
    let trimmed = s.trim_end_matches(|c: char| c.is_ascii_alphabetic());
    trimmed.ends_with('\\')
}

/// LaTeX of the child `m:<name>` (empty when absent).
fn arg(node: Node<'_, '_>, name: &str, ctx: Ctx) -> String {
    child(node, Ns::M, name)
        .map(|c| content(c, ctx).trim().to_string())
        .unwrap_or_default()
}

fn element(node: Node<'_, '_>, ctx: Ctx) -> String {
    let name = node.tag_name().name();
    if name.ends_with("Pr") {
        return String::new();
    }
    if !in_ns(node, Ns::M) {
        // `w:r` inside math (rare), bookmarks, proofing marks, alternate content…
        if is(node, Ns::W, "r") {
            return run(node, ctx);
        }
        if is(node, Ns::W, "t") {
            return tex::math_text(node.text().unwrap_or_default(), ctx.in_array);
        }
        if node.tag_name().name() == "AlternateContent" {
            return node
                .children()
                .find(|c| c.tag_name().name() == "Choice")
                .map(|c| content(c, ctx))
                .unwrap_or_default();
        }
        return content(node, ctx);
    }
    let inner = Ctx { fname: false, ..ctx };
    match name {
        "r" => run(node, ctx),
        "f" => fraction(node, inner),
        "rad" => radical(node, inner),
        "sSup" => format!(
            "{}^{{{}}}",
            tex::script_base(&arg(node, "e", ctx)),
            arg(node, "sup", inner)
        ),
        "sSub" => format!(
            "{}_{{{}}}",
            tex::script_base(&arg(node, "e", ctx)),
            arg(node, "sub", inner)
        ),
        "sSubSup" => format!(
            "{}_{{{}}}^{{{}}}",
            tex::script_base(&arg(node, "e", ctx)),
            arg(node, "sub", inner),
            arg(node, "sup", inner)
        ),
        "sPre" => format!(
            "{{}}_{{{}}}^{{{}}}{}",
            arg(node, "sub", inner),
            arg(node, "sup", inner),
            tex::script_base(&arg(node, "e", inner))
        ),
        "d" => delimiter(node, inner),
        "nary" => nary(node, inner),
        "func" => {
            let fname = arg(node, "fName", Ctx { fname: true, ..inner });
            let body = arg(node, "e", inner);
            if body.is_empty() {
                fname
            } else {
                format!("{} {body}", fname.trim_end())
            }
        }
        "acc" => {
            let chr = prop_val(node, Ns::M, "accPr", "chr").unwrap_or("\u{0302}");
            let body = arg(node, "e", inner);
            match tex::accent_command(chr, tex::is_wide(&body)) {
                Some(cmd) => format!("\\{cmd}{{{body}}}"),
                None => body,
            }
        }
        "bar" => {
            let body = arg(node, "e", inner);
            if prop_val(node, Ns::M, "barPr", "pos") == Some("top") {
                format!("\\overline{{{body}}}")
            } else {
                format!("\\underline{{{body}}}")
            }
        }
        "groupChr" => {
            let chr = prop_val(node, Ns::M, "groupChrPr", "chr").unwrap_or("\u{23DF}");
            let body = arg(node, "e", inner);
            match chr {
                "\u{23DE}" | "\u{FE37}" => format!("\\overbrace{{{body}}}"),
                "\u{23DF}" | "\u{FE38}" => format!("\\underbrace{{{body}}}"),
                _ => body,
            }
        }
        "limLow" | "limUpp" => {
            let base = arg(node, "e", ctx);
            let lim = arg(node, "lim", inner);
            let low = name == "limLow";
            if ctx.fname || is_function_latex(&base) {
                format!("{}{}{{{lim}}}", base.trim_end(), if low { "_" } else { "^" })
            } else if low {
                format!("\\underset{{{lim}}}{{{base}}}")
            } else {
                format!("\\overset{{{lim}}}{{{base}}}")
            }
        }
        "m" => format!("\\begin{{matrix}}{}\\end{{matrix}}", matrix_rows(node, inner)),
        "eqArr" => format!("\\begin{{aligned}}{}\\end{{aligned}}", eq_rows(node, inner)),
        "phant" => {
            let show = child(node, Ns::M, "phantPr")
                .and_then(|p| child(p, Ns::M, "show"))
                .is_none_or(|s| on_off(s, Ns::M));
            if show {
                arg(node, "e", inner)
            } else {
                String::new()
            }
        }
        "t" => tex::math_text(node.text().unwrap_or_default(), ctx.in_array),
        // e, num, den, box, borderBox, oMath, fName, … are transparent containers
        _ => content(node, ctx),
    }
}

fn is_function_latex(s: &str) -> bool {
    let t = s.trim();
    t.strip_prefix('\\')
        .is_some_and(|name| tex::is_function_word(name.trim()))
        || t.starts_with("\\operatorname{")
}

fn run(node: Node<'_, '_>, ctx: Ctx) -> String {
    let text: String = node
        .children()
        .filter(|c| is(*c, Ns::M, "t") || is(*c, Ns::W, "t"))
        .filter_map(|c| c.text())
        .collect();
    if text.is_empty() {
        return String::new();
    }
    let rpr = child(node, Ns::M, "rPr");
    let normal = rpr.is_some_and(|p| child(p, Ns::M, "nor").is_some_and(|n| on_off(n, Ns::M)));
    let scr = rpr
        .and_then(|p| child(p, Ns::M, "scr"))
        .and_then(|s| attr(s, Ns::M, "val"));
    let sty = rpr
        .and_then(|p| child(p, Ns::M, "sty"))
        .and_then(|s| attr(s, Ns::M, "val"));
    if normal {
        return format!("\\text{{{}}}", tex::escape_text(&text));
    }
    let word = text.trim();
    if ctx.fname && !word.is_empty() && word.chars().all(char::is_alphabetic) {
        return tex::function_name(word);
    }
    let letters_only = !word.is_empty() && word.chars().all(|c| c.is_ascii_alphabetic());
    match scr {
        Some("double-struck") if letters_only => return wrap_each("mathbb", word),
        Some("script") if letters_only => return wrap_each("mathcal", word),
        Some("fraktur") if letters_only => return format!("\\mathfrak{{{word}}}"),
        _ => {}
    }
    match sty {
        Some("b") if letters_only => return format!("\\mathbf{{{word}}}"),
        Some("bi") if letters_only => return format!("\\boldsymbol{{{word}}}"),
        Some("p") if letters_only && word.len() > 1 => {
            return if tex::is_function_word(word) {
                tex::function_name(word)
            } else {
                format!("\\mathrm{{{word}}}")
            };
        }
        _ => {}
    }
    if letters_only && word.len() > 1 && tex::is_function_word(word) {
        return tex::function_name(word);
    }
    tex::math_text(&text, ctx.in_array)
}

fn wrap_each(cmd: &str, word: &str) -> String {
    word.chars().map(|c| format!("\\{cmd}{{{c}}}")).collect()
}

fn fraction(node: Node<'_, '_>, ctx: Ctx) -> String {
    let num = arg(node, "num", ctx);
    let den = arg(node, "den", ctx);
    match prop_val(node, Ns::M, "fPr", "type") {
        Some("lin") => format!("{}/{}", tex::script_base(&num), tex::script_base(&den)),
        Some("noBar") => format!("\\binom{{{num}}}{{{den}}}"),
        _ => format!("\\frac{{{num}}}{{{den}}}"),
    }
}

fn radical(node: Node<'_, '_>, ctx: Ctx) -> String {
    let body = arg(node, "e", ctx);
    let hidden = child(node, Ns::M, "radPr")
        .and_then(|p| child(p, Ns::M, "degHide"))
        .is_some_and(|d| on_off(d, Ns::M));
    let deg = arg(node, "deg", ctx);
    if hidden || deg.is_empty() || deg == "2" {
        format!("\\sqrt{{{body}}}")
    } else {
        format!("\\sqrt[{deg}]{{{body}}}")
    }
}

/// The only meaningful child element of `e` (ignoring properties), if there is exactly one.
fn single_child<'a, 'i>(e: Node<'a, 'i>) -> Option<Node<'a, 'i>> {
    let mut it = e
        .children()
        .filter(|c| c.is_element() && !c.tag_name().name().ends_with("Pr"));
    let first = it.next()?;
    it.next().is_none().then_some(first)
}

fn delimiter(node: Node<'_, '_>, ctx: Ctx) -> String {
    let pr = child(node, Ns::M, "dPr");
    let get = |name: &str, default: &'static str| -> String {
        pr.and_then(|p| child(p, Ns::M, name))
            .map(|c| attr(c, Ns::M, "val").unwrap_or("").to_string())
            .unwrap_or_else(|| default.to_string())
    };
    let open = get("begChr", "(");
    let close = get("endChr", ")");
    let sep = get("sepChr", "|");
    let es: Vec<Node<'_, '_>> = children(node, Ns::M, "e").collect();

    if es.len() == 1
        && let Some(only) = single_child(es[0])
    {
        // cases / rcases
        if is(only, Ns::M, "eqArr") {
            match (open.as_str(), close.as_str()) {
                ("{", "") => {
                    return format!("\\begin{{cases}}{}\\end{{cases}}", eq_rows(only, ctx));
                }
                ("", "}") => {
                    return format!("\\begin{{rcases}}{}\\end{{rcases}}", eq_rows(only, ctx));
                }
                _ => {}
            }
        }
        // fenced matrices
        if is(only, Ns::M, "m") {
            let env = match (open.as_str(), close.as_str()) {
                ("(", ")") => Some("pmatrix"),
                ("[", "]") => Some("bmatrix"),
                ("{", "}") => Some("Bmatrix"),
                ("|", "|") => Some("vmatrix"),
                ("‖", "‖") => Some("Vmatrix"),
                _ => None,
            };
            if let Some(env) = env {
                return format!("\\begin{{{env}}}{}\\end{{{env}}}", matrix_rows(only, ctx));
            }
        }
        // binomial coefficient
        if is(only, Ns::M, "f")
            && prop_val(only, Ns::M, "fPr", "type") == Some("noBar")
            && open == "("
            && close == ")"
        {
            return fraction(only, ctx);
        }
    }
    let sep_tex = match sep.as_str() {
        "" => String::new(),
        "|" => " \\mid ".to_string(),
        s => tex::math_text(s, false),
    };
    let body = es
        .iter()
        .map(|e| content(*e, ctx).trim().to_string())
        .collect::<Vec<_>>()
        .join(&sep_tex);
    format!("\\left{} {body} \\right{}", tex::delim(&open), tex::delim(&close))
}

fn nary(node: Node<'_, '_>, ctx: Ctx) -> String {
    let pr = child(node, Ns::M, "naryPr");
    let chr = pr
        .and_then(|p| child(p, Ns::M, "chr"))
        .and_then(|c| attr(c, Ns::M, "val"))
        .unwrap_or("∫");
    let hidden = |name: &str| {
        pr.and_then(|p| child(p, Ns::M, name))
            .is_some_and(|h| on_off(h, Ns::M))
    };
    let op = hm_math_core::symbols::BIG_OPS
        .iter()
        .find(|(_, u)| *u == chr)
        .map(|(n, _)| format!("\\{n}"))
        .unwrap_or_else(|| match chr {
            "⋁" => "\\bigvee".into(),
            "⋀" => "\\bigwedge".into(),
            other => tex::math_text(other, false),
        });
    let sub = arg(node, "sub", ctx);
    let sup = arg(node, "sup", ctx);
    let mut out = op;
    if !hidden("subHide") && !sub.is_empty() {
        out.push_str(&format!("_{{{sub}}}"));
    }
    if !hidden("supHide") && !sup.is_empty() {
        out.push_str(&format!("^{{{sup}}}"));
    }
    let body = arg(node, "e", ctx);
    if !body.is_empty() {
        out.push(' ');
        out.push_str(&body);
    }
    out
}

fn matrix_rows(m: Node<'_, '_>, ctx: Ctx) -> String {
    let cell_ctx = Ctx {
        in_array: false,
        ..ctx
    };
    children(m, Ns::M, "mr")
        .map(|mr| {
            children(mr, Ns::M, "e")
                .map(|e| content(e, cell_ctx).trim().to_string())
                .collect::<Vec<_>>()
                .join(" & ")
        })
        .collect::<Vec<_>>()
        .join(" \\\\ ")
}

fn eq_rows(arr: Node<'_, '_>, ctx: Ctx) -> String {
    let row_ctx = Ctx {
        in_array: true,
        ..ctx
    };
    children(arr, Ns::M, "e")
        .map(|e| content(e, row_ctx).trim().to_string())
        .collect::<Vec<_>>()
        .join(" \\\\ ")
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn conv(inner: &str) -> String {
        let xml = format!(
            "<m:oMath xmlns:m=\"http://schemas.openxmlformats.org/officeDocument/2006/math\">{inner}</m:oMath>"
        );
        let doc = roxmltree::Document::parse(&xml).unwrap();
        omml_to_latex(doc.root_element())
    }

    fn same(omml_inner: &str, expected: &str) {
        let got = conv(omml_inner);
        assert!(
            hm_math_core::same_math(&got, expected),
            "got {got:?}, normalized {:?}, expected {expected:?}",
            hm_math_core::normalize(&got).latex
        );
    }

    #[test]
    fn word_style_fraction_and_root_with_index() {
        same(
            "<m:f><m:num><m:r><m:t>1</m:t></m:r></m:num><m:den><m:r><m:t>2</m:t></m:r></m:den></m:f>",
            "\\frac{1}{2}",
        );
        same(
            "<m:rad><m:deg><m:r><m:t>3</m:t></m:r></m:deg><m:e><m:r><m:t>x</m:t></m:r></m:e></m:rad>",
            "\\sqrt[3]{x}",
        );
        same(
            "<m:rad><m:radPr><m:degHide m:val=\"1\"/></m:radPr><m:deg/><m:e><m:r><m:t>2</m:t></m:r></m:e></m:rad>",
            "\\sqrt{2}",
        );
    }

    #[test]
    fn delimiters_default_to_parentheses_and_support_hungarian_intervals() {
        same(
            "<m:d><m:e><m:r><m:t>a+b</m:t></m:r></m:e></m:d>",
            "\\left(a+b\\right)",
        );
        let open = conv(
            "<m:d><m:dPr><m:begChr m:val=\"]\"/><m:endChr m:val=\"[\"/></m:dPr><m:e><m:r><m:t>a;b</m:t></m:r></m:e></m:d>",
        );
        assert!(open.contains("\\left]") && open.contains("\\right["), "{open}");
    }

    #[test]
    fn decimal_comma_run_and_text_run() {
        same("<m:r><m:t>3,5</m:t></m:r>", "3{,}5");
        let t = conv("<m:r><m:rPr><m:nor/></m:rPr><m:t xml:space=\"preserve\"> cm</m:t></m:r>");
        assert_eq!(t, "\\text{ cm}");
    }

    #[test]
    fn functions_and_limits() {
        same(
            "<m:func><m:fName><m:r><m:rPr><m:sty m:val=\"p\"/></m:rPr><m:t>tg</m:t></m:r></m:fName><m:e><m:r><m:t>x</m:t></m:r></m:e></m:func>",
            "\\operatorname{tg} x",
        );
        same(
            "<m:func><m:fName><m:limLow><m:e><m:r><m:t>lim</m:t></m:r></m:e><m:lim><m:r><m:t>x→0</m:t></m:r></m:lim></m:limLow></m:fName><m:e><m:r><m:t>x</m:t></m:r></m:e></m:func>",
            "\\lim_{x\\to 0} x",
        );
    }

    #[test]
    fn nary_sum_with_limits() {
        same(
            "<m:nary><m:naryPr><m:chr m:val=\"∑\"/></m:naryPr><m:sub><m:r><m:t>i=1</m:t></m:r></m:sub><m:sup><m:r><m:t>n</m:t></m:r></m:sup><m:e><m:r><m:t>i</m:t></m:r></m:e></m:nary>",
            "\\sum_{i=1}^{n} i",
        );
    }
}
