//! Cells (D425): one update at a time on the newest value, no waiting task
//! forgotten, and no value freed while it is read.

use super::*;
use crate::object::{hex_alloc, hex_is_unique, HEADER_SIZE};
use crate::scope::Cancel;
use crate::sync::{clock, model, objects};
use crate::task::on_threads::{run, spawn};

/// A cell that goes to another task.
#[derive(Clone, Copy)]
struct Sent(*mut Header);

// SAFETY: a cell is shared as it is made.
unsafe impl Send for Sent {}

impl Sent {
    fn get(self) -> *mut Header {
        self.0
    }
}

/// `Shared.update` with `n => n + by`; gives whether it ran.
fn update(cell: Sent, by: i64) -> bool {
    // SAFETY: a live cell of words, and the guard of its lock.
    unsafe {
        let guard = hex_shared_lock(cell.get());
        let held = hex_shared_holds(guard);
        if held {
            let value = hex_shared_get_word(cell.get());
            hex_shared_put_word(guard, value + by);
        }
        hex_dec(guard);
        held
    }
}

fn value(cell: Sent) -> i64 {
    // SAFETY: a live cell of words.
    unsafe { hex_shared_get_word(cell.get()) }
}

/// A new object, already changed by its maker.
fn object() -> *mut Header {
    // SAFETY: an object without fields.
    let object = unsafe { hex_alloc(HEADER_SIZE as u64, None) };
    objects::changed(object as usize);
    object
}

#[test]
fn no_update_is_lost() {
    model(3, || {
        run(|| {
            let cell = Sent(hex_shared_make_word(0));
            let ended = spawn(move || assert!(update(cell, 1)));
            assert!(update(cell, 2));
            ended.join();
            assert_eq!(value(cell), 3);
            // SAFETY: the last reference.
            unsafe { hex_dec(cell.get()) };
            assert_eq!(objects::live(), 0);
        })
    });
}

#[test]
fn three_updates_at_once() {
    model(2, || {
        run(|| {
            let cell = Sent(hex_shared_make_word(0));
            let others = [1, 2].map(|by| spawn(move || assert!(update(cell, by))));
            assert!(update(cell, 4));
            for other in others {
                other.join();
            }
            assert_eq!(value(cell), 7);
        })
    });
}

/// The lock is released just as the first task waiting is cancelled: the
/// one behind it goes on (MD3). `waited`: long enough to be handed it.
fn cancelled_as_its_turn_comes(waited: bool) {
    model(2, move || {
        run(move || {
            if waited {
                clock::moves();
            }
            let cell = Sent(hex_shared_make_word(0));
            // SAFETY: a live cell; the guard is released once.
            unsafe {
                let guard = hex_shared_lock(cell.get());
                let scope = Cancel::default();
                let cancelled = scope.clone();
                spawn(move || {
                    cancelled.run(|| update(cell, 1));
                });
                spawn(move || assert!(update(cell, 2)));
                if waited {
                    clock::advance(FAIR * 2);
                }
                scope.cancel();
                hex_dec(guard);
            }
        })
    });
}

#[test]
fn a_cancelled_task_leaves_a_freed_lock_to_the_next() {
    cancelled_as_its_turn_comes(false);
}

#[test]
fn a_cancelled_task_leaves_a_handed_lock_to_the_next() {
    cancelled_as_its_turn_comes(true);
}

/// A task takes a value while another replaces it.
#[test]
fn a_value_is_not_freed_while_it_is_read() {
    model(4, || {
        run(|| {
            // SAFETY: a live cell of objects, its guard, and the objects
            // made for it.
            unsafe {
                let first = object();
                let cell = Sent(hex_shared_make_object(first));
                hex_dec(first);
                let ended = spawn(move || {
                    let read = hex_shared_get_object(cell.get());
                    crate::object::is_shared(read);
                    hex_dec(read);
                });
                let guard = hex_shared_lock(cell.get());
                let new = object();
                hex_shared_put_object(guard, new);
                hex_dec(new);
                hex_dec(guard);
                ended.join();
                hex_dec(cell.get());
            }
            assert_eq!(objects::live(), 0);
        })
    });
}

/// Two in a row: the second moves the epoch back to the counter that a slow
/// reader may still be in.
#[test]
fn nor_when_it_is_replaced_twice() {
    model(3, || {
        run(|| {
            // SAFETY: as above.
            unsafe {
                let first = object();
                let cell = Sent(hex_shared_make_object(first));
                hex_dec(first);
                let ended = spawn(move || {
                    for _ in 0..2 {
                        let guard = hex_shared_lock(cell.get());
                        let new = object();
                        hex_shared_put_object(guard, new);
                        hex_dec(new);
                        hex_dec(guard);
                    }
                });
                // On this task, as an order in which it stops the other one
                // twice would need one more preemption.
                let read = hex_shared_get_object(cell.get());
                crate::object::is_shared(read);
                hex_dec(read);
                ended.join();
                hex_dec(cell.get());
            }
            assert_eq!(objects::live(), 0);
        })
    });
}

/// A value that was read and then replaced belongs to its reader alone.
#[test]
fn a_replaced_value_is_changed_in_place_by_its_reader() {
    model(4, || {
        run(|| {
            // SAFETY: as above.
            unsafe {
                let first = object();
                let cell = Sent(hex_shared_make_object(first));
                hex_dec(first);
                let ended = spawn(move || {
                    let read = hex_shared_get_object(cell.get());
                    if hex_is_unique(read) {
                        objects::changed(read as usize);
                    }
                    hex_dec(read);
                });
                let guard = hex_shared_lock(cell.get());
                let new = object();
                hex_shared_put_object(guard, new);
                hex_dec(new);
                hex_dec(guard);
                ended.join();
            }
        })
    });
}

/// `update(s, n => n + by)` as the compiler writes it.
fn add(cell: Sent, by: i64) {
    // SAFETY: a live cell of `int`s.
    unsafe {
        if hex_shared_adding(cell.get()) {
            hex_shared_add(cell.get(), by);
        } else {
            assert!(update(cell, by));
        }
    }
}

#[test]
fn no_addition_is_lost_to_an_update() {
    model(3, || {
        run(|| {
            let cell = Sent(hex_shared_make_word(0));
            let ended = spawn(move || add(cell, 1));
            assert!(update(cell, 2));
            ended.join();
            assert_eq!(value(cell), 3);
        })
    });
}

#[test]
fn no_addition_is_lost_to_another() {
    model(None, || {
        run(|| {
            let cell = Sent(hex_shared_make_word(0));
            let ended = spawn(move || add(cell, 1));
            add(cell, 2);
            ended.join();
            assert_eq!(value(cell), 3);
        })
    });
}

/// One update at a time also for what the updates reach outside the cell:
/// each sees what the one before it did.
#[test]
fn an_update_sees_what_the_one_before_it_did() {
    model(3, || {
        run(|| {
            let cell = Sent(hex_shared_make_word(0));
            let changed = object() as usize;
            let change = move || {
                // SAFETY: a live cell, and the guard of its lock.
                unsafe {
                    let guard = hex_shared_lock(cell.get());
                    objects::changed(changed);
                    hex_dec(guard);
                }
            };
            let ended = spawn(change);
            change();
            ended.join();
        })
    });
}

/// A task that sees a value sees what was done before it was put there.
fn seen_in_order(put: fn(Sent)) {
    model(None, move || {
        run(move || {
            let (first, second) = (Sent(hex_shared_make_word(0)), Sent(hex_shared_make_word(0)));
            spawn(move || {
                put(first);
                put(second);
            });
            if value(second) == 1 {
                assert_eq!(value(first), 1);
            }
        })
    });
}

#[test]
fn updates_are_seen_in_order() {
    seen_in_order(|cell| assert!(update(cell, 1)));
}

#[test]
fn additions_are_seen_in_order() {
    seen_in_order(|cell| add(cell, 1));
}
