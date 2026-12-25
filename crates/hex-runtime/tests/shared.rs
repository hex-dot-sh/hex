//! `Shared` cells across threads (T70, D56): readers never see an object
//! a writer has released, updates run one at a time, and additions land
//! only between them.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use hex_runtime::object::{
    hex_alloc, hex_dec, live_objects, payload, Header, HEADER_SIZE, RELEASE,
};
use hex_runtime::sched::{run, spawn};
use hex_runtime::scope::Cancel;
use hex_runtime::shared::{
    hex_shared_add, hex_shared_adding, hex_shared_get_object, hex_shared_get_word,
    hex_shared_holds, hex_shared_lock, hex_shared_make_object, hex_shared_make_word,
    hex_shared_put_object, hex_shared_put_word,
};
use hex_runtime::task::yield_now;

/// The tests count live objects, which every test changes.
static LOCK: Mutex<()> = Mutex::new(());

/// One test at a time, with live objects counted: they are counted only
/// when asked, before the first is made.
fn lock() -> std::sync::MutexGuard<'static, ()> {
    hex_runtime::object::count_live_objects();
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

const ALIVE: u64 = 0xA11CE;
const DEAD: u64 = 0xDEAD;

/// Marks a released object, so a reader that got it too late sees it.
unsafe extern "C" fn poison(object: *mut Header, mode: u64) {
    if mode == RELEASE {
        unsafe { *(payload(object) as *mut u64) = DEAD };
    }
}

fn alive() -> *mut Header {
    // SAFETY: an object with one word, which `poison` accepts.
    unsafe {
        let object = hex_alloc(HEADER_SIZE as u64 + 8, Some(poison));
        *(payload(object) as *mut u64) = ALIVE;
        object
    }
}

#[derive(Clone, Copy)]
struct Handle(*mut Header);

// SAFETY: a cell is made for sharing; its functions are atomic.
unsafe impl Send for Handle {}

impl Handle {
    fn get(self) -> *mut Header {
        self.0
    }
}

#[test]
fn readers_never_get_a_released_object() {
    let _lock = lock();
    let live = live_objects();
    let bad = Arc::new(AtomicUsize::new(0));
    let seen = bad.clone();
    run(4, move || {
        let first = alive();
        // SAFETY: a live object, which the cell takes a reference to.
        let cell = Handle(unsafe { hex_shared_make_object(first) });
        unsafe { hex_dec(first) };
        for _ in 0..3 {
            let bad = seen.clone();
            spawn(move || {
                for i in 0..200_000 {
                    // SAFETY: the cell lives until every task ends.
                    unsafe {
                        let object = hex_shared_get_object(cell.get());
                        if *(payload(object) as *const u64) != ALIVE {
                            bad.fetch_add(1, Ordering::Relaxed);
                        }
                        hex_dec(object);
                    }
                    if i % 1000 == 0 {
                        yield_now();
                    }
                }
            })
            .unwrap();
        }
        for i in 0..200_000 {
            // SAFETY: the guard holds the lock until it is released.
            unsafe {
                let guard = hex_shared_lock(cell.get());
                let next = alive();
                hex_shared_put_object(guard, next);
                hex_dec(next);
                hex_dec(guard);
            }
            if i % 1000 == 0 {
                yield_now();
            }
        }
        // The readers hold no reference to the cell: it is released once
        // they have ended.
        CELLS.lock().unwrap().push(cell);
    })
    .unwrap();
    for cell in CELLS.lock().unwrap().drain(..) {
        // SAFETY: every task has ended.
        unsafe { hex_dec(cell.get()) };
    }
    assert_eq!(
        bad.load(Ordering::Relaxed),
        0,
        "a reader got a released object"
    );
    assert_eq!(live_objects(), live);
}

/// Fails the tests if a minute passes before the number it gives is 1:
/// tasks that wait for good never let `run` return.
fn watchdog() -> Arc<AtomicUsize> {
    let done = Arc::new(AtomicUsize::new(0));
    let finished = done.clone();
    std::thread::spawn(move || {
        for _ in 0..600 {
            std::thread::sleep(std::time::Duration::from_millis(100));
            if finished.load(Ordering::Acquire) == 1 {
                return;
            }
        }
        eprintln!("the tasks stopped: a wake was lost");
        std::process::exit(1);
    });
    done
}

/// Cells released once their tasks have ended.
static CELLS: Mutex<Vec<Handle>> = Mutex::new(Vec::new());

#[test]
fn additions_never_land_inside_an_update() {
    // Three tasks add, atomically when they may and under the lock when an
    // update holds it; one updates under the lock, yielding as it holds it.
    // An addition landing inside an update would be lost. Many rounds, as
    // this also caught a lost wake in the scheduler (T70): a task handed
    // the lock parked for good, and a watchdog fails the test then.
    let _lock = lock();
    let live = live_objects();
    let done = watchdog();
    for _ in 0..150 {
        let cell = Handle(hex_shared_make_word(0));
        run(4, move || {
            for _ in 0..3 {
                spawn(move || {
                    for i in 0..20_000 {
                        // SAFETY: as in the stdlib: an addition when
                        // allowed, else an update under the lock.
                        unsafe {
                            if hex_shared_adding(cell.get()) {
                                hex_shared_add(cell.get(), 1);
                            } else {
                                let guard = hex_shared_lock(cell.get());
                                let n = hex_shared_get_word(cell.get());
                                hex_shared_put_word(guard, n + 1);
                                hex_dec(guard);
                            }
                        }
                        if i % 100 == 0 {
                            yield_now();
                        }
                    }
                })
                .unwrap();
            }
            for i in 0..20_000 {
                // SAFETY: an update that reads, yields while it holds the
                // lock, and writes.
                unsafe {
                    let guard = hex_shared_lock(cell.get());
                    let n = hex_shared_get_word(cell.get());
                    if i % 100 == 0 {
                        yield_now();
                    }
                    hex_shared_put_word(guard, n + 1);
                    hex_dec(guard);
                }
            }
        })
        .unwrap();
        // SAFETY: every task has ended.
        unsafe {
            assert_eq!(hex_shared_get_word(cell.get()), 80_000);
            hex_dec(cell.get());
        }
    }
    done.store(1, Ordering::Release);
    assert_eq!(live_objects(), live);
}

/// Spins about `ns` nanoseconds, holding the worker.
fn spin(ns: u64) {
    let start = std::time::Instant::now();
    while start.elapsed() < std::time::Duration::from_nanos(ns) {
        std::hint::spin_loop();
    }
}

#[test]
fn a_cancelled_task_leaves_the_lock_to_the_next() {
    // MD3: two tasks wait for the lock, and its holder cancels the first
    // just before it releases the lock, a little later each round, so in
    // some rounds the lock is freed for a task that has given up already.
    // The second must get it all the same: else it waits for good, and
    // the watchdog fails the test.
    let _lock = lock();
    let live = live_objects();
    let done = watchdog();
    let cell = Handle(hex_shared_make_word(0));
    const ROUNDS: u64 = 40_000;
    run(4, move || {
        for round in 0..ROUNDS {
            let ended = Arc::new(AtomicUsize::new(0));
            let cancel = Cancel::default();
            // SAFETY: the test holds the cell until `run` returns.
            let guard = unsafe { hex_shared_lock(cell.get()) };
            for scope in [cancel.clone(), Cancel::default()] {
                let ended = ended.clone();
                let started = Arc::new(AtomicUsize::new(0));
                let start = started.clone();
                spawn(move || {
                    start.store(1, Ordering::Release);
                    scope.run(|| {
                        // SAFETY: as above.
                        unsafe {
                            let guard = hex_shared_lock(cell.get());
                            let held = hex_shared_holds(guard);
                            hex_dec(guard);
                            assert!(held || scope.is_cancelled());
                        }
                    });
                    ended.fetch_add(1, Ordering::Release);
                })
                .unwrap();
                while started.load(Ordering::Acquire) == 0 {
                    yield_now();
                }
                // Long enough for the task to park, far less than the
                // wait after which it is handed the lock.
                spin(15_000);
            }
            cancel.cancel();
            spin(round % 100 * 100);
            // SAFETY: the guard taken above.
            unsafe { hex_dec(guard) };
            while ended.load(Ordering::Acquire) < 2 {
                yield_now();
            }
        }
    })
    .unwrap();
    // SAFETY: every task has ended.
    unsafe { hex_dec(cell.get()) };
    done.store(1, Ordering::Release);
    assert_eq!(live_objects(), live);
}
