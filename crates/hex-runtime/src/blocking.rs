//! Blocking calls (D43, T66; D130, T207).
//!
//! File calls have no readiness to wait for, and an `#[export(blocking)]`
//! function may take as long as it likes (reference §13). Such a call runs
//! on the stack of the worker thread whose task makes it: the task
//! switches back to its worker, the worker makes the call, and switches to
//! the task again. A call of microseconds, such as a query of a local
//! database, costs two switches and wakes no thread.
//!
//! A worker in a call runs no other task. The scheduler's monitor
//! ([`crate::sched`]) sees a worker that stays in one call, and has a
//! spare worker run in its place while tasks wait; the worker steps aside
//! when its call returns. So a long call holds up no other task for
//! longer than the monitor takes to see it.

use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};
use std::sync::{Arc, Mutex};

use crate::task::{call_on_worker, can_park, park, Waker};

/// Runs `work` as a blocking call of the Hex task that called it (T110).
///
/// Cancellation does not stop `work`: [`blocking`] waits until it
/// finishes, then the task can unwind.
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

/// Runs `work` on the program's main thread, for the Hex task that called
/// it, an `#[export(main)]` function (D418).
///
/// # Safety
///
/// As for [`hex_blocking`].
#[no_mangle]
pub unsafe extern "C" fn hex_on_main(work: unsafe extern "C" fn(*mut u8), ctx: *mut u8) {
    let work = work as usize;
    let ctx = ctx as usize;
    on_main(move || {
        let work: unsafe extern "C" fn(*mut u8) = unsafe { std::mem::transmute(work) };
        unsafe { work(ctx as *mut u8) };
    });
}

/// Runs `work` on the thread that called [`crate::sched::run`], and returns
/// its result: a system may allow some calls only there, as macOS does for
/// windows. The task waits, and other tasks run meanwhile, however long
/// `work` takes. A second call waits until the first has returned. Outside
/// a task of the scheduler `work` runs here.
pub fn on_main<R: Send + 'static>(work: impl FnOnce() -> R + Send + 'static) -> R {
    let Some(waker) = Waker::current().filter(|_| can_park()) else {
        return work();
    };
    let result: Arc<Mutex<Option<std::thread::Result<R>>>> = Arc::new(Mutex::new(None));
    let slot = result.clone();
    let here = crate::sched::send_to_main(Box::new(move || {
        let value = catch_unwind(AssertUnwindSafe(work));
        // The task sees the result only once it has the mutex, so it cannot
        // end before `wake` is done with it.
        let mut slot = slot.lock().unwrap_or_else(|e| e.into_inner());
        *slot = Some(value);
        waker.wake();
    }));
    if let Some(call) = here {
        call_on_worker(call);
    }
    loop {
        let value = result.lock().unwrap_or_else(|e| e.into_inner()).take();
        match value {
            Some(Ok(value)) => return value,
            Some(Err(panic)) => resume_unwind(panic),
            None => park(),
        }
    }
}

/// Runs `work` and returns its result. For a task of the scheduler, the
/// task's worker runs it on its own stack while the task waits; any other
/// caller runs `work` itself.
#[inline(never)]
pub fn blocking<R: Send + 'static>(work: impl FnOnce() -> R + Send + 'static) -> R {
    if !can_park() {
        return work();
    }
    // While too many calls are in progress, this one waits its turn.
    crate::sched::wait_for_a_call();
    // On this task's stack, which stays as it is while the task waits.
    let mut result: Option<std::thread::Result<R>> = None;
    let slot = std::ptr::addr_of_mut!(result) as usize;
    call_on_worker(Box::new(move || {
        // A panic is carried back to the task, so the worker lives on.
        let value = catch_unwind(AssertUnwindSafe(work));
        // SAFETY: `result` above, which nothing else reads until the
        // worker switches back to the task.
        unsafe { *(slot as *mut Option<std::thread::Result<R>>) = Some(value) };
    }));
    match result.take().expect("the worker made the call") {
        Ok(value) => value,
        Err(panic) => resume_unwind(panic),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{Duration, Instant};

    /// Tasks on every worker ask at the same time, some after the first
    /// worker was in a long call and waits as a spare.
    #[test]
    fn calls_for_the_main_thread_run_there() {
        for workers in [1, 2, 8] {
            let main = std::thread::current().id();
            let made = Arc::new(AtomicUsize::new(0));
            let count = made.clone();
            crate::sched::run(workers, move || {
                for i in 0..200usize {
                    let count = count.clone();
                    crate::sched::spawn(move || {
                        if i % 10 == 0 {
                            blocking(|| std::thread::sleep(Duration::from_millis(2)));
                        }
                        let (id, n) = on_main(move || {
                            if i % 50 == 0 {
                                std::thread::sleep(Duration::from_millis(3));
                            }
                            (std::thread::current().id(), i)
                        });
                        assert_eq!((id, n), (main, i));
                        count.fetch_add(1, Ordering::SeqCst);
                    })
                    .unwrap();
                }
            })
            .unwrap();
            assert_eq!(made.load(Ordering::SeqCst), 200);
        }
    }

    /// A window's loop keeps the main thread until the program ends it:
    /// other tasks run meanwhile, also with one worker.
    #[test]
    fn others_run_while_the_main_thread_is_kept() {
        for workers in [1, 4] {
            let turns = Arc::new(AtomicUsize::new(0));
            let (seen, count) = (turns.clone(), turns.clone());
            crate::sched::run(workers, move || {
                crate::sched::spawn(move || {
                    for _ in 0..100 {
                        count.fetch_add(1, Ordering::SeqCst);
                        crate::task::yield_now();
                    }
                })
                .unwrap();
                on_main(move || {
                    let start = Instant::now();
                    while seen.load(Ordering::SeqCst) < 100 {
                        assert!(
                            start.elapsed() < Duration::from_secs(20),
                            "no other task ran"
                        );
                        std::thread::sleep(Duration::from_millis(1));
                    }
                });
            })
            .unwrap();
            assert_eq!(turns.load(Ordering::SeqCst), 100);
        }
    }

    #[test]
    fn a_panic_on_the_main_thread_reaches_the_task() {
        crate::sched::run(2, || {
            let caught = catch_unwind(AssertUnwindSafe(|| on_main(|| panic!("no window"))));
            assert_eq!(
                *caught.unwrap_err().downcast_ref::<&str>().unwrap(),
                "no window"
            );
            assert_eq!(on_main(|| 7), 7);
        })
        .unwrap();
    }
}
