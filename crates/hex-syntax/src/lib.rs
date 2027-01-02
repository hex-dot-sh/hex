//! Lexer, parser and AST for Hex.
//! Spec: docs/spec/reference.md, sections 1–9.

pub mod ast;
pub mod diagnostic;
pub mod fast;
pub mod format;
pub mod lexer;
pub mod parser;
pub mod print;
pub mod source;
pub mod token;

pub use diagnostic::{Diagnostic, Fix, Label, Severity};
pub use lexer::{lex, unquote, Lexed};
pub use parser::{parse, Parsed};
pub use source::{LineCol, SourceFile, Span};
pub use token::{
    doc_lines, doc_text, Comment, CommentKind, FloatSuffix, IntSuffix, Token, TokenKind,
};
