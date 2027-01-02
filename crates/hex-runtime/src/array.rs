//! Arrays (§7, T44): a small object that points to its elements.
//!
//! Layout: the [`Header`], then the length as a `u64`, the owner, the
//! address of the first element, the capacity as a `u64`, and the size of an
//! element and whether elements are objects, as `u32`s. The capacity is not
//! next to the length: a push reads both just after the last push wrote the
//! length, and when the two are read as one pair the processor waits for that
//! write to reach its cache. `hex-ffi` knows where the length, the address
//! and the last two are, so those stay. Elements are stored one after
//! the other at their natural size (an `u8` takes one byte, an object a
//! pointer), in a buffer of their own.
//!
//! An array owns its buffer, or is a slice of another array's (`[x,
//! ...rest]` takes one without copying, §6): then the owner is that array,
//! which the slice keeps alive, and the capacity is 0. An array is changed
//! in place only when it owns its buffer and nothing else refers to it
//! ([`hex_array_is_unique`]); otherwise the compiler copies it first. So a
//! buffer only grows while one array sees it, and the object itself never
//! moves.

use crate::object::{hex_alloc, hex_dec, hex_inc, Header, HEADER_SIZE};
use crate::string::hex_string_new;

/// Where the length is, which compiled code reads.
pub const LEN: usize = HEADER_SIZE;
/// Where the capacity is, which compiled code reads to push (T248).
pub const CAP: usize = HEADER_SIZE + 24;
/// Where the address of the first element is, which compiled code reads.
pub const DATA: usize = HEADER_SIZE + 16;
/// Where the owner is, which compiled code reads to tell whether the array
/// can change in place (T248).
pub const OWNER: usize = HEADER_SIZE + 8;
const SIZE: usize = HEADER_SIZE + 32;
const OBJECTS: usize = HEADER_SIZE + 36;
const ARRAY_SIZE: usize = HEADER_SIZE + 40;

unsafe fn field<T>(object: *const Header, offset: usize) -> *mut T {
    (object as *mut u8).add(offset) as *mut T
}

/// The length of the array `object`.
///
/// # Safety
///
/// `object` must be a live array.
pub unsafe fn len(object: *const Header) -> u64 {
    field::<u64>(object, LEN).read()
}

unsafe fn size(object: *const Header) -> usize {
    field::<u32>(object, SIZE).read() as usize
}

unsafe fn objects(object: *const Header) -> bool {
    field::<u32>(object, OBJECTS).read() != 0
}

pub(crate) unsafe fn data(object: *const Header) -> *mut u8 {
    field::<*mut u8>(object, DATA).read()
}

unsafe fn owner(object: *const Header) -> *mut Header {
    field::<*mut Header>(object, OWNER).read()
}

/// A buffer for `cap` elements of `size` bytes, zeroed or holding nothing
/// yet; null when that is no bytes at all. A size past what the address space holds is out of
/// memory, as one the allocator cannot give (R7).
unsafe fn buffer(cap: u64, size: usize, zeroed: bool) -> *mut u8 {
    match usize::try_from(cap)
        .ok()
        .and_then(|cap| cap.checked_mul(size))
    {
        Some(bytes) if zeroed => crate::alloc::buffer(bytes),
        Some(bytes) => crate::alloc::raw_buffer(bytes),
        None => crate::panic::panic_message("out of memory", None),
    }
}

/// A new array that owns a buffer of `cap` elements, `len` of them in use.
/// Unless they are `zeroed`, the caller writes those before anything reads
/// them; the ones past `len` are written as the array grows over them.
unsafe fn owning(len: u64, cap: u64, size: usize, objects: bool, zeroed: bool) -> *mut Header {
    let drop = if objects {
        hex_drop_object_array
    } else {
        hex_drop_array
    };
    let object = hex_alloc(ARRAY_SIZE as u64, Some(drop));
    field::<u64>(object, LEN).write(len);
    field::<u64>(object, CAP).write(cap);
    field::<*mut u8>(object, DATA).write(buffer(cap, size, zeroed));
    field::<u32>(object, SIZE).write(size as u32);
    field::<u32>(object, OBJECTS).write(u32::from(objects));
    object
}

/// A new array of `len` zeroed elements of `size` bytes, which the
/// compiler fills; `objects` tells whether the elements are objects.
#[no_mangle]
pub extern "C" fn hex_array_new(len: u64, size: u64, objects: bool) -> *mut Header {
    // SAFETY: an array of its own, whose elements the compiler writes.
    unsafe { owning(len, len, size as usize, objects, true) }
}

/// A new array of the `len` elements of `size` bytes at `table`, read-only
/// data the compiler wrote for a long literal of constants (T256, D241);
/// `objects` tells whether the elements are objects. An object there is
/// static or no object at all, so the copy counts nothing.
///
/// # Safety
///
/// `table` must point to `len * size` bytes of elements stored as an
/// array stores them, and any object among them must be static.
#[no_mangle]
pub unsafe extern "C" fn hex_array_from(
    table: *const u8,
    len: u64,
    size: u64,
    objects: bool,
) -> *mut Header {
    let object = owning(len, len, size as usize, objects, false);
    let bytes = len as usize * size as usize;
    if bytes > 0 {
        std::ptr::copy_nonoverlapping(table, data(object), bytes);
    }
    object
}

/// A new, empty array with room for `cap` elements, so pushing them does
/// not grow it (`Array.withCapacity`, T46); a negative `cap` is 0.
#[no_mangle]
pub extern "C" fn hex_array_with_capacity(cap: i64, size: u64, objects: bool) -> *mut Header {
    // SAFETY: an array of its own, with no elements yet.
    unsafe { owning(0, cap.max(0) as u64, size as usize, objects, false) }
}

/// The strings of `object` with `sep` between them (`Array.join`, D12).
///
/// # Safety
///
/// `object` must be a live array of strings, and `sep` a live string.
#[no_mangle]
pub unsafe extern "C" fn hex_array_join(object: *const Header, sep: *const Header) -> *mut Header {
    // The size first, then one string of it (T91).
    let count = len(object);
    let sep = crate::string::bytes(&sep);
    let total = (0..count)
        .map(|i| crate::string::bytes(&object_at(object, i)).len())
        .sum::<usize>()
        + sep.len() * count.saturating_sub(1) as usize;
    crate::string::build(total, |mut at| {
        for index in 0..count {
            if index > 0 {
                std::ptr::copy_nonoverlapping(sep.as_ptr(), at, sep.len());
                at = at.add(sep.len());
            }
            let part = object_at(object, index);
            let part = crate::string::bytes(&part);
            std::ptr::copy_nonoverlapping(part.as_ptr(), at, part.len());
            at = at.add(part.len());
        }
    })
}

/// Whether `object` can be changed in place: it owns its buffer and this
/// is the only reference to it. Compiled code tests the owner and the
/// count itself, and calls this only for a shared array whose count is 1
/// (T248), as for [`crate::object::hex_is_unique`].
///
/// # Safety
///
/// `object` must be a live array.
#[no_mangle]
pub unsafe extern "C" fn hex_array_is_unique(object: *const Header) -> bool {
    // The owner first: only an array that can change in place is unshared
    // (T85).
    owner(object).is_null() && crate::object::hex_is_unique(object)
}

/// A new array with the same elements as `object`, in a buffer of its own.
///
/// # Safety
///
/// `object` must be a live array.
#[no_mangle]
pub unsafe extern "C" fn hex_array_copy(object: *const Header) -> *mut Header {
    let (count, size) = (len(object), size(object));
    crate::prof::copied(count as usize * size);
    let copy = owning(count, count, size, objects(object), false);
    if count > 0 && size > 0 {
        std::ptr::copy_nonoverlapping(data(object), data(copy), count as usize * size);
    }
    if objects(object) {
        for index in 0..count {
            hex_inc(object_at(copy, index));
        }
    }
    copy
}

/// A new array holding `count` elements of `size` bytes from `from`, then
/// as many as `more` holds from `more_from`, copied in one step each
/// (T248); the objects among them get one more reference.
unsafe fn copied(parts: [(*const u8, u64); 2], size: usize, objects: bool) -> *mut Header {
    let count = parts[0].1 + parts[1].1;
    let array = owning(count, count, size, objects, false);
    let mut at = data(array);
    for (from, count) in parts {
        let bytes = count as usize * size;
        if bytes > 0 {
            std::ptr::copy_nonoverlapping(from, at, bytes);
            at = at.add(bytes);
        }
    }
    if objects {
        for index in 0..count {
            hex_inc(object_at(array, index));
        }
    }
    array
}

/// A new array with the elements of `object` from `from` to `until`, not
/// included, or none when `until` is not past `from` (`Array.slice`, T248):
/// both are indexes of it, which `Array.slice` clamped. `size` and
/// `objects` describe its elements, as for [`hex_array_new`].
///
/// # Safety
///
/// `object` must be a live array whose elements are as `size` and
/// `objects` say, and `from` and `until` at most its length.
#[no_mangle]
pub unsafe extern "C" fn hex_array_copy_range(
    object: *const Header,
    from: i64,
    until: i64,
    size: u64,
    objects: bool,
) -> *mut Header {
    let size = size as usize;
    let count = until.saturating_sub(from).max(0) as u64;
    let start = data(object).wrapping_add(from.max(0) as usize * size);
    copied(
        [(start as *const u8, count), (std::ptr::null(), 0)],
        size,
        objects,
    )
}

/// A new array with the elements of `first`, then those of `second`
/// (`Array.concat`, T248). `size` and `objects` describe the elements of
/// both, as for [`hex_array_new`].
///
/// # Safety
///
/// `first` and `second` must be live arrays whose elements are as `size`
/// and `objects` say.
#[no_mangle]
pub unsafe extern "C" fn hex_array_concat(
    first: *const Header,
    second: *const Header,
    size: u64,
    objects: bool,
) -> *mut Header {
    let parts = [
        (data(first) as *const u8, len(first)),
        (data(second) as *const u8, len(second)),
    ];
    copied(parts, size as usize, objects)
}

/// The elements of `object` from `start` on, sharing its buffer.
///
/// # Safety
///
/// `object` must be a live array, and `start` at most its length.
#[no_mangle]
pub unsafe extern "C" fn hex_array_slice(object: *const Header, start: u64) -> *mut Header {
    let size = size(object);
    let slice = owning(len(object) - start, 0, size, objects(object), false);
    field::<*mut u8>(slice, DATA).write(data(object).wrapping_add(start as usize * size));
    // A slice of a slice keeps the buffer's owner itself.
    let parent = match owner(object) {
        parent if parent.is_null() => object as *mut Header,
        parent => parent,
    };
    hex_inc(parent);
    field::<*mut Header>(slice, OWNER).write(parent);
    slice
}

/// Makes room for one more element at the end of `object`, which must be
/// unique, and returns its index; the compiler then stores the element.
/// Compiled code does this itself while the array has room, and calls
/// this to grow it (T248).
///
/// # Safety
///
/// `object` must be a live array for which [`hex_array_is_unique`] holds.
#[no_mangle]
pub unsafe extern "C" fn hex_array_push_slot(object: *mut Header) -> u64 {
    let (count, cap, size) = (len(object), field::<u64>(object, CAP).read(), size(object));
    if count == cap {
        let bigger = cap.saturating_mul(2).max(4);
        // No room to spare in a small array, so that AddressSanitizer sees
        // a read past its elements, not only past its buffer (D421).
        #[cfg(feature = "asan")]
        let bigger = if cap < 1024 { cap + 1 } else { bigger };
        let old = data(object);
        let new = buffer(bigger, size, false);
        if count > 0 && size > 0 {
            std::ptr::copy_nonoverlapping(old, new, count as usize * size);
        }
        if !old.is_null() {
            crate::alloc::free_buffer(old);
        }
        field::<*mut u8>(object, DATA).write(new);
        field::<u64>(object, CAP).write(bigger);
    }
    field::<u64>(object, LEN).write(count + 1);
    count
}

/// Makes room for one more element at the start of `object`, which must be
/// unique, moving the others up (`Array.unshift`); the compiler then stores
/// the element at index 0.
///
/// # Safety
///
/// `object` must be a live array for which [`hex_array_is_unique`] holds.
#[no_mangle]
pub unsafe extern "C" fn hex_array_unshift_slot(object: *mut Header) -> u64 {
    let count = hex_array_push_slot(object);
    let size = size(object);
    if count > 0 && size > 0 {
        let base = data(object);
        std::ptr::copy(base, base.add(size), count as usize * size);
    }
    0
}

/// Removes the element at `index` of `object`, which must be unique: the
/// element is released and the ones after it move down (`Array.pop` and
/// `Array.shift`). Nothing happens for an index outside the array.
///
/// # Safety
///
/// `object` must be a live array for which [`hex_array_is_unique`] holds.
#[no_mangle]
pub unsafe extern "C" fn hex_array_remove(object: *mut Header, index: i64) {
    let count = len(object);
    let Ok(at) = u64::try_from(index) else {
        return;
    };
    if at >= count {
        return;
    }
    if objects(object) {
        hex_dec(object_at(object, at));
    }
    let size = size(object);
    if size > 0 {
        let place = data(object).add(at as usize * size);
        std::ptr::copy(place.add(size), place, (count - 1 - at) as usize * size);
    }
    field::<u64>(object, LEN).write(count - 1);
}

/// The panic message for `index` outside an array of length `len` (D7).
#[no_mangle]
pub extern "C" fn hex_index_message(index: i64, len: u64) -> *mut Header {
    let text = format!("index {index} out of bounds for array of length {len}");
    // SAFETY: valid UTF-8 of that length.
    unsafe { hex_string_new(text.as_ptr(), text.len() as u64) }
}

/// A new array of objects that takes over the references in `items`.
pub fn of_objects(items: &[*mut Header]) -> *mut Header {
    let size = std::mem::size_of::<*mut Header>();
    // SAFETY: a new array with room for the elements, which are copied in before
    // anything reads them.
    unsafe {
        let object = owning(items.len() as u64, items.len() as u64, size, true, false);
        let elements = data(object) as *mut *mut Header;
        if !items.is_empty() {
            std::ptr::copy_nonoverlapping(items.as_ptr(), elements, items.len());
        }
        object
    }
}

/// An array of the 8-byte numbers `words`.
pub fn of_words(words: &[u64]) -> *mut Header {
    // SAFETY: a buffer of as many words.
    unsafe {
        let object = owning(words.len() as u64, words.len() as u64, 8, false, false);
        if !words.is_empty() {
            std::ptr::copy_nonoverlapping(words.as_ptr(), data(object).cast(), words.len());
        }
        object
    }
}

/// The element at `index` of an array of objects, borrowed.
///
/// # Safety
///
/// `object` must be a live array of objects, and `index` less than its
/// length.
pub unsafe fn object_at(object: *const Header, index: u64) -> *mut Header {
    (data(object) as *const *mut Header)
        .add(index as usize)
        .read()
}

/// Releases a slice's owner, or frees the buffer an array owns.
unsafe fn release(object: *mut Header) {
    let parent = owner(object);
    if !parent.is_null() {
        hex_dec(parent);
        return;
    }
    let old = data(object);
    if !old.is_null() {
        crate::alloc::free_buffer(old);
    }
}

/// The drop function of an array whose elements are not objects.
///
/// # Safety
///
/// `object` must be an array that is being freed.
#[no_mangle]
pub unsafe extern "C" fn hex_drop_array(object: *mut Header, mode: u64) {
    if mode == crate::object::PROMOTE {
        own_buffer(object);
        return;
    }
    if mode == crate::object::SHARE {
        share_owner(object);
        return;
    }
    release(object);
}

/// Gives a copy of an array out of an arena (T87), whose buffer is still
/// the original's, a buffer of its own with the same elements, which its
/// drop function then replaces with copies.
unsafe fn own_buffer(object: *mut Header) {
    let (count, size) = (len(object), size(object));
    let new = buffer(count, size, false);
    if count > 0 && size > 0 {
        std::ptr::copy_nonoverlapping(data(object), new, count as usize * size);
    }
    field::<*mut u8>(object, DATA).write(new);
    field::<u64>(object, CAP).write(count);
    field::<*mut Header>(object, OWNER).write(std::ptr::null_mut());
}

/// Shares the array a slice's buffer belongs to.
unsafe fn share_owner(object: *mut Header) {
    let parent = owner(object);
    if !parent.is_null() {
        crate::object::hex_share(parent);
    }
}

/// The drop function of an array whose elements are objects: an array
/// that owns its buffer releases each element first.
///
/// # Safety
///
/// `object` must be an array of objects that is being freed.
#[no_mangle]
pub unsafe extern "C" fn hex_drop_object_array(object: *mut Header, mode: u64) {
    if mode == crate::object::PROMOTE {
        own_buffer(object);
        let elements = data(object) as *mut *mut Header;
        for index in 0..len(object) as usize {
            let element = elements.add(index);
            element.write(crate::arena::hex_promote_field(element.read()));
        }
        return;
    }
    if mode == crate::object::SHARE {
        // A slice's elements belong to its owner.
        if owner(object).is_null() {
            for index in 0..len(object) {
                crate::object::hex_share(object_at(object, index));
            }
        }
        share_owner(object);
        return;
    }
    if owner(object).is_null() {
        let count = len(object) as usize;
        if count > 0 {
            let elements = data(object) as *const *mut Header;
            crate::object::dec_all(std::slice::from_raw_parts(elements, count));
        }
    }
    release(object);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::object::{live_objects, test_lock};
    use crate::string::{bytes, hex_string_new};

    fn strings(texts: &[&str]) -> Vec<*mut Header> {
        texts
            .iter()
            .map(|s| crate::string::string_object(s.as_bytes()))
            .collect()
    }

    #[test]
    fn releases_its_elements() {
        let _lock = test_lock();
        let live = live_objects();
        unsafe {
            let array = of_objects(&strings(&["a", "bc"]));
            assert_eq!(len(array), 2);
            assert_eq!(bytes(&object_at(array, 1)), b"bc");
            assert_eq!(live_objects(), live + 3);
            hex_dec(array);
        }
        assert_eq!(live_objects(), live);
    }

    #[test]
    fn slices_share_the_buffer() {
        let _lock = test_lock();
        let live = live_objects();
        unsafe {
            let array = of_objects(&strings(&["a", "b", "c"]));
            let rest = hex_array_slice(array, 1);
            let last = hex_array_slice(rest, 1);
            assert_eq!((len(rest), len(last)), (2, 1));
            assert_eq!(bytes(&object_at(last, 0)), b"c");
            assert_eq!(owner(last), array);
            assert!(!hex_array_is_unique(rest));
            // The owner lives on until its last slice goes.
            hex_dec(array);
            hex_dec(rest);
            assert_eq!(bytes(&object_at(last, 0)), b"c");
            let copy = hex_array_copy(last);
            assert!(hex_array_is_unique(copy));
            hex_dec(last);
            assert_eq!(bytes(&object_at(copy, 0)), b"c");
            hex_dec(copy);
        }
        assert_eq!(live_objects(), live);
    }

    #[test]
    fn copy_range_and_concat_copy_in_one_step() {
        // T248: the elements are copied, objects with one more reference,
        // and the copies are arrays of their own.
        let _lock = test_lock();
        let live = live_objects();
        unsafe {
            let texts = |array| {
                (0..len(array))
                    .map(|i| bytes(&object_at(array, i)).to_vec())
                    .collect::<Vec<_>>()
            };
            let array = of_objects(&strings(&["a", "b", "c"]));
            let part = hex_array_copy_range(array, 1, 3, 8, true);
            assert_eq!(texts(part), [b"b".to_vec(), b"c".to_vec()]);
            assert!(hex_array_is_unique(part));
            let none = hex_array_copy_range(array, 2, 1, 8, true);
            assert_eq!(len(none), 0);
            let rest = hex_array_slice(array, 1);
            let both = hex_array_concat(rest, part, 8, true);
            assert_eq!(texts(both), [b"b", b"c", b"b", b"c"].map(|t| t.to_vec()));
            for array in [array, part, none, rest] {
                hex_dec(array);
            }
            assert_eq!(texts(both)[3], b"c");
            hex_dec(both);
            // Not objects: four-byte elements, and none at all.
            let ints = hex_array_new(3, 4, false);
            for i in 0..3 {
                (data(ints) as *mut u32).add(i).write(i as u32 + 1);
            }
            let empty = hex_array_new(0, 4, false);
            let twice = hex_array_concat(ints, ints, 4, false);
            let once = hex_array_concat(empty, ints, 4, false);
            let read = |array: *mut Header| {
                (0..len(array) as usize)
                    .map(|i| (data(array) as *const u32).add(i).read())
                    .collect::<Vec<_>>()
            };
            assert_eq!(read(twice), [1, 2, 3, 1, 2, 3]);
            assert_eq!(read(once), [1, 2, 3]);
            let middle = hex_array_copy_range(twice, 2, 4, 4, false);
            assert_eq!(read(middle), [3, 1]);
            let units = hex_array_new(2, 0, false);
            let four = hex_array_concat(units, units, 0, false);
            assert_eq!(len(four), 4);
            for array in [ints, empty, twice, once, middle, units, four] {
                hex_dec(array);
            }
        }
        assert_eq!(live_objects(), live);
    }

    #[test]
    fn remove_and_unshift_change_the_array_in_place() {
        let _lock = test_lock();
        let live = live_objects();
        unsafe {
            let array = of_objects(&strings(&["a", "b", "c"]));
            let texts = |array| {
                (0..len(array))
                    .map(|i| bytes(&object_at(array, i)).to_vec())
                    .collect::<Vec<_>>()
            };
            hex_array_remove(array, 2);
            hex_array_remove(array, 5);
            hex_array_remove(array, -1);
            assert_eq!(texts(array), [b"a".to_vec(), b"b".to_vec()]);
            hex_array_remove(array, 0);
            assert_eq!(texts(array), [b"b".to_vec()]);
            let index = hex_array_unshift_slot(array);
            let z = strings(&["z"])[0];
            (data(array) as *mut *mut Header)
                .add(index as usize)
                .write(z);
            assert_eq!(texts(array), [b"z".to_vec(), b"b".to_vec()]);
            hex_dec(array);
            // Not objects: four-byte elements.
            let ints = hex_array_new(3, 4, false);
            let raw = data(ints) as *mut u32;
            for i in 0..3 {
                raw.add(i).write(i as u32 + 1);
            }
            hex_array_remove(ints, 1);
            assert_eq!((len(ints), raw.read(), raw.add(1).read()), (2, 1, 3));
            hex_array_unshift_slot(ints);
            let raw = data(ints) as *mut u32;
            assert_eq!((len(ints), raw.add(1).read(), raw.add(2).read()), (3, 1, 3));
            hex_dec(ints);
        }
        assert_eq!(live_objects(), live);
    }

    #[test]
    fn push_grows_the_buffer() {
        let _lock = test_lock();
        let live = live_objects();
        unsafe {
            let array = hex_array_new(0, 2, false);
            for n in 0..100u16 {
                let index = hex_array_push_slot(array);
                (data(array) as *mut u16).add(index as usize).write(n * 3);
            }
            assert_eq!(len(array), 100);
            assert_eq!((data(array) as *const u16).add(99).read(), 297);
            let units = hex_array_new(0, 0, false);
            assert_eq!(hex_array_push_slot(units), 0);
            assert_eq!(hex_array_push_slot(units), 1);
            hex_dec(array);
            hex_dec(units);
        }
        assert_eq!(live_objects(), live);
    }

    #[test]
    fn join_and_capacity() {
        let _lock = test_lock();
        let live = live_objects();
        unsafe {
            let array = of_objects(&strings(&["a", "bc", ""]));
            let sep = hex_string_new(", ".as_ptr(), 2);
            let joined = hex_array_join(array, sep);
            assert_eq!(bytes(&joined), b"a, bc, ");
            let empty = hex_array_with_capacity(10, 8, true);
            assert_eq!(len(empty), 0);
            let index = hex_array_push_slot(empty);
            assert_eq!((index, field::<u64>(empty, CAP).read()), (0, 10));
            field::<u64>(empty, LEN).write(0);
            let nothing = hex_array_join(empty, sep);
            assert_eq!(bytes(&nothing), b"");
            for object in [array, sep, joined, empty, nothing] {
                hex_dec(object);
            }
        }
        assert_eq!(live_objects(), live);
    }

    #[test]
    fn index_messages_follow_d7() {
        let _lock = test_lock();
        let text = hex_index_message(5, 3);
        assert_eq!(
            unsafe { bytes(&text) },
            b"index 5 out of bounds for array of length 3"
        );
        unsafe { hex_dec(text) };
    }
}
