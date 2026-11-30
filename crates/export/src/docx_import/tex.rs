//! Small LaTeX-building helpers shared by the OMML reader and the MTEF decoder.
//!
//! Both produce *raw* LaTeX that is then parsed and normalized by `hm-math-core` (INV-02); Unicode math characters
//! (`≤`, `π`, `−`, `·` …) are passed through unchanged because the `hm-math-core` parser maps them to canonical
//! commands. Only characters with a special meaning in LaTeX are escaped here.

/// Standard LaTeX function commands (`\sin` …); every other name becomes `\operatorname{…}` (`tg`, `ctg`, `arctg`).
const LATEX_FUNCTIONS: &[&str] = &[
    "sin", "cos", "tan", "cot", "sec", "csc", "arcsin", "arccos", "arctan", "sinh", "cosh", "tanh", "coth",
    "log", "ln", "lg", "exp", "lim", "liminf", "limsup", "max", "min", "sup", "inf", "det", "dim", "gcd",
    "deg", "arg", "ker", "hom", "Pr",
];

/// LaTeX for a function name (`sin` → `\sin`, `tg` → `\operatorname{tg}`).
pub(crate) fn function_name(name: &str) -> String {
    let name = name.trim();
    if LATEX_FUNCTIONS.contains(&name) {
        format!("\\{name} ")
    } else {
        format!("\\operatorname{{{}}}", escape_text(name))
    }
}

/// Whether `word` is a function name that Word or MathType would set upright automatically.
pub(crate) fn is_function_word(word: &str) -> bool {
    LATEX_FUNCTIONS.contains(&word) || hm_math_core::symbols::is_function(word)
}

/// Escapes text for `\text{…}` / `\operatorname{…}`.
pub(crate) fn escape_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\textbackslash{}"),
            '{' | '}' | '%' | '#' | '&' | '_' | '$' => {
                out.push('\\');
                out.push(c);
            }
            '^' => out.push_str("\\^{}"),
            '~' => out.push_str("\\~{}"),
            c if (c as u32) < 0x20 => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

/// Math-mode text of one run. `in_array`: `&` is an alignment point (cases / aligned / matrix rows).
/// A comma between two digits is the Hungarian decimal comma (`3,5` → `3{,}5`).
pub(crate) fn math_text(s: &str, in_array: bool) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len() + 4);
    for (i, &c) in chars.iter().enumerate() {
        let prev_digit = i > 0 && chars[i - 1].is_ascii_digit();
        let next_digit = chars.get(i + 1).is_some_and(char::is_ascii_digit);
        match c {
            ',' if prev_digit && next_digit => out.push_str("{,}"),
            ' ' | '\t' | '\u{a0}' => {}
            '\u{2009}' | '\u{2006}' | '\u{200a}' => out.push_str("\\,"),
            '\u{2004}' | '\u{2005}' => out.push_str("\\;"),
            '\u{2002}' => out.push_str("\\enspace "),
            '\u{2003}' => out.push_str("\\quad "),
            '\u{200b}' | '\u{2061}' | '\u{2062}' | '\u{2063}' => {}
            '&' if in_array => out.push_str(" & "),
            '{' | '}' | '%' | '#' | '&' | '_' | '$' => {
                out.push('\\');
                out.push(c);
            }
            '^' => out.push_str("\\hat{}"),
            '~' => out.push_str("\\sim "),
            '\\' => out.push_str("\\backslash "),
            c if (c as u32) < 0x20 => {}
            c => out.push(c),
        }
    }
    out
}

/// A delimiter character as a `\left` / `\right` argument (`""` → `.`).
pub(crate) fn delim(c: &str) -> &'static str {
    match c {
        "" => ".",
        "(" => "(",
        ")" => ")",
        "[" => "[",
        "]" => "]",
        "{" => "\\{",
        "}" => "\\}",
        "|" => "|",
        "‖" | "∥" => "\\|",
        "⟨" | "〈" | "<" => "\\langle",
        "⟩" | "〉" | ">" => "\\rangle",
        "⌊" => "\\lfloor",
        "⌋" => "\\rfloor",
        "⌈" => "\\lceil",
        "⌉" => "\\rceil",
        "⟦" => "[",
        "⟧" => "]",
        "/" => "/",
        _ => ".",
    }
}

/// Wraps `base` in braces when it is not a single atom, so that scripts attach to all of it.
pub(crate) fn script_base(base: &str) -> String {
    let b = base.trim();
    if b.is_empty() {
        return "{}".into();
    }
    if is_atom(b) {
        b.to_string()
    } else {
        format!("{{{b}}}")
    }
}

fn is_atom(b: &str) -> bool {
    let mut chars = b.chars();
    let first = chars.next();
    if chars.next().is_none() {
        return true;
    }
    // `\alpha`, `\vec{v}`, `\frac{1}{2}`, `\sqrt{x}`, `{...}`
    if b.starts_with('{') && matching_brace(b, 0) == Some(b.len() - 1) {
        return true;
    }
    if first == Some('\\') {
        let name_end = b[1..]
            .find(|c: char| !c.is_ascii_alphabetic())
            .map_or(b.len(), |i| i + 1);
        if name_end == b.len() {
            return true;
        }
        let mut rest = name_end;
        while rest < b.len() && b[rest..].starts_with('{') {
            match matching_brace(b, rest) {
                Some(end) => rest = end + 1,
                None => return false,
            }
        }
        return rest == b.len() && rest > name_end;
    }
    // a plain number like `12` or `3{,}5`
    b.chars()
        .all(|c| c.is_ascii_digit() || c == '{' || c == '}' || c == ',')
}

fn matching_brace(s: &str, open: usize) -> Option<usize> {
    let mut depth = 0usize;
    let mut escaped = false;
    for (i, c) in s[open..].char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match c {
            '\\' => escaped = true,
            '{' => depth += 1,
            '}' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(open + i);
                }
            }
            _ => {}
        }
    }
    None
}

/// Accent command for a combining / spacing accent character; `wide` = the body has more than one atom.
pub(crate) fn accent_command(chr: &str, wide: bool) -> Option<&'static str> {
    Some(match chr {
        "\u{20D7}" | "\u{2192}" | "\u{20EF}" => {
            if wide {
                "overrightarrow"
            } else {
                "vec"
            }
        }
        "\u{20D6}" | "\u{2190}" => "overleftarrow",
        "\u{20E1}" | "\u{2194}" => "overleftrightarrow",
        "\u{0305}" | "\u{00AF}" | "\u{203E}" | "\u{0304}" => {
            if wide {
                "overline"
            } else {
                "bar"
            }
        }
        "\u{0302}" | "^" | "\u{02C6}" => {
            if wide {
                "widehat"
            } else {
                "hat"
            }
        }
        "\u{0303}" | "~" | "\u{02DC}" => {
            if wide {
                "widetilde"
            } else {
                "tilde"
            }
        }
        "\u{0307}" | "\u{02D9}" => "dot",
        "\u{0308}" | "\u{00A8}" => "ddot",
        "\u{030C}" | "\u{02C7}" => "check",
        "\u{0306}" | "\u{02D8}" => "breve",
        "\u{0301}" | "\u{00B4}" => "acute",
        "\u{0300}" | "`" => "grave",
        _ => return None,
    })
}

/// Rough "more than one atom" test for accent bodies (`AB` → wide, `v` / `\alpha` → narrow).
pub(crate) fn is_wide(body: &str) -> bool {
    !is_atom(body.trim())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atoms_and_scripts() {
        assert_eq!(script_base("x"), "x");
        assert_eq!(script_base("\\alpha"), "\\alpha");
        assert_eq!(script_base("\\frac{1}{2}"), "\\frac{1}{2}");
        assert_eq!(script_base("x+1"), "{x+1}");
        assert_eq!(script_base(""), "{}");
        assert!(is_wide("AB"));
        assert!(!is_wide("v"));
    }

    #[test]
    fn decimal_comma_and_escapes() {
        assert_eq!(math_text("3,5", false), "3{,}5");
        assert_eq!(math_text("a, b", false), "a,b");
        assert_eq!(math_text("x&y", true), "x & y");
        assert_eq!(math_text("50%", false), "50\\%");
        assert_eq!(escape_text("a_b"), "a\\_b");
        assert_eq!(function_name("tg"), "\\operatorname{tg}");
        assert_eq!(function_name("sin"), "\\sin ");
    }
}
