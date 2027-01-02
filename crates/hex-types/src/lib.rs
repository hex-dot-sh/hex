//! Type checker for Hex: Hindley-Milner inference, records, variants,
//! exhaustive switch, option/result, `try`, `return`, `let mut`, modules and `pub`.
//! Spec: docs/spec/reference.md, sections 4–11.

pub mod check;
pub mod complete;
mod css;
mod escape;
pub mod examples;
mod exhaustive;
pub mod git;
mod holds;
pub mod ide;
mod literal;
pub mod loader;
pub mod manifest;
pub mod native;
pub mod query;
pub mod recheck;
pub mod reflect;
pub mod registry;
pub mod rename;
pub mod resolve;
pub mod stdlib;
pub mod suggest;
pub mod types;

pub use check::{
    check, check_main, check_trusting, interface, main_at, pairs, Checked, Conversion, Notes,
    Undecided,
};
pub use complete::{complete, signature_help, Completion, ModuleName, SignatureHelp};
pub use ide::{
    analyze, definition, document_symbols, file_symbols, hover, inlay_hints, references,
    type_definition, Analysis, Hover, InlayHint, Place, SourceLoc, Symbol, SymbolKind,
};
pub use loader::{
    is_test_file, module_name, renamed_test_file, renamed_test_help, tested_module, BuiltInName,
    DepRoot, DirLoader, Loader, MemoryLoader, Modules, Mounts, NoFiles, PackageLoader,
};
pub use rename::{meanings, rename_target, renames, Edit, RenameTarget};
pub use resolve::{
    doc_examples, is_bench_name, is_example_name, is_fuzz_name, is_test_name, is_verify_name,
    resolve, resolve_modules, resolve_program, resolve_tests, resolve_tests_with, ClosureMark, Def,
    DefId, DefKind, LoadedFile, Members, ModuleOrigin, ModuleUse, Resolution,
};
pub use types::{
    flag_name, CtorPayload, CtorType, DeclBody, FieldType, FlagField, JsonField, Printer, Scheme,
    SqlField, Trait, Traits, TyCon, TyVar, Type, TypeDecl,
};
