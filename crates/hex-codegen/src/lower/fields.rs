//! The intrinsics of `Fields` and `Constructors` in a derive written in Hex
//! (D329, F1). The type checker checked each one once, with `'field`
//! abstract; here, where the type that asks for the derive is concrete, its
//! function is inlined once for each field, with `'field` that field's
//! type, or once for each constructor. `f.name`, `f.index`, `f.optional`,
//! `c.name`, `c.index`, `c.payload` and `c.doc` become constants,
//! `f.value` reads the field and `f.type` is `()`, so nothing is left to
//! reflect on while the program runs. `f` and `c` become records only
//! where they are used as a whole.

use std::collections::{HashMap, HashSet};

use hex_syntax::ast::*;
use hex_syntax::Span;
use hex_types::check::derives::{AttrOwner, AttrRead, DeriveCall, Intrinsic};
use hex_types::{DefId, TyCon, TyVar, Type};

use super::arrays::I64;
use super::closures::{walk, Node};
use super::{slots, Builder, FieldInfo, Lowerer};
use crate::ir::{CmpOp, Const, Stmt, Ty, Value, VarId};

const I32: Ty = Ty::Int {
    bits: 32,
    signed: true,
};

/// The field at hand, while a function given to an intrinsic is inlined
/// for it.
#[derive(Clone)]
pub(super) struct FieldAt {
    name: String,
    /// The constructor whose payload it is in, for its attributes.
    ctor: Option<String>,
    index: usize,
    optional: bool,
    /// The value read from, its field's slot and storage: for `f.value`.
    value: Option<(VarId, Option<u32>, Ty)>,
}

/// The constructor at hand, while a function given to an intrinsic of
/// `Constructors` is inlined for it (T408).
#[derive(Clone)]
pub(super) struct CtorAt {
    name: String,
    index: usize,
    /// The tag of its `Constructors.payload`: `None`, `Tuple` or `Record`.
    payload: u32,
    /// The constructor's own tag.
    tag: u32,
    /// Its payload, as fields: by name for an inline record, `"0"`, `"1"`
    /// and so on by position.
    fields: Vec<FieldInfo>,
    /// The value it was matched in, for `Fields.map(c, ...)`.
    value: Option<VarId>,
    /// Its definition, for `c.doc`.
    def: DefId,
}

/// What the parameter of an inlined function is.
enum Given {
    Field(FieldAt),
    Constructor(CtorAt),
}

/// One field of the type that asks for the derive, as an intrinsic sees it.
struct Unrolled<'e> {
    at: FieldAt,
    /// The function for this field, and its `'field`.
    function: &'e Function,
    span: Span,
    var: TyVar,
    /// What `'field` is for this field.
    field_ty: Type,
    /// How the field is stored.
    stored: Type,
}

impl Lowerer<'_> {
    /// The doc comment of constructor `ctor` without its markers, as a
    /// hover shows it, or `None` when it has none or the text is empty:
    /// what `c.doc` gives. Every file the program loads is here, those of
    /// dependencies and of the standard library too.
    fn ctor_doc_text(&self, ctor: DefId) -> Option<String> {
        let span = *self.res.docs.get(&ctor)?;
        let text = hex_syntax::doc_text(self.file_of(span).slice(span));
        (!text.is_empty()).then_some(text)
    }

    /// The spans of the functions given to intrinsics, which are inlined
    /// and so never closures.
    pub(super) fn unrolled(&self) -> HashSet<Span> {
        (self.checked.derive_calls.values())
            .flat_map(|call| [call.each, call.optional])
            .flatten()
            .map(|(span, _)| span)
            .collect()
    }
}

impl Builder<'_, '_> {
    /// `Fields.map(...)` or another intrinsic at `expr`, unrolled for the
    /// fields of the type that asks for the derive.
    pub(super) fn derive_call(
        &mut self,
        expr: &Expr,
        call: &DeriveCall,
        piped: Option<&Expr>,
        args: &[Arg],
    ) -> VarId {
        let mut given: Vec<&Expr> = piped.into_iter().collect();
        let mut optional = None;
        for arg in args {
            match &arg.kind {
                ArgKind::Positional(value) => given.push(value),
                ArgKind::Labeled {
                    value: Some(value), ..
                } => optional = Some(value),
                _ => {}
            }
        }
        let self_ty = substitute_var(call.self_var, &self.subst);
        if call.intrinsic.on_constructors() {
            return self.constructors_call(expr, call, &self_ty, &given);
        }
        let mut rest = given.into_iter();
        let (tag, infos, object, ctor) = if let Some((c, _)) = call.on {
            // The payload of the constructor at hand: `c` is not a value.
            rest.next();
            let Some(at) = self.ctor_at.get(&c).cloned() else {
                return self.unit();
            };
            let object = at.value.filter(|_| call.intrinsic.reads());
            (at.tag, at.fields, object, Some(at.name))
        } else {
            let Some((tag, infos)) = self.cx.record(&self_ty) else {
                return self.unit();
            };
            let object = if call.intrinsic.reads() {
                let value = rest.next().expect("checked");
                Some(self.expr(value))
            } else {
                None
            };
            (tag, infos, object, None)
        };
        let init = if call.intrinsic == Intrinsic::Fold {
            Some(self.expr(rest.next().expect("checked")))
        } else {
            None
        };
        let each = rest.next().map(|e| (e, call.each));
        let optional = optional.map(|e| (e, call.optional));
        let storage: Vec<Ty> = infos.iter().map(|f| self.cx.ty(&f.ty, expr.span)).collect();
        // The shape of the value read is not told (see `field_property`).
        let places = slots(&storage);
        let mut fields = Vec::new();
        for (index, info) in infos.iter().enumerate() {
            let held = match &info.ty {
                Type::Con(TyCon::Option, args) if args.len() == 1 => Some(args[0].clone()),
                _ => None,
            };
            let is_optional = info.optional || held.is_some();
            let (function, field_ty) = match (&optional, held) {
                (Some(opt), Some(held)) if is_optional => (*opt, held),
                _ => match each {
                    Some(each) => (each, info.ty.clone()),
                    None => return self.unit(),
                },
            };
            let (function_expr, Some((span, var))) = function else {
                return self.unit();
            };
            let ExprKind::Function(lambda) = &function_expr.kind else {
                return self.unit();
            };
            fields.push(Unrolled {
                at: FieldAt {
                    name: info.name.clone(),
                    ctor: ctor.clone(),
                    index,
                    optional: is_optional,
                    value: object.map(|o| (o, places[index], storage[index])),
                },
                function: lambda,
                span,
                var,
                field_ty,
                stored: info.ty.clone(),
            });
        }
        match call.intrinsic {
            Intrinsic::Map | Intrinsic::List => {
                let values: Vec<VarId> = (fields.iter())
                    .map(|field| self.inline(field, None))
                    .collect();
                let ty = self.type_at(expr.span);
                let element = self.cx.element_type(&ty).unwrap_or(Type::Error);
                self.array_of(&element, values, expr.span)
            }
            Intrinsic::Fold => {
                let mut acc = init.expect("a fold");
                for field in &fields {
                    acc = self.inline(field, Some(acc));
                }
                acc
            }
            Intrinsic::Build => {
                let parts = (fields.iter())
                    .map(|field| self.inline(field, None))
                    .collect();
                self.construct_fields(tag, parts)
            }
            Intrinsic::TryBuild => self.try_build(expr, tag, &fields),
            Intrinsic::Match | Intrinsic::Find | Intrinsic::Each => {
                unreachable!("lowered by `constructors_call`")
            }
        }
    }

    /// The length of the `Fields.list(...)` or `Fields.map(...)` at `expr`
    /// when nothing but its length is needed: the number of fields, with
    /// no array built (T413). Only when building it would do nothing
    /// else: the value it reads, if any, is a name, and its functions
    /// only read `f` and constants.
    pub(super) fn derive_length(&mut self, expr: &Expr) -> Option<usize> {
        let call = self.cx.checked.derive_calls.get(&expr.span)?;
        if !matches!(call.intrinsic, Intrinsic::Map | Intrinsic::List) {
            return None;
        }
        let args: Vec<&Expr> = match &expr.kind {
            ExprKind::Call { args, .. } => args.iter().filter_map(arg_value).collect(),
            ExprKind::Pipe { value, args, .. } => std::iter::once(&**value)
                .chain(args.iter().flatten().filter_map(arg_value))
                .collect(),
            _ => return None,
        };
        let quiet = |e: &Expr| match &e.kind {
            ExprKind::Var(_) => true,
            ExprKind::Function(function) => only_reads(&function.body),
            _ => false,
        };
        if !args.into_iter().all(quiet) {
            return None;
        }
        match call.on {
            Some((c, _)) => self.ctor_at.get(&c).map(|at| at.fields.len()),
            None => {
                let self_ty = substitute_var(call.self_var, &self.subst);
                self.cx.record(&self_ty).map(|(_, infos)| infos.len())
            }
        }
    }

    /// `Constructors.match(...)` and the others at `expr`, unrolled for the
    /// constructors of `self_ty` (T408).
    fn constructors_call(
        &mut self,
        expr: &Expr,
        call: &DeriveCall,
        self_ty: &Type,
        given: &[&Expr],
    ) -> VarId {
        let (Some(function_expr), Some((span, _))) = (given.last(), call.each) else {
            return self.unit();
        };
        let ExprKind::Function(function) = &function_expr.kind else {
            return self.unit();
        };
        let first = match call.intrinsic {
            Intrinsic::Each => None,
            _ => Some(self.expr(given[0])),
        };
        let ctors = self.cx.constructors(self_ty);
        let mut at: Vec<CtorAt> = Vec::new();
        for (index, &ctor) in ctors.iter().enumerate() {
            let (fields, word) = self.ctor_fields(ctor, self_ty, expr.span);
            at.push(CtorAt {
                name: self.cx.res.def(ctor).name.clone(),
                index,
                payload: self.payload_tag(word),
                tag: self.cx.tags.get(&ctor).copied().unwrap_or(0),
                fields,
                value: None,
                def: ctor,
            });
        }
        let ty = self.type_at(expr.span);
        match call.intrinsic {
            Intrinsic::Each => {
                let values = (at.into_iter())
                    .map(|c| self.inline_function(function, span, None, Given::Constructor(c)))
                    .collect();
                let element = self.cx.element_type(&ty).unwrap_or(Type::Error);
                self.array_of(&element, values, expr.span)
            }
            Intrinsic::Match => {
                let value = first.expect("a value");
                let stored = self.cx.ty(&ty, expr.span);
                let result = self.var(stored);
                let label = self.label();
                let (body, _) = self.nested(|s| {
                    let tag = s.tag_of(value, self_ty, expr.span);
                    for mut c in at {
                        let want = s.let_(I32, Value::Const(Const::Int(c.tag.into())));
                        let is = s.let_(Ty::Bool, Value::Compare(CmpOp::Eq, tag, want));
                        c.value = Some(value);
                        let (then, _) = s.nested(|s| {
                            let out =
                                s.inline_function(function, span, None, Given::Constructor(c));
                            s.push(Stmt::Assign(result, out));
                            s.leave(Stmt::Exit(label));
                        });
                        s.push(Stmt::If {
                            cond: is,
                            then,
                            else_: Vec::new(),
                        });
                    }
                    s.leave(Stmt::Unreachable);
                });
                self.push(Stmt::Block { label, body });
                result
            }
            Intrinsic::Find => {
                let name = first.expect("a name");
                let result = self.var(Ty::Obj);
                let label = self.label();
                let (body, _) = self.nested(|s| {
                    for c in at {
                        let text = s.cx.string(&c.name);
                        let want = s.let_(Ty::Obj, Value::Const(Const::Str(text)));
                        let same =
                            s.let_(Ty::Bool, Value::Runtime("hex_string_eq", vec![name, want]));
                        let (then, _) = s.nested(|s| {
                            let out =
                                s.inline_function(function, span, None, Given::Constructor(c));
                            let some = s.some_of(&ty, out, expr.span);
                            s.push(Stmt::Assign(result, some));
                            s.leave(Stmt::Exit(label));
                        });
                        s.push(Stmt::If {
                            cond: same,
                            then,
                            else_: Vec::new(),
                        });
                    }
                    let none = s.none_of(&ty, expr.span);
                    s.push(Stmt::Assign(result, none));
                });
                self.push(Stmt::Block { label, body });
                result
            }
            _ => unreachable!("an intrinsic of `Constructors`"),
        }
    }

    /// The payload of constructor `ctor` in a value of `ty`, as fields, and
    /// which `Constructors.payload` it is.
    fn ctor_fields(&mut self, ctor: DefId, ty: &Type, at: Span) -> (Vec<FieldInfo>, &'static str) {
        let types = self.payload_types(ctor, ty);
        if self.cx.checked.types.contains_key(&ctor) {
            if let Some((_, fields)) = types.first().and_then(|t| self.cx.record(t)) {
                return (fields, "Record");
            }
        }
        let _ = at;
        if types.is_empty() {
            return (Vec::new(), "None");
        }
        let fields = (types.into_iter().enumerate())
            .map(|(i, ty)| FieldInfo {
                name: i.to_string(),
                optional: false,
                ty,
            })
            .collect();
        (fields, "Tuple")
    }

    /// The tag of the constructor `word` of `Constructors.payload`.
    fn payload_tag(&self, word: &str) -> u32 {
        let res = self.cx.res;
        (res.defs.iter().enumerate())
            .find(|(_, d)| {
                d.name == word
                    && res.stdlib_files.contains(&d.file)
                    && res.file_modules.get(d.file as usize).map(String::as_str)
                        == Some("Constructors")
            })
            .and_then(|(i, _)| self.cx.tags.get(&DefId(i as u32)).copied())
            .unwrap_or(0)
    }

    /// `Fields.tryBuild(...)`: each field's result in order, leaving with
    /// the first `Error`, else `Ok` of the record.
    fn try_build(&mut self, expr: &Expr, tag: u32, fields: &[Unrolled]) -> VarId {
        let error_ty = match self.cx.unfold(&self.type_at(expr.span)) {
            Type::Con(TyCon::Result, args) => args[1].clone(),
            _ => Type::Error,
        };
        let error_storage = self.cx.ty(&error_ty, expr.span);
        let result = self.var(Ty::Obj);
        let label = self.label();
        let (body, _) = self.nested(|s| {
            let mut parts = Vec::new();
            for field in fields {
                let outcome = s.inline(field, None);
                let found = s.let_(I32, Value::Tag(outcome));
                let zero = s.let_(I32, Value::Const(Const::Int(0)));
                let ok = s.let_(Ty::Bool, Value::Compare(CmpOp::Eq, found, zero));
                let (failed, _) = s.nested(|s| {
                    s.shape(outcome, 1, &[error_storage]);
                    let slot = (error_storage != Ty::Unit).then_some(0);
                    let error = s.field(outcome, slot, error_storage);
                    let error = s.construct_fields(1, vec![error]);
                    s.push(Stmt::Assign(result, error));
                    s.leave(Stmt::Exit(label));
                });
                s.push(Stmt::If {
                    cond: ok,
                    then: Vec::new(),
                    else_: failed,
                });
                let stored = s.cx.ty(&field.stored, expr.span);
                s.shape(outcome, 0, &[stored]);
                parts.push(s.field(outcome, (stored != Ty::Unit).then_some(0), stored));
            }
            let record = s.construct_fields(tag, parts);
            let ok = s.construct_fields(0, vec![record]);
            s.push(Stmt::Assign(result, ok));
        });
        self.push(Stmt::Block { label, body });
        result
    }

    /// The function of `field` inlined for it, after `acc` for a fold.
    fn inline(&mut self, field: &Unrolled, acc: Option<VarId>) -> VarId {
        let outer = self.subst.insert(field.var, field.field_ty.clone());
        let value = self.inline_function(
            field.function,
            field.span,
            acc,
            Given::Field(field.at.clone()),
        );
        match outer {
            Some(outer) => self.subst.insert(field.var, outer),
            None => self.subst.remove(&field.var),
        };
        value
    }

    /// `function`, written at `span`, inlined with its parameter `given`,
    /// after `acc` for a fold.
    fn inline_function(
        &mut self,
        function: &Function,
        span: Span,
        acc: Option<VarId>,
        given: Given,
    ) -> VarId {
        let function_ty = self.type_at(span);
        let (param_tys, ret) = match self.cx.unfold(&function_ty) {
            Type::Fun(params, ret) => (params.into_iter().map(|p| p.ty).collect(), *ret),
            _ => (Vec::new(), Type::Error),
        };
        let patterns: Vec<(&Pattern, bool)> = (function.params.iter())
            .filter_map(|p| match &p.kind {
                ParamKind::Positional {
                    pattern, mutable, ..
                } => Some((pattern, *mutable)),
                _ => None,
            })
            .collect();
        // The names the function binds are its own each time it is
        // inlined: a field of another type gets other variables, as a
        // `switch` reuses the variable a name already has (or-patterns).
        let outer_locals = self.locals.clone();
        let (acc_pattern, f_pattern) = match (acc, patterns.as_slice()) {
            (Some(_), [acc, (f, _)]) => (Some(*acc), Some(*f)),
            (None, [(f, _)]) => (None, Some(*f)),
            _ => (None, None),
        };
        if let (Some((pattern, mutable)), Some(acc)) = (acc_pattern, acc) {
            let ty = param_tys.first().cloned().unwrap_or(Type::Error);
            // `mut acc` changes in place, and the variable that it is may
            // have another name, which keeps its value.
            let acc = if mutable {
                let own = self.var(self.vars[acc.0 as usize]);
                self.push(Stmt::Assign(own, acc));
                own
            } else {
                acc
            };
            self.bind_pattern(pattern, acc, &ty);
        }
        let mut bound = None;
        if let Some(pattern) = f_pattern {
            let id = match &pattern.kind {
                PatternKind::Var(name) => self.cx.res.bindings.get(&name.span).copied(),
                _ => None,
            };
            match id {
                Some(id) if !whole(&function.body, id, self.cx) => {
                    match given {
                        Given::Field(at) => self.field_at.insert(id, at).is_some(),
                        Given::Constructor(at) => self.ctor_at.insert(id, at).is_some(),
                    };
                    bound = Some(id);
                }
                _ if matches!(pattern.kind, PatternKind::Wildcard) => {}
                _ => {
                    let ty = param_tys.last().cloned().unwrap_or(Type::Error);
                    let record = match &given {
                        Given::Field(at) => self.field_record(at, pattern.span),
                        Given::Constructor(at) => self.ctor_record(at, pattern.span),
                    };
                    self.bind_pattern(pattern, record, &ty);
                    // Still known, for `Fields.map(c, ...)` and `f.attrs`.
                    if let Some(id) = id {
                        match given {
                            Given::Field(at) => self.field_at.insert(id, at).is_some(),
                            Given::Constructor(at) => self.ctor_at.insert(id, at).is_some(),
                        };
                        bound = Some(id);
                    }
                }
            }
        }
        let value = if leaves(&function.body) {
            let ret_ty = self.cx.ty(&ret, span);
            let result = self.var(ret_ty);
            let label = self.label();
            let outer_exit = self.exit.replace((label, result));
            let outer_ret = std::mem::replace(&mut self.ret, ret);
            let (body, _) = self.nested(|s| {
                let value = s.expr(&function.body);
                s.push(Stmt::Assign(result, value));
            });
            self.push(Stmt::Block { label, body });
            self.exit = outer_exit;
            self.ret = outer_ret;
            result
        } else {
            self.expr(&function.body)
        };
        if let Some(id) = bound {
            self.field_at.remove(&id);
            self.ctor_at.remove(&id);
        }
        self.locals = outer_locals;
        value
    }

    /// `c` as a record of `Constructors.constructor`, for code that uses it
    /// whole.
    fn ctor_record(&mut self, at: &CtorAt, span: Span) -> VarId {
        let id = self.cx.string(&at.name);
        let name = self.let_(Ty::Obj, Value::Const(Const::Str(id)));
        let index = self.let_(I64, Value::Const(Const::Int(at.index as i128)));
        let payload = self.construct_fields(at.payload, Vec::new());
        let doc = self.ctor_doc(at, span);
        self.construct_fields(0, vec![name, index, payload, doc])
    }

    /// `c.doc`: `Some` of the doc comment of the constructor at hand, or
    /// `None`. The text is a constant, written into the program only
    /// where `c.doc` is read or `c` is used whole.
    fn ctor_doc(&mut self, at: &CtorAt, span: Span) -> VarId {
        let ty = Type::Con(TyCon::Option, vec![Type::Con(TyCon::String, Vec::new())]);
        match self.cx.ctor_doc_text(at.def) {
            Some(doc) => {
                let id = self.cx.string(&doc);
                let text = self.let_(Ty::Obj, Value::Const(Const::Str(id)));
                self.some_of(&ty, text, span)
            }
            None => self.none_of(&ty, span),
        }
    }

    /// `f` as a record of `Fields.field` or `Fields.slot`, for code that
    /// uses it whole.
    fn field_record(&mut self, at: &FieldAt, span: Span) -> VarId {
        let id = self.cx.string(&at.name);
        let name = self.let_(Ty::Obj, Value::Const(Const::Str(id)));
        let index = self.let_(I64, Value::Const(Const::Int(at.index as i128)));
        let optional = self.let_(Ty::Bool, Value::Const(Const::Bool(at.optional)));
        let mut parts = vec![name, index, optional];
        if let Some((object, slot, stored)) = at.value {
            parts.push(self.field(object, slot, stored));
        }
        let _ = span;
        self.construct_fields(0, parts)
    }

    /// `f.name` and the others, of the field at hand, or `None` when
    /// `value` is not the field at hand.
    pub(super) fn field_property(&mut self, value: &Expr, name: &Name) -> Option<VarId> {
        let ExprKind::Var(path) = &value.kind else {
            return None;
        };
        let id = self.cx.res.uses.get(&path.last().span)?;
        if let Some(at) = self.ctor_at.get(id).cloned() {
            return Some(match name.text.as_str() {
                "name" => {
                    let text = self.cx.string(&at.name);
                    self.let_(Ty::Obj, Value::Const(Const::Str(text)))
                }
                "index" => self.let_(I64, Value::Const(Const::Int(at.index as i128))),
                "payload" => self.construct_fields(at.payload, Vec::new()),
                "doc" => self.ctor_doc(&at, value.span),
                _ => self.unit(),
            });
        }
        let at = self.field_at.get(id)?.clone();
        Some(match name.text.as_str() {
            "name" => {
                let text = self.cx.string(&at.name);
                self.let_(Ty::Obj, Value::Const(Const::Str(text)))
            }
            "index" => self.let_(I64, Value::Const(Const::Int(at.index as i128))),
            "optional" => self.let_(Ty::Bool, Value::Const(Const::Bool(at.optional))),
            "value" => match at.value {
                // Its shape is not told (T413): with it, reuse (T84) would
                // build what the derive returns, a `Json.t` of the same
                // size, in the memory of the value, and a parameter reset
                // is owned, so each caller counts it once more.
                Some((object, slot, stored)) => self.field(object, slot, stored),
                None => self.unit(),
            },
            _ => self.unit(),
        })
    }
}

impl Builder<'_, '_> {
    /// `f.attrs.x`, `c.attrs.x` or `self.attrs.x` (T409): `Some` of what
    /// the attribute gives where the type that asks for the derive writes
    /// it, worked out here, or `None` where it is not written.
    pub(super) fn attr_read(&mut self, expr: &Expr, read: AttrRead) -> VarId {
        let ty = self.type_at(expr.span);
        let self_ty = substitute_var(read.self_var, &self.subst);
        let (type_def, type_args) = match self.cx.unfold(&self_ty) {
            Type::Con(TyCon::Named(id), args) => (id, args),
            _ => return self.none_of(&ty, expr.span),
        };
        let owner = match read.of {
            None => AttrOwner::Type,
            Some(id) => {
                if let Some(at) = self.field_at.get(&id) {
                    AttrOwner::Field {
                        ctor: at.ctor.clone(),
                        field: at.name.clone(),
                    }
                } else if let Some(at) = self.ctor_at.get(&id) {
                    AttrOwner::Constructor(at.name.clone())
                } else {
                    return self.none_of(&ty, expr.span);
                }
            }
        };
        let record = (self.cx.checked.derive_attrs.get(&type_def)).and_then(|records| {
            records
                .iter()
                .find(|r| r.trait_def == read.trait_def && r.attr == read.attr && r.owner == owner)
        });
        let Some(record) = record else {
            return self.none_of(&ty, expr.span);
        };
        // The type's parameters, as this instance has them.
        let mut subst = self.subst.clone();
        for (var, arg) in record.params.iter().zip(&type_args) {
            let arg = match arg {
                Type::Con(TyCon::Option, held) if record.open_field == Some(*var) => &held[0],
                _ => arg,
            };
            subst.insert(*var, arg.clone());
        }
        let outer = std::mem::replace(&mut self.subst, subst);
        // Its arguments are code of the file that has them, not the derive's.
        let written = Some(self.cx.res.home_at(record.span));
        let reader = std::mem::replace(&mut self.file, written);
        self.cx.attributes.push(record);
        // An attribute that is a function is called with what is written after
        // its name. It need not have a body of its own: `let within = around`.
        let used = hex_types::types::substitute(&record.ty, &self.subst);
        let given = match &used {
            Type::Fun(_, ret) if record.called => ret,
            other => other,
        };
        if self.cx.recheck {
            // What the derive reads is what the attribute gives here.
            let given = Type::Con(TyCon::Option, vec![given.clone()]);
            self.cx.same_type(&given, &ty, expr.span);
        }
        let value = match &used {
            Type::Fun(params, ret)
                if record.called && self.cx.bodies.contains_key(&record.attr) =>
            {
                let scheme = self.cx.checked.def_types[&record.attr].clone();
                let mut types = HashMap::new();
                if let Some((var, ty)) = &record.field {
                    let mut shown = Vec::new();
                    hex_types::types::collect_vars(&scheme.ty, &mut shown);
                    if !shown.contains(var) {
                        types.insert(*var, hex_types::types::substitute(ty, &self.subst));
                    }
                }
                let at = (record.span, self.file);
                self.cx.bind_scheme(&scheme, &used, &mut types, at);
                let func = self.cx.instance(record.attr, types, record.span);
                let ret = self.cx.ty(ret, record.span);
                let args = self.attribute_call_args(record, params);
                self.let_(ret, Value::Call(func, args))
            }
            Type::Fun(params, ret) if record.called => {
                let closure = self.value_of(&record.name(), record.attr);
                let ret = self.cx.ty(ret, record.span);
                let args = self.attribute_call_args(record, params);
                self.let_(ret, Value::CallClosure(closure, args))
            }
            _ => self.value_of(&record.name(), record.attr),
        };
        self.cx.attributes.pop();
        self.file = reader;
        self.subst = outer;
        self.some_of(&ty, value, expr.span)
    }

    /// The arguments of the call that gives the value of an attribute, in
    /// the order its function takes them (`calls::canonical`), computed in
    /// the order they are written: the positional ones, then the labeled
    /// ones (T458). An optional parameter is passed as an `option`, `None`
    /// when the attribute leaves it out, so the function computes its
    /// default.
    fn attribute_call_args(
        &mut self,
        record: &hex_types::check::derives::AttrRecord,
        params: &[hex_types::types::Param],
    ) -> Vec<VarId> {
        let mut positional = record
            .args
            .iter()
            .map(|a| self.expr(a))
            .collect::<Vec<_>>()
            .into_iter();
        let labeled: Vec<(String, VarId)> = (record.labeled.iter())
            .map(|(label, value)| (label.clone(), self.expr(value)))
            .collect();
        let mut full = Vec::new();
        for param in params {
            let given = match &param.label {
                None => positional.next(),
                Some(label) => (labeled.iter()).find(|(l, _)| l == label).map(|(_, v)| *v),
            };
            let option = Type::Con(hex_types::TyCon::Option, vec![param.ty.clone()]);
            full.push(match given {
                Some(value) if param.optional => self.some_of(&option, value, record.span),
                Some(value) => value,
                None => self.none_of(&option, record.span),
            });
        }
        super::calls::canonical(params)
            .into_iter()
            .map(|i| full[i])
            .collect()
    }
}

/// `var` as `subst` has it.
fn substitute_var(var: TyVar, subst: &HashMap<TyVar, Type>) -> Type {
    subst.get(&var).cloned().unwrap_or(Type::Error)
}

/// Whether `body` uses the variable `id` other than as `id.name`, or as the
/// `c` an intrinsic reads: whole, or inside a closure, which captures it.
/// The functions given to intrinsics are inlined, so they are no closures.
fn whole(body: &Expr, id: DefId, cx: &Lowerer) -> bool {
    let mut closures = Vec::new();
    let mut bases: HashSet<Span> = (cx.checked.derive_calls.values())
        .filter_map(|call| call.on)
        .filter(|(c, _)| *c == id)
        .map(|(_, span)| span)
        .collect();
    let unrolled = cx.unrolled();
    let mut uses = Vec::new();
    walk(body, &mut |node| match node {
        Node::Expr(expr) => match &expr.kind {
            ExprKind::Function(_) if !unrolled.contains(&expr.span) => closures.push(expr.span),
            ExprKind::Field { value, .. } => {
                bases.insert(value.span);
            }
            ExprKind::Var(path) if cx.res.uses.get(&path.last().span) == Some(&id) => {
                uses.push(expr.span);
            }
            _ => {}
        },
        Node::Pun(name) => {
            if cx.res.uses.get(&name.span) == Some(&id) {
                uses.push(Span::empty(0));
            }
        }
    });
    uses.iter().any(|span| {
        !bases.contains(span)
            || closures
                .iter()
                .any(|c| c.start <= span.start && span.end <= c.end)
    })
}

/// Whether `body` may leave early, with `return` or `try`, outside the
/// closures in it.
fn leaves(body: &Expr) -> bool {
    let mut found = false;
    walk(body, &mut |node| {
        if let Node::Expr(expr) = node {
            if matches!(expr.kind, ExprKind::Return(_) | ExprKind::Try(_)) {
                found = true;
            }
        }
    });
    found
}

/// The value an argument gives, positional or labelled.
fn arg_value(arg: &Arg) -> Option<&Expr> {
    match &arg.kind {
        ArgKind::Positional(value) => Some(value),
        ArgKind::Labeled { value, .. } => value.as_ref(),
        ArgKind::Placeholder | ArgKind::Partial => None,
    }
}

/// Whether `body` only reads names, fields and constants, so leaving it
/// out changes nothing but the value (T413).
fn only_reads(body: &Expr) -> bool {
    match &body.kind {
        ExprKind::Int { .. }
        | ExprKind::Float { .. }
        | ExprKind::String(_)
        | ExprKind::Char(_)
        | ExprKind::Bool(_)
        | ExprKind::Unit
        | ExprKind::Var(_)
        | ExprKind::Constructor(_) => true,
        ExprKind::Field { value, .. } => only_reads(value),
        ExprKind::Tuple(items) => items.iter().all(only_reads),
        _ => false,
    }
}
