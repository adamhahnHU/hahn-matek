//! OOXML namespaces (transitional + strict spellings) and small `roxmltree` helpers.

use roxmltree::Node;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Ns {
    W,
    M,
    R,
    A,
    Wp,
    V,
    O,
}

impl Ns {
    pub(crate) fn uris(self) -> &'static [&'static str] {
        match self {
            Ns::W => &[
                "http://schemas.openxmlformats.org/wordprocessingml/2006/main",
                "http://purl.oclc.org/ooxml/wordprocessingml/main",
            ],
            Ns::M => &[
                "http://schemas.openxmlformats.org/officeDocument/2006/math",
                "http://purl.oclc.org/ooxml/officeDocument/math",
            ],
            Ns::R => &[
                "http://schemas.openxmlformats.org/officeDocument/2006/relationships",
                "http://purl.oclc.org/ooxml/officeDocument/relationships",
            ],
            Ns::A => &[
                "http://schemas.openxmlformats.org/drawingml/2006/main",
                "http://purl.oclc.org/ooxml/drawingml/main",
            ],
            Ns::Wp => &[
                "http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing",
                "http://purl.oclc.org/ooxml/drawingml/wordprocessingDrawing",
            ],
            Ns::V => &["urn:schemas-microsoft-com:vml"],
            Ns::O => &["urn:schemas-microsoft-com:office:office"],
        }
    }
}

/// `node` is the element `ns:name`.
pub(crate) fn is(node: Node<'_, '_>, ns: Ns, name: &str) -> bool {
    node.is_element()
        && node.tag_name().name() == name
        && node
            .tag_name()
            .namespace()
            .is_some_and(|u| ns.uris().contains(&u))
}

/// `node` is any element in `ns`.
pub(crate) fn in_ns(node: Node<'_, '_>, ns: Ns) -> bool {
    node.is_element()
        && node
            .tag_name()
            .namespace()
            .is_some_and(|u| ns.uris().contains(&u))
}

/// First child element `ns:name`.
pub(crate) fn child<'a, 'i>(node: Node<'a, 'i>, ns: Ns, name: &str) -> Option<Node<'a, 'i>> {
    node.children().find(|c| is(*c, ns, name))
}

/// Child elements `ns:name`.
pub(crate) fn children<'a, 'i: 'a>(
    node: Node<'a, 'i>,
    ns: Ns,
    name: &'a str,
) -> impl Iterator<Item = Node<'a, 'i>> + 'a {
    node.children().filter(move |c| is(*c, ns, name))
}

/// First descendant element `ns:name` (including `node` itself).
pub(crate) fn descendant<'a, 'i>(node: Node<'a, 'i>, ns: Ns, name: &str) -> Option<Node<'a, 'i>> {
    node.descendants().find(|c| is(*c, ns, name))
}

/// Attribute `ns:name` (falls back to an unprefixed `name`).
pub(crate) fn attr<'a>(node: Node<'a, '_>, ns: Ns, name: &str) -> Option<&'a str> {
    ns.uris()
        .iter()
        .find_map(|u| node.attribute((*u, name)))
        .or_else(|| node.attribute(name))
}

/// `<ns:pr><ns:prop ns:val="…"/></ns:pr>` → the value.
pub(crate) fn prop_val<'a>(node: Node<'a, '_>, ns: Ns, pr: &str, prop: &str) -> Option<&'a str> {
    let p = child(child(node, ns, pr)?, ns, prop)?;
    attr(p, ns, "val")
}

/// OOXML on/off value (`<w:b/>`, `<w:b w:val="0"/>`, `"true"`, `"on"`).
pub(crate) fn on_off(node: Node<'_, '_>, ns: Ns) -> bool {
    !matches!(attr(node, ns, "val"), Some("0" | "false" | "off" | "none"))
}
