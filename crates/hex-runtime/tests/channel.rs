//! Channels across threads (T71): every value reaches one receiver, in
//! the order its sender sent it, and the receivers end once the sender is
//! released.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use hex_runtime::channel::{
    hex_channel_open, hex_channel_receiver, hex_channel_send_word, hex_channel_status,
    hex_channel_take_word,
};
use hex_runtime::object::{hex_dec, hex_inc, live_objects, Header};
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
