//! Post-processing of `hm_math_core::to_typst` output — Typst *encoding* fixes only (no notation rules).
//!
//! Verified by layout tests (`probe.rs`, `tests.rs::real_to_typst_renders_like_verified_encoding`): in Typst math,
//! whitespace adjacent to a string literal is rendered as a space, and digits inside a string do not get the math
//! font's script-size glyphs. Two narrow rewrites follow; both are no-ops on already-correct input (idempotent), so
//! they can stay after math-core emits the verified encoding at the source:
//!
//! 1. A string literal that is exactly a decimal number with a comma (`"3,5"`) becomes math digits around a
//!    one-character string comma: `3","5`. Tight on the baseline (no punctuation space) and identical digit glyphs
//!    in fractions, sub- and superscripts.
//! 2. Whitespace between a string literal and its neighbour is dropped when the string itself starts/ends with a
//!    space on that side (`10 " cm"` → `10" cm"`). (`- "0,25"` needs no extra rule: after fix 1 the space sits
//!    between two math atoms, where Typst ignores it.)
//! 3. Whitespace between a string literal and closing punctuation is dropped (`12 " cm" .` → `12" cm".`), so a
//!    sentence-ending period after a unit is not pushed away from it.

/// Applies the fixes. Never panics; returns the input unchanged if it cannot be tokenized.
pub(crate) fn apply(typst: &str) -> String {
    let Some(tokens) = tokenize(typst) else {
        return typst.to_string();
    };
    let mut out = String::with_capacity(typst.len() + 8);
    for (i, tok) in tokens.iter().enumerate() {
        match tok {
            Tok::Space(s) => {
                let prev = i.checked_sub(1).and_then(|j| tokens.get(j));
                let next = tokens.get(i + 1);
                // A decimal string becomes math digits below, after which the space is insignificant anyway.
                let drop = matches!(next, Some(Tok::Str(c)) if c.starts_with(' ') && !is_decimal(c))
                    || matches!(prev, Some(Tok::Str(c)) if c.ends_with(' ') && !is_decimal(c))
                    || (matches!(prev, Some(Tok::Str(c)) if !is_decimal(c))
                        && matches!(next, Some(Tok::Other(o)) if o.starts_with(['.', ',', ';', ':', '!', '?', ')'])));
                if !drop {
                    out.push_str(s);
                }
            }
            Tok::Str(content) => {
                if let Some((int, frac)) = split_decimal(content) {
                    out.push_str(int);
                    out.push_str("\",\"");
                    out.push_str(frac);
                } else {
                    out.push('"');
                    out.push_str(&escape_str(content));
                    out.push('"');
                }
            }
            Tok::Other(s) => out.push_str(s),
        }
    }
    out
}

#[derive(Debug)]
enum Tok {
    /// Run of ASCII whitespace.
    Space(String),
    /// String literal (unescaped content).
    Str(String),
    /// Anything else (copied verbatim; escapes such as `\;` are kept together).
    Other(String),
}

fn tokenize(s: &str) -> Option<Vec<Tok>> {
    let mut toks = Vec::new();
    let mut chars = s.chars().peekable();
    let mut other = String::new();
    let flush = |other: &mut String, toks: &mut Vec<Tok>| {
        if !other.is_empty() {
            toks.push(Tok::Other(std::mem::take(other)));
        }
    };
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                flush(&mut other, &mut toks);
                let mut content = String::new();
                loop {
                    match chars.next()? {
                        '"' => break,
                        '\\' => {
                            let e = chars.next()?;
                            match e {
                                'n' => content.push('\n'),
                                't' => content.push('\t'),
                                '"' | '\\' => content.push(e),
                                // Unicode escapes and others: give up (keep input verbatim).
                                _ => return None,
                            }
                        }
                        ch => content.push(ch),
                    }
                }
                toks.push(Tok::Str(content));
            }
            '\\' => {
                other.push(c);
                if let Some(n) = chars.next() {
                    other.push(n);
                }
            }
            c if c == ' ' || c == '\t' || c == '\n' => {
                flush(&mut other, &mut toks);
                let mut sp = String::from(c);
                while let Some(&n) = chars.peek() {
                    if n == ' ' || n == '\t' || n == '\n' {
                        sp.push(n);
                        chars.next();
                    } else {
                        break;
                    }
                }
                toks.push(Tok::Space(sp));
            }
            c => other.push(c),
        }
    }
    flush(&mut other, &mut toks);
    Some(toks)
}

fn split_decimal(c: &str) -> Option<(&str, &str)> {
    let (a, b) = c.split_once(',')?;
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    (digits(a) && digits(b)).then_some((a, b))
}

fn is_decimal(c: &str) -> bool {
    split_decimal(c).is_some()
}

fn escape_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::apply;

    #[test]
    fn rewrites_decimal_strings_and_string_spaces() {
        assert_eq!(apply(r#"a = "3,5""#), r#"a = 3","5"#);
        assert_eq!(apply(r#"b = - "0,25""#), r#"b = - 0","25"#);
        assert_eq!(apply(r#"frac("3,5" - "0,25", 2)"#), r#"frac(3","5 - 0","25, 2)"#);
        assert_eq!(apply(r#"10 " cm""#), r#"10" cm""#);
        assert_eq!(apply(r#"5 " m"^2"#), r#"5" m"^2"#);
        assert_eq!(apply(r#"P ( "2,5" \; - 1 )"#), r#"P ( 2","5 \; - 1 )"#);
        // Sentence punctuation stays attached to a unit.
        assert_eq!(apply(r#"x = 12 " cm" ."#), r#"x = 12" cm"."#);
        assert_eq!(apply(r#"≈ "8,66" " cm" ."#), r#"≈ 8","66" cm"."#);
        assert_eq!(apply(r#"5 " m" , y"#), r#"5" m", y"#);
    }

    #[test]
    fn idempotent_and_leaves_other_strings_alone() {
        for s in [
            r#"a = 3","5"#,
            r#"x " ha " y"#,
            r#"op("tg") 30 degree"#,
            r#""abc,def""#,
            r#"x \, y ∈ RR"#,
            r#"\] a \; b \["#,
            r#""a\"b""#,
        ] {
            let once = apply(s);
            assert_eq!(apply(&once), once, "{s}");
        }
        assert_eq!(apply(r#"op("tg") x"#), r#"op("tg") x"#);
        assert_eq!(apply(r#""abc,def""#), r#""abc,def""#);
        assert_eq!(apply(r#""unterminated"#), r#""unterminated"#);
    }
}
