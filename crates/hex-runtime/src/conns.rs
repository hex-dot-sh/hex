//! How many connections the servers of a program keep open at once (D120,
//! R10): `Http.serve`, `Net.serve` and `Tls.serve` together, at most the
//! soft `RLIMIT_NOFILE` less a reserve (a tenth, 64 at least) for the
//! program's own files and sockets. A server that reaches it stops
//! accepting, so new connections wait in the kernel's backlog; an HTTP
//! server first closes the connection that has been idle longest. An
//! `accept` out of descriptors waits for a connection to close rather than
//! trying again at once.

use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::scope::Cancel;
use crate::task::Waker;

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

struct IdleState {
    /// Nanoseconds since [`epoch`] plus one, or 0 while busy.
    since: AtomicU64,
    cancel: Cancel,
}

fn epoch() -> Instant {
    static EPOCH: OnceLock<Instant> = OnceLock::new();
    *EPOCH.get_or_init(Instant::now)
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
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
        let mut rlimit = libc::rlimit {
            rlim_cur: 0,
            rlim_max: 0,
        };
        // SAFETY: a plain call that fills `rlimit`.
        #[cfg(unix)]
        let soft = if unsafe { libc::getrlimit(libc::RLIMIT_NOFILE, &mut rlimit) } == 0 {
            rlimit.rlim_cur
        } else {
            1024
        };
        let soft = usize::try_from(soft).unwrap_or(usize::MAX).min(1 << 24);
        limit_of(soft)
    })
}

/// The limit for a soft descriptor limit of `soft`.
fn limit_of(soft: usize) -> usize {
    let reserve = (soft / 10).max(64);
    soft.saturating_sub(reserve).max(1)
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
    let Some(waker) = Waker::current() else {
        std::thread::sleep(Duration::from_millis(10));
        return true;
    };
    let seen = CLOSED.load(Ordering::Acquire);
    let key = NEXT.fetch_add(1, Ordering::Relaxed);
    lock(&WAITING).push((key, waker));
    let until = timeout.map(|t| Instant::now() + t);
    let alarm = timeout.and_then(|t| {
        let waker = Waker::current()?;
        Some(crate::reactor::after(t, move || waker.wake()))
    });
    let woken = crate::scope::park_until(|| {
        CLOSED.load(Ordering::Acquire) != seen
            || !full()
            || until.is_some_and(|u| Instant::now() >= u)
    });
    lock(&WAITING).retain(|(k, _)| *k != key);
    if let Some(alarm) = alarm {
        alarm.stop();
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
    epoch().elapsed().as_nanos() as u64 + 1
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_limit_leaves_a_reserve() {
        assert_eq!(limit_of(256), 192);
        assert_eq!(limit_of(1024), 922);
        assert_eq!(limit_of(10_000), 9_000);
        assert_eq!(limit_of(50), 1);
        assert!(limit() >= 1);
    }
}
