//! A Hex function that Rust keeps, and calls when something happens.

use std::marker::PhantomData;
use std::ptr;

use crate::value::{one_field, release, HexValue};
use crate::Header;

extern "C" {
    fn hex_callback_keep(closure: *mut Header) -> *mut Header;
    fn hex_callback_call(
        closure: *mut Header,
        call: u64,
        argument: *mut Header,
        failure: *mut *mut u8,
    ) -> u32;
    fn hex_callback_raise(failure: *mut u8);
    fn hex_callback_forget(failure: *mut u8);
}

/// A Hex function `T => unit`, as a parameter of an `#[export]` function.
/// Rust owns it: it may be stored, and dropping it releases the function
/// with what it captured.
///
/// ```ignore
/// #[export]
/// pub fn on_event(listener: Callback<String>) {
///     LISTENER.set(Some(listener));
/// }
/// ```
pub struct Callback<T> {
    closure: *mut Header,
    /// The compiler's function that calls such a closure with the argument
    /// in an object.
    call: u64,
    argument: PhantomData<fn(T)>,
}

// SAFETY: the runtime made the closure one that tasks on several threads
// share, whose count is atomic, and nothing changes it.
unsafe impl<T> Send for Callback<T> {}
unsafe impl<T> Sync for Callback<T> {}

impl<T: HexValue> Callback<T> {
    /// Calls the function, and returns when it does.
    ///
    /// In the browser it may be called at any time. In other programs only
    /// while a Hex task is inside an export of the crate, on the task's own
    /// thread, and not in an `#[export(blocking)]` function: elsewhere this
    /// panics. A panic of the function passes through here, and becomes the
    /// panic of the task when it leaves the export.
    pub fn call(&self, value: T) {
        let mut failure = ptr::null_mut();
        // SAFETY: a closure that this holds, with the function that the
        // compiler wrote for it, and an object that the call takes over.
        let end =
            unsafe { hex_callback_call(self.closure, self.call, one_field(value), &mut failure) };
        match end {
            0 => {}
            1 => std::panic::resume_unwind(Box::new(Unwound(failure))),
            _ => panic!(
                "a `Callback` was called where no Hex task runs; call it on the thread of an \
                 `#[export]` function, before that function returns"
            ),
        }
    }
}

impl<T> Callback<T> {
    /// Keeps the function that Hex gives.
    ///
    /// # Safety
    ///
    /// `closure` is a live Hex function of a `T`, and `call` what the
    /// compiler passes with it.
    #[doc(hidden)]
    pub unsafe fn from_abi(closure: *mut Header, call: u64) -> Self {
        Callback {
            closure: hex_callback_keep(closure),
            call,
            argument: PhantomData,
        }
    }
}

impl<T> Drop for Callback<T> {
    fn drop(&mut self) {
        // SAFETY: the reference that `from_abi` took.
        unsafe { release(self.closure) };
    }
}

impl<T> std::fmt::Debug for Callback<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("Callback")
    }
}

/// The unwinding of a Hex function, on its way through a crate's code as a
/// Rust panic: the runtime's record of it.
pub(crate) struct Unwound(*mut u8);

// SAFETY: a panic stays on its thread; `Box<dyn Any + Send>` asks for this.
unsafe impl Send for Unwound {}

impl Unwound {
    /// Hands it back to the runtime, whose task then goes on unwinding.
    pub(crate) fn raise(self) {
        // SAFETY: as the runtime gave it, and only once.
        unsafe { hex_callback_raise(self.0) };
        std::mem::forget(self);
    }
}

impl Drop for Unwound {
    fn drop(&mut self) {
        // SAFETY: as the runtime gave it; `raise` did not take it.
        unsafe { hex_callback_forget(self.0) };
    }
}
