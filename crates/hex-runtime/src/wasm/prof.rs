//! `hex prof` (T139) does not measure programs in the browser, which has
//! a profiler of its own: nothing is recorded.

/// A copy-on-write copy.
#[inline(always)]
pub fn copied(_bytes: usize) {}

/// A heap allocation.
#[inline(always)]
pub fn allocated(_size: usize) {}
