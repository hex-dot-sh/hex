//! Code generation: the typed AST is lowered to a monomorphic IR with
//! explicit reference counting ([`lower`], [`rc`]), which a backend turns
//! into machine code through Cranelift (T36), or, for `--release`, through
//! LLVM (module `llvm`, with the `llvm` feature; D60, T92).
//! Cranelift builds keep what they compiled in a [`cache::Cache`] (T95).
//! A `--release` build first puts small functions and closures in place of
//! their calls ([`inline`], T200), then removes the bounds checks that
//! cannot fail ([`checks`], T203).
//! It compiles a large program in several units at the same time, and keeps
//! them in a cache too ([`units`], D383).
//! M1: plain reference counting (no Perceus yet); see docs/roadmap.md.

pub mod backend;
pub mod cache;
pub mod checks;
pub mod chunks;
pub mod cover;
pub mod escape;
pub mod inline;
pub mod ir;
mod json;
mod key;
#[cfg(feature = "llvm")]
pub mod llvm;
pub mod lower;
pub mod once;
pub mod order;
pub mod parts;
pub mod rc;
pub mod recount;
pub mod spot;
pub mod target;
pub mod threads;
pub mod unique;
pub mod units;
mod wide;

pub use lower::{lower, lower_release, lower_tests, lower_tests_with};
