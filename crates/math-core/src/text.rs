//! Text-level normalizer for Markdown-math prose (ADR-004 §6): normalizes every `$…$` / `$$…$$` segment and fixes
//! unambiguous prose number formats (`10cm` → `10 cm`).

use crate::normalize::UNITS_MULTI;
use crate::notation::{NotationWarning, WarningCode};

/// A piece of Markdown-math text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Segment<'a> {
    Prose(&'a str),
    /// Inline math (content without the `$`), byte offset of the content in the input.
    Inline(&'a str, usize),
    /// Display math (content without the `$$`), byte offset of the content in the input.
    Display(&'a str, usize),
}

/// Splits Markdown-math into prose and math segments. `\$` is a literal dollar; an unclosed `$` is prose.
pub fn segments(s: &str) -> Vec<Segment<'_>> {
    let bytes = s.as_bytes();
    let mut out = Vec::new();
    let mut prose_start = 0;
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => i += 2,
            b'$' => {
                let display = bytes.get(i + 1) == Some(&b'$');
                let open_len = if display { 2 } else { 1 };
                let content_start = i + open_len;
                if let Some(end) = find_close(s, content_start, display) {
                    if prose_start < i {
                        out.push(Segment::Prose(&s[prose_start..i]));
                    }
                    let content = &s[content_start..end];
                    out.push(if display {
                        Segment::Display(content, content_start)
                    } else {
                        Segment::Inline(content, content_start)
                    });
                    i = end + open_len;
                    prose_start = i;
                } else {
                    i += open_len;
                }
            }
            _ => i += 1,
        }
    }
    if prose_start < s.len() {
        out.push(Segment::Prose(&s[prose_start..]));
    }
    out
}

fn find_close(s: &str, from: usize, display: bool) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut i = from;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => i += 2,
            b'$' => {
                if display {
                    if bytes.get(i + 1) == Some(&b'$') {
                        return Some(i);
                    }
                    i += 1;
                } else {
                    return (i > from).then_some(i);
                }
            }
            b'\n' if !display && bytes.get(i + 1) == Some(&b'\n') => return None,
            _ => i += 1,
        }
    }
    None
}

/// Prose fix: a number immediately followed by a multi-letter unit gets a space (`10cm-es` → `10 cm-es`).
pub fn normalize_prose(s: &str, offset: usize, w: &mut Vec<NotationWarning>) -> String {
    let chars: Vec<(usize, char)> = s.char_indices().collect();
    let mut out = String::with_capacity(s.len() + 4);
    let mut k = 0;
    while k < chars.len() {
        let (pos, c) = chars[k];
        out.push(c);
        let next_is_letter = chars.get(k + 1).is_some_and(|(_, n)| n.is_alphabetic());
        if c.is_ascii_digit() && next_is_letter {
            // the number must not be glued to a preceding word (`A4cm`)
            let mut start = k;
            while start > 0
                && (chars[start - 1].1.is_ascii_digit() || matches!(chars[start - 1].1, ',' | '.'))
            {
                start -= 1;
            }
            let glued = start > 0 && chars[start - 1].1.is_alphabetic();
            let mut end = k + 1;
            while end < chars.len() && chars[end].1.is_alphabetic() {
                end += 1;
            }
            let word: String = chars[k + 1..end].iter().map(|(_, c)| *c).collect();
            if !glued && UNITS_MULTI.contains(&word.as_str()) {
                out.push(' ');
                let end_byte = chars.get(end).map_or(s.len(), |(b, _)| *b);
                w.push(NotationWarning::new(
                    WarningCode::UnspacedUnit,
                    (offset + pos, offset + end_byte),
                ));
            }
        }
        k += 1;
    }
    out
}

/// See [`crate::normalize_text`].
pub fn normalize_text(s: &str) -> (String, Vec<NotationWarning>) {
    let mut out = String::with_capacity(s.len());
    let mut warnings = Vec::new();
    let mut offset = 0;
    for seg in segments(s) {
        match seg {
            Segment::Prose(p) => {
                out.push_str(&normalize_prose(p, offset, &mut warnings));
                offset += p.len();
            }
            Segment::Inline(m, at) | Segment::Display(m, at) => {
                let display = matches!(seg, Segment::Display(..));
                let n = crate::normalize(m);
                warnings.extend(n.warnings.into_iter().map(|w| w.shifted(at)));
                let fence = if display { "$$" } else { "$" };
                out.push_str(fence);
                out.push_str(&n.latex);
                out.push_str(fence);
                offset = at + m.len() + fence.len();
            }
        }
    }
    (out, warnings)
}
