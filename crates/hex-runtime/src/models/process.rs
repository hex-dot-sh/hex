//! The pipes of a child (D425).

use super::*;
use crate::sync::model;
use crate::task::on_threads::{run, spawn};

/// A pipe, which says when it is closed.
struct End(Arc<AtomicBool>);

impl Drop for End {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
    }
}

/// `end` comes as the `write` of another task is over: one of the two closes
/// the pipe, and before both have returned.
#[test]
fn a_pipe_closes_as_a_call_puts_it_back() {
    model(None, || {
        run(|| {
            let closed = Arc::new(AtomicBool::new(false));
            let stdin = Arc::new(Slot::new(Some(End(closed.clone()))));
            let writing = stdin.clone();
            let write = spawn(move || drop(writing.take("stdin", "cat")));
            stdin.close();
            write.join();
            assert!(closed.load(Ordering::Acquire), "the pipe stays open");
        })
    });
}
