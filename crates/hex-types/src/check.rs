//! Type inference (Hindley-Milner) over a resolved module.
//!
//! Every expression is inferred bottom-up and its type unified with what
//! its context expects. A mismatch is reported at the expression, with a
//! second label at whatever set the expectation: an annotation, the other
//! branch of an `if`, a function's parameter.
//!
//! Done so far (T20): literals (D4), names, `let`, blocks, `if` (D21.7),
//! functions, calls, tuples, arrays, indexing, pipes and annotations.
//! Generalization comes in T21, trait constraints on operators in T22,
//! records in T24–T25, patterns and `switch` in T26, loops and `return` in
//! T28, `?` in T29, modules in T31 and labeled arguments in T32. Until
//! then those forms get fresh types and no errors.

use std::collections::HashMap;

use hex_syntax::ast::*;
use hex_syntax::{Diagnostic, FloatSuffix, IntSuffix, Span};

use crate::resolve::{DefId, Resolution};
use crate::types::{Mismatch, Printer, Scheme, Subst, TyCon, Type};

#[derive(Debug, Default)]
pub struct Checked {
    /// The type of each binding.
    pub def_types: HashMap<DefId, Scheme>,
    /// The type of each expression, by its span.
    pub expr_types: HashMap<Span, Type>,
    pub diagnostics: Vec<Diagnostic>,
}

pub fn check(module: &SourceModule, res: &Resolution) -> Checked {
    let mut checker = Checker {
        res,
        subst: Subst::default(),
        out: Checked::default(),
        type_vars: HashMap::new(),
    };
    checker.prelude();
    checker.items(&module.items);
    checker.finish()
}

/// Where an expected type came from, for the second label of an error.
struct Origin {
    span: Span,
    label: String,
}

impl Origin {
    fn new(span: Span, label: impl Into<String>) -> Option<Origin> {
        Some(Origin {
            span,
            label: label.into(),
        })
    }
}

struct Checker<'a> {
    res: &'a Resolution,
    subst: Subst,
    out: Checked,
    /// The variable for each `'a` of the current top-level item. They are
    /// ordinary unification variables until T21 makes them rigid (D5).
    type_vars: HashMap<DefId, Type>,
}

impl Checker<'_> {
    /// Types of the prelude's values and constructors.
    fn prelude(&mut self) {
        let a = self.subst.fresh();
        let e = self.subst.fresh();
        let Type::Var(va) = a else { unreachable!() };
        let Type::Var(ve) = e else { unreachable!() };
        let option = Type::Con(TyCon::Option, vec![a.clone()]);
        let result = Type::Con(TyCon::Result, vec![a.clone(), e.clone()]);
        let fun = |param: &Type, ret: &Type| Type::Fun(vec![param.clone()], Box::new(ret.clone()));
        let prelude = [
            ("Some", vec![va], fun(&a, &option)),
            ("None", vec![va], option.clone()),
            ("Ok", vec![va, ve], fun(&a, &result)),
            ("Error", vec![va, ve], fun(&e, &result)),
            ("panic", vec![va], fun(&Type::con(TyCon::String), &a)),
        ];
        for (name, vars, ty) in prelude {
            let id = self.prelude_def(name);
            self.out.def_types.insert(id, Scheme { vars, ty });
        }
    }

    fn prelude_def(&self, name: &str) -> DefId {
        let index = self
            .res
            .defs
            .iter()
            .position(|def| def.span.is_none() && def.name == name)
            .expect("the resolver defines the prelude");
        DefId(index as u32)
    }

    fn finish(mut self) -> Checked {
        let types: Vec<(Span, Type)> = self.out.expr_types.drain().collect();
        for (span, ty) in types {
            let ty = self.subst.resolve(&ty);
            self.out.expr_types.insert(span, ty);
        }
        let defs: Vec<(DefId, Scheme)> = self.out.def_types.drain().collect();
        for (id, scheme) in defs {
            let ty = self.subst.resolve(&scheme.ty);
            self.out.def_types.insert(id, Scheme { ty, ..scheme });
        }
        self.out
    }

    // Errors.

    fn report(&mut self, diagnostic: Diagnostic) {
        self.out.diagnostics.push(diagnostic);
    }

    /// Prints types for a message, naming variables consistently.
    fn show(&mut self, types: &[&Type]) -> Vec<String> {
        let resolved: Vec<Type> = types.iter().map(|t| self.subst.resolve(t)).collect();
        let res = self.res;
        let type_name = |id: DefId| res.def(id).name.clone();
        let mut printer = Printer::new(&type_name);
        resolved.iter().map(|t| printer.print(t)).collect()
    }

    /// Unifies `found`, the type of the code at `span`, with `expected`, and
    /// reports a mismatch. Returns whether they matched.
    fn expect(
        &mut self,
        found: &Type,
        span: Span,
        expected: &Type,
        origin: Option<Origin>,
    ) -> bool {
        match self.subst.unify(expected, found) {
            Ok(()) => true,
            Err(Mismatch::Types) => {
                let [expected, found] = self.show(&[expected, found]).try_into().expect("two");
                let mut diagnostic = Diagnostic::error("mismatched types", span)
                    .with_label(format!("expected `{expected}`, found `{found}`"));
                if let Some(origin) = origin {
                    diagnostic = diagnostic.with_secondary(origin.span, origin.label);
                }
                self.report(diagnostic);
                false
            }
            Err(Mismatch::Infinite) => {
                let [expected, found] = self.show(&[expected, found]).try_into().expect("two");
                self.report(
                    Diagnostic::error("this needs a type that contains itself", span)
                        .with_label(format!("`{found}` would have to be `{expected}`"))
                        .with_help(
                            "a function cannot take itself as an argument, \
                             and an array cannot contain itself",
                        ),
                );
                false
            }
        }
    }

    // Items and bindings.

    fn items(&mut self, items: &[Item]) {
        for item in items {
            self.type_vars.clear();
            match &item.kind {
                ItemKind::Let(binding) => self.let_binding(binding),
                ItemKind::LetRec(bindings) => self.let_rec(bindings),
                ItemKind::LetDecl { name, annotation } => {
                    let ty = self.type_expr(annotation);
                    self.bind_def(name.span, ty);
                }
                ItemKind::Module { items, .. } => self.items(items),
                ItemKind::Impl { items, .. } => self.items(items),
                // Type declarations are checked in T24; traits are rejected
                // in M1 (T33); modules come in T31.
                ItemKind::Type(_)
                | ItemKind::Trait { .. }
                | ItemKind::Open(_)
                | ItemKind::Include(_) => {}
            }
        }
    }

    fn bind_def(&mut self, span: Span, ty: Type) {
        if let Some(id) = self.res.bindings.get(&span) {
            self.out.def_types.insert(*id, Scheme::mono(ty));
        }
    }

    /// With an annotation, the names get the annotated type even when the
    /// value does not match it, so the error is not repeated at each use.
    fn let_binding(&mut self, binding: &Let) {
        let mut value = self.expr(&binding.value);
        if let Some(annotation) = &binding.annotation {
            let expected = self.type_expr(annotation);
            let origin = Origin::new(annotation.span, "expected because of this annotation");
            self.expect(&value, binding.value.span, &expected, origin);
            value = expected;
        }
        if let Some(else_block) = &binding.else_block {
            self.expr(else_block);
        }
        self.pattern(&binding.pattern, &value);
    }

    /// Every name gets a type before any body is checked, so the bodies can
    /// call each other.
    fn let_rec(&mut self, bindings: &[RecBinding]) {
        let types: Vec<Type> = bindings
            .iter()
            .map(|binding| {
                let ty = match &binding.annotation {
                    Some(annotation) => self.type_expr(annotation),
                    None => self.subst.fresh(),
                };
                self.bind_def(binding.name.span, ty.clone());
                ty
            })
            .collect();
        for (binding, expected) in bindings.iter().zip(types) {
            let value = self.expr(&binding.value);
            let origin = binding
                .annotation
                .as_ref()
                .and_then(|a| Origin::new(a.span, "expected because of this annotation"));
            self.expect(&value, binding.value.span, &expected, origin);
        }
    }

    /// Binds the names in `pattern` to parts of `ty`. Only names, `_`,
    /// `()`, tuples and `as` so far; other patterns come in T26 and bind
    /// their names to fresh types.
    fn pattern(&mut self, pattern: &Pattern, ty: &Type) {
        match &pattern.kind {
            PatternKind::Wildcard => {}
            PatternKind::Var(name) => self.bind_def(name.span, ty.clone()),
            PatternKind::Unit => {
                let origin = None;
                self.expect(&Type::unit(), pattern.span, ty, origin);
            }
            PatternKind::Tuple(elements) => {
                let parts: Vec<Type> = elements.iter().map(|_| self.subst.fresh()).collect();
                let tuple = Type::Tuple(parts.clone());
                if self.expect(&tuple, pattern.span, ty, None) {
                    for (element, part) in elements.iter().zip(&parts) {
                        self.pattern(element, part);
                    }
                } else {
                    for element in elements {
                        self.pattern(element, &Type::Error);
                    }
                }
            }
            PatternKind::As {
                pattern: inner,
                name,
            } => {
                self.pattern(inner, ty);
                self.bind_def(name.span, ty.clone());
            }
            _ => self.bind_names_fresh(pattern),
        }
    }

    fn bind_names_fresh(&mut self, pattern: &Pattern) {
        let mut names = Vec::new();
        names_in(pattern, &mut names);
        for span in names {
            let ty = self.subst.fresh();
            self.bind_def(span, ty);
        }
    }

    // Types.

    fn type_expr(&mut self, ty: &TypeExpr) -> Type {
        match &ty.kind {
            TypeExprKind::Var(name) => match self.res.uses.get(&name.span) {
                Some(id) => {
                    if let Some(var) = self.type_vars.get(id) {
                        return var.clone();
                    }
                    let var = self.subst.fresh();
                    self.type_vars.insert(*id, var.clone());
                    var
                }
                None => Type::Error,
            },
            TypeExprKind::Named { path, args } => {
                let args: Vec<Type> = args.iter().map(|a| self.type_expr(a)).collect();
                let [name] = path.segments.as_slice() else {
                    // A type in a module, such as `Error.t` (T31, T33).
                    return self.subst.fresh();
                };
                let Some(id) = self.res.uses.get(&name.span) else {
                    // `self`, or a name the resolver already reported.
                    return Type::Error;
                };
                let def = self.res.def(*id);
                match TyCon::builtin(&def.name).filter(|_| def.span.is_none()) {
                    Some((con, arity)) => {
                        if args.len() != arity {
                            self.wrong_arity(&def.name.clone(), arity, args.len(), ty.span);
                            return Type::Error;
                        }
                        Type::Con(con, args)
                    }
                    // Arity of declared types is checked in T24.
                    None => Type::Con(TyCon::Named(*id), args),
                }
            }
            TypeExprKind::Tuple(elements) => {
                Type::Tuple(elements.iter().map(|e| self.type_expr(e)).collect())
            }
            TypeExprKind::Function { params, ret } => Type::Fun(
                params.iter().map(|p| self.type_expr(p)).collect(),
                Box::new(self.type_expr(ret)),
            ),
        }
    }

    fn wrong_arity(&mut self, name: &str, arity: usize, found: usize, span: Span) {
        let takes = match arity {
            0 => "no type arguments".to_string(),
            1 => "1 type argument".to_string(),
            n => format!("{n} type arguments"),
        };
        let help = match arity {
            0 => format!("write `{name}` alone"),
            _ => {
                let params: Vec<String> = (0..arity)
                    .map(|i| format!("'{}", (b'a' + i as u8) as char))
                    .collect();
                format!("write `{name}<{}>`", params.join(", "))
            }
        };
        let given = if found == 1 { "was" } else { "were" };
        self.report(
            Diagnostic::error(
                format!("`{name}` takes {takes}, but {found} {given} given"),
                span,
            )
            .with_label("wrong number of type arguments")
            .with_help(help),
        );
    }

    // Expressions.

    fn expr(&mut self, expr: &Expr) -> Type {
        let ty = self.infer(expr);
        self.out.expr_types.insert(expr.span, ty.clone());
        ty
    }

    fn infer(&mut self, expr: &Expr) -> Type {
        match &expr.kind {
            ExprKind::Int { suffix, .. } => Type::con(int_type(*suffix)),
            ExprKind::Float { suffix, .. } => Type::con(match suffix {
                Some(FloatSuffix::F32) => TyCon::F32,
                None => TyCon::Float,
            }),
            ExprKind::String(_) | ExprKind::Template(_) => {
                if let ExprKind::Template(parts) = &expr.kind {
                    for part in parts {
                        if let TemplatePart::Expr(e) = part {
                            // Any `Show` type (checked in T22).
                            self.expr(e);
                        }
                    }
                }
                Type::con(TyCon::String)
            }
            ExprKind::Char(_) => Type::con(TyCon::Char),
            ExprKind::Bool(_) => Type::bool(),
            ExprKind::Unit => Type::unit(),
            ExprKind::Var(path) | ExprKind::Constructor(path) => self.name(path),
            ExprKind::Block(stmts) => self.block(stmts),
            ExprKind::Tuple(elements) => {
                Type::Tuple(elements.iter().map(|e| self.expr(e)).collect())
            }
            ExprKind::Array(elements) => {
                let element = self.subst.fresh();
                let mut first: Option<Span> = None;
                for e in elements {
                    let ty = self.expr(e);
                    let origin = first.and_then(|span| {
                        Origin::new(span, "the first element sets the element type")
                    });
                    self.expect(&ty, e.span, &element, origin);
                    first.get_or_insert(e.span);
                }
                Type::Con(TyCon::Array, vec![element])
            }
            ExprKind::Call { callee, args } => {
                let callee_ty = self.expr(callee);
                self.call(expr.span, callee, callee_ty, None, args)
            }
            ExprKind::Pipe { value, func, args } => {
                let value_ty = self.expr(value);
                let func_ty = self.expr(func);
                let args = args.as_deref().unwrap_or_default();
                self.call(expr.span, func, func_ty, Some((value.span, value_ty)), args)
            }
            ExprKind::Index { value, index } => {
                let value_ty = self.expr(value);
                let index_ty = self.expr(index);
                let element = self.subst.fresh();
                let array = Type::Con(TyCon::Array, vec![element.clone()]);
                let origin = Origin::new(index.span, "indexing needs an array");
                if !self.expect(&value_ty, value.span, &array, origin) {
                    return Type::Error;
                }
                let int = Type::con(TyCon::Int);
                let origin = Origin::new(value.span, "array indexes are `int`");
                self.expect(&index_ty, index.span, &int, origin);
                element
            }
            ExprKind::Function(function) => self.function(function),
            ExprKind::Unary { op, operand } => {
                let ty = self.expr(operand);
                match op {
                    // Needs `Num` (T22).
                    UnaryOp::Neg => ty,
                    UnaryOp::Not => {
                        let origin = None;
                        self.expect(&ty, operand.span, &Type::bool(), origin);
                        Type::bool()
                    }
                }
            }
            ExprKind::Binary {
                op,
                op_span,
                lhs,
                rhs,
            } => self.binary(*op, *op_span, lhs, rhs),
            ExprKind::Assign { target, value } => {
                let target_ty = self.expr(target);
                let value_ty = self.expr(value);
                let origin = Origin::new(target.span, "this is what is assigned to");
                self.expect(&value_ty, value.span, &target_ty, origin);
                Type::unit()
            }
            ExprKind::If {
                cond,
                then_block,
                else_branch,
            } => self.if_expr(cond, then_block, else_branch.as_deref()),
            ExprKind::Switch { value, arms } => {
                // Patterns and exhaustiveness come in T26.
                self.expr(value);
                let result = self.subst.fresh();
                for arm in arms {
                    self.bind_names_fresh(&arm.pattern);
                    if let Some(guard) = &arm.guard {
                        let ty = self.expr(guard);
                        self.expect(&ty, guard.span, &Type::bool(), None);
                    }
                    let ty = self.expr(&arm.body);
                    self.expect(&ty, arm.body.span, &result, None);
                }
                result
            }
            ExprKind::While { cond, body } => {
                let ty = self.expr(cond);
                self.expect(&ty, cond.span, &Type::bool(), None);
                self.expr(body);
                Type::unit()
            }
            ExprKind::For {
                pattern,
                iter,
                body,
            } => {
                // Ranges and collections are typed in T28 (D20).
                match iter {
                    ForIter::Range { start, end, .. } => {
                        self.expr(start);
                        self.expr(end);
                    }
                    ForIter::Each(items) => {
                        self.expr(items);
                    }
                }
                self.bind_names_fresh(pattern);
                self.expr(body);
                Type::unit()
            }
            ExprKind::Return(value) => {
                // Checked against the function's return type in T28.
                if let Some(value) = value {
                    self.expr(value);
                }
                self.subst.fresh()
            }
            ExprKind::Break | ExprKind::Continue => self.subst.fresh(),
            ExprKind::Try(value) => {
                // T29.
                self.expr(value);
                self.subst.fresh()
            }
            ExprKind::Record { spread, fields } => {
                // T25.
                if let Some(spread) = spread {
                    self.expr(spread);
                }
                for field in fields {
                    if let Some(value) = &field.value {
                        self.expr(value);
                    }
                }
                self.subst.fresh()
            }
            ExprKind::Field { value, .. } => {
                // T25.
                self.expr(value);
                self.subst.fresh()
            }
        }
    }

    /// The type of a value or constructor named by `path`.
    fn name(&mut self, path: &Path) -> Type {
        let [name] = path.segments.as_slice() else {
            // In a module, such as `Float.pi` (T31, T33).
            return self.subst.fresh();
        };
        let Some(id) = self.res.uses.get(&name.span) else {
            // Already reported by the resolver, or after `open` (T31).
            return Type::Error;
        };
        match self.out.def_types.get(id).cloned() {
            Some(scheme) => self.subst.instantiate(&scheme),
            // A constructor of a declared type (T24).
            None => self.subst.fresh(),
        }
    }

    fn block(&mut self, stmts: &[Stmt]) -> Type {
        let mut ty = Type::unit();
        for stmt in stmts {
            ty = match &stmt.kind {
                StmtKind::Let(binding) => {
                    self.let_binding(binding);
                    Type::unit()
                }
                StmtKind::LetRec(bindings) => {
                    self.let_rec(bindings);
                    Type::unit()
                }
                StmtKind::Open(_) => Type::unit(),
                StmtKind::Expr(e) => self.expr(e),
            };
        }
        ty
    }

    /// `if` with `else`: both branches have one type. Without `else`, the
    /// body must be `unit` (D21.7).
    fn if_expr(&mut self, cond: &Expr, then_block: &Expr, else_branch: Option<&Expr>) -> Type {
        let cond_ty = self.expr(cond);
        let bool = Type::bool();
        if !matches!(self.subst.shallow(&cond_ty), Type::Var(_))
            && self.subst.unify(&bool, &cond_ty).is_err()
        {
            let [found] = self.show(&[&cond_ty]).try_into().expect("one");
            self.report(
                Diagnostic::error("mismatched types", cond.span)
                    .with_label(format!("expected `bool`, found `{found}`"))
                    .with_help(
                        "a condition must be `true` or `false`; compare with `==`, `<` and so on",
                    ),
            );
        } else {
            self.expect(&cond_ty, cond.span, &bool, None);
        }
        let then_ty = self.expr(then_block);
        match else_branch {
            Some(else_branch) => {
                let else_ty = self.expr(else_branch);
                let origin = Origin::new(
                    last_value_span(then_block),
                    "the first branch sets the type of the `if`",
                );
                self.expect(&else_ty, last_value_span(else_branch), &then_ty, origin);
                then_ty
            }
            None => {
                if self.subst.unify(&Type::unit(), &then_ty).is_err() {
                    let [found] = self.show(&[&then_ty]).try_into().expect("one");
                    self.report(
                        Diagnostic::error(
                            "an `if` without `else` must have type `unit`",
                            last_value_span(then_block),
                        )
                        .with_label(format!("this is `{found}`"))
                        .with_help("add an `else` branch that gives a value of the same type"),
                    );
                }
                Type::unit()
            }
        }
    }

    fn function(&mut self, function: &Function) -> Type {
        let params: Vec<Type> = function
            .params
            .iter()
            .map(|param| match &param.kind {
                ParamKind::Positional {
                    pattern,
                    annotation,
                    ..
                } => {
                    let ty = match annotation {
                        Some(annotation) => self.type_expr(annotation),
                        None => self.subst.fresh(),
                    };
                    self.pattern(pattern, &ty);
                    ty
                }
                ParamKind::Labeled {
                    label,
                    annotation,
                    default,
                } => {
                    // Labeled parameters are typed in T32.
                    if let Some(ParamDefault::Value(value)) = default {
                        self.expr(value);
                    }
                    let ty = match annotation {
                        Some(annotation) => self.type_expr(annotation),
                        None => self.subst.fresh(),
                    };
                    self.bind_def(label.span, ty.clone());
                    ty
                }
            })
            .collect();
        let body = self.expr(&function.body);
        let ret = match &function.return_type {
            Some(annotation) => {
                let expected = self.type_expr(annotation);
                let origin = Origin::new(annotation.span, "the return type is declared here");
                self.expect(&body, last_value_span(&function.body), &expected, origin);
                expected
            }
            None => body,
        };
        Type::Fun(params, Box::new(ret))
    }

    /// A call `callee(args)`, or a pipe `first->callee(args)`, which passes
    /// `first` as the first argument.
    fn call(
        &mut self,
        span: Span,
        callee: &Expr,
        callee_ty: Type,
        first: Option<(Span, Type)>,
        args: &[Arg],
    ) -> Type {
        let mut arg_types: Vec<(Span, Type)> = first.into_iter().collect();
        let mut supported = true;
        for arg in args {
            match &arg.kind {
                ArgKind::Positional(value) => {
                    let ty = self.expr(value);
                    arg_types.push((value.span, ty));
                }
                ArgKind::Labeled { value, .. } => {
                    // Labeled arguments, `_` and `...` are typed in T32.
                    if let Some(value) = value {
                        self.expr(value);
                    }
                    supported = false;
                }
                ArgKind::Placeholder | ArgKind::Partial => supported = false,
            }
        }
        if !supported {
            return self.subst.fresh();
        }
        // `Ok()` is `Ok(())` (D21.4).
        if arg_types.is_empty() && matches!(callee.kind, ExprKind::Constructor(_)) {
            if let Type::Fun(params, _) = self.subst.shallow(&callee_ty) {
                if params.len() == 1 {
                    arg_types.push((span, Type::unit()));
                }
            }
        }
        match self.subst.shallow(&callee_ty) {
            Type::Fun(params, ret) => {
                if params.len() != arg_types.len() {
                    self.wrong_arg_count(span, callee, params.len(), arg_types.len());
                    return *ret;
                }
                for ((arg_span, arg_ty), param) in arg_types.iter().zip(&params) {
                    let origin = Origin::new(callee.span, "the parameter's type comes from here");
                    self.expect(arg_ty, *arg_span, param, origin);
                }
                *ret
            }
            Type::Var(_) => {
                let ret = self.subst.fresh();
                let fun = Type::Fun(
                    arg_types.iter().map(|(_, t)| t.clone()).collect(),
                    Box::new(ret.clone()),
                );
                self.expect(&callee_ty, callee.span, &fun, None);
                ret
            }
            Type::Error => Type::Error,
            other => {
                let [found] = self.show(&[&other]).try_into().expect("one");
                self.report(
                    Diagnostic::error("this is not a function", callee.span)
                        .with_label(format!("it has type `{found}`"))
                        .with_help("only functions and constructors with a payload can be called"),
                );
                Type::Error
            }
        }
    }

    fn wrong_arg_count(&mut self, span: Span, callee: &Expr, expected: usize, found: usize) {
        let plural = |n: usize| if n == 1 { "argument" } else { "arguments" };
        self.report(
            Diagnostic::error(
                format!(
                    "this function takes {expected} {}, but {found} {} given",
                    plural(expected),
                    if found == 1 { "was" } else { "were" },
                ),
                span,
            )
            .with_label(format!("{found} {}", plural(found)))
            .with_secondary(
                callee.span,
                format!("takes {expected} {}", plural(expected)),
            )
            .with_help(if found < expected {
                "pass the missing arguments, or write `...` last for partial application"
            } else {
                "remove the extra arguments"
            }),
        );
    }

    /// Operators. Their trait constraints (`Num`, `Eq`, `Ord`) come in
    /// T22; for now both sides just have one type.
    fn binary(&mut self, op: BinaryOp, op_span: Span, lhs: &Expr, rhs: &Expr) -> Type {
        let lhs_ty = self.expr(lhs);
        let rhs_ty = self.expr(rhs);
        match op {
            BinaryOp::And | BinaryOp::Or => {
                let text = op.as_str();
                for (ty, side) in [(&lhs_ty, lhs), (&rhs_ty, rhs)] {
                    let origin = Origin::new(op_span, format!("`{text}` works on `bool`"));
                    self.expect(ty, side.span, &Type::bool(), origin);
                }
                Type::bool()
            }
            _ => {
                let origin = Origin::new(lhs.span, "both sides must have the same type as this");
                self.expect(&rhs_ty, rhs.span, &lhs_ty, origin);
                if op.is_comparison() {
                    Type::bool()
                } else {
                    lhs_ty
                }
            }
        }
    }
}

fn int_type(suffix: Option<IntSuffix>) -> TyCon {
    use IntSuffix::*;
    match suffix {
        None => TyCon::Int,
        Some(I8) => TyCon::I8,
        Some(I16) => TyCon::I16,
        Some(I32) => TyCon::I32,
        Some(I64) => TyCon::I64,
        Some(I128) => TyCon::I128,
        Some(U8) => TyCon::U8,
        Some(U16) => TyCon::U16,
        Some(U32) => TyCon::U32,
        Some(U64) => TyCon::U64,
        Some(U128) => TyCon::U128,
    }
}

/// Where the value of `expr` comes from: the last line of a block, so an
/// error points at `"a"` in `{ log(x); "a" }`, not at the whole block.
fn last_value_span(expr: &Expr) -> Span {
    match &expr.kind {
        ExprKind::Block(stmts) => match stmts.last() {
            Some(Stmt {
                kind: StmtKind::Expr(last),
                ..
            }) => last_value_span(last),
            _ => expr.span,
        },
        _ => expr.span,
    }
}

/// The spans of the names a pattern binds.
fn names_in(pattern: &Pattern, out: &mut Vec<Span>) {
    match &pattern.kind {
        PatternKind::Var(name) => out.push(name.span),
        PatternKind::Constructor { args, .. } => {
            args.iter().flatten().for_each(|p| names_in(p, out))
        }
        PatternKind::Tuple(elements) => elements.iter().for_each(|p| names_in(p, out)),
        PatternKind::Record(fields) => {
            for field in fields {
                match &field.pattern {
                    Some(p) => names_in(p, out),
                    None => out.push(field.name.span),
                }
            }
        }
        PatternKind::Array { elements, rest } => {
            elements.iter().for_each(|p| names_in(p, out));
            if let Some(rest) = rest {
                names_in(rest, out);
            }
        }
        PatternKind::As { pattern, name } => {
            names_in(pattern, out);
            out.push(name.span);
        }
        // Later alternatives bind the same definitions as the first.
        PatternKind::Or(alternatives) => {
            if let Some(first) = alternatives.first() {
                names_in(first, out);
            }
        }
        PatternKind::Wildcard
        | PatternKind::Literal(_)
        | PatternKind::Range { .. }
        | PatternKind::Unit => {}
    }
}
