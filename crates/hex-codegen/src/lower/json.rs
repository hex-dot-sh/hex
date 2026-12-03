//! `toJson` and `fromJson` for a type with `@deriving(Json)` (reference §8,
//! D48, D49, T61).
//!
//! The compiler writes a writer and a reader for each type the JSON form
//! needs: the derived types, and `option`, `array` and the scalars inside
//! them, so a reader can be handed on as a closure. Each one only takes
//! values apart and builds them; the private functions at the end of
//! `core/Json.hex` do the rest (looking keys up, paths, errors). Reference
//! counts are inserted afterwards, as for any function.
//!
//! A writer takes the value and returns a `Json.t`. A reader takes a
//! `Json.t` and returns `result<ty, Json.decodeError>`, with an error path
//! relative to that JSON (`.id`, `[2].id`): whoever reads a field, an
//! element or a payload puts its step in front when an error comes back, so
//! a read that succeeds builds no path (T255). Where a path is known
//! (`fromJson`, whose path is `$`, and the readers `Flag` and `Fuzz` are
//! handed) a wrapper puts it in front.

use std::collections::HashMap;

use hex_syntax::Span;
use hex_types::types::Param;
use hex_types::{DeclBody, DefId, JsonDefault, JsonField, TyCon, Type};

use super::{slots, Builder, Lowerer};
use crate::ir::{CmpOp, Const, Conv, FuncId, Function, Stmt, Ty, Value, VarId};

const I64: Ty = Ty::Int {
    bits: 64,
    signed: true,
};
const I32: Ty = Ty::Int {
    bits: 32,
    signed: true,
};

/// What a writer or reader does for a type.
enum Form {
    Int,
    Float,
    /// Another number type, by its name (B9, D209): `i8` to `u128` and
    /// `f32`. `core/Json.hex` has its writer and reader under that name.
    Number(&'static str),
    Bool,
    String,
    /// A `Json.t`, as it is.
    Json,
    Option(Type),
    Array(Type),
    Record(Vec<JsonField>),
    Variant(Vec<DefId>),
    /// Read only, for the values of a fuzz target (T138, D124): `bytes`
    /// in base64, a `char` as a one-char string, a tuple as an array, and
    /// a `result` as the variant `Ok` or `Error`.
    Bytes,
    Char,
    Tuple(Vec<Type>),
    Result(Type, Type),
}

/// One function of the JSON form of a type.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
enum Role {
    Write,
    /// The reader: JSON in, `result` out, error paths relative.
    Body,
    /// The reader as a function of the JSON and the path to it, for what is
    /// handed a reader that takes both.
    Read,
    /// `fromJson`: the reader at `$`.
    Entry,
}

impl Lowerer<'_> {
    /// `toJson` (`writes`) or `fromJson` of the derived type `id`.
    pub(super) fn json_function(&mut self, id: DefId, writes: bool, at: Span) -> FuncId {
        let ty = Type::Con(TyCon::Named(id), Vec::new());
        let role = if writes { Role::Write } else { Role::Entry };
        self.json_codec(role, &ty, false, at)
    }

    /// `Json.t` and `Json.decodeError`.
    pub(super) fn json_types(&self) -> (Type, Type) {
        let find = |name: &str| {
            self.checked
                .types
                .iter()
                .find(|(id, decl)| decl.name == name && self.in_stdlib_module(**id, "Json"))
                .map_or(Type::Error, |(id, _)| {
                    Type::Con(TyCon::Named(*id), Vec::new())
                })
        };
        (find("t"), find("decodeError"))
    }

    /// Whether `ty` is `Json.t`, or the type it stands for inside its file.
    fn is_json_value(&self, ty: &Type) -> bool {
        let Type::Con(TyCon::Named(id), _) = ty else {
            return false;
        };
        let decl = &self.checked.types.get(id);
        decl.is_some_and(|d| d.name == "t" || d.name == "node")
            && self.in_stdlib_module(*id, "Json")
    }

    fn json_form(&self, ty: &Type) -> Option<Form> {
        if self.is_json_value(ty) {
            return Some(Form::Json);
        }
        Some(match ty {
            Type::Con(TyCon::Int, _) => Form::Int,
            Type::Con(TyCon::Float, _) => Form::Float,
            Type::Con(con, _) if con.is_integer() || con.is_float() => Form::Number(con.name()),
            Type::Con(TyCon::Bool, _) => Form::Bool,
            Type::Con(TyCon::String, _) => Form::String,
            Type::Con(TyCon::Option, args) => Form::Option(args.first()?.clone()),
            Type::Con(TyCon::Array, args) => Form::Array(args.first()?.clone()),
            Type::Con(TyCon::Bytes, _) => Form::Bytes,
            Type::Con(TyCon::Char, _) => Form::Char,
            Type::Con(TyCon::Result, args) => {
                Form::Result(args.first()?.clone(), args.get(1)?.clone())
            }
            Type::Tuple(items) => Form::Tuple(items.clone()),
            // A type without `@deriving(Json)` has its fields' own names:
            // the checker allows that only for the values of a fuzz target.
            Type::Con(TyCon::Named(id), _) => {
                let fields = self.checked.json.get(id).cloned().unwrap_or_default();
                match &self.checked.types.get(id)?.body {
                    DeclBody::Record(_) => Form::Record(fields),
                    DeclBody::Variant(_) => Form::Variant(self.constructors(ty)),
                    DeclBody::Alias(_) => return None,
                }
            }
            _ => return None,
        })
    }

    /// The writer, reader or entry of `ty`, written the first time.
    /// `text` is `@Json.string`: a number as a string.
    fn json_codec(&mut self, role: Role, ty: &Type, text: bool, at: Span) -> FuncId {
        let key = (role as u8, text, format!("{ty:?}"));
        if let Some(func) = self.json_codecs.get(&key) {
            return *func;
        }
        let stored = self.ty(ty, at);
        let (verb, params, vars) = match role {
            Role::Write => ("toJson", vec![VarId(0)], vec![stored]),
            Role::Body => ("readJson", vec![VarId(0)], vec![Ty::Obj]),
            Role::Read => (
                "readJsonAt",
                vec![VarId(0), VarId(1)],
                vec![Ty::Obj, Ty::Obj],
            ),
            Role::Entry => ("fromJson", vec![VarId(0)], vec![Ty::Obj]),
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
            parts: Vec::new(),
            borrowed: Vec::new(),
        });
        self.json_codecs.insert(key, func);
        let name = self.program.functions[func.0 as usize].name.clone();
        let mut builder = Builder::new(self, name, HashMap::new());
        builder.vars = vars;
        match role {
            Role::Write => builder.json_writer(ty, text, at),
            Role::Body => builder.json_reader(ty, text, at),
            Role::Read => {
                let body = builder.cx.json_codec(Role::Body, ty, text, at);
                builder.rooted(body, Some(VarId(1)));
            }
            Role::Entry => {
                let body = builder.cx.json_codec(Role::Body, ty, false, at);
                builder.rooted(body, None);
            }
        }
        let (vars, body) = builder.into_parts();
        let target = &mut self.program.functions[func.0 as usize];
        target.vars = vars;
        target.body = body;
        func
    }
}

impl Builder<'_, '_> {
    fn json_writer(&mut self, ty: &Type, text: bool, at: Span) {
        let value = VarId(0);
        let (json, _) = self.cx.json_types();
        let Some(form) = self.cx.json_form(ty) else {
            self.json_unsupported(ty, at);
            return;
        };
        let result = match form {
            Form::Int => self.json_call(if text { "intText" } else { "int" }, &[value], at),
            Form::Float => self.json_call(if text { "floatText" } else { "float" }, &[value], at),
            Form::Number(name) => self.json_call(&number_codec(name, text, ""), &[value], at),
            Form::Bool => self.json_call("bool", &[value], at),
            Form::String => self.json_call("string", &[value], at),
            Form::Json => value,
            Form::Option(inner) => {
                let f = self.writer_closure(&inner, text, at);
                let concrete = fun(
                    vec![option(inner.clone()), fun(vec![inner], json.clone())],
                    json,
                );
                self.json_generic("optional", concrete, &[value, f], at)
            }
            Form::Array(inner) => {
                let f = self.writer_closure(&inner, text, at);
                let concrete = fun(
                    vec![array(inner.clone()), fun(vec![inner], json.clone())],
                    json,
                );
                self.json_generic("array", concrete, &[value, f], at)
            }
            Form::Record(fields) => self.write_record(value, ty, &fields, at),
            Form::Variant(ctors) => {
                self.write_variant(value, ty, &ctors, at);
                return;
            }
            Form::Bytes | Form::Char | Form::Tuple(_) | Form::Result(..) => {
                self.json_unsupported(ty, at);
                return;
            }
        };
        self.leave(Stmt::Return(result));
    }

    fn write_record(&mut self, value: VarId, ty: &Type, json: &[JsonField], at: Span) -> VarId {
        let (json_t, _) = self.cx.json_types();
        let Some((_, fields)) = self.cx.record(ty) else {
            return self.unit();
        };
        let stored: Vec<Ty> = fields.iter().map(|f| self.cx.ty(&f.ty, at)).collect();
        let places = slots(&stored);
        let mut members = self.json_call("members", &[], at);
        for (i, field) in fields.iter().enumerate() {
            // A record without `@deriving(Json)`, written for `Flag.parse`
            // (T140), has its fields' own names.
            let plain = JsonField {
                name: field.name.clone(),
                key: field.name.clone(),
                skip: false,
                default: None,
                as_string: false,
            };
            let config = match json.iter().find(|j| j.name == field.name) {
                Some(config) => config,
                None if json.is_empty() => &plain,
                None => continue,
            };
            if config.skip {
                continue;
            }
            let part = self.field(value, places[i], stored[i]);
            let key = self.text_const(&config.key);
            members = if field.optional {
                let inner = inner_of(&field.ty);
                let f = self.writer_closure(&inner, config.as_string, at);
                let concrete = fun(
                    vec![
                        Type::Error,
                        Type::Error,
                        option(inner.clone()),
                        fun(vec![inner], json_t.clone()),
                    ],
                    Type::Error,
                );
                self.json_generic("putSome", concrete, &[members, key, part, f], at)
            } else {
                let writer = self
                    .cx
                    .json_codec(Role::Write, &field.ty, config.as_string, at);
                let written = self.let_(Ty::Obj, Value::Call(writer, vec![part]));
                self.json_call("put", &[members, key, written], at)
            };
        }
        self.json_call("finish", &[members], at)
    }

    fn write_variant(&mut self, value: VarId, ty: &Type, ctors: &[DefId], at: Span) {
        let tag = self.let_(I32, Value::Tag(value));
        for &ctor in ctors {
            let name = self.cx.res.def(ctor).name.clone();
            let number = self.cx.tags[&ctor];
            let number = self.let_(I32, Value::Const(Const::Int(number.into())));
            let is = self.let_(Ty::Bool, Value::Compare(CmpOp::Eq, tag, number));
            let (then, _) = self.nested(|s| {
                let types = s.payload_types(ctor, ty);
                let label = s.text_const(&name);
                let written = if s.cx.checked.types.contains_key(&ctor) {
                    // An inline record: the variant's object holds its fields.
                    let record = Type::Con(TyCon::Named(ctor), Vec::new());
                    let writer = s.cx.json_codec(Role::Write, &record, false, at);
                    let shown = s.let_(Ty::Obj, Value::Call(writer, vec![value]));
                    s.json_call("tagged", &[label, shown], at)
                } else if types.is_empty() {
                    s.json_call("string", &[label], at)
                } else {
                    let stored: Vec<Ty> = types.iter().map(|t| s.cx.ty(t, at)).collect();
                    let places = slots(&stored);
                    let mut parts = Vec::new();
                    for (k, part_ty) in types.iter().enumerate() {
                        let part = s.field(value, places[k], stored[k]);
                        let writer = s.cx.json_codec(Role::Write, part_ty, false, at);
                        parts.push(s.let_(Ty::Obj, Value::Call(writer, vec![part])));
                    }
                    let payload = if let [one] = parts[..] {
                        one
                    } else {
                        let mut xs = s.json_call("items", &[], at);
                        for part in parts {
                            xs = s.json_call("add", &[xs, part], at);
                        }
                        s.json_call("listOf", &[xs], at)
                    };
                    s.json_call("tagged", &[label, payload], at)
                };
                s.leave(Stmt::Return(written));
            });
            self.push(Stmt::If {
                cond: is,
                then,
                else_: Vec::new(),
            });
        }
        self.leave(Stmt::Unreachable);
    }

    fn json_reader(&mut self, ty: &Type, text: bool, at: Span) {
        let json = VarId(0);
        let Some(form) = self.cx.json_form(ty) else {
            self.json_unsupported(ty, at);
            return;
        };
        let result = match form {
            Form::Int => self.json_call(if text { "intTextAt" } else { "intAt" }, &[json], at),
            Form::Float => {
                self.json_call(if text { "floatTextAt" } else { "floatAt" }, &[json], at)
            }
            Form::Number(name) => self.json_call(&number_codec(name, text, "At"), &[json], at),
            Form::Bool => self.json_call("boolAt", &[json], at),
            Form::String => self.json_call("textAt", &[json], at),
            Form::Json => self.json_call("anyAt", &[json], at),
            Form::Option(inner) => {
                let f = self.body_closure(&inner, text, at);
                let concrete = fun(vec![Type::Error, self.body_type(&inner)], Type::Error);
                self.json_generic("optionAt", concrete, &[json, f], at)
            }
            Form::Array(inner) => {
                let f = self.body_closure(&inner, text, at);
                let concrete = fun(vec![Type::Error, self.body_type(&inner)], Type::Error);
                self.json_generic("arrayAt", concrete, &[json, f], at)
            }
            Form::Record(fields) => {
                self.read_record(json, ty, &fields, at);
                return;
            }
            Form::Variant(ctors) => {
                self.read_variant(json, ty, &ctors, at);
                return;
            }
            Form::Bytes => self.json_call("bytesAt", &[json], at),
            Form::Char => self.json_call("charAt", &[json], at),
            Form::Result(ok, error) => {
                let f = self.body_closure(&ok, text, at);
                let g = self.body_closure(&error, text, at);
                let concrete = fun(
                    vec![Type::Error, self.body_type(&ok), self.body_type(&error)],
                    Type::Error,
                );
                self.json_generic("resultAt", concrete, &[json, f, g], at)
            }
            Form::Tuple(items) => {
                self.read_tuple(json, &items, text, at);
                return;
            }
        };
        self.leave(Stmt::Return(result));
    }

    /// A tuple, from an array of as many values.
    fn read_tuple(&mut self, json: VarId, items: &[Type], text: bool, at: Span) {
        let count = self.let_(I64, Value::Const(Const::Int(items.len() as i128)));
        let list = self.json_call("tupleAt", &[json, count], at);
        let xs = self.ok_or_return(list, Ty::Obj);
        let mut values = Vec::new();
        for (i, item) in items.iter().enumerate() {
            let f = self.body_closure(item, text, at);
            let index = self.let_(I64, Value::Const(Const::Int(i as i128)));
            let concrete = fun(
                vec![Type::Error, Type::Error, self.body_type(item)],
                Type::Error,
            );
            let read = self.json_generic("elementAt", concrete, &[xs, index, f], at);
            let stored = self.cx.ty(item, at);
            values.push(self.ok_or_return(read, stored));
        }
        let tuple = self.construct_fields(0, values);
        let ok = self.construct_fields(0, vec![tuple]);
        self.leave(Stmt::Return(ok));
    }

    fn read_record(&mut self, json: VarId, ty: &Type, config: &[JsonField], at: Span) {
        let Some((tag, fields)) = self.cx.record(ty) else {
            self.give_back_error();
            return;
        };
        let object = self.json_call("objectOf", &[json], at);
        let members = self.ok_or_return(object, Ty::Obj);
        // `Json.find` starts where the last field read left off, which is
        // the first member of its name only because the checker allows no
        // two fields one key.
        let mut cursor = self.let_(I64, Value::Const(Const::Int(0)));
        let mut values = Vec::new();
        for field in &fields {
            let stored = self.cx.ty(&field.ty, at);
            let config = config.iter().find(|j| j.name == field.name);
            let skip = config.is_some_and(|c| c.skip);
            if skip {
                // Read as `None`.
                values.push(self.none_of(&field.ty, at));
                continue;
            }
            let text = config.is_some_and(|c| c.as_string);
            let key = self.text_const(config.map_or(&field.name, |c| &c.key));
            let found = self.json_call("find", &[members, key, cursor], at);
            cursor = self.json_call("advance", &[found, cursor], at);
            let value = if field.optional {
                let inner = inner_of(&field.ty);
                let f = self.body_closure(&inner, text, at);
                let concrete = fun(
                    vec![
                        Type::Error,
                        Type::Error,
                        Type::Error,
                        self.body_type(&inner),
                    ],
                    Type::Error,
                );
                let read = self.json_generic("maybeIn", concrete, &[members, found, key, f], at);
                self.ok_or_return(read, stored)
            } else if let Some(default) = config.and_then(|c| c.default.as_ref()) {
                let f = self.body_closure(&field.ty, text, at);
                let fallback = self.json_default(default, &field.ty, at);
                let concrete = fun(
                    vec![
                        Type::Error,
                        Type::Error,
                        Type::Error,
                        self.body_type(&field.ty),
                        field.ty.clone(),
                    ],
                    Type::Error,
                );
                let read = self.json_generic(
                    "defaultIn",
                    concrete,
                    &[members, found, key, f, fallback],
                    at,
                );
                self.ok_or_return(read, stored)
            } else {
                // A missing key is an error; the reader of the field is
                // called directly, not through a closure.
                let zero = self.let_(I64, Value::Const(Const::Int(0)));
                let absent = self.let_(Ty::Bool, Value::Compare(CmpOp::Lt, found, zero));
                let (then, _) = self.nested(|s| {
                    let error = s.json_call("missing", &[key], at);
                    let returned = s.construct_fields(1, vec![error]);
                    s.leave(Stmt::Return(returned));
                });
                self.push(Stmt::If {
                    cond: absent,
                    then,
                    else_: Vec::new(),
                });
                let node = self.json_call("valueAt", &[members, found], at);
                let reader = self.cx.json_codec(Role::Body, &field.ty, text, at);
                let read = self.let_(Ty::Obj, Value::Call(reader, vec![node]));
                self.ok_or_return_in(read, stored, Some(key), at)
            };
            values.push(value);
        }
        let record = self.construct_fields(tag, values);
        let ok = self.construct_fields(0, vec![record]);
        self.leave(Stmt::Return(ok));
    }

    fn read_variant(&mut self, json: VarId, ty: &Type, ctors: &[DefId], at: Span) {
        let tagged = self.json_call("tagAt", &[json], at);
        let pair = self.ok_or_return(tagged, Ty::Obj);
        let pair_slots = slots(&[Ty::Obj, Ty::Obj]);
        let name = self.field(pair, pair_slots[0], Ty::Obj);
        let value = self.field(pair, pair_slots[1], Ty::Obj);
        for &ctor in ctors {
            let ctor_name = self.cx.res.def(ctor).name.clone();
            let number = self.cx.tags[&ctor];
            let want = self.text_const(&ctor_name);
            let same = self.let_(Ty::Bool, Value::Runtime("hex_string_eq", vec![name, want]));
            let (then, _) = self.nested(|s| {
                let types = s.payload_types(ctor, ty);
                let built = if s.cx.checked.types.contains_key(&ctor) {
                    // The inline record's reader builds the variant's object.
                    let record = Type::Con(TyCon::Named(ctor), Vec::new());
                    let read = s.read_payload(value, &record, at);
                    s.ok_or_return(read, Ty::Obj)
                } else if types.is_empty() {
                    s.construct_fields(number, Vec::new())
                } else if let [one] = &types[..] {
                    let read = s.read_payload(value, one, at);
                    let stored = s.cx.ty(one, at);
                    let part = s.ok_or_return(read, stored);
                    s.construct_fields(number, vec![part])
                } else {
                    let count = s.let_(I64, Value::Const(Const::Int(types.len() as i128)));
                    let listed = s.json_call("payloadItems", &[value, count], at);
                    let xs = s.ok_or_return(listed, Ty::Obj);
                    let mut parts = Vec::new();
                    for (k, part_ty) in types.iter().enumerate() {
                        let index = s.let_(I64, Value::Const(Const::Int(k as i128)));
                        let f = s.body_closure(part_ty, false, at);
                        let concrete = fun(
                            vec![Type::Error, Type::Error, s.body_type(part_ty)],
                            Type::Error,
                        );
                        let read = s.json_generic("itemAt", concrete, &[xs, index, f], at);
                        let stored = s.cx.ty(part_ty, at);
                        parts.push(s.ok_or_return(read, stored));
                    }
                    s.construct_fields(number, parts)
                };
                let ok = s.construct_fields(0, vec![built]);
                s.leave(Stmt::Return(ok));
            });
            self.push(Stmt::If {
                cond: same,
                then,
                else_: Vec::new(),
            });
        }
        let unknown = self.json_call("unknownTag", &[name], at);
        let error = self.construct_fields(1, vec![unknown]);
        self.leave(Stmt::Return(error));
    }

    /// The payload of a constructor, `value` of `tagAt`, read as `ty`.
    fn read_payload(&mut self, value: VarId, ty: &Type, at: Span) -> VarId {
        let f = self.body_closure(ty, false, at);
        let concrete = fun(vec![Type::Error, self.body_type(ty)], Type::Error);
        self.json_generic("payloadAt", concrete, &[value, f], at)
    }

    /// A reader of the JSON alone, which gives its error a path relative
    /// to it, becomes the body of this function: the JSON, then the path to
    /// it for an `Error` (`$` for `fromJson`, or the second parameter).
    fn rooted(&mut self, body: FuncId, path: Option<VarId>) {
        let result = self.let_(Ty::Obj, Value::Call(body, vec![VarId(0)]));
        let tag = self.let_(I32, Value::Tag(result));
        let one = self.let_(I32, Value::Const(Const::Int(1)));
        let failed = self.let_(Ty::Bool, Value::Compare(CmpOp::Eq, tag, one));
        let (then, _) = self.nested(|s| {
            let error = s.field(result, Some(0), Ty::Obj);
            let path = path.unwrap_or_else(|| s.text_const("$"));
            let placed = s.json_call("inside", &[error, path], Span::default());
            let returned = s.construct_fields(1, vec![placed]);
            s.leave(Stmt::Return(returned));
        });
        self.push(Stmt::If {
            cond: failed,
            then,
            else_: Vec::new(),
        });
        self.leave(Stmt::Return(result));
    }

    /// The `Ok` value of `result`, of storage `stored`; an `Error` is
    /// returned as this function's error.
    pub(super) fn ok_or_return(&mut self, result: VarId, stored: Ty) -> VarId {
        self.ok_or_return_in(result, stored, None, Span::default())
    }

    /// `ok_or_return`; the error of a field called `key` (the text in the
    /// variable) has `.key` put in front of its path.
    fn ok_or_return_in(
        &mut self,
        result: VarId,
        stored: Ty,
        key: Option<VarId>,
        at: Span,
    ) -> VarId {
        let tag = self.let_(I32, Value::Tag(result));
        let one = self.let_(I32, Value::Const(Const::Int(1)));
        let failed = self.let_(Ty::Bool, Value::Compare(CmpOp::Eq, tag, one));
        let (then, _) = self.nested(|s| {
            let mut error = s.field(result, Some(0), Ty::Obj);
            if let Some(key) = key {
                error = s.json_call("fieldError", &[error, key], at);
            }
            let returned = s.construct_fields(1, vec![error]);
            s.leave(Stmt::Return(returned));
        });
        self.push(Stmt::If {
            cond: failed,
            then,
            else_: Vec::new(),
        });
        let place = slots(&[stored])[0];
        self.field(result, place, stored)
    }

    /// The value of `@Json.default` for a field of type `ty`.
    fn json_default(&mut self, default: &JsonDefault, ty: &Type, at: Span) -> VarId {
        match default {
            JsonDefault::Int(n) => {
                let stored = self.cx.ty(ty, at);
                self.let_(stored, Value::Const(Const::Int(*n)))
            }
            JsonDefault::Float(x) => {
                let stored = self.cx.ty(ty, at);
                self.let_(stored, Value::Const(Const::Float(*x)))
            }
            JsonDefault::Bool(b) => self.let_(Ty::Bool, Value::Const(Const::Bool(*b))),
            JsonDefault::String(s) => self.text_const(s),
        }
    }

    /// `Json.t => result<ty, Json.decodeError>`.
    fn body_type(&self, ty: &Type) -> Type {
        let (json, error) = self.cx.json_types();
        fun(
            vec![json],
            Type::Con(TyCon::Result, vec![ty.clone(), error]),
        )
    }

    /// `(Json.t, string) => result<ty, Json.decodeError>`.
    pub(super) fn reader_type(&self, ty: &Type) -> Type {
        let (json, error) = self.cx.json_types();
        fun(
            vec![json, Type::Con(TyCon::String, Vec::new())],
            Type::Con(TyCon::Result, vec![ty.clone(), error]),
        )
    }

    /// The writer of `ty` as a closure.
    pub(super) fn writer_closure(&mut self, ty: &Type, text: bool, at: Span) -> VarId {
        let func = self.cx.json_codec(Role::Write, ty, text, at);
        let param = self.cx.ty(ty, at);
        self.closure_of(func, &[param])
    }

    /// The reader of `ty` that takes the path too, as a closure.
    pub(super) fn reader_closure(&mut self, ty: &Type, text: bool, at: Span) -> VarId {
        let func = self.cx.json_codec(Role::Read, ty, text, at);
        self.closure_of(func, &[Ty::Obj, Ty::Obj])
    }

    /// The reader of `ty` of the JSON alone, as a closure.
    fn body_closure(&mut self, ty: &Type, text: bool, at: Span) -> VarId {
        let func = self.cx.json_codec(Role::Body, ty, text, at);
        self.closure_of(func, &[Ty::Obj])
    }

    pub(super) fn closure_of(&mut self, func: FuncId, params: &[Ty]) -> VarId {
        let code = self.cx.function_code(func, params, Ty::Obj);
        let address = self.let_(super::arrays::U64, Value::FuncAddr(code));
        self.construct_fields(0, vec![address])
    }

    /// A call of the function `name` of `core/Json.hex` without type
    /// parameters.
    fn json_call(&mut self, name: &str, args: &[VarId], at: Span) -> VarId {
        self.json_generic(name, Type::Error, args, at)
    }

    /// A call of `name` of `core/Json.hex` at the types of `concrete`, which
    /// gives its type parameters (the rest may be `Type::Error`).
    fn json_generic(&mut self, name: &str, concrete: Type, args: &[VarId], at: Span) -> VarId {
        let Some(func) = self.cx.stdlib_instance("Json", name, &concrete, at) else {
            self.cx.unsupported(&format!("`Json.{name}`"), "T61", at);
            return self.unit();
        };
        let ret = self.cx.program.functions[func.0 as usize].ret;
        self.let_(ret, Value::Call(func, args.to_vec()))
    }

    pub(super) fn text_const(&mut self, text: &str) -> VarId {
        let id = self.cx.string(text);
        self.let_(Ty::Obj, Value::Const(Const::Str(id)))
    }

    fn json_unsupported(&mut self, ty: &Type, at: Span) {
        let shown = self.cx.show(ty);
        self.cx
            .unsupported(&format!("JSON for `{shown}`"), "T61", at);
        self.give_back_error();
    }

    fn give_back_error(&mut self) {
        self.leave(Stmt::Unreachable);
    }
}

fn fun(params: Vec<Type>, ret: Type) -> Type {
    Type::Fun(
        params.into_iter().map(Param::positional).collect(),
        Box::new(ret),
    )
}

fn option(ty: Type) -> Type {
    Type::Con(TyCon::Option, vec![ty])
}

fn array(ty: Type) -> Type {
    Type::Con(TyCon::Array, vec![ty])
}

/// `'a` of an optional field, stored as `option<'a>`.
fn inner_of(ty: &Type) -> Type {
    match ty {
        Type::Con(TyCon::Option, args) if !args.is_empty() => args[0].clone(),
        other => other.clone(),
    }
}

/// The function of `core/Json.hex` that writes (`role` "") or reads
/// (`role` "At") the number type `name`; `text` is `@Json.string`. An
/// `i128` or `u128` is always a string, so it has only the one form.
fn number_codec(name: &str, text: bool, role: &str) -> String {
    let text = text && !matches!(name, "i128" | "u128");
    format!("{name}{}{role}", if text { "Text" } else { "" })
}
