//! The locks, atomics, thread-locals and clock of the code between tasks:
//! Rust's own, and those of `loom` with the feature of that name (D425,
//! `scripts/loom.py`), under which a small test, a model, runs in every
//! order of its threads that the memory model allows. The models are in
//! `src/models/`, each a part of the module it tests.
//!
//! What a model runs is the runtime's own code. Only this differs:
//!
//! - a task is a thread of loom ([`crate::task::on_threads`]) and parks and
//!   wakes through the same states, without a stack to switch to; the models
//!   of the scheduler run its workers, which do switch stacks;
//! - a task that ended, or an object that was freed, stays in memory until
//!   the model starts again, marked [`Alive::end`]: using it then is an
//!   error, and so is a use that nothing orders before its end;
//! - the clock moves only when a model moves it ([`clock::advance`]);
//! - the deques of `crossbeam` and the poll of `mio` are simple ones, with
//!   a lock ([`deque`], [`mio`]).
//!
//! Trusted, not modelled: Rust's `Arc`, whose counts loom does not see, and
//! the locks of the modules that do not take theirs from here.

#[cfg(not(feature = "loom"))]
mod real {
    pub use std::collections::HashMap;
    pub use std::hint::spin_loop;
    pub use std::sync::{atomic, Condvar, Mutex, MutexGuard};
    pub use std::thread::{yield_now, Builder};

    pub use crossbeam_deque as deque;
    pub use mio;

    use std::time::{Duration, Instant};

    /// The time now, on the clock that never goes back.
    #[inline(always)]
    pub fn now() -> Instant {
        Instant::now()
    }

    /// Waits until `condvar` is notified, or for `at_most`.
    #[inline(always)]
    pub fn wait_a_while<T>(condvar: &Condvar, guard: MutexGuard<'_, T>, at_most: Duration) {
        let _ = condvar.wait_timeout(guard, at_most);
    }

    /// `static` items, which loom makes anew each time a model starts.
    macro_rules! statics {
        ($($(#[$attr:meta])* static $name:ident: $t:ty = $value:expr;)*) => {
            $($(#[$attr])* static $name: $t = $value;)*
        };
    }

    /// `thread_local!`, of loom's threads in a model.
    macro_rules! locals {
        ($($(#[$attr:meta])* static $name:ident: $t:ty = const { $value:expr };)*) => {
            std::thread_local! {
                $($(#[$attr])* static $name: $t = const { $value };)*
            }
        };
    }

    /// An array of so many `AtomicPtr`, all null.
    macro_rules! no_pointers {
        ($count:expr) => {
            [const { AtomicPtr::new(std::ptr::null_mut()) }; $count]
        };
    }

    pub(crate) use {locals, no_pointers, statics};
}

#[cfg(not(feature = "loom"))]
pub(crate) use real::*;

#[cfg(feature = "loom")]
mod model;

#[cfg(feature = "loom")]
pub(crate) use model::*;
