//! One task at a time in a [`Gate`] (D425).

use super::*;
use crate::scope::Cancel;
use crate::sync::atomic::AtomicUsize;
use crate::sync::model;
use crate::task::on_threads::{run, spawn};

/// A gate, and how many are inside.
#[derive(Default)]
struct Room(Gate, AtomicUsize);

impl Room {
    fn inside(&self, _: Held<'_>) {
        assert_eq!(self.1.fetch_add(1, Ordering::Relaxed), 0);
        self.1.fetch_sub(1, Ordering::Relaxed);
    }
}

#[test]
fn one_task_at_a_time_is_inside() {
    model(3, || {
        run(|| {
            let room = Arc::new(Room::default());
            for _ in 0..2 {
                let room = room.clone();
                spawn(move || room.inside(room.0.enter_always()));
            }
            room.inside(room.0.enter().unwrap());
        })
    });
}

/// The gate opens just as the first task waiting is cancelled: the one
/// behind it goes in.
#[test]
fn a_cancelled_task_passes_its_turn_on() {
    model(3, || {
        run(|| {
            let gate = Arc::new(Gate::default());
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

/// Something one task has at a time, and the line for it.
#[derive(Default)]
struct Only {
    taken: AtomicBool,
    line: Line<()>,
    inside: AtomicUsize,
}

impl Only {
    fn take(&self) -> Option<()> {
        let took = (self.taken).compare_exchange(false, true, Ordering::SeqCst, Ordering::Relaxed);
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
#[test]
fn everyone_in_line_gets_a_turn() {
    model(3, || {
        run(|| {
            let only = Arc::new(Only::default());
            for _ in 0..2 {
                let only = only.clone();
                spawn(move || assert_eq!(only.using(None), Waited::Given(())));
            }
            assert_eq!(only.using(None), Waited::Given(()));
        })
    });
}

/// The first in line is cancelled just as it is its turn: whether it takes
/// it or leaves, the one behind it gets it.
#[test]
fn a_cancelled_task_leaves_the_line() {
    model(3, || {
        run(|| {
            let only = Arc::new(Only::default());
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

/// The time is up just as it is given: neither wakes the task once it has
/// gone on, and what it was given is not lost.
#[test]
fn the_time_is_up_as_a_turn_comes() {
    model(3, || {
        let reactor = crate::reactor::models::running();
        run(|| {
            let only = Arc::new(Only::default());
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
