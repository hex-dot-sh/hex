//! Number operations that have no single machine instruction, and the
//! parts of `Int` and `Float` the stdlib cannot write in Hex (D12, T47).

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

/// `/` on `i128`, which Cranelift has no instruction for. The compiled
/// code has already checked for zero and `MIN / -1` (D17).
#[no_mangle]
pub extern "C" fn hex_i128_div(a: i128, b: i128) -> i128 {
    a.wrapping_div(b)
}

/// `%` on `i128`, with the sign of `a`.
#[no_mangle]
pub extern "C" fn hex_i128_rem(a: i128, b: i128) -> i128 {
    a.wrapping_rem(b)
}

/// `/` on `u128`.
#[no_mangle]
pub extern "C" fn hex_u128_div(a: u128, b: u128) -> u128 {
    a / b
}

/// `%` on `u128`.
#[no_mangle]
pub extern "C" fn hex_u128_rem(a: u128, b: u128) -> u128 {
    a % b
}

/// Whether `a * b` overflows `i128`; Cranelift checks only up to 64 bits.
#[no_mangle]
pub extern "C" fn hex_i128_mul_overflows(a: i128, b: i128) -> bool {
    a.checked_mul(b).is_none()
}

/// Whether `a * b` overflows `u128`.
#[no_mangle]
pub extern "C" fn hex_u128_mul_overflows(a: u128, b: u128) -> bool {
    a.checked_mul(b).is_none()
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
    integer(bytes(text), radix, bits, signed).is_some()
}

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
    integer(bytes(text), radix, bits, signed).unwrap_or(0)
}

/// The text of an integer in base `radix` (2 to 36), with lowercase
/// digits as JavaScript writes them: `value` is sign-extended for a signed
/// type, and its bits are a `u128` otherwise.
#[no_mangle]
pub extern "C" fn hex_int_format(value: i128, radix: i64, signed: bool) -> *mut Header {
    let negative = signed && value < 0;
    let mut magnitude = if negative {
        value.unsigned_abs()
    } else {
        value as u128
    };
    let radix = radix.clamp(2, 36) as u128;
    let mut digits = Vec::new();
    loop {
        let digit = (magnitude % radix) as u32;
        digits.push(char::from_digit(digit, radix as u32).expect("a digit") as u8);
        magnitude /= radix;
        if magnitude == 0 {
            break;
        }
    }
    if negative {
        digits.push(b'-');
    }
    digits.reverse();
    unsafe { crate::string::hex_string_new(digits.as_ptr(), digits.len() as u64) }
}

/// Whether `text` is a `float` for `Float.parse`.
///
/// # Safety
///
/// `text` must be a live string.
#[no_mangle]
pub unsafe extern "C" fn hex_float_is_decimal(text: *const Header) -> bool {
    float(bytes(text)).is_some()
}

/// The value of `text`, for which [`hex_float_is_decimal`] holds.
///
/// # Safety
///
/// `text` must be a live string.
#[no_mangle]
pub unsafe extern "C" fn hex_float_from_decimal(text: *const Header) -> f64 {
    float(bytes(text)).unwrap_or(f64::NAN)
}

#[no_mangle]
pub extern "C" fn hex_float_sqrt(x: f64) -> f64 {
    x.sqrt()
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
        assert_eq!(hex_float_sqrt(9.0), 3.0);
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

    fn text(value: i128, radix: i64, signed: bool) -> String {
        let s = hex_int_format(value, radix, signed);
        unsafe { String::from_utf8(bytes(s).to_vec()).unwrap() }
    }

    #[test]
    fn integers_format_as_javascript_writes_them() {
        assert_eq!(text(255, 16, true), "ff");
        assert_eq!(text(-255, 16, true), "-ff");
        assert_eq!(text(0, 2, true), "0");
        assert_eq!(text(35, 36, true), "z");
        assert_eq!(text(i128::MIN, 10, true), i128::MIN.to_string());
        assert_eq!(text(-1, 16, false), "f".repeat(32));
    }
}
