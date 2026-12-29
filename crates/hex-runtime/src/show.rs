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

use crate::value::{abi, buffer, text, Buffer, Own, Text};

/// D6's form of a float, given Rust's shortest `Debug` form.
pub(crate) fn float_text(debug: String) -> String {
    match debug.as_str() {
        "inf" => "Infinity".to_string(),
        "-inf" => "-Infinity".to_string(),
        _ => debug,
    }
}

#[abi]
pub fn hex_show_i128(n: i128) -> Own<Text> {
    text(&n.to_string())
}

#[abi]
pub fn hex_show_u128(n: u128) -> Own<Text> {
    text(&n.to_string())
}

#[abi]
pub fn hex_show_bool(b: bool) -> Own<Text> {
    text(if b { "true" } else { "false" })
}

/// A `char` on its own, as in `${c}`: the character itself (D6).
#[abi]
pub fn hex_show_char(c: u32) -> Own<Text> {
    let c = char::from_u32(c).unwrap_or(char::REPLACEMENT_CHARACTER);
    text(c.encode_utf8(&mut [0; 4]))
}

#[abi]
pub fn hex_show_unit() -> Own<Text> {
    text("()")
}

/// A new, empty buffer.
#[abi]
pub fn hex_buf_new() -> Own<Buffer> {
    buffer()
}

/// A new string with the buffer's text; borrows the buffer.
#[abi]
#[allow(
    clippy::ptr_arg,
    reason = "a buffer, which is not a `string` to compiled code"
)]
pub fn hex_buf_finish(out: &String) -> Own<Text> {
    text(out)
}

/// Adds the string `text` as it is: the punctuation and names around the
/// parts.
#[abi]
pub fn hex_buf_text(out: &mut String, text: &str) {
    out.push_str(text);
}

/// Adds `value` as lowercase hex, with no spaces (`Show` of `bytes`).
#[abi]
pub fn hex_buf_bytes(out: &mut String, value: &[u8]) {
    for byte in value {
        out.push(char::from(HEX[(byte >> 4) as usize]));
        out.push(char::from(HEX[(byte & 0xf) as usize]));
    }
}

const HEX: &[u8; 16] = b"0123456789abcdef";

/// Adds the string `text` as a Hex literal: `"say \"hi\""`.
#[abi]
pub fn hex_buf_string(out: &mut String, text: &str) {
    out.push('"');
    for c in text.chars() {
        escape(out, c, '"');
    }
    out.push('"');
}

/// Adds the char `c` as a Hex literal: `'a'`, `'\n'`.
#[abi]
pub fn hex_buf_char(out: &mut String, c: u32) {
    let c = char::from_u32(c).unwrap_or(char::REPLACEMENT_CHARACTER);
    out.push('\'');
    escape(out, c, '\'');
    out.push('\'');
}

/// `c` as it is written in a literal closed by `quote` (§2): with the
/// escapes `\n`, `\t`, `\\`, the quote's own escape, and `\u{...}` for
/// any other control character.
fn escape(out: &mut String, c: char, quote: char) {
    let text = match c {
        '\n' => "\\n".to_string(),
        '\t' => "\\t".to_string(),
        '\\' => "\\\\".to_string(),
        _ if c == quote => format!("\\{c}"),
        _ if c.is_control() => format!("\\u{{{:X}}}", c as u32),
        _ => c.to_string(),
    };
    out.push_str(&text);
}

#[abi]
pub fn hex_buf_i64(out: &mut String, n: i64) {
    out.push_str(&n.to_string());
}

#[abi]
pub fn hex_buf_u64(out: &mut String, n: u64) {
    out.push_str(&n.to_string());
}

#[abi]
pub fn hex_buf_i128(out: &mut String, n: i128) {
    out.push_str(&n.to_string());
}

#[abi]
pub fn hex_buf_u128(out: &mut String, n: u128) {
    out.push_str(&n.to_string());
}

#[abi]
pub fn hex_buf_f64(out: &mut String, x: f64) {
    out.push_str(&float_text(format!("{x:?}")));
}

#[abi]
pub fn hex_buf_f32(out: &mut String, x: f32) {
    out.push_str(&float_text(format!("{x:?}")));
}

#[abi]
pub fn hex_buf_bool(out: &mut String, b: bool) {
    out.push_str(if b { "true" } else { "false" });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::object::{live_objects, test_lock};

    #[test]
    fn scalars_as_d6_writes_them() {
        let _lock = test_lock();
        let live = live_objects();
        assert_eq!(&*hex_show_i128(i128::MIN), i128::MIN.to_string());
        assert_eq!(&*hex_show_u128(u128::MAX), u128::MAX.to_string());
        assert_eq!(&*hex_show_bool(true), "true");
        assert_eq!(&*hex_show_char('é' as u32), "é");
        assert_eq!(&*hex_show_unit(), "()");
        assert_eq!(live_objects(), live);
    }

    #[test]
    fn a_buffer_writes_literals() {
        let mut out = String::new();
        let b = &mut out;
        hex_buf_text(b, "Some(");
        hex_buf_string(b, "say \"hi\"\n\\ it's \u{7}é");
        hex_buf_text(b, ", ");
        hex_buf_char(b, '\'' as u32);
        hex_buf_text(b, ", ");
        hex_buf_char(b, '"' as u32);
        hex_buf_text(b, ", ");
        hex_buf_i64(b, -1);
        hex_buf_text(b, ", ");
        hex_buf_f64(b, f64::INFINITY);
        hex_buf_text(b, ", ");
        hex_buf_bool(b, true);
        hex_buf_text(b, ", ");
        hex_buf_bytes(b, &[0, 0xaf]);
        hex_buf_text(b, ")");
        assert_eq!(
            out,
            r#"Some("say \"hi\"\n\\ it's \u{7}é", '\'', '"', -1, Infinity, true, 00af)"#
        );
    }
}
