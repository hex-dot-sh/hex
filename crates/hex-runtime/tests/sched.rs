//! The M:N scheduler (T64): many tasks on several threads, stealing, park
//! and wake from other tasks and threads, and the end of `run`.

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use hex_runtime::sched::{run, spawn};
use hex_runtime::task::{header_of, hex_preempt, park, yield_now, Waker, BUDGET};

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
        for _ in 0..3 {
            // That of the whole turn, not of a piece of it alone.
            // SAFETY: the header of this task's own region.
            unsafe { (*header).budget.store(-BUDGET, Ordering::Relaxed) };
            hex_preempt();
        }
        l.lock().unwrap().push("busy done");
    })
    .unwrap();
    assert_eq!(*log.lock().unwrap(), ["other ran", "busy done"]);
}

#[test]
fn a_woken_task_runs_after_some_turns_of_a_busy_one() {
    // One worker, whose own queue is never empty, as the one busy task goes
    // back into it. What another thread wakes ran only at each 61st turn
    // (D477). It is mostly the next, but on a busy machine the lane of the
    // woken may have had up to two long turns more, of 10 ms each.
    let turns = Arc::new(AtomicUsize::new(0));
    let ran_at = Arc::new(AtomicUsize::new(0));
    let (t, r) = (turns.clone(), ran_at.clone());
    run(1, move || {
        let started = Arc::new(Mutex::new(None));
        let (waiting, now) = (started.clone(), t.clone());
        spawn(move || {
            *waiting.lock().unwrap() = Some(Waker::current().unwrap());
            park();
            r.store(now.load(Ordering::SeqCst), Ordering::SeqCst);
        })
        .unwrap();
        let marker = 0u8;
        let header = header_of(&marker as *const u8 as usize);
        let mut woken_at = 0;
        for turn in 1..=100 {
            t.store(turn, Ordering::SeqCst);
            if turn == 5 {
                let waker = started.lock().unwrap().take().unwrap();
                // By a thread that is no worker, as the reactor's.
                std::thread::spawn(move || waker.wake()).join().unwrap();
                woken_at = turn;
            }
            busy(Duration::from_millis(1));
            // That of the whole turn, not of a piece of it alone.
            // SAFETY: the header of this task's own region.
            unsafe { (*header).budget.store(-BUDGET, Ordering::Relaxed) };
            hex_preempt();
        }
        assert_eq!(woken_at, 5);
    })
    .unwrap();
    let ran_at = ran_at.load(Ordering::SeqCst);
    assert!((5..=50).contains(&ran_at), "after turn {ran_at}");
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

/// Works for `time` without letting others run.
fn busy(time: Duration) {
    let end = Instant::now() + time;
    while Instant::now() < end {
        std::hint::spin_loop();
    }
}

/// A task that sleeps a millisecond again and again until `over`, and
/// counts how often.
fn sleeper(over: &Arc<AtomicBool>, count: &Arc<AtomicUsize>) {
    let (over, count) = (over.clone(), count.clone());
    spawn(move || {
        while !over.load(Ordering::Relaxed) {
            hex_runtime::reactor::sleep(Duration::from_millis(1));
            count.fetch_add(1, Ordering::Relaxed);
        }
    })
    .unwrap();
}

#[test]
fn woken_tasks_run_among_thousands_of_new_ones() {
    // Attack round 23 (D479): each look at the queue of the woken tasks
    // moved them behind all of the worker's own, where they waited until the
    // last of these had run.
    let slept: Vec<_> = (0..20).map(|_| Arc::new(AtomicUsize::new(0))).collect();
    let (all, new) = (slept.clone(), 1000);
    run(1, move || {
        let over = Arc::new(AtomicBool::new(false));
        for count in &all {
            sleeper(&over, count);
        }
        let left = Arc::new(AtomicUsize::new(new));
        for _ in 0..new {
            let (left, over) = (left.clone(), over.clone());
            spawn(move || {
                busy(Duration::from_millis(1));
                if left.fetch_sub(1, Ordering::Relaxed) == 1 {
                    over.store(true, Ordering::Relaxed);
                }
            })
            .unwrap();
        }
    })
    .unwrap();
    // About 50 times each, as the queues take turns of 10 ms.
    for count in &slept {
        let count = count.load(Ordering::Relaxed);
        assert!(count >= 10, "{count} times in a second");
    }
}

#[test]
fn a_new_task_runs_beside_two_that_wake_each_other() {
    // Attack round 23 (D479): with tasks woken from outside all the time,
    // the two went on for good in their worker's slot, and what was in its
    // own queue never ran.
    let started = Arc::new(AtomicUsize::new(0));
    let seen = started.clone();
    run(1, move || {
        let over = Arc::new(AtomicBool::new(false));
        for _ in 0..20 {
            sleeper(&over, &Arc::new(AtomicUsize::new(0)));
        }
        // One that has ended is not in it, and is woken under its lock.
        let wakers = Arc::new(Mutex::new([None::<Waker>, None]));
        for me in 0..2 {
            let (wakers, over) = (wakers.clone(), over.clone());
            spawn(move || {
                wakers.lock().unwrap()[me] = Waker::current();
                while !over.load(Ordering::Relaxed) {
                    busy(Duration::from_micros(200));
                    let woken = {
                        let wakers = wakers.lock().unwrap();
                        wakers[1 - me].map(Waker::wake).is_some()
                    };
                    if woken {
                        park();
                    } else {
                        yield_now();
                    }
                }
                let mut wakers = wakers.lock().unwrap();
                wakers[me] = None;
                if let Some(other) = wakers[1 - me] {
                    other.wake();
                }
            })
            .unwrap();
        }
        let (seen, over) = (seen.clone(), over.clone());
        spawn(move || {
            let end = Instant::now() + Duration::from_secs(1);
            while Instant::now() < end {
                let ran = Arc::new(AtomicBool::new(false));
                let (there, me) = (ran.clone(), Waker::current().unwrap());
                spawn(move || {
                    there.store(true, Ordering::Release);
                    me.wake();
                })
                .unwrap();
                while !ran.load(Ordering::Acquire) {
                    park();
                }
                seen.fetch_add(1, Ordering::Relaxed);
                hex_runtime::reactor::sleep(Duration::from_millis(1));
            }
            over.store(true, Ordering::Relaxed);
        })
        .unwrap();
    })
    .unwrap();
    let started = started.load(Ordering::Relaxed);
    assert!(started >= 3, "{started} new tasks in a second");
}

#[test]
fn a_task_of_calls_lets_the_others_run() {
    // Attack round 23 (D479): the time of a turn was forgotten at each file
    // call, so a task that makes one now and then never had a long turn.
    let slept = Arc::new(AtomicUsize::new(0));
    let count = slept.clone();
    run(1, move || {
        let over = Arc::new(AtomicBool::new(false));
        sleeper(&over, &count);
        spawn(move || {
            for _ in 0..500 {
                hex_runtime::blocking::blocking(|| busy(Duration::from_micros(500))).unwrap();
                busy(Duration::from_millis(1));
            }
            over.store(true, Ordering::Relaxed);
        })
        .unwrap();
    })
    .unwrap();
    let slept = slept.load(Ordering::Relaxed);
    assert!(slept >= 10, "{slept} times in 750 ms");
}

/// The budget of the running task, as compiled code reads it.
fn budget() -> i64 {
    let marker = 0u8;
    let header = header_of(&marker as *const u8 as usize);
    // SAFETY: the header of this task's own region.
    unsafe { (*header).budget.load(Ordering::Relaxed) }
}

/// Spends the budget of the running task, as rounds of a loop do.
fn spend() {
    let marker = 0u8;
    let header = header_of(&marker as *const u8 as usize);
    // SAFETY: as in `budget`.
    unsafe { (*header).budget.store(-BUDGET, Ordering::Relaxed) };
}

#[test]
fn a_turn_ends_though_its_rounds_became_slow() {
    // Attack round 24 (D480): the clock was read only between two pieces of
    // the budget, of up to 4,000 rounds, which may be calls that take long.
    // The first task that is started has the monitor look.
    let took = Arc::new(Mutex::new(Vec::new()));
    let turns = took.clone();
    run(1, move || {
        spawn(|| {}).unwrap();
        for _ in 0..20 {
            let from = Instant::now();
            while budget() >= 0 && from.elapsed() < Duration::from_secs(5) {
                busy(Duration::from_millis(1));
            }
            turns.lock().unwrap().push(from.elapsed());
            hex_preempt();
        }
    })
    .unwrap();
    let mut took = took.lock().unwrap().clone();
    took.sort();
    // The machine may be busy, so not the longest: it was 4 seconds.
    assert!(took[10] < Duration::from_millis(500), "{took:?}");
}

#[test]
fn a_woken_task_does_not_wait_for_all_that_compute() {
    // Attack round 24 (D480): each of the new tasks had a turn, and then
    // each of them again behind the shared queue, before a task woken
    // meanwhile ran: with one worker, 200 tasks of 10 ms made it wait for
    // seconds.
    let longest = Arc::new(AtomicU64::new(0));
    let seen = longest.clone();
    run(1, move || {
        let left = Arc::new(AtomicUsize::new(200));
        let (going, seen) = (left.clone(), seen.clone());
        spawn(move || {
            while going.load(Ordering::Relaxed) > 0 {
                let from = Instant::now();
                hex_runtime::reactor::sleep(Duration::from_millis(1));
                let took = from.elapsed().as_millis() as u64;
                seen.fetch_max(took, Ordering::Relaxed);
            }
        })
        .unwrap();
        for _ in 0..200 {
            let left = left.clone();
            spawn(move || {
                for _ in 0..12 {
                    busy(Duration::from_millis(1));
                    if budget() < 0 {
                        hex_preempt();
                    }
                }
                left.fetch_sub(1, Ordering::Relaxed);
            })
            .unwrap();
        }
    })
    .unwrap();
    let longest = longest.load(Ordering::Relaxed);
    assert!(longest < 800, "slept for {longest} ms");
}

/// So many tasks that compute until `over`, and let others run as their
/// turns end.
fn computing(count: usize, over: &Arc<AtomicBool>) {
    for _ in 0..count {
        let over = over.clone();
        spawn(move || {
            while !over.load(Ordering::Relaxed) {
                busy(Duration::from_micros(200));
                if budget() < 0 {
                    hex_preempt();
                }
            }
        })
        .unwrap();
    }
}

/// When each of some tasks ran, in milliseconds from the start.
#[derive(Clone)]
struct Ran(Instant, Arc<Mutex<Vec<u64>>>);

impl Ran {
    fn new() -> Ran {
        Ran(Instant::now(), Arc::default())
    }

    fn now(&self) {
        let at = self.0.elapsed().as_millis() as u64;
        self.1.lock().unwrap().push(at);
    }

    fn all(&self) -> Vec<u64> {
        self.1.lock().unwrap().clone()
    }
}

#[test]
fn tasks_beside_a_long_call_run_while_others_compute() {
    // Attack round 25 (D481): a spare ran in place of the worker in the
    // call, but what was in that worker's own queue stayed there: the others
    // look into it only when they find nothing else.
    for workers in [1, 4] {
        let ran = Ran::new();
        let seen = ran.clone();
        run(workers, move || {
            let over = Arc::new(AtomicBool::new(false));
            computing(5, &over);
            hex_runtime::reactor::sleep(Duration::from_millis(50));
            for _ in 0..3 {
                let seen = seen.clone();
                spawn(move || seen.now()).unwrap();
            }
            hex_runtime::blocking::blocking(|| std::thread::sleep(Duration::from_secs(3))).unwrap();
            over.store(true, Ordering::Relaxed);
        })
        .unwrap();
        let ran = ran.all();
        assert_eq!(ran.len(), 3);
        assert!(ran.iter().all(|at| *at < 1500), "after {ran:?} ms");
    }
}

#[test]
fn what_a_worker_gives_away_does_not_go_before_what_is_woken() {
    // The first mend of D481 put the new tasks of a worker in a long step
    // among those that were woken (D482): on a slow machine, where each of
    // these steps is a long one, a woken task waited for all of them.
    let longest = Arc::new(AtomicU64::new(0));
    let seen = longest.clone();
    run(1, move || {
        let left = Arc::new(AtomicUsize::new(60));
        let (going, seen) = (left.clone(), seen.clone());
        spawn(move || {
            while going.load(Ordering::Relaxed) > 0 {
                let from = Instant::now();
                hex_runtime::reactor::sleep(Duration::from_millis(1));
                let took = from.elapsed().as_millis() as u64;
                seen.fetch_max(took, Ordering::Relaxed);
            }
        })
        .unwrap();
        for _ in 0..60 {
            let left = left.clone();
            spawn(move || {
                busy(Duration::from_millis(30));
                left.fetch_sub(1, Ordering::Relaxed);
            })
            .unwrap();
        }
    })
    .unwrap();
    let longest = longest.load(Ordering::Relaxed);
    assert!(longest < 800, "slept for {longest} ms");
}

#[test]
fn woken_tasks_with_long_steps_each_have_their_turn() {
    // Attack round 27 (D483): a worker took several of the woken tasks at
    // once, and while the first was in a long step all the others were put
    // behind those that had been woken since, again and again: of 50 tasks
    // some ran once in a minute, and others 64 times.
    let counts: Vec<_> = (0..50).map(|_| Arc::new(AtomicUsize::new(0))).collect();
    let all = counts.clone();
    run(2, move || {
        let end = Instant::now() + Duration::from_secs(4);
        for count in &all {
            let count = count.clone();
            spawn(move || {
                while Instant::now() < end {
                    hex_runtime::reactor::sleep(Duration::from_millis(1));
                    busy(Duration::from_millis(30));
                    count.fetch_add(1, Ordering::Relaxed);
                }
            })
            .unwrap();
        }
    })
    .unwrap();
    // About 6 times each, on a machine that has time for it.
    let counts: Vec<_> = (counts.iter().map(|n| n.load(Ordering::Relaxed))).collect();
    let (fewest, most) = (counts.iter().min().unwrap(), counts.iter().max().unwrap());
    assert!(2 * fewest >= *most, "{counts:?}");
}

#[test]
fn a_short_computation_does_not_wait_again_and_again_for_long_steps() {
    // Attack round 28 (D484): a turn was over after some microseconds of
    // computing, and the next came when each of the other tasks had had one:
    // a loop of 4 ms beside ten that hash passwords took 20 s, and beside
    // more of them a server never answered.
    for new in [false, true] {
        let took = Arc::new(AtomicU64::new(0));
        let out = took.clone();
        run(1, move || {
            let over = Arc::new(AtomicBool::new(false));
            for _ in 0..10 {
                let over = over.clone();
                spawn(move || {
                    while !over.load(Ordering::Relaxed) {
                        hex_runtime::reactor::sleep(Duration::from_millis(1));
                        busy(Duration::from_millis(30));
                    }
                })
                .unwrap();
            }
            hex_runtime::reactor::sleep(Duration::from_millis(400));
            let compute = move || {
                if !new {
                    hex_runtime::reactor::sleep(Duration::from_millis(1));
                }
                let start = Instant::now();
                for _ in 0..100 {
                    spend();
                    hex_preempt();
                    busy(Duration::from_micros(40));
                    if start.elapsed() > Duration::from_secs(5) {
                        break;
                    }
                }
                out.store(start.elapsed().as_millis() as u64, Ordering::Relaxed);
                over.store(true, Ordering::Relaxed);
            };
            spawn(compute).unwrap();
        })
        .unwrap();
        // One or two rounds of the others, of 300 ms each.
        let took = took.load(Ordering::Relaxed);
        assert!(took < 2000, "a new task: {new}; it took {took} ms");
    }
}

#[test]
fn a_task_woken_after_a_pause_goes_to_a_free_worker() {
    // Attack round 28 (D484): the monitor, which gives the task in the slot
    // of a worker to another when the worker is busy for long, rests while
    // nothing runs, and did not hear of this one for up to a second.
    let waited = Arc::new(AtomicU64::new(u64::MAX));
    let out = waited.clone();
    run(4, move || {
        let (waker, since) = (Arc::new(Mutex::new(None)), Arc::new(Mutex::new(None)));
        let (mine, woken) = (waker.clone(), since.clone());
        spawn(move || {
            *mine.lock().unwrap() = Waker::current();
            while woken.lock().unwrap().is_none() {
                park();
            }
            let since: Instant = woken.lock().unwrap().unwrap();
            out.store(since.elapsed().as_millis() as u64, Ordering::Relaxed);
        })
        .unwrap();
        // Longer than it takes the monitor to rest.
        hex_runtime::reactor::sleep(Duration::from_millis(1500));
        *since.lock().unwrap() = Some(Instant::now());
        waker.lock().unwrap().take().unwrap().wake();
        busy(Duration::from_millis(900));
    })
    .unwrap();
    let waited = waited.load(Ordering::Relaxed);
    assert!(waited < 500, "it waited {waited} ms");
}

#[test]
fn a_woken_task_whose_turn_ends_goes_on_before_new_ones() {
    // Attack round 27 (D483): a task that another had woken stood among the
    // new tasks of its worker, and when its budget was spent it went on behind
    // all of them, thousands when the worker had given them away.
    let (rounds, longest) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicU64::new(0)));
    let (count, seen) = (rounds.clone(), longest.clone());
    run(1, move || {
        let over = Arc::new(AtomicBool::new(false));
        let ended = Arc::new(AtomicBool::new(false));
        let woken: Arc<Mutex<Vec<(Waker, Instant)>>> = Arc::default();
        let receivers: Arc<Mutex<Vec<Waker>>> = Arc::default();
        for i in 0..8 {
            let (ended, count, seen) = (ended.clone(), count.clone(), seen.clone());
            let (woken, receivers) = (woken.clone(), receivers.clone());
            spawn(move || {
                receivers.lock().unwrap().push(Waker::current().unwrap());
                while !ended.load(Ordering::Relaxed) {
                    park();
                    let Some((_, since)) = woken.lock().unwrap().get(i).copied() else {
                        continue;
                    };
                    spend();
                    hex_preempt();
                    seen.fetch_max(since.elapsed().as_millis() as u64, Ordering::Relaxed);
                    count.fetch_add(1, Ordering::Relaxed);
                }
                // Not before the task below is done with the waker.
                drop(receivers.lock().unwrap());
            })
            .unwrap();
        }
        let ends = over.clone();
        spawn(move || {
            while !ends.load(Ordering::Relaxed) {
                hex_runtime::reactor::sleep(Duration::from_millis(5));
                let now = Instant::now();
                let all: Vec<_> = (receivers.lock().unwrap().iter().map(|w| (*w, now))).collect();
                *woken.lock().unwrap() = all.clone();
                for (waker, _) in all {
                    waker.wake();
                }
            }
            let all = receivers.lock().unwrap();
            ended.store(true, Ordering::Relaxed);
            for waker in all.iter() {
                waker.wake();
            }
        })
        .unwrap();
        let left = Arc::new(AtomicUsize::new(100));
        for _ in 0..100 {
            let (left, over) = (left.clone(), over.clone());
            spawn(move || {
                busy(Duration::from_millis(30));
                if left.fetch_sub(1, Ordering::Relaxed) == 1 {
                    over.store(true, Ordering::Relaxed);
                }
            })
            .unwrap();
        }
    })
    .unwrap();
    assert!(rounds.load(Ordering::Relaxed) > 0);
    let longest = longest.load(Ordering::Relaxed);
    assert!(longest < 1000, "after {longest} ms");
}

#[test]
fn tasks_beside_a_long_step_run_while_others_compute() {
    // The same with a step that lets no other run, such as the sort of a
    // long array: also the task that was woken last.
    let ran = Ran::new();
    let seen = ran.clone();
    run(2, move || {
        let over = Arc::new(AtomicBool::new(false));
        computing(3, &over);
        let me = Waker::current().unwrap();
        let (woken, there) = (seen.clone(), Arc::new(Mutex::new(None::<Waker>)));
        let waits = there.clone();
        spawn(move || {
            *waits.lock().unwrap() = Waker::current();
            me.wake();
            park();
            woken.now();
        })
        .unwrap();
        while there.lock().unwrap().is_none() {
            park();
        }
        for _ in 0..3 {
            let seen = seen.clone();
            spawn(move || seen.now()).unwrap();
        }
        there.lock().unwrap().unwrap().wake();
        busy(Duration::from_secs(3));
        over.store(true, Ordering::Relaxed);
    })
    .unwrap();
    let ran = ran.all();
    assert_eq!(ran.len(), 4);
    assert!(ran.iter().all(|at| *at < 1500), "after {ran:?} ms");
}

#[test]
fn all_that_waited_for_a_call_go_on_when_one_ends() {
    // Attack round 25 (D481): the worker whose call ended woke them, into
    // its own queue, and moved only the last of them to that of all before
    // it became a spare.
    for workers in [1, 4] {
        let ran = Ran::new();
        let seen = ran.clone();
        run(workers, move || {
            let over = Arc::new(AtomicBool::new(false));
            let calls = Arc::new(AtomicUsize::new(16));
            for i in 0..16 {
                let (calls, over) = (calls.clone(), over.clone());
                spawn(move || {
                    let lasts = Duration::from_millis(if i == 0 { 1000 } else { 4000 });
                    hex_runtime::blocking::blocking(move || std::thread::sleep(lasts)).unwrap();
                    if calls.fetch_sub(1, Ordering::Relaxed) == 1 {
                        over.store(true, Ordering::Relaxed);
                    }
                })
                .unwrap();
            }
            hex_runtime::reactor::sleep(Duration::from_millis(300));
            computing(6, &over);
            hex_runtime::reactor::sleep(Duration::from_millis(300));
            for _ in 0..6 {
                let seen = seen.clone();
                spawn(move || {
                    hex_runtime::blocking::blocking(move || seen.now()).unwrap();
                })
                .unwrap();
            }
        })
        .unwrap();
        let ran = ran.all();
        assert_eq!(ran.len(), 6);
        assert!(ran.iter().all(|at| *at < 2500), "after {ran:?} ms");
    }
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
