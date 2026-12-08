//! Érettségi paper identity, the bundled paper registry and the teacher's source codes (ADR-024 §1–2).
//!
//! The teacher labels problems taken from érettségi papers as `N/CODE/k` — "my problem N is problem k of paper
//! CODE" (`3/050528/7.)`, `4/04M1/11.)`, `29/2205id/15.`). [`parse_label`] reads such a label prefix (pure, no
//! registry); [`resolve`] turns it into paper candidates using the bundled registry
//! (`data/erettsegi_papers.json`). Ambiguity is never resolved silently: [`ExamRef::needs_confirmation`] tells the
//! import review to ask.

use std::sync::OnceLock;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::model::{ExamLevel, ExamSession, ExamVariant};

// ------------------------------------------------------------------ paper identity

/// One érettségi paper (registry entry or a paper derived from a code that the registry does not list).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Paper {
    /// Source slug, e.g. `erettsegi-2005-majus-kozep-0528` (see [`paper_slug`]).
    pub id: String,
    /// Teacher-facing title, e.g. `Érettségi 2005. május 28. – Középszint`.
    pub title: String,
    pub year: u16,
    /// `None` only for sample papers.
    pub session: Option<ExamSession>,
    pub level: ExamLevel,
    pub variant: ExamVariant,
    /// Sample paper number, or the order of same-session main papers (2005 May: 1, 2, 3).
    pub variant_no: Option<u8>,
    /// ISO day, where confirmed.
    pub date: Option<String>,
    /// Number of problems, where confirmed.
    pub problems: Option<u8>,
}

/// The source slug of a paper. The main paper of a session keeps the pre-ADR-024 form
/// `erettsegi-YYYY-session-level`, so every existing source and pack stays valid; other papers get a suffix:
/// `-id`, `-potlo`, `-MMDD` (extra same-session main papers), and samples are `erettsegi-YYYY-level-mintaN`.
pub fn paper_slug(
    year: u16,
    session: Option<ExamSession>,
    level: ExamLevel,
    variant: ExamVariant,
    variant_no: Option<u8>,
    date: Option<&str>,
) -> String {
    let lvl = level_code(level);
    let Some(session) = session.filter(|_| variant != ExamVariant::Minta) else {
        return format!("erettsegi-{year}-{lvl}-minta{}", variant_no.unwrap_or(1));
    };
    let base = format!("erettsegi-{year}-{}-{lvl}", session_code(session));
    match variant {
        ExamVariant::Id => format!("{base}-id"),
        ExamVariant::Potlo => format!("{base}-potlo"),
        ExamVariant::Fo | ExamVariant::Minta => match variant_no.filter(|&n| n > 1) {
            None => base,
            Some(n) => match date.and_then(month_day) {
                Some(md) => format!("{base}-{md}"),
                None => format!("{base}-{n}"),
            },
        },
    }
}

/// `Érettségi 2011. május – Középszint`, `Érettségi 2005. május 28. – Középszint`,
/// `Érettségi 2014. május, idegen nyelvű – Középszint`, `Érettségi mintafeladatsor (2017, 3.) – Középszint`.
pub fn paper_title(
    year: u16,
    session: Option<ExamSession>,
    level: ExamLevel,
    variant: ExamVariant,
    variant_no: Option<u8>,
    date: Option<&str>,
) -> String {
    let lvl = level_hu(level);
    let Some(session) = session.filter(|_| variant != ExamVariant::Minta) else {
        return format!(
            "Érettségi mintafeladatsor ({year}, {}.) – {lvl}",
            variant_no.unwrap_or(1)
        );
    };
    let mut when = format!("{year}. {}", session_hu(session));
    match variant {
        ExamVariant::Id => when.push_str(", idegen nyelvű"),
        ExamVariant::Potlo => when.push_str(", pótló"),
        _ if variant_no.is_some_and(|n| n > 1) => match date.and_then(day_of) {
            Some(d) => when = format!("{when} {d}."),
            None => when = format!("{when} ({}. feladatsor)", variant_no.unwrap_or(1)),
        },
        _ => {}
    }
    format!("Érettségi {when} – {lvl}")
}

fn level_code(l: ExamLevel) -> &'static str {
    match l {
        ExamLevel::Kozep => "kozep",
        ExamLevel::Emelt => "emelt",
    }
}

fn level_hu(l: ExamLevel) -> &'static str {
    match l {
        ExamLevel::Kozep => "Középszint",
        ExamLevel::Emelt => "Emelt szint",
    }
}

fn session_code(s: ExamSession) -> &'static str {
    match s {
        ExamSession::Majus => "majus",
        ExamSession::Oktober => "oktober",
        ExamSession::Februar => "februar",
    }
}

fn session_hu(s: ExamSession) -> &'static str {
    match s {
        ExamSession::Majus => "május",
        ExamSession::Oktober => "október",
        ExamSession::Februar => "február",
    }
}

/// `2005-05-28` → `0528`.
fn month_day(date: &str) -> Option<String> {
    let b = date.as_bytes();
    (b.len() == 10 && b[4] == b'-' && b[7] == b'-').then(|| format!("{}{}", &date[5..7], &date[8..10]))
}

/// `2005-05-28` → `28`.
fn day_of(date: &str) -> Option<u8> {
    date.get(8..10)?.parse().ok()
}

// ------------------------------------------------------------------ registry

#[derive(Deserialize)]
struct RegistryFile {
    papers: Vec<RegistryEntry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RegistryEntry {
    year: u16,
    session: Option<ExamSession>,
    level: ExamLevel,
    variant: ExamVariant,
    no: Option<u8>,
    date: Option<String>,
    problems: Option<u8>,
}

fn make_paper(
    year: u16,
    session: Option<ExamSession>,
    level: ExamLevel,
    variant: ExamVariant,
    variant_no: Option<u8>,
    date: Option<String>,
    problems: Option<u8>,
) -> Paper {
    Paper {
        id: paper_slug(year, session, level, variant, variant_no, date.as_deref()),
        title: paper_title(year, session, level, variant, variant_no, date.as_deref()),
        year,
        session,
        level,
        variant,
        variant_no,
        date,
        problems,
    }
}

/// Every paper of the bundled registry, in file order (samples first, then by year and session).
pub fn registry() -> &'static [Paper] {
    static REG: OnceLock<Vec<Paper>> = OnceLock::new();
    REG.get_or_init(|| {
        // The bundled file is checked by `registry_is_valid_and_unique`; a damaged file yields an empty registry.
        let file: RegistryFile = serde_json::from_str(include_str!("../data/erettsegi_papers.json"))
            .unwrap_or(RegistryFile { papers: Vec::new() });
        file.papers
            .into_iter()
            .map(|e| make_paper(e.year, e.session, e.level, e.variant, e.no, e.date, e.problems))
            .collect()
    })
}

/// The registry entry with this slug.
pub fn registry_paper(id: &str) -> Option<&'static Paper> {
    registry().iter().find(|p| p.id == id)
}

// ------------------------------------------------------------------ label grammar

/// A source-coded label prefix, as written (no registry lookup).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodedLabel {
    /// The teacher's own running number (`N`).
    pub own_number: u32,
    /// The paper code as written, e.g. `050528`, `17m3`, `2205id`.
    pub code: String,
    /// Problem number on the paper (`k`).
    pub number: u32,
    /// Sub-part cited with the number (`13.a)`, `15/b.)`).
    pub sub_part: Option<char>,
    /// Bytes of the input consumed by the label (including trailing spaces).
    pub len: usize,
}

/// What a paper code means, before the registry is consulted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaperCode {
    /// `YYMMDD` — one day.
    Day { year: u16, month: u8, day: u8, id: bool },
    /// `YYMM` — the main paper of a session.
    Month { year: u16, month: u8, id: bool },
    /// `YYMn` — sample paper n.
    Sample { year: u16, no: u8 },
    /// `YYM` — the May paper or a sample of that year.
    YearM { year: u16 },
}

/// Decodes a paper code (`050528`, `0610`, `2205id`, `04M1`, `17m3`, `24M`).
pub fn decode_code(code: &str) -> Option<PaperCode> {
    let lower = code.to_ascii_lowercase();
    let (body, id) = match lower.strip_suffix("id") {
        Some(b) => (b, true),
        None => (lower.as_str(), false),
    };
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let num = |s: &str| s.parse::<u16>().ok();
    let year = |yy: &str| num(yy).map(|y| 2000 + y);
    if body.len() >= 3 && digits(&body[..2]) && body.as_bytes()[2] == b'm' && !id {
        let y = year(&body[..2])?;
        let rest = &body[3..];
        return match rest.len() {
            0 => Some(PaperCode::YearM { year: y }),
            1 if digits(rest) && rest != "0" => Some(PaperCode::Sample {
                year: y,
                no: rest.parse().ok()?,
            }),
            _ => None,
        };
    }
    if !digits(body) {
        return None;
    }
    let month: u8 = body.get(2..4)?.parse().ok()?;
    if !(1..=12).contains(&month) {
        return None;
    }
    let y = year(&body[..2])?;
    match body.len() {
        4 => Some(PaperCode::Month { year: y, month, id }),
        6 => {
            let day: u8 = body[4..6].parse().ok()?;
            (1..=31).contains(&day).then_some(PaperCode::Day {
                year: y,
                month,
                day,
                id,
            })
        }
        _ => None,
    }
}

struct Cursor<'a> {
    s: &'a str,
    i: usize,
}

impl Cursor<'_> {
    fn peek(&self) -> Option<char> {
        self.s[self.i..].chars().next()
    }
    fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.i += c.len_utf8();
        Some(c)
    }
    fn eat(&mut self, c: char) -> bool {
        if self.peek() == Some(c) {
            self.i += c.len_utf8();
            true
        } else {
            false
        }
    }
    fn spaces(&mut self) {
        while self
            .peek()
            .is_some_and(|c| c == ' ' || c == '\u{a0}' || c == '\t')
        {
            self.bump();
        }
    }
    fn take(&mut self, f: impl Fn(char) -> bool) -> &str {
        let start = self.i;
        while self.peek().is_some_and(&f) {
            self.bump();
        }
        &self.s[start..self.i]
    }
}

/// Parses a source-coded label at the start of `text`: `N/CODE/k` with the variants seen in the corpus —
/// spaces around `/` (`18/ 0705/8.)`), `.`/`)`/`.)`/`. )` or nothing after `k`, a cited sub-part (`13.a)`,
/// `15/b.)`) and a stray extra number (`4/33/1310/ 8.)`). Returns `None` unless CODE is a valid paper code.
pub fn parse_label(text: &str) -> Option<CodedLabel> {
    let mut c = Cursor { s: text, i: 0 };
    c.spaces();
    let own = c.take(|ch| ch.is_ascii_digit());
    if own.is_empty() || own.len() > 3 {
        return None;
    }
    let own_number: u32 = own.parse().ok()?;
    let mut segs: Vec<String> = Vec::new();
    loop {
        let before = c.i;
        c.spaces();
        if !c.eat('/') {
            c.i = before;
            break;
        }
        c.spaces();
        let seg = c.take(|ch| ch.is_ascii_alphanumeric());
        if seg.is_empty() {
            return None;
        }
        segs.push(seg.to_string());
        if segs.len() > 4 {
            return None;
        }
    }
    // The paper code is the last segment that decodes; k follows it.
    let code_at = segs.iter().rposition(|s| decode_code(s).is_some())?;
    let after = &segs[code_at + 1..];
    let (k_seg, sub_seg) = match after {
        [k] => (k.as_str(), None),
        [k, sub] => (k.as_str(), Some(sub.as_str())),
        _ => return None,
    };
    // `13a` (from `13.a)` the dot stops the segment, see below) or `13`.
    let digits_end = k_seg.find(|ch: char| !ch.is_ascii_digit()).unwrap_or(k_seg.len());
    if digits_end == 0 || digits_end > 2 {
        return None;
    }
    let number: u32 = k_seg[..digits_end].parse().ok()?;
    let mut sub_part = match &k_seg[digits_end..] {
        "" => None,
        s if s.len() == 1 && is_part_letter(s) => s.chars().next(),
        _ => return None,
    };
    if let Some(s) = sub_seg {
        if sub_part.is_some() || s.len() != 1 || !is_part_letter(s) {
            return None;
        }
        sub_part = s.chars().next();
    }
    // Terminator: `.`, `)`, `.)`, `. )`, `.a)`, or nothing before a space / end.
    let save = c.i;
    c.spaces();
    let dot = c.eat('.');
    if dot && sub_part.is_none() {
        let mark = c.i;
        if let Some(l) = c
            .bump()
            .filter(|l| l.is_ascii_lowercase() && is_part_letter(&l.to_string()))
        {
            if c.peek() == Some(')') {
                sub_part = Some(l);
            } else {
                c.i = mark;
            }
        } else {
            c.i = mark;
        }
    }
    c.spaces();
    let paren = c.eat(')');
    if !dot && !paren {
        c.i = save;
    }
    match c.peek() {
        None => {}
        Some(ch) if ch.is_whitespace() => {}
        Some(_) if dot || paren => {}
        Some(_) => return None,
    }
    c.spaces();
    Some(CodedLabel {
        own_number,
        code: segs[code_at].clone(),
        number,
        sub_part,
        len: c.i,
    })
}

fn is_part_letter(s: &str) -> bool {
    matches!(s, "a" | "b" | "c" | "d" | "e" | "f" | "g" | "h")
}

// ------------------------------------------------------------------ resolution

/// A paper a code may refer to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PaperCandidate {
    pub paper: Paper,
    /// 0–100; candidates are sorted by it, highest first.
    pub confidence: u8,
    /// The paper is in the bundled registry (otherwise it was derived from the code alone).
    pub listed: bool,
}

/// A resolved source code (ADR-024 §2), carried on a staged import problem.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ExamRef {
    /// The label as written, without trailing spaces (stored as `source_ref`), e.g. `3/050528/7.)`.
    pub raw: String,
    /// The paper code as written, e.g. `050528`.
    pub code: String,
    /// Problem number on the paper (stored as `exam_number`).
    pub number: u32,
    /// Cited sub-part letter (`a`…`h`).
    #[ts(optional, as = "Option<String>")]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sub_part: Option<String>,
    /// Possible papers, best first. Empty when the code matches nothing.
    pub candidates: Vec<PaperCandidate>,
}

impl ExamRef {
    /// More than one plausible paper: the teacher confirms in the import review.
    pub fn needs_confirmation(&self) -> bool {
        match self.candidates.as_slice() {
            [first, second, ..] => u16::from(second.confidence) * 2 >= u16::from(first.confidence),
            _ => false,
        }
    }

    /// The best candidate when no confirmation is needed.
    pub fn sure_paper(&self) -> Option<&Paper> {
        (!self.needs_confirmation()).then(|| self.candidates.first().map(|c| &c.paper))?
    }
}

fn session_of_month(m: u8) -> Option<ExamSession> {
    match m {
        5 => Some(ExamSession::Majus),
        10 => Some(ExamSession::Oktober),
        2 => Some(ExamSession::Februar),
        _ => None,
    }
}

/// Resolves a parsed label against the registry. `level_hint` comes from the context (file name, sheet title);
/// without it középszint is preferred, because the teacher's coded sheets are középszint practice sheets.
pub fn resolve(label: &CodedLabel, raw: &str, level_hint: Option<ExamLevel>) -> ExamRef {
    let mut cands: Vec<PaperCandidate> = Vec::new();
    let levels: &[(ExamLevel, u16)] = match level_hint {
        Some(ExamLevel::Kozep) => &[(ExamLevel::Kozep, 100)],
        Some(ExamLevel::Emelt) => &[(ExamLevel::Emelt, 100)],
        None => &[(ExamLevel::Kozep, 100), (ExamLevel::Emelt, 25)],
    };
    let reg = registry();
    let mut push = |paper: Paper, base: u16, level_w: u16, listed: bool| {
        if paper.problems.is_some_and(|n| label.number > u32::from(n)) {
            return;
        }
        let conf = (base * level_w / 100) * if listed { 100 } else { 80 } / 100;
        if !cands.iter().any(|c| c.paper.id == paper.id) {
            cands.push(PaperCandidate {
                paper,
                confidence: conf.min(100) as u8,
                listed,
            });
        }
    };
    let Some(code) = decode_code(&label.code) else {
        return finish(label, raw, cands);
    };
    for &(level, w) in levels {
        let in_session = |year: u16, session: ExamSession, variant: ExamVariant| {
            reg.iter()
                .filter(move |p| {
                    p.year == year && p.session == Some(session) && p.level == level && p.variant == variant
                })
                .collect::<Vec<_>>()
        };
        let derived = |year: u16, session: Option<ExamSession>, variant: ExamVariant, no: Option<u8>| {
            make_paper(year, session, level, variant, no, None, None)
        };
        match code {
            PaperCode::Day { year, month, id, .. } | PaperCode::Month { year, month, id }
                if session_of_month(month).is_some() =>
            {
                let session = session_of_month(month).unwrap_or(ExamSession::Majus);
                let day = match code {
                    PaperCode::Day { day, .. } => Some(day),
                    _ => None,
                };
                let variant = if id { ExamVariant::Id } else { ExamVariant::Fo };
                let papers = in_session(year, session, variant);
                let want_day = day.map(|day| format!("{year:04}-{month:02}-{day:02}"));
                let exact = want_day
                    .as_deref()
                    .and_then(|d| papers.iter().find(|p| p.date.as_deref() == Some(d)));
                if let Some(p) = exact {
                    push((*p).clone(), 95, w, true);
                } else if papers.is_empty() {
                    push(derived(year, Some(session), variant, None), 70, w, false);
                } else if want_day.is_some() && papers.len() > 1 {
                    // A day that matches none of several same-session papers (a typo): let the teacher choose.
                    for p in &papers {
                        push((*p).clone(), 45, w, true);
                    }
                } else {
                    let main = papers
                        .iter()
                        .find(|p| p.variant_no.is_none())
                        .unwrap_or(&papers[0]);
                    push((*main).clone(), 90, w, true);
                }
            }
            PaperCode::Day { .. } | PaperCode::Month { .. } => {}
            PaperCode::Sample { year, no } => {
                match reg.iter().find(|p| {
                    p.year == year
                        && p.level == level
                        && p.variant == ExamVariant::Minta
                        && p.variant_no == Some(no)
                }) {
                    Some(p) => push(p.clone(), 95, w, true),
                    None => push(derived(year, None, ExamVariant::Minta, Some(no)), 70, w, false),
                }
            }
            PaperCode::YearM { year } => {
                let samples: Vec<&Paper> = reg
                    .iter()
                    .filter(|p| p.year == year && p.level == level && p.variant == ExamVariant::Minta)
                    .collect();
                for p in samples {
                    push(p.clone(), 50, w, true);
                }
                match in_session(year, ExamSession::Majus, ExamVariant::Fo)
                    .into_iter()
                    .find(|p| p.variant_no.is_none())
                {
                    Some(p) => push(p.clone(), 50, w, true),
                    None => push(
                        derived(year, Some(ExamSession::Majus), ExamVariant::Fo, None),
                        50,
                        w,
                        false,
                    ),
                }
            }
        }
    }
    finish(label, raw, cands)
}

fn finish(label: &CodedLabel, raw: &str, mut cands: Vec<PaperCandidate>) -> ExamRef {
    cands.sort_by(|a, b| {
        b.confidence
            .cmp(&a.confidence)
            .then_with(|| a.paper.id.cmp(&b.paper.id))
    });
    ExamRef {
        raw: raw.trim_end().to_string(),
        code: label.code.clone(),
        number: label.number,
        sub_part: label.sub_part.map(String::from),
        candidates: cands,
    }
}

/// Parses and resolves a label prefix in one step; also returns the byte length of the label in `text`.
pub fn parse_exam_ref(text: &str, level_hint: Option<ExamLevel>) -> Option<(ExamRef, usize)> {
    let label = parse_label(text)?;
    let raw = &text[..label.len];
    Some((resolve(&label, raw.trim_start(), level_hint), label.len))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lbl(s: &str) -> CodedLabel {
        parse_label(s).unwrap_or_else(|| panic!("no label in {s:?}"))
    }

    #[test]
    fn corpus_label_variants_parse() {
        type Case<'a> = (&'a str, u32, &'a str, u32, Option<char>, &'a str);
        let cases: &[Case] = &[
            ("3/050528/7.) Az ábrán", 3, "050528", 7, None, "Az ábrán"),
            ("4/04M1/11.) Adja", 4, "04M1", 11, None, "Adja"),
            ("3/24M/9) Adja meg", 3, "24M", 9, None, "Adja meg"),
            ("15/101019/16. Egy", 15, "101019", 16, None, "Egy"),
            ("18/ 0705/8.) Az", 18, "0705", 8, None, "Az"),
            ("7/051025/14. ) Egy", 7, "051025", 14, None, "Egy"),
            ("16/2405/13.a) Oldja", 16, "2405", 13, Some('a'), "Oldja"),
            (
                "22/0602/15/b.) Összeadjuk",
                22,
                "0602",
                15,
                Some('b'),
                "Összeadjuk",
            ),
            ("29/2205id/15. A dobozok", 29, "2205id", 15, None, "A dobozok"),
            ("20/17m3/9.) Egy", 20, "17m3", 9, None, "Egy"),
            ("4/33/1310/ 8.) Egy", 4, "1310", 8, None, "Egy"),
            ("26/2210/17. Egy", 26, "2210", 17, None, "Egy"),
            ("26/2210/17 Egy", 26, "2210", 17, None, "Egy"),
            ("40/050529/16.)Tekintsük", 40, "050529", 16, None, "Tekintsük"),
        ];
        for &(input, own, code, k, sub, rest) in cases {
            let l = lbl(input);
            assert_eq!(
                (l.own_number, l.code.as_str(), l.number, l.sub_part),
                (own, code, k, sub),
                "{input}"
            );
            assert_eq!(&input[l.len..], rest, "{input}");
        }
    }

    #[test]
    fn non_labels_are_rejected() {
        for s in [
            "1/2 kg liszt",
            "3/4/5. feladat",
            "Számítsa ki 12/1310",
            "12/14/3.) nem kód",
            "5/1313/2.) rossz hónap",
            "5/0510/123.) túl nagy",
            "5/0510/7x) betű",
            "",
            "/0510/7.)",
        ] {
            assert!(parse_label(s).is_none(), "{s:?} should not be a coded label");
        }
    }

    #[test]
    fn codes_decode() {
        assert_eq!(
            decode_code("050528"),
            Some(PaperCode::Day {
                year: 2005,
                month: 5,
                day: 28,
                id: false
            })
        );
        assert_eq!(
            decode_code("2205ID"),
            Some(PaperCode::Month {
                year: 2022,
                month: 5,
                id: true
            })
        );
        assert_eq!(decode_code("17m3"), Some(PaperCode::Sample { year: 2017, no: 3 }));
        assert_eq!(decode_code("24M"), Some(PaperCode::YearM { year: 2024 }));
        for bad in ["24", "24M0", "24M12", "2413", "050532", "24Mid", "abcd"] {
            assert_eq!(decode_code(bad), None, "{bad}");
        }
    }

    #[test]
    fn slugs_keep_old_form_for_main_papers() {
        let s = |y, se, l, v, n, d| paper_slug(y, se, l, v, n, d);
        use ExamLevel::*;
        use ExamSession::*;
        use ExamVariant::*;
        assert_eq!(
            s(2011, Some(Majus), Kozep, Fo, None, None),
            "erettsegi-2011-majus-kozep"
        );
        assert_eq!(
            s(2005, Some(Majus), Kozep, Fo, Some(2), Some("2005-05-28")),
            "erettsegi-2005-majus-kozep-0528"
        );
        assert_eq!(
            s(2022, Some(Majus), Emelt, Id, None, None),
            "erettsegi-2022-majus-emelt-id"
        );
        assert_eq!(
            s(2014, Some(Oktober), Kozep, Potlo, None, None),
            "erettsegi-2014-oktober-kozep-potlo"
        );
        assert_eq!(
            s(2017, None, Kozep, Minta, Some(3), None),
            "erettsegi-2017-kozep-minta3"
        );
    }

    #[test]
    fn registry_is_valid_and_unique() {
        let reg = registry();
        assert!(reg.len() > 100);
        let mut ids: Vec<&str> = reg.iter().map(|p| p.id.as_str()).collect();
        ids.sort_unstable();
        let n = ids.len();
        ids.dedup();
        assert_eq!(ids.len(), n, "duplicate paper slugs");
        for p in reg {
            assert!(p.id.starts_with("erettsegi-"));
            assert_eq!(p.session.is_none(), p.variant == ExamVariant::Minta, "{}", p.id);
            if let Some(d) = &p.date {
                assert!(month_day(d).is_some(), "{}: bad date {d}", p.id);
                assert!(d.starts_with(&p.year.to_string()), "{}", p.id);
            }
        }
        // Every main session paper of both levels 2005–2026.
        for y in 2005..=2026 {
            for se in [ExamSession::Majus, ExamSession::Oktober] {
                for l in [ExamLevel::Kozep, ExamLevel::Emelt] {
                    let id = paper_slug(y, Some(se), l, ExamVariant::Fo, None, None);
                    assert!(registry_paper(&id).is_some(), "{id} missing");
                }
            }
        }
        assert_eq!(
            registry_paper("erettsegi-2005-majus-kozep-0529").map(|p| p.title.as_str()),
            Some("Érettségi 2005. május 29. – Középszint")
        );
    }

    fn top(text: &str, hint: Option<ExamLevel>) -> ExamRef {
        parse_exam_ref(text, hint).expect("label").0
    }

    #[test]
    fn resolution_picks_the_right_paper() {
        let r = top("3/050528/7.) Az ábrán", None);
        assert_eq!(r.raw, "3/050528/7.)");
        assert_eq!(r.candidates[0].paper.id, "erettsegi-2005-majus-kozep-0528");
        assert!(!r.needs_confirmation());

        // May 2005 main paper (10th) from the month-only code.
        let r = top("1/0505/3.)", None);
        assert_eq!(
            r.sure_paper().map(|p| p.id.as_str()),
            Some("erettsegi-2005-majus-kozep")
        );

        let r = top("29/2205id/15.", None);
        assert_eq!(
            r.sure_paper().map(|p| p.id.as_str()),
            Some("erettsegi-2022-majus-kozep-id")
        );

        let r = top("20/17m3/9.)", None);
        assert_eq!(
            r.sure_paper().map(|p| p.id.as_str()),
            Some("erettsegi-2017-kozep-minta3")
        );

        // Emelt is a weaker candidate, and impossible beyond problem 9.
        let r = top("4/1505/3.)", None);
        assert_eq!(r.candidates.len(), 2);
        assert_eq!(r.candidates[1].paper.id, "erettsegi-2015-majus-emelt");
        assert!(!r.needs_confirmation());
        let r = top("4/1505/14.)", None);
        assert_eq!(r.candidates.len(), 1);

        // A level hint decides.
        let r = top("4/1505/3.)", Some(ExamLevel::Emelt));
        assert_eq!(
            r.sure_paper().map(|p| p.id.as_str()),
            Some("erettsegi-2015-majus-emelt")
        );
    }

    #[test]
    fn ambiguity_is_never_silent() {
        // `24M`: the May 2024 paper or the 2024 sample.
        let r = top("3/24M/9)", Some(ExamLevel::Kozep));
        assert!(r.needs_confirmation());
        assert!(r.sure_paper().is_none());
        let ids: Vec<&str> = r.candidates.iter().map(|c| c.paper.id.as_str()).collect();
        assert!(ids.contains(&"erettsegi-2024-majus-kozep"));
        assert!(ids.contains(&"erettsegi-2024-kozep-minta1"));

        // A day matching none of the three May 2005 papers.
        let r = top("3/050511/7.)", Some(ExamLevel::Kozep));
        assert!(r.needs_confirmation());
        assert_eq!(r.candidates.len(), 3);

        // A month without a session: no candidates, raw kept.
        let r = top("3/0503/7.)", None);
        assert!(r.candidates.is_empty());
        assert_eq!(r.code, "0503");
    }

    #[test]
    fn unlisted_papers_are_derived() {
        // 2014 October id paper is not in the registry; the code still names it.
        let r = top("1/1410id/2.)", Some(ExamLevel::Kozep));
        let c = &r.candidates[0];
        assert!(!c.listed);
        assert_eq!(c.paper.id, "erettsegi-2014-oktober-kozep-id");
        assert_eq!(
            c.paper.title,
            "Érettségi 2014. október, idegen nyelvű – Középszint"
        );
    }
}
