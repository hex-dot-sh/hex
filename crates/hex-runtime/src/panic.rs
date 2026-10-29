//! Panics (§11, D7). In M1 a panic ends the program: standard output is
//! flushed, the message goes to standard error, and the exit status is 101.
//! The built-in panics use fixed messages, such as `integer overflow` or
//! `index 5 out of bounds for array of length 3`.

use crate::io::write_stderr;
use crate::object::Header;
use crate::string;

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
    match location {
        Some((file, line, col)) => format!("panic: {message}\n  at {file}:{line}:{col}\n"),
        None => format!("panic: {message}\n"),
    }
}

/// Ends the program with a panic.
pub fn panic_message(message: &str, location: Option<Location>) -> ! {
    write_stderr(panic_text(message, location).as_bytes());
    std::process::exit(PANIC_STATUS)
}

/// A panic with a message from the compiler, such as `division by zero`,
/// at `file:line:col`.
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
) -> ! {
    let message = text(message, message_len);
    let file = text(file, file_len);
    panic_message(message, Some((file, line, col)))
}

/// `panic(message)` in Hex code (D21.6), with a string object.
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
) -> ! {
    let message = String::from_utf8_lossy(string::bytes(message)).into_owned();
    let file = text(file, file_len);
    panic_message(&message, Some((file, line, col)))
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
