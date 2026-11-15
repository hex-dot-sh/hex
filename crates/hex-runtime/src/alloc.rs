//! The memory of heap objects and array buffers (T90, D67): mimalloc
//! (overview, Toolchain: "an allocator such as mimalloc"), linked into the
//! runtime. On binary trees it halves the cycles of the system's
//! allocator. The runtime's own Rust values still use the system's.

use libmimalloc_sys::{mi_free, mi_zalloc, mi_zalloc_aligned};

/// The alignment of an array's buffer, enough for any element.
pub const BUFFER_ALIGN: usize = 16;

/// `size` zeroed bytes for an object, aligned for any value (mimalloc
/// aligns to 16); panics with `out of memory` when there are none.
///
/// # Safety
///
/// `size` must not be zero.
#[inline(always)]
pub unsafe fn object(size: usize) -> *mut u8 {
    crate::prof::allocated(size);
    let memory = mi_zalloc(size) as *mut u8;
    if memory.is_null() {
        crate::panic::panic_message("out of memory", None);
    }
    memory
}

/// Gives back what [`object`] gave.
///
/// # Safety
///
/// `memory` must come from [`object`], and not be used again.
#[inline(always)]
pub unsafe fn free_object(memory: *mut u8) {
    mi_free(memory.cast());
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
    crate::prof::allocated(size);
    let memory = mi_zalloc_aligned(size, BUFFER_ALIGN) as *mut u8;
    if memory.is_null() {
        crate::panic::panic_message("out of memory", None);
    }
    memory
}

/// Gives back what [`buffer`] gave.
///
/// # Safety
///
/// `memory` must come from [`buffer`], not null, and not be used again.
pub unsafe fn free_buffer(memory: *mut u8) {
    mi_free(memory.cast());
}
