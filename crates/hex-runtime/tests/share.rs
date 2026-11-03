//! Reference counts across threads (D41, T65): a shared object's count
//! changes atomically, so tasks on several threads can add and remove
//! references, and the last one frees it wherever it is released.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use hex_runtime::array::{hex_array_is_unique, len, object_at, of_objects};
use hex_runtime::object::{hex_dec, hex_inc, hex_share, is_shared, live_objects, Header};
use hex_runtime::sched::{run, spawn};
use hex_runtime::string::{bytes, hex_string_new};
use hex_runtime::task::yield_now;

/// An object handed to another task; its count is shared.
#[derive(Clone, Copy)]
struct Handle(*mut Header);

// SAFETY: the objects in these tests are shared with `hex_share` before
// any other thread gets them.
unsafe impl Send for Handle {}

impl Handle {
    /// The object; a method, so a closure captures the whole `Handle`.
    fn get(self) -> *mut Header {
        self.0
    }
}

/// The tests count live objects, which every test changes.
static LOCK: Mutex<()> = Mutex::new(());

fn text(s: &str) -> *mut Header {
    // SAFETY: `s` is valid UTF-8 of that length.
    unsafe { hex_string_new(s.as_ptr(), s.len() as u64) }
}

/// `[["a", "b", ...], ["x"]]`: arrays of strings in an array.
fn graph() -> *mut Header {
    let words: Vec<*mut Header> = (0..50).map(|i| text(&format!("word{i}"))).collect();
    let inner = of_objects(&words);
    let other = of_objects(&[text("x")]);
    of_objects(&[inner, other])
}

#[test]
fn sharing_marks_the_whole_graph() {
    let _lock = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let live = live_objects();
    let root = graph();
    // SAFETY: objects made above, not reachable from another thread.
    unsafe {
        assert!(hex_array_is_unique(root));
        hex_share(root);
        assert!(is_shared(root));
        let inner = object_at(root, 0);
        assert!(is_shared(inner));
        assert!(is_shared(object_at(inner, 49)));
        assert!(is_shared(object_at(object_at(root, 1), 0)));
        // Copy-on-write copies a shared array instead of changing it.
        assert!(!hex_array_is_unique(root));
        hex_dec(root);
    }
    assert_eq!(live_objects(), live);
}

#[test]
fn many_tasks_count_one_shared_object() {
    let _lock = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let live = live_objects();
    let root = graph();
    // SAFETY: not reachable from another thread yet.
    unsafe { hex_share(root) };
    let handle = Handle(root);
    let reads = Arc::new(AtomicUsize::new(0));
    let r = reads.clone();
    run(4, move || {
        for _ in 0..16 {
            let r = r.clone();
            spawn(move || {
                let root = handle.get();
                for round in 0..5000 {
                    // SAFETY: the test holds a reference until `run`
                    // returns, and every task returns what it adds.
                    unsafe {
                        hex_inc(root);
                        let inner = object_at(root, 0);
                        hex_inc(inner);
                        let word = object_at(inner, (round % 50) as u64);
                        hex_inc(word);
                        if bytes(word).starts_with(b"word") {
                            r.fetch_add(1, Ordering::Relaxed);
                        }
                        hex_dec(word);
                        hex_dec(inner);
                        hex_dec(root);
                    }
                    if round % 500 == 0 {
                        yield_now();
                    }
                }
            })
            .unwrap();
        }
    })
    .unwrap();
    assert_eq!(reads.load(Ordering::Relaxed), 16 * 5000);
    // SAFETY: the test's own reference.
    unsafe { hex_dec(root) };
    assert_eq!(live_objects(), live);
}

#[test]
fn the_last_reference_frees_on_any_thread() {
    let _lock = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let live = live_objects();
    for _ in 0..20 {
        let root = graph();
        // SAFETY: not reachable from another thread yet; one reference per
        // task below, and the test's own is handed over too.
        unsafe {
            hex_share(root);
            for _ in 0..7 {
                hex_inc(root);
            }
        }
        let handle = Handle(root);
        run(4, move || {
            for _ in 0..8 {
                spawn(move || {
                    yield_now();
                    let root = handle.get();
                    // SAFETY: this task's reference; the elements are kept
                    // alive by it.
                    unsafe {
                        assert_eq!(len(root), 2);
                        hex_dec(root);
                    }
                })
                .unwrap();
            }
        })
        .unwrap();
    }
    assert_eq!(live_objects(), live);
}
