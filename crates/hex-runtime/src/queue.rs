//! Tasks that wait in line for what comes free one at a time: a value of a
//! channel, or a gate.
//!
//! What comes free wakes the first in line, which tries again. A task that
//! runs may take it before the woken one gets going, and that is the point:
//! nothing lies idle meanwhile. The one that was overtaken goes back to the
//! head of the line. So that none waits for good while others come and go,
//! what comes free is handed to a task that has waited [`FAIR`] (D451), as
//! `Shared` does (D321).

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::sync::atomic::{AtomicU8, Ordering};
use crate::sync::now;
use crate::task::Waker;

/// How long a task waits, once others overtake, before it is handed what
/// comes free.
pub const FAIR: Duration = Duration::from_millis(1);

/// The line. It is kept in the state that a lock guards, and all it does is
/// done with the lock held.
pub struct Queue {
    waiting: VecDeque<Arc<Waiting>>,
    /// Since when tasks of this line are overtaken: the clock is not read
    /// while none is. Those in line without a time of their own came before.
    overtaken: Option<Instant>,
    fair: Duration,
}

/// A task in line.
pub struct Waiting {
    turn: AtomicU8,
    since: Option<Instant>,
    waker: Option<Waker>,
}

/// How a task was woken, if it was.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Turn {
    /// Still in line.
    Waiting = 0,
    /// Out of the line, to try again.
    Again = 1,
    /// Out of the line, and what came free is this task's.
    Handed = 2,
}

impl Default for Queue {
    fn default() -> Self {
        Queue::new(FAIR)
    }
}

impl Queue {
    pub fn new(fair: Duration) -> Queue {
        Queue {
            waiting: VecDeque::new(),
            overtaken: None,
            fair,
        }
    }

    /// Puts the running task in line: at the end, or at the head again when
    /// others were quicker, after the wait `before`.
    pub fn join(&mut self, before: Option<&Waiting>) -> Arc<Waiting> {
        let since = match before {
            Some(before) => {
                let since = (before.since.or(self.overtaken)).unwrap_or_else(now);
                self.overtaken.get_or_insert(since);
                Some(since)
            }
            None => self.overtaken.map(|_| now()),
        };
        let waiting = Arc::new(Waiting {
            turn: AtomicU8::new(Turn::Waiting as u8),
            since,
            waker: Waker::current(),
        });
        match before {
            Some(_) => self.waiting.push_front(waiting.clone()),
            None => self.waiting.push_back(waiting.clone()),
        }
        waiting
    }

    /// After a wait: how the task was woken. It is out of the line then.
    pub fn leave(&mut self, waiting: &Arc<Waiting>) -> Turn {
        let turn = waiting.turn();
        if turn == Turn::Waiting {
            self.waiting.retain(|w| !Arc::ptr_eq(w, waiting));
        }
        turn
    }

    /// Wakes the first in line, if there is one, for something that is
    /// free; gives whether it was handed to that task, so that no other
    /// may take it.
    pub fn wake_first(&mut self) -> bool {
        let Some(next) = self.waiting.pop_front() else {
            return false;
        };
        let since = next.since.or(self.overtaken);
        if self.waiting.is_empty() {
            self.overtaken = None;
        }
        // Zero is for the models, whose clock stands still.
        let handed = self.fair.is_zero() || since.is_some_and(|since| now() - since >= self.fair);
        next.wake(if handed { Turn::Handed } else { Turn::Again });
        handed
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.waiting.is_empty()
    }

    /// Wakes all in line, to try again.
    pub fn wake_all(&mut self) {
        for next in self.waiting.drain(..) {
            next.wake(Turn::Again);
        }
        self.overtaken = None;
    }

    #[cfg(all(test, not(feature = "loom")))]
    pub fn len(&self) -> usize {
        self.waiting.len()
    }
}

impl Waiting {
    fn turn(&self) -> Turn {
        match self.turn.load(Ordering::Acquire) {
            0 => Turn::Waiting,
            1 => Turn::Again,
            _ => Turn::Handed,
        }
    }

    /// Parks until woken, then gives `true`; or until the task is
    /// cancelled, then gives `false`. Whoever wakes the task holds the lock
    /// of the line: the caller takes that next, so the task cannot end while
    /// it is being woken.
    pub fn wait(&self) -> bool {
        self.wait_with(|woken| crate::scope::park_until(woken))
    }

    /// Parks until woken, also when the task is cancelled.
    pub fn wait_always(&self) {
        self.wait_with(|woken| {
            while !woken() {
                crate::task::park();
            }
            true
        });
    }

    fn wait_with(&self, park: impl Fn(&mut dyn FnMut() -> bool) -> bool) -> bool {
        let mut woken = || self.turn() != Turn::Waiting;
        if self.waker.is_some() {
            return park(&mut woken);
        }
        // Not a task of a scheduler: nothing can wake it.
        while !woken() {
            crate::sync::yield_now();
        }
        true
    }

    fn wake(&self, turn: Turn) {
        self.turn.store(turn as u8, Ordering::Release);
        if let Some(waker) = self.waker {
            waker.wake();
        }
    }
}
