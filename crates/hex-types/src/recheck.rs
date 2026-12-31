//! A second look at the types of a program that has no errors.
//!
//! [`crate::check`] finds the types by unification, and writes down the
//! type of each expression and binding. This module reads what it wrote
//! and checks that it fits together, rule by rule: an argument has its
//! parameter's type, a branch the type of its `if`, a name the type it was
//! bound with. It never finds a type and shares no code with unification,
//! so a mistake there shows here as two types that differ.
//!
//! The rule that matters most is the one for `let`: a binding is generic
//! only in variables that nothing around it has, and only when its value
//! computes nothing. Breaking it lets one value be read at two types.
//!
//! What fails is a bug of the type checker, never of the program, so this
//! runs where Hex itself is tested: in a debug build of the compiler, which
//! is what the tests and the random programs of CI use, and in any build
//! with `HEX_RECHECK=1`.
//!
//! Not checked here: which closures may change a variable, which
//! [`crate::escape`] decides and `spot.rs` in `hex-codegen` looks at again;
//! the SQL of a query; and what a derive of the compiler writes.

mod arms;
mod concrete;
mod ties;
mod traits;
mod written;

use std::collections::{HashMap, HashSet};

use hex_syntax::ast::*;
use hex_syntax::{Diagnostic, FloatSuffix, IntSuffix, Span};

use crate::check::derives::{AttrOwner, AttrRead, AttrRecord, DeriveCall, Intrinsic};
use crate::check::ImplRecord;
use crate::resolve::{DefId, Resolution};
use crate::types::{
    collect_vars, covers, pair_params, positional, substitute, DeclBody, Param, Printer, Scheme,
    Trait, TyCon, TyVar, Type, TypeDecl,
};
use crate::{Checked, Conversion, Notes};
pub use concrete::Concrete;
use traits::{implied, too_large, Asked, Has, Lacking};

/// In place of a file: where every `opaque` alias is seen as in its own.
const EVERY_FILE: u32 = u32::MAX;

/// How many problems are reported: one mistake shows in many places.
const LIMIT: usize = 10;

/// How many aliases are expanded to compare two types.
const DEPTH: u32 = 64;

/// Whether programs are checked again: in a debug build of the compiler,
/// or with `HEX_RECHECK=1`. `HEX_RECHECK=0` turns it off.
pub fn enabled() -> bool {
    match std::env::var_os("HEX_RECHECK") {
        Some(value) => value != "0",
        None => cfg!(debug_assertions),
    }
}

/// The error for a program the compiler itself got wrong.
pub fn internal_error(message: impl Into<String>, span: Span) -> Diagnostic {
    compiler_bug("the types of this program do not agree", message, span)
}

/// The error for `what` went wrong in the compiler, found by a second look.
pub fn compiler_bug(what: &str, message: impl Into<String>, span: Span) -> Diagnostic {
    Diagnostic::error(format!("internal error: {what}"), span)
        .with_label(message)
        .with_help(
            "this is a bug in Hex, not in your program: please report it with the code that shows it",
        )
}

/// Checks the types `checked` has for `module` and the files it uses,
/// giving an error for each place where they do not agree.
pub fn recheck(module: &SourceModule, res: &Resolution, checked: &Checked) -> Vec<Diagnostic> {
    let mut r = Recheck::new(res, checked);
    for loaded in &res.files {
        r.file = loaded.id;
        r.items(&loaded.module.items);
    }
    r.file = 0;
    r.items(&module.items);
    r.impls();
    r.derived();
    r.contracts();
    r.attributes();
    r.out
}

/// The types that variables of a scheme stand for at one use.
type Map = HashMap<TyVar, Type>;

/// A trait a type variable has, with the trait's arguments; `None` for the
/// `'field` of a derive, whose arguments are not kept.
type Bound = (TyVar, DefId, Option<Vec<Type>>);

struct Recheck<'a> {
    res: &'a Resolution,
    checked: &'a Checked,
    /// The file of the code at hand, where its `opaque` aliases are what
    /// they stand for (D29).
    file: u32,
    /// The variables that the bindings around the code are generic in.
    quantified: Vec<TyVar>,
    /// The variables in the types of the names in scope: they stand for
    /// one type each, so no `let` inside can be generic in them.
    around: Vec<TyVar>,
    /// The declared traits that the variables in `quantified` have.
    implements: Vec<Bound>,
    /// The built-in traits they have.
    having: Vec<Has>,
    /// What each type variable an annotation names stands for.
    names: HashMap<DefId, Type>,
    /// The traits that each `where` says a variable has, by the variable:
    /// a built-in one, or the declared one.
    wheres: Vec<(DefId, Option<Trait>, Option<DefId>)>,
    /// The callees of the calls that [`Recheck::tie`] checks.
    called: HashSet<Span>,
    /// Each use so far of a variable that can change, as `let mut` makes.
    read: Vec<DefId>,
    /// What each function around the code returns, innermost last.
    returns: Vec<Type>,
    /// The use of an attribute whose arguments are checked: the types there
    /// are its own ([`AttrRecord::types`]).
    attribute: Option<&'a AttrRecord>,
    out: Vec<Diagnostic>,
    /// Where the test files are, whose items are their module's.
    tests: Vec<(Span, u32)>,
}

impl<'a> Recheck<'a> {
    fn new(res: &'a Resolution, checked: &'a Checked) -> Recheck<'a> {
        Recheck {
            res,
            checked,
            file: 0,
            quantified: Vec::new(),
            around: Vec::new(),
            implements: Vec::new(),
            having: Vec::new(),
            names: HashMap::new(),
            wheres: Vec::new(),
            called: HashSet::new(),
            read: Vec::new(),
            returns: Vec::new(),
            attribute: None,
            out: Vec::new(),
            tests: (res.files.iter())
                .filter(|loaded| crate::loader::is_test_file(loaded.file.name()))
                .map(|loaded| (loaded.file.full_span(), loaded.id))
                .collect(),
        }
    }

    // Types.

    /// `ty` with the alias at its top expanded, if this file sees through
    /// it.
    fn unfold(&self, ty: &Type) -> Option<Type> {
        let Type::Con(TyCon::Named(id), args) = ty else {
            return None;
        };
        let decl = self.checked.types.get(id)?;
        let DeclBody::Alias(body) = &decl.body else {
            return None;
        };
        (!decl.opaque || self.file == EVERY_FILE || self.sees_through(*id))
            .then(|| substitute(body, &decl.args_map(args)))
    }

    /// Whether this file sees what the `opaque` alias `id` stands for: that
    /// of its declaration does, and the test file of its module.
    fn sees_through(&self, id: DefId) -> bool {
        let home = self.home(id);
        let module = |file: u32| self.res.files.iter().find(|f| f.id == file).map(|f| f.def);
        home == self.file
            || self.tests.iter().any(|(_, test)| *test == self.file)
                && module(home).is_some_and(|tested| module(self.file) == Some(tested))
    }

    /// The file that sees through the `opaque` alias `id`: where it is
    /// declared, which for one in a test file is not its module's.
    fn home(&self, id: DefId) -> u32 {
        let def = self.res.def(id);
        let holds = |(within, _): &&(Span, u32)| {
            (def.span).is_some_and(|at| within.start <= at.start && at.end <= within.end)
        };
        (self.tests.iter().find(holds)).map_or(def.file, |(_, file)| *file)
    }

    /// `ty` with every alias at its top expanded.
    fn seen(&self, ty: &Type) -> Type {
        let mut ty = ty.clone();
        for _ in 0..DEPTH {
            match self.unfold(&ty) {
                Some(body) => ty = body,
                None => break,
            }
        }
        ty
    }

    fn same(&self, a: &Type, b: &Type) -> bool {
        self.fits(a, &[], b, &mut Map::new())
    }

    /// Whether `used` is `general` with a type in place of each variable of
    /// `vars`, the same one everywhere, which `map` gets.
    fn fits(&self, general: &Type, vars: &[TyVar], used: &Type, map: &mut Map) -> bool {
        self.fits_in(general, vars, used, map, DEPTH)
    }

    fn fits_in(
        &self,
        general: &Type,
        vars: &[TyVar],
        used: &Type,
        map: &mut Map,
        depth: u32,
    ) -> bool {
        match (general, used) {
            (Type::Var(v), _) if vars.contains(v) => match map.get(v).cloned() {
                Some(known) => self.fits_in(&known, &[], used, &mut Map::new(), depth),
                None => {
                    map.insert(*v, used.clone());
                    true
                }
            },
            (Type::Var(a), Type::Var(b)) => a == b,
            (Type::Con(a, xs), Type::Con(b, ys)) if a == b && xs.len() == ys.len() => (xs.iter())
                .zip(ys)
                .all(|(x, y)| self.fits_in(x, vars, y, map, depth)),
            (Type::Tuple(xs), Type::Tuple(ys)) if xs.len() == ys.len() => (xs.iter())
                .zip(ys)
                .all(|(x, y)| self.fits_in(x, vars, y, map, depth)),
            (Type::Fun(ps, r), Type::Fun(qs, s)) => match pair_params(ps, qs) {
                Some(pairs) => {
                    (pairs.into_iter()).all(|(p, q)| self.fits_in(p, vars, q, map, depth))
                        && self.fits_in(r, vars, s, map, depth)
                }
                None => false,
            },
            _ if depth == 0 => false,
            _ => match (self.unfold(general), self.unfold(used)) {
                (Some(general), _) => self.fits_in(&general, vars, used, map, depth - 1),
                (None, Some(used)) => self.fits_in(general, vars, &used, map, depth - 1),
                (None, None) => false,
            },
        }
    }

    /// [`Recheck::fits`] for the type `general` that an `impl` is for. An
    /// `opaque` alias has the `impl`s written for it, and what it stands for
    /// has its own, in its file too; only two types for one variable of the
    /// `impl` are one type where the file sees that they are.
    fn is_for(&self, general: &Type, vars: &[TyVar], used: &Type, map: &mut Map) -> bool {
        let mut all = |xs: &[Type], ys: &[Type]| {
            xs.len() == ys.len() && (xs.iter().zip(ys)).all(|(x, y)| self.is_for(x, vars, y, map))
        };
        match (general, used) {
            (Type::Var(v), _) if vars.contains(v) => match map.get(v).cloned() {
                Some(known) => self.same(&known, used),
                None => {
                    map.insert(*v, used.clone());
                    true
                }
            },
            (Type::Var(a), Type::Var(b)) => a == b,
            (Type::Con(a, xs), Type::Con(b, ys)) => a == b && all(xs, ys),
            (Type::Tuple(xs), Type::Tuple(ys)) => all(xs, ys),
            (Type::Fun(ps, r), Type::Fun(qs, s)) => {
                pair_params(ps, qs).is_some_and(|pairs| {
                    (pairs.into_iter()).all(|(p, q)| self.is_for(p, vars, q, map))
                }) && self.is_for(r, vars, s, map)
            }
            _ => false,
        }
    }

    fn show(&self, types: &[&Type]) -> Vec<String> {
        let name = |id: DefId| self.res.def(id).name.clone();
        let types: Vec<Type> = types.iter().map(|t| (*t).clone()).collect();
        Printer::new(&name)
            .with_names(self.checked.var_names.clone())
            .print_all(&types)
    }

    // Problems.

    fn report(&mut self, message: impl Into<String>, span: Span) {
        if self.out.len() < LIMIT {
            self.out.push(internal_error(message, span));
        }
    }

    /// Checks that `found`, the type of `what` at `span`, is `wanted`.
    fn agree(&mut self, what: &str, found: &Type, wanted: &Type, span: Span) {
        if !self.same(found, wanted) {
            let shown = self.show(&[found, wanted]);
            self.report(
                format!("{what} is `{}`, not `{}`", shown[0], shown[1]),
                span,
            );
        }
    }

    // Names in scope.

    /// The type of the name `id`.
    fn scheme(&self, id: DefId) -> Option<&'a Scheme> {
        (self.attribute.and_then(|record| record.names.get(&id)))
            .or_else(|| self.checked.def_types.get(&id))
    }

    /// The type recorded for the expression at `span`.
    fn type_of(&self, span: Span) -> Option<&'a Type> {
        match self.attribute {
            Some(record) => record.types.get(&span),
            None => self.checked.expr_types.get(&span),
        }
    }

    /// What the checker noted of the code here.
    fn notes(&self) -> &'a Notes {
        (self.attribute).map_or(&self.checked.notes, |record| &record.notes)
    }

    /// The variables free in the type of `id`: those it is not generic in.
    fn free(&self, id: DefId) -> Vec<TyVar> {
        let mut vars = Vec::new();
        if let Some(scheme) = self.scheme(id) {
            collect_vars(&scheme.ty, &mut vars);
            vars.retain(|v| !scheme.vars.contains(v));
        }
        vars
    }

    /// Runs `f` with what it adds to the names in scope taken back.
    fn scoped<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T {
        let around = self.around.len();
        let result = f(self);
        self.around.truncate(around);
        result
    }

    /// Runs `f` inside a binding that is generic in `vars`.
    fn generic<T>(
        &mut self,
        vars: &[TyVar],
        bounds: Vec<Bound>,
        having: Vec<Has>,
        f: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let (vars_before, bounds_before) = (self.quantified.len(), self.implements.len());
        let having_before = self.having.len();
        self.quantified.extend(vars);
        self.implements.extend(bounds);
        self.having.extend(having);
        let result = f(self);
        self.quantified.truncate(vars_before);
        self.implements.truncate(bounds_before);
        self.having.truncate(having_before);
        result
    }

    // Items.

    fn items(&mut self, items: &[Item]) {
        for item in items {
            // `'a` of one item says nothing of `'a` in the next.
            let (names, wheres) = (self.names.clone(), self.wheres.len());
            match &item.kind {
                ItemKind::Let(binding) => self.scoped(|r| r.let_(binding)),
                ItemKind::LetRec(bindings) => self.scoped(|r| r.let_rec(bindings)),
                ItemKind::Module { items, .. } => self.items(items),
                ItemKind::Impl {
                    trait_ref,
                    for_type,
                    bounds,
                    items,
                } => {
                    self.impl_(trait_ref, for_type, bounds);
                    self.items(items);
                }
                ItemKind::Derive(derive) => self.items(&derive.items),
                ItemKind::LetDecl {
                    name,
                    annotation,
                    bounds,
                } => self.let_decl(name, annotation, bounds),
                ItemKind::Type(item) => item.defs.iter().for_each(|def| self.type_def(def)),
                ItemKind::Trait { name, members, .. } => self.trait_(name, members),
                ItemKind::Open(_) | ItemKind::Include(_) => {}
            }
            self.names = names;
            self.wheres.truncate(wheres);
        }
    }

    /// Each operation of an `impl` has the trait's type for it, with the
    /// type the `impl` is for as `self` and its arguments as the trait's.
    fn impls(&mut self) {
        for record in &self.checked.impls {
            let Some(sig) = self.checked.traits.get(&record.trait_def) else {
                continue;
            };
            // One a derive gives is generic in the block's `self`, and in
            // what the block has for the trait's parameters.
            let mut map: Map = match record.self_var {
                Some(var) => Map::from([(sig.self_var, Type::Var(var))]),
                None => (sig.params.iter().copied())
                    .zip(record.args.iter().cloned())
                    .collect(),
            };
            if record.self_var.is_none() {
                map.insert(sig.self_var, record.for_type.clone());
            }
            for (member, operation) in &record.members {
                let Some((_, declared)) = sig.members.iter().find(|(id, _)| id == member) else {
                    continue;
                };
                let Some(scheme) = self.scheme(*operation) else {
                    continue;
                };
                self.file = self.res.def(*operation).file;
                let wanted = substitute(declared, &map);
                // It may do for more types than the trait asks, as the
                // functions of `Query.Table` do.
                let mut found = Map::new();
                let ok = match record.self_var {
                    Some(_) => self.fits(&wanted, &sig.params, &scheme.ty, &mut found),
                    None => self.fits(&scheme.ty, &scheme.vars, &wanted, &mut found),
                };
                if !ok {
                    let shown = self.show(&[&scheme.ty, &wanted]);
                    let name = &self.res.def(*operation).name;
                    self.report(
                        format!(
                            "`{name}` of this `impl` is `{}`, but its trait says `{}`",
                            shown[0], shown[1]
                        ),
                        record.span,
                    );
                }
            }
        }
    }

    // Bindings.

    /// The variables the names in `pattern` are generic in, and the traits
    /// those have.
    fn generic_in(&self, names: &[DefId]) -> (Vec<TyVar>, Vec<Bound>, Vec<Has>) {
        let mut vars = Vec::new();
        let mut bounds = Vec::new();
        let mut having = Vec::new();
        for id in names {
            if let Some(scheme) = self.scheme(*id) {
                vars.extend(scheme.vars.iter().copied());
                bounds.extend(
                    (scheme.declared.iter()).map(|(var, t, args)| (*var, *t, Some(args.clone()))),
                );
                having.extend(scheme.bounds.iter().map(|(var, has)| (*var, Some(*has))));
            }
        }
        (vars, bounds, having)
    }

    /// Checks that a binding of `value` may be generic in `vars`.
    fn may_be_generic(&mut self, vars: &[TyVar], constant: bool, span: Span) {
        if vars.is_empty() {
            return;
        }
        if !constant {
            let shown = self.show(&[&Type::Var(vars[0])]);
            self.report(
                format!(
                    "this is computed once, but its type is generic in `{}`",
                    shown[0]
                ),
                span,
            );
        }
        // A variable of a name around it is one type there, and so is one
        // that the binding around it is generic in: the trait of a name may
        // decide it, as `'a` of `Holder<'a>` (T100).
        if let Some(var) =
            (vars.iter()).find(|v| self.around.contains(v) || self.quantified.contains(v))
        {
            let shown = self.show(&[&Type::Var(*var)]);
            self.report(
                format!(
                    "this is generic in `{}`, which is one type in the code around it",
                    shown[0]
                ),
                span,
            );
        }
    }

    /// Checks that the generic value at `value`, which is made again at each
    /// use, reads no variable from outside it that may have changed since:
    /// `read` is how many reads there were before it.
    fn reads_nothing_that_changes(&mut self, read: usize, value: Span) {
        let outside = (self.read[read..].iter()).find(|id| {
            (self.res.def(**id).span)
                .is_some_and(|at| at.end <= value.start || value.end <= at.start)
        });
        if let Some(id) = outside {
            let name = &self.res.def(*id).name;
            let message = format!("this is generic, and reads `{name}`, which may change");
            self.report(message, value);
        }
    }

    fn let_(&mut self, binding: &Let) {
        let mut names = Vec::new();
        self.names_in(&binding.pattern, &mut names);
        let (mut vars, bounds, mut having) = self.generic_in(&names);
        let constant = !binding.mutable && is_constant(&binding.value);
        self.may_be_generic(&vars, constant, binding.pattern.span);
        let generic = !vars.is_empty();
        let read = self.read.len();
        // A value no name holds, as in `let _ = (a, b) => a + b`, is
        // generic too, though nothing can use it.
        if constant {
            if let Some(ty) = self.type_of(binding.value.span) {
                let mut open = Vec::new();
                collect_vars(ty, &mut open);
                open.retain(|v| !self.quantified.contains(v) && !vars.contains(v));
                having.extend(open.iter().map(|v| (*v, None)));
                vars.extend(open);
            }
        }
        self.generic(&vars, bounds, having, |r| {
            let ty = r.expr(&binding.value);
            if let Some(ty) = &ty {
                r.pattern(&binding.pattern, ty);
                if let Some(annotation) = &binding.annotation {
                    r.written("this", annotation, ty);
                }
                if binding.else_block.is_none() {
                    r.always_matches(&binding.pattern, ty);
                }
            }
        });
        if generic {
            self.reads_nothing_that_changes(read, binding.value.span);
        }
        if let Some(block) = &binding.else_block {
            self.expr(block);
        }
        for id in &names {
            self.says_all(*id, binding.pattern.span);
        }
        for id in names {
            let free = self.free(id);
            self.around.extend(free);
        }
    }

    fn let_rec(&mut self, bindings: &[RecBinding]) {
        let names: Vec<DefId> = (bindings.iter())
            .filter_map(|b| self.res.bindings.get(&b.name.span).copied())
            .collect();
        let (vars, bounds, having) = self.generic_in(&names);
        let constant = bindings.iter().all(|b| is_constant(&b.value));
        self.may_be_generic(&vars, constant, bindings[0].name.span);
        for id in &names {
            let free = self.free(*id);
            self.around.extend(free);
        }
        let generic = !vars.is_empty();
        self.generic(&vars, bounds, having, |r| {
            for binding in bindings {
                let read = r.read.len();
                let found = r.expr(&binding.value);
                if let Some(found) = found {
                    r.bound(&binding.name, &found);
                    if let Some(annotation) = &binding.annotation {
                        r.written(&format!("`{}`", binding.name.text), annotation, &found);
                    }
                }
                if generic {
                    r.reads_nothing_that_changes(read, binding.value.span);
                }
            }
        });
        for id in names {
            self.says_all(id, bindings[0].name.span);
        }
    }

    fn says_all(&mut self, id: DefId, span: Span) {
        if let Some(scheme) = self.scheme(id) {
            let name = self.res.def(id).name.clone();
            self.all_written(&name, scheme, span);
        }
    }

    /// Checks that the name bound at `name` has the type `ty`.
    fn bound(&mut self, name: &Name, ty: &Type) {
        let id = self.res.bindings.get(&name.span);
        match id.and_then(|id| self.scheme(*id)) {
            Some(scheme) => {
                let what = format!("`{}`", name.text);
                self.agree(&what, &scheme.ty, ty, name.span);
            }
            None => self.report(format!("`{}` has no type", name.text), name.span),
        }
    }

    // Patterns.

    /// The names `pattern` binds.
    fn names_in(&self, pattern: &Pattern, out: &mut Vec<DefId>) {
        let mut add = |name: &Name| {
            if let Some(id) = self.res.bindings.get(&name.span) {
                if !out.contains(id) {
                    out.push(*id);
                }
            }
        };
        match &pattern.kind {
            PatternKind::Var(name) => add(name),
            PatternKind::As { pattern, name } => {
                add(name);
                self.names_in(pattern, out);
            }
            PatternKind::Record(fields) => {
                for field in fields {
                    match &field.pattern {
                        Some(p) => self.names_in(p, out),
                        None => {
                            if let Some(id) = self.res.bindings.get(&field.name.span) {
                                out.push(*id);
                            }
                        }
                    }
                }
            }
            PatternKind::Tuple(parts) | PatternKind::Or(parts) => {
                parts.iter().for_each(|p| self.names_in(p, out));
            }
            PatternKind::Constructor { args, .. } => {
                (args.iter().flatten()).for_each(|p| self.names_in(p, out));
            }
            PatternKind::Array { elements, rest } => {
                elements.iter().for_each(|p| self.names_in(p, out));
                if let Some(rest) = rest {
                    self.names_in(rest, out);
                }
            }
            PatternKind::Wildcard
            | PatternKind::Unit
            | PatternKind::Literal(_)
            | PatternKind::Range { .. } => {}
        }
    }

    /// Adds the names of `pattern` to those in scope.
    fn enter(&mut self, pattern: &Pattern) {
        let mut names = Vec::new();
        self.names_in(pattern, &mut names);
        for id in names {
            let free = self.free(id);
            self.around.extend(free);
        }
    }

    /// Checks `pattern` against the type `ty` of what it matches.
    fn pattern(&mut self, pattern: &Pattern, ty: &Type) {
        let span = pattern.span;
        match &pattern.kind {
            PatternKind::Wildcard => {}
            PatternKind::Var(name) => self.bound(name, ty),
            PatternKind::Unit => self.agree("this pattern", &Type::unit(), ty, span),
            PatternKind::Literal(literal) => {
                self.agree("this pattern", &literal_type(literal), ty, span);
            }
            PatternKind::Range { start, end } => {
                self.agree("this pattern", &literal_type(start), ty, span);
                self.agree("this pattern", &literal_type(end), ty, span);
            }
            PatternKind::Constructor { path, args } => {
                self.constructor_pattern(path, args.as_deref(), ty, span);
            }
            PatternKind::Tuple(parts) => match self.seen(ty) {
                Type::Tuple(types) if types.len() == parts.len() => {
                    for (part, ty) in parts.iter().zip(&types) {
                        self.pattern(part, ty);
                    }
                }
                other => self.wrong_shape("a tuple pattern", &other, span),
            },
            PatternKind::Record(fields) => {
                let seen = self.seen(ty);
                for field in fields {
                    let Some(found) = self.field_type(&seen, &field.name.text) else {
                        self.wrong_shape(
                            &format!("the field `{}`", field.name.text),
                            &seen,
                            field.span,
                        );
                        continue;
                    };
                    match &field.pattern {
                        Some(p) => self.pattern(p, &found),
                        None => self.bound(&field.name, &found),
                    }
                }
            }
            PatternKind::Array { elements, rest } => match self.seen(ty) {
                Type::Con(TyCon::Array, args) => {
                    for e in elements {
                        self.pattern(e, &args[0]);
                    }
                    if let Some(rest) = rest {
                        self.pattern(rest, ty);
                    }
                }
                other => self.wrong_shape("an array pattern", &other, span),
            },
            PatternKind::Or(alternatives) => {
                for alternative in alternatives {
                    self.pattern(alternative, ty);
                }
            }
            PatternKind::As { pattern, name } => {
                self.pattern(pattern, ty);
                self.bound(name, ty);
            }
        }
    }

    fn wrong_shape(&mut self, what: &str, found: &Type, span: Span) {
        let shown = self.show(&[found]);
        self.report(format!("{what} on a value of type `{}`", shown[0]), span);
    }

    fn constructor_pattern(
        &mut self,
        path: &Path,
        args: Option<&[Pattern]>,
        ty: &Type,
        span: Span,
    ) {
        let scheme = (self.res.uses.get(&path.last().span)).and_then(|id| self.scheme(*id));
        let Some(scheme) = scheme else {
            return self.report("this constructor has no type", span);
        };
        let (params, whole) = match &scheme.ty {
            Type::Fun(params, ret) => (params.as_slice(), &**ret),
            other => (&[][..], other),
        };
        let mut map = Map::new();
        if !self.fits(whole, &scheme.vars, ty, &mut map) {
            let shown = self.show(&[whole, ty]);
            let message = format!("this pattern is of `{}`, not `{}`", shown[0], shown[1]);
            return self.report(message, span);
        }
        let types: Vec<Type> = params.iter().map(|p| substitute(&p.ty, &map)).collect();
        match args {
            // `Ok()` is `Ok(())` (D21.4).
            Some([]) if types.len() == 1 => {
                self.agree("this pattern", &Type::unit(), &types[0], span);
            }
            _ if args.map_or(0, <[Pattern]>::len) != types.len() => {
                self.report("this pattern has another number of values", span);
            }
            _ => {
                for (arg, ty) in args.unwrap_or_default().iter().zip(&types) {
                    self.pattern(arg, ty);
                }
            }
        }
    }

    // Records.

    fn declared(&self, ty: &Type) -> Option<(&'a TypeDecl, Map)> {
        let Type::Con(TyCon::Named(id), args) = ty else {
            return None;
        };
        let decl = self.checked.types.get(id)?;
        (decl.params.len() == args.len()).then(|| (decl, decl.args_map(args)))
    }

    /// The type that reading the field `name` of a value of type `ty`
    /// gives.
    fn field_type(&self, ty: &Type, name: &str) -> Option<Type> {
        let (decl, map) = self.declared(ty)?;
        let DeclBody::Record(fields) = &decl.body else {
            return None;
        };
        let field = fields.iter().find(|f| f.name == name)?;
        let ty = substitute(&field.ty, &map);
        Some(if field.optional { option(ty) } else { ty })
    }

    fn record(&mut self, ty: &Type, spread: Option<&Expr>, fields: &[RecordField], span: Span) {
        if let Some(spread) = spread {
            if let Some(found) = self.expr(spread) {
                self.agree("what this record is built from", &found, ty, spread.span);
            }
        }
        let found: Vec<Option<Type>> = (fields.iter())
            .map(|field| match &field.value {
                Some(value) => self.expr(value),
                None => self.name_at(&field.name, field.name.span),
            })
            .collect();
        let seen = self.seen(ty);
        let Some((decl, map)) = self.declared(&seen) else {
            return self.wrong_shape("a record", &seen, span);
        };
        let DeclBody::Record(declared) = &decl.body else {
            return self.wrong_shape("a record", &seen, span);
        };
        for (field, found) in fields.iter().zip(found) {
            let Some(wanted) = declared.iter().find(|f| f.name == field.name.text) else {
                self.wrong_shape(
                    &format!("the field `{}`", field.name.text),
                    &seen,
                    field.span,
                );
                continue;
            };
            let ty = substitute(&wanted.ty, &map);
            // `age: 54` stores `Some(54)`; `age: ?x` passes an option.
            let ty = if field.optional { option(ty) } else { ty };
            if let Some(found) = found {
                self.agree("the value of this field", &found, &ty, field.span);
            }
        }
        let missing = (declared.iter())
            .find(|f| !f.optional && !fields.iter().any(|given| given.name.text == f.name));
        if let (None, Some(missing)) = (spread, missing) {
            self.report(format!("`{}` has no value here", missing.name), span);
        }
    }

    // Traits.

    /// Checks that `ty` has the trait `t` with the arguments `args`, whose
    /// variables `open` nothing has decided yet, and gives what is missing.
    fn implements(
        &self,
        ty: &Type,
        t: DefId,
        args: &[Type],
        open: &[TyVar],
        asked: &mut Asked,
    ) -> Result<(), Lacking> {
        let lacks = || Err(self.lacking(ty, t));
        if let Type::Var(var) = ty {
            let known = (self.implements.iter())
                .filter(|(v, of, _)| v == var && *of == t)
                .any(|(_, _, known)| match known {
                    Some(known) => {
                        let mut map = Map::new();
                        (args.iter().zip(known)).all(|(a, k)| self.fits(a, open, k, &mut map))
                    }
                    None => true,
                });
            return if known || self.unknown(*var) {
                Ok(())
            } else {
                lacks()
            };
        }
        if too_large(ty) || !(asked.declared).insert((ty.clone(), t, args.to_vec())) {
            return Ok(());
        }
        let mut found = None;
        (self.checked.impls.iter()).any(|record| {
            let mut vars = Vec::new();
            collect_vars(&record.for_type, &mut vars);
            let mut map = Map::new();
            if record.trait_def != t || !self.is_for(&record.for_type, &vars, ty, &mut map) {
                return false;
            }
            let mut decided = Map::new();
            let mut all = map.clone();
            let fits = (args.iter().zip(&record.args)).all(|(wanted, given)| {
                // A variable of the `impl` that only its trait's
                // arguments have is any type with what its `where` asks.
                let given = substitute(given, &map);
                let mut rest = Vec::new();
                collect_vars(&given, &mut rest);
                rest.retain(|v| !self.quantified.contains(v));
                self.fits(wanted, open, &given, &mut decided)
                    || self.fits(&given, &rest, wanted, &mut all)
            });
            if fits {
                found = Some(self.conditions(record, &all, asked));
            }
            fits
        });
        found.unwrap_or_else(lacks)
    }

    /// The type `used` of a use of a value with the type `scheme`, at
    /// `span`: the same type, with one type in place of each variable the
    /// value is generic in, which has the traits the variable needs.
    fn instance(&mut self, scheme: &Scheme, used: &Type, name: &str, span: Span) {
        let mut map = Map::new();
        if !self.fits(&scheme.ty, &scheme.vars, used, &mut map) {
            let shown = self.show(&[used, &scheme.ty]);
            let message = format!(
                "`{name}` is used as `{}`, but it is `{}`",
                shown[0], shown[1]
            );
            return self.report(message, span);
        }
        let open: Vec<TyVar> = (scheme.vars.iter().copied())
            .filter(|v| !map.contains_key(v))
            .collect();
        for (var, t, args) in &scheme.declared {
            let Some(ty) = map.get(var) else {
                continue;
            };
            let args: Vec<Type> = args.iter().map(|a| substitute(a, &map)).collect();
            let asked = &mut Asked::default();
            if let Err(lacking) = self.implements(ty, *t, &args, &open, asked) {
                let shown = self.show(&args.iter().collect::<Vec<_>>());
                let trait_name = &self.res.def(*t).name;
                let wanted = match &shown[..] {
                    [] => trait_name.clone(),
                    args => format!("{trait_name}<{}>", args.join(", ")),
                };
                let ty = ty.clone();
                self.report_lacking(&format!("`{name}`"), &ty, &wanted, &lacking, span);
            }
        }
        for (var, traits) in &scheme.bounds {
            if let Some(ty) = map.get(var) {
                for t in traits.minimal() {
                    self.needs(&format!("`{name}`"), ty, t, span);
                }
            }
        }
    }

    /// The type of the name `name`, whose type is recorded at `at`.
    fn name_at(&mut self, name: &Name, at: Span) -> Option<Type> {
        let used = self.recorded(at)?;
        if let Some(id) = self.res.uses.get(&name.span) {
            let kind = &self.res.def(*id).kind;
            if matches!(kind, crate::DefKind::Value { mutable: true, .. }) {
                self.read.push(*id);
            }
        }
        match (self.res.uses.get(&name.span)).and_then(|id| self.scheme(*id)) {
            Some(scheme) => self.instance(scheme, &used, &name.text, at),
            None => self.report(format!("`{}` has no type", name.text), at),
        }
        Some(used)
    }

    // Expressions.

    /// The type recorded for the code at `span`, whose variables must be
    /// those of the bindings around it.
    fn recorded(&mut self, span: Span) -> Option<Type> {
        let Some(ty) = self.type_of(span) else {
            self.report("this has no type", span);
            return None;
        };
        if holds_error(ty) {
            self.report("the type of this is not known", span);
            return None;
        }
        let mut vars = Vec::new();
        collect_vars(ty, &mut vars);
        if vars.iter().any(|v| !self.quantified.contains(v)) {
            let shown = self.show(&[ty]);
            self.report(
                format!("`{}` has a variable that nothing here declares", shown[0]),
                span,
            );
        }
        Some(ty.clone())
    }

    fn expr(&mut self, expr: &Expr) -> Option<Type> {
        self.expr_at(expr, false)
    }

    /// Checks `expr`, which has the type `wanted`.
    fn expr_as(&mut self, what: &str, expr: &Expr, wanted: &Type) {
        if let Some(found) = self.expr(expr) {
            self.agree(what, &found, wanted, expr.span);
        }
    }

    /// Checks `expr` and what it holds, and gives its type. `place` says
    /// it is changed: `xs[i]` is then the element, not an `option` (D343).
    fn expr_at(&mut self, expr: &Expr, place: bool) -> Option<Type> {
        let span = expr.span;
        let ty = self.recorded(span);
        // What it holds is checked even when its own type is missing.
        let known = ty.clone().unwrap_or(Type::Error);
        let whole = |r: &mut Self, found: &Type| {
            if ty.is_some() {
                r.agree("this", &known, found, span);
            }
        };
        match &expr.kind {
            ExprKind::Int { suffix, .. } => whole(self, &int_type(*suffix)),
            ExprKind::Float { suffix, .. } => whole(self, &float_type(*suffix)),
            ExprKind::String(_) => whole(self, &Type::con(TyCon::String)),
            ExprKind::Template(parts) => {
                for part in parts {
                    if let TemplatePart::Expr(e) = part {
                        if let Some(ty) = self.expr(e) {
                            self.needs("`${}`", &ty, Trait::Show, e.span);
                        }
                    }
                }
                whole(self, &Type::con(TyCon::String));
            }
            ExprKind::Char(_) => whole(self, &Type::con(TyCon::Char)),
            ExprKind::Bool(_) => whole(self, &Type::bool()),
            ExprKind::Unit => whole(self, &Type::unit()),
            ExprKind::Var(path) | ExprKind::Constructor(path) => {
                self.name_at(path.last(), span);
                if let Some(name) = self.tied(expr).filter(|_| !self.called.contains(&span)) {
                    match (name, &known) {
                        // The type of a client is all that ties it.
                        ("client", Type::Fun(_, client)) => self.tie(name, &[], client, span),
                        _ => self.report(format!("nothing ties the types of `{name}` here"), span),
                    }
                }
            }
            ExprKind::Block(stmts) => {
                if stmts.is_empty() && self.notes().empty_records.contains(&span) {
                    self.record(&known, None, &[], span);
                } else if let Some(found) = self.block(stmts) {
                    whole(self, &found);
                }
            }
            ExprKind::Record { spread, fields } => {
                self.record(&known, spread.as_deref(), fields, span);
            }
            ExprKind::Tuple(elements) => {
                let types: Option<Vec<Type>> = (elements.iter())
                    .map(|e| self.expr(e))
                    .collect::<Vec<_>>()
                    .into_iter()
                    .collect();
                if let Some(types) = types {
                    whole(self, &Type::Tuple(types));
                }
            }
            ExprKind::Array(elements) => {
                for e in elements {
                    if let Some(found) = self.expr(e) {
                        whole(self, &array(found));
                    }
                }
                if !matches!(self.seen(&known), Type::Con(TyCon::Array, _)) {
                    self.wrong_shape("an array", &known, span);
                }
            }
            ExprKind::Function(function) => self.function(function, &known, span),
            ExprKind::Call { callee, args } => {
                match self.checked.derive_calls.get(&span) {
                    Some(call) => self.derive_call(call, &known, None, args, span),
                    None => self.call(callee, None, args, &known, span),
                };
            }
            ExprKind::Pipe { value, func, args } => {
                let args = args.as_deref().unwrap_or_default();
                match self.checked.derive_calls.get(&span) {
                    Some(call) => self.derive_call(call, &known, Some(value), args, span),
                    None => self.call(func, Some(value), args, &known, span),
                }
            }
            ExprKind::Field { value, name } => self.field(value, name, place, &known, span),
            ExprKind::Index { value, index } => {
                let value_ty = self.expr_at(value, place);
                self.expr_as("an index", index, &Type::con(TyCon::Int));
                match value_ty.map(|ty| self.seen(&ty)) {
                    Some(Type::Con(TyCon::Array, args)) if place => whole(self, &args[0]),
                    Some(Type::Con(TyCon::Array, args)) => whole(self, &option(args[0].clone())),
                    Some(other) => self.wrong_shape("an index", &other, span),
                    None => {}
                }
            }
            ExprKind::Unary { op, operand } => match op {
                UnaryOp::Neg => {
                    self.expr_as("this number", operand, &known);
                    if ty.is_some() {
                        self.needs("`-`", &known, Trait::Num, span);
                    }
                }
                UnaryOp::Not => {
                    self.expr_as("the operand of `!`", operand, &Type::bool());
                    whole(self, &Type::bool());
                }
            },
            ExprKind::Binary { op, lhs, rhs, .. } => self.binary(*op, lhs, rhs, &known, span),
            ExprKind::Assign { target, value } => {
                let target_ty = self.expr_at(target, true);
                if let Some(target_ty) = target_ty {
                    self.expr_as("what is assigned here", value, &target_ty);
                }
                whole(self, &Type::unit());
            }
            ExprKind::If {
                cond,
                then_block,
                else_branch,
            } => {
                self.expr_as("a condition", cond, &Type::bool());
                self.expr_as("this branch", then_block, &known);
                match else_branch {
                    Some(branch) => self.expr_as("this branch", branch, &known),
                    None => whole(self, &Type::unit()),
                }
            }
            ExprKind::Switch { value, arms } => {
                let value_ty = self.expr(value);
                self.arms(arms, value_ty.as_ref(), &known, value.span);
            }
            ExprKind::TryCatch { value, arms } => {
                let error = self.result(value, &known);
                self.arms(arms, error.as_ref(), &known, value.span);
            }
            ExprKind::Try(value) => {
                let error = self.result(value, &known);
                let returned = self.returns.last().map(|ret| self.seen(ret));
                match (error, returned) {
                    (Some(error), Some(Type::Con(TyCon::Result, args))) => {
                        if !self.converts(&error, &args[1], span) {
                            let shown = self.show(&[&error, &args[1]]);
                            self.report(
                                format!("`{}` does not become `{}`", shown[0], shown[1]),
                                span,
                            );
                        }
                    }
                    (Some(_), _) => self.report("`try` where no `result` is returned", span),
                    (None, _) => {}
                }
            }
            ExprKind::For {
                pattern,
                iter,
                body,
            } => {
                let element = match iter {
                    ForIter::Range { start, end, .. } => {
                        let ty = self.expr(start);
                        if let Some(ty) = &ty {
                            self.expr_as("the end of this range", end, ty);
                            self.needs("a range", ty, Trait::Integer, start.span);
                        }
                        ty
                    }
                    ForIter::Each(items) => match self.expr(items) {
                        Some(ty) => {
                            let element = self.element(&ty);
                            if element.is_none() {
                                self.wrong_shape("a loop", &ty, items.span);
                            }
                            element
                        }
                        None => None,
                    },
                };
                self.scoped(|r| {
                    if let Some(element) = &element {
                        r.pattern(pattern, element);
                        r.always_matches(pattern, element);
                    }
                    r.enter(pattern);
                    r.expr(body);
                });
                whole(self, &Type::unit());
            }
            ExprKind::While { cond, body } => {
                self.expr_as("a condition", cond, &Type::bool());
                self.expr(body);
                whole(self, &Type::unit());
            }
            ExprKind::Return(value) => {
                let Some(ret) = self.returns.last().cloned() else {
                    self.report("`return` outside a function", span);
                    return ty;
                };
                match value {
                    Some(value) => self.expr_as("what is returned", value, &ret),
                    None => self.agree("what is returned", &Type::unit(), &ret, span),
                }
            }
            ExprKind::Break | ExprKind::Continue => {}
        }
        ty
    }

    /// The type of a block: that of its last statement.
    fn block(&mut self, stmts: &[Stmt]) -> Option<Type> {
        self.scoped(|r| {
            let mut ty = Some(Type::unit());
            for stmt in stmts {
                ty = Some(Type::unit());
                match &stmt.kind {
                    StmtKind::Let(binding) => r.let_(binding),
                    StmtKind::LetRec(bindings) => r.let_rec(bindings),
                    StmtKind::Open(_) => {}
                    StmtKind::Expr(e) => ty = r.expr(e),
                }
            }
            ty
        })
    }

    fn arms(&mut self, arms: &[Arm], value: Option<&Type>, whole: &Type, span: Span) {
        if let Some(value) = value {
            self.takes_each(arms, value, span);
        }
        for arm in arms {
            self.scoped(|r| {
                if let Some(value) = value {
                    r.pattern(&arm.pattern, value);
                }
                r.enter(&arm.pattern);
                if let Some(guard) = &arm.guard {
                    r.expr_as("a guard", guard, &Type::bool());
                }
                r.expr_as("this case", &arm.body, whole);
            });
        }
    }

    /// Checks `value`, a `result` whose `Ok` holds `ok`, and gives the type
    /// of its error.
    fn result(&mut self, value: &Expr, ok: &Type) -> Option<Type> {
        let ty = self.expr(value)?;
        match self.seen(&ty) {
            Type::Con(TyCon::Result, args) => {
                self.agree("the `Ok` value here", &args[0], ok, value.span);
                Some(args[1].clone())
            }
            other => {
                self.wrong_shape("`try`", &other, value.span);
                None
            }
        }
    }

    /// Whether the `try` at `span` turns an error `from` into `to` (D16),
    /// the way the checker chose.
    fn converts(&self, from: &Type, to: &Type, span: Span) -> bool {
        match self.notes().conversions.get(&span) {
            Some(Conversion::Same) => self.same(from, to),
            // Any error that can be shown becomes an `Error.t`.
            Some(Conversion::Show) => {
                matches!(to, Type::Con(TyCon::Named(id), _) if Some(*id) == self.res.error_type)
                    && self.has(from, Trait::Show, &mut Asked::default()).is_ok()
            }
            Some(Conversion::Impl(at)) => self.checked.impls.get(*at).is_some_and(|record| {
                let mut vars = Vec::new();
                collect_vars(&record.for_type, &mut vars);
                collect_vars(&record.args[0], &mut vars);
                let mut map = Map::new();
                self.is_stdlib(record.trait_def)
                    && self.res.def(record.trait_def).name == "From"
                    && self.fits(&record.for_type, &vars, to, &mut map)
                    && self.fits(&record.args[0], &vars, from, &mut map)
                    && (self.conditions(record, &map, &mut Asked::default())).is_ok()
            }),
            None => false,
        }
    }

    /// What `for` gives of a value of type `ty`, one by one.
    fn element(&self, ty: &Type) -> Option<Type> {
        if let Type::Con(TyCon::Named(id), args) = ty {
            if self.is_core(*id, "Channel", "receiver") {
                return args.first().cloned();
            }
            let iterable = || {
                (self.checked.impls.iter()).filter(|record| {
                    self.res.def(record.trait_def).name == "Iterable"
                        && self.is_stdlib(record.trait_def)
                })
            };
            // One for the type itself goes before one for what an `opaque`
            // alias in it stands for.
            let exact = |r: &&ImplRecord| covers(&r.for_type, ty, &mut HashMap::new());
            for record in iterable().filter(exact).chain(iterable()) {
                let mut vars = Vec::new();
                collect_vars(&record.for_type, &mut vars);
                let mut map = Map::new();
                if self.fits(&record.for_type, &vars, ty, &mut map)
                    && self.conditions(record, &map, &mut Asked::default()).is_ok()
                {
                    return record.args.first().map(|a| substitute(a, &map));
                }
            }
        }
        match ty {
            Type::Con(TyCon::Array, args) => args.first().cloned(),
            _ => self.element(&self.unfold(ty)?),
        }
    }

    fn is_stdlib(&self, id: DefId) -> bool {
        self.res.stdlib_files.contains(&self.res.def(id).file)
    }

    /// Whether `id` is `name` of the module `module` of the stdlib.
    fn is_core(&self, id: DefId, module: &str, name: &str) -> bool {
        let def = self.res.def(id);
        def.name == name
            && self.is_stdlib(id)
            && (self.res.file_modules.get(def.file as usize)).is_some_and(|m| m == module)
    }

    fn binary(&mut self, op: BinaryOp, lhs: &Expr, rhs: &Expr, known: &Type, span: Span) {
        match op {
            BinaryOp::And | BinaryOp::Or => {
                self.expr_as("this side", lhs, &Type::bool());
                self.expr_as("this side", rhs, &Type::bool());
                self.agree("this", known, &Type::bool(), span);
            }
            BinaryOp::Coalesce => {
                self.expr_as("this side", lhs, &option(known.clone()));
                self.expr_as("this side", rhs, known);
            }
            _ if op.is_comparison() => {
                if let Some(ty) = self.expr(lhs) {
                    self.expr_as("this side", rhs, &ty);
                    let t = match op {
                        BinaryOp::Eq | BinaryOp::NotEq => Trait::Eq,
                        _ => Trait::Ord,
                    };
                    self.needs(&format!("`{}`", op.as_str()), &ty, t, span);
                }
                self.agree("this", known, &Type::bool(), span);
            }
            _ => {
                self.expr_as("this side", lhs, known);
                self.expr_as("this side", rhs, known);
                let t = match op {
                    BinaryOp::WrappingAdd | BinaryOp::WrappingSub | BinaryOp::WrappingMul => {
                        Trait::Integer
                    }
                    _ => Trait::Num,
                };
                if *known != Type::Error {
                    self.needs(&format!("`{}`", op.as_str()), known, t, span);
                }
            }
        }
    }

    /// `value.name`, which has the type `known`.
    fn field(&mut self, value: &Expr, name: &Name, place: bool, known: &Type, span: Span) {
        // `self.name` and `f.attrs.x` in a derive, which are no fields.
        if self.checked.derive_names.contains_key(&span) {
            return self.agree("this", known, &Type::con(TyCon::String), span);
        }
        if let Some(read) = self.checked.derive_attr_reads.get(&span) {
            return self.attribute_read(read, known, span);
        }
        let Some(ty) = self.expr_at(value, place) else {
            return;
        };
        let seen = self.seen(&ty);
        // `f.type`, the type of the field a derive has at hand.
        let witness = match &seen {
            Type::Con(TyCon::Named(id), args) if name.text == "type" => {
                if self.is_core(*id, "Fields", "field") {
                    args.get(1).cloned()
                } else if self.is_core(*id, "Fields", "slot") {
                    args.first().cloned()
                } else {
                    None
                }
            }
            _ => None,
        };
        if let Some(witness) = witness {
            let ok = matches!(known, Type::Con(TyCon::Named(id), args)
                if self.is_core(*id, "Type", "t") && args.len() == 1
                    && self.same(&args[0], &witness));
            if !ok {
                self.wrong_shape("the type of a field", known, span);
            }
            return;
        }
        match self.field_type(&seen, &name.text) {
            Some(found) => self.agree("this field", known, &found, span),
            None => self.wrong_shape(&format!("the field `{}`", name.text), &seen, span),
        }
    }

    // Functions and calls.

    fn function(&mut self, function: &Function, known: &Type, span: Span) {
        let Type::Fun(types, ret) = self.seen(known) else {
            return self.wrong_shape("a function", known, span);
        };
        if types.len() != function.params.len() {
            return self.report("this function has another number of parameters", span);
        }
        self.wheres(&function.bounds);
        self.scoped(|r| {
            for (param, ty) in function.params.iter().zip(&types) {
                match &param.kind {
                    ParamKind::Positional {
                        pattern,
                        annotation,
                        ..
                    } => {
                        if let Some(annotation) = annotation {
                            r.written("this parameter", annotation, &ty.ty);
                        }
                        if ty.label.is_some() {
                            r.report("this parameter has a label in its type", param.span);
                        }
                        r.pattern(pattern, &ty.ty);
                        r.always_matches(pattern, &ty.ty);
                        r.enter(pattern);
                    }
                    ParamKind::Labeled {
                        label,
                        default,
                        annotation,
                    } => {
                        if ty.label.as_ref() != Some(&label.text)
                            || ty.optional != default.is_some()
                        {
                            r.report("this parameter is another one in its type", param.span);
                        }
                        let inside = match default {
                            // Inside, a `=?` parameter is an `option`.
                            Some(ParamDefault::Optional) => option(ty.ty.clone()),
                            Some(ParamDefault::Value(value)) => {
                                r.expr_as("this default", value, &ty.ty);
                                ty.ty.clone()
                            }
                            None => ty.ty.clone(),
                        };
                        r.bound(label, &inside);
                        if let Some(annotation) = annotation {
                            r.written("this parameter", annotation, &inside);
                        }
                        if let Some(id) = r.res.bindings.get(&label.span) {
                            let free = r.free(*id);
                            r.around.extend(free);
                        }
                    }
                }
            }
            if let Some(annotation) = &function.return_type {
                r.written("the result", annotation, &ret);
            }
            r.returns.push((*ret).clone());
            r.expr_as("what this function gives", &function.body, &ret);
            r.returns.pop();
        });
    }

    /// `callee(args)`, or `first->callee(args)`, which has the type
    /// `known`.
    fn call(
        &mut self,
        callee: &Expr,
        first: Option<&Expr>,
        args: &[Arg],
        known: &Type,
        span: Span,
    ) {
        let hole = args.iter().any(|a| matches!(a.kind, ArgKind::Placeholder));
        let partial = args.iter().any(|a| matches!(a.kind, ArgKind::Partial));
        // `x->f(_)` is `f(x)`.
        let holes = (args.iter()).filter(|a| matches!(a.kind, ArgKind::Placeholder));
        let whole = !partial && holes.count() <= usize::from(first.is_some());
        let tied = self.tied(callee).filter(|_| whole);
        if tied.is_some() {
            self.called.insert(callee.span);
        }
        let callee_ty = self.expr(callee);
        let used = match &callee.kind {
            ExprKind::Var(path) => self.res.uses.get(&path.last().span).copied(),
            _ => None,
        };
        // The arguments a stdlib function changes are places (D9).
        let places = used.and_then(|id| self.res.inout.get(&id));
        let is_place = |index: usize| places.is_some_and(|p| p.contains(&index));
        // The tables of a schema each have their own row (D140).
        let schema = used.is_some_and(|id| {
            self.is_core(id, "Postgres", "schema") || self.is_core(id, "Sqlite", "schema")
        });

        // The positional arguments in order; `None` for `_`.
        let mut slots: Vec<Option<(Type, Span)>> = Vec::new();
        let mut complete = true;
        let mut piped = first;
        let mut give = |r: &mut Self, slots: &mut Vec<Option<(Type, Span)>>, value: &Expr| {
            let found = if schema && slots.len() == 1 {
                r.tables(value)
            } else {
                r.expr_at(value, is_place(slots.len()))
            };
            match found {
                Some(ty) => slots.push(Some((ty, value.span))),
                None => {
                    complete = false;
                    slots.push(None);
                }
            }
        };
        if !hole {
            if let Some(value) = piped.take() {
                give(self, &mut slots, value);
            }
        }
        for arg in args {
            match &arg.kind {
                ArgKind::Positional(value) => give(self, &mut slots, value),
                ArgKind::Placeholder => match piped.take() {
                    Some(value) => give(self, &mut slots, value),
                    None => slots.push(None),
                },
                ArgKind::Labeled { .. } | ArgKind::Partial => {}
            }
        }
        let mut labeled: Vec<(&str, Type, Span)> = Vec::new();
        for arg in args {
            if let ArgKind::Labeled { label, value } = &arg.kind {
                let found = match value {
                    Some(value) => self.expr(value),
                    None => self.name_at(label, label.span),
                };
                match found {
                    Some(ty) => labeled.push((&label.text, ty, arg.span)),
                    None => complete = false,
                }
            }
        }
        // Something in it was reported already.
        let Some(callee_ty) = callee_ty.filter(|_| complete) else {
            return;
        };

        let Type::Fun(params, ret) = self.seen(&callee_ty) else {
            return self.wrong_shape("a call", &callee_ty, callee.span);
        };
        // `Ok()` is `Ok(())` (D21.4).
        if slots.is_empty()
            && labeled.is_empty()
            && !partial
            && matches!(callee.kind, ExprKind::Constructor(_))
            && params.len() == 1
        {
            slots.push(Some((Type::unit(), span)));
        }
        let by_place: Vec<&Param> = positional(&params).collect();
        if slots.len() > by_place.len() {
            return self.report("this call has too many arguments", span);
        }
        let mut open: Vec<Param> = Vec::new();
        for (slot, param) in slots.iter().zip(&by_place) {
            match slot {
                Some((ty, at)) => self.agree("this argument", ty, &param.ty, *at),
                None => open.push(Param::positional(param.ty.clone())),
            }
        }
        for (label, ty, at) in &labeled {
            match params.iter().find(|p| p.label.as_deref() == Some(*label)) {
                Some(param) => self.agree("this argument", ty, &param.ty, *at),
                None => self.report(format!("the function has no `~{label}`"), *at),
            }
        }
        let mut index = 0;
        let missing: Vec<Param> = (params.iter())
            .filter(|p| match &p.label {
                None => {
                    index += 1;
                    index > slots.len()
                }
                Some(label) => !labeled.iter().any(|(given, _, _)| given == label),
            })
            .cloned()
            .collect();
        let result = if partial {
            Type::Fun(missing, ret)
        } else {
            if missing.iter().any(|p| !p.optional) {
                self.report("this call leaves out an argument", span);
            }
            if open.is_empty() {
                *ret
            } else {
                Type::Fun(open, ret)
            }
        };
        self.agree("the result of this call", known, &result, span);
        if let Some(name) = tied {
            let given: Vec<&Type> = slots.iter().flatten().map(|(ty, _)| ty).collect();
            self.tie(name, &given, known, span);
        }
    }

    /// `[users, orders]` given to `Postgres.schema`: an array of the first
    /// one's type, whatever the others are.
    fn tables(&mut self, value: &Expr) -> Option<Type> {
        match &value.kind {
            ExprKind::Array(items) => {
                for item in items {
                    self.expr(item);
                }
                self.recorded(value.span)
            }
            _ => self.expr(value),
        }
    }

    // Derives.

    /// A call of an intrinsic of `Fields` or `Constructors` (D329), of the
    /// type `known`.
    fn derive_call(
        &mut self,
        call: &DeriveCall,
        known: &Type,
        piped: Option<&Expr>,
        args: &[Arg],
        span: Span,
    ) {
        let itself = Type::Var(call.self_var);
        let mut given: Vec<&Expr> = piped.into_iter().collect();
        let mut optional = None;
        for arg in args {
            match &arg.kind {
                ArgKind::Positional(value) => given.push(value),
                ArgKind::Labeled { value, .. } => optional = value.as_ref(),
                ArgKind::Placeholder | ArgKind::Partial => {}
            }
        }
        let mut rest = given.into_iter();
        let fields = !call.intrinsic.on_constructors();
        if fields && call.on.is_some() {
            if let Some(c) = rest.next() {
                self.expr(c);
            }
        } else if call.intrinsic.reads() || call.intrinsic == Intrinsic::Match {
            if let Some(value) = rest.next() {
                self.expr_as("what a derive reads", value, &itself);
            }
        } else if call.intrinsic == Intrinsic::Find {
            if let Some(name) = rest.next() {
                self.expr_as("a constructor's name", name, &Type::con(TyCon::String));
            }
        }
        if call.intrinsic == Intrinsic::Fold {
            if let Some(init) = rest.next() {
                self.expr_as("what a fold starts with", init, known);
            }
        }
        // What the functions give, for every field or constructor.
        let out = match (call.intrinsic, known) {
            (Intrinsic::Map | Intrinsic::List | Intrinsic::Each, Type::Con(TyCon::Array, a)) => {
                a[0].clone()
            }
            (Intrinsic::Fold | Intrinsic::Match, _) => known.clone(),
            (Intrinsic::Find, Type::Con(TyCon::Option, a)) => a[0].clone(),
            (Intrinsic::Build, _) => {
                self.agree("what a derive builds", known, &itself, span);
                itself.clone()
            }
            (Intrinsic::TryBuild, Type::Con(TyCon::Result, a)) => {
                self.agree("what a derive builds", &a[0], &itself, span);
                a[1].clone()
            }
            _ => return self.wrong_shape("a derive's call", known, span),
        };
        let each = rest.next();
        if !fields {
            if let Some(function) = each {
                self.constructor_function(function, &out);
            }
            return;
        }
        for (function, var, is_optional) in
            [(each, call.each, false), (optional, call.optional, true)]
        {
            if let (Some(function), Some((_, var))) = (function, var) {
                self.field_function(call, function, var, is_optional, &out);
            }
        }
    }

    /// The variables of `scheme`, an attribute's type, that the place it is
    /// written on decides: the derive's `self`, and its `'field`. Any other
    /// is chosen by each use.
    fn place_var(&self, scheme: &Scheme, name: &str) -> Option<TyVar> {
        (scheme.vars.iter().copied())
            .find(|v| self.checked.var_names.get(v).is_some_and(|n| n == name))
    }

    /// `f.attrs.x` in a derive, of the type `known`: an `option` of what
    /// the attribute gives, in the types this place knows.
    fn attribute_read(&mut self, read: &AttrRead, known: &Type, span: Span) {
        let Some(scheme) = self.scheme(read.attr) else {
            return self.report("this attribute has no type", span);
        };
        let itself = Type::Var(read.self_var);
        // The type of the field at hand; on the type, the type itself.
        let field = match read.of.and_then(|id| self.scheme(id)).map(|s| &s.ty) {
            None => Some(itself.clone()),
            Some(Type::Con(TyCon::Named(id), args)) if self.is_core(*id, "Fields", "field") => {
                args.get(1).cloned()
            }
            Some(Type::Con(TyCon::Named(id), args)) if self.is_core(*id, "Fields", "slot") => {
                args.first().cloned()
            }
            Some(_) => None,
        };
        let gives = match &scheme.ty {
            Type::Fun(_, ret) => ret,
            other => other,
        };
        let mut found = false;
        for whole in [false, true] {
            let mut map = Map::new();
            if let Some(var) = self.place_var(scheme, "self") {
                map.insert(var, itself.clone());
            }
            if let (Some(var), Some(field)) = (self.place_var(scheme, "'field"), &field) {
                let field = field.clone();
                map.insert(var, if whole { option(field) } else { field });
            }
            found |= self.same(&option(substitute(gives, &map)), known);
        }
        if !found {
            let shown = self.show(&[known, gives]);
            self.report(
                format!(
                    "this is read as `{}`, but the attribute gives `{}`",
                    shown[0], shown[1]
                ),
                span,
            );
        }
    }

    /// Each attribute of a derive written on a type is a call: its
    /// arguments have the types of its parameters, at that place.
    fn attributes(&mut self) {
        for (type_def, records) in &self.checked.derive_attrs {
            for record in records {
                self.file = self.res.file_at(record.span);
                self.attribute = Some(record);
                let having = record.params.iter().map(|v| (*v, None)).collect();
                self.generic(&record.params, Vec::new(), having, |r| {
                    r.attribute_use(*type_def, record);
                });
                self.attribute = None;
            }
        }
    }

    fn attribute_use(&mut self, type_def: DefId, record: &AttrRecord) {
        let (span, checked) = (record.span, self.checked);
        let Some(scheme) = checked.def_types.get(&record.attr) else {
            return self.report("this attribute has no type", span);
        };
        let mut map = Map::new();
        if !self.fits(&scheme.ty, &scheme.vars, &record.ty, &mut map) {
            let shown = self.show(&[&record.ty, &scheme.ty]);
            let message = format!(
                "this attribute is used as `{}`, but it is `{}`",
                shown[0], shown[1]
            );
            return self.report(message, span);
        }
        let args = record.params.iter().map(|v| Type::Var(*v)).collect();
        let on = Type::Con(TyCon::Named(type_def), args);
        if let Some(found) = (self.place_var(scheme, "self")).and_then(|v| map.get(&v)) {
            self.agree("the `self` of this attribute", found, &on, span);
        }
        let field = match &record.owner {
            AttrOwner::Type => Some(on),
            AttrOwner::Constructor(_) => None,
            AttrOwner::Field { ctor: None, field } => self.field_type(&on, field),
            AttrOwner::Field {
                ctor: Some(ctor),
                field,
            } => (checked.types.get(&type_def))
                .and_then(|decl| match &decl.body {
                    DeclBody::Variant(ctors) => ctors.iter().find(|c| c.name == *ctor),
                    _ => None,
                })
                .and_then(|ctor| {
                    let args = record.params.iter().map(|v| Type::Var(*v)).collect();
                    self.field_type(&Type::Con(TyCon::Named(ctor.id), args), field)
                }),
        };
        let var = self.place_var(scheme, "'field");
        // Not in the attribute's own type when only its body or its `where`
        // names it.
        let found = (var.and_then(|v| map.get(&v))).or(record.field.as_ref().map(|(_, ty)| ty));
        if let (Some(found), Some(field)) = (found, field) {
            // On an optional field, one for those sees what it holds.
            let held = match &field {
                Type::Con(TyCon::Option, args) => self.same(found, &args[0]),
                _ => false,
            };
            if !held {
                self.agree("the `'field` of this attribute", found, &field, span);
            }
        }
        let Type::Fun(params, _) = &record.ty else {
            return;
        };
        let given: Vec<(&Expr, &Param)> = (record.args.iter().zip(positional(params)))
            .chain(record.labeled.iter().filter_map(|(label, value)| {
                let param = params.iter().find(|p| p.label.as_ref() == Some(label))?;
                Some((value, param))
            }))
            .collect();
        for (value, param) in given {
            self.expr_as("this argument", value, &param.ty);
        }
    }

    /// The function given to `Constructors`, which takes a constructor.
    fn constructor_function(&mut self, function: &Expr, out: &Type) {
        let Some(found) = self.expr(function) else {
            return;
        };
        let ok = matches!(&found, Type::Fun(params, ret) if self.same(ret, out)
            && matches!(params.as_slice(), [Param { ty: Type::Con(TyCon::Named(id), _), .. }]
                if self.is_core(*id, "Constructors", "constructor")));
        if !ok {
            self.wrong_shape("a function for each constructor", &found, function.span);
        }
    }

    /// The function given to `Fields`, generic in the type `var` of the
    /// field, which may not leave it.
    fn field_function(
        &mut self,
        call: &DeriveCall,
        function: &Expr,
        var: TyVar,
        optional: bool,
        out: &Type,
    ) {
        let mut vars = Vec::new();
        collect_vars(out, &mut vars);
        if vars.contains(&var) || self.around.contains(&var) || self.quantified.contains(&var) {
            self.report("the type of a field leaves this function", function.span);
        }
        // The traits the `where` of the derive asks of its fields.
        let bounds: Vec<Bound> = (self.res.user_derives.values())
            .filter(|derive| {
                (derive.members.iter()).any(|(_, id)| {
                    (self.scheme(*id)).is_some_and(|s| s.vars.contains(&call.self_var))
                })
            })
            .flat_map(|derive| derive.bounds.iter().map(|t| (var, *t, None)))
            .collect();
        let found = self.generic(&[var], bounds, Vec::new(), |r| r.expr(function));
        let Some(found) = found else {
            return;
        };
        let field = Type::Var(var);
        let held = if optional {
            option(field.clone())
        } else {
            field.clone()
        };
        let ret = match call.intrinsic {
            Intrinsic::Build => held.clone(),
            Intrinsic::TryBuild => Type::Con(TyCon::Result, vec![held.clone(), out.clone()]),
            _ => out.clone(),
        };
        let reads = call.intrinsic.reads();
        let ok = match &found {
            Type::Fun(params, found_ret) => {
                let takes = match (call.intrinsic, params.as_slice()) {
                    (Intrinsic::Fold, [acc, f]) if self.same(&acc.ty, out) => Some(f),
                    (Intrinsic::Fold, _) => None,
                    (_, [f]) => Some(f),
                    _ => None,
                };
                self.same(found_ret, &ret)
                    && takes.is_some_and(|f| match &f.ty {
                        Type::Con(TyCon::Named(id), args) if reads => {
                            self.is_core(*id, "Fields", "field")
                                && *args == [held.clone(), field.clone()]
                        }
                        Type::Con(TyCon::Named(id), args) => {
                            self.is_core(*id, "Fields", "slot") && *args == [field.clone()]
                        }
                        _ => false,
                    })
            }
            _ => false,
        };
        if !ok {
            self.wrong_shape("a function for each field", &found, function.span);
        }
    }
}

fn array(ty: Type) -> Type {
    Type::Con(TyCon::Array, vec![ty])
}

fn option(ty: Type) -> Type {
    Type::Con(TyCon::Option, vec![ty])
}

fn holds_error(ty: &Type) -> bool {
    match ty {
        Type::Error => true,
        Type::Var(_) => false,
        Type::Con(_, args) | Type::Tuple(args) => args.iter().any(holds_error),
        Type::Fun(params, ret) => params.iter().any(|p| holds_error(&p.ty)) || holds_error(ret),
    }
}

fn int_type(suffix: Option<IntSuffix>) -> Type {
    Type::con(match suffix {
        None => TyCon::Int,
        Some(IntSuffix::I8) => TyCon::I8,
        Some(IntSuffix::I16) => TyCon::I16,
        Some(IntSuffix::I32) => TyCon::I32,
        Some(IntSuffix::I64) => TyCon::I64,
        Some(IntSuffix::I128) => TyCon::I128,
        Some(IntSuffix::U8) => TyCon::U8,
        Some(IntSuffix::U16) => TyCon::U16,
        Some(IntSuffix::U32) => TyCon::U32,
        Some(IntSuffix::U64) => TyCon::U64,
        Some(IntSuffix::U128) => TyCon::U128,
    })
}

fn float_type(suffix: Option<FloatSuffix>) -> Type {
    Type::con(match suffix {
        None => TyCon::Float,
        Some(FloatSuffix::F32) => TyCon::F32,
    })
}

fn literal_type(literal: &Literal) -> Type {
    match &literal.kind {
        LiteralKind::Int { suffix, .. } => int_type(*suffix),
        LiteralKind::Float { suffix, .. } => float_type(*suffix),
        LiteralKind::String(_) => Type::con(TyCon::String),
        LiteralKind::Char(_) => Type::con(TyCon::Char),
        LiteralKind::Bool(_) => Type::bool(),
    }
}

/// Whether evaluating `expr` only builds a value, so doing it once or at
/// each use is the same (D21.8): what a `let` must be to be generic.
fn is_constant(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Int { .. }
        | ExprKind::Float { .. }
        | ExprKind::String(_)
        | ExprKind::Char(_)
        | ExprKind::Bool(_)
        | ExprKind::Unit
        | ExprKind::Var(_)
        | ExprKind::Constructor(_)
        | ExprKind::Function(_) => true,
        // `${}` runs code, and so may the `-` of a type of the program.
        ExprKind::Template(parts) => !parts.iter().any(|p| matches!(p, TemplatePart::Expr(_))),
        ExprKind::Unary { op, operand } => {
            *op == UnaryOp::Neg
                && matches!(operand.kind, ExprKind::Int { .. } | ExprKind::Float { .. })
        }
        ExprKind::Tuple(parts) | ExprKind::Array(parts) => parts.iter().all(is_constant),
        ExprKind::Record { spread, fields } => {
            spread.is_none() && (fields.iter()).all(|f| f.value.as_ref().is_none_or(is_constant))
        }
        ExprKind::Call { callee, args } => {
            matches!(callee.kind, ExprKind::Constructor(_))
                && args.iter().all(|arg| match &arg.kind {
                    ArgKind::Positional(value) => is_constant(value),
                    _ => false,
                })
        }
        _ => false,
    }
}
