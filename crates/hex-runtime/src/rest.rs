//! Where the monitor of the scheduler ([`crate::sched`]) waits between two
//! looks at the workers, and its long rest while nothing runs (D484, D486).
//!
//! A program that is idle should cost nothing, so the monitor rests. Whoever
//! gives a worker something to do then says so ([`Looks::end_rest`]), without
//! a lock when it does not rest, as that is for every task that is queued.

use std::time::Duration;

use crate::sync::atomic::{AtomicBool, Ordering};
use crate::sync::{wait_a_while, Condvar, Mutex, MutexGuard};

/// The longest rest.
#[cfg(not(feature = "loom"))]
const REST: Duration = Duration::from_secs(1);

pub(crate) struct Looks {
    lock: Mutex<()>,
    now: Condvar,
    resting: AtomicBool,
}

impl Looks {
    pub(crate) fn new() -> Looks {
        Looks {
            lock: Mutex::new(()),
            now: Condvar::new(),
            resting: AtomicBool::new(false),
        }
    }

    fn lock(&self) -> MutexGuard<'_, ()> {
        self.lock.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The monitor waits for `at_most`, or until it is to look again.
    pub(crate) fn pause(&self, at_most: Duration) {
        wait_a_while(&self.now, self.lock(), at_most);
    }

    /// The monitor rests, unless `waits` says that there is something for it
    /// to look at. Gives whether it did.
    ///
    /// `waits` must read all that [`Looks::end_rest`] is called for. It does so
    /// once the monitor is seen to rest, and everything is sequentially
    /// consistent: so either it sees what another thread has just stored, or
    /// that thread sees the monitor rest, and wakes it.
    pub(crate) fn rest(&self, waits: impl Fn() -> bool) -> bool {
        let guard = self.lock();
        self.resting.store(true, Ordering::SeqCst);
        let rests = !waits();
        if rests {
            #[cfg(not(feature = "loom"))]
            wait_a_while(&self.now, guard, REST);
            // For good, so that a model finds a wake that got lost.
            #[cfg(feature = "loom")]
            drop(self.now.wait(guard));
        }
        self.resting.store(false, Ordering::SeqCst);
        rests
    }

    /// Has the monitor look again, if it rests: after a store of something for
    /// it to look at, which must be sequentially consistent.
    #[inline]
    pub(crate) fn end_rest(&self) {
        if self.resting.load(Ordering::SeqCst) {
            self.look_now();
        }
    }

    /// Has the monitor look now, if it waits.
    pub(crate) fn look_now(&self) {
        // Under the lock, so a monitor that is about to wait does so by the
        // time this notifies.
        let _guard = self.lock();
        self.now.notify_all();
    }
}

#[cfg(all(test, feature = "loom"))]
#[path = "models/rest.rs"]
mod models;
