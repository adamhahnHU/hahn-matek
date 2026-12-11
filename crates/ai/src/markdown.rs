//! Deterministic tidying of model-written Markdown-math before it becomes a document (ADR-017 §4).
//!
//! Models often put a blank line between sub-parts (`a) …`, blank, `b) …`). In the Markdown-math dialect a blank line
//! ends a list, so every part would become its own list and print as „a)” again. [`tidy`] removes blank lines between
//! list lines whose markers continue the same sequence (`a)` → `b)`, `1.` → `2.`, `-` → `-`); everything else is
//! untouched.

/// A list marker at the start of a (trimmed) line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Marker {
    Alpha(u8),
    Decimal(u32),
    Bullet,
}

fn marker(line: &str) -> Option<Marker> {
    let t = line.trim_start();
    let b = t.as_bytes();
    // `a) ` (a bold `**a)**` label in a solution is a paragraph by design and is not touched).
    if b.len() >= 3 && b[0].is_ascii_lowercase() && b[1] == b')' && b[2] == b' ' {
        return Some(Marker::Alpha(b[0]));
    }
    if b.len() >= 2 && (b[0] == b'-' || b[0] == b'*') && b[1] == b' ' {
        return Some(Marker::Bullet);
    }
    let digits = b.iter().take_while(|c| c.is_ascii_digit()).count();
    if digits > 0 && digits <= 3 && b.get(digits) == Some(&b'.') && b.get(digits + 1) == Some(&b' ') {
        return t[..digits].parse().ok().map(Marker::Decimal);
    }
    None
}

fn continues(prev: Marker, next: Marker) -> bool {
    match (prev, next) {
        (Marker::Alpha(a), Marker::Alpha(b)) => b == a + 1,
        (Marker::Decimal(a), Marker::Decimal(b)) => b == a + 1,
        (Marker::Bullet, Marker::Bullet) => true,
        _ => false,
    }
}

/// Joins list items that a model separated with blank lines (see module docs), after [`repair_math`]. Idempotent.
pub fn tidy(md: &str) -> String {
    let md = &repair_math(md);
    let lines: Vec<&str> = md.lines().collect();
    let mut out: Vec<&str> = Vec::with_capacity(lines.len());
    // Marker of the last list line seen in the current list (reset by any non-list, non-blank line).
    let mut last: Option<Marker> = None;
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        if line.trim().is_empty() {
            // Blank run: drop it when the next non-blank line continues the current list.
            let mut j = i;
            while j < lines.len() && lines[j].trim().is_empty() {
                j += 1;
            }
            let next = lines.get(j).and_then(|l| marker(l));
            if let (Some(p), Some(n)) = (last, next)
                && continues(p, n)
            {
                i = j;
                continue;
            }
            out.extend(&lines[i..j]);
            last = None;
            i = j;
            continue;
        }
        match marker(line) {
            Some(m) => last = Some(m),
            // Continuation lines of an item keep the list open only when indented.
            None if line.starts_with(' ') => {}
            None => last = None,
        }
        out.push(line);
        i += 1;
    }
    let mut s = out.join("\n");
    if md.ends_with('\n') {
        s.push('\n');
    }
    s
}

/// Fixes the two model habits that leave a formula as raw text the teacher cannot use:
/// - other LaTeX delimiters: `\( … \)` → `$ … $`, `\[ … \]` → `$$ … $$` on its own paragraph;
/// - JSON over-escaping inside math: `\\frac` → `\frac` (a doubled backslash before a command name, `,` `;` `!` or
///   `{`/`}` is never a line break a teacher wants), and a literal `\\n` / `\n` between sentences → a line break.
///
/// Text already inside `$…$` / `$$…$$` keeps its delimiters. Idempotent.
pub fn repair_math(md: &str) -> String {
    let chars: Vec<char> = md.chars().collect();
    let mut out = String::with_capacity(md.len());
    // None = prose; Some(true) = inside $$…$$ (or \[…\]), Some(false) = inside $…$ (or \(…\)).
    let mut math: Option<bool> = None;
    // The current math span is JSON over-escaped: every command is written `\\\\name`, none `\\name`.
    let mut doubled = false;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        match (math, c) {
            (None, '$') => {
                let display = next == Some('$');
                math = Some(display);
                out.push_str(if display { "$$" } else { "$" });
                i += if display { 2 } else { 1 };
                doubled = over_escaped(&chars[i..]);
            }
            (Some(display), '$') => {
                math = None;
                let close = display && next == Some('$');
                out.push_str(if close { "$$" } else { "$" });
                i += if close { 2 } else { 1 };
            }
            (None, '\\') => match next {
                // An escaped dollar is a literal dollar, not math.
                Some('$') => {
                    out.push_str("\\$");
                    i += 2;
                }
                Some('(') => {
                    math = Some(false);
                    out.push('$');
                    i += 2;
                    doubled = over_escaped(&chars[i..]);
                }
                // `\\[` … `\\]` is display math only when it holds a formula; `\\[0; 1\\]` in prose is an escaped bracket.
                Some('[') if bracket_formula(&chars[i + 2..]) => {
                    math = Some(true);
                    doubled = over_escaped(&chars[i + 2..]);
                    let trimmed = out.trim_end_matches([' ', '\t']).len();
                    out.truncate(trimmed);
                    if !out.is_empty() && !out.ends_with("\n\n") {
                        out.push_str(if out.ends_with('\n') { "\n" } else { "\n\n" });
                    }
                    out.push_str("$$");
                    i += 2;
                }
                // Literal "\n" / "\\n" in prose (JSON double escaping): a line break, unless a word follows directly
                // (then it could be anything; leave it).
                Some('\\') if chars.get(i + 2) == Some(&'n') && !is_ascii_lower(chars.get(i + 3)) => {
                    out.push('\n');
                    i += 3;
                }
                Some('n') if !is_ascii_lower(chars.get(i + 2)) => {
                    out.push('\n');
                    i += 2;
                }
                _ => {
                    out.push(c);
                    i += 1;
                }
            },
            (Some(display), '\\') => match next {
                Some(')') if !display => {
                    math = None;
                    out.push('$');
                    i += 2;
                }
                Some(']') if display => {
                    math = None;
                    out.push_str("$$");
                    let mut j = i + 2;
                    while matches!(chars.get(j), Some(' ' | '\t')) {
                        j += 1;
                    }
                    if j < chars.len() && chars.get(j) != Some(&'\n') {
                        out.push_str("\n\n");
                    }
                    i = j;
                }
                Some('\\')
                    if doubled
                        && chars.get(i + 2).is_some_and(|&n| {
                            n.is_ascii_alphabetic() || matches!(n, ',' | ';' | '!' | '{' | '}')
                        }) =>
                {
                    // `\\frac` → `\frac`
                    out.push('\\');
                    i += 2;
                }
                Some(n) => {
                    out.push(c);
                    out.push(n);
                    i += 2;
                }
                None => {
                    out.push(c);
                    i += 1;
                }
            },
            _ => {
                out.push(c);
                i += 1;
            }
        }
    }
    out
}

/// Whether the math span starting here (up to its closing `$`, `\\)` or `\\]`) writes commands only as `\\\\name`:
/// the signature of JSON double escaping. A span with any single-backslash command keeps its `\\\\` row breaks.
fn over_escaped(rest: &[char]) -> bool {
    let (mut doubles, mut singles) = (0, 0);
    let mut i = 0;
    while i < rest.len() {
        match (rest[i], rest.get(i + 1)) {
            ('$', _) | ('\\', Some(')' | ']')) => break,
            ('\\', Some('\\')) => {
                if rest.get(i + 2).is_some_and(char::is_ascii_alphabetic) {
                    doubles += 1;
                }
                i += 2;
            }
            ('\\', Some(n)) => {
                if n.is_ascii_alphabetic() {
                    singles += 1;
                }
                i += 2;
            }
            _ => i += 1,
        }
    }
    doubles > 0 && singles == 0
}

/// Whether `\\[` … `\\]` (from here) closes and holds something formula-like rather than an escaped prose bracket.
fn bracket_formula(rest: &[char]) -> bool {
    let mut i = 0;
    while i + 1 < rest.len() {
        if rest[i] == '\\' && rest[i + 1] == ']' {
            let inner = &rest[..i];
            return inner.iter().any(|c| matches!(c, '\\' | '=' | '^' | '_' | '{'));
        }
        i += 1;
    }
    false
}

fn is_ascii_lower(c: Option<&char>) -> bool {
    c.is_some_and(char::is_ascii_lowercase)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn other_delimiters_and_double_escapes_become_usable_math() {
        assert_eq!(repair_math("Tehát \\(x = 2\\), kész."), "Tehát $x = 2$, kész.");
        assert_eq!(
            repair_math("Képlet: \\[x = \\frac{5}{2}\\] innen"),
            "Képlet:\n\n$$x = \\frac{5}{2}$$\n\ninnen"
        );
        assert_eq!(
            repair_math("$$x = \\\\frac{5}{2} \\\\cdot 3$$"),
            "$$x = \\frac{5}{2} \\cdot 3$$"
        );
        // A real line break inside an aligned block stays.
        assert_eq!(
            repair_math("$\\begin{aligned} a &= 1 \\\\ b &= 2 \\end{aligned}$"),
            "$\\begin{aligned} a &= 1 \\\\ b &= 2 \\end{aligned}$"
        );
        assert_eq!(repair_math("Első sor.\\nMásodik sor."), "Első sor.\nMásodik sor.");
        // Row breaks followed by a letter stay when the span has ordinary single-backslash commands.
        let cases = "$\\begin{cases} x+y=5\\\\x-y=1 \\end{cases}$";
        assert_eq!(repair_math(cases), cases);
        // Escaped dollars and escaped prose brackets are left alone.
        assert_eq!(
            repair_math("Ára \\$5, és $x\\\\cdot 2$"),
            "Ára \\$5, és $x\\cdot 2$"
        );
        assert_eq!(
            repair_math("Az \\[0; 1\\] intervallum"),
            "Az \\[0; 1\\] intervallum"
        );
        assert_eq!(repair_math("$a \\neq b$ és \\neq"), "$a \\neq b$ és \\neq");
        for s in ["Tehát \\(x = 2\\), kész.", "$$x = \\\\frac{5}{2}$$", "a\\[x\\]b"] {
            let once = repair_math(s);
            assert_eq!(repair_math(&once), once);
        }
    }

    #[test]
    fn blank_lines_between_sub_parts_are_removed() {
        let md = "Oldd meg!\n\na) $x = 1$\n\nb) $x = 2$\n\n\nc) ábrázold\n\nKész.";
        assert_eq!(
            tidy(md),
            "Oldd meg!\n\na) $x = 1$\nb) $x = 2$\nc) ábrázold\n\nKész."
        );
        assert_eq!(tidy(&tidy(md)), tidy(md));
        // The document now has ONE three-item sub-part list.
        let doc = hm_math_core::doc::from_markdown_math(&tidy(md)).doc;
        let lists: Vec<_> = doc["content"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|b| b["type"] == "orderedList")
            .collect();
        assert_eq!(lists.len(), 1);
        assert_eq!(lists[0]["content"].as_array().unwrap().len(), 3);
    }

    #[test]
    fn unrelated_paragraphs_stay_separate() {
        // `a)` then a prose paragraph then `a)` again (two separate exercises) is left alone, as are numbered steps
        // that do not continue (1. then 3.).
        let md =
            "a) első\n\nMásik feladat.\n\na) új\n\n1. lépés\n\n3. lépés\n\n**a)** félkövér\n\n**b)** címke";
        assert_eq!(
            tidy(md),
            "a) első\n\nMásik feladat.\n\na) új\n\n1. lépés\n\n3. lépés\n\n**a)** félkövér\n\n**b)** címke"
        );
    }
}
