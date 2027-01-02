//! The M:N scheduler (T64): many tasks on several threads, stealing, park
//! and wake from other tasks and threads, and the end of `run`.

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use hex_runtime::sched::{run, spawn};
use hex_runtime::task::{header_of, hex_preempt, park, yield_now, Waker};

#[test]
fn thousands_of_tasks_on_several_threads() {
    let sum = Arc::new(AtomicU64::new(0));
    let threads = Arc::new(Mutex::new(HashSet::new()));
    let (s, t) = (sum.clone(), threads.clone());
    run(4, move || {
        for i in 0..5000u64 {
            let (s, t) = (s.clone(), t.clone());
            spawn(move || {
                for _ in 0..3 {
                    t.lock().unwrap().insert(std::thread::current().id());
                    yield_now();
                }
                s.fetch_add(i, Ordering::Relaxed);
            })
            .unwrap();
        }
    })
    .unwrap();
    assert_eq!(sum.load(Ordering::Relaxed), 5000 * 4999 / 2);
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
    if cores > 1 {
        assert!(
            threads.lock().unwrap().len() > 1,
            "idle workers steal tasks from the busy one"
        );
    }
}

#[test]
fn run_waits_for_tasks_spawned_by_tasks() {
    let count = Arc::new(AtomicUsize::new(0));
    let c = count.clone();
    run(3, move || {
        for _ in 0..10 {
            let c = c.clone();
            spawn(move || {
                for _ in 0..10 {
                    let c = c.clone();
                    spawn(move || {
                        yield_now();
                        c.fetch_add(1, Ordering::Relaxed);
                    })
                    .unwrap();
                }
            })
            .unwrap();
        }
    })
    .unwrap();
    assert_eq!(count.load(Ordering::Relaxed), 100);
}

/// A slot one task fills and another waits on, with the waiter's waker.
struct Slot {
    value: AtomicU64,
    full: AtomicBool,
    waiter: Mutex<Option<Waker>>,
}

impl Slot {
    fn new() -> Arc<Slot> {
        Arc::new(Slot {
            value: AtomicU64::new(0),
            full: AtomicBool::new(false),
            waiter: Mutex::new(None),
        })
    }

    fn put(&self, value: u64) {
        self.value.store(value, Ordering::Relaxed);
        self.full.store(true, Ordering::Release);
        if let Some(waker) = self.waiter.lock().unwrap().take() {
            waker.wake();
        }
    }

    fn take(&self) -> u64 {
        loop {
            *self.waiter.lock().unwrap() = Waker::current();
            if self.full.swap(false, Ordering::AcqRel) {
                self.waiter.lock().unwrap().take();
                return self.value.load(Ordering::Relaxed);
            }
            park();
        }
    }
}

#[test]
fn park_and_wake_pass_values_back_and_forth() {
    // Two tasks hand a number to each other 2000 times; each waits parked.
    let (ping, pong) = (Slot::new(), Slot::new());
    let result = Arc::new(AtomicU64::new(0));
    let (a_ping, a_pong, out) = (ping.clone(), pong.clone(), result.clone());
    run(4, move || {
        let (b_ping, b_pong) = (a_ping.clone(), a_pong.clone());
        spawn(move || {
            for _ in 0..2000 {
                let n = b_ping.take();
                b_pong.put(n + 1);
            }
        })
        .unwrap();
        let mut n = 0;
        for _ in 0..2000 {
            a_ping.put(n);
            n = a_pong.take();
        }
        out.store(n, Ordering::Relaxed);
    })
    .unwrap();
    assert_eq!(result.load(Ordering::Relaxed), 2000);
}

#[test]
fn a_wake_before_park_is_not_lost() {
    let done = Arc::new(AtomicBool::new(false));
    let d = done.clone();
    run(2, move || {
        let waker = Waker::current().unwrap();
        waker.wake();
        // Returns at once: the wake came first.
        park();
        d.store(true, Ordering::Relaxed);
    })
    .unwrap();
    assert!(done.load(Ordering::Relaxed));
}

#[test]
fn a_wake_from_another_thread() {
    let woken = Arc::new(AtomicBool::new(false));
    let w = woken.clone();
    run(2, move || {
        let waker = Waker::current().unwrap();
        let thread = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(20));
            waker.wake();
        });
        park();
        w.store(true, Ordering::Relaxed);
        thread.join().unwrap();
    })
    .unwrap();
    assert!(woken.load(Ordering::Relaxed));
}

#[test]
fn a_busy_task_does_not_hold_up_others() {
    // One worker: the busy task only lets the other run because its budget
    // runs out (D30), as compiled loops do.
    let log = Arc::new(Mutex::new(Vec::new()));
    let l = log.clone();
    run(1, move || {
        let other = l.clone();
        spawn(move || other.lock().unwrap().push("other ran")).unwrap();
        let marker = 0u8;
        let header = header_of(&marker as *const u8 as usize);
        // As a loop that runs for a few slices.
        let started = std::time::Instant::now();
        while started.elapsed() < 4 * hex_runtime::task::SLICE {
            // SAFETY: the header of this task's own region.
            unsafe { (*header).budget = -1 };
            hex_preempt();
        }
        l.lock().unwrap().push("busy done");
    })
    .unwrap();
    assert_eq!(*log.lock().unwrap(), ["other ran", "busy done"]);
}

#[test]
fn a_panic_in_a_task_reaches_run() {
    let caught = std::panic::catch_unwind(|| {
        run(2, || {
            spawn(|| panic!("boom")).unwrap();
        })
    });
    assert!(caught.is_err());
}

#[test]
fn spawn_outside_a_scheduler_is_an_error() {
    assert!(spawn(|| {}).is_err());
}

/// Tasks queued one after the other wake one worker, which wakes the next:
/// the task that queued them does not let others run, so those must all
/// start on other workers.
#[test]
fn tasks_queued_together_all_find_a_worker() {
    const WORKERS: usize = 4;
    const ROUNDS: usize = 200;
    let slow = Arc::new(AtomicUsize::new(0));
    let s = slow.clone();
    run(WORKERS, move || {
        for round in 0..ROUNDS {
            let started = Arc::new(AtomicUsize::new(0));
            for _ in 1..WORKERS {
                let started = started.clone();
                spawn(move || {
                    // Each holds its worker until all have one.
                    started.fetch_add(1, Ordering::SeqCst);
                    while started.load(Ordering::SeqCst) < WORKERS - 1 {
                        std::thread::yield_now();
                    }
                })
                .unwrap();
            }
            let since = Instant::now();
            while started.load(Ordering::SeqCst) < WORKERS - 1 {
                std::thread::yield_now();
            }
            // A worker nobody woke looks for itself after 100 ms.
            if since.elapsed() > Duration::from_millis(80) {
                s.fetch_add(1, Ordering::SeqCst);
            }
            // At some rounds the workers still search, at others they sleep.
            std::thread::sleep(Duration::from_micros(round as u64 % 8 * 10));
        }
    })
    .unwrap();
    let slow = slow.load(Ordering::SeqCst);
    assert!(slow < ROUNDS / 10, "{slow} of {ROUNDS} rounds waited");
}
