//! Name resolution: connects every name to its definition.
//!
//! Values, types, constructors and modules live in separate namespaces, so
//! the type `user` and the value `user`, or the constructor `Error` and the
//! module `Error`, never clash. Like OCaml, a file is read from top to
//! bottom: a `let` or `type` sees only what is defined above it, plus
//! itself and its partners when written `let rec ... and` or
//! `type rec ... and` (reference §4, §7).
//!
//! Names reached through a module (`Float.pi`) or brought in by `open` and
//! `include` are left for module resolution (T31) and are not reported here.

use std::collections::HashMap;

use hex_syntax::ast::*;
use hex_syntax::{Diagnostic, Span};

use crate::suggest::closest;

/// Index of a definition in [`Resolution::defs`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DefId(pub u32);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Def {
    pub name: String,
    pub kind: DefKind,
    /// Where the name is bound, or `None` for the prelude.
    pub span: Option<Span>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DefKind {
    /// A value bound by `let`, a parameter or a pattern. `mutable` for
    /// `let mut` and `mut` parameters.
    Value {
        mutable: bool,
        top_level: bool,
    },
    Constructor,
    Type,
    /// `'a`, declared by a type or introduced by an annotation (D5).
    TypeVar,
    Module,
}

#[derive(Debug, Default)]
pub struct Resolution {
    pub defs: Vec<Def>,
    /// The definition each resolved name refers to, by the span of the
    /// name: values and constructors in expressions and patterns, types and
    /// type variables. Names left for module resolution are absent.
    pub uses: HashMap<Span, DefId>,
    /// The definition each binding creates, by the span of the bound name.
    pub bindings: HashMap<Span, DefId>,
    pub diagnostics: Vec<Diagnostic>,
}

impl Resolution {
    pub fn def(&self, id: DefId) -> &Def {
        &self.defs[id.0 as usize]
    }
}

pub fn resolve(module: &SourceModule) -> Resolution {
    let mut resolver = Resolver {
        res: Resolution::default(),
        scopes: Vec::new(),
        type_vars: TypeVars::Implicit(Vec::new()),
    };
    resolver.prelude();
    resolver.items(&module.items, true);
    resolver.res
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ns {
    Value,
    Type,
    Constructor,
}

impl Ns {
    fn word(self) -> &'static str {
        match self {
            Ns::Value => "value",
            Ns::Type => "type",
            Ns::Constructor => "constructor",
        }
    }
}

/// A name defined further down a file or block, for "defined later" errors.
struct Later {
    ns: Ns,
    name: String,
    /// The bound name.
    span: Span,
    /// The whole `let` or `type`, to tell a use inside its own definition.
    item: Span,
    /// Whether the `let` binds a function, which `let rec` would let call
    /// itself.
    function: bool,
    /// The `else` block of a `let ... else`, where the names are not bound.
    else_block: Option<Span>,
}

#[derive(Default)]
struct Scope {
    values: Vec<(String, DefId)>,
    types: Vec<(String, DefId)>,
    constructors: Vec<(String, DefId)>,
    later: Vec<Later>,
    /// An `open` or `include` here may bring in names this pass cannot see.
    opened: bool,
}

impl Scope {
    fn names(&mut self, ns: Ns) -> &mut Vec<(String, DefId)> {
        match ns {
            Ns::Value => &mut self.values,
            Ns::Type => &mut self.types,
            Ns::Constructor => &mut self.constructors,
        }
    }
}

/// Where `'a` comes from.
enum TypeVars {
    /// In a type declaration: only its parameters exist.
    Declared(Vec<(String, DefId)>),
    /// In annotations of a top-level item: a new name introduces a variable
    /// for the whole item (D5).
    Implicit(Vec<(String, DefId)>),
}

/// The names bound by one pattern, or by all parameters of a function.
#[derive(Default)]
struct Binder {
    names: Vec<(String, DefId, Span)>,
}

struct Resolver {
    res: Resolution,
    scopes: Vec<Scope>,
    type_vars: TypeVars,
}

/// Built-in names (D21.6 for `panic`), including the error types that the
/// spec writes without a module (`result<string, fsError>`, stdlib §4–5).
/// The full prelude module comes in T33.
const PRELUDE_TYPES: &[&str] = &[
    "int",
    "i8",
    "i16",
    "i32",
    "i64",
    "i128",
    "u8",
    "u16",
    "u32",
    "u64",
    "u128",
    "float",
    "f32",
    "bool",
    "char",
    "string",
    "unit",
    "array",
    "option",
    "result",
    "fsError",
    "processError",
    "timeError",
    "netError",
    "httpError",
    "tlsError",
    "urlError",
];
const PRELUDE_CONSTRUCTORS: &[&str] = &["Some", "None", "Ok", "Error"];
const PRELUDE_VALUES: &[&str] = &["panic"];

impl Resolver {
    fn prelude(&mut self) {
        self.scopes.push(Scope::default());
        for (names, ns, kind) in [
            (PRELUDE_TYPES, Ns::Type, DefKind::Type),
            (PRELUDE_CONSTRUCTORS, Ns::Constructor, DefKind::Constructor),
            (
                PRELUDE_VALUES,
                Ns::Value,
                DefKind::Value {
                    mutable: false,
                    top_level: true,
                },
            ),
        ] {
            for name in names {
                let id = self.new_def(name, kind, None);
                self.scope().names(ns).push((name.to_string(), id));
            }
        }
    }

    fn scope(&mut self) -> &mut Scope {
        self.scopes
            .last_mut()
            .expect("the prelude scope is never popped")
    }

    fn new_def(&mut self, name: &str, kind: DefKind, span: Option<Span>) -> DefId {
        let id = DefId(self.res.defs.len() as u32);
        self.res.defs.push(Def {
            name: name.to_string(),
            kind,
            span,
        });
        if let Some(span) = span {
            self.res.bindings.insert(span, id);
        }
        id
    }

    /// Defines `name` in the innermost scope, shadowing earlier ones.
    fn define(&mut self, ns: Ns, name: &Name, kind: DefKind) -> DefId {
        let id = self.new_def(&name.text, kind, Some(name.span));
        self.scope().names(ns).push((name.text.clone(), id));
        id
    }

    /// Defines a type or constructor, which unlike a value cannot be
    /// defined twice in one scope (D27): a later definition would hide the
    /// earlier one from code that still uses it.
    fn define_unique(&mut self, ns: Ns, name: &Name, kind: DefKind) -> DefId {
        let earlier = self
            .scope()
            .names(ns)
            .iter()
            .find(|(n, _)| *n == name.text)
            .map(|(_, id)| *id);
        let earlier = earlier.and_then(|id| self.res.defs[id.0 as usize].span);
        if let Some(first) = earlier {
            let text = &name.text;
            let (what, help) = match ns {
                Ns::Constructor => (
                    format!("constructor `{text}`"),
                    "rename one of them; constructors in one module need different names",
                ),
                _ => (format!("type `{text}`"), "rename one of them"),
            };
            self.report(
                Diagnostic::error(format!("{what} is defined twice"), name.span)
                    .with_label("defined again here")
                    .with_secondary(first, "first defined here")
                    .with_help(help),
            );
        }
        self.define(ns, name, kind)
    }

    fn report(&mut self, diagnostic: Diagnostic) {
        self.res.diagnostics.push(diagnostic);
    }

    // Lookup.

    fn find(&self, ns: Ns, name: &str) -> Option<DefId> {
        self.scopes.iter().rev().find_map(|scope| {
            let names = match ns {
                Ns::Value => &scope.values,
                Ns::Type => &scope.types,
                Ns::Constructor => &scope.constructors,
            };
            names
                .iter()
                .rev()
                .find(|(n, _)| n == name)
                .map(|(_, id)| *id)
        })
    }

    /// Resolves a use of `name`, or reports why it cannot be found.
    fn use_name(&mut self, ns: Ns, name: &str, span: Span) {
        match self.find(ns, name) {
            Some(id) => {
                self.res.uses.insert(span, id);
            }
            None => self.unresolved(ns, name, span),
        }
    }

    fn unresolved(&mut self, ns: Ns, name: &str, span: Span) {
        if self.scopes.iter().any(|scope| scope.opened) {
            return;
        }
        // Defined further down, or by the very `let` or `type` this use is
        // in (as in `let x = x + 1`, where the pattern comes first).
        let later = self.scopes.iter().rev().find_map(|scope| {
            scope.later.iter().find(|l| {
                let inside = l.item.start <= span.start && span.end <= l.item.end;
                l.ns == ns && l.name == name && (l.span.start > span.start || inside)
            })
        });
        if let Some(later) = later {
            let diagnostic = self.later_error(ns, name, span, later);
            self.report(diagnostic);
            return;
        }
        let word = ns.word();
        let mut diagnostic = Diagnostic::error(format!("cannot find {word} `{name}`"), span)
            .with_label("not found in this scope");
        if let Some(help) = self.suggestion(ns, name) {
            diagnostic = diagnostic.with_help(help);
        }
        self.report(diagnostic);
    }

    fn later_error(&self, ns: Ns, name: &str, span: Span, later: &Later) -> Diagnostic {
        let inside = later.item.start <= span.start && span.end <= later.item.end;
        let in_else = later
            .else_block
            .is_some_and(|block| block.start <= span.start && span.end <= block.end);
        match (ns, inside) {
            (Ns::Value, true) if in_else => {
                Diagnostic::error(format!("`{name}` is not bound in the `else` block"), span)
                    .with_label("not bound here")
                    .with_secondary(later.span, "bound only when the pattern matches")
                    .with_help("the `else` block runs when the pattern does not match")
            }
            (Ns::Value, true) if !later.function => {
                Diagnostic::error(format!("`{name}` is used in its own definition"), span)
                    .with_label("not defined yet")
                    .with_secondary(later.span, "defined here")
                    .with_help("only functions can refer to themselves, with `let rec`")
            }
            (Ns::Value, true) => {
                Diagnostic::error(format!("`{name}` is used in its own definition"), span)
                    .with_label("not defined yet")
                    .with_secondary(later.span, "defined here")
                    .with_help(format!(
                        "to let `{name}` call itself, write `let rec {name} = ...`"
                    ))
            }
            (Ns::Type, true) => Diagnostic::error(format!("type `{name}` refers to itself"), span)
                .with_label("not defined yet")
                .with_secondary(later.span, "defined here")
                .with_help(format!(
                    "recursive types need `rec`: `type rec {name} = ...`"
                )),
            _ => {
                let help = match ns {
                    Ns::Value => format!(
                        "move `{name}` above this use, or define both together with \
                         `let rec ... and ...`"
                    ),
                    Ns::Type => format!(
                        "move `{name}` above this use, or define both together with \
                         `type rec ... and ...`"
                    ),
                    Ns::Constructor => {
                        format!("move the type that defines `{name}` above this use")
                    }
                };
                Diagnostic::error(format!("`{name}` is defined later in this file"), span)
                    .with_label("used before its definition")
                    .with_secondary(later.span, "defined here")
                    .with_help(help)
            }
        }
    }

    /// A likely intended name: a near spelling in the same namespace, or
    /// the same name in another namespace.
    fn suggestion(&self, ns: Ns, name: &str) -> Option<String> {
        let mut capitalized = name.to_string();
        if let Some(first) = capitalized.get_mut(0..1) {
            first.make_ascii_uppercase();
        }
        match ns {
            Ns::Value if self.find(Ns::Constructor, &capitalized).is_some() => {
                return Some(format!(
                    "constructors start with an uppercase letter: `{capitalized}`"
                ));
            }
            Ns::Value if self.find(Ns::Type, name).is_some() => {
                return Some(format!("`{name}` is a type, not a value"));
            }
            Ns::Type if self.find(Ns::Value, name).is_some() => {
                return Some(format!("`{name}` is a value, not a type"));
            }
            _ => {}
        }
        let mut candidates: Vec<&str> = Vec::new();
        for scope in &self.scopes {
            let names = match ns {
                Ns::Value => &scope.values,
                Ns::Type => &scope.types,
                Ns::Constructor => &scope.constructors,
            };
            candidates.extend(names.iter().map(|(n, _)| n.as_str()));
        }
        closest(name, candidates).map(|c| format!("did you mean `{c}`?"))
    }

    // Items.

    fn items(&mut self, items: &[Item], top_level: bool) {
        self.scopes.push(Scope::default());
        for item in items {
            self.collect_later(item);
        }
        for item in items {
            self.item(item, top_level);
        }
        self.scopes.pop();
    }

    /// Records the names `item` defines, so that a use above it can say
    /// "defined later" instead of "cannot find".
    fn collect_later(&mut self, item: &Item) {
        let mut later = Vec::new();
        let mut function = false;
        let mut else_block = None;
        match &item.kind {
            ItemKind::Let(binding) => {
                function = is_function(binding);
                else_block = binding.else_block.as_ref().map(|block| block.span);
                for name in pattern_names(&binding.pattern) {
                    later.push((Ns::Value, name));
                }
            }
            ItemKind::LetRec(bindings) => {
                later.extend(bindings.iter().map(|b| (Ns::Value, b.name.clone())));
            }
            ItemKind::LetDecl { name, .. } => later.push((Ns::Value, name.clone())),
            ItemKind::Type(type_item) => {
                for def in &type_item.defs {
                    later.push((Ns::Type, def.name.clone()));
                    if let TypeBody::Variant(constructors) = &def.body {
                        later.extend(
                            constructors
                                .iter()
                                .map(|c| (Ns::Constructor, c.name.clone())),
                        );
                    }
                }
            }
            _ => {}
        }
        let scope = self.scope();
        for (ns, name) in later {
            scope.later.push(Later {
                ns,
                span: name.span,
                name: name.text,
                item: item.span,
                function,
                else_block,
            });
        }
    }

    fn item(&mut self, item: &Item, top_level: bool) {
        // Each top-level item gets its own implicit type variables (D5).
        self.type_vars = TypeVars::Implicit(Vec::new());
        match &item.kind {
            ItemKind::Let(binding) => self.let_binding(binding, top_level),
            ItemKind::LetRec(bindings) => self.let_rec(bindings, top_level),
            ItemKind::LetDecl { name, annotation } => {
                self.type_expr(annotation);
                self.define(
                    Ns::Value,
                    name,
                    DefKind::Value {
                        mutable: false,
                        top_level,
                    },
                );
            }
            ItemKind::Type(type_item) => self.type_item(type_item),
            ItemKind::Module { name, items } => {
                self.define_module(name);
                self.items(items, top_level);
            }
            // Traits are only parsed in M1 (T33 rejects them); their members
            // use `self`, which needs trait resolution.
            ItemKind::Trait { .. } => {}
            ItemKind::Impl {
                for_type, items, ..
            } => {
                self.type_expr(for_type);
                self.items(items, top_level);
            }
            ItemKind::Open(_) | ItemKind::Include(_) => self.scope().opened = true,
        }
    }

    fn define_module(&mut self, name: &Name) {
        // Modules have their own namespace, used by module resolution (T31).
        self.new_def(&name.text, DefKind::Module, Some(name.span));
    }

    /// `let pattern = value else { ... }`: the value and the else block
    /// cannot see the names the pattern binds.
    fn let_binding(&mut self, binding: &Let, top_level: bool) {
        if let Some(annotation) = &binding.annotation {
            self.type_expr(annotation);
        }
        self.expr(&binding.value);
        if let Some(else_block) = &binding.else_block {
            self.expr(else_block);
        }
        let mut binder = Binder::default();
        self.pattern(&binding.pattern, binding.mutable, top_level, &mut binder);
        self.bind(binder);
    }

    /// `let rec f = ... and g = ...`: every name is visible in every body.
    fn let_rec(&mut self, bindings: &[RecBinding], top_level: bool) {
        for binding in bindings {
            self.define(
                Ns::Value,
                &binding.name,
                DefKind::Value {
                    mutable: false,
                    top_level,
                },
            );
        }
        for binding in bindings {
            if let Some(annotation) = &binding.annotation {
                self.type_expr(annotation);
            }
            self.expr(&binding.value);
        }
    }

    fn type_item(&mut self, type_item: &TypeItem) {
        if type_item.rec_ {
            for def in &type_item.defs {
                self.define_unique(Ns::Type, &def.name, DefKind::Type);
            }
        }
        for def in &type_item.defs {
            let params = def
                .params
                .iter()
                .map(|p| {
                    let id = self.new_def(&p.text, DefKind::TypeVar, Some(p.span));
                    (p.text.clone(), id)
                })
                .collect();
            self.type_vars = TypeVars::Declared(params);
            match &def.body {
                TypeBody::Alias(ty) => self.type_expr(ty),
                TypeBody::Record(fields) => self.field_types(fields),
                TypeBody::Variant(constructors) => {
                    for constructor in constructors {
                        match &constructor.payload {
                            Some(Payload::Tuple(types)) => {
                                types.iter().for_each(|ty| self.type_expr(ty))
                            }
                            Some(Payload::Record(fields)) => self.field_types(fields),
                            None => {}
                        }
                    }
                }
            }
        }
        self.type_vars = TypeVars::Implicit(Vec::new());
        for def in &type_item.defs {
            if !type_item.rec_ {
                self.define_unique(Ns::Type, &def.name, DefKind::Type);
            }
            if let TypeBody::Variant(constructors) = &def.body {
                for constructor in constructors {
                    self.define_unique(Ns::Constructor, &constructor.name, DefKind::Constructor);
                }
            }
        }
    }

    fn field_types(&mut self, fields: &[FieldDecl]) {
        for field in fields {
            self.type_expr(&field.ty);
        }
    }

    // Types.

    fn type_expr(&mut self, ty: &TypeExpr) {
        match &ty.kind {
            TypeExprKind::Var(name) => self.type_var(name),
            TypeExprKind::Named { path, args } => {
                if let [name] = path.segments.as_slice() {
                    if name.text != "self" {
                        self.use_name(Ns::Type, &name.text, name.span);
                    }
                }
                args.iter().for_each(|arg| self.type_expr(arg));
            }
            TypeExprKind::Tuple(elements) => elements.iter().for_each(|e| self.type_expr(e)),
            TypeExprKind::Function { params, ret } => {
                params.iter().for_each(|p| self.type_expr(p));
                self.type_expr(ret);
            }
        }
    }

    fn type_var(&mut self, name: &Name) {
        let found = match &self.type_vars {
            TypeVars::Declared(vars) | TypeVars::Implicit(vars) => vars
                .iter()
                .find(|(n, _)| *n == name.text)
                .map(|(_, id)| *id),
        };
        let id = match (found, &self.type_vars) {
            (Some(id), _) => id,
            (None, TypeVars::Implicit(_)) => {
                let id = self.new_def(&name.text, DefKind::TypeVar, Some(name.span));
                if let TypeVars::Implicit(vars) = &mut self.type_vars {
                    vars.push((name.text.clone(), id));
                }
                id
            }
            (None, TypeVars::Declared(_)) => {
                let text = &name.text;
                self.report(
                    Diagnostic::error(format!("cannot find type variable `{text}`"), name.span)
                        .with_label("not a parameter of this type")
                        .with_help(format!(
                            "add it to the type's parameters, as in `type t<{text}> = ...`"
                        )),
                );
                return;
            }
        };
        self.res.uses.insert(name.span, id);
    }

    // Expressions.

    fn expr(&mut self, expr: &Expr) {
        match &expr.kind {
            ExprKind::Int { .. }
            | ExprKind::Float { .. }
            | ExprKind::String(_)
            | ExprKind::Char(_)
            | ExprKind::Bool(_)
            | ExprKind::Unit
            | ExprKind::Break
            | ExprKind::Continue => {}
            ExprKind::Var(path) => {
                if let [name] = path.segments.as_slice() {
                    self.use_name(Ns::Value, &name.text, name.span);
                }
            }
            ExprKind::Constructor(path) => {
                if let [name] = path.segments.as_slice() {
                    self.use_name(Ns::Constructor, &name.text, name.span);
                }
            }
            ExprKind::Template(parts) => {
                for part in parts {
                    if let TemplatePart::Expr(e) = part {
                        self.expr(e);
                    }
                }
            }
            ExprKind::Block(stmts) => self.block(stmts),
            ExprKind::Record { spread, fields } => {
                if let Some(spread) = spread {
                    self.expr(spread);
                }
                for field in fields {
                    match &field.value {
                        Some(value) => self.expr(value),
                        None => self.use_name(Ns::Value, &field.name.text, field.name.span),
                    }
                }
            }
            ExprKind::Tuple(elements) | ExprKind::Array(elements) => {
                elements.iter().for_each(|e| self.expr(e))
            }
            ExprKind::Call { callee, args } => {
                self.expr(callee);
                self.args(args);
            }
            ExprKind::Field { value, .. } | ExprKind::Try(value) => self.expr(value),
            ExprKind::Index { value, index } => {
                self.expr(value);
                self.expr(index);
            }
            ExprKind::Pipe { value, func, args } => {
                self.expr(value);
                self.expr(func);
                if let Some(args) = args {
                    self.args(args);
                }
            }
            ExprKind::Function(function) => self.function(function),
            ExprKind::Unary { operand, .. } => self.expr(operand),
            ExprKind::Binary { lhs, rhs, .. } => {
                self.expr(lhs);
                self.expr(rhs);
            }
            ExprKind::Assign { target, value } => {
                self.expr(target);
                self.expr(value);
            }
            ExprKind::If {
                cond,
                then_block,
                else_branch,
            } => {
                self.expr(cond);
                self.expr(then_block);
                if let Some(else_branch) = else_branch {
                    self.expr(else_branch);
                }
            }
            ExprKind::Switch { value, arms } => {
                self.expr(value);
                for arm in arms {
                    self.scopes.push(Scope::default());
                    let mut binder = Binder::default();
                    self.pattern(&arm.pattern, false, false, &mut binder);
                    self.bind(binder);
                    if let Some(guard) = &arm.guard {
                        self.expr(guard);
                    }
                    self.expr(&arm.body);
                    self.scopes.pop();
                }
            }
            ExprKind::For {
                pattern,
                iter,
                body,
            } => {
                match iter {
                    ForIter::Range { start, end, .. } => {
                        self.expr(start);
                        self.expr(end);
                    }
                    ForIter::Each(items) => self.expr(items),
                }
                self.scopes.push(Scope::default());
                let mut binder = Binder::default();
                self.pattern(pattern, false, false, &mut binder);
                self.bind(binder);
                self.expr(body);
                self.scopes.pop();
            }
            ExprKind::While { cond, body } => {
                self.expr(cond);
                self.expr(body);
            }
            ExprKind::Return(value) => {
                if let Some(value) = value {
                    self.expr(value);
                }
            }
        }
    }

    fn args(&mut self, args: &[Arg]) {
        for arg in args {
            match &arg.kind {
                ArgKind::Positional(value) => self.expr(value),
                ArgKind::Labeled {
                    value: Some(value), ..
                } => self.expr(value),
                // `~name` passes the variable `name`.
                ArgKind::Labeled { label, value: None } => {
                    self.use_name(Ns::Value, &label.text, label.span)
                }
                ArgKind::Placeholder | ArgKind::Partial => {}
            }
        }
    }

    fn block(&mut self, stmts: &[Stmt]) {
        self.scopes.push(Scope::default());
        for stmt in stmts {
            let (names, function, else_block) = match &stmt.kind {
                StmtKind::Let(binding) => (
                    pattern_names(&binding.pattern),
                    is_function(binding),
                    binding.else_block.as_ref().map(|block| block.span),
                ),
                StmtKind::LetRec(bindings) => (
                    bindings.iter().map(|b| b.name.clone()).collect(),
                    true,
                    None,
                ),
                _ => (Vec::new(), false, None),
            };
            let scope = self.scope();
            for name in names {
                scope.later.push(Later {
                    ns: Ns::Value,
                    span: name.span,
                    name: name.text,
                    item: stmt.span,
                    function,
                    else_block,
                });
            }
        }
        for stmt in stmts {
            match &stmt.kind {
                StmtKind::Let(binding) => self.let_binding(binding, false),
                StmtKind::LetRec(bindings) => self.let_rec(bindings, false),
                StmtKind::Open(_) => self.scope().opened = true,
                StmtKind::Expr(e) => self.expr(e),
            }
        }
        self.scopes.pop();
    }

    /// Parameters bind left to right, so a default can use an earlier
    /// parameter; no two parameters may bind the same name.
    fn function(&mut self, function: &Function) {
        self.scopes.push(Scope::default());
        let mut binder = Binder::default();
        for param in &function.params {
            match &param.kind {
                ParamKind::Positional {
                    mutable,
                    pattern,
                    annotation,
                } => {
                    if let Some(annotation) = annotation {
                        self.type_expr(annotation);
                    }
                    let start = binder.names.len();
                    self.pattern(pattern, *mutable, false, &mut binder);
                    self.bind_from(&binder, start);
                }
                ParamKind::Labeled {
                    label,
                    annotation,
                    default,
                } => {
                    if let Some(annotation) = annotation {
                        self.type_expr(annotation);
                    }
                    if let Some(ParamDefault::Value(value)) = default {
                        self.expr(value);
                    }
                    let start = binder.names.len();
                    self.bind_name(label, false, false, &mut binder);
                    self.bind_from(&binder, start);
                }
            }
        }
        if let Some(ty) = &function.return_type {
            self.type_expr(ty);
        }
        for bound in &function.bounds {
            self.type_var(&bound.var);
        }
        self.expr(&function.body);
        self.scopes.pop();
    }

    // Patterns.

    /// Adds every name in `binder` to the innermost scope.
    fn bind(&mut self, binder: Binder) {
        self.bind_from(&binder, 0);
    }

    fn bind_from(&mut self, binder: &Binder, start: usize) {
        let names: Vec<(String, DefId)> = binder.names[start..]
            .iter()
            .map(|(name, id, _)| (name.clone(), *id))
            .collect();
        self.scope().values.extend(names);
    }

    fn bind_name(&mut self, name: &Name, mutable: bool, top_level: bool, binder: &mut Binder) {
        if let Some((_, _, first)) = binder.names.iter().find(|(n, ..)| *n == name.text) {
            let text = &name.text;
            let first = *first;
            self.report(
                Diagnostic::error(format!("`{text}` is bound more than once"), name.span)
                    .with_label("bound again here")
                    .with_secondary(first, "first bound here")
                    .with_help("use a different name for one of them"),
            );
            return;
        }
        let id = self.new_def(
            &name.text,
            DefKind::Value { mutable, top_level },
            Some(name.span),
        );
        binder.names.push((name.text.clone(), id, name.span));
    }

    fn pattern(&mut self, pattern: &Pattern, mutable: bool, top_level: bool, binder: &mut Binder) {
        match &pattern.kind {
            PatternKind::Wildcard
            | PatternKind::Literal(_)
            | PatternKind::Range { .. }
            | PatternKind::Unit => {}
            PatternKind::Var(name) => self.bind_name(name, mutable, top_level, binder),
            PatternKind::Constructor { path, args } => {
                if let [name] = path.segments.as_slice() {
                    self.use_name(Ns::Constructor, &name.text, name.span);
                }
                for arg in args.iter().flatten() {
                    self.pattern(arg, mutable, top_level, binder);
                }
            }
            PatternKind::Tuple(elements) => {
                for element in elements {
                    self.pattern(element, mutable, top_level, binder);
                }
            }
            PatternKind::Record(fields) => {
                for field in fields {
                    match &field.pattern {
                        Some(p) => self.pattern(p, mutable, top_level, binder),
                        None => self.bind_name(&field.name, mutable, top_level, binder),
                    }
                }
            }
            PatternKind::Array { elements, rest } => {
                for element in elements {
                    self.pattern(element, mutable, top_level, binder);
                }
                if let Some(rest) = rest {
                    self.pattern(rest, mutable, top_level, binder);
                }
            }
            PatternKind::As { pattern, name } => {
                self.pattern(pattern, mutable, top_level, binder);
                self.bind_name(name, mutable, top_level, binder);
            }
            PatternKind::Or(alternatives) => {
                self.or_pattern(alternatives, mutable, top_level, binder)
            }
        }
    }

    /// Every alternative must bind the same names (reference §6). The
    /// names of later alternatives refer to the definitions made by the
    /// first.
    fn or_pattern(
        &mut self,
        alternatives: &[Pattern],
        mutable: bool,
        top_level: bool,
        binder: &mut Binder,
    ) {
        let start = binder.names.len();
        let Some((first, rest)) = alternatives.split_first() else {
            return;
        };
        self.pattern(first, mutable, top_level, binder);
        let first_names: Vec<(String, DefId, Span)> = binder.names[start..].to_vec();
        for alternative in rest {
            let mut other = Binder::default();
            self.pattern(alternative, mutable, top_level, &mut other);
            for (name, _, span) in &other.names {
                match first_names.iter().find(|(n, ..)| n == name) {
                    // This occurrence binds the same variable as the first
                    // alternative's.
                    Some((_, first_id, _)) => {
                        self.res.bindings.insert(*span, *first_id);
                    }
                    None => self.missing_in_alternative(name, *span, first.span),
                }
            }
            for (name, _, span) in &first_names {
                if !other.names.iter().any(|(n, ..)| n == name) {
                    self.missing_in_alternative(name, *span, alternative.span);
                }
            }
        }
    }

    fn missing_in_alternative(&mut self, name: &str, bound: Span, missing: Span) {
        self.report(
            Diagnostic::error(format!("`{name}` is not bound in every alternative"), bound)
                .with_label("bound here")
                .with_secondary(missing, format!("`{name}` is missing here"))
                .with_help("every alternative of `|` must bind the same names"),
        );
    }
}

/// Whether `binding` binds a function, as in `let f = x => ...`.
fn is_function(binding: &Let) -> bool {
    matches!(binding.value.kind, ExprKind::Function(_))
}

/// The names a pattern binds, in order.
fn pattern_names(pattern: &Pattern) -> Vec<Name> {
    let mut names = Vec::new();
    collect_names(pattern, &mut names);
    names
}

fn collect_names(pattern: &Pattern, names: &mut Vec<Name>) {
    match &pattern.kind {
        PatternKind::Var(name) => names.push(name.clone()),
        PatternKind::Constructor { args, .. } => {
            args.iter().flatten().for_each(|p| collect_names(p, names))
        }
        PatternKind::Tuple(elements) => elements.iter().for_each(|p| collect_names(p, names)),
        PatternKind::Record(fields) => {
            for field in fields {
                match &field.pattern {
                    Some(p) => collect_names(p, names),
                    None => names.push(field.name.clone()),
                }
            }
        }
        PatternKind::Array { elements, rest } => {
            elements.iter().for_each(|p| collect_names(p, names));
            if let Some(rest) = rest {
                collect_names(rest, names);
            }
        }
        PatternKind::As { pattern, name } => {
            collect_names(pattern, names);
            names.push(name.clone());
        }
        PatternKind::Or(alternatives) => {
            if let Some(first) = alternatives.first() {
                collect_names(first, names);
            }
        }
        PatternKind::Wildcard
        | PatternKind::Literal(_)
        | PatternKind::Range { .. }
        | PatternKind::Unit => {}
    }
}
