//! Calls on the main thread, the one that called `run`.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread::{current, sleep, ThreadId};
use std::time::{Duration, Instant};

use hex_runtime::blocking::blocking;
use hex_runtime::main_thread::on_main_thread;
use hex_runtime::sched::{run, spawn};
use hex_runtime::task::yield_now;

fn made_on(main: ThreadId) {
    assert_eq!(on_main_thread(|| current().id()), main);
}

#[test]
fn every_call_is_on_the_main_thread() {
    for workers in [1, 2, 8] {
        for _ in 0..50 {
            let main = current().id();
            let made = Arc::new(AtomicUsize::new(0));
            let count = made.clone();
            run(workers, move || {
                for _ in 0..8 {
                    let count = count.clone();
                    spawn(move || {
                        for _ in 0..20 {
                            made_on(main);
                            yield_now();
                            count.fetch_add(1, Ordering::Relaxed);
                        }
                    })
                    .unwrap();
                }
                made_on(main);
            })
            .unwrap();
            assert_eq!(made.load(Ordering::Relaxed), 160);
        }
    }
}

#[test]
fn a_busy_task_does_not_hold_up_a_call() {
    // With one worker too: the main thread is not that worker any more.
    let main = current().id();
    run(1, move || {
        made_on(main);
        let stop = Arc::new(AtomicBool::new(false));
        let seen = stop.clone();
        spawn(move || {
            while !seen.load(Ordering::Relaxed) {
                yield_now();
            }
        })
        .unwrap();
        for _ in 0..100 {
            made_on(main);
        }
        stop.store(true, Ordering::Relaxed);
    })
    .unwrap();
}

#[test]
fn a_call_that_lasts_holds_up_no_task() {
    run(1, || {
        let ran = Arc::new(AtomicBool::new(false));
        let seen = ran.clone();
        spawn(move || ran.store(true, Ordering::SeqCst)).unwrap();
        let during = on_main_thread(move || {
            let start = Instant::now();
            while !seen.load(Ordering::SeqCst) && start.elapsed() < Duration::from_secs(10) {
                sleep(Duration::from_millis(1));
            }
            seen.load(Ordering::SeqCst)
        });
        assert!(during);
    })
    .unwrap();
}

#[test]
fn calls_go_on_beside_long_blocking_calls() {
    // Among the workers that step aside for a spare is the main thread,
    // which is then wanted while it waits as one.
    for workers in [1, 3] {
        for _ in 0..10 {
            let main = current().id();
            run(workers, move || {
                for i in 0..24 {
                    spawn(move || {
                        blocking(move || sleep(Duration::from_millis(2 + i % 3)));
                        made_on(main);
                        blocking(|| sleep(Duration::from_millis(1)));
                        made_on(main);
                    })
                    .unwrap();
                }
            })
            .unwrap();
        }
    }
}

#[test]
fn a_panic_goes_to_the_caller_and_later_calls_are_made() {
    let main = current().id();
    run(2, move || {
        let failed = std::panic::catch_unwind(|| on_main_thread(|| panic!("no window")));
        let payload = failed.unwrap_err();
        assert_eq!(payload.downcast_ref::<&str>(), Some(&"no window"));
        made_on(main);
    })
    .unwrap();
}

#[test]
fn outside_a_scheduler_the_caller_makes_the_call() {
    made_on(current().id());
}
