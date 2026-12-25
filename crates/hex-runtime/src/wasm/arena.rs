//! Arenas in the browser: there are none. An arena only makes allocating
//! faster, and its code would be a large part of a small program, so
//! `Arena.scope(f)` runs `f` with the heap.

use crate::object::{hex_inc, DropFn, Header};

/// An arena, which never exists here.
pub enum Arena {}

impl Arena {
    /// # Safety
    ///
    /// None: there is no arena to call it on.
    pub unsafe fn alloc(&mut self, _size: u64, _drop: Option<DropFn>) -> *mut Header {
        match *self {}
    }

    /// # Safety
    ///
    /// None: there is no arena to call it on.
    pub unsafe fn alloc_unzeroed(&mut self, _size: u64, _drop: Option<DropFn>) -> *mut Header {
        match *self {}
    }
}

/// The innermost arena: none.
#[inline(always)]
pub fn current() -> Option<*mut Arena> {
    None
}

/// The tag of the innermost arena: 0, that of none.
#[inline(always)]
pub fn current_tag() -> u64 {
    0
}

/// Never called: no object is in an arena.
///
/// # Safety
///
/// None.
#[inline(always)]
pub unsafe fn released(_object: *mut Header) {}

/// A new reference to `object`, which is in no arena.
///
/// # Safety
///
/// `object` must be a live object.
#[inline]
pub unsafe fn out_of_arenas(object: *mut Header) -> *mut Header {
    hex_inc(object);
    object
}

/// A new reference to `value`, which is in no arena. The drop functions of
/// compiled code name it for a copy out of an arena, which never happens.
///
/// # Safety
///
/// `field` must be a live object.
#[no_mangle]
pub unsafe extern "C" fn hex_promote_field(field: *mut Header) -> *mut Header {
    hex_inc(field);
    field
}

/// What the box `object` may hold of `value`: a new reference to it.
///
/// # Safety
///
/// `value` must be a live object.
#[no_mangle]
pub unsafe extern "C" fn hex_arena_keep(_object: *mut Header, value: *mut Header) -> *mut Header {
    hex_inc(value);
    value
}

/// `Arena.scope` starting: a guard that holds nothing, a value that is no
/// object (D131).
#[no_mangle]
pub extern "C" fn hex_arena_enter() -> *mut Header {
    crate::string::inline(b"")
}

/// `Arena.scope` ending with `result`, which it takes over.
#[no_mangle]
pub extern "C" fn hex_arena_leave(_guard: *mut Header, result: *mut Header) -> *mut Header {
    result
}
