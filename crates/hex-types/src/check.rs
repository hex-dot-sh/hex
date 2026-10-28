//! Type inference (Hindley-Milner) over a resolved module.
//!
//! Every expression is inferred bottom-up and its type unified with what
//! its context expects. A mismatch is reported at the expression, with a
//! second label at whatever set the expectation: an annotation, the other
//! branch of an `if`, a function's parameter.
//!
//! A `let` whose value is a syntactic value is generalized (D21.8), and
//! type variables in annotations are rigid for the whole top-level binding
//! (D5).
//!
//! Operators require built-in traits of their operands (§3, §8): a type
//! variable remembers them, generalization turns them into `where` bounds,
//! and a variable whose type is never found becomes `unit` when that
//! satisfies them, or an error asking for an annotation (D21.9).
//!
//! Number literals are checked against their type's range (§2), and a
//! mismatch between number types suggests a suffix or `Int.toFloat`.
//!
//! Type declarations (T24) give records, variants with their constructors,
//! and aliases, which are expanded where they are used. `x.name` finds its
//! record type from `x`, or else from the only type with that field; a
//! record literal takes its type from the context (an annotation, a
//! parameter, a spread), or else from the type its fields fit (§7). The
//! context also types the parameters of a function passed as an argument.
//!
//! Done so far (T20–T25): literals (D4), names, `let` and generalization,
//! blocks, `if` (D21.7), functions and `where`, calls, tuples, arrays,
//! indexing, pipes, annotations, operators, type declarations, records and
//! field access. Still to come: patterns (with literal ranges) and `switch`
//! in T26, loops and `return` in T28, `?` in T29, modules in T31 and labeled
//! arguments in T32. Until then those forms have the type [`Type::Error`],
//! and the values passed to them are poisoned (see [`Subst::poison`]), so
//! they cause no errors.

use std::collections::{HashMap, HashSet};

use hex_syntax::ast::*;
use hex_syntax::{Diagnostic, FloatSuffix, IntSuffix, Span};

use crate::literal::{check_float, check_int};
use crate::resolve::{DefId, Resolution};
use crate::suggest::closest;
use crate::types::{
    collect_vars, substitute, CtorPayload, CtorType, DeclBody, FieldType, Mismatch, Printer,
    Scheme, Subst, Trait, Traits, TyCon, TyVar, Type, TypeDecl,
};

/// The `let` level of a top-level binding's value, where the type variables
/// of its annotations live, so that binding generalizes them.
const ITEM_LEVEL: u32 = 1;

/// The traits a `where` clause can name in M1.
const TRAITS: [&str; 5] = ["Eq", "Ord", "Hash", "Show", "Num"];

/// What `unit` implements: a leftover variable that needs no more becomes
/// `unit` (D21.9).
const UNIT_TRAITS: [Trait; 4] = [Trait::Eq, Trait::Ord, Trait::Hash, Trait::Show];

#[derive(Debug, Default)]
pub struct Checked {
    /// The type of each binding.
    pub def_types: HashMap<DefId, Scheme>,
    /// The type of each expression, by its span.
    pub expr_types: HashMap<Span, Type>,
    /// The source names of type variables written in annotations, such as
    /// `'a`, for [`Printer::with_names`].
    pub var_names: HashMap<TyVar, String>,
    /// Each type declared with `type`, and the inline record of each
    /// constructor that has one, by id.
    pub types: HashMap<DefId, TypeDecl>,
    pub diagnostics: Vec<Diagnostic>,
}

pub fn check(module: &SourceModule, res: &Resolution) -> Checked {
    let mut checker = Checker {
        res,
        subst: Subst::default(),
        out: Checked::default(),
        type_vars: HashMap::new(),
        generic: HashSet::new(),
        literals: HashMap::new(),
        negated: None,
        fields: HashMap::new(),
        inline_records: HashSet::new(),
        hint: None,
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
    /// The rigid variable for each `'a` of the current top-level item (D5).
    type_vars: HashMap<DefId, Type>,
    /// Variables that a `let` generalized; they never get a type.
    generic: HashSet<TyVar>,
    /// Number literals by span, for suggesting a suffix in a mismatch.
    literals: HashMap<Span, NumberLiteral>,
    /// The operand of the `-` being checked, with the span of the whole
    /// `-literal` (D21.11).
    negated: Option<(Span, Span)>,
    /// The record types that declare each field name, to find the type of
    /// `x.name` when `x`'s type is not known yet (§7).
    fields: HashMap<String, Vec<DefId>>,
    /// The inline records of constructors, which a record literal only gets
    /// from its context, as in `Circle({radius: 1.0})`.
    inline_records: HashSet<DefId>,
    /// The type the context expects of the next expression, if known: from
    /// an annotation, a parameter or a field. A record literal uses it to
    /// pick its type (§7); [`Checker::infer`] takes it, so it never reaches
    /// a subexpression by accident.
    hint: Option<Type>,
}

/// A number literal as written: sign and digits, without the suffix.
struct NumberLiteral {
    text: String,
    float: bool,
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
            self.generic.extend(&vars);
            let bounds = Vec::new();
            self.out.def_types.insert(id, Scheme { vars, bounds, ty });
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
        self.default_leftovers();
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
        self.out.var_names = self.subst.rigid_names().collect();
        self.out
    }

    /// Gives a type to every variable inference left open (D21.9): `unit`
    /// when it satisfies the variable's traits, otherwise an error.
    fn default_leftovers(&mut self) {
        let mut reported = HashSet::new();
        for var in self.subst.unbound() {
            if self.generic.contains(&var) {
                continue;
            }
            let traits = self.subst.traits(var);
            let needs: Vec<Trait> = traits
                .minimal()
                .filter(|t| !UNIT_TRAITS.contains(t))
                .collect();
            let Some(first) = needs.first() else {
                let _ = self.subst.unify(&Type::Var(var), &Type::unit());
                continue;
            };
            self.subst.poison(&Type::Var(var));
            let Some(span) = self.subst.origin(var) else {
                continue;
            };
            if !reported.insert(span) {
                continue;
            }
            let needs = match first {
                Trait::Integer => "an integer type".to_string(),
                t => format!("a type that implements `{}`", t.name()),
            };
            self.report(
                Diagnostic::error("cannot tell which type this is", span)
                    .with_label(format!("this needs {needs}, but nothing says which"))
                    .with_help("add a type annotation, such as `(a: int)` or `let x: float = ...`"),
            );
        }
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
        let mut printer = Printer::new(&type_name).with_names(self.subst.rigid_names());
        printer.print_all(&resolved)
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
            Err(mismatch @ (Mismatch::Types | Mismatch::Rigid { .. })) => {
                let help = match mismatch {
                    Mismatch::Rigid { var, other } => Some(self.rigid_help(var, &other)),
                    _ => self.number_help(span, expected, found),
                };
                let [expected, found] = self.show(&[expected, found]).try_into().expect("two");
                let mut diagnostic = Diagnostic::error("mismatched types", span)
                    .with_label(format!("expected `{expected}`, found `{found}`"));
                if let Some(origin) = origin {
                    diagnostic = diagnostic.with_secondary(origin.span, origin.label);
                }
                if let Some(help) = help {
                    diagnostic = diagnostic.with_help(help);
                }
                self.report(diagnostic);
                false
            }
            Err(Mismatch::Trait { ty, missing }) => {
                let message = self.lacks(&ty, missing);
                let [found] = self.show(&[found]).try_into().expect("one");
                let wants = match missing {
                    Trait::Integer => "an integer type".to_string(),
                    t => format!("a type that implements `{}`", t.name()),
                };
                let mut diagnostic = Diagnostic::error(message, span)
                    .with_label(format!("expected {wants}, found `{found}`"));
                if let Some(origin) = origin {
                    diagnostic = diagnostic.with_secondary(origin.span, origin.label);
                }
                let help = self.trait_help(&ty, missing, None);
                self.report(diagnostic.with_help(help));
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

    /// `ty does not implement Trait`, or for an annotation variable, `'a
    /// might not implement Trait`.
    fn lacks(&mut self, ty: &Type, missing: Trait) -> String {
        let [name] = self.show(&[ty]).try_into().expect("one");
        match (missing, self.is_rigid(ty)) {
            (Trait::Integer, false) => format!("`{name}` is not an integer type"),
            (Trait::Integer, true) => format!("`{name}` might not be an integer type"),
            (t, false) => format!("`{name}` does not implement `{}`", t.name()),
            (t, true) => format!("`{name}` might not implement `{}`", t.name()),
        }
    }

    fn is_rigid(&mut self, ty: &Type) -> bool {
        matches!(self.subst.shallow(ty), Type::Var(var) if self.subst.is_rigid(var))
    }

    /// How to fix `ty` lacking `missing`, used by the operator `op`.
    fn trait_help(&mut self, ty: &Type, missing: Trait, op: Option<BinaryOp>) -> String {
        if self.is_rigid(ty) && missing != Trait::Integer {
            let [name] = self.show(&[ty]).try_into().expect("one");
            return format!(
                "add `where {name}: {}` to the function's signature",
                missing.name()
            );
        }
        let ty = self.subst.shallow(ty);
        match missing {
            Trait::Integer => "the wrapping operators `+%`, `-%` and `*%` work only on integer \
                               types; use `+`, `-` or `*` otherwise"
                .to_string(),
            Trait::Num if op == Some(BinaryOp::Add) && ty == Type::con(TyCon::String) => {
                "there is no concatenation operator; build strings with interpolation, \
                 as in `${a}${b}`"
                    .to_string()
            }
            Trait::Num => "`Num` (for `+`, `-`, `*`, `/`, `%` and unary `-`) is implemented \
                           by the number types, such as `int` and `float`"
                .to_string(),
            _ => {
                "functions cannot be compared or hashed; compare their results instead".to_string()
            }
        }
    }

    /// Requires the operand of `op` at `span` to implement `traits`.
    /// Returns whether it does.
    fn require(
        &mut self,
        ty: &Type,
        traits: Traits,
        span: Span,
        op: &str,
        op_span: Span,
        binary: Option<BinaryOp>,
    ) -> bool {
        let Err(Mismatch::Trait { ty: inner, missing }) = self.subst.require(ty, traits, span)
        else {
            return true;
        };
        let [outer, inner_name] = self.show(&[ty, &inner]).try_into().expect("two");
        let label = if outer == inner_name {
            self.lacks(&inner, missing)
        } else if missing == Trait::Integer {
            format!("it contains `{inner_name}`, which is not an integer type")
        } else {
            let t = missing.name();
            format!("it contains `{inner_name}`, which does not implement `{t}`")
        };
        let needs = match missing {
            Trait::Integer => "an integer type".to_string(),
            t => format!("`{}`", t.name()),
        };
        let help = self.trait_help(&inner, missing, binary);
        let mut diagnostic =
            Diagnostic::error(format!("cannot use `{op}` on `{outer}`"), span).with_label(label);
        if op_span != span {
            diagnostic = diagnostic.with_secondary(op_span, format!("`{op}` needs {needs}"));
        }
        self.report(diagnostic.with_help(help));
        false
    }

    /// Why an annotation variable such as `'a` cannot be `other`.
    fn rigid_help(&mut self, var: TyVar, other: &Type) -> String {
        let other_is_rigid = matches!(other, Type::Var(o) if self.subst.is_rigid(*o));
        let [var, other] = self
            .show(&[&Type::Var(var), other])
            .try_into()
            .expect("two");
        if other_is_rigid {
            format!("`{var}` and `{other}` can be different types; use one name if they must be the same")
        } else {
            format!(
                "`{var}` stands for any type the caller chooses, so the code cannot assume \
                 it is `{other}`; write `{other}` instead of `{var}` if only `{other}` is meant"
            )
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
                    self.generalize(&[name.span]);
                }
                ItemKind::Module { items, .. } => self.items(items),
                ItemKind::Impl { items, .. } => self.items(items),
                ItemKind::Type(type_item) => self.type_item(type_item),
                // Traits are rejected in M1 (T33); modules come in T31.
                ItemKind::Trait { .. } | ItemKind::Open(_) | ItemKind::Include(_) => {}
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
        self.subst.enter();
        let expected = binding.annotation.as_ref().map(|a| (a, self.type_expr(a)));
        let mut value = match &expected {
            Some((_, ty)) => self.expr_hinted(&binding.value, ty),
            None => self.expr(&binding.value),
        };
        if let Some((annotation, expected)) = expected {
            let origin = Origin::new(annotation.span, "expected because of this annotation");
            self.expect(&value, binding.value.span, &expected, origin);
            value = expected;
        }
        self.pattern(&binding.pattern, &value);
        self.subst.leave();
        if let Some(else_block) = &binding.else_block {
            self.expr(else_block);
        }
        let mut names = Vec::new();
        names_in(&binding.pattern, &mut names);
        if !binding.mutable && is_value(&binding.value) {
            self.generalize(&names);
            // Also variables no name holds, as in `let _ = (a, b) => a + b`.
            self.generalize_type(&value);
        } else if let Some(annotation) = &binding.annotation {
            self.not_generic(&value, annotation, &binding.value);
        }
    }

    /// Replaces the types of the bindings at `names` by their schemes.
    fn generalize(&mut self, names: &[Span]) {
        for span in names {
            let Some(id) = self.res.bindings.get(span) else {
                continue;
            };
            if let Some(scheme) = self.out.def_types.get(id) {
                let scheme = self.generalize_type(&scheme.ty.clone());
                self.out.def_types.insert(*id, scheme);
            }
        }
    }

    /// Generalizes `ty`. A variable that needs an integer type cannot be
    /// generic, since `where` has no way to say so.
    fn generalize_type(&mut self, ty: &Type) -> Scheme {
        let mut scheme = self.subst.generalize(ty);
        self.generic.extend(&scheme.vars);
        for (var, traits) in &mut scheme.bounds {
            if !traits.contains(Trait::Integer) {
                continue;
            }
            *traits = Traits::of(&[Trait::Num]);
            self.subst.set_traits(*var, *traits);
            if let Some(span) = self.subst.origin(*var) {
                self.report(
                    Diagnostic::error("cannot tell which integer type this is", span)
                        .with_label("the wrapping operators need a known integer type")
                        .with_help("annotate the values with an integer type, such as `(a: int)`"),
                );
            }
        }
        scheme
    }

    /// A top-level binding that is not generalized cannot keep a type
    /// variable from its annotation: `'a` would be one fixed type, which is
    /// not what `'a` means (D5).
    fn not_generic(&mut self, ty: &Type, annotation: &TypeExpr, value: &Expr) {
        if self.subst.level() != 0 {
            return;
        }
        let ty = self.subst.resolve(ty);
        let mut vars = Vec::new();
        collect_vars(&ty, &mut vars);
        let Some(var) = vars.into_iter().find(|v| self.subst.is_rigid(*v)) else {
            return;
        };
        let [name] = self.show(&[&Type::Var(var)]).try_into().expect("one");
        self.report(
            Diagnostic::error(
                format!("this binding cannot be generic over `{name}`"),
                annotation.span,
            )
            .with_label(format!("`{name}` would have to be one fixed type"))
            .with_secondary(value.span, "this is computed once, so it has one type")
            .with_help(format!(
                "only functions, constructors and literals can be generic; \
                     write a concrete type instead of `{name}`"
            )),
        );
    }

    /// Every name gets a type before any body is checked, so the bodies can
    /// call each other.
    fn let_rec(&mut self, bindings: &[RecBinding]) {
        self.subst.enter();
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
            let value = self.expr_hinted(&binding.value, &expected);
            let origin = binding
                .annotation
                .as_ref()
                .and_then(|a| Origin::new(a.span, "expected because of this annotation"));
            self.expect(&value, binding.value.span, &expected, origin);
        }
        self.subst.leave();
        if bindings.iter().all(|binding| is_value(&binding.value)) {
            let names: Vec<Span> = bindings.iter().map(|b| b.name.span).collect();
            self.generalize(&names);
        }
    }

    /// Binds the names in `pattern` to parts of `ty`. Only names, `_`,
    /// `()`, tuples and `as` so far; other patterns come in T26 and bind
    /// their names to `Error`.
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
            _ => self.bind_names_unknown(pattern),
        }
    }

    fn bind_names_unknown(&mut self, pattern: &Pattern) {
        let mut names = Vec::new();
        names_in(pattern, &mut names);
        for span in names {
            self.bind_def(span, Type::Error);
        }
    }

    /// The type of a value used by a form typed in a later task.
    fn unknown(&mut self, ty: &Type) -> Type {
        self.subst.poison(ty);
        Type::Error
    }

    // Type declarations.

    /// Declares the types of a `type` item. In a `type rec`, the
    /// definitions can use each other, so all of them are registered before
    /// any body is read; aliases are expanded in dependency order, and an
    /// alias that expands into itself is an error.
    fn type_item(&mut self, type_item: &TypeItem) {
        let mut ids = Vec::new();
        for def in &type_item.defs {
            let Some(id) = self.res.bindings.get(&def.name.span).copied() else {
                continue;
            };
            let mut params = Vec::new();
            for param in &def.params {
                let var = self.subst.fresh();
                let Type::Var(tv) = var else { unreachable!() };
                self.generic.insert(tv);
                if let Some(param_id) = self.res.bindings.get(&param.span) {
                    self.type_vars.insert(*param_id, var);
                }
                params.push(tv);
            }
            // Records and variants are nominal, so their bodies are not
            // needed to use their names; an alias gets its body below.
            let body = match def.body {
                TypeBody::Alias(_) => DeclBody::Alias(Type::Error),
                TypeBody::Record(_) => DeclBody::Record(Vec::new()),
                TypeBody::Variant(_) => DeclBody::Variant(Vec::new()),
            };
            let name = def.name.text.clone();
            self.out.types.insert(id, TypeDecl { name, params, body });
            ids.push((id, def));
        }
        for (id, def) in self.alias_order(&ids) {
            if let TypeBody::Alias(ty) = &def.body {
                let body = self.type_expr(ty);
                self.set_body(id, DeclBody::Alias(body));
            }
        }
        for (id, def) in &ids {
            match &def.body {
                TypeBody::Alias(_) => {}
                TypeBody::Record(fields) => {
                    let fields = self.field_types(fields);
                    for field in &fields {
                        self.fields.entry(field.name.clone()).or_default().push(*id);
                    }
                    self.set_body(*id, DeclBody::Record(fields));
                }
                TypeBody::Variant(constructors) => {
                    let ctors = self.constructors(*id, constructors);
                    self.set_body(*id, DeclBody::Variant(ctors));
                }
            }
        }
    }

    fn set_body(&mut self, id: DefId, body: DeclBody) {
        if let Some(decl) = self.out.types.get_mut(&id) {
            decl.body = body;
        }
    }

    /// The aliases of a group in an order where each comes after the
    /// aliases it uses. An alias that uses itself, directly or through
    /// others, is reported and left as `Error`.
    fn alias_order<'d>(&mut self, group: &[(DefId, &'d TypeDef)]) -> Vec<(DefId, &'d TypeDef)> {
        let aliases: HashMap<DefId, &TypeDef> = group
            .iter()
            .filter(|(_, def)| matches!(def.body, TypeBody::Alias(_)))
            .map(|(id, def)| (*id, *def))
            .collect();
        let mut order = Vec::new();
        let mut state: HashMap<DefId, bool> = HashMap::new(); // false: visiting
        for (id, _) in group {
            if aliases.contains_key(id) {
                self.visit_alias(*id, &aliases, &mut state, &mut order);
            }
        }
        order
    }

    fn visit_alias<'d>(
        &mut self,
        id: DefId,
        aliases: &HashMap<DefId, &'d TypeDef>,
        state: &mut HashMap<DefId, bool>,
        order: &mut Vec<(DefId, &'d TypeDef)>,
    ) -> bool {
        match state.get(&id) {
            Some(true) => return true,
            Some(false) => return false,
            None => {}
        }
        state.insert(id, false);
        let def = aliases[&id];
        let TypeBody::Alias(ty) = &def.body else {
            unreachable!()
        };
        let mut uses = Vec::new();
        named_in(ty, &mut uses);
        for span in uses {
            let Some(used) = self.res.uses.get(&span).copied() else {
                continue;
            };
            if aliases.contains_key(&used) && !self.visit_alias(used, aliases, state, order) {
                let name = &def.name.text;
                self.report(
                    Diagnostic::error(format!("type alias `{name}` expands into itself"), span)
                        .with_label(format!(
                            "using `{}` here never ends",
                            self.res.def(used).name
                        ))
                        .with_secondary(def.name.span, "an alias is replaced by its definition")
                        .with_help(format!(
                            "use a variant, which can be recursive: \
                             `type rec {name} = {}(...)`",
                            capitalize(name)
                        )),
                );
                // Left as `Error`, and not visited again.
                state.insert(id, true);
                return true;
            }
        }
        state.insert(id, true);
        order.push((id, def));
        true
    }

    fn field_types(&mut self, fields: &[FieldDecl]) -> Vec<FieldType> {
        let mut seen: HashMap<&str, Span> = HashMap::new();
        let mut out = Vec::new();
        for field in fields {
            let name = &field.name.text;
            if let Some(first) = seen.insert(name, field.name.span) {
                self.report(
                    Diagnostic::error(format!("field `{name}` is declared twice"), field.name.span)
                        .with_label("declared again here")
                        .with_secondary(first, "first declared here")
                        .with_help("rename or remove one of them"),
                );
                continue;
            }
            let ty = self.type_expr(&field.ty);
            out.push(FieldType {
                name: name.clone(),
                span: field.name.span,
                mutable: field.mutable,
                optional: field.optional,
                ty,
            });
        }
        out
    }

    /// The constructors of the variant `type_id`, each with its scheme.
    fn constructors(&mut self, type_id: DefId, constructors: &[ConstructorDecl]) -> Vec<CtorType> {
        let params = self.out.types[&type_id].params.clone();
        let args: Vec<Type> = params.iter().map(|v| Type::Var(*v)).collect();
        let variant = Type::Con(TyCon::Named(type_id), args.clone());
        let mut out = Vec::new();
        for constructor in constructors {
            let Some(id) = self.res.bindings.get(&constructor.name.span).copied() else {
                continue;
            };
            let (payload, ty) = match &constructor.payload {
                None => (CtorPayload::None, variant.clone()),
                Some(Payload::Tuple(types)) => {
                    let types: Vec<Type> = types.iter().map(|t| self.type_expr(t)).collect();
                    let fun = Type::Fun(types.clone(), Box::new(variant.clone()));
                    (CtorPayload::Tuple(types), fun)
                }
                Some(Payload::Record(fields)) => {
                    let fields = self.field_types(fields);
                    for field in &fields {
                        self.fields.entry(field.name.clone()).or_default().push(id);
                    }
                    self.inline_records.insert(id);
                    let name = constructor.name.text.clone();
                    let body = DeclBody::Record(fields);
                    let params = params.clone();
                    self.out.types.insert(id, TypeDecl { name, params, body });
                    let record = Type::Con(TyCon::Named(id), args.clone());
                    let fun = Type::Fun(vec![record], Box::new(variant.clone()));
                    (CtorPayload::Record, fun)
                }
            };
            let scheme = Scheme {
                vars: params.clone(),
                bounds: Vec::new(),
                ty,
            };
            self.out.def_types.insert(id, scheme);
            let name = constructor.name.text.clone();
            out.push(CtorType { name, id, payload });
        }
        out
    }

    // Records.

    /// A record literal `{a: 1, b}` or `{...r, a: 1}`. Its type comes from
    /// the context, else from the spread, else from its fields (§7).
    fn record(
        &mut self,
        span: Span,
        spread: Option<&Expr>,
        fields: &[RecordField],
        hint: Option<Type>,
    ) -> Type {
        let spread_ty = spread.map(|s| (s, self.expr(s)));
        let given: Vec<&str> = fields.iter().map(|f| f.name.text.as_str()).collect();
        let from_context = [hint.as_ref(), spread_ty.as_ref().map(|(_, ty)| ty)]
            .into_iter()
            .flatten()
            .find_map(|ty| match self.subst.shallow(ty) {
                Type::Con(TyCon::Named(id), args) if self.is_record(id) => Some((id, args)),
                _ => None,
            });
        // A type from a module (T31), or one with an error: nothing to check.
        let context_unknown = [hint.as_ref(), spread_ty.as_ref().map(|(_, ty)| ty)]
            .into_iter()
            .flatten()
            .any(|ty| self.subst.shallow(ty) == Type::Error);
        let found = match from_context {
            Some(found) => Some(found),
            None if context_unknown => None,
            None => self
                .record_from_fields(span, fields, spread.is_some())
                .map(|id| {
                    let arity = self.out.types[&id].params.len();
                    (id, (0..arity).map(|_| self.subst.fresh()).collect())
                }),
        };
        let Some((id, args)) = found else {
            // Still check the values, but learn nothing from them.
            for field in fields {
                let ty = self.field_value(field, None);
                self.unknown(&ty);
            }
            if let Some((_, ty)) = &spread_ty {
                self.unknown(ty);
            }
            return Type::Error;
        };
        let record = Type::Con(TyCon::Named(id), args.clone());
        if let Some((spread, ty)) = &spread_ty {
            let origin = Origin::new(span, "this record is built from it");
            self.expect(ty, spread.span, &record, origin);
        }
        let decl = self.out.types[&id].clone();
        let DeclBody::Record(declared) = &decl.body else {
            unreachable!("found a record type")
        };
        let map = decl.args_map(&args);
        let mut seen: HashMap<&str, Span> = HashMap::new();
        for field in fields {
            let text = field.name.text.as_str();
            if let Some(first) = seen.insert(text, field.name.span) {
                self.report(
                    Diagnostic::error(format!("field `{text}` is given twice"), field.name.span)
                        .with_label("given again here")
                        .with_secondary(first, "first given here")
                        .with_help("remove one of them"),
                );
            }
            let Some(decl_field) = declared.iter().find(|f| f.name == text) else {
                let names: Vec<&str> = declared.iter().map(|f| f.name.as_str()).collect();
                let help = match closest(text, names) {
                    Some(s) => format!("did you mean `{s}`?"),
                    None => format!("remove it, or use a type that has a field `{text}`"),
                };
                self.report(
                    Diagnostic::error(
                        format!("`{}` has no field `{text}`", decl.name),
                        field.name.span,
                    )
                    .with_label("unknown field")
                    .with_help(help),
                );
                let ty = self.field_value(field, None);
                self.unknown(&ty);
                continue;
            };
            let declared_ty = substitute(&decl_field.ty, &map);
            // `age: 54` stores `Some(54)`; `age: ?x` passes an option.
            let expected = if decl_field.optional && field.optional {
                Type::Con(TyCon::Option, vec![declared_ty])
            } else {
                declared_ty
            };
            if field.optional && !decl_field.optional {
                self.report(
                    Diagnostic::error(format!("field `{text}` is not optional"), field.span)
                        .with_label("`?` passes an `option` to an optional field")
                        .with_secondary(decl_field.span, "declared without `?` here")
                        .with_help(format!("remove the `?`, or declare it as `{text}?: ...`")),
                );
            }
            let ty = self.field_value(field, Some(&expected));
            let value_span = field.value.as_ref().map_or(field.name.span, |v| v.span);
            let origin = Origin::new(decl_field.span, "the field's type is declared here");
            self.expect(&ty, value_span, &expected, origin);
        }
        if spread.is_none() {
            let missing: Vec<String> = declared
                .iter()
                .filter(|f| !f.optional && !given.contains(&f.name.as_str()))
                .map(|f| format!("`{}`", f.name))
                .collect();
            if !missing.is_empty() {
                let plural = if missing.len() == 1 {
                    "field"
                } else {
                    "fields"
                };
                let list = and_list(&missing);
                let example = &missing[0];
                self.report(
                    Diagnostic::error(format!("missing {plural} {list} in `{}`", decl.name), span)
                        .with_label(format!("{list} not given"))
                        .with_help(format!(
                            "add {example} with a value, as in `{}: ...`",
                            example.trim_matches('`')
                        )),
                );
            }
        }
        record
    }

    fn is_record(&self, id: DefId) -> bool {
        matches!(
            self.out.types.get(&id).map(|d| &d.body),
            Some(DeclBody::Record(_))
        )
    }

    /// The type of a field's value; `{name}` is `{name: name}`.
    fn field_value(&mut self, field: &RecordField, expected: Option<&Type>) -> Type {
        match &field.value {
            Some(value) => self.maybe_hinted(value, expected),
            None => {
                let path = Path {
                    segments: vec![field.name.clone()],
                    span: field.name.span,
                };
                let ty = self.name(&path);
                self.out.expr_types.insert(field.name.span, ty.clone());
                ty
            }
        }
    }

    /// The record type a literal without context builds: the one that has
    /// all its fields, preferring one that needs no other field. With
    /// several, the literal needs an annotation (§7).
    fn record_from_fields(
        &mut self,
        span: Span,
        fields: &[RecordField],
        has_spread: bool,
    ) -> Option<DefId> {
        let first = fields.first()?;
        let text = &first.name.text;
        let owners: Vec<DefId> = self
            .fields
            .get(text)
            .into_iter()
            .flatten()
            .copied()
            .filter(|id| !self.inline_records.contains(id))
            .collect();
        if owners.is_empty() {
            let known: Vec<&str> = self.fields.keys().map(String::as_str).collect();
            let mut diagnostic =
                Diagnostic::error(format!("no type has a field `{text}`"), first.name.span)
                    .with_label("unknown field");
            if let Some(s) = closest(text, known) {
                diagnostic = diagnostic.with_help(format!("did you mean `{s}`?"));
            }
            self.report(diagnostic);
            return None;
        }
        let names = |id: &DefId, checker: &Self| -> Vec<(String, bool)> {
            match &checker.out.types[id].body {
                DeclBody::Record(fields) => fields
                    .iter()
                    .map(|f| (f.name.clone(), f.optional))
                    .collect(),
                _ => Vec::new(),
            }
        };
        let has_all = |id: &DefId, checker: &Self| {
            let declared = names(id, checker);
            fields
                .iter()
                .all(|f| declared.iter().any(|(n, _)| *n == f.name.text))
        };
        let complete = |id: &DefId, checker: &Self| {
            has_spread
                || names(id, checker)
                    .iter()
                    .all(|(n, optional)| *optional || fields.iter().any(|f| f.name.text == *n))
        };
        let with_all: Vec<DefId> = owners
            .iter()
            .copied()
            .filter(|id| has_all(id, self))
            .collect();
        let candidates: Vec<DefId> = match with_all.as_slice() {
            // No type has every field: take the one with the most, and let
            // the field checks name the extra ones.
            [] => {
                let count = |id: &DefId| {
                    let declared = names(id, self);
                    fields
                        .iter()
                        .filter(|f| declared.iter().any(|(n, _)| *n == f.name.text))
                        .count()
                };
                let best = owners
                    .iter()
                    .min_by_key(|id| std::cmp::Reverse(count(id)))
                    .copied();
                return best;
            }
            [one] => return Some(*one),
            several => several.to_vec(),
        };
        let complete: Vec<DefId> = candidates
            .iter()
            .copied()
            .filter(|id| complete(id, self))
            .collect();
        if let [one] = complete.as_slice() {
            return Some(*one);
        }
        let shown = if complete.is_empty() {
            &candidates
        } else {
            &complete
        };
        let names: Vec<String> = shown
            .iter()
            .map(|id| format!("`{}`", self.out.types[id].name))
            .collect();
        let first_name = self.out.types[&shown[0]].name.clone();
        self.report(
            Diagnostic::error("cannot tell which record type this is", span)
                .with_label(format!("this could be {}", or_list(&names)))
                .with_help(format!(
                    "annotate it, as in `let x: {first_name} = {{...}}`"
                )),
        );
        None
    }

    /// The type of `value.name`, where `value` has type `ty`. When `ty` is
    /// not known yet, the record type is the one that declares `name`, which
    /// must be unique (§7).
    fn field(&mut self, ty: &Type, name: &Name) -> Type {
        let text = &name.text;
        let (id, args) = match self.subst.shallow(ty) {
            Type::Error => return Type::Error,
            Type::Con(TyCon::Named(id), args)
                if matches!(
                    self.out.types.get(&id).map(|d| &d.body),
                    Some(DeclBody::Record(_))
                ) =>
            {
                (id, args)
            }
            Type::Var(var) if !self.subst.is_rigid(var) => {
                let owners = self.fields.get(text).cloned().unwrap_or_default();
                match owners.as_slice() {
                    [] => {
                        let known: Vec<&str> = self.fields.keys().map(String::as_str).collect();
                        let help = closest(text, known).map(|s| format!("did you mean `{s}`?"));
                        let mut diagnostic =
                            Diagnostic::error(format!("no type has a field `{text}`"), name.span)
                                .with_label("unknown field");
                        if let Some(help) = help {
                            diagnostic = diagnostic.with_help(help);
                        }
                        self.report(diagnostic);
                        self.subst.poison(ty);
                        return Type::Error;
                    }
                    [owner] => {
                        let arity = self.out.types[owner].params.len();
                        let args: Vec<Type> = (0..arity).map(|_| self.subst.fresh()).collect();
                        let record = Type::Con(TyCon::Named(*owner), args.clone());
                        // A fresh variable always unifies with a type.
                        let _ = self.subst.unify(ty, &record);
                        (*owner, args)
                    }
                    several => {
                        let names: Vec<String> = several
                            .iter()
                            .map(|id| format!("`{}`", self.out.types[id].name))
                            .collect();
                        let first = self.out.types[&several[0]].name.clone();
                        self.report(
                            Diagnostic::error(
                                format!("cannot tell which type has this field `{text}`"),
                                name.span,
                            )
                            .with_label(format!("`{text}` is a field of {}", or_list(&names)))
                            .with_help(format!("annotate the value's type, as in `(x: {first})`")),
                        );
                        self.subst.poison(ty);
                        return Type::Error;
                    }
                }
            }
            other => {
                let [shown] = self.show(&[&other]).try_into().expect("one");
                self.report(
                    Diagnostic::error(format!("`{shown}` has no field `{text}`"), name.span)
                        .with_label("unknown field")
                        .with_help(format!(
                            "only records have fields, and `{shown}` is not one"
                        )),
                );
                return Type::Error;
            }
        };
        let decl = &self.out.types[&id];
        let DeclBody::Record(fields) = &decl.body else {
            unreachable!("checked above")
        };
        let Some(field) = fields.iter().find(|f| f.name == *text) else {
            let decl_name = decl.name.clone();
            let known: Vec<&str> = fields.iter().map(|f| f.name.as_str()).collect();
            let help = match closest(text, known.iter().copied()) {
                Some(s) => format!("did you mean `{s}`?"),
                None => format!("the fields of `{decl_name}` are {}", {
                    let quoted: Vec<String> = known.iter().map(|f| format!("`{f}`")).collect();
                    and_list(&quoted)
                }),
            };
            self.report(
                Diagnostic::error(format!("`{decl_name}` has no field `{text}`"), name.span)
                    .with_label("unknown field")
                    .with_help(help),
            );
            return Type::Error;
        };
        let ty = substitute(&field.ty, &decl.args_map(&args));
        if field.optional {
            Type::Con(TyCon::Option, vec![ty])
        } else {
            ty
        }
    }

    // Types.

    fn type_expr(&mut self, ty: &TypeExpr) -> Type {
        match &ty.kind {
            TypeExprKind::Var(name) => match self.res.uses.get(&name.span) {
                Some(id) => self.rigid(*id),
                None => Type::Error,
            },
            TypeExprKind::Named { path, args } => {
                let args: Vec<Type> = args.iter().map(|a| self.type_expr(a)).collect();
                let [name] = path.segments.as_slice() else {
                    // A type in a module, such as `Error.t` (T31, T33).
                    return Type::Error;
                };
                let Some(id) = self.res.uses.get(&name.span) else {
                    // `self`, or a name the resolver already reported.
                    return Type::Error;
                };
                let def = self.res.def(*id);
                if let Some((con, arity)) = TyCon::builtin(&def.name).filter(|_| def.span.is_none())
                {
                    if args.len() != arity {
                        self.wrong_arity(&def.name.clone(), arity, args.len(), ty.span);
                        return Type::Error;
                    }
                    return Type::Con(con, args);
                }
                let Some(decl) = self.out.types.get(id) else {
                    // A prelude error type such as `fsError` (M2), or a
                    // type whose declaration had an error.
                    return Type::Con(TyCon::Named(*id), args);
                };
                if args.len() != decl.params.len() {
                    let (name, arity) = (decl.name.clone(), decl.params.len());
                    self.wrong_arity(&name, arity, args.len(), ty.span);
                    return Type::Error;
                }
                match &decl.body {
                    DeclBody::Alias(body) => substitute(body, &decl.args_map(&args)),
                    _ => Type::Con(TyCon::Named(*id), args),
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

    /// The variable for the annotation variable `id`, such as `'a`.
    fn rigid(&mut self, id: DefId) -> Type {
        if let Some(var) = self.type_vars.get(&id) {
            return var.clone();
        }
        let var = self.subst.fresh_rigid(&self.res.def(id).name, ITEM_LEVEL);
        self.type_vars.insert(id, var.clone());
        var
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
        self.hint = None;
        self.infer_expr(expr)
    }

    fn maybe_hinted(&mut self, expr: &Expr, expected: Option<&Type>) -> Type {
        match expected {
            Some(expected) => self.expr_hinted(expr, expected),
            None => self.expr(expr),
        }
    }

    /// Like [`Checker::expr`], with `expected` as the hint.
    fn expr_hinted(&mut self, expr: &Expr, expected: &Type) -> Type {
        self.hint = Some(expected.clone());
        self.infer_expr(expr)
    }

    fn infer_expr(&mut self, expr: &Expr) -> Type {
        let ty = self.infer(expr);
        self.out.expr_types.insert(expr.span, ty.clone());
        ty
    }

    fn infer(&mut self, expr: &Expr) -> Type {
        let hint = self.hint.take();
        match &expr.kind {
            ExprKind::Int { digits, suffix } => {
                let (negative, span) = self.literal_span(expr.span);
                if let Some(error) = check_int(digits, *suffix, negative, span) {
                    self.report(error);
                }
                self.number_literal(span, digits, negative, false);
                Type::con(int_type(*suffix))
            }
            ExprKind::Float { digits, suffix } => {
                let (negative, span) = self.literal_span(expr.span);
                if let Some(error) = check_float(digits, *suffix, span) {
                    self.report(error);
                }
                self.number_literal(span, digits, negative, true);
                Type::con(match suffix {
                    Some(FloatSuffix::F32) => TyCon::F32,
                    None => TyCon::Float,
                })
            }
            ExprKind::String(_) | ExprKind::Template(_) => {
                if let ExprKind::Template(parts) = &expr.kind {
                    for part in parts {
                        if let TemplatePart::Expr(e) = part {
                            let ty = self.expr(e);
                            let show = Traits::of(&[Trait::Show]);
                            self.require(&ty, show, e.span, "${}", e.span, None);
                        }
                    }
                }
                Type::con(TyCon::String)
            }
            ExprKind::Char(_) => Type::con(TyCon::Char),
            ExprKind::Bool(_) => Type::bool(),
            ExprKind::Unit => Type::unit(),
            ExprKind::Var(path) | ExprKind::Constructor(path) => self.name(path),
            ExprKind::Block(stmts) => self.block(stmts, hint),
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
            ExprKind::Function(function) => self.function(function, hint),
            ExprKind::Unary { op, operand } => {
                if *op == UnaryOp::Neg {
                    self.negated = Some((operand.span, expr.span));
                }
                let ty = self.expr(operand);
                match op {
                    UnaryOp::Neg => {
                        let num = Traits::of(&[Trait::Num]);
                        let minus = Span::new(expr.span.start, expr.span.start + 1);
                        self.require(&ty, num, operand.span, "-", minus, None);
                        ty
                    }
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
            } => self.if_expr(cond, then_block, else_branch.as_deref(), hint),
            ExprKind::Switch { value, arms } => {
                // Patterns and exhaustiveness come in T26.
                self.expr(value);
                let result = self.subst.fresh();
                for arm in arms {
                    self.bind_names_unknown(&arm.pattern);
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
                self.bind_names_unknown(pattern);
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
                let ty = self.expr(value);
                self.unknown(&ty)
            }
            ExprKind::Record { spread, fields } => {
                self.record(expr.span, spread.as_deref(), fields, hint)
            }
            ExprKind::Field { value, name } => {
                let ty = self.expr(value);
                self.field(&ty, name)
            }
        }
    }

    /// Whether the literal at `span` has a `-` directly before it, and the
    /// span including that `-`.
    fn literal_span(&mut self, span: Span) -> (bool, Span) {
        match self.negated.take() {
            Some((operand, whole)) if operand == span => (true, whole),
            _ => (false, span),
        }
    }

    fn number_literal(&mut self, span: Span, digits: &str, negative: bool, float: bool) {
        let sign = if negative { "-" } else { "" };
        let text = format!("{sign}{digits}");
        self.literals.insert(span, NumberLiteral { text, float });
    }

    /// How to fix a mismatch between two number types (§2: nothing converts
    /// implicitly): a literal can take another suffix, an `int` converts with
    /// `Int.toFloat`.
    fn number_help(&mut self, span: Span, expected: &Type, found: &Type) -> Option<String> {
        let (Type::Con(want, _), Type::Con(have, _)) =
            (self.subst.shallow(expected), self.subst.shallow(found))
        else {
            return None;
        };
        let numeric = |c: TyCon| c.is_integer() || c.is_float();
        if !numeric(want) || !numeric(have) || want == have {
            return None;
        }
        let suffix = match want {
            TyCon::Int | TyCon::Float => "",
            other => other.name(),
        };
        let name = want.name();
        if let Some(literal) = self.literals.get(&span) {
            let text = &literal.text;
            let decimal = text
                .trim_start_matches('-')
                .chars()
                .all(|c| c.is_ascii_digit() || c == '_');
            let digits = match (want.is_float(), literal.float) {
                (false, false) | (true, true) => Some(text.clone()),
                (true, false) if decimal => Some(format!("{text}.0")),
                (false, true) => text
                    .strip_suffix(".0")
                    .filter(|whole| !whole.contains(['e', 'E']))
                    .map(str::to_string),
                _ => None,
            };
            if let Some(digits) = digits {
                let (negative, unsigned) = match digits.strip_prefix('-') {
                    Some(rest) => (true, rest),
                    None => (false, digits.as_str()),
                };
                let fits = if want.is_float() {
                    let float_suffix = (want == TyCon::F32).then_some(FloatSuffix::F32);
                    check_float(unsigned, float_suffix, span).is_none()
                } else {
                    check_int(unsigned, IntSuffix::parse(suffix), negative, span).is_none()
                };
                return Some(if fits {
                    format!("for `{name}`, write `{digits}{suffix}`")
                } else {
                    format!("`{text}` does not fit in `{name}`")
                });
            }
        }
        if have == TyCon::Int && want == TyCon::Float {
            return Some("convert it with `Int.toFloat`, as in `Int.toFloat(n)`".to_string());
        }
        Some(format!(
            "number types never convert implicitly; change one of them so both are `{name}` \
             or both are `{}`",
            have.name()
        ))
    }

    /// The type of a value or constructor named by `path`.
    fn name(&mut self, path: &Path) -> Type {
        let [name] = path.segments.as_slice() else {
            // In a module, such as `Float.pi` (T31, T33).
            return Type::Error;
        };
        let Some(id) = self.res.uses.get(&name.span) else {
            // Already reported by the resolver, or after `open` (T31).
            return Type::Error;
        };
        match self.out.def_types.get(id).cloned() {
            Some(scheme) => self.subst.instantiate(&scheme, name.span),
            // A constructor of a declared type (T24).
            None => Type::Error,
        }
    }

    fn block(&mut self, stmts: &[Stmt], hint: Option<Type>) -> Type {
        let mut ty = Type::unit();
        let last = stmts.len().saturating_sub(1);
        for (i, stmt) in stmts.iter().enumerate() {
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
                StmtKind::Expr(e) => match &hint {
                    Some(hint) if i == last => self.expr_hinted(e, hint),
                    _ => self.expr(e),
                },
            };
        }
        ty
    }

    /// `if` with `else`: both branches have one type. Without `else`, the
    /// body must be `unit` (D21.7).
    fn if_expr(
        &mut self,
        cond: &Expr,
        then_block: &Expr,
        else_branch: Option<&Expr>,
        hint: Option<Type>,
    ) -> Type {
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
        let then_ty = self.maybe_hinted(then_block, hint.as_ref());
        match else_branch {
            Some(else_branch) => {
                let else_ty = self.maybe_hinted(else_branch, hint.as_ref());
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

    /// A function. With a hint, as for `u => u.name` passed to a function
    /// whose parameter type is known, unannotated parameters and the body
    /// take their types from it, so the body can already use them.
    fn function(&mut self, function: &Function, hint: Option<Type>) -> Type {
        self.bounds(function);
        let arity = function.params.len();
        let (param_hints, ret_hint) = match hint.map(|h| self.subst.shallow(&h)) {
            Some(Type::Fun(params, ret)) if params.len() == arity => (params, Some(*ret)),
            // Passed to something not typed yet (T31, T32).
            Some(Type::Error) => (vec![Type::Error; arity], Some(Type::Error)),
            _ => (Vec::new(), None),
        };
        let params: Vec<Type> = function
            .params
            .iter()
            .enumerate()
            .map(|(i, param)| match &param.kind {
                ParamKind::Positional {
                    pattern,
                    annotation,
                    ..
                } => {
                    let ty = match (annotation, param_hints.get(i)) {
                        (Some(annotation), _) => self.type_expr(annotation),
                        (None, Some(hint)) => hint.clone(),
                        (None, None) => self.subst.fresh(),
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
        let expected = function.return_type.as_ref().map(|a| self.type_expr(a));
        let body = self.maybe_hinted(&function.body, expected.as_ref().or(ret_hint.as_ref()));
        let ret = match (&function.return_type, expected) {
            (Some(annotation), Some(expected)) => {
                let origin = Origin::new(annotation.span, "the return type is declared here");
                self.expect(&body, last_value_span(&function.body), &expected, origin);
                expected
            }
            _ => body,
        };
        Type::Fun(params, Box::new(ret))
    }

    /// Checks the `where` clause, before the body so it can use the bounds:
    /// each names a built-in trait and a type variable of the signature.
    fn bounds(&mut self, function: &Function) {
        if function.bounds.is_empty() {
            return;
        }
        let mut signature = Vec::new();
        for param in &function.params {
            if let ParamKind::Positional {
                annotation: Some(annotation),
                ..
            }
            | ParamKind::Labeled {
                annotation: Some(annotation),
                ..
            } = &param.kind
            {
                type_vars_in(annotation, &mut signature);
            }
        }
        if let Some(ret) = &function.return_type {
            type_vars_in(ret, &mut signature);
        }
        for bound in &function.bounds {
            let var = &bound.var.text;
            let used = signature
                .iter()
                .any(|span| self.res.uses.get(span) == self.res.uses.get(&bound.var.span));
            if !used {
                self.report(
                    Diagnostic::error(
                        format!("`{var}` does not appear in the function's signature"),
                        bound.var.span,
                    )
                    .with_label("not used by any parameter or the return type")
                    .with_help(format!(
                        "use `{var}` in a parameter's type, or remove this bound"
                    )),
                );
            }
            let path = &bound.trait_name;
            let name: Vec<&str> = path.segments.iter().map(|s| s.text.as_str()).collect();
            let name = name.join(".");
            if let Some(t) = Trait::from_name(&name) {
                if let Some(id) = self.res.uses.get(&bound.var.span) {
                    if let Type::Var(var) = self.rigid(*id) {
                        self.subst.add_bound(var, t);
                    }
                }
                continue;
            }
            let help = match closest(&name, TRAITS) {
                Some(suggestion) => format!("did you mean `{suggestion}`?"),
                None => "the traits that can be used here are `Eq`, `Ord`, `Hash`, `Show` \
                         and `Num`"
                    .to_string(),
            };
            self.report(
                Diagnostic::error(format!("cannot use `{name}` in `where`"), path.span)
                    .with_label("not a built-in trait")
                    .with_help(help),
            );
        }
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
        let params = match self.subst.shallow(&callee_ty) {
            Type::Fun(params, _) => params,
            Type::Error => vec![Type::Error; args.len() + arg_types.len()],
            _ => Vec::new(),
        };
        for arg in args {
            match &arg.kind {
                ArgKind::Positional(value) => {
                    let param = params.get(arg_types.len()).cloned();
                    let ty = self.maybe_hinted(value, param.as_ref());
                    arg_types.push((value.span, ty));
                }
                ArgKind::Labeled { value, .. } => {
                    // Labeled arguments, `_` and `...` are typed in T32.
                    if let Some(value) = value {
                        let ty = self.expr_hinted(value, &Type::Error);
                        self.unknown(&ty);
                    }
                    supported = false;
                }
                ArgKind::Placeholder | ArgKind::Partial => supported = false,
            }
        }
        if !supported || matches!(self.subst.shallow(&callee_ty), Type::Error) {
            for (_, ty) in &arg_types {
                self.unknown(ty);
            }
            return Type::Error;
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
            _ if matches!(callee.kind, ExprKind::Constructor(_)) => {
                let name = &self.written_name(callee);
                self.report(
                    Diagnostic::error(format!("`{name}` takes no payload"), span)
                        .with_label("given a payload here")
                        .with_help(format!("write `{name}` without parentheses")),
                );
                Type::Error
            }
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

    /// The name a constructor expression is written with.
    fn written_name(&self, callee: &Expr) -> String {
        match &callee.kind {
            ExprKind::Constructor(path) | ExprKind::Var(path) => path.last().text.clone(),
            _ => String::new(),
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
                use Trait::*;
                let traits = match op {
                    BinaryOp::Eq | BinaryOp::NotEq => Traits::of(&[Eq]),
                    BinaryOp::Lt | BinaryOp::LtEq | BinaryOp::Gt | BinaryOp::GtEq => {
                        Traits::of(&[Ord])
                    }
                    BinaryOp::WrappingAdd | BinaryOp::WrappingSub | BinaryOp::WrappingMul => {
                        Traits::of(&[Integer])
                    }
                    _ => Traits::of(&[Num]),
                };
                // One error per operator: a wrong operand type first, then
                // a mismatch between the sides.
                if self.require(&lhs_ty, traits, lhs.span, op.as_str(), op_span, Some(op)) {
                    let origin =
                        Origin::new(lhs.span, "both sides must have the same type as this");
                    self.expect(&rhs_ty, rhs.span, &lhs_ty, origin);
                }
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

/// Whether a `let` with this value is generalized: a syntactic value in
/// the sense of OCaml's value restriction (D21.8). Functions, literals,
/// names and constructors, and tuples, arrays, records and constructor
/// calls made only of those. Arrays count because Hex data is immutable;
/// `let mut` is never generalized.
fn is_value(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Int { .. }
        | ExprKind::Float { .. }
        | ExprKind::String(_)
        | ExprKind::Template(_)
        | ExprKind::Char(_)
        | ExprKind::Bool(_)
        | ExprKind::Unit
        | ExprKind::Var(_)
        | ExprKind::Constructor(_)
        | ExprKind::Function(_) => true,
        ExprKind::Unary {
            op: UnaryOp::Neg,
            operand,
        } => matches!(operand.kind, ExprKind::Int { .. } | ExprKind::Float { .. }),
        ExprKind::Tuple(elements) | ExprKind::Array(elements) => elements.iter().all(is_value),
        ExprKind::Record {
            spread: None,
            fields,
        } => fields.iter().all(|f| f.value.as_ref().is_none_or(is_value)),
        ExprKind::Call { callee, args } => {
            matches!(callee.kind, ExprKind::Constructor(_))
                && args.iter().all(|arg| match &arg.kind {
                    ArgKind::Positional(value) => is_value(value),
                    _ => false,
                })
        }
        _ => false,
    }
}

/// The spans of the type names written in `ty`.
fn named_in(ty: &TypeExpr, out: &mut Vec<Span>) {
    match &ty.kind {
        TypeExprKind::Var(_) => {}
        TypeExprKind::Named { path, args } => {
            if let [name] = path.segments.as_slice() {
                out.push(name.span);
            }
            args.iter().for_each(|a| named_in(a, out));
        }
        TypeExprKind::Tuple(elements) => elements.iter().for_each(|e| named_in(e, out)),
        TypeExprKind::Function { params, ret } => {
            params.iter().for_each(|p| named_in(p, out));
            named_in(ret, out);
        }
    }
}

fn capitalize(name: &str) -> String {
    let mut chars = name.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// `a`, `a or b`, `a, b or c`.
fn or_list(items: &[String]) -> String {
    join_list(items, "or")
}

/// `a`, `a and b`, `a, b and c`.
fn and_list(items: &[String]) -> String {
    join_list(items, "and")
}

fn join_list(items: &[String], word: &str) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} {word} {last}", rest.join(", ")),
    }
}

/// The spans of the type variables written in `ty`.
fn type_vars_in(ty: &TypeExpr, out: &mut Vec<Span>) {
    match &ty.kind {
        TypeExprKind::Var(name) => out.push(name.span),
        TypeExprKind::Named { args, .. } => args.iter().for_each(|a| type_vars_in(a, out)),
        TypeExprKind::Tuple(elements) => elements.iter().for_each(|e| type_vars_in(e, out)),
        TypeExprKind::Function { params, ret } => {
            params.iter().for_each(|p| type_vars_in(p, out));
            type_vars_in(ret, out);
        }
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
