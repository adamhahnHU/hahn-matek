//! Typed presentation AST for the supported LaTeX subset (ADR-004).
//!
//! The tree is *presentational* (a row of atoms with scripts, fences, fractions …), which lets the parser accept
//! anything a ribbon, a textbook, OCR or a language model produces without ever failing. The verifier builds a
//! semantic expression tree on top of it (`crate::eval`).

/// Byte range in the parsed input.
pub type Span = (usize, usize);

/// A horizontal sequence of nodes.
pub type Row = Vec<Node>;

/// One node with the input span it came from.
#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub kind: Kind,
    pub span: Span,
}

impl Node {
    pub fn new(kind: Kind, span: Span) -> Self {
        Self { kind, span }
    }
}

/// How the decimal part of a number was written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecSep {
    /// `3.5` (forbidden in Hungarian notation, normalized away).
    Period,
    /// `3{,}5` — the canonical Hungarian form.
    BraceComma,
    /// `3,5` written without braces; kept only when ambiguous (`(3,5)`) or inside subscripts (`x_{1,2}`).
    TightComma,
}

/// A decimal number literal. `int` holds the integer digits, `frac` the decimal digits (if any).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NumberLit {
    pub int: String,
    pub frac: Option<String>,
    pub sep: DecSep,
}

/// Fraction-like display style.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FracStyle {
    Normal,
    Display,
    Text,
}

/// Fence delimiters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Delim {
    LParen,
    RParen,
    LBracket,
    RBracket,
    LBrace,
    RBrace,
    /// bare `|`
    Vert,
    /// bare `\|`
    DVert,
    LVert,
    RVert,
    LDVert,
    RDVert,
    LAngle,
    RAngle,
    LFloor,
    RFloor,
    LCeil,
    RCeil,
    /// `\left.` / `\right.`
    None,
}

impl Delim {
    /// LaTeX spelling (without `\left`/`\right`).
    pub fn latex(self) -> &'static str {
        match self {
            Delim::LParen => "(",
            Delim::RParen => ")",
            Delim::LBracket => "[",
            Delim::RBracket => "]",
            Delim::LBrace => "\\{",
            Delim::RBrace => "\\}",
            Delim::Vert => "|",
            Delim::DVert => "\\|",
            Delim::LVert => "\\lvert",
            Delim::RVert => "\\rvert",
            Delim::LDVert => "\\lVert",
            Delim::RDVert => "\\rVert",
            Delim::LAngle => "\\langle",
            Delim::RAngle => "\\rangle",
            Delim::LFloor => "\\lfloor",
            Delim::RFloor => "\\rfloor",
            Delim::LCeil => "\\lceil",
            Delim::RCeil => "\\rceil",
            Delim::None => ".",
        }
    }

    /// Unicode character (empty for [`Delim::None`]).
    pub fn unicode(self) -> &'static str {
        match self {
            Delim::LParen => "(",
            Delim::RParen => ")",
            Delim::LBracket => "[",
            Delim::RBracket => "]",
            Delim::LBrace => "{",
            Delim::RBrace => "}",
            Delim::Vert | Delim::LVert | Delim::RVert => "|",
            Delim::DVert | Delim::LDVert | Delim::RDVert => "‖",
            Delim::LAngle => "⟨",
            Delim::RAngle => "⟩",
            Delim::LFloor => "⌊",
            Delim::RFloor => "⌋",
            Delim::LCeil => "⌈",
            Delim::RCeil => "⌉",
            Delim::None => "",
        }
    }

    pub fn is_vert(self) -> bool {
        matches!(self, Delim::Vert | Delim::LVert | Delim::RVert)
    }

    pub fn is_square(self) -> bool {
        matches!(self, Delim::LBracket | Delim::RBracket)
    }
}

/// Accent kinds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccentKind {
    Vec,
    OverRightArrow,
    OverLeftArrow,
    OverLeftRightArrow,
    OverLine,
    UnderLine,
    Bar,
    Hat,
    WideHat,
    Tilde,
    WideTilde,
    Dot,
    DDot,
    Check,
    Breve,
    Acute,
    Grave,
    OverBrace,
    UnderBrace,
}

impl AccentKind {
    pub fn from_command(name: &str) -> Option<Self> {
        Some(match name {
            "vec" => AccentKind::Vec,
            "overrightarrow" => AccentKind::OverRightArrow,
            "overleftarrow" => AccentKind::OverLeftArrow,
            "overleftrightarrow" => AccentKind::OverLeftRightArrow,
            "overline" => AccentKind::OverLine,
            "underline" => AccentKind::UnderLine,
            "bar" => AccentKind::Bar,
            "hat" => AccentKind::Hat,
            "widehat" => AccentKind::WideHat,
            "tilde" => AccentKind::Tilde,
            "widetilde" => AccentKind::WideTilde,
            "dot" => AccentKind::Dot,
            "ddot" => AccentKind::DDot,
            "check" => AccentKind::Check,
            "breve" => AccentKind::Breve,
            "acute" => AccentKind::Acute,
            "grave" => AccentKind::Grave,
            "overbrace" => AccentKind::OverBrace,
            "underbrace" => AccentKind::UnderBrace,
            _ => return None,
        })
    }

    pub fn command(self) -> &'static str {
        match self {
            AccentKind::Vec => "vec",
            AccentKind::OverRightArrow => "overrightarrow",
            AccentKind::OverLeftArrow => "overleftarrow",
            AccentKind::OverLeftRightArrow => "overleftrightarrow",
            AccentKind::OverLine => "overline",
            AccentKind::UnderLine => "underline",
            AccentKind::Bar => "bar",
            AccentKind::Hat => "hat",
            AccentKind::WideHat => "widehat",
            AccentKind::Tilde => "tilde",
            AccentKind::WideTilde => "widetilde",
            AccentKind::Dot => "dot",
            AccentKind::DDot => "ddot",
            AccentKind::Check => "check",
            AccentKind::Breve => "breve",
            AccentKind::Acute => "acute",
            AccentKind::Grave => "grave",
            AccentKind::OverBrace => "overbrace",
            AccentKind::UnderBrace => "underbrace",
        }
    }
}

/// Math font styles (`\mathbb` …).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Font {
    Rm,
    It,
    Bold,
    BoldSymbol,
    Bb,
    Cal,
    Sf,
    Tt,
    Frak,
}

impl Font {
    pub fn from_command(name: &str) -> Option<Self> {
        Some(match name {
            "mathrm" => Font::Rm,
            "mathit" => Font::It,
            "mathbf" => Font::Bold,
            "boldsymbol" | "bm" => Font::BoldSymbol,
            "mathbb" | "Bbb" => Font::Bb,
            "mathcal" => Font::Cal,
            "mathsf" => Font::Sf,
            "mathtt" => Font::Tt,
            "mathfrak" => Font::Frak,
            _ => return None,
        })
    }

    pub fn command(self) -> &'static str {
        match self {
            Font::Rm => "mathrm",
            Font::It => "mathit",
            Font::Bold => "mathbf",
            Font::BoldSymbol => "boldsymbol",
            Font::Bb => "mathbb",
            Font::Cal => "mathcal",
            Font::Sf => "mathsf",
            Font::Tt => "mathtt",
            Font::Frak => "mathfrak",
        }
    }
}

/// `\text` variants.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextStyle {
    Normal,
    Bold,
    Italic,
}

impl TextStyle {
    pub fn command(self) -> &'static str {
        match self {
            TextStyle::Normal => "text",
            TextStyle::Bold => "textbf",
            TextStyle::Italic => "textit",
        }
    }
}

/// Node kinds.
#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    Number(NumberLit),
    /// A single letter variable (italic in math).
    Letter(char),
    /// A named symbol, stored as its canonical command name without backslash (`alpha`, `le`, `cdot`, `{`, `%`).
    Symbol(String),
    /// A literal ASCII operator / punctuation character, including unmatched delimiters.
    Op(char),
    Frac {
        num: Row,
        den: Row,
        style: FracStyle,
    },
    Binom {
        top: Row,
        bottom: Row,
        style: FracStyle,
    },
    Sqrt {
        index: Option<Row>,
        body: Row,
    },
    Scripts {
        base: Box<Node>,
        sub: Option<Row>,
        sup: Option<Row>,
    },
    /// An explicit `{…}` group.
    Group(Row),
    Fenced {
        open: Delim,
        close: Delim,
        body: Row,
        /// Written with `\left … \right`.
        sized: bool,
    },
    /// A function name (`\sin`, `\operatorname{tg}`).
    Func {
        name: String,
        operatorname: bool,
    },
    /// Large operators (`\sum`, `\int` …), command name without backslash.
    BigOp(String),
    Accent {
        kind: AccentKind,
        body: Row,
    },
    /// `\overset{over}{body}` / `\underset{under}{body}` / `\stackrel{over}{body}`.
    Overset {
        over: Row,
        body: Row,
        under: bool,
    },
    Text {
        style: TextStyle,
        content: String,
    },
    Style {
        font: Font,
        body: Row,
    },
    /// `\begin{name}{spec}…\end{name}`; rows of cells.
    Env {
        name: String,
        spec: Option<String>,
        rows: Vec<Vec<Row>>,
    },
    /// A spacing command, name without backslash (`,` `;` `quad` …) or `~`.
    Space(String),
    /// Presentation-only modifiers (`displaystyle`, `big` …), name without backslash.
    Modifier(String),
    /// Anything outside the supported subset, preserved verbatim.
    Unknown(String),
}

impl Kind {
    /// Transparent nodes are skipped when looking at neighbours (spacing and sizing hints).
    pub fn is_transparent(&self) -> bool {
        matches!(self, Kind::Space(_) | Kind::Modifier(_))
    }
}

/// Index of the previous non-transparent node before `i`.
pub fn prev_index(row: &[Node], i: usize) -> Option<usize> {
    (0..i).rev().find(|&j| !row[j].kind.is_transparent())
}

/// Index of the next non-transparent node after `i`.
pub fn next_index(row: &[Node], i: usize) -> Option<usize> {
    ((i + 1)..row.len()).find(|&j| !row[j].kind.is_transparent())
}

impl Kind {
    /// Whether this node behaves as an operand (something a fence can close after, a binary operator can follow).
    pub fn is_operand(&self) -> bool {
        match self {
            Kind::Number(_)
            | Kind::Letter(_)
            | Kind::Frac { .. }
            | Kind::Binom { .. }
            | Kind::Sqrt { .. }
            | Kind::Scripts { .. }
            | Kind::Group(_)
            | Kind::Fenced { .. }
            | Kind::Accent { .. }
            | Kind::Overset { .. }
            | Kind::Text { .. }
            | Kind::Style { .. }
            | Kind::Env { .. }
            | Kind::Unknown(_) => true,
            Kind::Op(c) => matches!(c, '!' | '\''),
            Kind::Symbol(name) => crate::symbols::class_of(name) == crate::symbols::Class::Ord,
            Kind::Func { .. } | Kind::BigOp(_) | Kind::Space(_) | Kind::Modifier(_) => false,
        }
    }
}
