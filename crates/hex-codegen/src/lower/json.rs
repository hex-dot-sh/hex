//! The JSON form of the values of a fuzz target (T138, D124) and of the
//! record of `Flag.parse` (T140). `@deriving(Json)` is written in Hex
//! (T413); in the record of `Flag.parse` a type with it is read and
//! written through its `Json.Codec`, and the others by their fields' own
//! names. The values of a fuzz target are all read by their fields' own
//! names (`Lowerer::plain_json`), as the runtime writes them.
//!
//! The compiler writes a writer and a reader for each type the JSON form
//! needs, and for `option`, `array` and the scalars inside them, so a
//! reader can be handed on as a closure. Each one only takes
//! values apart and builds them; the private functions at the end of
//! `core/Json.hex` do the rest (looking keys up, paths, errors). Reference
//! counts are inserted afterwards, as for any function.
//!
//! A writer takes the value and returns a `Json.t`. A reader takes a
//! `Json.t` and returns `result<ty, Json.decodeError>`, with an error path
//! relative to that JSON (`.id`, `[2].id`), or from `$` for a `Codec`:
//! whoever reads a field, an element or a payload puts its step in front,
//! after a `$` (`Json.inside`), when an error comes back, so a read that
//! succeeds builds no path (T255). Where a path is known (the readers
//! `Flag` and `Fuzz` are handed) a wrapper puts it in front.

use std::collections::HashMap;

use hex_syntax::Span;
use hex_types::types::Param;
use hex_types::{DeclBody, DefId, TyCon, Type};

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
    /// A type with `@deriving(Json)`: its `Json.Codec` (T413).
    Codec,
    /// Any other record, by its fields' own names.
    Record,
    Variant(Vec<DefId>),
    /// Read only, for the values of a fuzz target (T138, D124): `bytes`
    /// in base64, a `char` as a one-char string, `unit` as `null`, a tuple
    /// as an array, and a `result` as the variant `Ok` or `Error`.
    Bytes,
    Char,
    Unit,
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
}

impl Lowerer<'_> {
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
        // An `opaque` alias is a type of its own only for its codec.
        let unfolded = self.unfold(ty);
        let ty = match self.plain_json {
            true => &unfolded,
            false => ty,
        };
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
            Type::Con(TyCon::Unit, _) => Form::Unit,
            Type::Con(TyCon::Result, args) => {
                Form::Result(args.first()?.clone(), args.get(1)?.clone())
            }
            Type::Tuple(items) => Form::Tuple(items.clone()),
            // A type with `@deriving(Json)` has the keys of its `Codec`; one
            // without has its fields' own names.
            Type::Con(TyCon::Named(id), _)
                if !self.plain_json
                    && self.checked.json.contains_key(id)
                    && !self.tags.contains_key(id) =>
            {
                Form::Codec
            }
            Type::Con(TyCon::Named(id), _) => match &self.checked.types.get(id)?.body {
                DeclBody::Record(_) => Form::Record,
                DeclBody::Variant(_) => Form::Variant(self.constructors(ty)),
                DeclBody::Alias(_) => return None,
            },
            _ => return None,
        })
    }

    /// The instance of `toJson` (`writes`) or `fromJson` of the
    /// `Json.Codec` of `ty`, a type with `@deriving(Json)` (T413).
    fn codec_instance(&mut self, ty: &Type, writes: bool, at: Span) -> Option<FuncId> {
        let checked = self.checked;
        let (trait_id, sig) = (checked.traits.iter()).find(|(t, _)| self.res.is_json_codec(**t))?;
        let name = if writes { "toJson" } else { "fromJson" };
        let (member, _) = (sig.members.iter()).find(|(m, _)| self.res.def(*m).name == name)?;
        let operation = (checked.impls.iter())
            .filter(|r| r.trait_def == *trait_id && self.head_seen(r, ty, &[], None).is_some())
            .find_map(|r| r.members.iter().find(|(m, _)| m == member))
            .map(|(_, operation)| *operation)?;
        let (json, error) = self.json_types();
        let used = if writes {
            fun(vec![ty.clone()], json)
        } else {
            fun(
                vec![json],
                Type::Con(TyCon::Result, vec![ty.clone(), error]),
            )
        };
        let mut subst = HashMap::new();
        self.bind_at(&checked.def_types[&operation].ty, &used, &mut subst, at);
        Some(self.instance(operation, subst, at))
    }

    /// The writer or reader of `ty`, written the first time.
    fn json_codec(&mut self, role: Role, ty: &Type, at: Span) -> FuncId {
        let key = (role as u8, self.plain_json, format!("{ty:?}"));
        if let Some(func) = self.json_codecs.get(&key) {
            return *func;
        }
        if let Some(func) = self.endless(std::slice::from_ref(ty), at) {
            return func;
        }
        let stored = self.ty(ty, at);
        let (verb, params, vars) = match role {
            Role::Write => ("toJson", vec![VarId(0)], vec![stored]),
            Role::Body if self.plain_json => ("readPlain", vec![VarId(0)], vec![Ty::Obj]),
            Role::Body => ("readJson", vec![VarId(0)], vec![Ty::Obj]),
            Role::Read => (
                "readJsonAt",
                vec![VarId(0), VarId(1)],
                vec![Ty::Obj, Ty::Obj],
            ),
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
            boxes: Vec::new(),
        });
        self.json_codecs.insert(key, func);
        let name = self.program.functions[func.0 as usize].name.clone();
        let mut builder = Builder::new(self, name, HashMap::new());
        builder.vars = vars;
        match role {
            Role::Write => builder.json_writer(ty, at),
            Role::Body => builder.json_reader(ty, at),
            Role::Read => {
                let body = builder.cx.json_codec(Role::Body, ty, at);
                builder.rooted(body, VarId(1));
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
    fn json_writer(&mut self, ty: &Type, at: Span) {
        let value = VarId(0);
        let (json, _) = self.cx.json_types();
        let Some(form) = self.cx.json_form(ty) else {
            self.json_unsupported(ty, at);
            return;
        };
        let result = match form {
            Form::Int => self.json_call("int", &[value], at),
            Form::Float => self.json_call("float", &[value], at),
            Form::Number(name) => self.json_call(name, &[value], at),
            Form::Bool => self.json_call("bool", &[value], at),
            Form::String => self.json_call("string", &[value], at),
            Form::Json => value,
            Form::Option(inner) => {
                let f = self.writer_closure(&inner, at);
                let concrete = fun(
                    vec![option(inner.clone()), fun(vec![inner], json.clone())],
                    json,
                );
                self.json_generic("optional", concrete, &[value, f], at)
            }
            Form::Array(inner) => {
                let f = self.writer_closure(&inner, at);
                let concrete = fun(
                    vec![array(inner.clone()), fun(vec![inner], json.clone())],
                    json,
                );
                self.json_generic("array", concrete, &[value, f], at)
            }
            Form::Codec => match self.cx.codec_instance(ty, true, at) {
                Some(writer) => self.let_(Ty::Obj, Value::Call(writer, vec![value])),
                None => {
                    self.json_unsupported(ty, at);
                    return;
                }
            },
            Form::Record => self.write_record(value, ty, at),
            Form::Variant(ctors) => {
                self.write_variant(value, ty, &ctors, at);
                return;
            }
            Form::Bytes | Form::Char | Form::Unit | Form::Tuple(_) | Form::Result(..) => {
                self.json_unsupported(ty, at);
                return;
            }
        };
        self.leave(Stmt::Return(result));
    }

    fn write_record(&mut self, value: VarId, ty: &Type, at: Span) -> VarId {
        let (json_t, _) = self.cx.json_types();
        let Some((_, fields)) = self.cx.record(ty) else {
            return self.unit();
        };
        let stored: Vec<Ty> = fields.iter().map(|f| self.cx.ty(&f.ty, at)).collect();
        let places = slots(&stored);
        let mut members = self.json_call("members", &[], at);
        for (i, field) in fields.iter().enumerate() {
            let part = self.field(value, places[i], stored[i]);
            let key = self.text_const(&field.name);
            members = if field.optional {
                let inner = inner_of(&field.ty);
                let f = self.writer_closure(&inner, at);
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
                let writer = self.cx.json_codec(Role::Write, &field.ty, at);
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
                    let writer = s.cx.json_codec(Role::Write, &record, at);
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
                        let writer = s.cx.json_codec(Role::Write, part_ty, at);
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

    fn json_reader(&mut self, ty: &Type, at: Span) {
        let json = VarId(0);
        let Some(form) = self.cx.json_form(ty) else {
            self.json_unsupported(ty, at);
            return;
        };
        let result = match form {
            Form::Int => self.json_call("intAt", &[json], at),
            Form::Float => self.json_call("floatAt", &[json], at),
            Form::Number(name) => self.json_call(&format!("{name}At"), &[json], at),
            Form::Bool => self.json_call("boolAt", &[json], at),
            Form::String => self.json_call("textAt", &[json], at),
            Form::Json => self.json_call("anyAt", &[json], at),
            Form::Option(inner) => {
                let f = self.body_closure(&inner, at);
                let concrete = fun(vec![Type::Error, self.body_type(&inner)], Type::Error);
                self.json_generic("optionAt", concrete, &[json, f], at)
            }
            Form::Array(inner) => {
                let f = self.body_closure(&inner, at);
                let concrete = fun(vec![Type::Error, self.body_type(&inner)], Type::Error);
                self.json_generic("arrayAt", concrete, &[json, f], at)
            }
            Form::Codec => match self.cx.codec_instance(ty, false, at) {
                Some(reader) => self.let_(Ty::Obj, Value::Call(reader, vec![json])),
                None => {
                    self.json_unsupported(ty, at);
                    return;
                }
            },
            Form::Record => {
                self.read_record(json, ty, at);
                return;
            }
            Form::Variant(ctors) => {
                self.read_variant(json, ty, &ctors, at);
                return;
            }
            Form::Bytes => self.json_call("bytesAt", &[json], at),
            Form::Char => self.json_call("charAt", &[json], at),
            Form::Unit => self.json_call("unitAt", &[json], at),
            Form::Result(ok, error) => {
                let f = self.body_closure(&ok, at);
                let g = self.body_closure(&error, at);
                let concrete = fun(
                    vec![Type::Error, self.body_type(&ok), self.body_type(&error)],
                    Type::Error,
                );
                self.json_generic("resultAt", concrete, &[json, f, g], at)
            }
            Form::Tuple(items) => {
                self.read_tuple(json, &items, at);
                return;
            }
        };
        self.leave(Stmt::Return(result));
    }

    /// A tuple, from an array of as many values.
    fn read_tuple(&mut self, json: VarId, items: &[Type], at: Span) {
        let count = self.let_(I64, Value::Const(Const::Int(items.len() as i128)));
        let list = self.json_call("tupleAt", &[json, count], at);
        let xs = self.ok_or_return(list, Ty::Obj);
        let mut values = Vec::new();
        for (i, item) in items.iter().enumerate() {
            let f = self.body_closure(item, at);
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

    fn read_record(&mut self, json: VarId, ty: &Type, at: Span) {
        let Some((tag, fields)) = self.cx.record(ty) else {
            self.give_back_error();
            return;
        };
        let object = self.json_call("objectOf", &[json], at);
        let members = self.ok_or_return(object, Ty::Obj);
        // `Json.find` starts where the last field read left off, which is
        // the first member of its name: no two fields have one name.
        let mut cursor = self.let_(I64, Value::Const(Const::Int(0)));
        let mut values = Vec::new();
        for field in &fields {
            let stored = self.cx.ty(&field.ty, at);
            let key = self.text_const(&field.name);
            let found = self.json_call("find", &[members, key, cursor], at);
            cursor = self.json_call("advance", &[found, cursor], at);
            let value = if field.optional {
                let inner = inner_of(&field.ty);
                let f = self.body_closure(&inner, at);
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
                let reader = self.cx.json_codec(Role::Body, &field.ty, at);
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
        let args = match self.cx.unfold(ty) {
            Type::Con(_, args) => args,
            _ => Vec::new(),
        };
        for &ctor in ctors {
            let ctor_name = self.cx.res.def(ctor).name.clone();
            let number = self.cx.tags[&ctor];
            let want = self.text_const(&ctor_name);
            let same = self.let_(Ty::Bool, Value::Runtime("hex_string_eq", vec![name, want]));
            let (then, _) = self.nested(|s| {
                let types = s.payload_types(ctor, ty);
                let built = if s.cx.checked.types.contains_key(&ctor) {
                    // The inline record's reader builds the variant's object.
                    let record = Type::Con(TyCon::Named(ctor), args.clone());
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
                        let f = s.body_closure(part_ty, at);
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
        let f = self.body_closure(ty, at);
        let concrete = fun(vec![Type::Error, self.body_type(ty)], Type::Error);
        self.json_generic("payloadAt", concrete, &[value, f], at)
    }

    /// A reader of the JSON alone, which gives its error a path relative
    /// to it, becomes the body of this function: the JSON, then the path to
    /// it for an `Error`, the second parameter.
    fn rooted(&mut self, body: FuncId, path: VarId) {
        let result = self.let_(Ty::Obj, Value::Call(body, vec![VarId(0)]));
        let tag = self.let_(I32, Value::Tag(result));
        let one = self.let_(I32, Value::Const(Const::Int(1)));
        let failed = self.let_(Ty::Bool, Value::Compare(CmpOp::Eq, tag, one));
        let (then, _) = self.nested(|s| {
            let error = s.field(result, Some(0), Ty::Obj);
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
    pub(super) fn writer_closure(&mut self, ty: &Type, at: Span) -> VarId {
        let func = self.cx.json_codec(Role::Write, ty, at);
        let param = self.cx.ty(ty, at);
        self.closure_of(func, &[param])
    }

    /// The reader of `ty` that takes the path too, as a closure.
    pub(super) fn reader_closure(&mut self, ty: &Type, at: Span) -> VarId {
        let func = self.cx.json_codec(Role::Read, ty, at);
        self.closure_of(func, &[Ty::Obj, Ty::Obj])
    }

    /// The reader of `ty` of the JSON alone, as a closure.
    fn body_closure(&mut self, ty: &Type, at: Span) -> VarId {
        let func = self.cx.json_codec(Role::Body, ty, at);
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
pub(super) fn inner_of(ty: &Type) -> Type {
    match ty {
        Type::Con(TyCon::Option, args) if !args.is_empty() => args[0].clone(),
        other => other.clone(),
    }
}
