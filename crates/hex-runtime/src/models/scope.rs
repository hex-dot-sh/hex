//! Scopes (D425): none ends before its tasks, and a cancellation reaches
//! every task that waits, or is about to.

use super::*;
use crate::object::no_fields;
use crate::sync::{model, objects};
use crate::task::on_threads::{run, spawn};

/// A closure of the compiled code, whose code is one of the functions here:
/// a value without fields, as nothing here reads it.
fn closure() -> *mut Header {
    no_fields(0) as usize as *mut Header
}

fn code(f: Entry) -> u64 {
    f as usize as u64
}

/// The `Done(value)` a closure gives, as an object.
fn done() -> u64 {
    // SAFETY: an object without fields.
    unsafe { crate::object::hex_alloc(HEADER_SIZE as u64, None) as u64 }
}

/// `Task.scope` with `f`, which gets the scope's number.
fn scope(f: Entry) -> *mut Header {
    // SAFETY: `f` ignores its closure.
    unsafe { hex_task_scope(closure(), code(f)) }
}

/// A task of `Task.both` in the scope `id`, whose outcome may be asked for.
fn start(id: usize, f: Entry) -> i64 {
    // SAFETY: `f` ignores its closure.
    unsafe { hex_task_spawn(id as i64, closure(), code(f)) }
}

/// `Task.spawn` in the scope `id`.
fn start_unasked(id: usize, f: Entry) -> i64 {
    // SAFETY: `f` ignores its closure.
    unsafe { hex_task_start(id as i64, closure(), code(f)) }
}

statics! {
    /// How many tasks of the scope have not ended.
    static RUNNING: AtomicU64 = AtomicU64::new(0);
    /// The number of a scope, for a task outside it.
    static ID: AtomicU64 = AtomicU64::new(0);
}

unsafe extern "C" fn child(_: usize, _: usize) -> u64 {
    RUNNING.fetch_sub(1, Ordering::Relaxed);
    done()
}

/// Runs `f` in a scope, which must not end while a task of it runs.
fn no_task_is_left_by(f: Entry) {
    let value = scope(f);
    assert_eq!(RUNNING.load(Ordering::Relaxed), 0);
    // SAFETY: what the closure gave.
    unsafe { hex_dec(value) };
    assert_eq!(objects::live(), 0);
}

#[test]
fn a_scope_ends_after_its_tasks() {
    unsafe extern "C" fn two(_: usize, id: usize) -> u64 {
        RUNNING.fetch_add(2, Ordering::Relaxed);
        assert_eq!((start(id, child), start_unasked(id, child)), (0, 0));
        done()
    }
    model(2, || run(|| no_task_is_left_by(two)));
}

#[test]
fn also_after_the_tasks_that_its_tasks_start() {
    unsafe extern "C" fn parent(_: usize, _: usize) -> u64 {
        RUNNING.fetch_add(1, Ordering::Relaxed);
        let id = ID.load(Ordering::Relaxed) as usize;
        assert_eq!(start(id, child), 1);
        // SAFETY: neither is used.
        unsafe { child(0, 0) }
    }
    unsafe extern "C" fn one(_: usize, id: usize) -> u64 {
        ID.store(id as u64, Ordering::Relaxed);
        RUNNING.fetch_add(1, Ordering::Relaxed);
        start(id, parent);
        done()
    }
    model(2, || run(|| no_task_is_left_by(one)));
}

/// A task outside kept the scope's number: its task runs before the scope
/// ends, or never.
#[test]
fn a_task_from_outside_comes_in_time_or_not_at_all() {
    unsafe extern "C" fn empty(_: usize, id: usize) -> u64 {
        ID.store(id as u64, Ordering::Release);
        done()
    }
    model(3, || {
        run(|| {
            spawn(|| {
                let id = ID.load(Ordering::Acquire);
                RUNNING.fetch_add(1, Ordering::SeqCst);
                if id == 0 || start(id as usize, child) < 0 {
                    RUNNING.fetch_sub(1, Ordering::SeqCst);
                } else {
                    ID.store(0, Ordering::SeqCst);
                }
            });
            let value = scope(empty);
            if ID.load(Ordering::SeqCst) == 0 {
                assert_eq!(RUNNING.load(Ordering::SeqCst), 0);
            }
            // SAFETY: what the closure gave.
            unsafe { hex_dec(value) };
        })
    });
}

/// The scope's task gets what each task gave, whichever ends first.
#[test]
fn the_values_of_tasks_come_to_the_scope() {
    unsafe extern "C" fn both(_: usize, id: usize) -> u64 {
        RUNNING.fetch_add(2, Ordering::Relaxed);
        let tasks = [start(id, child), start(id, child)];
        for task in tasks {
            // SAFETY: the scope's own task, once for each.
            unsafe {
                let value = hex_task_await(id as i64, task);
                assert_ne!(value, failed());
                objects::changed(value as usize);
                hex_dec(value);
            }
        }
        done()
    }
    model(2, || run(|| no_task_is_left_by(both)));
}

/// A task that is about to wait as its scope is cancelled.
#[test]
fn a_cancelled_task_does_not_wait() {
    model(None, || {
        run(|| {
            let cancel = Cancel::default();
            let cancelled = cancel.clone();
            spawn(move || cancelled.cancel());
            assert!(!cancel.run(|| park_until(|| false)));
        })
    });
}

/// A scope that is opened in another as that one is cancelled.
#[test]
fn a_scope_opened_as_the_outer_one_is_cancelled_is_cancelled() {
    model(3, || {
        run(|| {
            let outer = Cancel::default();
            let cancelled = outer.clone();
            spawn(move || cancelled.cancel());
            let inner = outer.child();
            assert!(!inner.run(|| park_until(|| false)));
        })
    });
}

/// `Task.timeout` with `f`, for a millisecond, as the reactor runs.
fn in_time(f: Entry) {
    model(2, move || {
        let reactor = crate::reactor::models::running();
        run(move || {
            // SAFETY: `f` ignores its closure; what it gave is given back.
            unsafe { hex_dec(hex_task_timeout(closure(), code(f), 1)) };
        });
        drop(reactor);
        assert_eq!(objects::live(), 0);
    });
}

/// The time is up as the closure ends: the alarm wakes no task that has
/// gone on, and perhaps ended.
#[test]
fn the_time_is_up_as_the_closure_ends() {
    unsafe extern "C" fn quick(_: usize, _: usize) -> u64 {
        done()
    }
    in_time(quick);
}

#[test]
fn the_time_ends_a_closure_that_waits() {
    unsafe extern "C" fn waits(_: usize, _: usize) -> u64 {
        assert!(!park_until(|| false));
        done()
    }
    in_time(waits);
}

/// Two tasks of a scope panic at once: it has one of the panics, and its
/// other tasks stop.
#[test]
fn a_panic_stops_the_other_tasks() {
    model(1, || {
        run(|| {
            let cancel = Cancel::default();
            let scope = cancel.0.clone();
            {
                let mut state = scope.lock();
                state.children = vec![Child::Running, Child::Running, Child::Running];
                state.running = 3;
            }
            for index in [0, 1] {
                let scope = scope.clone();
                spawn(move || {
                    let message = index.to_string();
                    let text = message.clone();
                    finish(&scope, Some(index), None, Some(Failure { message, text }));
                });
            }
            spawn(move || {
                assert!(!cancel.run(|| park_until(|| false)));
                finish(&cancel.0, Some(2), None, None);
            });
            let mut state = scope.wait(|state| state.running == 0);
            assert!(state.failure.take().is_some());
        })
    });
}
