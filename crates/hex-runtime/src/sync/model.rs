//! `loom` in the place of Rust's own locks and atomics; see [`super`].

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use loom::cell::UnsafeCell;
pub use loom::hint::spin_loop;
pub use loom::sync::{Condvar, Mutex, MutexGuard};
pub use loom::thread::{yield_now, Builder};

/// In the order of its keys: the order of a `HashMap` differs from one run
/// of a model to the next, which must do the same things.
pub type HashMap<K, V> = BTreeMap<K, V>;

/// Loom's atomics, with three things changed:
///
/// - The first value counts as stored with `SeqCst`. Loom orders `SeqCst`
///   loads after `SeqCst` stores only, and would otherwise give the first
///   value to a load that must see a later one.
/// - Every use takes a turn, so that loom tries both orders of any two uses.
///   It remembers only the last use of each atomic: with two loads by two
///   threads, then a store, it would not try the store before the first.
/// - `HEX_LOOM_WEAKEN=src/file.rs:12:30` makes the use of an atomic at that
///   place `Relaxed`, to see which model notices ([`ordering`]); several
///   places are joined by commas, for two that do the same.
pub mod atomic {
    pub use loom::sync::atomic::Ordering;
    use std::panic::Location;
    use std::sync::{LazyLock, Mutex};

    static WEAKEN: LazyLock<Option<String>> =
        LazyLock::new(|| std::env::var("HEX_LOOM_WEAKEN").ok());

    /// The places already listed, for `HEX_LOOM_WEAKEN=list`.
    static LISTED: Mutex<Vec<String>> = Mutex::new(Vec::new());

    /// `order`, or `Relaxed` at the place to weaken.
    fn ordering(order: Ordering, at: &Location) -> Ordering {
        match WEAKEN.as_deref() {
            None => order,
            Some(_) if order == Ordering::Relaxed => order,
            Some("list") => {
                let line = format!(
                    "weaken {}:{}:{} {order:?}",
                    at.file(),
                    at.line(),
                    at.column()
                );
                let mut listed = LISTED.lock().unwrap();
                if !listed.contains(&line) {
                    println!("{line}");
                    listed.push(line);
                }
                order
            }
            Some(places) => {
                let here = format!("{}:{}:{}", at.file(), at.line(), at.column());
                if places.split(',').any(|place| here.ends_with(place)) {
                    Ordering::Relaxed
                } else {
                    order
                }
            }
        }
    }

    #[track_caller]
    pub fn fence(order: Ordering) {
        match ordering(order, Location::caller()) {
            Ordering::Relaxed => {}
            order => loom::sync::atomic::fence(order),
        }
    }

    macro_rules! atomic {
        ($name:ident $(<$p:ident>)?, $t:ty, $($op:ident),*) => {
            #[derive(Debug)]
            pub struct $name $(<$p>)? {
                value: loom::sync::atomic::$name $(<$p>)?,
                turn: loom::sync::atomic::AtomicU64,
            }

            // One type has uses for all, another for some.
            #[allow(dead_code)]
            impl $(<$p>)? $name $(<$p>)? {
                #[track_caller]
                pub fn new(first: $t) -> Self {
                    let value = loom::sync::atomic::$name::new(first);
                    value.store(first, Ordering::SeqCst);
                    let turn = loom::sync::atomic::AtomicU64::new(0);
                    $name { value, turn }
                }

                fn turn(&self) {
                    self.turn.fetch_add(1, Ordering::Relaxed);
                }

                #[track_caller]
                pub fn load(&self, order: Ordering) -> $t {
                    self.turn();
                    self.value.load(ordering(order, Location::caller()))
                }

                #[track_caller]
                pub fn store(&self, value: $t, order: Ordering) {
                    self.turn();
                    self.value.store(value, ordering(order, Location::caller()))
                }

                #[track_caller]
                pub fn compare_exchange(
                    &self,
                    old: $t,
                    new: $t,
                    order: Ordering,
                    failed: Ordering,
                ) -> Result<$t, $t> {
                    self.turn();
                    let weak = ordering(order, Location::caller());
                    let failed = if weak == order { failed } else { weak };
                    self.value.compare_exchange(old, new, weak, failed)
                }

                #[track_caller]
                pub fn compare_exchange_weak(
                    &self,
                    old: $t,
                    new: $t,
                    order: Ordering,
                    failed: Ordering,
                ) -> Result<$t, $t> {
                    self.compare_exchange(old, new, order, failed)
                }

                $(#[track_caller]
                pub fn $op(&self, value: $t, order: Ordering) -> $t {
                    self.turn();
                    self.value.$op(value, ordering(order, Location::caller()))
                })*
            }
        };
    }
    atomic!(AtomicBool, bool, swap);
    atomic!(AtomicU8, u8, swap);
    atomic!(AtomicU64, u64, swap, fetch_add, fetch_sub, fetch_or, fetch_and);
    atomic!(AtomicUsize, usize, swap, fetch_add, fetch_sub);
    atomic!(AtomicPtr<T>, *mut T, swap);

    impl Default for AtomicBool {
        #[track_caller]
        fn default() -> AtomicBool {
            AtomicBool::new(false)
        }
    }

    impl Default for AtomicUsize {
        #[track_caller]
        fn default() -> AtomicUsize {
            AtomicUsize::new(0)
        }
    }
}

macro_rules! statics {
    ($($(#[$attr:meta])* static $name:ident: $t:ty = $value:expr;)*) => {
        $(loom::lazy_static! { $(#[$attr])* static ref $name: $t = $value; })*
    };
}

macro_rules! locals {
    ($($(#[$attr:meta])* static $name:ident: $t:ty = const { $value:expr };)*) => {
        loom::thread_local! {
            $($(#[$attr])* static $name: $t = $value;)*
        }
    };
}

macro_rules! no_pointers {
    ($count:expr) => {
        std::array::from_fn::<_, { $count }, _>(|_| AtomicPtr::new(std::ptr::null_mut()))
    };
}

pub(crate) use {locals, no_pointers, statics};

/// Waits until `condvar` is notified, or for `at_most`: in a model, for as
/// long as the other threads take for any number of steps.
pub fn wait_a_while<T>(_condvar: &Condvar, guard: MutexGuard<'_, T>, _at_most: Duration) {
    drop(guard);
    yield_now();
}

pub use clock::now;

/// The time in a model.
pub mod clock {
    use super::*;

    std::thread_local! {
        /// Where it started, and how far it has moved.
        static CLOCK: Cell<Option<(Instant, Duration)>> = const { Cell::new(None) };
    }

    loom::lazy_static! {
        /// Taken with each move, and each look while a model moves time, so
        /// that loom tries both orders of the two.
        static ref ORDER: atomic::AtomicU64 = atomic::AtomicU64::new(0);
    }

    pub(super) fn reset() {
        CLOCK.set(None);
    }

    pub fn now() -> Instant {
        if MOVES.get() {
            ORDER.fetch_add(0, atomic::Ordering::Relaxed);
        }
        let (start, moved) = CLOCK.get().unwrap_or((*FIRST, Duration::ZERO));
        start + moved
    }

    /// One start for all runs, far enough from zero to go back from.
    static FIRST: std::sync::LazyLock<Instant> = std::sync::LazyLock::new(Instant::now);

    std::thread_local! {
        static MOVES: Cell<bool> = const { Cell::new(false) };
    }

    /// Says that this model moves the clock on one thread and reads it on
    /// another.
    pub fn moves() {
        MOVES.set(true);
    }

    /// Moves the clock on.
    pub fn advance(by: Duration) {
        if MOVES.get() {
            ORDER.fetch_add(1, atomic::Ordering::Relaxed);
        }
        let (start, moved) = CLOCK.get().unwrap_or((*FIRST, Duration::ZERO));
        CLOCK.set(Some((start, moved + by)));
    }

    pub(super) fn stand_still() {
        MOVES.set(false);
    }
}

/// Whether something may still be used: in what a thread may use after its
/// end, by mistake.
#[derive(Debug)]
pub struct Alive {
    /// Read by each use and written by the end: loom reports two of them
    /// that nothing orders.
    used: UnsafeCell<()>,
    ended: Cell<bool>,
}

impl Alive {
    #[track_caller]
    pub fn new() -> Alive {
        Alive {
            used: UnsafeCell::new(()),
            ended: Cell::new(false),
        }
    }

    /// A use, which must come before the end.
    #[track_caller]
    pub fn used(&self) {
        assert!(!self.ended.get(), "used after it was freed");
        self.used.with(|_| ());
    }

    /// A change of what nothing else may use meanwhile.
    #[track_caller]
    pub fn changed(&self) {
        assert!(!self.ended.get(), "changed after it was freed");
        self.used.with_mut(|_| ());
    }

    #[track_caller]
    pub fn end(&self) {
        assert!(!self.ended.replace(true), "freed twice");
        self.used.with_mut(|_| ());
    }
}

std::thread_local! {
    /// What ended, kept until the model starts again.
    static ENDED: RefCell<Vec<Box<dyn Any>>> = const { RefCell::new(Vec::new()) };
}

/// Keeps `ended` in memory until the model starts again.
pub fn bury(ended: Box<dyn Any>) {
    ENDED.with(|e| e.borrow_mut().push(ended));
}

/// The counts of Hex objects. An object holds its count in its first word,
/// where loom's atomics do not fit: they are here instead, by the object's
/// address.
pub mod objects {
    use super::*;

    struct Object {
        count: Rc<atomic::AtomicU64>,
        alive: Rc<Alive>,
    }

    std::thread_local! {
        static OBJECTS: RefCell<BTreeMap<usize, Object>> = const { RefCell::new(BTreeMap::new()) };
        /// The counts of objects in the program's data, by address and
        /// thread: they never change, and every thread may look at once.
        static STATIC: RefCell<BTreeMap<(usize, String), Rc<atomic::AtomicU64>>> =
            const { RefCell::new(BTreeMap::new()) };
    }

    pub(super) fn reset() {
        OBJECTS.with(|o| o.borrow_mut().clear());
        STATIC.with(|o| o.borrow_mut().clear());
    }

    /// Notes the object at `at`, just made with a count of 1.
    #[track_caller]
    pub fn made(at: usize) {
        let object = Object {
            count: Rc::new(atomic::AtomicU64::new(1)),
            alive: Rc::new(Alive::new()),
        };
        OBJECTS.with(|o| o.borrow_mut().insert(at, object));
    }

    fn alive(at: usize) -> Option<Rc<Alive>> {
        OBJECTS.with(|o| o.borrow().get(&at).map(|o| o.alive.clone()))
    }

    /// The count of the object at `at`, which is about to be used; that of
    /// one in the program's data is `first`.
    #[track_caller]
    pub fn count(at: usize, first: u64) -> Rc<atomic::AtomicU64> {
        if let Some(alive) = alive(at) {
            alive.used();
            return OBJECTS.with(|o| o.borrow()[&at].count.clone());
        }
        assert_eq!(first, crate::object::STATIC_RC, "an object no one made");
        let key = (at, format!("{:?}", loom::thread::current().id()));
        if let Some(count) = STATIC.with(|s| s.borrow().get(&key).cloned()) {
            return count;
        }
        let count = Rc::new(atomic::AtomicU64::new(first));
        STATIC.with(|s| s.borrow_mut().insert(key, count.clone()));
        count
    }

    /// The object at `at` is freed; its memory is kept, as [`bury`] does.
    #[track_caller]
    pub fn freed(at: usize) {
        alive(at).expect("an object").end();
    }

    /// Changes the object at `at` in place, as the owner of a unique one
    /// does.
    #[track_caller]
    pub fn changed(at: usize) {
        alive(at).expect("an object").changed();
    }

    /// How many objects are not freed.
    pub fn live() -> usize {
        OBJECTS.with(|o| o.borrow().values().filter(|o| !o.alive.ended.get()).count())
    }
}

/// How far a model goes: `preemptions` bounds how often one thread stops
/// another in one run, or `None` tries every order. `LOOM_MAX_PREEMPTIONS`
/// says another bound.
pub fn model(preemptions: impl Into<Option<usize>>, f: impl Fn() + Send + Sync + 'static) {
    let mut builder = loom::model::Builder::new();
    if builder.preemption_bound.is_none() {
        builder.preemption_bound = preemptions.into();
    }
    builder.max_branches = 20_000;
    let runs = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
    let counted = runs.clone();
    let start = Instant::now();
    let bound = builder.preemption_bound;
    let run = move || {
        counted.fetch_add(1, atomic::Ordering::Relaxed);
        ENDED.with(|e| e.borrow_mut().clear());
        objects::reset();
        clock::reset();
        clock::stand_still();
        f();
    };
    // Loom's own `model` writes what each thread does, but takes no bound.
    if std::env::var_os("LOOM_LOG").is_some() {
        return loom::model(run);
    }
    builder.check(run);
    let name = std::thread::current()
        .name()
        .unwrap_or("a model")
        .to_string();
    let bound = bound.map_or("every order".to_string(), |n| {
        format!("at most {n} preemptions")
    });
    println!(
        "{name}: {} runs, {bound}, {:.1} s",
        runs.load(atomic::Ordering::Relaxed),
        start.elapsed().as_secs_f64()
    );
}

/// The deques of `crossbeam-deque`, each a queue under a lock: that the
/// real ones give each task once, and what its pusher did before with it,
/// is taken on trust.
pub mod deque {
    use super::Mutex;
    use std::collections::VecDeque;
    use std::sync::Arc;

    type Queue<T> = Mutex<VecDeque<T>>;

    pub enum Steal<T> {
        Empty,
        Success(T),
        /// Never given here.
        #[allow(dead_code)]
        Retry,
    }

    fn take<T>(queue: &Queue<T>) -> Option<T> {
        queue.lock().unwrap().pop_front()
    }

    pub struct Injector<T>(Queue<T>);

    impl<T> Injector<T> {
        pub fn new() -> Injector<T> {
            Injector(Mutex::new(VecDeque::new()))
        }

        pub fn push(&self, task: T) {
            self.0.lock().unwrap().push_back(task);
        }

        pub fn steal(&self) -> Steal<T> {
            take(&self.0).map_or(Steal::Empty, Steal::Success)
        }

        pub fn is_empty(&self) -> bool {
            self.0.lock().unwrap().is_empty()
        }

        /// Takes one alone, which the real one may do too.
        pub fn steal_batch_and_pop(&self, _: &Worker<T>) -> Steal<T> {
            take(&self.0).map_or(Steal::Empty, Steal::Success)
        }
    }

    pub struct Worker<T>(Arc<Queue<T>>);

    impl<T> Worker<T> {
        pub fn new_fifo() -> Worker<T> {
            Worker(Arc::new(Mutex::new(VecDeque::new())))
        }

        pub fn stealer(&self) -> Stealer<T> {
            Stealer(self.0.clone())
        }

        pub fn push(&self, task: T) {
            self.0.lock().unwrap().push_back(task);
        }

        pub fn pop(&self) -> Option<T> {
            take(&self.0)
        }

        pub fn len(&self) -> usize {
            self.0.lock().unwrap().len()
        }

        pub fn is_empty(&self) -> bool {
            self.len() == 0
        }
    }

    pub struct Stealer<T>(Arc<Queue<T>>);

    impl<T> Stealer<T> {
        pub fn len(&self) -> usize {
            self.0.lock().unwrap().len()
        }

        pub fn steal(&self) -> Steal<T> {
            take(&self.0).map_or(Steal::Empty, Steal::Success)
        }
    }
}

/// What the reactor uses of `mio`: a poll that a model gives its events
/// ([`mio::report`]).
pub mod mio {
    pub use ::mio::{event, Interest, Token};

    use super::{clock, Condvar, Mutex};
    use std::io;
    use std::sync::Arc;
    use std::time::Duration;

    #[derive(Default)]
    struct State {
        found: Mutex<Vec<Event>>,
        change: Condvar,
    }

    #[derive(Clone, Copy)]
    pub struct Event(Token);

    /// A source that became readable.
    impl Event {
        pub fn token(&self) -> Token {
            self.0
        }
        pub fn is_readable(&self) -> bool {
            true
        }
        pub fn is_read_closed(&self) -> bool {
            false
        }
        pub fn is_writable(&self) -> bool {
            false
        }
        pub fn is_write_closed(&self) -> bool {
            false
        }
        pub fn is_error(&self) -> bool {
            false
        }
    }

    pub struct Events(Vec<Event>);

    impl Events {
        pub fn with_capacity(_: usize) -> Events {
            Events(Vec::new())
        }
    }

    impl<'a> IntoIterator for &'a Events {
        type Item = &'a Event;
        type IntoIter = std::slice::Iter<'a, Event>;
        fn into_iter(self) -> Self::IntoIter {
            self.0.iter()
        }
    }

    pub struct Registry(Arc<State>);

    impl Registry {
        pub fn try_clone(&self) -> io::Result<Registry> {
            Ok(Registry(self.0.clone()))
        }

        pub fn register(
            &self,
            _: &mut impl event::Source,
            _: Token,
            _: Interest,
        ) -> io::Result<()> {
            Ok(())
        }

        pub fn deregister(&self, _: &mut impl event::Source) -> io::Result<()> {
            Ok(())
        }

        /// The source of `token` is readable.
        pub fn report(&self, token: Token) {
            self.0.found.lock().unwrap().push(Event(token));
            self.0.change.notify_one();
        }
    }

    pub struct Waker(Registry, Token);

    impl Waker {
        pub fn new(registry: &Registry, token: Token) -> io::Result<Waker> {
            Ok(Waker(registry.try_clone()?, token))
        }

        pub fn wake(&self) -> io::Result<()> {
            self.0.report(self.1);
            Ok(())
        }
    }

    pub struct Poll(Registry);

    impl Poll {
        pub fn new() -> io::Result<Poll> {
            Ok(Poll(Registry(Arc::default())))
        }

        pub fn registry(&self) -> &Registry {
            &self.0
        }

        /// Waits for an event; with a timeout and none there, the time
        /// passes at once. A minute never does: a poll that should have
        /// been woken before is found, as it waits for good.
        pub fn poll(&mut self, events: &mut Events, timeout: Option<Duration>) -> io::Result<()> {
            let state = &self.0 .0;
            let mut found = state.found.lock().unwrap();
            while found.is_empty() {
                if let Some(timeout) = timeout.filter(|t| t.as_secs() < 60) {
                    drop(found);
                    clock::advance(timeout);
                    events.0.clear();
                    return Ok(());
                }
                found = state.change.wait(found).unwrap();
            }
            events.0 = std::mem::take(&mut *found);
            Ok(())
        }
    }
}

/// What the models take for granted of loom, and of what is above.
#[cfg(test)]
mod models {
    use super::atomic::{AtomicBool, Ordering};
    use super::model;
    use crate::task::on_threads::{run, spawn};
    use crate::task::Waker;
    use std::sync::Arc;

    /// Each of two threads says it is there, then looks for the other: with
    /// `order`, whether both can miss the other.
    fn both_may_miss(order: [Ordering; 2]) {
        model(None, move || {
            let [a, b] = [(); 2].map(|_| Arc::new(AtomicBool::new(false)));
            let (a2, b2) = (a.clone(), b.clone());
            let other = loom::thread::spawn(move || {
                a2.store(true, order[0]);
                b2.load(order[1])
            });
            b.store(true, order[0]);
            let seen = a.load(order[1]);
            assert!(other.join().unwrap() || seen, "both missed the other");
        });
    }

    #[test]
    fn with_seq_cst_one_of_two_sees_the_other() {
        both_may_miss([Ordering::SeqCst; 2]);
    }

    #[test]
    #[should_panic(expected = "both missed the other")]
    fn with_release_and_acquire_both_may_miss_the_other() {
        both_may_miss([Ordering::Release, Ordering::Acquire]);
    }

    #[test]
    #[should_panic]
    fn a_wake_that_nothing_orders_before_the_end_is_found() {
        model(None, || {
            run(|| {
                let me = Waker::current().unwrap();
                spawn(move || me.wake());
            })
        });
    }
}
