//! How many connections the servers of a program keep open at once (D120,
//! R10): `Http.serve`, `Net.serve` and `Tls.serve` together, at most the
//! soft `RLIMIT_NOFILE` less a reserve (a tenth, 64 at least) for the
//! program's own files and sockets. A server that reaches it stops
//! accepting, so new connections wait in the kernel's backlog. An `accept`
//! out of descriptors waits for a connection to close rather than trying
//! again at once.
//!
//! An HTTP server makes room for a new connection ([`place`]). It accepts
//! one more than the limit, which the reserve has room for, and only then
//! asks the connection that has been idle longest to close, so none is
//! closed while nobody wants its place, and none that has only just begun to
//! wait ([`PATIENCE`]). The one that was asked either closes, or has a
//! request after all: it says that it stays ([`Idle::stay`]), another is
//! asked, and it closes once it has answered. When none closes yet, the next
//! to answer does ([`Idle::closes`]). As many are to close at a time as
//! servers wait.

use std::cell::Cell;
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
    /// How many servers hold a new connection and wait for its place:
    /// changed under the lock of [`ROOM`], and looked at without it by a
    /// connection that turns idle. That one stores its time first, as a
    /// server counts itself here before it looks for an idle one, all with
    /// `SeqCst`: one of the two sees the other.
    static WANTED: AtomicUsize = AtomicUsize::new(0);
    /// Connections that gave up their place and are not closed yet
    /// ([`Idle::lingers`]).
    static LINGERING: AtomicUsize = AtomicUsize::new(0);
    static ROOM: Mutex<Room> = Mutex::new(Room {
        waiting: Vec::new(),
        leaving: 0,
        looking: false,
    });
    /// The open HTTP connections.
    static IDLE: Mutex<Vec<(u64, Arc<IdleState>)>> = Mutex::new(Vec::new());
}

struct Room {
    /// Tasks waiting for a connection to close, by key. Woken under this
    /// lock, which a waiter takes before it goes on (R8).
    waiting: Vec<(u64, Waker)>,
    /// How many connections are [`LEAVING`].
    leaving: usize,
    /// A server found no idle connection, and wants to know of the next.
    looking: bool,
}

impl Room {
    fn wake(&self) {
        for (_, waker) in &self.waiting {
            waker.wake();
        }
    }

    /// Waits for `connection` no longer, if it was to close: it has, or it
    /// takes its time. Gives whether it was.
    fn settle(&mut self, connection: &IdleState) -> bool {
        let left = connection.since.load(Ordering::Relaxed) == LEAVING;
        if left {
            connection.since.store(BUSY, Ordering::Relaxed);
            self.leaving -= 1;
        }
        left
    }
}

struct IdleState {
    /// When the connection began to wait for a request, in nanoseconds since
    /// [`epoch`] plus one; or [`BUSY`], or [`LEAVING`].
    since: AtomicU64,
    cancel: Cancel,
}

/// It has a request.
const BUSY: u64 = 0;
/// It is to close for a server that waits. It turns so, and stops to be, under
/// the lock of [`ROOM`].
const LEAVING: u64 = u64::MAX;

/// How long a connection waits for a request before it may be asked to close.
/// One that was just accepted, or has just answered, most likely has one on
/// the way, which would be lost: all of them, when many clients come at once.
/// Also how long a server waits for one that closes after its answer.
const PATIENCE: Duration = Duration::from_millis(500);

/// How long a connection whose place is wanted goes on answering requests
/// that its client had sent already.
const QUEUED: Duration = Duration::from_secs(5);

fn epoch() -> Instant {
    static EPOCH: OnceLock<Instant> = OnceLock::new();
    *EPOCH.get_or_init(clock)
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The most connections open at once.
#[cfg(not(all(test, feature = "loom")))]
pub fn limit() -> usize {
    limits().0
}

#[cfg(all(test, feature = "loom"))]
pub(crate) use models::limit;

/// The most connections that linger without a place: half the reserve.
fn lingerers() -> usize {
    limits().1
}

fn limits() -> (usize, usize) {
    static LIMITS: OnceLock<(usize, usize)> = OnceLock::new();
    *LIMITS.get_or_init(|| {
        // Windows has no such limit for sockets.
        #[cfg(windows)]
        let soft = 1u64 << 16;
        #[cfg(unix)]
        let soft = crate::system::descriptor_limit();
        let soft = usize::try_from(soft).unwrap_or(usize::MAX).min(1 << 24);
        let limit = limit_of(soft);
        (limit, soft.saturating_sub(limit) / 2)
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
pub struct Slot {
    /// Of an HTTP connection.
    state: Option<Arc<IdleState>>,
}

impl Drop for Slot {
    fn drop(&mut self) {
        // Under the lock: a server that sees one less leaving sees its place
        // too, and does not ask another for it.
        let mut room = lock(&ROOM);
        OPEN.fetch_sub(1, Ordering::AcqRel);
        CLOSED.fetch_add(1, Ordering::AcqRel);
        if let Some(state) = &self.state {
            room.settle(state);
        }
        room.wake();
    }
}

/// Counts a connection just accepted.
pub fn open() -> Slot {
    OPEN.fetch_add(1, Ordering::AcqRel);
    Slot { state: None }
}

/// Counts a connection, unless as many are open as may be.
fn open_below_limit() -> Option<Slot> {
    let mut open = OPEN.load(Ordering::Acquire);
    while open < limit() {
        match OPEN.compare_exchange(open, open + 1, Ordering::AcqRel, Ordering::Acquire) {
            Ok(_) => return Some(Slot { state: None }),
            Err(now) => open = now,
        }
    }
    None
}

fn full() -> bool {
    OPEN.load(Ordering::Acquire) >= limit()
}

/// The place of a connection just accepted by an HTTP server: at once below
/// the limit, else once a connection has closed for it. `None` when the
/// waiting task was cancelled (the server stops).
pub fn place() -> Option<Slot> {
    open_below_limit().or_else(|| make_room(None, open_below_limit))
}

/// The place of a connection just accepted by an HTTP server that stops:
/// `None` when there is still none at `until`, or the waiting task was
/// cancelled.
pub fn place_until(until: Instant) -> Option<Slot> {
    open_below_limit().or_else(|| {
        make_room(Some(until), || match open_below_limit() {
            Some(slot) => Some(Some(slot)),
            None => (clock() >= until).then_some(None),
        })
        .flatten()
    })
}

/// Waits for a connection to close, and asks one to, for an HTTP server that
/// is out of descriptors; no longer than `timeout`. Gives `false` when the
/// waiting task was cancelled.
pub fn descriptor(timeout: Duration) -> bool {
    let seen = CLOSED.load(Ordering::Acquire);
    let until = clock() + timeout;
    make_room(Some(until), || {
        (CLOSED.load(Ordering::Acquire) != seen || clock() >= until).then_some(())
    })
    .is_some()
}

/// Waits until `take` gives something, which it is asked for each time a
/// connection closes, and at `until`; asks the connection idle longest to
/// close meanwhile. Gives `None` when cancelled.
fn make_room<T>(until: Option<Instant>, mut take: impl FnMut() -> Option<T>) -> Option<T> {
    {
        let _room = lock(&ROOM);
        WANTED.fetch_add(1, Ordering::SeqCst);
    }
    let mut taken = None;
    let mut alarm = until;
    loop {
        let mut next = until;
        let time = alarm.map(|at| at.saturating_duration_since(clock()));
        let goes_on = wait_until(time, || {
            next = until;
            let mut asked = None;
            {
                let mut room = lock(&ROOM);
                taken = take();
                if taken.is_some() {
                    // With the lock that `take` saw room under, so that another
                    // server counts one less waiting as it finds none.
                    WANTED.fetch_sub(1, Ordering::SeqCst);
                    return true;
                }
                if room.leaving < WANTED.load(Ordering::Relaxed) {
                    match idlest() {
                        Ok(state) => {
                            room.leaving += 1;
                            asked = Some(state);
                        }
                        Err(at) => {
                            room.looking |= at.is_none();
                            next = at.into_iter().chain(until).min();
                        }
                    }
                }
            }
            if let Some(state) = asked {
                state.cancel.cancel();
            }
            // Another alarm than the one that is set.
            next != alarm
        });
        if taken.is_some() {
            return taken;
        }
        if !goes_on {
            let _room = lock(&ROOM);
            WANTED.fetch_sub(1, Ordering::SeqCst);
            return None;
        }
        alarm = next;
    }
}

/// Claims the connection idle longest, for the caller to ask it to close.
/// Without one that has waited for [`PATIENCE`], gives when the first will
/// have.
fn idlest() -> Result<Arc<IdleState>, Option<Instant>> {
    let idle = lock(&IDLE);
    loop {
        let longest = idle
            .iter()
            .map(|(_, state)| (state.since.load(Ordering::SeqCst), state))
            .filter(|(since, _)| *since != BUSY && *since != LEAVING)
            .min_by_key(|(since, _)| *since);
        let Some((since, state)) = longest else {
            return Err(None);
        };
        let at = epoch() + Duration::from_nanos(since - 1) + PATIENCE;
        if clock() < at {
            return Err(Some(at));
        }
        // Unless its request came just now.
        let claim =
            (state.since).compare_exchange(since, LEAVING, Ordering::Relaxed, Ordering::Relaxed);
        if claim.is_ok() {
            return Ok(state.clone());
        }
    }
}

/// Waits until another connection may be accepted, below the limit. Gives
/// `false` when the waiting task was cancelled (the server stops).
pub fn wait_for_room() -> bool {
    while full() {
        if !wait_for_close() {
            return false;
        }
    }
    true
}

/// Waits until a connection closes or there is room; gives `false` when
/// cancelled. Outside a task, it sleeps a moment.
fn wait_for_close() -> bool {
    let seen = CLOSED.load(Ordering::Acquire);
    wait_until(None, || CLOSED.load(Ordering::Acquire) != seen || !full())
}

/// Waits until a connection closes, or until `timeout`, for a server that is
/// out of descriptors, though it has fewer connections than it may; gives
/// `false` when cancelled.
pub fn wait_for_a_close(timeout: Duration) -> bool {
    let seen = CLOSED.load(Ordering::Acquire);
    wait_until(Some(timeout), || CLOSED.load(Ordering::Acquire) != seen)
}

/// Waits until `timeout` or until `room`, which is asked each time a connection
/// closes.
fn wait_until(timeout: Option<Duration>, mut room: impl FnMut() -> bool) -> bool {
    let Some(waker) = Waker::current() else {
        if !room() {
            std::thread::sleep(Duration::from_millis(10));
        }
        return true;
    };
    let key = NEXT.fetch_add(1, Ordering::Relaxed);
    lock(&ROOM).waiting.push((key, waker));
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
    lock(&ROOM).waiting.retain(|(k, _)| *k != key);
    if let Some(alarm) = alarm {
        alarm.stop();
        *lock(&sleeper) = None;
    }
    woken
}

fn now() -> u64 {
    (clock() - epoch()).as_nanos() as u64 + 1
}

/// An open HTTP connection, which may be asked to close while it waits for a
/// request ([`place`]): registered once, as it is accepted, so a wait costs
/// a store or two. It is idle from then on, whenever its task first runs:
/// under load tasks start out of order, and the newest connection must not
/// look like the oldest.
pub struct Idle {
    key: u64,
    state: Arc<IdleState>,
    /// `None` once it lingers without one.
    slot: Cell<Option<Slot>>,
    last: Cell<bool>,
    /// Since when its place is wanted while requests that had come were
    /// answered.
    wanted: Cell<Option<Instant>>,
    /// Ends the server's wait for one that closes after its answer.
    late: Cell<Option<crate::reactor::Alarm>>,
}

/// Registers a connection just accepted, which has `slot`; its waits run in
/// `cancel`.
pub fn idle(mut slot: Slot, cancel: Cancel) -> Idle {
    let key = NEXT.fetch_add(1, Ordering::Relaxed);
    let state = Arc::new(IdleState {
        since: AtomicU64::new(now()),
        cancel,
    });
    slot.state = Some(state.clone());
    lock(&IDLE).push((key, state.clone()));
    one_more_idle();
    Idle {
        key,
        state,
        slot: Cell::new(Some(slot)),
        last: Cell::new(false),
        wanted: Cell::new(None),
        late: Cell::new(None),
    }
}

/// Has a server that found no idle connection look again. One that did waits
/// until that one has been idle for [`PATIENCE`], which it will be first.
fn one_more_idle() {
    if WANTED.load(Ordering::SeqCst) > 0 {
        let mut room = lock(&ROOM);
        if std::mem::take(&mut room.looking) {
            room.wake();
        }
    }
}

impl Idle {
    /// Runs `wait`, for the next request, as an idle connection. It was asked
    /// to close when it is [`Idle::asked`] after that, also when `wait` got
    /// something.
    pub fn wait<T>(&self, wait: impl FnOnce() -> T) -> T {
        self.begin();
        let result = self.scope().run(wait);
        self.end();
        result
    }

    /// The scope of the waits for a request, cancelled when the connection is
    /// asked to close.
    pub fn scope(&self) -> &Cancel {
        &self.state.cancel
    }

    /// The connection waits for a request from now on, unless it did.
    pub fn begin(&self) {
        // The first wait keeps the time the connection was accepted.
        let began =
            (self.state.since).compare_exchange(BUSY, now(), Ordering::SeqCst, Ordering::Relaxed);
        if began.is_ok() {
            one_more_idle();
        }
    }

    /// The connection has a request, unless it was asked to close before.
    pub fn end(&self) {
        let since = self.state.since.load(Ordering::Relaxed);
        if since != LEAVING {
            // Fails when it is being asked to.
            let _ = (self.state.since).compare_exchange(
                since,
                BUSY,
                Ordering::SeqCst,
                Ordering::Relaxed,
            );
        }
    }

    /// Whether the connection was asked to close.
    pub fn asked(&self) -> bool {
        self.state.since.load(Ordering::Relaxed) == LEAVING
    }

    /// The connection was asked to close, but has a request: the server asks
    /// another, and this one closes after its answer.
    pub fn stay(&self) {
        self.last.set(true);
        let mut room = lock(&ROOM);
        room.settle(&self.state);
        room.wake();
    }

    /// Whether the connection was told to close after an answer.
    pub fn is_last(&self) -> bool {
        self.last.get()
    }

    /// [`Idle::closes`] for a connection whose client may have sent the next
    /// requests already, which `more` says: those are answered first. A
    /// client that never stops sending is told in the end ([`QUEUED`]).
    pub fn closes_unless(&self, more: impl FnOnce() -> bool) -> bool {
        // Mostly no server waits, and then there is nothing to look for.
        if !self.last.get() && WANTED.load(Ordering::Relaxed) == 0 {
            self.wanted.set(None);
            return false;
        }
        let since = self.wanted.get().unwrap_or_else(clock);
        self.wanted.set(Some(since));
        if clock() - since < QUEUED && more() {
            return false;
        }
        self.closes()
    }

    /// Whether the connection is to close after the answer it is about to
    /// give: also when a server waits for a place, and none closes for it
    /// yet. Told so with the answer, the client loses no request that it
    /// sends next, as it could if the connection were asked once it is idle.
    pub fn closes(&self) -> bool {
        if self.last.get() || WANTED.load(Ordering::Relaxed) == 0 {
            return self.last.get();
        }
        let mut room = lock(&ROOM);
        if room.leaving >= WANTED.load(Ordering::Relaxed) {
            return false;
        }
        room.leaving += 1;
        self.state.since.store(LEAVING, Ordering::Relaxed);
        drop(room);
        self.last.set(true);
        // The answer may be a long one, or its client a slow one.
        let state = self.state.clone();
        self.late.set(Some(crate::reactor::after(PATIENCE, move || {
            let mut room = lock(&ROOM);
            if room.settle(&state) {
                room.wake();
            }
        })));
        true
    }

    /// The connection has said all it will, and only waits for the client to
    /// have read it. Its place is free from now on: the reserve has room for
    /// some that keep a descriptor for that while, and a new connection need
    /// not wait for a client that is slow to go. The others keep their place.
    /// Gives whether it is free.
    pub fn lingers(&self) -> bool {
        let free = LINGERING.fetch_add(1, Ordering::Relaxed) < lingerers();
        match free {
            true => _ = self.slot.take(),
            false => _ = LINGERING.fetch_sub(1, Ordering::Relaxed),
        }
        free
    }
}

impl Drop for Idle {
    fn drop(&mut self) {
        // No server asks it after this, and then its place is free.
        lock(&IDLE).retain(|(k, _)| *k != self.key);
        if self.slot.take().is_none() {
            LINGERING.fetch_sub(1, Ordering::Relaxed);
        }
        if let Some(late) = self.late.take() {
            late.stop();
        }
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
