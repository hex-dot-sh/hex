//! `Time` and `Duration` (D48, D49, T72): the clocks, and their text.
//!
//! A `Time.t` carries both clocks, as in Go: the wall clock for its text,
//! and a monotonic one, which never goes back, for `Time.since` and for
//! comparing two times. Both are in nanoseconds; the monotonic clock counts
//! from the first time the program reads it. A `Duration.t` is nanoseconds.
//!
//! **`Time.withFixed`** (stdlib §7, T162, D165) gives the code it runs, and
//! the tasks that code starts, a frozen clock: both clocks stand still
//! until the test moves them with `Time.advance`, or a `Task.sleep` lets
//! its time pass at once. `Task.timeout` keeps its alarms on that clock,
//! so its time is up when the frozen clock gets there. Other tasks keep
//! the real clocks.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use hex_ffi::{export, opaque, HexOpaque};

use crate::object::Header;
use crate::scope::Overrides;
use crate::string::hex_string_new;

/// Nanoseconds since 1970-01-01 UTC, negative before it; the frozen
/// clock's inside `Time.withFixed`.
#[no_mangle]
pub extern "C" fn hex_time_wall() -> i64 {
    if let Some(clock) = fixed() {
        return clock.now().1;
    }
    match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(after) => after.as_nanos().min(i64::MAX as u128) as i64,
        Err(before) => -(before.duration().as_nanos().min(i64::MAX as u128) as i64),
    }
}

/// Nanoseconds on the monotonic clock; the frozen clock's inside
/// `Time.withFixed`.
#[no_mangle]
pub extern "C" fn hex_time_mono() -> i64 {
    if let Some(clock) = fixed() {
        return clock.now().0;
    }
    static START: OnceLock<Instant> = OnceLock::new();
    let start = *START.get_or_init(Instant::now);
    start.elapsed().as_nanos().min(i64::MAX as u128) as i64
}

/// The `Time.withFixed` calls running.
static FIXED: Overrides = Overrides::new();

/// The frozen clock of the running code, inside `Time.withFixed`.
pub fn fixed() -> Option<Arc<Fixed>> {
    FIXED.find::<Fixed>()
}

type Action = Box<dyn FnOnce() + Send>;

/// A frozen clock: where it started on both clocks, and how far it has
/// been moved since.
pub struct Fixed {
    mono: i64,
    wall: i64,
    state: Mutex<FixedState>,
}

#[derive(Default)]
struct FixedState {
    /// Nanoseconds the clock has moved.
    moved: i64,
    /// The alarms of `Task.timeout`, by when they are due (in `moved`)
    /// and their number.
    alarms: BTreeMap<(i64, u64), Action>,
    next: u64,
}

impl Fixed {
    fn new(mono: i64, wall: i64) -> Fixed {
        Fixed {
            mono,
            wall,
            state: Mutex::default(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, FixedState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The monotonic and the wall time now.
    fn now(&self) -> (i64, i64) {
        let moved = self.lock().moved;
        (
            self.mono.saturating_add(moved),
            self.wall.saturating_add(moved),
        )
    }

    /// Moves the clock to `to` (in `moved`), unless it is there already,
    /// and runs the alarms due on the way, in order, each with the clock
    /// at its time. Stops at the alarm after which `stop` holds, with the
    /// clock there.
    fn move_to(&self, to: i64, stop: &dyn Fn() -> bool) {
        loop {
            let action = {
                let mut state = self.lock();
                let due = state.alarms.first_key_value().map(|(&key, _)| key);
                match due {
                    Some(key) if key.0 <= to => {
                        state.moved = state.moved.max(key.0);
                        state.alarms.remove(&key)
                    }
                    _ => {
                        state.moved = state.moved.max(to);
                        return;
                    }
                }
            };
            // Outside the lock: it cancels a scope, which wakes tasks.
            if let Some(action) = action {
                action();
            }
            if stop() {
                return;
            }
        }
    }

    /// Moves the clock `ns` forward, running the alarms due on the way.
    fn advance(&self, ns: i64) {
        let to = self.lock().moved.saturating_add(ns);
        self.move_to(to, &|| false);
    }

    /// `Task.sleep` on this clock: lets `ns` pass at once, or stops where
    /// an alarm cancels the sleeping task (its own `Task.timeout`), then
    /// lets other tasks run. Gives whether the task was cancelled.
    fn sleep(&self, ns: i64) -> bool {
        if crate::scope::cancelled() {
            return true;
        }
        let to = self.lock().moved.saturating_add(ns);
        self.move_to(to, &crate::scope::cancelled);
        if !crate::scope::cancelled() {
            crate::task::yield_now();
        }
        crate::scope::cancelled()
    }

    /// Runs `action` when the clock has moved `ns` further than now.
    pub fn after(self: &Arc<Self>, ns: u64, action: Action) -> FixedAlarm {
        let mut state = self.lock();
        let at = state.moved.saturating_add(ns.min(i64::MAX as u64) as i64);
        let key = (at, state.next);
        state.next += 1;
        state.alarms.insert(key, action);
        FixedAlarm {
            clock: self.clone(),
            key,
        }
    }
}

/// An alarm on a frozen clock, from [`Fixed::after`].
pub struct FixedAlarm {
    clock: Arc<Fixed>,
    key: (i64, u64),
}

impl FixedAlarm {
    /// Stops the alarm. Its action may have run already.
    pub fn stop(self) {
        self.clock.lock().alarms.remove(&self.key);
    }
}

/// `Task.sleep` under `Time.withFixed`: `None` outside it; inside, lets
/// the time pass on the frozen clock and gives whether the task was
/// cancelled (D165).
pub fn sleep_fixed(ms: i64) -> Option<bool> {
    let clock = fixed()?;
    Some(clock.sleep(ms.max(0).saturating_mul(1_000_000)))
}

/// A frozen clock as Hex holds it.
#[opaque]
pub struct TimeFixed {
    clock: Arc<Fixed>,
}

/// A frozen clock at `mono` and `wall`, for `Time.withFixed`.
#[export]
pub fn time_fixed_new(mono: i64, wall: i64) -> TimeFixed {
    TimeFixed {
        clock: Arc::new(Fixed::new(mono, wall)),
    }
}

/// Runs `closure`, through `call`, with `fixed` as the clock of the code
/// it runs and the tasks it starts.
///
/// # Safety
///
/// `fixed` must be a live frozen clock, and `closure` a live closure that
/// `call` runs with no arguments and that gives an object.
#[no_mangle]
pub unsafe extern "C" fn hex_time_fixed_run(
    fixed: *mut Header,
    closure: *mut Header,
    call: u64,
) -> *mut Header {
    // SAFETY: a live clock, held by the caller during the call.
    let clock = unsafe { TimeFixed::borrow(fixed.cast()) }.clock.clone();
    // SAFETY: as the caller promised.
    unsafe { FIXED.run(clock, closure, call) }
}

/// `Time.advance`: moves the frozen clock `ns` forward. Gives 0, or 1
/// outside `Time.withFixed`, and 2 for a negative `ns`, for the stdlib to
/// panic with.
#[no_mangle]
pub extern "C" fn hex_time_advance(ns: i64) -> i64 {
    match fixed() {
        None => 1,
        Some(_) if ns < 0 => 2,
        Some(clock) => {
            clock.advance(ns);
            0
        }
    }
}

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

/// Gives `f` [`http_date`] of `ns`, which each thread writes once a
/// second: every answer of a server has one.
pub fn with_http_date<R>(ns: i64, f: impl FnOnce(&str) -> R) -> R {
    thread_local! {
        static LAST: std::cell::RefCell<(i64, String)> =
            const { std::cell::RefCell::new((i64::MIN, String::new())) };
    }
    let second = ns.div_euclid(1_000_000_000);
    LAST.with_borrow_mut(|(last, text)| {
        if *last != second {
            (*last, *text) = (second, http_date(ns));
        }
        f(text)
    })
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
    fn a_frozen_clock_runs_its_alarms_in_order() {
        // T162 (D165): moving a frozen clock runs the alarms due on the
        // way, each with the clock at its time; a stopped alarm never
        // runs, and a sleep stops at the alarm that cancels it.
        let clock = Arc::new(Fixed::new(5, 100));
        let fired = Arc::new(Mutex::new(Vec::new()));
        for (ns, name) in [(30, "c"), (10, "a"), (20, "b"), (10, "a2")] {
            let (fired, seen) = (fired.clone(), clock.clone());
            let _ = clock.after(
                ns,
                Box::new(move || fired.lock().unwrap().push((name, seen.now()))),
            );
        }
        clock
            .after(15, Box::new(|| panic!("a stopped alarm ran")))
            .stop();
        clock.advance(20);
        assert_eq!(
            *fired.lock().unwrap(),
            [("a", (15, 110)), ("a2", (15, 110)), ("b", (25, 120))]
        );
        assert_eq!(clock.now(), (25, 120));
        let seen = fired.clone();
        clock.move_to(100, &|| seen.lock().unwrap().len() == 4);
        assert_eq!(clock.now(), (35, 130));
        clock.advance(0);
        assert_eq!(clock.now(), (35, 130));
        clock.advance(i64::MAX);
        assert_eq!(clock.now(), (i64::MAX, i64::MAX));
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
        for ns in [0, 999_999_999, 784_111_777_000_000_000, 5, -1] {
            with_http_date(ns, |date| assert_eq!(date, http_date(ns)));
        }
    }
}
