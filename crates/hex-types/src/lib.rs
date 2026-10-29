//! Type checker for Hex: Hindley-Milner inference, records, variants,
//! exhaustive switch, option/result, `?`, `return`, `let mut`, modules and `pub`.
//! Spec: docs/spec/reference.md, sections 4–11.

pub mod check;
mod escape;
mod exhaustive;
mod literal;
pub mod loader;
pub mod resolve;
mod suggest;
pub mod types;

pub use check::{check, Checked};
pub use loader::{DirLoader, Loader, MemoryLoader, NoFiles};
pub use resolve::{resolve, resolve_program, Def, DefId, DefKind, LoadedFile, Members, Resolution};
pub use types::{
    CtorPayload, CtorType, DeclBody, FieldType, Printer, Scheme, Trait, Traits, TyCon, TyVar, Type,
    TypeDecl,
};
