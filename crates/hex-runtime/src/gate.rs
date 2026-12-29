//! What one task at a time may use while it waits.
//!
//! A task may go on on another worker after a wait, and a guard of
//! `std::sync::Mutex` must be released on the thread that took it: it may
//! not be held across a wait, a yield, a blocking call or a call of a Hex
//! closure. It would also hold up the whole worker of a second task that
//! wants it. A [`Gate`] may be held across all of these, and the tasks that
//! want it park meanwhile.

use std::collections::VecDeque;
use std::sync::Arc;

use crate::sync::atomic::{AtomicBool, Ordering};
use crate::sync::{Mutex, MutexGuard};
use crate::task::Waker;

/// One task at a time may hold it; others park until it is free.
#[derive(Default)]
pub struct Gate {
    state: Mutex<GateState>,
}

#[derive(Default)]
struct GateState {
    held: bool,
    waiting: VecDeque<Arc<Turn>>,
}

struct Turn {
    woken: AtomicBool,
    waker: Option<Waker>,
}

/// The gate, free again when this is dropped, on whatever thread.
pub struct Held<'a>(&'a Gate);

impl Gate {
    fn lock_state(&self) -> MutexGuard<'_, GateState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Takes the gate, or gives `None` when the task was cancelled while
    /// it waited.
    pub fn enter(&self) -> Option<Held<'_>> {
        self.enter_when(|woken| crate::scope::park_until(woken))
    }

    /// Takes the gate, however long that is, also for a cancelled task.
    pub fn enter_always(&self) -> Held<'_> {
        let waited = self.enter_when(|woken| {
            while !woken() {
                crate::task::park();
            }
            true
        });
        waited.expect("nothing stops this wait")
    }

    /// Takes the gate; `park` waits until what it is given holds, or gives
    /// `false` to stop waiting.
    fn enter_when(&self, park: impl Fn(&mut dyn FnMut() -> bool) -> bool) -> Option<Held<'_>> {
        loop {
            let turn = {
                let mut state = self.lock_state();
                if !state.held {
                    state.held = true;
                    return Some(Held(self));
                }
                let turn = Arc::new(Turn {
                    woken: AtomicBool::new(false),
                    waker: Waker::current(),
                });
                state.waiting.push_back(turn.clone());
                turn
            };
            let woken = if turn.waker.is_some() {
                park(&mut || turn.woken.load(Ordering::Acquire))
            } else {
                while !turn.woken.load(Ordering::Acquire) {
                    crate::sync::yield_now();
                }
                true
            };
            if !woken {
                let mut state = self.lock_state();
                if turn.woken.load(Ordering::Acquire) {
                    // Woken as the cancellation came: pass the turn on.
                    wake_first(&mut state.waiting);
                } else {
                    state.waiting.retain(|t| !Arc::ptr_eq(t, &turn));
                }
                return None;
            }
        }
    }
}

/// Wakes the first task that waits, under the gate's lock, which the task
/// takes before it goes on.
fn wake_first(waiting: &mut VecDeque<Arc<Turn>>) {
    if let Some(next) = waiting.pop_front() {
        next.woken.store(true, Ordering::Release);
        if let Some(waker) = next.waker {
            waker.wake();
        }
    }
}

impl Drop for Held<'_> {
    fn drop(&mut self) {
        let mut state = self.0.lock_state();
        state.held = false;
        wake_first(&mut state.waiting);
    }
}

/// A value one task at a time uses, which may wait meanwhile: taken out
/// of its place for that long, so no lock is held.
pub struct Gated<T> {
    gate: Gate,
    value: Mutex<Option<T>>,
}

/// The value while a task uses it, put back after, also by a panic.
struct Taken<'a, T> {
    place: &'a Mutex<Option<T>>,
    value: Option<T>,
}

impl<T> Drop for Taken<'_, T> {
    fn drop(&mut self) {
        *self.place.lock().unwrap_or_else(|e| e.into_inner()) = self.value.take();
    }
}

impl<T> Gated<T> {
    pub fn new(value: T) -> Gated<T> {
        Gated {
            gate: Gate::default(),
            value: Mutex::new(Some(value)),
        }
    }

    /// Runs `f` with the value, once no other task uses it; `None` when
    /// the task was cancelled while it waited for that.
    pub fn with<R>(&self, f: impl FnOnce(&mut T) -> R) -> Option<R> {
        let _held = self.gate.enter()?;
        self.try_with(f)
    }

    /// Runs `f` with the value, unless another task uses it. A value is
    /// used with this alone or with [`Gated::with`] alone.
    pub fn try_with<R>(&self, f: impl FnOnce(&mut T) -> R) -> Option<R> {
        let value = (self.value.lock().unwrap_or_else(|e| e.into_inner())).take()?;
        let mut taken = Taken {
            place: &self.value,
            value: Some(value),
        };
        taken.value.as_mut().map(f)
    }

    /// Whether no thread holds the lock of the value's place.
    #[cfg(test)]
    pub fn is_unlocked(&self) -> bool {
        self.value.try_lock().is_ok()
    }
}

#[cfg(all(test, feature = "loom"))]
#[path = "models/gate.rs"]
mod models;

#[cfg(all(test, not(feature = "loom")))]
mod tests {
    use super::*;
    use crate::scope::Cancel;
    use std::sync::atomic::AtomicUsize;
    use std::time::Duration;

    #[test]
    fn one_task_at_a_time_holds_a_gate_across_waits() {
        static INSIDE: AtomicUsize = AtomicUsize::new(0);
        static DONE: AtomicUsize = AtomicUsize::new(0);
        crate::sched::run(4, || {
            let gated = Arc::new(Gated::new(0));
            for i in 0..50 {
                let gated = gated.clone();
                crate::sched::spawn(move || {
                    let used = gated.with(|n| {
                        assert_eq!(INSIDE.fetch_add(1, Ordering::AcqRel), 0);
                        crate::reactor::sleep(Duration::from_micros(i * 10));
                        *n += 1;
                        INSIDE.fetch_sub(1, Ordering::AcqRel);
                        *n
                    });
                    DONE.fetch_max(used.unwrap(), Ordering::AcqRel);
                })
                .unwrap();
            }
        })
        .unwrap();
        assert_eq!(DONE.load(Ordering::Acquire), 50);
    }

    /// A cancelled task stops waiting, and the gate is not lost with it;
    /// one that must have the gate waits all the same.
    #[test]
    fn a_cancelled_task_stops_waiting() {
        static ALWAYS: AtomicBool = AtomicBool::new(false);
        crate::sched::run(1, || {
            let gate = Arc::new(Gate::default());
            let scope = Cancel::inside();
            let held = gate.enter().unwrap();
            for always in [false, true] {
                let (gate, scope) = (gate.clone(), scope.clone());
                crate::sched::spawn(move || {
                    scope.run(|| {
                        if always {
                            let _held = gate.enter_always();
                            ALWAYS.store(true, Ordering::Release);
                        } else {
                            assert!(gate.enter().is_none());
                        }
                    })
                })
                .unwrap();
            }
            crate::reactor::sleep(Duration::from_millis(5));
            assert_eq!(gate.lock_state().waiting.len(), 2);
            scope.cancel();
            crate::reactor::sleep(Duration::from_millis(5));
            assert_eq!(gate.lock_state().waiting.len(), 1);
            assert!(!ALWAYS.load(Ordering::Acquire));
            drop(held);
        })
        .unwrap();
        assert!(ALWAYS.load(Ordering::Acquire));
    }
}
