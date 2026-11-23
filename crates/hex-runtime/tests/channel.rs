//! Channels across threads (T71): every value reaches one receiver, in
//! the order its sender sent it, and the receivers end once the sender is
//! released. `trySend` (T193) never waits, and what it refuses is
//! released.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use hex_runtime::channel::{
    hex_channel_open, hex_channel_receiver, hex_channel_send_word, hex_channel_status,
    hex_channel_take_object, hex_channel_take_word, hex_channel_try_send_object,
    hex_channel_try_send_word,
};
use hex_runtime::object::{hex_alloc, hex_dec, hex_inc, live_objects, Header, HEADER_SIZE};
use hex_runtime::sched::{run, spawn};

/// The tests count live objects, which every test changes.
static LOCK: Mutex<()> = Mutex::new(());

/// One test at a time, with live objects counted: they are counted only
/// when asked, before the first is made.
fn lock() -> std::sync::MutexGuard<'static, ()> {
    hex_runtime::object::count_live_objects();
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

#[derive(Clone, Copy)]
struct Handle(*mut Header);

// SAFETY: the ends of a channel are shared as they are made.
unsafe impl Send for Handle {}

impl Handle {
    fn get(self) -> *mut Header {
        self.0
    }
}

#[test]
fn every_value_reaches_one_receiver_in_order() {
    const SENDERS: i64 = 4;
    const EACH: i64 = 20_000;
    let _lock = lock();
    let live = live_objects();
    let done = Arc::new(AtomicBool::new(false));
    let finished = done.clone();
    std::thread::spawn(move || {
        for _ in 0..600 {
            std::thread::sleep(std::time::Duration::from_millis(100));
            if finished.load(Ordering::Acquire) {
                return;
            }
        }
        eprintln!("the tasks stopped: a wake was lost");
        std::process::exit(1);
    });
    let received: Arc<Mutex<Vec<Vec<i64>>>> = Arc::new(Mutex::new(Vec::new()));
    let out = received.clone();
    run(4, move || {
        let tx = Handle(hex_channel_open(3, false));
        // SAFETY: a live sender.
        let rx = Handle(unsafe { hex_channel_receiver(tx.get()) });
        for k in 0..SENDERS {
            // SAFETY: each sending task holds a reference of its own.
            unsafe { hex_inc(tx.get()) };
            spawn(move || {
                for i in 0..EACH {
                    // SAFETY: the task's reference keeps the sender live.
                    let cancelled = unsafe { hex_channel_send_word(tx.get(), k * EACH + i) };
                    assert!(!cancelled);
                }
                // SAFETY: the task's own reference.
                unsafe { hex_dec(tx.get()) };
            })
            .unwrap();
        }
        // SAFETY: the reference `open` gave; the senders keep theirs.
        unsafe { hex_dec(tx.get()) };
        for _ in 0..3 {
            // SAFETY: as for the senders.
            unsafe { hex_inc(rx.get()) };
            let out = out.clone();
            spawn(move || {
                let mut got = Vec::new();
                loop {
                    // SAFETY: the task's reference keeps the receiver live;
                    // the status is read right after, on the same thread.
                    let (value, status) = unsafe {
                        let value = hex_channel_take_word(rx.get());
                        (value, hex_channel_status())
                    };
                    if status != 0 {
                        assert_eq!(status, 1, "the channel ended");
                        break;
                    }
                    got.push(value);
                }
                out.lock().unwrap().push(got);
                // SAFETY: the task's own reference.
                unsafe { hex_dec(rx.get()) };
            })
            .unwrap();
        }
        // SAFETY: the reference `hex_channel_receiver` gave.
        unsafe { hex_dec(rx.get()) };
    })
    .unwrap();
    done.store(true, Ordering::Release);
    let received = received.lock().unwrap();
    let mut all: Vec<i64> = received.iter().flatten().copied().collect();
    // Each receiver gets each sender's values in the order sent.
    for got in received.iter() {
        for k in 0..SENDERS {
            let mine: Vec<i64> = got.iter().copied().filter(|v| v / EACH == k).collect();
            assert!(mine.windows(2).all(|w| w[0] < w[1]), "out of order");
        }
    }
    all.sort_unstable();
    assert_eq!(all, (0..SENDERS * EACH).collect::<Vec<_>>());
    assert_eq!(live_objects(), live);
}

#[test]
fn receivers_waiting_when_the_sender_goes_end() {
    // The receivers wait on an empty channel; releasing the sender must
    // wake them, or `run` never ends (a watchdog fails the test then).
    let _lock = lock();
    let done = Arc::new(AtomicBool::new(false));
    let finished = done.clone();
    std::thread::spawn(move || {
        for _ in 0..100 {
            std::thread::sleep(std::time::Duration::from_millis(100));
            if finished.load(Ordering::Acquire) {
                return;
            }
        }
        eprintln!("the receivers were never woken");
        std::process::exit(1);
    });
    let ended = Arc::new(Mutex::new(0));
    let count = ended.clone();
    run(4, move || {
        let tx = Handle(hex_channel_open(1, false));
        // SAFETY: a live sender.
        let rx = Handle(unsafe { hex_channel_receiver(tx.get()) });
        for _ in 0..3 {
            // SAFETY: each task holds a reference of its own.
            unsafe { hex_inc(rx.get()) };
            let count = count.clone();
            spawn(move || {
                // SAFETY: the task's reference keeps the receiver live.
                let status = unsafe {
                    hex_channel_take_word(rx.get());
                    hex_channel_status()
                };
                assert_eq!(status, 1);
                *count.lock().unwrap() += 1;
                // SAFETY: the task's own reference.
                unsafe { hex_dec(rx.get()) };
            })
            .unwrap();
        }
        // SAFETY: the reference `hex_channel_receiver` gave.
        unsafe { hex_dec(rx.get()) };
        // Long enough for the receivers to park.
        hex_runtime::reactor::sleep(std::time::Duration::from_millis(50));
        // SAFETY: the only reference to the sender.
        unsafe { hex_dec(tx.get()) };
    })
    .unwrap();
    done.store(true, Ordering::Release);
    assert_eq!(*ended.lock().unwrap(), 3);
}

/// Fails the test, from another thread, when `done` is not set within
/// `seconds`: a lost wake would otherwise hang it.
fn watchdog(seconds: u64, what: &'static str) -> Arc<AtomicBool> {
    let done = Arc::new(AtomicBool::new(false));
    let finished = done.clone();
    std::thread::spawn(move || {
        for _ in 0..seconds * 10 {
            std::thread::sleep(std::time::Duration::from_millis(100));
            if finished.load(Ordering::Acquire) {
                return;
            }
        }
        eprintln!("{what}");
        std::process::exit(1);
    });
    done
}

#[test]
fn try_send_wakes_a_waiting_receiver() {
    // T193 (D99): the receiver parks on an empty channel; `trySend` puts
    // the value in and wakes it, without waiting itself.
    let _lock = lock();
    let live = live_objects();
    let done = watchdog(10, "the receiver was never woken");
    let got = Arc::new(Mutex::new(Vec::new()));
    let out = got.clone();
    run(2, move || {
        let tx = Handle(hex_channel_open(1, false));
        // SAFETY: a live sender.
        let rx = Handle(unsafe { hex_channel_receiver(tx.get()) });
        spawn(move || {
            for _ in 0..2 {
                // SAFETY: the receiver is live until the task releases
                // it; the status is read right after, on the same thread.
                let taken = unsafe {
                    let value = hex_channel_take_word(rx.get());
                    (value, hex_channel_status())
                };
                out.lock().unwrap().push(taken);
            }
            // SAFETY: the reference `hex_channel_receiver` gave.
            unsafe { hex_dec(rx.get()) };
        })
        .unwrap();
        // Long enough for the receiver to park.
        hex_runtime::reactor::sleep(std::time::Duration::from_millis(50));
        // SAFETY: the sender is live.
        assert_eq!(unsafe { hex_channel_try_send_word(tx.get(), 7) }, 0);
        hex_runtime::reactor::sleep(std::time::Duration::from_millis(50));
        // SAFETY: the only reference to the sender.
        unsafe { hex_dec(tx.get()) };
    })
    .unwrap();
    done.store(true, Ordering::Release);
    assert_eq!(*got.lock().unwrap(), vec![(7, 0), (0, 1)]);
    assert_eq!(live_objects(), live);
}

#[test]
fn try_send_from_many_tasks_as_the_receivers_go() {
    // T193 (D99): many tasks `trySend` objects while two receivers take
    // them and then let go. No `trySend` waits: one that finds the
    // channel full yields and tries again; each value that went in
    // reaches one receiver or is released with the channel; once a
    // sender is told the channel is closed it stays closed; and every
    // object is released, refused or not.
    const SENDERS: i64 = 8;
    const EACH: i64 = 20_000;
    const TAKE: usize = 30_000;
    let _lock = lock();
    let live = live_objects();
    let done = watchdog(60, "the tasks stopped: a wake was lost");
    let received: Arc<Mutex<Vec<i64>>> = Arc::new(Mutex::new(Vec::new()));
    let counts: Arc<Mutex<[i64; 3]>> = Arc::new(Mutex::new([0; 3]));
    let (out, tally) = (received.clone(), counts.clone());
    run(4, move || {
        let tx = Handle(hex_channel_open(8, true));
        // SAFETY: a live sender.
        let rx = Handle(unsafe { hex_channel_receiver(tx.get()) });
        for k in 0..SENDERS {
            // SAFETY: each sending task holds a reference of its own.
            unsafe { hex_inc(tx.get()) };
            let tally = tally.clone();
            spawn(move || {
                let mut mine = [0; 3];
                for i in 0..EACH {
                    loop {
                        // SAFETY: a new object, handed over with its value.
                        let outcome = unsafe {
                            let value = hex_alloc(HEADER_SIZE as u64 + 8, None);
                            let word = value.cast::<u8>().add(HEADER_SIZE).cast::<i64>();
                            word.write(k * EACH + i);
                            hex_channel_try_send_object(tx.get(), value)
                        };
                        assert!((0..3).contains(&outcome));
                        if mine[2] > 0 {
                            assert_eq!(outcome, 2, "closed, then open again");
                        }
                        mine[outcome as usize] += 1;
                        if outcome != 1 {
                            break;
                        }
                        // Full: let the receivers run, and try again.
                        hex_runtime::task::yield_now();
                    }
                }
                let mut tally = tally.lock().unwrap();
                for (all, n) in tally.iter_mut().zip(mine) {
                    *all += n;
                }
                drop(tally);
                // SAFETY: the task's own reference.
                unsafe { hex_dec(tx.get()) };
            })
            .unwrap();
        }
        // SAFETY: the reference `open` gave; the senders keep theirs.
        unsafe { hex_dec(tx.get()) };
        for _ in 0..2 {
            // SAFETY: as for the senders.
            unsafe { hex_inc(rx.get()) };
            let out = out.clone();
            spawn(move || {
                let mut got = Vec::new();
                while got.len() < TAKE / 2 {
                    // SAFETY: the task's reference keeps the receiver
                    // live; the status is read right after.
                    let (value, status) = unsafe {
                        let value = hex_channel_take_object(rx.get());
                        (value, hex_channel_status())
                    };
                    if status != 0 {
                        assert_eq!(status, 1, "the channel ended");
                        break;
                    }
                    // SAFETY: a value taken, with its reference.
                    unsafe {
                        got.push(value.cast::<u8>().add(HEADER_SIZE).cast::<i64>().read());
                        hex_dec(value);
                    }
                }
                out.lock().unwrap().extend(got);
                // SAFETY: the task's own reference.
                unsafe { hex_dec(rx.get()) };
            })
            .unwrap();
        }
        // SAFETY: the reference `hex_channel_receiver` gave.
        unsafe { hex_dec(rx.get()) };
    })
    .unwrap();
    done.store(true, Ordering::Release);
    let [sent, full, closed] = *counts.lock().unwrap();
    assert_eq!(sent + closed, SENDERS * EACH);
    // The receivers stop long before the senders do.
    assert!(
        closed > 0 && full > 0,
        "sent {sent}, full {full}, closed {closed}"
    );
    let mut received = received.lock().unwrap().clone();
    let taken = received.len() as i64;
    received.sort_unstable();
    received.dedup();
    assert_eq!(received.len() as i64, taken, "a value was received twice");
    // What went in was received, or left in the channel: at most its room.
    assert!(
        taken <= sent && sent - taken <= 8,
        "sent {sent}, taken {taken}"
    );
    assert_eq!(live_objects(), live);
}
