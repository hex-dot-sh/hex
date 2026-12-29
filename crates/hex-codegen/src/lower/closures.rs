//! Closures and functions as values (§5, T45).
//!
//! A closure is an object whose first field is the address of its code and
//! whose other fields are the values it captured. The code is a function
//! that takes the closure, then the arguments, and reads the captured
//! values from it; calling a function value calls that code (`call
//! closure`). A named function or a constructor used as a value gets a
//! closure with nothing captured, whose code calls it.
//!
//! A closure captures the values of the variables it uses, when it is
//! created. The exception is a `let mut` variable that a closure changes,
//! which D10 allows when the closure runs on the spot: such a variable
//! lives in a box, an object with one field, which the function and the
//! closures that change it share. Reading or changing the variable goes
//! through the box; a closure that only reads it captures its value.
//!
//! A local binding with a generic type (`let pair = x => (x, x)`, `let cmp
//! = compare`) is lowered where it is used, once per use, with that use's
//! types; a local `let rec` function calls itself through its own closure.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use hex_syntax::ast::*;
use hex_syntax::Span;
use hex_types::types::substitute;
use hex_types::{DefId, DefKind, TyVar, Type};

use super::{slots, Builder, Lowerer};
use crate::ir::{Alloc, Conv, FuncId, Function as IrFunction, Stmt, Ty, Value, VarId};

const U64: Ty = Ty::Int {
    bits: 64,
    signed: false,
};

/// A local binding with a generic type, lowered where it is used. Only
/// values with no effects are generic (D21.8): functions, constructors,
/// literals, so computing one again at each use changes nothing.
#[derive(Clone)]
pub(super) struct Lazy {
    pub value: Rc<Expr>,
    /// Its own name, for a `let rec` function.
    pub itself: Option<DefId>,
    /// The pattern that binds the name, when it takes the value apart, and
    /// the types of what the name does not decide.
    pub part_of: Option<Rc<PartOf>>,
}

/// How a generic name takes its value from a larger one.
pub(super) struct PartOf {
    pub pattern: Pattern,
    pub others: Vec<(TyVar, Type)>,
}

/// What [`walk`] visits.
pub(super) enum Node<'e> {
    Expr(&'e Expr),
    /// A name that is also a use of the variable: `{name}` in a record,
    /// `~name` as an argument.
    Pun(&'e Name),
}

/// Calls `f` with `expr`, every expression inside it, and every punned
/// name, outer ones first.
pub(super) fn walk<'e>(expr: &'e Expr, f: &mut dyn FnMut(Node<'e>)) {
    f(Node::Expr(expr));
    match &expr.kind {
        ExprKind::Int { .. }
        | ExprKind::Float { .. }
        | ExprKind::String(_)
        | ExprKind::Char(_)
        | ExprKind::Bool(_)
        | ExprKind::Unit
        | ExprKind::Var(_)
        | ExprKind::Constructor(_)
        | ExprKind::Break
        | ExprKind::Continue
        | ExprKind::Return(None) => {}
        ExprKind::Template(parts) => {
            for part in parts {
                if let TemplatePart::Expr(e) = part {
                    walk(e, f);
                }
            }
        }
        ExprKind::Block(stmts) => {
            for stmt in stmts {
                match &stmt.kind {
                    StmtKind::Let(binding) => {
                        walk(&binding.value, f);
                        if let Some(e) = &binding.else_block {
                            walk(e, f);
                        }
                    }
                    StmtKind::LetRec(bindings) => {
                        for binding in bindings {
                            walk(&binding.value, f);
                        }
                    }
                    StmtKind::Open(_) => {}
                    StmtKind::Expr(e) => walk(e, f),
                }
            }
        }
        ExprKind::Record { spread, fields } => {
            if let Some(e) = spread {
                walk(e, f);
            }
            for field in fields {
                match &field.value {
                    Some(e) => walk(e, f),
                    None => f(Node::Pun(&field.name)),
                }
            }
        }
        ExprKind::Function(function) => {
            for param in &function.params {
                if let ParamKind::Labeled {
                    default: Some(ParamDefault::Value(e)),
                    ..
                } = &param.kind
                {
                    walk(e, f);
                }
            }
            walk(&function.body, f);
        }
        ExprKind::Tuple(elements) | ExprKind::Array(elements) => {
            for e in elements {
                walk(e, f);
            }
        }
        ExprKind::Call { callee, args } => {
            walk(callee, f);
            walk_args(args, f);
        }
        ExprKind::Field { value, .. } | ExprKind::Try(value) | ExprKind::Return(Some(value)) => {
            walk(value, f)
        }
        ExprKind::Unary { operand, .. } => walk(operand, f),
        ExprKind::Index { value, index } => {
            walk(value, f);
            walk(index, f);
        }
        ExprKind::Pipe { value, func, args } => {
            walk(value, f);
            walk(func, f);
            if let Some(args) = args {
                walk_args(args, f);
            }
        }
        ExprKind::Binary { lhs, rhs, .. } => {
            walk(lhs, f);
            walk(rhs, f);
        }
        ExprKind::Assign { target, value } => {
            walk(target, f);
            walk(value, f);
        }
        ExprKind::If {
            cond,
            then_block,
            else_branch,
        } => {
            walk(cond, f);
            walk(then_block, f);
            if let Some(e) = else_branch {
                walk(e, f);
            }
        }
        ExprKind::Switch { value, arms } | ExprKind::TryCatch { value, arms } => {
            walk(value, f);
            for arm in arms {
                if let Some(guard) = &arm.guard {
                    walk(guard, f);
                }
                walk(&arm.body, f);
            }
        }
        ExprKind::For { iter, body, .. } => {
            match iter {
                ForIter::Range { start, end, .. } => {
                    walk(start, f);
                    walk(end, f);
                }
                ForIter::Each(items) => walk(items, f),
            }
            walk(body, f);
        }
        ExprKind::While { cond, body } => {
            walk(cond, f);
            walk(body, f);
        }
    }
}

fn walk_args<'e>(args: &'e [Arg], f: &mut dyn FnMut(Node<'e>)) {
    for arg in args {
        match &arg.kind {
            ArgKind::Positional(e) | ArgKind::Labeled { value: Some(e), .. } => walk(e, f),
            ArgKind::Labeled { label, value: None } => f(Node::Pun(label)),
            ArgKind::Placeholder | ArgKind::Partial => {}
        }
    }
}

/// Whether `inner` lies within `outer`.
fn within(inner: Span, outer: Span) -> bool {
    outer.start <= inner.start && inner.end <= outer.end
}

impl Lowerer<'_> {
    /// The variables that some closure changes but does not declare: the
    /// ones that live in a box.
    pub(super) fn find_boxed(&mut self) {
        let mut boxed = HashSet::new();
        // The functions given to intrinsics are inlined, so what they
        // change needs no box (F1).
        let unrolled = self.unrolled();
        for (function, _) in self.bodies.values() {
            walk(&function.body, &mut |node| {
                if let Node::Expr(
                    closure @ Expr {
                        kind: ExprKind::Function(f),
                        ..
                    },
                ) = node
                {
                    if unrolled.contains(&closure.span) {
                        return;
                    }
                    for id in self.changed(&f.body) {
                        let outside = self
                            .res
                            .def(id)
                            .span
                            .is_some_and(|s| !within(s, closure.span));
                        if outside {
                            boxed.insert(id);
                        }
                    }
                }
            });
        }
        self.boxed = boxed;
    }

    /// The variables `body` changes: assigned to, or passed as an inout
    /// argument (D9), as a whole or in part.
    fn changed(&self, body: &Expr) -> HashSet<DefId> {
        let mut changed = HashSet::new();
        walk(body, &mut |node| {
            let Node::Expr(e) = node else {
                return;
            };
            let (callee, args): (&Expr, Vec<&Expr>) = match &e.kind {
                ExprKind::Assign { target, .. } => {
                    changed.extend(self.root(target));
                    return;
                }
                ExprKind::Call { callee, args } => (callee, positional(args)),
                ExprKind::Pipe { value, func, args } => {
                    let mut all = vec![&**value];
                    all.extend(positional(args.as_deref().unwrap_or_default()));
                    (func, all)
                }
                _ => return,
            };
            let ExprKind::Var(path) = &callee.kind else {
                return;
            };
            let inout = self
                .res
                .uses
                .get(&path.last().span)
                .and_then(|id| self.res.inout.get(id));
            for index in inout.into_iter().flatten() {
                if let Some(arg) = args.get(*index) {
                    changed.extend(self.root(arg));
                }
            }
        });
        changed
    }

    /// The variable at the root of the place `place`: `u` in `u.tags[0]`.
    fn root(&self, mut place: &Expr) -> Option<DefId> {
        while let ExprKind::Field { value, .. } | ExprKind::Index { value, .. } = &place.kind {
            place = value;
        }
        match &place.kind {
            ExprKind::Var(path) => self.res.uses.get(&path.last().span).copied(),
            _ => None,
        }
    }

    /// The code of a closure for the function instance `func`, with
    /// parameters stored as `params`: it calls `func` with them.
    pub(super) fn function_code(&mut self, func: FuncId, params: &[Ty], ret: Ty) -> FuncId {
        let key = format!("function {}", func.0);
        if let Some(code) = self.wrappers.get(&key) {
            return *code;
        }
        let name = format!("{}.value", self.program.functions[func.0 as usize].name);
        self.wrapper(&key, name, params, ret, |args, result| {
            vec![Stmt::Let(result, Value::Call(func, args.to_vec()))]
        })
    }

    /// The code of a closure for the constructor `ctor`, with tag `tag`,
    /// whose payload is stored as `params`. An inline record is the
    /// variant's object already (see [`Lowerer::record`]).
    /// `bare` tells that it is the `Some` of an `option` that is what it
    /// holds (D132).
    fn constructor_code(
        &mut self,
        ctor: DefId,
        tag: u32,
        params: &[Ty],
        ret: Ty,
        bare: bool,
    ) -> FuncId {
        let key = format!("constructor {}({params:?}) {bare}", ctor.0);
        if let Some(code) = self.wrappers.get(&key) {
            return *code;
        }
        let inline = bare || self.checked.types.contains_key(&ctor);
        let stored: Vec<Ty> = params.iter().copied().filter(|t| *t != Ty::Unit).collect();
        let drop = self.drop_for(&stored);
        let name = format!("{}.value", self.res.def(ctor).name);
        self.wrapper(&key, name, params, ret, |args, result| {
            if inline {
                return vec![Stmt::Assign(result, args[0])];
            }
            // A `unit` takes no room: `Ok()`.
            let fields = args
                .iter()
                .zip(params)
                .filter(|(_, ty)| **ty != Ty::Unit)
                .map(|(arg, _)| *arg)
                .collect();
            vec![Stmt::Let(
                result,
                Value::Construct {
                    tag,
                    fields,
                    drop,
                    alloc: Alloc::Heap,
                },
            )]
        })
    }

    /// A closure's code taking the closure and `params`, whose `body` gets
    /// the parameters and the variable to return.
    fn wrapper(
        &mut self,
        key: &str,
        name: String,
        params: &[Ty],
        ret: Ty,
        body: impl FnOnce(&[VarId], VarId) -> Vec<Stmt>,
    ) -> FuncId {
        let mut vars = vec![Ty::Obj];
        vars.extend(params);
        vars.push(ret);
        let args: Vec<VarId> = (1..=params.len() as u32).map(VarId).collect();
        let result = VarId(params.len() as u32 + 1);
        let mut stmts = body(&args, result);
        stmts.push(Stmt::Return(result));
        let mut all = vec![VarId(0)];
        all.extend(&args);
        let code = self.add(IrFunction {
            name,
            export: None,
            conv: Conv::Hex,
            params: all,
            ret,
            vars,
            body: stmts,
            entry_cleanup: Vec::new(),
            parts: Vec::new(),
            borrowed: Vec::new(),
        });
        self.wrappers.insert(key.to_string(), code);
        code
    }
}

/// The positional arguments of a call, in order.
fn positional(args: &[Arg]) -> Vec<&Expr> {
    args.iter()
        .filter_map(|arg| match &arg.kind {
            ArgKind::Positional(e) => Some(e),
            _ => None,
        })
        .collect()
}

impl Builder<'_, '_> {
    /// A new closure for `function`, written at `span`, whose type there
    /// is read with the type arguments `subst`. `itself` is the name a
    /// local `let rec` function calls itself by.
    pub(super) fn closure(
        &mut self,
        span: Span,
        function: &hex_syntax::ast::Function,
        itself: Option<DefId>,
        subst: HashMap<hex_types::TyVar, Type>,
    ) -> VarId {
        let ty = self
            .cx
            .unfold(&substitute(&self.cx.expr_type(span), &subst));
        let Type::Fun(param_types, ret) = ty else {
            self.cx.unsupported("this closure", "T45", span);
            return self.unit();
        };
        let ret_type = *ret;
        // A closure given to `Shared.modify` returns a pair: its result and
        // its parameter's last value (D56).
        let gives_back = self.cx.checked.gives_back.contains(&span);
        let ret = if gives_back {
            Ty::Obj
        } else {
            self.cx.ty(&ret_type, span)
        };

        // The values to capture, in the order they are first used.
        let mut ids = Vec::new();
        self.captures(&function.body, itself, &mut ids, &mut HashSet::new());
        let changed = self.cx.changed(&function.body);
        let mut values = Vec::new();
        let mut captured = Vec::new();
        for id in ids {
            let var = self.locals[&id];
            let shared = self.boxes.contains(&id) && changed.contains(&id);
            let value = if self.boxes.contains(&id) && !shared {
                self.read_box(var, id)
            } else {
                var
            };
            captured.push((id, self.vars[value.0 as usize], shared));
            values.push(value);
        }

        let (line, col) = self.cx.line_col(span);
        let name = format!("{}.closure@{line}:{col}", self.name);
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
        let mut inner = Builder::new(self.cx, name, subst);
        inner.file = self.file;
        inner.lazy = self.lazy.clone();
        inner.ret = ret_type;
        let env = inner.var(Ty::Obj);
        let mut stored = vec![U64];
        stored.extend(captured.iter().map(|(_, ty, _)| *ty));
        let slots = slots(&stored);
        inner.shape(env, &stored);
        for (i, (id, ty, shared)) in captured.into_iter().enumerate() {
            let var = inner.field(env, slots[i + 1], ty);
            inner.locals.insert(id, var);
            if shared {
                inner.boxes.insert(id);
            }
        }
        if let Some(id) = itself {
            inner.locals.insert(id, env);
        }
        let mut params = vec![env];
        params.extend(inner.params(function, &param_types, &[]));
        if gives_back {
            let name = match function.params.first().map(|p| &p.kind) {
                Some(ParamKind::Positional { pattern, .. }) => match &pattern.kind {
                    PatternKind::Var(name) => Some(name.span),
                    _ => None,
                },
                _ => None,
            };
            match name.and_then(|name| inner.cx.res.bindings.get(&name)) {
                Some(&id) => inner.gives_back = Some(id),
                None => inner.cx.unsupported(
                    "this pattern for the value of `Shared.modify`",
                    "M3",
                    span,
                ),
            }
        }
        inner.cover_body(&function.body);
        inner.tail(&function.body);
        let (vars, body) = inner.into_parts();
        let target = &mut self.cx.program.functions[code.0 as usize];
        target.params = params;
        target.vars = vars;
        target.body = body;

        let address = self.let_(U64, Value::FuncAddr(code));
        let mut parts = vec![address];
        parts.extend(values);
        self.construct_fields(0, parts)
    }

    /// Adds to `ids` the variables of this function that `body` uses,
    /// through the local generic functions it uses too.
    fn captures(
        &self,
        body: &Expr,
        itself: Option<DefId>,
        ids: &mut Vec<DefId>,
        seen: &mut HashSet<DefId>,
    ) {
        let mut found = Vec::new();
        walk(body, &mut |node| {
            let span = match node {
                Node::Expr(Expr {
                    kind: ExprKind::Var(path),
                    ..
                }) => path.last().span,
                Node::Pun(name) => name.span,
                Node::Expr(_) => return,
            };
            if let Some(id) = self.cx.res.uses.get(&span) {
                found.push(*id);
            }
        });
        for id in found {
            if Some(id) == itself || !seen.insert(id) {
                continue;
            }
            if self.locals.contains_key(&id) {
                ids.push(id);
            } else if let Some(lazy) = self.lazy.get(&id) {
                let lazy = lazy.clone();
                self.captures(&lazy.value, lazy.itself, ids, seen);
            }
        }
    }

    /// The value in the box `var` of the variable `id`.
    pub(super) fn read_box(&mut self, var: VarId, id: DefId) -> VarId {
        let stored = self.box_type(id);
        match slots(&[stored])[0] {
            Some(slot) => self.let_(stored, Value::BoxField(var, slot)),
            None => self.unit(),
        }
    }

    /// How the variable `id`, which lives in a box, is stored.
    pub(super) fn box_type(&mut self, id: DefId) -> Ty {
        let span = self.cx.res.def(id).span.unwrap_or(Span::empty(0));
        let ty = match self.cx.local_type(id) {
            Some(scheme) => substitute(&scheme.ty, &self.subst),
            None => Type::Error,
        };
        self.cx.ty(&ty, span)
    }

    /// `name` bound to `var`, in a box when a closure changes it.
    pub(super) fn bind_local(&mut self, id: DefId, var: VarId) {
        if self.cx.boxed.contains(&id) {
            let boxed = self.construct_fields(0, vec![var]);
            self.boxes.insert(id);
            self.locals.insert(id, boxed);
        } else {
            self.locals.insert(id, var);
        }
    }

    /// When types are checked again ([`hex_types::recheck`]): the variable
    /// `id` holds one value, so the type of its use at `expr` must be the
    /// one it was made at. A name with a type for each use has no variable.
    fn made_at(&mut self, id: DefId, expr: &Expr) {
        if !self.cx.recheck {
            return;
        }
        if let Some(scheme) = self.cx.local_type(id) {
            let made = substitute(&scheme.ty, &self.subst);
            let used = self.type_at(expr.span);
            self.cx.same_type(&made, &used, expr.span);
        }
    }

    /// The value of the variable or function `id`, used at `expr`.
    pub(super) fn value_of(&mut self, expr: &Expr, id: DefId) -> VarId {
        let id = self.through_trait(id, expr.span);
        if let Some(&var) = self.locals.get(&id) {
            self.made_at(id, expr);
            return if self.boxes.contains(&id) {
                self.read_box(var, id)
            } else if self.mutable(id) {
                self.read_mut(var)
            } else {
                var
            };
        }
        if let Some(lazy) = self.lazy.get(&id).cloned() {
            // A local generic binding: lowered here with this use's types.
            let mut subst = self.subst.clone();
            let used = self.type_at(expr.span);
            if let Some(scheme) = self.cx.local_type(id) {
                self.cx.bind_at(&scheme.ty, &used, &mut subst, expr.span);
            }
            let mut uses = Vec::new();
            self.captures(&lazy.value, lazy.itself, &mut uses, &mut HashSet::new());
            if let Some(id) = uses.iter().find(|id| self.mutable(**id)) {
                let name = self.cx.res.def(*id).name.clone();
                self.cx.unsupported(
                    &format!("a generic local function that uses `let mut` variable `{name}`"),
                    "a later milestone",
                    expr.span,
                );
                return self.unit();
            }
            if let Some(part_of) = &lazy.part_of {
                let PartOf { pattern, others } = &**part_of;
                for (var, ty) in others {
                    subst.entry(*var).or_insert_with(|| ty.clone());
                }
                let outer = std::mem::replace(&mut self.subst, subst);
                let locals = self.locals.clone();
                let made = self.expr(&lazy.value);
                self.bind_value(pattern, &lazy.value, made, false);
                let value = self.locals.get(&id).copied();
                self.locals = locals;
                self.subst = outer;
                return value.unwrap_or_else(|| self.unit());
            }
            if let ExprKind::Function(function) = &lazy.value.kind {
                return self.closure(lazy.value.span, function, lazy.itself, subst);
            }
            let outer = std::mem::replace(&mut self.subst, subst);
            let value = self.expr(&lazy.value);
            self.subst = outer;
            return value;
        }
        if let Some(&global) = self.cx.globals.get(&id) {
            self.made_at(id, expr);
            let stored = self.ty_at(expr.span);
            return self.let_(stored, Value::Global(global));
        }
        if let Some((_, function)) = self.cx.checked.derived_values.get(&id) {
            // A value a derive of the reflection layer adds, as `users` of
            // `@deriving(Query.Table)`: what it computed for the type.
            let function = function.clone();
            let ty = self.type_at(expr.span);
            return self.computed_value(&function, &ty, expr.span);
        }
        if self.cx.bodies.contains_key(&id) {
            let scheme = self.cx.checked.def_types[&id].clone();
            let used = self.type_at(expr.span);
            let mut subst = HashMap::new();
            self.cx.bind_at(&scheme.ty, &used, &mut subst, expr.span);
            let func = self.cx.instance(id, subst, expr.span);
            let Type::Fun(params, ret) = self.cx.unfold(&used) else {
                return self.unit();
            };
            let params = self.cx.param_tys(&params, expr.span);
            let ret = self.cx.ty(&ret, expr.span);
            let code = self.cx.function_code(func, &params, ret);
            let address = self.let_(U64, Value::FuncAddr(code));
            return self.construct_fields(0, vec![address]);
        }
        if let Some(&(ty, writes)) = self.cx.checked.sql_values.get(&id) {
            // `users->Array.map(userToSql)`: the derived function's code.
            let func = self.cx.sql_function(ty, writes, expr.span);
            let params = if writes {
                vec![self.cx.ty(
                    &Type::Con(hex_types::TyCon::Named(ty), Vec::new()),
                    expr.span,
                )]
            } else {
                vec![Ty::Obj, Ty::Obj]
            };
            let code = self.cx.function_code(func, &params, Ty::Obj);
            let address = self.let_(U64, Value::FuncAddr(code));
            return self.construct_fields(0, vec![address]);
        }
        if self.cx.res.stdlib_files.contains(&self.cx.res.def(id).file) {
            return self.intrinsic_value(expr, id);
        }
        let def = self.cx.res.def(id);
        if def.span.is_none() && def.name == "panic" {
            return self.panic_value(expr);
        }
        if let Some(symbol) = self.cx.native_symbol(id) {
            return self.native_value(expr, symbol);
        }
        match self.cx.res.def(id).kind {
            DefKind::Value {
                top_level: true, ..
            } => self
                .cx
                .unsupported("this top-level value", "a later milestone", expr.span),
            // A local that an earlier error left unbound: that error is the
            // one to read.
            _ if !self.cx.diagnostics.is_empty() => {}
            _ => self
                .cx
                .unsupported("this value", "a later milestone", expr.span),
        }
        self.unit()
    }

    /// A constructor with a payload used as a function value: `Some`.
    pub(super) fn constructor_value(&mut self, expr: &Expr, ctor: DefId, tag: u32) -> VarId {
        let Type::Fun(params, ret) = self.cx.unfold(&self.type_at(expr.span)) else {
            return self.unit();
        };
        let params: Vec<Ty> = params
            .iter()
            .map(|p| self.cx.ty(&p.ty, expr.span))
            .collect();
        let bare = self.cx.bare_none(&ret, expr.span).is_some();
        let ret = self.cx.ty(&ret, expr.span);
        let code = self.cx.constructor_code(ctor, tag, &params, ret, bare);
        let address = self.let_(U64, Value::FuncAddr(code));
        self.construct_fields(0, vec![address])
    }

    /// `callee(args)` where the callee is a function value.
    pub(super) fn call_value(&mut self, expr: &Expr, callee: &Expr, args: &[&Expr]) -> VarId {
        let closure = self.expr(callee);
        let args = args.iter().map(|a| self.expr(a)).collect();
        let ret = self.ty_at(expr.span);
        self.let_(ret, Value::CallClosure(closure, args))
    }

    fn mutable(&self, id: DefId) -> bool {
        matches!(
            self.cx.res.def(id).kind,
            DefKind::Value { mutable: true, .. }
        )
    }
}
