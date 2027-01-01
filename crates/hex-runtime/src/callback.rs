//! Hex functions that Rust keeps and calls: `hex_ffi::Callback` (reference
//! §13, WA9).
//!
//! A crate may call one only on a task that is inside an export of it: Hex
//! code needs a task's stack. The Rust frames under the call may hold what
//! belongs to their thread, such as a lock, so the task stays on its worker
//! until the call returns ([`crate::task::Pinned`]): when it waits, the
//! thread waits, and another worker takes over the other tasks.
//!
//! A panic of the function unwinds to [`hex_callback_call`]. The bridge
//! carries it through the crate's frames as a Rust panic, and hands it back
//! to the task in [`hex_callback_raise`] where the export ends.

use crate::object::{hex_dec, hex_inc, Header};
use crate::panic::Failure;
use crate::unwind::{current_header, enter, take_failure, Entry};

/// A reference to `closure` that Rust may keep for as long as it wants, and
/// release on any thread.
///
/// # Safety
///
/// `closure` must be a live closure.
#[no_mangle]
pub unsafe extern "C" fn hex_callback_keep(closure: *mut Header) -> *mut Header {
    let kept = crate::arena::out_of_arenas(closure);
    crate::object::hex_share(kept);
    kept
}

/// Calls `closure` through `call`, a function of the compiler, with the
/// argument in the object `argument`, which this takes over. Gives 0 when
/// it returned, and 1 when it unwound: `failure` then gets its panic, or
/// null when its task was cancelled. 2 when no task runs here, so that
/// nothing was called.
///
/// # Safety
///
/// `closure` must come from [`hex_callback_keep`], and `call` with it.
#[no_mangle]
pub unsafe extern "C" fn hex_callback_call(
    closure: *mut Header,
    call: u64,
    argument: *mut Header,
    failure: *mut *mut Failure,
) -> u32 {
    if current_header().is_none() {
        hex_dec(argument);
        return 2;
    }
    // SAFETY: the compiler gives the address of a function of `Entry`'s
    // convention.
    let call: Entry = std::mem::transmute::<u64, Entry>(call);
    let _pinned = crate::task::Pinned::new();
    // The call takes over a reference to the closure.
    hex_inc(closure);
    if enter(call, closure as usize, argument as usize).is_some() {
        return 0;
    }
    failure.write(take_failure().map_or(std::ptr::null_mut(), |f| Box::into_raw(Box::new(f))));
    1
}

/// Goes on with the unwinding that [`hex_callback_call`] gave as `failure`:
/// the compiled code that called the export asks for it, as after
/// [`crate::panic::hex_native_panic`].
///
/// # Safety
///
/// `failure` must come from [`hex_callback_call`] on this task, once.
#[no_mangle]
pub unsafe extern "C" fn hex_callback_raise(failure: *mut Failure) {
    crate::panic::native_failed();
    if let Some(header) = current_header() {
        (*header).failure = failure;
    }
}

/// Forgets the `failure` that [`hex_callback_call`] gave: the crate caught
/// it.
///
/// # Safety
///
/// `failure` must come from [`hex_callback_call`], once.
#[no_mangle]
pub unsafe extern "C" fn hex_callback_forget(failure: *mut Failure) {
    if !failure.is_null() {
        drop(Box::from_raw(failure));
    }
}
