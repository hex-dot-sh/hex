//! Range checks for number literals (§2). A `-` written directly before a
//! literal makes it a negative literal, so `-128i8` fits (D21.11).

use hex_syntax::{Diagnostic, FloatSuffix, IntSuffix, Span};

use crate::exhaustive::Domain;

/// An integer type: its name, width, signedness, and the suffix that
/// writes it (none for `int`).
struct IntType {
    name: &'static str,
    bits: u32,
    signed: bool,
    suffix: &'static str,
}

const INT_TYPES: [IntType; 11] = [
    int("i8", 8, true),
    int("i16", 16, true),
    int("i32", 32, true),
    IntType {
        name: "int",
        bits: 64,
        signed: true,
        suffix: "",
    },
    int("i64", 64, true),
    int("i128", 128, true),
    int("u8", 8, false),
    int("u16", 16, false),
    int("u32", 32, false),
    int("u64", 64, false),
    int("u128", 128, false),
];

const fn int(name: &'static str, bits: u32, signed: bool) -> IntType {
    IntType {
        name,
        bits,
        signed,
        suffix: name,
    }
}

impl IntType {
    fn fits(&self, negative: bool, magnitude: u128) -> bool {
        match (self.signed, negative) {
            (true, true) => magnitude <= 1u128 << (self.bits - 1),
            (true, false) => magnitude < 1u128 << (self.bits - 1),
            (false, true) => magnitude == 0,
            (false, false) => self.bits == 128 || magnitude < 1u128 << self.bits,
        }
    }

    fn range(&self) -> String {
        if self.signed {
            let (min, max) = match self.bits {
                128 => (i128::MIN, i128::MAX),
                bits => (-(1i128 << (bits - 1)), (1i128 << (bits - 1)) - 1),
            };
            format!("from {min} to {max}")
        } else {
            let max = match self.bits {
                128 => u128::MAX,
                bits => (1u128 << bits) - 1,
            };
            format!("from 0 to {max}")
        }
    }
}

fn int_type(suffix: Option<IntSuffix>) -> &'static IntType {
    let name = suffix.map_or("int", |s| s.as_str());
    INT_TYPES
        .iter()
        .find(|t| t.name == name)
        .expect("every suffix is a type")
}

/// The value of the integer literal `digits`: `None` when malformed (the
/// lexer reported it), `Some(None)` when too large for any type.
pub fn int_magnitude(digits: &str) -> Option<Option<u128>> {
    let clean: String = digits.chars().filter(|c| *c != '_').collect();
    let (radix, body) = match clean.get(..2) {
        Some("0x") => (16, &clean[2..]),
        Some("0o") => (8, &clean[2..]),
        Some("0b") => (2, &clean[2..]),
        _ => (10, clean.as_str()),
    };
    if body.is_empty() || !body.chars().all(|c| c.is_digit(radix)) {
        return None;
    }
    Some(u128::from_str_radix(body, radix).ok())
}

/// The values of the integer type a literal with `suffix` has.
pub fn int_domain(suffix: Option<IntSuffix>) -> Domain {
    let ty = int_type(suffix);
    Domain::int(ty.bits, ty.signed)
}

/// The value of a float literal, with NaN and `-0.0` made canonical so
/// equal values (§8) have equal keys.
pub fn float_key(digits: &str, suffix: Option<FloatSuffix>, negative: bool) -> Option<u64> {
    let clean: String = digits.chars().filter(|c| *c != '_').collect();
    let value: f64 = clean.parse().ok()?;
    let value = match suffix {
        Some(FloatSuffix::F32) => f64::from(value as f32),
        None => value,
    };
    let value = if negative { -value } else { value };
    Some(if value.is_nan() {
        f64::NAN.to_bits()
    } else if value == 0.0 {
        0
    } else {
        value.to_bits()
    })
}

/// An error if the integer literal `digits` (as written, without its
/// suffix) does not fit its type. `span` covers the `-` when `negative`.
pub fn check_int(
    digits: &str,
    suffix: Option<IntSuffix>,
    negative: bool,
    span: Span,
) -> Option<Diagnostic> {
    let ty = int_type(suffix);
    let name = ty.name;
    // A malformed literal was already reported by the lexer.
    let magnitude = int_magnitude(digits)?;
    if magnitude.is_some_and(|m| ty.fits(negative, m)) {
        return None;
    }
    let sign = if negative { "-" } else { "" };
    let wider = magnitude.and_then(|m| {
        INT_TYPES
            .iter()
            .filter(|t| t.name != "i64")
            .filter(|t| {
                if negative && !ty.signed {
                    t.signed && t.bits >= ty.bits
                } else {
                    t.signed == ty.signed && t.bits > ty.bits
                }
            })
            .find(|t| t.fits(negative, m))
    });
    let (message, label) = if negative && !ty.signed {
        (
            format!("`{name}` cannot be negative"),
            "this literal is negative".to_string(),
        )
    } else {
        (
            format!("integer literal out of range for `{name}`"),
            format!("`{name}` holds values {}", ty.range()),
        )
    };
    let help = match wider {
        Some(t) if negative && !ty.signed => {
            format!("use a signed type, such as `{sign}{digits}{}`", t.suffix)
        }
        Some(t) => format!("use a wider type, such as `{sign}{digits}{}`", t.suffix),
        None => "no integer type can hold this value".to_string(),
    };
    Some(
        Diagnostic::error(message, span)
            .with_label(label)
            .with_help(help),
    )
}

/// An error if the float literal `digits` is too large for its type: it
/// would round to infinity.
pub fn check_float(digits: &str, suffix: Option<FloatSuffix>, span: Span) -> Option<Diagnostic> {
    let clean: String = digits.chars().filter(|c| *c != '_').collect();
    let as_f64: f64 = clean.parse().ok()?;
    let (name, largest, infinite) = match suffix {
        None => ("float", "1.8e308", as_f64.is_infinite()),
        Some(FloatSuffix::F32) => {
            let as_f32: f32 = clean.parse().ok()?;
            ("f32", "3.4e38", as_f32.is_infinite())
        }
    };
    if !infinite {
        return None;
    }
    let help = if suffix.is_some() && as_f64.is_finite() {
        format!("use `float`, written `{digits}`")
    } else {
        "no float type can hold this value".to_string()
    };
    Some(
        Diagnostic::error(format!("float literal out of range for `{name}`"), span)
            .with_label(format!("the largest `{name}` is about {largest}"))
            .with_help(help),
    )
}
