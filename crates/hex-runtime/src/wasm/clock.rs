//! The clocks of `Time` in the browser, which come from the page. There is
//! no `Time.withFixed`: tests run in native programs.

use crate::host;

/// Nanoseconds since 1970-01-01 UTC.
#[no_mangle]
pub extern "C" fn hex_time_wall() -> i64 {
    host::wall()
}

/// Nanoseconds on a clock that never goes back.
#[no_mangle]
pub extern "C" fn hex_time_mono() -> i64 {
    host::since_start()
}
