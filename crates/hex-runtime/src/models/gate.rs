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
