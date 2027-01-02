//! The M:N scheduler (overview, Concurrency; D41, T64, T89).
//!
//! One worker thread per core runs tasks (see [`crate::task`]). Each worker
//! has a work-stealing deque of its own (`crossbeam-deque`, D66): a task it
//! spawns or that yields goes there. A task woken by a worker goes to that
//! worker's slot ([`NEXT`], Go's `runnext`, D321), and one woken by another
//! thread (the reactor, a timer) to the shared injector. A worker takes the
//! task in its slot, then from its own deque, then from the injector, then
//! steals from another worker's, then sleeps until a task is queued.
//! Every [`INJECTOR_EVERY`]th time it looks at the injector first, as Go
//! does, so woken tasks run even while the tasks of its own deque keep
//! yielding (T69). [`run`] returns when every task has finished.
//!
//! A slot holds one task, which only its worker runs: a task that wakes
//! another and then waits, as one end of a channel or the holder of a
//! `Shared` lock does, hands its worker to the task it woke, with no
//! other thread woken and no queue touched. Filling the slot wakes no
//! worker; the task it held before goes to the worker's deque, where it
//! can be stolen. At most [`NEXT_MAX`] tasks in a row come from the slot,
//! so two tasks that keep waking each other do not starve the others in
//! the deque. Before a blocking call, and when a spare takes over the
//! worker, the slot is emptied into a queue that other workers see.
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
//! work, a new call waits until one of the long calls returns.

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::io;
use std::panic::resume_unwind;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use crossbeam_deque::{Injector, Steal, Stealer, Worker};

use crate::task::{new_task, park, resume, state, Call, Task, Waker};

/// How often a worker takes from the injector before its own deque.
const INJECTOR_EVERY: u32 = 61;

/// The most tasks a worker takes from its slot in a row before its deque
/// goes first (D321 (b1)).
const NEXT_MAX: u32 = INJECTOR_EVERY;

/// The most spare workers, and so the most long blocking calls in
/// progress before a new call waits its turn.
const CALLS: usize = 16;

/// How long a worker with nothing to do looks for a task before it sleeps:
/// about what it costs to put a thread to sleep and wake it again.
const SEARCH: Duration = Duration::from_micros(20);

/// How long the monitor sleeps between two looks at first and after it
/// put a spare to work, and at most, once it has had nothing to do for a
/// while.
const LOOK: Duration = Duration::from_micros(50);
const LOOK_SLOWEST: Duration = Duration::from_millis(10);

/// In a worker's [`Slot`]: a spare worker runs in its place.
const REPLACED: u64 = u64::MAX;

/// The blocking call a worker is in: 0 for none, [`REPLACED`], or the
/// number of the call, which the worker counts from 1. On a cache line of
/// its own: its worker writes it for every call.
#[repr(align(128))]
struct Slot {
    call: AtomicU64,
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
    unused: Vec<(usize, Worker<Queued>)>,
}

/// A task in a queue; only one worker runs it at a time.
struct Queued(*mut Task);

// SAFETY: a queued task is not running, and is handed between threads
// through the queues, which synchronize.
unsafe impl Send for Queued {}

/// What the workers of one [`run`] share.
pub(crate) struct Shared {
    injector: Injector<Queued>,
    /// For stealing from each worker's deque: the workers', then the
    /// spares'.
    stealers: Vec<Stealer<Queued>>,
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
    look: Mutex<()>,
    look_now: Condvar,
    /// Whether every spare is at work, in place of a worker in a long
    /// call: a task then waits before its call, in `waiting`, until one
    /// of those calls returns.
    full: AtomicBool,
    waiting: Mutex<Vec<Waker>>,
}

thread_local! {
    /// The worker this thread is: its scheduler, its own deque, and its
    /// slot.
    static LOCAL: RefCell<Option<(*const Shared, Worker<Queued>, usize)>> = const { RefCell::new(None) };
    /// The worker's slot: the task it woke last, and how many tasks in a
    /// row it has taken from the slot. Not counted in `queued`: the worker
    /// runs it before it could sleep.
    static NEXT: Next = const {
        Next {
            task: Cell::new(std::ptr::null_mut()),
            run: Cell::new(0),
        }
    };
}

struct Next {
    task: Cell<*mut Task>,
    run: Cell<u32>,
}

/// Takes the task out of this worker's slot, if any.
#[inline(never)]
fn take_next() -> *mut Task {
    NEXT.with(|next| next.task.replace(std::ptr::null_mut()))
}

impl Shared {
    /// Counts a task just queued, and wakes a sleeping worker if any.
    fn queued_one(&self) {
        self.queued.fetch_add(1, Ordering::SeqCst);
        if self.searching.load(Ordering::SeqCst) > 0 {
            // It finds the task, or looks at `queued` before it sleeps.
        } else if self.sleepers.load(Ordering::SeqCst) > 0 {
            self.wake_one();
        } else if self.stuck.load(Ordering::Relaxed) > 0 {
            // No worker is idle, and some are in calls that last: the
            // monitor may have a spare run this task.
            let _guard = self.look.lock().unwrap_or_else(|e| e.into_inner());
            self.look_now.notify_one();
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
        let start = Instant::now();
        while !self.stop.load(Ordering::Relaxed) {
            if self.queued.load(Ordering::SeqCst) > 0 {
                return true;
            }
            if start.elapsed() > SEARCH {
                break;
            }
            for _ in 0..16 {
                std::hint::spin_loop();
            }
        }
        self.searching.fetch_sub(1, Ordering::SeqCst);
        false
    }

    fn inject(&self, task: *mut Task) {
        self.injector.push(Queued(task));
        self.queued_one();
    }

    /// Moves the task in this worker's slot, if any, to the injector, for
    /// a worker that stops running tasks for a while.
    fn empty_next(&self) {
        let task = take_next();
        if !task.is_null() {
            self.inject(task);
        }
    }

    /// The next task for the worker with `local`: its own, the injector's,
    /// or one stolen from another worker; the injector's first when `fair`.
    fn next(&self, local: &Worker<Queued>, fair: bool) -> Option<*mut Task> {
        let from_injector = || loop {
            match self.injector.steal_batch_and_pop(local) {
                Steal::Success(task) => return Some(task),
                Steal::Empty => return None,
                Steal::Retry => {}
            }
        };
        let first = if fair { from_injector() } else { None };
        if first.is_none() {
            let slot = take_next();
            if !slot.is_null() {
                let in_a_row = NEXT.with(|next| next.run.replace(next.run.get() + 1));
                if in_a_row < NEXT_MAX {
                    return Some(slot);
                }
                // Behind the tasks of its deque, which have waited.
                local.push(Queued(slot));
                self.queued.fetch_add(1, Ordering::SeqCst);
            }
        }
        NEXT.with(|next| next.run.set(0));
        let found = first
            .or_else(|| local.pop())
            .or_else(from_injector)
            .or_else(|| {
                // From another worker, retried while any says to.
                loop {
                    let mut retry = false;
                    let threads = self.threads.load(Ordering::Relaxed);
                    for stealer in &self.stealers[..threads] {
                        match stealer.steal() {
                            Steal::Success(task) => return Some(task),
                            Steal::Empty => {}
                            Steal::Retry => retry = true,
                        }
                    }
                    if !retry {
                        return None;
                    }
                }
            })?;
        self.queued.fetch_sub(1, Ordering::SeqCst);
        Some(found.0)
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
        drop(task);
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
            let _guard = self.look.lock().unwrap_or_else(|e| e.into_inner());
            self.look_now.notify_all();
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
    fn watch(self: &Arc<Self>) {
        if self.watched.swap(true, Ordering::AcqRel) {
            return;
        }
        let shared = self.clone();
        let started = std::thread::Builder::new()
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
        while !self.stop.load(Ordering::Acquire) {
            {
                let guard = self.look.lock().unwrap_or_else(|e| e.into_inner());
                let _ = self.look_now.wait_timeout(guard, delay);
            }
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
                if now == REPLACED {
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
                } else if self.replace(&slot.call, now) {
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

    /// Has a spare worker run in place of the worker whose slot holds
    /// the call `seen`, if there is a spare and the call is still on.
    fn replace(self: &Arc<Self>, slot: &AtomicU64, seen: u64) -> bool {
        let mut spares = self.spares.lock().unwrap_or_else(|e| e.into_inner());
        let parked = spares.parked > spares.wanted;
        if !parked && spares.unused.is_empty() {
            self.full.store(true, Ordering::SeqCst);
            return false;
        }
        let replaced = slot.compare_exchange(seen, REPLACED, Ordering::AcqRel, Ordering::Acquire);
        if replaced.is_err() {
            // The call returned meanwhile.
            return false;
        }
        if parked {
            spares.wanted += 1;
            self.spare_wanted.notify_one();
        } else {
            let (index, deque) = spares.unused.pop().expect("looked above");
            // Before it runs: what it queues can be stolen at once.
            self.threads.store(index + 1, Ordering::SeqCst);
            let shared = self.clone();
            let started = std::thread::Builder::new()
                .name(format!("hex-spare-{index}"))
                .spawn(move || work(&shared, deque, index));
            if started.is_err() {
                // No thread to be had: the worker goes on itself when it
                // steps aside.
                spares.wanted += 1;
            }
        }
        // With the last spare at work, new calls wait: the workers that
        // run now stay out of calls, and go on running tasks.
        if spares.parked <= spares.wanted && spares.unused.is_empty() {
            self.full.store(true, Ordering::SeqCst);
        }
        true
    }

    /// For a worker a spare runs in place of: gives its tasks to the
    /// others, then waits until it is wanted again, as a spare itself, or
    /// the scheduler stops.
    fn step_aside(&self, local: &Worker<Queued>) {
        self.empty_next();
        // Counted in `queued` already.
        while let Some(task) = local.pop() {
            self.injector.push(task);
        }
        {
            let _guard = self.sleep.lock().unwrap_or_else(|e| e.into_inner());
            self.wakeup.notify_all();
        }
        let mut spares = self.spares.lock().unwrap_or_else(|e| e.into_inner());
        spares.parked += 1;
        // A spare again: the calls that waited for one go on.
        if self.full.swap(false, Ordering::SeqCst) {
            let waiting =
                std::mem::take(&mut *self.waiting.lock().unwrap_or_else(|e| e.into_inner()));
            for waker in waiting {
                waker.wake();
            }
            // Those it woke are in its slot.
            self.empty_next();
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

/// Before a blocking call of the running task: waits while [`CALLS`]
/// long calls are in progress, each with a spare in its worker's place.
pub(crate) fn wait_for_a_call() {
    let Some(shared) = scheduler() else {
        return;
    };
    // SAFETY: a worker's scheduler lives while the worker runs.
    let shared = unsafe { &*shared };
    if !shared.full.load(Ordering::Relaxed) {
        return;
    }
    let Some(waker) = Waker::current() else {
        return;
    };
    let mut listed = false;
    loop {
        {
            let mut waiting = shared.waiting.lock().unwrap_or_else(|e| e.into_inner());
            if !shared.full.load(Ordering::SeqCst) {
                // Not left in the list, where it would be woken after
                // the task has ended.
                waiting.retain(|w| *w != waker);
                return;
            }
            // The monitor takes the whole list when it wakes it.
            if !listed || !waiting.contains(&waker) {
                waiting.push(waker);
                listed = true;
            }
        }
        park();
    }
}

/// Puts `task` in the running worker's own deque. Not inlined: a task can
/// move to another thread whenever it switches, so no caller may keep the
/// address of another thread's `LOCAL` across a switch.
#[inline(never)]
fn push_local(task: *mut Task) {
    LOCAL.with(|local| {
        let local = local.borrow();
        let (shared, worker, _) = local.as_ref().expect("on a worker");
        worker.push(Queued(task));
        // SAFETY: a worker's scheduler lives while the worker runs.
        unsafe { (**shared).queued_one() };
    });
}

/// The scheduler this thread works for, if any (see [`push_local`]).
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

/// Queues a woken task again (see [`crate::task::Waker`]), from any
/// thread: in the slot of the worker that woke it, if a worker of its
/// scheduler did, or else in the injector.
///
/// # Safety
///
/// `runtime` must be the running scheduler of `task`, which is parked.
pub(crate) unsafe fn requeue(runtime: *const Shared, task: *mut Task) {
    if scheduler() == Some(runtime) {
        let old = NEXT.with(|next| next.task.replace(task));
        if !old.is_null() {
            push_local(old);
        }
        return;
    }
    // SAFETY: as the caller promises; `run` keeps the scheduler alive while
    // tasks live.
    let shared = unsafe { &*runtime };
    shared.inject(task);
}

fn work(shared: &Arc<Shared>, worker: Worker<Queued>, index: usize) {
    let outer = LOCAL.with(|local| local.replace(Some((Arc::as_ptr(shared), worker, index))));
    let mut tick = 0u32;
    // Since this worker last had a task: whether it found none, whether it
    // is counted in `searching`, and whether it has slept unwoken.
    let mut idle = false;
    let mut searching = false;
    let mut rested = false;
    // The blocking calls this worker has made.
    let mut calls = 0u64;
    'tasks: loop {
        if shared.stop.load(Ordering::Acquire) {
            break;
        }
        tick = tick.wrapping_add(1);
        let fair = tick.is_multiple_of(INJECTOR_EVERY);
        let next = LOCAL.with(|local| {
            let local = local.borrow();
            let (_, worker, _) = local.as_ref().expect("on a worker");
            shared.next(worker, fair)
        });
        let Some(task) = next else {
            idle = true;
            // One that slept a while and was not woken does not search.
            if (searching || !rested) && shared.search(searching) {
                searching = true;
                continue;
            }
            searching = shared.sleep();
            rested = !searching;
            continue;
        };
        if std::mem::take(&mut idle) {
            shared.stop_searching(std::mem::take(&mut searching));
            rested = false;
        }
        // SAFETY: a queued task is runnable, and only this worker took it.
        let mut left = unsafe { resume(&mut *task) };
        // A blocking call the task switched back for: made here, on this
        // thread's stack, then the task goes on (D130).
        // SAFETY: the task switched back, so nothing runs on it now.
        while let Some(call) = unsafe { (*task).call.take() } {
            calls += 1;
            // The task in the slot would wait for the call.
            let next = take_next();
            if !next.is_null() {
                push_local(next);
            }
            if shared.call(index, calls, call) {
                // SAFETY: as above; its call is made.
                left = unsafe { resume(&mut *task) };
                continue;
            }
            // The call lasted, and a spare runs in this worker's place:
            // the task goes on wherever a worker is free, and this one
            // waits as a spare.
            shared.inject(task);
            LOCAL.with(|local| {
                let local = local.borrow();
                let (_, worker, _) = local.as_ref().expect("on a worker");
                shared.step_aside(worker);
            });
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
                let parked = task_ref.state.compare_exchange(
                    state::PARKING,
                    state::PARKED,
                    Ordering::AcqRel,
                    Ordering::Acquire,
                );
                if parked.is_err() {
                    // Woken while it switched: run it again.
                    task_ref.state.store(state::RUNNABLE, Ordering::Release);
                    push_local(task);
                }
            }
            _ => {
                // Yielded, perhaps woken meanwhile (NOTIFIED stays, so the
                // next `park` returns at once).
                let _ = task_ref.state.compare_exchange(
                    state::YIELDED,
                    state::RUNNABLE,
                    Ordering::AcqRel,
                    Ordering::Acquire,
                );
                push_local(task);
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
    let mut deques: Vec<Worker<Queued>> =
        (0..workers + CALLS).map(|_| Worker::new_fifo()).collect();
    let stealers = deques.iter().map(Worker::stealer).collect();
    // Last first, as they are taken from the end.
    let unused = deques
        .split_off(workers)
        .into_iter()
        .enumerate()
        .map(|(i, deque)| (workers + i, deque))
        .rev()
        .collect();
    let shared = Arc::new(Shared {
        injector: Injector::new(),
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
        slots: (0..workers + CALLS)
            .map(|_| Slot {
                call: AtomicU64::new(0),
            })
            .collect(),
        spares: Mutex::new(Spares {
            parked: 0,
            wanted: 0,
            unused,
        }),
        spare_wanted: Condvar::new(),
        watched: AtomicBool::new(false),
        stuck: AtomicUsize::new(0),
        look: Mutex::new(()),
        look_now: Condvar::new(),
        full: AtomicBool::new(false),
        waiting: Mutex::new(Vec::new()),
    });
    let first = new_task(Box::new(main), Arc::as_ptr(&shared))?;
    shared.inject(Box::into_raw(first));
    let mut deques = deques.into_iter().enumerate();
    let (_, own) = deques.next().expect("one worker at least");
    let threads: Vec<_> = deques
        .map(|(i, deque)| {
            let shared = shared.clone();
            // A `Worker` is `Send`: each thread takes its own.
            std::thread::Builder::new()
                .name(format!("hex-worker-{i}"))
                .spawn(move || work(&shared, deque, i))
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

/// Starts a task of the running scheduler from inside one of its tasks; it
/// may run on any worker.
pub fn spawn(work: impl FnOnce() + Send + 'static) -> io::Result<()> {
    let Some(shared) = scheduler() else {
        return Err(io::Error::other("spawn outside a scheduler's task"));
    };
    // SAFETY: a worker's scheduler lives while the worker runs.
    let shared = unsafe { &*shared };
    let task = new_task(Box::new(work), shared)?;
    shared.live.fetch_add(1, Ordering::AcqRel);
    push_local(Box::into_raw(task));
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
