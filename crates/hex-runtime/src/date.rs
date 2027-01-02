//! The time zones of `Date` (stdlib §4, D92, D129, T153, T165, D170).
//!
//! The local time zone comes from `TZ`, or the system's `/etc/localtime`,
//! read once with `tz-rs`. A named zone (`Date.zone("Asia/Jakarta")`) is
//! read from the system's zone database, `TZDIR` or `/usr/share/zoneinfo`,
//! as glibc reads it, and then from the copy in the binary, if the program
//! was built with `[build] tzdata = true` (D107). The calendar itself is
//! Hex, in `hex/Date.hex`; this gives it the offset of a zone from UTC.
//!
//! The copy is `jiff-tzdb`'s, the IANA database as TZif. Only
//! [`hex_tzdata_install`] names it, and only a program built with the key
//! calls that, as it starts: in every other program the linker leaves the
//! data out, so the binary does not grow.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock, RwLock};

use hex_ffi::{export, opaque, variant};
use tz::TimeZone;

use crate::value::abi;

const MS_PER_DAY: i64 = 86_400_000;

fn zone() -> &'static TimeZone {
    static ZONE: OnceLock<TimeZone> = OnceLock::new();
    static UTC: OnceLock<TimeZone> = OnceLock::new();
    if let Some(zone) = ZONE.get() {
        return zone;
    }
    let short = crate::system::short_of_descriptors();
    let found = zone_of(std::env::var("TZ").ok().as_deref());
    let utc = UTC.get_or_init(TimeZone::utc);
    // Not found for want of a descriptor: looked for again the next time.
    if found == *utc && (short || crate::system::short_of_descriptors()) {
        return utc;
    }
    ZONE.get_or_init(|| found)
}

/// The time zone `TZ` names, as glibc and Node read it: a zone such as
/// `Asia/Jakarta` (or `:Asia/Jakarta`), found as [`load`] finds one, or a
/// POSIX rule such as `EST5EDT,M3.2.0,M11.1.0`; without `TZ`, the
/// system's. An empty or unknown `TZ` is UTC. (`tz-rs`'s own `local`
/// reads only the system's.)
fn zone_of(tz: Option<&str>) -> TimeZone {
    match tz {
        #[cfg(windows)]
        None => (crate::windows::time_zone())
            .and_then(|rule| TimeZone::from_posix_tz(&rule).ok())
            .unwrap_or_else(TimeZone::utc),
        #[cfg(not(windows))]
        None => TimeZone::local().unwrap_or_else(|_| TimeZone::utc()),
        Some("") => TimeZone::utc(),
        Some(name) => {
            let bare = name.strip_prefix(':').unwrap_or(name);
            if let Ok(found) = load(bare) {
                return (*found.tz).clone();
            }
            TimeZone::from_posix_tz(name).unwrap_or_else(|_| TimeZone::utc())
        }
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
/// offset from before the skip, which is later than the clocks show. A
/// `local` that is no date, such as the smallest `int`, gives a time that is
/// none either, which `Date` refuses.
fn local_to_utc_in(zone: &TimeZone, local: i64) -> i64 {
    let before = offset_in(zone, local.saturating_sub(MS_PER_DAY));
    let after = offset_in(zone, local.saturating_add(MS_PER_DAY));
    let mut found: Option<i64> = None;
    for offset in [before, after] {
        let utc = local.saturating_sub(offset);
        if offset_in(zone, utc) == offset {
            found = Some(found.map_or(utc, |f| f.min(utc)));
        }
    }
    found.unwrap_or(local.saturating_sub(before))
}

/// `Date.utcOffset(ms)`.
#[abi]
pub fn hex_date_offset(ms: i64) -> i64 {
    offset_in(zone(), ms)
}

/// `Date.localToUtc(local)`.
#[abi]
pub fn hex_date_local_to_utc(local: i64) -> i64 {
    local_to_utc_in(zone(), local)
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

/// A named zone (`Date.zone`): its name, as the database writes it, and
/// its rules.
#[opaque]
pub struct Zone {
    name: String,
    tz: Arc<TimeZone>,
}

/// Finds a zone's TZif data in the copy in the binary: its name as the
/// copy writes it, and the data.
type Embedded = fn(&str) -> Option<(&'static str, &'static [u8])>;

static EMBEDDED: OnceLock<Embedded> = OnceLock::new();

/// Makes the copy of the zone database in the binary the place to look
/// when the system has none, or not the zone asked for. A program built
/// with `[build] tzdata = true` calls this as it starts (T165); naming
/// `jiff_tzdb` here, and only here, is what puts the data in the binary.
#[abi]
pub fn hex_tzdata_install() {
    let _ = EMBEDDED.set(jiff_tzdb::get);
}

/// The directories of the system's zone database: `TZDIR` alone when it
/// is set, as glibc reads it, else where Linux and macOS keep it.
fn system_dirs() -> Vec<PathBuf> {
    match std::env::var_os("TZDIR") {
        Some(dir) if !dir.is_empty() => vec![PathBuf::from(dir)],
        _ => ["/usr/share/zoneinfo", "/share/zoneinfo", "/etc/zoneinfo"]
            .iter()
            .map(PathBuf::from)
            .collect(),
    }
}

/// `Date.zone(name)`.
#[export]
pub fn zone_load(name: &str) -> Result<Zone, Problem> {
    load(name).map(|found| Zone {
        name: found.name.clone(),
        tz: found.tz.clone(),
    })
}

/// The name of `zone`, as the database writes it: `Asia/Jakarta` for
/// `asia/jakarta`, `+07:00` for `+0700`.
#[export]
pub fn zone_name(zone: &Zone) -> String {
    zone.name.clone()
}

/// The offset of `zone` from UTC at the UTC time `ms`, in milliseconds,
/// east positive.
#[export]
pub fn zone_offset(zone: &Zone, ms: i64) -> i64 {
    offset_in(&zone.tz, ms)
}

/// A zone found by [`load`]: kept for the process, as a zone's rules do
/// not change while it runs.
#[derive(Clone)]
struct Found {
    name: String,
    tz: Arc<TimeZone>,
}

/// The zones found so far, for [`load`].
static FOUND: OnceLock<RwLock<HashMap<String, Found>>> = OnceLock::new();

/// The zone `name` names, as `Intl` reads a `timeZone` (D170): an offset
/// such as `+07:00`, `+0700` or `+07`; `UTC` or `GMT`; or an IANA name,
/// in any case, from the system's database and then from the copy in the
/// binary. The zones found are kept, by their names in small letters: a
/// client may ask for one in very many ways.
fn load(name: &str) -> Result<Found, Problem> {
    if let Some(found) = fixed(name) {
        return Ok(found);
    }
    if !is_zone_name(name) {
        return Err(Problem::UnknownZone(name.to_string()));
    }
    let cache = FOUND.get_or_init(|| RwLock::new(HashMap::new()));
    let key = name.to_ascii_lowercase();
    if let Some(found) = cache.read().ok().and_then(|c| c.get(&key).cloned()) {
        return Ok(found);
    }
    let dirs = system_dirs();
    let found = find(name, &dirs, EMBEDDED.get().copied())?;
    if let Ok(mut cache) = cache.write() {
        cache.insert(key, found.clone());
    }
    Ok(found)
}

/// [`load`] without the cache: in `dirs`, then in `embedded`.
fn find(name: &str, dirs: &[PathBuf], embedded: Option<Embedded>) -> Result<Found, Problem> {
    for dir in dirs {
        if let Some((canonical, data)) = read_zone(dir, name) {
            if let Ok(tz) = TimeZone::from_tz_data(&data) {
                return Ok(Found {
                    name: canonical,
                    tz: Arc::new(tz),
                });
            }
        }
    }
    if let Some(get) = embedded {
        if let Some((canonical, data)) = get(name) {
            if let Ok(tz) = TimeZone::from_tz_data(data) {
                return Ok(Found {
                    name: canonical.to_string(),
                    tz: Arc::new(tz),
                });
            }
        }
    }
    if embedded.is_none() && !dirs.iter().any(|dir| is_database(dir)) {
        return Err(Problem::NoDatabase(name.to_string()));
    }
    Err(Problem::UnknownZone(name.to_string()))
}

/// Whether `dir` holds a zone database: every one has `UTC`.
fn is_database(dir: &Path) -> bool {
    dir.join("UTC").is_file() || dir.join("Etc/UTC").is_file()
}

/// The TZif data of the zone `name` in `dir`, and its name as the
/// directory writes it. A name in another case is found too, as `Intl`
/// finds it, by reading the directories on the way (also where the file
/// system ignores case, as macOS's does, so the name is the database's).
fn read_zone(dir: &Path, name: &str) -> Option<(String, Vec<u8>)> {
    let mut path = dir.to_path_buf();
    let mut parts = Vec::new();
    for part in name.split('/') {
        let mut entries = std::fs::read_dir(&path).ok()?.filter_map(|entry| {
            let file = entry.ok()?.file_name().into_string().ok()?;
            file.eq_ignore_ascii_case(part).then_some(file)
        });
        let first = entries.next()?;
        // On a file system that keeps case, two may differ only in it.
        let entry = if first == part {
            first
        } else {
            entries.find(|file| file == part).unwrap_or(first)
        };
        path.push(&entry);
        parts.push(entry);
    }
    let data = tzif(&path)?;
    Some((parts.join("/"), data))
}

/// The bytes of the file at `path`, if it is TZif.
fn tzif(path: &Path) -> Option<Vec<u8>> {
    if !path.is_file() {
        return None;
    }
    let data = std::fs::read(path).ok()?;
    data.starts_with(b"TZif").then_some(data)
}

/// Whether `name` may name a zone of the database: parts of letters,
/// digits, `_`, `+` and `-`, each starting with a letter, and none of the
/// database's files that are no zone. So no name reaches outside the
/// database's directory.
fn is_zone_name(name: &str) -> bool {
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
/// `Intl` writes one, `±HH:MM`, `±HHMM` or `±HH`, up to 23:59.
fn fixed(name: &str) -> Option<Found> {
    let utc = ["UTC", "Etc/UTC", "GMT", "Etc/GMT"];
    if utc.iter().any(|n| name.eq_ignore_ascii_case(n)) {
        return Some(Found {
            name: "UTC".to_string(),
            tz: Arc::new(TimeZone::utc()),
        });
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
    Some(Found {
        name: format!("{shown}{hours:02}:{minutes:02}"),
        tz: Arc::new(TimeZone::fixed(seconds).ok()?),
    })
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
    fn a_number_that_is_no_date_stays_one() {
        // `Date` refuses what comes back: it is outside its range.
        for zone in [new_york(), TimeZone::utc()] {
            for local in [i64::MIN, i64::MIN + 1, i64::MAX - 1, i64::MAX] {
                let utc = local_to_utc_in(&zone, local);
                assert!(utc.unsigned_abs() > 8_640_000_000_000_000, "{local}: {utc}");
            }
        }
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

    /// A directory that is no zone database, for a machine without one.
    fn empty_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("hex-tz-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn offset_of(found: &Found, ms: i64) -> i64 {
        offset_in(&found.tz, ms)
    }

    #[test]
    fn offsets_and_utc_need_no_database() {
        for (name, shown, hours_east) in [
            ("UTC", "UTC", 0),
            ("utc", "UTC", 0),
            ("Etc/GMT", "UTC", 0),
            ("+07:00", "+07:00", 7 * 60),
            ("+0700", "+07:00", 7 * 60),
            ("+07", "+07:00", 7 * 60),
            ("-0530", "-05:30", -(5 * 60 + 30)),
            ("-00:00", "+00:00", 0),
            ("+23:59", "+23:59", 23 * 60 + 59),
        ] {
            let found = fixed(name).unwrap_or_else(|| panic!("{name}"));
            assert_eq!(found.name, shown, "{name}");
            assert_eq!(offset_of(&found, 0), hours_east * 60_000, "{name}");
        }
        for name in ["+7", "+24:00", "+07:60", "+07:00:00", "07:00", "+07-00"] {
            assert!(fixed(name).is_none(), "{name}");
        }
    }

    #[test]
    fn names_stay_inside_the_database() {
        for name in [
            "Asia/Jakarta",
            "America/Argentina/Buenos_Aires",
            "Etc/GMT+5",
            "EST5EDT",
        ] {
            assert!(is_zone_name(name), "{name}");
        }
        for name in [
            "",
            "/etc/passwd",
            "../etc/passwd",
            "Asia/../../etc/passwd",
            "Asia//Jakarta",
            "Asia/Jakarta/",
            "zone.tab",
            "+VERSION",
            "Factory",
            "posixrules",
            "localtime",
            "posix/Asia/Jakarta",
            "right/UTC",
        ] {
            assert!(!is_zone_name(name), "{name}");
        }
    }

    #[test]
    fn without_a_database_a_name_is_no_database_and_the_copy_reads_it() {
        let none = [empty_dir("none")];
        assert_eq!(
            find("Asia/Jakarta", &none, None).err(),
            Some(Problem::NoDatabase("Asia/Jakarta".to_string()))
        );
        let july = utc(19919, 12, 0);
        let found = find("asia/jakarta", &none, Some(jiff_tzdb::get))
            .ok()
            .unwrap();
        assert_eq!(found.name, "Asia/Jakarta");
        assert_eq!(offset_of(&found, july), 7 * 3_600_000);
        assert_eq!(
            find("Asia/Nowhere", &none, Some(jiff_tzdb::get)).err(),
            Some(Problem::UnknownZone("Asia/Nowhere".to_string()))
        );
    }

    #[test]
    fn the_system_database_comes_first_in_any_case() {
        let dirs = system_dirs();
        if !dirs.iter().any(|dir| is_database(dir)) {
            eprintln!("no zone database on this machine");
            return;
        }
        let july = utc(19919, 12, 0);
        let found = find("america/new_york", &dirs, None).ok().unwrap();
        assert_eq!(found.name, "America/New_York");
        assert_eq!(offset_of(&found, july), -4 * 3_600_000);
        assert_eq!(
            find("Mars/Olympus_Mons", &dirs, None).err(),
            Some(Problem::UnknownZone("Mars/Olympus_Mons".to_string()))
        );
    }

    #[test]
    fn a_zone_is_kept_once_however_it_is_written() {
        // D485: each way to write a name was kept for good, and a server takes
        // names from its clients.
        let kept = || {
            let cache = FOUND.get().map(|c| c.read().unwrap());
            let ours = |name: &&String| name.eq_ignore_ascii_case("asia/ho_chi_minh");
            cache.map_or(0, |c| c.keys().filter(ours).count())
        };
        for name in ["Asia/Ho_Chi_Minh", "asia/ho_chi_minh", "ASIA/Ho_chi_MINH"] {
            match load(name) {
                Ok(found) => assert_eq!(found.name, "Asia/Ho_Chi_Minh"),
                Err(_) => {
                    eprintln!("no zone database on this machine");
                    return;
                }
            }
        }
        assert_eq!(kept(), 1);
    }

    #[test]
    fn a_database_in_tzdir_is_read_from_there() {
        // A database of one zone, `Test/Fixed`, a copy of `Asia/Kolkata`.
        let dir = empty_dir("tzdir");
        let (_, kolkata) = jiff_tzdb::get("Asia/Kolkata").unwrap();
        std::fs::create_dir_all(dir.join("Test")).unwrap();
        std::fs::write(dir.join("Test/Fixed"), kolkata).unwrap();
        std::fs::write(dir.join("Test/Text"), "not TZif").unwrap();
        let dirs = [dir];
        let found = find("Test/Fixed", &dirs, None).ok().unwrap();
        assert_eq!(offset_of(&found, 0), (5 * 60 + 30) * 60_000);
        // A file that is not TZif is no zone; a folder without `UTC` is no
        // database.
        assert_eq!(
            find("Test/Text", &dirs, None).err(),
            Some(Problem::NoDatabase("Test/Text".to_string()))
        );
    }
}
