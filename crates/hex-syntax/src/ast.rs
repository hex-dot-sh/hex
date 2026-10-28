//! Syntax tree for Hex source files (reference sections 4–9).
//!
//! Every node keeps the span of the source it came from, so later stages can
//! point errors at it.

use crate::source::Span;
use crate::token::{FloatSuffix, IntSuffix};

/// A name as written in the source: `count`, `Some`, `Http`, `'a`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Name {
    pub text: String,
    pub span: Span,
}

/// Names joined by dots: `Float.pi`, `Net.Http`, `json.key`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Path {
    pub segments: Vec<Name>,
    pub span: Span,
}

impl Path {
    pub fn last(&self) -> &Name {
        self.segments
            .last()
            .expect("a path has at least one segment")
    }
}

/// One source file, which is also a module (reference §9).
#[derive(Clone, Debug, PartialEq)]
pub struct SourceModule {
    pub items: Vec<Item>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub decorators: Vec<Decorator>,
    pub visibility: Visibility,
    pub kind: ItemKind,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Visibility {
    /// No marker: this file only.
    Private,
    /// `pub(package)`: any module in the same package.
    Package,
    /// `pub`: any package that depends on this one.
    Public,
}

/// `@deriving(from, json)`, `@json.key("full_name")`, `@noShow`.
#[derive(Clone, Debug, PartialEq)]
pub struct Decorator {
    pub name: Path,
    /// `None` without parentheses, `Some(vec![])` for `@name()`.
    pub args: Option<Vec<Expr>>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ItemKind {
    Let(LetItem),
    Type(TypeItem),
    /// `module Vec = { ... }`
    Module {
        name: Name,
        items: Vec<Item>,
    },
    /// `open Geometry`
    Open(Path),
    /// `include Base`
    Include(Path),
}

/// `let name: t = value`.
#[derive(Clone, Debug, PartialEq)]
pub struct LetItem {
    pub name: Name,
    pub annotation: Option<TypeExpr>,
    pub value: Expr,
}

/// `type name<'a> = definition`, optionally `opaque`.
#[derive(Clone, Debug, PartialEq)]
pub struct TypeItem {
    pub opaque: bool,
    pub name: Name,
    pub params: Vec<Name>,
    pub definition: TypeExpr,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TypeExpr {
    pub kind: TypeExprKind,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TypeExprKind {
    /// `int`, `Error.t`, `result<int, string>`.
    Named { path: Path, args: Vec<TypeExpr> },
    /// `'a`
    Var(Name),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ExprKind {
    /// `42`, `0xff`, `7i32`. `digits` is the source text without the
    /// suffix; its value is checked against its type later.
    Int {
        digits: String,
        suffix: Option<IntSuffix>,
    },
    /// `3.14`, `1e9`, `1.5f32`, with `digits` as for `Int`.
    Float {
        digits: String,
        suffix: Option<FloatSuffix>,
    },
    String(String),
    Char(char),
    Bool(bool),
    /// `()`
    Unit,
    /// A value, possibly inside modules: `x`, `Float.pi`.
    Var(Path),
    /// A variant constructor, possibly inside modules: `None`, `Http.Get`.
    Constructor(Path),
}
