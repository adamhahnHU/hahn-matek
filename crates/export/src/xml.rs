//! XML text/attribute escaping for the hand-written OOXML parts.

/// Escapes text content and attribute values (`& < > " '`). Characters that are not allowed in XML 1.0
/// (most C0 controls) are dropped; tab/newline are kept.
pub(crate) fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            '\t' | '\n' | '\r' => out.push(c),
            c if (c as u32) < 0x20 || c == '\u{FFFE}' || c == '\u{FFFF}' => {}
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::escape;

    #[test]
    fn escapes_markup_and_drops_controls() {
        assert_eq!(
            escape("a<b & c>\"d\" 'e'"),
            "a&lt;b &amp; c&gt;&quot;d&quot; &apos;e&apos;"
        );
        assert_eq!(escape("x\u{0007}y\tz"), "xy\tz");
        assert_eq!(
            escape("Győző tűzőgépe; ŐRZŐ, ŰRHAJÓ"),
            "Győző tűzőgépe; ŐRZŐ, ŰRHAJÓ"
        );
    }

    #[test]
    fn escaped_text_parses_back() {
        let raw = "x < 5 && y > \"3\" — ő ű";
        let doc = format!("<r a=\"{0}\">{0}</r>", escape(raw));
        let parsed = roxmltree::Document::parse(&doc).expect("well-formed");
        assert_eq!(parsed.root_element().text(), Some(raw));
        assert_eq!(parsed.root_element().attribute("a"), Some(raw));
    }
}
