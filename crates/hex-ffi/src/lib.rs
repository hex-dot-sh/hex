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

mod callback;
mod value;

pub use callback::Callback;
pub use hex_ffi_macros::{export, opaque, record, variant};
pub use value::{
    alloc_heap_tagged, alloc_tagged, bytes_of, drop_guarded, field_mode, guard, guard_blocking,
    placeholder, read_field, read_ptr, release, str_of, tag_of, write_field, write_ptr, Bytes,
    DropFn, Header, HexOpaque, HexValue, OBJECT_ELEM,
};
