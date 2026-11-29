//! Typst math emitter (ADR-004 §5, ADR-008). Output is Typst math markup without the surrounding `$`.
//!
//! Atoms are separated by single spaces so that adjacent letters never merge into a Typst identifier (`a b`, not
//! `ab`) and ASCII digraphs (`<=`, `->`, `!=`) are never formed by accident. Every character Typst would interpret
//! (`/ , ; # $ & _ ^ " \ * ~ ( ) [ ] |` …) is escaped when it is meant literally. Separators `,` / `;` are always
//! escaped, which keeps them out of the argument syntax of `frac(…)`, `cases(…)` etc.

use crate::ast::{AccentKind, Delim, Font, Kind, Node, Row, TextStyle};
use crate::symbols;

/// The decimal-comma encoding — the ONLY place it is decided.
///
/// Typst gives `,` punctuation spacing in math, so `3,5` would render as `3, 5`, and the Phase 0 spike showed that a
/// `math.class("normal", ",")` variable still rendered spaced (ADR-004). A math *string* is set as one unit with no
/// inter-atom spacing, so `"3,5"` renders as a tight `3,5`; its text extracts as `3,5` from the PDF. The exporter
/// workstream verifies the encoding empirically with a rendered-PDF snapshot and may change it here.
pub fn typst_decimal(int: &str, frac: &str) -> String {
    format!("\"{int},{frac}\"")
}

/// Typst string literal.
pub fn typst_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' | '\r' => out.push(' '),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

pub fn emit(row: &[Node]) -> String {
    row_str(row)
}

fn row_str(row: &[Node]) -> String {
    let mut out = String::new();
    for node in row {
        let piece = node_str(node);
        if piece.is_empty() {
            continue;
        }
        let tight = matches!(node.kind, Kind::Op('\'' | '!'));
        if !out.is_empty() && !tight {
            out.push(' ');
        }
        out.push_str(&piece);
    }
    out
}

/// A function argument: never empty (an empty argument would be a syntax error).
fn arg(row: &[Node]) -> String {
    let s = row_str(row);
    if s.is_empty() { "\"\"".into() } else { s }
}

fn script(row: &Row) -> String {
    if row.len() == 1 {
        match &row[0].kind {
            Kind::Letter(c) if c.is_ascii_alphabetic() => return c.to_string(),
            Kind::Number(n) if n.frac.is_none() => return n.int.clone(),
            _ => {}
        }
    }
    format!("({})", arg(row))
}

fn escape_char(c: char) -> String {
    match c {
        '/' | ',' | ';' | '#' | '$' | '&' | '_' | '^' | '"' | '\\' | '*' | '~' | '(' | ')' | '[' | ']'
        | '{' | '}' | '|' | '@' | '`' | '<' | '>' | '=' | ':' | '.' | '!' | '?' | '\'' | '%' => {
            format!("\\{c}")
        }
        '⟨' | '⟩' | '⌊' | '⌋' | '⌈' | '⌉' | '‖' => format!("\\{c}"),
        c => c.to_string(),
    }
}

fn op_str(c: char) -> String {
    match c {
        '+' | '-' | '=' | '<' | '>' | ':' | '.' | '?' => c.to_string(),
        '\'' => "'".into(),
        '!' => "!".into(),
        c => escape_char(c),
    }
}

fn symbol_str(name: &str) -> String {
    match name {
        "bmod" => "mod".into(),
        "circ" => "∘".into(),
        _ => {
            let u = symbols::unicode_of(name).unwrap_or("");
            let mut chars = u.chars();
            match (chars.next(), chars.next()) {
                (Some(c), None) => escape_char(c),
                (None, _) => typst_string(name),
                _ => typst_string(u),
            }
        }
    }
}

const TYPST_OPS: &[&str] = &[
    "arccos", "arcsin", "arctan", "arg", "cos", "cosh", "cot", "coth", "csc", "deg", "det", "dim", "exp",
    "gcd", "hom", "inf", "ker", "lg", "lim", "liminf", "limsup", "ln", "log", "max", "min", "Pr", "sec",
    "sin", "sinh", "sup", "tan", "tanh",
];

fn func_str(name: &str, operatorname: bool) -> String {
    if !operatorname && TYPST_OPS.contains(&name) {
        return name.to_string();
    }
    if symbols::is_limit_function(name) {
        format!("op({}, limits: #true)", typst_string(name))
    } else {
        format!("op({})", typst_string(name))
    }
}

fn fenced(open: Delim, close: Delim, body: &[Node]) -> String {
    let b = row_str(body);
    match (open, close) {
        (Delim::LParen, Delim::RParen) => format!("( {b} )"),
        (Delim::LBracket, Delim::RBracket) => format!("[ {b} ]"),
        (Delim::LBrace, Delim::RBrace) => format!("{{ {b} }}"),
        (Delim::Vert | Delim::LVert, Delim::Vert | Delim::RVert) => format!("abs({})", arg(body)),
        (Delim::DVert | Delim::LDVert, Delim::DVert | Delim::RDVert) => format!("norm({})", arg(body)),
        (Delim::LFloor, Delim::RFloor) => format!("floor({})", arg(body)),
        (Delim::LCeil, Delim::RCeil) => format!("ceil({})", arg(body)),
        (Delim::LAngle, Delim::RAngle) => format!("⟨ {b} ⟩"),
        _ => {
            let o: String = open.unicode().chars().map(escape_char).collect();
            let c: String = close.unicode().chars().map(escape_char).collect();
            [o, b, c]
                .into_iter()
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(" ")
        }
    }
}

fn accent(kind: AccentKind, body: &[Node]) -> String {
    let a = arg(body);
    match kind {
        AccentKind::Vec | AccentKind::OverRightArrow => format!("arrow({a})"),
        AccentKind::OverLeftArrow => format!("accent({a}, arrow.l)"),
        AccentKind::OverLeftRightArrow => format!("accent({a}, arrow.l.r)"),
        AccentKind::OverLine => format!("overline({a})"),
        AccentKind::UnderLine => format!("underline({a})"),
        AccentKind::Bar => format!("macron({a})"),
        AccentKind::Hat | AccentKind::WideHat => format!("hat({a})"),
        AccentKind::Tilde | AccentKind::WideTilde => format!("tilde({a})"),
        AccentKind::Dot => format!("dot({a})"),
        AccentKind::DDot => format!("dot.double({a})"),
        AccentKind::Check => format!("caron({a})"),
        AccentKind::Breve => format!("breve({a})"),
        AccentKind::Acute => format!("acute({a})"),
        AccentKind::Grave => format!("grave({a})"),
        AccentKind::OverBrace => format!("overbrace({a})"),
        AccentKind::UnderBrace => format!("underbrace({a})"),
    }
}

fn style(font: Font, body: &[Node]) -> String {
    if font == Font::Bb
        && let [n] = body
        && let Kind::Letter(c @ ('N' | 'Z' | 'Q' | 'R' | 'C')) = n.kind
    {
        return format!("{c}{c}");
    }
    let a = arg(body);
    match font {
        Font::Rm => format!("upright({a})"),
        Font::It => format!("italic({a})"),
        Font::Bold | Font::BoldSymbol => format!("bold({a})"),
        Font::Bb => format!("bb({a})"),
        Font::Cal => format!("cal({a})"),
        Font::Sf => format!("sans({a})"),
        Font::Tt => format!("mono({a})"),
        Font::Frak => format!("frak({a})"),
    }
}

fn env(name: &str, rows: &[Vec<Row>]) -> String {
    let delim = match name {
        "pmatrix" => Some("\"(\""),
        "bmatrix" => Some("\"[\""),
        "Bmatrix" => Some("\"{\""),
        "vmatrix" => Some("\"|\""),
        "Vmatrix" => Some("\"‖\""),
        "matrix" | "array" | "smallmatrix" => Some("#none"),
        _ => None,
    };
    if let Some(d) = delim {
        let body = rows
            .iter()
            .map(|cells| cells.iter().map(|c| arg(c)).collect::<Vec<_>>().join(", "))
            .collect::<Vec<_>>()
            .join("; ");
        return format!("mat(delim: {d}, {body})");
    }
    let lines: Vec<String> = rows
        .iter()
        .map(|cells| cells.iter().map(|c| row_str(c)).collect::<Vec<_>>().join(" & "))
        .collect();
    match name {
        "cases" | "dcases" => {
            let body = lines
                .iter()
                .map(|l| {
                    if l.trim().is_empty() {
                        "\"\"".to_string()
                    } else {
                        l.clone()
                    }
                })
                .collect::<Vec<_>>()
                .join(", ");
            format!("cases({body})")
        }
        "rcases" => {
            let body = lines
                .iter()
                .map(|l| {
                    if l.trim().is_empty() {
                        "\"\"".to_string()
                    } else {
                        l.clone()
                    }
                })
                .collect::<Vec<_>>()
                .join(", ");
            format!("cases(reverse: #true, {body})")
        }
        _ => lines.join(" \\\n"),
    }
}

fn is_degree(sup: &Row) -> bool {
    sup.len() == 1 && matches!(&sup[0].kind, Kind::Symbol(s) if s == "circ")
}

fn node_str(node: &Node) -> String {
    match &node.kind {
        Kind::Number(n) => match &n.frac {
            Some(f) => typst_decimal(&n.int, f),
            None => n.int.clone(),
        },
        Kind::Letter(c) => {
            if c.is_alphabetic() {
                c.to_string()
            } else {
                escape_char(*c)
            }
        }
        Kind::Symbol(s) => symbol_str(s),
        Kind::Op(c) => op_str(*c),
        Kind::Frac { num, den, .. } => format!("frac({}, {})", arg(num), arg(den)),
        Kind::Binom { top, bottom, .. } => format!("binom({}, {})", arg(top), arg(bottom)),
        Kind::Sqrt { index, body } => match index {
            Some(ix) => format!("root({}, {})", arg(ix), arg(body)),
            None => format!("sqrt({})", arg(body)),
        },
        Kind::Scripts { base, sub, sup } => {
            let mut b = node_str(base);
            if b.is_empty() {
                b = "\"\"".into();
            }
            if sub.is_none() && sup.as_ref().is_some_and(is_degree) {
                return format!("{b} degree");
            }
            if let Some(s) = sub {
                b.push('_');
                b.push_str(&script(s));
            }
            if let Some(p) = sup {
                b.push('^');
                if is_degree(p) {
                    b.push_str("degree");
                } else {
                    b.push_str(&script(p));
                }
            }
            b
        }
        Kind::Group(row) => row_str(row),
        Kind::Fenced {
            open, close, body, ..
        } => fenced(*open, *close, body),
        Kind::Func { name, operatorname } => func_str(name, *operatorname),
        Kind::BigOp(name) => symbols::big_op_unicode(name).unwrap_or("∑").to_string(),
        Kind::Accent { kind, body } => accent(*kind, body),
        Kind::Overset { over, body, under } => {
            let pos = if *under { "b" } else { "t" };
            format!("attach(limits({}), {pos}: {})", arg(body), arg(over))
        }
        Kind::Text { style, content } => {
            let s = typst_string(content);
            match style {
                TextStyle::Normal => s,
                TextStyle::Bold => format!("bold({s})"),
                TextStyle::Italic => format!("italic({s})"),
            }
        }
        Kind::Style { font, body } => style(*font, body),
        Kind::Env { name, rows, .. } => env(name, rows),
        Kind::Space(name) => match name.as_str() {
            "," | "thinspace" => "thin".into(),
            ":" | ">" | "medspace" => "med".into(),
            ";" | "thickspace" => "thick".into(),
            "quad" => "quad".into(),
            "qquad" => "wide".into(),
            "!" | "negthinspace" => String::new(),
            _ => "space".into(),
        },
        Kind::Modifier(_) => String::new(),
        Kind::Unknown(raw) => typst_string(raw),
    }
}
