//! `Log` (D48, D49, D58, T72): one line per entry, in the text format of
//! Go's `slog`, to standard error:
//!
//! ```text
//! time=2026-10-29T10:15:02.123Z level=INFO msg=request method=GET path=/todos
//! ```
//!
//! The stdlib (`lib/std/log.hex`) builds the line; this writes it in one
//! piece, so the lines of tasks on different threads never mix, and quotes
//! what needs it.

use crate::object::Header;
use crate::string::{bytes, hex_string_new};

/// The wall clock now, as `Time.t` shows it.
#[no_mangle]
pub extern "C" fn hex_log_stamp() -> *mut Header {
    crate::clock::hex_time_text(crate::clock::hex_time_wall())
}

/// `text`, or `text` in quotes with JSON escapes when it is empty or holds
/// a space, `"`, `=` or a control character, as `slog` does (D58): an
/// entry stays one line that can be read back.
///
/// # Safety
///
/// `text` must be a live string.
#[no_mangle]
pub unsafe extern "C" fn hex_log_quote(text: *const Header) -> *mut Header {
    // SAFETY: a string's bytes are UTF-8.
    let s = unsafe { std::str::from_utf8_unchecked(bytes(&text)) };
    let quoted = quote(s);
    // SAFETY: valid UTF-8 of that length.
    unsafe { hex_string_new(quoted.as_ptr(), quoted.len() as u64) }
}

/// Writes `line` and a line break to standard error, in one piece.
///
/// # Safety
///
/// `line` must be a live string.
#[no_mangle]
pub unsafe extern "C" fn hex_log_write(line: *const Header) {
    let mut out = unsafe { bytes(&line) }.to_vec();
    out.push(b'\n');
    crate::io::write_stderr(&out);
}

/// Writes an entry from the runtime, as `Log` would (T74).
pub fn entry(level: &str, msg: &str, fields: &[(&str, String)]) {
    let mut line = format!(
        "time={} level={level} msg={}",
        crate::clock::rfc3339(crate::clock::hex_time_wall()),
        quote(msg)
    );
    for (key, value) in fields {
        line.push_str(&format!(" {}={}", quote(key), quote(value)));
    }
    line.push('\n');
    crate::io::write_stderr(line.as_bytes());
}

pub fn quote(s: &str) -> String {
    let needs = s.is_empty()
        || s.chars()
            .any(|c| c.is_whitespace() || c == '"' || c == '=' || c.is_control());
    if !needs {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c if c.is_control() => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::quote;

    #[test]
    fn values_are_quoted_only_when_needed() {
        assert_eq!(quote("GET"), "GET");
        assert_eq!(quote("/todos/1"), "/todos/1");
        assert_eq!(quote("1.24ms"), "1.24ms");
        assert_eq!(quote("héllo"), "héllo");
        assert_eq!(quote(""), r#""""#);
        assert_eq!(quote("request done"), r#""request done""#);
        assert_eq!(quote("a=b"), r#""a=b""#);
        assert_eq!(quote(r#"say "hi""#), r#""say \"hi\"""#);
        assert_eq!(quote("two\nlines"), r#""two\nlines""#);
        assert_eq!(quote("tab\there"), r#""tab\there""#);
        assert_eq!(quote("back\\slash x"), r#""back\\slash x""#);
        assert_eq!(quote("\u{1}"), r#""\u0001""#);
        // Backslashes alone need no quotes, as in `slog`.
        assert_eq!(quote(r"C:\dir"), r"C:\dir");
    }
}
