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
#[global_allocator]
static GLOBAL: runtime::alloc::Mimalloc = runtime::alloc::Mimalloc;
