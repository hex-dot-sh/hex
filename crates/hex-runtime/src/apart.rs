//! Keeps the start of a child apart from what must not go on meanwhile, as
//! the making of a socket ([`crate::system::make_socket`]).
//!
//! It is a lock with two sides: some work is done alone, other work
//! together. Two things are not as in a lock of the standard library:
//!
//! - Work waits for one turn of the other side, not for all that wait there:
//!   a server takes its next connection between two children, however many a
//!   crate starts at once (D493).
//! - It waits only as long as the other side goes on. A child may take long
//!   to start, and even wait for something that the program does next, such
//!   as a `posix_spawn` that opens a named pipe; or a signal handler of a
//!   crate starts one on the thread that is making a socket. After [`LIMIT`]
//!   without a turn that ends, work goes ahead. What a start copies from the
//!   program it has copied long before (D493).

use std::time::{Duration, Instant};

use crate::sync::{now, Condvar, Mutex, MutexGuard};

/// How long work waits while nothing on the other side ends.
const LIMIT: Duration = Duration::from_secs(1);

pub(crate) struct Apart {
    state: Mutex<State>,
    alone: Condvar,
    together: Condvar,
}

struct State {
    /// How many work alone: one, and more only after [`LIMIT`].
    alone: u32,
    together: u32,
    /// How many wait to work alone.
    next_alone: u32,
    /// How many wait to work together, and go in as the turn ends.
    next_together: u32,
    /// How many turns alone have ended.
    turns: u64,
}

/// Work on one side, until this is dropped.
pub(crate) struct Turn<'a> {
    apart: &'a Apart,
    alone: bool,
}

impl Apart {
    #[cfg(not(feature = "loom"))]
    pub(crate) const fn new() -> Apart {
        Apart {
            state: Mutex::new(State::NONE),
            alone: Condvar::new(),
            together: Condvar::new(),
        }
    }

    #[cfg(feature = "loom")]
    pub(crate) fn new() -> Apart {
        Apart {
            state: Mutex::new(State::NONE),
            alone: Condvar::new(),
            together: Condvar::new(),
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Waits for `condvar` until [`LIMIT`] after `since`; `None` when that is
    /// over.
    fn wait<'a>(
        &'a self,
        condvar: &Condvar,
        state: MutexGuard<'a, State>,
        since: Instant,
    ) -> Result<MutexGuard<'a, State>, MutexGuard<'a, State>> {
        let Some(left) = LIMIT.checked_sub(now().duration_since(since)) else {
            return Err(state);
        };
        // In a model for as long as it takes: one that nobody wakes is a
        // mistake there.
        #[cfg(feature = "loom")]
        let (state, _) = (condvar.wait(state).unwrap(), left);
        #[cfg(not(feature = "loom"))]
        let (state, _) = (condvar.wait_timeout(state, left)).unwrap_or_else(|e| e.into_inner());
        Ok(state)
    }

    /// Before work that nothing else may go on beside.
    pub(crate) fn alone(&self) -> Turn<'_> {
        let mut state = self.state();
        state.next_alone += 1;
        let (mut turns, mut since) = (state.turns, now());
        while state.alone > 0 || state.together > 0 {
            if state.turns != turns {
                (turns, since) = (state.turns, now());
            }
            state = match self.wait(&self.alone, state, since) {
                Ok(state) => state,
                Err(late) => {
                    state = late;
                    break;
                }
            };
        }
        state.next_alone -= 1;
        state.alone += 1;
        Turn {
            apart: self,
            alone: true,
        }
    }

    /// Before work that goes on beside other work of its kind.
    pub(crate) fn together(&self) -> Turn<'_> {
        let turn = Turn {
            apart: self,
            alone: false,
        };
        let mut state = self.state();
        if state.alone == 0 && state.next_alone == 0 {
            state.together += 1;
            return turn;
        }
        state.next_together += 1;
        let (turns, since) = (state.turns, now());
        // The turn that ends counts this one in.
        while state.turns == turns {
            state = match self.wait(&self.together, state, since) {
                Ok(state) => state,
                Err(mut late) => {
                    late.next_together -= 1;
                    late.together += 1;
                    break;
                }
            };
        }
        turn
    }
}

impl State {
    const NONE: State = State {
        alone: 0,
        together: 0,
        next_alone: 0,
        next_together: 0,
        turns: 0,
    };
}

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        let mut state = self.apart.state();
        if self.alone {
            state.alone -= 1;
            state.turns += 1;
            let waited = std::mem::take(&mut state.next_together);
            state.together += waited;
            if waited > 0 {
                self.apart.together.notify_all();
            }
        } else {
            state.together -= 1;
        }
        if state.alone == 0 && state.together == 0 && state.next_alone > 0 {
            self.apart.alone.notify_one();
        }
    }
}

#[cfg(all(test, feature = "loom"))]
#[path = "models/apart.rs"]
mod models;

#[cfg(all(test, not(feature = "loom")))]
mod tests {
    use super::*;

    #[test]
    fn work_goes_ahead_when_the_other_side_stands_still() {
        // As a handler of a signal does on the thread that it interrupts.
        for alone in [true, false] {
            let apart = Apart::new();
            let other = |alone| {
                if alone {
                    apart.alone()
                } else {
                    apart.together()
                }
            };
            let held = other(!alone);
            let start = now();
            let mine = other(alone);
            assert!(start.elapsed() >= LIMIT);
            drop((mine, held));
            let start = now();
            drop(other(true));
            drop(other(false));
            assert!(start.elapsed() < LIMIT);
        }
    }

    #[test]
    fn a_socket_waits_for_one_child_and_not_for_all() {
        let apart = Apart::new();
        let one = Duration::from_millis(20);
        std::thread::scope(|scope| {
            for _ in 0..30 {
                scope.spawn(|| {
                    let turn = apart.alone();
                    std::thread::sleep(one);
                    drop(turn);
                });
            }
            std::thread::sleep(one * 3);
            let start = now();
            for _ in 0..3 {
                drop(apart.together());
            }
            // Two starts for each at most, and not the 25 that are left.
            assert!(start.elapsed() < one * 15, "{:?}", start.elapsed());
        });
    }
}
