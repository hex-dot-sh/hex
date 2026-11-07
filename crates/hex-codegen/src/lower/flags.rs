//! `Flag.parse` for a record with `@deriving(flags)` (D39, D48, T59).
//!
//! `Flag.pieces` splits each argument. This writes one function per record:
//! it starts from `~defaults` when that was passed, then applies flags.
//! `--name value` and `--name=value` both supply a value. A `bool` is true
//! when the flag is present, or the value of `--name=true` / `--name=false`.
//! A missing `int`, `float` or `string` is `MissingFlag` unless defaults
//! gave it one. `--help` is `UnknownFlag` in M2.

use std::collections::HashMap;

use hex_syntax::Span;
use hex_types::{flag_name, DeclBody, TyCon, Type};

use super::{slots, Builder, Lowerer};
use crate::ir::{ArithOp, CmpOp, Const, Conv, FuncId, Function, Stmt, Ty, Value, VarId};

const I64: Ty = Ty::Int {
    bits: 64,
    signed: true,
};
const I32: Ty = Ty::Int {
    bits: 32,
    signed: true,
};

#[derive(Clone, Copy)]
enum Scalar {
    Int,
    Float,
    Bool,
    String,
}

enum Kind {
    Int,
    Float,
    Bool,
    String,
    /// `option` of a scalar, including an optional field (`name?: int`).
    Option(Scalar),
}

struct Field {
    /// The name after `--`, such as `max-conn`.
    name: String,
    /// `--max-conn`.
    flag: String,
    kind: Kind,
    slot: Option<u32>,
    storage: Ty,
    /// `int`, `float` and `string` must appear or come from defaults.
    required: bool,
}

struct State {
    value: VarId,
    seen: VarId,
}

/// Names shared while one record's parser is written.
#[derive(Clone, Copy)]
struct Parse<'a> {
    fields: &'a [Field],
    state: &'a [State],
    tags: &'a Tags,
    pieces: VarId,
    index: VarId,
    len: VarId,
    at: Span,
}

/// How `Flag.intValue` / `Flag.floatValue` fills one field.
#[derive(Clone, Copy)]
struct Number<'a> {
    expected: &'a str,
    function: &'a str,
    wrap: bool,
}

/// Tags of `flagError` and of `Flag.piece`.
struct Tags {
    unknown: u32,
    missing: u32,
    missing_value: u32,
    invalid: u32,
    unexpected: u32,
    argument: u32,
    bare: u32,
    positional: u32,
}

impl Lowerer<'_> {
    /// The parser for the record type `ty`, written the first time.
    pub(super) fn flag_parser(&mut self, ty: &Type, at: Span) -> Option<FuncId> {
        let Type::Con(TyCon::Named(id), _) = ty else {
            return None;
        };
        if !self.checked.flags.contains(id) {
            return None;
        }
        if let Some(func) = self.flag_parsers.get(id) {
            return Some(*func);
        }
        let func = self.add(Function {
            name: format!("flags({})", self.show(ty)),
            export: None,
            conv: Conv::Hex,
            params: vec![VarId(0), VarId(1)],
            ret: Ty::Obj,
            vars: Vec::new(),
            body: Vec::new(),
            entry_cleanup: Vec::new(),
            borrowed: Vec::new(),
        });
        self.flag_parsers.insert(*id, func);
        let name = self.program.functions[func.0 as usize].name.clone();
        let mut builder = Builder::new(self, name, HashMap::new());
        builder.vars = vec![Ty::Obj, Ty::Obj];
        builder.emit_flag_parser(ty, at);
        let (vars, body) = (builder.vars, builder.body);
        let target = &mut self.program.functions[func.0 as usize];
        target.vars = vars;
        target.body = body;
        Some(func)
    }

    fn variant_tag(&self, module: &str, type_name: &str, ctor: &str) -> Option<u32> {
        for (id, decl) in &self.checked.types {
            if decl.name != type_name {
                continue;
            }
            let def = self.res.def(*id);
            let file = self.res.file_modules.get(def.file as usize)?;
            if file != module {
                continue;
            }
            let DeclBody::Variant(ctors) = &decl.body else {
                continue;
            };
            let ctor = ctors.iter().find(|c| c.name == ctor)?;
            return self.tags.get(&ctor.id).copied();
        }
        None
    }
}

impl Builder<'_, '_> {
    /// `Flag.read(args, defaults)`: run the parser for the record inside
    /// the `option`.
    pub(super) fn flag_read(
        &mut self,
        args: VarId,
        defaults: VarId,
        defaults_ty: &Type,
        span: Span,
    ) -> VarId {
        let inner = match self.cx.unfold(defaults_ty) {
            Type::Con(TyCon::Option, args) if !args.is_empty() => args[0].clone(),
            other => other,
        };
        let Some(func) = self.cx.flag_parser(&inner, span) else {
            self.cx
                .unsupported("`Flag.parse` for this type", "T59", span);
            return self.unit();
        };
        self.let_(Ty::Obj, Value::Call(func, vec![args, defaults]))
    }

    fn emit_flag_parser(&mut self, ty: &Type, at: Span) {
        let Some(fields) = self.flag_fields(ty, at) else {
            self.cx
                .unsupported("`Flag.parse` for this record", "T59", at);
            self.give_back_unit();
            return;
        };
        let Some(tags) = self.flag_tags() else {
            self.cx.unsupported("`flagError`", "T59", at);
            self.give_back_unit();
            return;
        };
        let Some(pieces_fn) = self.stdlib_body("Flag", "pieces", at) else {
            self.cx.unsupported("`Flag.pieces`", "T59", at);
            self.give_back_unit();
            return;
        };
        let pieces = self.let_(Ty::Obj, Value::Call(pieces_fn, vec![VarId(0)]));
        let len = self.let_(I64, Value::Length(pieces));
        let has_default = self.is_some(VarId(1));
        let mut state = Vec::new();
        for field in &fields {
            let value = self.var(field.storage);
            let zero = self.zero(field);
            self.push(Stmt::Assign(value, zero));
            let seen = self.var(Ty::Bool);
            let no = self.bool(false);
            self.push(Stmt::Assign(seen, no));
            state.push(State { value, seen });
        }
        let (from_default, _) = self.nested(|s| {
            let record = s.field(VarId(1), Some(0), Ty::Obj);
            for (field, slot) in fields.iter().zip(&state) {
                let got = s.field(record, field.slot, field.storage);
                s.push(Stmt::Assign(slot.value, got));
                if field.required {
                    let yes = s.bool(true);
                    s.push(Stmt::Assign(slot.seen, yes));
                }
            }
        });
        self.push(Stmt::If {
            cond: has_default,
            then: from_default,
            else_: Vec::new(),
        });

        let index = self.var(I64);
        let zero = self.let_(I64, Value::Const(Const::Int(0)));
        self.push(Stmt::Assign(index, zero));
        let at_loc = self.cx.loc(at);
        let (body, _) = self.nested(|s| {
            let done = s.let_(Ty::Bool, Value::Compare(CmpOp::Ge, index, len));
            let (stop, _) = s.nested(|s| {
                s.leave(Stmt::Break);
            });
            s.push(Stmt::If {
                cond: done,
                then: stop,
                else_: Vec::new(),
            });
            let piece = s.let_(Ty::Obj, Value::Element(pieces, index));
            let parse = Parse {
                fields: &fields,
                state: &state,
                tags: &tags,
                pieces,
                index,
                len,
                at,
            };
            s.one_argument(piece, &parse);
        });
        let (step, _) = self.nested(|s| {
            let one = s.let_(I64, Value::Const(Const::Int(1)));
            let next = s.let_(I64, Value::Arith(ArithOp::WrappingAdd, index, one, at_loc));
            s.push(Stmt::Assign(index, next));
        });
        self.push(Stmt::Loop {
            body,
            step,
            held: Vec::new(),
        });

        for (field, slot) in fields.iter().zip(&state) {
            if !field.required {
                continue;
            }
            let missing = self.let_(Ty::Bool, Value::Not(slot.seen));
            let flag = field.flag.clone();
            let (then, _) = self.nested(|s| {
                let text = s.str_val(&flag);
                s.fail_text(tags.missing, text);
            });
            self.push(Stmt::If {
                cond: missing,
                then,
                else_: Vec::new(),
            });
        }
        let values: Vec<VarId> = state.iter().map(|s| s.value).collect();
        let tag = self.cx.record(ty).map(|(tag, _)| tag).unwrap_or(0);
        let record = self.construct_fields(tag, values);
        let ok = self.construct_fields(0, vec![record]);
        self.leave(Stmt::Return(ok));
    }

    /// One element of `Flag.pieces`. An argument after `--` is positional,
    /// and a flags record has no positional fields (D52).
    fn one_argument(&mut self, piece: VarId, parse: &Parse<'_>) {
        let tag = self.let_(I32, Value::Tag(piece));
        let is_positional = self.tag_is(tag, parse.tags.positional);
        let (positional, _) = self.nested(|s| {
            let text = s.field(piece, Some(0), Ty::Obj);
            s.fail_text(parse.tags.unexpected, text);
        });
        self.push(Stmt::If {
            cond: is_positional,
            then: positional,
            else_: Vec::new(),
        });
        let is_argument = self.tag_is(tag, parse.tags.argument);
        let is_bare = self.tag_is(tag, parse.tags.bare);
        let (argument, _) = self.nested(|s| s.on_argument(piece, parse.tags));
        let (bare, _) = self.nested(|s| {
            let name = s.field(piece, Some(0), Ty::Obj);
            s.on_name(name, None, parse);
        });
        let (with_value, _) = self.nested(|s| {
            let name = s.field(piece, Some(0), Ty::Obj);
            let value = s.field(piece, Some(1), Ty::Obj);
            s.on_name(name, Some(value), parse);
        });
        let (rest, _) = self.nested(|s| {
            s.push(Stmt::If {
                cond: is_bare,
                then: bare,
                else_: with_value,
            });
        });
        self.push(Stmt::If {
            cond: is_argument,
            then: argument,
            else_: rest,
        });
    }

    fn on_argument(&mut self, piece: VarId, tags: &Tags) {
        let text = self.field(piece, Some(0), Ty::Obj);
        let dash = self.str_val("-");
        let flagged = self.let_(
            Ty::Bool,
            Value::Runtime("hex_string_starts_with", vec![text, dash]),
        );
        let (unknown, _) = self.nested(|s| s.fail_text(tags.unknown, text));
        let (positional, _) = self.nested(|s| s.fail_text(tags.unexpected, text));
        self.push(Stmt::If {
            cond: flagged,
            then: unknown,
            else_: positional,
        });
    }

    /// `value` is `Some` for `--name=value` and `None` for a bare `--name`.
    fn on_name(&mut self, name: VarId, value: Option<VarId>, parse: &Parse<'_>) {
        let matched = self.var(Ty::Bool);
        let no = self.bool(false);
        self.push(Stmt::Assign(matched, no));
        for (i, field) in parse.fields.iter().enumerate() {
            let want = self.str_val(&field.name);
            let same = self.string_eq(name, want);
            let flag = field.flag.clone();
            let (then, _) = self.nested(|s| {
                let yes = s.bool(true);
                s.push(Stmt::Assign(matched, yes));
                match value {
                    Some(text) => s.store_text(i, field, text, parse),
                    None if field.bare_bool() => s.store_bool(i, field, parse.state, true),
                    None => s.take_next(i, field, &flag, parse),
                }
            });
            self.push(Stmt::If {
                cond: same,
                then,
                else_: Vec::new(),
            });
        }
        let unknown = self.let_(Ty::Bool, Value::Not(matched));
        let (then, _) = self.nested(|s| {
            let dashes = s.str_val("--");
            let text = s.let_(
                Ty::Obj,
                Value::Runtime("hex_string_concat", vec![dashes, name]),
            );
            s.fail_text(parse.tags.unknown, text);
        });
        self.push(Stmt::If {
            cond: unknown,
            then,
            else_: Vec::new(),
        });
    }

    /// `--name value`: the next piece must be an argument that does not
    /// start with `--`, so `--offset -5` and `--name -` give a value.
    fn take_next(&mut self, index_field: usize, field: &Field, flag: &str, parse: &Parse<'_>) {
        let at_loc = self.cx.loc(parse.at);
        let one = self.let_(I64, Value::Const(Const::Int(1)));
        let next_i = self.let_(
            I64,
            Value::Arith(ArithOp::WrappingAdd, parse.index, one, at_loc),
        );
        let end = self.let_(Ty::Bool, Value::Compare(CmpOp::Ge, next_i, parse.len));
        let flag_text = self.str_val(flag);
        let (missing, _) = self.nested(|s| s.fail_text(parse.tags.missing_value, flag_text));
        self.push(Stmt::If {
            cond: end,
            then: missing,
            else_: Vec::new(),
        });
        let next = self.let_(Ty::Obj, Value::Element(parse.pieces, next_i));
        let tag = self.let_(I32, Value::Tag(next));
        let is_argument = self.tag_is(tag, parse.tags.argument);
        let (not_argument, _) = self.nested(|s| s.fail_text(parse.tags.missing_value, flag_text));
        let no = self.let_(Ty::Bool, Value::Not(is_argument));
        self.push(Stmt::If {
            cond: no,
            then: not_argument,
            else_: Vec::new(),
        });
        let text = self.field(next, Some(0), Ty::Obj);
        let dashes = self.str_val("--");
        let flagged = self.let_(
            Ty::Bool,
            Value::Runtime("hex_string_starts_with", vec![text, dashes]),
        );
        let (is_flag, _) = self.nested(|s| s.fail_text(parse.tags.missing_value, flag_text));
        self.push(Stmt::If {
            cond: flagged,
            then: is_flag,
            else_: Vec::new(),
        });
        self.store_text(index_field, field, text, parse);
        self.push(Stmt::Assign(parse.index, next_i));
    }

    fn store_bool(&mut self, index: usize, field: &Field, state: &[State], value: bool) {
        let stored = match &field.kind {
            Kind::Option(Scalar::Bool) => {
                let bit = self.bool(value);
                self.construct_fields(1, vec![bit])
            }
            _ => self.bool(value),
        };
        self.push(Stmt::Assign(state[index].value, stored));
        let yes = self.bool(true);
        self.push(Stmt::Assign(state[index].seen, yes));
    }

    fn store_text(&mut self, index: usize, field: &Field, text: VarId, parse: &Parse<'_>) {
        match &field.kind {
            Kind::String => self.store_raw(index, parse.state, text),
            Kind::Option(Scalar::String) => {
                let some = self.construct_fields(1, vec![text]);
                self.store_raw(index, parse.state, some);
            }
            Kind::Bool | Kind::Option(Scalar::Bool) => {
                self.store_parsed_bool(index, field, parse.state, parse.tags, text)
            }
            Kind::Int => self.store_number(
                index,
                field,
                text,
                &Number {
                    expected: "int",
                    function: "intValue",
                    wrap: false,
                },
                parse,
            ),
            Kind::Option(Scalar::Int) => self.store_number(
                index,
                field,
                text,
                &Number {
                    expected: "int",
                    function: "intValue",
                    wrap: true,
                },
                parse,
            ),
            Kind::Float => self.store_number(
                index,
                field,
                text,
                &Number {
                    expected: "float",
                    function: "floatValue",
                    wrap: false,
                },
                parse,
            ),
            Kind::Option(Scalar::Float) => self.store_number(
                index,
                field,
                text,
                &Number {
                    expected: "float",
                    function: "floatValue",
                    wrap: true,
                },
                parse,
            ),
        }
    }

    fn store_raw(&mut self, index: usize, state: &[State], value: VarId) {
        self.push(Stmt::Assign(state[index].value, value));
        let yes = self.bool(true);
        self.push(Stmt::Assign(state[index].seen, yes));
    }

    fn store_parsed_bool(
        &mut self,
        index: usize,
        field: &Field,
        state: &[State],
        tags: &Tags,
        text: VarId,
    ) {
        let truth = self.str_val("true");
        let falsity = self.str_val("false");
        let is_true = self.string_eq(text, truth);
        let is_false = self.string_eq(text, falsity);
        let (yes, _) = self.nested(|s| s.store_bool(index, field, state, true));
        let (no, _) = self.nested(|s| s.store_bool(index, field, state, false));
        let (bad, _) = self.nested(|s| s.invalid(field, tags, text, "bool"));
        let (choose, _) = self.nested(|s| {
            s.push(Stmt::If {
                cond: is_false,
                then: no,
                else_: bad,
            });
        });
        self.push(Stmt::If {
            cond: is_true,
            then: yes,
            else_: choose,
        });
    }

    fn store_number(
        &mut self,
        index: usize,
        field: &Field,
        text: VarId,
        spec: &Number<'_>,
        parse: &Parse<'_>,
    ) {
        let Some(body) = self.stdlib_body("Flag", spec.function, parse.at) else {
            self.cx
                .unsupported(&format!("`Flag.{}`", spec.function), "T59", parse.at);
            return;
        };
        let parsed = self.let_(Ty::Obj, Value::Call(body, vec![text]));
        let some = self.is_some(parsed);
        let storage = match &field.kind {
            Kind::Float | Kind::Option(Scalar::Float) => Ty::F64,
            _ => I64,
        };
        let (ok, _) = self.nested(|s| {
            let number = s.field(parsed, Some(0), storage);
            let value = if spec.wrap {
                s.construct_fields(1, vec![number])
            } else {
                number
            };
            s.store_raw(index, parse.state, value);
        });
        let (bad, _) = self.nested(|s| s.invalid(field, parse.tags, text, spec.expected));
        self.push(Stmt::If {
            cond: some,
            then: ok,
            else_: bad,
        });
    }

    fn invalid(&mut self, field: &Field, tags: &Tags, value: VarId, expected: &str) {
        let flag = self.str_val(&field.flag);
        let expected = self.str_val(expected);
        let err = self.construct_fields(tags.invalid, vec![flag, value, expected]);
        self.fail(err);
    }

    fn fail_text(&mut self, tag: u32, text: VarId) {
        let err = self.construct_fields(tag, vec![text]);
        self.fail(err);
    }

    fn fail(&mut self, err: VarId) {
        let result = self.construct_fields(1, vec![err]);
        self.leave(Stmt::Return(result));
    }

    fn flag_fields(&mut self, ty: &Type, at: Span) -> Option<Vec<Field>> {
        let (_, info) = self.cx.record(ty)?;
        let stored: Vec<Ty> = info.iter().map(|f| self.cx.ty(&f.ty, at)).collect();
        let places = slots(&stored);
        let mut fields = Vec::new();
        for (i, field) in info.iter().enumerate() {
            let kind = kind_of(&field.ty)?;
            let name = flag_name(&field.name);
            fields.push(Field {
                flag: format!("--{name}"),
                name,
                required: matches!(kind, Kind::Int | Kind::Float | Kind::String),
                kind,
                slot: places[i],
                storage: stored[i],
            });
        }
        Some(fields)
    }

    fn flag_tags(&self) -> Option<Tags> {
        Some(Tags {
            unknown: self.cx.variant_tag("", "flagError", "UnknownFlag")?,
            missing: self.cx.variant_tag("", "flagError", "MissingFlag")?,
            missing_value: self.cx.variant_tag("", "flagError", "MissingValue")?,
            invalid: self.cx.variant_tag("", "flagError", "InvalidValue")?,
            unexpected: self.cx.variant_tag("", "flagError", "UnexpectedArgument")?,
            argument: self.cx.variant_tag("Flag", "piece", "Argument")?,
            bare: self.cx.variant_tag("Flag", "piece", "Bare")?,
            positional: self.cx.variant_tag("Flag", "piece", "Positional")?,
        })
        .and_then(|tags| {
            // `--name=value` is whatever is left after the others.
            self.cx.variant_tag("Flag", "piece", "WithValue")?;
            Some(tags)
        })
    }

    fn zero(&mut self, field: &Field) -> VarId {
        match &field.kind {
            Kind::Int => self.let_(I64, Value::Const(Const::Int(0))),
            Kind::Float => self.let_(Ty::F64, Value::Const(Const::Float(0.0))),
            Kind::Bool => self.bool(false),
            Kind::String => self.str_val(""),
            Kind::Option(_) => self.construct_fields(0, Vec::new()),
        }
    }

    fn is_some(&mut self, value: VarId) -> VarId {
        let tag = self.let_(I32, Value::Tag(value));
        self.tag_is(tag, 1)
    }

    fn tag_is(&mut self, tag: VarId, want: u32) -> VarId {
        let number = self.let_(I32, Value::Const(Const::Int(want.into())));
        self.let_(Ty::Bool, Value::Compare(CmpOp::Eq, tag, number))
    }

    fn string_eq(&mut self, left: VarId, right: VarId) -> VarId {
        self.let_(Ty::Bool, Value::Runtime("hex_string_eq", vec![left, right]))
    }

    fn str_val(&mut self, text: &str) -> VarId {
        let id = self.cx.string(text);
        self.let_(Ty::Obj, Value::Const(Const::Str(id)))
    }

    fn bool(&mut self, value: bool) -> VarId {
        self.let_(Ty::Bool, Value::Const(Const::Bool(value)))
    }

    fn stdlib_body(&mut self, module: &str, name: &str, at: Span) -> Option<FuncId> {
        let id = self.cx.bodies.iter().find_map(|(id, _)| {
            let def = self.cx.res.def(*id);
            let same = def.name == name
                && self
                    .cx
                    .res
                    .file_modules
                    .get(def.file as usize)
                    .is_some_and(|m| m == module);
            same.then_some(*id)
        })?;
        Some(self.cx.instance(id, HashMap::new(), at))
    }

    fn give_back_unit(&mut self) {
        let unit = self.unit();
        self.leave(Stmt::Return(unit));
    }
}

fn kind_of(ty: &Type) -> Option<Kind> {
    let scalar = |ty: &Type| match ty {
        Type::Con(TyCon::Int, _) => Some(Scalar::Int),
        Type::Con(TyCon::Float, _) => Some(Scalar::Float),
        Type::Con(TyCon::Bool, _) => Some(Scalar::Bool),
        Type::Con(TyCon::String, _) => Some(Scalar::String),
        _ => None,
    };
    match ty {
        Type::Con(TyCon::Int, _) => Some(Kind::Int),
        Type::Con(TyCon::Float, _) => Some(Kind::Float),
        Type::Con(TyCon::Bool, _) => Some(Kind::Bool),
        Type::Con(TyCon::String, _) => Some(Kind::String),
        Type::Con(TyCon::Option, args) => Some(Kind::Option(scalar(args.first()?)?)),
        _ => None,
    }
}

impl Field {
    fn bare_bool(&self) -> bool {
        matches!(self.kind, Kind::Bool | Kind::Option(Scalar::Bool))
    }
}
