//! Calls on the main thread (`#[export(main)]`).
//!
//! macOS lets only the main thread of a program open windows and read their
//! events, and a library that keeps state of a thread, as OpenGL does,
//! wants one thread for all its calls. A Hex task has no thread of its own:
//! it moves between workers when it switches. So such a call goes to the
//! main thread, and its task parks until it is made.
//!
//! The main thread is a worker like the others until the first such call.
//! Then it hands its place to a new thread, and makes only these calls, in
//! the order they come, until the scheduler stops: a task that computes,
//! or a long call, does not hold up a frame. A program that makes none
//! keeps the workers as they were ([`crate::sched`]).

use std::collections::VecDeque;
use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::ThreadId;

use crate::task::{can_park, park, Waker};

type Job = Box<dyn FnOnce() + Send>;

/// The calls one scheduler's main thread is to make.
pub(crate) struct Calls {
    /// The thread that called [`crate::sched::run`].
    thread: ThreadId,
    /// Whether that thread is wanted for calls, or makes them by now.
    wanted: AtomicBool,
    queue: Mutex<VecDeque<Job>>,
    came: Condvar,
}

impl Calls {
    /// For a scheduler that the current thread runs.
    pub(crate) fn new() -> Calls {
        Calls {
            thread: std::thread::current().id(),
            wanted: AtomicBool::new(false),
            queue: Mutex::new(VecDeque::new()),
            came: Condvar::new(),
        }
    }

    /// Whether the running thread is the main thread, wanted for calls.
    pub(crate) fn wants_this_thread(&self) -> bool {
        self.wanted.load(Ordering::SeqCst) && self.is_this_thread()
    }

    fn is_this_thread(&self) -> bool {
        self.thread == std::thread::current().id()
    }

    fn queue(&self) -> MutexGuard<'_, VecDeque<Job>> {
        self.queue.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Queues `job`. Gives whether it is the first, so the main thread has
    /// yet to be told.
    fn push(&self, job: Job) -> bool {
        self.queue().push_back(job);
        self.came.notify_one();
        !self.wanted.swap(true, Ordering::SeqCst)
    }

    /// Makes the calls as they come, on the main thread, until `stop`.
    pub(crate) fn serve(&self, stop: &AtomicBool) {
        let mut queue = self.queue();
        loop {
            if let Some(job) = queue.pop_front() {
                drop(queue);
                job();
                queue = self.queue();
            } else if stop.load(Ordering::SeqCst) {
                return;
            } else {
                queue = self.came.wait(queue).unwrap_or_else(|e| e.into_inner());
            }
        }
    }

    /// Has [`Calls::serve`] look at `stop` again.
    pub(crate) fn stopped(&self) {
        let _queue = self.queue();
        self.came.notify_all();
    }
}

/// What a caller waits for.
struct Reply<R> {
    result: Mutex<Option<std::thread::Result<R>>>,
    made: Condvar,
}

/// Runs `work` on the main thread of the program and returns its result.
/// The calling task parks meanwhile; a caller that cannot park holds up
/// its thread. Outside a scheduler, `work` runs where it is called.
///
/// Cancellation does not stop `work`: this waits until it finishes.
#[inline(never)]
pub fn on_main_thread<R: Send + 'static>(work: impl FnOnce() -> R + Send + 'static) -> R {
    let Some(scheduler) = crate::sched::current() else {
        return work();
    };
    let calls = scheduler.main_calls();
    let waker = if can_park() { Waker::current() } else { None };
    if calls.is_this_thread() && (waker.is_none() || crate::task::pinned()) {
        // It would wait for itself.
        return crate::blocking::blocking(work);
    }
    let reply = Arc::new(Reply {
        result: Mutex::new(None),
        made: Condvar::new(),
    });
    let answer = reply.clone();
    let first = calls.push(Box::new(move || {
        // A panic is carried back to the caller.
        let value = catch_unwind(AssertUnwindSafe(work));
        let mut result = answer.result.lock().unwrap_or_else(|e| e.into_inner());
        *result = Some(value);
        // Under the lock: the task cannot see the result, go on and end
        // before its waker was used.
        match waker {
            Some(waker) => waker.wake(),
            None => answer.made.notify_one(),
        }
    }));
    if first {
        scheduler.want_main_thread();
    }
    let value = loop {
        let mut result = reply.result.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(value) = result.take() {
            break value;
        }
        if waker.is_some() {
            drop(result);
            park();
        } else {
            drop(reply.made.wait(result).unwrap_or_else(|e| e.into_inner()));
        }
    };
    match value {
        Ok(value) => value,
        Err(panic) => resume_unwind(panic),
    }
}

/// Runs `work` on the main thread for the Hex task that called it.
///
/// # Safety
///
/// `work` must be safe to call once with `ctx` on another thread, and `ctx`
/// must stay alive until this function returns.
#[no_mangle]
pub unsafe extern "C" fn hex_on_main(work: unsafe extern "C" fn(*mut u8), ctx: *mut u8) {
    let ctx = ctx as usize;
    // SAFETY: as the caller promises.
    on_main_thread(move || unsafe { work(ctx as *mut u8) });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread::current;

    /// A Hex function that a crate calls holds its task to its thread, which
    /// can be the main thread: that cannot go and serve the call then.
    #[test]
    fn a_task_held_to_the_main_thread_makes_its_calls_itself() {
        let main = current().id();
        crate::sched::run(1, move || {
            let held = crate::task::Pinned::new();
            assert_eq!(current().id(), main);
            assert_eq!(on_main_thread(|| current().id()), main);
            drop(held);
            for _ in 0..3 {
                assert_eq!(on_main_thread(|| current().id()), main);
            }
            // Held to another thread now, as the main thread has left.
            let _held = crate::task::Pinned::new();
            assert_ne!(current().id(), main);
            assert_eq!(on_main_thread(|| current().id()), main);
        })
        .unwrap();
    }
}
