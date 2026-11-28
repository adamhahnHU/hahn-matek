//! Embedded fonts (ADR-008 acceptance check 1): the only fonts the exporters ever use. No system font discovery
//! happens anywhere, so output is identical on every machine. Licences: `fonts/NOTICE.txt` (OFL 1.1 for Libertinus
//! Serif, GUST Font License for New Computer Modern Math).

use std::sync::OnceLock;

use typst::foundations::Bytes;
use typst::text::{Font, FontBook};
use typst::utils::LazyHash;

/// Text font family used by the template and the `.docx` styles.
pub const TEXT_FAMILY: &str = "Libertinus Serif";
/// Math font family (Typst `math.equation` font).
pub const MATH_FAMILY: &str = "New Computer Modern Math";

/// One embedded font file.
#[derive(Debug, Clone, Copy)]
pub struct EmbeddedFont {
    /// File name under `crates/export/fonts/`.
    pub file: &'static str,
    /// PostScript-ish style tag for diagnostics and tests (`Regular`, `Italic`, `Bold`, `BoldItalic`, `Math`).
    pub style: &'static str,
    /// Raw OpenType bytes.
    pub data: &'static [u8],
}

/// Every font compiled into the binary.
pub const EMBEDDED_FONTS: [EmbeddedFont; 5] = [
    EmbeddedFont {
        file: "LibertinusSerif-Regular.otf",
        style: "Regular",
        data: include_bytes!("../fonts/LibertinusSerif-Regular.otf"),
    },
    EmbeddedFont {
        file: "LibertinusSerif-Italic.otf",
        style: "Italic",
        data: include_bytes!("../fonts/LibertinusSerif-Italic.otf"),
    },
    EmbeddedFont {
        file: "LibertinusSerif-Bold.otf",
        style: "Bold",
        data: include_bytes!("../fonts/LibertinusSerif-Bold.otf"),
    },
    EmbeddedFont {
        file: "LibertinusSerif-BoldItalic.otf",
        style: "BoldItalic",
        data: include_bytes!("../fonts/LibertinusSerif-BoldItalic.otf"),
    },
    EmbeddedFont {
        file: "NewCMMath-Book.otf",
        style: "Math",
        data: include_bytes!("../fonts/NewCMMath-Book.otf"),
    },
];

/// Parsed fonts + font book, built once per process.
pub(crate) struct FontSet {
    pub fonts: Vec<Font>,
    pub book: LazyHash<FontBook>,
}

pub(crate) fn font_set() -> &'static FontSet {
    static SET: OnceLock<FontSet> = OnceLock::new();
    SET.get_or_init(|| {
        let fonts: Vec<Font> = EMBEDDED_FONTS
            .iter()
            .flat_map(|f| Font::iter(Bytes::new(f.data)))
            .collect();
        let book = LazyHash::new(FontBook::from_fonts(&fonts));
        FontSet { fonts, book }
    })
}

/// A `usvg` font database holding only the embedded fonts (for rasterizing SVG figures with labels).
pub(crate) fn usvg_fontdb() -> std::sync::Arc<resvg::usvg::fontdb::Database> {
    static DB: OnceLock<std::sync::Arc<resvg::usvg::fontdb::Database>> = OnceLock::new();
    DB.get_or_init(|| {
        let mut db = resvg::usvg::fontdb::Database::new();
        for f in EMBEDDED_FONTS.iter() {
            db.load_font_data(f.data.to_vec());
        }
        db.set_serif_family(TEXT_FAMILY);
        db.set_sans_serif_family(TEXT_FAMILY);
        db.set_monospace_family(TEXT_FAMILY);
        db.set_cursive_family(TEXT_FAMILY);
        db.set_fantasy_family(TEXT_FAMILY);
        std::sync::Arc::new(db)
    })
    .clone()
}
