//! Console output in the browser: the page writes it. A line reaches it
//! whole, so nothing is buffered here.

use crate::object::Header;
use crate::string;

/// Writes `bytes` to standard output.
pub fn write_stdout(bytes: &[u8]) {
    crate::host::print(1, bytes);
}

/// Nothing is buffered.
pub fn flush_stdout() {}

/// Writes `bytes` to standard error.
pub fn write_stderr(bytes: &[u8]) {
    crate::host::print(2, bytes);
}

/// The text of `value` and a line break.
unsafe fn line(value: *const Header) -> Vec<u8> {
    let bytes = string::bytes(&value);
    let mut line = Vec::with_capacity(bytes.len() + 1);
    line.extend_from_slice(bytes);
    line.push(b'\n');
    line
}

/// `Console.log` for a string: the text and a line break (D12).
///
/// # Safety
///
/// `text` must be a live string.
#[no_mangle]
pub unsafe extern "C" fn hex_console_log_string(text: *const Header) {
    write_stdout(&line(text));
}

/// `Console.error` for a string, to standard error.
///
/// # Safety
///
/// `text` must be a live string.
#[no_mangle]
pub unsafe extern "C" fn hex_console_error_string(text: *const Header) {
    write_stderr(&line(text));
}
