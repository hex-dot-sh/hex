//! Parking and waking (D425): [`park`], [`Waker::wake`] and what a worker
//! does with a task that switched back to it.

use std::sync::Arc;

use super::on_threads::{run, spawn};
use super::*;
use crate::sync::atomic::AtomicBool;
use crate::sync::{model, Mutex};

/// A flag, and who waits for it, as all code that wakes tasks has them: the
/// wake is under the lock that the task takes before it goes on.
#[derive(Default)]
struct Flag {
    /// Set and read with `Relaxed`: what a wake makes the task see comes
    /// from the wake itself (see [`park`]).
    set: AtomicBool,
    waiting: Mutex<()>,
}

impl Flag {
    fn wake(&self, task: Waker) {
        let _waiting = self.waiting.lock().unwrap();
        self.set.store(true, Ordering::Relaxed);
        task.wake();
    }

    fn wait(&self) {
        while !self.set.load(Ordering::Relaxed) {
            park();
        }
        drop(self.waiting.lock().unwrap());
    }
}

/// Before the park, while the task switches back, or once it is parked.
#[test]
fn a_wake_is_not_lost_whenever_it_comes() {
    model(None, || {
        run(|| {
            let flag = Arc::new(Flag::default());
            let (waking, me) = (flag.clone(), Waker::current().unwrap());
            spawn(move || waking.wake(me));
            flag.wait();
        })
    });
}

/// Two wakes for two things: the task sees both, however they fall
/// together, is queued once at a time, and neither comes after its end.
#[test]
fn two_wakes_at_once_are_both_seen() {
    model(3, || {
        run(|| {
            let me = Waker::current().unwrap();
            let flags = [(); 2].map(|_| Arc::new(Flag::default()));
            for flag in flags.clone() {
                spawn(move || flag.wake(me));
            }
            for flag in flags {
                flag.wait();
            }
        })
    });
}

/// A task that lets others run and is woken meanwhile does not park for
/// good after.
#[test]
fn a_wake_during_a_yield_is_kept() {
    model(None, || {
        run(|| {
            let flag = Arc::new(Flag::default());
            let (waking, me) = (flag.clone(), Waker::current().unwrap());
            spawn(move || waking.wake(me));
            yield_now();
            flag.wait();
        })
    });
}
