//! Strings: immutable UTF-8 bytes in an object (§2, D13).
//!
//! Layout: the [`Header`], the length in bytes as a `u64`, then the bytes.
//! A literal is a static object of the same layout in the program's data.

use crate::object::{hex_alloc, Header, HEADER_SIZE};

/// Where the bytes of a string start.
pub const STRING_DATA: usize = HEADER_SIZE + 8;

/// A new string with a copy of `len` bytes at `bytes`, which must be UTF-8.
///
/// # Safety
///
/// `bytes` must point to `len` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn hex_string_new(bytes: *const u8, len: u64) -> *mut Header {
    let object = hex_alloc((STRING_DATA as u64) + len, None);
    let base = object as *mut u8;
    (base.add(HEADER_SIZE) as *mut u64).write(len);
    std::ptr::copy_nonoverlapping(bytes, base.add(STRING_DATA), len as usize);
    object
}

/// A new string of `len` bytes, whose bytes the caller writes at the
/// address it also gives.
///
/// # Safety
///
/// The caller must write `len` bytes of UTF-8 there before the string is
/// used.
pub unsafe fn new_uninit(len: usize) -> (*mut Header, *mut u8) {
    let Some(size) = STRING_DATA.checked_add(len) else {
        crate::panic::panic_message("out of memory", None)
    };
    let object = hex_alloc(size as u64, None);
    let base = object as *mut u8;
    (base.add(HEADER_SIZE) as *mut u64).write(len as u64);
    (object, base.add(STRING_DATA))
}

/// A new string with the UTF-8 bytes `text`.
pub fn string_of(text: &[u8]) -> *mut Header {
    // SAFETY: the slice's bytes, which the caller gives as UTF-8.
    unsafe { hex_string_new(text.as_ptr(), text.len() as u64) }
}

/// The strings `parts` one after the other, in one new string of the size
/// they make (T91).
///
/// # Safety
///
/// Each part must be a live string.
pub unsafe fn joined(parts: &[*const Header]) -> *mut Header {
    let total = parts.iter().map(|p| bytes(*p).len()).sum();
    let (object, mut at) = new_uninit(total);
    for part in parts {
        let part = bytes(*part);
        std::ptr::copy_nonoverlapping(part.as_ptr(), at, part.len());
        at = at.add(part.len());
    }
    object
}

/// The length of `object` in bytes (`String.length`, D13).
///
/// # Safety
///
/// `object` must be a live string.
#[no_mangle]
pub unsafe extern "C" fn hex_string_length(object: *const Header) -> i64 {
    bytes(object).len() as i64
}

/// Whether two strings have the same bytes.
///
/// # Safety
///
/// Both must be live strings.
#[no_mangle]
pub unsafe extern "C" fn hex_string_eq(a: *const Header, b: *const Header) -> bool {
    std::ptr::eq(a, b) || bytes(a) == bytes(b)
}

/// -1, 0 or 1 as `a` sorts before, with or after `b`: byte by byte, which
/// for UTF-8 is the order of the characters.
///
/// # Safety
///
/// Both must be live strings.
#[no_mangle]
pub unsafe extern "C" fn hex_string_compare(a: *const Header, b: *const Header) -> i64 {
    bytes(a).cmp(bytes(b)) as i64
}

unsafe fn text<'a>(object: *const Header) -> &'a str {
    std::str::from_utf8_unchecked(bytes(object))
}

fn string(text: &str) -> *mut Header {
    unsafe { hex_string_new(text.as_ptr(), text.len() as u64) }
}

/// `object` without the whitespace at either end (`String.trim`).
///
/// # Safety
///
/// `object` must be a live string.
#[no_mangle]
pub unsafe extern "C" fn hex_string_trim(object: *const Header) -> *mut Header {
    string(text(object).trim())
}

/// The parts of `object` between the places `sep` occurs, empty ones
/// included, so joining them with `sep` gives `object` back
/// (`String.split`, stdlib §8). An empty `sep` splits into characters.
///
/// # Safety
///
/// Both must be live strings.
#[no_mangle]
pub unsafe extern "C" fn hex_string_split(
    object: *const Header,
    sep: *const Header,
) -> *mut Header {
    let (whole, sep) = (text(object), text(sep));
    let parts: Vec<*mut Header> = if sep.is_empty() {
        whole
            .chars()
            .map(|c| string(c.encode_utf8(&mut [0; 4])))
            .collect()
    } else {
        whole.split(sep).map(string).collect()
    };
    crate::array::of_objects(&parts)
}

/// # Safety
///
/// Both must be live strings.
#[no_mangle]
pub unsafe extern "C" fn hex_string_starts_with(
    object: *const Header,
    prefix: *const Header,
) -> bool {
    bytes(object).starts_with(bytes(prefix))
}

/// # Safety
///
/// Both must be live strings.
#[no_mangle]
pub unsafe extern "C" fn hex_string_ends_with(
    object: *const Header,
    suffix: *const Header,
) -> bool {
    bytes(object).ends_with(bytes(suffix))
}

/// The characters of `object`, as an `array<char>` (`String.chars`).
///
/// # Safety
///
/// `object` must be a live string.
#[no_mangle]
pub unsafe extern "C" fn hex_string_chars(object: *const Header) -> *mut Header {
    let chars: Vec<u32> = text(object).chars().map(u32::from).collect();
    let array = crate::array::hex_array_new(chars.len() as u64, 4, false);
    if !chars.is_empty() {
        std::ptr::copy_nonoverlapping(
            chars.as_ptr(),
            crate::array::data(array) as *mut u32,
            chars.len(),
        );
    }
    array
}

/// An index of `String.slice` as JS reads it: from the end when
/// negative, and clamped to `0..=len` (D92).
fn index_in(index: i64, len: i64) -> i64 {
    if index < 0 {
        (len + index).max(0)
    } else {
        index.min(len)
    }
}

/// The byte range `String.slice(object, start, end)` takes; empty when the
/// start is not before the end.
unsafe fn slice_range(object: *const Header, start: i64, end: i64) -> (usize, usize) {
    let len = text(object).len() as i64;
    let (from, to) = (index_in(start, len), index_in(end, len));
    (from as usize, to.max(from) as usize)
}

/// Why `String.slice(object, start, end)` cannot be taken, if it cannot:
/// a bound cuts a character.
unsafe fn slice_problem(object: *const Header, start: i64, end: i64) -> Option<String> {
    let whole = text(object);
    let (from, to) = slice_range(object, start, end);
    for at in [from, to] {
        if !whole.is_char_boundary(at) {
            return Some(format!(
                "slice {from}..{to} cuts the character at byte {at}"
            ));
        }
    }
    None
}

/// Whether `String.slice(object, start, end)` can be taken.
///
/// # Safety
///
/// `object` must be a live string.
#[no_mangle]
pub unsafe extern "C" fn hex_string_slice_ok(object: *const Header, start: i64, end: i64) -> bool {
    slice_problem(object, start, end).is_none()
}

/// The panic message for a slice that [`hex_string_slice_ok`] refused.
///
/// # Safety
///
/// `object` must be a live string.
#[no_mangle]
pub unsafe extern "C" fn hex_string_slice_message(
    object: *const Header,
    start: i64,
    end: i64,
) -> *mut Header {
    string(&slice_problem(object, start, end).unwrap_or_default())
}

/// The bytes from `start` to `end` of `object`, a range that
/// [`hex_string_slice_ok`] accepted.
///
/// # Safety
///
/// `object` must be a live string.
#[no_mangle]
pub unsafe extern "C" fn hex_string_slice(
    object: *const Header,
    start: i64,
    end: i64,
) -> *mut Header {
    let (from, to) = slice_range(object, start, end);
    let part = &bytes(object)[from..to];
    hex_string_new(part.as_ptr(), part.len() as u64)
}

/// `String.trimStart`.
///
/// # Safety
///
/// `object` must be a live string.
#[no_mangle]
pub unsafe extern "C" fn hex_string_trim_start(object: *const Header) -> *mut Header {
    string(text(object).trim_start())
}

/// `String.trimEnd`.
///
/// # Safety
///
/// `object` must be a live string.
#[no_mangle]
pub unsafe extern "C" fn hex_string_trim_end(object: *const Header) -> *mut Header {
    string(text(object).trim_end())
}

/// The byte offset of the first `part` in `object`, or -1.
///
/// # Safety
///
/// Both must be live strings.
#[no_mangle]
pub unsafe extern "C" fn hex_string_index_of(object: *const Header, part: *const Header) -> i64 {
    text(object).find(text(part)).map_or(-1, |at| at as i64)
}

/// The byte offset of the last `part` in `object`, or -1.
///
/// # Safety
///
/// Both must be live strings.
#[no_mangle]
pub unsafe extern "C" fn hex_string_last_index_of(
    object: *const Header,
    part: *const Header,
) -> i64 {
    text(object).rfind(text(part)).map_or(-1, |at| at as i64)
}

/// `object` with the first `pattern` replaced by `with`, taken as it is
/// (D93).
///
/// # Safety
///
/// All three must be live strings.
#[no_mangle]
pub unsafe extern "C" fn hex_string_replace(
    object: *const Header,
    pattern: *const Header,
    with: *const Header,
) -> *mut Header {
    string(&text(object).replacen(text(pattern), text(with), 1))
}

/// `object` with every `pattern` replaced by `with`; an empty pattern
/// matches between every two characters and at both ends, as in JS.
///
/// # Safety
///
/// All three must be live strings.
#[no_mangle]
pub unsafe extern "C" fn hex_string_replace_all(
    object: *const Header,
    pattern: *const Header,
    with: *const Header,
) -> *mut Header {
    string(&text(object).replace(text(pattern), text(with)))
}

/// `String.toUpperCase`: Unicode's full mapping, so `"ß"` gives `"SS"`.
///
/// # Safety
///
/// `object` must be a live string.
#[no_mangle]
pub unsafe extern "C" fn hex_string_upper(object: *const Header) -> *mut Header {
    string(&text(object).to_uppercase())
}

/// `String.toLowerCase`, with a final sigma as `ς`.
///
/// # Safety
///
/// `object` must be a live string.
#[no_mangle]
pub unsafe extern "C" fn hex_string_lower(object: *const Header) -> *mut Header {
    string(&text(object).to_lowercase())
}

/// `object` `count` times; the caller checked that `count` is not negative.
///
/// # Safety
///
/// `object` must be a live string.
#[no_mangle]
pub unsafe extern "C" fn hex_string_repeat(object: *const Header, count: i64) -> *mut Header {
    // Not `str::repeat`, which panics inside this `extern "C"` function
    // when the size overflows, and aborts (R7): `String.repeat` checks
    // that first, and a size too big to allocate is out of memory.
    let part = bytes(object);
    let count = usize::try_from(count).unwrap_or(0);
    let Some(total) = part.len().checked_mul(count) else {
        crate::panic::panic_message("out of memory", None)
    };
    let (repeated, mut at) = new_uninit(total);
    for _ in 0..count {
        std::ptr::copy_nonoverlapping(part.as_ptr(), at, part.len());
        at = at.add(part.len());
    }
    repeated
}

/// `object` padded with `pad`, repeated and cut, to `length` characters
/// (D93): at the start for `padStart`, at the end for `padEnd`. Unchanged
/// when it is that long already or `pad` is empty.
///
/// # Safety
///
/// Both must be live strings.
#[no_mangle]
pub unsafe extern "C" fn hex_string_pad(
    object: *const Header,
    length: i64,
    pad: *const Header,
    at_start: bool,
) -> *mut Header {
    let (whole, pad) = (text(object), text(pad));
    let have = whole.chars().count() as i64;
    if have >= length || pad.is_empty() {
        return string(whole);
    }
    let fill: String = pad.chars().cycle().take((length - have) as usize).collect();
    if at_start {
        string(&format!("{fill}{whole}"))
    } else {
        string(&format!("{whole}{fill}"))
    }
}

/// The bytes of the string `object`, which the caller keeps alive.
///
/// # Safety
///
/// `object` must be a live string.
pub unsafe fn bytes<'a>(object: *const Header) -> &'a [u8] {
    let base = object as *const u8;
    let len = (base.add(HEADER_SIZE) as *const u64).read();
    std::slice::from_raw_parts(base.add(STRING_DATA), len as usize)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::object::{hex_dec, live_objects, test_lock};

    #[test]
    fn copies_the_bytes() {
        let _lock = test_lock();
        let live = live_objects();
        unsafe {
            let text = "héllo";
            let s = hex_string_new(text.as_ptr(), text.len() as u64);
            assert_eq!(bytes(s), text.as_bytes());
            assert_eq!(hex_string_length(s), 6);
            assert_eq!((*s).size, (STRING_DATA + text.len()) as u64);
            hex_dec(s);
        }
        assert_eq!(live_objects(), live);
    }

    fn owned(object: *mut Header) -> String {
        let s = unsafe { text(object) }.to_string();
        unsafe { hex_dec(object) };
        s
    }

    fn strings_of(array: *mut Header) -> Vec<String> {
        let parts = (0..unsafe { crate::array::len(array) })
            .map(|i| unsafe { text(crate::array::object_at(array, i)) }.to_string())
            .collect();
        unsafe { hex_dec(array) };
        parts
    }

    #[test]
    fn the_string_module() {
        let _lock = test_lock();
        let live = live_objects();
        unsafe {
            let s = string("  héllo, wörld \n");
            let comma = string(",");
            let empty = string("");
            assert_eq!(owned(hex_string_trim(s)), "héllo, wörld");
            assert_eq!(
                strings_of(hex_string_split(s, comma)),
                ["  héllo", " wörld \n"]
            );
            assert_eq!(strings_of(hex_string_split(comma, comma)), ["", ""]);
            assert_eq!(strings_of(hex_string_split(empty, comma)), [""]);
            let he = string("hé");
            assert_eq!(strings_of(hex_string_split(he, empty)), ["h", "é"]);
            let prefix = string("  h");
            assert!(hex_string_starts_with(s, prefix));
            hex_dec(prefix);
            assert!(hex_string_ends_with(s, empty));
            assert!(!hex_string_ends_with(comma, s));
            let chars = hex_string_chars(he);
            assert_eq!(crate::array::len(chars), 2);
            assert_eq!(
                (crate::array::data(chars) as *const u32).add(1).read(),
                'é' as u32
            );
            hex_dec(chars);
            // "hé" is `h`, then `é` in two bytes.
            assert!(hex_string_slice_ok(he, 0, 1));
            assert_eq!(owned(hex_string_slice(he, 1, 3)), "é");
            assert!(!hex_string_slice_ok(he, 0, 2));
            assert_eq!(
                owned(hex_string_slice_message(he, 0, 2)),
                "slice 0..2 cuts the character at byte 2"
            );
            // As in JS: negative from the end, clamped, empty backwards.
            assert_eq!(owned(hex_string_slice(he, 1, 9)), "é");
            assert_eq!(owned(hex_string_slice(he, -2, 3)), "é");
            assert_eq!(owned(hex_string_slice(he, -9, 1)), "h");
            assert_eq!(owned(hex_string_slice(he, 2, 1)), "");
            assert!(!hex_string_slice_ok(he, 0, -1));
            assert_eq!(
                owned(hex_string_slice_message(he, 0, -1)),
                "slice 0..2 cuts the character at byte 2"
            );
            let ab = string("añb");
            let checks = [(&ab, 0, -1, "añ"), (&ab, -1, 9, "b")];
            for (text, start, end, part) in checks {
                assert_eq!(owned(hex_string_slice(*text, start, end)), part);
            }
            let x = string("x");
            let pairs = [
                (hex_string_trim_start(s), "héllo, wörld \n"),
                (hex_string_trim_end(s), "  héllo, wörld"),
                (hex_string_upper(ab), "AÑB"),
                (hex_string_replace(s, comma, x), "  héllox wörld \n"),
                (hex_string_repeat(x, 3), "xxx"),
                (hex_string_pad(x, 3, he, true), "héx"),
                (hex_string_pad(x, 4, he, false), "xhéh"),
                (hex_string_pad(ab, 2, x, true), "añb"),
                (hex_string_pad(x, 3, empty, true), "x"),
                (hex_string_replace_all(he, empty, x), "xhxéx"),
            ];
            for (made, expected) in pairs {
                assert_eq!(owned(made), expected);
            }
            let csv = string("a,b,,c");
            let pair = string(",,");
            assert_eq!(hex_string_index_of(csv, pair), 3);
            assert_eq!(hex_string_last_index_of(csv, comma), 4);
            assert_eq!(hex_string_index_of(csv, x), -1);
            assert_eq!(hex_string_index_of(csv, empty), 0);
            assert_eq!(hex_string_last_index_of(csv, empty), 6);
            // Byte offsets (D13): `ö` is after the two bytes of `é`.
            let o = string("ö");
            assert_eq!(hex_string_index_of(s, o), 11);
            for object in [csv, pair, o] {
                hex_dec(object);
            }
            hex_dec(x);
            hex_dec(ab);
            for object in [s, comma, empty, he] {
                hex_dec(object);
            }
        }
        assert_eq!(live_objects(), live);
    }

    #[test]
    fn equal_bytes_are_equal_strings() {
        let _lock = test_lock();
        unsafe {
            let a = hex_string_new("GET".as_ptr(), 3);
            let b = hex_string_new("GET".as_ptr(), 3);
            let c = hex_string_new("GE".as_ptr(), 2);
            assert!(hex_string_eq(a, b));
            assert!(hex_string_eq(a, a));
            assert!(!hex_string_eq(a, c));
            assert_eq!(hex_string_compare(a, b), 0);
            assert_eq!(hex_string_compare(c, a), -1);
            assert_eq!(hex_string_compare(a, c), 1);
            hex_dec(a);
            hex_dec(b);
            hex_dec(c);
        }
    }
}
