//! Never-failing parser for the supported LaTeX subset (plus Unicode math from OCR / AI output) → [`Row`].
//!
//! Parsing is a character-level recursive descent. Each row is first collected as a flat list of items, then bare
//! delimiters are paired into [`Kind::Fenced`] nodes (including Hungarian open intervals `]a; b[`), and finally
//! scripts and Unicode radicals are attached. Nothing is ever dropped: unknown commands become
//! [`Kind::Unknown`] and produce [`WarningCode::UnknownCommand`].

use crate::ast::{AccentKind, DecSep, Delim, Font, FracStyle, Kind, Node, NumberLit, Row, Span, TextStyle};
use crate::notation::{NotationWarning, WarningCode};
use crate::symbols::{self, UnicodeMap};

const MAX_DEPTH: usize = 128;

/// Parses a formula. Never panics, never fails.
pub fn parse(src: &str) -> (Row, Vec<NotationWarning>) {
    let mut p = Parser::new(src, 0);
    let (row, _) = p.parse_row(Ctx::default());
    (row, p.warnings)
}

#[derive(Debug, Clone, Copy, Default)]
struct Ctx {
    brace: bool,
    bracket: bool,
    env: bool,
    right: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stop {
    Eof,
    Brace,
    Bracket,
    Amp,
    RowSep,
    End,
    Right,
}

enum Item {
    Node(Node),
    Sup(Row, Span),
    Sub(Row, Span),
    Degree(Span),
    Root(u8, Span),
}

struct Parser<'a> {
    src: &'a str,
    pos: usize,
    /// Added to every span (used for sub-parsers of Unicode superscripts).
    offset: usize,
    depth: usize,
    warnings: Vec<NotationWarning>,
}

impl<'a> Parser<'a> {
    fn new(src: &'a str, offset: usize) -> Self {
        Self {
            src,
            pos: 0,
            offset,
            depth: 0,
            warnings: Vec::new(),
        }
    }

    fn rest(&self) -> &'a str {
        self.src.get(self.pos..).unwrap_or("")
    }

    fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }

    fn peek2(&self) -> Option<char> {
        let mut it = self.rest().chars();
        it.next();
        it.next()
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.pos += c.len_utf8();
        Some(c)
    }

    fn span(&self, start: usize) -> Span {
        (start + self.offset, self.pos + self.offset)
    }

    fn warn(&mut self, code: WarningCode, span: Span) {
        self.warnings.push(NotationWarning::new(code, span));
    }

    fn skip_ws(&mut self) {
        while let Some(c) = self.peek() {
            if c.is_whitespace() || matches!(symbols::map_unicode(c), Some(UnicodeMap::Space)) {
                self.bump();
            } else {
                break;
            }
        }
    }

    /// `\name` where name is letters, at the cursor (without consuming).
    fn peek_command(&self) -> Option<&'a str> {
        let rest = self.rest();
        let body = rest.strip_prefix('\\')?;
        let len = body.chars().take_while(|c| c.is_ascii_alphabetic()).count();
        if len == 0 {
            let c = body.chars().next()?;
            return body.get(..c.len_utf8());
        }
        body.get(..len)
    }

    fn parse_row(&mut self, ctx: Ctx) -> (Row, Stop) {
        let mut items = Vec::new();
        let stop = loop {
            self.skip_ws();
            let Some(c) = self.peek() else { break Stop::Eof };
            if self.depth > MAX_DEPTH {
                let start = self.pos;
                let raw = self.rest().to_string();
                self.pos = self.src.len();
                let sp = self.span(start);
                self.warn(WarningCode::Malformed, sp);
                items.push(Item::Node(Node::new(Kind::Unknown(raw), sp)));
                break Stop::Eof;
            }
            match c {
                '}' if ctx.brace => break Stop::Brace,
                ']' if ctx.bracket => break Stop::Bracket,
                '&' if ctx.env => {
                    self.bump();
                    break Stop::Amp;
                }
                '\\' => match self.peek_command() {
                    Some("\\") if ctx.env => {
                        self.pos += 2;
                        break Stop::RowSep;
                    }
                    Some("end") if ctx.env => {
                        self.pos += 4;
                        break Stop::End;
                    }
                    Some("right") if ctx.right => {
                        self.pos += 6;
                        break Stop::Right;
                    }
                    _ => self.parse_command(&mut items),
                },
                _ => self.parse_item(&mut items),
            }
        };
        (finish_row(items), stop)
    }

    fn parse_item(&mut self, items: &mut Vec<Item>) {
        let start = self.pos;
        let Some(c) = self.peek() else { return };
        match c {
            '{' => {
                self.bump();
                let row = self.parse_group_body();
                items.push(Item::Node(Node::new(Kind::Group(row), self.span(start))));
            }
            '}' | '&' => {
                self.bump();
                let sp = self.span(start);
                self.warn(WarningCode::Malformed, sp);
                items.push(Item::Node(Node::new(Kind::Unknown(c.to_string()), sp)));
            }
            '^' | '_' => {
                self.bump();
                let row = self.parse_arg();
                let sp = self.span(start);
                items.push(if c == '^' {
                    Item::Sup(row, sp)
                } else {
                    Item::Sub(row, sp)
                });
            }
            '\\' => self.parse_command(items),
            '0'..='9' => {
                let n = self.parse_number();
                items.push(Item::Node(n));
            }
            '.' if self.peek2().is_some_and(|d| d.is_ascii_digit()) => {
                let n = self.parse_number();
                items.push(Item::Node(n));
            }
            '~' => {
                self.bump();
                items.push(Item::Node(Node::new(Kind::Space("~".into()), self.span(start))));
            }
            '%' => {
                self.bump();
                items.push(Item::Node(Node::new(Kind::Symbol("%".into()), self.span(start))));
            }
            _ => {
                self.bump();
                let sp = self.span(start);
                if let Some(m) = symbols::map_unicode(c) {
                    self.push_unicode(items, m, sp);
                } else if c.is_alphabetic() {
                    items.push(Item::Node(Node::new(Kind::Letter(c), sp)));
                } else if c.is_ascii_punctuation() {
                    items.push(Item::Node(Node::new(Kind::Op(c), sp)));
                } else {
                    self.warn(WarningCode::UnknownCommand, sp);
                    items.push(Item::Node(Node::new(Kind::Unknown(c.to_string()), sp)));
                }
            }
        }
    }

    fn push_unicode(&mut self, items: &mut Vec<Item>, m: UnicodeMap, sp: Span) {
        let node = |k: Kind| Item::Node(Node::new(k, sp));
        match m {
            UnicodeMap::Op(c) => items.push(node(Kind::Op(c))),
            UnicodeMap::Symbol(s) => items.push(node(Kind::Symbol(s.into()))),
            UnicodeMap::Letter(c) => items.push(node(Kind::Letter(c))),
            UnicodeMap::SetName(c) => items.push(node(Kind::Style {
                font: Font::Bb,
                body: vec![Node::new(Kind::Letter(c), sp)],
            })),
            UnicodeMap::BigOp(s) => items.push(node(Kind::BigOp(s.into()))),
            UnicodeMap::Root(n) => items.push(Item::Root(n, sp)),
            UnicodeMap::Degree => items.push(Item::Degree(sp)),
            UnicodeMap::Prime(n) => {
                for _ in 0..n {
                    items.push(node(Kind::Op('\'')));
                }
            }
            UnicodeMap::Space => {}
            UnicodeMap::Sup(first) | UnicodeMap::Sub(first) => {
                let is_sup = matches!(m, UnicodeMap::Sup(_));
                let mut ascii = String::from(first);
                let mut end = sp.1 - self.offset;
                while let Some(c) = self.peek() {
                    match (symbols::map_unicode(c), is_sup) {
                        (Some(UnicodeMap::Sup(a)), true) | (Some(UnicodeMap::Sub(a)), false) => {
                            ascii.push(a);
                            self.bump();
                            end = self.pos;
                        }
                        _ => break,
                    }
                }
                let mut sub = Parser::new(&ascii, sp.0);
                let (row, _) = sub.parse_row(Ctx::default());
                let full = (sp.0, end + self.offset);
                items.push(if is_sup {
                    Item::Sup(row, full)
                } else {
                    Item::Sub(row, full)
                });
            }
        }
    }

    /// After `{` has been consumed: parse until the matching `}` and consume it.
    fn parse_group_body(&mut self) -> Row {
        let start = self.pos;
        self.depth += 1;
        let (row, stop) = self.parse_row(Ctx {
            brace: true,
            ..Ctx::default()
        });
        self.depth -= 1;
        if stop == Stop::Brace {
            self.bump();
        } else {
            let sp = self.span(start.saturating_sub(1));
            self.warn(WarningCode::Malformed, sp);
        }
        row
    }

    /// A macro argument / script argument: `{…}`, one command, or one character.
    fn parse_arg(&mut self) -> Row {
        self.skip_ws();
        let Some(c) = self.peek() else { return Vec::new() };
        let start = self.pos;
        match c {
            '{' => {
                self.bump();
                self.parse_group_body()
            }
            '}' | '&' | '^' | '_' | ']' => Vec::new(),
            '\\' => {
                if matches!(self.peek_command(), Some("end" | "right" | "\\")) {
                    return Vec::new();
                }
                let mut items = Vec::new();
                self.parse_command(&mut items);
                finish_row(items)
            }
            '0'..='9' => {
                self.bump();
                vec![Node::new(
                    Kind::Number(NumberLit {
                        int: c.to_string(),
                        frac: None,
                        sep: DecSep::Period,
                    }),
                    self.span(start),
                )]
            }
            _ => {
                let mut items = Vec::new();
                self.parse_item(&mut items);
                finish_row(items)
            }
        }
    }

    /// Raw contents of a `{…}` argument (balanced), or a single token.
    fn read_raw_arg(&mut self) -> String {
        self.skip_ws();
        match self.peek() {
            Some('{') => {
                self.bump();
                let start = self.pos;
                let mut depth = 0usize;
                while let Some(c) = self.peek() {
                    match c {
                        '\\' => {
                            self.bump();
                            self.bump();
                            continue;
                        }
                        '{' => depth += 1,
                        '}' => {
                            if depth == 0 {
                                let raw = self.src.get(start..self.pos).unwrap_or("").to_string();
                                self.bump();
                                return raw;
                            }
                            depth -= 1;
                        }
                        _ => {}
                    }
                    self.bump();
                }
                let sp = self.span(start);
                self.warn(WarningCode::Malformed, sp);
                self.src.get(start..).unwrap_or("").to_string()
            }
            Some('}') | None => String::new(),
            Some(c) => {
                self.bump();
                c.to_string()
            }
        }
    }

    fn parse_number(&mut self) -> Node {
        let start = self.pos;
        let rest = self.rest();
        if rest.starts_with('.') {
            self.bump();
            let frac = self.take_digits();
            return Node::new(
                Kind::Number(NumberLit {
                    int: "0".into(),
                    frac: Some(frac),
                    sep: DecSep::Period,
                }),
                self.span(start),
            );
        }
        let int = self.take_digits();
        let mut lit = NumberLit {
            int,
            frac: None,
            sep: DecSep::Period,
        };
        let digit_follows = |s: &str| s.chars().next().is_some_and(|c| c.is_ascii_digit());
        let rest = self.rest();
        if let Some(after) = rest.strip_prefix(',').filter(|a| digit_follows(a)) {
            // `3,5` written tightly is a decimal unless it is part of a tight list `1,2,3`.
            let before = self.src.get(..start).unwrap_or("");
            let preceded_by_list = before.ends_with(',')
                && before[..before.len() - 1]
                    .chars()
                    .next_back()
                    .is_some_and(|c| c.is_ascii_digit());
            let frac_len = after.chars().take_while(|c| c.is_ascii_digit()).count();
            let tail = &after[frac_len..];
            let followed_by_list = tail.strip_prefix(',').is_some_and(digit_follows);
            if !preceded_by_list && !followed_by_list {
                self.bump();
                lit.frac = Some(self.take_digits());
                lit.sep = DecSep::TightComma;
            }
        } else if rest.strip_prefix('.').is_some_and(digit_follows) {
            self.bump();
            lit.frac = Some(self.take_digits());
            lit.sep = DecSep::Period;
        } else if let Some((len, sep)) = brace_decimal(rest) {
            self.pos += len;
            self.skip_ws();
            lit.frac = Some(self.take_digits());
            lit.sep = sep;
        }
        Node::new(Kind::Number(lit), self.span(start))
    }

    fn take_digits(&mut self) -> String {
        let rest = self.rest();
        let len = rest.chars().take_while(|c| c.is_ascii_digit()).count();
        self.pos += len;
        rest[..len].to_string()
    }

    fn parse_delim(&mut self) -> Delim {
        self.skip_ws();
        let start = self.pos;
        let Some(c) = self.peek() else { return Delim::None };
        let d = match c {
            '(' => Some(Delim::LParen),
            ')' => Some(Delim::RParen),
            '[' => Some(Delim::LBracket),
            ']' => Some(Delim::RBracket),
            '|' => Some(Delim::Vert),
            '.' => Some(Delim::None),
            '⟨' => Some(Delim::LAngle),
            '⟩' => Some(Delim::RAngle),
            _ => None,
        };
        if let Some(d) = d {
            self.bump();
            return d;
        }
        if c == '\\' {
            let name = self.peek_command().unwrap_or("");
            let d = match name {
                "{" | "lbrace" => Some(Delim::LBrace),
                "}" | "rbrace" => Some(Delim::RBrace),
                "|" | "Vert" => Some(Delim::DVert),
                "vert" => Some(Delim::Vert),
                "lbrack" => Some(Delim::LBracket),
                "rbrack" => Some(Delim::RBracket),
                "lvert" => Some(Delim::LVert),
                "rvert" => Some(Delim::RVert),
                "lVert" => Some(Delim::LDVert),
                "rVert" => Some(Delim::RDVert),
                "langle" => Some(Delim::LAngle),
                "rangle" => Some(Delim::RAngle),
                "lfloor" => Some(Delim::LFloor),
                "rfloor" => Some(Delim::RFloor),
                "lceil" => Some(Delim::LCeil),
                "rceil" => Some(Delim::RCeil),
                _ => None,
            };
            if let Some(d) = d {
                self.pos += 1 + name.len();
                return d;
            }
        }
        let sp = self.span(start);
        self.warn(WarningCode::Malformed, sp);
        Delim::None
    }

    fn parse_command(&mut self, items: &mut Vec<Item>) {
        if self.depth > MAX_DEPTH {
            let start = self.pos;
            let raw = self.rest().to_string();
            self.pos = self.src.len();
            let sp = self.span(start);
            self.warn(WarningCode::Malformed, sp);
            items.push(Item::Node(Node::new(Kind::Unknown(raw), sp)));
            return;
        }
        self.depth += 1;
        self.parse_command_inner(items);
        self.depth -= 1;
    }

    fn parse_command_inner(&mut self, items: &mut Vec<Item>) {
        let start = self.pos;
        self.bump(); // backslash
        let Some(c) = self.peek() else {
            let sp = self.span(start);
            // A dangling backslash is not a command; keeping it would escape the next emitted token
            // (e.g. a closing brace) and break idempotence, so it is dropped with a warning.
            self.warn(WarningCode::Malformed, sp);
            return;
        };
        let name: String = if c.is_ascii_alphabetic() {
            let len = self
                .rest()
                .chars()
                .take_while(|c| c.is_ascii_alphabetic())
                .count();
            let n = self.rest()[..len].to_string();
            self.pos += len;
            n
        } else {
            self.bump();
            c.to_string()
        };
        let push = |items: &mut Vec<Item>, k: Kind, sp: Span| items.push(Item::Node(Node::new(k, sp)));
        let n = name.as_str();
        match n {
            "frac" | "dfrac" | "tfrac" | "cfrac" => {
                let num = self.parse_arg();
                let den = self.parse_arg();
                let style = frac_style(n);
                push(items, Kind::Frac { num, den, style }, self.span(start));
            }
            "binom" | "dbinom" | "tbinom" => {
                let top = self.parse_arg();
                let bottom = self.parse_arg();
                let style = frac_style(n);
                push(items, Kind::Binom { top, bottom, style }, self.span(start));
            }
            "sqrt" => {
                self.skip_ws();
                let index = if self.peek() == Some('[') {
                    self.bump();
                    self.depth += 1;
                    let (row, stop) = self.parse_row(Ctx {
                        bracket: true,
                        ..Ctx::default()
                    });
                    self.depth -= 1;
                    if stop == Stop::Bracket {
                        self.bump();
                    } else {
                        let sp = self.span(start);
                        self.warn(WarningCode::Malformed, sp);
                    }
                    Some(row)
                } else {
                    None
                };
                let body = self.parse_arg();
                push(items, Kind::Sqrt { index, body }, self.span(start));
            }
            "left" => {
                let open = self.parse_delim();
                self.depth += 1;
                let (body, stop) = self.parse_row(Ctx {
                    right: true,
                    ..Ctx::default()
                });
                self.depth -= 1;
                let close = if stop == Stop::Right {
                    self.parse_delim()
                } else {
                    let sp = self.span(start);
                    self.warn(WarningCode::Malformed, sp);
                    Delim::None
                };
                push(
                    items,
                    Kind::Fenced {
                        open,
                        close,
                        body,
                        sized: true,
                    },
                    self.span(start),
                );
            }
            "begin" => {
                let env = self.read_raw_arg();
                let spec = if env == "array" {
                    Some(self.read_raw_arg())
                } else {
                    None
                };
                let rows = self.parse_env_rows(start);
                push(
                    items,
                    Kind::Env {
                        name: env,
                        spec,
                        rows,
                    },
                    self.span(start),
                );
            }
            "operatorname" => {
                if self.peek() == Some('*') {
                    self.bump();
                }
                let raw = self.read_raw_arg();
                let name: String = raw.chars().filter(|c| !c.is_whitespace()).collect();
                push(
                    items,
                    Kind::Func {
                        name,
                        operatorname: true,
                    },
                    self.span(start),
                );
            }
            "text" | "textrm" | "mbox" | "textnormal" | "textup" | "hbox" | "textbf" | "textit" | "emph" => {
                let style = match n {
                    "textbf" => TextStyle::Bold,
                    "textit" | "emph" => TextStyle::Italic,
                    _ => TextStyle::Normal,
                };
                let content = self.read_raw_arg();
                push(items, Kind::Text { style, content }, self.span(start));
            }
            "overset" | "stackrel" | "underset" => {
                let over = self.parse_arg();
                let body = self.parse_arg();
                push(
                    items,
                    Kind::Overset {
                        over,
                        body,
                        under: n == "underset",
                    },
                    self.span(start),
                );
            }
            "not" => {
                self.skip_ws();
                let k = if self.peek() == Some('=') {
                    self.bump();
                    Kind::Symbol("neq".into())
                } else if self.peek_command() == Some("in") {
                    self.pos += 3;
                    Kind::Symbol("notin".into())
                } else if self.peek_command() == Some("subset") {
                    self.pos += 7;
                    Kind::Symbol("not\\subset".into())
                } else {
                    Kind::Modifier("not".into())
                };
                push(items, k, self.span(start));
            }
            "limits" | "nolimits" => {}
            "degree" | "textdegree" => items.push(Item::Degree(self.span(start))),
            "R" | "N" | "Z" | "Q" | "C" => {
                let sp = self.span(start);
                let letter = n.chars().next().unwrap_or('R');
                push(
                    items,
                    Kind::Style {
                        font: Font::Bb,
                        body: vec![Node::new(Kind::Letter(letter), sp)],
                    },
                    sp,
                );
            }
            "gt" => push(items, Kind::Op('>'), self.span(start)),
            "lbrack" => push(items, Kind::Op('['), self.span(start)),
            "rbrack" => push(items, Kind::Op(']'), self.span(start)),
            "lt" => push(items, Kind::Op('<'), self.span(start)),
            "hspace" | "vspace" => {
                let raw = self.read_raw_arg();
                push(items, Kind::Space(format!("{n}{{{raw}}}")), self.span(start));
            }
            _ => {
                let sp_now = self.span(start);
                if let Some(kind) = AccentKind::from_command(n) {
                    let body = self.parse_arg();
                    push(items, Kind::Accent { kind, body }, self.span(start));
                } else if let Some(font) = Font::from_command(n) {
                    let body = self.parse_arg();
                    push(items, Kind::Style { font, body }, self.span(start));
                } else if symbols::is_function(n) {
                    push(
                        items,
                        Kind::Func {
                            name: name.clone(),
                            operatorname: false,
                        },
                        sp_now,
                    );
                } else if symbols::big_op_unicode(n).is_some() {
                    push(items, Kind::BigOp(name.clone()), sp_now);
                } else if symbols::SPACES.contains(&n) {
                    push(items, Kind::Space(name.clone()), sp_now);
                } else if symbols::MODIFIERS.contains(&n) {
                    push(items, Kind::Modifier(name.clone()), sp_now);
                } else if let Some(canon) = symbols::alias(n) {
                    push(items, Kind::Symbol(canon.into()), sp_now);
                } else if symbols::lookup(n).is_some() {
                    push(items, Kind::Symbol(name.clone()), sp_now);
                } else {
                    let code = if matches!(n, "\\" | "end" | "right") {
                        WarningCode::Malformed
                    } else {
                        WarningCode::UnknownCommand
                    };
                    self.warn(code, sp_now);
                    push(items, Kind::Unknown(format!("\\{n}")), sp_now);
                }
            }
        }
    }

    fn parse_env_rows(&mut self, start: usize) -> Vec<Vec<Row>> {
        let mut rows: Vec<Vec<Row>> = Vec::new();
        let mut cur: Vec<Row> = Vec::new();
        self.depth += 1;
        loop {
            let (cell, stop) = self.parse_row(Ctx {
                env: true,
                ..Ctx::default()
            });
            cur.push(cell);
            match stop {
                Stop::Amp => {}
                Stop::RowSep => {
                    rows.push(std::mem::take(&mut cur));
                    // optional vertical spacing `\\[2pt]`
                    let save = self.pos;
                    self.skip_ws();
                    if self.peek() == Some('[') {
                        if let Some(close) = self.rest().find(']') {
                            let inner = &self.rest()[1..close];
                            if inner
                                .chars()
                                .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
                            {
                                self.pos += close + 1;
                            } else {
                                self.pos = save;
                            }
                        }
                    } else {
                        self.pos = save;
                    }
                }
                Stop::End => {
                    let _ = self.read_raw_arg();
                    break;
                }
                _ => {
                    let sp = self.span(start);
                    self.warn(WarningCode::Malformed, sp);
                    break;
                }
            }
        }
        self.depth -= 1;
        let trailing_empty = cur.len() == 1 && cur[0].is_empty();
        if !(trailing_empty && !rows.is_empty()) {
            rows.push(cur);
        }
        rows
    }
}

fn frac_style(name: &str) -> FracStyle {
    match name.as_bytes().first() {
        Some(b'd') => FracStyle::Display,
        Some(b't') => FracStyle::Text,
        _ => FracStyle::Normal,
    }
}

/// Recognizes `{,}` / `{ , }` / `{.}` (whitespace tolerant) followed by a digit. Returns the length up to the digit.
fn brace_decimal(rest: &str) -> Option<(usize, DecSep)> {
    let mut chars = rest.char_indices().peekable();
    let skip = |chars: &mut std::iter::Peekable<std::str::CharIndices>| {
        while chars.peek().is_some_and(|(_, c)| c.is_whitespace()) {
            chars.next();
        }
    };
    skip(&mut chars);
    if chars.next()?.1 != '{' {
        return None;
    }
    skip(&mut chars);
    let sep = match chars.next()?.1 {
        ',' => DecSep::BraceComma,
        '.' => DecSep::Period,
        _ => return None,
    };
    skip(&mut chars);
    let (i, c) = chars.next()?;
    if c != '}' {
        return None;
    }
    let after = i + 1;
    let tail = rest.get(after..)?;
    let ws = tail.len() - tail.trim_start().len();
    if tail.trim_start().starts_with(|c: char| c.is_ascii_digit()) {
        Some((after + ws, sep))
    } else {
        None
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Row finishing: fence matching and script attachment
// ---------------------------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Sk {
    Paren,
    Bracket,
    RevBracket,
    Brace,
    Bar,
    DBar,
    Ex(Delim),
}

enum DTok {
    OpenParen,
    CloseParen,
    LBr,
    RBr,
    Bar,
    DBar,
    OpenBrace,
    CloseBrace,
    OpenEx(Delim),
    CloseEx(Delim, Delim),
}

fn dtok(item: &Item) -> Option<DTok> {
    let Item::Node(n) = item else { return None };
    match &n.kind {
        Kind::Op('(') => Some(DTok::OpenParen),
        Kind::Op(')') => Some(DTok::CloseParen),
        Kind::Op('[') => Some(DTok::LBr),
        Kind::Op(']') => Some(DTok::RBr),
        Kind::Op('|') => Some(DTok::Bar),
        Kind::Symbol(s) => match s.as_str() {
            "|" => Some(DTok::DBar),
            "{" => Some(DTok::OpenBrace),
            "}" => Some(DTok::CloseBrace),
            "lvert" => Some(DTok::OpenEx(Delim::LVert)),
            "rvert" => Some(DTok::CloseEx(Delim::LVert, Delim::RVert)),
            "lVert" => Some(DTok::OpenEx(Delim::LDVert)),
            "rVert" => Some(DTok::CloseEx(Delim::LDVert, Delim::RDVert)),
            "langle" => Some(DTok::OpenEx(Delim::LAngle)),
            "rangle" => Some(DTok::CloseEx(Delim::LAngle, Delim::RAngle)),
            "lfloor" => Some(DTok::OpenEx(Delim::LFloor)),
            "rfloor" => Some(DTok::CloseEx(Delim::LFloor, Delim::RFloor)),
            "lceil" => Some(DTok::OpenEx(Delim::LCeil)),
            "rceil" => Some(DTok::CloseEx(Delim::LCeil, Delim::RCeil)),
            _ => None,
        },
        _ => None,
    }
}

fn item_is_operand(item: &Item) -> bool {
    match item {
        Item::Node(n) => n.kind.is_operand(),
        Item::Sup(..) | Item::Sub(..) | Item::Degree(_) | Item::Root(..) => true,
    }
}

fn item_transparent(item: &Item) -> bool {
    matches!(item, Item::Node(n) if n.kind.is_transparent())
}

fn prev_operand(out: &[Item]) -> bool {
    out.iter()
        .rev()
        .find(|i| !item_transparent(i))
        .is_some_and(item_is_operand)
}

fn has_sep(items: &[Item]) -> bool {
    items
        .iter()
        .any(|i| matches!(i, Item::Node(n) if matches!(n.kind, Kind::Op(',' | ';'))))
}

enum Action {
    Push(Sk),
    Close(Delim),
    Lit,
}

fn finish_row(items: Vec<Item>) -> Row {
    let mut out: Vec<Item> = Vec::with_capacity(items.len());
    let mut stack: Vec<(Sk, usize)> = Vec::new();
    for item in items {
        let Some(tok) = dtok(&item) else {
            out.push(item);
            continue;
        };
        let top = stack.last().copied();
        let prev_op = prev_operand(&out);
        let sep = top.is_some_and(|(_, idx)| has_sep(&out[idx + 1..]));
        let opener_last = top.is_some_and(|(_, idx)| idx + 1 == out.len());
        let action = match tok {
            DTok::OpenParen => Action::Push(Sk::Paren),
            DTok::CloseParen => match top {
                Some((Sk::Paren | Sk::Bracket | Sk::RevBracket, _)) => Action::Close(Delim::RParen),
                _ => Action::Lit,
            },
            DTok::LBr => match top {
                Some((Sk::RevBracket, _)) => Action::Close(Delim::LBracket),
                Some((Sk::Bracket | Sk::Paren, _)) if prev_op && sep => Action::Close(Delim::LBracket),
                _ => Action::Push(Sk::Bracket),
            },
            DTok::RBr => match top {
                Some((Sk::Bracket, _)) => Action::Close(Delim::RBracket),
                Some((Sk::Paren, _)) if !opener_last => Action::Close(Delim::RBracket),
                Some((Sk::RevBracket, _)) if prev_op && sep => Action::Close(Delim::RBracket),
                _ => Action::Push(Sk::RevBracket),
            },
            DTok::Bar => match top {
                Some((Sk::Bar, _)) if prev_op => Action::Close(Delim::Vert),
                _ => Action::Push(Sk::Bar),
            },
            DTok::DBar => match top {
                Some((Sk::DBar, _)) if prev_op => Action::Close(Delim::DVert),
                _ => Action::Push(Sk::DBar),
            },
            DTok::OpenBrace => Action::Push(Sk::Brace),
            DTok::CloseBrace => match top {
                Some((Sk::Brace, _)) => Action::Close(Delim::RBrace),
                _ => Action::Lit,
            },
            DTok::OpenEx(d) => Action::Push(Sk::Ex(d)),
            DTok::CloseEx(open, close) => match top {
                Some((Sk::Ex(d), _)) if d == open => Action::Close(close),
                _ => Action::Lit,
            },
        };
        match action {
            Action::Lit => out.push(item),
            Action::Push(sk) => {
                stack.push((sk, out.len()));
                out.push(item);
            }
            Action::Close(close) => {
                let Some((sk, idx)) = stack.pop() else {
                    out.push(item);
                    continue;
                };
                let body_items = out.split_off(idx + 1);
                let opener = out.pop();
                let open_span = match &opener {
                    Some(Item::Node(n)) => n.span,
                    _ => (0, 0),
                };
                let close_span = match &item {
                    Item::Node(n) => n.span,
                    _ => open_span,
                };
                let open = match sk {
                    Sk::Paren => Delim::LParen,
                    Sk::Bracket => Delim::LBracket,
                    Sk::RevBracket => Delim::RBracket,
                    Sk::Brace => Delim::LBrace,
                    Sk::Bar => Delim::Vert,
                    Sk::DBar => Delim::DVert,
                    Sk::Ex(d) => d,
                };
                let body = attach(body_items);
                out.push(Item::Node(Node::new(
                    Kind::Fenced {
                        open,
                        close,
                        body,
                        sized: false,
                    },
                    (open_span.0, close_span.1),
                )));
            }
        }
    }
    attach(out)
}

fn attach_script(base: Node, row: Row, sp: Span, is_sup: bool) -> Node {
    let span = (base.span.0.min(sp.0), base.span.1.max(sp.1));
    match base.kind {
        Kind::Scripts { base: b, sub, sup } if (is_sup && sup.is_none()) || (!is_sup && sub.is_none()) => {
            let (sub, sup) = if is_sup {
                (sub, Some(row))
            } else {
                (Some(row), sup)
            };
            Node::new(Kind::Scripts { base: b, sub, sup }, span)
        }
        other => {
            let base = Node::new(other, base.span);
            let (sub, sup) = if is_sup {
                (None, Some(row))
            } else {
                (Some(row), None)
            };
            Node::new(
                Kind::Scripts {
                    base: Box::new(base),
                    sub,
                    sup,
                },
                span,
            )
        }
    }
}

fn attach(items: Vec<Item>) -> Row {
    let mut tmp: Vec<Item> = Vec::with_capacity(items.len());
    for it in items {
        let (row, sp, is_sup) = match it {
            Item::Sup(row, sp) => (row, sp, true),
            Item::Sub(row, sp) => (row, sp, false),
            Item::Degree(sp) => (vec![Node::new(Kind::Symbol("circ".into()), sp)], sp, true),
            other => {
                tmp.push(other);
                continue;
            }
        };
        let base = match tmp.pop() {
            Some(Item::Node(n)) => n,
            Some(other) => {
                tmp.push(other);
                Node::new(Kind::Group(Vec::new()), (sp.0, sp.0))
            }
            None => Node::new(Kind::Group(Vec::new()), (sp.0, sp.0)),
        };
        tmp.push(Item::Node(attach_script(base, row, sp, is_sup)));
    }
    let mut rev: Vec<Node> = Vec::with_capacity(tmp.len());
    for it in tmp.into_iter().rev() {
        match it {
            Item::Node(n) => rev.push(n),
            Item::Root(k, sp) => {
                let (body, end) = match rev.pop() {
                    Some(n) => {
                        let end = n.span.1;
                        match n.kind {
                            Kind::Fenced {
                                open: Delim::LParen,
                                close: Delim::RParen,
                                body,
                                ..
                            } => (body, end),
                            kind => (vec![Node::new(kind, n.span)], end),
                        }
                    }
                    None => (Vec::new(), sp.1),
                };
                let index = (k != 2).then(|| {
                    vec![Node::new(
                        Kind::Number(NumberLit {
                            int: k.to_string(),
                            frac: None,
                            sep: DecSep::Period,
                        }),
                        sp,
                    )]
                });
                rev.push(Node::new(Kind::Sqrt { index, body }, (sp.0, end.max(sp.1))));
            }
            Item::Sup(..) | Item::Sub(..) | Item::Degree(_) => {}
        }
    }
    rev.reverse();
    rev
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn kinds(src: &str) -> Row {
        parse(src).0
    }

    #[test]
    fn numbers() {
        let r = kinds("3.5");
        assert!(
            matches!(&r[0].kind, Kind::Number(n) if n.int == "3" && n.frac.as_deref() == Some("5") && n.sep == DecSep::Period)
        );
        let r = kinds("3{,}5");
        assert!(matches!(&r[0].kind, Kind::Number(n) if n.sep == DecSep::BraceComma));
        let r = kinds("3,5");
        assert!(matches!(&r[0].kind, Kind::Number(n) if n.sep == DecSep::TightComma));
        assert_eq!(kinds("1,2,3").len(), 5);
        assert_eq!(kinds("3, 5").len(), 3);
    }

    #[test]
    fn fences_and_intervals() {
        let r = kinds("]a; b[");
        assert_eq!(r.len(), 1);
        assert!(matches!(
            &r[0].kind,
            Kind::Fenced {
                open: Delim::RBracket,
                close: Delim::LBracket,
                ..
            }
        ));
        let r = kinds("|x| + |y|");
        assert_eq!(r.len(), 3);
        let r = kinds("P(2,5; -1)");
        assert_eq!(r.len(), 2);
        let r = kinds("(a+b)^2");
        assert!(matches!(&r[0].kind, Kind::Scripts { .. }));
    }

    #[test]
    fn unknown_preserved() {
        let (r, w) = parse("\\foo x");
        assert!(matches!(&r[0].kind, Kind::Unknown(s) if s == "\\foo"));
        assert_eq!(w[0].code, WarningCode::UnknownCommand);
    }

    #[test]
    fn cases_env() {
        let r = kinds("\\begin{cases} x + y = 3 \\\\ x - y = 1 \\end{cases}");
        assert!(matches!(&r[0].kind, Kind::Env { rows, .. } if rows.len() == 2));
    }

    #[test]
    fn unicode() {
        let r = kinds("x² − 5·x ≤ 3");
        assert!(matches!(&r[0].kind, Kind::Scripts { .. }));
        let r = kinds("√(x+1)");
        assert!(matches!(&r[0].kind, Kind::Sqrt { body, .. } if body.len() == 3));
        let r = kinds("30°");
        assert!(matches!(&r[0].kind, Kind::Scripts { .. }));
    }

    #[test]
    fn deep_nesting_does_not_overflow() {
        let s = "{".repeat(5000);
        let _ = parse(&s);
        let s = "\\frac{".repeat(3000);
        let _ = parse(&s);
    }
}
