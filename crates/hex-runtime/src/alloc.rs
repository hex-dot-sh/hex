//! The memory of heap objects and array buffers (T90, D67): mimalloc
//! (overview, Toolchain: "an allocator such as mimalloc"), linked into the
//! runtime. On binary trees it halves the cycles of the system's
//! allocator. The runtime's own Rust values use it through [`Mimalloc`].

use libmimalloc_sys::{
    mi_free, mi_malloc, mi_malloc_aligned, mi_realloc_aligned, mi_zalloc, mi_zalloc_aligned,
};
use std::alloc::{GlobalAlloc, Layout};
use std::sync::atomic::{AtomicUsize, Ordering};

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

/// [`object`] without zeroing the bytes (T452): for an object whose every
/// byte past its header the caller writes before anything reads it, as
/// compiled code writes a constructor's tag and fields and the runtime a
/// string's length and text. Zeroing was about a tenth of the
/// instructions of making a record.
///
/// # Safety
///
/// `size` must not be zero, and the caller must write the bytes it reads.
#[inline(always)]
pub unsafe fn object_unzeroed(size: usize) -> *mut u8 {
    crate::prof::allocated(size);
    let memory = mi_malloc(size) as *mut u8;
    if memory.is_null() {
        crate::panic::panic_message("out of memory", None);
    }
    memory
}

/// Below this many bytes an allocation is not compared with the
/// machine's memory: one comparison with a constant on the common path.
const LARGE: usize = 1 << 30;

/// Panics with `out of memory` for one allocation of more bytes than the
/// machine has (B6, D332). mimalloc asks the system for a huge block with
/// `MAP_NORESERVE` where it overcommits (Linux by default, macOS), so a
/// block of 100 TB is given, pages come one by one as they are written,
/// and `String.repeat`, `padStart` or `Array.make` wrote until the system
/// killed the process instead of failing as D214 says.
///
/// Called where a size can come from a program's own number: [`buffer`]
/// (arrays, `bytes`), a string the runtime sizes before writing it
/// (`string::new_uninit`) and an arena's large block. Not in [`object`],
/// whose sizes are the compiler's own, so that path keeps its
/// instructions.
#[inline(always)]
pub fn refuse_past_memory(size: usize) {
    if size > LARGE && size > memory() {
        crate::panic::panic_message("out of memory", None);
    }
}

/// The bytes of physical memory, read once; unknown is no limit.
#[cold]
#[inline(never)]
fn memory() -> usize {
    static MEMORY: AtomicUsize = AtomicUsize::new(0);
    let known = MEMORY.load(Ordering::Relaxed);
    if known != 0 {
        return known;
    }
    #[cfg(windows)]
    let total = crate::windows::memory().unwrap_or(usize::MAX);
    #[cfg(unix)]
    let total = physical();
    MEMORY.store(total, Ordering::Relaxed);
    total
}

#[cfg(unix)]
fn physical() -> usize {
    // SAFETY: `sysconf` only reads.
    let (pages, page) = unsafe {
        (
            libc::sysconf(libc::_SC_PHYS_PAGES),
            libc::sysconf(libc::_SC_PAGESIZE),
        )
    };
    match (usize::try_from(pages), usize::try_from(page)) {
        (Ok(pages), Ok(page)) if pages > 0 && page > 0 => pages.saturating_mul(page),
        _ => usize::MAX,
    }
}

/// A slab of `size` bytes at a multiple of `size`, for
/// [`crate::pool`]; it may hold anything.
pub fn slab(size: usize) -> *mut u8 {
    // SAFETY: a size that is a power of two, and not zero.
    let memory = unsafe { mi_malloc_aligned(size, size) } as *mut u8;
    if memory.is_null() {
        crate::panic::panic_message("out of memory", None);
    }
    memory
}

/// Gives back what [`slab`] gave.
///
/// # Safety
///
/// `memory` must come from [`slab`], and not be used again.
pub unsafe fn free_slab(memory: *mut u8) {
    mi_free(memory.cast());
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
    some_buffer(size, mi_zalloc_aligned)
}

/// [`buffer`] without zeroing the bytes: for elements that are written
/// before the array's length takes them in.
///
/// # Safety
///
/// What it gives holds nothing that may be read.
pub unsafe fn raw_buffer(size: usize) -> *mut u8 {
    some_buffer(size, mi_malloc_aligned)
}

unsafe fn some_buffer(
    size: usize,
    allocate: unsafe extern "C" fn(usize, usize) -> *mut std::ffi::c_void,
) -> *mut u8 {
    if size == 0 {
        return std::ptr::null_mut();
    }
    refuse_past_memory(size);
    crate::prof::allocated(size);
    let memory = allocate(size, BUFFER_ALIGN) as *mut u8;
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

/// mimalloc as the allocator of Rust code: of the runtime in a program
/// (T459, D365), set by the package in `archive/`, and of `hex` itself
/// (D402).
pub struct Mimalloc;

// SAFETY: mimalloc gives memory of the size and alignment asked for, or
// null, and frees what it gave.
unsafe impl GlobalAlloc for Mimalloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: a size and a power-of-two alignment from `Layout`.
        unsafe { mi_malloc_aligned(layout.size(), layout.align()).cast() }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        // SAFETY: as in `alloc`.
        unsafe { mi_zalloc_aligned(layout.size(), layout.align()).cast() }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, _layout: Layout) {
        // SAFETY: `ptr` came from this allocator.
        unsafe { mi_free(ptr.cast()) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        // SAFETY: `ptr` came from this allocator with `layout`'s alignment.
        unsafe { mi_realloc_aligned(ptr.cast(), new_size, layout.align()).cast() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_machines_memory_is_known_and_below_it_is_allowed() {
        // D332: the limit is the physical memory, read once; a large but
        // ordinary size passes.
        let total = memory();
        assert!(total > LARGE, "{total}");
        assert_eq!(memory(), total);
        refuse_past_memory(LARGE + 1);
        refuse_past_memory(16);
    }
}
