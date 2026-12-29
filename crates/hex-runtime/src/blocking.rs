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

use crate::task::{call_on_worker, can_park};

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
        // SAFETY: the address of `work`, as it was passed.
        let work: unsafe extern "C" fn(*mut u8) = unsafe { std::mem::transmute(work) };
        // SAFETY: `work` may be called with `ctx`, as this function asks.
        unsafe { work(ctx as *mut u8) };
    });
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
