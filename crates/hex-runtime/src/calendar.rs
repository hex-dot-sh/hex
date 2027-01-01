//! The parts of `Time`, `Duration` and `Date` that need no clock and no
//! zone database, the same in native programs and in the browser: the text
//! of times and durations (D48), and what the zones of `Date` have in
//! common (D92, D170).

use hex_ffi::variant;

use crate::object::Header;
use crate::string::hex_string_new;

const MS_PER_DAY: i64 = 86_400_000;

fn text(s: &str) -> *mut Header {
    // SAFETY: `s` is valid UTF-8 of that length.
    unsafe { hex_string_new(s.as_ptr(), s.len() as u64) }
}

/// The wall time `ns` as RFC 3339 in UTC, with milliseconds:
/// `2026-11-05T10:15:02.123Z` (D48).
#[no_mangle]
pub extern "C" fn hex_time_text(ns: i64) -> *mut Header {
    text(&rfc3339(ns))
}

/// The text of a duration of `ns` nanoseconds, as Go writes it: `350µs`,
/// `1.24ms`, `2.5s`, `1m30s`, `0s` (D48).
#[no_mangle]
pub extern "C" fn hex_duration_text(ns: i64) -> *mut Header {
    text(&duration(ns))
}

pub fn rfc3339(ns: i64) -> String {
    let seconds = ns.div_euclid(1_000_000_000);
    let millis = ns.rem_euclid(1_000_000_000) / 1_000_000;
    let (days, of_day) = (seconds.div_euclid(86_400), seconds.rem_euclid(86_400));
    let (year, month, day) = civil(days);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{millis:03}Z",
        of_day / 3600,
        of_day / 60 % 60,
        of_day % 60
    )
}

/// The wall time `ns` as HTTP writes dates (RFC 9110 §5.6.7):
/// `Thu, 05 Nov 2026 09:08:00 GMT`.
pub fn http_date(ns: i64) -> String {
    const DAYS: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let seconds = ns.div_euclid(1_000_000_000);
    let (days, of_day) = (seconds.div_euclid(86_400), seconds.rem_euclid(86_400));
    let (year, month, day) = civil(days);
    format!(
        "{}, {day:02} {} {year:04} {:02}:{:02}:{:02} GMT",
        DAYS[days.rem_euclid(7) as usize],
        MONTHS[(month - 1) as usize],
        of_day / 3600,
        of_day / 60 % 60,
        of_day % 60
    )
}

/// The date `days` after 1970-01-01, in the proleptic Gregorian calendar
/// (Howard Hinnant's `civil_from_days`).
fn civil(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// Go's `time.Duration.String`.
pub fn duration(ns: i64) -> String {
    let mut buf = [0u8; 32];
    let mut w = buf.len();
    let mut u = ns.unsigned_abs();
    if u < 1_000_000_000 {
        // Less than a second: in nanoseconds, microseconds or milliseconds.
        if u == 0 {
            return "0s".to_string();
        }
        w -= 1;
        buf[w] = b's';
        w -= 1;
        let prec = if u < 1_000 {
            buf[w] = b'n';
            0
        } else if u < 1_000_000 {
            // `µ`, U+00B5, is two bytes.
            w -= 1;
            buf[w..w + 2].copy_from_slice("µ".as_bytes());
            3
        } else {
            buf[w] = b'm';
            6
        };
        (w, u) = frac(&mut buf[..w], u, prec);
        w = int(&mut buf[..w], u);
    } else {
        w -= 1;
        buf[w] = b's';
        (w, u) = frac(&mut buf[..w], u, 9);
        w = int(&mut buf[..w], u % 60);
        u /= 60;
        if u > 0 {
            w -= 1;
            buf[w] = b'm';
            w = int(&mut buf[..w], u % 60);
            u /= 60;
            if u > 0 {
                w -= 1;
                buf[w] = b'h';
                w = int(&mut buf[..w], u);
            }
        }
    }
    if ns < 0 {
        w -= 1;
        buf[w] = b'-';
    }
    String::from_utf8_lossy(&buf[w..]).into_owned()
}

/// Writes the `prec` lowest digits of `v` as a fraction at the end of
/// `buf`, without trailing zeros, and the `.` before them if any is left;
/// gives where it starts and `v` without those digits.
fn frac(buf: &mut [u8], mut v: u64, prec: usize) -> (usize, u64) {
    let mut w = buf.len();
    let mut print = false;
    for _ in 0..prec {
        let digit = v % 10;
        print = print || digit != 0;
        if print {
            w -= 1;
            buf[w] = digit as u8 + b'0';
        }
        v /= 10;
    }
    if print {
        w -= 1;
        buf[w] = b'.';
    }
    (w, v)
}

/// Writes `v` in decimal at the end of `buf`; gives where it starts.
fn int(buf: &mut [u8], mut v: u64) -> usize {
    let mut w = buf.len();
    if v == 0 {
        w -= 1;
        buf[w] = b'0';
    }
    while v > 0 {
        w -= 1;
        buf[w] = (v % 10) as u8 + b'0';
        v /= 10;
    }
    w
}

/// The UTC time of the local time `local` (both in milliseconds), as
/// ECMAScript's `UTC(t)`: of two UTC times with that local time, the
/// earlier; of none, because the clocks skipped it, the time with the
/// offset from before the skip, which is later than the clocks show.
/// `offset_at` gives the zone's offset from UTC at a UTC time.
pub fn local_to_utc(offset_at: impl Fn(i64) -> i64, local: i64) -> i64 {
    let before = offset_at(local - MS_PER_DAY);
    let after = offset_at(local + MS_PER_DAY);
    let mut found: Option<i64> = None;
    for offset in [before, after] {
        let utc = local - offset;
        if offset_at(utc) == offset {
            found = Some(found.map_or(utc, |f| f.min(utc)));
        }
    }
    found.unwrap_or(local - before)
}

/// Why `Date.zone` refused a name (`Date.zoneError`).
#[variant]
#[derive(Clone, Debug, PartialEq)]
pub enum Problem {
    /// No zone has this name, in the database that was read.
    UnknownZone(String),
    /// The machine has no zone database, and the binary no copy of one.
    NoDatabase(String),
}

/// Whether `name` may name a zone of the database: parts of letters,
/// digits, `_`, `+` and `-`, each starting with a letter, and none of the
/// database's files that are no zone. So no name reaches outside the
/// database's directory.
pub fn is_zone_name(name: &str) -> bool {
    let first = name.split('/').next().unwrap_or("");
    let not_zones = ["factory", "posixrules", "localtime", "posix", "right"];
    if not_zones.iter().any(|n| first.eq_ignore_ascii_case(n)) {
        return false;
    }
    name.split('/').all(|part| {
        part.starts_with(|c: char| c.is_ascii_alphabetic())
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '+' | '-'))
    })
}

/// The zones that need no database: `UTC` and `GMT`, and an offset as
/// `Intl` writes one, `±HH:MM`, `±HHMM` or `±HH`, up to 23:59: its name and
/// its offset from UTC in seconds.
pub fn fixed_offset(name: &str) -> Option<(String, i32)> {
    let utc = ["UTC", "Etc/UTC", "GMT", "Etc/GMT"];
    if utc.iter().any(|n| name.eq_ignore_ascii_case(n)) {
        return Some(("UTC".to_string(), 0));
    }
    let bytes = name.as_bytes();
    let sign = match bytes.first() {
        Some(b'+') => 1,
        Some(b'-') => -1,
        _ => return None,
    };
    let digits = |at: usize| -> Option<i32> {
        let pair = bytes.get(at..at + 2)?;
        pair.iter()
            .all(u8::is_ascii_digit)
            .then(|| i32::from(pair[0] - b'0') * 10 + i32::from(pair[1] - b'0'))
    };
    let hours = digits(1)?;
    let minutes = match bytes.len() {
        3 => 0,
        5 => digits(3)?,
        6 if bytes[3] == b':' => digits(4)?,
        _ => return None,
    };
    if hours > 23 || minutes > 59 {
        return None;
    }
    let seconds = sign * (hours * 3600 + minutes * 60);
    let shown = if seconds < 0 { '-' } else { '+' };
    Some((format!("{shown}{hours:02}:{minutes:02}"), seconds))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations_read_as_in_go() {
        let cases = [
            (0, "0s"),
            (1, "1ns"),
            (999, "999ns"),
            (1_000, "1µs"),
            (350_000, "350µs"),
            (1_500, "1.5µs"),
            (1_240_000, "1.24ms"),
            (1_234_567, "1.234567ms"),
            (2_500_000_000, "2.5s"),
            (90_000_000_000, "1m30s"),
            (3_723_500_000_000, "1h2m3.5s"),
            (-1_500_000, "-1.5ms"),
            (i64::MIN, "-2562047h47m16.854775808s"),
            (i64::MAX, "2562047h47m16.854775807s"),
        ];
        for (ns, text) in cases {
            assert_eq!(duration(ns), text, "{ns}");
        }
    }

    #[test]
    fn times_read_as_rfc_3339_in_utc() {
        assert_eq!(rfc3339(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(
            rfc3339(1_761_732_902_123_456_789),
            "2025-10-29T10:15:02.123Z"
        );
        assert_eq!(rfc3339(951_782_400_000_000_000), "2000-02-29T00:00:00.000Z");
        assert_eq!(rfc3339(-1), "1969-12-31T23:59:59.999Z");
        assert_eq!(
            http_date(784_111_777_000_000_000),
            "Sun, 06 Nov 1994 08:49:37 GMT"
        );
        assert_eq!(http_date(0), "Thu, 01 Jan 1970 00:00:00 GMT");
    }
}
