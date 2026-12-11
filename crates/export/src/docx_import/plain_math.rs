//! Formulas typed as plain text in Word → inline math (gap analysis P2/11, ADR-030 §4).
//!
//! Teachers write sequences and powers without the equation editor: `a_n`, `a_{n+1}`, `S_10`, `q^n`, `x^2`, Unicode
//! scripts (`x²`, `a₁`), and Word superscript/subscript runs (`a` + subscript `n`, `x` + superscript `2`). This pass
//! turns such spots into raw LaTeX math items; `hm-math-core` normalizes them later like every other formula (decimal
//! comma, `\cdot`, …), so no notation rule is re-implemented here.
//!
//! Conservative by design: a whitespace-delimited chunk becomes one formula only when it is made of math characters
//! and single letters (`a_{n+1}=a_n+d`, `27x–3x²–42=0`); otherwise only the `base_script` spots inside it are taken,
//! and only when the base is a lone letter (or a number before `^`) that does not continue a word. File names,
//! identifiers (`file_name`, `my_var`, `x_max`) and units (`cm²`, `5 m²`) stay text.

use super::tex;

/// One character of a paragraph run, or a Word superscript/subscript run.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Tok {
    Char(char, usize),
    /// `(text, superscript?, format index)`
    Script(String, bool, usize),
}

/// Output piece: plain text (with its format index) or a formula (raw LaTeX).
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Piece {
    Text(String, usize),
    Math(String),
}

const SUP: &str = "⁰¹²³⁴⁵⁶⁷⁸⁹⁺⁻⁼⁽⁾ⁿⁱ";
const SUP_PLAIN: &str = "0123456789+-=()ni";
const SUB: &str = "₀₁₂₃₄₅₆₇₈₉₊₋₌₍₎ₙᵢₖₘ";
const SUB_PLAIN: &str = "0123456789+-=()nikm";

fn unscript(c: char) -> Option<(char, bool)> {
    if let Some(i) = SUP.chars().position(|s| s == c) {
        return SUP_PLAIN.chars().nth(i).map(|p| (p, true));
    }
    if let Some(i) = SUB.chars().position(|s| s == c) {
        return SUB_PLAIN.chars().nth(i).map(|p| (p, false));
    }
    None
}

/// Unicode script characters → `Script` tokens (runs merged).
fn lift_unicode(toks: Vec<Tok>) -> Vec<Tok> {
    let mut out: Vec<Tok> = Vec::with_capacity(toks.len());
    for t in toks {
        if let Tok::Char(c, f) = t
            && let Some((plain, sup)) = unscript(c)
        {
            if let Some(Tok::Script(s, prev_sup, _)) = out.last_mut()
                && *prev_sup == sup
            {
                s.push(plain);
                continue;
            }
            out.push(Tok::Script(plain.to_string(), sup, f));
            continue;
        }
        out.push(t);
    }
    out
}

fn is_ws(t: &Tok) -> bool {
    matches!(t, Tok::Char(c, _) if c.is_whitespace())
}

fn ch(t: Option<&Tok>) -> Option<char> {
    match t {
        Some(Tok::Char(c, _)) => Some(*c),
        _ => None,
    }
}

const FUNCS: &[&str] = &["sin", "cos", "tg", "ctg", "tan", "cot", "log", "lg", "ln", "lim"];

/// Characters allowed in a whole-chunk formula.
fn mathy(c: char) -> bool {
    c.is_ascii_alphanumeric()
        || matches!(
            c,
            '+' | '-'
                | '–'
                | '−'
                | '*'
                | '·'
                | '/'
                | ':'
                | '='
                | '<'
                | '>'
                | '≤'
                | '≥'
                | '≠'
                | '('
                | ')'
                | '['
                | ']'
                | '{'
                | '}'
                | '_'
                | '^'
                | ','
                | '.'
                | '|'
                | 'π'
                | '√'
        )
}

/// LaTeX for plain math characters (`–` → `-`, `*`/`·` → `\cdot`, `3,5` → `3{,}5`, functions upright).
fn latex_of(chars: &[char]) -> String {
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_ascii_alphabetic() {
            let end = (i..chars.len())
                .find(|&k| !chars[k].is_ascii_alphabetic())
                .unwrap_or(chars.len());
            let word: String = chars[i..end].iter().collect();
            if word.len() > 1 && FUNCS.contains(&word.as_str()) {
                out.push_str(&tex::function_name(&word));
                i = end;
                continue;
            }
            out.push(c);
            i += 1;
            continue;
        }
        let prev_digit = i > 0 && chars[i - 1].is_ascii_digit();
        let next_digit = chars.get(i + 1).is_some_and(char::is_ascii_digit);
        match c {
            '–' | '−' => out.push('-'),
            '*' | '·' => out.push_str("\\cdot "),
            ',' if prev_digit && next_digit => out.push_str("{,}"),
            '.' if prev_digit && next_digit => out.push_str("{,}"),
            '%' => out.push_str("\\%"),
            c => out.push(c),
        }
        i += 1;
    }
    out
}

/// Script operand after `_`/`^` at `i` (`{…}`, digits, `-digits`, one letter): `(content, next index)`.
fn operand(t: &[Tok], i: usize, sup: bool) -> Option<(Vec<char>, usize)> {
    match ch(t.get(i))? {
        '{' => {
            let mut depth = 0;
            let mut content = Vec::new();
            for (k, tok) in t.iter().enumerate().skip(i) {
                let c = ch(Some(tok))?;
                match c {
                    '{' => {
                        depth += 1;
                        if depth == 1 {
                            continue;
                        }
                    }
                    '}' => {
                        depth -= 1;
                        if depth == 0 {
                            return (!content.is_empty() && content.len() <= 30).then_some((content, k + 1));
                        }
                    }
                    _ => {}
                }
                content.push(c);
            }
            None
        }
        c if c.is_ascii_digit() || (sup && c == '-') => {
            let start = if c == '-' { i + 1 } else { i };
            let end = (start..t.len())
                .find(|&k| !ch(t.get(k)).is_some_and(|c| c.is_ascii_digit()))
                .unwrap_or(t.len());
            if end == start {
                return None;
            }
            Some(((i..end).filter_map(|k| ch(t.get(k))).collect(), end))
        }
        c if c.is_alphabetic() => {
            let next = ch(t.get(i + 1));
            if next.is_some_and(|n| n.is_alphanumeric() || n == '_') {
                return None;
            }
            Some((vec![c], i + 1))
        }
        _ => None,
    }
}

/// Builds LaTeX for tokens of a formula; `None` if a `_`/`^` has no usable operand.
fn chunk_latex(t: &[Tok]) -> Option<String> {
    let mut out = String::new();
    let mut plain: Vec<char> = Vec::new();
    let mut i = 0;
    while i < t.len() {
        match &t[i] {
            Tok::Script(s, sup, _) => {
                out.push_str(&latex_of(&plain));
                plain.clear();
                let chars: Vec<char> = s.chars().filter(|c| !c.is_whitespace()).collect();
                out.push_str(if *sup { "^{" } else { "_{" });
                out.push_str(&latex_of(&chars));
                out.push('}');
                i += 1;
            }
            Tok::Char(c @ ('_' | '^'), _) => {
                let (content, next) = operand(t, i + 1, *c == '^')?;
                out.push_str(&latex_of(&plain));
                plain.clear();
                out.push(*c);
                out.push('{');
                out.push_str(&latex_of(&content));
                out.push('}');
                i = next;
            }
            Tok::Char('{', _) => {
                plain.push('\u{1}');
                i += 1;
            }
            Tok::Char('}', _) => {
                plain.push('\u{2}');
                i += 1;
            }
            Tok::Char(c, _) => {
                plain.push(*c);
                i += 1;
            }
        }
    }
    out.push_str(&latex_of(&plain));
    Some(out.replace('\u{1}', "\\{").replace('\u{2}', "\\}"))
}

/// Is the whole chunk a formula? Math characters only, every letter run a single letter or a function name, and
/// at least one script.
/// A clock time written with a raised minute (`8³⁰`, `14` + superscript `45`): hour 0–24, then two raised digits 00–59.
fn clock_at(t: &[Tok], i: usize, ora_next: bool) -> bool {
    let mut j = i;
    let mut hour = String::new();
    while let Some(Tok::Char(c, _)) = t.get(j) {
        if !c.is_ascii_digit() {
            break;
        }
        hour.push(*c);
        j += 1;
    }
    let Some(Tok::Script(min, true, _)) = t.get(j) else {
        return false;
    };
    let min = min.trim();
    // Only with what marks a time: a suffix (`-kor`, `-tól`) or the word óra after it; `2¹⁰` alone stays a power.
    let marked = ora_next
        || matches!(
            (ch(t.get(j + 1)), ch(t.get(j + 2))),
            (Some('-' | '–'), _) | (Some(' '), Some('ó'))
        );
    marked
        && hour.len() <= 2
        && hour.parse::<u32>().is_ok_and(|h| h <= 24)
        && min.len() == 2
        && min.chars().all(|c| c.is_ascii_digit())
        && min.parse::<u32>().is_ok_and(|m| m <= 59)
}

/// A measurement with a squared/cubed unit and no space: `25m²`, `3,5cm³`.
fn unit_chunk(t: &[Tok]) -> bool {
    let Some((Tok::Script(p, true, _), rest)) = t.split_last() else {
        return false;
    };
    if !matches!(p.trim(), "2" | "3") {
        return false;
    }
    let s: String = rest
        .iter()
        .map(|tok| match tok {
            Tok::Char(c, _) => *c,
            Tok::Script(..) => '#',
        })
        .collect();
    let num_end = s
        .find(|c: char| !(c.is_ascii_digit() || c == ',' || c == '.'))
        .unwrap_or(s.len());
    num_end > 0 && matches!(&s[num_end..], "m" | "cm" | "dm" | "mm" | "km")
}

fn whole_chunk(t: &[Tok], ora_next: bool) -> bool {
    if clock_at(t, 0, ora_next) || unit_chunk(t) {
        return false;
    }
    let mut has_script = false;
    let mut run = String::new();
    let mut ok_runs = true;
    let mut letters = 0;
    for tok in t {
        match tok {
            Tok::Script(..) => {
                has_script = true;
                if run.len() > 1 && !FUNCS.contains(&run.as_str()) {
                    ok_runs = false;
                }
                run.clear();
            }
            Tok::Char(c, _) => {
                if !mathy(*c) {
                    return false;
                }
                if matches!(c, '_' | '^') {
                    has_script = true;
                }
                if c.is_ascii_alphabetic() {
                    run.push(*c);
                    letters += 1;
                } else {
                    if run.len() > 1 && !FUNCS.contains(&run.as_str()) {
                        ok_runs = false;
                    }
                    run.clear();
                }
            }
        }
    }
    if run.len() > 1 && !FUNCS.contains(&run.as_str()) {
        ok_runs = false;
    }
    // A chunk with dots between letters (`a_1.docx`, `www.x_y.hu`) is not maths.
    let dotted = t
        .windows(2)
        .any(|w| matches!(w, [Tok::Char('.', _), Tok::Char(c, _)] if c.is_ascii_alphabetic()));
    has_script && ok_runs && letters > 0 && !dotted
}

/// The single `base_script` spot starting at `i` (base letter or number): `(end, latex)`.
fn spot(t: &[Tok], i: usize, prev_chunk_numeric: bool, ora_next: bool) -> Option<(usize, String)> {
    let base = ch(t.get(i))?;
    let before = if i == 0 { None } else { ch(t.get(i - 1)) };
    if before.is_some_and(|b| b.is_alphanumeric() || matches!(b, '_' | '.' | '/' | '\\' | '@' | '-')) {
        return None;
    }
    let mut j;
    let base_str: String;
    if base.is_ascii_digit() {
        j = (i..t.len())
            .find(|&k| !ch(t.get(k)).is_some_and(|c| c.is_ascii_digit()))
            .unwrap_or(t.len());
        base_str = (i..j).filter_map(|k| ch(t.get(k))).collect();
        // numbers only take powers (`10^6`, `2³`)
        let is_power = matches!(t.get(j), Some(Tok::Script(_, true, _)) | Some(Tok::Char('^', _)));
        // `8³⁰-kor` is half past eight, not a power.
        if !is_power || clock_at(t, i, ora_next) {
            return None;
        }
    } else if base.is_alphabetic() {
        // a unit after a number (`5 m²`) stays text
        if prev_chunk_numeric && base == 'm' {
            return None;
        }
        j = i + 1;
        base_str = base.to_string();
    } else {
        return None;
    }
    let mut latex = base_str;
    let mut scripts = 0;
    while scripts < 2 {
        match t.get(j) {
            Some(Tok::Script(s, sup, _)) => {
                let chars: Vec<char> = s.chars().filter(|c| !c.is_whitespace()).collect();
                if chars.is_empty() {
                    break;
                }
                latex.push_str(if *sup { "^{" } else { "_{" });
                latex.push_str(&latex_of(&chars));
                latex.push('}');
                j += 1;
            }
            Some(Tok::Char(c @ ('_' | '^'), _)) => {
                let Some((content, next)) = operand(t, j + 1, *c == '^') else {
                    break;
                };
                latex.push(*c);
                latex.push('{');
                latex.push_str(&latex_of(&content));
                latex.push('}');
                j = next;
            }
            _ => break,
        }
        scripts += 1;
    }
    if scripts == 0 {
        return None;
    }
    // must not run on into a word or a file extension
    match (ch(t.get(j)), ch(t.get(j + 1))) {
        (Some(c), _) if c.is_alphanumeric() || c == '_' => return None,
        (Some('.'), Some(n)) if n.is_alphanumeric() => return None,
        _ => {}
    }
    Some((j, latex))
}

fn push_text(out: &mut Vec<Piece>, c: char, f: usize) {
    if let Some(Piece::Text(s, pf)) = out.last_mut()
        && *pf == f
    {
        s.push(c);
        return;
    }
    out.push(Piece::Text(c.to_string(), f));
}

/// Word script run that did not become part of a formula: Unicode digits where possible (`cm²`), else as is.
fn script_text(s: &str, sup: bool) -> String {
    let (plain, scripted) = if sup { (SUP_PLAIN, SUP) } else { (SUB_PLAIN, SUB) };
    let mapped: Option<String> = s
        .chars()
        .map(|c| {
            if !(c.is_ascii_digit() || c == '+' || c == '-') {
                return None;
            }
            plain
                .chars()
                .position(|p| p == c)
                .and_then(|i| scripted.chars().nth(i))
        })
        .collect();
    mapped.unwrap_or_else(|| s.to_string())
}

fn emit_plain(out: &mut Vec<Piece>, toks: &[Tok]) {
    for t in toks {
        match t {
            Tok::Char(c, f) => push_text(out, *c, *f),
            Tok::Script(s, sup, f) => {
                for c in script_text(s, *sup).chars() {
                    push_text(out, c, *f);
                }
            }
        }
    }
}

fn is_numeric_chunk(t: &[Tok]) -> bool {
    !t.is_empty()
        && t.iter()
            .all(|x| matches!(x, Tok::Char(c, _) if c.is_ascii_digit() || matches!(c, ',' | '.')))
}

/// Splits a run into text and formula pieces.
pub(crate) fn convert(toks: Vec<Tok>) -> Vec<Piece> {
    let toks = lift_unicode(toks);
    let mut out = Vec::new();
    let mut i = 0;
    let mut prev_numeric = false;
    while i < toks.len() {
        if is_ws(&toks[i]) {
            if let Tok::Char(c, f) = toks[i] {
                push_text(&mut out, c, f);
            }
            i += 1;
            continue;
        }
        let end = (i..toks.len()).find(|&k| is_ws(&toks[k])).unwrap_or(toks.len());
        let chunk = &toks[i..end];
        let numeric = is_numeric_chunk(chunk);
        let has_script = chunk
            .iter()
            .any(|t| matches!(t, Tok::Script(..) | Tok::Char('_' | '^', _)));
        // The next word is "óra…" (`14⁴⁵ órakor`): a raised number before it is a clock time.
        let ora_next = ch(toks.get(end + 1)) == Some('ó');
        if has_script {
            convert_chunk(&mut out, chunk, prev_numeric, ora_next);
        } else {
            emit_plain(&mut out, chunk);
        }
        prev_numeric = numeric;
        i = end;
    }
    out
}

fn convert_chunk(out: &mut Vec<Piece>, chunk: &[Tok], prev_numeric: bool, ora_next: bool) {
    // trailing sentence punctuation and an unbalanced bracket stay text
    let mut a = 0;
    let mut b = chunk.len();
    while b > a && matches!(ch(chunk.get(b - 1)), Some('.' | ',' | ';' | ':' | '!' | '?')) {
        b -= 1;
    }
    let count = |c: char, a: usize, b: usize| chunk[a..b].iter().filter(|t| ch(Some(t)) == Some(c)).count();
    if ch(chunk.get(a)) == Some('(') && count('(', a, b) > count(')', a, b) {
        a += 1;
    }
    if b > a && ch(chunk.get(b - 1)) == Some(')') && count(')', a, b) > count('(', a, b) {
        b -= 1;
    }
    let core = &chunk[a..b];
    let unit_after_number = prev_numeric && matches!(core, [Tok::Char('m', _), Tok::Script(_, true, _)]);
    if !unit_after_number
        && whole_chunk(core, ora_next)
        && let Some(latex) = chunk_latex(core)
    {
        emit_plain(out, &chunk[..a]);
        out.push(Piece::Math(latex));
        emit_plain(out, &chunk[b..]);
        return;
    }
    let mut i = 0;
    let mut plain_from = 0;
    while i < chunk.len() {
        if let Some((end, latex)) = spot(chunk, i, prev_numeric && i == 0, ora_next) {
            emit_plain(out, &chunk[plain_from..i]);
            out.push(Piece::Math(latex));
            i = end;
            plain_from = end;
        } else {
            i += 1;
        }
    }
    emit_plain(out, &chunk[plain_from..]);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(s: &str) -> Vec<Piece> {
        convert(s.chars().map(|c| Tok::Char(c, 0)).collect())
    }

    fn maths(s: &str) -> Vec<String> {
        run(s)
            .into_iter()
            .filter_map(|p| match p {
                Piece::Math(m) => Some(m),
                Piece::Text(..) => None,
            })
            .collect()
    }

    #[test]
    fn sequences_and_powers() {
        assert_eq!(maths("Az a_n sorozat"), ["a_{n}"]);
        assert_eq!(maths("a_{n+1}=a_n+d"), ["a_{n+1}=a_{n}+d"]);
        assert_eq!(maths("S_n és b_10."), ["S_{n}", "b_{10}"]);
        assert_eq!(maths("hányadosa q^n,"), ["q^{n}"]);
        assert_eq!(maths("27x–3x²–42=0"), ["27x-3x^{2}-42=0"]);
        assert_eq!(maths("a₁ = 3"), ["a_{1}"]);
        assert_eq!(maths("10^6 Ft"), ["10^{6}"]);
        assert_eq!(maths("a_1=3,5"), ["a_{1}=3{,}5"]);
    }

    #[test]
    fn ordinary_words_stay_text() {
        for s in [
            "file_name.docx",
            "my_var",
            "x_max",
            "lásd a_1.docx fájlt",
            "5 cm² területű",
            "5 m² terület",
            "snake_case_word",
            "https://pelda.hu/a_b",
            "Ft/m² ár",
        ] {
            assert!(maths(s).is_empty(), "{s}: {:?}", run(s));
        }
    }

    #[test]
    fn clock_times_and_units_stay_text() {
        for s in [
            "A vonat 8³⁰-kor indul.",
            "Indulás 14⁴⁵ órakor.",
            "A terület 25m², a térfogat 3,5cm³.",
        ] {
            assert!(maths(s).is_empty(), "{s}: {:?}", maths(s));
        }
        assert_eq!(maths("Számold ki: 2¹⁰"), ["2^{10}"]);
    }

    #[test]
    fn word_script_runs() {
        let toks = vec![
            Tok::Char('a', 0),
            Tok::Script("n".into(), false, 0),
            Tok::Char(' ', 0),
            Tok::Char('c', 0),
            Tok::Char('m', 0),
            Tok::Script("2".into(), true, 0),
        ];
        assert_eq!(
            convert(toks),
            vec![Piece::Math("a_{n}".into()), Piece::Text(" cm²".into(), 0)]
        );
    }
}
