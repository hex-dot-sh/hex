//! `Task.scope` and the tasks spawned in it (reference §12, D49, T68).
//!
//! A scope runs its closure on the task that opened it, then waits for
//! every task spawned in it, so none outlives the scope. A panic in one of
//! them cancels the others and becomes the scope's panic, which the caller
//! of `Task.scope`, `Task.both` or `Task.map` unwinds with in turn; a panic
//! of the closure itself does the same. Cancelled tasks stop at their next
//! suspension point (T69 adds those checks; until then they run to the
//! end).
//!
//! The stdlib (`lib/std/task.hex`) wraps each closure so it returns an
//! `outcome`: `Done(value)` as a heap object, whatever the value's type.
//! The runtime hands those objects back, or [`FAILED`], the `Failed`
//! constructor, for a panic; the stdlib then unwinds with the panic the
//! runtime put in the task's header. Closures are called through small
//! functions the compiler writes, whose addresses come with each call.
//!
//! Scopes are numbered and kept in a table while they are open, so a scope
//! a closure kept after it ended is found to have ended, not used after
//! it was freed.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use crate::object::{hex_dec, hex_share, Header, HEADER_SIZE, STATIC_RC};
use crate::task::{park, Waker};
use crate::unwind::{current_header, enter, take_failure, Entry};

/// The `Failed` constructor of the stdlib's `outcome` type: tag 0, no
/// fields, never counted or freed.
#[repr(C)]
struct Tagged {
    header: Header,
    tag: u64,
}

static FAILED: Tagged = Tagged {
    header: Header {
        rc: STATIC_RC,
        size: (HEADER_SIZE + 8) as u64,
        drop: None,
    },
    tag: 0,
};

fn failed() -> *mut Header {
    (&raw const FAILED).cast_mut().cast()
}

/// An object handed between tasks.
#[derive(Clone, Copy)]
struct Object(*mut Header);

// SAFETY: a closure is shared before another task gets it, and a result
// is handed over only once the task that made it has finished.
unsafe impl Send for Object {}

enum Child {
    Running,
    /// Its `outcome`, until the scope's task takes it.
    Done(Object),
    Taken,
    Failed,
}

#[derive(Default)]
struct State {
    children: Vec<Child>,
    running: usize,
    /// The text of the first panic among the children.
    failure: Option<String>,
    /// The scope's own task, while it waits.
    waiter: Option<Waker>,
}

pub struct Scope {
    /// The scope the opening task was spawned in, whose cancellation is
    /// this one's too.
    parent: Option<Arc<Scope>>,
    cancelled: AtomicBool,
    state: Mutex<State>,
}

impl Scope {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
    }

    /// Whether this scope, or one it is inside, is cancelled.
    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
            || self.parent.as_ref().is_some_and(|p| p.is_cancelled())
    }

    /// Waits on the scope's task until `ready` holds.
    fn wait(&self, mut ready: impl FnMut(&mut State) -> bool) -> MutexGuard<'_, State> {
        loop {
            let mut state = self.lock();
            if ready(&mut state) {
                return state;
            }
            state.waiter = Waker::current();
            drop(state);
            park();
        }
    }
}

static SCOPES: OnceLock<Mutex<HashMap<u64, Arc<Scope>>>> = OnceLock::new();
static NEXT: AtomicU64 = AtomicU64::new(1);

fn scopes() -> MutexGuard<'static, HashMap<u64, Arc<Scope>>> {
    SCOPES
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

fn find(id: u64) -> Option<Arc<Scope>> {
    scopes().get(&id).cloned()
}

/// Whether the running task's scope, or one it is inside, is cancelled.
pub fn cancelled() -> bool {
    let Some(header) = current_header() else {
        return false;
    };
    // SAFETY: the running task's header.
    let id = unsafe { (*header).scope };
    find(id).is_some_and(|scope| scope.is_cancelled())
}

/// Puts `text` in the running task's header, for the stdlib to unwind
/// with, and gives `Failed`.
fn fail_with(text: String) -> *mut Header {
    let header = current_header().expect("Hex code runs on a task");
    // SAFETY: the running task's header; it is not unwinding now.
    unsafe { (*header).failure = Box::into_raw(Box::new(text)) };
    failed()
}

/// `Task.scope`: runs `closure` with a new scope through `call`, then
/// waits for the scope's tasks. Gives the closure's `outcome`, or `Failed`
/// when the closure or a task panicked. Takes over the closure, so what it
/// holds is released before the wait (D31).
///
/// # Safety
///
/// `closure` must be a closure `Task.scope => outcome<'a>`, and `call` the
/// compiler's function that calls one.
#[no_mangle]
pub unsafe extern "C" fn hex_task_scope(closure: *mut Header, call: u64) -> *mut Header {
    let header = current_header().expect("Hex code runs on a task");
    // SAFETY: the running task's header.
    let parent = find(unsafe { (*header).scope });
    let scope = Arc::new(Scope {
        parent,
        cancelled: AtomicBool::new(false),
        state: Mutex::new(State::default()),
    });
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    scopes().insert(id, scope.clone());
    // SAFETY: `call` is the compiler's function for this closure.
    let outcome = unsafe {
        let call: Entry = std::mem::transmute(call as usize);
        enter(call, closure as usize, id as usize)
    };
    let own = match outcome {
        Some(_) => None,
        None => {
            scope.cancel();
            take_failure()
        }
    };
    let mut state = scope.wait(|state| state.running == 0);
    scopes().remove(&id);
    // Results no one asked for.
    for child in std::mem::take(&mut state.children) {
        if let Child::Done(object) = child {
            // SAFETY: the scope owned the result.
            unsafe { hex_dec(object.0) };
        }
    }
    let failure = own.or_else(|| state.failure.take());
    drop(state);
    match (outcome, failure) {
        (_, Some(text)) => {
            if let Some(object) = outcome {
                // SAFETY: the closure's result, which nothing else holds.
                unsafe { hex_dec(object as *mut Header) };
            }
            fail_with(text)
        }
        (Some(object), None) => object as *mut Header,
        (None, None) => unreachable!("an unwind always has a failure"),
    }
}

/// `Task.spawn`: runs `closure` through `call` on a new task of the scope
/// `id`, and gives its number there; -1 when the scope has ended and -2
/// when no task could start. Takes over the closure.
///
/// # Safety
///
/// `closure` must be a closure `() => outcome<'a>`, and `call` the
/// compiler's function that calls one.
#[no_mangle]
pub unsafe extern "C" fn hex_task_spawn(id: i64, closure: *mut Header, call: u64) -> i64 {
    let Some(scope) = find(id as u64) else {
        // SAFETY: the closure was handed over.
        unsafe { hex_dec(closure) };
        return -1;
    };
    // The new task may run on another thread.
    // SAFETY: a live closure, which this function holds.
    unsafe { hex_share(closure) };
    let index = {
        let mut state = scope.lock();
        state.children.push(Child::Running);
        state.running += 1;
        state.children.len() - 1
    };
    let work = Object(closure);
    let task_scope = scope.clone();
    let started = crate::sched::spawn(move || {
        let work = work;
        let header = current_header().expect("a task");
        // SAFETY: this task's header.
        unsafe { (*header).scope = id as u64 };
        // SAFETY: `call` is the compiler's function for this closure.
        let outcome = unsafe {
            let call: Entry = std::mem::transmute(call as usize);
            enter(call, work.0 as usize, 0)
        };
        finish(&task_scope, index, outcome, take_failure());
    });
    if started.is_err() {
        finish(
            &scope,
            index,
            None,
            Some("panic: cannot start a task\n".to_string()),
        );
        // SAFETY: the closure never reached a task.
        unsafe { hex_dec(closure) };
        return -2;
    }
    index as i64
}

/// Records how a task of `scope` ended and wakes the scope's task.
fn finish(scope: &Scope, index: usize, outcome: Option<u64>, failure: Option<String>) {
    let mut state = scope.lock();
    state.children[index] = match outcome {
        Some(object) => Child::Done(Object(object as *mut Header)),
        None => Child::Failed,
    };
    state.running -= 1;
    if outcome.is_none() && state.failure.is_none() {
        state.failure = Some(failure.unwrap_or_else(|| "panic\n".to_string()));
        scope.cancel();
    }
    let waiter = state.waiter.take();
    drop(state);
    if let Some(waiter) = waiter {
        waiter.wake();
    }
}

/// Waits for task `index` of the scope `id` and gives its `outcome`, or
/// `Failed` as soon as any task of the scope has panicked: the stdlib then
/// unwinds with that panic, which ends the scope (`Task.both`,
/// `Task.map`).
///
/// # Safety
///
/// Only the scope's own task may call it, once per task, while the scope
/// is open.
#[no_mangle]
pub unsafe extern "C" fn hex_task_await(id: i64, index: i64) -> *mut Header {
    let scope = find(id as u64).expect("an open scope");
    let index = index as usize;
    let mut state = scope
        .wait(|state| state.failure.is_some() || !matches!(state.children[index], Child::Running));
    if let Some(text) = state.failure.clone() {
        drop(state);
        return fail_with(text);
    }
    match std::mem::replace(&mut state.children[index], Child::Taken) {
        Child::Done(object) => object.0,
        _ => unreachable!("a task's outcome is taken once"),
    }
}
