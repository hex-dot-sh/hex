//! The compiler's side of `Query` (stdlib §6; D102, D137, D140). It uses
//! only the reflection layer (`crate::reflect`, D112), and writes SQL for
//! each dialect behind one interface ([`dialect::Dialect`]), so the
//! checker and the code generator know no SQL.
//!
//! T179 brings the tables: `@deriving(Query.Table)` ([`table`]) checks a
//! record and describes its table ([`Table`]), which the dialects write as
//! DDL ([`dialect::create_table`]). The translation of the lambdas of
//! `Query.*` comes with T180.

pub mod dialect;
pub mod table;

pub use table::{Column, ColumnKind, Literal, Reference, Table};
