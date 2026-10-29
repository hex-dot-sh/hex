//! `Show` for the built-in scalar types (D6), and joining strings for
//! template strings (§2). Each function returns a new string.
//!
//! Floats use the shortest form that reads back as the same number, always
//! with a point or an exponent: `1.0`, `0.1`, `1e21`, `-0.0`, `NaN`,
//! `Infinity`.

use crate::object::Header;
use crate::string::{bytes, hex_string_new};

fn string(text: &str) -> *mut Header {
    unsafe { hex_string_new(text.as_ptr(), text.len() as u64) }
}

/// D6's form of a float, given Rust's shortest `Debug` form.
fn float_text(debug: String) -> String {
    match debug.as_str() {
        "inf" => "Infinity".to_string(),
        "-inf" => "-Infinity".to_string(),
        _ => debug,
    }
}

#[no_mangle]
pub extern "C" fn hex_show_i64(n: i64) -> *mut Header {
    string(&n.to_string())
}

#[no_mangle]
pub extern "C" fn hex_show_u64(n: u64) -> *mut Header {
    string(&n.to_string())
}

#[no_mangle]
pub extern "C" fn hex_show_i128(n: i128) -> *mut Header {
    string(&n.to_string())
}

#[no_mangle]
pub extern "C" fn hex_show_u128(n: u128) -> *mut Header {
    string(&n.to_string())
}

#[no_mangle]
pub extern "C" fn hex_show_f64(x: f64) -> *mut Header {
    string(&float_text(format!("{x:?}")))
}

#[no_mangle]
pub extern "C" fn hex_show_f32(x: f32) -> *mut Header {
    string(&float_text(format!("{x:?}")))
}

#[no_mangle]
pub extern "C" fn hex_show_bool(b: bool) -> *mut Header {
    string(if b { "true" } else { "false" })
}

/// A `char` on its own, as in `${c}`: the character itself (D6).
#[no_mangle]
pub extern "C" fn hex_show_char(c: u32) -> *mut Header {
    let c = char::from_u32(c).unwrap_or(char::REPLACEMENT_CHARACTER);
    string(c.encode_utf8(&mut [0; 4]))
}

#[no_mangle]
pub extern "C" fn hex_show_unit() -> *mut Header {
    string("()")
}

/// `a` followed by `b`, borrowing both.
///
/// # Safety
///
/// `a` and `b` must be live strings.
#[no_mangle]
pub unsafe extern "C" fn hex_string_concat(a: *const Header, b: *const Header) -> *mut Header {
    let mut joined = Vec::with_capacity(bytes(a).len() + bytes(b).len());
    joined.extend_from_slice(bytes(a));
    joined.extend_from_slice(bytes(b));
    hex_string_new(joined.as_ptr(), joined.len() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::object::{hex_dec, live_objects, test_lock};

    fn text(object: *mut Header) -> String {
        let text = String::from_utf8(unsafe { bytes(object) }.to_vec()).unwrap();
        unsafe { hex_dec(object) };
        text
    }

    #[test]
    fn scalars_as_d6_writes_them() {
        let _lock = test_lock();
        let live = live_objects();
        assert_eq!(text(hex_show_i64(-42)), "-42");
        assert_eq!(text(hex_show_u64(u64::MAX)), "18446744073709551615");
        assert_eq!(text(hex_show_i128(i128::MIN)), i128::MIN.to_string());
        assert_eq!(text(hex_show_f64(1.0)), "1.0");
        assert_eq!(text(hex_show_f64(25.141592653589793)), "25.141592653589793");
        assert_eq!(text(hex_show_f64(1e21)), "1e21");
        assert_eq!(text(hex_show_f64(-0.0)), "-0.0");
        assert_eq!(text(hex_show_f64(f64::NAN)), "NaN");
        assert_eq!(text(hex_show_f64(f64::NEG_INFINITY)), "-Infinity");
        assert_eq!(text(hex_show_f32(1.5)), "1.5");
        assert_eq!(text(hex_show_bool(true)), "true");
        assert_eq!(text(hex_show_char('é' as u32)), "é");
        assert_eq!(text(hex_show_unit()), "()");
        let (a, b) = (hex_show_i64(1), hex_show_bool(false));
        assert_eq!(text(unsafe { hex_string_concat(a, b) }), "1false");
        unsafe {
            hex_dec(a);
            hex_dec(b);
        }
        assert_eq!(live_objects(), live);
    }
}
