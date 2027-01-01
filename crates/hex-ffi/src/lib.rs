//! The Rust side of the Hex bridge.
//!
//! `#[export]` on a public function builds a C entry Hex can call. The Hex
//! name is lower camel case (`resize_image` becomes `resizeImage`). The
//! symbol is `hex_export_<crate>_resizeImage`: `<crate>` is this package's
//! Cargo name, with every character that is not a letter or digit written
//! as `_`.
//!
//! `String`, `&str`, `Vec<T>`, `Option<T>`, `Result<T, E>`, `&[u8]`,
//! [`Bytes`], `bool` and the integer and float types cross the boundary. Strings
//! and arrays are copied. `&str` and `&[u8]` are borrowed, and [`Bytes`]
//! is returned without copying its buffer.
//! `#[record]` and `#[variant]` become Hex records and variants.
//! `#[opaque]` is a value Hex cannot look inside; its Rust `Drop` runs
//! when the last Hex holder is released. Rust borrows it back as `&T`.
//! A [`Callback<T>`] parameter is a Hex function that Rust keeps and calls.
//! Argument objects stay with the caller; the caller owns the returned
//! object.
//!
//! `#[start]` is for a crate that starts the app on a phone, as SDL does.

mod callback;
#[cfg(target_os = "android")]
mod log;
mod value;

#[cfg(target_os = "android")]
#[doc(hidden)]
pub use log::log_output;

pub use callback::Callback;
pub use hex_ffi_macros::{export, opaque, record, start, variant};
pub use value::{
    alloc_heap_tagged, alloc_tagged, bytes_of, drop_guarded, field_mode, guard, guard_blocking,
    guard_main, placeholder, read_field, read_ptr, release, str_of, tag_of, write_field, write_ptr,
    Bytes, DropFn, Header, HexOpaque, HexValue, OBJECT_ELEM,
};

/// The Hex program, as `#[start]` is given it: the C `main`, with its
/// arguments. It gives the status that the app ends with.
pub type Program = unsafe extern "C" fn(
    argc: std::ffi::c_int,
    argv: *mut *mut std::ffi::c_char,
) -> std::ffi::c_int;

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
