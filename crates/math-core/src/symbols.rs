//! Symbol tables shared by the parser and the emitters.

/// Spacing/semantic class of a symbol.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    /// Ordinary atom (Greek letters, `\infty`, `\emptyset` …).
    Ord,
    /// Binary operator (`\cdot`, `\pm`, `\cup` …).
    Bin,
    /// Relation / arrow (`\le`, `\in`, `\Rightarrow` …).
    Rel,
    /// Punctuation (`\colon`).
    Punct,
    /// Delimiter token (`\{`, `\lvert` …) — only meaningful when unmatched.
    Delim,
}

/// `(canonical name, unicode, class)`.
pub const SYMBOLS: &[(&str, &str, Class)] = &[
    // Greek lowercase
    ("alpha", "α", Class::Ord),
    ("beta", "β", Class::Ord),
    ("gamma", "γ", Class::Ord),
    ("delta", "δ", Class::Ord),
    ("epsilon", "ϵ", Class::Ord),
    ("varepsilon", "ε", Class::Ord),
    ("zeta", "ζ", Class::Ord),
    ("eta", "η", Class::Ord),
    ("theta", "θ", Class::Ord),
    ("vartheta", "ϑ", Class::Ord),
    ("iota", "ι", Class::Ord),
    ("kappa", "κ", Class::Ord),
    ("lambda", "λ", Class::Ord),
    ("mu", "μ", Class::Ord),
    ("nu", "ν", Class::Ord),
    ("xi", "ξ", Class::Ord),
    ("omicron", "ο", Class::Ord),
    ("pi", "π", Class::Ord),
    ("varpi", "ϖ", Class::Ord),
    ("rho", "ρ", Class::Ord),
    ("varrho", "ϱ", Class::Ord),
    ("sigma", "σ", Class::Ord),
    ("varsigma", "ς", Class::Ord),
    ("tau", "τ", Class::Ord),
    ("upsilon", "υ", Class::Ord),
    ("phi", "ϕ", Class::Ord),
    ("varphi", "φ", Class::Ord),
    ("chi", "χ", Class::Ord),
    ("psi", "ψ", Class::Ord),
    ("omega", "ω", Class::Ord),
    // Greek uppercase
    ("Gamma", "Γ", Class::Ord),
    ("Delta", "Δ", Class::Ord),
    ("Theta", "Θ", Class::Ord),
    ("Lambda", "Λ", Class::Ord),
    ("Xi", "Ξ", Class::Ord),
    ("Pi", "Π", Class::Ord),
    ("Sigma", "Σ", Class::Ord),
    ("Upsilon", "Υ", Class::Ord),
    ("Phi", "Φ", Class::Ord),
    ("Psi", "Ψ", Class::Ord),
    ("Omega", "Ω", Class::Ord),
    // binary operators
    ("pm", "±", Class::Bin),
    ("mp", "∓", Class::Bin),
    ("cdot", "·", Class::Bin),
    ("times", "×", Class::Bin),
    ("div", "÷", Class::Bin),
    ("ast", "∗", Class::Bin),
    ("star", "⋆", Class::Bin),
    ("circ", "∘", Class::Bin),
    ("bullet", "∙", Class::Bin),
    ("cup", "∪", Class::Bin),
    ("cap", "∩", Class::Bin),
    ("setminus", "∖", Class::Bin),
    ("wedge", "∧", Class::Bin),
    ("vee", "∨", Class::Bin),
    ("land", "∧", Class::Bin),
    ("lor", "∨", Class::Bin),
    ("oplus", "⊕", Class::Bin),
    ("otimes", "⊗", Class::Bin),
    ("bmod", "mod", Class::Bin),
    // relations and arrows
    ("le", "≤", Class::Rel),
    ("ge", "≥", Class::Rel),
    ("leqslant", "⩽", Class::Rel),
    ("geqslant", "⩾", Class::Rel),
    ("neq", "≠", Class::Rel),
    ("approx", "≈", Class::Rel),
    ("equiv", "≡", Class::Rel),
    ("sim", "∼", Class::Rel),
    ("simeq", "≃", Class::Rel),
    ("cong", "≅", Class::Rel),
    ("propto", "∝", Class::Rel),
    ("in", "∈", Class::Rel),
    ("notin", "∉", Class::Rel),
    ("ni", "∋", Class::Rel),
    ("subset", "⊂", Class::Rel),
    ("subseteq", "⊆", Class::Rel),
    ("subsetneq", "⊊", Class::Rel),
    ("supset", "⊃", Class::Rel),
    ("supseteq", "⊇", Class::Rel),
    ("nsubseteq", "⊈", Class::Rel),
    ("not\\subset", "⊄", Class::Rel),
    ("to", "→", Class::Rel),
    ("rightarrow", "→", Class::Rel),
    ("leftarrow", "←", Class::Rel),
    ("leftrightarrow", "↔", Class::Rel),
    ("longrightarrow", "⟶", Class::Rel),
    ("Rightarrow", "⇒", Class::Rel),
    ("Leftarrow", "⇐", Class::Rel),
    ("Leftrightarrow", "⇔", Class::Rel),
    ("Longrightarrow", "⟹", Class::Rel),
    ("Longleftrightarrow", "⟺", Class::Rel),
    ("iff", "⟺", Class::Rel),
    ("implies", "⟹", Class::Rel),
    ("impliedby", "⟸", Class::Rel),
    ("mapsto", "↦", Class::Rel),
    ("perp", "⊥", Class::Rel),
    ("parallel", "∥", Class::Rel),
    ("nparallel", "∦", Class::Rel),
    ("mid", "∣", Class::Rel),
    ("nmid", "∤", Class::Rel),
    ("ll", "≪", Class::Rel),
    ("gg", "≫", Class::Rel),
    ("coloneqq", "≔", Class::Rel),
    // punctuation
    ("colon", ":", Class::Punct),
    // ordinary symbols
    ("infty", "∞", Class::Ord),
    ("emptyset", "∅", Class::Ord),
    ("varnothing", "∅", Class::Ord),
    ("angle", "∠", Class::Ord),
    ("measuredangle", "∡", Class::Ord),
    ("triangle", "△", Class::Ord),
    ("square", "□", Class::Ord),
    ("partial", "∂", Class::Ord),
    ("nabla", "∇", Class::Ord),
    ("forall", "∀", Class::Ord),
    ("exists", "∃", Class::Ord),
    ("nexists", "∄", Class::Ord),
    ("neg", "¬", Class::Ord),
    ("lnot", "¬", Class::Ord),
    ("ldots", "…", Class::Ord),
    ("dots", "…", Class::Ord),
    ("cdots", "⋯", Class::Ord),
    ("vdots", "⋮", Class::Ord),
    ("ddots", "⋱", Class::Ord),
    ("prime", "′", Class::Ord),
    ("ell", "ℓ", Class::Ord),
    ("hbar", "ℏ", Class::Ord),
    ("Re", "ℜ", Class::Ord),
    ("Im", "ℑ", Class::Ord),
    ("aleph", "ℵ", Class::Ord),
    ("top", "⊤", Class::Ord),
    ("bot", "⊥", Class::Ord),
    ("%", "%", Class::Ord),
    ("#", "#", Class::Ord),
    ("&", "&", Class::Ord),
    ("$", "$", Class::Ord),
    ("_", "_", Class::Ord),
    ("vert", "|", Class::Ord),
    ("backslash", "\\", Class::Ord),
    // delimiter tokens
    ("{", "{", Class::Delim),
    ("}", "}", Class::Delim),
    ("|", "‖", Class::Delim),
    ("lvert", "|", Class::Delim),
    ("rvert", "|", Class::Delim),
    ("lVert", "‖", Class::Delim),
    ("rVert", "‖", Class::Delim),
    ("langle", "⟨", Class::Delim),
    ("rangle", "⟩", Class::Delim),
    ("lfloor", "⌊", Class::Delim),
    ("rfloor", "⌋", Class::Delim),
    ("lceil", "⌈", Class::Delim),
    ("rceil", "⌉", Class::Delim),
];

/// Pure synonyms resolved by the parser (alias → canonical name).
pub const ALIASES: &[(&str, &str)] = &[
    ("leq", "le"),
    ("geq", "ge"),
    ("ne", "neq"),
    ("lbrace", "{"),
    ("rbrace", "}"),
    ("Vert", "|"),
    ("gets", "leftarrow"),
];

/// Built-in function names (`\sin` …) plus the common Hungarian input macros `\tg`, `\ctg`, `\arctg`, `\arcctg`.
pub const FUNCTIONS: &[&str] = &[
    "sin", "cos", "tan", "cot", "sec", "csc", "arcsin", "arccos", "arctan", "arccot", "sinh", "cosh", "tanh",
    "coth", "log", "ln", "lg", "exp", "lim", "liminf", "limsup", "max", "min", "sup", "inf", "det", "dim",
    "gcd", "deg", "arg", "ker", "hom", "Pr", "tg", "ctg", "arctg", "arcctg", "sgn",
];

/// Functions whose scripts are set as limits (below/above).
pub const LIMIT_FUNCTIONS: &[&str] = &[
    "lim", "liminf", "limsup", "max", "min", "sup", "inf", "det", "gcd", "Pr",
];

/// Large operators: `(name, unicode)`.
pub const BIG_OPS: &[(&str, &str)] = &[
    ("sum", "∑"),
    ("prod", "∏"),
    ("coprod", "∐"),
    ("int", "∫"),
    ("iint", "∬"),
    ("iiint", "∭"),
    ("oint", "∮"),
    ("bigcup", "⋃"),
    ("bigcap", "⋂"),
    ("bigoplus", "⨁"),
    ("bigotimes", "⨂"),
];

/// Spacing commands (name without backslash).
pub const SPACES: &[&str] = &[
    ",",
    ":",
    ">",
    ";",
    "!",
    " ",
    "quad",
    "qquad",
    "enspace",
    "thinspace",
    "medspace",
    "thickspace",
    "negthinspace",
    "space",
];

/// Presentation-only modifiers kept verbatim.
pub const MODIFIERS: &[&str] = &[
    "displaystyle",
    "textstyle",
    "scriptstyle",
    "big",
    "Big",
    "bigg",
    "Bigg",
    "bigl",
    "bigr",
    "Bigl",
    "Bigr",
    "biggl",
    "biggr",
    "Biggl",
    "Biggr",
    "not",
];

pub fn lookup(name: &str) -> Option<(&'static str, &'static str, Class)> {
    SYMBOLS
        .iter()
        .find(|(n, _, _)| *n == name)
        .map(|&(n, u, c)| (n, u, c))
}

pub fn class_of(name: &str) -> Class {
    lookup(name).map_or(Class::Ord, |(_, _, c)| c)
}

pub fn unicode_of(name: &str) -> Option<&'static str> {
    lookup(name).map(|(_, u, _)| u)
}

pub fn alias(name: &str) -> Option<&'static str> {
    ALIASES.iter().find(|(a, _)| *a == name).map(|&(_, c)| c)
}

pub fn is_function(name: &str) -> bool {
    FUNCTIONS.contains(&name)
}

pub fn is_limit_function(name: &str) -> bool {
    LIMIT_FUNCTIONS.contains(&name)
}

pub fn big_op_unicode(name: &str) -> Option<&'static str> {
    BIG_OPS.iter().find(|(n, _)| *n == name).map(|&(_, u)| u)
}

pub fn is_greek(name: &str) -> bool {
    SYMBOLS.iter().take(41).any(|(n, _, _)| *n == name)
}

/// What a single Unicode character from OCR / AI output maps to.
pub enum UnicodeMap {
    Op(char),
    Symbol(&'static str),
    Letter(char),
    /// `ℝ` → `\mathbb{R}`
    SetName(char),
    BigOp(&'static str),
    /// `√` (index 2), `∛`, `∜`
    Root(u8),
    Degree,
    /// superscript characters, mapped to ASCII
    Sup(char),
    Sub(char),
    Prime(u8),
    Space,
}

pub fn map_unicode(c: char) -> Option<UnicodeMap> {
    use UnicodeMap as U;
    Some(match c {
        '−' | '–' | '‒' => U::Op('-'),
        '∗' => U::Op('*'),
        '∶' => U::Op(':'),
        '·' | '⋅' | '∙' => U::Symbol("cdot"),
        '×' => U::Symbol("times"),
        '÷' => U::Symbol("div"),
        '≤' | '≦' => U::Symbol("le"),
        '≥' | '≧' => U::Symbol("ge"),
        '⩽' => U::Symbol("leqslant"),
        '⩾' => U::Symbol("geqslant"),
        '≠' => U::Symbol("neq"),
        '±' => U::Symbol("pm"),
        '∓' => U::Symbol("mp"),
        '≈' => U::Symbol("approx"),
        '≡' => U::Symbol("equiv"),
        '∼' => U::Symbol("sim"),
        '≅' => U::Symbol("cong"),
        '∝' => U::Symbol("propto"),
        '∈' => U::Symbol("in"),
        '∉' => U::Symbol("notin"),
        '∋' => U::Symbol("ni"),
        '⊂' => U::Symbol("subset"),
        '⊆' => U::Symbol("subseteq"),
        '⊊' => U::Symbol("subsetneq"),
        '⊃' => U::Symbol("supset"),
        '⊇' => U::Symbol("supseteq"),
        '⊈' => U::Symbol("nsubseteq"),
        '∪' => U::Symbol("cup"),
        '∩' => U::Symbol("cap"),
        '∖' => U::Symbol("setminus"),
        '∅' | '⌀' => U::Symbol("emptyset"),
        '∞' => U::Symbol("infty"),
        '∠' => U::Symbol("angle"),
        '∡' => U::Symbol("measuredangle"),
        '△' | '∆' => U::Symbol("triangle"),
        '⊥' => U::Symbol("perp"),
        '∥' => U::Symbol("parallel"),
        '→' => U::Symbol("to"),
        '←' => U::Symbol("leftarrow"),
        '↔' => U::Symbol("leftrightarrow"),
        '⇒' => U::Symbol("Rightarrow"),
        '⇐' => U::Symbol("Leftarrow"),
        '⇔' => U::Symbol("Leftrightarrow"),
        '⟹' => U::Symbol("implies"),
        '⟺' => U::Symbol("iff"),
        '↦' => U::Symbol("mapsto"),
        '∂' => U::Symbol("partial"),
        '∇' => U::Symbol("nabla"),
        '∀' => U::Symbol("forall"),
        '∃' => U::Symbol("exists"),
        '¬' => U::Symbol("neg"),
        '∧' => U::Symbol("wedge"),
        '∨' => U::Symbol("vee"),
        '…' => U::Symbol("ldots"),
        '⋯' => U::Symbol("cdots"),
        'ℓ' => U::Symbol("ell"),
        '∘' => U::Symbol("circ"),
        '∣' => U::Symbol("mid"),
        '⟨' => U::Symbol("langle"),
        '⟩' => U::Symbol("rangle"),
        '⌊' => U::Symbol("lfloor"),
        '⌋' => U::Symbol("rfloor"),
        '⌈' => U::Symbol("lceil"),
        '⌉' => U::Symbol("rceil"),
        '‖' => U::Symbol("|"),
        'α' => U::Symbol("alpha"),
        'β' => U::Symbol("beta"),
        'γ' => U::Symbol("gamma"),
        'δ' => U::Symbol("delta"),
        'ϵ' => U::Symbol("epsilon"),
        'ε' => U::Symbol("varepsilon"),
        'ζ' => U::Symbol("zeta"),
        'η' => U::Symbol("eta"),
        'θ' => U::Symbol("theta"),
        'ϑ' => U::Symbol("vartheta"),
        'ι' => U::Symbol("iota"),
        'κ' => U::Symbol("kappa"),
        'λ' => U::Symbol("lambda"),
        'μ' | 'µ' => U::Symbol("mu"),
        'ν' => U::Symbol("nu"),
        'ξ' => U::Symbol("xi"),
        'ο' => U::Letter('o'),
        'π' => U::Symbol("pi"),
        'ϖ' => U::Symbol("varpi"),
        'ρ' => U::Symbol("rho"),
        'ϱ' => U::Symbol("varrho"),
        'σ' => U::Symbol("sigma"),
        'ς' => U::Symbol("varsigma"),
        'τ' => U::Symbol("tau"),
        'υ' => U::Symbol("upsilon"),
        'ϕ' => U::Symbol("phi"),
        'φ' => U::Symbol("varphi"),
        'χ' => U::Symbol("chi"),
        'ψ' => U::Symbol("psi"),
        'ω' => U::Symbol("omega"),
        'Γ' => U::Symbol("Gamma"),
        'Δ' => U::Symbol("Delta"),
        'Θ' => U::Symbol("Theta"),
        'Λ' => U::Symbol("Lambda"),
        'Ξ' => U::Symbol("Xi"),
        'Π' => U::Symbol("Pi"),
        'Σ' => U::Symbol("Sigma"),
        'Υ' => U::Symbol("Upsilon"),
        'Φ' => U::Symbol("Phi"),
        'Ψ' => U::Symbol("Psi"),
        'Ω' => U::Symbol("Omega"),
        'Α' => U::Letter('A'),
        'Β' => U::Letter('B'),
        'Ε' => U::Letter('E'),
        'Ζ' => U::Letter('Z'),
        'Η' => U::Letter('H'),
        'Ι' => U::Letter('I'),
        'Κ' => U::Letter('K'),
        'Μ' => U::Letter('M'),
        'Ν' => U::Letter('N'),
        'Ο' => U::Letter('O'),
        'Ρ' => U::Letter('P'),
        'Τ' => U::Letter('T'),
        'Χ' => U::Letter('X'),
        'ℕ' => U::SetName('N'),
        'ℤ' => U::SetName('Z'),
        'ℚ' => U::SetName('Q'),
        'ℝ' => U::SetName('R'),
        'ℂ' => U::SetName('C'),
        '∑' => U::BigOp("sum"),
        '∏' => U::BigOp("prod"),
        '∫' => U::BigOp("int"),
        '∬' => U::BigOp("iint"),
        '∮' => U::BigOp("oint"),
        '√' => U::Root(2),
        '∛' => U::Root(3),
        '∜' => U::Root(4),
        '°' | 'º' => U::Degree,
        '⁰' => U::Sup('0'),
        '¹' => U::Sup('1'),
        '²' => U::Sup('2'),
        '³' => U::Sup('3'),
        '⁴' => U::Sup('4'),
        '⁵' => U::Sup('5'),
        '⁶' => U::Sup('6'),
        '⁷' => U::Sup('7'),
        '⁸' => U::Sup('8'),
        '⁹' => U::Sup('9'),
        '⁺' => U::Sup('+'),
        '⁻' => U::Sup('-'),
        'ⁿ' => U::Sup('n'),
        '₀' => U::Sub('0'),
        '₁' => U::Sub('1'),
        '₂' => U::Sub('2'),
        '₃' => U::Sub('3'),
        '₄' => U::Sub('4'),
        '₅' => U::Sub('5'),
        '₆' => U::Sub('6'),
        '₇' => U::Sub('7'),
        '₈' => U::Sub('8'),
        '₉' => U::Sub('9'),
        '′' => U::Prime(1),
        '″' => U::Prime(2),
        '\u{00A0}' | '\u{2009}' | '\u{202F}' | '\u{2002}' | '\u{2003}' => U::Space,
        _ => return None,
    })
}
