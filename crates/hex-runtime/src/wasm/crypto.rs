//! Where the random values of `Crypto` come from in the browser. The rest
//! of `Crypto` is not there.

/// Fills `out` with random bytes from `crypto.getRandomValues`.
pub fn fill(out: &mut [u8]) {
    crate::host::fill(out);
}
