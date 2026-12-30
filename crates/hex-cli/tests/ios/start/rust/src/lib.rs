//! A crate that starts the program on iOS (D462), as SDL does for a game.

use hex_ffi::{export, start, Program};
use std::ffi::{c_char, c_int};
use std::sync::atomic::{AtomicI64, Ordering};

static STARTS: AtomicI64 = AtomicI64::new(0);

#[start]
fn begin(argc: c_int, argv: *mut *mut c_char, program: Program) -> c_int {
    STARTS.fetch_add(1, Ordering::SeqCst);
    // SAFETY: once, on the main thread, with the arguments of the app.
    unsafe { program(argc, argv) }
}

/// How often this crate started the program, less what it should have.
#[export]
pub fn starts_too_many() -> i64 {
    STARTS.load(Ordering::SeqCst) - i64::from(cfg!(target_os = "ios"))
}
