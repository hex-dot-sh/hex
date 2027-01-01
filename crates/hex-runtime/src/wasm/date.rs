//! The time zones of `Date` in the browser, which has the rules of all of
//! them (`Intl`) and knows the zone of the page's visitor.

use hex_ffi::{export, opaque};

use crate::calendar::{fixed_offset, is_zone_name, local_to_utc, Problem};
use crate::host;

/// `Date.utcOffset(ms)`.
#[no_mangle]
pub extern "C" fn hex_date_offset(ms: i64) -> i64 {
    host::offset_here(ms)
}

/// `Date.localToUtc(local)`.
#[no_mangle]
pub extern "C" fn hex_date_local_to_utc(local: i64) -> i64 {
    local_to_utc(host::offset_here, local)
}

/// A named zone (`Date.zone`): its name, as the browser writes it, and its
/// offset in seconds when that is always the same.
#[opaque]
pub struct Zone {
    name: String,
    fixed: Option<i32>,
}

/// `Date.zone(name)`.
#[export]
pub fn zone_load(name: &str) -> Result<Zone, Problem> {
    if let Some((name, seconds)) = fixed_offset(name) {
        return Ok(Zone {
            name,
            fixed: Some(seconds),
        });
    }
    let found = is_zone_name(name).then(|| host::zone(name)).flatten();
    match found {
        // A browser may give another name of the same zone; the program
        // keeps the one it asked for, as in a native program.
        Some(found) => Ok(Zone {
            name: match found.eq_ignore_ascii_case(name) {
                true => found,
                false => name.to_string(),
            },
            fixed: None,
        }),
        None => Err(Problem::UnknownZone(name.to_string())),
    }
}

/// The name of `zone`.
#[export]
pub fn zone_name(zone: &Zone) -> String {
    zone.name.clone()
}

/// The offset of `zone` from UTC at the UTC time `ms`, in milliseconds,
/// east positive.
#[export]
pub fn zone_offset(zone: &Zone, ms: i64) -> i64 {
    match zone.fixed {
        Some(seconds) => i64::from(seconds) * 1000,
        None => host::offset_in(&zone.name, ms),
    }
}
