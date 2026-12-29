//! How many connections the servers of a program keep open at once (D120,
//! R10): `Http.serve`, `Net.serve` and `Tls.serve` together, at most the
//! soft `RLIMIT_NOFILE` less a reserve (a tenth, 64 at least) for the
//! program's own files and sockets. A server that reaches it stops
//! accepting, so new connections wait in the kernel's backlog; an HTTP
//! server first closes the connection that has been idle longest. An
//! `accept` out of descriptors waits for a connection to close rather than
//! trying again at once.

use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use crate::scope::Cancel;
use crate::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use crate::sync::{now as clock, statics, Mutex, MutexGuard};
use crate::task::Waker;

statics! {
    /// Connections open now.
    static OPEN: AtomicUsize = AtomicUsize::new(0);
    /// Connections closed so far, so a waiter sees that one closed.
    static CLOSED: AtomicU64 = AtomicU64::new(0);
    static NEXT: AtomicU64 = AtomicU64::new(0);
    /// Tasks waiting for a connection to close, by key. Woken under this lock,
    /// which a waiter takes before it goes on (R8).
    static WAITING: Mutex<Vec<(u64, Waker)>> = Mutex::new(Vec::new());
    /// The open HTTP/1.1 connections, each with when it began to wait for a
    /// request (0 while it is busy).
    static IDLE: Mutex<Vec<(u64, std::sync::Arc<IdleState>)>> = Mutex::new(Vec::new());
}

struct IdleState {
    /// Nanoseconds since [`epoch`] plus one, or 0 while busy.
    since: AtomicU64,
    cancel: Cancel,
}

fn epoch() -> Instant {
    static EPOCH: OnceLock<Instant> = OnceLock::new();
    *EPOCH.get_or_init(clock)
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The most connections open at once.
pub fn limit() -> usize {
    static LIMIT: OnceLock<usize> = OnceLock::new();
    *LIMIT.get_or_init(|| {
        // Windows has no such limit for sockets.
        #[cfg(windows)]
        let soft = 1u64 << 16;
        #[cfg(unix)]
        let soft = crate::system::descriptor_limit();
        let soft = usize::try_from(soft).unwrap_or(usize::MAX).min(1 << 24);
        limit_of(soft)
    })
}

/// The limit for a soft descriptor limit of `soft`.
fn limit_of(soft: usize) -> usize {
    let reserve = (soft / 10).max(64);
    soft.saturating_sub(reserve).max(1)
}

/// How many connections are open.
#[cfg(test)]
pub(crate) fn open_now() -> usize {
    OPEN.load(Ordering::Acquire)
}

/// A connection counted as open until this is dropped.
pub struct Slot(());

impl Drop for Slot {
    fn drop(&mut self) {
        OPEN.fetch_sub(1, Ordering::AcqRel);
        CLOSED.fetch_add(1, Ordering::AcqRel);
        let waiting = lock(&WAITING);
        for (_, waker) in waiting.iter() {
            waker.wake();
        }
    }
}

/// Counts a connection just accepted.
pub fn open() -> Slot {
    OPEN.fetch_add(1, Ordering::AcqRel);
    Slot(())
}

fn full() -> bool {
    OPEN.load(Ordering::Acquire) >= limit()
}

/// Waits until another connection may be accepted: at once below the
/// limit; otherwise, with `evict`, after closing the longest idle HTTP
/// connection, else until one closes. Gives `false` when the waiting task
/// was cancelled (the server stops).
pub fn wait_for_room(evict: bool) -> bool {
    while full() {
        if evict {
            evict_idlest();
        }
        if !wait_for_close(None) {
            return false;
        }
    }
    true
}

/// Waits until a connection closes, or until `timeout`; gives `false`
/// when cancelled. Outside a task, it sleeps a moment.
pub fn wait_for_close(timeout: Option<Duration>) -> bool {
    let seen = CLOSED.load(Ordering::Acquire);
    wait_until(timeout, || {
        CLOSED.load(Ordering::Acquire) != seen || !full()
    })
}

/// [`wait_for_close`], until `room`, which is asked each time a connection
/// closes.
fn wait_until(timeout: Option<Duration>, room: impl Fn() -> bool) -> bool {
    let Some(waker) = Waker::current() else {
        std::thread::sleep(Duration::from_millis(10));
        return true;
    };
    let key = NEXT.fetch_add(1, Ordering::Relaxed);
    lock(&WAITING).push((key, waker));
    let until = timeout.map(|t| clock() + t);
    // The alarm wakes this task under the lock, which the task takes before
    // it goes on: it cannot end and be freed while it is being woken (D421).
    let sleeper = Arc::new(Mutex::new(Some(waker)));
    let alarm = timeout.map(|t| {
        let sleeper = sleeper.clone();
        crate::reactor::after(t, move || {
            let sleeper = lock(&sleeper);
            if let Some(waker) = *sleeper {
                waker.wake();
            }
        })
    });
    let woken = crate::scope::park_until(|| room() || until.is_some_and(|u| clock() >= u));
    lock(&WAITING).retain(|(k, _)| *k != key);
    if let Some(alarm) = alarm {
        alarm.stop();
        *lock(&sleeper) = None;
    }
    woken
}

/// Closes the HTTP connection idle longest, if any: its wait for the next
/// request is cancelled.
pub fn evict_idlest() -> bool {
    let idlest = {
        let idle = lock(&IDLE);
        idle.iter()
            .filter_map(|(_, state)| {
                let since = state.since.load(Ordering::Acquire);
                (since != 0).then(|| (since, state.clone()))
            })
            .min_by_key(|(since, _)| *since)
            .map(|(_, state)| state)
    };
    match idlest {
        Some(state) => {
            state.since.store(0, Ordering::Release);
            state.cancel.cancel();
            true
        }
        None => false,
    }
}

/// An open HTTP/1.1 connection, which [`evict_idlest`] may close while it
/// waits for a request: registered once, as it is accepted, so a wait
/// costs one store. It is idle from then on, whenever its task first runs:
/// under load tasks start out of order, and the newest connection must not
/// look like the oldest.
pub struct Idle {
    key: u64,
    state: std::sync::Arc<IdleState>,
}

fn now() -> u64 {
    (clock() - epoch()).as_nanos() as u64 + 1
}

/// Registers a connection just accepted; its waits run in `cancel`.
pub fn idle(cancel: Cancel) -> Idle {
    let key = NEXT.fetch_add(1, Ordering::Relaxed);
    let state = std::sync::Arc::new(IdleState {
        since: AtomicU64::new(now()),
        cancel,
    });
    lock(&IDLE).push((key, state.clone()));
    Idle { key, state }
}

impl Idle {
    /// Runs `wait`, for the next request, as an idle connection.
    pub fn wait<T>(&self, wait: impl FnOnce() -> T) -> T {
        // The first wait keeps the time the connection was accepted.
        let _ = self
            .state
            .since
            .compare_exchange(0, now(), Ordering::AcqRel, Ordering::Acquire);
        let result = self.state.cancel.run(wait);
        self.state.since.store(0, Ordering::Release);
        result
    }

    /// Whether this connection was closed to make room.
    pub fn evicted(&self) -> bool {
        self.state.cancel.is_cancelled()
    }
}

impl Drop for Idle {
    fn drop(&mut self) {
        lock(&IDLE).retain(|(k, _)| *k != self.key);
    }
}

#[cfg(all(test, feature = "loom"))]
#[path = "models/conns.rs"]
mod models;

#[cfg(all(test, not(feature = "loom")))]
mod tests {
    use super::*;

    #[test]
    fn a_task_does_not_go_on_while_its_alarm_wakes_it() {
        // D421: as in `reactor.rs`. The alarm may be running when the wait
        // ends for another reason, and stopping it does not wait for it.
        use crate::task::slow_wake;
        let _test = slow_wake::test();
        crate::sched::run(2, || {
            // Not the count of open connections, which other tests share.
            let room = Arc::new(std::sync::atomic::AtomicBool::new(false));
            slow_wake::next();
            let closing = room.clone();
            std::thread::spawn(move || {
                slow_wake::until_waking();
                closing.store(true, Ordering::SeqCst);
                drop(open());
            });
            wait_until(Some(Duration::from_millis(20)), || {
                room.load(Ordering::SeqCst)
            });
            slow_wake::over();
        })
        .unwrap();
        assert!(!slow_wake::went_on());
    }

    #[test]
    fn the_limit_leaves_a_reserve() {
        assert_eq!(limit_of(256), 192);
        assert_eq!(limit_of(1024), 922);
        assert_eq!(limit_of(10_000), 9_000);
        assert_eq!(limit_of(50), 1);
        assert!(limit() >= 1);
    }
}
