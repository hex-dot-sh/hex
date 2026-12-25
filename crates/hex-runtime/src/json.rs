//! `Json.print` (T91, D48): the text of a `Json.t` in one buffer. The
//! stdlib (`lib/core/Json.hex`) builds the value and parses; printing it in
//! Hex made a string for every character it quoted and every value.
//!
//! A value is the compiler's object for a constructor of the stdlib's
//! `node`, in the order declared: `Null`, `Boolean(bool)`, `Integer(int)`,
//! `Number(float)`, `Text(string)`, `List(array<node>)`,
//! `Fields(array<(string, node)>)` and `Unsigned(u64)`: a tag after the
//! header, then the field.
//! A member is a tuple of the key and the value.
//!
//! `Json.parse` is in [`crate::json_parse`].

use crate::array::{len, object_at};
use crate::object::{Header, HEADER_SIZE};
use crate::string::{bytes, string_of};

const FIELD: usize = HEADER_SIZE + 8;

unsafe fn tag(object: *const Header) -> u32 {
    crate::object::constructor(object) as u32
}

unsafe fn field<T>(object: *const Header, at: usize) -> T {
    ((object as *const u8).add(FIELD + at) as *const T).read()
}

/// What is left to write, last first.
enum Step {
    Value(*const Header),
    Member(*const Header),
    Raw(&'static [u8]),
}

/// `text` as a JSON string: only `"`, `\` and control characters are
/// escaped (D48).
pub fn quote(out: &mut Vec<u8>, text: &[u8]) {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    out.push(b'"');
    let mut plain = 0;
    for (i, &b) in text.iter().enumerate() {
        let escaped: &[u8] = match b {
            b'"' => b"\\\"",
            b'\\' => b"\\\\",
            b'\n' => b"\\n",
            b'\r' => b"\\r",
            b'\t' => b"\\t",
            8 => b"\\b",
            12 => b"\\f",
            0..=31 => b"",
            _ => continue,
        };
        out.extend_from_slice(&text[plain..i]);
        plain = i + 1;
        if escaped.is_empty() {
            out.extend_from_slice(b"\\u00");
            out.push(HEX[(b >> 4) as usize]);
            out.push(HEX[(b & 15) as usize]);
        } else {
            out.extend_from_slice(escaped);
        }
    }
    out.extend_from_slice(&text[plain..]);
    out.push(b'"');
}

/// The compact text of `json`, a `Json.t` (`Json.print`, D48).
///
/// # Safety
///
/// `json` must be a live object of the stdlib's `node`.
#[no_mangle]
pub unsafe extern "C" fn hex_json_print(json: *const Header) -> *mut Header {
    let mut out = Vec::with_capacity(64);
    // A stack of its own, so nesting as deep as memory allows writes.
    let mut steps = vec![Step::Value(json)];
    while let Some(step) = steps.pop() {
        let value = match step {
            Step::Raw(text) => {
                out.extend_from_slice(text);
                continue;
            }
            Step::Member(pair) => {
                quote(&mut out, bytes(&field::<*const Header>(pair, 0)));
                out.push(b':');
                field::<*const Header>(pair, 8)
            }
            Step::Value(value) => value,
        };
        match tag(value) {
            0 => out.extend_from_slice(b"null"),
            1 => {
                let text: &[u8] = if field::<u8>(value, 0) != 0 {
                    b"true"
                } else {
                    b"false"
                };
                out.extend_from_slice(text);
            }
            2 => out.extend_from_slice(field::<i64>(value, 0).to_string().as_bytes()),
            7 => out.extend_from_slice(field::<u64>(value, 0).to_string().as_bytes()),
            3 => {
                // NaN and infinities have no JSON form (reference §8).
                let x = field::<f64>(value, 0);
                if x.is_finite() {
                    out.extend_from_slice(crate::show::float_text(format!("{x:?}")).as_bytes());
                } else {
                    out.extend_from_slice(b"null");
                }
            }
            4 => quote(&mut out, bytes(&field::<*const Header>(value, 0))),
            tag @ (5 | 6) => {
                let items = field::<*const Header>(value, 0);
                let (open, close): (u8, &'static [u8]) =
                    if tag == 5 { (b'[', b"]") } else { (b'{', b"}") };
                out.push(open);
                steps.push(Step::Raw(close));
                for i in (0..len(items)).rev() {
                    let item = object_at(items, i);
                    steps.push(if tag == 5 {
                        Step::Value(item)
                    } else {
                        Step::Member(item)
                    });
                    if i > 0 {
                        steps.push(Step::Raw(b","));
                    }
                }
            }
            _ => unreachable!("a node"),
        }
    }
    string_of(&out)
}

/// The characters of `chars` from `start` to `end`, as a string: for the
/// parser, which collects characters (T91).
///
/// # Safety
///
/// `chars` must be a live array of `char`, and `start..end` within it.
#[no_mangle]
pub unsafe extern "C" fn hex_chars_string(
    chars: *const Header,
    start: i64,
    end: i64,
) -> *mut Header {
    let data = crate::array::data(chars) as *const u32;
    let mut out = Vec::with_capacity((end - start).max(0) as usize);
    for i in start..end {
        let c = char::from_u32(data.add(i as usize).read()).unwrap_or(char::REPLACEMENT_CHARACTER);
        out.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes());
    }
    string_of(&out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quoted(text: &str) -> String {
        let mut out = Vec::new();
        quote(&mut out, text.as_bytes());
        String::from_utf8(out).unwrap()
    }

    #[test]
    fn quoting_escapes_only_what_json_needs() {
        assert_eq!(quoted("plain é ✓"), "\"plain é ✓\"");
        assert_eq!(quoted("a\"b\\c"), "\"a\\\"b\\\\c\"");
        assert_eq!(quoted("\n\r\t\u{8}\u{c}"), "\"\\n\\r\\t\\b\\f\"");
        assert_eq!(quoted("\u{1}\u{1f}/"), "\"\\u0001\\u001f/\"");
    }
}
