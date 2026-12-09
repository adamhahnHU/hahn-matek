//! Canonical LaTeX emitter with deterministic spacing. Round-trip stable: parsing the output yields the same tree.

use crate::ast::{DecSep, Delim, FracStyle, Kind, Node, NumberLit, Row, prev_index};
use crate::symbols::{self, Class};

/// Emits a row as canonical LaTeX.
pub fn emit(row: &[Node]) -> String {
    let mut out = String::new();
    emit_row(row, &mut out);
    out
}

pub(crate) fn number(n: &NumberLit) -> String {
    match &n.frac {
        None => n.int.clone(),
        Some(f) => match n.sep {
            DecSep::Period => format!("{}.{f}", n.int),
            DecSep::BraceComma => format!("{}{{,}}{f}", n.int),
            DecSep::TightComma => format!("{},{f}", n.int),
        },
    }
}

/// Whether the node at `i` is a sign/binary operator used in binary position.
pub(crate) fn is_binary_position(row: &[Node], i: usize) -> bool {
    prev_index(row, i).is_some_and(|j| row[j].kind.is_operand())
}

fn is_sign(kind: &Kind) -> bool {
    match kind {
        Kind::Op(c) => matches!(c, '+' | '-'),
        Kind::Symbol(s) => matches!(s.as_str(), "pm" | "mp"),
        _ => false,
    }
}

fn is_func_like(kind: &Kind) -> bool {
    match kind {
        Kind::Func { .. } | Kind::BigOp(_) => true,
        Kind::Scripts { base, .. } => matches!(base.kind, Kind::Func { .. } | Kind::BigOp(_)),
        _ => false,
    }
}

/// `(space_before, space_after)` for the node at `i`.
pub(crate) fn spacing(row: &[Node], i: usize) -> (bool, bool) {
    let kind = &row[i].kind;
    if is_sign(kind) {
        let b = is_binary_position(row, i);
        return (b, b);
    }
    match kind {
        Kind::Op('=' | '<' | '>' | ':') => (true, true),
        Kind::Op(',' | ';') => (false, true),
        Kind::Symbol(s) => match symbols::class_of(s) {
            Class::Bin | Class::Rel => (true, true),
            Class::Punct => (false, true),
            _ => (false, false),
        },
        k if is_func_like(k) => {
            let next = row.get(i + 1).map(|n| &n.kind);
            let tight = match next {
                None => true,
                Some(Kind::Fenced { open, .. }) => matches!(open, Delim::LParen | Delim::LBracket),
                Some(Kind::Op(c)) => matches!(c, '(' | ')' | ',' | ';' | '!' | '\''),
                _ => false,
            };
            (false, !tight)
        }
        _ => (false, false),
    }
}

/// Whether two pieces would lex differently when concatenated without a space.
pub(crate) fn needs_guard(buf: &str, piece: &str) -> bool {
    let (Some(last), Some(first)) = (buf.chars().next_back(), piece.chars().next()) else {
        return false;
    };
    if last.is_ascii_digit() && first.is_ascii_digit() {
        return true;
    }
    if last == '.' && first.is_ascii_digit() {
        return true;
    }
    if "+-<>!=".contains(last) && "-+=>".contains(first) {
        return true;
    }
    if first.is_ascii_alphabetic() && last.is_ascii_alphabetic() {
        let letters = buf.chars().rev().take_while(|c| c.is_ascii_alphabetic()).count();
        let before = &buf[..buf.len() - letters];
        let slashes = before.chars().rev().take_while(|&c| c == '\\').count();
        return slashes % 2 == 1;
    }
    false
}

pub(crate) fn push_piece(buf: &mut String, piece: &str, want_space: bool) {
    if piece.is_empty() {
        return;
    }
    if !buf.is_empty() && (want_space || needs_guard(buf, piece)) && !buf.ends_with(' ') {
        buf.push(' ');
    }
    buf.push_str(piece);
}

fn emit_row(row: &[Node], out: &mut String) {
    let mut buf = String::new();
    let mut prev_after = false;
    for (i, node) in row.iter().enumerate() {
        let (before, after) = spacing(row, i);
        let piece = node_str(node);
        push_piece(&mut buf, &piece, i > 0 && (prev_after || before));
        prev_after = after;
    }
    push_piece(out, &buf, false);
}

fn row_str(row: &[Node]) -> String {
    let mut s = String::new();
    emit_row(row, &mut s);
    s
}

fn braced(row: &[Node]) -> String {
    format!("{{{}}}", row_str(row))
}

fn is_simple_script(row: &Row) -> bool {
    if row.len() != 1 {
        return false;
    }
    match &row[0].kind {
        Kind::Number(n) => n.frac.is_none() && n.int.len() == 1,
        Kind::Letter(c) => c.is_ascii_alphabetic(),
        Kind::Symbol(s) => s.chars().all(|c| c.is_ascii_alphabetic()),
        _ => false,
    }
}

fn script_arg(row: &Row) -> String {
    if is_simple_script(row) {
        row_str(row)
    } else {
        braced(row)
    }
}

fn frac_cmd(style: FracStyle, base: &str) -> String {
    match style {
        FracStyle::Normal => format!("\\{base}"),
        FracStyle::Display => format!("\\d{base}"),
        FracStyle::Text => format!("\\t{base}"),
    }
}

fn node_str(node: &Node) -> String {
    match &node.kind {
        Kind::Number(n) => number(n),
        Kind::Letter(c) => c.to_string(),
        Kind::Symbol(s) => format!("\\{s}"),
        Kind::Op(c) => c.to_string(),
        Kind::Frac { num, den, style } => {
            format!("{}{}{}", frac_cmd(*style, "frac"), braced(num), braced(den))
        }
        Kind::Binom { top, bottom, style } => {
            format!("{}{}{}", frac_cmd(*style, "binom"), braced(top), braced(bottom))
        }
        Kind::Sqrt { index, body } => match index {
            Some(ix) => format!("\\sqrt[{}]{}", row_str(ix), braced(body)),
            None => format!("\\sqrt{}", braced(body)),
        },
        Kind::Scripts { base, sub, sup } => {
            // A scripted base (`x^a` that gets a second `^`) is braced, so re-parsing yields the same tree
            // (otherwise `{}_{}^{}^{}` would regroup and normalization would not be idempotent).
            let mut s = if matches!(base.kind, Kind::Scripts { .. }) {
                format!("{{{}}}", node_str(base))
            } else {
                node_str(base)
            };
            if let Some(sub) = sub {
                s.push('_');
                s.push_str(&script_arg(sub));
            }
            if let Some(sup) = sup {
                s.push('^');
                s.push_str(&script_arg(sup));
            }
            s
        }
        Kind::Group(row) => braced(row),
        Kind::Fenced {
            open,
            close,
            body,
            sized,
        } => {
            let mut s = String::new();
            if *sized {
                s.push_str("\\left");
            }
            push_piece(&mut s, open.latex(), false);
            push_piece(&mut s, &row_str(body), false);
            if *sized {
                push_piece(&mut s, "\\right", false);
            }
            push_piece(&mut s, close.latex(), false);
            s
        }
        Kind::Func { name, operatorname } => {
            if *operatorname {
                format!("\\operatorname{{{name}}}")
            } else {
                format!("\\{name}")
            }
        }
        Kind::BigOp(name) => format!("\\{name}"),
        Kind::Accent { kind, body } => format!("\\{}{}", kind.command(), braced(body)),
        Kind::Overset { over, body, under } => {
            let cmd = if *under { "underset" } else { "overset" };
            format!("\\{cmd}{}{}", braced(over), braced(body))
        }
        Kind::Text { style, content } => format!("\\{}{{{content}}}", style.command()),
        Kind::Style { font, body } => format!("\\{}{}", font.command(), braced(body)),
        Kind::Env { name, spec, rows } => {
            let mut s = format!("\\begin{{{name}}}");
            if let Some(spec) = spec {
                s.push_str(&format!("{{{spec}}}"));
            }
            let body = rows
                .iter()
                .map(|cells| cells.iter().map(|c| row_str(c)).collect::<Vec<_>>().join(" & "))
                .collect::<Vec<_>>()
                .join(" \\\\ ");
            let nonempty =
                !body.trim().is_empty() || rows.len() > 1 || rows.first().is_some_and(|r| r.len() > 1);
            if nonempty {
                s.push(' ');
                s.push_str(&body);
                s.push(' ');
            }
            s.push_str(&format!("\\end{{{name}}}"));
            s
        }
        Kind::Space(name) => {
            if name == "~" {
                "~".into()
            } else {
                format!("\\{name}")
            }
        }
        Kind::Modifier(name) => format!("\\{name}"),
        Kind::Unknown(raw) => raw.clone(),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::parser::parse;

    fn rt(src: &str) -> String {
        emit(&parse(src).0)
    }

    #[test]
    fn canonical_spacing() {
        assert_eq!(rt("x^2-5x+6=0"), "x^2 - 5x + 6 = 0");
        assert_eq!(rt("-1+(-2)"), "-1 + (-2)");
        assert_eq!(rt("\\sin x"), "\\sin x");
        assert_eq!(rt("\\sin(x)"), "\\sin(x)");
        assert_eq!(rt("\\pi r^{2}"), "\\pi r^2");
        assert_eq!(rt("x^{10}"), "x^{10}");
        assert_eq!(rt("P(2{,}5;-1)"), "P(2{,}5; -1)");
        assert_eq!(rt("\\frac12"), "\\frac{1}{2}");
        assert_eq!(rt("\\left( x \\right)"), "\\left(x\\right)");
        assert_eq!(rt("\\lvert x\\rvert"), "\\lvert x\\rvert");
        assert_eq!(rt("2 3"), "2 3");
    }

    #[test]
    fn round_trip_stable() {
        for src in [
            "\\begin{cases} x + y = 3 \\\\ x - y = 1 \\end{cases}",
            "\\sqrt[3]{x}",
            "]a; b[",
            "\\overrightarrow{AB}",
            "\\alpha\\beta",
            "a < = b",
            "\\foo{x}",
            "|a|b|c|",
            "x^2^3",
        ] {
            let once = rt(src);
            assert_eq!(rt(&once), once, "{src}");
        }
    }
}
