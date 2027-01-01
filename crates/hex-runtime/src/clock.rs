//! `Time` (D48, D49, T72): the clocks; their text is in [`crate::calendar`].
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
