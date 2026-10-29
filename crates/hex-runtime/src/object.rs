//! Heap objects: a [`Header`] with the reference count, followed by the
//! value. A value that is not referenced any more is released: its drop
//! function releases what it holds, then its memory is freed.
//!
//! Literals are objects in the program's data, with [`STATIC_RC`] as their
//! count; they are never counted or freed.

use std::alloc::{alloc, dealloc, Layout};
use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicI64, Ordering};

/// Releases what an object holds, such as the elements of an array, just
/// before the object itself is freed.
pub type DropFn = unsafe extern "C" fn(*mut Header);

/// The start of every heap object.
#[repr(C)]
#[derive(Debug)]
pub struct Header {
    /// The references to the object, or [`STATIC_RC`].
    pub rc: u64,
    /// The size of the whole object, header included, to free it.
    pub size: u64,
    /// `None` when the object holds no counted references.
    pub drop: Option<DropFn>,
}

/// The size of [`Header`]; the value starts this many bytes in.
pub const HEADER_SIZE: usize = std::mem::size_of::<Header>();

/// Objects are aligned for any value Hex stores in them.
pub const ALIGN: usize = 8;

/// The count of an object in the program's data, which is never freed.
pub const STATIC_RC: u64 = u64::MAX;

/// Objects allocated and not yet freed, for `HEX_LEAK_CHECK` (see
/// [`crate::entry`]).
static LIVE: AtomicI64 = AtomicI64::new(0);

/// How many objects are allocated and not yet freed.
pub fn live_objects() -> i64 {
    LIVE.load(Ordering::Relaxed)
}

/// A new object of `size` bytes, header included, with a count of 1. The
/// bytes after the header are zero.
///
/// # Safety
///
/// `size` must be at least [`HEADER_SIZE`], and `drop`, if given, must
/// accept this object.
#[no_mangle]
pub unsafe extern "C" fn hex_alloc(size: u64, drop: Option<DropFn>) -> *mut Header {
    let layout = layout(size);
    let object = alloc(layout) as *mut Header;
    if object.is_null() {
        crate::panic::panic_message("out of memory", None);
    }
    std::ptr::write_bytes(object as *mut u8, 0, size as usize);
    object.write(Header { rc: 1, size, drop });
    LIVE.fetch_add(1, Ordering::Relaxed);
    object
}

/// Adds a reference to `object`.
///
/// # Safety
///
/// `object` must be a live object.
#[no_mangle]
pub unsafe extern "C" fn hex_inc(object: *mut Header) {
    // A static object may be in read-only memory: never write its count.
    let header = &mut *object;
    match header.rc {
        STATIC_RC => {}
        rc => header.rc = rc + 1,
    }
}

/// Removes a reference to `object`, releasing it when it was the last.
///
/// # Safety
///
/// `object` must be a live object, and the caller must own the reference.
#[no_mangle]
pub unsafe extern "C" fn hex_dec(object: *mut Header) {
    let header = &mut *object;
    if header.rc == STATIC_RC {
        return;
    }
    header.rc -= 1;
    if header.rc != 0 {
        return;
    }
    // A drop function releases the fields, which may release theirs: a
    // long list would nest as deep as it is long. So an object released
    // while another one is being dropped waits in `PENDING`, and the
    // outermost call frees them one by one.
    if DROPPING.with(|dropping| dropping.replace(true)) {
        PENDING.with(|pending| pending.borrow_mut().push(object));
        return;
    }
    let mut next = Some(object);
    while let Some(object) = next {
        free(object);
        next = PENDING.with(|pending| pending.borrow_mut().pop());
    }
    DROPPING.with(|dropping| dropping.set(false));
}

thread_local! {
    /// Whether this thread is in [`hex_dec`]'s loop.
    static DROPPING: Cell<bool> = const { Cell::new(false) };
    /// Objects whose count reached zero, still to be freed.
    static PENDING: RefCell<Vec<*mut Header>> = const { RefCell::new(Vec::new()) };
}

/// Runs the drop function of an object whose count is zero, then frees it.
unsafe fn free(object: *mut Header) {
    let header = &*object;
    if let Some(drop) = header.drop {
        drop(object);
    }
    let size = header.size;
    dealloc(object as *mut u8, layout(size));
    LIVE.fetch_sub(1, Ordering::Relaxed);
}

/// Whether `object` has no other reference, so it can be changed in place
/// (copy-on-write, §4).
///
/// # Safety
///
/// `object` must be a live object.
#[no_mangle]
pub unsafe extern "C" fn hex_is_unique(object: *const Header) -> bool {
    (*object).rc == 1
}

/// The value of `object`, right after its header.
pub fn payload(object: *mut Header) -> *mut u8 {
    (object as *mut u8).wrapping_add(HEADER_SIZE)
}

fn layout(size: u64) -> Layout {
    Layout::from_size_align(size as usize, ALIGN).expect("object sizes fit in memory")
}

/// Serializes the tests that allocate, so [`live_objects`] can be checked.
#[cfg(test)]
pub(crate) fn test_lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    static DROPPED: AtomicUsize = AtomicUsize::new(0);

    unsafe extern "C" fn count_drop(_: *mut Header) {
        DROPPED.fetch_add(1, Ordering::Relaxed);
    }

    #[test]
    fn header_layout() {
        assert_eq!(HEADER_SIZE, 24);
        assert_eq!(std::mem::align_of::<Header>(), ALIGN);
    }

    #[test]
    fn last_reference_drops_and_frees() {
        let _lock = test_lock();
        let live = live_objects();
        unsafe {
            let object = hex_alloc(HEADER_SIZE as u64 + 16, Some(count_drop));
            assert_eq!((*object).rc, 1);
            assert!(hex_is_unique(object));
            assert_eq!(*(payload(object) as *const u64), 0, "zeroed");
            hex_inc(object);
            assert!(!hex_is_unique(object));
            let before = DROPPED.load(Ordering::Relaxed);
            hex_dec(object);
            assert_eq!(DROPPED.load(Ordering::Relaxed), before);
            hex_dec(object);
            assert_eq!(DROPPED.load(Ordering::Relaxed), before + 1);
        }
        assert_eq!(live_objects(), live);
    }

    /// An object holding the next one, as a list's nodes do.
    unsafe extern "C" fn drop_next(object: *mut Header) {
        let next = *(payload(object) as *const *mut Header);
        if !next.is_null() {
            hex_dec(next);
        }
    }

    #[test]
    fn long_chains_are_freed_without_deep_recursion() {
        let _lock = test_lock();
        let live = live_objects();
        unsafe {
            let mut head: *mut Header = std::ptr::null_mut();
            for _ in 0..1_000_000 {
                let node = hex_alloc(HEADER_SIZE as u64 + 8, Some(drop_next));
                *(payload(node) as *mut *mut Header) = head;
                head = node;
            }
            assert_eq!(live_objects(), live + 1_000_000);
            hex_dec(head);
        }
        assert_eq!(live_objects(), live);
    }

    #[test]
    fn static_objects_are_never_counted() {
        let mut object = Header {
            rc: STATIC_RC,
            size: HEADER_SIZE as u64,
            drop: Some(count_drop),
        };
        let before = DROPPED.load(Ordering::Relaxed);
        unsafe {
            hex_inc(&mut object);
            hex_dec(&mut object);
            hex_dec(&mut object);
        }
        assert_eq!(object.rc, STATIC_RC);
        assert_eq!(DROPPED.load(Ordering::Relaxed), before);
    }
}
