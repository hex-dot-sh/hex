//! The decimal text of a `float` and the case of a text, by the page: what
//! Rust has for them is 40 KB of code and tables. And what is looked for in
//! a text, as simply as can be: `str::find` brings a search that is fast
//! for the worst of texts, and messages with tables of Unicode for its own
//! mistakes, which together are 6 KB (D415).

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
    find_from(whole, part, 0)
}

/// The first `part` in `whole` that starts at `from` or later. As both are
/// UTF-8, it starts and ends between characters.
fn find_from(whole: &str, part: &str, from: usize) -> Option<usize> {
    let (whole, part) = (whole.as_bytes(), part.as_bytes());
    let Some((first, rest)) = part.split_first() else {
        return Some(from);
    };
    let mut at = from;
    loop {
        at += memchr::memchr(*first, whole.get(at..)?)?;
        if whole.get(at + 1..)?.starts_with(rest) {
            return Some(at);
        }
        at += 1;
    }
}

pub fn find_last(whole: &str, part: &str) -> Option<usize> {
    let (whole, part) = (whole.as_bytes(), part.as_bytes());
    let last = whole.len().checked_sub(part.len())?;
    (0..=last).rfind(|at| whole[*at..].starts_with(part))
}

pub fn places<'a>(whole: &'a str, part: &'a str) -> impl Iterator<Item = usize> + 'a {
    let mut next = Some(0);
    std::iter::from_fn(move || {
        let at = find_from(whole, part, next?)?;
        next = match part.len() {
            // To the next character, or past the end.
            0 => (whole.as_bytes().get(at)).map(|b| at + width(*b)),
            length => Some(at + length),
        };
        Some(at)
    })
}

/// How many bytes the character has that begins with `first`.
fn width(first: u8) -> usize {
    match first {
        0..0x80 => 1,
        0x80..0xe0 => 2,
        0xe0..0xf0 => 3,
        _ => 4,
    }
}

/// `text[from..to]`, whose bounds are where a part was found.
fn between(text: &str, from: usize, to: usize) -> &str {
    let bytes = text.as_bytes().get(from..to).unwrap_or_default();
    // SAFETY: a part that is UTF-8 starts and ends between characters.
    unsafe { std::str::from_utf8_unchecked(bytes) }
}

pub fn split<'a>(whole: &'a str, separator: &'a str) -> impl Iterator<Item = &'a str> + 'a {
    let mut start = Some(0);
    std::iter::from_fn(move || {
        let from = start?;
        let found = find_from(whole, separator, from);
        start = found.map(|at| at + separator.len());
        Some(between(whole, from, found.unwrap_or(whole.len())))
    })
}

pub fn replace(whole: &str, part: &str, with: &str, all: bool) -> String {
    let mut out = String::with_capacity(whole.len() + with.len());
    let mut last = 0;
    for at in places(whole, part).take(if all { usize::MAX } else { 1 }) {
        out.push_str(between(whole, last, at));
        out.push_str(with);
        last = at + part.len();
    }
    out.push_str(between(whole, last, whole.len()));
    out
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
