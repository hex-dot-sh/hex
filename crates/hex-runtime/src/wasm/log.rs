//! `Log` in the browser, which writes to the console. There is no
//! `Log.collect`: tests run in native programs.

use hex_ffi::export;

/// No `Log.collect` runs.
#[no_mangle]
pub extern "C" fn hex_log_collecting() -> bool {
    false
}

/// Keeps nothing, as outside a `Log.collect`.
#[export]
pub fn log_keep(_level: &str, _msg: &str, _keys: Vec<String>, _values: Vec<String>) -> i64 {
    0
}
