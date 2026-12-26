//! The decimal text of a `float` and the case of a text, by the page: what
//! Rust has for them is 40 KB of code and tables.

use crate::host::Digits;

/// D6's form of `x`, the shortest that reads back as it.
pub fn shown(x: f64) -> String {
    if x.is_nan() {
        return "NaN".to_string();
    }
    if x.is_infinite() {
        return js_string(x);
    }
    // The page writes no sign for `-0.0`.
    let sign = if x.is_sign_negative() { "-" } else { "" };
    let digits = crate::host::digits(x.abs(), Digits::Exponential, -1);
    crate::show::shortest(sign, &digits)
}

pub fn parse(text: &str) -> Option<f64> {
    // What a `float` may be written as is less than what the page reads:
    // digits with one point, and an exponent, which has digits.
    let unsigned = text.strip_prefix(['+', '-']).unwrap_or(text);
    let (number, exponent) = match unsigned.split_once(['e', 'E']) {
        Some((number, exponent)) => (
            number,
            exponent.strip_prefix(['+', '-']).unwrap_or(exponent),
        ),
        None => (unsigned, "0"),
    };
    let (int, fraction) = number.split_once('.').unwrap_or((number, ""));
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    let valid = digits(int) && digits(fraction) && digits(exponent);
    if !valid || int.len() + fraction.len() == 0 || exponent.is_empty() {
        return None;
    }
    Some(crate::host::number(text))
}

pub fn upper(text: &str) -> String {
    if text.is_ascii() {
        return text.to_ascii_uppercase();
    }
    crate::host::in_case(text, true)
}

pub fn lower(text: &str) -> String {
    if text.is_ascii() {
        return text.to_ascii_lowercase();
    }
    crate::host::in_case(text, false)
}

pub fn find(whole: &str, part: &str) -> Option<usize> {
    // Not `memmem`, a second search beside the one of `split` and
    // `replace`.
    whole.find(part)
}

pub fn js_string(x: f64) -> String {
    crate::host::digits(x, Digits::Shortest, -1)
}

pub fn to_fixed(x: f64, places: usize) -> String {
    crate::host::digits(x, Digits::Fixed, places as i32)
}

pub fn to_precision(x: f64, precision: usize) -> String {
    crate::host::digits(x, Digits::Precision, precision as i32)
}

pub fn to_exponential(x: f64, places: Option<usize>) -> String {
    let places = places.map_or(-1, |places| places as i32);
    crate::host::digits(x, Digits::Exponential, places)
}
