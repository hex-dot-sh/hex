//! Process-keyed hashing (D40, D49, T58).
//!
//! One random key is chosen per process, so the same value hashes the same
//! within a run and a flood of chosen keys cannot rely on the hashes.
//! Floats follow `==`: every NaN hashes alike, and `0.0` hashes like `-0.0`.
//! The result is never negative, so `hash % n` in Hex stays in range.

use std::sync::OnceLock;

use crate::object::Header;

/// The key mixed into every hash. `1` keeps it from being zero. Under
/// `HEX_STATS` it is fixed, so that a `HashMap` probes the same way on
/// every run and the counts are the same (T81).
fn seed() -> u64 {
    static SEED: OnceLock<u64> = OnceLock::new();
    *SEED.get_or_init(|| {
        if crate::stats::enabled() {
            return 0x6865785f6d32_u64 | 1;
        }
        random() | 1
    })
}

#[cfg(not(target_family = "wasm"))]
fn random() -> u64 {
    use std::collections::hash_map::RandomState;
    use std::hash::BuildHasher;
    RandomState::new().hash_one(0x6865785f6d32_u64)
}

/// From two addresses, as Rust's `RandomState` has it in a browser, but
/// without the SipHash that it brings. Not from the page: Cloudflare gives no
/// random numbers outside a request, where a program starts (D415).
#[cfg(target_family = "wasm")]
fn random() -> u64 {
    let stack = 0u8;
    let heap = Box::new(0u8);
    let address = |of: &u8| std::ptr::from_ref(std::hint::black_box(of)).addr() as u64;
    mix(address(&stack), address(&heap))
}

fn mix(acc: u64, value: u64) -> u64 {
    let mut x = acc.wrapping_add(value).wrapping_mul(0x517c_c1b7_2722_0a95);
    x ^= x >> 32;
    x = x.wrapping_mul(0x517c_c1b7_2722_0a95);
    x ^ (x >> 32)
}

/// Clears the sign bit so a hash used as `hash % n` is not negative.
fn finish(hash: u64) -> i64 {
    (hash & 0x7fff_ffff_ffff_ffff) as i64
}

#[no_mangle]
pub extern "C" fn hex_hash_i64(value: i64) -> i64 {
    finish(mix(seed(), value as u64))
}

hex_ffi::wide_abi! {
    #[no_mangle]
    pub extern "C" fn hex_hash_i128(value: i128) -> i64 {
        let bits = value as u128;
        finish(mix(mix(seed(), bits as u64), (bits >> 64) as u64))
    }
}

hex_ffi::wide_abi! {
    #[no_mangle]
    pub extern "C" fn hex_hash_u128(value: u128) -> i64 {
        finish(mix(mix(seed(), value as u64), (value >> 64) as u64))
    }
}

fn f64_bits(value: f64) -> u64 {
    if value.is_nan() {
        0x7ff8_0000_0000_0000
    } else if value == 0.0 {
        // `0.0 == -0.0` in Rust, as in Hex (§8).
        0
    } else {
        value.to_bits()
    }
}

fn f32_bits(value: f32) -> u64 {
    if value.is_nan() {
        0x7fc0_0000
    } else if value == 0.0 {
        0
    } else {
        u64::from(value.to_bits())
    }
}

#[no_mangle]
pub extern "C" fn hex_hash_f64(value: f64) -> i64 {
    finish(mix(seed(), f64_bits(value)))
}

#[no_mangle]
pub extern "C" fn hex_hash_f32(value: f32) -> i64 {
    finish(mix(seed(), f32_bits(value)))
}

/// Mixes `next` into `acc`. The sign bit is left for [`hex_hash_finish`].
#[no_mangle]
pub extern "C" fn hex_hash_mix(acc: i64, next: i64) -> i64 {
    mix(acc as u64, next as u64) as i64
}

#[no_mangle]
pub extern "C" fn hex_hash_finish(hash: i64) -> i64 {
    finish(hash as u64)
}

/// The hash of the bytes of `object`.
///
/// # Safety
///
/// `object` must be a live string.
#[no_mangle]
pub unsafe extern "C" fn hex_hash_string(object: *const Header) -> i64 {
    hash_slice(crate::string::bytes(&object))
}

/// The hash of the bytes of `object`.
///
/// # Safety
///
/// `object` must be a live `bytes`.
#[no_mangle]
pub unsafe extern "C" fn hex_hash_bytes(object: *const Header) -> i64 {
    hash_slice(crate::bytes::bytes(object))
}

fn hash_slice(data: &[u8]) -> i64 {
    let mut hash = mix(seed(), data.len() as u64);
    let (chunks, rest) = data.as_chunks::<8>();
    for chunk in chunks {
        hash = mix(hash, u64::from_le_bytes(*chunk));
    }
    if !rest.is_empty() {
        let mut buf = [0u8; 8];
        buf[..rest.len()].copy_from_slice(rest);
        hash = mix(hash, u64::from_le_bytes(buf));
    }
    finish(hash)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::object::{hex_dec, live_objects, test_lock};

    #[test]
    fn floats_strings_and_sign() {
        let _lock = test_lock();
        let before = live_objects();
        assert_eq!(hex_hash_f64(0.0), hex_hash_f64(-0.0));
        assert_eq!(
            hex_hash_f64(f64::NAN),
            hex_hash_f64(f64::from_bits(0x7ff8_0000_0000_0001))
        );
        assert_ne!(hex_hash_f64(1.0), hex_hash_f64(2.0));
        assert_eq!(hex_hash_f32(0.0), hex_hash_f32(-0.0));
        assert_eq!(
            hex_hash_f32(f32::NAN),
            hex_hash_f32(f32::from_bits(0x7fc0_0001))
        );
        assert_eq!(hex_hash_i64(1), hex_hash_i64(1));
        assert_ne!(hex_hash_i64(1), hex_hash_i64(2));
        assert!(hex_hash_i64(1) >= 0);
        assert!(hex_hash_i64(-1) >= 0);
        assert!(hex_hash_i128(-99) >= 0);
        assert_eq!(hex_hash_u128(7), hex_hash_u128(7));
        unsafe {
            let a = crate::string::hex_string_new(b"ab".as_ptr(), 2);
            let b = crate::string::hex_string_new(b"ab".as_ptr(), 2);
            let c = crate::string::hex_string_new(b"ba".as_ptr(), 2);
            assert_eq!(hex_hash_string(a), hex_hash_string(b));
            assert_ne!(hex_hash_string(a), hex_hash_string(c));
            assert!(hex_hash_string(a) >= 0);
            hex_dec(a);
            hex_dec(b);
            hex_dec(c);
        }
        assert_eq!(live_objects(), before);
    }
}
