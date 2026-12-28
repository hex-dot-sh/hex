//! The memory of task stacks on Windows (D398).
//!
//! Windows counts committed memory against what the machine has, so a stack
//! commits only its top, and grows as a thread's does: below what is
//! committed lies one guard page, and when a function touches it, the
//! kernel commits it and puts the guard below. It does so for the stack
//! the thread's block names (`task::arch` moves its limits with the task),
//! and never past its end, where the rest of the region is reserved alone
//! and any access faults. Compiled code touches a large frame page by page.

use std::io;

use crate::task::{HEADER_AT, KEPT_TOP, STACK_ALIGN, STACK_FLOOR};

unsafe extern "system" {
    fn VirtualAlloc(at: usize, size: usize, kind: u32, protect: u32) -> usize;
    fn VirtualFree(at: usize, size: usize, kind: u32) -> i32;
}

const COMMIT: u32 = 0x1000;
const RESERVE: u32 = 0x2000;
const DECOMMIT: u32 = 0x4000;
const RELEASE: u32 = 0x8000;
const NO_ACCESS: u32 = 0x01;
const READ_WRITE: u32 = 0x04;
const GUARD: u32 = 0x100;

const PAGE: usize = 4096;

/// The lowest committed byte above the guard page of a stack that has not
/// grown, from the start of its region.
pub const FRESH_LIMIT: usize = STACK_ALIGN - KEPT_TOP;

const _: () = assert!(FRESH_LIMIT - PAGE > STACK_FLOOR && FRESH_LIMIT < HEADER_AT);

/// Commits the guard page below [`FRESH_LIMIT`].
fn guard(base: usize) -> bool {
    // SAFETY: a page of a region this module reserved, with no use yet.
    unsafe { VirtualAlloc(base + FRESH_LIMIT - PAGE, PAGE, COMMIT, READ_WRITE | GUARD) != 0 }
}

/// Reserves a region aligned to [`STACK_ALIGN`], its top committed.
pub fn map() -> io::Result<usize> {
    // Windows cannot give back a part of a reservation, so a larger one
    // finds a place, and the region is reserved there once that is free.
    // Another thread may take the place in between.
    for _ in 0..64 {
        // SAFETY: fresh reservations; no memory in use is touched.
        unsafe {
            let wide = VirtualAlloc(0, 2 * STACK_ALIGN, RESERVE, NO_ACCESS);
            if wide == 0 {
                return Err(io::Error::last_os_error());
            }
            let base = wide.next_multiple_of(STACK_ALIGN);
            VirtualFree(wide, 0, RELEASE);
            if VirtualAlloc(base, STACK_ALIGN, RESERVE, NO_ACCESS) != base {
                continue;
            }
            if VirtualAlloc(base + FRESH_LIMIT, KEPT_TOP, COMMIT, READ_WRITE) == 0 || !guard(base) {
                let error = io::Error::last_os_error();
                VirtualFree(base, 0, RELEASE);
                return Err(error);
            }
            return Ok(base);
        }
    }
    Err(io::Error::other("no room for a task's stack"))
}

/// Gives the region at `base` back.
///
/// # Safety
///
/// `base` must be from [`map`], and no task may run on it.
pub unsafe fn unmap(base: usize) {
    // SAFETY: as the caller promises.
    unsafe { VirtualFree(base, 0, RELEASE) };
}

/// Gives back what the stack at `base` committed as it grew; false when it
/// is then of no use.
///
/// # Safety
///
/// As [`unmap`].
pub unsafe fn shrink(base: usize) -> bool {
    let low = base + STACK_FLOOR;
    // SAFETY: as the caller promises.
    unsafe { VirtualFree(low, base + FRESH_LIMIT - low, DECOMMIT) != 0 && guard(base) }
}

/// The lowest committed byte of the running stack, as the kernel keeps it.
pub fn limit() -> usize {
    let limit: usize;
    // SAFETY: reads the thread's block.
    unsafe {
        std::arch::asm!("mov {}, gs:[0x10]", out(reg) limit, options(nostack, preserves_flags, readonly));
    }
    limit
}
