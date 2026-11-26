//! The compiler's side of `Query` (stdlib §6; D102, D137, D140). It uses
//! only the reflection layer (`crate::reflect`, D112), and writes SQL for
//! each dialect behind one interface ([`dialect::Dialect`]), so the
//! checker and the code generator know no SQL.
//!
//! T179 brings the tables: `@deriving(Query.Table)` ([`table`]) checks a
//! record and describes its table ([`Table`]), which the dialects write as
//! DDL ([`dialect::create_table`]), with its indexes and unique keys
//! over several columns (T241).
//!
//! T180 brings the queries: the reflection layer reads a chain of
//! `Query.*` calls as a tree (tier 4), [`lambdas`] translates it to a
//! [`Query`] without a dialect ([`tree`]) when checking types, and
//! [`sql::write`] writes its SQL for each dialect when the program is
//! built.

pub mod dialect;
pub mod lambdas;
pub mod migrate;
pub mod sql;
pub mod table;
pub mod tree;

pub use table::{Column, ColumnKind, Index, Literal, Reference, Table};
pub use tree::Query;
