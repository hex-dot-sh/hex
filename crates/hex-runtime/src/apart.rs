//! Keeps the start of a child apart from what must not go on meanwhile, as
//! the making of a socket ([`crate::system::make_socket`]).
//!
//! It is a lock with two sides: some work is done alone, other work
//! together. Two things are not as in a lock of the standard library:
//!
//! - Work waits for one turn of the other side, not for all that wait there:
//!   a server takes its next connection between two children, however many a
//!   crate starts at once (D493).
//! - A turn holds up others for at most [`LIMIT`]. A child may take long to
//!   start, and even wait for something that the program does next, such as a
//!   `posix_spawn` that opens a named pipe. Then the turn is over for everyone
//!   else, those that come later too, though its work goes on (D495). What a
//!   start copies from the program it has copied long before.
//!
//! The handler of a signal may come in the middle of all this, and a crate's
//! may start a child, on the thread that is making a socket: that waits for
//! nothing, as it would wait for its own thread.

use std::time::{Duration, Instant};

use crate::sync::{now, Condvar, Mutex, MutexGuard};

/// How long a turn holds up the work of others.
const LIMIT: Duration = Duration::from_secs(1);

pub(crate) struct Apart {
    state: Mutex<State>,
    alone: Condvar,
    together: Condvar,
}

struct State {
    /// Whether a turn alone goes on.
    alone: bool,
    /// How many turns together go on.
    together: u32,
    /// Since when nobody has come in: the turns are over [`LIMIT`] later.
    since: Option<Instant>,
    /// How many wait to work alone.
    next_alone: u32,
    /// Whether work that comes to be done together waits for one of those.
    after_alone: bool,
    /// How many wait to work together, and go in as the turn alone ends.
    next_together: u32,
    /// How many turns alone have ended.
    turns: u64,
    /// How often since then the turns together were over before their work.
    late: u32,
}

/// Work on one side, until this is dropped.
pub(crate) struct Turn<'a>(Option<(&'a Apart, Of)>);

/// Sets whether this thread waits for a turn or has one, and gives whether it
/// did. Never put into a function that lets a task wait, which may go on in
/// another thread.
#[cfg(not(feature = "loom"))]
#[inline(never)]
fn inside(is: bool) -> bool {
    use std::cell::Cell;
    thread_local!(static INSIDE: Cell<bool> = const { Cell::new(false) });
    INSIDE.replace(is)
}

/// The threads of a model are one to the system, and have no signals.
#[cfg(feature = "loom")]
fn inside(_: bool) -> bool {
    false
}

/// Which turn it is: one that is over already has nothing to end.
enum Of {
    /// `turns` while it goes on.
    Alone(u64),
    /// `turns` and `late` while it goes on.
    Together(u64, u32),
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

    /// Waits for `condvar`, but no longer than the turns that go on may take.
    fn wait<'a>(
        &'a self,
        condvar: &Condvar,
        mut state: MutexGuard<'a, State>,
    ) -> MutexGuard<'a, State> {
        let gone = (state.since).map_or(LIMIT, |since| now().duration_since(since));
        if gone >= LIMIT {
            self.all_are_over(&mut state);
            return state;
        }
        // In a model for as long as it takes: one that nobody wakes is a
        // mistake there.
        #[cfg(feature = "loom")]
        let state = condvar.wait(state).unwrap();
        #[cfg(not(feature = "loom"))]
        let (state, _) =
            (condvar.wait_timeout(state, LIMIT - gone)).unwrap_or_else(|e| e.into_inner());
        state
    }

    /// Ends the turns that go on for everyone but their own work.
    fn all_are_over(&self, state: &mut State) {
        if state.together > 0 {
            state.together = 0;
            state.late += 1;
            state.since = Some(now());
            self.call_alone(state);
        } else {
            self.end_alone(state);
            // Whoever waits to work alone may not come either, as the thread
            // runs the handler of a signal.
            state.after_alone = false;
        }
    }

    fn end_alone(&self, state: &mut State) {
        state.alone = false;
        state.turns += 1;
        state.late = 0;
        state.together = std::mem::take(&mut state.next_together);
        state.after_alone = state.next_alone > 0;
        state.since = Some(now());
        if state.together > 0 {
            self.together.notify_all();
        }
        self.call_alone(state);
    }

    /// Has the next work alone begin if nothing goes on.
    fn call_alone(&self, state: &State) {
        if !state.alone && state.together == 0 && state.next_alone > 0 {
            self.alone.notify_one();
        }
    }

    /// Before work that nothing else may go on beside.
    pub(crate) fn alone(&self) -> Turn<'_> {
        if inside(true) {
            return Turn(None);
        }
        let mut state = self.state();
        state.next_alone += 1;
        while state.alone || state.together > 0 {
            state.after_alone = true;
            state = self.wait(&self.alone, state);
        }
        state.next_alone -= 1;
        state.alone = true;
        state.since = Some(now());
        Turn(Some((self, Of::Alone(state.turns))))
    }

    /// Before work that goes on beside other work of its kind.
    pub(crate) fn together(&self) -> Turn<'_> {
        if inside(true) {
            return Turn(None);
        }
        let mut state = self.state();
        if !state.alone && !state.after_alone {
            state.together += 1;
            state.since = Some(now());
            return Turn(Some((self, Of::Together(state.turns, state.late))));
        }
        state.next_together += 1;
        let turns = state.turns;
        // The turn that ends counts this one in.
        while state.turns == turns {
            state = self.wait(&self.together, state);
        }
        Turn(Some((self, Of::Together(turns + 1, 0))))
    }
}

impl State {
    const NONE: State = State {
        alone: false,
        together: 0,
        since: None,
        next_alone: 0,
        after_alone: false,
        next_together: 0,
        turns: 0,
        late: 0,
    };
}

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        let Some((apart, of)) = &self.0 else {
            return;
        };
        let mut state = apart.state();
        match *of {
            Of::Alone(turns) if turns == state.turns => apart.end_alone(&mut state),
            Of::Together(turns, late) if (turns, late) == (state.turns, state.late) => {
                state.together -= 1;
                apart.call_alone(&state);
            }
            _ => {}
        }
        drop(state);
        inside(false);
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
            std::thread::scope(|scope| scope.spawn(|| drop(other(alone))).join().unwrap());
            assert!(start.elapsed() >= LIMIT);
            drop(held);
            let start = now();
            drop(other(true));
            drop(other(false));
            assert!(start.elapsed() < LIMIT);
        }
    }

    #[test]
    fn a_turn_that_lasts_holds_up_the_others_once() {
        // Attack round 37 (D495): a server took one connection a second while
        // a child took long to start, and children waited a second each.
        for alone in [true, false] {
            let apart = Apart::new();
            let held = if alone {
                apart.alone()
            } else {
                apart.together()
            };
            let start = now();
            std::thread::scope(|scope| {
                for _ in 0..6 {
                    scope.spawn(|| (0..3).for_each(|_| drop(apart.alone())));
                    scope.spawn(|| (0..3).for_each(|_| drop(apart.together())));
                }
            });
            let took = start.elapsed();
            assert!(took >= LIMIT && took < LIMIT * 2, "{took:?}");
            drop(held);
            let state = apart.state();
            assert!(!state.alone);
            assert_eq!(state.together, 0);
        }
    }

    #[test]
    fn work_in_the_handler_of_a_signal_does_not_wait_for_its_own_thread() {
        let apart = Apart::new();
        let start = now();
        for alone in [true, false] {
            let held = if alone {
                apart.alone()
            } else {
                apart.together()
            };
            drop(apart.alone());
            drop(apart.together());
            assert!(inside(true));
            drop(held);
        }
        assert!(start.elapsed() < LIMIT);
        assert!(!inside(false));
    }

    #[test]
    fn a_socket_waits_for_one_child_and_not_for_all() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let (apart, started) = (Apart::new(), AtomicUsize::new(0));
        let one = Duration::from_millis(20);
        std::thread::scope(|scope| {
            for _ in 0..30 {
                scope.spawn(|| {
                    let turn = apart.alone();
                    started.fetch_add(1, Ordering::SeqCst);
                    std::thread::sleep(one);
                    drop(turn);
                });
            }
            std::thread::sleep(one * 3);
            let before = started.load(Ordering::SeqCst);
            for _ in 0..3 {
                drop(apart.together());
            }
            // Two starts for each at most, and not all that are left. Not by
            // the clock: on a busy machine each of them takes longer.
            let meanwhile = started.load(Ordering::SeqCst) - before;
            assert!(before < 15 && meanwhile < 12, "{before} {meanwhile}");
        });
    }
}
