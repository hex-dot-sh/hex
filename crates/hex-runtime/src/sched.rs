//! The M:N scheduler (overview, Concurrency; D41, T64).
//!
//! One worker thread per core runs tasks (see [`crate::task`]). Each worker
//! has a queue of its own: a task it spawns or that yields goes there, and a
//! woken task goes to the shared injector. A worker takes from its own
//! queue, then from the injector, then steals from another worker's queue,
//! then sleeps until a task is queued. Every [`INJECTOR_EVERY`]th time it
//! looks at the injector first, as Go does, so woken tasks run even while
//! the tasks of its own queue keep yielding (T69). [`run`] returns when
//! every task has finished.
//!
//! A task moves between threads only when it switches, at a yield, a park
//! or a preemption point (D30). Reference counts are not atomic yet (T65),
//! so tasks must not share objects until then.

use std::any::Any;
use std::collections::VecDeque;
use std::io;
use std::panic::resume_unwind;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use crate::task::{new_task, resume, state, Task};

/// How often a worker takes from the injector before its own queue.
const INJECTOR_EVERY: u32 = 61;

/// A task in a queue; only one worker runs it at a time.
struct Queued(*mut Task);

// SAFETY: a queued task is not running, and is handed between threads
// through the queues' mutexes.
unsafe impl Send for Queued {}

/// What the workers of one [`run`] share.
pub(crate) struct Shared {
    injector: Mutex<VecDeque<Queued>>,
    queues: Vec<Mutex<VecDeque<Queued>>>,
    /// Tasks in some queue, so a worker knows whether to sleep.
    queued: AtomicUsize,
    /// Tasks not finished; [`run`] ends at zero.
    live: AtomicUsize,
    sleep: Mutex<()>,
    wakeup: Condvar,
    stop: AtomicBool,
    /// The first Rust panic in a task, raised by [`run`].
    panic: Mutex<Option<Box<dyn Any + Send>>>,
}

thread_local! {
    /// The worker this thread is: its scheduler and index.
    static WORKER: std::cell::Cell<Option<(*const Shared, usize)>> =
        const { std::cell::Cell::new(None) };
}

#[inline(never)]
fn worker() -> Option<(*const Shared, usize)> {
    WORKER.with(std::cell::Cell::get)
}

impl Shared {
    fn push(&self, queue: &Mutex<VecDeque<Queued>>, task: *mut Task) {
        queue
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push_back(Queued(task));
        self.queued.fetch_add(1, Ordering::AcqRel);
        // Under the lock, so a worker that just found nothing and is about
        // to sleep sees the new task first.
        let _guard = self.sleep.lock().unwrap_or_else(|e| e.into_inner());
        self.wakeup.notify_one();
    }

    /// The next task for worker `index`: its own, the injector's, or one
    /// stolen from another worker; the injector's first when `fair`.
    fn next(&self, index: usize, fair: bool) -> Option<*mut Task> {
        let take = |queue: &Mutex<VecDeque<Queued>>, front: bool| {
            let mut queue = queue.lock().unwrap_or_else(|e| e.into_inner());
            if front {
                queue.pop_front()
            } else {
                queue.pop_back()
            }
        };
        let first = if fair {
            take(&self.injector, true)
        } else {
            None
        };
        let found = first
            .or_else(|| take(&self.queues[index], true))
            .or_else(|| take(&self.injector, true))
            .or_else(|| {
                let n = self.queues.len();
                (1..n).find_map(|k| take(&self.queues[(index + k) % n], false))
            })?;
        self.queued.fetch_sub(1, Ordering::AcqRel);
        Some(found.0)
    }

    fn finished(&self, task: Box<Task>) {
        let mut task = task;
        if let Some(panic) = task.panic.take() {
            let mut first = self.panic.lock().unwrap_or_else(|e| e.into_inner());
            first.get_or_insert(panic);
        }
        drop(task);
        if self.live.fetch_sub(1, Ordering::AcqRel) == 1 {
            self.stop.store(true, Ordering::Release);
            let _guard = self.sleep.lock().unwrap_or_else(|e| e.into_inner());
            self.wakeup.notify_all();
        }
    }
}

/// Puts a woken task back in the injector (see [`crate::task::Waker`]).
///
/// # Safety
///
/// `runtime` must be the running scheduler of `task`, which is parked.
pub(crate) unsafe fn requeue(runtime: *const Shared, task: *mut Task) {
    // SAFETY: as the caller promises; `run` keeps the scheduler alive while
    // tasks live.
    let shared = unsafe { &*runtime };
    shared.push(&shared.injector, task);
}

fn work(shared: &Shared, index: usize) {
    WORKER.with(|w| w.set(Some((shared as *const Shared, index))));
    let mut tick = 0u32;
    loop {
        if shared.stop.load(Ordering::Acquire) {
            break;
        }
        tick = tick.wrapping_add(1);
        let Some(task) = shared.next(index, tick.is_multiple_of(INJECTOR_EVERY)) else {
            let guard = shared.sleep.lock().unwrap_or_else(|e| e.into_inner());
            if shared.queued.load(Ordering::Acquire) == 0 && !shared.stop.load(Ordering::Acquire) {
                // The timeout is a safety net; a push always notifies.
                let _ = shared
                    .wakeup
                    .wait_timeout(guard, Duration::from_millis(100));
            }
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
                    shared.push(&shared.queues[index], task);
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
                shared.push(&shared.queues[index], task);
            }
        }
    }
    WORKER.with(|w| w.set(None));
}

/// Runs `main` and every task it spawns on `workers` threads (the current
/// one included), and returns when all of them have finished. A Rust panic
/// in a task is raised here.
pub fn run(workers: usize, main: impl FnOnce() + Send + 'static) -> io::Result<()> {
    let workers = workers.max(1);
    let shared = Arc::new(Shared {
        injector: Mutex::new(VecDeque::new()),
        queues: (0..workers).map(|_| Mutex::new(VecDeque::new())).collect(),
        queued: AtomicUsize::new(0),
        live: AtomicUsize::new(1),
        sleep: Mutex::new(()),
        wakeup: Condvar::new(),
        stop: AtomicBool::new(false),
        panic: Mutex::new(None),
    });
    let first = new_task(Box::new(main), Arc::as_ptr(&shared))?;
    shared.push(&shared.injector, Box::into_raw(first));
    let threads: Vec<_> = (1..workers)
        .map(|index| {
            let shared = shared.clone();
            std::thread::Builder::new()
                .name(format!("hex-worker-{index}"))
                .spawn(move || work(&shared, index))
        })
        .collect::<io::Result<_>>()?;
    work(&shared, 0);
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
    let Some((shared, index)) = worker() else {
        return Err(io::Error::other("spawn outside a scheduler's task"));
    };
    // SAFETY: a worker's scheduler lives while the worker runs.
    let shared = unsafe { &*shared };
    let task = new_task(Box::new(work), shared)?;
    shared.live.fetch_add(1, Ordering::AcqRel);
    shared.push(&shared.queues[index], Box::into_raw(task));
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
