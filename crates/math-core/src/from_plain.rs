//! Plain typed text → canonical LaTeX for short entries such as value-table cells (ADR-019): `-2`, `1/2`, `x^2`,
//! `f(x)`, `π`, `√2`, `tg x`. The result always goes through [`crate::normalize`], so Hungarian notation holds.

const FUNCTIONS: [(&str, &str); 9] = [
    ("sin", "\\sin "),
    ("cos", "\\cos "),
    ("tg", "\\operatorname{tg}"),
    ("tan", "\\operatorname{tg}"),
    ("ctg", "\\operatorname{ctg}"),
    ("cot", "\\operatorname{ctg}"),
    ("ln", "\\ln "),
    ("lg", "\\lg "),
    ("log", "\\log "),
];

struct P {
    c: Vec<char>,
    i: usize,
}

impl P {
    fn peek(&self) -> Option<char> {
        self.c.get(self.i).copied()
    }

    /// One operand: number, name (with `(args)`), parenthesised group, `√` operand, `π`. Returns LaTeX and whether it
    /// was a parenthesised group (parentheses are dropped inside fractions).
    fn atom(&mut self) -> Option<(String, bool)> {
        let ch = self.peek()?;
        if ch.is_ascii_digit() {
            let mut s = String::new();
            while let Some(d) = self.peek() {
                if d.is_ascii_digit()
                    || ((d == '.' || d == ',') && self.c.get(self.i + 1).is_some_and(char::is_ascii_digit))
                {
                    s.push(d);
                    self.i += 1;
                } else {
                    break;
                }
            }
            return Some((s, false));
        }
        match ch {
            '(' => {
                self.i += 1;
                let inner = self.until_close();
                Some((inner, true))
            }
            '√' => {
                self.i += 1;
                let (a, _) = self.atom()?;
                Some((format!("\\sqrt{{{a}}}"), false))
            }
            'π' => {
                self.i += 1;
                Some(("\\pi ".into(), false))
            }
            c if c.is_alphabetic() => {
                let mut name = String::new();
                while let Some(l) = self.peek() {
                    if l.is_alphabetic() && l != 'π' {
                        name.push(l);
                        self.i += 1;
                    } else {
                        break;
                    }
                }
                if let Some((_, tex)) = FUNCTIONS.iter().find(|(n, _)| *n == name) {
                    return Some(((*tex).to_string(), false));
                }
                let mut s = name;
                if self.peek() == Some('(') {
                    self.i += 1;
                    let inner = self.until_close();
                    s = format!("{s}({inner})");
                }
                Some((s, false))
            }
            _ => None,
        }
    }

    /// Reads up to the matching `)` (consumed) and converts the inside.
    fn until_close(&mut self) -> String {
        let mut depth = 1;
        let start = self.i;
        while let Some(c) = self.peek() {
            match c {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                _ => {}
            }
            self.i += 1;
        }
        let inner: String = self.c[start..self.i].iter().collect();
        if self.peek() == Some(')') {
            self.i += 1;
        }
        convert(&inner)
    }

    fn script(&mut self) -> Option<String> {
        match self.peek()? {
            '^' => {
                self.i += 1;
                let neg = self.peek() == Some('-');
                if neg {
                    self.i += 1;
                }
                let (a, _) = self.atom()?;
                Some(format!("^{{{}{a}}}", if neg { "-" } else { "" }))
            }
            '²' => {
                self.i += 1;
                Some("^{2}".into())
            }
            '³' => {
                self.i += 1;
                Some("^{3}".into())
            }
            _ => None,
        }
    }
}

fn convert(s: &str) -> String {
    let mut p = P {
        c: s.trim().chars().collect(),
        i: 0,
    };
    let mut out = String::new();
    while let Some(ch) = p.peek() {
        let start = p.i;
        if let Some((a, group)) = p.atom() {
            if p.peek() == Some('/') {
                p.i += 1;
                if let Some((b, _)) = p.atom() {
                    out.push_str(&format!("\\frac{{{a}}}{{{b}}}"));
                    continue;
                }
                out.push_str(&if group { format!("({a})") } else { a });
                out.push('/');
                continue;
            }
            out.push_str(&if group { format!("({a})") } else { a });
            while let Some(sc) = p.script() {
                out.push_str(&sc);
            }
            continue;
        }
        if p.i == start {
            p.i += 1;
        }
        match ch {
            '−' | '–' => out.push('-'),
            '*' | '·' | '×' => out.push_str("\\cdot "),
            '≤' => out.push_str("\\leq "),
            '≥' => out.push_str("\\geq "),
            '≠' => out.push_str("\\neq "),
            '∞' => out.push_str("\\infty "),
            c => out.push(c),
        }
    }
    out
}

/// Typed plain text → canonical LaTeX.
pub fn from_plain_text(text: &str) -> String {
    crate::normalize(&convert(text)).latex
}

#[cfg(test)]
mod tests {
    use super::from_plain_text as f;

    #[test]
    fn numbers_fractions_roots() {
        assert_eq!(f("-2"), "-2");
        assert_eq!(f("−2"), "-2");
        assert_eq!(f("3.5"), "3{,}5");
        assert_eq!(f("1/2"), "\\frac{1}{2}");
        assert_eq!(f("-1/2"), "-\\frac{1}{2}");
        assert_eq!(f("√2"), "\\sqrt{2}");
        assert_eq!(f("π"), "\\pi");
        assert_eq!(f("(x+1)/2"), "\\frac{x + 1}{2}");
    }

    #[test]
    fn names_and_powers() {
        assert_eq!(f("f(x)"), "f(x)");
        assert_eq!(f("x^2"), "x^2");
        assert_eq!(f("x²"), "x^2");
        assert!(f("tg x").contains("\\operatorname{tg}"));
    }

    #[test]
    fn round_trips_with_the_plain_text_emitter() {
        for latex in ["-\\frac{1}{2}", "\\sqrt{2}", "x^2", "f(x)", "3{,}5"] {
            let plain = crate::to_plain_text(latex);
            assert_eq!(f(&plain), crate::normalize(latex).latex, "{plain}");
        }
    }
}
