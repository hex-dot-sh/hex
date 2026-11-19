//! Code generation: the typed AST is lowered to a monomorphic IR with
//! explicit reference counting ([`lower`], [`rc`]), which a backend turns
//! into machine code through Cranelift (T36), or, for `--release`, through
//! LLVM (module `llvm`, with the `llvm` feature; D60, T92).
//! Cranelift builds keep what they compiled in a [`cache::Cache`] (T95).
//! M1: plain reference counting (no Perceus yet); see docs/roadmap.md.

pub mod backend;
pub mod cache;
pub mod chunks;
pub mod escape;
pub mod ir;
#[cfg(feature = "llvm")]
pub mod llvm;
pub mod lower;
pub mod rc;
pub mod target;

pub use lower::{lower, lower_tests};
