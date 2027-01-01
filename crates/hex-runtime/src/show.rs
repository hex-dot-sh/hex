//! `Show` for the built-in scalar types (D6), and joining strings for
//! template strings (§2). Each function returns a new string.
//!
//! Floats use the shortest form that reads back as the same number, always
//! with a point or an exponent: `1.0`, `0.1`, `1e21`, `-0.0`, `NaN`,
//! `Infinity`.
//!
//! Derived Show for compound values (T43) writes into a buffer, an object
//! made by [`hex_buf_new`]: the compiler's functions add the text of each
//! part with the `hex_buf_*` functions, then [`hex_buf_finish`] copies it
//! into a string. Inside a structure, strings and chars are written as Hex
//! literals: `"a\n"`, `'x'`.

use crate::object::{alloc_heap, Header, HEADER_SIZE};
use crate::string::{bytes, hex_string_new};

fn string(text: &str) -> *mut Header {
    unsafe { hex_string_new(text.as_ptr(), text.len() as u64) }
}

/// D6's form of a float, given Rust's shortest `Debug` form.
pub(crate) fn float_text(debug: String) -> String {
    match debug.as_str() {
        "inf" => "Infinity".to_string(),
        "-inf" => "-Infinity".to_string(),
        _ => debug,
    }
}

/// The same form of a finite number from its shortest digits as a page
/// writes them, `1.25e+3` for 1250: with an exponent from 1e16 up and below
/// 1e-4, and else in full.
#[cfg(any(test, target_family = "wasm"))]
pub(crate) fn shortest(sign: &str, exponential: &str) -> String {
    let (mantissa, exponent) = exponential.split_once('e').unwrap_or((exponential, "0"));
    let exponent: i32 = (exponent.strip_prefix('+').unwrap_or(exponent))
        .parse()
        .unwrap_or(0);
    let mut out = String::from(sign);
    if !(-4..16).contains(&exponent) {
        out.push_str(mantissa);
        out.push('e');
        out.push_str(&exponent.to_string());
        return out;
    }
    let digits = mantissa.bytes().filter(|b| *b != b'.').map(char::from);
    if exponent < 0 {
        out.push_str("0.");
        out.extend((1..-exponent).map(|_| '0'));
        out.extend(digits);
        return out;
    }
    let point = exponent as usize + 1;
    let mut count = 0;
    for digit in digits {
        if count == point {
            out.push('.');
        }
        out.push(digit);
        count += 1;
    }
    if count <= point {
        out.extend((count..point).map(|_| '0'));
        out.push_str(".0");
    }
    out
}

#[no_mangle]
pub extern "C" fn hex_show_i64(n: i64) -> *mut Header {
    crate::string::string_of(crate::string::digits(n.unsigned_abs(), n < 0, &mut [0; 20]))
}

#[no_mangle]
pub extern "C" fn hex_show_u64(n: u64) -> *mut Header {
    crate::string::string_of(crate::string::digits(n, false, &mut [0; 20]))
}

hex_ffi::wide_abi! {
    #[no_mangle]
    pub extern "C" fn hex_show_i128(n: i128) -> *mut Header {
        string(&n.to_string())
    }
}

hex_ffi::wide_abi! {
    #[no_mangle]
    pub extern "C" fn hex_show_u128(n: u128) -> *mut Header {
        string(&n.to_string())
    }
}

#[no_mangle]
pub extern "C" fn hex_show_f64(x: f64) -> *mut Header {
    crate::string::with_float_text(x, crate::string::string_of)
}

#[no_mangle]
pub extern "C" fn hex_show_f32(x: f32) -> *mut Header {
    crate::string::with_float_text(x, crate::string::string_of)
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
    crate::string::joined(&[a, b])
}

/// `a`, `b` and `c` one after the other, for a template of three parts
/// (T91), borrowing them.
///
/// # Safety
///
/// Each must be a live string.
#[no_mangle]
pub unsafe extern "C" fn hex_string_concat3(
    a: *const Header,
    b: *const Header,
    c: *const Header,
) -> *mut Header {
    crate::string::joined(&[a, b, c])
}

/// The same for four parts.
///
/// # Safety
///
/// Each must be a live string.
#[no_mangle]
pub unsafe extern "C" fn hex_string_concat4(
    a: *const Header,
    b: *const Header,
    c: *const Header,
    d: *const Header,
) -> *mut Header {
    crate::string::joined(&[a, b, c, d])
}

/// A new, empty buffer.
#[no_mangle]
pub extern "C" fn hex_buf_new() -> *mut Header {
    unsafe {
        let object = alloc_heap((HEADER_SIZE + 8) as u64, Some(drop_buf));
        let text = Box::into_raw(Box::<Vec<u8>>::default());
        ((object as *mut u8).add(HEADER_SIZE) as *mut *mut Vec<u8>).write(text);
        object
    }
}

/// The text in the buffer `object`, which the caller keeps alive.
unsafe fn buf<'a>(object: *const Header) -> &'a mut Vec<u8> {
    &mut *((object as *const u8).add(HEADER_SIZE) as *const *mut Vec<u8>).read()
}

unsafe extern "C" fn drop_buf(object: *mut Header, mode: u64) {
    // A buffer holds no objects to share.
    if mode == crate::object::RELEASE {
        drop(Box::from_raw(buf(object)));
    }
}

/// A new string with the buffer's text; borrows the buffer.
///
/// # Safety
///
/// `object` must be a live buffer.
#[no_mangle]
pub unsafe extern "C" fn hex_buf_finish(object: *const Header) -> *mut Header {
    let text = buf(object);
    hex_string_new(text.as_ptr(), text.len() as u64)
}

/// Adds the string `text` as it is: the punctuation and names around the
/// parts.
///
/// # Safety
///
/// `object` must be a live buffer and `text` a live string.
#[no_mangle]
pub unsafe extern "C" fn hex_buf_text(object: *const Header, text: *const Header) {
    buf(object).extend_from_slice(bytes(&text));
}

/// Adds `value` as lowercase hex, with no spaces (`Show` of `bytes`).
///
/// # Safety
///
/// `object` must be a live buffer and `value` a live `bytes`.
#[no_mangle]
pub unsafe extern "C" fn hex_buf_bytes(object: *const Header, value: *const Header) {
    let data = crate::bytes::bytes(value);
    let out = buf(object);
    for byte in data {
        out.push(HEX[(byte >> 4) as usize]);
        out.push(HEX[(byte & 0xf) as usize]);
    }
}

const HEX: &[u8; 16] = b"0123456789abcdef";

/// Adds the string `text` as a Hex literal: `"say \"hi\""`.
///
/// # Safety
///
/// `object` must be a live buffer and `text` a live string.
#[no_mangle]
pub unsafe extern "C" fn hex_buf_string(object: *const Header, text: *const Header) {
    let text = std::str::from_utf8_unchecked(bytes(&text));
    let out = buf(object);
    out.push(b'"');
    for c in text.chars() {
        escape(out, c, '"');
    }
    out.push(b'"');
}

/// Adds the char `c` as a Hex literal: `'a'`, `'\n'`.
///
/// # Safety
///
/// `object` must be a live buffer.
#[no_mangle]
pub unsafe extern "C" fn hex_buf_char(object: *const Header, c: u32) {
    let c = char::from_u32(c).unwrap_or(char::REPLACEMENT_CHARACTER);
    let out = buf(object);
    out.push(b'\'');
    escape(out, c, '\'');
    out.push(b'\'');
}

/// `c` as it is written in a literal closed by `quote` (§2): with the
/// escapes `\n`, `\t`, `\\`, the quote's own escape, and `\u{...}` for
/// any other control character.
fn escape(out: &mut Vec<u8>, c: char, quote: char) {
    let text = match c {
        '\n' => "\\n".to_string(),
        '\t' => "\\t".to_string(),
        '\\' => "\\\\".to_string(),
        _ if c == quote => format!("\\{c}"),
        _ if c.is_control() => format!("\\u{{{:X}}}", c as u32),
        _ => c.to_string(),
    };
    out.extend_from_slice(text.as_bytes());
}

/// Adds `text` to the buffer `object`.
unsafe fn add(object: *const Header, text: &str) {
    buf(object).extend_from_slice(text.as_bytes());
}

/// # Safety
///
/// `object` must be a live buffer.
#[no_mangle]
pub unsafe extern "C" fn hex_buf_i64(object: *const Header, n: i64) {
    add(object, &n.to_string());
}

/// # Safety
///
/// `object` must be a live buffer.
#[no_mangle]
pub unsafe extern "C" fn hex_buf_u64(object: *const Header, n: u64) {
    add(object, &n.to_string());
}

hex_ffi::wide_abi! {
    /// # Safety
    ///
    /// `object` must be a live buffer.
    #[no_mangle]
    pub unsafe extern "C" fn hex_buf_i128(object: *const Header, n: i128) {
        add(object, &n.to_string());
    }
}

hex_ffi::wide_abi! {
    /// # Safety
    ///
    /// `object` must be a live buffer.
    #[no_mangle]
    pub unsafe extern "C" fn hex_buf_u128(object: *const Header, n: u128) {
        add(object, &n.to_string());
    }
}

/// # Safety
///
/// `object` must be a live buffer.
#[no_mangle]
pub unsafe extern "C" fn hex_buf_f64(object: *const Header, x: f64) {
    add(object, &crate::decimal::shown(x));
}

/// # Safety
///
/// `object` must be a live buffer.
#[no_mangle]
pub unsafe extern "C" fn hex_buf_f32(object: *const Header, x: f32) {
    add(object, &float_text(format!("{x:?}")));
}

/// # Safety
///
/// `object` must be a live buffer.
#[no_mangle]
pub unsafe extern "C" fn hex_buf_bool(object: *const Header, b: bool) {
    add(object, if b { "true" } else { "false" });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::object::{hex_dec, live_objects, test_lock};

    fn text(object: *mut Header) -> String {
        let text = String::from_utf8(unsafe { bytes(&object) }.to_vec()).unwrap();
        unsafe { hex_dec(object) };
        text
    }

    #[test]
    fn the_digits_of_a_page_are_written_as_rust_does() {
        // `{:e}` is `toExponential()` but for the `+`.
        let mut bits = 1u64;
        let sizes = (0..700).map(|n| 1.2345 * 10f64.powi(n / 10 - 35));
        let any = std::iter::repeat_with(|| {
            bits = bits
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            f64::from_bits(bits).abs()
        });
        let edges = [
            0.0,
            1.0,
            100.0,
            1e15,
            1e16,
            1e-4,
            1e-5,
            9999999999999998.0,
            5e-324,
        ];
        for x in edges.into_iter().chain(sizes).chain(any.take(5000)) {
            if x.is_finite() {
                let page = format!("{x:e}");
                assert_eq!(shortest("", &page), format!("{x:?}"));
                assert_eq!(
                    shortest("-", &page.replace("e", "e+").replace("+-", "-")),
                    format!("-{x:?}")
                );
            }
        }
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

    #[test]
    fn a_buffer_writes_literals() {
        let _lock = test_lock();
        let live = live_objects();
        unsafe {
            let b = hex_buf_new();
            let add_text = |text: &str| {
                let s = string(text);
                hex_buf_text(b, s);
                hex_dec(s);
            };
            add_text("Some(");
            let quoted = string("say \"hi\"\n\\ it's \u{7}é");
            hex_buf_string(b, quoted);
            hex_dec(quoted);
            add_text(", ");
            hex_buf_char(b, '\'' as u32);
            add_text(", ");
            hex_buf_char(b, '"' as u32);
            add_text(", ");
            hex_buf_i64(b, -1);
            add_text(", ");
            hex_buf_f64(b, f64::INFINITY);
            add_text(", ");
            hex_buf_bool(b, true);
            add_text(")");
            assert_eq!(
                text(hex_buf_finish(b)),
                r#"Some("say \"hi\"\n\\ it's \u{7}é", '\'', '"', -1, Infinity, true)"#
            );
            hex_dec(b);
        }
        assert_eq!(live_objects(), live);
    }
}
