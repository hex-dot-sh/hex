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
