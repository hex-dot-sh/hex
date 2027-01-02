//! Eq, Ord, Show and Hash for every type, derived structurally (§8, D6,
//! D40, T43, T58).
//!
//! Comparing or showing a number, `bool`, `char`, `unit` or string is one
//! instruction or runtime call. For any other type the compiler writes a
//! function per concrete type the first time one is needed: tuples by
//! element, records by field in declaration order, variants by case order
//! (the tag first), then by payload, arrays element by element (an array
//! that is a prefix of another sorts first, as a string does). These functions call each other for
//! the parts, so recursive types work. They only read their arguments, so
//! they borrow them ([`Value::Borrow`]) and count no references: they read
//! fields with [`Value::Peek`].
//!
//! Show of a compound value writes into a buffer from the runtime
//! (`hex_buf_*`), where strings and chars are written as literals.

use std::collections::HashMap;

use hex_syntax::Span;
use hex_types::types::Param;
use hex_types::{DefId, TyCon, Type};

use super::{slots, Builder, Lowerer};
use crate::ir::{ArithOp, Charge, CmpOp, Const, Conv, FuncId, Function, Stmt, Ty, Value, VarId};

/// What a derived function computes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Derive {
    /// `a == b`, as a `bool`.
    Eq,
    /// -1, 0 or 1, as `compare(a, b)` (D12).
    Compare,
    /// Adds the value's text to a buffer.
    Show,
    /// `hash(value)`, as a non-negative `int` (D40).
    Hash,
}

impl Derive {
    /// The built-in trait and operation an `impl` gives it with (T101).
    fn member(self) -> (&'static str, &'static str) {
        match self {
            Derive::Eq => ("Eq", "equal"),
            Derive::Compare => ("Ord", "compare"),
            Derive::Show => ("Show", "show"),
            Derive::Hash => ("Hash", "hash"),
        }
    }
}

/// A part of a tuple, record or constructor payload.
struct Part {
    /// The field's name, for a record.
    name: Option<String>,
    ty: Type,
}

/// How a compound type is made, for its derived functions.
enum Shape {
    /// A tuple or record, with whether it is a record.
    Product(Vec<Part>, bool),
    /// The constructors of a variant, `option` or `result`, in order.
    Variant(Vec<DefId>),
    Function,
    /// An array, with its element type.
    Array(Type),
}

const I64: Ty = Ty::Int {
    bits: 64,
    signed: true,
};
const I32: Ty = Ty::Int {
    bits: 32,
    signed: true,
};

impl Lowerer<'_> {
    /// The function computing `kind` for values of the compound type `ty`,
    /// written the first time. It takes two objects: the values for `Eq`
    /// and `Compare`, the value and the buffer for `Show`. `Hash` takes
    /// the value and returns an `int`.
    pub(super) fn derived(&mut self, kind: Derive, ty: &Type, at: Span) -> FuncId {
        if let Some(operation) = self.operation(kind, ty, at) {
            return self.through_impl(kind, ty, operation, at);
        }
        let ty = self.unfold(ty);
        let key = (kind, format!("{ty:?}"));
        if let Some(func) = self.derived.get(&key) {
            return *func;
        }
        if let Some(func) = self.endless(std::slice::from_ref(&ty), at) {
            return func;
        }
        let name = match kind {
            Derive::Eq => "eq",
            Derive::Compare => "compare",
            Derive::Show => "show",
            Derive::Hash => "hash",
        };
        let ret = match kind {
            Derive::Eq => Ty::Bool,
            Derive::Compare | Derive::Hash => I64,
            Derive::Show => Ty::Unit,
        };
        let params = if kind == Derive::Hash {
            vec![VarId(0)]
        } else {
            vec![VarId(0), VarId(1)]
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
        self.derived.insert(key, func);
        self.uncounted.insert(func);
        let mut builder = Builder::new(self, String::new(), HashMap::new());
        builder.counted = false;
        builder.vars = if kind == Derive::Hash {
            vec![Ty::Obj]
        } else {
            vec![Ty::Obj, Ty::Obj]
        };
        builder.derive(kind, &ty, at);
        let (vars, body) = builder.into_parts();
        let target = &mut self.program.functions[func.0 as usize];
        target.vars = vars;
        target.body = body;
        func
    }

    /// The operation of the `impl` that replaces the structural `kind`
    /// for `ty` (T101), if `ty` has one.
    pub(super) fn operation(&mut self, kind: Derive, ty: &Type, at: Span) -> Option<FuncId> {
        let (trait_name, member) = kind.member();
        self.builtin_impl(trait_name, member, ty, at)
    }

    /// The derived function for `kind` of `ty` that calls `operation`,
    /// the `impl`'s (T101). Like the structural ones, it borrows its
    /// arguments and counts its own references. It calls the operation as
    /// borrowing, and [`crate::rc`] gives a reference to each argument the
    /// operation's inferred mode takes over. A hash is mixed as an
    /// `int`'s is, so it is never negative (D40).
    fn through_impl(&mut self, kind: Derive, ty: &Type, operation: FuncId, at: Span) -> FuncId {
        let key = (kind, format!("impl {ty:?}"));
        if let Some(func) = self.derived.get(&key) {
            return *func;
        }
        let stored = self.ty(ty, at);
        let (vars, ret) = match kind {
            Derive::Eq => (vec![stored, stored], Ty::Bool),
            Derive::Compare => (vec![stored, stored], I64),
            Derive::Show => (vec![stored, Ty::Obj], Ty::Unit),
            Derive::Hash => (vec![stored], I64),
        };
        let params: Vec<VarId> = (0..vars.len() as u32).map(VarId).collect();
        let func = self.add(Function {
            name: format!("{kind:?}[{}]", self.show(ty)).to_lowercase(),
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
        self.derived.insert(key, func);
        self.uncounted.insert(func);
        let mut builder = Builder::new(self, String::new(), HashMap::new());
        builder.counted = false;
        builder.vars = vars;
        let values = match kind {
            Derive::Show | Derive::Hash => vec![VarId(0)],
            Derive::Eq | Derive::Compare => vec![VarId(0), VarId(1)],
        };
        let result_ty = match kind {
            Derive::Show => Ty::Obj,
            Derive::Hash => I64,
            _ => ret,
        };
        let result = builder.let_(result_ty, Value::Borrow(operation, values));
        let result = match kind {
            Derive::Show => {
                builder.let_(
                    Ty::Unit,
                    Value::Runtime("hex_buf_text", vec![VarId(1), result]),
                );
                builder.push(Stmt::Dec(result));
                builder.let_(Ty::Unit, Value::Const(Const::Unit))
            }
            Derive::Hash => builder.hash_bits(result),
            Derive::Compare => builder.sign(result, at),
            Derive::Eq => result,
        };
        builder.leave(Stmt::Return(result));
        let (vars, body) = builder.into_parts();
        let target = &mut self.program.functions[func.0 as usize];
        target.vars = vars;
        target.body = body;
        func
    }

    fn shape(&self, ty: &Type) -> Shape {
        match ty {
            Type::Tuple(types) => Shape::Product(
                types
                    .iter()
                    .map(|ty| Part {
                        name: None,
                        ty: ty.clone(),
                    })
                    .collect(),
                false,
            ),
            Type::Fun(..) => Shape::Function,
            Type::Con(TyCon::Array, args) => Shape::Array(args[0].clone()),
            _ => match self.record(ty) {
                Some((_, fields)) => Shape::Product(
                    fields
                        .into_iter()
                        .map(|f| Part {
                            name: Some(f.name),
                            ty: f.ty,
                        })
                        .collect(),
                    true,
                ),
                None => Shape::Variant(self.constructors(ty)),
            },
        }
    }
}

impl Builder<'_, '_> {
    /// Whether `a` equals `b`, two values of the concrete type `ty`.
    pub(super) fn equal(&mut self, a: VarId, b: VarId, ty: &Type, at: Span) -> VarId {
        let ty = &self.seen(ty);
        if let Some(result) = self.impl_call(Derive::Eq, &[a, b], ty, at) {
            return result;
        }
        match self.vars[a.0 as usize] {
            Ty::Obj if self.is_string(ty) => {
                self.let_(Ty::Bool, Value::Runtime("hex_string_eq", vec![a, b]))
            }
            Ty::Obj if self.is_bytes(ty) => {
                self.let_(Ty::Bool, Value::Runtime("hex_bytes_eq", vec![a, b]))
            }
            Ty::Obj => {
                let func = self.cx.derived(Derive::Eq, ty, at);
                self.let_(Ty::Bool, Value::Borrow(func, vec![a, b]))
            }
            _ => self.let_(Ty::Bool, Value::Compare(CmpOp::Eq, a, b)),
        }
    }

    /// -1, 0 or 1 as `a` sorts before, with or after `b`, two values of the
    /// concrete type `ty` (D12).
    pub(super) fn ordering(&mut self, a: VarId, b: VarId, ty: &Type, at: Span) -> VarId {
        let ty = &self.seen(ty);
        if let Some(result) = self.impl_call(Derive::Compare, &[a, b], ty, at) {
            return result;
        }
        match self.vars[a.0 as usize] {
            Ty::Obj if self.is_string(ty) => {
                self.let_(I64, Value::Runtime("hex_string_compare", vec![a, b]))
            }
            Ty::Obj if self.is_bytes(ty) => {
                self.let_(I64, Value::Runtime("hex_bytes_compare", vec![a, b]))
            }
            Ty::Obj => {
                let func = self.cx.derived(Derive::Compare, ty, at);
                self.let_(I64, Value::Borrow(func, vec![a, b]))
            }
            _ => {
                // NaN is neither less nor greater than NaN, and `0.0` than
                // `-0.0`, so they are equal (§2).
                let result = self.var(I64);
                let less = self.let_(Ty::Bool, Value::Compare(CmpOp::Lt, a, b));
                let (then, _) = self.nested(|s| s.set(result, -1));
                let (else_, _) = self.nested(|s| {
                    let greater = s.let_(Ty::Bool, Value::Compare(CmpOp::Gt, a, b));
                    let (then, _) = s.nested(|s| s.set(result, 1));
                    let (else_, _) = s.nested(|s| s.set(result, 0));
                    s.push(Stmt::If {
                        cond: greater,
                        then,
                        else_,
                    });
                });
                self.push(Stmt::If {
                    cond: less,
                    then,
                    else_,
                });
                result
            }
        }
    }

    /// Adds `value`, of the concrete type `ty`, to the buffer `buf` as Show
    /// writes it inside a structure (D6).
    pub(super) fn show_into(&mut self, value: VarId, ty: &Type, buf: VarId, at: Span) {
        let hidden = self.hidden || self.cx.is_hidden(ty);
        let hides = self.hides(ty);
        let ty = &self.seen(ty);
        if !hides && self.operation(Derive::Show, ty, at).is_some() {
            let func = self.cx.derived(Derive::Show, ty, at);
            self.let_(Ty::Unit, Value::Borrow(func, vec![value, buf]));
            return;
        }
        // `@noShow`, including a field or payload of another type (T102).
        if hidden {
            return self.text(buf, "<hidden>");
        }
        if let Some(shown) = self.collection_text(value, ty, at, true) {
            self.let_(Ty::Unit, Value::Runtime("hex_buf_text", vec![buf, shown]));
            self.push(Stmt::Dec(shown));
            return;
        }
        let (symbol, value) = match self.vars[value.0 as usize] {
            Ty::Obj if self.is_string(ty) => ("hex_buf_string", value),
            Ty::Obj if self.is_bytes(ty) => ("hex_buf_bytes", value),
            Ty::Obj if matches!(self.cx.unfold(ty), Type::Fun(..)) => {
                return self.text(buf, "<function>");
            }
            Ty::Obj if self.cx.is_error_t(ty) => return self.show_error_t_into(value, buf, at),
            Ty::Obj => {
                let func = self.cx.derived(Derive::Show, ty, at);
                self.let_(Ty::Unit, Value::Borrow(func, vec![value, buf]));
                return;
            }
            Ty::Unit => return self.text(buf, "()"),
            Ty::Int { bits: 128, signed } => {
                let symbol = if signed {
                    "hex_buf_i128"
                } else {
                    "hex_buf_u128"
                };
                (symbol, value)
            }
            Ty::Int { bits, signed } => {
                // Every narrower integer is shown as a 64-bit one.
                let wide = Ty::Int { bits: 64, signed };
                let value = if bits == 64 {
                    value
                } else {
                    self.let_(wide, Value::IntToInt(value))
                };
                let symbol = if signed { "hex_buf_i64" } else { "hex_buf_u64" };
                (symbol, value)
            }
            Ty::F64 => ("hex_buf_f64", value),
            Ty::F32 => ("hex_buf_f32", value),
            Ty::Bool => ("hex_buf_bool", value),
            Ty::Char => ("hex_buf_char", value),
        };
        self.let_(Ty::Unit, Value::Runtime(symbol, vec![buf, value]));
    }

    /// `value` as a string through a buffer: a compound value at the top
    /// level, as in `${point}`.
    pub(super) fn show_compound(&mut self, value: VarId, ty: &Type, at: Span) -> VarId {
        if matches!(self.cx.unfold(ty), Type::Fun(..)) {
            let id = self.cx.string("<function>");
            return self.let_(Ty::Obj, Value::Const(Const::Str(id)));
        }
        let buf = self.let_(Ty::Obj, Value::Runtime("hex_buf_new", Vec::new()));
        self.show_into(value, ty, buf, at);
        self.let_(Ty::Obj, Value::Runtime("hex_buf_finish", vec![buf]))
    }

    /// `kind` of `args` through the `impl` of `ty` (T101), if it has one:
    /// a direct call where references are counted, else the derived
    /// function that counts them.
    fn impl_call(&mut self, kind: Derive, args: &[VarId], ty: &Type, at: Span) -> Option<VarId> {
        let operation = self.operation(kind, ty, at)?;
        let ret = if kind == Derive::Eq { Ty::Bool } else { I64 };
        if !self.counted {
            let func = self.cx.derived(kind, ty, at);
            return Some(self.let_(ret, Value::Borrow(func, args.to_vec())));
        }
        let result = self.let_(ret, Value::Call(operation, args.to_vec()));
        Some(match kind {
            Derive::Compare => self.sign(result, at),
            _ => result,
        })
    }

    /// [`Lowerer::operation`], as this code sees `ty` ([`Builder::own_operation`]).
    pub(super) fn operation(&mut self, kind: Derive, ty: &Type, at: Span) -> Option<FuncId> {
        let (trait_name, member) = kind.member();
        self.own_impl(trait_name, member, ty, at)
    }

    /// -1, 0 or 1 for the result of an `impl`'s `compare`, which may be
    /// any negative or positive number: `compare` gives only those (D12).
    fn sign(&mut self, order: VarId, at: Span) -> VarId {
        let zero = self.let_(I64, Value::Const(Const::Int(0)));
        self.ordering(order, zero, &Type::con(TyCon::Int), at)
    }

    fn is_string(&self, ty: &Type) -> bool {
        matches!(self.cx.unfold(ty), Type::Con(TyCon::String, _))
    }

    fn is_bytes(&self, ty: &Type) -> bool {
        matches!(self.cx.unfold(ty), Type::Con(TyCon::Bytes, _))
    }

    fn set(&mut self, var: VarId, n: i128) {
        let ty = self.vars[var.0 as usize];
        let value = self.let_(ty, Value::Const(Const::Int(n)));
        self.push(Stmt::Assign(var, value));
    }

    fn give_back(&mut self, ty: Ty, value: Const) {
        let var = self.let_(ty, Value::Const(value));
        self.leave(Stmt::Return(var));
    }

    /// Adds `text` as it is to the buffer `buf`.
    fn text(&mut self, buf: VarId, text: &str) {
        let id = self.cx.string(text);
        let text = self.let_(Ty::Obj, Value::Const(Const::Str(id)));
        self.let_(Ty::Unit, Value::Runtime("hex_buf_text", vec![buf, text]));
    }

    /// The body of the function computing `kind` for `ty`, whose
    /// parameters are variables 0 and 1. `Hash` takes only variable 0.
    fn derive(&mut self, kind: Derive, ty: &Type, at: Span) {
        if kind != Derive::Show && self.cx.is_hash_map(ty) {
            return self.derive_hash_map(kind, ty, at);
        }
        if kind == Derive::Hash {
            return self.derive_hash(ty, at);
        }
        let (a, b) = (VarId(0), VarId(1));
        match self.cx.shape(ty) {
            Shape::Product(parts, record) => match kind {
                Derive::Eq => self.equal_parts(a, b, &parts, at),
                Derive::Compare => self.compare_parts(a, b, &parts, at),
                Derive::Show => {
                    let (open, close) = if record { ("{", "}") } else { ("(", ")") };
                    self.show_parts(a, b, &parts, open, close, at);
                    self.give_back(Ty::Unit, Const::Unit);
                }
                Derive::Hash => unreachable!("hash has its own lowering"),
            },
            Shape::Variant(ctors) => self.derive_variant(kind, ty, &ctors, at),
            Shape::Function => {
                // Only Show: functions cannot be compared (§3).
                self.text(b, "<function>");
                self.give_back(Ty::Unit, Const::Unit);
            }
            Shape::Array(element) => self.derive_array(kind, &element, at),
        }
    }

    fn derive_array(&mut self, kind: Derive, element: &Type, at: Span) {
        let (a, b) = (VarId(0), VarId(1));
        let kept = self.cx.element(element, at);
        // The fields of records stored flat are compared where they are,
        // unless the record says how it is compared.
        let parts = match &kept.flat {
            Some(flat) if self.cx.operation(kind, element, at).is_none() => {
                let (_, fields) = self.cx.record(element).expect("a record");
                Some((flat.clone(), fields))
            }
            _ => None,
        };
        let len = self.let_(I64, Value::Length(a));
        match kind {
            Derive::Eq => {
                let other = self.let_(I64, Value::Length(b));
                let same = self.let_(Ty::Bool, Value::Compare(CmpOp::Eq, len, other));
                let (differ, _) = self.nested(|s| s.give_back(Ty::Bool, Const::Bool(false)));
                self.push(Stmt::If {
                    cond: same,
                    then: Vec::new(),
                    else_: differ,
                });
                self.each_index(len, at, |s, i| {
                    if let Some((flat, fields)) = &parts {
                        let pairs = s.flat_pairs(a, b, i, flat);
                        for ((x, y), field) in pairs.into_iter().zip(fields) {
                            let same = s.equal(x, y, &field.ty, at);
                            s.return_unless(same);
                        }
                        return;
                    }
                    let x = s.peek_element(a, i, &kept);
                    let y = s.peek_element(b, i, &kept);
                    let same = s.with_peeked(&[x, y], &kept, |s| s.equal(x, y, element, at));
                    s.return_unless(same);
                });
                self.give_back(Ty::Bool, Const::Bool(true));
            }
            Derive::Compare => {
                let other = self.let_(I64, Value::Length(b));
                let shorter = self.var(I64);
                let less = self.let_(Ty::Bool, Value::Compare(CmpOp::Lt, len, other));
                let (then, _) = self.nested(|s| s.push(Stmt::Assign(shorter, len)));
                let (else_, _) = self.nested(|s| s.push(Stmt::Assign(shorter, other)));
                self.push(Stmt::If {
                    cond: less,
                    then,
                    else_,
                });
                self.each_index(shorter, at, |s, i| {
                    if let Some((flat, fields)) = &parts {
                        let pairs = s.flat_pairs(a, b, i, flat);
                        for ((x, y), field) in pairs.into_iter().zip(fields) {
                            let order = s.ordering(x, y, &field.ty, at);
                            s.return_if_ordered(order);
                        }
                        return;
                    }
                    let x = s.peek_element(a, i, &kept);
                    let y = s.peek_element(b, i, &kept);
                    let order = s.with_peeked(&[x, y], &kept, |s| s.ordering(x, y, element, at));
                    s.return_if_ordered(order);
                });
                // Equal up to the shorter one's length: the shorter first.
                let int = Type::Con(TyCon::Int, Vec::new());
                let order = self.ordering(len, other, &int, at);
                self.leave(Stmt::Return(order));
            }
            Derive::Show => {
                self.text(b, "[");
                self.each_index(len, at, |s, i| {
                    let zero = s.let_(I64, Value::Const(Const::Int(0)));
                    let later = s.let_(Ty::Bool, Value::Compare(CmpOp::Gt, i, zero));
                    let (comma, _) = s.nested(|s| s.text(b, ", "));
                    s.push(Stmt::If {
                        cond: later,
                        then: comma,
                        else_: Vec::new(),
                    });
                    let x = s.peek_element(a, i, &kept);
                    s.with_peeked(&[x], &kept, |s| s.show_into(x, element, b, at));
                });
                self.text(b, "]");
                self.give_back(Ty::Unit, Const::Unit);
            }
            Derive::Hash => unreachable!("hash has its own lowering"),
        }
    }

    /// Returns `false` unless `same`.
    fn return_unless(&mut self, same: VarId) {
        let (differ, _) = self.nested(|s| s.give_back(Ty::Bool, Const::Bool(false)));
        self.push(Stmt::If {
            cond: same,
            then: Vec::new(),
            else_: differ,
        });
    }

    /// Returns `order` unless it is 0.
    fn return_if_ordered(&mut self, order: VarId) {
        let zero = self.let_(I64, Value::Const(Const::Int(0)));
        let differ = self.let_(Ty::Bool, Value::Compare(CmpOp::Ne, order, zero));
        let (then, _) = self.nested(|s| {
            s.leave(Stmt::Return(order));
        });
        self.push(Stmt::If {
            cond: differ,
            then,
            else_: Vec::new(),
        });
    }

    /// A loop running `body` with each index from 0 below `len`.
    fn each_index(&mut self, len: VarId, at: Span, body: impl FnOnce(&mut Self, VarId)) {
        let i = self.var(I64);
        let zero = self.let_(I64, Value::Const(Const::Int(0)));
        self.push(Stmt::Assign(i, zero));
        let at = self.cx.loc(at);
        let (inner, _) = self.nested(|s| {
            let done = s.let_(Ty::Bool, Value::Compare(CmpOp::Ge, i, len));
            let (stop, _) = s.nested(|s| {
                s.leave(Stmt::Break);
            });
            s.push(Stmt::If {
                cond: done,
                then: stop,
                else_: Vec::new(),
            });
            body(s, i);
        });
        let (step, _) = self.nested(|s| {
            let one = s.let_(I64, Value::Const(Const::Int(1)));
            let next = s.let_(I64, Value::Arith(ArithOp::WrappingAdd, i, one, at));
            s.push(Stmt::Assign(i, next));
        });
        self.push(Stmt::Loop {
            body: inner,
            step,
            held: Vec::new(),
            charge: Charge::One,
        });
    }

    fn derive_variant(&mut self, kind: Derive, ty: &Type, ctors: &[DefId], at: Span) {
        let (a, b) = (VarId(0), VarId(1));
        self.bare = self.cx.bare_none(ty, at).is_some();
        let tag = self.tag_of(a, ty, at);
        if kind != Derive::Show {
            // Different constructors: not equal, and ordered by case.
            let other = self.tag_of(b, ty, at);
            let same = self.let_(Ty::Bool, Value::Compare(CmpOp::Eq, tag, other));
            let (differ, _) = self.nested(|s| {
                if kind == Derive::Eq {
                    return s.give_back(Ty::Bool, Const::Bool(false));
                }
                let less = s.let_(Ty::Bool, Value::Compare(CmpOp::Lt, tag, other));
                let (then, _) = s.nested(|s| s.give_back(I64, Const::Int(-1)));
                let (else_, _) = s.nested(|s| s.give_back(I64, Const::Int(1)));
                s.push(Stmt::If {
                    cond: less,
                    then,
                    else_,
                });
            });
            self.push(Stmt::If {
                cond: same,
                then: Vec::new(),
                else_: differ,
            });
        }
        for (i, &ctor) in ctors.iter().enumerate() {
            let (parts, inline) = self.ctor_parts(ctor, ty);
            let last = i == ctors.len() - 1;
            let stored: Vec<Ty> = parts.iter().map(|p| self.cx.ty(&p.ty, at)).collect();
            // An alias of `unit` can have an `impl` of its own.
            let plain = parts
                .iter()
                .all(|p| self.operation(kind, &p.ty, at).is_none());
            if kind != Derive::Show && plain && stored.iter().all(|t| *t == Ty::Unit) {
                // Nothing to compare once the tags are the same.
                continue;
            }
            let body = |s: &mut Self| match kind {
                Derive::Eq => s.equal_parts(a, b, &parts, at),
                Derive::Compare => s.compare_parts(a, b, &parts, at),
                Derive::Show => {
                    let name = s.cx.res.def(ctor).name.clone();
                    match (&parts[..], inline) {
                        ([], _) => s.text(b, &name),
                        // `Ok()` for a `()` payload (D21.10).
                        ([part], false)
                            if plain && stored[0] == Ty::Unit && !s.cx.is_hidden(&part.ty) =>
                        {
                            s.text(b, &format!("{name}()"))
                        }
                        (_, true) => s.show_parts(a, b, &parts, &format!("{name}({{"), "})", at),
                        (_, false) => s.show_parts(a, b, &parts, &format!("{name}("), ")", at),
                    }
                    s.give_back(Ty::Unit, Const::Unit);
                }
                Derive::Hash => unreachable!("hash has its own lowering"),
            };
            if kind == Derive::Show && last {
                // Every other constructor is ruled out.
                body(self);
                return;
            }
            let number = self.let_(I32, Value::Const(Const::Int(self.cx.tags[&ctor].into())));
            let is = self.let_(Ty::Bool, Value::Compare(CmpOp::Eq, tag, number));
            let (then, _) = self.nested(body);
            self.push(Stmt::If {
                cond: is,
                then,
                else_: Vec::new(),
            });
        }
        match kind {
            Derive::Eq => self.give_back(Ty::Bool, Const::Bool(true)),
            Derive::Compare => self.give_back(I64, Const::Int(0)),
            // A variant with no constructors has no values.
            Derive::Show => self.push(Stmt::Unreachable),
            Derive::Hash => unreachable!("hash has its own lowering"),
        }
    }

    /// The parts of constructor `ctor`'s payload in a value of `ty`, and
    /// whether they are the fields of an inline record, stored in the
    /// variant's object itself (§7).
    fn ctor_parts(&mut self, ctor: DefId, ty: &Type) -> (Vec<Part>, bool) {
        let types = self.payload_types(ctor, ty);
        if self.cx.checked.types.contains_key(&ctor) {
            if let Some((_, fields)) = self.cx.record(&types[0]) {
                let parts = fields
                    .into_iter()
                    .map(|f| Part {
                        name: Some(f.name),
                        ty: f.ty,
                    })
                    .collect();
                return (parts, true);
            }
        }
        let parts = types
            .into_iter()
            .map(|ty| Part { name: None, ty })
            .collect();
        (parts, false)
    }

    /// The parts of `a` and `b`, objects with fields `parts`, one by one:
    /// returns `false` at the first that differs.
    fn equal_parts(&mut self, a: VarId, b: VarId, parts: &[Part], at: Span) {
        let (stored, slots) = self.layout(parts, at);
        for (i, part) in parts.iter().enumerate() {
            let x = self.peek(a, slots[i], stored[i]);
            let y = self.peek(b, slots[i], stored[i]);
            let same = self.equal(x, y, &part.ty, at);
            if i == parts.len() - 1 {
                // A tail call for the last part: long lists need no stack.
                self.leave(Stmt::Return(same));
                return;
            }
            let (differ, _) = self.nested(|s| s.give_back(Ty::Bool, Const::Bool(false)));
            self.push(Stmt::If {
                cond: same,
                then: Vec::new(),
                else_: differ,
            });
        }
        self.give_back(Ty::Bool, Const::Bool(true));
    }

    /// The parts of `a` and `b` in order: the first that differs decides.
    fn compare_parts(&mut self, a: VarId, b: VarId, parts: &[Part], at: Span) {
        let (stored, slots) = self.layout(parts, at);
        for (i, part) in parts.iter().enumerate() {
            let x = self.peek(a, slots[i], stored[i]);
            let y = self.peek(b, slots[i], stored[i]);
            let order = self.ordering(x, y, &part.ty, at);
            if i == parts.len() - 1 {
                self.leave(Stmt::Return(order));
                return;
            }
            let zero = self.let_(I64, Value::Const(Const::Int(0)));
            let differ = self.let_(Ty::Bool, Value::Compare(CmpOp::Ne, order, zero));
            let (then, _) = self.nested(|s| {
                s.leave(Stmt::Return(order));
            });
            self.push(Stmt::If {
                cond: differ,
                then,
                else_: Vec::new(),
            });
        }
        self.give_back(I64, Const::Int(0));
    }

    /// `open`, the parts of `object` separated by `, ` (with their names,
    /// for a record), then `close`.
    fn show_parts(
        &mut self,
        object: VarId,
        buf: VarId,
        parts: &[Part],
        open: &str,
        close: &str,
        at: Span,
    ) {
        let (stored, slots) = self.layout(parts, at);
        let mut pending = open.to_string();
        for (i, part) in parts.iter().enumerate() {
            if i > 0 {
                pending.push_str(", ");
            }
            if let Some(name) = &part.name {
                pending.push_str(name);
                pending.push_str(": ");
            }
            self.text(buf, &pending);
            pending.clear();
            let value = self.peek(object, slots[i], stored[i]);
            self.show_into(value, &part.ty, buf, at);
        }
        pending.push_str(close);
        self.text(buf, &pending);
    }

    /// The part at `slot` of `object`, borrowed, or `()` for a `unit`.
    fn peek(&mut self, object: VarId, slot: Option<u32>, stored: Ty) -> VarId {
        if self.bare {
            // The `Some` of such an `option` is what it holds.
            return object;
        }
        match slot {
            Some(slot) => self.let_(stored, Value::Peek(object, slot)),
            None => self.unit(),
        }
    }

    /// How each part is stored, and its slot.
    fn layout(&mut self, parts: &[Part], at: Span) -> (Vec<Ty>, Vec<Option<u32>>) {
        let stored: Vec<Ty> = parts.iter().map(|p| self.cx.ty(&p.ty, at)).collect();
        let slots = slots(&stored);
        (stored, slots)
    }

    /// `hash(value)` for a value of type `ty` (D40). The result is never
    /// negative. Equal values, including NaN and `0.0` with `-0.0`, hash
    /// the same.
    pub(super) fn hash_value(&mut self, value: VarId, ty: &Type, at: Span) -> VarId {
        let ty = &self.seen(ty);
        if self.operation(Derive::Hash, ty, at).is_some() {
            let func = self.cx.derived(Derive::Hash, ty, at);
            return self.let_(I64, Value::Borrow(func, vec![value]));
        }
        if self.cx.is_hash_map(ty) {
            let func = self.cx.derived(Derive::Hash, ty, at);
            return self.let_(I64, Value::Borrow(func, vec![value]));
        }
        match self.vars[value.0 as usize] {
            Ty::Obj if self.is_string(ty) => {
                self.let_(I64, Value::Runtime("hex_hash_string", vec![value]))
            }
            Ty::Obj if self.is_bytes(ty) => {
                self.let_(I64, Value::Runtime("hex_hash_bytes", vec![value]))
            }
            Ty::Obj if matches!(self.cx.unfold(ty), Type::Fun(..)) => self.hash_const(0),
            Ty::Obj => {
                let func = self.cx.derived(Derive::Hash, ty, at);
                self.let_(I64, Value::Borrow(func, vec![value]))
            }
            Ty::F64 => self.let_(I64, Value::Runtime("hex_hash_f64", vec![value])),
            Ty::F32 => self.let_(I64, Value::Runtime("hex_hash_f32", vec![value])),
            Ty::Bool => {
                let n = self.var(I64);
                let zero = self.let_(I64, Value::Const(Const::Int(0)));
                self.push(Stmt::Assign(n, zero));
                let one = self.let_(I64, Value::Const(Const::Int(1)));
                let (then, _) = self.nested(|s| {
                    s.push(Stmt::Assign(n, one));
                });
                self.push(Stmt::If {
                    cond: value,
                    then,
                    else_: Vec::new(),
                });
                self.hash_bits(n)
            }
            Ty::Char => {
                let wide = self.let_(I64, Value::IntToInt(value));
                self.hash_bits(wide)
            }
            Ty::Unit => self.hash_const(0),
            Ty::Int { bits: 128, signed } => {
                let symbol = if signed {
                    "hex_hash_i128"
                } else {
                    "hex_hash_u128"
                };
                self.let_(I64, Value::Runtime(symbol, vec![value]))
            }
            Ty::Int {
                bits: 64,
                signed: true,
            } => self.hash_bits(value),
            Ty::Int { .. } => {
                let wide = self.let_(I64, Value::IntToInt(value));
                self.hash_bits(wide)
            }
        }
    }

    fn hash_bits(&mut self, value: VarId) -> VarId {
        self.let_(I64, Value::Runtime("hex_hash_i64", vec![value]))
    }

    fn hash_const(&mut self, n: i64) -> VarId {
        let value = self.let_(I64, Value::Const(Const::Int(i128::from(n))));
        self.hash_bits(value)
    }

    /// Eq, Ord or Hash of a `Map`, including a `Set`. The body
    /// calls the Hex helper, which owns the references it is given.
    fn derive_hash_map(&mut self, kind: Derive, ty: &Type, at: Span) {
        let a = VarId(0);
        let (name, ret_ty, ret) = match kind {
            Derive::Eq => ("same", Ty::Bool, Type::bool()),
            Derive::Compare => ("order", I64, Type::con(TyCon::Int)),
            Derive::Hash => ("hashOf", I64, Type::con(TyCon::Int)),
            Derive::Show => unreachable!("Show of a map is its `text`"),
        };
        let params = if kind == Derive::Hash {
            vec![Param::positional(ty.clone())]
        } else {
            vec![Param::positional(ty.clone()), Param::positional(ty.clone())]
        };
        let concrete = Type::Fun(params, Box::new(ret));
        let Some(func) = self.cx.stdlib_instance("Map", name, &concrete, at) else {
            self.cx.unsupported(&format!("`Map.{name}`"), "T58", at);
            let done = self.hash_const(0);
            self.leave(Stmt::Return(done));
            return;
        };
        self.push(Stmt::Inc(a));
        let args = if kind == Derive::Hash {
            vec![a]
        } else {
            self.push(Stmt::Inc(VarId(1)));
            vec![a, VarId(1)]
        };
        let result = self.let_(ret_ty, Value::Call(func, args));
        // `hashOf` adds with `+%`, which can be negative. Table indexes use
        // `hash % n`, so the sign bit has to be clear.
        let result = if kind == Derive::Hash {
            self.let_(I64, Value::Runtime("hex_hash_finish", vec![result]))
        } else {
            result
        };
        self.leave(Stmt::Return(result));
    }

    fn derive_hash(&mut self, ty: &Type, at: Span) {
        let object = VarId(0);
        match self.cx.shape(ty) {
            Shape::Product(parts, _) => self.hash_product(object, &parts, at),
            Shape::Variant(ctors) => self.hash_variant(ty, &ctors, at),
            Shape::Function => {
                let done = self.hash_const(0);
                self.leave(Stmt::Return(done));
            }
            Shape::Array(element) => self.hash_array(object, &element, at),
        }
    }

    fn hash_product(&mut self, object: VarId, parts: &[Part], at: Span) {
        let count = self.let_(I64, Value::Const(Const::Int(parts.len() as i128)));
        let start = self.hash_bits(count);
        let acc = self.var(I64);
        self.push(Stmt::Assign(acc, start));
        self.mix_parts(acc, object, parts, at);
        let done = self.let_(I64, Value::Runtime("hex_hash_finish", vec![acc]));
        self.leave(Stmt::Return(done));
    }

    fn hash_array(&mut self, array: VarId, element: &Type, at: Span) {
        let kept = self.cx.element(element, at);
        let len = self.let_(I64, Value::Length(array));
        let start = self.hash_bits(len);
        let acc = self.var(I64);
        self.push(Stmt::Assign(acc, start));
        self.each_index(len, at, |s, i| {
            let value = s.peek_element(array, i, &kept);
            let hashed = s.with_peeked(&[value], &kept, |s| s.hash_value(value, element, at));
            let mixed = s.let_(I64, Value::Runtime("hex_hash_mix", vec![acc, hashed]));
            s.push(Stmt::Assign(acc, mixed));
        });
        let done = self.let_(I64, Value::Runtime("hex_hash_finish", vec![acc]));
        self.leave(Stmt::Return(done));
    }

    fn hash_variant(&mut self, ty: &Type, ctors: &[DefId], at: Span) {
        let object = VarId(0);
        self.bare = self.cx.bare_none(ty, at).is_some();
        let tag = self.tag_of(object, ty, at);
        let wide = self.let_(I64, Value::IntToInt(tag));
        let tag_hash = self.hash_bits(wide);
        for &ctor in ctors {
            let (parts, _) = self.ctor_parts(ctor, ty);
            let number = self.let_(I32, Value::Const(Const::Int(self.cx.tags[&ctor].into())));
            let is = self.let_(Ty::Bool, Value::Compare(CmpOp::Eq, tag, number));
            let (then, _) = self.nested(|s| {
                let acc = s.var(I64);
                s.push(Stmt::Assign(acc, tag_hash));
                s.mix_parts(acc, object, &parts, at);
                let done = s.let_(I64, Value::Runtime("hex_hash_finish", vec![acc]));
                s.leave(Stmt::Return(done));
            });
            self.push(Stmt::If {
                cond: is,
                then,
                else_: Vec::new(),
            });
        }
        self.leave(Stmt::Return(tag_hash));
    }

    /// Mixes the hash of each part of `object` into `acc`.
    fn mix_parts(&mut self, acc: VarId, object: VarId, parts: &[Part], at: Span) {
        let (stored, slots) = self.layout(parts, at);
        for (i, part) in parts.iter().enumerate() {
            let value = self.peek(object, slots[i], stored[i]);
            let hashed = self.hash_value(value, &part.ty, at);
            let mixed = self.let_(I64, Value::Runtime("hex_hash_mix", vec![acc, hashed]));
            self.push(Stmt::Assign(acc, mixed));
        }
    }
}
