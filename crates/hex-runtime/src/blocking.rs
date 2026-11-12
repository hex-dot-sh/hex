//! Blocking calls off the workers (D43, T66).
//!
//! File calls have no readiness to wait for, so they run on a pool of
//! threads of their own while the task that asked parks; the worker runs
//! other tasks meanwhile. The same pool serves `#[export(blocking)]` later
//! (reference §13).

use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex, OnceLock};

use crate::task::{can_park, park, Waker};

/// The threads of the pool. Calls beyond this many wait their turn.
const THREADS: usize = 16;

type Job = Box<dyn FnOnce() + Send>;

static POOL: OnceLock<Mutex<Sender<Job>>> = OnceLock::new();

fn pool() -> &'static Mutex<Sender<Job>> {
    POOL.get_or_init(|| {
        let (send, receive) = channel::<Job>();
        let receive = Arc::new(Mutex::new(receive));
        for index in 0..THREADS {
            let receive: Arc<Mutex<Receiver<Job>>> = receive.clone();
            std::thread::Builder::new()
                .name(format!("hex-blocking-{index}"))
                .spawn(move || loop {
                    let job = receive.lock().unwrap_or_else(|e| e.into_inner()).recv();
                    match job {
                        Ok(job) => job(),
                        Err(_) => return,
                    }
                })
                .expect("a blocking thread starts");
        }
        Mutex::new(send)
    })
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
    let result = Arc::new(Mutex::new(None));
    let done = Arc::new(AtomicBool::new(false));
    let (slot, finished) = (result.clone(), done.clone());
    let job: Job = Box::new(move || {
        // A panic is carried back to the task, so the pool thread lives on
        // and the task is still woken.
        let value = catch_unwind(AssertUnwindSafe(work));
        *slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(value);
        finished.store(true, Ordering::Release);
        waker.wake();
    });
    pool()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .send(job)
        .expect("the blocking pool runs");
    while !done.load(Ordering::Acquire) {
        park();
    }
    let value = result.lock().unwrap_or_else(|e| e.into_inner()).take();
    match value.expect("the job stored its result") {
        Ok(value) => value,
        Err(panic) => resume_unwind(panic),
    }
}
