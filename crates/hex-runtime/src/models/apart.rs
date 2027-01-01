//! Work alone and work together in an [`Apart`] (D493).

use super::*;
use crate::sync::atomic::{AtomicUsize, Ordering};
use crate::sync::model;
use std::sync::Arc;

#[derive(Default)]
struct Room {
    alone: AtomicUsize,
    together: AtomicUsize,
}

fn work(apart: &Apart, room: &Room, alone: bool) {
    let (turn, mine, others) = if alone {
        (apart.alone(), &room.alone, &room.together)
    } else {
        (apart.together(), &room.together, &room.alone)
    };
    let beside = mine.fetch_add(1, Ordering::Relaxed);
    assert!(!alone || beside == 0, "two work alone");
    assert_eq!(others.load(Ordering::Relaxed), 0, "one works beside them");
    mine.fetch_sub(1, Ordering::Relaxed);
    drop(turn);
}

/// Each of `kinds` is a thread, and the last one this: none works beside what
/// it may not, and each gets its turn without waiting for [`LIMIT`].
fn all_get_a_turn(kinds: &'static [bool]) {
    model(3, move || {
        let shared = Arc::new((Apart::new(), Room::default()));
        let (last, others) = kinds.split_last().unwrap();
        let threads: Vec<_> = (others.iter())
            .map(|alone| {
                let shared = shared.clone();
                loom::thread::spawn(move || work(&shared.0, &shared.1, *alone))
            })
            .collect();
        work(&shared.0, &shared.1, *last);
        threads.into_iter().for_each(|t| t.join().unwrap());
        let state = shared.0.state();
        assert_eq!((state.alone, state.together), (0, 0));
        assert_eq!((state.next_alone, state.next_together), (0, 0));
    });
}

#[test]
fn two_alone_and_one_together() {
    all_get_a_turn(&[true, true, false]);
}

#[test]
fn one_alone_and_two_together() {
    all_get_a_turn(&[true, false, false]);
}

#[test]
fn two_alone_and_two_together() {
    all_get_a_turn(&[true, false, true, false]);
}
