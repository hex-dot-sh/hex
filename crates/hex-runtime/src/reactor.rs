//! Waiting for io and time without blocking a worker (overview,
//! Concurrency; D43, T66).
//!
//! One reactor thread runs `mio`'s poll (epoll on Linux, kqueue on macOS)
//! and the timers. A task that would block registers its waker and parks;
//! the reactor wakes it when the socket is ready or the time has come, and
//! the scheduler runs it again on any worker.
//!
//! `mio` reports readiness when it changes, so a task reads or writes
//! until the call says `WouldBlock`, then waits with
//! [`Registration::wait_readable`] or [`Registration::wait_writable`]. A
//! readiness that came first is remembered, so it is never lost.

use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::io;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use crate::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use crate::sync::mio::{self, event::Source, Events, Interest, Poll, Registry, Token};
use crate::sync::{now, statics, HashMap, Mutex, MutexGuard};
use crate::task::{self, park, Waker};
use crate::value::abi;

/// The token of the reactor's own waker, which interrupts its poll when a
/// timer is added.
const WAKE: Token = Token(usize::MAX);

/// What one registered source is ready for, and who waits for it.
#[derive(Default)]
struct Ready {
    readable: bool,
    writable: bool,
    /// The other side has ended what it sends, or the source failed: the
    /// reactor says so once, so after that there is nothing to wait for.
    closed: bool,
    reader: Option<Waker>,
    writer: Option<Waker>,
    /// A timer will say that it is writable ([`Registration::writable_soon`]).
    soon: bool,
    /// How long that timer took, in milliseconds, since the system itself
    /// last said so.
    pause: u8,
}

/// The action an [`after`] timer runs on the reactor thread.
type Action = Box<dyn FnOnce() + Send>;

struct Timer {
    fired: AtomicBool,
    /// Taken under this lock, so a sleeping task that stops early can make
    /// sure it is not woken after it has gone on (and perhaps ended).
    waker: Mutex<Option<Waker>>,
    action: Mutex<Option<Action>>,
}

struct Reactor {
    registry: Registry,
    wake: mio::Waker,
    /// By token; `None` once dropped, until the token is used again.
    sources: Mutex<Vec<Option<Arc<Mutex<Ready>>>>>,
    free: Mutex<Vec<usize>>,
    /// The timers, in shards by number: every wait of every connection
    /// adds one and stops it, so one lock for all of them is fought over
    /// (T456).
    timers: [Mutex<Timers>; SHARDS],
    /// When the reactor's poll ends at the latest, in nanoseconds since
    /// `epoch`; [`u64::MAX`] when no timer is due, 0 while it looks.
    next: AtomicU64,
    epoch: Instant,
}

/// The longest one poll lasts, after which the reactor looks again: kqueue
/// refuses a time of hundreds of years, which `Task.timeout` may ask for.
const LONGEST: Duration = Duration::from_secs(24 * 60 * 60);

/// How many shards the timers are in.
const SHARDS: usize = if cfg!(feature = "loom") { 2 } else { 16 };

impl Reactor {
    /// The shard of timer `id`.
    fn shard(&self, id: u64) -> &Mutex<Timers> {
        &self.timers[id as usize % SHARDS]
    }

    /// `at` in nanoseconds since `epoch`.
    fn nanos(&self, at: Instant) -> u64 {
        at.saturating_duration_since(self.epoch).as_nanos() as u64
    }
}

#[derive(Default)]
struct Timers {
    /// When each timer fires, by its number.
    due: BinaryHeap<Reverse<(Instant, u64)>>,
    pending: HashMap<u64, Arc<Timer>>,
}

statics! {
    static REACTOR: OnceLock<Reactor> = OnceLock::new();
    static NEXT_TIMER: AtomicU64 = AtomicU64::new(0);
}

/// What the reactor takes from the system.
type Parts = (Poll, Registry, mio::Waker);

fn parts() -> io::Result<Parts> {
    let poll = Poll::new()?;
    let registry = poll.registry().try_clone()?;
    let wake = mio::Waker::new(poll.registry(), WAKE)?;
    Ok((poll, registry, wake))
}

/// [`parts`] as [`prepare`] made them, until the reactor starts.
#[cfg(not(feature = "loom"))]
static PREPARED: std::sync::Mutex<Option<Parts>> = std::sync::Mutex::new(None);

/// Has what the reactor needs before the program opens anything: one that has
/// all the files open that it may could else not wait, and `Task.sleep` has
/// no way to say so. The thread starts when something waits.
#[cfg(not(feature = "loom"))]
pub fn prepare() {
    *PREPARED.lock().unwrap_or_else(|e| e.into_inner()) = parts().ok();
}

/// The reactor, started the first time.
fn reactor() -> &'static Reactor {
    REACTOR.get_or_init(|| {
        #[cfg(not(feature = "loom"))]
        let prepared = PREPARED.lock().unwrap_or_else(|e| e.into_inner()).take();
        #[cfg(feature = "loom")]
        let prepared: Option<Parts> = None;
        let made = prepared.map_or_else(parts, Ok);
        let (poll, registry, wake) = made.unwrap_or_else(|e| cannot("wait for events", &e));
        start(poll);
        Reactor {
            registry,
            wake,
            sources: Mutex::new(Vec::new()),
            free: Mutex::new(Vec::new()),
            timers: std::array::from_fn(|_| Mutex::new(Timers::default())),
            next: AtomicU64::new(0),
            epoch: now(),
        }
    })
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

#[cfg(not(feature = "loom"))]
fn start(poll: Poll) {
    std::thread::Builder::new()
        .name("hex-reactor".to_string())
        .spawn(move || run(poll))
        .unwrap_or_else(|e| cannot("start the thread that waits for events", &e));
}

/// Ends the program, as when the scheduler cannot start.
fn cannot<T>(what: &str, e: &io::Error) -> T {
    crate::io::write_stderr(format!("hex: cannot {what}: {e}\n").as_bytes());
    std::process::exit(1)
}

#[cfg(feature = "loom")]
std::thread_local! {
    /// The poll of a model's reactor, which the model's threads run.
    static POLL: std::cell::RefCell<Option<Poll>> = const { std::cell::RefCell::new(None) };
}

#[cfg(feature = "loom")]
fn start(poll: Poll) {
    POLL.set(Some(poll));
}

/// The reactor thread: polls for readiness until the next timer is due.
#[cfg(not(feature = "loom"))]
fn run(mut poll: Poll) {
    let mut events = Events::with_capacity(256);
    loop {
        round(&mut poll, &mut events);
    }
}

/// One poll, and what comes of it.
#[cfg_attr(not(feature = "loom"), inline(always))]
fn round(poll: &mut Poll, events: &mut Events) {
    {
        let reactor = reactor();
        // While it looks, `next` is 0, so a timer added meanwhile wakes
        // it: either it is seen here, or it was added after its shard was
        // looked at, and then sees `next` as 0 or as what is stored below.
        reactor.next.store(0, Ordering::SeqCst);
        let first = reactor
            .timers
            .iter()
            .filter_map(|timers| lock(timers).due.peek().map(|Reverse((at, _))| *at))
            .min()
            .map(|at| at.min(now() + LONGEST));
        reactor.next.store(
            first.map_or(u64::MAX, |at| reactor.nanos(at).max(1)),
            Ordering::SeqCst,
        );
        let timeout = first.map(|at| at.saturating_duration_since(now()));
        if let Err(error) = poll.poll(events, timeout) {
            if error.kind() != io::ErrorKind::Interrupted {
                crate::panic::panic_message(&format!("the io poll failed: {error}"), None);
            }
        }
        // The sources of all the events, under one lock of the table (T89).
        let found: Vec<_> = {
            let sources = lock(&reactor.sources);
            (&*events)
                .into_iter()
                .filter(|event| event.token() != WAKE)
                .filter_map(|event| {
                    let ready = sources.get(event.token().0).and_then(Option::clone)?;
                    Some((event, ready))
                })
                .collect()
        };
        for (event, ready) in found {
            // The tasks are woken under the lock, which each takes before it
            // goes on: it cannot see that the source is ready, end and be
            // freed while this still wakes it (D421), as with a timer.
            let mut ready = lock(&ready);
            let (mut reader, mut writer) = (None, None);
            if event.is_readable() || event.is_read_closed() || event.is_error() {
                ready.readable = true;
                ready.closed |= event.is_read_closed() || event.is_error();
                reader = ready.reader.take();
            }
            if event.is_writable() || event.is_write_closed() || event.is_error() {
                ready.writable = true;
                ready.pause = 0;
                writer = ready.writer.take();
            }
            for waker in [reader, writer].into_iter().flatten() {
                waker.wake();
            }
        }
        fire_due(reactor);
    }
}

fn fire_due(reactor: &Reactor) {
    let now = now();
    let mut fired = Vec::new();
    for timers in &reactor.timers {
        let mut timers = lock(timers);
        while let Some(Reverse((at, id))) = timers.due.peek().copied() {
            if at > now {
                break;
            }
            timers.due.pop();
            if let Some(timer) = timers.pending.remove(&id) {
                fired.push(timer);
            }
        }
    }
    for timer in fired {
        {
            // Under the waker's lock, which a sleeping task takes before it
            // goes on (R8): it cannot see the timer fired, end and be freed
            // while this still wakes it.
            let mut waker = lock(&timer.waker);
            timer.fired.store(true, Ordering::Release);
            if let Some(waker) = waker.take() {
                waker.wake();
            }
        }
        let action = lock(&timer.action).take();
        if let Some(action) = action {
            action();
        }
    }
}

/// Adds a timer that fires at `at`, and wakes the reactor when
/// its poll may be waiting for a later one.
fn add_timer(at: Instant, timer: Arc<Timer>) -> u64 {
    let reactor = reactor();
    let id = NEXT_TIMER.fetch_add(1, Ordering::Relaxed);
    {
        let mut timers = lock(reactor.shard(id));
        timers.due.push(Reverse((at, id)));
        timers.pending.insert(id, timer);
    }
    // The reactor sleeps until `next` at the latest, so only a timer before
    // it needs a wake: a server's waits, each one many seconds away, would
    // otherwise wake it once a request (T456).
    let next = reactor.next.load(Ordering::SeqCst);
    if next == 0 || reactor.nanos(at) < next {
        let _ = reactor.wake.wake();
    }
    id
}

/// Takes a timer that has not fired out of the reactor. Its entry in
/// `due` stays until its time; when those of stopped timers are most of
/// the heap, they are dropped (R13): a server's waits each add an entry
/// an hour away, which would otherwise grow with every connection.
fn remove_timer(id: u64) -> Option<Arc<Timer>> {
    let mut timers = lock(reactor().shard(id));
    let timer = timers.pending.remove(&id);
    let Timers { due, pending } = &mut *timers;
    if due.len() > 2 * pending.len() + 64 {
        due.retain(|Reverse((_, id))| pending.contains_key(id));
    }
    timer
}

/// A timer started by [`after`].
pub struct Alarm {
    id: u64,
}

/// Runs `action` on the reactor thread after `duration`, unless the alarm
/// is stopped first. The action must be short and must not wait.
pub fn after(duration: Duration, action: impl FnOnce() + Send + 'static) -> Alarm {
    let when = now() + duration;
    let timer = Arc::new(Timer {
        fired: AtomicBool::new(false),
        waker: Mutex::new(None),
        action: Mutex::new(Some(Box::new(action))),
    });
    Alarm {
        id: add_timer(when, timer),
    }
}

impl Alarm {
    /// Stops the alarm. Its action may have run already, or be running.
    pub fn stop(self) {
        remove_timer(self.id);
    }
}

/// Waits `duration`: a task parks and lets others run; a plain thread
/// sleeps.
pub fn sleep(duration: Duration) {
    sleep_unless_cancelled(duration, false);
}

/// Waits `duration`, like [`sleep`]; with `cancellable`, a task stops
/// waiting when it is cancelled (T69). Gives whether it stopped early.
pub fn sleep_unless_cancelled(duration: Duration, cancellable: bool) -> bool {
    if !task::can_park() {
        std::thread::sleep(duration);
        return false;
    }
    let timer = Arc::new(Timer {
        fired: AtomicBool::new(false),
        waker: Mutex::new(Waker::current()),
        action: Mutex::new(None),
    });
    let id = add_timer(now() + duration, timer.clone());
    let fired = || timer.fired.load(Ordering::Acquire);
    let stopped = if cancellable {
        !crate::scope::park_until(fired)
    } else {
        while !fired() {
            park();
        }
        false
    };
    if stopped {
        remove_timer(id);
    }
    // Fired or not, the reactor must not wake this task once it goes on:
    // taking the lock waits for a wake in progress (R8).
    lock(&timer.waker).take();
    stopped
}

/// `Task.sleep(~ms)`, for the stdlib (T69): gives whether the task was
/// cancelled while it slept, as it then unwinds.
#[abi]
pub fn hex_task_sleep(ms: i64) -> bool {
    // Under `Time.withFixed` the time passes on the frozen clock (D165).
    if let Some(cancelled) = crate::clock::sleep_fixed(ms) {
        return cancelled;
    }
    sleep_unless_cancelled(Duration::from_millis(ms.max(0) as u64), true)
}

/// How a wait with a deadline ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wait {
    Ready,
    TimedOut,
    /// The task was cancelled (T69).
    Cancelled,
}

/// A source registered with the reactor; dropping it stops the reactor
/// from reporting it.
pub struct Registration {
    token: usize,
    ready: Arc<Mutex<Ready>>,
}

/// Registers `source` for `interest`. Only tasks of the scheduler may wait
/// on it.
pub fn register(source: &mut impl Source, interest: Interest) -> io::Result<Registration> {
    let reactor = reactor();
    let ready = Arc::new(Mutex::new(Ready::default()));
    let token = {
        let mut sources = lock(&reactor.sources);
        match lock(&reactor.free).pop() {
            Some(token) => {
                sources[token] = Some(ready.clone());
                token
            }
            None => {
                sources.push(Some(ready.clone()));
                sources.len() - 1
            }
        }
    };
    if let Err(error) = reactor.registry.register(source, Token(token), interest) {
        forget(token);
        return Err(error);
    }
    Ok(Registration { token, ready })
}

/// Stops reporting `source` while its registration stays, so the token is
/// not used again before the registration goes: the connection a WebSocket
/// takes a copy of (T214).
pub fn deregister_source(source: &mut impl Source) -> io::Result<()> {
    reactor().registry.deregister(source)
}

fn forget(token: usize) {
    let reactor = reactor();
    if let Some(slot) = lock(&reactor.sources).get_mut(token) {
        *slot = None;
    }
    lock(&reactor.free).push(token);
}

/// Asked by a loop that waits only when there is nothing to do, at each
/// round: someone who sends without a pause would otherwise keep the worker
/// for good, and the loop from seeing that it should end. Once the task's
/// budget is spent ([`task::charge`]) it lets the other tasks run, and gives
/// what a wait would give then: not `Ready` when the task is cancelled or
/// `deadline` has passed. Steady code goes on when it is cancelled, as at a
/// preemption point.
pub(crate) fn may_go_on(deadline: Option<Instant>) -> Wait {
    if !task::give_way() {
        Wait::Ready
    } else if crate::scope::cancelled() && !task::is_steady() {
        Wait::Cancelled
    } else if deadline.is_some_and(|d| now() >= d) {
        Wait::TimedOut
    } else {
        Wait::Ready
    }
}

/// Parks the running task until `ready` holds, until `deadline` if there is
/// one, or until the task is cancelled (T69), whichever comes first. What
/// makes `ready` hold wakes the task, as for [`crate::scope::park_until`].
pub(crate) fn park_until(deadline: Option<Instant>, mut ready: impl FnMut() -> bool) -> Wait {
    let Some(deadline) = deadline else {
        return match crate::scope::park_until(ready) {
            true => Wait::Ready,
            false => Wait::Cancelled,
        };
    };
    let timer = Arc::new(Timer {
        fired: AtomicBool::new(false),
        waker: Mutex::new(Waker::current()),
        action: Mutex::new(None),
    });
    let id = add_timer(deadline, timer.clone());
    let mut is_ready = false;
    let woken = crate::scope::park_until(|| {
        is_ready = ready();
        is_ready || timer.fired.load(Ordering::Acquire)
    });
    remove_timer(id);
    // As in `sleep_unless_cancelled`: no wake once the task goes on.
    lock(&timer.waker).take();
    match (woken, is_ready) {
        (_, true) => Wait::Ready,
        (true, false) => Wait::TimedOut,
        (false, false) => Wait::Cancelled,
    }
}

impl Registration {
    /// Waits until the source may be readable. Call it after a read said
    /// `WouldBlock`, then read again.
    pub fn wait_readable(&self) {
        self.wait(true);
    }

    /// Waits until the source may be writable, as [`wait_readable`] does
    /// for reading.
    ///
    /// [`wait_readable`]: Registration::wait_readable
    pub fn wait_writable(&self) {
        self.wait(false);
    }

    fn wait(&self, read: bool) {
        loop {
            {
                let mut ready = lock(&self.ready);
                let flag = if read {
                    &mut ready.readable
                } else {
                    &mut ready.writable
                };
                if std::mem::take(flag) {
                    return;
                }
                let waker = Waker::current();
                if read {
                    ready.reader = waker;
                } else {
                    ready.writer = waker;
                }
            }
            if !task::can_park() {
                // Not a scheduler's task: nothing would wake this thread.
                std::thread::sleep(Duration::from_millis(1));
            } else {
                park();
            }
        }
    }

    /// Waits until the source may be readable, until `deadline`, or until
    /// the task is cancelled (T69), whichever comes first (T73).
    pub fn wait_readable_until(&self, deadline: Instant) -> Wait {
        self.wait_until(true, deadline)
    }

    /// As [`Registration::wait_readable_until`], for writing.
    pub fn wait_writable_until(&self, deadline: Instant) -> Wait {
        self.wait_until(false, deadline)
    }

    /// Whether the other side has ended what it sends, or the source
    /// failed: a wait for more would be one for nothing.
    pub fn closed(&self) -> bool {
        lock(&self.ready).closed
    }

    fn wait_until(&self, read: bool, deadline: Instant) -> Wait {
        if now() >= deadline {
            // The time is up: no timer, and no trip through the reactor.
            let ready = self.poll_ready(read);
            self.forget_waiter(read);
            return match ready {
                true => Wait::Ready,
                false => Wait::TimedOut,
            };
        }
        if !task::can_park() {
            // Not a scheduler's task: nothing would wake this thread.
            loop {
                if self.poll_ready(read) {
                    return Wait::Ready;
                }
                if now() >= deadline {
                    return Wait::TimedOut;
                }
                std::thread::sleep(Duration::from_millis(1));
            }
        }
        // The timer has a waker of its own. One that took the waker here
        // could take that of the wait after this one, whose own timer then
        // finds none: the task would sleep for good.
        let wait = park_until(Some(deadline), || self.poll_ready(read));
        self.forget_waiter(read);
        wait
    }

    /// Waits until the source may be readable or writable, whichever is
    /// first, for a task that does both: it tries both before it waits again.
    pub fn wait_any_until(&self, deadline: Option<Instant>) -> Wait {
        let wait = park_until(deadline, || {
            let readable = self.poll_ready(true);
            self.poll_ready(false) || readable
        });
        self.forget_waiters();
        wait
    }

    /// For a future (D84): takes the readiness that came since the last
    /// wait, or else leaves the running task to be woken when it comes.
    /// Gives whether the source may be ready now.
    pub fn poll_ready(&self, read: bool) -> bool {
        let mut ready = lock(&self.ready);
        let flag = if read {
            &mut ready.readable
        } else {
            &mut ready.writable
        };
        if std::mem::take(flag) {
            return true;
        }
        let waker = Waker::current();
        if read {
            ready.reader = waker;
        } else {
            ready.writer = waker;
        }
        false
    }

    /// Reports the source as writable after a moment, for a write that
    /// failed for a reason of which no event tells that it is over: after a
    /// millisecond, and then twice as long each time up to 32. With many that
    /// wait, a try of each every millisecond took a core and more (D488).
    pub(crate) fn writable_soon(&self) {
        let pause = {
            let mut ready = lock(&self.ready);
            if std::mem::replace(&mut ready.soon, true) {
                return;
            }
            ready.pause = (ready.pause * 2).clamp(1, 32);
            Duration::from_millis(ready.pause.into())
        };
        let ready = self.ready.clone();
        // Left running: it holds no task, only who waits by then.
        let _alarm = after(pause, move || {
            // Woken under the lock, as for an event.
            let mut ready = lock(&ready);
            ready.soon = false;
            ready.writable = true;
            if let Some(waker) = ready.writer.take() {
                waker.wake();
            }
        });
    }

    /// Wakes no task left by [`Registration::poll_ready`] from now on: the
    /// task goes on without this source, and may end.
    pub fn forget_waiters(&self) {
        self.forget_waiter(true);
        self.forget_waiter(false);
    }

    fn forget_waiter(&self, read: bool) {
        let mut ready = lock(&self.ready);
        if read {
            ready.reader = None;
        } else {
            ready.writer = None;
        }
    }

    /// Stops reporting `source`, which this registration was made for.
    pub fn deregister(self, source: &mut impl Source) -> io::Result<()> {
        reactor().registry.deregister(source)
    }
}

impl Drop for Registration {
    fn drop(&mut self) {
        let mut ready = lock(&self.ready);
        ready.reader = None;
        ready.writer = None;
        drop(ready);
        forget(self.token);
    }
}

#[cfg(all(test, feature = "loom"))]
#[path = "models/reactor.rs"]
pub(crate) mod models;

#[cfg(all(test, not(feature = "loom")))]
mod tests {
    use super::*;

    #[test]
    #[cfg(unix)]
    fn a_task_does_not_go_on_while_its_source_wakes_it() {
        // D421: the reactor took the waker, let the lock go and then woke
        // the task, which a cancellation could make go on in between: it
        // ended, and the wake wrote to the freed task.
        use crate::task::slow_wake;
        use std::io::Write;
        let _test = slow_wake::test();
        let cancel = crate::scope::Cancel::default();
        let (mut sender, mut receiver) = mio::unix::pipe::new().unwrap();
        let scope = cancel.clone();
        crate::sched::run(2, move || {
            let registration = register(&mut receiver, Interest::READABLE).unwrap();
            slow_wake::next();
            std::thread::spawn(move || {
                sender.write_all(b"x").unwrap();
                slow_wake::until_waking();
                cancel.cancel();
            });
            let deadline = Instant::now() + Duration::from_secs(60);
            scope.run(|| registration.wait_readable_until(deadline));
            slow_wake::over();
        })
        .unwrap();
        assert!(!slow_wake::went_on());
    }

    #[test]
    fn timers_fire_in_time_whether_or_not_they_wake_the_reactor() {
        // T456: a timer wakes the reactor only when it is before the time
        // its poll ends. One an hour away keeps it asleep; one before that
        // must wake it, and one after a sooner timer must still fire once
        // the reactor wakes for the sooner one, in whichever shard.
        let far = after(Duration::from_secs(3600), || {});
        let start = Instant::now();
        let fired: Vec<Arc<AtomicBool>> =
            (0..40).map(|_| Arc::new(AtomicBool::new(false))).collect();
        for (i, flag) in fired.iter().enumerate() {
            let flag = flag.clone();
            // Later ones first, then sooner ones: some wake the reactor and
            // some do not.
            let ms = if i % 2 == 0 {
                120 - i as u64
            } else {
                20 + i as u64
            };
            // Left running: an alarm that is dropped still fires.
            let _alarm = after(Duration::from_millis(ms), move || {
                flag.store(true, Ordering::Release)
            });
        }
        while !fired.iter().all(|f| f.load(Ordering::Acquire)) {
            assert!(
                start.elapsed() < Duration::from_secs(5),
                "{} of 40 timers fired",
                fired.iter().filter(|f| f.load(Ordering::Acquire)).count()
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        far.stop();
    }

    #[test]
    fn stopped_timers_do_not_pile_up() {
        // R13: each wait of a server adds a timer an hour away and stops it
        // when the socket is ready. Their entries leave the heap before
        // their time, so it stays as small as the timers still pending.
        for _ in 0..10_000 {
            after(Duration::from_secs(3600), || {}).stop();
        }
        for timers in &reactor().timers {
            let timers = lock(timers);
            assert!(
                timers.due.len() <= 2 * timers.pending.len() + 128,
                "{} entries for {} timers",
                timers.due.len(),
                timers.pending.len()
            );
        }
    }
}
