//! The code generator's side of the reflection layer (`hex_types::reflect`,
//! D150, T172). It knows no derive: it lowers
//!
//! - the value a derive computed for a type when compiling (tier 2), for
//!   the function of the trait's module that hands it over, as
//!   `Http.routeTable`: a constant built from [`Const`] at the type the
//!   function returns;
//! - the reading and building of a value by constructor and field as text
//!   ([`TextForm`]): `Http.fromTexts`, `Http.toTexts` and
//!   `Http.constructorOf`, written once per type as functions, which read
//!   numbers with `Int.parse` and the other `parse` functions and write
//!   them with `toString`, and a variant without payloads by its
//!   constructors' names.
//!
//! The derive checked when compiling that every field has a text form, so
//! anything else here is a bug.

use std::collections::HashMap;

use hex_syntax::Span;
use hex_types::reflect::{Const as Computed, TextForm};
use hex_types::{DefId, TyCon, Type};

use super::arrays::{I64, U64};
use super::{slots, Builder, FieldInfo, Lowerer};
use crate::backend::element_size;
use crate::ir::{CmpOp, Const, Conv, FuncId, Function, Stmt, Ty, Value, VarId};

const I32: Ty = Ty::Int {
    bits: 32,
    signed: true,
};

/// The module whose `parse` and `toString` read and write a number type.
fn number_module(ty: &Type) -> Option<&'static str> {
    let Type::Con(con, _) = ty else {
        return None;
    };
    Some(match con {
        TyCon::Int => "Int",
        TyCon::I8 => "I8",
        TyCon::I16 => "I16",
        TyCon::I32 => "I32",
        TyCon::I64 => "I64",
        TyCon::I128 => "I128",
        TyCon::U8 => "U8",
        TyCon::U16 => "U16",
        TyCon::U32 => "U32",
        TyCon::U64 => "U64",
        TyCon::U128 => "U128",
        TyCon::Float => "Float",
        TyCon::F32 => "F32",
        _ => return None,
    })
}

fn option(ty: Type) -> Type {
    Type::Con(TyCon::Option, vec![ty])
}

fn string() -> Type {
    Type::Con(TyCon::String, Vec::new())
}

impl Lowerer<'_> {
    /// The function writing `form` for values of the type `ty`, written
    /// the first time.
    fn text_form(&mut self, form: TextForm, ty: &Type, at: Span) -> FuncId {
        let ty = self.unfold(ty);
        let key = format!("text form {form:?} {ty:?}");
        if let Some(func) = self.wrappers.get(&key) {
            return *func;
        }
        let stored = self.ty(&ty, at);
        let (name, params, vars, ret) = match form {
            TextForm::Build => (
                "fromTexts",
                vec![VarId(0), VarId(1), VarId(2)],
                vec![Ty::Obj, I64, Ty::Obj],
                Ty::Obj,
            ),
            TextForm::Texts => (
                "toTexts",
                vec![VarId(0), VarId(1)],
                vec![Ty::Obj, stored],
                Ty::Obj,
            ),
            TextForm::Constructor => (
                "constructorOf",
                vec![VarId(0), VarId(1)],
                vec![Ty::Obj, stored],
                I64,
            ),
        };
        let func = self.add(Function {
            name: format!("{name}({})", self.show(&ty)),
            export: None,
            conv: Conv::Hex,
            params,
            ret,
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
        builder.vars = vars;
        match form {
            TextForm::Build => builder.build_from_texts(&ty, at),
            TextForm::Texts => builder.texts_of(&ty, at),
            TextForm::Constructor => builder.constructor_index(&ty, at),
        }
        let (vars, body) = builder.into_parts();
        let target = &mut self.program.functions[func.0 as usize];
        target.vars = vars;
        target.body = body;
        func
    }

    /// The function reading (`read`) or writing the name of a constructor
    /// without payload of `ty`, written the first time.
    fn enum_text(&mut self, read: bool, ty: &Type, at: Span) -> FuncId {
        let ty = self.unfold(ty);
        let key = format!("enum text {read} {ty:?}");
        if let Some(func) = self.wrappers.get(&key) {
            return *func;
        }
        let stored = self.ty(&ty, at);
        let verb = if read { "fromName" } else { "nameOf" };
        let func = self.add(Function {
            name: format!("{verb}({})", self.show(&ty)),
            export: None,
            conv: Conv::Hex,
            params: vec![VarId(0)],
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
        builder.vars = vec![if read { Ty::Obj } else { stored }];
        builder.enum_function(read, &ty, at);
        let (vars, body) = builder.into_parts();
        let target = &mut self.program.functions[func.0 as usize];
        target.vars = vars;
        target.body = body;
        func
    }

    /// The type argument of the derive's table type, `'r` of
    /// `routeTable<'r>`: the type the derive computed it for.
    fn derived_for(&self, ty: &Type) -> Option<DefId> {
        let Type::Con(TyCon::Named(_), args) = self.unfold(ty) else {
            return None;
        };
        match args.first().map(|a| self.unfold(a)) {
            Some(Type::Con(TyCon::Named(id), _)) => Some(id),
            _ => None,
        }
    }
}

impl Builder<'_, '_> {
    /// `function()` of the trait's module, which gives what a derive
    /// computed for the type in its type, `ret`.
    pub(super) fn computed_value(&mut self, function: &str, ret: &Type, at: Span) -> VarId {
        let value = self
            .cx
            .derived_for(ret)
            .and_then(|id| self.cx.checked.computed.get(&(id, function.to_string())))
            .cloned();
        match value {
            Some(value) => self.constant(&value, ret, at),
            None => {
                let shown = self.cx.show(ret);
                self.cx
                    .unsupported(&format!("`{function}` for `{shown}`"), "T172", at);
                self.unit()
            }
        }
    }

    /// `value` built as a value of type `ty`.
    fn constant(&mut self, value: &Computed, ty: &Type, at: Span) -> VarId {
        match value {
            Computed::Int(n) => {
                let stored = self.cx.ty(ty, at);
                self.let_(stored, Value::Const(Const::Int(*n)))
            }
            Computed::Bool(b) => self.let_(Ty::Bool, Value::Const(Const::Bool(*b))),
            Computed::String(text) => self.text_const(text),
            Computed::Array(items) => {
                let element = self.cx.element_type(ty).unwrap_or(Type::Error);
                let values: Vec<VarId> = items
                    .iter()
                    .map(|item| self.constant(item, &element, at))
                    .collect();
                self.array_of(&element, values, at)
            }
            Computed::Fields(parts) => {
                let (tag, types): (u32, Vec<Type>) = match self.cx.unfold(ty) {
                    Type::Tuple(items) => (0, items),
                    other => match self.cx.record(&other) {
                        Some((tag, fields)) => (tag, fields.into_iter().map(|f| f.ty).collect()),
                        None => (0, Vec::new()),
                    },
                };
                let values = parts
                    .iter()
                    .zip(&types)
                    .map(|(part, ty)| self.constant(part, ty, at))
                    .collect();
                self.construct_fields(tag, values)
            }
        }
    }

    /// The name and the JSON key of each field of the record `ty`, one after
    /// the other in an `array<string>`; empty when it does not derive
    /// `Json`.
    pub(super) fn field_keys(&mut self, ty: &Type, at: Span) -> VarId {
        let fields = match self.cx.unfold(ty) {
            Type::Con(TyCon::Named(id), _) => self.cx.checked.json.get(&id).cloned(),
            _ => None,
        };
        let texts = fields
            .unwrap_or_default()
            .iter()
            .flat_map(|field| [&field.name, &field.key])
            .map(|text| self.text_const(text))
            .collect();
        self.array_of(&string(), texts, at)
    }

    /// A new array of `element`s holding `values`.
    pub(super) fn array_of(&mut self, element: &Type, values: Vec<VarId>, at: Span) -> VarId {
        let stored = self.cx.ty(element, at);
        let len = self.let_(U64, Value::Const(Const::Int(values.len() as i128)));
        let size = self.let_(U64, Value::Const(Const::Int(element_size(stored).into())));
        let objects = self.let_(Ty::Bool, Value::Const(Const::Bool(stored == Ty::Obj)));
        let array = self.let_(
            Ty::Obj,
            Value::Runtime("hex_array_new", vec![len, size, objects]),
        );
        if stored != Ty::Unit {
            for (i, value) in values.into_iter().enumerate() {
                let index = self.let_(I64, Value::Const(Const::Int(i as i128)));
                self.push(Stmt::StoreElement(array, index, value));
            }
        }
        array
    }

    /// A call of the [`TextForm`] function for `ty` on `args`.
    pub(super) fn text_form_call(
        &mut self,
        form: TextForm,
        ty: &Type,
        args: &[VarId],
        at: Span,
    ) -> VarId {
        let func = self.cx.text_form(form, ty, at);
        let ret = self.cx.program.functions[func.0 as usize].ret;
        self.let_(ret, Value::Call(func, args.to_vec()))
    }

    /// The constructors of the variant `ty` with their tags, and the record
    /// type of each one's payload, if it has one.
    fn text_constructors(&mut self, ty: &Type) -> Vec<(u32, Option<Type>, DefId)> {
        self.cx
            .constructors(ty)
            .into_iter()
            .map(|ctor| {
                let record = self
                    .cx
                    .checked
                    .types
                    .contains_key(&ctor)
                    .then(|| Type::Con(TyCon::Named(ctor), Vec::new()));
                (self.cx.tags[&ctor], record, ctor)
            })
            .collect()
    }

    /// An intrinsic of an integer module, which needs no module loaded.
    fn cx_integer(
        &mut self,
        int: &hex_types::stdlib::IntegerType,
        name: &str,
        args: &[VarId],
        at: Span,
    ) -> VarId {
        match self.integer_intrinsic(int, name, args, at) {
            Some(value) => value,
            None => self.unit(),
        }
    }

    /// `if cond { then }`.
    fn when(&mut self, cond: VarId, then: impl FnOnce(&mut Self)) {
        let (then, _) = self.nested(then);
        self.push(Stmt::If {
            cond,
            then,
            else_: Vec::new(),
        });
    }

    fn int_const(&mut self, ty: Ty, n: i128) -> VarId {
        self.let_(ty, Value::Const(Const::Int(n)))
    }

    /// `fromTexts(table, k, texts)`: constructor `k` of `ty`, its fields
    /// read from `texts` in order; `None` when a field that is not
    /// optional has no text, or a text does not read.
    fn build_from_texts(&mut self, ty: &Type, at: Span) {
        let (k, texts) = (VarId(1), VarId(2));
        let wanted = option(ty.clone());
        for (index, (tag, record, _)) in self.text_constructors(ty).into_iter().enumerate() {
            let number = self.int_const(I64, index as i128);
            let is = self.let_(Ty::Bool, Value::Compare(CmpOp::Eq, k, number));
            self.when(is, |s| {
                let built = match &record {
                    None => s.construct_fields(tag, Vec::new()),
                    Some(record) => {
                        let (_, fields) = s.cx.record(record).unwrap_or((tag, Vec::new()));
                        let mut values = Vec::new();
                        for (j, field) in fields.iter().enumerate() {
                            let index = s.int_const(I64, j as i128);
                            let text = s.let_(Ty::Obj, Value::Element(texts, index));
                            let optional = s.may_be_left_out(field);
                            values.push(s.read_field(text, &field.ty, optional, &wanted, at));
                        }
                        s.construct_fields(tag, values)
                    }
                };
                let some = s.some_of(&wanted, built, at);
                s.leave(Stmt::Return(some));
            });
        }
        let none = self.none_of(&wanted, at);
        self.leave(Stmt::Return(none));
    }

    /// Whether `field` holds an `option`: `w: option<int>` is the same as
    /// `w?: int` here (D335).
    fn may_be_left_out(&self, field: &FieldInfo) -> bool {
        field.optional || matches!(self.cx.unfold(&field.ty), Type::Con(TyCon::Option, _))
    }

    /// The value of a field of type `ty` (`option<...>` when `optional`)
    /// from `text`, an `option<string>`; returns `None` of `wanted` from
    /// the function when it does not read.
    fn read_field(
        &mut self,
        text: VarId,
        ty: &Type,
        optional: bool,
        wanted: &Type,
        at: Span,
    ) -> VarId {
        let texts = option(string());
        let tag = self.tag_of(text, &texts, at);
        let zero = self.int_const(I32, 0);
        let missing = self.let_(Ty::Bool, Value::Compare(CmpOp::Eq, tag, zero));
        if optional {
            let result = self.var(Ty::Obj);
            let (then, _) = self.nested(|s| {
                let none = s.none_of(ty, at);
                s.push(Stmt::Assign(result, none));
            });
            let inner = match self.cx.unfold(ty) {
                Type::Con(TyCon::Option, args) => args[0].clone(),
                other => other,
            };
            let (else_, _) = self.nested(|s| {
                let present = s.payload_of(text, &texts, Ty::Obj, at);
                let value = s.read_text(present, &inner, wanted, at);
                let some = s.some_of(ty, value, at);
                s.push(Stmt::Assign(result, some));
            });
            self.push(Stmt::If {
                cond: missing,
                then,
                else_,
            });
            return result;
        }
        self.when(missing, |s| {
            let none = s.none_of(wanted, at);
            s.leave(Stmt::Return(none));
        });
        let present = self.payload_of(text, &texts, Ty::Obj, at);
        self.read_text(present, ty, wanted, at)
    }

    /// `text` read as a value of `ty`: a number, a string, or a constructor
    /// without payload by its name; returns `None` of `wanted` from the
    /// function when it does not read.
    fn read_text(&mut self, text: VarId, ty: &Type, wanted: &Type, at: Span) -> VarId {
        let ty = self.cx.unfold(ty);
        if matches!(ty, Type::Con(TyCon::String, _)) {
            return text;
        }
        if let Some(module) = number_module(&ty) {
            // The runtime reads it, as `Int.parse` and `Float.parse` do,
            // without their modules: `parsesAs` and `parsedAs` (T149).
            let (reads, value) = match hex_types::stdlib::INTEGER_TYPES
                .iter()
                .find(|int| int.module == module)
            {
                Some(int) => {
                    let ten = self.int_const(I64, 10);
                    let reads = self.cx_integer(int, "parsesAs", &[text, ten], at);
                    (reads, Some((int, ten)))
                }
                None => {
                    let symbol = if module == "F32" {
                        "hex_f32_is_decimal"
                    } else {
                        "hex_float_is_decimal"
                    };
                    (
                        self.let_(Ty::Bool, Value::Runtime(symbol, vec![text])),
                        None,
                    )
                }
            };
            let no = self.let_(Ty::Bool, Value::Const(Const::Bool(false)));
            let failed = self.let_(Ty::Bool, Value::Compare(CmpOp::Eq, reads, no));
            self.when(failed, |s| {
                let none = s.none_of(wanted, at);
                s.leave(Stmt::Return(none));
            });
            return match value {
                Some((int, ten)) => self.cx_integer(int, "parsedAs", &[text, ten], at),
                None => {
                    let (symbol, stored) = if module == "F32" {
                        ("hex_f32_from_decimal", Ty::F32)
                    } else {
                        ("hex_float_from_decimal", Ty::F64)
                    };
                    self.let_(stored, Value::Runtime(symbol, vec![text]))
                }
            };
        }
        // A variant without payloads, by its constructors' names.
        let read = self.cx.enum_text(true, &ty, at);
        let parsed = self.let_(Ty::Obj, Value::Call(read, vec![text]));
        let parsed_ty = option(ty.clone());
        let tag = self.tag_of(parsed, &parsed_ty, at);
        let zero = self.int_const(I32, 0);
        let failed = self.let_(Ty::Bool, Value::Compare(CmpOp::Eq, tag, zero));
        self.when(failed, |s| {
            let none = s.none_of(wanted, at);
            s.leave(Stmt::Return(none));
        });
        let stored = self.cx.ty(&ty, at);
        self.payload_of(parsed, &parsed_ty, stored, at)
    }

    /// `toTexts(table, value)`: the texts of the fields of `value`'s
    /// constructor, in order, `None` for an optional field left out.
    fn texts_of(&mut self, ty: &Type, at: Span) {
        let value = VarId(1);
        let texts = option(string());
        let tag = self.tag_of(value, ty, at);
        for (number, record, _) in self.text_constructors(ty) {
            let want = self.int_const(I32, number.into());
            let is = self.let_(Ty::Bool, Value::Compare(CmpOp::Eq, tag, want));
            self.when(is, |s| {
                let mut items = Vec::new();
                if let Some(record) = &record {
                    let (_, fields) = s.cx.record(record).unwrap_or((number, Vec::new()));
                    let stored: Vec<Ty> = fields.iter().map(|f| s.cx.ty(&f.ty, at)).collect();
                    let places = slots(&stored);
                    for (j, field) in fields.iter().enumerate() {
                        let part = s.field(value, places[j], stored[j]);
                        let optional = s.may_be_left_out(field);
                        items.push(s.field_text(part, &field.ty, optional, at));
                    }
                }
                let array = s.array_of(&texts, items, at);
                s.leave(Stmt::Return(array));
            });
        }
        self.leave(Stmt::Unreachable);
    }

    /// The text of a field, as an `option<string>`.
    fn field_text(&mut self, part: VarId, ty: &Type, optional: bool, at: Span) -> VarId {
        let texts = option(string());
        if !optional {
            let text = self.write_text(part, ty, at);
            return self.some_of(&texts, text, at);
        }
        let inner = match self.cx.unfold(ty) {
            Type::Con(TyCon::Option, args) => args[0].clone(),
            other => other,
        };
        let tag = self.tag_of(part, ty, at);
        let zero = self.int_const(I32, 0);
        let missing = self.let_(Ty::Bool, Value::Compare(CmpOp::Eq, tag, zero));
        let result = self.var(Ty::Obj);
        let (then, _) = self.nested(|s| {
            let none = s.none_of(&texts, at);
            s.push(Stmt::Assign(result, none));
        });
        let (else_, _) = self.nested(|s| {
            let stored = s.cx.ty(&inner, at);
            let present = s.payload_of(part, ty, stored, at);
            let text = s.write_text(present, &inner, at);
            let some = s.some_of(&texts, text, at);
            s.push(Stmt::Assign(result, some));
        });
        self.push(Stmt::If {
            cond: missing,
            then,
            else_,
        });
        result
    }

    /// `value` of type `ty` as text: a number by `toString`, a string as it
    /// is, a constructor without payload by its name.
    fn write_text(&mut self, value: VarId, ty: &Type, at: Span) -> VarId {
        let ty = self.cx.unfold(ty);
        if matches!(ty, Type::Con(TyCon::String, _)) {
            return value;
        }
        if number_module(&ty).is_some() {
            // As `${n}` writes it, which `parse` reads back.
            return match self.show(value, &ty, at) {
                Some(text) => text,
                None => self.text_const(""),
            };
        }
        let write = self.cx.enum_text(false, &ty, at);
        self.let_(Ty::Obj, Value::Call(write, vec![value]))
    }

    /// The function reading a constructor without payload of `ty` from its
    /// name (`string => option<ty>`), or writing its name (`ty => string`).
    fn enum_function(&mut self, read: bool, ty: &Type, at: Span) {
        let value = VarId(0);
        let wanted = option(ty.clone());
        let tag = if read {
            None
        } else {
            Some(self.tag_of(value, ty, at))
        };
        for (number, _, ctor) in self.text_constructors(ty) {
            let name = self.cx.res.def(ctor).name.clone();
            let is = match tag {
                None => {
                    let want = self.text_const(&name);
                    self.let_(Ty::Bool, Value::Runtime("hex_string_eq", vec![value, want]))
                }
                Some(tag) => {
                    let want = self.int_const(I32, number.into());
                    self.let_(Ty::Bool, Value::Compare(CmpOp::Eq, tag, want))
                }
            };
            self.when(is, |s| {
                let result = if read {
                    let built = s.construct_fields(number, Vec::new());
                    s.some_of(&wanted, built, at)
                } else {
                    s.text_const(&name)
                };
                s.leave(Stmt::Return(result));
            });
        }
        if read {
            let none = self.none_of(&wanted, at);
            self.leave(Stmt::Return(none));
        } else {
            self.leave(Stmt::Unreachable);
        }
    }

    /// `constructorOf(table, value)`: the index of `value`'s constructor.
    fn constructor_index(&mut self, ty: &Type, at: Span) {
        let value = VarId(1);
        let tag = self.tag_of(value, ty, at);
        for (index, (number, _, _)) in self.text_constructors(ty).into_iter().enumerate() {
            let want = self.int_const(I32, number.into());
            let is = self.let_(Ty::Bool, Value::Compare(CmpOp::Eq, tag, want));
            self.when(is, |s| {
                let index = s.int_const(I64, index as i128);
                s.leave(Stmt::Return(index));
            });
        }
        self.leave(Stmt::Unreachable);
    }
}
