//! `libhex_runtime.a`: the runtime, whose `#[no_mangle]` functions the
//! compiled program calls, with mimalloc as the allocator of the runtime's
//! Rust code (T459, D365): the `Vec`s, `String`s, `Box`es and `Arc`s of the
//! server, the scheduler and the drivers. Hex objects go through mimalloc
//! already (`alloc.rs`). A `[native]` crate linked before the archive may
//! bring an allocator of its own; the linker then takes one for all the
//! Rust code of the program. In the browser, where there is no mimalloc,
//! the allocator is Rust's own for WebAssembly.

// Links the runtime in.
pub use runtime;

#[cfg(not(target_family = "wasm"))]
mod allocator {
    use std::alloc::{GlobalAlloc, Layout};

    use libmimalloc_sys::{mi_free, mi_malloc_aligned, mi_realloc_aligned, mi_zalloc_aligned};

    struct Mimalloc;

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

    #[global_allocator]
    static GLOBAL: Mimalloc = Mimalloc;
}
