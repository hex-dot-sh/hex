//! Code generation: the typed AST is lowered to a monomorphic IR with
//! explicit reference counting ([`lower`], [`rc`]), which a backend turns
//! into machine code through Cranelift (T36).
//! M1: plain reference counting (no Perceus yet); see docs/roadmap.md.

pub mod backend;
pub mod escape;
pub mod ir;
pub mod lower;
pub mod rc;

pub use lower::{lower, lower_tests};
