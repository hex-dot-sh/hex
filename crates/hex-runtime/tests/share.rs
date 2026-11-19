//! Reference counts across threads (D41, T65): a shared object's count
//! changes atomically, so tasks on several threads can add and remove
//! references, and the last one frees it wherever it is released.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use hex_runtime::array::{hex_array_is_unique, len, object_at, of_objects};
use hex_runtime::object::{
    hex_alloc, hex_dec, hex_inc, hex_is_unique, hex_share, is_shared, live_objects, payload,
    Header, HEADER_SIZE, RELEASE, SHARE,
};
use hex_runtime::sched::{run, spawn};
use hex_runtime::string::bytes;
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

/// One test at a time, with live objects counted: they are counted only
/// when asked, before the first is made.
fn lock() -> std::sync::MutexGuard<'static, ()> {
    hex_runtime::object::count_live_objects();
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

fn text(s: &str) -> *mut Header {
    // SAFETY: `s` is valid UTF-8 of that length.
    // An object, however short the text (D131).
    hex_runtime::string::string_object(s.as_bytes())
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
    let _lock = lock();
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
        // Copy-on-write copies a shared array while another reference
        // remains; with none left it is unique, and unshared (T85).
        hex_inc(root);
        assert!(!hex_array_is_unique(root));
        hex_dec(root);
        assert!(hex_array_is_unique(root));
        assert!(!is_shared(root));
        assert!(is_shared(inner));
        hex_dec(root);
    }
    assert_eq!(live_objects(), live);
}

#[test]
fn many_tasks_count_one_shared_object() {
    let _lock = lock();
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
                        if bytes(&word).starts_with(b"word") {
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
    let _lock = lock();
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

/// A box: an object with one field, an object.
fn boxed(value: *mut Header) -> *mut Header {
    unsafe extern "C" fn drop_box(object: *mut Header, mode: u64) {
        // SAFETY: a box made by `boxed`, whose field is an object.
        unsafe {
            let field = *(payload(object) as *mut *mut Header);
            match mode {
                RELEASE => hex_dec(field),
                SHARE => hex_share(field),
                _ => {}
            }
        }
    }
    // SAFETY: room for the field, which the drop function knows.
    unsafe {
        let object = hex_alloc(HEADER_SIZE as u64 + 8, Some(drop_box));
        *(payload(object) as *mut *mut Header) = value;
        object
    }
}

/// The field of a box.
fn field(object: *mut Header) -> *mut Header {
    // SAFETY: a box made by `boxed`.
    unsafe { *(payload(object) as *mut *mut Header) }
}

#[test]
fn an_object_handed_on_changes_in_place_once_alone() {
    // T85: boxes go through a chain of tasks, as on channels: each shares
    // the box and hands it on, then reads it and releases its own
    // reference, while the next waits until the box is unique, changes its
    // field in place to a new string that is not shared, and hands it on
    // in turn. The reader never sees the change, nor a freed string, and
    // the next sharing shares the new string too.
    let _lock = lock();
    let live = live_objects();
    const HOPS: usize = 8;
    const BOXES: usize = 2000;
    let queues: Arc<Vec<Mutex<VecDeque<Handle>>>> =
        Arc::new((0..=HOPS).map(|_| Mutex::new(VecDeque::new())).collect());
    let changed = Arc::new(AtomicUsize::new(0));
    let (q, c) = (queues.clone(), changed.clone());
    run(4, move || {
        let first = q.clone();
        spawn(move || {
            for i in 0..BOXES {
                let object = boxed(text(&format!("b{i}")));
                first[0].lock().unwrap().push_back(Handle(object));
                if i % 50 == 0 {
                    yield_now();
                }
            }
        })
        .unwrap();
        for hop in 0..HOPS {
            let (q, c) = (q.clone(), c.clone());
            spawn(move || {
                for _ in 0..BOXES {
                    let object = loop {
                        if let Some(handle) = q[hop].lock().unwrap().pop_front() {
                            break handle.get();
                        }
                        yield_now();
                    };
                    // SAFETY: this task holds the only reference it was
                    // handed; the one before may still hold another.
                    unsafe {
                        while !hex_is_unique(object) {
                            yield_now();
                        }
                        assert!(!is_shared(object));
                        let old = field(object);
                        let name = format!("{}.{hop}", std::str::from_utf8(bytes(&old)).unwrap());
                        let new = text(&name);
                        assert!(!is_shared(new));
                        *(payload(object) as *mut *mut Header) = new;
                        hex_dec(old);
                        c.fetch_add(1, Ordering::Relaxed);
                        // Handed on as a channel would: shared, with a
                        // reference kept to read it after.
                        hex_share(object);
                        assert!(is_shared(field(object)));
                        hex_inc(object);
                        q[hop + 1].lock().unwrap().push_back(Handle(object));
                        assert!(bytes(&field(object)).ends_with(name.as_bytes()));
                        hex_dec(object);
                    }
                }
            })
            .unwrap();
        }
    })
    .unwrap();
    assert_eq!(changed.load(Ordering::Relaxed), HOPS * BOXES);
    let last: Vec<Handle> = queues[HOPS].lock().unwrap().drain(..).collect();
    assert_eq!(last.len(), BOXES);
    for (i, handle) in last.into_iter().enumerate() {
        let object = handle.get();
        let want: String =
            format!("b{i}") + &(0..HOPS).map(|h| format!(".{h}")).collect::<String>();
        // SAFETY: every task has ended; this is the only reference.
        unsafe {
            assert_eq!(bytes(&field(object)), want.as_bytes());
            hex_dec(object);
        }
    }
    assert_eq!(live_objects(), live);
}
