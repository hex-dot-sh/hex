//! Type checker for Hex: Hindley-Milner inference, records, variants,
//! exhaustive switch, option/result, `?`, `return`, `let mut`, modules and `pub`.
//! Spec: docs/spec/reference.md, sections 4–11.

pub mod check;
mod escape;
mod exhaustive;
mod literal;
pub mod resolve;
mod suggest;
pub mod types;

pub use check::{check, Checked};
pub use resolve::{resolve, Def, DefId, DefKind, Resolution};
pub use types::{
    CtorPayload, CtorType, DeclBody, FieldType, Printer, Scheme, Trait, Traits, TyCon, TyVar, Type,
    TypeDecl,
};
