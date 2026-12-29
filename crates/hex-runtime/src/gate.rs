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
use std::time::{Duration, Instant};

use crate::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use crate::sync::{now, Mutex, MutexGuard};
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

/// Tasks that wait in line for something of which there are a few, such as
/// the connections of a database (D429).
///
/// Whoever wants one takes it without the line, with a flag of its own say,
/// and waits here only when none is free. Whoever puts one back calls
/// [`Line::pass`], which hands it to the first in line: that one need not
/// be quicker than a task that comes just then.
pub struct Line<T> {
    state: Mutex<LineState<T>>,
    /// How many wait, or are about to: so that `pass` takes no lock while
    /// none does.
    count: AtomicUsize,
}

struct LineState<T> {
    waiting: VecDeque<Arc<Place<T>>>,
    /// When the line last moved.
    moved: Option<Instant>,
}

struct Place<T> {
    given: Mutex<Option<T>>,
    woken: AtomicBool,
    waker: Option<Waker>,
}

/// How a wait in a [`Line`] ended.
#[derive(Debug, PartialEq)]
pub enum Waited<T> {
    Given(T),
    /// The line did not move for the time given.
    TooLong,
    Cancelled,
}

impl<T> Default for Line<T> {
    fn default() -> Self {
        Line {
            state: Mutex::new(LineState {
                waiting: VecDeque::new(),
                moved: None,
            }),
            count: AtomicUsize::new(0),
        }
    }
}

impl<T> Line<T> {
    fn lock(&self) -> MutexGuard<'_, LineState<T>> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Waits until the running task is given one: by `take`, which takes one
    /// that is free now, or by [`Line::pass`]; until the line has not moved
    /// for `at_most`; or until the task is cancelled.
    ///
    /// `take` must not wait, and must see what was put back before a `pass`
    /// that found no one waiting: both sides use `SeqCst`.
    pub fn wait(&self, at_most: Option<Duration>, take: impl Fn() -> Option<T>) -> Waited<T> {
        self.count.fetch_add(1, Ordering::SeqCst);
        let place = {
            let mut state = self.lock();
            // Not past those that wait already: what is free is on its way
            // to the first of them.
            if state.waiting.is_empty() {
                if let Some(taken) = take() {
                    self.count.fetch_sub(1, Ordering::SeqCst);
                    return Waited::Given(taken);
                }
                state.moved = Some(now());
            }
            let place = Arc::new(Place {
                given: Mutex::new(None),
                woken: AtomicBool::new(false),
                waker: Waker::current(),
            });
            state.waiting.push_back(place.clone());
            place
        };
        let start = now();
        let mut left = at_most;
        let ended = loop {
            let woken = self.sleep(&place, left);
            // `pass` wakes this task under the lock, which it takes here
            // before it goes on: it cannot end while it is being woken.
            let mut state = self.lock();
            // Given one just as the time was up or the task was cancelled:
            // the call goes on, and the next wait sees the cancellation.
            let given = place.given.lock().unwrap_or_else(|e| e.into_inner()).take();
            if let Some(given) = given {
                break Waited::Given(given);
            }
            if woken {
                // Moved meanwhile: the time counts from then.
                let moved = state.moved.map_or(start, |moved| moved.max(start));
                left = at_most.map(|most| (moved + most).saturating_duration_since(now()));
                if left != Some(Duration::ZERO) {
                    continue;
                }
            }
            state.waiting.retain(|other| !Arc::ptr_eq(other, &place));
            break match woken {
                true => Waited::TooLong,
                false => Waited::Cancelled,
            };
        };
        self.count.fetch_sub(1, Ordering::SeqCst);
        ended
    }

    /// Waits until `place` is woken or for `at_most`; gives `false` when the
    /// task was cancelled.
    fn sleep(&self, place: &Arc<Place<T>>, at_most: Option<Duration>) -> bool {
        let woken = || place.woken.load(Ordering::Acquire);
        let Some(waker) = place.waker else {
            // Not a task of a scheduler: nothing can wake it.
            let until = at_most.map(|most| now() + most);
            while !woken() && until.is_none_or(|until| now() < until) {
                nap();
            }
            return true;
        };
        let Some(at_most) = at_most else {
            return crate::scope::park_until(woken);
        };
        // The alarm wakes the task under this lock, which the task takes
        // before it goes on, as in `conns.rs` (D421).
        let sleeper = Arc::new((Mutex::new(Some(waker)), AtomicBool::new(false)));
        let alarm = {
            let sleeper = sleeper.clone();
            crate::reactor::after(at_most, move || {
                let waker = sleeper.0.lock().unwrap_or_else(|e| e.into_inner());
                sleeper.1.store(true, Ordering::Release);
                if let Some(waker) = *waker {
                    waker.wake();
                }
            })
        };
        let went_on = crate::scope::park_until(|| woken() || sleeper.1.load(Ordering::Acquire));
        alarm.stop();
        *sleeper.0.lock().unwrap_or_else(|e| e.into_inner()) = None;
        went_on
    }

    /// Gives what is free to those in line, the first one first; `take`
    /// takes one that is free, as in [`Line::wait`]. Called after each one
    /// is put back.
    pub fn pass(&self, take: impl Fn() -> Option<T>) {
        if self.count.load(Ordering::SeqCst) == 0 {
            return;
        }
        let mut state = self.lock();
        if !state.waiting.is_empty() {
            state.moved = Some(now());
        }
        while !state.waiting.is_empty() {
            let Some(taken) = take() else { return };
            let Some(first) = state.waiting.pop_front() else {
                return;
            };
            *first.given.lock().unwrap_or_else(|e| e.into_inner()) = Some(taken);
            first.woken.store(true, Ordering::Release);
            if let Some(waker) = first.waker {
                waker.wake();
            }
        }
    }
}

/// A moment, for a thread that nothing wakes.
fn nap() {
    #[cfg(not(feature = "loom"))]
    std::thread::sleep(Duration::from_micros(100));
    #[cfg(feature = "loom")]
    crate::sync::yield_now();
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
    /// Something one task has at a time.
    #[derive(Default)]
    struct Only(AtomicBool, Line<usize>);

    impl Only {
        fn take(&self) -> Option<usize> {
            (!self.0.swap(true, Ordering::SeqCst)).then_some(7)
        }

        fn put_back(&self) {
            self.0.store(false, Ordering::SeqCst);
            self.1.pass(|| self.take());
        }
    }

    #[test]
    fn a_line_moves_in_order() {
        static ORDER: std::sync::Mutex<Vec<usize>> = std::sync::Mutex::new(Vec::new());
        crate::sched::run(2, || {
            let only = Arc::new(Only::default());
            only.take().unwrap();
            for n in 0..20 {
                let task = only.clone();
                crate::sched::spawn(move || {
                    assert_eq!(task.1.wait(None, || task.take()), Waited::Given(7));
                    ORDER.lock().unwrap().push(n);
                    crate::task::yield_now();
                    task.put_back();
                })
                .unwrap();
                while only.1.lock().waiting.len() < n + 1 {
                    crate::task::yield_now();
                }
            }
            only.put_back();
        })
        .unwrap();
        assert_eq!(*ORDER.lock().unwrap(), (0..20).collect::<Vec<_>>());
    }

    /// The time counts from when the line last moved, so a long line that
    /// moves gives everyone a turn, and one that does not lets go of all.
    #[test]
    fn a_line_that_does_not_move_ends_the_wait() {
        const LONG: Duration = Duration::from_millis(200);
        crate::sched::run(2, || {
            let only = Arc::new(Only::default());
            only.take().unwrap();
            for _ in 0..4 {
                let task = only.clone();
                crate::sched::spawn(move || {
                    assert_eq!(task.1.wait(Some(LONG), || task.take()), Waited::Given(7));
                    // Four of these are longer than `LONG`.
                    crate::reactor::sleep(LONG / 3);
                    task.put_back();
                })
                .unwrap();
            }
            while only.1.lock().waiting.len() < 4 {
                crate::task::yield_now();
            }
            only.put_back();
            while only.1.count.load(Ordering::SeqCst) > 0 {
                crate::reactor::sleep(Duration::from_millis(1));
            }
            // The last one still has it, for less than `LONG`.
            assert_eq!(only.1.wait(Some(LONG), || only.take()), Waited::Given(7));
            let begun = Instant::now();
            assert_eq!(only.1.wait(Some(LONG / 4), || only.take()), Waited::TooLong);
            assert!(begun.elapsed() >= LONG / 4);
            let scope = Cancel::inside();
            scope.cancel();
            scope.run(|| assert_eq!(only.1.wait(None, || only.take()), Waited::Cancelled));
            assert_eq!(only.1.count.load(Ordering::SeqCst), 0);
        })
        .unwrap();
    }
}
