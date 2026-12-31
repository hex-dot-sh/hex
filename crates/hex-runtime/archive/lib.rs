//! `libhex_runtime.a`: the runtime, whose `#[no_mangle]` functions the
//! compiled program calls, with mimalloc as the allocator of the runtime's
//! Rust code (T459, D365): the `Vec`s, `String`s, `Box`es and `Arc`s of the
//! server, the scheduler and the drivers. Hex objects go through mimalloc
//! already (`alloc.rs`). A `[native]` crate linked before the archive may
//! bring an allocator of its own; the linker then takes one for all the
//! Rust code of the program.

#[cfg(not(feature = "asan"))]
use runtime::alloc::Mimalloc;

// Links the runtime in.
pub use runtime;

// Not under AddressSanitizer: it watches the system's allocator (D421).
#[cfg(not(feature = "asan"))]
#[global_allocator]
static GLOBAL: Mimalloc = Mimalloc;
