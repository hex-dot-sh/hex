//! The intrinsics of `Fields` in a derive written in Hex (D329, F1). The
//! type checker checked each one once, with `'field` abstract; here, where
//! the type that asks for the derive is concrete, its function is inlined
//! once for each field, with `'field` that field's type. `f.name`,
//! `f.index` and `f.optional` become constants, `f.value` reads the field
//! and `f.type` is `()`, so nothing is left to reflect on while the program
//! runs. `f` becomes a record only where it is used as a whole.

use std::collections::{HashMap, HashSet};

use hex_syntax::ast::*;
use hex_syntax::Span;
use hex_types::check::derives::{DeriveCall, Intrinsic};
use hex_types::{DefId, TyCon, TyVar, Type};

use super::arrays::I64;
use super::closures::{walk, Node};
use super::{slots, Builder, Lowerer};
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
    index: usize,
    optional: bool,
    /// The value read from, its field's slot and storage: for `f.value`.
    value: Option<(VarId, Option<u32>, Ty)>,
    /// How the fields of the value are stored, told before each read.
    storage: Vec<Ty>,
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
        let Some((tag, infos)) = self.cx.record(&self_ty) else {
            self.cx
                .unsupported("a derive for this type", "T408", expr.span);
            return self.unit();
        };
        let mut rest = given.into_iter();
        let object = if call.intrinsic.reads() {
            let value = rest.next().expect("checked");
            Some(self.expr(value))
        } else {
            None
        };
        let init = if call.intrinsic == Intrinsic::Fold {
            Some(self.expr(rest.next().expect("checked")))
        } else {
            None
        };
        let each = rest.next().map(|e| (e, call.each));
        let optional = optional.map(|e| (e, call.optional));
        let storage: Vec<Ty> = infos.iter().map(|f| self.cx.ty(&f.ty, expr.span)).collect();
        if let Some(object) = object {
            self.shape(object, &storage);
        }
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
                    index,
                    optional: is_optional,
                    value: object.map(|o| (o, places[index], storage[index])),
                    storage: storage.clone(),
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
        }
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
                    s.shape(outcome, &[error_storage]);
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
                s.shape(outcome, &[stored]);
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
        let function_ty = self.type_at(field.span);
        let (param_tys, ret) = match self.cx.unfold(&function_ty) {
            Type::Fun(params, ret) => (params.into_iter().map(|p| p.ty).collect(), *ret),
            _ => (Vec::new(), Type::Error),
        };
        let patterns: Vec<&Pattern> = (field.function.params.iter())
            .filter_map(|p| match &p.kind {
                ParamKind::Positional { pattern, .. } => Some(pattern),
                _ => None,
            })
            .collect();
        let (acc_pattern, f_pattern) = match (acc, patterns.as_slice()) {
            (Some(_), [acc, f]) => (Some(*acc), Some(*f)),
            (None, [f]) => (None, Some(*f)),
            _ => (None, None),
        };
        if let (Some(pattern), Some(acc)) = (acc_pattern, acc) {
            let ty = param_tys.first().cloned().unwrap_or(Type::Error);
            self.bind_pattern(pattern, acc, &ty);
        }
        let mut bound = None;
        if let Some(pattern) = f_pattern {
            let id = match &pattern.kind {
                PatternKind::Var(name) => self.cx.res.bindings.get(&name.span).copied(),
                _ => None,
            };
            match id {
                Some(id) if !whole(&field.function.body, id, self.cx) => {
                    self.field_at.insert(id, field.at.clone());
                    bound = Some(id);
                }
                _ if matches!(pattern.kind, PatternKind::Wildcard) => {}
                _ => {
                    let ty = param_tys.last().cloned().unwrap_or(Type::Error);
                    let record = self.field_record(&field.at, pattern.span);
                    self.bind_pattern(pattern, record, &ty);
                }
            }
        }
        let value = if leaves(&field.function.body) {
            let ret_ty = self.cx.ty(&ret, field.span);
            let result = self.var(ret_ty);
            let label = self.label();
            let outer_exit = self.exit.replace((label, result));
            let outer_ret = std::mem::replace(&mut self.ret, ret);
            let (body, _) = self.nested(|s| {
                let value = s.expr(&field.function.body);
                s.push(Stmt::Assign(result, value));
            });
            self.push(Stmt::Block { label, body });
            self.exit = outer_exit;
            self.ret = outer_ret;
            result
        } else {
            self.expr(&field.function.body)
        };
        if let Some(id) = bound {
            self.field_at.remove(&id);
        }
        match outer {
            Some(outer) => self.subst.insert(field.var, outer),
            None => self.subst.remove(&field.var),
        };
        value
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
            self.shape(object, &at.storage);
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
        let at = self.field_at.get(id)?.clone();
        Some(match name.text.as_str() {
            "name" => {
                let text = self.cx.string(&at.name);
                self.let_(Ty::Obj, Value::Const(Const::Str(text)))
            }
            "index" => self.let_(I64, Value::Const(Const::Int(at.index as i128))),
            "optional" => self.let_(Ty::Bool, Value::Const(Const::Bool(at.optional))),
            "value" => match at.value {
                Some((object, slot, stored)) => {
                    self.shape(object, &at.storage);
                    self.field(object, slot, stored)
                }
                None => self.unit(),
            },
            _ => self.unit(),
        })
    }
}

/// `var` as `subst` has it.
fn substitute_var(var: TyVar, subst: &HashMap<TyVar, Type>) -> Type {
    subst.get(&var).cloned().unwrap_or(Type::Error)
}

/// Whether `body` uses the variable `id` other than as `id.name`: whole,
/// or inside a closure, which captures it.
fn whole(body: &Expr, id: DefId, cx: &Lowerer) -> bool {
    let mut closures = Vec::new();
    let mut bases = HashSet::new();
    let mut uses = Vec::new();
    walk(body, &mut |node| match node {
        Node::Expr(expr) => match &expr.kind {
            ExprKind::Function(_) => closures.push(expr.span),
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

/// Whether `body` may leave early, with `return` or `?`, outside the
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
