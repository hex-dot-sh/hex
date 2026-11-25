//! The code generator's side of `Query` (T180, D140 point 5). It knows no
//! SQL: the checker read each chain of `Query.*` calls into a query
//! without a dialect (`Checked::queries`), and the dialects of
//! `hex_types::query` write its text. Here:
//!
//! - a chain is built as its number and the values of its parameters,
//!   which the program computes where the chain is written; its lambdas
//!   are never lowered;
//! - `Query.sqlOf(db, id, first)` is a function per dialect, chosen by the
//!   type of `db` (`Sql.t<Postgres.dialect>`), which gives the text of
//!   query `id`; its body is written once every function is lowered,
//!   with the text of each query in that dialect, so a query the dialect
//!   cannot write is an error that names the dialect;
//! - `Query.rowsOf(rs)` reads each row by position into its type: the
//!   columns of a query are the leaves of its row, in order.

use std::collections::HashMap;

use hex_syntax::ast::{Expr, ExprKind, Path};
use hex_syntax::{Diagnostic, Span};
use hex_types::check::lambdas::QueryUse;
use hex_types::query::dialect::{self, Dialect};
use hex_types::types::Param;
use hex_types::{TyCon, Type};

use super::arrays::I64;
use super::sql::Role;
use super::{Builder, Lowerer};
use crate::ir::{CmpOp, Const, Conv, FuncId, Function, Stmt, Ty, Value, VarId};

/// A dialect the compiler writes queries for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Dialects {
    Postgres,
    Sqlite,
}

impl Dialects {
    fn dialect(self) -> &'static dyn Dialect {
        match self {
            Dialects::Postgres => &dialect::Postgres,
            Dialects::Sqlite => &dialect::Sqlite,
        }
    }
}

impl Lowerer<'_> {
    /// The dialect of the database type `db`, `Sql.t<'d>`.
    fn dialect_of(&self, db: &Type) -> Option<Dialects> {
        let Type::Con(TyCon::Named(_), args) = self.unfold(db) else {
            return None;
        };
        let Some(Type::Con(TyCon::Named(id), _)) = args.first().map(|a| self.unfold(a)) else {
            return None;
        };
        if self.res.def(id).name != "dialect" {
            return None;
        }
        if self.in_stdlib_module(id, "Postgres") {
            Some(Dialects::Postgres)
        } else if self.in_stdlib_module(id, "Sqlite") {
            Some(Dialects::Sqlite)
        } else {
            None
        }
    }

    /// The function giving the SQL of a query in `dialect`; its body is
    /// written by [`Lowerer::write_query_sql`].
    fn query_sql_function(&mut self, dialect: Dialects) -> FuncId {
        if let Some(&(func, _)) = self.query_sql.iter().find(|(_, d)| *d == dialect) {
            return func;
        }
        let func = self.add(Function {
            name: format!("Query.sqlOf({})", dialect.dialect().name()),
            export: None,
            conv: Conv::Hex,
            params: vec![VarId(0), VarId(1)],
            ret: Ty::Obj,
            vars: vec![I64, Ty::Bool],
            body: Vec::new(),
            entry_cleanup: Vec::new(),
            borrowed: Vec::new(),
        });
        self.query_sql.push((func, dialect));
        func
    }

    /// Writes the bodies of the functions of [`Lowerer::query_sql_function`]:
    /// the text of every query in their dialect, found by a binary search
    /// on its number.
    pub(super) fn write_query_sql(&mut self) {
        let checked = self.checked;
        for (func, dialect) in self.query_sql.clone() {
            let d = dialect.dialect();
            let mut texts: Vec<Option<(String, String)>> = Vec::new();
            for info in &checked.queries {
                let rows = hex_types::query::sql::write(d, &info.compiled.rows);
                let first = hex_types::query::sql::write(d, &info.compiled.first);
                match (rows, first) {
                    (Ok(rows), Ok(first)) => texts.push(Some((rows, first))),
                    (Err(e), _) | (_, Err(e)) => {
                        let span = info
                            .places
                            .get(e.at.0 as usize)
                            .copied()
                            .unwrap_or(Span::empty(0));
                        self.diagnostics.push(e.diagnostic(span));
                        texts.push(None);
                    }
                }
            }
            let name = self.program.functions[func.0 as usize].name.clone();
            let mut builder = Builder::new(self, name, HashMap::new());
            builder.vars = vec![I64, Ty::Bool];
            builder.query_texts(&texts, 0, texts.len());
            let (vars, body) = (builder.vars, builder.body);
            let target = &mut self.program.functions[func.0 as usize];
            target.vars = vars;
            target.body = body;
        }
    }
}

impl Builder<'_, '_> {
    /// Returns the text of the query whose number, `VarId(0)`, is in
    /// `from..to`: the one for `first` when `VarId(1)` is set.
    fn query_texts(&mut self, texts: &[Option<(String, String)>], from: usize, to: usize) {
        if to <= from {
            self.leave(Stmt::Unreachable);
            return;
        }
        if to - from == 1 {
            let Some((rows, first)) = &texts[from] else {
                self.leave(Stmt::Unreachable);
                return;
            };
            let (rows, first) = (rows.clone(), first.clone());
            let (then, _) = self.nested(|s| {
                let text = s.text_const(&first);
                s.leave(Stmt::Return(text));
            });
            self.push(Stmt::If {
                cond: VarId(1),
                then,
                else_: Vec::new(),
            });
            let text = self.text_const(&rows);
            self.leave(Stmt::Return(text));
            return;
        }
        let middle = (from + to) / 2;
        let at = self.let_(I64, Value::Const(Const::Int(middle as i128)));
        let below = self.let_(Ty::Bool, Value::Compare(CmpOp::Lt, VarId(0), at));
        let (then, _) = self.nested(|s| s.query_texts(texts, from, middle));
        let (else_, _) = self.nested(|s| s.query_texts(texts, middle, to));
        self.push(Stmt::If {
            cond: below,
            then,
            else_,
        });
        self.leave(Stmt::Unreachable);
    }

    /// The chain of `Query.*` calls `expr`: its number and the values of
    /// its parameters, each written as a `Sql.value`.
    pub(super) fn built_query(&mut self, expr: &Expr, used: &QueryUse) -> VarId {
        let ret = self.type_at(expr.span);
        let mut values = Vec::new();
        for span in &used.params {
            let Some(param) = find(expr, *span) else {
                self.cx.unsupported("this parameter", "T180", *span);
                return self.unit();
            };
            let param = &param;
            let ty = self.type_at(*span);
            if self.cx.is_date(&ty) {
                self.cx
                    .unsupported("a `Date.t` parameter of a query", "T182", *span);
                return self.unit();
            }
            let value = self.expr(param);
            let writer = self.cx.sql_codec(Role::Write, &ty, *span);
            values.push(self.let_(Ty::Obj, Value::Call(writer, vec![value])));
        }
        let (value_t, _) = self.cx.sql_types();
        let params = self.array_of(&value_t, values, expr.span);
        let id = self.let_(I64, Value::Const(Const::Int(used.query as i128)));
        let tag = self.cx.record(&ret).map_or(0, |(tag, _)| tag);
        self.construct_fields(tag, vec![id, params])
    }

    /// Whether `Query.name(values)` runs a query on a database the
    /// compiler knows no dialect for, which is reported here, where the
    /// program runs it (D140 point 5).
    pub(super) fn query_without_dialect(&mut self, name: &str, values: &[&Expr], at: Span) -> bool {
        if !matches!(name, "all" | "first") || values.is_empty() {
            return false;
        }
        let db = self.type_at(values[0].span);
        if self.cx.dialect_of(&db).is_some() {
            return false;
        }
        self.no_dialect(&db, at);
        true
    }

    fn no_dialect(&mut self, db: &Type, at: Span) {
        // The types of the standard library with their module: `Sql.t`.
        let res = self.cx.res;
        let type_name = |id: hex_types::DefId| {
            let def = res.def(id);
            match res.file_modules.get(def.file as usize) {
                Some(module) if res.stdlib_files.contains(&def.file) && !module.is_empty() => {
                    format!("{module}.{}", def.name)
                }
                _ => def.name.clone(),
            }
        };
        let shown = hex_types::Printer::new(&type_name).print(db);
        self.cx.diagnostics.push(
            Diagnostic::error(format!("`Query` cannot run on a `{shown}`"), at)
                .with_label("the compiler knows no dialect of SQL for this database")
                .with_help("run queries on a `Postgres.t` or a `Sqlite.t`, or use `Sql.execute`"),
        );
    }

    /// `Query.sqlOf(db, id, first)`, for the dialect of `db`'s type.
    pub(super) fn query_sql(&mut self, db: &Type, args: &[VarId], at: Span) -> VarId {
        let Some(dialect) = self.cx.dialect_of(db) else {
            self.no_dialect(db, at);
            return self.text_const("");
        };
        let func = self.cx.query_sql_function(dialect);
        self.let_(Ty::Obj, Value::Call(func, vec![args[1], args[2]]))
    }

    /// `Query.rowsOf(rs)`: `Sql.rowsWith(rs, read)` with the reader by
    /// position of the row type, `ret` being `result<array<row>, _>`.
    pub(super) fn query_rows(&mut self, rs: VarId, ret: &Type, at: Span) -> VarId {
        let row = match self.cx.unfold(ret) {
            Type::Con(TyCon::Result, args) => match args.first().map(|a| self.cx.unfold(a)) {
                Some(Type::Con(TyCon::Array, items)) => items[0].clone(),
                _ => Type::Error,
            },
            _ => Type::Error,
        };
        let reader = self.cx.query_reader(&row, at);
        let read = self.closure_of(reader, &[Ty::Obj, Ty::Obj]);
        let (_, error) = self.cx.sql_types();
        let concrete = fun(
            vec![
                Type::Error,
                fun(
                    vec![Type::Error, Type::Error],
                    Type::Con(TyCon::Result, vec![row, error]),
                ),
            ],
            Type::Error,
        );
        let Some(func) = self.cx.stdlib_instance("Sql", "rowsWith", &concrete, at) else {
            self.cx.unsupported("`Sql.rowsWith`", "T180", at);
            return self.unit();
        };
        let ret = self.cx.program.functions[func.0 as usize].ret;
        self.let_(ret, Value::Call(func, vec![rs, read]))
    }

    /// Reads the value of type `ty` from the row `VarId(1)`, from its
    /// column `next` on, as its leaves.
    fn read_by_position(&mut self, ty: &Type, next: &mut usize, path: &str, at: Span) -> VarId {
        let ty = self.cx.unfold(ty);
        if !self.cx.is_date(&ty) {
            if let Type::Tuple(items) = &ty {
                let mut parts = Vec::new();
                for (i, item) in items.iter().enumerate() {
                    parts.push(self.read_by_position(item, next, &join(path, &i.to_string()), at));
                }
                return self.construct_fields(0, parts);
            }
            if let Some((tag, fields)) = self.cx.record(&ty) {
                let mut parts = Vec::new();
                for field in fields {
                    parts.push(self.read_by_position(
                        &field.ty,
                        next,
                        &join(path, &field.name),
                        at,
                    ));
                }
                return self.construct_fields(tag, parts);
            }
        } else {
            self.cx
                .unsupported("reading a `Date.t` from a query", "T182", at);
        }
        let index = self.let_(I64, Value::Const(Const::Int(*next as i128)));
        *next += 1;
        let name = self.text_const(if path.is_empty() { "value" } else { path });
        let concrete = Type::Error;
        let Some(cell_at) = self.cx.stdlib_instance("Query", "cellAt", &concrete, at) else {
            self.cx.unsupported("`Query.cellAt`", "T180", at);
            return self.unit();
        };
        let cell = self.let_(Ty::Obj, Value::Call(cell_at, vec![VarId(1), index, name]));
        let cell = self.ok_or_return(cell, Ty::Obj);
        let reader = self.cx.sql_codec(Role::Read, &ty, at);
        let read = self.let_(Ty::Obj, Value::Call(reader, vec![cell, name]));
        let stored = self.cx.ty(&ty, at);
        self.ok_or_return(read, stored)
    }
}

impl Lowerer<'_> {
    /// `(columns, row) => result<ty, Sql.sqlError>`, reading `ty` by
    /// position, written the first time.
    fn query_reader(&mut self, ty: &Type, at: Span) -> FuncId {
        let key = format!("query reader {ty:?}");
        if let Some(func) = self.wrappers.get(&key) {
            return *func;
        }
        let func = self.add(Function {
            name: format!("Query.readRow({})", self.show(ty)),
            export: None,
            conv: Conv::Hex,
            params: vec![VarId(0), VarId(1)],
            ret: Ty::Obj,
            vars: Vec::new(),
            body: Vec::new(),
            entry_cleanup: Vec::new(),
            borrowed: Vec::new(),
        });
        self.wrappers.insert(key, func);
        let name = self.program.functions[func.0 as usize].name.clone();
        let mut builder = Builder::new(self, name, HashMap::new());
        builder.vars = vec![Ty::Obj, Ty::Obj];
        let mut next = 0;
        let value = builder.read_by_position(ty, &mut next, "", at);
        let ok = builder.construct_fields(0, vec![value]);
        builder.leave(Stmt::Return(ok));
        let (vars, body) = (builder.vars, builder.body);
        let target = &mut self.program.functions[func.0 as usize];
        target.vars = vars;
        target.body = body;
        func
    }

    /// Whether `ty` is `Date.t` of the standard library.
    fn is_date(&self, ty: &Type) -> bool {
        match self.unfold(ty) {
            Type::Con(TyCon::Named(id), _) => {
                self.res.def(id).name == "t" && self.in_stdlib_module(id, "Date")
            }
            _ => false,
        }
    }
}

fn join(path: &str, name: &str) -> String {
    if path.is_empty() {
        name.to_string()
    } else {
        format!("{path}.{name}")
    }
}

/// The expression at `span` inside `expr`: a punned field of a record,
/// `{name}`, is the variable it names.
fn find(expr: &Expr, span: Span) -> Option<Expr> {
    if expr.span == span {
        return Some(expr.clone());
    }
    if let ExprKind::Record { fields, .. } = &expr.kind {
        if let Some(field) = fields
            .iter()
            .find(|f| f.value.is_none() && f.name.span == span)
        {
            return Some(Expr {
                kind: ExprKind::Var(Path {
                    segments: vec![field.name.clone()],
                    span,
                }),
                span,
            });
        }
    }
    hex_types::check::lambdas::children(expr)
        .into_iter()
        .find_map(|child| find(child, span))
}

fn fun(params: Vec<Type>, ret: Type) -> Type {
    Type::Fun(
        params.into_iter().map(Param::positional).collect(),
        Box::new(ret),
    )
}
