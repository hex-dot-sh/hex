//! Whether one arm of each `switch` takes each value, decided a second
//! time by making the values.
//!
//! [`crate::exhaustive`] works on a matrix of patterns. This starts with
//! one value nothing is known of and tries the arms from the top, as the
//! program does. An arm that asks something of a part not known yet splits
//! the value in all the ways the type of that part allows, and each is
//! tried again. A value that no arm takes is what the first missed. No more
//! than [`MOST`] values are made; a `switch` that needs more is not decided
//! here.

use hex_syntax::ast::*;
use hex_syntax::{FloatSuffix, Span};

use super::{option, Recheck};
use crate::types::{substitute, CtorPayload, DeclBody, TyCon, Type};

/// How many values are made for one `switch`.
const MOST: usize = 20_000;

/// A value, as far as the patterns had to know it.
#[derive(Clone, Debug)]
enum Value {
    /// Any value of the type.
    Any(Type),
    Unit,
    Bool(bool),
    /// An integer or char from the first to the last.
    Whole(i128, i128),
    /// A string or a float, by its text or bits: this one, or with `None`
    /// any but those listed.
    One(Option<String>, Vec<String>),
    /// The parts of a tuple.
    Tuple(Vec<Value>),
    Record(Vec<(String, Value)>),
    /// A constructor with what it holds.
    Case(String, Vec<Value>),
    /// The first elements of an array of the type; `true` when others may
    /// follow.
    Array(Vec<Value>, bool, Type),
}

enum Match {
    Yes,
    No,
    /// It depends: the value is one of these.
    Split(Vec<Value>),
    /// The pattern is not one for this type, which is reported elsewhere.
    Lost,
}

impl Recheck<'_> {
    /// Checks that one of `arms` takes each value of type `ty`.
    pub(super) fn takes_each(&mut self, arms: &[Arm], ty: &Type, span: Span) {
        let patterns: Vec<(&Pattern, bool)> = (arms.iter())
            .map(|arm| (&arm.pattern, arm.guard.is_some()))
            .collect();
        if let Some(value) = self.not_taken(&patterns, ty) {
            let message = format!("no case here takes `{}`", show(&value));
            self.report(message, span);
        }
    }

    /// Checks that `pattern`, where nothing handles another case, takes
    /// each value of type `ty`.
    pub(super) fn always_matches(&mut self, pattern: &Pattern, ty: &Type) {
        if let Some(value) = self.not_taken(&[(pattern, false)], ty) {
            let message = format!("this pattern does not take `{}`", show(&value));
            self.report(message, pattern.span);
        }
    }

    /// A value of type `ty` that no pattern takes. One with a guard may
    /// leave any value to the next.
    fn not_taken(&self, patterns: &[(&Pattern, bool)], ty: &Type) -> Option<Value> {
        let mut open = vec![Value::Any(ty.clone())];
        let mut made = 0;
        'values: while let Some(value) = open.pop() {
            made += 1;
            if made > MOST {
                return None;
            }
            for (pattern, guard) in patterns {
                match self.try_pattern(pattern, &value) {
                    Match::Yes if *guard => {}
                    Match::Yes => continue 'values,
                    Match::No => {}
                    Match::Split(values) => {
                        open.extend(values);
                        continue 'values;
                    }
                    Match::Lost => return None,
                }
            }
            return Some(value);
        }
        None
    }

    fn try_pattern(&self, pattern: &Pattern, value: &Value) -> Match {
        match &pattern.kind {
            PatternKind::Wildcard | PatternKind::Var(_) => return Match::Yes,
            PatternKind::As { pattern, .. } => return self.try_pattern(pattern, value),
            PatternKind::Or(alternatives) => {
                for alternative in alternatives {
                    match self.try_pattern(alternative, value) {
                        Match::No => {}
                        other => return other,
                    }
                }
                return Match::No;
            }
            _ => {}
        }
        if let Value::Any(ty) = value {
            return match self.every(ty) {
                Some(values) => Match::Split(values),
                None => Match::Lost,
            };
        }
        match (&pattern.kind, value) {
            (PatternKind::Unit, Value::Unit) => Match::Yes,
            (PatternKind::Literal(literal), _) => literal_match(literal, value),
            (PatternKind::Range { start, end }, Value::Whole(lo, hi)) => {
                match (whole(start), whole(end)) {
                    (Some(from), Some(to)) => whole_match(from, to, *lo, *hi),
                    _ => Match::Lost,
                }
            }
            (PatternKind::Tuple(patterns), Value::Tuple(parts))
                if patterns.len() == parts.len() =>
            {
                self.parts(patterns.iter().enumerate(), parts, &Value::Tuple)
            }
            (PatternKind::Record(fields), Value::Record(parts)) => {
                let names: Vec<&String> = parts.iter().map(|(name, _)| name).collect();
                let mut asked = Vec::new();
                for field in fields {
                    let Some(at) = names.iter().position(|name| **name == field.name.text) else {
                        return Match::Lost;
                    };
                    if let Some(pattern) = &field.pattern {
                        asked.push((at, pattern));
                    }
                }
                let values: Vec<Value> = parts.iter().map(|(_, value)| value.clone()).collect();
                self.parts(asked.into_iter(), &values, &|values| {
                    Value::Record(names.iter().map(|n| (*n).clone()).zip(values).collect())
                })
            }
            (PatternKind::Constructor { path, args }, Value::Case(name, parts)) => {
                let Some(id) = self.res.uses.get(&path.last().span) else {
                    return Match::Lost;
                };
                if self.res.def(*id).name != *name {
                    return Match::No;
                }
                let args = args.as_deref().unwrap_or_default();
                // `Ok()` is `Ok(())` (D21.4).
                if args.is_empty() && parts.len() == 1 {
                    return Match::Yes;
                }
                if args.len() != parts.len() {
                    return Match::Lost;
                }
                self.parts(args.iter().enumerate(), parts, &|parts| {
                    Value::Case(name.clone(), parts)
                })
            }
            (PatternKind::Array { elements, rest }, Value::Array(known, more, ty)) => {
                if known.len() < elements.len() {
                    if !more {
                        return Match::No;
                    }
                    let mut longer = known.clone();
                    longer.push(Value::Any(ty.clone()));
                    return Match::Split(vec![
                        Value::Array(known.clone(), false, ty.clone()),
                        Value::Array(longer, true, ty.clone()),
                    ]);
                }
                let asked = elements.iter().enumerate();
                let first = self.parts(asked, known, &|known| {
                    Value::Array(known, *more, ty.clone())
                });
                if !matches!(first, Match::Yes) {
                    return first;
                }
                let (taken, others) = known.split_at(elements.len());
                match rest {
                    None if !others.is_empty() => Match::No,
                    None if *more => {
                        let mut longer = known.clone();
                        longer.push(Value::Any(ty.clone()));
                        Match::Split(vec![
                            Value::Array(known.clone(), false, ty.clone()),
                            Value::Array(longer, true, ty.clone()),
                        ])
                    }
                    None => Match::Yes,
                    Some(rest) => {
                        let others = Value::Array(others.to_vec(), *more, ty.clone());
                        match self.try_pattern(rest, &others) {
                            Match::Split(values) => Match::Split(
                                (values.into_iter())
                                    .map(|value| match value {
                                        Value::Array(others, more, ty) => {
                                            Value::Array([taken, &others[..]].concat(), more, ty)
                                        }
                                        other => other,
                                    })
                                    .collect(),
                            ),
                            other => other,
                        }
                    }
                }
            }
            _ => Match::Lost,
        }
    }

    /// Tries each pattern on the part of a value it is for. `whole` makes
    /// the value of its parts again.
    fn parts<'p>(
        &self,
        patterns: impl Iterator<Item = (usize, &'p Pattern)>,
        parts: &[Value],
        whole: &dyn Fn(Vec<Value>) -> Value,
    ) -> Match {
        let mut split = None;
        for (at, pattern) in patterns {
            match self.try_pattern(pattern, &parts[at]) {
                Match::Yes => {}
                // Whatever the parts not known yet are.
                Match::No => return Match::No,
                Match::Lost => return Match::Lost,
                Match::Split(values) => {
                    split.get_or_insert((at, values));
                }
            }
        }
        let Some((at, values)) = split else {
            return Match::Yes;
        };
        Match::Split(
            (values.into_iter())
                .map(|value| {
                    let mut parts = parts.to_vec();
                    parts[at] = value;
                    whole(parts)
                })
                .collect(),
        )
    }

    /// Every value of type `ty`, told apart by its outermost part.
    fn every(&self, ty: &Type) -> Option<Vec<Value>> {
        let any = |ty: &Type| Value::Any(ty.clone());
        let case = |name: &str, parts: Vec<Value>| Value::Case(name.to_string(), parts);
        let seen = self.seen(ty);
        Some(match &seen {
            Type::Tuple(types) => vec![Value::Tuple(types.iter().map(any).collect())],
            Type::Con(TyCon::Unit, _) => vec![Value::Unit],
            Type::Con(TyCon::Bool, _) => vec![Value::Bool(true), Value::Bool(false)],
            // The two halves of a pair in UTF-16 are no chars.
            Type::Con(TyCon::Char, _) => vec![
                Value::Whole(0, 0xD7FF),
                Value::Whole(0xE000, i128::from(u32::from(char::MAX))),
            ],
            Type::Con(TyCon::String | TyCon::Float | TyCon::F32, _) => {
                vec![Value::One(None, Vec::new())]
            }
            Type::Con(TyCon::Array, args) => {
                vec![Value::Array(Vec::new(), true, args[0].clone())]
            }
            Type::Con(TyCon::Option, args) => {
                vec![case("None", Vec::new()), case("Some", vec![any(&args[0])])]
            }
            Type::Con(TyCon::Result, args) => vec![
                case("Ok", vec![any(&args[0])]),
                case("Error", vec![any(&args[1])]),
            ],
            Type::Con(TyCon::Named(_), _) => {
                let (decl, map) = self.declared(&seen)?;
                match &decl.body {
                    DeclBody::Alias(_) => return None,
                    DeclBody::Record(fields) => vec![Value::Record(
                        (fields.iter())
                            .map(|field| {
                                let ty = substitute(&field.ty, &map);
                                let ty = if field.optional { option(ty) } else { ty };
                                (field.name.clone(), Value::Any(ty))
                            })
                            .collect(),
                    )],
                    DeclBody::Variant(ctors) => (ctors.iter())
                        .map(|ctor| {
                            let parts = match &ctor.payload {
                                CtorPayload::None => Vec::new(),
                                CtorPayload::Tuple(types) => (types.iter())
                                    .map(|ty| Value::Any(substitute(ty, &map)))
                                    .collect(),
                                CtorPayload::Record => {
                                    let args = decl.params.iter().map(|v| map[v].clone());
                                    let named = TyCon::Named(ctor.id);
                                    vec![Value::Any(Type::Con(named, args.collect()))]
                                }
                            };
                            case(&ctor.name, parts)
                        })
                        .collect(),
                }
            }
            Type::Con(con, _) => {
                let (lo, hi) = bounds(*con)?;
                vec![Value::Whole(lo, hi)]
            }
            Type::Var(_) | Type::Fun(..) | Type::Error => return None,
        })
    }
}

/// The first and last value of an integer type. Those of `u128` are moved
/// down by half its size, to fit.
fn bounds(con: TyCon) -> Option<(i128, i128)> {
    Some(match con {
        TyCon::I8 => (i8::MIN.into(), i8::MAX.into()),
        TyCon::I16 => (i16::MIN.into(), i16::MAX.into()),
        TyCon::I32 => (i32::MIN.into(), i32::MAX.into()),
        TyCon::Int | TyCon::I64 => (i64::MIN.into(), i64::MAX.into()),
        TyCon::I128 | TyCon::U128 => (i128::MIN, i128::MAX),
        TyCon::U8 => (0, u8::MAX.into()),
        TyCon::U16 => (0, u16::MAX.into()),
        TyCon::U32 => (0, u32::MAX.into()),
        TyCon::U64 => (0, u64::MAX.into()),
        _ => return None,
    })
}

/// The integer or char `literal` is, as [`bounds`] counts them.
fn whole(literal: &Literal) -> Option<i128> {
    match &literal.kind {
        LiteralKind::Char(c) => Some(i128::from(u32::from(*c))),
        LiteralKind::Int {
            negative,
            digits,
            suffix,
        } => {
            let digits = digits.replace('_', "").to_lowercase();
            let (base, digits) = match digits.get(..2) {
                Some("0x") => (16, &digits[2..]),
                Some("0o") => (8, &digits[2..]),
                Some("0b") => (2, &digits[2..]),
                _ => (10, digits.as_str()),
            };
            let size = u128::from_str_radix(digits, base).ok()?;
            if *suffix == Some(hex_syntax::IntSuffix::U128) {
                return Some(size.wrapping_sub(1 << 127) as i128);
            }
            Some(if *negative {
                (size as i128).wrapping_neg()
            } else {
                size as i128
            })
        }
        _ => None,
    }
}

/// Whether the values from `lo` to `hi` are among those from `from` to
/// `to`.
fn whole_match(from: i128, to: i128, lo: i128, hi: i128) -> Match {
    if hi < from || to < lo {
        return Match::No;
    }
    if from <= lo && hi <= to {
        return Match::Yes;
    }
    let mut parts = vec![Value::Whole(lo.max(from), hi.min(to))];
    if lo < from {
        parts.push(Value::Whole(lo, from - 1));
    }
    if to < hi {
        parts.push(Value::Whole(to + 1, hi));
    }
    Match::Split(parts)
}

fn literal_match(literal: &Literal, value: &Value) -> Match {
    let text = match (&literal.kind, value) {
        (LiteralKind::Bool(b), Value::Bool(known)) => {
            return if b == known { Match::Yes } else { Match::No };
        }
        (LiteralKind::Int { .. } | LiteralKind::Char(_), Value::Whole(lo, hi)) => {
            return match whole(literal) {
                Some(n) => whole_match(n, n, *lo, *hi),
                None => Match::Lost,
            };
        }
        (LiteralKind::String(text), Value::One(..)) => text.clone(),
        (
            LiteralKind::Float {
                negative,
                digits,
                suffix,
            },
            Value::One(..),
        ) => {
            let digits = digits.replace('_', "");
            let number = match suffix {
                Some(FloatSuffix::F32) => digits.parse::<f32>().map(f64::from),
                None => digits.parse::<f64>(),
            };
            match number {
                // `-0.0` is `0.0` (§8).
                Ok(0.0) => "0".to_string(),
                Ok(n) if *negative => format!("-{n}"),
                Ok(n) => n.to_string(),
                Err(_) => return Match::Lost,
            }
        }
        _ => return Match::Lost,
    };
    match value {
        Value::One(Some(known), _) if *known == text => Match::Yes,
        Value::One(Some(_), _) => Match::No,
        Value::One(None, not) if not.contains(&text) => Match::No,
        Value::One(None, not) => {
            let mut others = not.clone();
            others.push(text.clone());
            Match::Split(vec![
                Value::One(Some(text), Vec::new()),
                Value::One(None, others),
            ])
        }
        _ => Match::Lost,
    }
}

fn show(value: &Value) -> String {
    let all = |values: &[Value]| values.iter().map(show).collect::<Vec<_>>().join(", ");
    match value {
        Value::Any(_) | Value::One(None, _) => "_".to_string(),
        Value::Unit => "()".to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Whole(lo, hi) if lo == hi => lo.to_string(),
        Value::Whole(lo, hi) => format!("{lo}..{hi}"),
        Value::One(Some(text), _) => text.clone(),
        Value::Tuple(parts) => format!("({})", all(parts)),
        Value::Record(fields) => {
            let shown: Vec<String> = (fields.iter())
                .map(|(name, value)| format!("{name}: {}", show(value)))
                .collect();
            format!("{{{}}}", shown.join(", "))
        }
        Value::Case(name, parts) if parts.is_empty() => name.clone(),
        Value::Case(name, parts) => format!("{name}({})", all(parts)),
        Value::Array(known, more, _) => match (known.is_empty(), more) {
            (_, false) => format!("[{}]", all(known)),
            (true, true) => "[...]".to_string(),
            (false, true) => format!("[{}, ...]", all(known)),
        },
    }
}
