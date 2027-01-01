//! Hex functions that Rust keeps and calls, in the browser: at any time, as
//! there is one thread, and a panic ends the program where it happens.

use crate::object::{hex_inc, Header};

/// A reference to `closure` that Rust may keep.
///
/// # Safety
///
/// `closure` must be a live closure.
#[no_mangle]
pub unsafe extern "C" fn hex_callback_keep(closure: *mut Header) -> *mut Header {
    hex_inc(closure);
    closure
}

/// Calls `closure` through `call`, a function of the compiler, with the
/// argument in the object `argument`, which this takes over. Gives 0: it
/// returned.
///
/// # Safety
///
/// `closure` must come from [`hex_callback_keep`], and `call` with it.
#[no_mangle]
pub unsafe extern "C" fn hex_callback_call(
    closure: *mut Header,
    call: u64,
    argument: *mut Header,
    _failure: *mut *mut u8,
) -> u32 {
    let call = std::mem::transmute::<usize, extern "C" fn(*mut Header, *mut Header)>(call as usize);
    // The call takes over a reference to the closure.
    hex_inc(closure);
    call(closure, argument);
    0
}

/// Never needed: nothing unwinds.
#[no_mangle]
pub extern "C" fn hex_callback_raise(_failure: *mut u8) {
    std::process::abort()
}

/// Never needed: nothing unwinds.
#[no_mangle]
pub extern "C" fn hex_callback_forget(_failure: *mut u8) {}
