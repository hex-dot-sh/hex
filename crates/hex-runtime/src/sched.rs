//! The M:N scheduler (overview, Concurrency; D41, T64, T89).
//!
//! One worker thread per core runs tasks (see [`crate::task`]). There are
//! three [`Lane`]s of tasks, and a queue holds those of one only (D483):
//!
//! - Those that were **woken** and have run for less than [`TURN`] since. A
//!   task woken by a worker goes to that worker's slot (`Slot::next`, Go's
//!   `runnext`, D321), from there to its deque `woken` when it wakes one more,
//!   and to the shared injector when that is long. One woken by another thread
//!   (the reactor, a timer) goes to the injector.
//! - The **new** ones, which have not waited yet: a worker keeps those its
//!   tasks start in a deque of its own (`crossbeam-deque`, D66).
//! - Those that compute for long, which ran for [`TURN`] since they last
//!   waited: the shared queue `spent`.
//!
//! Each worker counts the time that the tasks of each lane took, and takes
//! the next one from the lane that had the least ([`Order`], D480), then
//! steals from another worker's deques, then sleeps until a task is queued.
//! A woken task runs for a moment and waits again, so its lane has had the
//! least nearly always: it waits for the turn of the running task, not until
//! thousands of new ones have run, nor until each that computes has had its
//! turn (T69, D477). When all three have tasks that take long, each gets a
//! third of the time. [`run`] returns when every task has finished.
//!
//! A worker in a long call or a long step runs none for a while: the
//! monitor, below, moves the woken tasks it has to the injector, and its new
//! ones to one more shared queue, `given` (D481, D482). Each of the two
//! shared queues is taken from by turns with the worker's own deque of that
//! lane, and one task at a time: a worker that took several would have them
//! given away again, behind all others, whenever the first of them took long,
//! and some never ran (D483). So a task is moved once at most before it runs.
//!
//! A turn ends as the task's budget does, or its time ([`crate::task`]): the
//! budget is a moment, so beside tasks that run for longer at a time, such as
//! those that hash passwords, a turn goes on for half as long as theirs, up to
//! [`TURN`] (D484).
//! The task looks at the clock only between two pieces of its budget, and a
//! round of its loop may be a call that goes over a long text: so the
//! monitor, below, takes the budget of each task that runs for longer than
//! [`TURN`], which then looks at its next round (D480).
//!
//! A slot holds one task, which only its worker runs: a task that wakes
//! another and then waits, as one end of a channel or the holder of a
//! `Shared` lock does, hands its worker to the task it woke, with no
//! other thread woken and no queue touched. Filling the slot wakes no
//! worker; the task it held before goes to the worker's deque of woken ones,
//! where it can be stolen, or to the injector when that is long. At most
//! [`NEXT_MAX`] tasks in a row come from the slot, and for no longer than
//! [`TURN`], so two tasks that keep waking each other do not starve the
//! others: the next one goes to the injector. Before a blocking call, and
//! when a spare takes over the worker, the slot is emptied into a queue
//! that other workers see.
//!
//! Queueing and taking need no lock (T89). A worker with nothing to do
//! first searches for [`SEARCH`], unless another one does, and then sleeps
//! on a condition variable. A push wakes a sleeper only when no worker
//! searches, and the woken one searches in turn: so many tasks queued one
//! after the other wake one worker, not one each. The worker that stops
//! searching because it found a task wakes the next one when more wait, as
//! in Go and tokio.
//!
//! No wake is lost: a push counts in `queued`, then looks at `searching`
//! and `sleepers`; a searcher that gives up counts itself out of
//! `searching`, then into `sleepers`, then looks at `queued`. All of it is
//! sequentially consistent, so one of the two sees the other.
//!
//! A task moves between threads only when it switches, at a yield, a park
//! or a preemption point (D30).
//!
//! A worker makes its task's blocking calls itself, on its own stack
//! ([`crate::blocking`], D130), and runs no other task meanwhile. A
//! monitor thread, started with the first such call, looks at the workers
//! now and then, as Go's `sysmon` does: when one has stayed in the same
//! call since the last look while tasks wait and no worker is idle, a
//! spare worker runs in its place, and the worker waits as a spare itself
//! once its call returns. So as many workers as the scheduler was given
//! run tasks, whatever calls are in progress. With [`CALLS`] spares at
//! work, a new call waits until one of the long calls returns. The monitor
//! also starts with the first task that `main` starts and with the first
//! time limit, and rests while nothing runs.

use std::any::Any;
use std::cell::RefCell;
use std::io;
use std::panic::resume_unwind;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::reactor::Wait;
use crate::rest::Looks;
use crate::sync::atomic::{AtomicBool, AtomicPtr, AtomicU64, AtomicUsize, Ordering};
use crate::sync::deque::{Injector, Steal, Stealer, Worker};
use crate::sync::{locals, Builder, Condvar, Mutex};
use crate::system::ticks;
use crate::task::{begin_turn, new_task, resume, state, Call, Task, Waker, TURN};
#[cfg(not(feature = "loom"))]
use crate::task::{no_stack_goes, TaskHeader};

/// The most tasks a worker takes from its slot in a row before the others
/// go first (D321 (b1)).
const NEXT_MAX: u32 = 61;

/// How much longer than those of the other lanes a worker's new tasks run,
/// in nanoseconds, before it looks at the others: so quick tasks do not
/// each pay for a look at the queues that every worker uses.
const AHEAD: u64 = 50_000;

/// A worker's deque of woken tasks with more than this is long: the next goes
/// to the injector, for all workers.
const LONG: usize = 64;

/// The most spare workers, and so the most long blocking calls in
/// progress before a new call waits its turn.
const CALLS: usize = if cfg!(feature = "loom") { 1 } else { 16 };

/// How long a worker with nothing to do looks for a task before it sleeps, in
/// nanoseconds: about what it costs to put a thread to sleep and wake it
/// again.
const SEARCH: u64 = 20_000;

/// How long the monitor sleeps between two looks at first and after it
/// put a spare to work, and at most, once it has had nothing to do for a
/// while.
const LOOK: Duration = Duration::from_micros(50);
const LOOK_SLOWEST: Duration = Duration::from_millis(10);

/// After how many looks that found nothing running the monitor rests, until
/// a task is queued or woken ([`crate::rest`]).
const LOOKS_TO_REST: u32 = 100;

/// In a worker's [`Slot`]: a spare worker runs in its place.
const REPLACED: u64 = u64::MAX;

/// The blocking call a worker is in: 0 for none, [`REPLACED`], or the
/// number of the call, which the worker counts from 1. And the task it
/// runs, and the one after that. On a cache line of its own: its worker
/// writes it for every call and every task.
#[repr(align(128))]
struct Slot {
    call: AtomicU64,
    /// The task the worker woke last, which it runs next: null for none. Not
    /// counted in `queued`: the worker runs it before it could sleep, or
    /// another thread takes it that queues it ([`Shared::give_away`]).
    next: AtomicPtr<Task>,
    /// The header of the task that runs on the worker, null while none does,
    /// and when its turn began ([`ticks`]).
    #[cfg(not(feature = "loom"))]
    running: std::sync::atomic::AtomicPtr<TaskHeader>,
    #[cfg(not(feature = "loom"))]
    since: AtomicU64,
}

impl Slot {
    fn new() -> Slot {
        Slot {
            call: AtomicU64::new(0),
            next: AtomicPtr::new(std::ptr::null_mut()),
            #[cfg(not(feature = "loom"))]
            running: std::sync::atomic::AtomicPtr::new(std::ptr::null_mut()),
            #[cfg(not(feature = "loom"))]
            since: AtomicU64::new(0),
        }
    }

    /// Takes the task the worker would run next, if any; null for none.
    #[inline]
    fn take_next(&self) -> *mut Task {
        // Mostly there is none. Only the worker puts one here, so it sees
        // its own; another thread that does not see it yet looks again.
        if self.next.load(Ordering::Relaxed).is_null() {
            return std::ptr::null_mut();
        }
        self.next.swap(std::ptr::null_mut(), Ordering::AcqRel)
    }

    /// Runs `task` on this worker until it switches back.
    ///
    /// # Safety
    ///
    /// `task` is runnable, and only this worker took it.
    unsafe fn run(&self, task: *mut Task) -> u8 {
        // SAFETY: as the caller promises.
        let task = unsafe { &mut *task };
        #[cfg(not(feature = "loom"))]
        {
            self.since.store(task.turn.since, Ordering::Relaxed);
            self.running.store(task.stack.header(), Ordering::Release);
        }
        // SAFETY: as the caller promises.
        let left = unsafe { resume(task) };
        // Before the task goes to a queue, or its stack to another task.
        #[cfg(not(feature = "loom"))]
        self.running.store(std::ptr::null_mut(), Ordering::Release);
        left
    }
}

/// The workers that wait until one is wanted in place of a worker in a
/// long call.
struct Spares {
    /// Workers waiting.
    parked: usize,
    /// How many of them the monitor has asked to work again.
    wanted: usize,
    /// The deques, with their slots, of the spare workers no thread runs
    /// yet.
    unused: Vec<(usize, Deques)>,
}

/// A task in a queue; only one worker runs it at a time.
struct Queued(*mut Task);

// SAFETY: a queued task is not running, and is handed between threads
// through the queues, which synchronize.
unsafe impl Send for Queued {}

/// The deques of a worker: one for each lane whose tasks it may keep.
struct Deques {
    /// The tasks that its tasks woke.
    woken: Worker<Queued>,
    /// The new ones that its tasks started.
    new: Worker<Queued>,
}

impl Deques {
    fn new() -> Deques {
        Deques {
            woken: Worker::new_fifo(),
            new: Worker::new_fifo(),
        }
    }

    fn stealers(&self) -> Stealers {
        Stealers {
            woken: self.woken.stealer(),
            new: self.new.stealer(),
        }
    }
}

/// For stealing from a worker's [`Deques`].
struct Stealers {
    woken: Stealer<Queued>,
    new: Stealer<Queued>,
}

/// What the workers of one [`run`] share.
pub(crate) struct Shared {
    /// The tasks that were woken, but for those in a worker's deque.
    injector: Injector<Queued>,
    /// Those that compute for long.
    spent: Injector<Queued>,
    /// New ones of a worker that runs none for a while
    /// ([`Shared::give_away`]).
    given: Injector<Queued>,
    /// For stealing from each worker's deques: the workers', then the
    /// spares'.
    stealers: Vec<Stealers>,
    /// How many of them belong to a thread: the workers, and the spares
    /// started so far, which take the deques in order.
    threads: AtomicUsize,
    /// Tasks in some queue, so a worker knows whether to sleep.
    queued: AtomicUsize,
    /// Workers asleep, or about to be.
    sleepers: AtomicUsize,
    /// Tasks not finished; [`run`] ends at zero.
    live: AtomicUsize,
    /// Workers that look for a task, and the one a push has just woken to
    /// do so.
    searching: AtomicUsize,
    /// How many of `sleepers` a push has woken that have not run yet.
    sleep: Mutex<usize>,
    wakeup: Condvar,
    stop: AtomicBool,
    /// The first Rust panic in a task, raised by [`run`].
    panic: Mutex<Option<Box<dyn Any + Send>>>,
    /// The call each worker is in: the workers, then the spares.
    slots: Vec<Slot>,
    spares: Mutex<Spares>,
    spare_wanted: Condvar,
    /// Whether the monitor runs.
    watched: AtomicBool,
    /// The workers the monitor last found in a call that lasts, when a
    /// spare could run in their place: while there are some, a task
    /// queued with no worker idle wakes the monitor.
    stuck: AtomicUsize,
    /// Where the monitor waits between two looks; in the models it never
    /// rests, but in that of [`crate::rest`].
    looks: Looks,
    /// Whether the system gives no thread, as a test has it.
    no_threads: AtomicBool,
    /// Whether every spare is at work, in place of a worker in a long
    /// call: a task then waits before its call, in `waiting`, until one
    /// of those calls returns. Changed under the lock of `spares`.
    full: AtomicBool,
    waiting: Mutex<Vec<Waker>>,
    /// Held by the one worker that looks again at once (`work`).
    #[cfg(feature = "loom")]
    looks_again: Mutex<()>,
}

locals! {
    /// The worker this thread is: its scheduler, its own deques, and the
    /// index of its slot.
    static LOCAL: RefCell<Option<(*const Shared, Deques, usize)>> = const { RefCell::new(None) };
}

/// Where the tasks a worker runs come from.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Lane {
    /// Its slot, then its deque of woken tasks and the injector.
    Woken,
    /// Its deque of new tasks, and those that others gave away.
    New,
    /// The queue of the tasks that compute for long.
    Spent,
}

/// Which lane a worker takes its next task from.
struct Order {
    /// How long the tasks of each lane have run on it, in nanoseconds. One
    /// that had none when the worker looked has no claim on the time it did
    /// not use: it is set to that of the lane that had one.
    ran: [u64; 3],
    /// The lane of the last task, and when it was taken; `None` while the
    /// worker has no task.
    last: Option<(Lane, u64)>,
    /// How many tasks in a row it has taken from its slot, and since when.
    in_a_row: u32,
    row_since: u64,
    /// How long the tasks that took the worker's time lately ran at a time, in
    /// nanoseconds ([`Order::turn`]).
    step: u64,
    /// Whether the last task of the lanes `Woken` and `New` came from the
    /// shared queue: the next one does not, if its own deque has one.
    was_shared: [bool; 2],
}

impl Order {
    fn new() -> Order {
        Order {
            // Its new ones go first, for as long as they are ahead.
            ran: [0; 3],
            last: None,
            in_a_row: 0,
            row_since: 0,
            step: 0,
            was_shared: [false; 2],
        }
    }

    /// Before a look at the time `now`: the last task ran until then.
    fn look(&mut self, now: u64) {
        if let Some((lane, since)) = self.last.take() {
            // No more than two turns: a task may be in one call for
            // seconds, for which the others of its lane do not pay.
            let took = now.saturating_sub(since).min(2 * TURN);
            self.ran[lane as usize] += took;
            // By time and not by tasks: a thousand quick ones between two
            // that take long do not make these wait for less.
            let (before, after) = (self.step as u128, took as u128);
            let all = (2 * TURN) as u128;
            self.step = ((before * all + after * after) / (all + after)) as u64;
        }
    }

    /// How long the next task may run though its rounds are spent: half of
    /// what the others take, as it waits for all of them before it goes on.
    /// So a loop of 4 ms beside tasks that hash passwords does not wait for a
    /// hash of each of them, a hundred times over (D484); and when all only
    /// compute, turns get shorter again, and who is woken has not long to
    /// wait.
    fn turn(&self) -> u64 {
        self.step / 2
    }

    /// The lanes in the order to look at them.
    fn lanes(&self) -> [Lane; 3] {
        let mut lanes = [Lane::New, Lane::Woken, Lane::Spent];
        // Stable: of two that had as much, the first stays first.
        lanes.sort_by_key(|lane| {
            let ahead = if *lane == Lane::New { 0 } else { AHEAD };
            self.ran[*lane as usize] + ahead
        });
        lanes
    }

    /// A task of `lane` was taken at `now`, when those of `empty` had none.
    fn took(&mut self, lane: Lane, empty: &[Lane], now: u64) {
        let ran = self.ran[lane as usize];
        for other in empty {
            let other = &mut self.ran[*other as usize];
            *other = (*other).max(ran);
        }
        self.last = Some((lane, now));
    }

    /// The lane of the task that runs.
    fn lane(&self) -> Lane {
        self.last.map_or(Lane::New, |(lane, _)| lane)
    }

    /// Whether the task in the slot may run now, after those before it.
    fn slot_goes_on(&mut self, now: u64) -> bool {
        if self.in_a_row == 0 {
            self.row_since = now;
        }
        self.in_a_row += 1;
        let long = self.in_a_row > NEXT_MAX || now.saturating_sub(self.row_since) >= TURN;
        if long {
            self.in_a_row = 0;
        }
        !long
    }
}

/// What `steal` gives once it does not say to try again.
fn stolen(steal: impl Fn() -> Steal<Queued>) -> Option<Queued> {
    loop {
        match steal() {
            Steal::Success(task) => return Some(task),
            Steal::Empty => return None,
            Steal::Retry => {}
        }
    }
}

/// The next task of a lane that has a deque of the worker, `own`, and a queue
/// of all, `shared`: from each by turns while both have some. One alone, as
/// those of a batch could be given away again.
fn by_turns(
    own: &Worker<Queued>,
    shared: &Injector<Queued>,
    was_shared: &mut bool,
) -> Option<Queued> {
    if *was_shared {
        if let Some(task) = own.pop() {
            *was_shared = false;
            return Some(task);
        }
    }
    *was_shared = true;
    stolen(|| shared.steal()).or_else(|| {
        *was_shared = false;
        own.pop()
    })
}

impl Shared {
    /// Counts a task just queued, and wakes a sleeping worker if any.
    fn queued_one(&self) {
        self.queued.fetch_add(1, Ordering::SeqCst);
        self.looks.end_rest();
        if self.searching.load(Ordering::SeqCst) > 0 {
            // It finds the task, or looks at `queued` before it sleeps.
        } else if self.sleepers.load(Ordering::SeqCst) > 0 {
            self.wake_one();
        } else if self.stuck.load(Ordering::Relaxed) > 0 {
            // No worker is idle, and some are in calls that last: the
            // monitor may have a spare run this task.
            self.looks.look_now();
        }
    }

    /// Wakes a sleeping worker to search, unless one searches already.
    fn wake_one(&self) {
        let (none, one) = (0, 1);
        let begins = self
            .searching
            .compare_exchange(none, one, Ordering::SeqCst, Ordering::SeqCst);
        if begins.is_err() {
            return;
        }
        // Under the mutex, so a worker between counting itself and waiting
        // is waiting by the time this notifies.
        let mut woken = self.sleep.lock().unwrap_or_else(|e| e.into_inner());
        if self.sleepers.load(Ordering::SeqCst) > *woken {
            *woken += 1;
            self.wakeup.notify_one();
        } else {
            // All are awake by now; the last one to fall asleep looks at
            // `queued` once it has the mutex.
            self.searching.fetch_sub(1, Ordering::SeqCst);
        }
    }

    /// For a worker that had nothing to do and has found a task: the next
    /// one searches, when more wait. Those who queued them may have woken
    /// nobody, because this one was awake.
    fn stop_searching(&self, counted: bool) {
        if counted {
            self.searching.fetch_sub(1, Ordering::SeqCst);
        }
        if self.queued.load(Ordering::SeqCst) > 0 && self.sleepers.load(Ordering::SeqCst) > 0 {
            self.wake_one();
        }
    }

    /// Whether a task was queued while this worker, which has nothing to
    /// do, looked for one a little while. It is counted in `searching`
    /// then, and already if it is `counted`.
    fn search(&self, counted: bool) -> bool {
        let (none, one) = (0, 1);
        if !counted
            && self
                .searching
                .compare_exchange(none, one, Ordering::SeqCst, Ordering::SeqCst)
                .is_err()
        {
            return false;
        }
        let start = ticks();
        while !self.stop.load(Ordering::Relaxed) {
            if self.queued.load(Ordering::SeqCst) > 0 {
                return true;
            }
            // A model only looks: time stands still in it.
            if cfg!(feature = "loom") || ticks().saturating_sub(start) > SEARCH {
                break;
            }
            for _ in 0..16 {
                crate::sync::spin_loop();
            }
        }
        self.searching.fetch_sub(1, Ordering::SeqCst);
        false
    }

    fn inject(&self, task: *mut Task) {
        self.injector.push(Queued(task));
        self.queued_one();
    }

    /// Puts `task`, which was woken or let others run, behind those of
    /// `deque`, the running worker's, or in the injector when that is long.
    fn push_behind(&self, deque: &Worker<Queued>, task: *mut Task) {
        if deque.len() > LONG {
            self.inject(task);
        } else {
            deque.push(Queued(task));
            self.queued_one();
        }
    }

    /// Queues a task of `lane` whose turn is over, or whose call took as long
    /// as one.
    ///
    /// # Safety
    ///
    /// Nothing runs on `task`, and it is in no queue.
    unsafe fn put_back(&self, task: *mut Task, lane: Lane) {
        // SAFETY: as the caller promises.
        let ran = unsafe { (*task).turn.goes_on_later(ticks()) };
        match lane {
            Lane::New if ran < TURN => push_new(task),
            Lane::Woken if ran < TURN => self.inject(task),
            _ => {
                self.spent.push(Queued(task));
                self.queued_one();
            }
        }
    }

    /// Gives the tasks that the worker `index` would run to all: it runs
    /// none for a while. The others look into its deques only when they find
    /// nothing else, which is never while enough tasks compute (D481).
    ///
    /// From any thread. What the worker queues meanwhile may stay.
    fn give_away(&self, index: usize) {
        let next = self.slots[index].take_next();
        if !next.is_null() {
            self.inject(next);
        }
        let Stealers { woken, new } = &self.stealers[index];
        for (deque, to) in [(woken, &self.injector), (new, &self.given)] {
            for _ in 0..deque.len() {
                let Some(task) = stolen(|| deque.steal()) else {
                    break;
                };
                // Not in a queue for a moment: one that finds none sleeps, and
                // is woken for it.
                self.queued.fetch_sub(1, Ordering::SeqCst);
                to.push(task);
                self.queued_one();
            }
        }
    }

    /// The next task for the worker `index` with `local` at the time `now`:
    /// the one in its slot, or one of the lane whose turn it is by `order`.
    fn next(
        &self,
        (index, local): (usize, &Deques),
        order: &mut Order,
        now: u64,
    ) -> Option<*mut Task> {
        order.look(now);
        let slot = self.slots[index].take_next();
        if !slot.is_null() {
            if order.slot_goes_on(now) {
                order.took(Lane::Woken, &[], now);
                return Some(slot);
            }
            // Behind the tasks that have waited.
            self.inject(slot);
        }
        order.in_a_row = 0;
        let lanes = order.lanes();
        for (i, lane) in lanes.into_iter().enumerate() {
            let found = match lane {
                Lane::Woken => by_turns(&local.woken, &self.injector, &mut order.was_shared[0]),
                Lane::New => by_turns(&local.new, &self.given, &mut order.was_shared[1]),
                Lane::Spent => stolen(|| self.spent.steal()),
            };
            if let Some(task) = found {
                self.queued.fetch_sub(1, Ordering::SeqCst);
                order.took(lane, &lanes[..i], now);
                return Some(task.0);
            }
        }
        // From another worker.
        let stealers = &self.stealers[..self.threads.load(Ordering::Relaxed)];
        let (lane, task) = (stealers.iter())
            .find_map(|from| Some((Lane::Woken, stolen(|| from.woken.steal())?)))
            .or_else(|| {
                (stealers.iter()).find_map(|from| Some((Lane::New, stolen(|| from.new.steal())?)))
            })?;
        self.queued.fetch_sub(1, Ordering::SeqCst);
        order.took(lane, &lanes, now);
        Some(task.0)
    }

    /// Sleeps until a push wakes this worker or the scheduler stops, or a
    /// while. Gives whether a push did: it is counted in `searching` then.
    fn sleep(&self) -> bool {
        crate::pool::sleeping();
        let mut guard = self.sleep.lock().unwrap_or_else(|e| e.into_inner());
        self.sleepers.fetch_add(1, Ordering::SeqCst);
        if self.queued.load(Ordering::SeqCst) == 0 && !self.stop.load(Ordering::SeqCst) {
            // The timeout is a safety net; a push notifies a sleeper.
            let waited;
            (guard, waited) = self
                .wakeup
                .wait_timeout(guard, Duration::from_millis(100))
                .unwrap_or_else(|e| e.into_inner());
            if waited.timed_out() && *guard == 0 {
                self.sleepers.fetch_sub(1, Ordering::SeqCst);
                drop(guard);
                crate::pool::resting();
                return false;
            }
        }
        // Whichever sleeper gets here first is the one that was woken.
        self.sleepers.fetch_sub(1, Ordering::SeqCst);
        let woken = *guard > 0;
        if woken {
            *guard -= 1;
        }
        woken
    }

    fn finished(&self, task: Box<Task>) {
        let mut task = task;
        if let Some(panic) = task.panic.take() {
            let mut first = self.panic.lock().unwrap_or_else(|e| e.into_inner());
            first.get_or_insert(panic);
        }
        #[cfg(not(feature = "loom"))]
        drop(task);
        #[cfg(feature = "loom")]
        {
            task.alive.end();
            crate::sync::bury(task);
        }
        if self.live.fetch_sub(1, Ordering::AcqRel) == 1 {
            self.stop.store(true, Ordering::SeqCst);
            {
                let _guard = self.sleep.lock().unwrap_or_else(|e| e.into_inner());
                self.wakeup.notify_all();
            }
            {
                let _guard = self.spares.lock().unwrap_or_else(|e| e.into_inner());
                self.spare_wanted.notify_all();
            }
            self.looks.look_now();
        }
    }

    /// Makes `call`, the `count`th of the worker with the slot `index`,
    /// on this thread. Gives whether the worker goes on: not when a spare
    /// runs in its place by now.
    fn call(self: &Arc<Self>, index: usize, count: u64, call: Call) -> bool {
        let slot = &self.slots[index].call;
        slot.store(count, Ordering::Release);
        if !self.watched.load(Ordering::Relaxed) {
            self.watch();
        }
        call();
        slot.swap(0, Ordering::AcqRel) != REPLACED
    }

    /// Starts the monitor, once.
    ///
    /// The models start it only with a call.
    fn watch(self: &Arc<Self>) {
        if self.watched.swap(true, Ordering::AcqRel) {
            return;
        }
        let shared = self.clone();
        let started = Builder::new()
            .name("hex-monitor".to_string())
            .spawn(move || shared.monitor());
        if started.is_err() {
            // Without it calls still return; a later one tries again.
            self.watched.store(false, Ordering::Release);
        }
    }

    /// Looks at the workers now and then, until the scheduler stops, and
    /// has a spare run in place of each that stays in one call while
    /// tasks wait.
    fn monitor(self: Arc<Self>) {
        let mut seen = vec![0u64; self.slots.len()];
        let mut delay = LOOK;
        let mut quiet = 0u32;
        // How many looks in a row have found nothing running.
        let mut idle = 0u32;
        while !self.stop.load(Ordering::Acquire) {
            // A task in the slot of a worker is not counted as queued: with
            // only the count, one that was woken as this went to rest stayed
            // there for as long as the running one took, up to a second
            // (D486).
            let waits = || {
                self.queued.load(Ordering::SeqCst) > 0
                    || self.stop.load(Ordering::SeqCst)
                    || (self.slots.iter()).any(|s| !s.next.load(Ordering::SeqCst).is_null())
            };
            if idle < LOOKS_TO_REST || !self.looks.rest(waits) {
                self.looks.pause(delay);
            }
            idle = if self.end_long_turns() { 0 } else { idle + 1 };
            // Workers in a call that lasts, with no task waiting for a
            // worker yet; and whether a spare went to work.
            let mut stuck = 0;
            let mut replaced = false;
            for (index, slot) in self.slots.iter().enumerate() {
                let now = slot.call.load(Ordering::Acquire);
                if now == 0 {
                    seen[index] = 0;
                    continue;
                }
                idle = 0;
                if now == REPLACED {
                    // What the call woke.
                    self.give_away(index);
                    continue;
                }
                if now != seen[index] {
                    seen[index] = now;
                    continue;
                }
                // In the same call as at the last look.
                let waits = self.queued.load(Ordering::SeqCst) > 0
                    && self.sleepers.load(Ordering::SeqCst) == 0;
                if !waits {
                    stuck += 1;
                } else if self.relieve(index, now) {
                    replaced = true;
                }
            }
            // A task queued from now on wakes this thread, if a spare
            // could run it.
            let spare = !self.full.load(Ordering::SeqCst);
            self.stuck
                .store(if spare { stuck } else { 0 }, Ordering::Relaxed);
            // As Go's `sysmon`: quick after it had something to do, then
            // slower and slower.
            if replaced {
                delay = LOOK;
                quiet = 0;
            } else {
                quiet += 1;
                if quiet > 50 {
                    delay = (delay * 2).min(LOOK_SLOWEST);
                }
            }
        }
    }

    /// Takes the budget of each task that has run for longer than a turn, so
    /// that it lets others run at its next round. Gives whether any runs.
    ///
    /// The task writes its budget too, and may do so just now, so that this
    /// is lost: the next look does it again. Rounds that follow each other
    /// quickly, with which that happens, spend the budget soon anyway.
    ///
    /// One that goes on for another turn is in a single step that takes
    /// long, such as the sort of a long array: the other tasks of its worker
    /// do not wait for it.
    #[cfg(not(feature = "loom"))]
    fn end_long_turns(&self) -> bool {
        // A stack is not unmapped from here on. One that went to another
        // task since has a header too, and that task only looks at the
        // clock early.
        let all = no_stack_goes();
        let now = ticks();
        let mut any = false;
        let mut goes_on = Vec::new();
        for (index, slot) in self.slots.iter().enumerate() {
            let header = slot.running.load(Ordering::Acquire);
            if header.is_null() {
                continue;
            }
            any = true;
            let took = now.saturating_sub(slot.since.load(Ordering::Relaxed));
            if took >= TURN {
                // SAFETY: the header of a task that ran on the worker after
                // `no_stack_goes`, so its stack is mapped; the budget is
                // atomic.
                unsafe { (*header).budget.store(-1, Ordering::Relaxed) };
            }
            if took >= 2 * TURN {
                goes_on.push(index);
            }
        }
        drop(all);
        for index in goes_on {
            self.give_away(index);
        }
        any
    }

    #[cfg(feature = "loom")]
    fn end_long_turns(&self) -> bool {
        true
    }

    /// For the worker `index`, whose call `seen` lasts while tasks wait:
    /// gives its tasks to the others, and has a spare run in its place if
    /// there is one. Gives whether one does.
    fn relieve(self: &Arc<Self>, index: usize, seen: u64) -> bool {
        self.give_away(index);
        self.replace(&self.slots[index].call, seen)
    }

    /// Has a spare worker run in place of the worker whose slot holds
    /// the call `seen`, if there is a spare and the call is still on.
    fn replace(self: &Arc<Self>, slot: &AtomicU64, seen: u64) -> bool {
        let mut spares = self.spares.lock().unwrap_or_else(|e| e.into_inner());
        let parked = spares.parked > spares.wanted;
        if !parked && spares.unused.is_empty() {
            return false;
        }
        let replaced = slot.compare_exchange(seen, REPLACED, Ordering::AcqRel, Ordering::Acquire);
        if replaced.is_err() {
            // The call returned meanwhile.
            return false;
        }
        let unused = if parked {
            spares.wanted += 1;
            None
        } else {
            spares.unused.pop()
        };
        // Set before the last spare goes to work, so that it finds this at
        // its first task: a task looks here right before its call, on the
        // worker that will make it. The last spare then makes no call until
        // some worker is a spare again. So at every moment either there is a
        // spare, for any worker whose call lasts, or the one sent last runs
        // tasks, whatever calls the others have begun. This leaves out a
        // system without a thread to give, and a call that must be made
        // though its task is cancelled (`blocking_always`).
        if spares.parked <= spares.wanted && spares.unused.is_empty() {
            self.full.store(true, Ordering::SeqCst);
        }
        if let Some((index, deques)) = unused {
            // Before it runs: what it queues can be stolen at once.
            self.threads.store(index + 1, Ordering::SeqCst);
            let shared = self.clone();
            let deques = Arc::new(Mutex::new(Some(deques)));
            let given = deques.clone();
            let take = |deques: &Mutex<Option<Deques>>| {
                (deques.lock().unwrap_or_else(|e| e.into_inner()).take()).expect("taken once")
            };
            let started = !self.no_threads.load(Ordering::Relaxed)
                && Builder::new()
                    .stack_size(STACK)
                    .name(format!("hex-spare-{index}"))
                    .spawn(move || work(&shared, take(&given), index))
                    .is_ok();
            if !started {
                // No thread to be had: the worker goes on itself when it
                // steps aside, and the next call that lasts tries again.
                spares.wanted += 1;
                spares.unused.push((index, take(&deques)));
                if self.full.swap(false, Ordering::SeqCst) {
                    self.wake_waiting();
                }
            }
        } else {
            self.spare_wanted.notify_one();
        }
        true
    }

    /// For a worker a spare runs in place of: gives its tasks to the
    /// others, then waits until it is wanted again, as a spare itself, or
    /// the scheduler stops.
    fn step_aside(&self, index: usize) {
        self.give_away(index);
        let mut spares = self.spares.lock().unwrap_or_else(|e| e.into_inner());
        spares.parked += 1;
        // A spare again: the calls that waited for one go on.
        if self.full.swap(false, Ordering::SeqCst) {
            self.wake_waiting();
            // Those it woke are its own: the last in its slot, the others
            // in a deque.
            self.give_away(index);
        }
        while spares.wanted == 0 && !self.stop.load(Ordering::SeqCst) {
            spares = self
                .spare_wanted
                .wait(spares)
                .unwrap_or_else(|e| e.into_inner());
        }
        spares.wanted = spares.wanted.saturating_sub(1);
        spares.parked -= 1;
    }
}

impl Shared {
    /// Wakes the tasks that wait for a spare worker: under the lock, which
    /// each takes before it goes on, so none ends and is freed while it is
    /// being woken (D421).
    fn wake_waiting(&self) {
        let mut waiting = self.waiting.lock().unwrap_or_else(|e| e.into_inner());
        for waker in waiting.drain(..) {
            waker.wake();
        }
    }
}

/// Before a blocking call of the running task: waits while [`CALLS`]
/// long calls are in progress, each with a spare in its worker's place,
/// until `deadline` if there is one. `Ready` when the call may be made.
pub(crate) fn wait_for_a_call(deadline: Option<Instant>) -> Wait {
    let Some(shared) = scheduler() else {
        return Wait::Ready;
    };
    // SAFETY: a worker's scheduler lives while the worker runs.
    let shared = unsafe { &*shared };
    if !shared.full.load(Ordering::Relaxed) {
        return Wait::Ready;
    }
    let Some(waker) = Waker::current() else {
        return Wait::Ready;
    };
    let waiting = || shared.waiting.lock().unwrap_or_else(|e| e.into_inner());
    let wait = crate::reactor::park_until(deadline, || {
        let mut waiting = waiting();
        if !shared.full.load(Ordering::SeqCst) {
            return true;
        }
        // The one that frees a spare takes the whole list when it wakes it.
        if !waiting.contains(&waker) {
            waiting.push(waker);
        }
        false
    });
    // Not left in the list, where it would be woken after the task has
    // ended.
    waiting().retain(|w| *w != waker);
    wait
}

/// Puts `task`, which has not waited yet, in the running worker's deque of
/// new ones. Not inlined: a task can move to another thread whenever it
/// switches, so no caller may keep the address of another thread's `LOCAL`
/// across a switch.
#[inline(never)]
fn push_new(task: *mut Task) {
    LOCAL.with(|local| {
        let local = local.borrow();
        let (shared, deques, _) = local.as_ref().expect("on a worker");
        deques.new.push(Queued(task));
        // SAFETY: a worker's scheduler lives while the worker runs.
        unsafe { (**shared).queued_one() };
    });
}

/// Puts `task`, which was woken or let others run, behind the running
/// worker's woken tasks, or in the injector when there are many. Not inlined,
/// as [`push_new`].
#[inline(never)]
fn push_woken(task: *mut Task) {
    LOCAL.with(|local| {
        let local = local.borrow();
        let (shared, deques, _) = local.as_ref().expect("on a worker");
        // SAFETY: a worker's scheduler lives while the worker runs.
        unsafe { &**shared }.push_behind(&deques.woken, task);
    });
}

/// Puts `task`, which the running code woke, into the slot of the running
/// worker, and the one there behind its others, if it is a worker of the
/// scheduler `runtime`; gives whether it is. Not inlined, as [`push_new`].
#[inline(never)]
fn wake_here(runtime: *const Shared, task: *mut Task) -> bool {
    LOCAL.with(|local| {
        let local = local.borrow();
        let Some((shared, deques, index)) = local.as_ref() else {
            return false;
        };
        if *shared != runtime {
            return false;
        }
        // SAFETY: a worker's scheduler lives while the worker runs.
        let shared = unsafe { &**shared };
        let old = shared.slots[*index].next.swap(task, Ordering::SeqCst);
        if !old.is_null() {
            shared.push_behind(&deques.woken, old);
        }
        // Nobody else knows of the one in the slot, and the running task may
        // go on for long: the monitor then gives it to another worker.
        shared.looks.end_rest();
        true
    })
}

/// Has the monitor look at the running worker from now on: the running task
/// starts another, or runs code with a time limit, and may run for long.
pub(crate) fn watch_here() {
    #[cfg(not(feature = "loom"))]
    if let Some(shared) = scheduler() {
        // SAFETY: a worker's scheduler lives while the worker runs.
        if unsafe { (*shared).watched.load(Ordering::Relaxed) } {
            return;
        }
        // SAFETY: as above, and the address is that of its `Arc` (`work`),
        // which this makes one more of.
        let shared = unsafe {
            Arc::increment_strong_count(shared);
            Arc::from_raw(shared)
        };
        shared.watch();
    }
}

/// The scheduler this thread works for, if any (see [`push_new`]).
#[inline(never)]
fn scheduler() -> Option<*const Shared> {
    LOCAL.with(|local| local.borrow().as_ref().map(|(shared, _, _)| *shared))
}

/// Whether another thread may run at the same time as the running code:
/// it is not a task of a scheduler with one worker. A `Shared` update
/// waits a little for the lock only then.
pub(crate) fn others_run() -> bool {
    match scheduler() {
        // SAFETY: a worker's scheduler lives while the worker runs.
        Some(shared) => unsafe { (*shared).threads.load(Ordering::Relaxed) > 1 },
        None => true,
    }
}

/// Whether no task waits for a worker, so the running one may as well go on:
/// queued, it would only wake a worker that has nothing to do, which takes
/// it or finds nothing, again at the end of each of its turns.
#[inline(never)]
pub(crate) fn none_waits() -> bool {
    LOCAL.with(|local| {
        let local = local.borrow();
        let Some((shared, _, index)) = local.as_ref() else {
            return false;
        };
        // SAFETY: a worker's scheduler lives while the worker runs.
        let shared = unsafe { &**shared };
        shared.queued.load(Ordering::SeqCst) == 0
            && shared.slots[*index].next.load(Ordering::SeqCst).is_null()
    })
}

/// Queues a woken task again (see [`crate::task::Waker`]), from any
/// thread: in the slot of the worker that woke it, if a worker of its
/// scheduler did, or else in the injector.
///
/// # Safety
///
/// `runtime` must be the running scheduler of `task`, which is parked.
pub(crate) unsafe fn requeue(runtime: *const Shared, task: *mut Task) {
    if wake_here(runtime, task) {
        return;
    }
    // SAFETY: as the caller promises; `run` keeps the scheduler alive while
    // tasks live.
    let shared = unsafe { &*runtime };
    shared.inject(task);
}

/// For a task that switched back to park: gives whether it is parked now.
/// Otherwise it was woken while it switched, and runs again.
#[inline(always)]
pub(crate) fn settle_parking(task: &Task) -> bool {
    let parked = task.state.compare_exchange(
        state::PARKING,
        state::PARKED,
        Ordering::AcqRel,
        Ordering::Acquire,
    );
    if parked.is_err() {
        // A `swap`, not a `store`: another task may have woken this one since,
        // which it finds queued already, and what that task did before must
        // be seen here, or the wait it ends goes on for good (D425).
        task.state.swap(state::RUNNABLE, Ordering::AcqRel);
    }
    parked.is_ok()
}

/// For a task that switched back to let others run, perhaps woken
/// meanwhile: `NOTIFIED` stays, so the next `park` returns at once.
#[inline(always)]
pub(crate) fn settle_yielded(task: &Task) {
    let _ = task.state.compare_exchange(
        state::YIELDED,
        state::RUNNABLE,
        Ordering::AcqRel,
        Ordering::Acquire,
    );
}

/// The stack of a worker's thread, on which blocking calls run: as large as
/// that of the main thread, which is a worker too, so that how deep a call
/// may go is not a matter of chance (D488). Loom's threads count in words, and
/// each run of a model makes them anew: its own default.
const STACK: usize = if cfg!(feature = "loom") {
    0x1000
} else {
    8 << 20
};

/// How often a worker without work gives back memory that others freed, in
/// nanoseconds.
#[cfg(not(any(feature = "asan", feature = "loom")))]
const COLLECTS: u64 = 1_000_000_000;

fn work(shared: &Arc<Shared>, deques: Deques, index: usize) {
    #[cfg(all(unix, not(feature = "asan"), not(feature = "loom")))]
    let _overflow = crate::signal::Alternate::new();
    let outer = LOCAL.with(|local| local.replace(Some((Arc::as_ptr(shared), deques, index))));
    let mut order = Order::new();
    let slot = &shared.slots[index];
    // Since this worker last had a task: whether it found none, whether it
    // is counted in `searching`, and whether it has slept unwoken.
    let mut idle = false;
    let mut searching = false;
    let mut rested = false;
    // The blocking calls this worker has made.
    let mut calls = 0u64;
    // When it last gave back memory.
    #[cfg(not(any(feature = "asan", feature = "loom")))]
    let mut collected = ticks();
    'tasks: loop {
        if shared.stop.load(Ordering::Acquire) {
            break;
        }
        let now = ticks();
        let next = LOCAL.with(|local| {
            let local = local.borrow();
            let (_, deques, _) = local.as_ref().expect("on a worker");
            shared.next((index, deques), &mut order, now)
        });
        let Some(task) = next else {
            idle = true;
            #[cfg(not(any(feature = "asan", feature = "loom")))]
            if now.saturating_sub(collected) > COLLECTS {
                collected = now;
                crate::alloc::collect();
            }
            // One that slept a while and was not woken does not search.
            if (searching || !rested) && shared.search(searching) {
                searching = true;
            } else {
                searching = shared.sleep();
                rested = !searching;
            }
            // It may go round while a task is between a queue and its count.
            // One worker at a time in a model: two would let each other run,
            // and never the thread that has the task.
            #[cfg(feature = "loom")]
            {
                let _one = shared.looks_again.lock().unwrap();
                crate::sync::yield_now();
            }
            continue;
        };
        if std::mem::take(&mut idle) {
            shared.stop_searching(std::mem::take(&mut searching));
            rested = false;
        }
        // SAFETY: a queued task is runnable, and only this worker took it.
        let mut left = unsafe {
            begin_turn(task, now, order.turn());
            slot.run(task)
        };
        // A blocking call the task switched back for: made here, on this
        // thread's stack, then the task goes on (D130).
        // SAFETY: the task switched back, so nothing runs on it now.
        while let Some(call) = unsafe { (*task).call.take() } {
            calls += 1;
            // The task in the slot would wait for the call.
            let next = slot.take_next();
            if !next.is_null() {
                push_woken(next);
            }
            if shared.call(index, calls, call) {
                // The time of a call is of the task's turn, as this worker
                // ran nothing else in it.
                // SAFETY: as above.
                let took = unsafe { (*task).turn.took(ticks()) };
                if took >= TURN && shared.queued.load(Ordering::Relaxed) > 0 {
                    // SAFETY: as above.
                    unsafe { shared.put_back(task, order.lane()) };
                    continue 'tasks;
                }
                // SAFETY: as above; its call is made.
                left = unsafe { slot.run(task) };
                continue;
            }
            // The call lasted, and a spare runs in this worker's place:
            // the task goes on wherever a worker is free, and this one
            // waits as a spare.
            shared.inject(task);
            shared.step_aside(index);
            // It waited since.
            order.last = None;
            continue 'tasks;
        }
        // SAFETY: the task switched back, so nothing runs on it now.
        let task_ref = unsafe { &*task };
        match left {
            state::DONE => {
                // SAFETY: the box `spawn` leaked; the task is finished.
                shared.finished(unsafe { Box::from_raw(task) });
            }
            state::PARKING => {
                if !settle_parking(task_ref) {
                    push_woken(task);
                }
            }
            _ => {
                settle_yielded(task_ref);
                // SAFETY: the task switched back, so nothing runs on it now.
                if std::mem::take(unsafe { &mut (*task).turn.spent }) {
                    // SAFETY: as above.
                    unsafe { shared.put_back(task, order.lane()) };
                } else {
                    push_woken(task);
                }
            }
        }
    }
    LOCAL.with(|local| local.replace(outer));
}

/// Runs `main` and every task it spawns on `workers` threads (the current
/// one included), and returns when all of them have finished. A Rust panic
/// in a task is raised here.
pub fn run(workers: usize, main: impl FnOnce() + Send + 'static) -> io::Result<()> {
    let workers = workers.max(1);
    // The workers' deques, then those of the spares, which get a thread
    // when the monitor first wants them.
    let mut deques: Vec<Deques> = (0..workers + CALLS).map(|_| Deques::new()).collect();
    let stealers = deques.iter().map(Deques::stealers).collect();
    // Last first, as they are taken from the end.
    let unused = deques
        .split_off(workers)
        .into_iter()
        .enumerate()
        .map(|(i, deques)| (workers + i, deques))
        .rev()
        .collect();
    let shared = Arc::new(Shared {
        injector: Injector::new(),
        spent: Injector::new(),
        given: Injector::new(),
        stealers,
        threads: AtomicUsize::new(workers),
        queued: AtomicUsize::new(0),
        sleepers: AtomicUsize::new(0),
        searching: AtomicUsize::new(0),
        live: AtomicUsize::new(1),
        sleep: Mutex::new(0),
        wakeup: Condvar::new(),
        stop: AtomicBool::new(false),
        panic: Mutex::new(None),
        slots: (0..workers + CALLS).map(|_| Slot::new()).collect(),
        spares: Mutex::new(Spares {
            parked: 0,
            wanted: 0,
            unused,
        }),
        spare_wanted: Condvar::new(),
        watched: AtomicBool::new(false),
        stuck: AtomicUsize::new(0),
        looks: Looks::new(),
        no_threads: AtomicBool::new(false),
        full: AtomicBool::new(false),
        waiting: Mutex::new(Vec::new()),
        #[cfg(feature = "loom")]
        looks_again: Mutex::new(()),
    });
    let first = new_task(Box::new(main), Arc::as_ptr(&shared))?;
    shared.inject(Box::into_raw(first));
    let mut deques = deques.into_iter().enumerate();
    let (_, own) = deques.next().expect("one worker at least");
    let threads: Vec<_> = deques
        .map(|(i, deques)| {
            let shared = shared.clone();
            // A `Worker` is `Send`: each thread takes its own.
            Builder::new()
                .stack_size(STACK)
                .name(format!("hex-worker-{i}"))
                .spawn(move || work(&shared, deques, i))
        })
        .collect::<io::Result<_>>()?;
    work(&shared, own, 0);
    for thread in threads {
        let _ = thread.join();
    }
    let panic = shared
        .panic
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take();
    if let Some(panic) = panic {
        resume_unwind(panic);
    }
    Ok(())
}

#[cfg(test)]
thread_local! {
    /// Whether the next [`spawn`] on this thread fails, as it does without
    /// memory for a task.
    pub(crate) static FAIL_SPAWN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Starts a task of the running scheduler from inside one of its tasks; it
/// may run on any worker.
pub fn spawn(work: impl FnOnce() + Send + 'static) -> io::Result<()> {
    #[cfg(feature = "loom")]
    if crate::task::on_threads::here() {
        crate::task::on_threads::spawn(work);
        return Ok(());
    }
    let Some(shared) = scheduler() else {
        return Err(io::Error::other("spawn outside a scheduler's task"));
    };
    #[cfg(test)]
    if FAIL_SPAWN.take() {
        return Err(io::ErrorKind::OutOfMemory.into());
    }
    // SAFETY: a worker's scheduler lives while the worker runs.
    let shared = unsafe { &*shared };
    let task = new_task(Box::new(work), shared)?;
    shared.live.fetch_add(1, Ordering::AcqRel);
    push_new(Box::into_raw(task));
    watch_here();
    Ok(())
}

/// The workers a program runs: one per core, or `HEX_WORKERS`.
pub fn default_workers() -> usize {
    // `HEX_WORKERS` sets the number, as tests of the scheduler need.
    let set = std::env::var("HEX_WORKERS")
        .ok()
        .and_then(|n| n.parse::<usize>().ok())
        .filter(|n| *n > 0);
    set.unwrap_or_else(|| std::thread::available_parallelism().map_or(1, |n| n.get()))
}

/// Runs `main` as the first task of the scheduler, and returns what it
/// returns (T63, T64).
pub fn run_main(main: impl FnOnce() -> i32 + Send + 'static) -> i32 {
    let status = Arc::new(std::sync::atomic::AtomicI32::new(1));
    let out = status.clone();
    let started = run(default_workers(), move || {
        out.store(main(), Ordering::Release);
    });
    if let Err(error) = started {
        let text = format!("hex: cannot start the scheduler: {error}\n");
        crate::io::write_stderr(text.as_bytes());
        return 1;
    }
    status.load(Ordering::Acquire)
}

#[cfg(all(test, feature = "loom"))]
#[path = "models/sched.rs"]
mod models;

#[cfg(all(test, not(feature = "loom")))]
mod tests {
    use super::*;

    #[test]
    fn a_task_does_not_go_on_while_a_spare_wakes_it() {
        // D421: as in `reactor.rs`, for a task that waits before a blocking
        // call and is woken by something else at the same time.
        use crate::task::slow_wake;
        let _test = slow_wake::test();
        run(2, || {
            // SAFETY: the scheduler lives while this task does, and the
            // thread below is done with it before the task ends.
            let shared = unsafe { &*scheduler().unwrap() };
            shared.full.store(true, Ordering::SeqCst);
            slow_wake::next();
            let me = Waker::current().unwrap();
            let freeing = std::thread::spawn(move || {
                while shared.waiting.lock().unwrap().is_empty() {
                    std::thread::yield_now();
                }
                shared.full.store(false, Ordering::SeqCst);
                shared.wake_waiting();
            });
            let waking = std::thread::spawn(move || {
                slow_wake::until_waking();
                me.wake();
            });
            assert_eq!(wait_for_a_call(None), Wait::Ready);
            slow_wake::over();
            freeing.join().unwrap();
            waking.join().unwrap();
        })
        .unwrap();
        assert!(!slow_wake::went_on());
    }

    #[test]
    fn a_spare_whose_thread_did_not_start_is_one_still() {
        // Each time the system had no thread to give, a spare was gone for
        // good, and after 16 of them no task ran while a call lasted.
        run(1, || {
            // SAFETY: the scheduler lives while this task does.
            let shared = unsafe { &*scheduler().unwrap() };
            let left = || shared.spares.lock().unwrap().unused.len();
            // Whether another task ran while this one was in a call, which
            // waits so long for it.
            let runs_beside = |patience: Duration| {
                let ran = Arc::new(std::sync::atomic::AtomicBool::new(false));
                let theirs = ran.clone();
                spawn(move || theirs.store(true, Ordering::SeqCst)).unwrap();
                let seen = crate::blocking::blocking(move || {
                    let end = Instant::now() + patience;
                    while !ran.load(Ordering::SeqCst) && Instant::now() < end {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    ran.load(Ordering::SeqCst)
                });
                seen.unwrap()
            };
            shared.no_threads.store(true, Ordering::Relaxed);
            for _ in 0..3 {
                assert!(!runs_beside(Duration::from_millis(50)));
                assert_eq!(left(), CALLS);
                assert!(!shared.full.load(Ordering::SeqCst));
            }
            shared.no_threads.store(false, Ordering::Relaxed);
            assert!(runs_beside(Duration::from_secs(20)));
            assert_eq!(left(), CALLS - 1);
        })
        .unwrap();
    }

    #[test]
    fn a_wait_for_a_call_ends_with_its_task_or_at_its_deadline() {
        run(2, || {
            // SAFETY: the scheduler lives while this task does.
            let shared = unsafe { &*scheduler().unwrap() };
            // As if every spare ran, and none came back.
            shared.full.store(true, Ordering::SeqCst);
            let scope = crate::scope::Cancel::default();
            let alarm = {
                let scope = scope.clone();
                crate::reactor::after(Duration::from_millis(20), move || scope.cancel())
            };
            assert_eq!(scope.run(|| wait_for_a_call(None)), Wait::Cancelled);
            // It is cancelled already: at once.
            assert_eq!(scope.run(|| wait_for_a_call(None)), Wait::Cancelled);
            alarm.stop();
            let deadline = Instant::now() + Duration::from_millis(20);
            assert_eq!(wait_for_a_call(Some(deadline)), Wait::TimedOut);
            assert!(Instant::now() >= deadline);
            assert!(shared.waiting.lock().unwrap().is_empty());
            shared.full.store(false, Ordering::SeqCst);
            assert_eq!(wait_for_a_call(Some(deadline)), Wait::Ready);
        })
        .unwrap();
    }
}
