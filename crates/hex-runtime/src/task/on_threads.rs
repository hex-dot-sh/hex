//! Tasks for a model without workers (D425): each is a thread of loom,
//! which parks with the runtime's own [`park`](super::park) and is woken
//! with its own [`Waker::wake`](super::Waker::wake). What a worker does with
//! a task that switched back to it, the thread does itself. A task that
//! ended is not to be woken any more ([`Alive`]).

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use loom::thread::JoinHandle;

use super::{new_task, set_running, state, Running, Task};
use crate::sync::atomic::Ordering;

/// Enough for the format of a panic, which loom's own size is not.
const STACK: usize = 64 << 10;

/// The thread that is a task.
pub(crate) struct Thread {
    handle: loom::thread::Thread,
    /// Whether the task is in a queue, for a worker to take.
    queued: Cell<bool>,
}

impl Thread {
    /// What the worker does once the task switched back to it, and then
    /// waits until a worker would take the task from a queue again.
    pub(super) fn leave(&self, task: &Task, left: u8) {
        match left {
            state::PARKING => {
                if crate::sched::settle_parking(task) {
                    while !self.queued.replace(false) {
                        loom::thread::park();
                    }
                }
            }
            _ => {
                crate::sched::settle_yielded(task);
                loom::thread::yield_now();
            }
        }
    }

    /// Queues the task, which was parked.
    pub(super) fn queue(&self) {
        assert!(!self.queued.replace(true), "queued twice");
        self.handle.unpark();
    }
}

/// Whether the running code is a task on a thread of its own.
pub(crate) fn here() -> bool {
    // SAFETY: the running task is alive while it runs.
    super::running().is_some_and(|running| unsafe { (*running.task).thread.is_some() })
}

/// A task that was started.
#[derive(Clone)]
pub(crate) struct Started(Rc<Cell<Option<JoinHandle<()>>>>);

impl Started {
    /// Waits until the task has ended.
    pub(crate) fn join(self) {
        if let Some(thread) = self.0.take() {
            thread.join().expect("loom ends the model at a panic");
        }
    }
}

std::thread_local! {
    static STARTED: RefCell<Vec<Started>> = const { RefCell::new(Vec::new()) };
}

/// Runs `work` as a task on a thread of its own.
pub(crate) fn spawn(work: impl FnOnce() + Send + 'static) -> Started {
    let thread = loom::thread::Builder::new()
        .stack_size(STACK)
        .spawn(move || run_task(work))
        .expect("loom's threads start");
    let started = Started(Rc::new(Cell::new(Some(thread))));
    STARTED.with(|s| s.borrow_mut().push(started.clone()));
    started
}

/// Runs `work` as a task on this thread, the model's first, then waits for
/// the tasks that were started: loom ends a model with its first thread.
pub(crate) fn run(work: impl FnOnce()) {
    STARTED.take();
    run_task(work);
    while let Some(started) = STARTED.with(|s| s.borrow_mut().pop()) {
        started.join();
    }
}

fn run_task(work: impl FnOnce()) {
    // Any scheduler, so that the task can park: it is never asked.
    let scheduler = std::ptr::without_provenance(std::mem::align_of::<crate::sched::Shared>());
    let mut task = new_task(Box::new(|| ()), scheduler).expect("a stack");
    task.thread = Some(Thread {
        handle: loom::thread::current(),
        queued: Cell::new(false),
    });
    let task = Box::into_raw(task);
    let outer = set_running(Some(Running {
        scheduler: std::ptr::null_mut(),
        task,
    }));
    work();
    set_running(outer);
    // SAFETY: made above; what wakes it now is an error, which `alive`
    // finds, as it stays in memory.
    let task = unsafe { Box::from_raw(task) };
    task.state.swap(state::DONE, Ordering::AcqRel);
    task.alive.end();
    crate::sync::bury(task);
}
