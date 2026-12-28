//! The decimal text of a `float`, both ways, the case of a text and what
//! is looked for in one: in a browser from `wasm/decimal.rs`, where the
//! code and the tables of Rust for it would be a tenth of a small program.

/// D6's form of `x`, the shortest that reads back as it.
pub fn shown(x: f64) -> String {
    crate::show::float_text(format!("{x:?}"))
}

/// The number that `text` writes: digits with a point, a sign and an
/// exponent, each optional.
pub fn parse(text: &str) -> Option<f64> {
    text.parse().ok()
}

/// Unicode's full mapping: `ß` is `SS`.
pub fn upper(text: &str) -> String {
    text.to_uppercase()
}

/// With a final sigma as `ς`.
pub fn lower(text: &str) -> String {
    text.to_lowercase()
}

/// The byte offset of the first `part` in `whole`.
pub fn find(whole: &str, part: &str) -> Option<usize> {
    // `memmem`, which looks for the rarest bytes of the part with vector
    // instructions. It finds the same place as `find`: the first one, and
    // the empty part at 0. A valid UTF-8 part found in valid UTF-8 starts
    // at a character boundary (T254).
    memchr::memmem::find(whole.as_bytes(), part.as_bytes())
}

/// The byte offset of the last `part` in `whole`.
pub fn find_last(whole: &str, part: &str) -> Option<usize> {
    whole.rfind(part)
}

/// Where each `part` in `whole` starts, one after the end of another; an
/// empty part is at every character boundary.
pub fn places<'a>(whole: &'a str, part: &'a str) -> impl Iterator<Item = usize> + 'a {
    whole.match_indices(part).map(|(at, _)| at)
}

/// `whole` between each `separator`, which is not empty.
pub fn split<'a>(whole: &'a str, separator: &'a str) -> impl Iterator<Item = &'a str> + 'a {
    whole.split(separator)
}

/// `whole` with `with` in place of every `part`, or only of the first.
pub fn replace(whole: &str, part: &str, with: &str, all: bool) -> String {
    match all {
        true => whole.replace(part, with),
        false => whole.replacen(part, with, 1),
    }
}

/// The exact decimal value of `x`, which must be finite and not negative:
/// its integer digits and 1100 fractional digits, enough for any `f64`
/// (the smallest subnormal has 1074).
fn exact(x: f64) -> (String, String) {
    let text = format!("{x:.1100}");
    let (int, frac) = text.split_once('.').expect("a point");
    (int.to_string(), frac.to_string())
}

/// Adds one to the decimal digits, carrying; `true` when a digit was added
/// in front (`99` becomes `100`).
fn carry(digits: &mut [u8]) -> bool {
    for d in digits.iter_mut().rev() {
        if *d == b'9' {
            *d = b'0';
        } else {
            *d += 1;
            return false;
        }
    }
    true
}

/// The significant digits of the exact value of `x` (finite, positive),
/// rounded to `count` digits with ties away from zero as JS does, and the
/// power of ten of the first digit.
fn significant(x: f64, count: usize) -> (Vec<u8>, i32) {
    let (int, frac) = exact(x);
    let all: Vec<u8> = int.bytes().chain(frac.bytes()).collect();
    let first = all
        .iter()
        .position(|d| *d != b'0')
        .expect("a non-zero value");
    let mut exponent = int.len() as i32 - 1 - first as i32;
    let mut digits: Vec<u8> = all[first..].iter().take(count).copied().collect();
    digits.resize(count, b'0');
    let next = all.get(first + count).copied().unwrap_or(b'0');
    if next >= b'5' && carry(&mut digits) {
        digits.insert(0, b'1');
        digits.truncate(count);
        exponent += 1;
    }
    (digits, exponent)
}

/// `NaN`, `Infinity` and `-Infinity`, as JS writes them.
fn special(x: f64) -> Option<String> {
    if x.is_nan() {
        Some("NaN".to_string())
    } else if x.is_infinite() {
        Some(if x > 0.0 { "Infinity" } else { "-Infinity" }.to_string())
    } else {
        None
    }
}

/// JS's `Number.prototype.toString()` for `x`: the shortest digits that
/// read back as `x`, in fixed notation from 1e-7 to 1e21 and in
/// exponential notation outside it.
pub fn js_string(x: f64) -> String {
    if let Some(text) = special(x) {
        return text;
    }
    if x == 0.0 {
        return "0".to_string();
    }
    let sign = if x < 0.0 { "-" } else { "" };
    let shortest = format!("{:e}", x.abs());
    let (mantissa, exponent) = shortest.split_once('e').expect("an exponent");
    let digits: String = mantissa.chars().filter(|c| *c != '.').collect();
    let k = digits.len() as i32;
    let n = exponent.parse::<i32>().expect("a number") + 1;
    let body = if k <= n && n <= 21 {
        format!("{digits}{}", "0".repeat((n - k) as usize))
    } else if 0 < n && n <= 21 {
        format!("{}.{}", &digits[..n as usize], &digits[n as usize..])
    } else if -6 < n && n <= 0 {
        format!("0.{}{digits}", "0".repeat((-n) as usize))
    } else {
        let e = n - 1;
        let sign = if e < 0 { '-' } else { '+' };
        let rest = if k > 1 {
            format!(".{}", &digits[1..])
        } else {
            String::new()
        };
        format!("{}{rest}e{sign}{}", &digits[..1], e.abs())
    };
    format!("{sign}{body}")
}

pub fn to_fixed(x: f64, places: usize) -> String {
    if let Some(text) = special(x) {
        return text;
    }
    if x.abs() >= 1e21 {
        return js_string(x);
    }
    let sign = if x < 0.0 { "-" } else { "" };
    let (int, frac) = exact(x.abs());
    let mut digits: Vec<u8> = int.bytes().chain(frac.bytes().take(places)).collect();
    if frac.as_bytes()[places] >= b'5' && carry(&mut digits) {
        digits.insert(0, b'1');
    }
    let point = digits.len() - places;
    let text = String::from_utf8(digits).expect("digits");
    if places == 0 {
        format!("{sign}{text}")
    } else {
        format!("{sign}{}.{}", &text[..point], &text[point..])
    }
}

pub fn to_precision(x: f64, precision: usize) -> String {
    if let Some(text) = special(x) {
        return text;
    }
    let sign = if x < 0.0 { "-" } else { "" };
    let (digits, exponent) = if x == 0.0 {
        (vec![b'0'; precision], 0)
    } else {
        significant(x.abs(), precision)
    };
    let digits = String::from_utf8(digits).expect("digits");
    let p = precision as i32;
    let body = if exponent < -6 || exponent >= p {
        let e_sign = if exponent < 0 { '-' } else { '+' };
        let rest = if precision > 1 {
            format!(".{}", &digits[1..])
        } else {
            String::new()
        };
        format!("{}{rest}e{e_sign}{}", &digits[..1], exponent.abs())
    } else if exponent >= 0 {
        let int = (exponent + 1) as usize;
        if int < precision {
            format!("{}.{}", &digits[..int], &digits[int..])
        } else {
            digits
        }
    } else {
        format!("0.{}{digits}", "0".repeat((-exponent - 1) as usize))
    };
    format!("{sign}{body}")
}

pub fn to_exponential(x: f64, places: Option<usize>) -> String {
    if let Some(text) = special(x) {
        return text;
    }
    let sign = if x < 0.0 { "-" } else { "" };
    let (digits, exponent) = match (x == 0.0, places) {
        (true, places) => (vec![b'0'; places.unwrap_or(0) + 1], 0),
        (false, Some(places)) => significant(x.abs(), places + 1),
        (false, None) => {
            let shortest = format!("{:e}", x.abs());
            let (mantissa, exponent) = shortest.split_once('e').expect("an exponent");
            let digits = mantissa.bytes().filter(|c| *c != b'.').collect();
            (digits, exponent.parse().expect("a number"))
        }
    };
    let digits = String::from_utf8(digits).expect("digits");
    let rest = if digits.len() > 1 {
        format!(".{}", &digits[1..])
    } else {
        String::new()
    };
    let e_sign = if exponent < 0 { '-' } else { '+' };
    format!("{sign}{}{rest}e{e_sign}{}", &digits[..1], exponent.abs())
}
