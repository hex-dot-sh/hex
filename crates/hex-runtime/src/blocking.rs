//! Blocking calls off the workers (D43, T66).
//!
//! File calls have no readiness to wait for, so they run on a pool of
//! threads of their own while the task that asked parks; the worker runs
//! other tasks meanwhile. The same pool serves `#[export(blocking)]` later
//! (reference §13).

use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use crossbeam_deque::{Injector, Steal};

use crate::task::{can_park, park, Waker};

/// The threads of the pool. Calls beyond this many wait their turn.
const THREADS: usize = 16;

/// How long a thread with nothing to do looks for work before it sleeps:
/// a call that takes microseconds, such as a query of a local database,
/// is then handed over and back without waking a thread through the
/// kernel each way.
pub(crate) const SPIN: Duration = Duration::from_micros(50);

type Job = Box<dyn FnOnce() + Send>;

/// The calls waiting for a thread.
struct Pool {
    /// Pushed and taken without a lock: a lock here is what every thread
    /// of the pool and every task that calls would wait for.
    jobs: Injector<Job>,
    /// How many are in `jobs`.
    waiting: AtomicUsize,
    /// The threads looking for work without sleeping; a call is theirs
    /// without a wake.
    looking: AtomicUsize,
    /// The threads asleep, each woken for one call.
    asleep: AtomicUsize,
    sleep: Mutex<()>,
    wake: Condvar,
}

static POOL: OnceLock<&'static Pool> = OnceLock::new();

fn pool() -> &'static Pool {
    POOL.get_or_init(|| {
        let pool: &'static Pool = Box::leak(Box::new(Pool {
            jobs: Injector::new(),
            waiting: AtomicUsize::new(0),
            looking: AtomicUsize::new(0),
            asleep: AtomicUsize::new(0),
            sleep: Mutex::new(()),
            wake: Condvar::new(),
        }));
        for index in 0..THREADS {
            std::thread::Builder::new()
                .name(format!("hex-blocking-{index}"))
                .spawn(move || loop {
                    pool.next()();
                })
                .expect("a blocking thread starts");
        }
        pool
    })
}

/// Half the processors at most look for work at once, so the rest stay
/// free for the tasks that hand it over.
pub(crate) fn lookers() -> usize {
    static MOST: OnceLock<usize> = OnceLock::new();
    *MOST.get_or_init(|| (std::thread::available_parallelism().map_or(1, |n| n.get()) / 2).max(1))
}

/// Looks for `ready` for [`SPIN`]; gives whether it came true.
pub(crate) fn look(ready: impl Fn() -> bool) -> bool {
    let start = Instant::now();
    loop {
        for _ in 0..64 {
            if ready() {
                return true;
            }
            std::hint::spin_loop();
        }
        if start.elapsed() >= SPIN {
            return false;
        }
    }
}

impl Pool {
    fn take(&self) -> Option<Job> {
        loop {
            match self.jobs.steal() {
                Steal::Success(job) => {
                    self.waiting.fetch_sub(1, Ordering::SeqCst);
                    return Some(job);
                }
                Steal::Empty => return None,
                Steal::Retry => {}
            }
        }
    }

    /// The next call, looking for it for a moment before sleeping.
    fn next(&self) -> Job {
        loop {
            if let Some(job) = self.take() {
                return job;
            }
            if self.looking.fetch_add(1, Ordering::SeqCst) < lookers() {
                let found = look(|| self.waiting.load(Ordering::Relaxed) > 0);
                self.looking.fetch_sub(1, Ordering::SeqCst);
                if found {
                    continue;
                }
            } else {
                self.looking.fetch_sub(1, Ordering::SeqCst);
            }
            let mut guard = self.sleep.lock().unwrap_or_else(|e| e.into_inner());
            self.asleep.fetch_add(1, Ordering::SeqCst);
            while self.waiting.load(Ordering::SeqCst) == 0 {
                guard = self.wake.wait(guard).unwrap_or_else(|e| e.into_inner());
            }
            self.asleep.fetch_sub(1, Ordering::SeqCst);
        }
    }

    fn send(&self, job: Job) {
        self.jobs.push(job);
        // A thread may have taken the call, and counted it out, before
        // it is counted in here.
        let waiting = self.waiting.fetch_add(1, Ordering::SeqCst).wrapping_add(1);
        // A thread that is looking takes it; one is woken when there are
        // more calls than threads looking.
        if self.looking.load(Ordering::SeqCst) < waiting && self.asleep.load(Ordering::SeqCst) > 0 {
            let _guard = self.sleep.lock().unwrap_or_else(|e| e.into_inner());
            self.wake.notify_one();
        }
    }
}

/// Runs `work` on the pool while the Hex task that called it parks (T110).
///
/// Cancellation does not stop `work`: [`blocking`] waits until the pool
/// thread finishes, then the task can unwind.
///
/// # Safety
///
/// `work` must be safe to call once with `ctx`, and `ctx` must stay alive
/// until this function returns.
#[no_mangle]
pub unsafe extern "C" fn hex_blocking(work: unsafe extern "C" fn(*mut u8), ctx: *mut u8) {
    let work = work as usize;
    let ctx = ctx as usize;
    blocking(move || {
        let work: unsafe extern "C" fn(*mut u8) = unsafe { std::mem::transmute(work) };
        unsafe { work(ctx as *mut u8) };
    });
}

/// Runs `work` on the pool and returns its result. A task of the scheduler
/// parks meanwhile; any other caller runs `work` itself.
#[inline(never)]
pub fn blocking<R: Send + 'static>(work: impl FnOnce() -> R + Send + 'static) -> R {
    if !can_park() {
        return work();
    }
    let Some(waker) = Waker::current() else {
        return work();
    };
    // The result and the wake are under one lock, which the task takes to
    // see the result (R8): it cannot see it, go on, end and be freed while
    // the job is still waking it.
    let result = Arc::new(Mutex::new(None));
    let slot = result.clone();
    let job: Job = Box::new(move || {
        // A panic is carried back to the task, so the pool thread lives on
        // and the task is still woken.
        let value = catch_unwind(AssertUnwindSafe(work));
        let mut slot = slot.lock().unwrap_or_else(|e| e.into_inner());
        *slot = Some(value);
        waker.wake();
    });
    pool().send(job);
    let value = loop {
        if let Some(value) = result.lock().unwrap_or_else(|e| e.into_inner()).take() {
            break value;
        }
        park();
    };
    match value {
        Ok(value) => value,
        Err(panic) => resume_unwind(panic),
    }
}
