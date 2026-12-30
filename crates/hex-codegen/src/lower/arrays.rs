//! Arrays (§7, T44): literals, `a[i]`, `for` over an array, and the parts
//! of `Array` that work on the layout itself (`length`, `push`, and the
//! other functions that change an array in place).
//!
//! An array is an object pointing to its elements, each stored at its
//! natural size; `[x, ...rest]` takes `rest` as a slice of the same buffer
//! (see `hex-runtime`'s `array` module). Changing an array goes through a
//! place (see `Builder::assign`), which copies it first unless it owns its
//! buffer and nothing else refers to it.

use hex_syntax::ast::{Expr, ExprKind, Pattern, UnaryOp};
use hex_syntax::Span;
use hex_types::types::{substitute, DeclBody, Param};
use hex_types::{TyCon, Type};

use super::{Builder, Lowerer};
use crate::backend::element_size;
use crate::ir::{ArithOp, Charge, CmpOp, Const, Stmt, Table, TableId, Ty, Value, VarId};

/// How many elements a literal may have before it is made with the array
/// first and its elements as they are stored.
const LONG: usize = 64;

pub(super) const I64: Ty = Ty::Int {
    bits: 64,
    signed: true,
};
pub(super) const U64: Ty = Ty::Int {
    bits: 64,
    signed: false,
};

impl Lowerer<'_> {
    /// The element type of the array type `ty`, or `None` for any other
    /// type.
    pub(super) fn element_type(&self, ty: &Type) -> Option<Type> {
        match self.unfold(ty) {
            Type::Con(TyCon::Array, args) => args.into_iter().next(),
            _ => None,
        }
    }
}

impl Builder<'_, '_> {
    /// `[a, b, c]`: the elements in order, then a new array holding them.
    pub(super) fn array(&mut self, expr: &Expr, elements: &[Expr]) -> VarId {
        let ty = self.type_at(expr.span);
        let element = self.cx.element_type(&ty).unwrap_or(Type::Error);
        let stored = self.cx.ty(&element, expr.span);
        // A long literal does not make all its elements before the array,
        // which would keep as many variables live at once, each statement
        // of it as long as the literal to count, and each that can panic
        // list them all to release (D241).
        if elements.len() > LONG && stored != Ty::Unit {
            if let Some(array) = self.array_from_table(elements, stored) {
                return array;
            }
            return if elements.iter().all(is_constant) {
                self.array_of_constants(elements, stored)
            } else {
                self.array_one_by_one(elements, stored)
            };
        }
        let values: Vec<VarId> = elements.iter().map(|e| self.expr(e)).collect();
        let len = self.let_(U64, Value::Const(Const::Int(values.len() as i128)));
        let size = element_size(stored);
        let size = self.let_(U64, Value::Const(Const::Int(size.into())));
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

    /// `[1, 2, 3]` of a long list of constants that are no new objects
    /// (T256, D241): their values written once as read-only data, which
    /// each evaluation copies into a new array of its own. A string
    /// literal is a static object, and a constructor without fields and a
    /// `None` of D132 no object, so the copy counts nothing, as storing
    /// them one by one counts nothing. `None` when an element is not such
    /// a constant: a tuple, say, which is a new object each time.
    fn array_from_table(&mut self, elements: &[Expr], stored: Ty) -> Option<VarId> {
        // A constructor as a function is a closure, not a constant.
        let constant = |s: &mut Self, e: &Expr| {
            in_table(e)
                && !(matches!(e.kind, ExprKind::Constructor(_))
                    && matches!(s.type_at(e.span), Type::Fun(..)))
        };
        if !elements.iter().all(|e| constant(self, e)) {
            return None;
        }
        let mut table = Vec::with_capacity(elements.len());
        for element in elements {
            let (stmts, _) = self.nested(|s| {
                s.expr(element);
            });
            let value = match stmts.as_slice() {
                [Stmt::Let(v, value)] if self.vars[v.0 as usize] == stored => value,
                _ => return None,
            };
            table.push(match value {
                Value::Const(c) => c.clone(),
                Value::Construct { tag, fields, .. } if fields.is_empty() => {
                    Const::Int(hex_runtime::object::no_fields(u64::from(*tag)).into())
                }
                _ => return None,
            });
        }
        let id = TableId(self.cx.program.tables.len() as u32);
        self.cx.program.tables.push(Table {
            ty: stored,
            elements: table,
        });
        let table = self.let_(U64, Value::Table(id));
        let len = self.let_(U64, Value::Const(Const::Int(elements.len() as i128)));
        let size = element_size(stored);
        let size = self.let_(U64, Value::Const(Const::Int(size.into())));
        let objects = self.let_(Ty::Bool, Value::Const(Const::Bool(stored == Ty::Obj)));
        Some(self.let_(
            Ty::Obj,
            Value::Runtime("hex_array_from", vec![table, len, size, objects]),
        ))
    }

    /// `[1, 2, 3]` of a long list of constants: the array first, then each
    /// element made where it is stored. They change nothing and read
    /// nothing, so when each is made cannot be seen; see
    /// [`Builder::array`].
    fn array_of_constants(&mut self, elements: &[Expr], stored: Ty) -> VarId {
        let len = self.let_(U64, Value::Const(Const::Int(elements.len() as i128)));
        let size = element_size(stored);
        let size = self.let_(U64, Value::Const(Const::Int(size.into())));
        let objects = self.let_(Ty::Bool, Value::Const(Const::Bool(stored == Ty::Obj)));
        let array = self.let_(
            Ty::Obj,
            Value::Runtime("hex_array_new", vec![len, size, objects]),
        );
        for (i, element) in elements.iter().enumerate() {
            let value = self.expr(element);
            let index = self.let_(I64, Value::Const(Const::Int(i as i128)));
            self.push(Stmt::StoreElement(array, index, value));
        }
        array
    }

    /// `[a, b, c]` of a long list with elements that are not constants:
    /// the array first, empty with room for all, then each element pushed
    /// as soon as it is made. If one panics, the array that is half made
    /// is released with the elements it has; see [`Builder::array`].
    fn array_one_by_one(&mut self, elements: &[Expr], stored: Ty) -> VarId {
        let cap = self.let_(I64, Value::Const(Const::Int(elements.len() as i128)));
        let size = element_size(stored);
        let size = self.let_(U64, Value::Const(Const::Int(size.into())));
        let objects = self.let_(Ty::Bool, Value::Const(Const::Bool(stored == Ty::Obj)));
        let array = self.let_(
            Ty::Obj,
            Value::Runtime("hex_array_with_capacity", vec![cap, size, objects]),
        );
        for element in elements {
            let value = self.expr(element);
            let slot = self.let_(I64, Value::Runtime("hex_array_push_slot", vec![array]));
            self.push(Stmt::StoreElement(array, slot, value));
        }
        array
    }

    /// A new array holding the objects `values`, in order.
    pub(super) fn objects(&mut self, values: Vec<VarId>) -> VarId {
        let len = self.let_(U64, Value::Const(Const::Int(values.len() as i128)));
        let size = element_size(Ty::Obj);
        let size = self.let_(U64, Value::Const(Const::Int(size.into())));
        let objects = self.let_(Ty::Bool, Value::Const(Const::Bool(true)));
        let array = self.let_(
            Ty::Obj,
            Value::Runtime("hex_array_new", vec![len, size, objects]),
        );
        for (i, value) in values.into_iter().enumerate() {
            let index = self.let_(I64, Value::Const(Const::Int(i as i128)));
            self.push(Stmt::StoreElement(array, index, value));
        }
        array
    }

    /// `value[index]` returns `option`: `None` when `index` is outside the
    /// array, including a negative one (D343). `Array.unsafeGet` and an
    /// assignment `a[i] = v` panic there.
    pub(super) fn index(&mut self, expr: &Expr, value: &Expr, index: &Expr) -> VarId {
        let array = self.expr(value);
        let index = self.expr(index);
        let option = self.type_at(expr.span);
        let stored = self.ty_at(expr.span);
        let array_ty = self.type_at(value.span);
        let element_ty = self.cx.element_type(&array_ty).unwrap_or(Type::Error);
        let element_stored = self.cx.ty(&element_ty, expr.span);
        let len = self.let_(U64, Value::Length(array));
        // A negative index is a large unsigned one, so one test covers both
        // ends. Outside, the result is `None` and the element is not read.
        let unsigned = self.let_(U64, Value::IntToInt(index));
        let inside = self.let_(Ty::Bool, Value::Compare(CmpOp::Lt, unsigned, len));
        let result = self.var(stored);
        let (then, _) = self.nested(|s| {
            let element = s.let_(element_stored, Value::Element(array, index));
            let some = s.some_of(&option, element, expr.span);
            s.push(Stmt::Assign(result, some));
        });
        let (else_, _) = self.nested(|s| {
            let none = s.none_of(&option, expr.span);
            s.push(Stmt::Assign(result, none));
        });
        self.push(Stmt::If {
            cond: inside,
            then,
            else_,
        });
        result
    }

    /// Panics at `span` unless `index`, an `int`, is an index of `array`.
    pub(super) fn check_bounds(&mut self, array: VarId, index: VarId, span: Span) {
        let len = self.let_(U64, Value::Length(array));
        // A negative index is a large unsigned one, so one test covers both
        // ends.
        let unsigned = self.let_(U64, Value::IntToInt(index));
        let inside = self.let_(Ty::Bool, Value::Compare(CmpOp::Lt, unsigned, len));
        let at = self.cx.loc(span);
        let (outside, _) = self.nested(|s| {
            let message = s.let_(
                Ty::Obj,
                Value::Runtime("hex_index_message", vec![index, len]),
            );
            s.leave(Stmt::Panic(message, at));
        });
        self.push(Stmt::If {
            cond: inside,
            then: Vec::new(),
            else_: outside,
        });
    }

    /// `for pattern in items { body }` over an array: the elements in
    /// order, of the array `items` had when the loop started.
    pub(super) fn each_loop(&mut self, pattern: &Pattern, items: &Expr, body: &Expr) -> VarId {
        let ty = self.type_at(items.span);
        // A type with `impl Iterable` walks the array of its `toArray`
        // (T101, D77), an `opaque` alias in its own file too.
        let to_array = (self.cx).builtin_operation("Iterable", "toArray", &ty, items.span);
        if to_array.is_none() {
            if let Some(element) = self.received(&ty) {
                return self.receive_loop(pattern, items, body, &ty, element);
            }
        }
        let (element, value) = match to_array {
            Some((func, Type::Fun(_, array))) => {
                let Some(element) = self.cx.element_type(&array) else {
                    unreachable!("`toArray` gives an array");
                };
                let collection = self.expr(items);
                (
                    element,
                    self.let_(Ty::Obj, Value::Call(func, vec![collection])),
                )
            }
            _ => {
                let Some(element) = self.cx.element_type(&ty) else {
                    self.cx
                        .unsupported("a `for` over this value", "a later milestone", items.span);
                    return self.unit();
                };
                (element, self.expr(items))
            }
        };
        // A variable of its own, which assigning to `items` in the body does
        // not change.
        let array = self.var(Ty::Obj);
        self.push(Stmt::Assign(array, value));
        let len = self.let_(I64, Value::Length(array));
        let i = self.var(I64);
        let zero = self.let_(I64, Value::Const(Const::Int(0)));
        self.push(Stmt::Assign(i, zero));
        let stored = self.cx.ty(&element, items.span);
        let at = self.cx.loc(pattern.span);
        // The indexes from 0 to the last, when there is one.
        let any = self.let_(Ty::Bool, Value::Compare(CmpOp::Gt, len, zero));
        let (then, _) = self.nested(|s| {
            let one = s.let_(I64, Value::Const(Const::Int(1)));
            let last = s.let_(I64, Value::Arith(ArithOp::WrappingSub, len, one, at));
            s.rounds(i, last, false, at, |s| {
                let item = s.let_(stored, Value::Element(array, i));
                s.bind_pattern(pattern, item, &element);
                s.expr(body);
            });
        });
        self.push(Stmt::If {
            cond: any,
            then,
            else_: Vec::new(),
        });
        self.unit()
    }

    /// What the values of `ty` receive, if it is the receiver of a channel
    /// or an alias of one.
    fn received(&self, ty: &Type) -> Option<Type> {
        let mut ty = ty.clone();
        while let Type::Con(TyCon::Named(id), args) = &ty {
            if self.cx.stdlib_name(*id) == Some(("Channel", "receiver")) {
                return Some(args[0].clone());
            }
            let decl = self.cx.checked.types.get(id)?;
            let DeclBody::Alias(target) = &decl.body else {
                return None;
            };
            ty = substitute(target, &decl.args_map(args));
        }
        None
    }

    /// `for pattern in rx { body }` over the receiver of a channel: each
    /// value `Channel.receive` gives, until it gives `None` (T71).
    fn receive_loop(
        &mut self,
        pattern: &Pattern,
        items: &Expr,
        body: &Expr,
        ty: &Type,
        element: Type,
    ) -> VarId {
        let option = Type::Con(TyCon::Option, vec![element.clone()]);
        let receive = Type::Fun(
            vec![Param::positional(ty.clone())],
            Box::new(option.clone()),
        );
        let Some(func) = self
            .cx
            .stdlib_instance("Channel", "receive", &receive, items.span)
        else {
            self.cx
                .unsupported("a `for` over a channel", "T71", items.span);
            return self.unit();
        };
        let receiver = self.expr(items);
        let stored = self.cx.ty(&element, items.span);
        let i32 = Ty::Int {
            bits: 32,
            signed: true,
        };
        let (body, _) = self.nested(|s| {
            let item = s.let_(Ty::Obj, Value::Call(func, vec![receiver]));
            let tag = s.tag_of(item, &option, items.span);
            let none = s.let_(i32, Value::Const(Const::Int(0)));
            let ended = s.let_(Ty::Bool, Value::Compare(CmpOp::Eq, tag, none));
            let (stop, _) = s.nested(|s| {
                s.leave(Stmt::Break);
            });
            s.push(Stmt::If {
                cond: ended,
                then: stop,
                else_: Vec::new(),
            });
            let value = if s.cx.bare_none(&option, items.span).is_some() {
                s.payload_of(item, &option, stored, items.span)
            } else {
                s.field(item, (stored != Ty::Unit).then_some(0), stored)
            };
            s.bind_pattern(pattern, value, &element);
            s.expr(body);
        });
        self.push(Stmt::Loop {
            body,
            step: Vec::new(),
            held: Vec::new(),
            charge: Charge::One,
        });
        self.unit()
    }

    /// Replaces the array in `var` with a copy unless it can be changed in
    /// place.
    pub(super) fn make_array_unique(&mut self, var: VarId) {
        let unique = self.let_(Ty::Bool, Value::Runtime("hex_array_is_unique", vec![var]));
        let (else_, _) = self.nested(|s| {
            let copy = s.let_(Ty::Obj, Value::Runtime("hex_array_copy", vec![var]));
            s.push(Stmt::Assign(var, copy));
        });
        self.push(Stmt::If {
            cond: unique,
            then: Vec::new(),
            else_,
        });
    }

    /// `Array.push(place, value)`: the place's array, made unique, gets
    /// one more element (D9).
    pub(super) fn push_element(&mut self, place: &Expr, value: &Expr) -> VarId {
        let site = self.place(place);
        let value = self.expr(value);
        self.modify(place, site, &mut |s, array, _| {
            s.make_array_unique(array);
            let index = s.let_(I64, Value::Runtime("hex_array_push_slot", vec![array]));
            if s.vars[value.0 as usize] != Ty::Unit {
                s.push(Stmt::StoreElement(array, index, value));
            }
        });
        self.unit()
    }

    /// `Array.pop`, `shift`, `unshift`, `sort`, `reverse` and `fill` (D92):
    /// they change the place's array, as `push` does (D9); `None` for any
    /// other function. `ret` is the type of the call.
    pub(super) fn array_inout(
        &mut self,
        name: &str,
        values: &[&Expr],
        ret: &Type,
        span: Span,
    ) -> Option<VarId> {
        Some(match (name, values) {
            ("pop", [place]) => self.take_element(place, true, ret, span),
            ("shift", [place]) => self.take_element(place, false, ret, span),
            ("unshift", [place, value]) => {
                let site = self.place(place);
                let value = self.expr(value);
                self.modify(place, site, &mut |s, array, _| {
                    s.make_array_unique(array);
                    let slot = Value::Runtime("hex_array_unshift_slot", vec![array]);
                    let index = s.let_(I64, slot);
                    if s.vars[value.0 as usize] != Ty::Unit {
                        s.push(Stmt::StoreElement(array, index, value));
                    }
                });
                self.unit()
            }
            ("sort", [place, cmp]) => self.replace_with("Array", place, "toSorted", &[cmp], span),
            ("reverse", [place]) => self.replace_with("Array", place, "toReversed", &[], span),
            ("fill", [place, value]) => self.replace_with("Array", place, "filled", &[value], span),
            _ => return None,
        })
    }

    /// `pop` (the last element) or `shift` (the first): `Array.get` gives
    /// it as an `option`, then the unique array loses it in place.
    fn take_element(&mut self, place: &Expr, last: bool, ret: &Type, span: Span) -> VarId {
        let array_ty = self.type_at(place.span);
        let stored = self.cx.ty(ret, span);
        let got = self.var(stored);
        let concrete = Type::Fun(
            vec![
                Param::positional(array_ty),
                Param::positional(Type::con(TyCon::Int)),
            ],
            Box::new(ret.clone()),
        );
        let Some(get) = self.cx.stdlib_instance("Array", "get", &concrete, span) else {
            self.cx.unsupported("`Array.get`", "T152", span);
            return got;
        };
        let at = self.cx.loc(span);
        let site = self.place(place);
        self.modify(place, site, &mut |s, array, _| {
            s.make_array_unique(array);
            let index = if last {
                let n = s.let_(I64, Value::Length(array));
                let one = s.let_(I64, Value::Const(Const::Int(1)));
                s.let_(I64, Value::Arith(ArithOp::Sub, n, one, at))
            } else {
                s.let_(I64, Value::Const(Const::Int(0)))
            };
            let element = s.let_(stored, Value::Call(get, vec![array, index]));
            s.push(Stmt::Assign(got, element));
            s.let_(
                Ty::Unit,
                Value::Runtime("hex_array_remove", vec![array, index]),
            );
        });
        got
    }

    /// Calls the Hex function `helper` of the stdlib `module` on the
    /// place's value and the arguments, and stores the new value it
    /// returns in the place: an in-place function written as a pure one.
    pub(super) fn replace_with(
        &mut self,
        module: &str,
        place: &Expr,
        helper: &str,
        args: &[&Expr],
        span: Span,
    ) -> VarId {
        let array_ty = self.type_at(place.span);
        let site = self.place(place);
        let mut params = vec![Param::positional(array_ty.clone())];
        let mut computed = Vec::new();
        for arg in args {
            params.push(Param::positional(self.type_at(arg.span)));
            computed.push(self.expr(arg));
        }
        let concrete = Type::Fun(params, Box::new(array_ty));
        let Some(func) = self.cx.stdlib_instance(module, helper, &concrete, span) else {
            self.cx
                .unsupported(&format!("`{module}.{helper}`"), "T152", span);
            return self.unit();
        };
        self.modify(place, site, &mut |s, var, _| {
            let mut call = vec![var];
            call.extend(computed.iter().copied());
            let updated = s.let_(Ty::Obj, Value::Call(func, call));
            s.push(Stmt::Assign(var, updated));
        });
        self.unit()
    }
}

/// The in-place functions of `Url` (T120, D94) and the pure helper of
/// `lib/hex/Url.hex` that each one stores the result of.
pub(super) const URL_INOUT: &[(&str, &str)] = &[
    ("setProtocol", "withProtocol"),
    ("setUsername", "withUsername"),
    ("setPassword", "withPassword"),
    ("setHost", "withHost"),
    ("setHostname", "withHostname"),
    ("setPort", "withPort"),
    ("setPathname", "withPathname"),
    ("setSearch", "withSearch"),
    ("setHash", "withHash"),
    ("setSearchParams", "withSearchParams"),
    ("append", "paramsAppended"),
    ("set", "paramsSet"),
    ("delete", "paramsDeleted"),
    ("sort", "paramsSorted"),
];

/// The in-place functions of `Http.Headers` (T124, D100) and the pure
/// helper of `lib/hex/Http.hex` that each one stores the result of.
/// The setters of `Date` (D9, T153), each with the function that gives the
/// changed date.
pub(super) const DATE_INOUT: &[(&str, &str)] = &[
    ("setTime", "withTime"),
    ("setFullYear", "withFullYear"),
    ("setMonth", "withMonth"),
    ("setDate", "withDate"),
    ("setHours", "withHours"),
    ("setMinutes", "withMinutes"),
    ("setSeconds", "withSeconds"),
    ("setMilliseconds", "withMilliseconds"),
    ("setUTCFullYear", "withUTCFullYear"),
    ("setUTCMonth", "withUTCMonth"),
    ("setUTCDate", "withUTCDate"),
    ("setUTCHours", "withUTCHours"),
    ("setUTCMinutes", "withUTCMinutes"),
    ("setUTCSeconds", "withUTCSeconds"),
    ("setUTCMilliseconds", "withUTCMilliseconds"),
];

pub(super) const HTTP_INOUT: &[(&str, &str)] = &[
    ("append", "headersAppended"),
    ("set", "headersSet"),
    ("delete", "headersDeleted"),
];

/// Whether `expr` is a literal, or a tuple of them: it is made the same
/// wherever it is, with nothing read or changed and nothing that can fail.
/// Whether `expr` can be an element of a table of constants (see
/// [`Builder::array_from_table`]): a literal of a number, a string, a
/// `char` or a `bool`, a negated number literal, or a constructor without
/// a payload. Lowering it must then give one constant.
fn in_table(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Int { .. }
        | ExprKind::Float { .. }
        | ExprKind::String(_)
        | ExprKind::Char(_)
        | ExprKind::Bool(_)
        | ExprKind::Constructor(_) => true,
        ExprKind::Unary {
            op: UnaryOp::Neg,
            operand,
        } => matches!(operand.kind, ExprKind::Int { .. } | ExprKind::Float { .. }),
        _ => false,
    }
}

fn is_constant(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Int { .. }
        | ExprKind::Float { .. }
        | ExprKind::String(_)
        | ExprKind::Char(_)
        | ExprKind::Bool(_)
        | ExprKind::Unit => true,
        ExprKind::Unary {
            op: UnaryOp::Neg,
            operand,
        } => matches!(operand.kind, ExprKind::Int { .. } | ExprKind::Float { .. }),
        ExprKind::Tuple(elements) => elements.iter().all(is_constant),
        _ => false,
    }
}
