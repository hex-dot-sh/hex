//! The reactor (D425): readiness and timers wake whoever waits, and wake no
//! task that has gone on. A thread of the model runs the reactor's rounds.

use super::*;
use crate::scope::Cancel;
use crate::sync::{clock, model};
use crate::task::on_threads::{run, spawn};

/// Runs the reactor on a thread of its own until this is dropped.
pub(crate) struct Running {
    stop: Arc<AtomicBool>,
    thread: Option<loom::thread::JoinHandle<()>>,
}

pub(crate) fn running() -> Running {
    // Made here, before a second thread asks for it.
    reactor();
    let mut poll = POLL.take().expect("the reactor was just made");
    let stop = Arc::new(AtomicBool::new(false));
    let stopped = stop.clone();
    let thread = loom::thread::Builder::new()
        .stack_size(64 << 10)
        .spawn(move || {
            let mut events = Events::with_capacity(0);
            while !stopped.load(Ordering::SeqCst) {
                round(&mut poll, &mut events);
            }
        })
        .unwrap();
    Running {
        stop,
        thread: Some(thread),
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        reactor().wake.wake().unwrap();
        self.thread.take().unwrap().join().unwrap();
    }
}

/// A source the poll of a model reports.
pub(crate) struct Nothing;

/// The source of `registration` is readable.
pub(crate) fn report(registration: &Registration) {
    let token = Token(registration.token);
    super::reactor().registry.report(token);
}

impl Source for Nothing {
    fn register(&mut self, _: &::mio::Registry, _: Token, _: Interest) -> io::Result<()> {
        Ok(())
    }
    fn reregister(&mut self, _: &::mio::Registry, _: Token, _: Interest) -> io::Result<()> {
        Ok(())
    }
    fn deregister(&mut self, _: &::mio::Registry) -> io::Result<()> {
        Ok(())
    }
}

const SOON: Duration = Duration::from_millis(1);
const LATE: Duration = Duration::from_secs(3600);

/// The reactor sleeps without an end when there is no timer: one that comes
/// as it falls asleep wakes it.
#[test]
fn a_new_timer_wakes_the_reactor() {
    model(3, || {
        let reactor = running();
        run(|| assert!(!sleep_unless_cancelled(SOON, true)));
        drop(reactor);
    });
}

/// The first timer is late, so that the reactor sleeps until then.
#[test]
fn a_sooner_timer_wakes_the_reactor() {
    model(2, || {
        let late = {
            reactor();
            after(LATE, || ())
        };
        let start = now();
        let reactor = running();
        let fired = Arc::new(AtomicBool::new(false));
        let fires = fired.clone();
        run(|| {
            let me = Waker::current().unwrap();
            after(SOON, move || {
                // Not once the hour is over.
                assert_eq!(now(), start + SOON);
                fires.store(true, Ordering::Release);
                me.wake();
            });
            while !fired.load(Ordering::Acquire) {
                park();
            }
            // The wake is over, too.
            late.stop();
            drop(reactor);
        });
    });
}

/// The time is up as the sleeping task is cancelled.
#[test]
fn a_sleep_that_is_cancelled_as_it_ends() {
    model(2, || {
        let reactor = running();
        run(|| {
            let cancel = Cancel::default();
            let cancelled = cancel.clone();
            spawn(move || cancelled.cancel());
            cancel.run(|| sleep_unless_cancelled(SOON, true));
        });
        drop(reactor);
    });
}

/// A source becomes ready as the task that waits for it is cancelled.
#[test]
fn a_wait_that_is_cancelled_as_its_source_is_ready() {
    model(2, || {
        let reactor = running();
        let registration = register(&mut Nothing, Interest::READABLE).unwrap();
        run(|| {
            let cancel = Cancel::default();
            let cancelled = cancel.clone();
            spawn(move || cancelled.cancel());
            report(&registration);
            let deadline = now() + LATE;
            cancel.run(|| registration.wait_readable_until(deadline));
        });
        drop(reactor);
        clock::advance(SOON);
    });
}

/// A source becomes ready as the time is up, and the task waits for it
/// again: what is left of the first wait's alarm does not take the wake-up
/// of the second.
#[test]
fn a_wait_after_one_that_ended_as_its_time_was_up() {
    model(2, || {
        let reactor = running();
        let registration = register(&mut Nothing, Interest::READABLE).unwrap();
        run(|| {
            let deadline = now() + SOON;
            report(&registration);
            if registration.wait_readable_until(deadline) == Wait::Ready {
                assert_eq!(registration.wait_readable_until(deadline), Wait::TimedOut);
            }
        });
        drop(reactor);
    });
}

/// A source becomes ready as the time is up. The readiness that no wait
/// took is there for the next one.
#[test]
fn a_wait_that_ends_as_its_source_is_ready() {
    model(2, || {
        let reactor = running();
        let registration = register(&mut Nothing, Interest::READABLE).unwrap();
        run(|| {
            let token = Token(registration.token);
            spawn(move || super::reactor().registry.report(token));
            if registration.wait_readable_until(now() + SOON) != Wait::Ready {
                registration.wait_readable();
            }
        });
        drop(reactor);
    });
}

/// A write that is put off is tried again after a moment, each time, and the
/// timer of one wakes no task that was cancelled meanwhile (D487).
#[test]
fn a_write_that_is_put_off_as_its_task_is_cancelled() {
    model(2, || {
        let reactor = running();
        let registration = register(&mut Nothing, Interest::WRITABLE).unwrap();
        run(|| {
            let cancel = Cancel::default();
            let cancelled = cancel.clone();
            spawn(move || cancelled.cancel());
            registration.writable_soon();
            let deadline = now() + LATE;
            let wait = cancel.run(|| registration.wait_writable_until(deadline));
            assert_ne!(wait, Wait::TimedOut);
        });
        drop(reactor);
        clock::advance(SOON);
    });
}

/// Once it was tried again, it may be put off again.
#[test]
fn a_write_that_is_put_off_twice() {
    model(2, || {
        let reactor = running();
        let registration = register(&mut Nothing, Interest::WRITABLE).unwrap();
        run(|| {
            for _ in 0..2 {
                registration.writable_soon();
                let wait = registration.wait_writable_until(now() + LATE);
                assert_eq!(wait, Wait::Ready);
            }
        });
        drop(reactor);
    });
}
