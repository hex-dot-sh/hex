//! One task at a time in a [`Gate`] (D425).

use super::*;
use crate::scope::Cancel;
use crate::sync::atomic::AtomicUsize;
use crate::sync::model;
use crate::task::on_threads::{run, spawn};

/// A gate, and how many are inside.
struct Room(Gate, AtomicUsize);

/// A gate that is handed to a task that waited for `fair`.
fn gate(fair: Duration) -> Gate {
    let gate = Gate::default();
    gate.lock_state().waiting = Queue::new(fair);
    gate
}

impl Room {
    fn inside(&self, _: Held<'_>) {
        assert_eq!(self.1.fetch_add(1, Ordering::Relaxed), 0);
        self.1.fetch_sub(1, Ordering::Relaxed);
    }
}

fn one_task_at_a_time_is_inside(fair: Duration) {
    model(3, move || {
        run(move || {
            let room = Arc::new(Room(gate(fair), AtomicUsize::new(0)));
            for _ in 0..2 {
                let room = room.clone();
                spawn(move || room.inside(room.0.enter_always()));
            }
            room.inside(room.0.enter().unwrap());
        })
    });
}

#[test]
fn one_task_at_a_time_is_handed_the_gate() {
    one_task_at_a_time_is_inside(EITHER[0]);
}

#[test]
fn one_task_at_a_time_takes_the_gate() {
    one_task_at_a_time_is_inside(EITHER[1]);
}

/// The gate opens just as the first task waiting is cancelled: the one
/// behind it goes in.
fn a_cancelled_task_passes_its_turn_on(fair: Duration) {
    model(3, move || {
        run(move || {
            let gate = Arc::new(gate(fair));
            let held = gate.enter().unwrap();
            let scope = Cancel::default();
            let (first, second) = (gate.clone(), gate.clone());
            let cancelled = scope.clone();
            spawn(move || cancelled.run(|| drop(first.enter())));
            spawn(move || drop(second.enter().unwrap()));
            scope.cancel();
            drop(held);
        })
    });
}

#[test]
fn a_cancelled_task_passes_on_what_it_was_handed() {
    a_cancelled_task_passes_its_turn_on(EITHER[0]);
}

#[test]
fn a_cancelled_task_wakes_the_next() {
    a_cancelled_task_passes_its_turn_on(EITHER[1]);
}

/// Tasks that leave something to do to whoever has the gate, each of which
/// looks once it is out, or did not go in: as `write_close` of a WebSocket.
/// Cancelled together, the last of them does it.
fn what_cancelled_tasks_leave_is_done(fair: Duration) {
    struct Left {
        gate: Gate,
        asked: AtomicBool,
        done: AtomicUsize,
    }
    impl Left {
        fn look(&self) {
            if !self.asked.load(Ordering::Relaxed) {
                return;
            }
            let held = self.gate.enter_or_leave_it();
            if held.is_some() && self.asked.swap(false, Ordering::Relaxed) {
                self.done.fetch_add(1, Ordering::Relaxed);
            }
        }
    }
    model(2, move || {
        let left = Arc::new(Left {
            gate: gate(fair),
            asked: AtomicBool::new(false),
            done: AtomicUsize::new(0),
        });
        let inside = left.clone();
        run(move || {
            let scope = Cancel::default();
            let held = inside.gate.enter().unwrap();
            for asks in [false, true] {
                let (left, scope) = (inside.clone(), scope.clone());
                spawn(move || {
                    scope.run(|| {
                        match asks {
                            true => left.asked.store(true, Ordering::Relaxed),
                            false => drop(left.gate.enter()),
                        }
                        left.look();
                    })
                });
            }
            scope.cancel();
            drop(held);
            scope.run(|| inside.look());
        });
        assert_eq!(left.done.load(Ordering::Relaxed), 1);
    });
}

#[test]
fn what_cancelled_tasks_leave_is_done_as_the_gate_is_handed() {
    what_cancelled_tasks_leave_is_done(EITHER[0]);
}

#[test]
fn what_cancelled_tasks_leave_is_done_as_the_gate_is_free() {
    what_cancelled_tasks_leave_is_done(EITHER[1]);
}

/// Something one task has at a time, and the line for it.
struct Only {
    taken: AtomicBool,
    line: Line<()>,
    inside: AtomicUsize,
}

/// A gate or a line that hands over each time, and one that never does.
const EITHER: [Duration; 2] = [Duration::ZERO, Duration::MAX];

impl Only {
    fn new(patience: Duration) -> Arc<Only> {
        Arc::new(Only {
            taken: AtomicBool::new(false),
            line: Line::new(patience),
            inside: AtomicUsize::new(0),
        })
    }

    fn take(&self) -> Option<()> {
        let took = (self.taken).compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst);
        took.is_ok().then_some(())
    }

    /// Takes it, uses it and puts it back; gives how the wait ended.
    fn using(&self, at_most: Option<Duration>) -> Waited<()> {
        let waited = match self.take() {
            Some(()) => Waited::Given(()),
            None => self.line.wait(at_most, || self.take()),
        };
        if waited == Waited::Given(()) {
            assert_eq!(self.inside.fetch_add(1, Ordering::Relaxed), 0);
            self.inside.fetch_sub(1, Ordering::Relaxed);
            self.put_back();
        }
        waited
    }

    fn put_back(&self) {
        self.taken.store(false, Ordering::SeqCst);
        self.line.pass(|| self.take());
    }
}

/// Each in line gets it, one at a time: none waits for good because it
/// got in line just as the one before put it back.
fn everyone_gets_a_turn(patience: Duration) {
    model(3, move || {
        run(move || {
            let only = Only::new(patience);
            for _ in 0..2 {
                let only = only.clone();
                spawn(move || assert_eq!(only.using(None), Waited::Given(())));
            }
            assert_eq!(only.using(None), Waited::Given(()));
        })
    });
}

#[test]
fn everyone_in_line_is_handed_one() {
    everyone_gets_a_turn(EITHER[0]);
}

#[test]
fn everyone_in_line_tries_until_it_has_one() {
    everyone_gets_a_turn(EITHER[1]);
}

/// The first in line is cancelled just as it is its turn: whether it takes
/// it or leaves, the one behind it gets it.
fn a_cancelled_task_leaves(patience: Duration) {
    model(3, move || {
        run(move || {
            let only = Only::new(patience);
            only.take().unwrap();
            let scope = Cancel::default();
            let (first, second) = (only.clone(), only.clone());
            let cancelled = scope.clone();
            spawn(move || {
                let waited = cancelled.run(|| first.using(None));
                assert_ne!(waited, Waited::TooLong);
            });
            spawn(move || assert_eq!(second.using(None), Waited::Given(())));
            scope.cancel();
            only.put_back();
        })
    });
}

#[test]
fn a_cancelled_task_leaves_a_line_that_hands_over() {
    a_cancelled_task_leaves(EITHER[0]);
}

#[test]
fn a_cancelled_task_leaves_a_line_that_tries() {
    a_cancelled_task_leaves(EITHER[1]);
}

/// Two are put back at once, and one task was woken for both: the one
/// behind it gets the other.
fn two_come_back(patience: Duration) {
    model(2, move || {
        run(move || {
            let both = Arc::new((AtomicUsize::new(0), Line::new(patience)));
            let take = |both: &(AtomicUsize, Line<()>)| {
                let left = both.0.load(Ordering::SeqCst);
                let took = |left: usize| {
                    let (ok, no) = (Ordering::SeqCst, Ordering::SeqCst);
                    both.0.compare_exchange(left, left - 1, ok, no)
                };
                match left {
                    0 => None,
                    _ => match took(left) {
                        Ok(_) => Some(()),
                        Err(0) => None,
                        Err(left) => took(left).ok().map(|_| ()),
                    },
                }
            };
            for _ in 0..2 {
                let both = both.clone();
                spawn(move || assert_eq!(both.1.wait(None, || take(&both)), Waited::Given(())));
            }
            for _ in 0..2 {
                both.0.fetch_add(1, Ordering::SeqCst);
                both.1.pass(|| take(&both));
            }
        })
    });
}

#[test]
fn two_come_back_and_are_handed_over() {
    two_come_back(EITHER[0]);
}

#[test]
fn two_come_back_and_two_try() {
    two_come_back(EITHER[1]);
}

/// The time is up just as it is given: neither wakes the task once it has
/// gone on, and what it was given is not lost.
fn the_time_is_up(patience: Duration) {
    model(3, move || {
        let reactor = crate::reactor::models::running();
        run(move || {
            let only = Only::new(patience);
            only.take().unwrap();
            let waiting = only.clone();
            spawn(move || {
                let waited = waiting.using(Some(Duration::from_millis(1)));
                assert_ne!(waited, Waited::Cancelled);
            });
            only.put_back();
        });
        drop(reactor);
    });
}

#[test]
fn the_time_is_up_as_one_is_handed_over() {
    the_time_is_up(EITHER[0]);
}

#[test]
fn the_time_is_up_as_a_task_is_to_try() {
    the_time_is_up(EITHER[1]);
}
