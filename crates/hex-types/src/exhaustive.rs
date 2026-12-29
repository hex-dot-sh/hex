//! Exhaustiveness and usefulness of patterns, after Maranget, "Warnings for
//! pattern matching" (JFP 2007). A pattern is useful after some rows when a
//! value matches it and none of the rows; a `switch` is exhaustive when `_`
//! is not useful after its arms, and the algorithm's witness is the missing
//! case to report.
//!
//! Integers and chars are intervals: the domain is split at every bound a
//! column mentions, so `0..127 | 128..255` covers `u8`. Arrays are split by
//! length: up to the longest length a column mentions, plus "longer", which
//! only a rest pattern `[a, ...rest]` covers.

use std::rc::Rc;

#[derive(Clone, Debug, PartialEq)]
pub enum Pat {
    Wild,
    Ctor(Ctor, Vec<Pat>),
    Or(Vec<Pat>),
    /// `[a, b, ...rest]`: the leading elements, any length from theirs up.
    ArrayRest(Vec<Pat>),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Ctor {
    Unit,
    Bool(bool),
    Tuple(usize),
    /// A record's fields, in declaration order.
    Record(Rc<Vec<String>>),
    /// One case of a variant: `all` lists every case's name and number of
    /// payload patterns.
    Variant {
        index: usize,
        all: Rc<Vec<(String, usize)>>,
    },
    /// An array of exactly `len` elements, or with `open`, of `len` or
    /// more (only while splitting).
    Array {
        len: usize,
        open: bool,
    },
    /// An inclusive interval of integers or chars.
    Range {
        lo: i128,
        hi: i128,
        domain: Domain,
    },
    Str(String),
    /// A float, by its bits, with NaN and `-0.0` made canonical (§8).
    Float(u64),
}

/// The values of an integer or char type, as `i128`. `u128` values are
/// shifted by 2^127 so their order is kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Domain {
    pub min: i128,
    pub max: i128,
    pub kind: DomainKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DomainKind {
    Int,
    U128,
    Char,
}

impl Domain {
    pub fn char() -> Domain {
        Domain {
            min: 0,
            max: 0x10FFFF,
            kind: DomainKind::Char,
        }
    }

    /// The domain of an integer type `bits` wide.
    pub fn int(bits: u32, signed: bool) -> Domain {
        match (bits, signed) {
            (128, true) => Domain {
                min: i128::MIN,
                max: i128::MAX,
                kind: DomainKind::Int,
            },
            (128, false) => Domain {
                min: i128::MIN,
                max: i128::MAX,
                kind: DomainKind::U128,
            },
            (bits, true) => Domain {
                min: -(1 << (bits - 1)),
                max: (1 << (bits - 1)) - 1,
                kind: DomainKind::Int,
            },
            (bits, false) => Domain {
                min: 0,
                max: (1 << bits) - 1,
                kind: DomainKind::Int,
            },
        }
    }

    /// The key of the value `magnitude`, negated when `negative`.
    pub fn key(self, negative: bool, magnitude: u128) -> i128 {
        match self.kind {
            DomainKind::U128 => (magnitude ^ (1 << 127)) as i128,
            _ if negative => (magnitude as i128).wrapping_neg(),
            _ => magnitude as i128,
        }
    }

    /// Whether its bounds are short enough to show: 8 and 16-bit integers.
    fn narrow(self) -> bool {
        self.kind == DomainKind::Int
            && (self.max.checked_sub(self.min)).is_some_and(|size| size <= 0xFFFF)
    }

    fn show(self, key: i128) -> String {
        match self.kind {
            DomainKind::Int => key.to_string(),
            DomainKind::U128 => ((key as u128) ^ (1 << 127)).to_string(),
            DomainKind::Char => match u32::try_from(key).ok().and_then(char::from_u32) {
                Some(c) if c.is_ascii_graphic() || c == ' ' => match c {
                    '\'' | '\\' => format!("'\\{c}'"),
                    c => format!("'{c}'"),
                },
                Some(c) => format!("'\\u{{{:x}}}'", c as u32),
                None => "_".to_string(),
            },
        }
    }
}

impl Ctor {
    fn arity(&self) -> usize {
        match self {
            Ctor::Tuple(n) => *n,
            Ctor::Record(names) => names.len(),
            Ctor::Variant { index, all } => all[*index].1,
            Ctor::Array { len, .. } => *len,
            Ctor::Unit | Ctor::Bool(_) | Ctor::Range { .. } | Ctor::Str(_) | Ctor::Float(_) => 0,
        }
    }

    /// Whether a row headed by `self` matches every value of `other`, a
    /// constructor of the split signature.
    fn covers(&self, other: &Ctor) -> bool {
        match (self, other) {
            (Ctor::Range { lo, hi, .. }, Ctor::Range { lo: a, hi: b, .. }) => lo <= a && b <= hi,
            (Ctor::Array { len, open: false }, Ctor::Array { len: l, open }) => !open && len == l,
            (Ctor::Variant { index, .. }, Ctor::Variant { index: other, .. }) => index == other,
            (a, b) => a == b,
        }
    }
}

type Row = Vec<Pat>;

/// A value that matches `v` and no row, written as patterns, or `None` when
/// every value matching `v` is matched by some row.
pub fn useful(rows: &[Row], v: &[Pat]) -> Option<Vec<Pat>> {
    let Some((head, rest)) = v.split_first() else {
        return rows.is_empty().then(Vec::new);
    };
    let rows = expand_or(rows);
    match head {
        Pat::Or(alternatives) => alternatives.iter().find_map(|alt| {
            let mut v = vec![alt.clone()];
            v.extend_from_slice(rest);
            useful(&rows, &v)
        }),
        Pat::Ctor(Ctor::Range { lo, hi, domain }, _) => {
            let pieces = split_ranges(&rows, Some((*lo, *hi)), *domain);
            pieces
                .into_iter()
                .filter(|(a, b)| lo <= a && b <= hi)
                .find_map(|(a, b)| {
                    let piece = Ctor::Range {
                        lo: a,
                        hi: b,
                        domain: *domain,
                    };
                    with_ctor(&rows, &piece, Vec::new(), rest)
                })
        }
        Pat::Ctor(ctor, args) => with_ctor(&rows, ctor, args.clone(), rest),
        Pat::ArrayRest(prefix) => {
            let longest = longest_array(&rows, Some(head));
            (prefix.len()..=longest + 1).find_map(|len| {
                let open = len == longest + 1;
                let mut args = prefix.clone();
                args.resize(len, Pat::Wild);
                with_ctor(&rows, &Ctor::Array { len, open }, args, rest)
            })
        }
        Pat::Wild => wild(&rows, rest),
    }
}

/// `useful` for `ctor(args), rest...`, with the witness rebuilt.
fn with_ctor(rows: &[Row], ctor: &Ctor, args: Vec<Pat>, rest: &[Pat]) -> Option<Vec<Pat>> {
    let arity = ctor.arity();
    let specialized = specialize(rows, ctor);
    let mut v = args;
    v.extend_from_slice(rest);
    let witness = useful(&specialized, &v)?;
    let (inner, after) = witness.split_at(arity);
    let mut out = vec![build(ctor, inner.to_vec())];
    out.extend_from_slice(after);
    Some(out)
}

/// `ctor(args)` as a pattern; "this length or longer" is a rest pattern.
fn build(ctor: &Ctor, args: Vec<Pat>) -> Pat {
    match ctor {
        Ctor::Array { open: true, .. } => Pat::ArrayRest(args),
        _ => Pat::Ctor(ctor.clone(), args),
    }
}

fn wild(rows: &[Row], rest: &[Pat]) -> Option<Vec<Pat>> {
    let heads: Vec<&Pat> = rows
        .iter()
        .filter_map(|row| row.first())
        .filter(|p| !matches!(p, Pat::Wild))
        .collect();
    let Some(first) = heads.first() else {
        return default_witness(rows, rest, Pat::Wild);
    };
    let signature: Vec<Ctor> = match first {
        Pat::Ctor(Ctor::Unit | Ctor::Tuple(_) | Ctor::Record(_), _) => {
            let Pat::Ctor(ctor, _) = first else {
                unreachable!()
            };
            vec![ctor.clone()]
        }
        Pat::Ctor(Ctor::Bool(_), _) => vec![Ctor::Bool(false), Ctor::Bool(true)],
        Pat::Ctor(Ctor::Variant { all, .. }, _) => (0..all.len())
            .map(|index| Ctor::Variant {
                index,
                all: all.clone(),
            })
            .collect(),
        Pat::Ctor(Ctor::Array { .. }, _) | Pat::ArrayRest(_) => {
            let longest = longest_array(rows, None);
            (0..=longest + 1)
                .map(|len| Ctor::Array {
                    len,
                    open: len == longest + 1,
                })
                .collect()
        }
        Pat::Ctor(Ctor::Range { domain, .. }, _) => {
            let pieces = split_ranges(rows, None, *domain);
            let covered = |a: i128, b: i128| {
                heads.iter().any(|p| match p {
                    Pat::Ctor(Ctor::Range { lo, hi, .. }, _) => *lo <= a && b <= *hi,
                    _ => false,
                })
            };
            if let Some((lo, hi)) = pieces.iter().find(|(a, b)| !covered(*a, *b)) {
                let missing = Ctor::Range {
                    lo: *lo,
                    hi: *hi,
                    domain: *domain,
                };
                return default_witness(rows, rest, Pat::Ctor(missing, Vec::new()));
            }
            pieces
                .into_iter()
                .map(|(lo, hi)| Ctor::Range {
                    lo,
                    hi,
                    domain: *domain,
                })
                .collect()
        }
        // Strings and floats never run out of values.
        Pat::Ctor(Ctor::Str(_) | Ctor::Float(_), _) => {
            return default_witness(rows, rest, Pat::Wild);
        }
        Pat::Wild | Pat::Or(_) => unreachable!("filtered and expanded"),
    };
    let present = |ctor: &Ctor| {
        heads.iter().any(|p| match p {
            Pat::Ctor(c, _) => c.covers(ctor),
            Pat::ArrayRest(prefix) => {
                matches!(ctor, Ctor::Array { len, .. } if prefix.len() <= *len)
            }
            _ => false,
        })
    };
    // A constructor no row starts with: its values fall to the rows that
    // start with `_`.
    if let Some(missing) = signature.iter().find(|c| !present(c)) {
        let args = vec![Pat::Wild; missing.arity()];
        return default_witness(rows, rest, build(missing, args));
    }
    signature.iter().find_map(|ctor| {
        let args = vec![Pat::Wild; ctor.arity()];
        with_ctor(rows, ctor, args, rest)
    })
}

/// The rows that start with `_`, without it; a witness for `rest` there is
/// one for the whole vector, with `head` in front.
fn default_witness(rows: &[Row], rest: &[Pat], head: Pat) -> Option<Vec<Pat>> {
    let default: Vec<Row> = rows
        .iter()
        .filter(|row| matches!(row.first(), Some(Pat::Wild)))
        .map(|row| row[1..].to_vec())
        .collect();
    let witness = useful(&default, rest)?;
    let mut out = vec![head];
    out.extend(witness);
    Some(out)
}

/// The rows for values built with `ctor`, with its arguments in front.
fn specialize(rows: &[Row], ctor: &Ctor) -> Vec<Row> {
    let arity = ctor.arity();
    let mut out = Vec::new();
    for row in rows {
        let Some((head, tail)) = row.split_first() else {
            continue;
        };
        let args = match head {
            Pat::Wild => vec![Pat::Wild; arity],
            Pat::Ctor(c, args) if c.covers(ctor) => args.clone(),
            Pat::ArrayRest(prefix) => match ctor {
                Ctor::Array { len, .. } if prefix.len() <= *len => {
                    let mut args = prefix.clone();
                    args.resize(*len, Pat::Wild);
                    args
                }
                _ => continue,
            },
            _ => continue,
        };
        let mut new = args;
        new.extend_from_slice(tail);
        out.push(new);
    }
    out
}

/// The rows with each or-pattern at their head replaced by one row per
/// alternative.
fn expand_or(rows: &[Row]) -> Vec<Row> {
    let mut out = Vec::new();
    for row in rows {
        match row.first() {
            Some(Pat::Or(alternatives)) => {
                let alternatives: Vec<Row> = alternatives
                    .iter()
                    .map(|alt| {
                        let mut new = vec![alt.clone()];
                        new.extend_from_slice(&row[1..]);
                        new
                    })
                    .collect();
                out.extend(expand_or(&alternatives));
            }
            _ => out.push(row.clone()),
        }
    }
    out
}

/// The longest array length the first column (and `extra`) mentions.
fn longest_array(rows: &[Row], extra: Option<&Pat>) -> usize {
    rows.iter()
        .filter_map(|row| row.first())
        .chain(extra)
        .map(|p| match p {
            Pat::Ctor(Ctor::Array { len, .. }, _) => *len,
            Pat::ArrayRest(prefix) => prefix.len(),
            _ => 0,
        })
        .max()
        .unwrap_or(0)
}

/// The domain cut at every bound in the first column (and `extra`), as
/// inclusive pieces in order.
fn split_ranges(rows: &[Row], extra: Option<(i128, i128)>, domain: Domain) -> Vec<(i128, i128)> {
    let mut starts = vec![domain.min];
    let bounds = rows
        .iter()
        .filter_map(|row| match row.first() {
            Some(Pat::Ctor(Ctor::Range { lo, hi, .. }, _)) => Some((*lo, *hi)),
            _ => None,
        })
        .chain(extra);
    for (lo, hi) in bounds {
        starts.push(lo);
        if let Some(next) = hi.checked_add(1) {
            starts.push(next);
        }
    }
    starts.retain(|s| domain.min <= *s && *s <= domain.max);
    starts.sort_unstable();
    starts.dedup();
    let mut pieces = Vec::new();
    for (i, start) in starts.iter().enumerate() {
        let end = match starts.get(i + 1) {
            Some(next) => next - 1,
            None => domain.max,
        };
        // No `char` is a surrogate, so none has to be matched.
        let (start, end) = match (domain.kind, *start, end) {
            (DomainKind::Char, 0xD800, end) => (0xE000, end),
            (DomainKind::Char, start, 0xDFFF) => (start, 0xD7FF),
            (_, start, end) => (start, end),
        };
        if start <= end {
            pieces.push((start, end));
        }
    }
    pieces
}

/// `pat` with every part that [`show`] writes as `_` made `_`, so a
/// witness added back as a row covers everything its message claims.
pub fn widen(pat: &Pat) -> Pat {
    match pat {
        Pat::Ctor(Ctor::Range { .. }, _) if show(pat) == "_" => Pat::Wild,
        Pat::Ctor(ctor, args) => Pat::Ctor(ctor.clone(), args.iter().map(widen).collect()),
        Pat::Or(alternatives) => Pat::Or(alternatives.iter().map(widen).collect()),
        Pat::ArrayRest(prefix) => Pat::ArrayRest(prefix.iter().map(widen).collect()),
        Pat::Wild => Pat::Wild,
    }
}

/// A witness as Hex source: `Square(_)`, `(true, _)`, `[_, ...]`.
pub fn show(pat: &Pat) -> String {
    match pat {
        Pat::Wild => "_".to_string(),
        Pat::Or(alternatives) => alternatives
            .iter()
            .map(show)
            .collect::<Vec<_>>()
            .join(" | "),
        Pat::ArrayRest(prefix) => {
            let mut parts: Vec<String> = prefix.iter().map(show).collect();
            parts.push("..._".to_string());
            format!("[{}]", parts.join(", "))
        }
        Pat::Ctor(ctor, args) => {
            let args: Vec<String> = args.iter().map(show).collect();
            match ctor {
                Ctor::Unit => "()".to_string(),
                Ctor::Bool(b) => b.to_string(),
                Ctor::Tuple(_) => format!("({})", args.join(", ")),
                Ctor::Record(names) => {
                    let fields: Vec<String> = names
                        .iter()
                        .zip(&args)
                        .filter(|(_, arg)| *arg != "_")
                        .map(|(name, arg)| format!("{name}: {arg}"))
                        .collect();
                    if fields.is_empty() {
                        "_".to_string()
                    } else {
                        format!("{{{}}}", fields.join(", "))
                    }
                }
                Ctor::Variant { index, all } => {
                    let name = &all[*index].0;
                    if args.is_empty() {
                        name.clone()
                    } else {
                        format!("{name}({})", args.join(", "))
                    }
                }
                Ctor::Array { open, .. } => {
                    let mut parts = args;
                    if *open {
                        parts.push("..._".to_string());
                    }
                    format!("[{}]", parts.join(", "))
                }
                Ctor::Range { lo, hi, domain } if lo == hi => domain.show(*lo),
                // A gap at either end of a wide type, such as all negative
                // `int`s, reads better as `_` than as its bounds.
                Ctor::Range { lo, hi, domain }
                    if !domain.narrow() && (*lo == domain.min || *hi == domain.max) =>
                {
                    "_".to_string()
                }
                Ctor::Range { lo, hi, domain } => {
                    format!("{}..{}", domain.show(*lo), domain.show(*hi))
                }
                Ctor::Str(_) | Ctor::Float(_) => "_".to_string(),
            }
        }
    }
}
