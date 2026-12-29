//! Labeled and optional arguments, partial application and `_` (§5, T52).
//!
//! A function takes its parameters in one order, whatever order they are
//! declared or given in: the positional ones first, then the labeled ones
//! sorted by label, since function types that differ only in the order of
//! their labels are the same type. An optional parameter, with a default or
//! `=?`, is passed as an `option`: `Some` of the argument when the call
//! gives it and `None` when it does not. A default is computed in the
//! function, on each call that leaves it out, after the parameters before
//! it are bound.
//!
//! `f(a, ...)` and `f(_, b)` make a closure that holds the function and the
//! arguments given, computed where the call is written, and takes the
//! missing ones. Optional parameters left open by `...` stay optional; `_`
//! leaves them out.

use std::cmp::Ordering;

use hex_syntax::ast::{Arg, ArgKind, Expr, ExprKind, Function, ParamDefault, ParamKind, Path};
use hex_syntax::Span;
use hex_types::types::Param;
use hex_types::Type;

use super::{slots, Builder, Lowerer};
use crate::ir::{CmpOp, Const, Conv, FuncId, Function as IrFunction, Stmt, Ty, Value, VarId};

const U64: Ty = Ty::Int {
    bits: 64,
    signed: false,
};

const I32: Ty = Ty::Int {
    bits: 32,
    signed: true,
};

/// The order a function takes `params` in, as indices into it.
pub(super) fn canonical(params: &[Param]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..params.len()).collect();
    order.sort_by(|&a, &b| match (&params[a].label, &params[b].label) {
        (None, None) => a.cmp(&b),
        (None, Some(_)) => Ordering::Less,
        (Some(_), None) => Ordering::Greater,
        (Some(x), Some(y)) => x.cmp(y),
    });
    order
}

/// What a call calls.
#[derive(Clone, Copy)]
enum Callee {
    /// An instance of a function with a body.
    Function(FuncId),
    /// A function value.
    Value(VarId),
}

impl Lowerer<'_> {
    /// How the parameter `param` is passed: an optional one as an `option`.
    pub(super) fn param_ty(&mut self, param: &Param, at: Span) -> Ty {
        if param.optional {
            Ty::Obj
        } else {
            self.ty(&param.ty, at)
        }
    }

    /// How the parameters `params` are passed, in the order they are.
    pub(super) fn param_tys(&mut self, params: &[Param], at: Span) -> Vec<Ty> {
        canonical(params)
            .into_iter()
            .map(|i| self.param_ty(&params[i], at))
            .collect()
    }
}

impl Builder<'_, '_> {
    /// The parameters of `function`, of the types `types`, in the order the
    /// function takes them. A pattern in a parameter takes it apart at the
    /// start of the body, and then the defaults are computed.
    ///
    /// The parameters labeled `omitted` are not taken (they are not in
    /// `types` either): their names stand for their defaults, which are
    /// literals, computed where the name is used, as a local generic
    /// binding is, so that no closure holds them (T233, D160).
    pub(super) fn params(
        &mut self,
        function: &Function,
        types: &[Param],
        omitted: &[String],
    ) -> Vec<VarId> {
        let mut vars = Vec::new();
        let mut patterns = Vec::new();
        let mut defaults = Vec::new();
        let mut positional = types.iter().filter(|p| p.label.is_none());
        for param in &function.params {
            if let ParamKind::Labeled {
                label,
                default: Some(ParamDefault::Value(value)),
                ..
            } = &param.kind
            {
                if omitted.contains(&label.text) {
                    if let Some(&id) = self.cx.res.bindings.get(&label.span) {
                        let lazy = super::closures::Lazy {
                            value: std::rc::Rc::new(value.clone()),
                            itself: None,
                            part_of: None,
                        };
                        self.lazy.insert(id, lazy);
                    }
                    continue;
                }
            }
            let ty = match &param.kind {
                ParamKind::Positional { .. } => positional.next(),
                ParamKind::Labeled { label, .. } => {
                    types.iter().find(|p| p.label.as_ref() == Some(&label.text))
                }
            };
            let Some(ty) = ty else {
                continue;
            };
            let storage = self.cx.param_ty(ty, param.span);
            let var = self.var(storage);
            vars.push((ty, var));
            match &param.kind {
                ParamKind::Positional { pattern, .. } => patterns.push((pattern, var, &ty.ty)),
                ParamKind::Labeled {
                    label,
                    default: Some(ParamDefault::Value(value)),
                    ..
                } => defaults.push((label, var, &ty.ty, value)),
                // `=?` arrives as the `option` it is inside.
                ParamKind::Labeled { label, .. } => self.bind_name(label, var),
            }
        }
        for (pattern, var, ty) in patterns {
            self.bind_pattern(pattern, var, ty);
        }
        for (label, option, ty, value) in defaults {
            let given = self.or_default(option, ty, value);
            self.bind_name(label, given);
        }
        let types: Vec<Param> = vars.iter().map(|(p, _)| (*p).clone()).collect();
        canonical(&types).into_iter().map(|i| vars[i].1).collect()
    }

    /// The value in `option`, of type `ty`, or `default` when it is `None`.
    fn or_default(&mut self, option: VarId, ty: &Type, default: &Expr) -> VarId {
        let stored = self.cx.ty(ty, default.span);
        let result = self.var(stored);
        let option_ty = Type::Con(hex_types::TyCon::Option, vec![ty.clone()]);
        let tag = self.tag_of(option, &option_ty, default.span);
        let none = self.let_(I32, Value::Const(Const::Int(0)));
        let missing = self.let_(Ty::Bool, Value::Compare(CmpOp::Eq, tag, none));
        let (then, _) = self.nested(|s| {
            let value = s.expr(default);
            s.push(Stmt::Assign(result, value));
        });
        let (else_, _) = self.nested(|s| {
            let value = s.payload_of(option, &option_ty, stored, default.span);
            s.push(Stmt::Assign(result, value));
        });
        self.push(Stmt::If {
            cond: missing,
            then,
            else_,
        });
        result
    }

    /// `callee(args)`, or `piped->callee(args)`, when an argument is
    /// labeled, `_` or `...`, or the function has labeled parameters;
    /// `None` for the other calls.
    pub(super) fn call_with_labels(
        &mut self,
        expr: &Expr,
        callee: &Expr,
        piped: Option<&Expr>,
        args: &[Arg],
    ) -> Option<VarId> {
        let Type::Fun(params, ret) = self.cx.unfold(&self.type_at(callee.span)) else {
            return None;
        };
        let positional_only = args
            .iter()
            .all(|a| matches!(a.kind, ArgKind::Positional(_)));
        if positional_only && params.iter().all(|p| p.label.is_none()) {
            return None;
        }
        let partial = args.iter().any(|a| matches!(a.kind, ArgKind::Partial));
        let hole = args.iter().any(|a| matches!(a.kind, ArgKind::Placeholder));
        let given: Vec<&str> = args
            .iter()
            .filter_map(|a| match &a.kind {
                ArgKind::Labeled { label, .. } => Some(label.text.as_str()),
                _ => None,
            })
            .collect();
        // A call that gives every parameter its argument, or its default.
        let whole = !partial && !hole;
        let (target, omitted) = self.callee_omitting(callee, &given, whole);
        let params: Vec<Param> = params
            .into_iter()
            .filter(|p| p.label.as_ref().is_none_or(|l| !omitted.contains(l)))
            .collect();

        // The arguments, computed in the order they are written; `None` for
        // a `_` that the piped value does not fill.
        let mut piped = piped.map(|p| self.expr(p));
        let mut positional: Vec<Option<VarId>> = Vec::new();
        if !hole {
            positional.extend(piped.take().map(Some));
        }
        let mut labeled: Vec<(&str, VarId)> = Vec::new();
        for arg in args {
            match &arg.kind {
                ArgKind::Positional(value) => positional.push(Some(self.expr(value))),
                ArgKind::Placeholder => positional.push(piped.take()),
                ArgKind::Labeled { label, value } => {
                    let value = match value {
                        Some(value) => self.expr(value),
                        // `~name` passes the variable `name`.
                        None => self.expr(&Expr {
                            kind: ExprKind::Var(Path {
                                segments: vec![label.clone()],
                                span: label.span,
                            }),
                            span: label.span,
                        }),
                    };
                    labeled.push((&label.text, value));
                }
                ArgKind::Partial => {}
            }
        }

        // Each parameter's argument, in declaration order; `None` for the
        // ones the new function takes.
        let mut positional = positional.into_iter();
        let mut full = Vec::new();
        for param in &params {
            let given = match &param.label {
                None => positional.next().flatten(),
                Some(label) => labeled
                    .iter()
                    .find(|(l, _)| *l == label.as_str())
                    .map(|(_, v)| *v),
            };
            // An optional parameter is passed as an `option` of its type.
            let option = Type::Con(hex_types::TyCon::Option, vec![param.ty.clone()]);
            full.push(match given {
                Some(value) if param.optional => Some(self.some_of(&option, value, expr.span)),
                Some(value) => Some(value),
                None if param.optional && !partial => Some(self.none_of(&option, expr.span)),
                None => None,
            });
        }
        let ret_ty = self.cx.ty(&ret, expr.span);
        if full.iter().all(Option::is_some) {
            let args: Vec<Option<VarId>> =
                canonical(&params).into_iter().map(|i| full[i]).collect();
            if let Some(func) = self.page_test_at(callee, &params, &ret, expr.span) {
                let mut args: Vec<VarId> = args.into_iter().map(|a| a.expect("given")).collect();
                args.push(self.call_place(expr.span));
                return Some(self.let_(ret_ty, Value::Call(func, args)));
            }
            return Some(self.call_target(target, args, ret_ty));
        }
        Some(self.partial(expr, target, &params, &full, ret_ty))
    }

    /// A function of `PageTest` called with labels (T421, D333 (i)), such
    /// as `attach`: `PageTest.xAt`, which takes the arguments in the order
    /// of `canonical` and the place of the call after them, as a bodiless
    /// `PageTest.x` gets it (`intrinsic`). A type of a bodiless function
    /// cannot have labels, so these have a body, which a use as a value
    /// calls.
    fn page_test_at(
        &mut self,
        callee: &Expr,
        params: &[Param],
        ret: &Type,
        span: Span,
    ) -> Option<FuncId> {
        let ExprKind::Var(path) = &callee.kind else {
            return None;
        };
        let id = *self.cx.res.uses.get(&path.last().span)?;
        if !self.cx.in_stdlib_module(id, "PageTest") {
            return None;
        }
        let name = format!("{}At", self.cx.res.def(id).name);
        let mut taken: Vec<Param> = canonical(params)
            .into_iter()
            .map(|i| {
                let ty = params[i].ty.clone();
                if params[i].optional {
                    Param::positional(Type::Con(hex_types::TyCon::Option, vec![ty]))
                } else {
                    Param::positional(ty)
                }
            })
            .collect();
        taken.push(Param::positional(Type::con(hex_types::TyCon::String)));
        let with_place = Type::Fun(taken, Box::new(ret.clone()));
        self.cx
            .stdlib_instance("PageTest", &name, &with_place, span)
    }

    /// What `callee` calls: a function with a body, called directly, or a
    /// function value; and, for a call that gives `given` labeled
    /// arguments, the labels of the parameters it leaves to their defaults
    /// that the instance takes as constants (T233, D160): those whose
    /// default is a `bool` literal, as `~compress=false` of `Http.serve`,
    /// which makes the code that only `true` reaches dead where the call is
    /// compiled, and the linker leaves out what only that code uses.
    fn callee_omitting(
        &mut self,
        callee: &Expr,
        given: &[&str],
        whole: bool,
    ) -> (Callee, Vec<String>) {
        if let ExprKind::Var(path) = &callee.kind {
            if let Some(&id) = self.cx.res.uses.get(&path.last().span) {
                let id = self.through_trait(id, callee.span);
                let local = self.locals.contains_key(&id) || self.lazy.contains_key(&id);
                if !local && self.cx.bodies.contains_key(&id) {
                    let scheme = self.cx.checked.def_types[&id].clone();
                    let used = self.type_at(callee.span);
                    let mut subst = std::collections::HashMap::new();
                    self.cx.bind_at(&scheme.ty, &used, &mut subst, callee.span);
                    let (function, _) = self.cx.bodies[&id];
                    let mut omitted: Vec<String> = Vec::new();
                    for param in &function.params {
                        if let ParamKind::Labeled {
                            label,
                            default: Some(ParamDefault::Value(value)),
                            ..
                        } = &param.kind
                        {
                            if whole
                                && matches!(value.kind, ExprKind::Bool(_))
                                && !given.contains(&label.text.as_str())
                            {
                                omitted.push(label.text.clone());
                            }
                        }
                    }
                    omitted.sort();
                    let func = self
                        .cx
                        .instance_omitting(id, subst, omitted.clone(), callee.span);
                    return (Callee::Function(func), omitted);
                }
            }
        }
        (Callee::Value(self.expr(callee)), Vec::new())
    }

    fn call_target(&mut self, target: Callee, args: Vec<Option<VarId>>, ret: Ty) -> VarId {
        let args = args.into_iter().map(|a| a.expect("given")).collect();
        match target {
            Callee::Function(func) => self.let_(ret, Value::Call(func, args)),
            Callee::Value(closure) => self.let_(ret, Value::CallClosure(closure, args)),
        }
    }

    /// The closure for the call at `expr` of `target`, whose parameters
    /// `params` have the arguments `full`: it holds the function and the
    /// ones given, and takes the others.
    fn partial(
        &mut self,
        expr: &Expr,
        target: Callee,
        params: &[Param],
        full: &[Option<VarId>],
        ret: Ty,
    ) -> VarId {
        let Type::Fun(open, _) = self.cx.unfold(&self.type_at(expr.span)) else {
            return self.unit();
        };
        let mut captured: Vec<VarId> = Vec::new();
        if let Callee::Value(closure) = target {
            captured.push(closure);
        }
        captured.extend(full.iter().flatten());
        let mut stored = vec![U64];
        stored.extend(captured.iter().map(|v| self.vars[v.0 as usize]));
        let slots = slots(&stored);

        let (line, col) = self.cx.line_col(expr.span);
        let name = format!("{}.partial@{line}:{col}", self.name);
        let code = self.cx.add(IrFunction {
            name: name.clone(),
            export: None,
            conv: Conv::Hex,
            params: Vec::new(),
            ret,
            vars: Vec::new(),
            body: Vec::new(),
            entry_cleanup: Vec::new(),
            parts: Vec::new(),
            borrowed: Vec::new(),
        });
        let mut inner = Builder::new(self.cx, name, self.subst.clone());
        inner.file = self.file;
        let env = inner.var(Ty::Obj);
        inner.shape(env, &stored);
        let mut fields = captured
            .iter()
            .enumerate()
            .map(|(i, _)| inner.field(env, slots[i + 1], stored[i + 1]))
            .collect::<Vec<_>>()
            .into_iter();
        let target = match target {
            Callee::Function(func) => Callee::Function(func),
            Callee::Value(_) => Callee::Value(fields.next().expect("the function")),
        };
        // The new function's parameters, in declaration order: the open
        // parameters of the call, in the same order.
        let taken: Vec<VarId> = open
            .iter()
            .map(|p| {
                let ty = inner.cx.param_ty(p, expr.span);
                inner.var(ty)
            })
            .collect();
        let mut taken_in_order = taken.iter();
        let args: Vec<Option<VarId>> = full
            .iter()
            .map(|given| match given {
                Some(_) => fields.next(),
                None => taken_in_order.next().copied(),
            })
            .collect();
        let args = canonical(params).into_iter().map(|i| args[i]).collect();
        let result = inner.call_target(target, args, ret);
        inner.leave(Stmt::Return(result));
        let mut all = vec![env];
        all.extend(canonical(&open).into_iter().map(|i| taken[i]));
        let (vars, body) = inner.into_parts();
        let function = &mut self.cx.program.functions[code.0 as usize];
        function.params = all;
        function.vars = vars;
        function.body = body;

        let address = self.let_(U64, Value::FuncAddr(code));
        let mut parts = vec![address];
        parts.extend(captured);
        self.construct_fields(0, parts)
    }
}
