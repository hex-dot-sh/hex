//! The workers (D425): these run whole, and switch to the stacks of their
//! tasks.

use super::*;
use crate::scope::Cancel;
use crate::sync::model;
use crate::task::park;

/// Runs `f` on a thread that is no worker, as the reactor's.
fn elsewhere(f: impl FnOnce() + 'static) -> loom::thread::JoinHandle<()> {
    loom::thread::spawn(f)
}

#[test]
fn a_task_runs_and_the_workers_stop() {
    model(2, || {
        run(2, || {
            spawn(|| {}).unwrap();
        })
        .unwrap();
    });
}

/// One worker holds its thread up: the other, asleep or about to be, takes
/// the task.
#[test]
fn an_idle_worker_steals_the_task() {
    model(2, || {
        run(2, || {
            let ran = Arc::new(AtomicBool::new(false));
            let stolen = ran.clone();
            spawn(move || stolen.store(true, Ordering::Release)).unwrap();
            // Without letting this worker run it.
            while !ran.load(Ordering::Acquire) {
                crate::sync::yield_now();
            }
        })
        .unwrap();
    });
}

/// A task that parks is woken from a thread that is no worker, while the
/// workers fall asleep.
#[test]
fn a_wake_from_elsewhere_finds_a_worker() {
    model(2, || {
        run(2, || {
            let me = Waker::current().unwrap();
            let woken = Arc::new((AtomicBool::new(false), Mutex::new(())));
            let waking = woken.clone();
            elsewhere(move || {
                let _guard = waking.1.lock().unwrap();
                waking.0.store(true, Ordering::Release);
                me.wake();
            });
            while !woken.0.load(Ordering::Acquire) {
                park();
            }
            drop(woken.1.lock().unwrap());
        })
        .unwrap();
    });
}

/// Two tasks that wake each other, each from its worker.
#[test]
fn a_task_wakes_another_from_its_worker() {
    model(2, || {
        run(2, || {
            let me = Waker::current().unwrap();
            let woken = Arc::new((AtomicBool::new(false), Mutex::new(())));
            let waking = woken.clone();
            spawn(move || {
                let _guard = waking.1.lock().unwrap();
                waking.0.store(true, Ordering::Release);
                me.wake();
            })
            .unwrap();
            while !woken.0.load(Ordering::Acquire) {
                park();
            }
            drop(woken.1.lock().unwrap());
        })
        .unwrap();
    });
}

/// The scheduler of the running task, with the monitor's loop kept from
/// starting: it looks again and again, which a model cannot follow to an
/// end. [`look_once`] is what it does.
fn unwatched() -> Arc<Shared> {
    let shared = scheduler().unwrap();
    // SAFETY: `run` made it with `Arc::new`, and holds it while tasks live.
    let shared = unsafe {
        Arc::increment_strong_count(shared);
        Arc::from_raw(shared)
    };
    shared.watched.store(true, Ordering::Relaxed);
    shared
}

/// What the monitor does when it finds the worker with the slot `index`
/// still in the call it saw last.
fn look_once(shared: &Arc<Shared>, index: usize) {
    let seen = shared.slots[index].call.load(Ordering::Acquire);
    if seen != 0 && seen != REPLACED {
        shared.relieve(index, seen);
    }
}

/// The only worker stays in a blocking call that ends only once another
/// task ran: a spare runs it.
#[test]
fn a_spare_runs_the_tasks_behind_a_long_call() {
    model(2, || {
        run(1, || {
            let shared = unwatched();
            let ran = Arc::new((Mutex::new(false), Condvar::new()));
            let runs = ran.clone();
            spawn(move || {
                *runs.0.lock().unwrap() = true;
                runs.1.notify_one();
                // Waits, with the only spare at work, until the worker in
                // the call above is a spare itself.
                assert_eq!(wait_for_a_call(None), Wait::Ready);
            })
            .unwrap();
            crate::task::call_on_worker(Box::new(move || {
                elsewhere(move || look_once(&shared, 0));
                let mut done = ran.0.lock().unwrap();
                while !*done {
                    done = ran.1.wait(done).unwrap();
                }
            }));
        })
        .unwrap();
    });
}

/// What the worker in a long call would run next is in the queues of all once
/// the monitor has seen the call, also when that has woken a task and while a
/// spare looks for one (D481).
#[test]
fn a_long_call_leaves_no_task_in_its_worker() {
    model(2, || {
        run(1, || {
            let shared = unwatched();
            let ran = Arc::new(AtomicUsize::new(0));
            let (runs, here) = (ran.clone(), Arc::new(Mutex::new(None::<Waker>)));
            let (waits, me) = (here.clone(), Waker::current().unwrap());
            spawn(move || {
                *waits.lock().unwrap() = Waker::current();
                me.wake();
                crate::task::park();
                runs.fetch_add(1, Ordering::Relaxed);
            })
            .unwrap();
            while here.lock().unwrap().is_none() {
                crate::task::park();
            }
            let runs = ran.clone();
            spawn(move || {
                runs.fetch_add(1, Ordering::Relaxed);
            })
            .unwrap();
            let left = shared.clone();
            crate::task::call_on_worker(Box::new(move || {
                here.lock().unwrap().take().unwrap().wake();
                elsewhere(move || look_once(&shared, 0)).join().unwrap();
                assert_eq!(left.stealers[0].woken.len(), 0);
                assert_eq!(left.stealers[0].new.len(), 0);
                assert!(left.slots[0].next.load(Ordering::Acquire).is_null());
            }));
            while ran.load(Ordering::Relaxed) < 2 {
                crate::task::yield_now();
            }
        })
        .unwrap();
    });
}

/// Every worker finds a call that ends only once the last task ran, and so
/// does the last spare, sent as they begin: it leaves its call for later, and
/// runs that task.
fn the_last_spare_stays_out_of_calls(workers: usize) {
    model(2, move || {
        run(workers, move || {
            let shared = unwatched();
            let ran = Arc::new((Mutex::new(false), Condvar::new()));
            let until_it_ran = |ran: Arc<(Mutex<bool>, Condvar)>| {
                let mut done = ran.0.lock().unwrap();
                while !*done {
                    done = ran.1.wait(done).unwrap();
                }
            };
            for _ in 0..workers {
                let ran = ran.clone();
                spawn(move || {
                    crate::blocking::blocking(move || until_it_ran(ran)).unwrap();
                })
                .unwrap();
            }
            let runs = ran.clone();
            spawn(move || {
                *runs.0.lock().unwrap() = true;
                runs.1.notify_all();
            })
            .unwrap();
            crate::task::call_on_worker(Box::new(move || {
                let index = LOCAL.with(|local| local.borrow().as_ref().unwrap().2);
                elsewhere(move || look_once(&shared, index));
                until_it_ran(ran);
            }));
        })
        .unwrap();
    });
}

#[test]
fn the_last_spare_of_one_worker_stays_out_of_calls() {
    the_last_spare_stays_out_of_calls(1);
}

#[test]
fn the_last_spare_of_two_workers_stays_out_of_calls() {
    the_last_spare_stays_out_of_calls(2);
}

/// The call returns as a spare is sent in the worker's place: one of the
/// two goes on with the task, and no more than one.
#[test]
fn a_call_returns_as_a_spare_is_sent() {
    model(2, || {
        run(1, || {
            let shared = unwatched();
            crate::task::call_on_worker(Box::new(move || {
                elsewhere(move || look_once(&shared, 0));
            }));
        })
        .unwrap();
    });
}

/// A spare is free again as the task that waits for one is cancelled.
#[test]
fn a_task_is_woken_as_a_spare_is_free() {
    model(2, || {
        run(1, || {
            let shared = scheduler().unwrap();
            // SAFETY: the scheduler lives while this task does, in an `Arc`,
            // which this makes one more of: the thread that frees the spare
            // may be at it when the scheduler has ended.
            let shared = unsafe {
                Arc::increment_strong_count(shared);
                Arc::from_raw(shared)
            };
            shared.full.store(true, Ordering::SeqCst);
            let scope = Cancel::default();
            let me = Waker::current().unwrap();
            elsewhere(move || {
                shared.full.store(false, Ordering::SeqCst);
                shared.wake_waiting();
            });
            // Another wake, that is over before the task ends.
            let waking = elsewhere(move || me.wake());
            assert_eq!(scope.run(|| wait_for_a_call(None)), Wait::Ready);
            waking.join().unwrap();
        })
        .unwrap();
    });
}

/// A task is cancelled as the spare it waits for is free: it goes on with
/// one of the two, and nothing wakes it after it has ended.
#[test]
fn a_task_is_cancelled_as_a_spare_is_free() {
    model(2, || {
        run(1, || {
            // SAFETY: the scheduler lives while this task does.
            let shared: &'static Shared = unsafe { &*scheduler().unwrap() };
            shared.full.store(true, Ordering::SeqCst);
            let scope = Cancel::default();
            let cancelled = scope.clone();
            let cancelling = elsewhere(move || cancelled.cancel());
            let freeing = elsewhere(move || {
                shared.full.store(false, Ordering::SeqCst);
                shared.wake_waiting();
            });
            assert_ne!(scope.run(|| wait_for_a_call(None)), Wait::TimedOut);
            assert!(shared.waiting.lock().unwrap().is_empty());
            // The scheduler may not end before they are done with it.
            cancelling.join().unwrap();
            freeing.join().unwrap();
        })
        .unwrap();
    });
}

/// Tasks whose turn is over go to the queue of all (D477) while the workers
/// fall asleep or look elsewhere: each runs on, once.
#[test]
fn tasks_whose_turn_is_over_run_on() {
    model(2, || {
        run(2, || {
            let ends = Arc::new(AtomicUsize::new(0));
            for _ in 0..2 {
                let ends = ends.clone();
                spawn(move || {
                    for _ in 0..2 {
                        // The time goes on by half a turn at each look, so
                        // the turn is over soon, if not at once (D484).
                        loop {
                            crate::task::leave_budget(-crate::task::BUDGET);
                            if crate::task::give_way() {
                                break;
                            }
                        }
                    }
                    assert!(ends.fetch_add(1, Ordering::Relaxed) < 2);
                })
                .unwrap();
            }
        })
        .unwrap();
    });
}

/// A call that took as long as a turn, with another task queued: its task
/// goes behind that one (D479), and is in one place only.
#[test]
fn a_task_goes_behind_the_others_after_a_long_call() {
    model(2, || {
        run(1, || {
            let _shared = unwatched();
            let ran = Arc::new(AtomicBool::new(false));
            let runs = ran.clone();
            spawn(move || runs.store(true, Ordering::Release)).unwrap();
            // The time goes on by half a turn at each look.
            crate::task::call_on_worker(Box::new(|| {
                ticks();
            }));
            assert!(ran.load(Ordering::Acquire));
        })
        .unwrap();
    });
}

/// Two tasks that go on waking each other, each into the slot, end their
/// row after a turn: the one that is woken from elsewhere meanwhile runs.
#[test]
fn a_task_runs_beside_two_that_wake_each_other() {
    model(2, || {
        run(1, || {
            let over = Arc::new(AtomicBool::new(false));
            let me = Waker::current().unwrap();
            let ends = over.clone();
            let waking = elsewhere(move || {
                ends.store(true, Ordering::Release);
                me.wake();
            });
            let wakers = Arc::new(Mutex::new([None::<Waker>, None]));
            for me in 0..2 {
                let wakers = wakers.clone();
                spawn(move || {
                    wakers.lock().unwrap()[me] = Waker::current();
                    for _ in 0..3 {
                        let other = wakers.lock().unwrap()[1 - me];
                        if let Some(other) = other {
                            other.wake();
                        }
                        crate::task::yield_now();
                    }
                })
                .unwrap();
            }
            while !over.load(Ordering::Acquire) {
                park();
            }
            waking.join().unwrap();
        })
        .unwrap();
    });
}
