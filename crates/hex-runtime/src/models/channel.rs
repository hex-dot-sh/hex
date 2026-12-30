//! Channels (D425): every value is taken once or released, and nobody waits
//! for good.

use super::*;
use crate::object::{hex_alloc, hex_is_unique};
use crate::scope::Cancel;
use crate::sync::{model, objects};
use crate::task::on_threads::{run, spawn};
use std::time::Duration;

/// An end that goes to another task.
#[derive(Clone, Copy)]
struct Sent(*mut Header);

// SAFETY: an end is shared as it is made.
unsafe impl Send for Sent {}

impl Sent {
    fn get(self) -> *mut Header {
        self.0
    }
}

/// A channel with room for one value: its sender and its receiver.
fn open(objects: bool) -> (Sent, Sent) {
    let tx = hex_channel_open(1, objects);
    // SAFETY: a live sender.
    (Sent(tx), Sent(unsafe { hex_channel_receiver(tx) }))
}

/// The same, which keeps what it has for a task that waited for `fair`.
fn open_fair(objects: bool, fair: Duration) -> (Sent, Sent) {
    let (tx, rx) = open(objects);
    // SAFETY: a live sender.
    let mut state = unsafe { channel(tx.get()) }.lock();
    state.takers = Queue::new(fair);
    state.givers = Queue::new(fair);
    drop(state);
    (tx, rx)
}

/// A channel that keeps what it has for whoever waits, and one that never
/// does: the clock of a model stands still.
const EITHER: [Duration; 2] = [Duration::ZERO, Duration::MAX];

fn send(tx: Sent, value: i64) -> bool {
    // SAFETY: a live sender.
    unsafe { hex_channel_send_word(tx.get(), value) }
}

fn take(rx: Sent) -> Result<i64, i64> {
    // SAFETY: a live receiver.
    let value = unsafe { hex_channel_take_word(rx.get()) };
    match hex_channel_status() {
        GOT => Ok(value),
        status => Err(status),
    }
}

fn drop_end(end: Sent) {
    // SAFETY: a reference of the caller's.
    unsafe { hex_dec(end.get()) };
}

/// The sender waits for room, the receiver for values, then for the end.
fn values_in_order_then_the_end(fair: Duration) {
    model(3, move || {
        run(move || {
            let (tx, rx) = open_fair(false, fair);
            spawn(move || {
                assert!(!send(tx, 1));
                assert!(!send(tx, 2));
                drop_end(tx);
            });
            assert_eq!([take(rx), take(rx), take(rx)], [Ok(1), Ok(2), Err(CLOSED)]);
            drop_end(rx);
        })
    });
}

#[test]
fn values_in_order_then_the_end_kept() {
    values_in_order_then_the_end(EITHER[0]);
}

#[test]
fn values_in_order_then_the_end_again() {
    values_in_order_then_the_end(EITHER[1]);
}

fn two_senders_wait_for_room(fair: Duration) {
    model(2, move || {
        run(move || {
            let (tx, rx) = open_fair(false, fair);
            // SAFETY: a live sender, one reference for each task.
            unsafe { crate::object::hex_inc(tx.get()) };
            for value in [1, 2] {
                spawn(move || {
                    assert!(!send(tx, value));
                    drop_end(tx);
                });
            }
            let both = take(rx).unwrap() + take(rx).unwrap();
            assert_eq!((both, take(rx)), (3, Err(CLOSED)));
            drop_end(rx);
        })
    });
}

#[test]
fn two_senders_wait_for_room_kept() {
    two_senders_wait_for_room(EITHER[0]);
}

#[test]
fn two_senders_wait_for_room_again() {
    two_senders_wait_for_room(EITHER[1]);
}

/// A value comes just as the first receiver waiting is cancelled: it takes
/// the value, or the other one does.
fn a_cancelled_receiver_leaves_the_value_to_the_next(fair: Duration) {
    model(2, move || {
        run(move || {
            let (tx, rx) = open_fair(false, fair);
            let scope = Cancel::default();
            let cancelled = scope.clone();
            let first = Arc::new(std::sync::Mutex::new(Err(GOT)));
            let got = first.clone();
            let ended = spawn(move || {
                let taken = cancelled.run(|| take(rx));
                *got.lock().unwrap() = taken;
            });
            spawn(move || assert!(take(rx).is_ok()));
            scope.cancel();
            assert!(!send(tx, 1));
            ended.join();
            // The second one waits until there is a value for it.
            if first.lock().unwrap().is_ok() {
                assert!(!send(tx, 2));
            }
        })
    });
}

#[test]
fn a_cancelled_receiver_leaves_the_value_to_the_next_kept() {
    a_cancelled_receiver_leaves_the_value_to_the_next(EITHER[0]);
}

#[test]
fn a_cancelled_receiver_leaves_the_value_to_the_next_again() {
    a_cancelled_receiver_leaves_the_value_to_the_next(EITHER[1]);
}

/// The sender goes with its value sent, as the first receiver is cancelled:
/// one of the two takes the value, and the other one comes to the end.
fn a_value_kept_as_the_channel_closes(fair: Duration) {
    model(2, move || {
        run(move || {
            let (tx, rx) = open_fair(false, fair);
            let scope = Cancel::default();
            let cancelled = scope.clone();
            let first = Arc::new(std::sync::Mutex::new(Err(GOT)));
            let got = first.clone();
            let ended = spawn(move || {
                let taken = cancelled.run(|| take(rx));
                *got.lock().unwrap() = taken;
            });
            let second = Arc::new(std::sync::Mutex::new(Err(GOT)));
            let got = second.clone();
            let other = spawn(move || *got.lock().unwrap() = take(rx));
            assert!(!send(tx, 1));
            scope.cancel();
            drop_end(tx);
            ended.join();
            other.join();
            let (first, second) = (*first.lock().unwrap(), *second.lock().unwrap());
            match first {
                Ok(1) => assert_eq!(second, Err(CLOSED)),
                _ => assert_eq!(second, Ok(1)),
            }
            drop_end(rx);
        })
    });
}

#[test]
fn a_value_kept_as_the_channel_closes_kept() {
    a_value_kept_as_the_channel_closes(EITHER[0]);
}

#[test]
fn a_value_kept_as_the_channel_closes_again() {
    a_value_kept_as_the_channel_closes(EITHER[1]);
}

/// Room comes just as the first sender waiting is cancelled.
fn a_cancelled_sender_leaves_the_room_to_the_next(fair: Duration) {
    model(2, move || {
        run(move || {
            let (tx, rx) = open_fair(false, fair);
            assert!(!send(tx, 0));
            let scope = Cancel::default();
            let cancelled = scope.clone();
            let stopped = Arc::new(std::sync::Mutex::new(false));
            let first = stopped.clone();
            let ended = spawn(move || {
                let stopped = cancelled.run(|| send(tx, 1));
                *first.lock().unwrap() = stopped;
            });
            spawn(move || assert!(!send(tx, 2)));
            scope.cancel();
            assert_eq!(take(rx), Ok(0));
            ended.join();
            if !*stopped.lock().unwrap() {
                assert!(take(rx).is_ok());
            }
            assert!(take(rx).is_ok());
        })
    });
}

#[test]
fn a_cancelled_sender_leaves_the_room_to_the_next_kept() {
    a_cancelled_sender_leaves_the_room_to_the_next(EITHER[0]);
}

#[test]
fn a_cancelled_sender_leaves_the_room_to_the_next_again() {
    a_cancelled_sender_leaves_the_room_to_the_next(EITHER[1]);
}

#[test]
fn a_waiting_sender_goes_on_when_the_receiver_goes() {
    model(None, || {
        run(|| {
            let (tx, rx) = open(true);
            // SAFETY: new objects, handed over; live ends.
            unsafe {
                let value = || hex_alloc(HEADER_SIZE as u64, None);
                assert!(!hex_channel_send_object(tx.get(), value()));
                let ended = spawn(move || {
                    assert!(!hex_channel_send_object(
                        tx.get(),
                        hex_alloc(HEADER_SIZE as u64, None)
                    ));
                    drop_end(tx);
                });
                drop_end(rx);
                ended.join();
            }
            assert_eq!(objects::live(), 0);
        })
    });
}

/// The receiver has the only reference, and may change the object.
#[test]
fn a_received_object_is_changed_in_place() {
    model(4, || {
        run(|| {
            let (tx, rx) = open(true);
            let ended = spawn(move || {
                // SAFETY: a new object, handed over; a live sender.
                unsafe {
                    let value = hex_alloc(HEADER_SIZE as u64, None);
                    objects::changed(value as usize);
                    assert!(!hex_channel_send_object(tx.get(), value));
                }
                drop_end(tx);
            });
            // SAFETY: a live receiver; the object it gave.
            unsafe {
                let value = hex_channel_take_object(rx.get());
                assert!(hex_is_unique(value));
                objects::changed(value as usize);
                hex_dec(value);
            }
            drop_end(rx);
            ended.join();
            assert_eq!(objects::live(), 0);
        })
    });
}

/// Both ends go at once, with a value left.
#[test]
fn what_is_left_goes_with_the_last_end() {
    model(None, || {
        run(|| {
            let (tx, rx) = open(true);
            // SAFETY: a new object, handed over; a live sender.
            unsafe { hex_channel_send_object(tx.get(), hex_alloc(HEADER_SIZE as u64, None)) };
            let ended = spawn(move || drop_end(tx));
            drop_end(rx);
            ended.join();
            assert_eq!(objects::live(), 0);
        })
    });
}
