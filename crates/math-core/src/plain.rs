//! Readable Unicode plain text for search indexing, card previews and alt texts:
//! `x² − 5x + 6 = 0`, `√(x+1)`, `∛x`, `1/2`, `(a+b)/c`, `tg x`, `3,5`, `P(2,5; −1)`, `AB→`, `ℝ`.

use crate::ast::{AccentKind, Font, Kind, Node, Row};
use crate::latex::spacing;
use crate::symbols;

pub fn emit(row: &[Node]) -> String {
    let s = row_str(row);
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if c == ' ' && out.ends_with(' ') {
            continue;
        }
        out.push(c);
    }
    out.trim().to_string()
}

fn row_str(row: &[Node]) -> String {
    let mut out = String::new();
    let mut prev_after = false;
    for (i, node) in row.iter().enumerate() {
        let (before, after) = spacing(row, i);
        let piece = node_str(node);
        if piece.is_empty() {
            continue;
        }
        if !out.is_empty() && (prev_after || before) && !out.ends_with(' ') {
            out.push(' ');
        }
        out.push_str(&piece);
        prev_after = after;
    }
    out
}

/// A single visual atom that needs no parentheses in `a/b`, `√x`, `x^…`.
fn is_atom(row: &[Node]) -> bool {
    match row {
        [n] => match &n.kind {
            Kind::Number(_) | Kind::Letter(_) | Kind::Fenced { .. } | Kind::Group(_) | Kind::Text { .. } => true,
            Kind::Symbol(s) => symbols::class_of(s) == symbols::Class::Ord,
            Kind::Scripts { base, .. } => is_atom(std::slice::from_ref(&**base)),
            Kind::Style { body, .. } | Kind::Accent { body, .. } => body.len() == 1,
            Kind::Sqrt { .. } => true,
            _ => false,
        },
        _ => false,
    }
}

fn wrapped(row: &[Node]) -> String {
    let s = row_str(row);
    if is_atom(row) { s } else { format!("({s})") }
}

fn superscript(c: char) -> Option<char> {
    Some(match c {
        '0' => '⁰',
        '1' => '¹',
        '2' => '²',
        '3' => '³',
        '4' => '⁴',
        '5' => '⁵',
        '6' => '⁶',
        '7' => '⁷',
        '8' => '⁸',
        '9' => '⁹',
        '+' => '⁺',
        '-' | '−' => '⁻',
        '=' => '⁼',
        '(' => '⁽',
        ')' => '⁾',
        'n' => 'ⁿ',
        'i' => 'ⁱ',
        'x' => 'ˣ',
        _ => return None,
    })
}

fn subscript(c: char) -> Option<char> {
    Some(match c {
        '0' => '₀',
        '1' => '₁',
        '2' => '₂',
        '3' => '₃',
        '4' => '₄',
        '5' => '₅',
        '6' => '₆',
        '7' => '₇',
        '8' => '₈',
        '9' => '₉',
        '+' => '₊',
        '-' | '−' => '₋',
        '=' => '₌',
        '(' => '₍',
        ')' => '₎',
        ',' => ',',
        _ => return None,
    })
}

fn mapped(row: &[Node], f: fn(char) -> Option<char>) -> Option<String> {
    let s = row_str(row);
    if s.is_empty() || s.contains(' ') {
        return None;
    }
    s.chars().map(f).collect()
}

fn op_text(c: char) -> String {
    match c {
        '-' => "−".into(),
        '*' => "·".into(),
        c => c.to_string(),
    }
}

fn node_str(node: &Node) -> String {
    match &node.kind {
        Kind::Number(n) => match &n.frac {
            Some(f) => format!("{},{f}", n.int),
            None => n.int.clone(),
        },
        Kind::Letter(c) => c.to_string(),
        Kind::Symbol(s) => match s.as_str() {
            "bmod" => "mod".into(),
            _ => symbols::unicode_of(s).unwrap_or(s).to_string(),
        },
        Kind::Op(c) => op_text(*c),
        Kind::Frac { num, den, .. } => format!("{}/{}", wrapped(num), wrapped(den)),
        Kind::Binom { top, bottom, .. } => format!("({} alatt {})", row_str(top), row_str(bottom)),
        Kind::Sqrt { index, body } => {
            let sign = match index.as_ref().map(|ix| row_str(ix)) {
                None => "√".to_string(),
                Some(ix) if ix == "3" => "∛".to_string(),
                Some(ix) if ix == "4" => "∜".to_string(),
                Some(ix) => {
                    let sup: Option<String> = ix.chars().map(superscript).collect();
                    match sup {
                        Some(s) => format!("{s}√"),
                        None => format!("({ix})√"),
                    }
                }
            };
            format!("{sign}{}", wrapped(body))
        }
        Kind::Scripts { base, sub, sup } => {
            let mut s = node_str(base);
            if let Some(b) = sub {
                match mapped(b, subscript) {
                    Some(m) => s.push_str(&m),
                    None => {
                        s.push('_');
                        s.push_str(&wrapped(b));
                    }
                }
            }
            if let Some(p) = sup {
                if p.len() == 1 && matches!(&p[0].kind, Kind::Symbol(x) if x == "circ") {
                    s.push('°');
                } else if p.iter().all(|n| matches!(n.kind, Kind::Op('\''))) {
                    s.push_str(&"′".repeat(p.len()));
                } else {
                    match mapped(p, superscript) {
                        Some(m) => s.push_str(&m),
                        None => {
                            s.push('^');
                            s.push_str(&wrapped(p));
                        }
                    }
                }
            }
            s
        }
        Kind::Group(row) => row_str(row),
        Kind::Fenced { open, close, body, .. } => format!("{}{}{}", open.unicode(), row_str(body), close.unicode()),
        Kind::Func { name, .. } => name.clone(),
        Kind::BigOp(name) => symbols::big_op_unicode(name).unwrap_or("∑").to_string(),
        Kind::Accent { kind, body } => {
            let b = row_str(body);
            let single = b.chars().count() == 1;
            let combining = |mark: char| -> String { b.chars().flat_map(|c| [c, mark]).collect() };
            match kind {
                AccentKind::Vec if single => combining('\u{20D7}'),
                AccentKind::Vec | AccentKind::OverRightArrow => format!("{b}→"),
                AccentKind::OverLeftArrow => format!("{b}←"),
                AccentKind::OverLine | AccentKind::Bar => combining('\u{0305}'),
                AccentKind::Hat | AccentKind::WideHat if single => combining('\u{0302}'),
                AccentKind::Tilde | AccentKind::WideTilde if single => combining('\u{0303}'),
                AccentKind::Dot if single => combining('\u{0307}'),
                AccentKind::DDot if single => combining('\u{0308}'),
                _ => b,
            }
        }
        Kind::Overset { body, .. } => row_str(body),
        Kind::Text { content, .. } => content.clone(),
        Kind::Style { font, body } => {
            if *font == Font::Bb {
                if let [n] = body.as_slice() {
                    if let Kind::Letter(c) = n.kind {
                        let m = match c {
                            'N' => Some('ℕ'),
                            'Z' => Some('ℤ'),
                            'Q' => Some('ℚ'),
                            'R' => Some('ℝ'),
                            'C' => Some('ℂ'),
                            _ => None,
                        };
                        if let Some(m) = m {
                            return m.to_string();
                        }
                    }
                }
            }
            row_str(body)
        }
        Kind::Env { name, rows, .. } => {
            let lines: Vec<String> = rows
                .iter()
                .map(|cells: &Vec<Row>| cells.iter().map(|c| row_str(c)).collect::<Vec<_>>().join(" "))
                .collect();
            let body = lines.join("; ");
            match name.as_str() {
                "cases" | "dcases" => format!("{{ {body}"),
                "pmatrix" => format!("({body})"),
                "bmatrix" => format!("[{body}]"),
                "vmatrix" => format!("|{body}|"),
                _ => body,
            }
        }
        Kind::Space(name) => match name.as_str() {
            "!" | "negthinspace" => String::new(),
            _ => " ".into(),
        },
        Kind::Modifier(_) => String::new(),
        Kind::Unknown(raw) => raw.trim_start_matches('\\').to_string(),
    }
}
