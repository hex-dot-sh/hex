//! Console output in the browser: the page gives the program one function
//! to write with, `hex.write`. A line reaches it whole, so nothing is
//! buffered here.

use crate::object::Header;
use crate::string;

#[link(wasm_import_module = "hex")]
extern "C" {
    /// Writes the `len` bytes of UTF-8 at `text` to the console: as
    /// `console.log` when `stream` is 1, `console.error` when it is 2.
    #[link_name = "write"]
    fn host_write(stream: u32, text: *const u8, len: usize);
}

/// Writes `bytes` to standard output.
pub fn write_stdout(bytes: &[u8]) {
    // SAFETY: the page only reads the bytes, during the call.
    unsafe { host_write(1, bytes.as_ptr(), bytes.len()) }
}

/// Nothing is buffered.
pub fn flush_stdout() {}

/// Writes `bytes` to standard error.
pub fn write_stderr(bytes: &[u8]) {
    // SAFETY: as in `write_stdout`.
    unsafe { host_write(2, bytes.as_ptr(), bytes.len()) }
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
