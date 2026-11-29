//! OMML (Office Math Markup Language) emitter for the native `.docx` writer (ADR-008 §2).
//!
//! Structures: `m:f` (fractions), `m:rad` (+`m:deg` / `m:degHide`), `m:sSup` / `m:sSub` / `m:sSubSup`, `m:d`
//! (delimiters, incl. Hungarian `]a; b[`), `m:func` with an upright `m:fName` (`tg`, `ctg`, `log` with its base as
//! `m:sSub`, `lim` as `m:limLow`), `m:acc` with U+20D7 for `\vec{v}` **and** `\overrightarrow{AB}` (Word stretches it
//! over both letters; Pandoc reads it back as `\overrightarrow{AB}`), `m:bar` for `\overline`, cases as `m:d`
//! (`{`, empty end) + `m:eqArr` with `&` alignment points, matrices as `m:m`, sums/integrals as `m:nary`.
//! Letters are italic (default run style); numbers, operators and function names are upright (`m:sty p`);
//! `\text{…}` is a normal-text run (`m:nor`). A decimal number is one run (`3,5`).

use crate::ast::{AccentKind, Font, Kind, Node, Row, TextStyle};
use crate::symbols;

/// Escapes text for XML element content and attribute values.
pub fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            // characters not allowed in XML 1.0
            c if (c as u32) < 0x20 && !matches!(c, '\t' | '\n' | '\r') => {}
            c => out.push(c),
        }
    }
    out
}

pub fn emit(row: &[Node], display: bool) -> String {
    let inner = format!("<m:oMath>{}</m:oMath>", row_xml(row));
    if display {
        format!("<m:oMathPara>{inner}</m:oMathPara>")
    } else {
        inner
    }
}

#[derive(Clone, Copy)]
enum RunStyle {
    Italic,
    Plain,
}

fn run(text: &str, style: RunStyle) -> String {
    run_with(
        text,
        match style {
            RunStyle::Italic => "",
            RunStyle::Plain => "<m:sty m:val=\"p\"/>",
        },
    )
}

fn run_with(text: &str, rpr: &str) -> String {
    let preserve = text.starts_with(' ') || text.ends_with(' ');
    let t_open = if preserve {
        "<m:t xml:space=\"preserve\">"
    } else {
        "<m:t>"
    };
    let rpr = if rpr.is_empty() {
        String::new()
    } else {
        format!("<m:rPr>{rpr}</m:rPr>")
    };
    format!("<m:r>{rpr}{t_open}{}</m:t></m:r>", xml_escape(text))
}

fn e(tag: &str, content: &str) -> String {
    if content.is_empty() {
        format!("<m:{tag}/>")
    } else {
        format!("<m:{tag}>{content}</m:{tag}>")
    }
}

fn attr(tag: &str, val: &str) -> String {
    format!("<m:{tag} m:val=\"{}\"/>", xml_escape(val))
}

fn is_func_base(kind: &Kind) -> bool {
    matches!(kind, Kind::Func { .. })
}

fn is_bigop_base(kind: &Kind) -> bool {
    matches!(kind, Kind::BigOp(_))
}

/// The argument of a function / n-ary operator starting after index `i`: one fence, or a run of operands.
fn take_argument(row: &[Node], i: usize) -> (Vec<&Node>, usize) {
    let mut j = i + 1;
    while j < row.len() && row[j].kind.is_transparent() {
        j += 1;
    }
    if j >= row.len() {
        return (Vec::new(), i + 1);
    }
    if matches!(row[j].kind, Kind::Fenced { .. }) {
        return (vec![&row[j]], j + 1);
    }
    let mut k = j;
    let mut arg = Vec::new();
    while k < row.len() && (row[k].kind.is_operand() || row[k].kind.is_transparent()) {
        if matches!(row[k].kind, Kind::Fenced { .. }) && !arg.is_empty() {
            arg.push(&row[k]);
            k += 1;
            break;
        }
        arg.push(&row[k]);
        k += 1;
    }
    if arg.is_empty() {
        (Vec::new(), i + 1)
    } else {
        (arg, k)
    }
}

fn nodes_xml(nodes: &[&Node]) -> String {
    let owned: Row = nodes.iter().map(|n| (*n).clone()).collect();
    row_xml(&owned)
}

fn row_xml(row: &[Node]) -> String {
    let mut out = String::new();
    let mut i = 0;
    while i < row.len() {
        let node = &row[i];
        let (base, sub, sup) = match &node.kind {
            Kind::Scripts { base, sub, sup } => (&**base, sub.as_ref(), sup.as_ref()),
            _ => (node, None, None),
        };
        if is_func_base(&base.kind) {
            let (arg, next) = take_argument(row, i);
            out.push_str(&func_xml(base, sub, sup, &nodes_xml(&arg)));
            i = next;
            continue;
        }
        if is_bigop_base(&base.kind) {
            let (arg, next) = take_argument(row, i);
            out.push_str(&nary_xml(base, sub, sup, &nodes_xml(&arg)));
            i = next;
            continue;
        }
        out.push_str(&node_xml(node, row, i));
        i += 1;
    }
    out
}

fn func_xml(base: &Node, sub: Option<&Row>, sup: Option<&Row>, arg: &str) -> String {
    let Kind::Func { name, .. } = &base.kind else {
        return String::new();
    };
    let name_run = run(name, RunStyle::Plain);
    let limits = symbols::is_limit_function(name);
    let fname = match (sub, sup) {
        (Some(s), None) if limits => format!(
            "<m:limLow>{}{}</m:limLow>",
            e("e", &name_run),
            e("lim", &row_xml(s))
        ),
        (None, Some(s)) if limits => format!(
            "<m:limUpp>{}{}</m:limUpp>",
            e("e", &name_run),
            e("lim", &row_xml(s))
        ),
        (Some(b), None) => format!("<m:sSub>{}{}</m:sSub>", e("e", &name_run), e("sub", &row_xml(b))),
        (None, Some(p)) => format!("<m:sSup>{}{}</m:sSup>", e("e", &name_run), e("sup", &row_xml(p))),
        (Some(b), Some(p)) => format!(
            "<m:sSubSup>{}{}{}</m:sSubSup>",
            e("e", &name_run),
            e("sub", &row_xml(b)),
            e("sup", &row_xml(p))
        ),
        (None, None) => name_run,
    };
    format!(
        "<m:func><m:funcPr/>{}{}</m:func>",
        e("fName", &fname),
        e("e", arg)
    )
}

fn nary_xml(base: &Node, sub: Option<&Row>, sup: Option<&Row>, arg: &str) -> String {
    let Kind::BigOp(name) = &base.kind else {
        return String::new();
    };
    let chr = symbols::big_op_unicode(name).unwrap_or("∑");
    let integral = name.contains("int");
    let mut pr = attr("chr", chr);
    pr.push_str(&attr("limLoc", if integral { "subSup" } else { "undOvr" }));
    if sub.is_none() {
        pr.push_str(&attr("subHide", "1"));
    }
    if sup.is_none() {
        pr.push_str(&attr("supHide", "1"));
    }
    format!(
        "<m:nary><m:naryPr>{pr}</m:naryPr>{}{}{}</m:nary>",
        e("sub", &sub.map(|r| row_xml(r)).unwrap_or_default()),
        e("sup", &sup.map(|r| row_xml(r)).unwrap_or_default()),
        e("e", arg)
    )
}

fn delim_xml(open: &str, close: &str, body: &str) -> String {
    format!(
        "<m:d><m:dPr>{}{}</m:dPr>{}</m:d>",
        attr("begChr", open),
        attr("endChr", close),
        e("e", body)
    )
}

fn symbol_run(name: &str) -> String {
    let text = symbols::unicode_of(name).unwrap_or(name);
    if symbols::is_greek(name) && name.chars().next().is_some_and(|c| c.is_ascii_lowercase()) {
        run(text, RunStyle::Italic)
    } else {
        run(text, RunStyle::Plain)
    }
}

fn op_text(c: char) -> String {
    match c {
        '-' => "−".into(),
        '*' => "∗".into(),
        '\'' => "′".into(),
        c => c.to_string(),
    }
}

fn accent_chr(kind: AccentKind) -> &'static str {
    match kind {
        AccentKind::Vec | AccentKind::OverRightArrow => "\u{20D7}",
        AccentKind::OverLeftArrow => "\u{20D6}",
        AccentKind::OverLeftRightArrow => "\u{20E1}",
        AccentKind::Bar => "\u{0305}",
        AccentKind::Hat | AccentKind::WideHat => "\u{0302}",
        AccentKind::Tilde | AccentKind::WideTilde => "\u{0303}",
        AccentKind::Dot => "\u{0307}",
        AccentKind::DDot => "\u{0308}",
        AccentKind::Check => "\u{030C}",
        AccentKind::Breve => "\u{0306}",
        AccentKind::Acute => "\u{0301}",
        AccentKind::Grave => "\u{0300}",
        AccentKind::OverLine | AccentKind::UnderLine | AccentKind::OverBrace | AccentKind::UnderBrace => "",
    }
}

fn style_rpr(font: Font) -> &'static str {
    match font {
        Font::Rm => "<m:sty m:val=\"p\"/>",
        Font::It => "<m:sty m:val=\"i\"/>",
        Font::Bold => "<m:sty m:val=\"b\"/>",
        Font::BoldSymbol => "<m:sty m:val=\"bi\"/>",
        Font::Bb => "<m:scr m:val=\"double-struck\"/><m:sty m:val=\"p\"/>",
        Font::Cal => "<m:scr m:val=\"script\"/>",
        Font::Sf => "<m:scr m:val=\"sans-serif\"/>",
        Font::Tt => "<m:scr m:val=\"monospace\"/>",
        Font::Frak => "<m:scr m:val=\"fraktur\"/>",
    }
}

fn is_degree(sup: &Row) -> bool {
    sup.len() == 1 && matches!(&sup[0].kind, Kind::Symbol(s) if s == "circ")
}

fn node_xml(node: &Node, _row: &[Node], _i: usize) -> String {
    match &node.kind {
        Kind::Number(n) => {
            let text = match &n.frac {
                Some(f) => format!("{},{f}", n.int),
                None => n.int.clone(),
            };
            run(&text, RunStyle::Plain)
        }
        Kind::Letter(c) => run(&c.to_string(), RunStyle::Italic),
        Kind::Symbol(s) => symbol_run(s),
        Kind::Op(c) => run(&op_text(*c), RunStyle::Plain),
        Kind::Frac { num, den, .. } => format!(
            "<m:f>{}{}</m:f>",
            e("num", &row_xml(num)),
            e("den", &row_xml(den))
        ),
        Kind::Binom { top, bottom, .. } => delim_xml(
            "(",
            ")",
            &format!(
                "<m:f><m:fPr>{}</m:fPr>{}{}</m:f>",
                attr("type", "noBar"),
                e("num", &row_xml(top)),
                e("den", &row_xml(bottom))
            ),
        ),
        Kind::Sqrt { index, body } => match index {
            Some(ix) => format!(
                "<m:rad>{}{}</m:rad>",
                e("deg", &row_xml(ix)),
                e("e", &row_xml(body))
            ),
            None => format!(
                "<m:rad><m:radPr>{}</m:radPr><m:deg/>{}</m:rad>",
                attr("degHide", "1"),
                e("e", &row_xml(body))
            ),
        },
        Kind::Scripts { base, sub, sup } => {
            let base_xml = row_xml(std::slice::from_ref(&**base));
            match (sub, sup) {
                (None, Some(p)) if is_degree(p) => format!(
                    "<m:sSup>{}{}</m:sSup>",
                    e("e", &base_xml),
                    e("sup", &run("∘", RunStyle::Plain))
                ),
                (None, Some(p)) => format!("<m:sSup>{}{}</m:sSup>", e("e", &base_xml), e("sup", &row_xml(p))),
                (Some(b), None) => format!("<m:sSub>{}{}</m:sSub>", e("e", &base_xml), e("sub", &row_xml(b))),
                (Some(b), Some(p)) => format!(
                    "<m:sSubSup>{}{}{}</m:sSubSup>",
                    e("e", &base_xml),
                    e("sub", &row_xml(b)),
                    e("sup", &row_xml(p))
                ),
                (None, None) => base_xml,
            }
        }
        Kind::Group(row) => row_xml(row),
        Kind::Fenced {
            open, close, body, ..
        } => delim_xml(open.unicode(), close.unicode(), &row_xml(body)),
        Kind::Func { name, .. } => format!(
            "<m:func><m:funcPr/>{}<m:e/></m:func>",
            e("fName", &run(name, RunStyle::Plain))
        ),
        Kind::BigOp(name) => run(symbols::big_op_unicode(name).unwrap_or(name), RunStyle::Plain),
        Kind::Accent { kind, body } => {
            let inner = row_xml(body);
            match kind {
                AccentKind::OverLine => format!(
                    "<m:bar><m:barPr>{}</m:barPr>{}</m:bar>",
                    attr("pos", "top"),
                    e("e", &inner)
                ),
                AccentKind::UnderLine => format!(
                    "<m:bar><m:barPr>{}</m:barPr>{}</m:bar>",
                    attr("pos", "bot"),
                    e("e", &inner)
                ),
                AccentKind::OverBrace => format!(
                    "<m:groupChr><m:groupChrPr>{}{}{}</m:groupChrPr>{}</m:groupChr>",
                    attr("chr", "⏞"),
                    attr("pos", "top"),
                    attr("vertJc", "bot"),
                    e("e", &inner)
                ),
                AccentKind::UnderBrace => format!(
                    "<m:groupChr><m:groupChrPr>{}</m:groupChrPr>{}</m:groupChr>",
                    attr("chr", "⏟"),
                    e("e", &inner)
                ),
                k => format!(
                    "<m:acc><m:accPr>{}</m:accPr>{}</m:acc>",
                    attr("chr", accent_chr(*k)),
                    e("e", &inner)
                ),
            }
        }
        Kind::Overset { over, body, under } => {
            let tag = if *under { "limLow" } else { "limUpp" };
            format!(
                "<m:{tag}>{}{}</m:{tag}>",
                e("e", &row_xml(body)),
                e("lim", &row_xml(over))
            )
        }
        Kind::Text { style, content } => {
            let rpr = match style {
                TextStyle::Normal => "<m:nor/>",
                TextStyle::Bold => "<m:nor/><m:sty m:val=\"b\"/>",
                TextStyle::Italic => "<m:nor/><m:sty m:val=\"i\"/>",
            };
            run_with(content, rpr)
        }
        Kind::Style { font, body } => {
            let simple: Option<String> = body
                .iter()
                .map(|n| match &n.kind {
                    Kind::Letter(c) => Some(c.to_string()),
                    Kind::Number(l) => Some(l.int.clone()),
                    _ => None,
                })
                .collect();
            match simple {
                Some(text) if !text.is_empty() => run_with(&text, style_rpr(*font)),
                _ => row_xml(body),
            }
        }
        Kind::Env { name, rows, .. } => env_xml(name, rows),
        Kind::Space(name) => {
            let w = match name.as_str() {
                "quad" => "\u{2003}",
                "qquad" => "\u{2003}\u{2003}",
                "!" | "negthinspace" => "",
                ";" | "thickspace" | " " | "~" | "space" | "enspace" => "\u{2004}",
                _ => "\u{2009}",
            };
            if w.is_empty() {
                String::new()
            } else {
                run(w, RunStyle::Plain)
            }
        }
        Kind::Modifier(_) => String::new(),
        Kind::Unknown(raw) => run(raw, RunStyle::Plain),
    }
}

fn env_xml(name: &str, rows: &[Vec<Row>]) -> String {
    let matrix_delims = match name {
        "pmatrix" => Some(("(", ")")),
        "bmatrix" => Some(("[", "]")),
        "Bmatrix" => Some(("{", "}")),
        "vmatrix" => Some(("|", "|")),
        "Vmatrix" => Some(("‖", "‖")),
        "matrix" | "array" | "smallmatrix" => Some(("", "")),
        _ => None,
    };
    if let Some((open, close)) = matrix_delims {
        let cols = rows.iter().map(Vec::len).max().unwrap_or(1).max(1);
        let mpr = format!(
            "<m:mPr><m:mcs><m:mc><m:mcPr>{}{}</m:mcPr></m:mc></m:mcs></m:mPr>",
            attr("count", &cols.to_string()),
            attr("mcJc", "center")
        );
        let mrs: String = rows
            .iter()
            .map(|cells| {
                let mut es: String = cells
                    .iter()
                    .map(|c| format!("<m:e>{}</m:e>", row_xml(c)))
                    .collect();
                for _ in cells.len()..cols {
                    es.push_str("<m:e/>");
                }
                format!("<m:mr>{es}</m:mr>")
            })
            .collect();
        let m = format!("<m:m>{mpr}{mrs}</m:m>");
        return if open.is_empty() {
            m
        } else {
            delim_xml(open, close, &m)
        };
    }
    let lines: String = rows
        .iter()
        .map(|cells| {
            let joined = cells
                .iter()
                .map(|c| row_xml(c))
                .collect::<Vec<_>>()
                .join(&run("&", RunStyle::Italic));
            e("e", &joined)
        })
        .collect();
    let arr = format!("<m:eqArr>{lines}</m:eqArr>");
    match name {
        "cases" | "dcases" => delim_xml("{", "", &arr),
        "rcases" => delim_xml("", "}", &arr),
        _ => arr,
    }
}
