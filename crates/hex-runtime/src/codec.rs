//! What `Bytes` reads and writes beyond raw bytes (T118, D94): binary
//! numbers at an offset, base64 and hex with the rules of JS's
//! `Uint8Array.fromBase64` and `fromHex`, UTF-16LE and Latin-1 text as
//! Node's `Buffer` stores it, and searching.
//!
//! A problem code is -1 when a text is fine, -2 when it stops in the
//! middle of a byte, and otherwise the byte offset of the first character
//! that does not belong.

use crate::bytes::{bytes, data, len, owning};
use crate::object::Header;

const SIGNED: i64 = 1;
const LITTLE: i64 = 2;

pub(crate) unsafe fn filled(content: &[u8]) -> *mut Header {
    let count = content.len() as u64;
    let object = owning(count, count);
    if count > 0 {
        std::ptr::copy_nonoverlapping(content.as_ptr(), data(object), content.len());
    }
    object
}

fn text_of(content: &str) -> *mut Header {
    crate::string::string_of(content.as_bytes())
}

/// `n` zero bytes (`Bytes.alloc`); `n` is not negative.
#[no_mangle]
pub extern "C" fn hex_bytes_alloc(n: i64) -> *mut Header {
    let count = n.max(0) as u64;
    unsafe {
        let object = owning(count, count);
        if count > 0 {
            std::ptr::write_bytes(data(object), 0, count as usize);
        }
        object
    }
}

/// Where `needle` first starts in `object`, or -1. An empty needle is at
/// 0, as in JS.
///
/// # Safety
///
/// Both must be live `bytes`.
#[no_mangle]
pub unsafe extern "C" fn hex_bytes_index_of(object: *const Header, needle: *const Header) -> i64 {
    position(bytes(object), bytes(needle)).map_or(-1, |i| i as i64)
}

fn position(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    let Some((&first, _)) = needle.split_first() else {
        return Some(0);
    };
    if needle.len() > haystack.len() {
        return None;
    }
    let last = haystack.len() - needle.len();
    let mut at = 0;
    while at <= last {
        let rest = &haystack[at..=last];
        let skip = rest.iter().position(|&b| b == first)?;
        at += skip;
        if &haystack[at..at + needle.len()] == needle {
            return Some(at);
        }
        at += 1;
    }
    None
}

/// The number of `width` bytes at `offset`, which the caller has checked
/// are there; signed and little-endian as `flags` say.
///
/// # Safety
///
/// `object` must be a live `bytes` with `width` bytes at `offset`.
#[no_mangle]
pub unsafe extern "C" fn hex_bytes_read(
    object: *const Header,
    offset: i64,
    width: i64,
    flags: i64,
) -> i64 {
    let at = offset as usize;
    let raw = &bytes(object)[at..at + width as usize];
    let mut bits: u64 = 0;
    for i in 0..raw.len() {
        let byte = if flags & LITTLE != 0 {
            raw[raw.len() - 1 - i]
        } else {
            raw[i]
        };
        bits = (bits << 8) | byte as u64;
    }
    let shift = 64 - 8 * width as u32;
    if flags & SIGNED != 0 && shift > 0 {
        ((bits << shift) as i64) >> shift
    } else {
        bits as i64
    }
}

/// Eight bytes at `offset` as a `u64` (`readUInt64BE` and `LE`).
///
/// # Safety
///
/// As [`hex_bytes_read`], with 8 bytes.
#[no_mangle]
pub unsafe extern "C" fn hex_bytes_read_u64(object: *const Header, offset: i64, flags: i64) -> u64 {
    hex_bytes_read(object, offset, 8, flags & LITTLE) as u64
}

/// Whether `value` fits in `width` bytes, signed or not.
fn fits(value: i64, width: i64, flags: i64) -> bool {
    if width >= 8 {
        return true;
    }
    let bits = 8 * width as u32;
    if flags & SIGNED != 0 {
        let low = -(1i64 << (bits - 1));
        let high = (1i64 << (bits - 1)) - 1;
        (low..=high).contains(&value)
    } else {
        (0..(1i64 << bits)).contains(&value)
    }
}

/// Writes `value` in `width` bytes at `offset` of `object`, which the
/// caller made unique. Gives -1 when it did, -2 when `value` does not fit
/// in the width, or else the buffer's length, when the bytes would not
/// all be in it; nothing is written then.
///
/// # Safety
///
/// `object` must be a live `bytes` that owns its buffer, with no other
/// reference to it.
#[no_mangle]
pub unsafe extern "C" fn hex_bytes_write(
    object: *mut Header,
    offset: i64,
    width: i64,
    flags: i64,
    value: i64,
) -> i64 {
    let count = len(object) as i64;
    if offset < 0 || offset > count - width {
        return count;
    }
    if !fits(value, width, flags) {
        return -2;
    }
    let at = data(object).add(offset as usize);
    for i in 0..width as usize {
        let shift = if flags & LITTLE != 0 {
            8 * i
        } else {
            8 * (width as usize - 1 - i)
        };
        at.add(i).write((value as u64 >> shift) as u8);
    }
    -1
}

/// The panic message for a write [`hex_bytes_write`] refused with `status`.
#[no_mangle]
pub extern "C" fn hex_bytes_write_message(
    status: i64,
    offset: i64,
    width: i64,
    flags: i64,
    value: i64,
) -> *mut Header {
    let text = if status == -2 {
        let bits = 8 * width as u32;
        let (low, high) = if flags & SIGNED != 0 {
            (-(1i64 << (bits - 1)), (1i64 << (bits - 1)) - 1)
        } else {
            (0, (1i64 << bits) - 1)
        };
        format!("value {value} is outside {low} to {high}")
    } else {
        let s = if width == 1 { "" } else { "s" };
        format!("cannot write {width} byte{s} at offset {offset} of bytes of length {status}")
    };
    text_of(&text)
}

/// `text` as UTF-16LE (`kind` 1) or Latin-1 (`kind` 2), as Node's
/// `Buffer.from`: Latin-1 keeps the low byte of each UTF-16 unit.
///
/// # Safety
///
/// `text` must be a live string.
#[no_mangle]
pub unsafe extern "C" fn hex_bytes_encode(text: *const Header, kind: i64) -> *mut Header {
    let text = std::str::from_utf8_unchecked(crate::string::bytes(&text));
    let units = text.encode_utf16();
    let out: Vec<u8> = if kind == 1 {
        units.flat_map(|u| u.to_le_bytes()).collect()
    } else {
        units.map(|u| u as u8).collect()
    };
    filled(&out)
}

/// The first byte of `object` that does not decode as UTF-16LE (`kind`
/// 1), or -1. Latin-1 always decodes.
///
/// # Safety
///
/// `object` must be a live `bytes`.
#[no_mangle]
pub unsafe extern "C" fn hex_bytes_decode_problem(object: *const Header, kind: i64) -> i64 {
    if kind != 1 {
        return -1;
    }
    let raw = bytes(object);
    let mut i = 0;
    while i + 1 < raw.len() {
        let unit = u16::from_le_bytes([raw[i], raw[i + 1]]);
        match unit {
            0xD800..=0xDBFF => {
                let next = raw
                    .get(i + 2..i + 4)
                    .map(|p| u16::from_le_bytes([p[0], p[1]]));
                if !matches!(next, Some(0xDC00..=0xDFFF)) {
                    return i as i64;
                }
                i += 4;
            }
            0xDC00..=0xDFFF => return i as i64,
            _ => i += 2,
        }
    }
    if i < raw.len() {
        return i as i64;
    }
    -1
}

/// `object` as text, from UTF-16LE (`kind` 1, which
/// [`hex_bytes_decode_problem`] accepted) or Latin-1.
///
/// # Safety
///
/// `object` must be a live `bytes`.
#[no_mangle]
pub unsafe extern "C" fn hex_bytes_decode(object: *const Header, kind: i64) -> *mut Header {
    let raw = bytes(object);
    let text: String = if kind == 1 {
        let units: Vec<u16> = raw
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&p| u16::from_le_bytes(p))
            .collect();
        String::from_utf16_lossy(&units)
    } else {
        raw.iter().map(|&b| b as char).collect()
    };
    text_of(&text)
}

const STANDARD: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
const URL_SAFE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

pub(crate) fn to_base64(raw: &[u8], url: bool, omit_padding: bool) -> String {
    let table = if url { URL_SAFE } else { STANDARD };
    let mut out = String::with_capacity(raw.len().div_ceil(3) * 4);
    for chunk in raw.chunks(3) {
        let b = [
            chunk[0],
            chunk.get(1).copied().unwrap_or(0),
            chunk.get(2).copied().unwrap_or(0),
        ];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        let digits = chunk.len() + 1;
        for i in 0..4 {
            if i < digits {
                out.push(table[((n >> (18 - 6 * i)) & 63) as usize] as char);
            } else if !omit_padding {
                out.push('=');
            }
        }
    }
    out
}

fn sextet(c: u8, url: bool) -> Option<u8> {
    Some(match c {
        b'A'..=b'Z' => c - b'A',
        b'a'..=b'z' => c - b'a' + 26,
        b'0'..=b'9' => c - b'0' + 52,
        b'+' if !url => 62,
        b'/' if !url => 63,
        b'-' if url => 62,
        b'_' if url => 63,
        _ => return None,
    })
}

fn is_space(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\n' | b'\x0c' | b'\r')
}

/// Decodes base64 as JS's `Uint8Array.fromBase64` does with its default,
/// loose last chunk: whitespace is skipped, padding may be left out, and
/// once it starts only whitespace may follow.
fn from_base64(text: &[u8], url: bool) -> Result<Vec<u8>, i64> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let mut acc: u32 = 0;
    let mut held = 0;
    let mut i = 0;
    while i < text.len() {
        let c = text[i];
        if is_space(c) {
            i += 1;
            continue;
        }
        if c == b'=' {
            // Padding completes a chunk of two or three digits.
            let wanted = match held {
                2 => 2,
                3 => 1,
                _ => return Err(i as i64),
            };
            let mut seen = 0;
            while i < text.len() {
                match text[i] {
                    b'=' if seen < wanted => seen += 1,
                    c if is_space(c) => {}
                    _ => return Err(i as i64),
                }
                i += 1;
            }
            if seen < wanted {
                return Err(-2);
            }
            break;
        }
        let Some(v) = sextet(c, url) else {
            return Err(i as i64);
        };
        acc = (acc << 6) | v as u32;
        held += 1;
        if held == 4 {
            out.extend_from_slice(&[(acc >> 16) as u8, (acc >> 8) as u8, acc as u8]);
            acc = 0;
            held = 0;
        }
        i += 1;
    }
    match held {
        0 => {}
        1 => return Err(-2),
        2 => out.push((acc >> 4) as u8),
        _ => out.extend_from_slice(&[(acc >> 10) as u8, (acc >> 2) as u8]),
    }
    Ok(out)
}

fn from_hex(text: &[u8]) -> Result<Vec<u8>, i64> {
    let digit = |i: usize| -> Result<u8, i64> {
        let c = text[i];
        Ok(match c {
            b'0'..=b'9' => c - b'0',
            b'a'..=b'f' => c - b'a' + 10,
            b'A'..=b'F' => c - b'A' + 10,
            _ => return Err(i as i64),
        })
    };
    let mut out = Vec::with_capacity(text.len() / 2);
    for i in (0..text.len()).step_by(2) {
        let high = digit(i)?;
        if i + 1 == text.len() {
            return Err(-2);
        }
        out.push((high << 4) | digit(i + 1)?);
    }
    Ok(out)
}

/// `object` in base64: URL-safe when `url`, without `=` when
/// `omit_padding`.
///
/// # Safety
///
/// `object` must be a live `bytes`.
#[no_mangle]
pub unsafe extern "C" fn hex_bytes_to_base64(
    object: *const Header,
    url: bool,
    omit_padding: bool,
) -> *mut Header {
    text_of(&to_base64(bytes(object), url, omit_padding))
}

/// The problem with `text` as base64, or -1.
///
/// # Safety
///
/// `text` must be a live string.
#[no_mangle]
pub unsafe extern "C" fn hex_bytes_base64_problem(text: *const Header, url: bool) -> i64 {
    from_base64(crate::string::bytes(&text), url)
        .err()
        .unwrap_or(-1)
}

/// The bytes of the base64 `text`, which [`hex_bytes_base64_problem`]
/// accepted.
///
/// # Safety
///
/// `text` must be a live string.
#[no_mangle]
pub unsafe extern "C" fn hex_bytes_from_base64(text: *const Header, url: bool) -> *mut Header {
    filled(&from_base64(crate::string::bytes(&text), url).unwrap_or_default())
}

/// `object` as lowercase hex.
///
/// # Safety
///
/// `object` must be a live `bytes`.
#[no_mangle]
pub unsafe extern "C" fn hex_bytes_to_hex(object: *const Header) -> *mut Header {
    let raw = bytes(object);
    let mut out = String::with_capacity(raw.len() * 2);
    for b in raw {
        out.push_str(&format!("{b:02x}"));
    }
    text_of(&out)
}

/// The problem with `text` as hex, or -1.
///
/// # Safety
///
/// `text` must be a live string.
#[no_mangle]
pub unsafe extern "C" fn hex_bytes_hex_problem(text: *const Header) -> i64 {
    from_hex(crate::string::bytes(&text)).err().unwrap_or(-1)
}

/// The bytes of the hex `text`, which [`hex_bytes_hex_problem`] accepted.
///
/// # Safety
///
/// `text` must be a live string.
#[no_mangle]
pub unsafe extern "C" fn hex_bytes_from_hex(text: *const Header) -> *mut Header {
    filled(&from_hex(crate::string::bytes(&text)).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_rfc_4648() {
        let vectors = [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg=="),
            ("fooba", "Zm9vYmE="),
            ("foobar", "Zm9vYmFy"),
        ];
        for (plain, encoded) in vectors {
            assert_eq!(to_base64(plain.as_bytes(), false, false), encoded);
            assert_eq!(
                from_base64(encoded.as_bytes(), false).unwrap(),
                plain.as_bytes()
            );
            let bare = encoded.trim_end_matches('=');
            assert_eq!(to_base64(plain.as_bytes(), false, true), bare);
            assert_eq!(
                from_base64(bare.as_bytes(), false).unwrap(),
                plain.as_bytes()
            );
        }
    }

    #[test]
    fn base64_alphabets_and_problems() {
        let raw = [0xfb, 0xff, 0xbf];
        assert_eq!(to_base64(&raw, false, false), "+/+/");
        assert_eq!(to_base64(&raw, true, false), "-_-_");
        assert_eq!(from_base64(b"-_-_", true).unwrap(), raw);
        assert_eq!(from_base64(b"-_-_", false), Err(0));
        assert_eq!(from_base64(b"+/+/", true), Err(0));
        assert_eq!(from_base64(b"Zm9v YmFy\n", false).unwrap(), b"foobar");
        assert_eq!(from_base64(b"Zm9vY", false), Err(-2));
        assert_eq!(from_base64(b"Zm=", false), Err(-2));
        assert_eq!(from_base64(b"Z===", false), Err(1));
        assert_eq!(from_base64(b"Zm==Zm9v", false), Err(4));
        assert_eq!(from_base64(b"Zm9v!", false), Err(4));
        assert_eq!(from_base64(b"Zm9=", false).unwrap(), b"fo");
    }

    #[test]
    fn hex_reads_both_cases() {
        assert_eq!(from_hex(b"00ffAb").unwrap(), [0, 255, 0xab]);
        assert_eq!(from_hex(b"abc"), Err(-2));
        assert_eq!(from_hex(b"0g"), Err(1));
        assert_eq!(from_hex(b"").unwrap(), Vec::<u8>::new());
    }

    #[test]
    fn values_fit_their_width() {
        assert!(fits(255, 1, 0) && !fits(256, 1, 0) && !fits(-1, 1, 0));
        assert!(fits(-128, 1, SIGNED) && !fits(128, 1, SIGNED));
        assert!(fits(65535, 2, LITTLE) && !fits(65536, 2, 0));
        assert!(fits(i64::MIN, 8, SIGNED) && fits(-1, 8, 0));
    }

    #[test]
    fn search_finds_the_first_match() {
        assert_eq!(position(b"abcabc", b"cab"), Some(2));
        assert_eq!(position(b"abc", b""), Some(0));
        assert_eq!(position(b"ab", b"abc"), None);
        assert_eq!(position(b"aab", b"ab"), Some(1));
    }
}
