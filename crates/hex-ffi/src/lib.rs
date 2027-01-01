//! The Rust side of the Hex bridge.
//!
//! `#[export]` on a public function builds a C entry Hex can call. The Hex
//! name is lower camel case (`resize_image` becomes `resizeImage`). The
//! symbol is `hex_export_<crate>_resizeImage`: `<crate>` is this package's
//! Cargo name, with every character that is not a letter or digit written
//! as `_`.
//!
//! `String`, `&str`, `Vec<T>`, `Option<T>`, `Result<T, E>`, `&[u8]`,
//! [`Bytes`], and the integer and float types cross the boundary. Strings
//! and arrays are copied. `&str` and `&[u8]` are borrowed, and [`Bytes`]
//! is returned without copying its buffer.
//! `#[record]` and `#[variant]` become Hex records and variants.
//! `#[opaque]` is a value Hex cannot look inside; its Rust `Drop` runs
//! when the last Hex holder is released. Rust borrows it back as `&T`.
//! Argument objects stay with the caller; the caller owns the returned
//! object.

mod value;

pub use hex_ffi_macros::{export, opaque, record, variant};
/// What the code of the macros calls, and nothing else should.
#[doc(hidden)]
pub use value::{
    alloc_heap_tagged, alloc_tagged, bytes_of, bytes_shape, came_back, drop_guarded, field_mode,
    guard, guard_blocking, placeholder, read_field, read_ptr, ready, release, shape, str_of,
    tag_of, write_field, write_ptr, DropFn, Header,
};
pub use value::{Bytes, HexOpaque, HexValue};

/// What the code of the macros takes from Rust's own library. They write it
/// into the user's crate, where a bare name, and `std` too, may be something
/// of that crate (D489).
#[doc(hidden)]
pub mod rt {
    pub use std::boxed::Box;
    pub use std::marker::{Send, Sync};
    pub use std::mem::{zeroed, MaybeUninit};
    pub use std::option::Option;
    pub use std::primitive::{bool, str, u64, u8, usize};
    pub use std::ptr::{null_mut, read_unaligned, write, write_unaligned};
    pub use std::{compile_error, panic, unreachable};
}

/// A function that Hex calls with 128-bit numbers, passed as LLVM and
/// Cranelift pass them: in pairs of registers. The C convention of Windows
/// passes them through memory, so there it has the System V one, and the
/// compiler calls it with that (D398).
#[doc(hidden)]
#[macro_export]
macro_rules! wide_abi {
    ($(#[$m:meta])* pub extern "C" fn $($rest:tt)*) => {
        #[cfg(not(windows))]
        $(#[$m])* pub extern "C" fn $($rest)*
        #[cfg(windows)]
        $(#[$m])* pub extern "sysv64" fn $($rest)*
    };
    ($(#[$m:meta])* pub unsafe extern "C" fn $($rest:tt)*) => {
        #[cfg(not(windows))]
        $(#[$m])* pub unsafe extern "C" fn $($rest)*
        #[cfg(windows)]
        $(#[$m])* pub unsafe extern "sysv64" fn $($rest)*
    };
}
