//! The random values of `Crypto` (T121, D95), and `Crypto.equal`, the same
//! in native programs and in the browser: [`fill`] is where the random
//! bytes come from there.

use crate::bytes::bytes as content;
use crate::crypto::fill;
use crate::object::Header;

fn random_u64() -> u64 {
    let mut word = [0u8; 8];
    fill(&mut word);
    u64::from_le_bytes(word)
}

/// `n` bytes, not fewer than none, that `write` fills where they are: a
/// `bytes` made first (B6), so a length too big to allocate is `out of
/// memory` (D214), where a Rust `Vec` of it aborted the process.
pub(crate) unsafe fn made(n: i64, write: impl FnOnce(&mut [u8])) -> *mut Header {
    let len = n.max(0) as u64;
    unsafe {
        let object = crate::bytes::owning(len, len);
        if len > 0 {
            write(std::slice::from_raw_parts_mut(
                crate::bytes::data(object),
                len as usize,
            ));
        }
        object
    }
}

/// `n` random bytes; `n` is not negative.
#[no_mangle]
pub extern "C" fn hex_crypto_random_bytes(n: i64) -> *mut Header {
    unsafe { made(n, fill) }
}

/// A random integer from `min` up to `max`, not included, each as likely;
/// `min` is below `max`.
#[no_mangle]
pub extern "C" fn hex_crypto_random_int(min: i64, max: i64) -> i64 {
    let range = (i128::from(max) - i128::from(min)) as u128;
    if range == 0 || range > u128::from(u64::MAX) {
        // Every `int` is in range: any word will do.
        return random_u64() as i64;
    }
    let range = range as u64;
    // The words of the last, partial run of `range` are drawn again, so
    // that each value is as likely.
    let limit = u64::MAX - (u64::MAX % range + 1) % range;
    loop {
        let word = random_u64();
        if word <= limit {
            return (i128::from(min) + i128::from(word % range)) as i64;
        }
    }
}

/// A random version 4 UUID, in lowercase, as `crypto.randomUUID()`.
#[no_mangle]
pub extern "C" fn hex_crypto_uuid() -> *mut Header {
    let mut b = [0u8; 16];
    fill(&mut b);
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let mut text = String::with_capacity(36);
    for (i, byte) in b.iter().enumerate() {
        if matches!(i, 4 | 6 | 8 | 10) {
            text.push('-');
        }
        text.push_str(&format!("{byte:02x}"));
    }
    crate::string::string_of(text.as_bytes())
}

/// Whether `a` and `b` hold the same bytes, in a time that depends only on
/// their lengths; different lengths are not equal.
///
/// # Safety
///
/// Both must be live `bytes`.
#[no_mangle]
pub unsafe extern "C" fn hex_crypto_equal(a: *const Header, b: *const Header) -> bool {
    let (a, b) = unsafe { (content(a), content(b)) };
    if a.len() != b.len() {
        return false;
    }
    let difference = a.iter().zip(b).fold(0u8, |d, (x, y)| d | (x ^ y));
    std::hint::black_box(difference) == 0
}
