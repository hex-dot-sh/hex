//! io and timers for tasks (T66): sleeping tasks let others run, sockets
//! wait in the reactor, and blocking calls hold up no other task.

use std::io::{ErrorKind, Read, Write};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use hex_runtime::blocking::{blocking, blocking_always, blocking_until, hex_blocking, with_room};
use hex_runtime::panic::hex_native_failed;
use hex_runtime::reactor::{after, register, sleep};
use hex_runtime::sched::{run, spawn};
use hex_runtime::scope::Cancel;
use mio::net::{TcpListener, TcpStream};
use mio::Interest;

#[test]
fn sleeping_tasks_wait_together() {
    let started = Instant::now();
    let slept = Arc::new(AtomicUsize::new(0));
    let s = slept.clone();
    run(2, move || {
        for _ in 0..50 {
            let s = s.clone();
            spawn(move || {
                let before = Instant::now();
                sleep(Duration::from_millis(50));
                assert!(before.elapsed() >= Duration::from_millis(50));
                s.fetch_add(1, Ordering::Relaxed);
            })
            .unwrap();
        }
    })
    .unwrap();
    assert_eq!(slept.load(Ordering::Relaxed), 50);
    // Fifty sleeps of 50 ms on two workers, at the same time.
    assert!(started.elapsed() < Duration::from_millis(1000));
}

#[test]
fn timers_fire_in_order() {
    let log = Arc::new(Mutex::new(Vec::new()));
    let l = log.clone();
    run(2, move || {
        for ms in [60u64, 20, 40] {
            let l = l.clone();
            spawn(move || {
                sleep(Duration::from_millis(ms));
                l.lock().unwrap().push(ms);
            })
            .unwrap();
        }
    })
    .unwrap();
    assert_eq!(*log.lock().unwrap(), [20, 40, 60]);
}

#[test]
fn alarms_run_their_action_unless_stopped() {
    // `Task.timeout` cancels its scope with one (T69). The one stopped was
    // due later, so that a busy machine has time to stop it, and nothing
    // holds the lock while it asserts: a poisoned one would end the reactor
    // thread, and hang the other tests.
    let fired = Arc::new(Mutex::new(Vec::new()));
    let (a, b) = (fired.clone(), fired.clone());
    let started = Instant::now();
    let stopped = after(Duration::from_millis(500), move || {
        b.lock().unwrap().push("stopped")
    });
    stopped.stop();
    let kept = after(Duration::from_millis(20), move || {
        a.lock().unwrap().push("kept")
    });
    let seen = || fired.lock().unwrap().clone();
    while seen().is_empty() && started.elapsed() < Duration::from_secs(30) {
        std::thread::sleep(Duration::from_millis(5));
    }
    std::thread::sleep(Duration::from_millis(600).saturating_sub(started.elapsed()));
    let seen = seen();
    assert_eq!(seen, ["kept"]);
    kept.stop();
}

#[test]
fn a_woken_task_runs_while_another_keeps_yielding() {
    // One worker: the spinning task always goes back to the worker's own
    // queue, and the sleeper, woken by the reactor, to the injector, which
    // the worker still looks at (T69).
    let woke = Arc::new(AtomicUsize::new(0));
    let (w, spin) = (woke.clone(), woke.clone());
    let started = Instant::now();
    run(1, move || {
        spawn(move || {
            sleep(Duration::from_millis(10));
            w.store(1, Ordering::Release);
        })
        .unwrap();
        while spin.load(Ordering::Acquire) == 0 && started.elapsed() < Duration::from_secs(5) {
            hex_runtime::task::yield_now();
        }
    })
    .unwrap();
    assert_eq!(woke.load(Ordering::Acquire), 1);
    assert!(
        started.elapsed() < Duration::from_secs(1),
        "{:?}",
        started.elapsed()
    );
}

/// Reads until `n` bytes came, waiting in the reactor on `WouldBlock`.
fn read_exact(
    stream: &mut TcpStream,
    reg: &hex_runtime::reactor::Registration,
    n: usize,
) -> Vec<u8> {
    let mut got = Vec::new();
    let mut buf = [0u8; 256];
    while got.len() < n {
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(k) => got.extend_from_slice(&buf[..k]),
            Err(e) if e.kind() == ErrorKind::WouldBlock => reg.wait_readable(),
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(e) => panic!("read: {e}"),
        }
    }
    got
}

fn write_all(stream: &mut TcpStream, reg: &hex_runtime::reactor::Registration, mut data: &[u8]) {
    while !data.is_empty() {
        match stream.write(data) {
            Ok(k) => data = &data[k..],
            Err(e) if e.kind() == ErrorKind::WouldBlock => reg.wait_writable(),
            // `connect` is still going on.
            Err(e) if e.kind() == ErrorKind::NotConnected => reg.wait_writable(),
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(e) => panic!("write: {e}"),
        }
    }
}

#[test]
fn an_echo_server_serves_many_clients() {
    let replies = Arc::new(Mutex::new(Vec::new()));
    let r = replies.clone();
    run(4, move || {
        let mut listener = TcpListener::bind("127.0.0.1:0".parse().unwrap()).unwrap();
        let address = listener.local_addr().unwrap();
        let clients = 20;
        spawn(move || {
            let listening = register(&mut listener, Interest::READABLE).unwrap();
            let mut served = 0;
            while served < clients {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        served += 1;
                        spawn(move || {
                            let reg =
                                register(&mut stream, Interest::READABLE | Interest::WRITABLE)
                                    .unwrap();
                            let message = read_exact(&mut stream, &reg, 8);
                            write_all(&mut stream, &reg, &message);
                        })
                        .unwrap();
                    }
                    Err(e) if e.kind() == ErrorKind::WouldBlock => listening.wait_readable(),
                    Err(e) => panic!("accept: {e}"),
                }
            }
        })
        .unwrap();
        for i in 0..clients {
            let r = r.clone();
            spawn(move || {
                let mut stream = TcpStream::connect(address).unwrap();
                let reg = register(&mut stream, Interest::READABLE | Interest::WRITABLE).unwrap();
                let message = format!("hello{i:03}");
                write_all(&mut stream, &reg, message.as_bytes());
                let reply = read_exact(&mut stream, &reg, 8);
                r.lock().unwrap().push(String::from_utf8(reply).unwrap());
            })
            .unwrap();
        }
    })
    .unwrap();
    let mut replies = replies.lock().unwrap().clone();
    replies.sort();
    let want: Vec<String> = (0..20).map(|i| format!("hello{i:03}")).collect();
    assert_eq!(replies, want);
}

#[test]
fn a_blocking_call_does_not_hold_up_its_worker() {
    // One worker: it makes the call itself, and a spare worker runs the
    // other task once the monitor sees the call last.
    let log = Arc::new(Mutex::new(Vec::new()));
    let l = log.clone();
    run(1, move || {
        let other = l.clone();
        spawn(move || other.lock().unwrap().push("other ran")).unwrap();
        let value = blocking(|| {
            std::thread::sleep(Duration::from_millis(100));
            42
        });
        l.lock().unwrap().push(if value == Some(42) {
            "blocking done"
        } else {
            "wrong"
        });
    })
    .unwrap();
    assert_eq!(*log.lock().unwrap(), ["other ran", "blocking done"]);
}

#[test]
fn a_task_woken_while_every_worker_is_in_a_call_still_runs() {
    // Both workers are in calls of 300 ms when a timer wakes a third
    // task. No worker is idle to take it: the monitor has a spare worker
    // run it, long before the calls return.
    let log = Arc::new(Mutex::new(Vec::new()));
    let l = log.clone();
    run(2, move || {
        let woken = l.clone();
        spawn(move || {
            sleep(Duration::from_millis(30));
            woken.lock().unwrap().push("woken");
        })
        .unwrap();
        // Lets it start its sleep.
        sleep(Duration::from_millis(5));
        let other = l.clone();
        spawn(move || {
            blocking(|| std::thread::sleep(Duration::from_millis(300))).unwrap();
            other.lock().unwrap().push("call done");
        })
        .unwrap();
        blocking(|| std::thread::sleep(Duration::from_millis(300))).unwrap();
        l.lock().unwrap().push("call done");
    })
    .unwrap();
    assert_eq!(*log.lock().unwrap(), ["woken", "call done", "call done"]);
}

#[test]
fn a_blocking_call_runs_on_its_workers_stack() {
    // Not on the task's: inside the call no task is running on the
    // thread, and its stack is the thread's own.
    run(2, move || {
        let here = 0u8;
        let task = hex_runtime::task::header_of(std::ptr::addr_of!(here) as usize) as usize;
        assert!(hex_runtime::task::stack_room() < 1 << 20);
        let (room, there) = blocking(|| {
            let here = 0u8;
            let region = hex_runtime::task::header_of(std::ptr::addr_of!(here) as usize);
            (hex_runtime::task::stack_room(), region as usize)
        })
        .unwrap();
        assert_eq!(room, usize::MAX);
        assert_ne!(there, task);
    })
    .unwrap();
}

#[test]
fn a_panic_in_a_blocking_call_reaches_the_task() {
    let caught = Arc::new(Mutex::new(false));
    let c = caught.clone();
    run(2, move || {
        let result = std::panic::catch_unwind(|| blocking(|| -> u8 { panic!("boom") }));
        *c.lock().unwrap() = result.is_err();
        // The worker still makes calls.
        assert_eq!(blocking(|| 7), Some(7));
    })
    .unwrap();
    assert!(*caught.lock().unwrap());
}

#[test]
fn many_tasks_make_short_calls_and_each_gets_its_own_answer() {
    // Short calls from many tasks on several workers, each made by the
    // task's worker on its own stack: a call that is lost, or answered
    // with another's result, fails this test or leaves it waiting.
    const TASKS: usize = 64;
    const CALLS: usize = 300;
    let sum = Arc::new(AtomicUsize::new(0));
    let done = Arc::new(AtomicUsize::new(0));
    let (s, d) = (sum.clone(), done.clone());
    run(4, move || {
        for task in 0..TASKS {
            let (s, d) = (s.clone(), d.clone());
            spawn(move || {
                for call in 0..CALLS {
                    let want = task * CALLS + call;
                    assert_eq!(blocking(move || want), Some(want));
                    s.fetch_add(want, Ordering::Relaxed);
                }
                d.fetch_add(1, Ordering::Relaxed);
            })
            .unwrap();
        }
    })
    .unwrap();
    assert_eq!(done.load(Ordering::Relaxed), TASKS);
    let calls = TASKS * CALLS;
    assert_eq!(sum.load(Ordering::Relaxed), calls * (calls - 1) / 2);
}

#[test]
fn calls_arrive_one_at_a_time() {
    // Each call comes after the monitor has gone back to long sleeps.
    run(2, move || {
        for n in 0..50 {
            sleep(Duration::from_millis(1));
            assert_eq!(blocking(move || n + 1), Some(n + 1));
        }
    })
    .unwrap();
}

#[test]
fn more_calls_than_spares_wait_their_turn() {
    // A worker in a long call gets a spare in its place, sixteen at most
    // (D130); then new calls wait. Forty calls of 30 ms on two workers
    // run at most sixteen at a time, and two more that had started as the
    // last spare went to work: three rounds, and all of them end.
    const CALLS: usize = 40;
    let running = Arc::new(AtomicUsize::new(0));
    let most = Arc::new(AtomicUsize::new(0));
    let done = Arc::new(AtomicUsize::new(0));
    let (r, m, d) = (running.clone(), most.clone(), done.clone());
    let started = Instant::now();
    run(2, move || {
        for _ in 0..CALLS {
            let (r, m, d) = (r.clone(), m.clone(), d.clone());
            spawn(move || {
                blocking(move || {
                    let now = r.fetch_add(1, Ordering::SeqCst) + 1;
                    m.fetch_max(now, Ordering::SeqCst);
                    std::thread::sleep(Duration::from_millis(30));
                    r.fetch_sub(1, Ordering::SeqCst);
                })
                .unwrap();
                d.fetch_add(1, Ordering::Relaxed);
            })
            .unwrap();
        }
    })
    .unwrap();
    assert_eq!(done.load(Ordering::Relaxed), CALLS);
    let most = most.load(Ordering::SeqCst);
    assert!(most <= 16 + 2, "{most} calls ran at once");
    assert!(most > 1, "the calls ran one after another");
    assert!(started.elapsed() >= Duration::from_millis(90));
}

#[test]
fn a_cancelled_task_does_not_wait_for_its_turn() {
    // Calls that do not end take every spare; one more that waits its turn
    // is not made when its task is cancelled. What only computes needs no
    // turn, and what must be done waits for none once it is cancelled.
    const CALLS: usize = 20;
    let end = Arc::new((Mutex::new(false), Condvar::new()));
    run(2, move || {
        for _ in 0..CALLS {
            let end = end.clone();
            spawn(move || {
                let _ = blocking(move || {
                    let mut ended = end.0.lock().unwrap();
                    while !*ended {
                        ended = end.1.wait(ended).unwrap();
                    }
                });
            })
            .unwrap();
        }
        // Until a call has to wait.
        let soon = || Some(Instant::now() + Duration::from_millis(50));
        while blocking_until(soon(), || ()).is_ok() {
            sleep(Duration::from_millis(1));
        }
        let scope = Cancel::default();
        let alarm = {
            let scope = scope.clone();
            after(Duration::from_millis(50), move || scope.cancel())
        };
        let ran = Arc::new(AtomicUsize::new(0));
        let r = ran.clone();
        let started = Instant::now();
        let made = scope.run(move || blocking(move || r.fetch_add(1, Ordering::SeqCst)));
        assert_eq!(made, None);
        assert_eq!(ran.load(Ordering::SeqCst), 0);
        // Nor when the task was cancelled before it came to the call, which it
        // may not have seen yet.
        unsafe extern "C" fn count(ran: *mut u8) {
            // SAFETY: the counter below, which lives until the call returns.
            unsafe { &*ran.cast::<AtomicUsize>() }.fetch_add(1, Ordering::SeqCst);
        }
        let counter = Arc::as_ptr(&ran).cast_mut().cast();
        // SAFETY: `count` takes the counter, which `ran` holds.
        assert!(!scope.run(|| unsafe { hex_blocking(count, counter) }));
        assert!(hex_native_failed(), "the task unwinds");
        assert_eq!(ran.load(Ordering::SeqCst), 0);
        assert_eq!(scope.run(|| blocking_always(|| 7)), 7);
        assert_eq!(with_room(|| 8), 8);
        assert!(started.elapsed() < Duration::from_secs(5));
        alarm.stop();
        *end.0.lock().unwrap() = true;
        end.1.notify_all();
        // The turn comes again.
        assert_eq!(blocking(|| 9), Some(9));
    })
    .unwrap();
}

#[test]
fn outside_a_task_these_just_block() {
    let before = Instant::now();
    sleep(Duration::from_millis(10));
    assert!(before.elapsed() >= Duration::from_millis(10));
    assert_eq!(blocking(|| 5), Some(5));
}
