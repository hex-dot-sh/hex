//! Type checker for Hex: Hindley-Milner inference, records, variants,
//! exhaustive switch, option/result, `?`, `return`, `let mut`, modules and `pub`.
//! Spec: docs/spec/reference.md, sections 4–11.

pub mod check;
mod escape;
mod exhaustive;
pub mod ide;
mod literal;
pub mod loader;
pub mod resolve;
pub mod stdlib;
mod suggest;
pub mod types;

pub use check::{check, check_main, Checked};
pub use ide::{
    analyze, definition, document_symbols, hover, references, type_definition, Analysis, Hover,
    SourceLoc, Symbol, SymbolKind,
};
pub use loader::{DirLoader, Loader, MemoryLoader, NoFiles};
pub use resolve::{
    resolve, resolve_program, ClosureMark, Def, DefId, DefKind, LoadedFile, Members, Resolution,
};
pub use types::{
    flag_name, CtorPayload, CtorType, DeclBody, FieldType, JsonDefault, JsonField, Printer, Scheme,
    Trait, Traits, TyCon, TyVar, Type, TypeDecl,
};
