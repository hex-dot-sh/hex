//! The M:N scheduler (overview, Concurrency; D41, T64, T89).
//!
//! One worker thread per core runs tasks (see [`crate::task`]). Each worker
//! has a work-stealing deque of its own (`crossbeam-deque`, D66): a task it
//! spawns or that yields goes there, and a woken task goes to the shared
//! injector. A worker takes from its own deque, then from the injector,
//! then steals from another worker's, then sleeps until a task is queued.
//! Every [`INJECTOR_EVERY`]th time it looks at the injector first, as Go
//! does, so woken tasks run even while the tasks of its own deque keep
//! yielding (T69). [`run`] returns when every task has finished.
//!
//! Queueing and taking need no lock (T89). A worker with nothing to do
//! sleeps on a condition variable; a push touches its mutex only when a
//! worker sleeps. A sleeper counts itself in `sleepers`, then looks at
//! `queued` again, both under the mutex; a push counts in `queued`, then
//! looks at `sleepers`, both sequentially consistent: one of the two sees
//! the other, so no wake is lost.
//!
//! A task moves between threads only when it switches, at a yield, a park
//! or a preemption point (D30).

use std::any::Any;
use std::cell::RefCell;
use std::io;
use std::panic::resume_unwind;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use crossbeam_deque::{Injector, Steal, Stealer, Worker};

use crate::task::{new_task, resume, state, Task};

/// How often a worker takes from the injector before its own deque.
const INJECTOR_EVERY: u32 = 61;

/// A task in a queue; only one worker runs it at a time.
struct Queued(*mut Task);

// SAFETY: a queued task is not running, and is handed between threads
// through the queues, which synchronize.
unsafe impl Send for Queued {}

/// What the workers of one [`run`] share.
pub(crate) struct Shared {
    injector: Injector<Queued>,
    /// For stealing from each worker's deque.
    stealers: Vec<Stealer<Queued>>,
    /// Tasks in some queue, so a worker knows whether to sleep.
    queued: AtomicUsize,
    /// Workers asleep, or about to be.
    sleepers: AtomicUsize,
    /// Workers looking for a task without sleeping.
    looking: AtomicUsize,
    /// Tasks not finished; [`run`] ends at zero.
    live: AtomicUsize,
    sleep: Mutex<()>,
    wakeup: Condvar,
    stop: AtomicBool,
    /// The first Rust panic in a task, raised by [`run`].
    panic: Mutex<Option<Box<dyn Any + Send>>>,
}

thread_local! {
    /// The worker this thread is: its scheduler and its own deque.
    static LOCAL: RefCell<Option<(*const Shared, Worker<Queued>)>> = const { RefCell::new(None) };
}

impl Shared {
    /// Counts a task just queued, and wakes a sleeping worker if any.
    fn queued_one(&self) {
        // A worker may have taken the task, and counted it out, before it
        // is counted in here: the count is then below zero for a moment,
        // which an unsigned one shows as its largest values.
        let queued = self.queued.fetch_add(1, Ordering::SeqCst).wrapping_add(1);
        // A worker that is looking takes it; a sleeper is woken when
        // there are more tasks than workers looking.
        if self.looking.load(Ordering::SeqCst) < queued && self.sleepers.load(Ordering::SeqCst) > 0
        {
            // Under the mutex, so a worker between counting itself and
            // waiting is waiting by the time this notifies.
            let _guard = self.sleep.lock().unwrap_or_else(|e| e.into_inner());
            self.wakeup.notify_one();
        }
    }

    fn inject(&self, task: *mut Task) {
        self.injector.push(Queued(task));
        self.queued_one();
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
        let found = first
            .or_else(|| local.pop())
            .or_else(from_injector)
            .or_else(|| {
                // From another worker, retried while any says to.
                loop {
                    let mut retry = false;
                    for stealer in &self.stealers {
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

    /// Sleeps until a task is queued or the scheduler stops, or a while.
    fn sleep(&self) {
        let guard = self.sleep.lock().unwrap_or_else(|e| e.into_inner());
        self.sleepers.fetch_add(1, Ordering::SeqCst);
        if self.queued.load(Ordering::SeqCst) == 0 && !self.stop.load(Ordering::SeqCst) {
            // The timeout is a safety net; a push notifies a sleeper.
            let _ = self.wakeup.wait_timeout(guard, Duration::from_millis(100));
        }
        self.sleepers.fetch_sub(1, Ordering::SeqCst);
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
            let _guard = self.sleep.lock().unwrap_or_else(|e| e.into_inner());
            self.wakeup.notify_all();
        }
    }
}

/// Puts `task` in the running worker's own deque. Not inlined: a task can
/// move to another thread whenever it switches, so no caller may keep the
/// address of another thread's `LOCAL` across a switch.
#[inline(never)]
fn push_local(task: *mut Task) {
    LOCAL.with(|local| {
        let local = local.borrow();
        let (shared, worker) = local.as_ref().expect("on a worker");
        worker.push(Queued(task));
        // SAFETY: a worker's scheduler lives while the worker runs.
        unsafe { (**shared).queued_one() };
    });
}

/// The scheduler this thread works for, if any (see [`push_local`]).
#[inline(never)]
fn scheduler() -> Option<*const Shared> {
    LOCAL.with(|local| local.borrow().as_ref().map(|(shared, _)| *shared))
}

/// Puts a woken task back in the injector (see [`crate::task::Waker`]),
/// from any thread.
///
/// # Safety
///
/// `runtime` must be the running scheduler of `task`, which is parked.
pub(crate) unsafe fn requeue(runtime: *const Shared, task: *mut Task) {
    // SAFETY: as the caller promises; `run` keeps the scheduler alive while
    // tasks live.
    let shared = unsafe { &*runtime };
    shared.inject(task);
}

fn work(shared: &Shared, worker: Worker<Queued>) {
    let outer = LOCAL.with(|local| local.replace(Some((shared as *const Shared, worker))));
    let mut tick = 0u32;
    loop {
        if shared.stop.load(Ordering::Acquire) {
            break;
        }
        tick = tick.wrapping_add(1);
        let fair = tick.is_multiple_of(INJECTOR_EVERY);
        let next = LOCAL.with(|local| {
            let local = local.borrow();
            let (_, worker) = local.as_ref().expect("on a worker");
            shared.next(worker, fair)
        });
        let Some(task) = next else {
            // A task that waits a moment, as for a call on the blocking
            // pool, is back before a sleep would have begun.
            if shared.looking.fetch_add(1, Ordering::SeqCst) < crate::blocking::lookers() {
                let found = crate::blocking::look(|| {
                    shared.queued.load(Ordering::Relaxed) > 0 || shared.stop.load(Ordering::Relaxed)
                });
                shared.looking.fetch_sub(1, Ordering::SeqCst);
                if found {
                    continue;
                }
            } else {
                shared.looking.fetch_sub(1, Ordering::SeqCst);
            }
            shared.sleep();
            continue;
        };
        // SAFETY: a queued task is runnable, and only this worker took it.
        let left = unsafe { resume(&mut *task) };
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
    let deques: Vec<Worker<Queued>> = (0..workers).map(|_| Worker::new_fifo()).collect();
    let shared = Arc::new(Shared {
        injector: Injector::new(),
        stealers: deques.iter().map(Worker::stealer).collect(),
        queued: AtomicUsize::new(0),
        sleepers: AtomicUsize::new(0),
        looking: AtomicUsize::new(0),
        live: AtomicUsize::new(1),
        sleep: Mutex::new(()),
        wakeup: Condvar::new(),
        stop: AtomicBool::new(false),
        panic: Mutex::new(None),
    });
    let first = new_task(Box::new(main), Arc::as_ptr(&shared))?;
    shared.inject(Box::into_raw(first));
    let mut deques = deques.into_iter();
    let own = deques.next().expect("one worker at least");
    let threads: Vec<_> = deques
        .enumerate()
        .map(|(i, deque)| {
            let shared = shared.clone();
            // A `Worker` is `Send`: each thread takes its own.
            std::thread::Builder::new()
                .name(format!("hex-worker-{}", i + 1))
                .spawn(move || work(&shared, deque))
        })
        .collect::<io::Result<_>>()?;
    work(&shared, own);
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
