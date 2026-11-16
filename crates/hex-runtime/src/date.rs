//! The local time zone of `Date` (stdlib §4, D92, D129, T153): from `TZ`,
//! or the system's `/etc/localtime`, read once with `tz-rs`. The calendar
//! itself is Hex, in `std/date.hex`; this gives it the offset of local
//! time from UTC.

use std::sync::OnceLock;

use tz::TimeZone;

const MS_PER_DAY: i64 = 86_400_000;

fn zone() -> &'static TimeZone {
    static ZONE: OnceLock<TimeZone> = OnceLock::new();
    ZONE.get_or_init(|| zone_of(std::env::var("TZ").ok().as_deref()))
}

/// The time zone `TZ` names, as glibc and Node read it: a zone such as
/// `Asia/Jakarta` (or `:Asia/Jakarta`), or a POSIX rule such as
/// `EST5EDT,M3.2.0,M11.1.0`; without `TZ`, the system's. An empty or
/// unknown `TZ` is UTC. (`tz-rs`'s own `local` reads only the system's.)
fn zone_of(tz: Option<&str>) -> TimeZone {
    match tz {
        None => TimeZone::local().unwrap_or_else(|_| TimeZone::utc()),
        Some("") => TimeZone::utc(),
        Some(name) => TimeZone::from_posix_tz(name).unwrap_or_else(|_| TimeZone::utc()),
    }
}

/// The offset of local time from UTC at the UTC time `ms`, in
/// milliseconds, east positive.
fn offset_in(zone: &TimeZone, ms: i64) -> i64 {
    let seconds = ms.div_euclid(1000);
    zone.find_local_time_type(seconds)
        .map_or(0, |t| i64::from(t.ut_offset()) * 1000)
}

/// The UTC time of the local time `local` (both in milliseconds), as
/// ECMAScript's `UTC(t)`: of two UTC times with that local time, the
/// earlier; of none, because the clocks skipped it, the time with the
/// offset from before the skip, which is later than the clocks show.
fn local_to_utc_in(zone: &TimeZone, local: i64) -> i64 {
    let before = offset_in(zone, local - MS_PER_DAY);
    let after = offset_in(zone, local + MS_PER_DAY);
    let mut found: Option<i64> = None;
    for offset in [before, after] {
        let utc = local - offset;
        if offset_in(zone, utc) == offset {
            found = Some(found.map_or(utc, |f| f.min(utc)));
        }
    }
    found.unwrap_or(local - before)
}

/// `Date.utcOffset(ms)`.
#[no_mangle]
pub extern "C" fn hex_date_offset(ms: i64) -> i64 {
    offset_in(zone(), ms)
}

/// `Date.localToUtc(local)`.
#[no_mangle]
pub extern "C" fn hex_date_local_to_utc(local: i64) -> i64 {
    local_to_utc_in(zone(), local)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn new_york() -> TimeZone {
        TimeZone::from_posix_tz("EST5EDT,M3.2.0,M11.1.0").unwrap()
    }

    /// Milliseconds of a UTC date and time.
    fn utc(days_since_epoch: i64, hours: i64, minutes: i64) -> i64 {
        days_since_epoch * MS_PER_DAY + hours * 3_600_000 + minutes * 60_000
    }

    #[test]
    fn offsets_follow_daylight_saving() {
        let zone = new_york();
        // 2024-01-15 and 2024-07-15.
        assert_eq!(offset_in(&zone, utc(19737, 12, 0)), -5 * 3_600_000);
        assert_eq!(offset_in(&zone, utc(19919, 12, 0)), -4 * 3_600_000);
    }

    #[test]
    fn skipped_and_repeated_local_times_resolve_as_in_javascript() {
        let zone = new_york();
        // 2024-03-10 02:30 local does not exist: it is 07:30 UTC (03:30
        // EDT), with the offset from before the skip.
        let skipped = utc(19792, 2, 30);
        assert_eq!(local_to_utc_in(&zone, skipped), utc(19792, 7, 30));
        // 2024-11-03 01:30 local happens twice: the earlier, EDT, is 05:30
        // UTC.
        let repeated = utc(20030, 1, 30);
        assert_eq!(local_to_utc_in(&zone, repeated), utc(20030, 5, 30));
        // An ordinary time.
        assert_eq!(local_to_utc_in(&zone, utc(19737, 9, 0)), utc(19737, 14, 0));
    }

    #[test]
    fn tz_names_a_zone_a_rule_or_utc() {
        let july = utc(19919, 12, 0);
        assert_eq!(
            offset_in(&zone_of(Some("Asia/Jakarta")), july),
            7 * 3_600_000
        );
        assert_eq!(
            offset_in(&zone_of(Some(":Asia/Jakarta")), july),
            7 * 3_600_000
        );
        assert_eq!(
            offset_in(&zone_of(Some("EST5EDT,M3.2.0,M11.1.0")), july),
            -4 * 3_600_000
        );
        assert_eq!(offset_in(&zone_of(Some("")), july), 0);
        assert_eq!(offset_in(&zone_of(Some("Nowhere/Never")), july), 0);
    }

    #[test]
    fn utc_is_the_fallback() {
        let zone = TimeZone::utc();
        assert_eq!(offset_in(&zone, 0), 0);
        assert_eq!(local_to_utc_in(&zone, 12345), 12345);
    }
}
