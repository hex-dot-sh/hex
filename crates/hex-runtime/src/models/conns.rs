//! Waiting for a connection to close (D425), and asking one to (D120).

use super::*;
use crate::reactor::models::running;
use crate::sync::{clock, model};
use crate::task::on_threads::{run, spawn};

/// The most connections open at once in a model.
pub(crate) fn limit() -> usize {
    2
}

/// A connection closes as the time is up: neither wakes the task once it
/// has gone on.
#[test]
fn a_connection_closes_as_the_time_is_up() {
    model(2, || {
        let reactor = running();
        let slot = open();
        let seen = CLOSED.load(Ordering::Acquire);
        run(|| {
            spawn(move || drop(slot));
            let closed = || CLOSED.load(Ordering::Acquire) != seen;
            assert!(wait_until(Some(Duration::from_millis(1)), closed));
        });
        drop(reactor);
    });
}

/// Nothing but the closing ends the wait.
#[test]
fn a_connection_that_closes_ends_the_wait() {
    model(None, || {
        let slot = open();
        let seen = CLOSED.load(Ordering::Acquire);
        run(|| {
            spawn(move || drop(slot));
            assert!(wait_until(None, || CLOSED.load(Ordering::Acquire) != seen));
        });
    });
}

/// Waits for a request that never comes; gives whether the connection was
/// asked to close.
fn waits_in_vain(connection: &Idle) -> bool {
    connection.wait(|| crate::scope::park_until(|| false));
    connection.asked()
}

/// All is as it was: no server waits, and no connection is still to close.
fn nobody_waits() {
    assert_eq!(WANTED.load(Ordering::Relaxed), 0);
    let room = lock(&ROOM);
    assert_eq!((room.leaving, room.waiting.len()), (0, 0));
}

/// With no connection idle, one turns idle as the server looks: it is asked.
#[test]
fn a_connection_turns_idle_as_a_server_wants_its_place() {
    model(2, || {
        let reactor = running();
        let connection = idle(open(), Cancel::default());
        // Another one, which has a request all the time.
        let busy = open();
        connection.end();
        run(|| {
            spawn(move || assert!(waits_in_vain(&connection)));
            let place = place();
            assert!(place.is_some());
        });
        nobody_waits();
        drop(busy);
        drop(reactor);
    });
}

/// Of two idle connections one is asked once it has waited long enough, also
/// when the server looks again as that one closes.
#[test]
fn one_connection_closes_for_one_place() {
    model(2, || {
        let reactor = running();
        let [first, second] = [(); 2].map(|()| idle(open(), Cancel::default()));
        run(|| {
            spawn(move || assert!(waits_in_vain(&first)));
            assert!(place().is_some());
        });
        assert!(!second.asked());
        nobody_waits();
        drop(reactor);
    });
}

/// Two servers want a place each: both idle connections close, one for each.
#[test]
fn two_connections_close_for_two_servers() {
    model(1, || {
        let connections = [(); 2].map(|()| idle(open(), Cancel::default()));
        clock::advance(PATIENCE);
        run(|| {
            for connection in connections {
                spawn(move || assert!(waits_in_vain(&connection)));
            }
            let other = spawn(|| std::mem::forget(place().unwrap()));
            std::mem::forget(place().unwrap());
            other.join();
        });
        assert_eq!(OPEN.load(Ordering::Relaxed), 2);
        nobody_waits();
    });
}

/// The request of the connection idle longest comes as that one is asked to
/// close: the server asks the other, and takes the place of whichever goes
/// first.
#[test]
fn a_connection_that_is_asked_has_a_request() {
    model(2, || {
        let server = Cancel::default();
        let first = idle(open(), server.child());
        clock::advance(Duration::from_millis(1));
        let second = idle(open(), server.child());
        clock::advance(PATIENCE);
        run(|| {
            let still_open = server.clone();
            spawn(move || {
                first.wait(|| ());
                if first.asked() {
                    first.stay();
                    assert!(first.is_last());
                    // It never answers: only the other one can go.
                    still_open.run(|| crate::scope::park_until(|| false));
                }
            });
            spawn(move || {
                waits_in_vain(&second);
            });
            assert!(place().is_some());
            server.cancel();
        });
        nobody_waits();
    });
}

/// A connection that answers closes after that when a server waits; when it
/// sees none, the server sees it idle.
#[test]
fn a_connection_answers_as_a_server_wants_its_place() {
    model(2, || {
        let reactor = running();
        let connection = idle(open(), Cancel::default());
        let busy = open();
        connection.end();
        run(|| {
            spawn(move || {
                if !connection.closes() {
                    assert!(waits_in_vain(&connection));
                }
            });
            assert!(place().is_some());
        });
        nobody_waits();
        drop(busy);
        drop(reactor);
    });
}

/// A client that sent its next requests already has them answered first, for
/// a while, as a server waits for the place.
#[test]
fn a_connection_with_more_requests_closes_after_them() {
    model(2, || {
        let reactor = running();
        let connection = idle(open(), Cancel::default());
        let busy = open();
        connection.end();
        run(|| {
            spawn(move || {
                // One that a server waits for is asked at every answer.
                if connection.closes_unless(|| true) {
                    panic!("closed before its time");
                }
                clock::advance(QUEUED);
                if !connection.closes_unless(|| true) {
                    assert!(waits_in_vain(&connection));
                }
            });
            assert!(place().is_some());
        });
        nobody_waits();
        drop(busy);
        drop(reactor);
    });
}

/// The next answer closes its connection, but takes its time: the server asks
/// one that turns idle meanwhile.
#[test]
fn a_connection_that_closes_after_its_answer_is_slow() {
    model(1, || {
        let reactor = running();
        let server = Cancel::default();
        let [slow, other] = [(); 2].map(|()| idle(open(), server.child()));
        slow.end();
        other.end();
        run(|| {
            let still_open = server.clone();
            spawn(move || {
                slow.closes();
                still_open.run(|| crate::scope::park_until(|| false));
            });
            spawn(move || assert!(waits_in_vain(&other)));
            assert!(place().is_some());
            server.cancel();
        });
        nobody_waits();
        drop(reactor);
    });
}

/// The server stops as a connection closes for it: the place is taken or
/// free, and nobody waits any more.
#[test]
fn a_server_stops_as_it_wants_a_place() {
    model(2, || {
        let connection = idle(open(), Cancel::default());
        let busy = open();
        clock::advance(PATIENCE);
        run(|| {
            let server = Cancel::default();
            let stopped = server.clone();
            spawn(move || {
                let place = server.run(place);
                assert!(OPEN.load(Ordering::Relaxed) <= limit());
                drop(place);
            });
            spawn(move || {
                // Not asked when the server stopped before it looked.
                connection.wait(|| ());
                if connection.asked() {
                    connection.stay();
                }
            });
            stopped.cancel();
        });
        assert_eq!(OPEN.load(Ordering::Relaxed), 1);
        nobody_waits();
        drop(busy);
    });
}
