//! Lexer, parser and AST for Hex.
//! Spec: docs/spec/reference.md, sections 1–9.
//! M1: start with the lexer (section 1 and 2), then the parser.

pub mod diagnostic;
pub mod source;

pub use diagnostic::{Diagnostic, Label, Severity};
pub use source::{LineCol, SourceFile, Span};
