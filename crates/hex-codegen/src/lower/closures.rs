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
//! The functions of `let rec f = ... and g = ...` all capture what any of
//! them uses, so each can make the closures of the others from its own:
//! none holds another, which would be a cycle that nothing releases.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use hex_syntax::ast::*;
use hex_syntax::{Diagnostic, Span};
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
    /// The functions of its `let rec`, itself too, when they are several.
    pub group: Rc<[(DefId, Rc<Expr>)]>,
    /// The pattern that binds the name, when it takes the value apart, and
    /// the types of what the name does not decide.
    pub part_of: Option<Rc<PartOf>>,
}

/// How a generic name takes its value from a larger one.
pub(super) struct PartOf {
    pub pattern: Pattern,
    pub others: Vec<(TyVar, Type)>,
}

impl Lazy {
    /// `value`, which is not part of a `let rec`.
    pub(super) fn new(value: Rc<Expr>, part_of: Option<Rc<PartOf>>) -> Self {
        Self {
            value,
            itself: None,
            group: Rc::new([]),
            part_of,
        }
    }
}

/// A function that a closure is made for: the name it calls itself by, if
/// it is a local `let rec` function, and where it is written.
#[derive(Clone, Copy)]
pub(super) struct Member<'e> {
    pub itself: Option<DefId>,
    pub span: Span,
    pub function: &'e hex_syntax::ast::Function,
}

/// The functions of a local `let rec`, or `None` for what the checker has
/// refused already.
pub(super) fn members(group: &[(DefId, Rc<Expr>)]) -> Option<Vec<Member<'_>>> {
    group
        .iter()
        .map(|(id, value)| match &value.kind {
            ExprKind::Function(function) => Some(Member {
                itself: Some(*id),
                span: value.span,
                function,
            }),
            _ => None,
        })
        .collect()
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
            for e in function.runs() {
                walk(e, f);
            }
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
        // Top-level values run code too: `let n = { let mut n = 0 ... }`.
        let functions = self.bodies.values().flat_map(|(f, _)| f.runs());
        let values = (self.values.iter()).flat_map(|(binding, _)| {
            std::iter::once(&binding.value).chain(binding.else_block.as_deref())
        });
        let attributes = (self.checked.derive_attrs.values().flatten())
            .flat_map(|record| (record.args.iter()).chain(record.labeled.iter().map(|(_, e)| e)));
        for expr in functions.chain(values).chain(attributes) {
            walk(expr, &mut |node| {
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
                    for id in self.changed(f) {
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

    /// The variables `function` changes: assigned to, or passed as an
    /// inout argument (D9), as a whole or in part.
    fn changed(&self, function: &hex_syntax::ast::Function) -> HashSet<DefId> {
        let mut changed = HashSet::new();
        let mut visit = |node: Node| {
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
        };
        function.runs().for_each(|e| walk(e, &mut visit));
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
            boxes: Vec::new(),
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
        let member = Member {
            itself,
            span,
            function,
        };
        self.closures(&[member], subst)[0]
    }

    /// New closures for the functions of `group`, which know each other by
    /// name: one function, or those of a local `let rec` with `and`.
    pub(super) fn closures(
        &mut self,
        group: &[Member],
        subst: HashMap<hex_types::TyVar, Type>,
    ) -> Vec<VarId> {
        // After a `panic` nothing makes them, and what they would capture
        // has no code either: it is not stored as its type says.
        if self.dead {
            return group.iter().map(|_| self.var(Ty::Obj)).collect();
        }
        // The values to capture, in the order they are first used: what any
        // of the functions uses, for each of them.
        let mut ids = Vec::new();
        let mut seen: HashSet<DefId> = group.iter().filter_map(|m| m.itself).collect();
        let mut changed = HashSet::new();
        for member in group {
            for expr in member.function.runs() {
                self.captures(expr, None, &mut ids, &mut seen);
            }
            changed.extend(self.cx.changed(member.function));
        }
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
        let codes: Vec<FuncId> = group.iter().map(|m| self.declare_closure(m)).collect();
        for (i, member) in group.iter().enumerate() {
            self.closure_code(i, group, &codes, &captured, subst.clone(), member);
        }
        codes
            .into_iter()
            .map(|code| self.closure_holding(code, &values))
            .collect()
    }

    /// The closure whose code is `code`, with what it captured.
    fn closure_holding(&mut self, code: FuncId, captured: &[VarId]) -> VarId {
        let address = self.let_(U64, Value::FuncAddr(code));
        let mut parts = vec![address];
        parts.extend(captured);
        self.construct_fields(0, parts)
    }

    /// The code of the closure `member`, without a body yet.
    fn declare_closure(&mut self, member: &Member) -> FuncId {
        let (line, col) = self.cx.line_col(member.span);
        self.cx.add(IrFunction {
            name: format!("{}.closure@{line}:{col}", self.name),
            export: None,
            conv: Conv::Hex,
            params: Vec::new(),
            ret: Ty::Unit,
            vars: Vec::new(),
            body: Vec::new(),
            entry_cleanup: Vec::new(),
            parts: Vec::new(),
            borrowed: Vec::new(),
            boxes: Vec::new(),
        })
    }

    /// The body of `codes[at]`, the code of `member`, which is `group[at]`.
    fn closure_code(
        &mut self,
        at: usize,
        group: &[Member],
        codes: &[FuncId],
        captured: &[(DefId, Ty, bool)],
        subst: HashMap<hex_types::TyVar, Type>,
        member: &Member,
    ) {
        let Member {
            itself,
            span,
            function,
        } = *member;
        let code = codes[at];
        let ty = self
            .cx
            .unfold(&substitute(&self.cx.expr_type(span), &subst));
        let Type::Fun(param_types, ret) = ty else {
            return self.cx.unsupported("this closure", "T45", span);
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
        self.cx.program.functions[code.0 as usize].ret = ret;

        let name = self.cx.program.functions[code.0 as usize].name.clone();
        if self.file.is_some() && self.file == self.cx.iter_file {
            self.cx.iterators.inside.insert(code);
            // `('a => bool) => bool`: what an `Iter.t<'a>` is.
            let written = self.cx.unfold(&self.cx.expr_type(span));
            if let Type::Fun(params, ret) = &written {
                let takes_one = matches!(params.as_slice(), [p] if matches!(p.ty, Type::Fun(..)));
                if takes_one && **ret == Type::bool() {
                    self.cx.iterators.made.push(code);
                }
            }
        }
        let mut inner = Builder::new(self.cx, name, subst);
        inner.file = self.file;
        inner.lazy = self.lazy.clone();
        inner.ret = ret_type;
        let env = inner.var(Ty::Obj);
        let mut stored = vec![U64];
        stored.extend(captured.iter().map(|(_, ty, _)| *ty));
        let slots = slots(&stored);
        inner.shape(env, 0, &stored);
        let mut held = Vec::new();
        for (i, (id, ty, shared)) in captured.iter().enumerate() {
            let var = inner.field(env, slots[i + 1], *ty);
            held.push(var);
            inner.locals.insert(*id, var);
            if *shared {
                inner.boxes.insert(*id);
                inner.box_vars.push(var);
            }
        }
        if let Some(id) = itself {
            inner.locals.insert(id, env);
        }
        if group.len() > 1 {
            let used: Vec<DefId> = function.runs().flat_map(|e| inner.used(e)).collect();
            for (other, code) in group.iter().zip(codes) {
                match other.itself {
                    Some(id) if other.itself != itself && used.contains(&id) => {
                        let closure = inner.closure_holding(*code, &held);
                        inner.locals.insert(id, closure);
                    }
                    _ => {}
                }
            }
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
        let (vars, body, boxes) = inner.into_parts_and_boxes();
        let target = &mut self.cx.program.functions[code.0 as usize];
        target.params = params;
        target.boxes = boxes;
        target.vars = vars;
        target.body = body;
    }

    /// The variables and functions `body` names, in the order it does.
    fn used(&self, body: &Expr) -> Vec<DefId> {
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
        found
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
        for id in self.used(body) {
            if Some(id) == itself || !seen.insert(id) {
                continue;
            }
            if self.locals.contains_key(&id) {
                ids.push(id);
            } else if let Some(lazy) = self.lazy.get(&id) {
                let lazy = lazy.clone();
                self.captures_of(&lazy, ids, seen);
            }
        }
    }

    /// [`Self::captures`] for a generic function, and those of its `let
    /// rec`.
    fn captures_of(&self, lazy: &Lazy, ids: &mut Vec<DefId>, seen: &mut HashSet<DefId>) {
        if lazy.group.is_empty() {
            return self.captures(&lazy.value, lazy.itself, ids, seen);
        }
        seen.extend(lazy.group.iter().map(|(id, _)| *id));
        for (_, value) in lazy.group.iter() {
            self.captures(value, None, ids, seen);
        }
    }

    /// The value in the box `var` of the variable `id`.
    pub(super) fn read_box(&mut self, var: VarId, id: DefId) -> VarId {
        let stored = self.box_type(id);
        match slots(&[stored])[0] {
            Some(_) => self.let_(stored, Value::Unbox(var)),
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
            // The tag says whose box it is, for [`crate::spot`].
            let tag = crate::spot::BOX + self.cx.box_names.len() as u32;
            self.cx.box_names.push(id);
            let boxed = self.construct_fields(tag, vec![var]);
            self.boxes.insert(id);
            self.box_vars.push(boxed);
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

    /// Whether the generic value `id` can be made at the type `used`, where
    /// `expr` uses it, which then ends with `making.pop()`. Not inside the
    /// value itself, as in `let zero = Zero.zero`, nor at types that grow.
    fn begins(&mut self, id: DefId, used: &Type, expr: &Expr) -> bool {
        let made = (id, format!("{used:?}"));
        if self.cx.making.contains(&made) {
            let name = &self.cx.res.def(id).name;
            let error =
                Diagnostic::error(format!("`{name}` is read before it is computed"), expr.span)
                    .with_label("this is the value that is being computed")
                    .with_help(format!(
                        "write what `{name}` is, or make it a function, which may call itself"
                    ));
            // Once, at however many types it is used.
            if !self.cx.diagnostics.contains(&error) {
                self.cx.diagnostics.push(error);
            }
            return false;
        }
        if self
            .cx
            .endless(std::slice::from_ref(used), expr.span)
            .is_some()
        {
            return false;
        }
        self.cx.making.push(made);
        true
    }

    /// The value of the generic binding `id`, made here with the types of its
    /// use at `expr`, in the file `user`.
    fn lazy_value(&mut self, expr: &Expr, id: DefId, lazy: &Lazy, user: Option<u32>) -> VarId {
        let mut subst = self.subst.clone();
        let used = self.type_at(expr.span);
        if let Some(scheme) = self.cx.local_type(id) {
            // Inside another one of itself, as in the `zero` of
            // `page<page<int>>`, its variables are other types here.
            scheme.vars.iter().for_each(|v| drop(subst.remove(v)));
            let at = (expr.span, user);
            self.cx.bind_scheme(scheme, &used, &mut subst, at);
        }
        let mut uses = Vec::new();
        self.captures_of(lazy, &mut uses, &mut HashSet::new());
        if let Some(id) = uses.iter().find(|id| self.mutable(**id)) {
            let name = self.cx.res.def(*id).name.clone();
            self.cx.unsupported(
                &format!("a generic local function that uses `let mut` variable `{name}`"),
                "a later milestone",
                expr.span,
            );
            return self.unit();
        }
        if !matches!(lazy.value.kind, ExprKind::Function(_)) && !self.begins(id, &used, expr) {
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
            self.cx.making.pop();
            return value.unwrap_or_else(|| self.unit());
        }
        if let Some(at) = lazy.group.iter().position(|(other, _)| *other == id) {
            let body = lazy.value.span;
            if !self.cx.group_vars(id, body, &mut subst, expr.span) {
                return self.unit();
            }
            return match members(&lazy.group) {
                Some(group) => self.closures(&group, subst)[at],
                None => self.unit(),
            };
        }
        if let ExprKind::Function(function) = &lazy.value.kind {
            return self.closure(lazy.value.span, function, lazy.itself, subst);
        }
        let outer = std::mem::replace(&mut self.subst, subst);
        let value = self.expr(&lazy.value);
        self.subst = outer;
        self.cx.making.pop();
        value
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
            // Its code is that of its own file, which may see through other
            // `opaque` aliases than this one ([`Builder::seen`]).
            let written = Some(self.cx.res.def(id).file);
            let user = std::mem::replace(&mut self.file, written);
            let value = self.lazy_value(expr, id, &lazy, user);
            self.file = user;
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
        let constructs = self.cx.tags.contains_key(&id);
        if constructs || self.cx.bodies.contains_key(&id) {
            let used = self.type_at(expr.span);
            let func = if constructs {
                // `From.from` of `@deriving(From)`: the constructor.
                (self.cx).operation_function(id, HashMap::new(), &used, expr.span)
            } else {
                let subst = self.types_of(id, &used, expr.span);
                self.cx.instance(id, subst, expr.span)
            };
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
            // An operation that no `impl` has for the type here.
            _ if self.lacks_impl(id, expr.span) => {}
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
