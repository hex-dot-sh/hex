//! Type checker for Hex: Hindley-Milner inference, records, variants,
//! exhaustive switch, option/result, `?`, `return`, `let mut`, modules and `pub`.
//! Spec: docs/spec/reference.md, sections 4–11.

pub mod resolve;
mod suggest;

pub use resolve::{resolve, Def, DefId, DefKind, Resolution};
