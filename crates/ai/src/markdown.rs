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

/// Joins list items that a model separated with blank lines (see module docs). Idempotent.
pub fn tidy(md: &str) -> String {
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

#[cfg(test)]
mod tests {
    use super::*;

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
