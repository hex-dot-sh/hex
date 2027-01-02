//! Closures and `let mut` (§4, §5, D10).
//!
//! For every function bound to a name, each parameter is either
//! only used on the spot, or may keep what it receives: it is stored,
//! returned, captured by a closure that may run later, or passed to a
//! parameter that keeps it. A function of the stdlib is marked by hand
//! where its body does not tell: it is native, or `@runsHere`. Recursion is
//! handled by starting from "nothing is kept" and walking the module again
//! until nothing changes.
//!
//! A closure may change a `let mut` variable declared outside it only when
//! it is written directly as an argument to a parameter that is used on the
//! spot (D10, option A). Any other closure captures the variable's value,
//! so changing it is an error that says what keeps the closure.
//!
//! Calls into stdlib modules not typed yet (T33) are taken as used on the
//! spot, so they cause no errors.

use std::collections::HashSet;

use hex_syntax::fast::FastMap;

use hex_syntax::ast::*;
use hex_syntax::{Diagnostic, Span};

use crate::resolve::{ClosureMark, DefId, DefKind, Resolution, STDLIB_MODULES};

/// The closure parameters of stdlib modules whose signatures come after
/// M1, by positional index (the piped value is index 0). The others are
/// marked in their signatures (see [`crate::stdlib`]); every parameter not
/// marked runs its closure on the spot, as `Array.forEach`, `Array.sort` and
/// `Shared.modify` do (§5). `Task` marks its parameters with `@onTask`.
const LATER_MODULES: &[(&str, &[(usize, ClosureMark)])] = &[
    ("Http.get", &[(2, ClosureMark::Stores)]),
    ("Http.post", &[(2, ClosureMark::Stores)]),
    ("Http.put", &[(2, ClosureMark::Stores)]),
    ("Http.patch", &[(2, ClosureMark::Stores)]),
    ("Http.delete", &[(2, ClosureMark::Stores)]),
    ("Http.query", &[(2, ClosureMark::Stores)]),
    ("Http.use", &[(1, ClosureMark::Stores)]),
];

/// The result of [`analyze`].
#[derive(Debug, Default)]
pub struct Closures {
    /// For each function bound to a name, whether each parameter, in
    /// declaration order, may keep a closure passed to it; `hex doc` shows
    /// this.
    pub keeps: FastMap<DefId, Vec<bool>>,
    pub diagnostics: Vec<Diagnostic>,
}

pub fn analyze(module: &SourceModule, res: &Resolution) -> Closures {
    let mut walker = Walker {
        res,
        params: FastMap::default(),
        param_of: FastMap::default(),
        closure_aliases: HashSet::new(),
        depth: FastMap::default(),
        closures: Vec::new(),
        registering: true,
        changed: false,
        reported: HashSet::new(),
        held: Vec::new(),
        diagnostics: Vec::new(),
    };
    // The first walk finds every named function, so calls to one defined
    // later (`let rec`) are known; the others run until nothing changes.
    walker.program(module);
    walker.registering = false;
    loop {
        walker.changed = false;
        walker.reported.clear();
        walker.diagnostics.clear();
        walker.program(module);
        if !walker.changed {
            break;
        }
    }
    let keeps = walker
        .params
        .iter()
        .map(|(id, params)| {
            let kept = params.iter().map(|p| p.kept.is_some()).collect();
            (*id, kept)
        })
        .collect();
    Closures {
        keeps,
        diagnostics: walker.diagnostics,
    }
}

/// A parameter of a named function.
#[derive(Clone, Debug)]
struct Param {
    /// `Some` for a labeled parameter.
    label: Option<String>,
    /// The names its whole value has ([`whole_names`]): one for `g`, two
    /// for `(g as h)`, none for a pattern that takes it apart.
    ids: Vec<DefId>,
    /// Where it is first kept, if anywhere.
    kept: Option<Kept>,
    /// Whether a call can give it a closure, as its annotation tells: not
    /// one typed `array<'a>` or `string`.
    closure: bool,
}

/// Where a parameter is kept, and whether it goes to another task there.
#[derive(Clone, Copy, Debug)]
struct Kept {
    /// The parameter, by the name that is kept.
    id: DefId,
    span: Span,
    task: bool,
}

/// When a closure passed somewhere runs.
#[derive(Clone, Debug)]
enum Runs {
    /// Before the call returns, on the same task.
    Here,
    /// Maybe later, or on another task.
    Later(Reason),
    /// Not known until modules (T31) and labeled arguments (T32) are typed.
    Unknown,
}

#[derive(Clone, Debug)]
enum Reason {
    /// A stdlib function marked [`ClosureMark::Stores`], at its name.
    Stores(String, Span),
    /// A stdlib function marked [`ClosureMark::OnTask`].
    Task(String, Span),
    /// A stdlib function whose parameter is typed as a type variable: it
    /// takes the closure as a value, and may keep it.
    Value(String, Span),
    /// A function of this module whose parameter keeps it.
    Keeps {
        callee: String,
        span: Span,
        param: (String, Span),
        /// The parameter goes to another task (reference §12).
        task: bool,
    },
    /// A function that is a parameter or another value, not a named
    /// function.
    Opaque(String, Span),
    /// Partial application, at the `...` or `_`.
    Partial(Span),
    /// Bound with `let`, at the name.
    Bound(String, Span),
    /// Returned, or stored in a record, array, tuple or constructor.
    Kept,
    /// Called where it is written: `(() => ...)()`. It runs on the spot,
    /// but D10 allows only closures passed as an argument.
    Called,
}

impl Reason {
    /// Whether the closure runs on another task, so a `let mut` variable
    /// it uses would cross tasks.
    fn on_task(&self) -> bool {
        match self {
            Reason::Task(..) => true,
            Reason::Keeps { task, .. } => *task,
            _ => false,
        }
    }
}

#[derive(Debug)]
struct Closure {
    span: Span,
    runs: Runs,
}

/// How an expression's value is used.
#[derive(Clone, Debug)]
enum Usage {
    /// It is the function being called.
    Called,
    /// It is passed to a parameter, or kept in some other way.
    Passed(Runs),
}

const KEPT: Usage = Usage::Passed(Runs::Later(Reason::Kept));

/// Only read, never kept: an operand, condition, index or interpolated
/// value, or a statement whose value is thrown away.
const READ: Usage = Usage::Passed(Runs::Here);

/// The parameter an argument goes to.
#[derive(Clone, Copy)]
enum Target<'a> {
    Positional(usize),
    Labeled(&'a str),
}

/// What a call calls, to tell when it runs its closure arguments.
enum Callee {
    Named {
        id: DefId,
        name: String,
        span: Span,
    },
    Stdlib {
        id: Option<DefId>,
        name: String,
        span: Span,
        marks: Vec<(usize, ClosureMark)>,
        labels: Vec<(String, ClosureMark)>,
        /// The parameters typed as a type variable alone, by index and by
        /// label (see [`Resolution::value_params`]).
        values: (Vec<usize>, Vec<String>),
    },
    Opaque {
        name: String,
        span: Span,
    },
    Constructor,
    Here,
    Unknown,
}

struct Walker<'a> {
    res: &'a Resolution,
    /// The positional parameters of each function bound to a name.
    params: FastMap<DefId, Vec<Param>>,
    /// The function and index of each of those parameters.
    param_of: FastMap<DefId, (DefId, usize)>,
    /// The declared types that name a type a closure can have, as
    /// `Http.middleware`.
    closure_aliases: HashSet<DefId>,
    /// How many closures enclose each binding.
    depth: FastMap<DefId, usize>,
    /// The closures around the current expression, outermost first.
    closures: Vec<Closure>,
    /// Set during the first walk, which only finds named functions.
    registering: bool,
    changed: bool,
    /// Each closure and variable already reported.
    reported: HashSet<(Span, DefId)>,
    /// The variables a stdlib function is changing in place while the
    /// current expression runs, with the function's name and where it is
    /// called: `xs` inside the comparator of `xs->Array.sort(...)`.
    held: Vec<(DefId, String, Span)>,
    diagnostics: Vec<Diagnostic>,
}

impl Walker<'_> {
    /// The files of the modules `module` uses, then `module`.
    fn program(&mut self, module: &SourceModule) {
        for loaded in &self.res.files {
            self.items(&loaded.module.items);
        }
        self.items(&module.items);
    }

    fn items(&mut self, items: &[Item]) {
        for item in items {
            for arg in item.attribute_args() {
                self.expr(arg, KEPT);
            }
            match &item.kind {
                ItemKind::Let(binding) => self.let_binding(binding),
                ItemKind::LetRec(bindings) => self.let_rec(bindings),
                ItemKind::Module { items, .. } | ItemKind::Impl { items, .. } => self.items(items),
                ItemKind::Derive(derive) => self.items(&derive.items),
                // No other module can give a closure for an `opaque` type.
                ItemKind::Type(item) if !item.opaque => {
                    for def in &item.defs {
                        let TypeBody::Alias(target) = &def.body else {
                            continue;
                        };
                        if self.may_be_closure(target) {
                            if let Some(&id) = self.res.bindings.get(&def.name.span) {
                                self.closure_aliases.insert(id);
                            }
                        }
                    }
                }
                ItemKind::LetDecl { .. }
                | ItemKind::Type(_)
                | ItemKind::Trait { .. }
                | ItemKind::Open(_)
                | ItemKind::Include(_) => {}
            }
        }
    }

    fn let_binding(&mut self, binding: &Let) {
        match (&binding.pattern.kind, &binding.value.kind) {
            (PatternKind::Var(name), ExprKind::Function(function)) if !binding.mutable => {
                let id = self.res.bindings.get(&name.span).copied();
                let runs = Runs::Later(Reason::Bound(name.text.clone(), name.span));
                self.function(function, binding.value.span, runs, id);
            }
            (PatternKind::Var(name), _) => {
                let runs = Runs::Later(Reason::Bound(name.text.clone(), name.span));
                self.expr(&binding.value, Usage::Passed(runs));
            }
            _ => self.expr(&binding.value, KEPT),
        }
        self.bind(&binding.pattern);
        if let Some(block) = &binding.else_block {
            self.expr(block, KEPT);
        }
    }

    fn let_rec(&mut self, bindings: &[RecBinding]) {
        for binding in bindings {
            self.bind_name(&binding.name);
        }
        for binding in bindings {
            let name = &binding.name;
            let runs = Runs::Later(Reason::Bound(name.text.clone(), name.span));
            match &binding.value.kind {
                ExprKind::Function(function) => {
                    let id = self.res.bindings.get(&name.span).copied();
                    self.function(function, binding.value.span, runs, id);
                }
                _ => self.expr(&binding.value, Usage::Passed(runs)),
            }
        }
    }

    /// A function literal; `named` is the definition it is bound to.
    fn function(&mut self, function: &Function, span: Span, runs: Runs, named: Option<DefId>) {
        self.closures.push(Closure { span, runs });
        let mut params = Vec::new();
        for param in &function.params {
            let (ParamKind::Positional { annotation, .. } | ParamKind::Labeled { annotation, .. }) =
                &param.kind;
            let closure = annotation.as_ref().is_none_or(|ty| self.may_be_closure(ty));
            let (label, names) = match &param.kind {
                ParamKind::Positional { pattern, .. } => {
                    self.bind(pattern);
                    let mut names = Vec::new();
                    whole_names(pattern, &mut names);
                    (None, names)
                }
                ParamKind::Labeled { label, default, .. } => {
                    if let Some(ParamDefault::Value(value)) = default {
                        self.expr(value, KEPT);
                    }
                    self.bind_name(label);
                    (Some(label.text.clone()), vec![label])
                }
            };
            let ids = names
                .into_iter()
                .filter_map(|name| self.res.bindings.get(&name.span).copied())
                .collect();
            params.push(Param {
                label,
                ids,
                kept: None,
                closure,
            });
        }
        if let Some(named) = named {
            if !self.params.contains_key(&named) {
                for (index, param) in params.iter().enumerate() {
                    for id in &param.ids {
                        self.param_of.insert(*id, (named, index));
                    }
                }
                self.params.insert(named, params);
            }
        }
        // The body's value is returned, so a parameter there is kept.
        self.expr(&function.body, KEPT);
        self.closures.pop();
    }

    fn expr(&mut self, expr: &Expr, usage: Usage) {
        match &expr.kind {
            ExprKind::Int { .. }
            | ExprKind::Float { .. }
            | ExprKind::String(_)
            | ExprKind::Char(_)
            | ExprKind::Bool(_)
            | ExprKind::Unit
            | ExprKind::Constructor(_)
            | ExprKind::Break
            | ExprKind::Continue => {}
            ExprKind::Var(path) => {
                if let Some(id) = self.local(path) {
                    let kept = match &usage {
                        Usage::Called | Usage::Passed(Runs::Here | Runs::Unknown) => None,
                        Usage::Passed(Runs::Later(reason)) => Some(reason.on_task()),
                    };
                    self.used(id, expr.span, kept);
                }
            }
            ExprKind::Function(function) => {
                let runs = match usage {
                    Usage::Called => Runs::Later(Reason::Called),
                    Usage::Passed(runs) => runs,
                };
                self.function(function, expr.span, runs, None);
            }
            ExprKind::Template(parts) => {
                for part in parts {
                    if let TemplatePart::Expr(e) = part {
                        self.expr(e, READ);
                    }
                }
            }
            ExprKind::Block(stmts) => self.block(stmts),
            ExprKind::Record { spread, fields } => {
                if let Some(spread) = spread {
                    self.expr(spread, KEPT);
                }
                for field in fields {
                    match &field.value {
                        Some(value) => self.expr(value, KEPT),
                        None => {
                            if let Some(&id) = self.res.uses.get(&field.name.span) {
                                self.used(id, field.name.span, Some(false));
                            }
                        }
                    }
                }
            }
            ExprKind::Tuple(elements) | ExprKind::Array(elements) => {
                for element in elements {
                    self.expr(element, KEPT);
                }
            }
            ExprKind::Call { callee, args } => self.call(callee, None, args),
            ExprKind::Pipe { value, func, args } => {
                self.call(func, Some(value), args.as_deref().unwrap_or_default())
            }
            ExprKind::Field { value, .. } => self.expr(value, READ),
            ExprKind::Index { value, index } => {
                self.expr(value, READ);
                self.expr(index, READ);
            }
            ExprKind::Try(value) | ExprKind::Unary { operand: value, .. } => self.expr(value, READ),
            // The value of `a ?? b` is a part of `a`, or `b` (D409).
            ExprKind::Binary {
                op: BinaryOp::Coalesce,
                lhs,
                rhs,
                ..
            } => {
                self.expr(lhs, KEPT);
                self.expr(rhs, KEPT);
            }
            ExprKind::Binary { lhs, rhs, .. } => {
                self.expr(lhs, READ);
                self.expr(rhs, READ);
            }
            ExprKind::Assign { target, value } => {
                self.assign(target);
                self.expr(value, KEPT);
            }
            ExprKind::If {
                cond,
                then_block,
                else_branch,
            } => {
                self.expr(cond, READ);
                self.expr(then_block, KEPT);
                if let Some(else_branch) = else_branch {
                    self.expr(else_branch, KEPT);
                }
            }
            ExprKind::Switch { value, arms } | ExprKind::TryCatch { value, arms } => {
                self.expr(value, KEPT);
                for arm in arms {
                    self.bind(&arm.pattern);
                    if let Some(guard) = &arm.guard {
                        self.expr(guard, READ);
                    }
                    self.expr(&arm.body, KEPT);
                }
            }
            ExprKind::For {
                pattern,
                iter,
                body,
            } => {
                match iter {
                    ForIter::Range { start, end, .. } => {
                        self.expr(start, READ);
                        self.expr(end, READ);
                    }
                    ForIter::Each(values) => self.expr(values, KEPT),
                }
                self.bind(pattern);
                self.expr(body, READ);
            }
            ExprKind::While { cond, body } => {
                self.expr(cond, READ);
                self.expr(body, READ);
            }
            ExprKind::Return(value) => {
                if let Some(value) = value {
                    self.expr(value, KEPT);
                }
            }
        }
    }

    fn block(&mut self, stmts: &[Stmt]) {
        for (index, stmt) in stmts.iter().enumerate() {
            match &stmt.kind {
                StmtKind::Let(binding) => self.let_binding(binding),
                StmtKind::LetRec(bindings) => self.let_rec(bindings),
                StmtKind::Open(_) => {}
                // The last statement is the block's value.
                StmtKind::Expr(expr) if index + 1 == stmts.len() => self.expr(expr, KEPT),
                StmtKind::Expr(expr) => self.expr(expr, READ),
            }
        }
    }

    /// `callee(args)`, or `piped->callee(args)` with `piped` first.
    fn call(&mut self, callee: &Expr, piped: Option<&Expr>, args: &[Arg]) {
        let partial = args.iter().find_map(|arg| match arg.kind {
            ArgKind::Placeholder | ArgKind::Partial => Some(arg.span),
            _ => None,
        });
        let kind = self.callee(callee);
        if !matches!(callee.kind, ExprKind::Constructor(_)) {
            // `f(1, ...)` does not call `f`: the new function keeps it, to
            // call it later.
            let usage = match partial {
                Some(span) => Usage::Passed(Runs::Later(Reason::Partial(span))),
                None => Usage::Called,
            };
            self.expr(callee, usage);
        }
        let positional: Vec<&Expr> = piped
            .into_iter()
            .chain(args.iter().filter_map(|arg| match &arg.kind {
                ArgKind::Positional(value) => Some(value),
                _ => None,
            }))
            .collect();
        // The arguments a stdlib function changes in place (D9), which a
        // closure may change only as it may assign them.
        let inout = match &callee.kind {
            ExprKind::Var(path) => self
                .res
                .uses
                .get(&path.last().span)
                .and_then(|id| self.res.inout.get(id))
                .cloned()
                .unwrap_or_default(),
            _ => Vec::new(),
        };
        // While the function works on those variables, a closure it runs
        // cannot change them too: the comparator of `xs->Array.sort(...)`
        // would pull the array from under the sort.
        let outer = self.held.len();
        if let Callee::Stdlib { name, span, .. } = &kind {
            let held: Vec<DefId> = (positional.iter().enumerate())
                .filter(|(index, _)| inout.contains(index))
                .filter_map(|(_, place)| self.root_variable(place))
                .collect();
            for id in held {
                self.held.push((id, name.clone(), *span));
            }
        }
        let working = self.held.split_off(outer);
        for (index, value) in positional.into_iter().enumerate() {
            if inout.contains(&index) {
                self.assign(value);
                continue;
            }
            self.held.extend(working.iter().cloned());
            let runs = match partial {
                Some(span) => Runs::Later(Reason::Partial(span)),
                None => self.runs(&kind, Target::Positional(index)),
            };
            self.expr(value, Usage::Passed(runs));
            self.held.truncate(outer);
        }
        self.held.extend(working);
        for arg in args {
            let ArgKind::Labeled { label, value } = &arg.kind else {
                continue;
            };
            let runs = match partial {
                Some(span) => Runs::Later(Reason::Partial(span)),
                None => self.runs(&kind, Target::Labeled(&label.text)),
            };
            match value {
                Some(value) => self.expr(value, Usage::Passed(runs)),
                // `~name` passes the variable `name`.
                None => {
                    if let Some(&id) = self.res.uses.get(&label.span) {
                        let kept = match &runs {
                            Runs::Later(reason) => Some(reason.on_task()),
                            Runs::Here | Runs::Unknown => None,
                        };
                        self.used(id, label.span, kept);
                    }
                }
            }
        }
        self.held.truncate(outer);
    }

    /// The variable at the root of a place: `st` of `st.items[0]`.
    fn root_variable(&self, place: &Expr) -> Option<DefId> {
        let mut root = place;
        while let ExprKind::Field { value, .. } | ExprKind::Index { value, .. } = &root.kind {
            root = value;
        }
        match &root.kind {
            ExprKind::Var(path) => self.local(path),
            _ => None,
        }
    }

    fn callee(&self, callee: &Expr) -> Callee {
        let path = match &callee.kind {
            ExprKind::Var(path) => path,
            ExprKind::Constructor(_) => return Callee::Constructor,
            _ => {
                return Callee::Opaque {
                    name: "this function".to_string(),
                    span: callee.span,
                }
            }
        };
        let name: Vec<&str> = path.segments.iter().map(|n| n.text.as_str()).collect();
        let span = path.span;
        if let Some(&id) = self.res.uses.get(&path.last().span) {
            let name = name.join(".");
            let def = self.res.def(id);
            // A parameter or a local value of a stdlib function is not known
            // more than one of any other, except where it is an iterator:
            // `Iter.t` is `opaque`, and each one made in its file runs what
            // it gets on the spot (D157), which `hex_codegen::spot` checks.
            let local = matches!(
                def.kind,
                DefKind::Value {
                    top_level: false,
                    ..
                }
            ) && !self.params.contains_key(&id);
            let module = self.res.file_modules.get(def.file as usize);
            let iterators = module.is_some_and(|module| module == "Iter");
            return if self.res.stdlib_files.contains(&def.file) && (iterators || !local) {
                let marks = self.res.closure_marks.get(&id).cloned().unwrap_or_default();
                let labels = self.res.label_marks.get(&id).cloned().unwrap_or_default();
                let values = self.res.value_params.get(&id).cloned().unwrap_or_default();
                Callee::Stdlib {
                    id: Some(id),
                    name,
                    span,
                    marks,
                    labels,
                    values,
                }
            } else if self.params.contains_key(&id) {
                Callee::Named { id, name, span }
            } else if self.res.def(id).span.is_none() {
                // The prelude: `panic`.
                Callee::Here
            } else if matches!(self.res.def(id).kind, DefKind::Value { .. }) {
                Callee::Opaque {
                    name: format!("`{name}`"),
                    span,
                }
            } else {
                Callee::Unknown
            };
        }
        match name.as_slice() {
            [module, _] if STDLIB_MODULES.contains(module) => {
                let name = name.join(".");
                let marks = LATER_MODULES
                    .iter()
                    .find(|(n, _)| *n == name)
                    .map_or(Vec::new(), |(_, marks)| marks.to_vec());
                Callee::Stdlib {
                    id: None,
                    name,
                    span,
                    marks,
                    labels: Vec::new(),
                    values: Default::default(),
                }
            }
            _ => Callee::Unknown,
        }
    }

    /// Whether a closure can be given to a parameter typed `ty`: a function,
    /// an `option` of one, a type variable, or an alias of these.
    fn may_be_closure(&self, ty: &TypeExpr) -> bool {
        match &ty.kind {
            TypeExprKind::Function { .. } | TypeExprKind::Var(_) => true,
            TypeExprKind::Tuple(_) => false,
            TypeExprKind::Named { path, args } => {
                let name = path.last();
                match self.res.uses.get(&name.span) {
                    Some(id) if self.res.def(*id).span.is_some() => {
                        self.closure_aliases.contains(id)
                    }
                    _ => name.text == "option" && args.iter().any(|a| self.may_be_closure(a)),
                }
            }
        }
    }

    /// The parameter of the function `id` that the argument `target` goes to.
    fn param(&self, id: DefId, target: Target) -> Option<&Param> {
        let params = self.params.get(&id)?;
        match target {
            Target::Positional(index) => params.iter().filter(|p| p.label.is_none()).nth(index),
            Target::Labeled(label) => params.iter().find(|p| p.label.as_deref() == Some(label)),
        }
    }

    /// When `callee` runs a closure passed as the argument `target`.
    fn runs(&self, callee: &Callee, target: Target) -> Runs {
        match callee {
            Callee::Named { id, name, span } => {
                let param = self.param(*id, target);
                let Some(param) = param else {
                    return Runs::Here;
                };
                let Some(kept) = param.kept else {
                    return Runs::Here;
                };
                Runs::Later(Reason::Keeps {
                    callee: name.clone(),
                    span: *span,
                    param: (self.res.def(kept.id).name.clone(), kept.span),
                    task: kept.task,
                })
            }
            Callee::Stdlib {
                id,
                name,
                span,
                marks,
                labels,
                values,
            } => {
                let mark = match target {
                    Target::Positional(index) => {
                        marks.iter().find(|(i, _)| *i == index).map(|(_, m)| *m)
                    }
                    Target::Labeled(label) => {
                        labels.iter().find(|(l, _)| l == label).map(|(_, m)| *m)
                    }
                };
                // A parameter typed as a type variable takes the closure
                // as a value: `Array.push` keeps it, and `Channel.send`
                // may hand it to another task.
                let value = match target {
                    Target::Positional(index) => values.0.contains(&index),
                    Target::Labeled(label) => values.1.iter().any(|l| l == label),
                };
                match mark {
                    Some(ClosureMark::Stores) => Runs::Later(Reason::Stores(name.clone(), *span)),
                    Some(ClosureMark::OnTask) => Runs::Later(Reason::Task(name.clone(), *span)),
                    Some(ClosureMark::Here) => Runs::Here,
                    None if value => Runs::Later(Reason::Value(name.clone(), *span)),
                    // Not marked: what its body does with it, if it has one.
                    None => match (id.and_then(|id| self.param(id, target)))
                        .filter(|param| param.closure)
                        .and_then(|param| param.kept)
                    {
                        Some(kept) if kept.task => Runs::Later(Reason::Task(name.clone(), *span)),
                        Some(_) => Runs::Later(Reason::Stores(name.clone(), *span)),
                        None => Runs::Here,
                    },
                }
            }
            Callee::Opaque { name, span } => Runs::Later(Reason::Opaque(name.clone(), *span)),
            Callee::Constructor => Runs::Later(Reason::Kept),
            Callee::Here => Runs::Here,
            Callee::Unknown => Runs::Unknown,
        }
    }

    /// The definition of a name, possibly in a module.
    fn local(&self, path: &Path) -> Option<DefId> {
        self.res.uses.get(&path.last().span).copied()
    }

    /// A use of `id` at `span`. `kept` is `Some` when the value goes
    /// somewhere that keeps it, and `Some(true)` when that is another task.
    fn used(&mut self, id: DefId, span: Span, kept: Option<bool>) {
        if self.registering {
            return;
        }
        let Some(&(function, index)) = self.param_of.get(&id) else {
            return;
        };
        // A closure that may run later captures the parameter too.
        let crossed = self.crossed(id).map(|_| self.crosses_tasks(id));
        let task = match (kept, crossed) {
            (None, None) => return,
            (kept, crossed) => kept.unwrap_or(false) || crossed.unwrap_or(false),
        };
        let param = &mut self.params.get_mut(&function).expect("registered")[index];
        // Another task is the stronger reason: its error suggests `Shared`.
        let upgrade = match param.kept {
            None => true,
            Some(kept) => task && !kept.task,
        };
        if upgrade {
            param.kept = Some(Kept { id, span, task });
            self.changed = true;
        }
    }

    /// Whether a closure between the binding of `id` and here runs on
    /// another task.
    fn crosses_tasks(&self, id: DefId) -> bool {
        let Some(&depth) = self.depth.get(&id) else {
            return false;
        };
        self.closures
            .get(depth..)
            .unwrap_or_default()
            .iter()
            .any(|c| matches!(&c.runs, Runs::Later(reason) if reason.on_task()))
    }

    /// The outermost closure between the binding of `id` and here that may
    /// run later.
    fn crossed(&self, id: DefId) -> Option<&Closure> {
        let depth = *self.depth.get(&id)?;
        self.closures
            .get(depth..)?
            .iter()
            .find(|c| matches!(c.runs, Runs::Later(_)))
    }

    /// Checks that the variable changed by `target` may be changed here.
    fn assign(&mut self, target: &Expr) {
        let mut root = target;
        loop {
            match &root.kind {
                ExprKind::Field { value, .. } => root = value,
                ExprKind::Index { value, index } => {
                    self.expr(index, READ);
                    root = value;
                }
                _ => break,
            }
        }
        let ExprKind::Var(path) = &root.kind else {
            return self.expr(root, KEPT);
        };
        let Some(id) = self.local(path) else {
            return;
        };
        if self.registering
            || !matches!(self.res.def(id).kind, DefKind::Value { mutable: true, .. })
        {
            return;
        }
        if let Some((_, callee, at)) = self.held.iter().find(|(held, ..)| *held == id) {
            let name = &self.res.def(id).name;
            let diagnostic = Diagnostic::error(
                format!("`{name}` cannot be changed while `{callee}` is changing it"),
                root.span,
            )
            .with_label("changed here")
            .with_secondary(
                *at,
                format!("`{callee}` works on `{name}` until it returns"),
            )
            .with_help(format!(
                "change `{name}` before or after the call; a closure that `{callee}` runs \
                 may read `{name}`, and change other variables"
            ));
            if self.reported.insert((root.span, id)) {
                self.diagnostics.push(diagnostic);
            }
            return;
        }
        let Some(closure) = self.crossed(id) else {
            return;
        };
        let Runs::Later(reason) = &closure.runs else {
            unreachable!("crossed only finds closures that run later");
        };
        let key = (closure.span, id);
        let diagnostic = changed_in_closure(self.res, id, root.span, closure.span, reason);
        if self.reported.insert(key) {
            self.diagnostics.push(diagnostic);
        }
    }

    fn bind(&mut self, pattern: &Pattern) {
        match &pattern.kind {
            PatternKind::Wildcard
            | PatternKind::Literal(_)
            | PatternKind::Range { .. }
            | PatternKind::Unit => {}
            PatternKind::Var(name) => self.bind_name(name),
            PatternKind::Constructor { args, .. } => {
                for arg in args.iter().flatten() {
                    self.bind(arg);
                }
            }
            PatternKind::Tuple(elements) | PatternKind::Or(elements) => {
                for element in elements {
                    self.bind(element);
                }
            }
            PatternKind::Record(fields) => {
                for field in fields {
                    match &field.pattern {
                        Some(pattern) => self.bind(pattern),
                        None => self.bind_name(&field.name),
                    }
                }
            }
            PatternKind::Array { elements, rest } => {
                for element in elements.iter().chain(rest.as_deref()) {
                    self.bind(element);
                }
            }
            PatternKind::As { pattern, name } => {
                self.bind(pattern);
                self.bind_name(name);
            }
        }
    }

    fn bind_name(&mut self, name: &Name) {
        if let Some(&id) = self.res.bindings.get(&name.span) {
            self.depth.insert(id, self.closures.len());
        }
    }
}

/// The names that `pattern` gives the whole value it matches: `g` and `h` in
/// `g as h`. A name inside, as in `(g, h)`, has a part of the value, and what
/// holds a closure keeps it already.
fn whole_names<'p>(pattern: &'p Pattern, names: &mut Vec<&'p Name>) {
    match &pattern.kind {
        PatternKind::Var(name) => names.push(name),
        PatternKind::As { pattern, name } => {
            whole_names(pattern, names);
            names.push(name);
        }
        PatternKind::Or(alternatives) => {
            for alternative in alternatives {
                whole_names(alternative, names);
            }
        }
        PatternKind::Wildcard
        | PatternKind::Literal(_)
        | PatternKind::Range { .. }
        | PatternKind::Unit
        | PatternKind::Constructor { .. }
        | PatternKind::Tuple(_)
        | PatternKind::Record(_)
        | PatternKind::Array { .. } => {}
    }
}

/// The error for changing the `let mut` variable `id` at `span` inside the
/// closure at `closure`, which may run later for `reason`.
fn changed_in_closure(
    res: &Resolution,
    id: DefId,
    span: Span,
    closure: Span,
    reason: &Reason,
) -> Diagnostic {
    let name = &res.def(id).name;
    let on_the_spot = format!(
        "only a closure passed straight to a function that runs it on the spot, \
         such as `Array.forEach`, may change `{name}`"
    );
    let (message, secondary, help) = match reason {
        // A stage of a lazy iterator (T156): its closure runs when the
        // iterator does.
        Reason::Stores(callee, at) if callee.starts_with("Iter.") => (
            format!("`{callee}` keeps this closure and runs it later, when the iterator runs"),
            Some((*at, "the closure is passed here".to_string())),
            format!(
                "change `{name}` in the closure of `Iter.forEach`, which runs on the spot, or \
                 compute it with `Iter.reduce`"
            ),
        ),
        Reason::Stores(callee, at) => (
            format!("`{callee}` stores this closure and may call it after this function returns"),
            Some((*at, "the closure is passed here".to_string())),
            "keep data that many requests change in `Shared`".to_string(),
        ),
        Reason::Value(callee, at) => (
            format!("`{callee}` takes this closure as a value, which may be called later"),
            Some((*at, "the closure is passed here".to_string())),
            format!(
                "{on_the_spot}; a closure that is kept, or sent to another task, cannot. \
                 Have the closure return the new value, or keep data that many tasks \
                 change in `Shared`"
            ),
        ),
        Reason::Task(callee, at)
        | Reason::Keeps {
            callee,
            span: at,
            task: true,
            ..
        } => (
            format!("`{callee}` runs this closure on another task"),
            Some((*at, "the closure is passed here".to_string())),
            format!(
                "a `let mut` variable cannot cross tasks; return the result instead of \
                 changing `{name}`, or keep data that many tasks change in `Shared`"
            ),
        ),
        Reason::Keeps {
            callee, span: at, ..
        } => (
            format!("`{callee}` may keep this closure and call it after this function returns"),
            Some((*at, "the closure is passed here".to_string())),
            format!(
                "change `{name}` outside the closure, or have the closure return the new value"
            ),
        ),
        Reason::Opaque(callee, at) => (
            format!("cannot tell whether {callee} runs this closure on the spot"),
            Some((*at, "its body is not known here".to_string())),
            format!(
                "{on_the_spot}; Hex knows this only for a function declared as \
                 `let name = (...) => ...`"
            ),
        ),
        Reason::Partial(at) => (
            "partial application keeps this closure in the new function".to_string(),
            Some((*at, "the new function is made here".to_string())),
            format!("pass every argument, or change `{name}` outside the closure"),
        ),
        Reason::Bound(binding, at) => (
            format!("a closure stored in `{binding}` cannot change `{name}`"),
            Some((*at, "the closure is stored here".to_string())),
            format!("{on_the_spot}; have `{binding}` return the new value instead"),
        ),
        Reason::Kept => (
            format!("a closure kept as a value cannot change `{name}`"),
            Some((closure, "this closure is kept".to_string())),
            on_the_spot,
        ),
        Reason::Called => (
            format!("a closure called where it is written cannot change `{name}`"),
            Some((closure, "this closure".to_string())),
            format!("change `{name}` without a closure"),
        ),
    };
    let label = match reason {
        Reason::Bound(..) | Reason::Kept | Reason::Called => "changed here".to_string(),
        _ => format!("so it cannot change `{name}` here"),
    };
    let mut diagnostic = Diagnostic::error(message, span).with_label(label);
    if let Some((at, label)) = secondary {
        diagnostic = diagnostic.with_secondary(at, label);
    }
    if let Reason::Keeps {
        callee,
        param: (param, kept),
        task,
        ..
    } = reason
    {
        let label = if *task {
            format!("`{callee}` passes `{param}` to another task here")
        } else {
            format!("`{callee}` keeps `{param}` here")
        };
        diagnostic = diagnostic.with_secondary(*kept, label);
    }
    if let Some(def) = res.def(id).span {
        diagnostic = diagnostic.with_secondary(def, "declared outside the closure");
    }
    diagnostic.with_help(help)
}
