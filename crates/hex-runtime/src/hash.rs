//! Process-keyed hashing (D40, D49, T58).
//!
//! The keys are random ones of the process, so the same value hashes the same
//! within a run and a flood of chosen values cannot rely on the hashes.
//! Floats follow `==`: every NaN hashes alike, and `0.0` hashes like `-0.0`.
//! The result is never negative, so `hash % n` in Hex stays in range.

use std::sync::OnceLock;

use crate::value::abi;

struct Keys {
    /// What a hash begins with.
    start: u64,
    /// What each part of a value is multiplied with, and the end.
    parts: u64,
    end: u64,
}

/// Under `HEX_STATS` they are fixed, so that a `HashMap` probes the same way on
/// every run and the counts are the same (T81).
fn keys() -> &'static Keys {
    static KEYS: OnceLock<Keys> = OnceLock::new();
    KEYS.get_or_init(|| {
        if crate::stats::enabled() {
            return Keys {
                start: 0x6865_785f_6d32,
                parts: 0x9e37_79b9_7f4a_7c15,
                end: 0x517c_c1b7_2722_0a95,
            };
        }
        use std::collections::hash_map::RandomState;
        use std::hash::BuildHasher;
        let random = RandomState::new();
        // Odd, so that none is zero.
        let [start, parts, end] = [1, 2, 3].map(|i: u64| random.hash_one(i) | 1);
        Keys { start, parts, end }
    })
}

/// Both halves of the product. With keys that nobody knows: a fixed number here
/// let chosen values have the same hash whatever the key was that was added to
/// them (D509).
fn fold(value: u64, key: u64) -> u64 {
    let product = u128::from(value) * u128::from(key);
    product as u64 ^ (product >> 64) as u64
}

impl Keys {
    fn mix(&self, acc: u64, value: u64) -> u64 {
        fold(acc ^ value, self.parts)
    }

    /// Without one more product values that differ by steps of the same size
    /// may stand close together. Clears the sign bit, so that a hash used as
    /// `hash % n` is not negative.
    fn finish(&self, hash: u64) -> i64 {
        (fold(hash, self.end) & 0x7fff_ffff_ffff_ffff) as i64
    }

    /// The hash of a value of eight bytes or fewer.
    fn one(&self, value: u64) -> i64 {
        self.finish(self.mix(self.start, value))
    }

    fn two(&self, value: u128) -> i64 {
        let low = self.mix(self.start, value as u64);
        self.finish(self.mix(low, (value >> 64) as u64))
    }
}

#[abi]
pub fn hex_hash_i64(value: i64) -> i64 {
    keys().one(value as u64)
}

#[abi]
pub fn hex_hash_i128(value: i128) -> i64 {
    keys().two(value as u128)
}

#[abi]
pub fn hex_hash_u128(value: u128) -> i64 {
    keys().two(value)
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

#[abi]
pub fn hex_hash_f64(value: f64) -> i64 {
    keys().one(f64_bits(value))
}

#[abi]
pub fn hex_hash_f32(value: f32) -> i64 {
    keys().one(f32_bits(value))
}

/// Mixes `next` into `acc`. The sign bit is left for [`hex_hash_finish`].
///
/// Turned, as both may be the hash of the same number: of a constructor and of
/// its first field. They took each other away, whatever the keys were (D510).
#[abi]
pub fn hex_hash_mix(acc: i64, next: i64) -> i64 {
    keys().mix((acc as u64).rotate_left(23), next as u64) as i64
}

#[abi]
pub fn hex_hash_finish(hash: i64) -> i64 {
    keys().finish(hash as u64)
}

/// The hash of the bytes of `object`.
#[abi]
pub fn hex_hash_string(object: &str) -> i64 {
    hash_slice(object.as_bytes())
}

/// The hash of the bytes of `object`.
#[abi]
pub fn hex_hash_bytes(object: &[u8]) -> i64 {
    hash_slice(object)
}

fn hash_slice(data: &[u8]) -> i64 {
    let keys = keys();
    let mut hash = keys.mix(keys.start, data.len() as u64);
    let (chunks, rest) = data.as_chunks::<8>();
    for chunk in chunks {
        hash = keys.mix(hash, u64::from_le_bytes(*chunk));
    }
    if !rest.is_empty() {
        let mut buf = [0u8; 8];
        buf[..rest.len()].copy_from_slice(rest);
        hash = keys.mix(hash, u64::from_le_bytes(buf));
    }
    keys.finish(hash)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The factor of the hash before D509, and its inverse.
    const BEFORE: u64 = 0x517c_c1b7_2722_0a95;

    fn inverse() -> u64 {
        let step = |x: u64, _| x.wrapping_mul(2u64.wrapping_sub(BEFORE.wrapping_mul(x)));
        let inverse = (0..6).fold(BEFORE, step);
        assert_eq!(inverse.wrapping_mul(BEFORE), 1);
        inverse
    }

    #[test]
    fn chosen_numbers_do_not_stand_together() {
        // Attack round 49: of these each looked at hundreds of places in a
        // `Map`, whatever the key of the process was.
        let inverse = inverse();
        for (factor, shift) in [(inverse, 18), (inverse, 14), (BEFORE, 27), (1, 27), (1, 0)] {
            let (mut taken, mut looks) = (vec![false; 1 << 16], 0);
            for j in 0..1_u64 << 15 {
                let value = (j << shift) ^ j.rotate_left((shift + 32) % 64);
                let hash = hex_hash_i64(value.wrapping_mul(factor) as i64);
                let mut at = hash as usize % taken.len();
                while std::mem::replace(&mut taken[at], true) {
                    at = (at + 1) % taken.len();
                    looks += 1;
                }
            }
            assert!(looks < 1 << 16, "{looks} for {factor:x} and {shift}");
        }
    }

    #[test]
    fn chosen_strings_have_hashes_of_their_own() {
        // A change in eight bytes was taken back by one in the next eight, for
        // one of four pairs of changes.
        let signs = [1_u64 << 31, (1_u64 << 31).wrapping_neg()];
        let changes = signs.map(|sign| (1_u64 << 63).wrapping_add(sign));
        let mut hashes = std::collections::HashSet::new();
        let mut strings = 0;
        for at in 0..64 {
            for first in changes {
                for second in changes {
                    let mut parts = [0_u64; 128];
                    parts[2 * at] = inverse().wrapping_mul(first);
                    parts[2 * at + 1] = second.wrapping_neg();
                    let bytes: Vec<u8> = parts.iter().flat_map(|part| part.to_le_bytes()).collect();
                    hashes.insert(hex_hash_bytes(&bytes));
                    strings += 1;
                }
            }
        }
        assert_eq!(hashes.len(), strings);
    }

    #[test]
    fn a_constructor_and_its_field_do_not_take_each_other_away() {
        // Attack round 50: `Ok(0)` and `Error(1)` had the hash 0, whatever the
        // keys were, as both parts were the hash of one number. Of an array of
        // such values each form had the same one.
        let of = |tag: i64, field: i64| hex_hash_mix(hex_hash_i64(tag), hex_hash_i64(field));
        let mut hashes = std::collections::HashSet::new();
        for forms in 0..1_u32 << 12 {
            let items = (0..12).map(|i| i64::from(forms >> i & 1)).map(|i| of(i, i));
            hashes.insert(items.fold(hex_hash_i64(12), hex_hash_mix));
        }
        for tag in 0..64 {
            for field in 0..64 {
                hashes.insert(of(tag, field));
            }
        }
        assert_eq!(hashes.len(), (1 << 12) + 64 * 64);
        assert!(!hashes.contains(&0));
    }

    #[test]
    fn floats_strings_and_sign() {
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
        assert_eq!(hex_hash_string("ab"), hex_hash_bytes(b"ab"));
        assert_ne!(hex_hash_string("ab"), hex_hash_string("ba"));
        assert!(hex_hash_string("ab") >= 0);
    }
}
