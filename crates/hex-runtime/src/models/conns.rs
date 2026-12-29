//! Waiting for a connection to close (D425).

use super::*;
use crate::sync::model;
use crate::task::on_threads::{run, spawn};

/// A connection closes as the time is up: neither wakes the task once it
/// has gone on.
#[test]
fn a_connection_closes_as_the_time_is_up() {
    model(2, || {
        let reactor = crate::reactor::models::running();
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
