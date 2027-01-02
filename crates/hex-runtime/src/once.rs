//! Values computed once per process (T261, D295): a call to a pure
//! function with constant arguments, such as `Html.css` of a record
//! literal, is computed the first time it is reached and kept in a slot,
//! which the compiler numbers (the `once` pass of `hex-codegen`). The value
//! is immortal, as a top-level value is (T88), so every task reads it
//! without counting it.
//!
//! A value that reaches more than [`LIMIT`] objects is not kept: making it
//! immortal would visit them all, and keep them until the program ends.
//! Its slot says so, and the call is computed each time it is reached, as
//! it was before.
//!
//! Two tasks may reach an empty slot at once and both compute the value:
//! the first to store it wins, and the other value, immortal already, is
//! kept until the program ends. A value of a request's arena is copied out
//! of it first, as the arena goes with the request.

use std::ptr::null_mut;

use crate::object::{hex_dec, hex_immortal, Header};
use crate::sync::atomic::{AtomicPtr, Ordering};
use crate::sync::{no_pointers, statics};

/// Slots in each chunk, which is made when a slot in it is first filled.
const CHUNK: usize = if cfg!(feature = "loom") { 2 } else { 256 };
/// Chunks: 1,048,576 slots in all. A value whose slot is past them is
/// computed each time it is reached.
const CHUNKS: usize = if cfg!(feature = "loom") { 2 } else { 4096 };

/// The most objects a value kept may reach.
pub const LIMIT: usize = 1024;

/// What a slot holds when its value is not kept: no object is there.
fn never() -> *mut Header {
    std::ptr::without_provenance_mut(16)
}

type Slots = [AtomicPtr<Header>; CHUNK];

statics! {
    static TABLE: [AtomicPtr<Slots>; CHUNKS] = no_pointers!(CHUNKS);
}

/// Slot `id`, made with its chunk when `make` says so; `None` past the
/// table, or when its chunk is not made yet and `make` does not say so.
fn slot(id: i64, make: bool) -> Option<&'static AtomicPtr<Header>> {
    let id = usize::try_from(id).ok()?;
    let chunk = TABLE.get(id / CHUNK)?;
    let mut slots = chunk.load(Ordering::Acquire);
    if slots.is_null() {
        if !make {
            return None;
        }
        let new = Box::into_raw(Box::new(no_pointers!(CHUNK)));
        slots = match chunk.compare_exchange(null_mut(), new, Ordering::AcqRel, Ordering::Acquire) {
            Ok(_) => new,
            Err(other) => {
                // SAFETY: `new` was never shared.
                drop(unsafe { Box::from_raw(new) });
                other
            }
        };
    }
    // SAFETY: a chunk, once made, is never freed.
    Some(unsafe { &(*slots)[id % CHUNK] })
}

/// Whether slot `id` holds its value.
#[no_mangle]
pub extern "C" fn hex_once_ready(id: i64) -> bool {
    slot(id, false).is_some_and(|s| {
        let value = s.load(Ordering::Acquire);
        !value.is_null() && value != never()
    })
}

/// The value in slot `id`, which [`hex_once_ready`] said is there:
/// immortal, so the reference given needs no counting.
#[no_mangle]
pub extern "C" fn hex_once_get(id: i64) -> *mut Header {
    slot(id, false).map_or(null_mut(), |s| s.load(Ordering::Acquire))
}

/// Keeps `value`, which it takes over, in slot `id`, and gives what the
/// slot then holds: `value`, out of any arena and immortal, or the value
/// another task stored first.
///
/// # Safety
///
/// `value` must be a live object, or a short string, that no other task
/// can reach.
#[no_mangle]
pub unsafe extern "C" fn hex_once_put(id: i64, value: *mut Header) -> *mut Header {
    // Nothing to keep: an empty slot looks the same.
    if value.is_null() {
        return value;
    }
    let Some(slot) = slot(id, true) else {
        return value;
    };
    if slot.load(Ordering::Acquire) == never() {
        return value;
    }
    let kept = if crate::string::is_inline(value) {
        value
    } else if !crate::object::reaches_at_most(value, LIMIT) {
        let _ = slot.compare_exchange(null_mut(), never(), Ordering::AcqRel, Ordering::Acquire);
        return value;
    } else {
        let kept = crate::arena::out_of_arenas(value);
        hex_dec(value);
        hex_immortal(kept);
        kept
    };
    match slot.compare_exchange(null_mut(), kept, Ordering::AcqRel, Ordering::Acquire) {
        Ok(_) => kept,
        // Another task stored it first; `never` cannot be there, as the
        // value it computed was the same.
        Err(first) => first,
    }
}

#[cfg(all(test, feature = "loom"))]
#[path = "models/once.rs"]
mod models;

#[cfg(all(test, not(feature = "loom")))]
mod tests {
    use super::*;

    #[test]
    fn a_slot_keeps_the_first_value() {
        // Slots far from those a test program numbers.
        let id = 1_000_000;
        assert!(!hex_once_ready(id));
        // Short strings: nothing to count.
        let a = crate::string::inline_word(b"a").unwrap() as *mut Header;
        let b = crate::string::inline_word(b"b").unwrap() as *mut Header;
        unsafe {
            assert_eq!(hex_once_put(id, a), a);
            assert!(hex_once_ready(id));
            assert_eq!(hex_once_get(id), a);
            assert_eq!(hex_once_put(id, b), a);
            // Past the table: given back, never kept.
            assert_eq!(hex_once_put(i64::MAX, b), b);
            assert_eq!(hex_once_put(-1, b), b);
        }
        assert!(!hex_once_ready(i64::MAX));
        assert!(!hex_once_ready(-1));
    }
}
