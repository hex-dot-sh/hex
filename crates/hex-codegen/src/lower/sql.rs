//! `toSql` and `fromSql` of a record with `@deriving(sql)` (stdlib §6,
//! D115, T132), and `Sql.rows`.
//!
//! As for JSON (`json.rs`), the compiler writes a writer and a reader for
//! each type a column needs: the scalars, `option` of them, and variants
//! without payloads (as the text of a constructor's name). They only take
//! values apart and build them; the private functions of `std/sql.hex` do
//! the rest (finding a column, the errors). A writer takes the value and
//! gives a `Sql.value`; a reader takes a `Sql.value` and its column and
//! gives `result<ty, Sql.sqlError>`.
//!
//! `toSql(record)` gives the record's fields as named arguments, and
//! `fromSql(columns, row)` reads one row; `Sql.rows` calls `Sql.rowsWith`
//! with the `fromSql` of the row type the checker found.

use std::collections::HashMap;

use hex_syntax::Span;
use hex_types::types::Param;
use hex_types::{DeclBody, DefId, TyCon, Type};

use super::{slots, Builder, Lowerer};
use crate::ir::{CmpOp, Const, Conv, FuncId, Function, Stmt, Ty, Value, VarId};

const I32: Ty = Ty::Int {
    bits: 32,
    signed: true,
};

/// What a writer or reader does for a type.
enum Form {
    Int,
    Float,
    Bool,
    String,
    Bytes,
    Option(Type),
    Variant(Vec<DefId>),
}

/// One function of the SQL form of a type.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Role {
    /// A column's value of the type.
    Write,
    /// The type from a column's value.
    Read,
    /// `toSql` of a record.
    ToSql,
    /// `fromSql` of a record.
    FromSql,
}

impl Lowerer<'_> {
    /// `toSql` (`writes`) or `fromSql` of the derived record `id`.
    pub(super) fn sql_function(&mut self, id: DefId, writes: bool, at: Span) -> FuncId {
        let ty = Type::Con(TyCon::Named(id), Vec::new());
        let role = if writes { Role::ToSql } else { Role::FromSql };
        self.sql_codec(role, &ty, at)
    }

    fn sql_form(&self, ty: &Type) -> Option<Form> {
        Some(match ty {
            Type::Con(TyCon::Int, _) => Form::Int,
            Type::Con(TyCon::Float, _) => Form::Float,
            Type::Con(TyCon::Bool, _) => Form::Bool,
            Type::Con(TyCon::String, _) => Form::String,
            Type::Con(TyCon::Bytes, _) => Form::Bytes,
            Type::Con(TyCon::Option, args) => Form::Option(args.first()?.clone()),
            Type::Con(TyCon::Named(id), _) => match &self.checked.types.get(id)?.body {
                DeclBody::Variant(_) => Form::Variant(self.constructors(ty)),
                _ => return None,
            },
            _ => return None,
        })
    }

    /// The writer, reader, `toSql` or `fromSql` of `ty`, written the first
    /// time.
    pub(super) fn sql_codec(&mut self, role: Role, ty: &Type, at: Span) -> FuncId {
        let key = (role, format!("{ty:?}"));
        if let Some(func) = self.sql_codecs.get(&key) {
            return *func;
        }
        let stored = self.ty(ty, at);
        let (verb, params, vars) = match role {
            Role::Write => ("writeSql", vec![VarId(0)], vec![stored]),
            Role::Read => ("readSql", vec![VarId(0), VarId(1)], vec![Ty::Obj, Ty::Obj]),
            Role::ToSql => ("toSql", vec![VarId(0)], vec![stored]),
            Role::FromSql => ("fromSql", vec![VarId(0), VarId(1)], vec![Ty::Obj, Ty::Obj]),
        };
        let func = self.add(Function {
            name: format!("{verb}({})", self.show(ty)),
            export: None,
            conv: Conv::Hex,
            params,
            ret: Ty::Obj,
            vars: Vec::new(),
            body: Vec::new(),
            entry_cleanup: Vec::new(),
            borrowed: Vec::new(),
        });
        self.sql_codecs.insert(key, func);
        let name = self.program.functions[func.0 as usize].name.clone();
        let mut builder = Builder::new(self, name, HashMap::new());
        builder.vars = vars;
        match role {
            Role::Write => builder.sql_writer(ty, at),
            Role::Read => builder.sql_reader(ty, at),
            Role::ToSql => builder.write_row(ty, at),
            Role::FromSql => builder.read_row(ty, at),
        }
        let (vars, body) = (builder.vars, builder.body);
        let target = &mut self.program.functions[func.0 as usize];
        target.vars = vars;
        target.body = body;
        func
    }

    /// `Sql.connect`: the driver of the URL's scheme, among the program's
    /// (`[sql] schemes`, D87, T133), written once.
    pub(super) fn sql_connect(&mut self, at: Span) -> FuncId {
        if let Some(func) = self.sql_connect {
            return func;
        }
        let func = self.add(Function {
            name: "Sql.connect(drivers)".to_string(),
            export: None,
            conv: Conv::Hex,
            params: vec![VarId(0)],
            ret: Ty::Obj,
            vars: Vec::new(),
            body: Vec::new(),
            entry_cleanup: Vec::new(),
            borrowed: Vec::new(),
        });
        self.sql_connect = Some(func);
        let drivers: Vec<(Vec<String>, DefId)> = self
            .res
            .sql_drivers
            .iter()
            .filter_map(|(schemes, _, connect)| Some((schemes.clone(), (*connect)?)))
            .collect();
        let mut builder = Builder::new(self, "Sql.connect(drivers)".to_string(), HashMap::new());
        builder.vars = vec![Ty::Obj];
        let url = VarId(0);
        let scheme = builder.sql_call("schemeOf", &[url], at);
        for (schemes, connect) in drivers {
            let target = builder.cx.instance(connect, HashMap::new(), at);
            for name in schemes {
                let want = builder.text_const(&name);
                let same = builder.let_(
                    Ty::Bool,
                    Value::Runtime("hex_string_eq", vec![scheme, want]),
                );
                let (then, _) = builder.nested(|s| {
                    let opened = s.let_(Ty::Obj, Value::Call(target, vec![url]));
                    s.leave(Stmt::Return(opened));
                });
                builder.push(Stmt::If {
                    cond: same,
                    then,
                    else_: Vec::new(),
                });
            }
        }
        let missing = builder.sql_call("noDriver", &[url], at);
        builder.leave(Stmt::Return(missing));
        let (vars, body) = (builder.vars, builder.body);
        let target = &mut self.program.functions[func.0 as usize];
        target.vars = vars;
        target.body = body;
        func
    }

    /// `Sql.value` and `Sql.sqlError`.
    fn sql_types(&self) -> (Type, Type) {
        let find = |name: &str| {
            self.checked
                .types
                .iter()
                .find(|(id, decl)| {
                    decl.name == name
                        && self
                            .res
                            .file_modules
                            .get(self.res.def(**id).file as usize)
                            .is_some_and(|m| m == "Sql")
                })
                .map_or(Type::Error, |(id, _)| {
                    Type::Con(TyCon::Named(*id), Vec::new())
                })
        };
        (find("value"), find("sqlError"))
    }
}

impl Builder<'_, '_> {
    /// `Sql.rows(rs)`: `Sql.rowsWith(rs, fromSql)` for the record the
    /// result holds, `ret` being `result<array<row>, Sql.sqlError>`.
    pub(super) fn sql_rows(&mut self, rs: VarId, ret: &Type, at: Span) -> Option<VarId> {
        let row = match ret {
            Type::Con(TyCon::Result, args) => match args.first() {
                Some(Type::Con(TyCon::Array, items)) => items.first()?.clone(),
                _ => return None,
            },
            _ => return None,
        };
        let Type::Con(TyCon::Named(id), _) = &row else {
            return None;
        };
        let reader = self.cx.sql_function(*id, false, at);
        let read = self.closure_of(reader, &[Ty::Obj, Ty::Obj]);
        let (_, error) = self.cx.sql_types();
        let concrete = fun(
            vec![
                Type::Error,
                fun(
                    vec![Type::Error, Type::Error],
                    Type::Con(TyCon::Result, vec![row.clone(), error]),
                ),
            ],
            Type::Error,
        );
        Some(self.sql_generic("rowsWith", concrete, &[rs, read], at))
    }

    fn sql_writer(&mut self, ty: &Type, at: Span) {
        let value = VarId(0);
        let Some(form) = self.cx.sql_form(ty) else {
            self.sql_unsupported(ty, at);
            return;
        };
        let written = match form {
            Form::Int => self.sql_call("ofInt", &[value], at),
            Form::Float => self.sql_call("ofFloat", &[value], at),
            Form::Bool => self.sql_call("ofBool", &[value], at),
            Form::String => self.sql_call("ofText", &[value], at),
            Form::Bytes => self.sql_call("ofBlob", &[value], at),
            Form::Option(inner) => {
                let writer = self.cx.sql_codec(Role::Write, &inner, at);
                let param = self.cx.ty(&inner, at);
                let f = self.closure_of(writer, &[param]);
                let (value_t, _) = self.cx.sql_types();
                let concrete = fun(
                    vec![
                        Type::Con(TyCon::Option, vec![inner.clone()]),
                        fun(vec![inner], value_t.clone()),
                    ],
                    value_t,
                );
                self.sql_generic("ofOption", concrete, &[value, f], at)
            }
            Form::Variant(ctors) => {
                // The constructor's name, as text.
                let tag = self.let_(I32, Value::Tag(value));
                for ctor in ctors {
                    let name = self.cx.res.def(ctor).name.clone();
                    let number = self.cx.tags[&ctor];
                    let number = self.let_(I32, Value::Const(Const::Int(number.into())));
                    let is = self.let_(Ty::Bool, Value::Compare(CmpOp::Eq, tag, number));
                    let (then, _) = self.nested(|s| {
                        let label = s.text_const(&name);
                        let written = s.sql_call("ofText", &[label], at);
                        s.leave(Stmt::Return(written));
                    });
                    self.push(Stmt::If {
                        cond: is,
                        then,
                        else_: Vec::new(),
                    });
                }
                self.leave(Stmt::Unreachable);
                return;
            }
        };
        self.leave(Stmt::Return(written));
    }

    fn sql_reader(&mut self, ty: &Type, at: Span) {
        let (value, column) = (VarId(0), VarId(1));
        let Some(form) = self.cx.sql_form(ty) else {
            self.sql_unsupported(ty, at);
            return;
        };
        let read = match form {
            Form::Int => self.sql_call("intAt", &[value, column], at),
            Form::Float => self.sql_call("floatAt", &[value, column], at),
            Form::Bool => self.sql_call("boolAt", &[value, column], at),
            Form::String => self.sql_call("textAt", &[value, column], at),
            Form::Bytes => self.sql_call("blobAt", &[value, column], at),
            Form::Option(inner) => {
                let reader = self.cx.sql_codec(Role::Read, &inner, at);
                let f = self.closure_of(reader, &[Ty::Obj, Ty::Obj]);
                let (_, error) = self.cx.sql_types();
                let concrete = fun(
                    vec![
                        Type::Error,
                        Type::Error,
                        fun(
                            vec![Type::Error, Type::Error],
                            Type::Con(TyCon::Result, vec![inner, error]),
                        ),
                    ],
                    Type::Error,
                );
                self.sql_generic("optionAt", concrete, &[value, column, f], at)
            }
            Form::Variant(ctors) => {
                let text = self.sql_call("textAt", &[value, column], at);
                let text = self.ok_or_return(text, Ty::Obj);
                let mut names = Vec::new();
                for ctor in ctors {
                    let name = self.cx.res.def(ctor).name.clone();
                    let number = self.cx.tags[&ctor];
                    let want = self.text_const(&name);
                    names.push(name);
                    let same =
                        self.let_(Ty::Bool, Value::Runtime("hex_string_eq", vec![text, want]));
                    let (then, _) = self.nested(|s| {
                        let built = s.construct_fields(number, Vec::new());
                        let ok = s.construct_fields(0, vec![built]);
                        s.leave(Stmt::Return(ok));
                    });
                    self.push(Stmt::If {
                        cond: same,
                        then,
                        else_: Vec::new(),
                    });
                }
                let listed = self.text_const(&names.join(", "));
                let unknown = self.sql_call("unknownName", &[column, text, listed], at);
                let error = self.construct_fields(1, vec![unknown]);
                self.leave(Stmt::Return(error));
                return;
            }
        };
        self.leave(Stmt::Return(read));
    }

    /// `toSql(record)`: each field as a named argument for its column.
    fn write_row(&mut self, ty: &Type, at: Span) {
        let record = VarId(0);
        let (Some((_, fields)), Some(columns)) = (self.cx.record(ty), self.sql_columns(ty)) else {
            self.sql_unsupported(ty, at);
            return;
        };
        let stored: Vec<Ty> = fields.iter().map(|f| self.cx.ty(&f.ty, at)).collect();
        let places = slots(&stored);
        let mut named = self.sql_call("noFields", &[], at);
        for (i, field) in fields.iter().enumerate() {
            let Some(column) = columns.iter().find(|c| c.name == field.name) else {
                continue;
            };
            let part = self.field(record, places[i], stored[i]);
            let writer = self.cx.sql_codec(Role::Write, &field.ty, at);
            let written = self.let_(Ty::Obj, Value::Call(writer, vec![part]));
            let key = self.text_const(&column.column);
            named = self.sql_call("put", &[named, key, written], at);
        }
        self.leave(Stmt::Return(named));
    }

    /// `fromSql(columns, row)`: each field from its column.
    fn read_row(&mut self, ty: &Type, at: Span) {
        let (columns, row) = (VarId(0), VarId(1));
        let (Some((tag, fields)), Some(config)) = (self.cx.record(ty), self.sql_columns(ty)) else {
            self.sql_unsupported(ty, at);
            return;
        };
        let mut values = Vec::new();
        for field in &fields {
            let stored = self.cx.ty(&field.ty, at);
            let name = config
                .iter()
                .find(|c| c.name == field.name)
                .map_or(field.name.clone(), |c| c.column.clone());
            let column = self.text_const(&name);
            let cell = self.sql_call("cell", &[columns, row, column], at);
            let cell = self.ok_or_return(cell, Ty::Obj);
            let reader = self.cx.sql_codec(Role::Read, &field.ty, at);
            let read = self.let_(Ty::Obj, Value::Call(reader, vec![cell, column]));
            values.push(self.ok_or_return(read, stored));
        }
        let record = self.construct_fields(tag, values);
        let ok = self.construct_fields(0, vec![record]);
        self.leave(Stmt::Return(ok));
    }

    /// The columns of a record with `@deriving(sql)`.
    fn sql_columns(&self, ty: &Type) -> Option<Vec<hex_types::SqlField>> {
        let Type::Con(TyCon::Named(id), _) = ty else {
            return None;
        };
        self.cx.checked.sql.get(id).cloned()
    }

    /// A call of the function `name` of `std/sql.hex` without type
    /// parameters.
    fn sql_call(&mut self, name: &str, args: &[VarId], at: Span) -> VarId {
        self.sql_generic(name, Type::Error, args, at)
    }

    /// A call of `name` of `std/sql.hex` at the types of `concrete`.
    fn sql_generic(&mut self, name: &str, concrete: Type, args: &[VarId], at: Span) -> VarId {
        let Some(func) = self.cx.stdlib_instance("Sql", name, &concrete, at) else {
            self.cx.unsupported(&format!("`Sql.{name}`"), "T132", at);
            return self.unit();
        };
        let ret = self.cx.program.functions[func.0 as usize].ret;
        self.let_(ret, Value::Call(func, args.to_vec()))
    }

    fn sql_unsupported(&mut self, ty: &Type, at: Span) {
        let shown = self.cx.show(ty);
        self.cx
            .unsupported(&format!("a column of `{shown}`"), "T132", at);
        self.leave(Stmt::Unreachable);
    }
}

fn fun(params: Vec<Type>, ret: Type) -> Type {
    Type::Fun(
        params.into_iter().map(Param::positional).collect(),
        Box::new(ret),
    )
}
