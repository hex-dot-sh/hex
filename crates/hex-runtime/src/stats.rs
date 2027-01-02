//! `HEX_STATS` (T80): with it set to anything but `0`, a program counts
//! what reference counting and allocation cost it, and prints the counts to
//! standard error as it ends, on one line of `key=value` pairs:
//!
//! ```text
//! hex stats: allocated=120 bytes=4096 freed=120 inc=300 dec=420 atomic_inc=12 atomic_dec=12 shared=3 unshared=1 arena=40 promoted=2 immortal=5
//! ```
//!
//! `inc` and `dec` count every change of a count, `atomic_inc` and
//! `atomic_dec` those of them on shared objects (D41), `shared` the
//! objects marked shared, and `unshared` the shared objects found unique
//! again, which their owner then changed or freed in place (T85). Objects
//! made in an arena (T87, D65) count in `arena`, not in `allocated`,
//! `bytes` or `freed`, which are the heap's; `promoted` counts those copied
//! out of one. `immortal` counts the objects made immortal (T88): the
//! top-level values and what they hold, never counted again. Literals are not counted, as they never change.
//! These counts do not depend on timing, so the regression guard (T81,
//! D61) can compare them exactly; for that, the hash key (D40) is fixed
//! while counting, so a `HashMap` probes the same way on every run. Each thread counts on its own, so the
//! counting does not slow other threads; turned off, it costs one load
//! and a branch.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;

/// Whether counting is on. Compiled code reads it by this name before it
/// changes a count without calling the runtime (T196), so the counts stay
/// exact: one byte, not zero while counting.
#[no_mangle]
pub static HEX_STATS_ON: AtomicBool = AtomicBool::new(false);
/// Whether the counts are printed as the program ends: with `HEX_STATS`,
/// not when only a benchmark counts (T137).
static REPORTED: AtomicBool = AtomicBool::new(false);

/// The counts of one thread.
#[derive(Default)]
pub struct Counters {
    pub allocated: AtomicU64,
    pub bytes: AtomicU64,
    pub freed: AtomicU64,
    pub inc: AtomicU64,
    pub dec: AtomicU64,
    pub atomic_inc: AtomicU64,
    pub atomic_dec: AtomicU64,
    pub shared: AtomicU64,
    pub unshared: AtomicU64,
    pub arena: AtomicU64,
    pub promoted: AtomicU64,
    pub immortal: AtomicU64,
}

/// Every thread's counts; each is leaked, so it outlives its thread.
static ALL: Mutex<Vec<&'static Counters>> = Mutex::new(Vec::new());

thread_local! {
    static MINE: &'static Counters = {
        let counters: &'static Counters = Box::leak(Box::default());
        ALL.lock().unwrap_or_else(|e| e.into_inner()).push(counters);
        counters
    };
}

/// This thread's counts. Not inlined: the compiler would take the address of
/// the thread-local once for a whole function, and the task that runs it may
/// be in another thread after a wait, as the one that takes the connections
/// of a server is (D491).
#[cold]
#[inline(never)]
fn mine() -> &'static Counters {
    MINE.with(|counters| *counters)
}

/// Whether counting is on.
pub fn enabled() -> bool {
    HEX_STATS_ON.load(Ordering::Relaxed)
}

/// Turns counting on, and the report as the program ends.
pub fn enable() {
    crate::object::watch();
    HEX_STATS_ON.store(true, Ordering::Relaxed);
    REPORTED.store(true, Ordering::Relaxed);
}

/// Turns counting on without the report, for `hex test -bench` (T137).
pub fn enable_quietly() {
    crate::object::watch();
    HEX_STATS_ON.store(true, Ordering::Relaxed);
}

/// Adds to this thread's counts with `f`, when counting is on.
#[inline]
pub fn count(f: impl FnOnce(&Counters)) {
    if HEX_STATS_ON.load(Ordering::Relaxed) {
        f(mine());
    }
}

/// Adds one to `counter`; no other thread changes it.
#[inline]
pub fn bump(counter: &AtomicU64, by: u64) {
    counter.fetch_add(by, Ordering::Relaxed);
}

/// The heap allocations and their bytes so far, of all threads, for a
/// benchmark's measure (T137); zero while counting is off.
pub fn allocations() -> (u64, u64) {
    let all = ALL.lock().unwrap_or_else(|e| e.into_inner());
    all.iter().fold((0, 0), |(allocs, bytes), c| {
        (
            allocs + c.allocated.load(Ordering::Relaxed),
            bytes + c.bytes.load(Ordering::Relaxed),
        )
    })
}

/// The line to print as the program ends, if counting is on.
pub fn report() -> Option<String> {
    if !REPORTED.load(Ordering::Relaxed) {
        return None;
    }
    let all = ALL.lock().unwrap_or_else(|e| e.into_inner());
    let sum = |field: fn(&Counters) -> &AtomicU64| -> u64 {
        all.iter().map(|c| field(c).load(Ordering::Relaxed)).sum()
    };
    Some(format!(
        "hex stats: allocated={} bytes={} freed={} inc={} dec={} atomic_inc={} atomic_dec={} \
         shared={} unshared={} arena={} promoted={} immortal={}\n",
        sum(|c| &c.allocated),
        sum(|c| &c.bytes),
        sum(|c| &c.freed),
        sum(|c| &c.inc),
        sum(|c| &c.dec),
        sum(|c| &c.atomic_inc),
        sum(|c| &c.atomic_dec),
        sum(|c| &c.shared),
        sum(|c| &c.unshared),
        sum(|c| &c.arena),
        sum(|c| &c.promoted),
        sum(|c| &c.immortal),
    ))
}
