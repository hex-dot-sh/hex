//! `Json.parse` in the browser: the stdlib's parser (`lib/core/json.hex`)
//! reads every text. It is in the program already, for its errors, and
//! what it gives is what the runtime's parser elsewhere must give.

use crate::object::{no_fields, Header};

/// Reads nothing: gives `Null`, and [`hex_json_parsed`] is `false`.
#[no_mangle]
pub extern "C" fn hex_json_parse(_text: *const Header, _node: u64, _member: u64) -> *mut Header {
    no_fields(0) as usize as *mut Header
}

/// Whether [`hex_json_parse`] read its text: never.
#[no_mangle]
pub extern "C" fn hex_json_parsed() -> bool {
    false
}
