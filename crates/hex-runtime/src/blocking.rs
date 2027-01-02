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
//!
//! There are only so many spares. While all of them run, a new call waits
//! its turn, and a task that is cancelled meanwhile does not make it: files,
//! name lookups, SQLite and `#[export(blocking)]` functions share the
//! spares, and calls that never return, such as reads of a pipe nobody
//! writes to, would otherwise hold the others up with no timeout to end it.

use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};
use std::time::Instant;

use crate::reactor::Wait;
use crate::scope::cancelled;
use crate::task::{call_on_worker, can_park, is_steady};

/// Runs `work` as a blocking call of the Hex task that called it (T110),
/// and gives whether it did.
///
/// Cancellation does not stop `work` once it runs. While it waits its turn
/// it does, and then the task unwinds, as from any other wait. Steady code
/// ([`crate::scope::hex_task_steady`]) runs it without waiting once its task
/// is cancelled: it is undoing something, as `Sql.transaction` does when it
/// ends the transaction of a package's driver. Any other cancelled task may
/// only just not have seen that it is, and its call may be one that lasts: it
/// would take the last worker that runs tasks away from the others.
///
/// # Safety
///
/// `work` must be safe to call once with `ctx`, and `ctx` must stay alive
/// until this function returns.
#[no_mangle]
pub unsafe extern "C" fn hex_blocking(work: unsafe extern "C" fn(*mut u8), ctx: *mut u8) -> bool {
    let work = work as usize;
    let ctx = ctx as usize;
    let call = move || {
        // SAFETY: the address of `work`, as it was passed.
        let work: unsafe extern "C" fn(*mut u8) = unsafe { std::mem::transmute(work) };
        // SAFETY: `work` may be called with `ctx`, as this function asks.
        unsafe { work(ctx as *mut u8) };
    };
    let made = if cancelled() && is_steady() {
        blocking_always(call);
        true
    } else {
        blocking(call).is_some()
    };
    if !made {
        crate::panic::unwind_native();
    }
    made
}

/// Runs `work` and returns its result. For a task of the scheduler, the
/// task's worker runs it on its own stack while the task waits; any other
/// caller runs `work` itself. `None` when the task was cancelled before it
/// was its turn, and `work` did not run.
#[must_use]
#[inline(never)]
pub fn blocking<R: Send + 'static>(work: impl FnOnce() -> R + Send + 'static) -> Option<R> {
    blocking_until(None, work).ok()
}

/// [`blocking`], which waits its turn until `deadline` at most; `Err` with
/// how the wait ended when `work` did not run.
pub fn blocking_until<R: Send + 'static>(
    deadline: Option<Instant>,
    work: impl FnOnce() -> R + Send + 'static,
) -> Result<R, Wait> {
    if !can_park() {
        return Ok(work());
    }
    // While too many calls are in progress, this one waits its turn.
    match crate::sched::wait_for_a_call(deadline) {
        Wait::Ready => Ok(on_worker(work)),
        wait => Err(wait),
    }
}

/// [`blocking`] for a short call that must be made, as the one that ends a
/// transaction: when the task is cancelled it does not wait its turn.
pub fn blocking_always<R: Send + 'static>(work: impl FnOnce() -> R + Send + 'static) -> R {
    if !can_park() {
        return work();
    }
    crate::sched::wait_for_a_call(None);
    on_worker(work)
}

/// The same for file calls, which give the error of an interrupted call to
/// a task that was cancelled; the stdlib then unwinds it.
pub(crate) fn blocking_io<R: Send + 'static>(
    work: impl FnOnce() -> std::io::Result<R> + Send + 'static,
) -> std::io::Result<R> {
    blocking(work).unwrap_or_else(|| Err(std::io::ErrorKind::Interrupted.into()))
}

/// Runs `work` on the stack of the task's worker.
fn on_worker<R: Send + 'static>(work: impl FnOnce() -> R + Send + 'static) -> R {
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

/// Runs `work` on the stack of the task's worker, as [`blocking`] does: for
/// a library whose functions have large frames or recurse. Compiled code
/// leaves a runtime function [`crate::task::RED_ZONE`] bytes at least, and
/// one that needs more would reach the end of the task's stack (D429).
///
/// It waits for nothing, so it does not wait its turn either: `work` only
/// computes, which would hold the worker up as long on the task's stack.
pub fn with_room<R>(work: impl FnOnce() -> R) -> R {
    if !can_park() {
        return work();
    }
    let mut result = None;
    let run: Box<dyn FnOnce() + '_> = Box::new(|| result = Some(work()));
    struct Lent(Box<dyn FnOnce()>);
    // SAFETY: a task's stack moves between threads with whatever is on it,
    // and nothing of the task runs while its worker makes the call.
    unsafe impl Send for Lent {}
    // SAFETY: only the lifetime changes. `on_worker` returns, or raises the
    // panic of `run`, only after `run` has ended, so all that it borrows is
    // still there.
    let run =
        Lent(unsafe { std::mem::transmute::<Box<dyn FnOnce() + '_>, Box<dyn FnOnce()>>(run) });
    on_worker(move || {
        let Lent(run) = { run };
        run()
    });
    result.expect("the call was made")
}
