//! Panics (§11, D7, D22). A panic stops only its task: the compiled code
//! calls one of the functions here, which records the message in the
//! task's header, then unwinds (see [`crate::unwind`]), releasing what each
//! frame holds. A panic in `main` then ends the program: standard output
//! is flushed, the message goes to standard error, and the exit status is
//! 101. The built-in panics use fixed messages, such as `integer overflow`
//! or `index 5 out of bounds for array of length 3`.

use std::cell::Cell;

use crate::io::write_stderr;
use crate::object::{Header, STATIC_RC};
use crate::string;

thread_local! {
    /// Set when a Rust panic was caught at the native boundary and recorded
    /// on this task. The compiled code asks [`hex_native_failed`] and unwinds.
    static NATIVE_FAILED: Cell<bool> = const { Cell::new(false) };
}

/// The exit status of a program that panicked.
pub const PANIC_STATUS: i32 = 101;

/// Where a panic happened: file, line and column.
pub type Location<'a> = (&'a str, u32, u32);

/// The text of a panic (D7):
///
/// ```text
/// panic: no value
///   at main.hex:4:5
/// ```
pub fn panic_text(message: &str, location: Option<Location>) -> String {
    // Put together without `format!`, whose code every program in the
    // browser would carry for this alone.
    let mut text = String::from("panic: ");
    text.push_str(message);
    if let Some((file, line, col)) = location {
        text.push_str("\n  at ");
        text.push_str(file);
        for number in [line, col] {
            text.push(':');
            text.push_str(&number.to_string());
        }
    }
    text.push('\n');
    text
}

/// A panic a task is unwinding for: its message, for `Task.isolate`
/// (T69), and its full text with the location, for standard error.
#[derive(Clone, Debug, PartialEq)]
pub struct Failure {
    pub message: String,
    pub text: String,
}

/// Ends the program with a panic.
pub fn panic_message(message: &str, location: Option<Location>) -> ! {
    write_stderr(panic_text(message, location).as_bytes());
    // In the browser there is no status: the program stops where it is.
    #[cfg(target_family = "wasm")]
    std::process::abort();
    #[cfg(not(target_family = "wasm"))]
    std::process::exit(PANIC_STATUS)
}

/// Records a panic of the running task, which the compiled code then
/// unwinds. Outside Hex code, or while the task is already unwinding (D22:
/// a panic during unwinding), it ends the program at once.
#[cfg(not(target_family = "wasm"))]
pub fn record(message: &str, location: Option<Location>) {
    let text = panic_text(message, location);
    let Some(header) = crate::unwind::current_header() else {
        write_stderr(text.as_bytes());
        std::process::exit(PANIC_STATUS)
    };
    // SAFETY: the running task's header, which only this task uses.
    unsafe {
        if (*header).entry == 0 {
            write_stderr(text.as_bytes());
            std::process::exit(PANIC_STATUS)
        }
        if !(*header).failure.is_null() {
            let first = &(*(*header).failure).text;
            let again = text.strip_prefix("panic: ").unwrap_or(&text);
            write_stderr(format!("{first}panic while unwinding: {again}").as_bytes());
            std::process::exit(PANIC_STATUS)
        }
        let message = message.to_string();
        (*header).failure = Box::into_raw(Box::new(Failure { message, text }));
    }
}

/// Ends the program: in the browser a panic does not unwind.
#[cfg(target_family = "wasm")]
pub fn record(message: &str, location: Option<Location>) -> ! {
    panic_message(message, location)
}

/// A panic with a message from the compiler, such as `division by zero`,
/// at `file:line:col`; the compiled code unwinds after it.
///
/// # Safety
///
/// `message` and `file` must point to `message_len` and `file_len` bytes of
/// UTF-8.
#[no_mangle]
pub unsafe extern "C" fn hex_panic(
    message: *const u8,
    message_len: u64,
    file: *const u8,
    file_len: u64,
    line: u32,
    col: u32,
) {
    let message = text(message, message_len);
    let file = text(file, file_len);
    record(message, Some((file, line, col)))
}

/// `panic(message)` in Hex code (D21.6), with a string object; the
/// compiled code unwinds after it.
///
/// # Safety
///
/// `message` must be a live string, and `file` must point to `file_len`
/// bytes of UTF-8.
#[no_mangle]
pub unsafe extern "C" fn hex_panic_string(
    message: *const Header,
    file: *const u8,
    file_len: u64,
    line: u32,
    col: u32,
) {
    // A string is UTF-8, so nothing in it is to be replaced.
    let message = std::str::from_utf8_unchecked(string::bytes(&message));
    let file = text(file, file_len);
    record(message, Some((file, line, col)))
}

/// Records a panic caught at the Rust boundary (T110). The compiled code
/// then unwinds, so `Task.isolate` can catch it.
///
/// # Safety
///
/// `message` must point to `len` bytes of UTF-8.
#[no_mangle]
pub unsafe extern "C" fn hex_native_panic(message: *const u8, len: u64) {
    NATIVE_FAILED.with(|failed| failed.set(true));
    let message = text(message, len);
    record(message, None);
}

/// Has the compiled code that called an export unwind, with the failure
/// that is in the task's header already ([`crate::callback`]).
#[cfg(not(target_family = "wasm"))]
pub(crate) fn native_failed() {
    NATIVE_FAILED.with(|failed| failed.set(true));
}

/// Whether [`hex_native_panic`] just recorded a panic on this thread.
/// Clears the flag; the task's failure stays for the unwind.
#[no_mangle]
pub extern "C" fn hex_native_failed() -> bool {
    NATIVE_FAILED.with(|failed| failed.replace(false))
}

/// An immortal object a native call returns when it panicked, so releasing
/// the dummy does nothing.
#[no_mangle]
pub extern "C" fn hex_native_placeholder() -> *mut Header {
    static PLACEHOLDER: Header = Header {
        rc: STATIC_RC,
        size: 0,
        drop: None,
    };
    std::ptr::from_ref(&PLACEHOLDER).cast_mut()
}

unsafe fn text<'a>(bytes: *const u8, len: u64) -> &'a str {
    let bytes = std::slice::from_raw_parts(bytes, len as usize);
    std::str::from_utf8(bytes).unwrap_or("<invalid UTF-8>")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panic_text_has_the_location() {
        assert_eq!(
            panic_text("no value", Some(("main.hex", 4, 5))),
            "panic: no value\n  at main.hex:4:5\n"
        );
        assert_eq!(panic_text("out of memory", None), "panic: out of memory\n");
    }
}
