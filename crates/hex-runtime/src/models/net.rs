//! Several tasks that accept on one server (D425).

use super::*;
use crate::reactor::models::{report, running, Nothing};
use crate::sync::model;
use crate::task::on_threads::{run, spawn};

/// A server without a socket: how many connections nobody took yet.
struct Backlog {
    waiting: crate::sync::Mutex<usize>,
    registration: Registration,
    turn: Gate,
}

impl Backlog {
    fn new() -> Arc<Backlog> {
        Arc::new(Backlog {
            waiting: crate::sync::Mutex::new(0),
            registration: register(&mut Nothing, Interest::READABLE).unwrap(),
            turn: Gate::default(),
        })
    }

    fn connect(&self) {
        *self.waiting.lock().unwrap() += 1;
        report(&self.registration);
    }

    fn accept(&self) -> Result<Option<()>, Ended> {
        let accept = || {
            let mut waiting = self.waiting.lock().unwrap();
            *waiting = waiting.checked_sub(1).ok_or(ErrorKind::WouldBlock)?;
            Ok(())
        };
        accept_in_turn(&self.turn, &self.registration, accept, || Ok(()))
    }
}

/// Two connections come, at once or one by one: each task gets one.
#[test]
fn each_of_two_tasks_accepts_one() {
    model(2, || {
        let reactor = running();
        run(|| {
            let server = Backlog::new();
            for _ in 0..2 {
                let server = server.clone();
                spawn(move || assert_eq!(server.accept(), Ok(Some(()))));
            }
            server.connect();
            server.connect();
        });
        drop(reactor);
    });
}

/// One of two tasks is cancelled as a connection comes: the other gets it,
/// or the next one.
#[test]
fn a_task_that_gives_up_leaves_the_connection_to_another() {
    model(2, || {
        let reactor = running();
        run(|| {
            let server = Backlog::new();
            let (first, second) = (server.clone(), server.clone());
            let scope = Cancel::default();
            let cancelled = scope.clone();
            let took = Arc::new(AtomicBool::new(false));
            let takes = took.clone();
            let gives_up = spawn(move || {
                let accepted = cancelled.run(|| first.accept());
                takes.store(accepted == Ok(Some(())), Ordering::Release);
            });
            spawn(move || assert_eq!(second.accept(), Ok(Some(()))));
            server.connect();
            scope.cancel();
            gives_up.join();
            if took.load(Ordering::Acquire) {
                server.connect();
            }
        });
        drop(reactor);
    });
}
