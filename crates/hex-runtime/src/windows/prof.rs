//! The profiler behind `hex prof`, which is not on Windows (D398): `hex
//! prof` runs programs where `hex` runs.

/// Says that there is no profile to come, for `HEX_PROF`.
pub fn start(_path: String) {
    crate::io::write_stderr(b"hex: a program for Windows cannot be profiled\n");
}

pub fn finish() {}

#[inline(always)]
pub fn enter_task(_base: usize) -> usize {
    0
}

#[inline(always)]
pub fn leave_task(_outer: usize) {}

#[inline(always)]
pub fn copied(_bytes: usize) {}

#[inline(always)]
pub fn allocated(_size: usize) {}
