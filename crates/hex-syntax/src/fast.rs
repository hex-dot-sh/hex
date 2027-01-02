//! Maps keyed by a few small numbers, such as a [`crate::Span`].
//!
//! The compiler looks up millions of them, and the hash of the standard
//! library, made to withstand keys someone chose to collide, took a tenth
//! of the time of a check. A program that chose its spans to collide
//! would only slow down its own compilation.

use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

/// A `HashMap` for keys made of a few small numbers.
pub type FastMap<K, V> = HashMap<K, V, BuildHasherDefault<FastHasher>>;

/// Multiplies each number into the hash, as rustc's own maps do.
#[derive(Clone, Copy, Debug, Default)]
pub struct FastHasher(u64);

impl FastHasher {
    fn add(&mut self, n: u64) {
        self.0 = (self.0.wrapping_add(n)).wrapping_mul(0xf135_7aea_2e62_a9c5);
    }
}

impl Hasher for FastHasher {
    fn write(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.add(u64::from(*byte));
        }
    }

    fn write_u32(&mut self, n: u32) {
        self.add(u64::from(n));
    }

    fn write_u64(&mut self, n: u64) {
        self.add(n);
    }

    fn write_usize(&mut self, n: usize) {
        self.add(n as u64);
    }

    /// The high bits are the mixed ones, and the map chooses a place by the
    /// low ones.
    fn finish(&self) -> u64 {
        self.0.rotate_left(26)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Span;
    use std::collections::HashSet;
    use std::hash::BuildHasher;

    #[test]
    fn spans_close_to_each_other_spread() {
        let build = BuildHasherDefault::<FastHasher>::default();
        let places: HashSet<u64> = (0..4096u32)
            .map(|i| build.hash_one(Span::new(i * 7, i * 7 + 3)) & 0xffff)
            .collect();
        // As many as random places would be: 4096 less about 125.
        assert!(places.len() > 3800, "{} places", places.len());
    }
}
