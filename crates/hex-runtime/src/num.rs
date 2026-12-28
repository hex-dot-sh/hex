//! Number operations that have no single machine instruction, and the
//! parts of `Int`, `Float`, `F32`, `Math` and `Char` the stdlib cannot
//! write in Hex (D12, T47, T149, T150).

use crate::object::Header;
use crate::string::bytes;

/// `%` on `float`: the remainder of division truncated toward zero, so it
/// has the sign of `a`, as for integers (D17).
#[no_mangle]
pub extern "C" fn hex_float_rem(a: f64, b: f64) -> f64 {
    a % b
}

/// `%` on `f32`.
#[no_mangle]
pub extern "C" fn hex_f32_rem(a: f32, b: f32) -> f32 {
    a % b
}

hex_ffi::wide_abi! {
    /// `/` on `i128`, which Cranelift has no instruction for. The compiled
    /// code has already checked for zero and `MIN / -1` (D17).
    #[no_mangle]
    pub extern "C" fn hex_i128_div(a: i128, b: i128) -> i128 {
        a.wrapping_div(b)
    }
}

hex_ffi::wide_abi! {
    /// `%` on `i128`, with the sign of `a`.
    #[no_mangle]
    pub extern "C" fn hex_i128_rem(a: i128, b: i128) -> i128 {
        a.wrapping_rem(b)
    }
}

hex_ffi::wide_abi! {
    /// `/` on `u128`.
    #[no_mangle]
    pub extern "C" fn hex_u128_div(a: u128, b: u128) -> u128 {
        a / b
    }
}

hex_ffi::wide_abi! {
    /// `%` on `u128`.
    #[no_mangle]
    pub extern "C" fn hex_u128_rem(a: u128, b: u128) -> u128 {
        a % b
    }
}

hex_ffi::wide_abi! {
    /// Whether `a * b` overflows `i128`; Cranelift checks only up to 64 bits.
    #[no_mangle]
    pub extern "C" fn hex_i128_mul_overflows(a: i128, b: i128) -> bool {
        a.checked_mul(b).is_none()
    }
}

hex_ffi::wide_abi! {
    /// Whether `a * b` overflows `u128`.
    #[no_mangle]
    pub extern "C" fn hex_u128_mul_overflows(a: u128, b: u128) -> bool {
        a.checked_mul(b).is_none()
    }
}

/// The `float` that `text` writes: a decimal number with an optional sign
/// and exponent, or `NaN`, `Infinity` and `-Infinity` as Show writes them
/// (D6).
fn float(text: &[u8]) -> Option<f64> {
    let text = std::str::from_utf8(text).ok()?;
    match text {
        "NaN" => Some(f64::NAN),
        "Infinity" | "+Infinity" => Some(f64::INFINITY),
        "-Infinity" => Some(f64::NEG_INFINITY),
        // Rust also reads `inf` and `nan` in any case, which Hex does not.
        _ if text
            .bytes()
            .any(|b| b.is_ascii_alphabetic() && !matches!(b, b'e' | b'E')) =>
        {
            None
        }
        _ => text.parse().ok(),
    }
}

/// The integer `text` writes in base `radix` (2 to 36) for a type of
/// `bits` bits and sign `signed` (T149): digits of the radix in either
/// case, with an optional `+`, or `-` for a signed type, and nothing else.
/// The value comes as the bits of an `i128`, which the compiled code cuts
/// down to the type: a negative number sign-extended, a large `u128` with
/// its bits kept.
fn integer(text: &[u8], radix: i64, bits: i64, signed: bool) -> Option<i128> {
    let (negative, digits) = match text.split_first() {
        Some((b'-', rest)) if signed => (true, rest),
        Some((b'+', rest)) => (false, rest),
        _ => (false, text),
    };
    if digits.is_empty() || !(2..=36).contains(&radix) {
        return None;
    }
    let bits = bits as u32;
    let limit = match (signed, negative) {
        (true, false) => (1u128 << (bits - 1)) - 1,
        (true, true) => 1u128 << (bits - 1),
        (false, _) if bits == 128 => u128::MAX,
        (false, _) => (1u128 << bits) - 1,
    };
    // Up to 64 bits the digits add up in a `u64`, which no division or
    // `u128` multiplication slows down (T254); a number too big for it
    // is too big for the type as well.
    let magnitude = if bits <= 64 {
        u128::from(magnitude64(digits, radix as u32)?)
    } else {
        let mut magnitude: u128 = 0;
        for &byte in digits {
            let digit = (byte as char).to_digit(radix as u32)?;
            magnitude = magnitude
                .checked_mul(radix as u128)?
                .checked_add(u128::from(digit))?;
        }
        magnitude
    };
    if magnitude > limit {
        return None;
    }
    Some(if negative {
        (magnitude as i128).wrapping_neg()
    } else {
        magnitude as i128
    })
}

/// The number that `digits` (not empty) write in `radix`, or `None` for a
/// byte that is no digit of it or a number past `u64::MAX`.
fn magnitude64(digits: &[u8], radix: u32) -> Option<u64> {
    let mut magnitude: u64 = 0;
    if radix == 10 {
        // At most 19 digits cannot pass `u64::MAX`.
        let few = digits.len() <= 19;
        for &byte in digits {
            let digit = byte.wrapping_sub(b'0');
            if digit > 9 {
                return None;
            }
            magnitude = if few {
                magnitude * 10 + u64::from(digit)
            } else {
                magnitude.checked_mul(10)?.checked_add(u64::from(digit))?
            };
        }
    } else {
        for &byte in digits {
            let digit = (byte as char).to_digit(radix)?;
            magnitude = magnitude
                .checked_mul(u64::from(radix))?
                .checked_add(u64::from(digit))?;
        }
    }
    Some(magnitude)
}

/// What [`hex_int_parse`] returns for a text that is no number of the
/// type: below every value of a type of up to 64 bits.
const NOT_A_NUMBER: i128 = i128::MIN;

hex_ffi::wide_abi! {
    /// `Int.parse` and the other integer types of up to 64 bits in one call
    /// (T254): the value as the bits of an `i128`, as [`hex_int_parsed`] gives
    /// it, or [`NOT_A_NUMBER`] when [`hex_int_parses`] would be false.
    ///
    /// # Safety
    ///
    /// `text` must be a live string.
    #[no_mangle]
    pub unsafe extern "C" fn hex_int_parse(
        text: *const Header,
        radix: i64,
        bits: i64,
        signed: bool,
    ) -> i128 {
        integer(bytes(&text), radix, bits, signed).unwrap_or(NOT_A_NUMBER)
    }
}

/// Whether `text` is a number for `parse` of the integer type of `bits`
/// bits and sign `signed`, in base `radix`.
///
/// # Safety
///
/// `text` must be a live string.
#[no_mangle]
pub unsafe extern "C" fn hex_int_parses(
    text: *const Header,
    radix: i64,
    bits: i64,
    signed: bool,
) -> bool {
    integer(bytes(&text), radix, bits, signed).is_some()
}

hex_ffi::wide_abi! {
    /// The value of `text`, for which [`hex_int_parses`] holds, as the bits of
    /// an `i128`.
    ///
    /// # Safety
    ///
    /// `text` must be a live string.
    #[no_mangle]
    pub unsafe extern "C" fn hex_int_parsed(
        text: *const Header,
        radix: i64,
        bits: i64,
        signed: bool,
    ) -> i128 {
        integer(bytes(&text), radix, bits, signed).unwrap_or(0)
    }
}

hex_ffi::wide_abi! {
    /// The text of an integer in base `radix` (2 to 36), with lowercase
    /// digits as JavaScript writes them: `value` is sign-extended for a signed
    /// type, and its bits are a `u128` otherwise.
    #[no_mangle]
    pub extern "C" fn hex_int_format(value: i128, radix: i64, signed: bool) -> *mut Header {
        let negative = signed && value < 0;
        let magnitude = if negative {
            value.unsigned_abs()
        } else {
            value as u128
        };
        let radix = radix.clamp(2, 36) as u32;
        // 128 digits of base 2, and a sign.
        let mut buffer = [0u8; 129];
        let mut at = buffer.len();
        if let Ok(mut rest) = u64::try_from(magnitude) {
            // Up to 64 bits, with no `u128` division and no vector (T254).
            if radix == 10 {
                while rest >= 100 {
                    let pair = (rest % 100) as usize * 2;
                    rest /= 100;
                    at -= 2;
                    buffer[at..at + 2].copy_from_slice(&PAIRS[pair..pair + 2]);
                }
                if rest >= 10 {
                    at -= 2;
                    buffer[at..at + 2]
                        .copy_from_slice(&PAIRS[rest as usize * 2..rest as usize * 2 + 2]);
                } else {
                    at -= 1;
                    buffer[at] = b'0' + rest as u8;
                }
            } else {
                let radix = u64::from(radix);
                loop {
                    at -= 1;
                    buffer[at] = DIGITS[(rest % radix) as usize];
                    rest /= radix;
                    if rest == 0 {
                        break;
                    }
                }
            }
        } else {
            let radix = u128::from(radix);
            let mut rest = magnitude;
            loop {
                at -= 1;
                buffer[at] = DIGITS[(rest % radix) as usize];
                rest /= radix;
                if rest == 0 {
                    break;
                }
            }
        }
        if negative {
            at -= 1;
            buffer[at] = b'-';
        }
        unsafe { crate::string::hex_string_new(buffer[at..].as_ptr(), (buffer.len() - at) as u64) }
    }
}

/// The digits of every radix up to 36, lowercase as JavaScript writes them.
const DIGITS: &[u8; 36] = b"0123456789abcdefghijklmnopqrstuvwxyz";

/// The decimal text of 0 to 99, two bytes each.
const PAIRS: &[u8; 200] = b"0001020304050607080910111213141516171819\
2021222324252627282930313233343536373839\
4041424344454647484950515253545556575859\
6061626364656667686970717273747576777879\
8081828384858687888990919293949596979899";

/// Whether `text` is a `float` for `Float.parse`.
///
/// # Safety
///
/// `text` must be a live string.
#[no_mangle]
pub unsafe extern "C" fn hex_float_is_decimal(text: *const Header) -> bool {
    float(bytes(&text)).is_some()
}

/// The value of `text`, for which [`hex_float_is_decimal`] holds.
///
/// # Safety
///
/// `text` must be a live string.
#[no_mangle]
pub unsafe extern "C" fn hex_float_from_decimal(text: *const Header) -> f64 {
    float(bytes(&text)).unwrap_or(f64::NAN)
}

/// `==` as IEEE 754 has it: NaN equals nothing, itself included.
#[no_mangle]
pub extern "C" fn hex_float_ieee_equal(a: f64, b: f64) -> bool {
    a == b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remainder_has_the_sign_of_the_dividend() {
        assert_eq!(hex_float_rem(-7.5, 2.0), -1.5);
        assert_eq!(hex_f32_rem(7.5, -2.0), 1.5);
        assert!(hex_float_rem(1.0, 0.0).is_nan());
    }

    #[test]
    fn decimals_with_a_sign() {
        assert_eq!(integer(b"42", 10, 64, true), Some(42));
        assert_eq!(integer(b"-7", 10, 64, true), Some(-7));
        assert_eq!(integer(b"+7", 10, 64, true), Some(7));
        assert_eq!(
            integer(b"-9223372036854775808", 10, 64, true),
            Some(i128::from(i64::MIN))
        );
        for bad in [
            &b""[..],
            b"-",
            b"1_000",
            b" 1",
            b"1.0",
            b"0x10",
            b"9223372036854775808",
        ] {
            assert_eq!(integer(bad, 10, 64, true), None, "{bad:?}");
        }
    }

    #[test]
    fn floats_as_show_writes_them() {
        assert_eq!(float(b"1.5"), Some(1.5));
        assert_eq!(float(b"-2e3"), Some(-2000.0));
        assert_eq!(float(b"7"), Some(7.0));
        assert_eq!(float(b"-Infinity"), Some(f64::NEG_INFINITY));
        assert!(float(b"NaN").is_some_and(f64::is_nan));
        for bad in [&b""[..], b"inf", b"nan", b"1.0f32", b"abc", b" 1"] {
            assert_eq!(float(bad), None, "{bad:?}");
        }
        assert!(!hex_float_ieee_equal(f64::NAN, f64::NAN));
        assert!(hex_float_ieee_equal(0.0, -0.0));
        assert_eq!(hex_math_sqrt(9.0), 3.0);
    }

    #[test]
    fn integers_parse_in_every_radix_and_width() {
        assert_eq!(integer(b"42", 10, 64, true), Some(42));
        assert_eq!(integer(b"-ff", 16, 64, true), Some(-255));
        assert_eq!(integer(b"FF", 16, 8, false), Some(255));
        assert_eq!(integer(b"+z", 36, 32, true), Some(35));
        assert_eq!(integer(b"1010", 2, 8, true), Some(10));
        // Out of range, a digit of another radix, signs, empty, junk.
        assert_eq!(integer(b"256", 10, 8, false), None);
        assert_eq!(integer(b"128", 10, 8, true), None);
        assert_eq!(integer(b"-128", 10, 8, true), Some(-128));
        assert_eq!(integer(b"-1", 10, 8, false), None);
        assert_eq!(integer(b"2", 2, 64, true), None);
        assert_eq!(integer(b"-", 10, 64, true), None);
        assert_eq!(integer(b"", 10, 64, true), None);
        assert_eq!(integer(b"42px", 10, 64, true), None);
        assert_eq!(integer(b" 4", 10, 64, true), None);
        // The ends of the widest types.
        let max = u128::MAX.to_string();
        assert_eq!(integer(max.as_bytes(), 10, 128, false), Some(-1));
        let min = i128::MIN.to_string();
        assert_eq!(integer(min.as_bytes(), 10, 128, true), Some(i128::MIN));
        assert_eq!(integer(b"9223372036854775808", 10, 64, true), None);
    }

    /// The text of `n` in `radix` by the plain way: one `u128` division
    /// per digit, as before T254.
    fn reference(value: i128, radix: u32, signed: bool) -> String {
        let negative = signed && value < 0;
        let mut magnitude = if negative {
            value.unsigned_abs()
        } else {
            value as u128
        };
        let mut digits = Vec::new();
        loop {
            let digit = (magnitude % u128::from(radix)) as u32;
            digits.push(char::from_digit(digit, radix).expect("a digit") as u8);
            magnitude /= u128::from(radix);
            if magnitude == 0 {
                break;
            }
        }
        if negative {
            digits.push(b'-');
        }
        digits.reverse();
        String::from_utf8(digits).unwrap()
    }

    #[test]
    fn the_fast_formatting_writes_what_the_plain_one_does() {
        let _lock = crate::object::test_lock();
        let mut values = vec![0i128, 1, 9, 10, 11, 99, 100, 101, 999, 1000, 12345];
        for edge in [
            i128::from(i64::MAX),
            i128::from(i64::MIN),
            i128::from(u64::MAX),
            i128::from(u64::MAX) + 1, // one past the 64-bit path
            i128::MAX,
            i128::MIN,
        ] {
            values.extend([edge.wrapping_sub(1), edge, edge.wrapping_add(1)]);
        }
        let mut x: i128 = 1;
        for _ in 0..120 {
            x = x.wrapping_mul(3).wrapping_add(7919);
            values.push(x);
            values.push(-x);
        }
        for &value in &values {
            for radix in [2u32, 3, 8, 10, 16, 36] {
                for signed in [true, false] {
                    assert_eq!(
                        text(value, i64::from(radix), signed),
                        reference(value, radix, signed),
                        "{value} in base {radix}, signed {signed}"
                    );
                }
            }
        }
    }

    /// `integer` as it was before T254: every width adds up in a `u128`.
    fn integer_wide(text: &[u8], radix: i64, bits: i64, signed: bool) -> Option<i128> {
        let (negative, digits) = match text.split_first() {
            Some((b'-', rest)) if signed => (true, rest),
            Some((b'+', rest)) => (false, rest),
            _ => (false, text),
        };
        if digits.is_empty() || !(2..=36).contains(&radix) {
            return None;
        }
        let mut magnitude: u128 = 0;
        for &byte in digits {
            let digit = (byte as char).to_digit(radix as u32)?;
            magnitude = magnitude
                .checked_mul(radix as u128)?
                .checked_add(u128::from(digit))?;
        }
        let bits = bits as u32;
        let limit = match (signed, negative) {
            (true, false) => (1u128 << (bits - 1)) - 1,
            (true, true) => 1u128 << (bits - 1),
            (false, _) if bits == 128 => u128::MAX,
            (false, _) => (1u128 << bits) - 1,
        };
        if magnitude > limit {
            return None;
        }
        Some(if negative {
            (magnitude as i128).wrapping_neg()
        } else {
            magnitude as i128
        })
    }

    #[test]
    fn the_fast_parsing_reads_what_the_plain_one_does() {
        // Texts of numbers around the ends of every width, and of junk.
        let mut texts: Vec<String> = [
            "", "+", "-", "--1", "+-1", " 1", "1 ", "0x1", "1e3", "1.0", "é", "7é",
        ]
        .map(String::from)
        .to_vec();
        for bits in [8u32, 16, 32, 64, 128] {
            let top = (1u128 << (bits - 1)) - 1;
            let full = if bits == 128 {
                u128::MAX
            } else {
                (1u128 << bits) - 1
            };
            for n in [
                0,
                1,
                9,
                10,
                99,
                100,
                255,
                256,
                top - 1,
                top,
                top + 1,
                full - 1,
                full,
            ] {
                for radix in [2u32, 10, 16, 36] {
                    let mut digits = Vec::new();
                    let mut rest = n;
                    loop {
                        digits.push(
                            char::from_digit((rest % u128::from(radix)) as u32, radix).unwrap(),
                        );
                        rest /= u128::from(radix);
                        if rest == 0 {
                            break;
                        }
                    }
                    let digits: String = digits.into_iter().rev().collect();
                    for prefix in ["", "-", "+", "000"] {
                        texts.push(format!("{prefix}{digits}"));
                        texts.push(format!("{prefix}{}", digits.to_uppercase()));
                        texts.push(format!("{prefix}{digits}9"));
                    }
                }
            }
        }
        for text in &texts {
            for bits in [8, 16, 32, 64, 128] {
                for signed in [true, false] {
                    for radix in [2, 8, 10, 16, 36] {
                        assert_eq!(
                            integer(text.as_bytes(), radix, bits, signed),
                            integer_wide(text.as_bytes(), radix, bits, signed),
                            "{text:?} base {radix} in {bits} bits, signed {signed}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn small_integer_types_parse_in_one_call() {
        let _lock = crate::object::test_lock();
        let call = |text: &str, radix: i64, bits: i64, signed: bool| unsafe {
            let object = crate::string::hex_string_new(text.as_ptr(), text.len() as u64);
            let code = hex_int_parse(object, radix, bits, signed);
            let parsed = integer(text.as_bytes(), radix, bits, signed);
            crate::object::hex_dec(object);
            (code, parsed)
        };
        for (text, radix, bits, signed) in [
            ("0", 10, 64, true),
            ("-0", 10, 64, true),
            ("+0", 10, 64, true),
            ("9223372036854775807", 10, 64, true),
            ("-9223372036854775808", 10, 64, true),
            ("9223372036854775808", 10, 64, true),
            ("-9223372036854775809", 10, 64, true),
            ("18446744073709551615", 10, 64, false),
            ("18446744073709551616", 10, 64, false),
            ("99999999999999999999999", 10, 64, false),
            ("0000000000000000000000000042", 10, 64, true),
            ("ff", 16, 8, false),
            ("FF", 16, 8, true),
            ("-80", 16, 8, true),
            ("-1", 10, 8, false),
            ("1_0", 10, 64, true),
            ("١٢", 10, 64, true),
            ("", 10, 64, true),
            ("+", 10, 64, true),
            ("-", 10, 64, true),
            ("--1", 10, 64, true),
            ("zz", 36, 32, true),
            (
                "1111111111111111111111111111111111111111111111111111111111111111",
                2,
                64,
                false,
            ),
        ] {
            let (code, parsed) = call(text, radix, bits, signed);
            assert_eq!(
                code,
                parsed.unwrap_or(NOT_A_NUMBER),
                "{text:?} in base {radix}, {bits} bits"
            );
        }
        assert_eq!(
            integer(b"18446744073709551615", 10, 64, false),
            Some(i128::from(u64::MAX))
        );
        assert_eq!(
            integer(b"-9223372036854775808", 10, 64, true),
            Some(i128::from(i64::MIN))
        );
    }

    fn text(value: i128, radix: i64, signed: bool) -> String {
        let s = hex_int_format(value, radix, signed);
        let text = unsafe { String::from_utf8(bytes(&s).to_vec()).unwrap() };
        unsafe { crate::object::hex_dec(s) };
        text
    }

    #[test]
    fn integers_format_as_javascript_writes_them() {
        // Other tests count live objects; these strings are freed.
        let _lock = crate::object::test_lock();
        let live = crate::object::live_objects();
        assert_eq!(text(255, 16, true), "ff");
        assert_eq!(text(-255, 16, true), "-ff");
        assert_eq!(text(0, 2, true), "0");
        assert_eq!(text(35, 36, true), "z");
        assert_eq!(text(i128::MIN, 10, true), i128::MIN.to_string());
        assert_eq!(text(-1, 16, false), "f".repeat(32));
        assert_eq!(crate::object::live_objects(), live);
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
fn js_string(x: f64) -> String {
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

fn to_fixed(x: f64, places: usize) -> String {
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

fn to_precision(x: f64, precision: usize) -> String {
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

fn to_exponential(x: f64, places: Option<usize>) -> String {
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

fn string(text: &str) -> *mut Header {
    unsafe { crate::string::hex_string_new(text.as_ptr(), text.len() as u64) }
}

/// `Float.toFixed(x, places)`, as JS writes it (`places` in 0..=100).
#[no_mangle]
pub extern "C" fn hex_float_to_fixed(x: f64, places: i64) -> *mut Header {
    string(&to_fixed(x, places as usize))
}

/// `Float.toPrecision(x, precision)` (`precision` in 1..=100).
#[no_mangle]
pub extern "C" fn hex_float_to_precision(x: f64, precision: i64) -> *mut Header {
    string(&to_precision(x, precision as usize))
}

/// `Float.toExponential(x, ~places)`; a negative `places` stands for none,
/// the shortest digits that read back as `x`.
#[no_mangle]
pub extern "C" fn hex_float_to_exponential(x: f64, places: i64) -> *mut Header {
    string(&to_exponential(x, usize::try_from(places).ok()))
}

/// `x` rounded toward zero as an `int`; the caller checked that it fits.
#[no_mangle]
pub extern "C" fn hex_float_trunc_int(x: f64) -> i64 {
    x as i64
}

#[no_mangle]
pub extern "C" fn hex_f32_to_f64(x: f32) -> f64 {
    f64::from(x)
}

#[no_mangle]
pub extern "C" fn hex_f64_to_f32(x: f64) -> f32 {
    x as f32
}

/// IEEE equality for `f32`, as [`hex_float_ieee_equal`] for `f64`.
#[no_mangle]
pub extern "C" fn hex_f32_ieee_equal(a: f32, b: f32) -> bool {
    a == b
}

/// Whether `text` is an `f32` for `F32.parse`.
///
/// # Safety
///
/// `text` must be a live string.
#[no_mangle]
pub unsafe extern "C" fn hex_f32_is_decimal(text: *const Header) -> bool {
    float(bytes(&text)).is_some()
}

/// The value of `text`, for which [`hex_f32_is_decimal`] holds, read as
/// an `f32` directly rather than through an `f64`.
///
/// # Safety
///
/// `text` must be a live string.
#[no_mangle]
pub unsafe extern "C" fn hex_f32_from_decimal(text: *const Header) -> f32 {
    let bytes = bytes(&text);
    match float(bytes) {
        Some(x) if x.is_finite() => std::str::from_utf8(bytes)
            .ok()
            .and_then(|t| t.parse::<f32>().ok())
            .unwrap_or(x as f32),
        Some(x) => x as f32,
        None => f32::NAN,
    }
}

/// The exact sum of the floats of an array, rounded once, as JS's
/// `Math.sumPrecise` (Shewchuk's algorithm, as Python's `math.fsum`).
///
/// # Safety
///
/// `array` must be a live array of `float`.
#[no_mangle]
pub unsafe extern "C" fn hex_float_sum(array: *const Header) -> f64 {
    let len = crate::array::len(array) as usize;
    let data = crate::array::data(array) as *const f64;
    let values = if len == 0 {
        &[][..]
    } else {
        std::slice::from_raw_parts(data, len)
    };
    precise_sum(values)
}

fn precise_sum(values: &[f64]) -> f64 {
    let mut partials: Vec<f64> = Vec::new();
    let mut special = 0.0f64;
    for &value in values {
        if !value.is_finite() {
            // Infinities and NaN: IEEE addition of those alone decides.
            special += value;
            continue;
        }
        let mut x = value;
        let mut kept = 0;
        for i in 0..partials.len() {
            let mut y = partials[i];
            if x.abs() < y.abs() {
                std::mem::swap(&mut x, &mut y);
            }
            let high = x + y;
            let low = y - (high - x);
            if low != 0.0 {
                partials[kept] = low;
                kept += 1;
            }
            x = high;
        }
        partials.truncate(kept);
        partials.push(x);
    }
    if special != 0.0 || special.is_nan() {
        return special;
    }
    // Add the partials from the largest, with the correction Python's
    // fsum makes for a tie in the last place.
    let mut high = 0.0;
    let mut n = partials.len();
    if n > 0 {
        n -= 1;
        high = partials[n];
        let mut low = 0.0;
        while n > 0 {
            let x = high;
            n -= 1;
            let y = partials[n];
            high = x + y;
            let yr = high - x;
            low = y - yr;
            if low != 0.0 {
                break;
            }
        }
        if n > 0 && ((low < 0.0 && partials[n - 1] < 0.0) || (low > 0.0 && partials[n - 1] > 0.0)) {
            let y = low * 2.0;
            let x = high + y;
            let yr = x - high;
            if y == yr {
                high = x;
            }
        }
    }
    high
}

/// `Math.round`: to the nearest integer, a tie toward +∞, keeping the sign
/// of zero, as JS does (`Math.round(-2.5)` is `-2`, `Math.round(-0.4)` is
/// `-0`).
#[no_mangle]
pub extern "C" fn hex_math_round(x: f64) -> f64 {
    if !x.is_finite() {
        return x;
    }
    let floor = x.floor();
    let rounded = if x - floor >= 0.5 { floor + 1.0 } else { floor };
    if rounded == 0.0 && x.is_sign_negative() {
        -0.0
    } else {
        rounded
    }
}

/// `Math.sign`: -1, 1, or `x` itself for zero and NaN, as JS.
#[no_mangle]
pub extern "C" fn hex_math_sign(x: f64) -> f64 {
    if x > 0.0 {
        1.0
    } else if x < 0.0 {
        -1.0
    } else {
        x
    }
}

macro_rules! math1 {
    ($($name:ident => $f:expr),* $(,)?) => {
        $(
            #[no_mangle]
            pub extern "C" fn $name(x: f64) -> f64 {
                let f: fn(f64) -> f64 = $f;
                f(x)
            }
        )*
    };
}

math1! {
    hex_math_floor => f64::floor,
    hex_math_ceil => f64::ceil,
    hex_math_trunc => f64::trunc,
    hex_math_abs => f64::abs,
    hex_math_sqrt => f64::sqrt,
    hex_math_cbrt => f64::cbrt,
    hex_math_exp => f64::exp,
    hex_math_log => f64::ln,
    hex_math_log2 => f64::log2,
    hex_math_log10 => f64::log10,
    hex_math_sin => f64::sin,
    hex_math_cos => f64::cos,
    hex_math_tan => f64::tan,
    hex_math_asin => f64::asin,
    hex_math_acos => f64::acos,
    hex_math_atan => f64::atan,
}

/// `Math.pow(x, y)`, as JS's `x ** y`: unlike C's `pow`, `1 ** NaN` and
/// `(-1) ** ±Infinity` are NaN.
#[no_mangle]
pub extern "C" fn hex_math_pow(x: f64, y: f64) -> f64 {
    if y.is_nan() || (x.abs() == 1.0 && y.is_infinite()) {
        return f64::NAN;
    }
    x.powf(y)
}

#[no_mangle]
pub extern "C" fn hex_math_atan2(y: f64, x: f64) -> f64 {
    y.atan2(x)
}

#[no_mangle]
pub extern "C" fn hex_math_hypot(x: f64, y: f64) -> f64 {
    x.hypot(y)
}

/// A `char` from the compiled code, which only holds scalar values.
fn char_of(c: u32) -> char {
    char::from_u32(c).unwrap_or('\u{fffd}')
}

/// The one character a case mapping gives, or `c` itself when it gives
/// several (`ß` upper-cases to `SS`): `Char` maps one to one.
fn single(c: char, mut mapped: impl Iterator<Item = char>) -> u32 {
    match (mapped.next(), mapped.next()) {
        (Some(one), None) => one as u32,
        _ => c as u32,
    }
}

#[no_mangle]
pub extern "C" fn hex_char_upper(c: u32) -> u32 {
    let c = char_of(c);
    single(c, c.to_uppercase())
}

#[no_mangle]
pub extern "C" fn hex_char_lower(c: u32) -> u32 {
    let c = char_of(c);
    single(c, c.to_lowercase())
}

macro_rules! char_test {
    ($($name:ident => $f:expr),* $(,)?) => {
        $(
            #[no_mangle]
            pub extern "C" fn $name(c: u32) -> bool {
                let f: fn(char) -> bool = $f;
                f(char_of(c))
            }
        )*
    };
}

char_test! {
    hex_char_is_letter => char::is_alphabetic,
    hex_char_is_numeric => char::is_numeric,
    hex_char_is_alphanumeric => char::is_alphanumeric,
    hex_char_is_whitespace => char::is_whitespace,
    hex_char_is_upper => char::is_uppercase,
    hex_char_is_lower => char::is_lowercase,
    hex_char_is_control => char::is_control,
}

#[cfg(test)]
mod float_tests {
    use super::*;

    /// The texts Node 24 writes for the same numbers: `toFixed(0)`,
    /// `toFixed(2)`, `toFixed(20)`, `toPrecision(1)`, `toPrecision(4)`,
    /// `toPrecision(21)`, `toExponential()`, `toExponential(0)`,
    /// `toExponential(2)`, and `toString()` for the fixed texts from 1e21.
    #[test]
    fn float_texts_match_javascript() {
        let cases: &[(f64, [&str; 10])] = &[
            (
                0.0,
                [
                    "0",
                    "0.00",
                    "0.00000000000000000000",
                    "0",
                    "0.000",
                    "0.00000000000000000000",
                    "0e+0",
                    "0e+0",
                    "0.00e+0",
                    "0",
                ],
            ),
            (
                -0.0,
                [
                    "0",
                    "0.00",
                    "0.00000000000000000000",
                    "0",
                    "0.000",
                    "0.00000000000000000000",
                    "0e+0",
                    "0e+0",
                    "0.00e+0",
                    "0",
                ],
            ),
            (
                1.0,
                [
                    "1",
                    "1.00",
                    "1.00000000000000000000",
                    "1",
                    "1.000",
                    "1.00000000000000000000",
                    "1e+0",
                    "1e+0",
                    "1.00e+0",
                    "1",
                ],
            ),
            (
                -1.0,
                [
                    "-1",
                    "-1.00",
                    "-1.00000000000000000000",
                    "-1",
                    "-1.000",
                    "-1.00000000000000000000",
                    "-1e+0",
                    "-1e+0",
                    "-1.00e+0",
                    "-1",
                ],
            ),
            (
                0.5,
                [
                    "1",
                    "0.50",
                    "0.50000000000000000000",
                    "0.5",
                    "0.5000",
                    "0.500000000000000000000",
                    "5e-1",
                    "5e-1",
                    "5.00e-1",
                    "0.5",
                ],
            ),
            (
                -0.5,
                [
                    "-1",
                    "-0.50",
                    "-0.50000000000000000000",
                    "-0.5",
                    "-0.5000",
                    "-0.500000000000000000000",
                    "-5e-1",
                    "-5e-1",
                    "-5.00e-1",
                    "-0.5",
                ],
            ),
            (
                -0.4,
                [
                    "-0",
                    "-0.40",
                    "-0.40000000000000002220",
                    "-0.4",
                    "-0.4000",
                    "-0.400000000000000022204",
                    "-4e-1",
                    "-4e-1",
                    "-4.00e-1",
                    "-0.4",
                ],
            ),
            (
                1.5,
                [
                    "2",
                    "1.50",
                    "1.50000000000000000000",
                    "2",
                    "1.500",
                    "1.50000000000000000000",
                    "1.5e+0",
                    "2e+0",
                    "1.50e+0",
                    "1.5",
                ],
            ),
            (
                2.5,
                [
                    "3",
                    "2.50",
                    "2.50000000000000000000",
                    "3",
                    "2.500",
                    "2.50000000000000000000",
                    "2.5e+0",
                    "3e+0",
                    "2.50e+0",
                    "2.5",
                ],
            ),
            (
                -2.5,
                [
                    "-3",
                    "-2.50",
                    "-2.50000000000000000000",
                    "-3",
                    "-2.500",
                    "-2.50000000000000000000",
                    "-2.5e+0",
                    "-3e+0",
                    "-2.50e+0",
                    "-2.5",
                ],
            ),
            (
                1.005,
                [
                    "1",
                    "1.00",
                    "1.00499999999999989342",
                    "1",
                    "1.005",
                    "1.00499999999999989342",
                    "1.005e+0",
                    "1e+0",
                    "1.00e+0",
                    "1.005",
                ],
            ),
            (
                0.1,
                [
                    "0",
                    "0.10",
                    "0.10000000000000000555",
                    "0.1",
                    "0.1000",
                    "0.100000000000000005551",
                    "1e-1",
                    "1e-1",
                    "1.00e-1",
                    "0.1",
                ],
            ),
            (
                0.000001234,
                [
                    "0",
                    "0.00",
                    "0.00000123400000000000",
                    "0.000001",
                    "0.000001234",
                    "0.00000123399999999999995898",
                    "1.234e-6",
                    "1e-6",
                    "1.23e-6",
                    "0.000001234",
                ],
            ),
            (
                1.2345e-7,
                [
                    "0",
                    "0.00",
                    "0.00000012345000000000",
                    "1e-7",
                    "1.235e-7",
                    "1.23450000000000010243e-7",
                    "1.2345e-7",
                    "1e-7",
                    "1.23e-7",
                    "1.2345e-7",
                ],
            ),
            (
                123.456,
                [
                    "123",
                    "123.46",
                    "123.45600000000000306954",
                    "1e+2",
                    "123.5",
                    "123.456000000000003070",
                    "1.23456e+2",
                    "1e+2",
                    "1.23e+2",
                    "123.456",
                ],
            ),
            (
                123456.0,
                [
                    "123456",
                    "123456.00",
                    "123456.00000000000000000000",
                    "1e+5",
                    "1.235e+5",
                    "123456.000000000000000",
                    "1.23456e+5",
                    "1e+5",
                    "1.23e+5",
                    "123456",
                ],
            ),
            (
                1e21,
                [
                    "1e+21",
                    "1e+21",
                    "1e+21",
                    "1e+21",
                    "1.000e+21",
                    "1.00000000000000000000e+21",
                    "1e+21",
                    "1e+21",
                    "1.00e+21",
                    "1e+21",
                ],
            ),
            (
                1.5e21,
                [
                    "1.5e+21",
                    "1.5e+21",
                    "1.5e+21",
                    "2e+21",
                    "1.500e+21",
                    "1.50000000000000000000e+21",
                    "1.5e+21",
                    "2e+21",
                    "1.50e+21",
                    "1.5e+21",
                ],
            ),
            (
                -1e21,
                [
                    "-1e+21",
                    "-1e+21",
                    "-1e+21",
                    "-1e+21",
                    "-1.000e+21",
                    "-1.00000000000000000000e+21",
                    "-1e+21",
                    "-1e+21",
                    "-1.00e+21",
                    "-1e+21",
                ],
            ),
            (
                999.995,
                [
                    "1000",
                    "1000.00",
                    "999.99500000000000454747",
                    "1e+3",
                    "1000",
                    "999.995000000000004547",
                    "9.99995e+2",
                    "1e+3",
                    "1.00e+3",
                    "999.995",
                ],
            ),
            (
                9.995,
                [
                    "10",
                    "9.99",
                    "9.99499999999999921840",
                    "1e+1",
                    "9.995",
                    "9.99499999999999921840",
                    "9.995e+0",
                    "1e+1",
                    "9.99e+0",
                    "9.995",
                ],
            ),
            (
                0.05,
                [
                    "0",
                    "0.05",
                    "0.05000000000000000278",
                    "0.05",
                    "0.05000",
                    "0.0500000000000000027756",
                    "5e-2",
                    "5e-2",
                    "5.00e-2",
                    "0.05",
                ],
            ),
            (
                1e-10,
                [
                    "0",
                    "0.00",
                    "0.00000000010000000000",
                    "1e-10",
                    "1.000e-10",
                    "1.00000000000000003643e-10",
                    "1e-10",
                    "1e-10",
                    "1.00e-10",
                    "1e-10",
                ],
            ),
            (
                5e-324,
                [
                    "0",
                    "0.00",
                    "0.00000000000000000000",
                    "5e-324",
                    "4.941e-324",
                    "4.94065645841246544177e-324",
                    "5e-324",
                    "5e-324",
                    "4.94e-324",
                    "5e-324",
                ],
            ),
            (
                1.7976931348623157e308,
                [
                    "1.7976931348623157e+308",
                    "1.7976931348623157e+308",
                    "1.7976931348623157e+308",
                    "2e+308",
                    "1.798e+308",
                    "1.79769313486231570815e+308",
                    "1.7976931348623157e+308",
                    "2e+308",
                    "1.80e+308",
                    "1.7976931348623157e+308",
                ],
            ),
            (
                12345678901234567890.0,
                [
                    "12345678901234567168",
                    "12345678901234567168.00",
                    "12345678901234567168.00000000000000000000",
                    "1e+19",
                    "1.235e+19",
                    "12345678901234567168.0",
                    "1.2345678901234567e+19",
                    "1e+19",
                    "1.23e+19",
                    "12345678901234567000",
                ],
            ),
            (
                0.3,
                [
                    "0",
                    "0.30",
                    "0.29999999999999998890",
                    "0.3",
                    "0.3000",
                    "0.299999999999999988898",
                    "3e-1",
                    "3e-1",
                    "3.00e-1",
                    "0.3",
                ],
            ),
            (
                0.6666666666666666,
                [
                    "1",
                    "0.67",
                    "0.66666666666666662966",
                    "0.7",
                    "0.6667",
                    "0.666666666666666629659",
                    "6.666666666666666e-1",
                    "7e-1",
                    "6.67e-1",
                    "0.6666666666666666",
                ],
            ),
            (
                -123.456,
                [
                    "-123",
                    "-123.46",
                    "-123.45600000000000306954",
                    "-1e+2",
                    "-123.5",
                    "-123.456000000000003070",
                    "-1.23456e+2",
                    "-1e+2",
                    "-1.23e+2",
                    "-123.456",
                ],
            ),
            (
                1e20,
                [
                    "100000000000000000000",
                    "100000000000000000000.00",
                    "100000000000000000000.00000000000000000000",
                    "1e+20",
                    "1.000e+20",
                    "100000000000000000000",
                    "1e+20",
                    "1e+20",
                    "1.00e+20",
                    "100000000000000000000",
                ],
            ),
            (
                4.35,
                [
                    "4",
                    "4.35",
                    "4.34999999999999964473",
                    "4",
                    "4.350",
                    "4.34999999999999964473",
                    "4.35e+0",
                    "4e+0",
                    "4.35e+0",
                    "4.35",
                ],
            ),
            (
                1.45,
                [
                    "1",
                    "1.45",
                    "1.44999999999999995559",
                    "1",
                    "1.450",
                    "1.44999999999999995559",
                    "1.45e+0",
                    "1e+0",
                    "1.45e+0",
                    "1.45",
                ],
            ),
            (
                f64::NAN,
                [
                    "NaN", "NaN", "NaN", "NaN", "NaN", "NaN", "NaN", "NaN", "NaN", "NaN",
                ],
            ),
            (
                f64::INFINITY,
                [
                    "Infinity", "Infinity", "Infinity", "Infinity", "Infinity", "Infinity",
                    "Infinity", "Infinity", "Infinity", "Infinity",
                ],
            ),
            (
                f64::NEG_INFINITY,
                [
                    "-Infinity",
                    "-Infinity",
                    "-Infinity",
                    "-Infinity",
                    "-Infinity",
                    "-Infinity",
                    "-Infinity",
                    "-Infinity",
                    "-Infinity",
                    "-Infinity",
                ],
            ),
        ];
        for (x, [f0, f2, f20, p1, p4, p21, e, e0, e2, js]) in cases {
            assert_eq!(to_fixed(*x, 0), *f0, "{x:?} toFixed(0)");
            assert_eq!(to_fixed(*x, 2), *f2, "{x:?} toFixed(2)");
            assert_eq!(to_fixed(*x, 20), *f20, "{x:?} toFixed(20)");
            assert_eq!(to_precision(*x, 1), *p1, "{x:?} toPrecision(1)");
            assert_eq!(to_precision(*x, 4), *p4, "{x:?} toPrecision(4)");
            assert_eq!(to_precision(*x, 21), *p21, "{x:?} toPrecision(21)");
            assert_eq!(to_exponential(*x, None), *e, "{x:?} toExponential()");
            assert_eq!(to_exponential(*x, Some(0)), *e0, "{x:?} toExponential(0)");
            assert_eq!(to_exponential(*x, Some(2)), *e2, "{x:?} toExponential(2)");
            assert_eq!(js_string(*x), *js, "{x:?} toString()");
        }
        // The most digits there are.
        assert_eq!(to_fixed(5e-324, 100), format!("0.{}", "0".repeat(100)));
        assert_eq!(to_precision(0.1, 100).len(), 102);
    }

    #[test]
    fn math_round_is_javascripts() {
        // From Node 24.
        let cases = [
            (0.5, 1.0),
            (1.5, 2.0),
            (2.5, 3.0),
            (-2.5, -2.0),
            (-7.5, -7.0),
            (0.49999999999999994, 0.0),
            (4503599627370497.0, 4503599627370497.0),
            (1.005, 1.0),
        ];
        for (x, rounded) in cases {
            assert_eq!(hex_math_round(x), rounded, "{x}");
        }
        for x in [-0.5, -0.4, -0.0] {
            let r = hex_math_round(x);
            assert!(r == 0.0 && r.is_sign_negative(), "{x} gives {r}");
        }
        assert!(hex_math_round(f64::NAN).is_nan());
        assert_eq!(hex_math_sign(-3.0), -1.0);
        assert!(hex_math_sign(-0.0).is_sign_negative());
        assert!(hex_math_pow(1.0, f64::NAN).is_nan());
        assert!(hex_math_pow(-1.0, f64::INFINITY).is_nan());
        assert_eq!(hex_math_pow(2.0, 10.0), 1024.0);
    }

    #[test]
    fn the_sum_is_exact_then_rounded_once() {
        assert_eq!(precise_sum(&[0.1, 0.2, 0.3]), 0.6);
        assert_eq!(precise_sum(&[1e100, 1.0, -1e100]), 1.0);
        assert_eq!(precise_sum(&[]), 0.0);
        assert_eq!(precise_sum(&[1.0, f64::INFINITY]), f64::INFINITY);
        assert!(precise_sum(&[f64::INFINITY, f64::NEG_INFINITY]).is_nan());
        assert!(precise_sum(&[1.0, f64::NAN]).is_nan());
        // A tie in the last place, which Python's fsum also corrects.
        assert_eq!(precise_sum(&[1.0, 1e-16, 1e-16]), 1.0000000000000002);
    }

    #[test]
    fn chars_map_one_to_one() {
        assert_eq!(hex_char_upper('a' as u32), 'A' as u32);
        assert_eq!(hex_char_upper('ß' as u32), 'ß' as u32);
        assert_eq!(hex_char_lower('Σ' as u32), 'σ' as u32);
        assert!(hex_char_is_letter('é' as u32));
        assert!(hex_char_is_numeric('½' as u32));
        assert!(!hex_char_is_alphanumeric('-' as u32));
        assert!(hex_char_is_whitespace('\u{a0}' as u32));
        assert!(hex_char_is_control('\n' as u32));
    }
}
