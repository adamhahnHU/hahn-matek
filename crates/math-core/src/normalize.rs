//! Hungarian notation normalizer: AST → AST rewrite passes (ADR-004 §3). One function per rule; each records a
//! [`NotationWarning`] for what it changed or could not decide.
//!
//! All decisions depend only on the token sequence (never on whitespace that the canonical emitter may change),
//! which is what makes `normalize(normalize(x)) == normalize(x)` hold. The two exceptions — ASCII digraphs such as
//! `<=` and spaced single-letter units such as `5 m` — require *adjacency* / *spacing* in the input, and the
//! canonical emitter never produces the triggering layout from an unconverted tree.

use crate::ast::{
    AccentKind, DecSep, Delim, Font, FracStyle, Kind, Node, Row, TextStyle, next_index, prev_index,
};
use crate::notation::{NotationWarning, WarningCode};
use crate::symbols::{self, Class};

type Warnings = Vec<NotationWarning>;

/// Context of the row being rewritten.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct RowCtx {
    /// Inside a subscript (`x_{1,2}` keeps its comma).
    pub in_sub: bool,
    /// Inside a sub- or superscript (slashes are kept: `x^{1/2}`).
    pub in_script: bool,
    /// The row is the body of a fence that can hold a list (`( )`, `[ ]`, `] [`, `\{ \}`).
    pub list_fence: bool,
}

/// Runs every pass in order.
pub fn normalize_row(row: Row, w: &mut Warnings) -> Row {
    let passes: [fn(Row, RowCtx, &mut Warnings) -> Row; 12] = [
        merge_brace_comma,
        ascii_relations,
        function_words,
        trig_names,
        bold_vectors,
        number_sets,
        decimals,
        separators,
        multiplication,
        division,
        units,
        tidy_spaces,
    ];
    let mut row = row;
    for pass in passes {
        let mut f = pass;
        row = walk(row, RowCtx::default(), w, &mut f);
    }
    row
}

/// Applies `f` bottom-up to every row of the tree (children first).
pub(crate) fn walk<F>(row: Row, ctx: RowCtx, w: &mut Warnings, f: &mut F) -> Row
where
    F: FnMut(Row, RowCtx, &mut Warnings) -> Row,
{
    let row: Row = row.into_iter().map(|n| walk_node(n, ctx, w, f)).collect();
    f(row, ctx, w)
}

fn walk_node<F>(node: Node, ctx: RowCtx, w: &mut Warnings, f: &mut F) -> Node
where
    F: FnMut(Row, RowCtx, &mut Warnings) -> Row,
{
    let plain = RowCtx {
        list_fence: false,
        ..ctx
    };
    let span = node.span;
    let kind = match node.kind {
        Kind::Frac { num, den, style } => Kind::Frac {
            num: walk(num, plain, w, f),
            den: walk(den, plain, w, f),
            style,
        },
        Kind::Binom { top, bottom, style } => Kind::Binom {
            top: walk(top, plain, w, f),
            bottom: walk(bottom, plain, w, f),
            style,
        },
        Kind::Sqrt { index, body } => Kind::Sqrt {
            index: index.map(|r| walk(r, plain, w, f)),
            body: walk(body, plain, w, f),
        },
        Kind::Scripts { base, sub, sup } => {
            let mut b = walk(vec![*base], plain, w, f);
            let base = if b.len() == 1 {
                b.remove(0)
            } else {
                Node::new(Kind::Group(b), span)
            };
            Kind::Scripts {
                base: Box::new(base),
                sub: sub.map(|r| {
                    walk(
                        r,
                        RowCtx {
                            in_sub: true,
                            in_script: true,
                            list_fence: false,
                        },
                        w,
                        f,
                    )
                }),
                sup: sup.map(|r| {
                    walk(
                        r,
                        RowCtx {
                            in_script: true,
                            ..plain
                        },
                        w,
                        f,
                    )
                }),
            }
        }
        Kind::Group(r) => Kind::Group(walk(r, plain, w, f)),
        Kind::Fenced {
            open,
            close,
            body,
            sized,
        } => {
            let list = matches!(
                open,
                Delim::LParen | Delim::LBracket | Delim::RBracket | Delim::LBrace
            );
            Kind::Fenced {
                open,
                close,
                body: walk(
                    body,
                    RowCtx {
                        list_fence: list,
                        ..plain
                    },
                    w,
                    f,
                ),
                sized,
            }
        }
        Kind::Accent { kind, body } => Kind::Accent {
            kind,
            body: walk(body, plain, w, f),
        },
        Kind::Overset { over, body, under } => Kind::Overset {
            over: walk(over, plain, w, f),
            body: walk(body, plain, w, f),
            under,
        },
        Kind::Style { font, body } => Kind::Style {
            font,
            body: walk(body, plain, w, f),
        },
        Kind::Env { name, spec, rows } => Kind::Env {
            name,
            spec,
            rows: rows
                .into_iter()
                .map(|cells| cells.into_iter().map(|c| walk(c, plain, w, f)).collect())
                .collect(),
        },
        other => other,
    };
    Node::new(kind, span)
}

fn warn(w: &mut Warnings, code: WarningCode, span: (usize, usize)) {
    w.push(NotationWarning::new(code, span));
}

fn is_sign(kind: &Kind) -> bool {
    matches!(kind, Kind::Op('+' | '-')) || matches!(kind, Kind::Symbol(s) if s == "pm" || s == "mp")
}

fn sym_is(kind: &Kind, names: &[&str]) -> bool {
    matches!(kind, Kind::Symbol(s) if names.contains(&s.as_str()))
}

fn is_rel(kind: &Kind) -> bool {
    matches!(kind, Kind::Op('=' | '<' | '>'))
        || matches!(kind, Kind::Symbol(s) if symbols::class_of(s) == Class::Rel)
}

// ---------------------------------------------------------------------------------------------------------------
// 1. `3{ ,}5` style leftovers: Number, {,}, Number → one decimal
// ---------------------------------------------------------------------------------------------------------------

pub(crate) fn merge_brace_comma(row: Row, _: RowCtx, _: &mut Warnings) -> Row {
    let mut out: Row = Vec::with_capacity(row.len());
    let mut it = row.into_iter().peekable();
    while let Some(node) = it.next() {
        let mergeable = matches!(&node.kind, Kind::Number(n) if n.frac.is_none());
        if mergeable
            && matches!(it.peek().map(|n| &n.kind), Some(Kind::Group(g)) if g.len() == 1 && matches!(g[0].kind, Kind::Op(',')))
        {
            let group = it.next();
            if let (Some(Kind::Number(next)), Kind::Number(cur)) =
                (it.peek().map(|n| n.kind.clone()), &node.kind)
                && next.frac.is_none()
            {
                let end = it.next().map_or(node.span.1, |n| n.span.1);
                let mut lit = cur.clone();
                lit.frac = Some(next.int);
                lit.sep = DecSep::BraceComma;
                out.push(Node::new(Kind::Number(lit), (node.span.0, end)));
                continue;
            }
            out.push(node);
            if let Some(g) = group {
                out.push(g);
            }
            continue;
        }
        out.push(node);
    }
    out
}

// ---------------------------------------------------------------------------------------------------------------
// 2. ASCII relations: `<=` `>=` `!=` `+-` `-+` `=>` `->` `<=>`
// ---------------------------------------------------------------------------------------------------------------

pub(crate) fn ascii_relations(row: Row, _: RowCtx, w: &mut Warnings) -> Row {
    let op_at = |row: &Row, i: usize| match row.get(i).map(|n| &n.kind) {
        Some(Kind::Op(c)) => Some(*c),
        _ => None,
    };
    let adjacent = |row: &Row, i: usize| row[i].span.1 == row[i + 1].span.0 && row[i].span.0 < row[i].span.1;
    let mut out: Row = Vec::with_capacity(row.len());
    let mut i = 0;
    while i < row.len() {
        let (Some(a), Some(b)) = (op_at(&row, i), op_at(&row, i + 1)) else {
            out.push(row[i].clone());
            i += 1;
            continue;
        };
        if !adjacent(&row, i) {
            out.push(row[i].clone());
            i += 1;
            continue;
        }
        if a == '<' && b == '=' && op_at(&row, i + 2) == Some('>') && adjacent(&row, i + 1) {
            let span = (row[i].span.0, row[i + 2].span.1);
            warn(w, WarningCode::AsciiRelation, span);
            out.push(Node::new(Kind::Symbol("Leftrightarrow".into()), span));
            i += 3;
            continue;
        }
        let name = match (a, b) {
            ('<', '=') => Some("le"),
            ('>', '=') => Some("ge"),
            ('!', '=') => {
                // `n!=6` is a factorial followed by `=`; `a != b` is "not equal".
                let tight_operand_before = i > 0
                    && row[i - 1].kind.is_operand()
                    && row[i - 1].span.1 == row[i].span.0
                    && row[i - 1].span.0 < row[i - 1].span.1;
                if tight_operand_before {
                    warn(w, WarningCode::Ambiguous, (row[i].span.0, row[i + 1].span.1));
                    None
                } else {
                    Some("neq")
                }
            }
            ('+', '-') => Some("pm"),
            ('-', '+') => Some("mp"),
            ('=', '>') => Some("Rightarrow"),
            ('-', '>') => Some("to"),
            _ => None,
        };
        match name {
            Some(name) => {
                let span = (row[i].span.0, row[i + 1].span.1);
                warn(w, WarningCode::AsciiRelation, span);
                out.push(Node::new(Kind::Symbol(name.into()), span));
                i += 2;
            }
            None => {
                out.push(row[i].clone());
                i += 1;
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------------------------
// 3. Function names written as letters: `sin x`, `sinx`, `tg(x)`, `\mathrm{sin}`
// ---------------------------------------------------------------------------------------------------------------

const LETTER_FUNCS_LONG: &[&str] = &[
    "arcsin", "arccos", "arctan", "sin", "cos", "tan", "cot", "ctg", "log",
];
const LETTER_FUNCS_SHORT: &[&str] = &["tg", "ln", "lg"];

fn func_node(name: &str, span: (usize, usize)) -> Node {
    Node::new(
        Kind::Func {
            name: name.into(),
            operatorname: false,
        },
        span,
    )
}

pub(crate) fn function_words(row: Row, _: RowCtx, w: &mut Warnings) -> Row {
    let mut out: Row = Vec::with_capacity(row.len());
    let mut i = 0;
    while i < row.len() {
        if let Kind::Style { font: Font::Rm, body } = &row[i].kind {
            if let [f] = body.as_slice()
                && matches!(f.kind, Kind::Func { .. })
            {
                out.push(Node::new(f.kind.clone(), row[i].span));
                i += 1;
                continue;
            }
            let word: Option<String> = body
                .iter()
                .map(|n| match n.kind {
                    Kind::Letter(c) => Some(c),
                    _ => None,
                })
                .collect();
            if let Some(word) = word
                && symbols::is_function(&word)
            {
                out.push(func_node(&word, row[i].span));
                i += 1;
                continue;
            }
        }
        // `{tg}x` (a deliberately grouped function word, e.g. read back from a Word document)
        if let Kind::Group(body) = &row[i].kind {
            let word: Option<String> = body
                .iter()
                .map(|n| match n.kind {
                    Kind::Letter(c) if c.is_ascii_lowercase() => Some(c),
                    _ => None,
                })
                .collect();
            if let Some(word) = word.filter(|w| symbols::is_function(w)) {
                warn(w, WarningCode::FunctionName, row[i].span);
                out.push(func_node(&word, row[i].span));
                i += 1;
                continue;
            }
        }
        let run_len = row[i..]
            .iter()
            .take_while(|n| matches!(n.kind, Kind::Letter(c) if c.is_ascii_lowercase()))
            .count();
        if run_len < 2 {
            out.push(row[i].clone());
            i += 1;
            continue;
        }
        let word: String = row[i..i + run_len]
            .iter()
            .filter_map(|n| match n.kind {
                Kind::Letter(c) => Some(c),
                _ => None,
            })
            .collect();
        let after = row.get(i + run_len).map(|n| &n.kind);
        let long = LETTER_FUNCS_LONG
            .iter()
            .find(|name| word.starts_with(**name) && word.len() <= name.len() + 1);
        let short = LETTER_FUNCS_SHORT.iter().find(|name| {
            word == **name
                && matches!(
                    after,
                    Some(
                        Kind::Fenced {
                            open: Delim::LParen,
                            ..
                        } | Kind::Number(_)
                    )
                )
        });
        let Some(name) = long.or(short) else {
            out.extend(row[i..i + run_len].iter().cloned());
            i += run_len;
            continue;
        };
        let n = name.len();
        let span = (row[i].span.0, row[i + n - 1].span.1);
        warn(w, WarningCode::FunctionName, span);
        out.push(func_node(name, span));
        out.extend(row[i + n..i + run_len].iter().cloned());
        i += run_len;
    }
    out
}

// ---------------------------------------------------------------------------------------------------------------
// 4. Trigonometric names: `\tan` `\cot` `\tg` `\ctg` → `\operatorname{tg}` / `\operatorname{ctg}`
// ---------------------------------------------------------------------------------------------------------------

pub(crate) fn trig_names(row: Row, _: RowCtx, w: &mut Warnings) -> Row {
    row.into_iter()
        .map(|node| {
            let Kind::Func { name, operatorname } = &node.kind else {
                return node;
            };
            let (target, english) = match name.as_str() {
                "tan" => ("tg", true),
                "cot" => ("ctg", true),
                "tg" if !operatorname => ("tg", false),
                "ctg" if !operatorname => ("ctg", false),
                "arctg" if !operatorname => ("arctg", false),
                "arcctg" if !operatorname => ("arcctg", false),
                _ => return node,
            };
            if english {
                warn(w, WarningCode::EnglishTrigName, node.span);
            }
            Node::new(
                Kind::Func {
                    name: target.into(),
                    operatorname: true,
                },
                node.span,
            )
        })
        .collect()
}

// ---------------------------------------------------------------------------------------------------------------
// 5. Bold vectors: `\mathbf{v}` → `\vec{v}`, `\mathbf{AB}` → `\overrightarrow{AB}`, `\mathbf{R}` → `\mathbb{R}`
// ---------------------------------------------------------------------------------------------------------------

pub(crate) fn bold_vectors(row: Row, _: RowCtx, w: &mut Warnings) -> Row {
    row.into_iter()
        .map(|node| {
            let Kind::Style {
                font: Font::Bold | Font::BoldSymbol,
                body,
            } = &node.kind
            else {
                return node;
            };
            let span = node.span;
            let kind = match body.as_slice() {
                [n] if matches!(n.kind, Kind::Letter('N' | 'Z' | 'Q' | 'R')) => {
                    warn(w, WarningCode::PlainNumberSet, span);
                    Kind::Style {
                        font: Font::Bb,
                        body: body.clone(),
                    }
                }
                [n] if matches!(n.kind, Kind::Letter(_))
                    || matches!(&n.kind, Kind::Number(l) if l.frac.is_none() && l.int.len() == 1) =>
                {
                    warn(w, WarningCode::BoldVector, span);
                    Kind::Accent {
                        kind: AccentKind::Vec,
                        body: body.clone(),
                    }
                }
                [a, b]
                    if matches!(a.kind, Kind::Letter(c) if c.is_ascii_uppercase())
                        && matches!(b.kind, Kind::Letter(c) if c.is_ascii_uppercase()) =>
                {
                    warn(w, WarningCode::BoldVector, span);
                    Kind::Accent {
                        kind: AccentKind::OverRightArrow,
                        body: body.clone(),
                    }
                }
                [n] => match &n.kind {
                    Kind::Scripts { base, sub, sup } if matches!(base.kind, Kind::Letter(_)) => {
                        warn(w, WarningCode::BoldVector, span);
                        Kind::Scripts {
                            base: Box::new(Node::new(
                                Kind::Accent {
                                    kind: AccentKind::Vec,
                                    body: vec![(**base).clone()],
                                },
                                base.span,
                            )),
                            sub: sub.clone(),
                            sup: sup.clone(),
                        }
                    }
                    _ => return node,
                },
                _ => return node,
            };
            Node::new(kind, span)
        })
        .collect()
}

// ---------------------------------------------------------------------------------------------------------------
// 6. Plain number sets in set context: `x \in R` → `x \in \mathbb{R}`
// ---------------------------------------------------------------------------------------------------------------

const SET_PREV: &[&str] = &[
    "in",
    "notin",
    "subset",
    "subseteq",
    "subsetneq",
    "supset",
    "supseteq",
    "nsubseteq",
    "not\\subset",
    "setminus",
    "cup",
    "cap",
    "to",
    "rightarrow",
];
const SET_NEXT: &[&str] = &[
    "setminus",
    "cup",
    "cap",
    "subset",
    "subseteq",
    "subsetneq",
    "supset",
    "supseteq",
    "to",
    "rightarrow",
];

fn set_letter(kind: &Kind) -> Option<char> {
    match kind {
        Kind::Letter(c @ ('N' | 'Z' | 'Q' | 'R' | 'C')) => Some(*c),
        Kind::Scripts { base, .. } => set_letter(&base.kind),
        _ => None,
    }
}

fn to_bb(node: Node) -> Node {
    let span = node.span;
    match node.kind {
        Kind::Letter(c) => Node::new(
            Kind::Style {
                font: Font::Bb,
                body: vec![Node::new(Kind::Letter(c), span)],
            },
            span,
        ),
        Kind::Scripts { base, sub, sup } => Node::new(
            Kind::Scripts {
                base: Box::new(to_bb(*base)),
                sub,
                sup,
            },
            span,
        ),
        other => Node::new(other, span),
    }
}

pub(crate) fn number_sets(row: Row, _: RowCtx, w: &mut Warnings) -> Row {
    let mut decisions = vec![false; row.len()];
    for i in 0..row.len() {
        let Some(c) = set_letter(&row[i].kind) else {
            continue;
        };
        let prev = prev_index(&row, i).map(|j| &row[j].kind);
        let next = next_index(&row, i).map(|j| &row[j].kind);
        let prev_ok = prev.is_some_and(|k| {
            if c == 'C' {
                sym_is(k, &["in", "notin", "subset", "subseteq"])
            } else {
                sym_is(k, SET_PREV)
            }
        });
        let next_ok = c != 'C' && next.is_some_and(|k| sym_is(k, SET_NEXT));
        let colon_ok = c != 'C'
            && prev.is_some_and(|k| matches!(k, Kind::Op(':')) || sym_is(k, &["colon"]))
            && next.is_some_and(|k| sym_is(k, &["to", "rightarrow"]));
        decisions[i] = prev_ok || next_ok || colon_ok;
    }
    row.into_iter()
        .zip(decisions)
        .map(|(node, convert)| {
            if convert {
                warn(w, WarningCode::PlainNumberSet, node.span);
                to_bb(node)
            } else {
                node
            }
        })
        .collect()
}

// ---------------------------------------------------------------------------------------------------------------
// 7. Decimal separators: `3.5` → `3{,}5`; tight `3,5` → `3{,}5` unless ambiguous (`(3,5)`) or a subscript (`x_{1,2}`)
// ---------------------------------------------------------------------------------------------------------------

pub(crate) fn decimals(row: Row, ctx: RowCtx, w: &mut Warnings) -> Row {
    let significant: Vec<usize> = (0..row.len())
        .filter(|&i| !row[i].kind.is_transparent())
        .collect();
    let lone_number = match significant.as_slice() {
        [i] => Some(*i),
        [s, i] if is_sign(&row[*s].kind) => Some(*i),
        _ => None,
    };
    row.into_iter()
        .enumerate()
        .map(|(i, node)| {
            let Kind::Number(lit) = &node.kind else {
                return node;
            };
            if lit.frac.is_none() {
                return node;
            }
            let mut lit = lit.clone();
            match lit.sep {
                DecSep::BraceComma => return node,
                DecSep::Period => warn(w, WarningCode::DecimalPeriod, node.span),
                DecSep::TightComma => {
                    if ctx.in_sub {
                        return node;
                    }
                    if ctx.list_fence && lone_number == Some(i) {
                        warn(w, WarningCode::Ambiguous, node.span);
                        return node;
                    }
                }
            }
            lit.sep = DecSep::BraceComma;
            Node::new(Kind::Number(lit), node.span)
        })
        .collect()
}

// ---------------------------------------------------------------------------------------------------------------
// 8. Separators in coordinates, intervals and listed sets: `,` → `;`
// ---------------------------------------------------------------------------------------------------------------

#[derive(PartialEq)]
enum SepDecision {
    Convert,
    Leave,
    Ambiguous,
}

fn paren_decision(row: &Row, i: usize) -> SepDecision {
    let Some(j) = prev_index(row, i) else {
        return SepDecision::Convert;
    };
    let k = &row[j].kind;
    match k {
        Kind::Op('=' | '<' | '>' | ',' | ';' | ':') => SepDecision::Convert,
        Kind::Symbol(s) => match symbols::class_of(s) {
            Class::Rel | Class::Bin | Class::Punct => SepDecision::Convert,
            _ => SepDecision::Leave,
        },
        Kind::Letter(c) if c.is_uppercase() => SepDecision::Convert,
        Kind::Op('\'') => match prev_index(row, j).map(|p| &row[p].kind) {
            Some(Kind::Letter(c)) if c.is_uppercase() => SepDecision::Convert,
            _ => SepDecision::Leave,
        },
        Kind::Scripts { base, .. } => match &base.kind {
            Kind::Letter(c) if c.is_uppercase() => SepDecision::Convert,
            Kind::Accent { .. } => SepDecision::Convert,
            _ => SepDecision::Leave,
        },
        Kind::Accent {
            kind: AccentKind::Vec | AccentKind::OverRightArrow,
            ..
        }
        | Kind::Text { .. } => SepDecision::Convert,
        Kind::Number(_) => SepDecision::Ambiguous,
        _ => SepDecision::Leave,
    }
}

pub(crate) fn separators(row: Row, _: RowCtx, w: &mut Warnings) -> Row {
    let mut decisions: Vec<Option<SepDecision>> = Vec::with_capacity(row.len());
    for i in 0..row.len() {
        let Kind::Fenced {
            open, close, body, ..
        } = &row[i].kind
        else {
            decisions.push(None);
            continue;
        };
        let has_comma = body.iter().any(|n| matches!(n.kind, Kind::Op(',')));
        if !has_comma {
            decisions.push(None);
            continue;
        }
        if body.iter().any(|n| matches!(n.kind, Kind::Op(';'))) {
            decisions.push(Some(SepDecision::Ambiguous));
            continue;
        }
        let d = if open.is_square() || close.is_square() {
            SepDecision::Convert
        } else if *open == Delim::LBrace && *close == Delim::RBrace {
            let builder = body
                .iter()
                .any(|n| matches!(n.kind, Kind::Op('|' | ':')) || sym_is(&n.kind, &["mid", "colon", "vert"]));
            if builder {
                SepDecision::Leave
            } else {
                SepDecision::Convert
            }
        } else if *open == Delim::LParen && *close == Delim::RParen {
            paren_decision(&row, i)
        } else {
            SepDecision::Leave
        };
        decisions.push(Some(d));
    }
    row.into_iter()
        .zip(decisions)
        .map(|(node, d)| match d {
            Some(SepDecision::Convert) => {
                warn(w, WarningCode::CommaSeparator, node.span);
                let span = node.span;
                let Kind::Fenced {
                    open,
                    close,
                    body,
                    sized,
                } = node.kind
                else {
                    return node;
                };
                let body = body
                    .into_iter()
                    .map(|n| match n.kind {
                        Kind::Op(',') => Node::new(Kind::Op(';'), n.span),
                        _ => n,
                    })
                    .collect();
                Node::new(
                    Kind::Fenced {
                        open,
                        close,
                        body,
                        sized,
                    },
                    span,
                )
            }
            Some(SepDecision::Ambiguous) => {
                warn(w, WarningCode::Ambiguous, node.span);
                node
            }
            _ => node,
        })
        .collect()
}

// ---------------------------------------------------------------------------------------------------------------
// 9. Multiplication: `*` / `\ast` / scalar `\times` → `\cdot` (vector cross products keep `\times`)
// ---------------------------------------------------------------------------------------------------------------

fn is_vectorish(kind: &Kind) -> bool {
    match kind {
        Kind::Accent { kind, .. } => matches!(
            kind,
            AccentKind::Vec | AccentKind::OverRightArrow | AccentKind::OverLeftArrow
        ),
        Kind::Style {
            font: Font::Bold | Font::BoldSymbol,
            ..
        } => true,
        Kind::Scripts { base, .. } => is_vectorish(&base.kind),
        Kind::Fenced { body, .. } => body.iter().any(|n| is_vectorish(&n.kind)),
        _ => false,
    }
}

pub(crate) fn multiplication(row: Row, _: RowCtx, w: &mut Warnings) -> Row {
    let mut out = row.clone();
    for i in 0..row.len() {
        let is_star = matches!(row[i].kind, Kind::Op('*')) || sym_is(&row[i].kind, &["ast"]);
        let is_times = sym_is(&row[i].kind, &["times"]);
        if !is_star && !is_times {
            continue;
        }
        let (Some(p), Some(n)) = (prev_index(&row, i), next_index(&row, i)) else {
            continue;
        };
        let next_ok = row[n].kind.is_operand()
            || (is_sign(&row[n].kind) && next_index(&row, n).is_some_and(|m| row[m].kind.is_operand()));
        if !row[p].kind.is_operand() || !next_ok {
            continue;
        }
        if is_times && (is_vectorish(&row[p].kind) || is_vectorish(&row[n].kind)) {
            continue;
        }
        warn(w, WarningCode::MultiplicationSign, row[i].span);
        out[i] = Node::new(Kind::Symbol("cdot".into()), row[i].span);
    }
    out
}

// ---------------------------------------------------------------------------------------------------------------
// 10. Division: `\div` → `:`; a lone `a/b` between operators → `\frac{a}{b}`
// ---------------------------------------------------------------------------------------------------------------
//
// Operand rule for `/`: the atoms immediately left and right of the slash must each be a single operand (number,
// letter, Greek letter, scripted atom, parenthesized group, braces, fraction, root, accent). The slash is converted
// only when the operands are not glued to further operands (`2a/3b` is ambiguous) and the expression is not a chain
// (`a/b/c`) or a function argument (`\sin x/2`); those cases are left untouched with an `Ambiguous` warning. Slashes
// inside sub/superscripts stay (`x^{1/2}` is good inline style). Parentheses around an operand are dropped
// (`(a+b)/2` → `\frac{a+b}{2}`).

fn slash_operand(kind: &Kind) -> bool {
    match kind {
        Kind::Number(_)
        | Kind::Letter(_)
        | Kind::Scripts { .. }
        | Kind::Group(_)
        | Kind::Frac { .. }
        | Kind::Sqrt { .. }
        | Kind::Accent { .. }
        | Kind::Style { .. } => true,
        Kind::Fenced { open, close, .. } => *open == Delim::LParen && *close == Delim::RParen,
        Kind::Symbol(s) => symbols::is_greek(s),
        _ => false,
    }
}

fn operand_body(node: Node) -> Row {
    match node.kind {
        Kind::Fenced {
            open: Delim::LParen,
            close: Delim::RParen,
            body,
            ..
        } => body,
        Kind::Group(body) => body,
        other => vec![Node::new(other, node.span)],
    }
}

pub(crate) fn division(row: Row, ctx: RowCtx, w: &mut Warnings) -> Row {
    let mut row: Row = row
        .into_iter()
        .map(|n| {
            if sym_is(&n.kind, &["div"]) {
                warn(w, WarningCode::DivisionSign, n.span);
                Node::new(Kind::Op(':'), n.span)
            } else {
                n
            }
        })
        .collect();
    if ctx.in_script {
        return row;
    }
    let mut i = 0;
    while i < row.len() {
        if !matches!(row[i].kind, Kind::Op('/')) {
            i += 1;
            continue;
        }
        let (Some(j), Some(k)) = (prev_index(&row, i), next_index(&row, i)) else {
            i += 1;
            continue;
        };
        if !slash_operand(&row[j].kind) || !slash_operand(&row[k].kind) {
            i += 1;
            continue;
        }
        let before = prev_index(&row, j).map(|p| &row[p].kind);
        let after = next_index(&row, k).map(|q| &row[q].kind);
        let glued = before.is_some_and(|b| b.is_operand() || matches!(b, Kind::Op('/') | Kind::Func { .. }))
            || after.is_some_and(|a| a.is_operand() || matches!(a, Kind::Op('/')));
        if glued {
            warn(w, WarningCode::Ambiguous, (row[j].span.0, row[k].span.1));
            i += 1;
            continue;
        }
        let span = (row[j].span.0, row[k].span.1);
        warn(w, WarningCode::DivisionSign, span);
        let tail = row.split_off(k + 1);
        let den = row.pop();
        row.truncate(j + 1);
        let num = row.pop();
        if let (Some(num), Some(den)) = (num, den) {
            row.push(Node::new(
                Kind::Frac {
                    num: operand_body(num),
                    den: operand_body(den),
                    style: FracStyle::Normal,
                },
                span,
            ));
        }
        i = row.len();
        row.extend(tail);
    }
    row
}

// ---------------------------------------------------------------------------------------------------------------
// 11. Units: `10cm` → `10\text{ cm}`, `5 m^2` → `5\text{ m}^2`, `20°C` → `20\text{ °C}`
// ---------------------------------------------------------------------------------------------------------------

/// Multi-letter units: converted whenever they directly follow a number.
pub const UNITS_MULTI: &[&str] = &[
    "mm", "cm", "dm", "km", "mg", "dkg", "dag", "kg", "ml", "cl", "dl", "hl", "min", "Ft", "ms", "kW", "kWh",
    "Wh", "mA", "kV", "Hz", "kHz", "MHz", "nm", "µm",
];
/// Single-letter units: converted only when written apart from the number and followed by nothing / a relation /
/// punctuation (otherwise `5m` is a product).
pub const UNITS_SINGLE: &[&str] = &["m", "g", "l", "s", "h", "t", "V", "W", "A", "N", "J"];

fn is_unit(s: &str) -> bool {
    UNITS_MULTI.contains(&s) || UNITS_SINGLE.contains(&s) || matches!(s, "°C" | "°" | "K")
}

fn unit_text(unit: &str, span: (usize, usize)) -> Node {
    Node::new(
        Kind::Text {
            style: TextStyle::Normal,
            content: format!(" {unit}"),
        },
        span,
    )
}

fn single_unit_terminator(kind: Option<&Kind>) -> bool {
    match kind {
        None => true,
        Some(k) => is_rel(k) || matches!(k, Kind::Op(',' | ';' | '.' | ')' | ']')),
    }
}

pub(crate) fn units(row: Row, _: RowCtx, w: &mut Warnings) -> Row {
    let mut row = row;
    let mut i = 0;
    while i < row.len() {
        // Temperature: `20^\circ C` → `20\text{ °C}`
        if let Kind::Scripts {
            base,
            sub: None,
            sup: Some(sup),
        } = &row[i].kind
        {
            let is_deg =
                matches!(base.kind, Kind::Number(_)) && sup.len() == 1 && sym_is(&sup[0].kind, &["circ"]);
            if is_deg && let Some(j) = next_index(&row, i) {
                let is_c = matches!(row[j].kind, Kind::Letter('C'))
                    || matches!(&row[j].kind, Kind::Text { content, .. } if content.trim() == "C")
                    || matches!(&row[j].kind, Kind::Style { font: Font::Rm, body } if body.len() == 1 && matches!(body[0].kind, Kind::Letter('C')));
                if is_c && next_index(&row, j).is_none_or(|q| !matches!(row[q].kind, Kind::Letter(_))) {
                    let span = (row[i].span.0, row[j].span.1);
                    warn(w, WarningCode::UnspacedUnit, span);
                    let base_node = (**base).clone();
                    let text = unit_text("°C", row[j].span);
                    row.splice(i..=j, [base_node, text]);
                    i += 2;
                    continue;
                }
            }
        }
        if !matches!(row[i].kind, Kind::Number(_)) {
            i += 1;
            continue;
        }
        let mut j = i + 1;
        let mut space_node = false;
        if row.get(j).is_some_and(|n| matches!(n.kind, Kind::Space(_))) {
            space_node = true;
            j += 1;
        }
        let Some(node) = row.get(j) else { break };
        // Existing text / upright units: canonical spacing.
        let existing = match &node.kind {
            Kind::Text {
                style: TextStyle::Normal,
                content,
            } => Some((content.trim().to_string(), content.clone())),
            Kind::Style { font: Font::Rm, body } => body
                .iter()
                .map(|n| match n.kind {
                    Kind::Letter(c) => Some(c),
                    _ => None,
                })
                .collect::<Option<String>>()
                .map(|s| (s, String::new())),
            _ => None,
        };
        if let Some((unit, content)) = existing
            && is_unit(&unit)
        {
            let canonical = format!(" {unit}");
            let is_text = matches!(node.kind, Kind::Text { .. });
            if !is_text || content != canonical || space_node {
                if !space_node && !content.starts_with(' ') {
                    warn(w, WarningCode::UnspacedUnit, (row[i].span.0, node.span.1));
                }
                let text = unit_text(&unit, node.span);
                row.splice(i + 1..=j, [text]);
            }
            i += 2;
            continue;
        }
        // Letter run (optionally ending in a scripted letter: `m^2`).
        let mut word = String::new();
        let mut end = j;
        let mut last_sup: Option<Row> = None;
        let mut scripted_end = false;
        while let Some(n) = row.get(end) {
            match &n.kind {
                Kind::Letter(c) => {
                    word.push(*c);
                    end += 1;
                }
                Kind::Scripts {
                    base,
                    sub: None,
                    sup: Some(sup),
                } if matches!(base.kind, Kind::Letter(_)) => {
                    if let Kind::Letter(c) = base.kind {
                        word.push(c);
                    }
                    last_sup = Some(sup.clone());
                    scripted_end = true;
                    end += 1;
                    break;
                }
                _ => break,
            }
        }
        if word.is_empty() {
            i += 1;
            continue;
        }
        let after = row.get(end).map(|n| &n.kind);
        let multi = UNITS_MULTI.contains(&word.as_str()) && !matches!(after, Some(Kind::Letter(_)));
        let single = word.chars().count() == 1 && UNITS_SINGLE.contains(&word.as_str()) && {
            let spaced = space_node || row[i].span.1 < row[j].span.0;
            let sup_ok = last_sup.as_ref().is_none_or(|s| {
                s.len() == 1 && matches!(&s[0].kind, Kind::Number(l) if l.int == "2" || l.int == "3")
            });
            spaced && sup_ok && single_unit_terminator(after)
        };
        if !(multi || single) {
            i += 1;
            continue;
        }
        let span = (row[j].span.0, row[end - 1].span.1);
        if !space_node {
            warn(w, WarningCode::UnspacedUnit, (row[i].span.0, span.1));
        }
        let text = unit_text(&word, span);
        let replacement = match (scripted_end, last_sup) {
            (true, Some(sup)) => Node::new(
                Kind::Scripts {
                    base: Box::new(text),
                    sub: None,
                    sup: Some(sup),
                },
                span,
            ),
            _ => text,
        };
        row.splice(i + 1..end, [replacement]);
        i += 2;
    }
    row
}

// ---------------------------------------------------------------------------------------------------------------
// 12. Tidy: explicit spaces right after `;` are redundant (the emitter spaces separators).
// ---------------------------------------------------------------------------------------------------------------

pub(crate) fn tidy_spaces(row: Row, _: RowCtx, _: &mut Warnings) -> Row {
    let mut out: Row = Vec::with_capacity(row.len());
    for node in row {
        let after_semicolon = out.last().is_some_and(|n: &Node| matches!(n.kind, Kind::Op(';')));
        if after_semicolon
            && matches!(&node.kind, Kind::Space(s) if !s.starts_with("hspace") && !s.starts_with("vspace"))
        {
            continue;
        }
        out.push(node);
    }
    out
}
