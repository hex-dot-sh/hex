//! The memory of heap objects and array buffers in the browser: Rust's
//! allocator for WebAssembly, which must be told the size of what it
//! frees, so each block starts with it.

use std::alloc::{alloc, alloc_zeroed, dealloc, Layout};

use crate::object::ALIGN;

/// The alignment of an array's buffer, enough for any element. Rust's
/// allocator for WebAssembly gives this much at once, and looks longer for
/// more.
pub const BUFFER_ALIGN: usize = 8;

/// A block of `size` bytes after `align` bytes that hold its own size;
/// panics with `out of memory` when there is none.
#[inline]
unsafe fn block(size: usize, align: usize, zeroed: bool) -> *mut u8 {
    let layout = size
        .checked_add(align)
        .and_then(|whole| Layout::from_size_align(whole, align).ok());
    let memory = match layout {
        Some(layout) if zeroed => alloc_zeroed(layout),
        Some(layout) => alloc(layout),
        None => std::ptr::null_mut(),
    };
    if memory.is_null() {
        crate::panic::panic_message("out of memory", None);
    }
    memory.cast::<usize>().write(size + align);
    memory.add(align)
}

/// Gives back what [`block`] gave with the same `align`.
#[inline]
unsafe fn free(memory: *mut u8, align: usize) {
    let memory = memory.sub(align);
    let whole = memory.cast::<usize>().read();
    dealloc(memory, Layout::from_size_align_unchecked(whole, align));
}

/// `size` zeroed bytes for an object; panics with `out of memory` when
/// there are none.
///
/// # Safety
///
/// `size` must not be zero.
pub unsafe fn object(size: usize) -> *mut u8 {
    block(size, ALIGN, true)
}

/// [`object`] without zeroing the bytes (T452).
///
/// # Safety
///
/// `size` must not be zero, and the caller must write the bytes it reads.
pub unsafe fn object_unzeroed(size: usize) -> *mut u8 {
    block(size, ALIGN, false)
}

/// Nothing to refuse here: a block the memory cannot hold is not given.
#[inline(always)]
pub fn refuse_past_memory(_size: usize) {}

/// Gives back what [`object`] gave.
///
/// # Safety
///
/// `memory` must come from [`object`], and not be used again.
pub unsafe fn free_object(memory: *mut u8) {
    free(memory, ALIGN);
}

/// `size` zeroed bytes for an array's elements; null for none.
///
/// # Safety
///
/// None beyond the use of what it gives.
pub unsafe fn buffer(size: usize) -> *mut u8 {
    if size == 0 {
        return std::ptr::null_mut();
    }
    block(size, BUFFER_ALIGN, true)
}

/// Gives back what [`buffer`] gave.
///
/// # Safety
///
/// `memory` must come from [`buffer`], not null, and not be used again.
pub unsafe fn free_buffer(memory: *mut u8) {
    free(memory, BUFFER_ALIGN);
}
