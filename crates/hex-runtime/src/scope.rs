//! `Task.scope` and the tasks spawned in it, `Task.timeout`, and
//! cancellation (reference §12, D49, T68, T69).
//!
//! A scope runs its closure on the task that opened it, then waits for
//! every task spawned in it, so none outlives the scope. A panic in one of
//! them cancels the scope, which stops the closure and the other tasks, and
//! becomes the scope's panic, which the caller of `Task.scope`, `Task.both`
//! or `Task.map` unwinds with in turn; a panic of the closure itself does
//! the same.
//!
//! Cancelling a scope cancels the scopes opened inside it too. A cancelled
//! task stops at its next suspension point, where the runtime tells the
//! compiled code, which unwinds as for a panic but without a message: when
//! its budget runs out (D30), when it sleeps, after a file call, and when
//! it waits for a scope. A task asleep is woken for it. `Task.timeout` runs
//! its closure in a scope of its own, on the same task, and cancels it
//! when the time is up.
//!
//! The stdlib (`lib/core/Task.hex`) wraps each closure so it returns an
//! `outcome`: `Done(value)` as a heap object, whatever the value's type.
//! The runtime hands those objects back, or [`FAILED`], the `Failed`
//! constructor, for a panic or a cancellation, or `TimedOut`; for a panic
//! the stdlib then unwinds with the panic the runtime put in the task's
//! header. Closures are called through small functions the compiler
//! writes, whose addresses come with each call.
//!
//! Scopes are numbered and kept in a table while they are open, so a scope
//! a closure kept after it ended is found to have ended, not used after
//! it was freed. The task's header points to the scope the running code
//! belongs to, for the checks.

use std::any::Any;
use std::sync::atomic::AtomicUsize;
use std::sync::{Arc, OnceLock, Weak};
use std::time::Duration;

use crate::object::{hex_dec, hex_share, Header, HEADER_SIZE, STATIC_RC};
use crate::panic::Failure;
use crate::string::hex_string_new;
use crate::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use crate::sync::{statics, HashMap, Mutex, MutexGuard};
use crate::task::{park, TaskHeader, Waker};
use crate::unwind::{current_header, enter, take_failure, Entry};
use crate::value::{self, abi, Borrowed, Call, Own, Text};

/// A constructor without fields of the stdlib's `outcome` type, never
/// counted or freed.
#[repr(C)]
struct Tagged {
    header: Header,
    tag: u64,
}

const fn tagged(tag: u64) -> Tagged {
    Tagged {
        header: Header {
            rc: STATIC_RC,
            size: (HEADER_SIZE + 8) as u64,
            drop: None,
        },
        tag,
    }
}

/// `Failed`, tag 0, and `TimedOut`, tag 2; `Done(value)` is tag 1.
static FAILED: Tagged = tagged(0);
static TIMED_OUT: Tagged = tagged(2);

pub(crate) fn failed() -> *mut Header {
    (&raw const FAILED).cast_mut().cast()
}

fn timed_out() -> *mut Header {
    (&raw const TIMED_OUT).cast_mut().cast()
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
    /// It panicked or was cancelled.
    Failed,
}

#[derive(Default)]
struct State {
    /// The tasks whose outcome the scope's task asks for. Of any other, which
    /// a scope may start without end, nothing is kept (D485).
    children: Vec<Child>,
    /// How many tasks have not ended, of both kinds.
    running: usize,
    /// One of the others panicked or was cancelled.
    cut: bool,
    /// The first panic among the children.
    failure: Option<Failure>,
    /// A child ended with neither a result nor a panic, and was not
    /// cancelled: a check of its test failed ([`crate::test`]).
    stopped: bool,
    /// The scope's own task, while it waits for its children.
    waiter: Option<Waker>,
    /// The tasks of this scope waiting in [`park_until`], which its
    /// cancellation wakes, by the key of their wait: every connection of
    /// a server waits in one scope, so adding and removing one must not
    /// walk them all (R13).
    waiting: HashMap<u64, Waker>,
    /// The scopes opened inside this one, which its cancellation cancels,
    /// by their key; each takes itself out as it is dropped.
    inner: HashMap<u64, Weak<Scope>>,
    /// The scope has ended: `Task.scope` saw no task running and went on,
    /// so no task may be spawned in it any more (R13).
    closed: bool,
}

pub struct Scope {
    /// Its key among its parent's inner scopes.
    key: u64,
    /// The scope this one was opened in.
    parent: Option<Arc<Scope>>,
    cancelled: AtomicBool,
    state: Mutex<State>,
    /// What runtime code keeps for the code that runs in this scope and
    /// the scopes inside it, on any task: the test a task runs (T76).
    context: Option<Arc<dyn Any + Send + Sync>>,
}

impl Scope {
    /// A new scope inside `parent`, cancelled already if `parent` is.
    fn new(parent: Option<Arc<Scope>>) -> Arc<Scope> {
        Scope::with_context(parent, None)
    }

    /// A new scope inside `parent` that carries `context`.
    fn with_context(
        parent: Option<Arc<Scope>>,
        context: Option<Arc<dyn Any + Send + Sync>>,
    ) -> Arc<Scope> {
        let scope = Arc::new(Scope {
            key: NEXT_WAIT.fetch_add(1, Ordering::Relaxed),
            parent: parent.clone(),
            cancelled: AtomicBool::new(false),
            state: Mutex::new(State::default()),
            context,
        });
        if let Some(parent) = parent {
            {
                let mut state = parent.lock();
                state.inner.insert(scope.key, Arc::downgrade(&scope));
            }
            // After the push: a cancellation either sees the new scope or
            // has set the flag already.
            if parent.is_cancelled() {
                scope.cancel();
            }
        }
        scope
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Cancels the scope and those inside it, and wakes their tasks that
    /// wait in [`park_until`]. With a list and not a call for each: a scope
    /// may be inside as many others as there are tasks, and this runs on the
    /// stack of one (D429).
    fn cancel(&self) {
        let mut next = self.cancel_this();
        while let Some(scope) = next.pop() {
            next.append(&mut scope.cancel_this());
        }
    }

    /// Cancels this scope alone, and gives those directly inside it: none
    /// when it was cancelled before, as they are then too, or will be.
    fn cancel_this(&self) -> Vec<Arc<Scope>> {
        if self.cancelled.swap(true, Ordering::AcqRel) {
            return Vec::new();
        }
        let state = self.lock();
        // Under the lock, so each task is still waiting.
        for waker in state.waiting.values() {
            waker.wake();
        }
        state.inner.values().filter_map(Weak::upgrade).collect()
    }

    /// Whether this scope, or one it is inside, is cancelled.
    pub fn is_cancelled(&self) -> bool {
        let mut scope = self;
        loop {
            if scope.cancelled.load(Ordering::Acquire) {
                return true;
            }
            match &scope.parent {
                Some(parent) => scope = parent,
                None => return false,
            }
        }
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

impl Drop for Scope {
    fn drop(&mut self) {
        if let Some(parent) = &self.parent {
            parent.lock().inner.remove(&self.key);
        }
    }
}

statics! {
    static SCOPES: OnceLock<Mutex<HashMap<u64, Arc<Scope>>>> = OnceLock::new();
    static NEXT: AtomicU64 = AtomicU64::new(1);
    static NEXT_WAIT: AtomicU64 = AtomicU64::new(0);
}

fn scopes() -> MutexGuard<'static, HashMap<u64, Arc<Scope>>> {
    SCOPES
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

fn find(id: u64) -> Option<Arc<Scope>> {
    scopes().get(&id).cloned()
}

fn header() -> *mut TaskHeader {
    current_header().expect("Hex code runs on a task")
}

/// The scope the running code belongs to.
fn current() -> Option<Arc<Scope>> {
    let header = current_header()?;
    // SAFETY: the running task's header, whose scope is held by whoever
    // set it while the code runs.
    unsafe {
        let scope = (*header).scope;
        if scope.is_null() {
            return None;
        }
        Arc::increment_strong_count(scope);
        Some(Arc::from_raw(scope))
    }
}

/// Runs `f` with `scope` as the running code's scope.
fn within<T>(scope: &Arc<Scope>, f: impl FnOnce() -> T) -> T {
    let header = header();
    // SAFETY: the running task's header; `scope` outlives the call.
    let outer = unsafe { std::mem::replace(&mut (*header).scope, Arc::as_ptr(scope)) };
    let result = f();
    // SAFETY: as above.
    unsafe { (*header).scope = outer };
    result
}

/// A scope that runtime code opens and cancels itself, such as the HTTP
/// server's (T73): the waits of code it runs stop when it is cancelled.
#[derive(Clone)]
pub struct Cancel(Arc<Scope>);

impl Default for Cancel {
    fn default() -> Self {
        Cancel(Scope::new(None))
    }
}

impl Cancel {
    /// A new scope inside the running code's, cancelled with it, which
    /// can also be cancelled on its own: one HTTP/2 stream's (R9).
    pub fn inside() -> Cancel {
        Cancel(Scope::new(current()))
    }

    /// The running code's own scope, for work that another thread does for it.
    pub(crate) fn running() -> Option<Cancel> {
        current().map(Cancel)
    }

    /// A new scope inside this one, as [`Cancel::inside`]: one
    /// connection's wait for a request (R10).
    pub fn child(&self) -> Cancel {
        Cancel(Scope::new(Some(self.0.clone())))
    }

    /// A scope inside the running code's scope, if any, that carries
    /// `context` for the code it runs (T76).
    pub fn with_context(context: Arc<dyn Any + Send + Sync>) -> Cancel {
        Cancel(Scope::with_context(current(), Some(context)))
    }

    pub fn cancel(&self) {
        self.0.cancel();
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.is_cancelled()
    }

    /// Runs `f`, on a task, with this as the running code's scope.
    pub fn run<T>(&self, f: impl FnOnce() -> T) -> T {
        within(&self.0, f)
    }
}

/// The innermost context of type `T` that the running code's scope, or one
/// it is inside, carries (see [`Cancel::with_context`]).
pub fn context<T: Any + Send + Sync>() -> Option<Arc<T>> {
    let mut scope = current();
    while let Some(s) = scope {
        if let Some(found) = s.context.clone().and_then(|c| c.downcast::<T>().ok()) {
            return Some(found);
        }
        scope = s.parent.clone();
    }
    None
}

/// Counts the overrides of one kind that are running somewhere (T162), so
/// code that asks for one skips the walk up the scopes while there are
/// none, as in every program outside its tests.
#[derive(Default)]
pub struct Overrides(AtomicUsize);

impl Overrides {
    pub const fn new() -> Overrides {
        Overrides(AtomicUsize::new(0))
    }

    /// The innermost context of type `T`, as [`context`], when an override
    /// of this kind runs anywhere.
    pub fn find<T: Any + Send + Sync>(&self) -> Option<Arc<T>> {
        if self.0.load(Ordering::Acquire) == 0 {
            return None;
        }
        context::<T>()
    }

    /// Runs `closure` through `call` with `context` for it and the tasks
    /// it starts, as the test overrides of stdlib §7 do
    /// (`Time.withFixed`, `Env.withVars`, `Log.collect`). Gives the
    /// closure's object, or `Failed` when it panicked or was cancelled;
    /// the context is let go either way.
    pub fn run(
        &self,
        context: Arc<dyn Any + Send + Sync>,
        closure: Borrowed<'_, value::Func>,
        call: Call,
    ) -> Own<value::Any> {
        struct Running<'a>(&'a AtomicUsize);
        impl Drop for Running<'_> {
            fn drop(&mut self) {
                self.0.fetch_sub(1, Ordering::AcqRel);
            }
        }
        self.0.fetch_add(1, Ordering::AcqRel);
        let _running = Running(&self.0);
        let scope = Cancel::with_context(context);
        value::or_failed(call.run_in(&scope, closure))
    }
}

/// Whether the running code's scope, or one it is inside, is cancelled.
pub fn cancelled() -> bool {
    let Some(header) = current_header() else {
        return false;
    };
    // SAFETY: as in `current`; the scope is only looked at, so no
    // reference of its own is needed.
    unsafe {
        let scope = (*header).scope;
        !scope.is_null() && (*scope).is_cancelled()
    }
}

/// Parks the running task until `ready` holds, or until it is cancelled;
/// gives whether `ready` held. A task that may be woken by something else
/// calls `ready` again each time.
pub fn park_until(mut ready: impl FnMut() -> bool) -> bool {
    let Some(scope) = current() else {
        while !ready() {
            park();
        }
        return true;
    };
    let key = NEXT_WAIT.fetch_add(1, Ordering::Relaxed);
    if let Some(waker) = Waker::current() {
        scope.lock().waiting.insert(key, waker);
    }
    let done = loop {
        if ready() {
            break true;
        }
        if scope.is_cancelled() {
            break false;
        }
        park();
    };
    scope.lock().waiting.remove(&key);
    done
}

/// Puts `failure` in the running task's header, for the stdlib to unwind
/// with, and gives `Failed`.
fn fail_with(failure: Failure) -> *mut Header {
    let header = header();
    // SAFETY: the running task's header; it is not unwinding now.
    unsafe {
        let old = std::mem::replace(&mut (*header).failure, Box::into_raw(Box::new(failure)));
        if !old.is_null() {
            drop(Box::from_raw(old));
        }
    }
    failed()
}

/// `Task.scope`: runs `closure` with a new scope through `call`, then
/// waits for the scope's tasks. Gives the closure's `outcome`, or `Failed`
/// when the closure or a task panicked, or one of them was cancelled. Takes
/// over the closure, so what it holds is released before the wait (D31).
///
/// # Safety
///
/// `closure` must be a closure `Task.scope => outcome<'a>`, and `call` the
/// compiler's function that calls one.
#[no_mangle]
pub unsafe extern "C" fn hex_task_scope(closure: *mut Header, call: u64) -> *mut Header {
    let scope = Scope::new(current());
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    scopes().insert(id, scope.clone());
    // SAFETY: `call` is the compiler's function for this closure.
    let outcome = within(&scope, || unsafe {
        let call: Entry = std::mem::transmute(call as usize);
        enter(call, closure as usize, id as usize)
    });
    let own = match outcome {
        Some(_) => None,
        None => {
            scope.cancel();
            take_failure()
        }
    };
    let mut state = scope.wait(|state| state.running == 0);
    // Under the lock that saw no task running: a task that still holds the
    // scope's number cannot add one now.
    state.closed = true;
    scopes().remove(&id);
    // A task that was cut short did not do what the code after the scope
    // counts on. Without a panic it was cancelled from outside, and then so
    // is the scope's own task, or a check of its test failed.
    let mut cut = state.cut;
    for child in std::mem::take(&mut state.children) {
        match child {
            // A result no one asked for.
            // SAFETY: the scope owned the result.
            Child::Done(object) => unsafe { hex_dec(object.0) },
            Child::Failed => cut = true,
            Child::Running | Child::Taken => {}
        }
    }
    let failure = own.or_else(|| state.failure.take());
    drop(state);
    match (outcome, failure) {
        (Some(object), None) if !cut => object as *mut Header,
        (object, failure) => {
            if let Some(object) = object {
                // SAFETY: the closure's result, which nothing else holds.
                unsafe { hex_dec(object as *mut Header) };
            }
            // Without a failure, cancelled from outside or stopped by a
            // failed check: the caller unwinds without a message.
            failure.map_or_else(failed, fail_with)
        }
    }
}

/// The number of no scope: [`hex_task_start`] then starts a task that belongs
/// to none.
const APART: i64 = 0;

/// Runs `closure` through `call` on a new task of the scope `id` whose
/// outcome [`hex_task_await`] takes, and gives its number there (`Task.both`
/// and `Task.map`); -1 when the scope has ended and -2 when no task could
/// start. Takes over the closure.
///
/// # Safety
///
/// `closure` must be a closure `() => outcome<'a>`, and `call` the
/// compiler's function that calls one.
#[no_mangle]
pub unsafe extern "C" fn hex_task_spawn(id: i64, closure: *mut Header, call: u64) -> i64 {
    // SAFETY: as the caller says.
    unsafe { spawn(id, closure, call, true) }
}

/// `Task.spawn`: as [`hex_task_spawn`], for a task whose outcome nobody asks
/// for, so that it leaves nothing in the scope once it has ended. Gives 0
/// when it started one.
///
/// For [`APART`] the task is in no scope (`Task.apart`, D483): nothing
/// cancels it, nobody gets what it gives or its panic, and only the end of
/// the program waits for it.
///
/// # Safety
///
/// As [`hex_task_spawn`].
#[no_mangle]
pub unsafe extern "C" fn hex_task_start(id: i64, closure: *mut Header, call: u64) -> i64 {
    // SAFETY: as the caller says.
    unsafe { spawn(id, closure, call, false) }
}

/// [`hex_task_spawn`] when `asked` for its outcome, and else
/// [`hex_task_start`].
///
/// # Safety
///
/// As those.
unsafe fn spawn(id: i64, closure: *mut Header, call: u64, asked: bool) -> i64 {
    let scope = find(id as u64);
    if scope.is_none() && id != APART {
        // SAFETY: the closure was handed over.
        unsafe { hex_dec(closure) };
        return -1;
    }
    // The new task may run on another thread, and outlive this task's
    // arenas (T87).
    // SAFETY: a live closure, which this function holds.
    let closure = unsafe {
        let out = crate::arena::out_of_arenas(closure);
        hex_dec(closure);
        hex_share(out);
        out
    };
    let Some(scope) = scope else {
        let work = Object(closure);
        let started = crate::sched::spawn(move || {
            let work = work;
            // SAFETY: `call` is the compiler's function for this closure.
            let outcome = unsafe {
                let call: Entry = std::mem::transmute(call as usize);
                enter(call, work.0 as usize, 0)
            };
            drop(take_failure());
            if let Some(object) = outcome {
                // SAFETY: the closure's result, which nothing else holds.
                unsafe { hex_dec(object as *mut Header) };
            }
        });
        if started.is_err() {
            // SAFETY: the closure never reached a task.
            unsafe { hex_dec(closure) };
            return -2;
        }
        return 0;
    };
    let index = {
        let mut state = scope.lock();
        if state.closed {
            drop(state);
            // SAFETY: the closure was handed over, and never ran.
            unsafe { hex_dec(closure) };
            return -1;
        }
        state.running += 1;
        asked.then(|| {
            state.children.push(Child::Running);
            state.children.len() - 1
        })
    };
    let work = Object(closure);
    let task_scope = scope.clone();
    let started = crate::sched::spawn(move || {
        let work = work;
        if task_scope.is_cancelled() {
            // SAFETY: the closure this task was given, never run.
            unsafe { hex_dec(work.0) };
            finish(&task_scope, index, None, None);
            return;
        }
        // SAFETY: `call` is the compiler's function for this closure.
        let outcome = within(&task_scope, || unsafe {
            let call: Entry = std::mem::transmute(call as usize);
            enter(call, work.0 as usize, 0)
        });
        finish(&task_scope, index, outcome, take_failure());
    });
    if started.is_err() {
        let message = "cannot start a task".to_string();
        let text = crate::panic::panic_text(&message, None);
        finish(&scope, index, None, Some(Failure { message, text }));
        // SAFETY: the closure never reached a task.
        unsafe { hex_dec(closure) };
        return -2;
    }
    index.unwrap_or(0) as i64
}

/// Records how a task of `scope` ended, the one numbered `index` or one whose
/// outcome nobody asks for, cancels the scope for the first
/// panic, and wakes the scope's task. `outcome` is `None` and `failure` is
/// too for a task that was cancelled, and for one whose test's check
/// failed, which cancels the scope as a panic does.
fn finish(scope: &Scope, index: Option<usize>, outcome: Option<u64>, failure: Option<Failure>) {
    if let (None, Some(object)) = (index, outcome) {
        // Before the lock, as what the object holds may take locks of its own
        // as it goes.
        // SAFETY: what the task's closure gave, which nothing else holds.
        unsafe { hex_dec(object as *mut Header) };
    }
    let mut state = scope.lock();
    match (index, outcome) {
        (Some(index), Some(object)) => {
            state.children[index] = Child::Done(Object(object as *mut Header));
        }
        (Some(index), None) => state.children[index] = Child::Failed,
        (None, Some(_)) => {}
        (None, None) => state.cut = true,
    }
    state.running -= 1;
    let ends = outcome.is_none() && (failure.is_some() || !scope.is_cancelled());
    if ends && failure.is_none() {
        state.stopped = true;
    } else if ends && state.failure.is_none() {
        state.failure = failure;
    }
    // Under the lock: once `running` reaches 0 the scope's task may go on
    // and end.
    if let Some(waiter) = state.waiter.take() {
        waiter.wake();
    }
    drop(state);
    if ends {
        scope.cancel();
    }
}

/// Waits for task `index` of the scope `id` and gives its `outcome`, or
/// `Failed` as soon as any task of the scope has panicked: the stdlib then
/// unwinds with that panic, which ends the scope (`Task.both`,
/// `Task.map`). Also `Failed`, without a panic, when the task was
/// cancelled.
///
/// # Safety
///
/// Only the scope's own task may call it, once per task, while the scope
/// is open.
#[no_mangle]
pub unsafe extern "C" fn hex_task_await(id: i64, index: i64) -> *mut Header {
    let scope = find(id as u64).expect("an open scope");
    let index = index as usize;
    let mut state = scope.wait(|state| {
        state.failure.is_some() || state.stopped || !matches!(state.children[index], Child::Running)
    });
    if let Some(failure) = state.failure.clone() {
        drop(state);
        return fail_with(failure);
    }
    if state.stopped {
        return failed();
    }
    match std::mem::replace(&mut state.children[index], Child::Taken) {
        Child::Done(object) => object.0,
        Child::Failed => failed(),
        _ => unreachable!("a task's outcome is taken once"),
    }
}

/// The alarm of a `Task.timeout`: on the real clock, or on the frozen
/// one of `Time.withFixed`.
enum Alarm {
    Real(crate::reactor::Alarm),
    Fixed(crate::clock::FixedAlarm),
}

/// `Task.timeout`: runs `closure` through `call` on this task, in a scope
/// of its own that is cancelled after `ms` milliseconds. Gives the
/// closure's `outcome`; `TimedOut` when it was cancelled for the time;
/// `Failed` when it panicked, or was cancelled from outside. Takes over
/// the closure.
///
/// # Safety
///
/// `closure` must be a closure `() => outcome<'a>`, and `call` the
/// compiler's function that calls one.
#[no_mangle]
pub unsafe extern "C" fn hex_task_timeout(closure: *mut Header, call: u64, ms: i64) -> *mut Header {
    let scope = Scope::new(current());
    let late = Arc::new(AtomicBool::new(false));
    let fire = {
        let (scope, late) = (scope.clone(), late.clone());
        move || {
            late.store(true, Ordering::Release);
            scope.cancel();
        }
    };
    crate::sched::watch_here();
    // Under `Time.withFixed` the time is up when the frozen clock gets
    // there, never by the real one (D165). That one is meant by a time below
    // 0, by -1 less than it: what comes over the network keeps to it, and a
    // server that says nothing was waited for without an end (D497).
    let real = ms < 0;
    let ms = if real { -1 - ms } else { ms } as u64;
    let alarm = match crate::clock::fixed().filter(|_| !real) {
        Some(clock) => Alarm::Fixed(clock.after(ms.saturating_mul(1_000_000), Box::new(fire))),
        None => Alarm::Real(crate::reactor::after(Duration::from_millis(ms), fire)),
    };
    // SAFETY: `call` is the compiler's function for this closure.
    let outcome = within(&scope, || unsafe {
        let call: Entry = std::mem::transmute(call as usize);
        enter(call, closure as usize, 0)
    });
    match alarm {
        Alarm::Real(alarm) => alarm.stop(),
        Alarm::Fixed(alarm) => alarm.stop(),
    }
    if let Some(object) = outcome {
        return object as *mut Header;
    }
    match take_failure() {
        Some(failure) => fail_with(failure),
        None if late.load(Ordering::Acquire)
            && !scope.parent.as_ref().is_some_and(|p| p.is_cancelled()) =>
        {
            timed_out()
        }
        None => failed(),
    }
}

/// `Task.isolate`: runs `closure` through `call` on this task, in the
/// running code's scope. Gives the closure's `outcome`, or `Failed` when
/// it panicked, with the panic in the task's header, or was cancelled.
/// Takes over the closure.
///
/// # Safety
///
/// `closure` must be a closure `() => outcome<'a>`, and `call` the
/// compiler's function that calls one.
#[no_mangle]
pub unsafe extern "C" fn hex_task_isolate(closure: *mut Header, call: u64) -> *mut Header {
    // SAFETY: as this function's.
    unsafe { caught(closure, call, false) }
}

/// [`hex_task_isolate`] for code that takes something of the program's,
/// such as a place in a pool, and gives it back: when the task is cancelled
/// it stops only where it waits, and not for a `Shared` that another task
/// updates. Elsewhere, a task whose budget runs out between the two would
/// keep for good what it took. A closure that it runs
/// through [`hex_task_isolate`] stops as any other.
///
/// # Safety
///
/// As for [`hex_task_isolate`].
#[no_mangle]
pub unsafe extern "C" fn hex_task_steady(closure: *mut Header, call: u64) -> *mut Header {
    // SAFETY: as this function's.
    unsafe { caught(closure, call, true) }
}

/// Runs `closure` through `call`, as steady code or not; see the two above.
///
/// # Safety
///
/// As for [`hex_task_isolate`].
unsafe fn caught(closure: *mut Header, call: u64, steady: bool) -> *mut Header {
    let header = header();
    // SAFETY: the running task's header. `call` is the compiler's function
    // for this closure, and gives back here also when it unwound.
    let outcome = unsafe {
        let call: Entry = std::mem::transmute(call as usize);
        let outer = std::mem::replace(&mut (*header).steady, steady);
        let outcome = enter(call, closure as usize, 0);
        (*header).steady = outer;
        outcome
    };
    match outcome {
        Some(object) => object as *mut Header,
        None => match take_failure() {
            Some(failure) => fail_with(failure),
            None => failed(),
        },
    }
}

/// Whether the running task is unwinding for a panic, which `Failed`
/// came with; not when it was cancelled (`Task.isolate`).
#[no_mangle]
pub extern "C" fn hex_task_panicked() -> bool {
    // SAFETY: the running task's header.
    unsafe { !(*header()).failure.is_null() }
}

/// The message of the panic `Failed` came with, which it takes: the task
/// no longer unwinds for it (`Task.isolate`).
#[no_mangle]
pub extern "C" fn hex_task_panic_message() -> *mut Header {
    let message = take_failure().map(|f| f.message).unwrap_or_default();
    // SAFETY: the bytes of a live string.
    unsafe { hex_string_new(message.as_ptr(), message.len() as u64) }
}

/// All that is printed of that panic, with where it happened, which stays the
/// one the task unwinds for. For [`hex_task_panic_again`].
#[abi]
pub fn hex_task_panic_text() -> Own<Text> {
    // SAFETY: the running task's header, whose failure is live while it is
    // there.
    let failure = unsafe { (*header()).failure.as_ref() };
    value::text(failure.map_or("", |f| f.text.as_str()))
}

/// The task unwinds again for the panic that had this message and this text,
/// once the stdlib has undone something (`Task.undoing`): it is reported
/// where it happened, and not there.
#[abi]
pub fn hex_task_panic_again(message: &str, text: &str) {
    let (message, text) = (message.to_string(), text.to_string());
    fail_with(Failure { message, text });
}

/// Whether the running code was cancelled, for the stdlib to unwind after
/// a call that cannot be stopped midway, such as a file call.
#[no_mangle]
pub extern "C" fn hex_task_cancelled() -> bool {
    cancelled()
}

#[cfg(all(test, feature = "loom"))]
#[path = "models/scope.rs"]
mod models;

#[cfg(all(test, not(feature = "loom")))]
mod tests {
    use super::*;
    use crate::object::{live_objects, test_lock};

    unsafe extern "C" fn never(_: usize, _: usize) -> u64 {
        panic!("a task spawned in a scope that has ended ran")
    }

    #[test]
    fn a_scope_that_has_ended_takes_no_more_tasks() {
        // R13: a task that kept the scope's number may reach `Task.spawn`
        // after `Task.scope` saw no task running and went on. The spawn is
        // refused, and the closure released, rather than a task added that
        // no one waits for.
        let _lock = test_lock();
        let live = live_objects();
        crate::sched::run(1, move || {
            let scope = Scope::new(None);
            let id = NEXT.fetch_add(1, Ordering::Relaxed);
            scopes().insert(id, scope.clone());
            scope.lock().closed = true;
            let closure = crate::string::string_of(b"a closure");
            // SAFETY: an object handed over; the call is never made.
            let spawned =
                unsafe { hex_task_spawn(id as i64, closure, never as *const () as usize as u64) };
            assert_eq!(spawned, -1);
            assert_eq!(scope.lock().children.len(), 0);
            assert_eq!(scope.lock().running, 0);
            scopes().remove(&id);
        })
        .unwrap();
        assert_eq!(live_objects(), live);
    }

    unsafe extern "C" fn gives(closure: usize, _: usize) -> u64 {
        // SAFETY: the closure is handed over with the call.
        unsafe { hex_dec(closure as *mut Header) };
        crate::string::string_of(b"what it gives") as u64
    }

    unsafe extern "C" fn starts(closure: usize, id: usize) -> u64 {
        // SAFETY: the closure is handed over with the call.
        unsafe { hex_dec(closure as *mut Header) };
        let scope = find(id as u64).expect("an open scope");
        let gives = gives as *const () as usize as u64;
        for _ in 0..1000 {
            let closure = crate::string::string_of(b"a closure");
            // SAFETY: an object handed over, and the code it is for.
            assert_eq!(unsafe { hex_task_start(id as i64, closure, gives) }, 0);
        }
        assert!(scope.wait(|state| state.running == 0).children.is_empty());
        let closure = crate::string::string_of(b"a closure");
        // SAFETY: an object handed over, and the code it is for.
        assert_eq!(unsafe { hex_task_spawn(id as i64, closure, gives) }, 0);
        // SAFETY: the scope's own task, once.
        unsafe { hex_dec(hex_task_await(id as i64, 0)) };
        crate::string::string_of(b"what the scope gives") as u64
    }

    #[test]
    fn a_scope_keeps_nothing_of_the_tasks_that_ended() {
        // D485: 16 bytes of each stayed until the scope ended, so a program
        // that starts a task for each message, in a scope that lives as long
        // as the program, grew without end.
        let _lock = test_lock();
        let live = live_objects();
        crate::sched::run(1, move || {
            let closure = crate::string::string_of(b"a closure");
            // SAFETY: an object handed over, and the code it is for.
            let outcome = unsafe { hex_task_scope(closure, starts as *const () as usize as u64) };
            assert_ne!(outcome, failed());
            // SAFETY: what the closure gave.
            unsafe { hex_dec(outcome) };
        })
        .unwrap();
        assert_eq!(live_objects(), live);
    }

    static APART_RAN: AtomicU64 = AtomicU64::new(0);

    unsafe extern "C" fn rests(closure: usize, _: usize) -> u64 {
        // SAFETY: the closure is handed over with the call.
        unsafe { hex_dec(closure as *mut Header) };
        crate::reactor::sleep(Duration::from_millis(20));
        APART_RAN.fetch_add(1, Ordering::SeqCst);
        crate::string::string_of(b"what it gives") as u64
    }

    #[test]
    fn a_task_in_no_scope_outlives_the_one_that_started_it() {
        // D483: it goes on when that task is cancelled, which a driver needs
        // to tell its server so; the end of the program waits for it, and
        // what it gives is released.
        let _lock = test_lock();
        let live = live_objects();
        crate::sched::run(1, move || {
            let scope = Scope::new(None);
            within(&scope, || {
                let closure = crate::string::string_of(b"a closure");
                // SAFETY: an object handed over, and the code it is for.
                let spawned =
                    unsafe { hex_task_start(APART, closure, rests as *const () as usize as u64) };
                assert_eq!(spawned, 0);
                assert_eq!(scope.lock().running, 0);
            });
            scope.cancel();
            assert_eq!(APART_RAN.load(Ordering::SeqCst), 0);
        })
        .unwrap();
        assert_eq!(APART_RAN.load(Ordering::SeqCst), 1);
        assert_eq!(live_objects(), live);
    }

    #[test]
    fn scopes_take_themselves_out_of_the_one_around() {
        // R13: a server opens a scope for every request inside one that
        // lives as long as the server; each leaves it as it is dropped.
        let outer = Scope::new(None);
        for _ in 0..1000 {
            let inner = Scope::new(Some(outer.clone()));
            assert_eq!(outer.lock().inner.len(), 1);
            drop(inner);
        }
        assert_eq!(outer.lock().inner.len(), 0);
        let kept = Scope::new(Some(outer.clone()));
        outer.cancel();
        assert!(kept.is_cancelled());
    }

    #[test]
    fn scopes_inside_one_another_at_any_depth_are_cancelled() {
        // D429: one call for each scope ended the program at the end of the
        // stack, with 12,000 tasks that each wait in a scope of their own.
        let nest = || {
            let mut scopes = vec![Scope::new(None)];
            for _ in 0..5_000 {
                let around = scopes[scopes.len() - 1].clone();
                scopes.push(Scope::new(Some(around)));
            }
            let (first, last) = (&scopes[0], &scopes[scopes.len() - 1]);
            assert!(!last.is_cancelled());
            first.cancel();
            assert!(last.cancelled.load(Ordering::Acquire));
            // The innermost first: none is then the last to hold those around.
            while scopes.pop().is_some() {}
        };
        let small = std::thread::Builder::new().stack_size(128 * 1024);
        small.spawn(nest).unwrap().join().unwrap();
    }
}
