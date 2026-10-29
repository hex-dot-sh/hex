//! Number operations that have no single machine instruction.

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remainder_has_the_sign_of_the_dividend() {
        assert_eq!(hex_float_rem(-7.5, 2.0), -1.5);
        assert_eq!(hex_f32_rem(7.5, -2.0), 1.5);
        assert!(hex_float_rem(1.0, 0.0).is_nan());
    }
}
