//! Lexer, parser and AST for Hex.
//! Spec: docs/spec/reference.md, sections 1–9.
//! M1: start with the lexer (section 1 and 2), then the parser.

pub mod diagnostic;
pub mod lexer;
pub mod source;
pub mod token;

pub use diagnostic::{Diagnostic, Label, Severity};
pub use lexer::{lex, unquote, Lexed};
pub use source::{LineCol, SourceFile, Span};
pub use token::{Comment, CommentKind, FloatSuffix, IntSuffix, Token, TokenKind};
