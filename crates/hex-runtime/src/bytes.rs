//! `Bytes`: an immutable buffer, distinct from `array<u8>` (stdlib §3, D90).
//!
//! Layout: the [`Header`], the length and the capacity as `u64`s, the
//! address of the first byte, the owner, and what frees the buffer when it
//! is not Hex's. The bytes live in a buffer of their own. An owner has no
//! owner pointer; a slice (`Bytes.slice`) keeps that owner alive and
//! points into its buffer, so taking a slice allocates only the small
//! slice object. The payload size of a new buffer is added to the `bytes`
//! count of `HEX_STATS`, which is how a test sees that a slice did not
//! copy. A buffer is changed in place only when this object owns it and
//! nothing else refers to it ([`hex_bytes_is_unique`]).
//!
//! A buffer Hex allocated comes from mimalloc, like an array's. One
//! adopted from `hex_ffi::Bytes` is the allocation of a `Vec` of the crate,
//! so the bytes are not copied across the bridge. Only the crate can free
//! it: it may be built by another rustc than this runtime, or have a
//! `#[global_allocator]`, and then its allocator is another one. A buffer
//! that grows becomes Hex's own.

use crate::object::{hex_alloc, hex_dec, hex_inc, Header, HEADER_SIZE};

/// Where the length is. The same offset as an array's, so `length` is one
/// load.
pub const LEN: usize = HEADER_SIZE;
const CAP: usize = HEADER_SIZE + 8;
/// Where the address of the first byte is.
pub const DATA: usize = HEADER_SIZE + 16;
const OWNER: usize = HEADER_SIZE + 24;
const FREE: usize = HEADER_SIZE + 32;
const OBJECT_SIZE: usize = HEADER_SIZE + 40;

/// What frees the allocation of a `Vec<u8>` that the bridge handed over
/// (D90), at its address and with its capacity. `None` for a buffer of
/// [`crate::alloc::buffer`].
pub type Free = Option<unsafe extern "C" fn(*mut u8, u64)>;

unsafe fn field<T>(object: *const Header, offset: usize) -> *mut T {
    (object as *mut u8).add(offset) as *mut T
}

/// The length of the buffer `object`.
///
/// # Safety
///
/// `object` must be a live `bytes`.
pub unsafe fn len(object: *const Header) -> u64 {
    field::<u64>(object, LEN).read()
}

unsafe fn cap(object: *const Header) -> u64 {
    field::<u64>(object, CAP).read()
}

pub(crate) unsafe fn data(object: *const Header) -> *mut u8 {
    field::<*mut u8>(object, DATA).read()
}

unsafe fn owner(object: *const Header) -> *mut Header {
    field::<*mut Header>(object, OWNER).read()
}

/// Frees the buffer that `object` owns.
unsafe fn free_data(object: *const Header) {
    let ptr = data(object);
    match field::<Free>(object, FREE).read() {
        Some(free) if cap(object) > 0 => free(ptr, cap(object)),
        None if !ptr.is_null() => crate::alloc::free_buffer(ptr),
        _ => {}
    }
}

/// The bytes of `object`, which the caller keeps alive.
///
/// # Safety
///
/// `object` must be a live `bytes`.
pub unsafe fn bytes<'a>(object: *const Header) -> &'a [u8] {
    let count = len(object) as usize;
    if count == 0 {
        return &[];
    }
    std::slice::from_raw_parts(data(object), count)
}

fn count_payload(size: u64) {
    if size == 0 {
        return;
    }
    crate::stats::count(|c| crate::stats::bump(&c.bytes, size));
}

/// A new buffer of `cap` bytes that this object owns. `len` of them are in
/// use; the caller fills them.
pub(crate) unsafe fn owning(len: u64, cap: u64) -> *mut Header {
    let object = hex_alloc(OBJECT_SIZE as u64, Some(hex_drop_bytes));
    field::<u64>(object, LEN).write(len);
    field::<u64>(object, CAP).write(cap);
    field::<*mut u8>(object, DATA).write(crate::alloc::buffer(cap as usize));
    field::<Free>(object, FREE).write(None);
    count_payload(cap);
    object
}

/// A new buffer with a copy of `len` bytes at `bytes`.
///
/// # Safety
///
/// `bytes` must point to `len` readable bytes, or be dangling when `len`
/// is 0.
#[no_mangle]
pub unsafe extern "C" fn hex_bytes_new(bytes: *const u8, len: u64) -> *mut Header {
    let object = owning(len, len);
    if len > 0 {
        std::ptr::copy_nonoverlapping(bytes, data(object), len as usize);
    }
    object
}

/// A new buffer that takes over the allocation of a `Vec<u8>`: `ptr`,
/// `len` and `cap` are that `Vec`'s, and the caller has forgotten it.
/// Nothing is copied (D90). An empty `Vec` has `cap` 0. `free` gets `ptr` and
/// `cap` once the buffer is of no more use, on whatever thread that is.
///
/// # Safety
///
/// When `cap` is not 0, `ptr` must be the allocation of a `Vec<u8>` of
/// that capacity, with `len` elements in use, which `free` frees, and it must
/// not be freed again by the caller.
#[no_mangle]
pub unsafe extern "C" fn hex_bytes_take(
    ptr: *mut u8,
    len: u64,
    cap: u64,
    free: unsafe extern "C" fn(*mut u8, u64),
) -> *mut Header {
    let object = hex_alloc(OBJECT_SIZE as u64, Some(hex_drop_bytes));
    field::<u64>(object, LEN).write(len);
    field::<u64>(object, CAP).write(cap);
    field::<*mut u8>(object, DATA).write(ptr);
    field::<Free>(object, FREE).write(Some(free));
    object
}

/// The length of `object` (`Bytes.length`).
///
/// # Safety
///
/// `object` must be a live `bytes`.
#[no_mangle]
pub unsafe extern "C" fn hex_bytes_length(object: *const Header) -> i64 {
    len(object) as i64
}

/// The byte at `index`, which the caller has checked.
///
/// # Safety
///
/// `object` must be a live `bytes` and `index` an index of it.
#[no_mangle]
pub unsafe extern "C" fn hex_bytes_at(object: *const Header, index: i64) -> i64 {
    data(object).add(index as usize).read() as i64
}

/// The bytes from `start` to `end`, which `Bytes.slice` clamped to the
/// buffer, sharing it.
///
/// # Safety
///
/// `object` must be a live `bytes`, and the range must be inside it.
#[no_mangle]
pub unsafe extern "C" fn hex_bytes_slice(
    object: *const Header,
    start: i64,
    end: i64,
) -> *mut Header {
    let count = (end - start) as u64;
    // Nothing of the buffer: it is not kept for it.
    if count == 0 {
        return owning(0, 0);
    }
    let slice = hex_alloc(OBJECT_SIZE as u64, Some(hex_drop_bytes));
    field::<u64>(slice, LEN).write(count);
    field::<u64>(slice, CAP).write(0);
    let src = data(object);
    let at = if src.is_null() {
        std::ptr::null_mut()
    } else {
        src.add(start as usize)
    };
    field::<*mut u8>(slice, DATA).write(at);
    let parent = match owner(object) {
        parent if parent.is_null() => object as *mut Header,
        parent => parent,
    };
    hex_inc(parent);
    field::<*mut Header>(slice, OWNER).write(parent);
    field::<Free>(slice, FREE).write(None);
    slice
}

/// `a` followed by `b`, in a new buffer.
///
/// # Safety
///
/// Both must be live `bytes`.
#[no_mangle]
pub unsafe extern "C" fn hex_bytes_concat(a: *const Header, b: *const Header) -> *mut Header {
    let (left, right) = (len(a), len(b));
    let object = owning(left + right, left + right);
    if left > 0 {
        std::ptr::copy_nonoverlapping(data(a), data(object), left as usize);
    }
    if right > 0 {
        std::ptr::copy_nonoverlapping(data(b), data(object).add(left as usize), right as usize);
    }
    object
}

/// The bytes of the string `text`.
///
/// # Safety
///
/// `text` must be a live string.
#[no_mangle]
pub unsafe extern "C" fn hex_bytes_from_string(text: *const Header) -> *mut Header {
    let text = crate::string::bytes(&text);
    hex_bytes_new(text.as_ptr(), text.len() as u64)
}

/// Whether `object` is valid UTF-8.
///
/// # Safety
///
/// `object` must be a live `bytes`.
#[no_mangle]
pub unsafe extern "C" fn hex_bytes_utf8_ok(object: *const Header) -> bool {
    std::str::from_utf8(bytes(object)).is_ok()
}

/// `object` as a string. It must be valid UTF-8.
///
/// # Safety
///
/// `object` must be a live `bytes` for which [`hex_bytes_utf8_ok`] holds.
#[no_mangle]
pub unsafe extern "C" fn hex_bytes_as_string(object: *const Header) -> *mut Header {
    let text = bytes(object);
    crate::string::hex_string_new(text.as_ptr(), text.len() as u64)
}

/// Why `object` is not UTF-8.
///
/// # Safety
///
/// `object` must be a live `bytes`.
#[no_mangle]
pub unsafe extern "C" fn hex_bytes_utf8_message(object: *const Header) -> *mut Header {
    let index = match std::str::from_utf8(bytes(object)) {
        Ok(_) => 0,
        Err(error) => error.valid_up_to(),
    };
    let text = format!("invalid UTF-8 at byte {index}");
    crate::string::string_of(text.as_bytes())
}

/// The bytes of `array`, which is an `array<u8>`.
///
/// # Safety
///
/// `array` must be a live array of `u8`.
#[no_mangle]
pub unsafe extern "C" fn hex_bytes_from_array(array: *const Header) -> *mut Header {
    let count = crate::array::len(array);
    let object = owning(count, count);
    if count > 0 {
        std::ptr::copy_nonoverlapping(crate::array::data(array), data(object), count as usize);
    }
    object
}

/// `object` as an `array<u8>`.
///
/// # Safety
///
/// `object` must be a live `bytes`.
#[no_mangle]
pub unsafe extern "C" fn hex_bytes_to_array(object: *const Header) -> *mut Header {
    let count = len(object);
    let array = crate::array::hex_array_new(count, 1, false);
    if count > 0 {
        std::ptr::copy_nonoverlapping(data(object), crate::array::data(array), count as usize);
    }
    array
}

/// An empty buffer with room for `cap` bytes. A negative `cap` is empty
/// (`Bytes.withCapacity`).
#[no_mangle]
pub extern "C" fn hex_bytes_with_capacity(cap: i64) -> *mut Header {
    // SAFETY: `bytes` of its own, with nothing in it yet.
    unsafe { owning(0, cap.max(0) as u64) }
}

/// Whether `object` can be changed in place: it owns its buffer and this
/// is the only reference to it.
///
/// # Safety
///
/// `object` must be a live `bytes`.
#[no_mangle]
pub unsafe extern "C" fn hex_bytes_is_unique(object: *const Header) -> bool {
    owner(object).is_null() && crate::object::hex_is_unique(object)
}

/// A new buffer with the same bytes as `object`.
///
/// # Safety
///
/// `object` must be a live `bytes`.
#[no_mangle]
pub unsafe extern "C" fn hex_bytes_copy(object: *const Header) -> *mut Header {
    let count = len(object);
    crate::prof::copied(count as usize);
    let copy = owning(count, count);
    if count > 0 {
        std::ptr::copy_nonoverlapping(data(object), data(copy), count as usize);
    }
    copy
}

/// Whether `n` is a byte.
#[no_mangle]
pub extern "C" fn hex_byte_ok(n: i64) -> bool {
    (0..=255).contains(&n)
}

/// The panic message for a value that is not a byte.
#[no_mangle]
pub extern "C" fn hex_byte_message(n: i64) -> *mut Header {
    let text = format!("byte {n} is outside 0 to 255");
    crate::string::string_of(text.as_bytes())
}

/// Writes `byte` at the end of `object`, which must be unique and own its
/// buffer. `byte` must be in 0 to 255.
///
/// # Safety
///
/// [`hex_bytes_is_unique`] holds for `object`, and [`hex_byte_ok`] for `byte`.
#[no_mangle]
pub unsafe extern "C" fn hex_bytes_push(object: *mut Header, byte: i64) {
    reserve(object, 1);
    let count = len(object);
    data(object).add(count as usize).write(byte as u8);
    field::<u64>(object, LEN).write(count + 1);
}

/// Writes the bytes of `src` at the end of `object`, which must be unique
/// and own its buffer.
///
/// # Safety
///
/// [`hex_bytes_is_unique`] holds for `object`, and `src` is a live `bytes`.
#[no_mangle]
pub unsafe extern "C" fn hex_bytes_append(object: *mut Header, src: *const Header) {
    let extra = len(src) as usize;
    if extra == 0 {
        return;
    }
    let from = data(src);
    // Growing `object` can move its buffer. Snapshot first when `src`
    // points into that buffer, including appending a buffer to itself.
    let overlaps = overlaps(object, from, extra);
    if overlaps {
        let copy = std::slice::from_raw_parts(from, extra).to_vec();
        reserve(object, extra as u64);
        let at = data(object).add(len(object) as usize);
        std::ptr::copy_nonoverlapping(copy.as_ptr(), at, extra);
    } else {
        reserve(object, extra as u64);
        let at = data(object).add(len(object) as usize);
        std::ptr::copy_nonoverlapping(from, at, extra);
    }
    field::<u64>(object, LEN).write(len(object) + extra as u64);
}

/// Whether `ptr` of `count` bytes lies in the buffer `object` owns.
unsafe fn overlaps(object: *const Header, ptr: *const u8, count: usize) -> bool {
    let base = data(object);
    if base.is_null() || ptr.is_null() || cap(object) == 0 {
        return false;
    }
    let end = base.add(cap(object) as usize) as *const u8;
    let src_end = ptr.add(count);
    ptr < end && base as *const u8 <= src_end
}

/// Makes room for `extra` more bytes. `object` owns its buffer.
unsafe fn reserve(object: *mut Header, extra: u64) {
    let count = len(object);
    // A size past what the address space holds is out of memory (R7).
    let want = count
        .checked_add(extra)
        .filter(|total| *total <= isize::MAX as u64)
        .unwrap_or_else(|| crate::panic::panic_message("out of memory", None));
    if want <= cap(object) {
        return;
    }
    let want = want
        .checked_next_power_of_two()
        .filter(|size| *size <= isize::MAX as u64)
        .unwrap_or(want)
        .max(8);
    let fresh = crate::alloc::buffer(want as usize);
    count_payload(want);
    if count > 0 {
        std::ptr::copy_nonoverlapping(data(object), fresh, count as usize);
    }
    free_data(object);
    field::<*mut u8>(object, DATA).write(fresh);
    field::<u64>(object, CAP).write(want);
    field::<Free>(object, FREE).write(None);
}

/// Whether two buffers have the same bytes.
///
/// # Safety
///
/// Both must be live `bytes`.
#[no_mangle]
pub unsafe extern "C" fn hex_bytes_eq(a: *const Header, b: *const Header) -> bool {
    std::ptr::eq(a, b) || bytes(a) == bytes(b)
}

/// -1, 0 or 1 as `a` sorts before, with or after `b`, byte by byte.
///
/// # Safety
///
/// Both must be live `bytes`.
#[no_mangle]
pub unsafe extern "C" fn hex_bytes_compare(a: *const Header, b: *const Header) -> i64 {
    bytes(a).cmp(bytes(b)) as i64
}

/// Frees the buffer an owner holds, or releases the owner a slice keeps.
unsafe fn release(object: *mut Header) {
    let parent = owner(object);
    if !parent.is_null() {
        hex_dec(parent);
        return;
    }
    free_data(object);
}

/// Gives a copy out of an arena its own buffer. The original keeps the
/// one this copy was made from.
unsafe fn own_buffer(object: *mut Header) {
    let count = len(object);
    let fresh = crate::alloc::buffer(count as usize);
    count_payload(count);
    if count > 0 {
        std::ptr::copy_nonoverlapping(data(object), fresh, count as usize);
    }
    field::<*mut u8>(object, DATA).write(fresh);
    field::<u64>(object, CAP).write(count);
    field::<*mut Header>(object, OWNER).write(std::ptr::null_mut());
    field::<Free>(object, FREE).write(None);
}

/// The drop function of a `bytes` value.
///
/// # Safety
///
/// `object` must be a `bytes` value that is being freed, shared, or
/// promoted.
#[no_mangle]
pub unsafe extern "C" fn hex_drop_bytes(object: *mut Header, mode: u64) {
    if mode == crate::object::PROMOTE {
        own_buffer(object);
        return;
    }
    if mode == crate::object::SHARE {
        let parent = owner(object);
        if !parent.is_null() {
            crate::object::hex_share(parent);
        }
        return;
    }
    release(object);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::object::{hex_dec, live_objects, test_lock};

    fn owned(text: &[u8]) -> *mut Header {
        unsafe { hex_bytes_new(text.as_ptr(), text.len() as u64) }
    }

    #[test]
    fn an_empty_slice_does_not_keep_the_buffer() {
        let _lock = test_lock();
        let live = live_objects();
        unsafe {
            let whole = owned(b"abcdef");
            let end = hex_bytes_slice(whole, 6, 6);
            assert!(owner(end).is_null());
            hex_dec(whole);
            assert_eq!(live_objects(), live + 1);
            assert_eq!(bytes(end), b"");
            hex_dec(end);
        }
        assert_eq!(live_objects(), live);
    }

    #[test]
    fn slices_share_the_buffer_and_release() {
        let _lock = test_lock();
        let live = live_objects();
        unsafe {
            let whole = owned(b"abcdef");
            let rest = hex_bytes_slice(whole, 1, 6);
            let mid = hex_bytes_slice(rest, 1, 3);
            assert_eq!(bytes(mid), b"cd");
            assert_eq!(data(mid), data(whole).add(2));
            assert_eq!(owner(mid), whole);
            assert!(!hex_bytes_is_unique(rest));
            hex_dec(whole);
            hex_dec(rest);
            assert_eq!(bytes(mid), b"cd");
            let copy = hex_bytes_copy(mid);
            assert!(hex_bytes_is_unique(copy));
            assert_ne!(data(copy), data(mid));
            hex_dec(mid);
            assert_eq!(bytes(copy), b"cd");
            hex_dec(copy);
        }
        assert_eq!(live_objects(), live);
    }

    #[test]
    fn builder_grows_and_appends_itself() {
        let _lock = test_lock();
        let live = live_objects();
        unsafe {
            let buf = hex_bytes_with_capacity(1);
            assert!(hex_bytes_is_unique(buf));
            for n in 0..100 {
                hex_bytes_push(buf, n);
            }
            assert_eq!(len(buf), 100);
            assert_eq!(data(buf).add(99).read(), 99);
            hex_bytes_append(buf, buf);
            assert_eq!(len(buf), 200);
            assert_eq!(data(buf).add(150).read(), 50);
            let empty = hex_bytes_with_capacity(0);
            hex_bytes_append(empty, buf);
            assert_eq!(bytes(empty), bytes(buf));
            hex_dec(buf);
            hex_dec(empty);
        }
        assert_eq!(live_objects(), live);
    }

    #[test]
    fn a_buffer_of_rust_is_freed_by_who_made_it() {
        // The allocation of a `Vec` of a crate was resized and freed here:
        // built by another rustc, or with an allocator of its own, the bytes
        // were lost, and never freed.
        use std::sync::atomic::{AtomicU64, Ordering};
        static FREED: AtomicU64 = AtomicU64::new(0);
        unsafe extern "C" fn free(ptr: *mut u8, cap: u64) {
            drop(Vec::from_raw_parts(ptr, 0, cap as usize));
            FREED.fetch_add(cap, Ordering::Relaxed);
        }
        let take = |bytes: &[u8]| {
            let mut data = bytes.to_vec();
            let (ptr, len, cap) = (data.as_mut_ptr(), data.len(), data.capacity());
            std::mem::forget(data);
            let object = unsafe { hex_bytes_take(ptr, len as u64, cap as u64, free) };
            (object, ptr, cap as u64)
        };
        let _lock = test_lock();
        let live = live_objects();
        unsafe {
            let (object, ptr, cap) = take(&[9, 8, 7]);
            assert_eq!(bytes(object).as_ptr(), ptr);
            assert_eq!(bytes(object), &[9, 8, 7]);
            let slice = hex_bytes_slice(object, 1, 3);
            assert_eq!(super::data(slice), ptr.add(1));
            hex_dec(object);
            assert_eq!(bytes(slice), &[8, 7]);
            assert_eq!(FREED.load(Ordering::Relaxed), 0);
            hex_dec(slice);
            assert_eq!(FREED.swap(0, Ordering::Relaxed), cap);
            // One that grows is Hex's own from then on.
            let (object, _, cap) = take(&[6; 40]);
            hex_bytes_push(object, 5);
            assert_eq!(FREED.swap(0, Ordering::Relaxed), cap);
            assert_eq!(bytes(object)[..40], [6; 40]);
            assert_eq!(bytes(object)[40..], [5]);
            for n in 0..100 {
                hex_bytes_push(object, n);
            }
            hex_dec(object);
            // An empty `Vec` has no allocation.
            let (object, ..) = take(&[]);
            hex_dec(object);
            let (object, ..) = take(&[]);
            hex_bytes_push(object, 1);
            assert_eq!(bytes(object), [1]);
            hex_dec(object);
            assert_eq!(FREED.load(Ordering::Relaxed), 0);
        }
        assert_eq!(live_objects(), live);
    }

    #[test]
    fn text_array_and_order() {
        let _lock = test_lock();
        let live = live_objects();
        unsafe {
            let text = crate::string::hex_string_new("héllo".as_ptr(), 6);
            let bytes = hex_bytes_from_string(text);
            assert!(hex_bytes_utf8_ok(bytes));
            let shown = hex_bytes_as_string(bytes);
            assert_eq!(crate::string::bytes(&shown), "héllo".as_bytes());
            let bad = owned(&[0xff]);
            assert!(!hex_bytes_utf8_ok(bad));
            let problem = hex_bytes_utf8_message(bad);
            assert_eq!(crate::string::bytes(&problem), b"invalid UTF-8 at byte 0");
            let array = crate::array::hex_array_new(2, 1, false);
            crate::array::data(array).write(1);
            crate::array::data(array).add(1).write(2);
            let from = hex_bytes_from_array(array);
            assert_eq!(super::bytes(from), &[1, 2]);
            let back = hex_bytes_to_array(from);
            assert_eq!(crate::array::data(back).read(), 1);
            let a = owned(b"ab");
            let b = owned(b"ab");
            let c = owned(b"b");
            assert!(hex_bytes_eq(a, b));
            assert!(!hex_bytes_eq(a, c));
            assert_eq!(hex_bytes_compare(a, c), -1);
            assert_eq!(hex_bytes_compare(c, a), 1);
            assert!(hex_byte_ok(255));
            assert!(!hex_byte_ok(256));
            let empty = owned(b"");
            let empty_text = hex_bytes_as_string(empty);
            assert_eq!(crate::string::bytes(&empty_text), b"");
            for object in [
                text, bytes, shown, bad, problem, array, from, back, a, b, c, empty, empty_text,
            ] {
                hex_dec(object);
            }
        }
        assert_eq!(live_objects(), live);
    }

    #[test]
    fn promotion_copies_the_buffer() {
        let _lock = test_lock();
        let live = live_objects();
        unsafe {
            let whole = owned(b"abcdef");
            let slice = hex_bytes_slice(whole, 1, 4);
            let copy = hex_alloc(OBJECT_SIZE as u64, Some(hex_drop_bytes));
            std::ptr::copy_nonoverlapping(slice as *const u8, copy as *mut u8, OBJECT_SIZE);
            (*copy).rc = 1;
            hex_drop_bytes(copy, crate::object::PROMOTE);
            assert_eq!(bytes(copy), b"bcd");
            assert_ne!(data(copy), data(slice));
            assert!(owner(copy).is_null());
            assert_eq!(bytes(whole), b"abcdef");
            // The shallow copy duplicated the slice's owner reference
            // without counting it; promotion dropped that word. The slice
            // still holds the real one.
            hex_dec(copy);
            hex_dec(slice);
            hex_dec(whole);
        }
        assert_eq!(live_objects(), live);
    }
}
