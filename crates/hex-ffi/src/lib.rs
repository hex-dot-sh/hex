//! The Rust side of the Hex bridge.
//!
//! `#[export]` on a public function builds a C entry Hex can call. The Hex
//! name is lower camel case (`resize_image` becomes `resizeImage`). The
//! symbol is `hex_export_<crate>_resizeImage`: `<crate>` is this package's
//! Cargo name, with every character that is not a letter or digit written
//! as `_`.
//!
//! `String`, `&str`, `Vec<T>`, `Option<T>`, `Result<T, E>`, and the integer
//! and float types cross the boundary. Strings and arrays are copied.
//! Argument objects stay with the caller; the caller owns the returned
//! object.

mod value;

pub use hex_ffi_macros::export;
pub use value::{release, Header, HexValue};
