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

/// The `int` that `text` writes: decimal digits with an optional sign, and
/// nothing else, within the range of `int`.
fn decimal(text: &[u8]) -> Option<i64> {
    std::str::from_utf8(text).ok()?.parse().ok()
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

/// Whether `text` is an `int` for `Int.parse`.
///
/// # Safety
///
/// `text` must be a live string.
#[no_mangle]
pub unsafe extern "C" fn hex_int_is_decimal(text: *const Header) -> bool {
    decimal(bytes(text)).is_some()
}

/// The value of `text`, for which [`hex_int_is_decimal`] holds.
///
/// # Safety
///
/// `text` must be a live string.
#[no_mangle]
pub unsafe extern "C" fn hex_int_from_decimal(text: *const Header) -> i64 {
    decimal(bytes(text)).unwrap_or(0)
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
        assert_eq!(decimal(b"42"), Some(42));
        assert_eq!(decimal(b"-7"), Some(-7));
        assert_eq!(decimal(b"+7"), Some(7));
        assert_eq!(decimal(b"-9223372036854775808"), Some(i64::MIN));
        for bad in [
            &b""[..],
            b"-",
            b"1_000",
            b" 1",
            b"1.0",
            b"0x10",
            b"9223372036854775808",
        ] {
            assert_eq!(decimal(bad), None, "{bad:?}");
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
}
