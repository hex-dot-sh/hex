//! The code generator's side of `Query` (T180, D140 point 5). It knows no
//! SQL: the checker read each chain of `Query.*` calls into a query
//! without a dialect (`Checked::queries`), and the dialects of
//! `hex_types::query` write its text. Here:
//!
//! - a chain is built as its number and the values of its parameters,
//!   which the program computes where the chain is written; its lambdas
//!   are never lowered;
//! - `Query.sqlOf(db, id, mode)` is a function per dialect, chosen by the
//!   type of `db` (`Sql.t<Postgres.dialect>`), which gives the text of
//!   query `id` for `all`, `first` or `run` (T182); its body is written
//!   once every function is lowered,
//!   with the text of each query in that dialect, so a query the dialect
//!   cannot write is an error that names the dialect;
//! - `Query.rowsOf(rs)` reads each row by position into its type: the
//!   columns of a query are the leaves of its row, in order;
//! - a parameter may be a field of a value the program computes, as each
//!   column of a row to insert is (T182), and a `Date.t` is written and
//!   read by `Query.ofDate` and `Query.dateAt`;
//! - a chain built on a query value (T181) holds that value's number and
//!   parameters as frames, whose texts `Query.textOf` puts together when
//!   it runs; each query then also has a text as a select inside another
//!   (mode 3);
//! - an `option` of a record, the row `Query.find` looked up (T181), is
//!   read as `None` when its first column is NULL.

use std::collections::HashMap;

use hex_syntax::ast::{Expr, ExprKind, Path};
use hex_syntax::{Diagnostic, Span};
use hex_types::check::lambdas::QueryUse;
use hex_types::query::dialect::{self, Dialect};
use hex_types::types::Param;
use hex_types::{TyCon, Type};

use super::arrays::I64;
use super::sql::Role;
use super::{slots, Builder, Lowerer};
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
            vars: vec![I64, I64],
            body: Vec::new(),
            entry_cleanup: Vec::new(),
            parts: Vec::new(),
            borrowed: Vec::new(),
            boxes: Vec::new(),
        });
        self.query_sql.push((func, dialect));
        func
    }

    /// Writes the bodies of the functions of [`Lowerer::query_sql_function`]:
    /// the texts of every query in their dialect, for `all`, `first` and
    /// `run`, found by a binary search on its number.
    pub(super) fn write_query_sql(&mut self) {
        let checked = self.checked;
        // A query inside one built on a query value needs its text as a
        // select inside (T181), when the program builds any.
        let inside = (checked.queries.iter())
            .any(|info| hex_types::query::sql::is_built_on_value(&info.compiled.rows));
        for (func, dialect) in self.query_sql.clone() {
            let d = dialect.dialect();
            let mut texts: Vec<Option<[String; 4]>> = Vec::new();
            for info in &checked.queries {
                let c = &info.compiled;
                let write = |q| hex_types::query::sql::write(d, q);
                let inner = if inside {
                    hex_types::query::sql::write_inner(d, &c.rows)
                } else {
                    write(&c.rows)
                };
                match (write(&c.rows), write(&c.first), write(&c.run), inner) {
                    (Ok(rows), Ok(first), Ok(run), Ok(inner)) => {
                        texts.push(Some([rows, first, run, inner]))
                    }
                    (Err(e), _, _, _)
                    | (_, Err(e), _, _)
                    | (_, _, Err(e), _)
                    | (_, _, _, Err(e)) => {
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
            builder.vars = vec![I64, I64];
            builder.query_texts(&texts, 0, texts.len());
            let (vars, body) = builder.into_parts();
            let target = &mut self.program.functions[func.0 as usize];
            target.vars = vars;
            target.body = body;
        }
    }
}

impl Builder<'_, '_> {
    /// Returns the text of the query whose number, `VarId(0)`, is in
    /// `from..to`, for the mode `VarId(1)`: 0 for `all`, 1 for `first`, 2
    /// for `run`, 3 inside another (T181).
    fn query_texts(&mut self, texts: &[Option<[String; 4]>], from: usize, to: usize) {
        if to <= from {
            self.leave(Stmt::Unreachable);
            return;
        }
        if to - from == 1 {
            let Some(written) = &texts[from] else {
                self.leave(Stmt::Unreachable);
                return;
            };
            let [rows, first, run, inner] = written.clone();
            for (mode, text) in [(1, first), (2, run), (3, inner)] {
                // A select is run as `all` runs it.
                if text == rows {
                    continue;
                }
                let n = self.let_(I64, Value::Const(Const::Int(mode)));
                let is = self.let_(Ty::Bool, Value::Compare(CmpOp::Eq, VarId(1), n));
                let (then, _) = self.nested(|s| {
                    let text = s.text_const(&text);
                    s.leave(Stmt::Return(text));
                });
                self.push(Stmt::If {
                    cond: is,
                    then,
                    else_: Vec::new(),
                });
            }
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
    /// its parameters, each written as a `Sql.value`. An expression is
    /// computed once, also when several of its fields are parameters.
    pub(super) fn built_query(&mut self, expr: &Expr, used: &QueryUse) -> VarId {
        let ret = self.type_at(expr.span);
        // In the order they are written (§2), which need not be that of the
        // columns: the query this one is built on, then each parameter.
        let mut source = None;
        if let Some(span) = used.source {
            let Some(query) = find(expr, span) else {
                self.cx.unsupported("this query", "T181", span);
                return self.unit();
            };
            source = Some((span, self.expr(&query)));
        }
        let mut written: Vec<Span> = used.params.iter().map(|(span, _)| *span).collect();
        written.sort_by_key(|span| (span.start, span.end));
        written.dedup();
        let mut computed: HashMap<Span, (VarId, Type)> = HashMap::new();
        for span in written {
            let Some(param) = find(expr, span) else {
                self.cx.unsupported("this parameter", "T180", span);
                return self.unit();
            };
            let value = self.expr(&param);
            computed.insert(span, (value, self.type_at(span)));
        }
        let mut values = Vec::new();
        // Those that a column may not hold.
        let mut dates = Vec::new();
        for (span, path) in &used.params {
            let (mut value, mut ty) = computed[span].clone();
            for name in path {
                let Some((_, fields)) = self.cx.record(&ty) else {
                    self.cx.unsupported("this parameter", "T182", *span);
                    return self.unit();
                };
                let Some(i) = fields.iter().position(|f| &f.name == name) else {
                    self.cx.unsupported("this parameter", "T182", *span);
                    return self.unit();
                };
                let stored: Vec<Ty> = fields.iter().map(|f| self.cx.ty(&f.ty, *span)).collect();
                let places = slots(&stored);
                value = self.field(value, places[i], stored[i]);
                ty = fields[i].ty.clone();
            }
            let writer = self.cx.sql_codec(Role::Write, &ty, *span);
            let written = self.let_(Ty::Obj, Value::Call(writer, vec![value]));
            if self.cx.holds_date(&ty) {
                dates.push(written);
            }
            values.push(written);
        }
        let (value_t, _) = self.cx.sql_types();
        let params = self.array_of(&value_t, values, expr.span);
        let id = self.let_(I64, Value::Const(Const::Int(used.query as i128)));
        let Some((tag, fields)) = self.cx.record(&ret) else {
            self.cx.unsupported("this query", "T181", expr.span);
            return self.unit();
        };
        let frame_t = fields[2].ty.clone();
        let mut frames = match source {
            None => {
                let frame = match self.cx.unfold(&frame_t) {
                    Type::Con(TyCon::Array, items) => items[0].clone(),
                    _ => Type::Error,
                };
                self.array_of(&frame, Vec::new(), expr.span)
            }
            // Built on a query value (T181): its number and parameters
            // are the first frame, before its own.
            Some((span, value)) => {
                let ty = self.type_at(span);
                let Some((_, inner)) = self.cx.record(&ty) else {
                    self.cx.unsupported("this query", "T181", span);
                    return self.unit();
                };
                let stored: Vec<Ty> = inner.iter().map(|f| self.cx.ty(&f.ty, span)).collect();
                let places = slots(&stored);
                let parts: Vec<VarId> = (0..3)
                    .map(|i| self.field(value, places[i], stored[i]))
                    .collect();
                let Some(on) = self
                    .cx
                    .stdlib_instance("Query", "framesOn", &Type::Error, span)
                else {
                    self.cx.unsupported("`Query.framesOn`", "T181", span);
                    return self.unit();
                };
                self.let_(Ty::Obj, Value::Call(on, parts))
            }
        };
        if !dates.is_empty() {
            let dates = self.array_of(&value_t, dates, expr.span);
            frames = self.query_call("dated", &[frames, dates], expr.span);
        }
        self.construct_fields(tag, vec![id, params, frames])
    }

    /// Whether `Query.name(values)` runs a query on a database the
    /// compiler knows no dialect for, which is reported here, where the
    /// program runs it (D140 point 5).
    pub(super) fn query_without_dialect(&mut self, name: &str, values: &[&Expr], at: Span) -> bool {
        if !matches!(name, "all" | "first" | "run") || values.is_empty() {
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

    /// The value of the schema of the call `expr` (T228, D140 point 8):
    /// `Query.schema<'d>` with its name, its name in `hex_migrations`, and
    /// the name and SQL of each of its migrations, which the build read
    /// from `migrations/<name>/` (`SchemaInfo::migrations`). Its tables are
    /// in the checker's record of it, and are not computed.
    pub(super) fn schema_value(
        &mut self,
        expr: &Expr,
        schema: &hex_types::check::SchemaInfo,
    ) -> VarId {
        let ty = self.type_at(expr.span);
        let Some((tag, fields)) = self.cx.record(&ty) else {
            self.cx.unsupported("this schema", "T228", expr.span);
            return self.unit();
        };
        let key = match schema.key.as_str() {
            "" => schema.name.as_str(),
            key => key,
        };
        let mut parts = Vec::new();
        for field in fields {
            let part = match field.name.as_str() {
                "schemaName" => self.text_const(&schema.name),
                "schemaKey" => self.text_const(key),
                "schemaMigrations" => {
                    let migrations: Vec<VarId> = (schema.migrations.iter())
                        .map(|(name, sql)| {
                            let name = self.text_const(name);
                            let sql = self.text_const(sql);
                            self.construct_fields(0, vec![name, sql])
                        })
                        .collect();
                    self.objects(migrations)
                }
                _ => {
                    self.cx.unsupported("this schema", "T228", expr.span);
                    return self.unit();
                }
            };
            parts.push(part);
        }
        self.construct_fields(tag, parts)
    }

    /// `Query.sqlOf(db, id, mode)`, for the dialect of `db`'s type.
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
        // The row `Query.find` looked up (T181): `None` when its first
        // column is NULL, and the columns of the row after it.
        if let Type::Con(TyCon::Option, args) = &ty {
            let inner = self.cx.unfold(&args[0]);
            if !self.cx.is_date(&inner)
                && (matches!(inner, Type::Tuple(_)) || self.cx.record(&inner).is_some())
            {
                return self.read_optional(&ty, &inner, next, path, at);
            }
        }
        // A `Date.t` is one column, read by `Query.dateAt`.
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
        }
        let index = self.let_(I64, Value::Const(Const::Int(*next as i128)));
        *next += 1;
        let name = self.text_const(if path.is_empty() { "value" } else { path });
        let concrete = Type::Error;
        let Some(cell_at) = self.cx.stdlib_instance("Query", "cellAt", &concrete, at) else {
            self.cx.unsupported("`Query.cellAt`", "T180", at);
            return self.unit();
        };
        let cell = self.let_(Ty::Obj, Value::Call(cell_at, vec![VarId(1), index]));
        let reader = self.cx.sql_codec(Role::Read, &ty, at);
        let read = self.let_(Ty::Obj, Value::Call(reader, vec![cell, name]));
        let stored = self.cx.ty(&ty, at);
        self.ok_or_return(read, stored)
    }
}

impl Builder<'_, '_> {
    /// Reads `option<inner>`, of type `ty`, from the row `VarId(1)`: its
    /// column `next` says whether it is there, and the columns of `inner`
    /// follow.
    fn read_optional(
        &mut self,
        ty: &Type,
        inner: &Type,
        next: &mut usize,
        path: &str,
        at: Span,
    ) -> VarId {
        let index = self.let_(I64, Value::Const(Const::Int(*next as i128)));
        *next += 1;
        let Some(is_null) = self
            .cx
            .stdlib_instance("Query", "isNullAt", &Type::Error, at)
        else {
            self.cx.unsupported("`Query.isNullAt`", "T181", at);
            return self.unit();
        };
        let missing = self.let_(Ty::Bool, Value::Call(is_null, vec![VarId(1), index]));
        let out = self.var(Ty::Obj);
        let (then, _) = self.nested(|s| {
            let none = s.none_of(ty, at);
            s.push(Stmt::Assign(out, none));
        });
        let mut after = *next;
        let (else_, _) = self.nested(|s| {
            let value = s.read_by_position(inner, &mut after, path, at);
            let some = s.some_of(ty, value, at);
            s.push(Stmt::Assign(out, some));
        });
        *next = after;
        self.push(Stmt::If {
            cond: missing,
            then,
            else_,
        });
        out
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
            parts: Vec::new(),
            borrowed: Vec::new(),
            boxes: Vec::new(),
        });
        self.wrappers.insert(key, func);
        let name = self.program.functions[func.0 as usize].name.clone();
        let mut builder = Builder::new(self, name, HashMap::new());
        builder.vars = vec![Ty::Obj, Ty::Obj];
        let mut next = 0;
        let value = builder.read_by_position(ty, &mut next, "", at);
        let ok = builder.construct_fields(0, vec![value]);
        builder.leave(Stmt::Return(ok));
        let (vars, body) = builder.into_parts();
        let target = &mut self.program.functions[func.0 as usize];
        target.vars = vars;
        target.body = body;
        func
    }

    /// Whether `ty` is `Date.t` of the standard library.
    pub(super) fn is_date(&self, ty: &Type) -> bool {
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
