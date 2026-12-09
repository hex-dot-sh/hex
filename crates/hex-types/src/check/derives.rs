//! Derives written in Hex (D329, D335, F1). A derive block is checked once,
//! where it is written, with `self` and `'field` abstract: each function
//! given to an intrinsic of `Fields` gets a `'field` of its own, which has
//! what the derive's `where` asks and nothing more, and which may not
//! leave the function. A type that asks for the derive gets an `impl` of
//! the trait whose operations are the block's, generic in `self`; the code
//! generator unrolls each intrinsic for the fields of that type.

use hex_syntax::ast::*;
use hex_syntax::{Diagnostic, Span};

use super::{Checker, ImplRecord, ITEM_LEVEL};
use crate::resolve::Ns;
use crate::types::{
    substitute, DeclBody, ImplHead, Mismatch, Param, Scheme, Traits, TyCon, TyVar, Type,
};
use crate::DefId;

/// An intrinsic of `Fields` (D329).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Intrinsic {
    Map,
    Fold,
    Build,
    TryBuild,
    List,
}

impl Intrinsic {
    fn of(name: &str) -> Option<Intrinsic> {
        Some(match name {
            "map" => Intrinsic::Map,
            "fold" => Intrinsic::Fold,
            "build" => Intrinsic::Build,
            "tryBuild" => Intrinsic::TryBuild,
            "list" => Intrinsic::List,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Intrinsic::Map => "map",
            Intrinsic::Fold => "fold",
            Intrinsic::Build => "build",
            Intrinsic::TryBuild => "tryBuild",
            Intrinsic::List => "list",
        }
    }

    /// Whether it reads a value, whose fields have `f.value`.
    pub fn reads(self) -> bool {
        matches!(self, Intrinsic::Map | Intrinsic::Fold)
    }

    /// How it is written, for messages.
    fn example(self) -> &'static str {
        match self {
            Intrinsic::Map => "Fields.map(value, f => ...)",
            Intrinsic::Fold => "Fields.fold(value, init, (acc, f) => ...)",
            Intrinsic::Build => "Fields.build(f => ...)",
            Intrinsic::TryBuild => "Fields.tryBuild(f => ...)",
            Intrinsic::List => "Fields.list(f => ...)",
        }
    }

    /// How many positional arguments it takes.
    fn arity(self) -> usize {
        match self {
            Intrinsic::Map => 2,
            Intrinsic::Fold => 3,
            Intrinsic::Build | Intrinsic::TryBuild | Intrinsic::List => 1,
        }
    }
}

/// A call of an intrinsic in a derive block, which the code generator
/// unrolls for each field of the type that asks for the derive.
#[derive(Clone, Debug)]
pub struct DeriveCall {
    pub intrinsic: Intrinsic,
    /// The `self` of the block, which the type that asks replaces.
    pub self_var: TyVar,
    /// The function for each field, by its span, and its `'field`.
    pub each: Option<(Span, TyVar)>,
    /// The function given as `~optional=`, for the optional fields.
    pub optional: Option<(Span, TyVar)>,
}

/// The derive block being checked.
#[derive(Clone)]
pub(super) struct DeriveState {
    self_var: TyVar,
    /// The definition of its `'field`.
    field_def: DefId,
    /// The traits its `where` asks of `'field`.
    bounds: Vec<DefId>,
    /// The span of its trait, which keys it in `user_derives`.
    key: Span,
}

/// A type that asks for a derive written in Hex, by `@deriving` at `span`.
pub(super) struct DeriveRequest {
    type_def: DefId,
    trait_def: DefId,
    /// The block that gives its `impl`, by the span of its trait.
    key: Span,
    span: Span,
}

impl Checker<'_> {
    /// The definition `name` of the core module `module`.
    fn core_def(&self, module: &str, ns: Ns, name: &str) -> Option<DefId> {
        let loaded = self.res.files.iter().find(|f| {
            self.res.stdlib_files.contains(&f.id)
                && self.res.file_modules.get(f.id as usize).map(String::as_str) == Some(module)
        })?;
        self.res.modules.get(&loaded.def)?.get(ns, name)
    }

    /// The `self` of the derive block whose `self` is `self_def`.
    fn derive_self(&mut self, self_def: DefId) -> TyVar {
        if let Some(var) = self.derive_selves.get(&self_def) {
            return *var;
        }
        let Type::Var(var) = self.subst.fresh_rigid("self", ITEM_LEVEL) else {
            unreachable!("a variable");
        };
        self.derive_selves.insert(self_def, var);
        var
    }

    /// The intrinsic of `Fields` that `callee` names, if it names one.
    pub(super) fn derive_intrinsic(&self, callee: &Expr) -> Option<Intrinsic> {
        let ExprKind::Var(path) = &callee.kind else {
            return None;
        };
        let id = *self.res.uses.get(&path.last().span)?;
        let def = self.res.def(id);
        let module = self.res.file_modules.get(def.file as usize)?;
        if module != "Fields" || !self.res.stdlib_files.contains(&def.file) {
            return None;
        }
        Intrinsic::of(&def.name)
    }

    /// A `derive Trait for record` or `for variant` block (D329): each
    /// operation of the trait is defined, with the trait's type for it and
    /// `self` abstract, as in an `impl`.
    pub(super) fn derive_block(&mut self, derive: &DeriveItem) {
        let decl = self.res.user_derives.get(&derive.trait_ref.span).cloned();
        let trait_def = decl.as_ref().and_then(|d| d.trait_def);
        let sig = trait_def.and_then(|t| self.out.traits.get(&t).cloned());
        let (Some(decl), Some(trait_def), Some(sig)) = (decl, trait_def, sig) else {
            // The resolver reported why; the code is still checked.
            for item in &derive.items {
                if let ItemKind::Let(binding) = &item.kind {
                    self.let_binding(binding);
                }
            }
            return;
        };
        let trait_name = derive.trait_ref.path.last().text.clone();
        let self_var = self.derive_self(decl.self_type);
        self.type_vars.insert(decl.self_type, Type::Var(self_var));
        let args = self.bound_args(trait_def);
        match self.builtin_trait(trait_def) {
            Some(t) => self.subst.add_bound(self_var, t),
            None => self.subst.add_declared(self_var, trait_def, args.clone()),
        }
        let mut map: std::collections::HashMap<TyVar, Type> =
            sig.params.iter().copied().zip(args).collect();
        map.insert(sig.self_var, Type::Var(self_var));
        self.derive = Some(DeriveState {
            self_var,
            field_def: decl.field_type,
            bounds: decl.bounds.clone(),
            key: derive.trait_ref.span,
        });
        let mut defined: Vec<DefId> = Vec::new();
        for item in &derive.items {
            let ItemKind::Let(binding) = &item.kind else {
                continue;
            };
            let PatternKind::Var(name) = &binding.pattern.kind else {
                self.report(
                    Diagnostic::error(
                        "an operation of a derive is defined by name",
                        binding.pattern.span,
                    )
                    .with_label("not a name")
                    .with_help(
                        "write `let name = ...`, with the name of an operation of the trait",
                    ),
                );
                self.let_binding(binding);
                continue;
            };
            let member = (sig.members.iter())
                .find(|(id, _)| self.res.def(*id).name == name.text)
                .cloned();
            let attribute = item
                .decorators
                .iter()
                .any(|d| d.name.segments.len() == 1 && d.name.last().text == "attribute");
            let Some((member, ty)) = member else {
                if !attribute {
                    let names: Vec<String> = (sig.members.iter())
                        .map(|(id, _)| format!("`{}`", self.res.def(*id).name))
                        .collect();
                    let text = &name.text;
                    self.report(
                        Diagnostic::error(
                            format!("`{text}` is not an operation of `{trait_name}`"),
                            name.span,
                        )
                        .with_label(format!("`{trait_name}` declares no `{text}`"))
                        .with_help(format!(
                            "the operations of `{trait_name}` are {}; mark an attribute with \
                             `@attribute(Field)`, and move a helper outside the derive",
                            names.join(", ")
                        )),
                    );
                }
                self.let_binding(binding);
                continue;
            };
            if defined.contains(&member) {
                let text = &name.text;
                self.report(
                    Diagnostic::error(
                        format!("`{text}` is defined twice in this derive"),
                        name.span,
                    )
                    .with_label("defined again here")
                    .with_help("remove one of them"),
                );
            }
            defined.push(member);
            let expected = substitute(&ty, &map);
            let declared_at = self.res.def(member).span;
            self.impl_member(binding, &expected, &trait_name, declared_at);
        }
        for (member, ty) in &sig.members {
            if defined.contains(member) {
                continue;
            }
            let expected = substitute(ty, &map);
            let [shown] = self.show(&[&expected]).try_into().expect("one type");
            let name = self.res.def(*member).name.clone();
            let shape = decl.shape.word();
            self.report(
                Diagnostic::error(
                    format!("`derive {trait_name} for {shape}` does not define `{name}`"),
                    decl.span,
                )
                .with_label(format!("`{name}` is missing"))
                .with_help(format!("add `let {name} = ...`, of type `{shown}`")),
            );
        }
        self.derive = None;
    }

    /// `Fields.map(...)` and the other intrinsics, at `span` (D329).
    pub(super) fn derive_call(
        &mut self,
        span: Span,
        callee: &Expr,
        intrinsic: Intrinsic,
        piped: Option<&Expr>,
        args: &[Arg],
    ) -> Type {
        let name = format!("Fields.{}", intrinsic.name());
        let mut given: Vec<&Expr> = piped.into_iter().collect();
        let mut optional = None;
        let mut wrong = false;
        for arg in args {
            match &arg.kind {
                ArgKind::Positional(value) => given.push(value),
                ArgKind::Labeled {
                    label,
                    value: Some(value),
                } if label.text == "optional" && optional.is_none() => optional = Some(value),
                _ => {
                    self.report(
                        Diagnostic::error(format!("`{name}` takes no such argument"), arg.span)
                            .with_label("not an argument of it")
                            .with_help(format!(
                                "write `{}`, with `~optional=f => ...` for the optional fields",
                                intrinsic.example()
                            )),
                    );
                    wrong = true;
                }
            }
        }
        let Some(state) = self.derive.clone() else {
            self.report(
                Diagnostic::error(format!("`{name}` is written only in a derive"), callee.span)
                    .with_label("not in a `derive` block")
                    .with_help(
                        "it reads the fields of the type that asks for a derive: write it in \
                         `derive Trait for record = { ... }`, beside the trait",
                    ),
            );
            for value in given.into_iter().chain(optional) {
                self.expr(value);
            }
            return Type::Error;
        };
        if given.len() != intrinsic.arity() {
            let wanted = match intrinsic.arity() {
                1 => "1 argument".to_string(),
                n => format!("{n} arguments"),
            };
            self.report(
                Diagnostic::error(format!("`{name}` takes {wanted}"), span)
                    .with_label(format!("{} given", given.len()))
                    .with_help(format!("write `{}`", intrinsic.example())),
            );
            wrong = true;
        }
        if wrong {
            for value in given.into_iter().chain(optional) {
                self.expr(value);
            }
            return Type::Error;
        }
        let itself = Type::Var(state.self_var);
        let mut rest = given.into_iter();
        if intrinsic.reads() {
            let value = rest.next().expect("counted");
            let ty = self.expr(value);
            let origin = super::Origin::new(
                callee.span,
                "an intrinsic reads a value of the type that asks for the derive",
            );
            self.expect(&ty, value.span, &itself, origin);
        }
        let acc = match intrinsic {
            Intrinsic::Fold => {
                let init = rest.next().expect("counted");
                let ty = self.expr(init);
                Some(ty)
            }
            _ => None,
        };
        let each = rest.next().expect("counted");
        // What the functions give: one type for every field.
        let out = match intrinsic {
            Intrinsic::Fold => acc.clone().expect("a fold"),
            Intrinsic::TryBuild => self.subst.fresh(),
            _ => self.subst.fresh(),
        };
        let each = (self.field_function(&state, &name, each, intrinsic, &out, false))
            .map(|var| (each.span, var));
        let optional = optional.and_then(|f| {
            (self.field_function(&state, &name, f, intrinsic, &out, true)).map(|var| (f.span, var))
        });
        let entry = self.derive_optional.entry(state.key).or_default();
        if optional.is_some() {
            entry.1 = true;
        } else {
            entry.0 = true;
        }
        self.out.derive_calls.insert(
            span,
            DeriveCall {
                intrinsic,
                self_var: state.self_var,
                each,
                optional,
            },
        );
        match intrinsic {
            Intrinsic::Map | Intrinsic::List => Type::Con(TyCon::Array, vec![out]),
            Intrinsic::Fold => out,
            Intrinsic::Build => itself,
            Intrinsic::TryBuild => Type::Con(TyCon::Result, vec![itself, out]),
        }
    }

    /// The function `function` given to an intrinsic, checked with a
    /// `'field` of its own; `out` is what it gives (the error type for
    /// `tryBuild`), and `optional` says it is the `~optional` one. Its
    /// `'field`, unless it is not written in place.
    fn field_function(
        &mut self,
        state: &DeriveState,
        name: &str,
        function: &Expr,
        intrinsic: Intrinsic,
        out: &Type,
        optional: bool,
    ) -> Option<TyVar> {
        if !matches!(function.kind, ExprKind::Function(_)) {
            self.report(
                Diagnostic::error(
                    format!("the function given to `{name}` is written in place"),
                    function.span,
                )
                .with_label("a function written elsewhere")
                .with_help(format!(
                    "write it here, as in `{}`: it is unrolled for each field",
                    intrinsic.example()
                )),
            );
            self.expr(function);
            return None;
        }
        self.subst.enter();
        let level = self.subst.level();
        let Type::Var(field) = self.subst.fresh_rigid("'field", level) else {
            unreachable!("a variable");
        };
        for &t in &state.bounds {
            match self.builtin_trait(t) {
                Some(builtin) => self.subst.add_bound(field, builtin),
                None => {
                    let args = self.bound_args(t);
                    self.subst.add_declared(field, t, args);
                }
            }
        }
        self.derive_fields.insert(field);
        self.generic.insert(field);
        let outer = self.type_vars.insert(state.field_def, Type::Var(field));
        let var = Type::Var(field);
        let held = if optional {
            Type::Con(TyCon::Option, vec![var.clone()])
        } else {
            var.clone()
        };
        let param = if intrinsic.reads() {
            self.core_named("field", vec![held.clone(), var.clone()])
        } else {
            self.core_named("slot", vec![var.clone()])
        };
        let ret = match intrinsic {
            Intrinsic::Map | Intrinsic::List | Intrinsic::Fold => out.clone(),
            Intrinsic::Build => held,
            Intrinsic::TryBuild => Type::Con(TyCon::Result, vec![held, out.clone()]),
        };
        let mut params = Vec::new();
        if intrinsic == Intrinsic::Fold {
            params.push(Param::positional(out.clone()));
        }
        params.push(Param::positional(param));
        let expected = Type::Fun(params, Box::new(ret));
        let errors = self.out.diagnostics.len();
        let found = self.expr_hinted(function, &expected);
        self.expect(&found, function.span, &expected, None);
        match outer {
            Some(outer) => self.type_vars.insert(state.field_def, outer),
            None => self.type_vars.remove(&state.field_def),
        };
        self.subst.leave();
        // An error inside may have kept it already; that one says why.
        if self.subst.level_of(field) < level && self.out.diagnostics.len() == errors {
            self.report(
                Diagnostic::error("the type of a field leaves this function", function.span)
                    .with_label("a `'field` would be kept outside it")
                    .with_help(
                        "each field has its own type, so a `'field` stays inside the function: \
                         turn it into one type through the trait in `where`, as in \
                         `Encode.encode(f.value)`",
                    ),
            );
        }
        Some(field)
    }

    /// The type `name` of the core module `Fields`, with `args`.
    fn core_named(&self, name: &str, args: Vec<Type>) -> Type {
        match self.core_def("Fields", Ns::Type, name) {
            Some(id) => Type::Con(TyCon::Named(id), args),
            None => Type::Error,
        }
    }

    /// `x.name` where the derive block decides: `f.type` of a field, and
    /// any field of `self`, which a derive cannot name. `None` for any
    /// other field.
    pub(super) fn derive_field(&mut self, ty: &Type, name: &Name) -> Option<Type> {
        let ty = self.subst.shallow(ty);
        if let (Some(state), Type::Var(var)) = (&self.derive, &ty) {
            if *var == state.self_var {
                let text = &name.text;
                self.report(
                    Diagnostic::error(
                        "a derive is written for every record, so it cannot name a field",
                        name.span,
                    )
                    .with_label(format!("`{text}` is a field of some records only"))
                    .with_help(
                        "read the fields through `Fields.map(value, f => ...)` or \
                         `Fields.fold`, where `f.name` and `f.value` are each field's",
                    ),
                );
                return Some(Type::Error);
            }
        }
        if name.text != "type" {
            return None;
        }
        let Type::Con(TyCon::Named(id), args) = &ty else {
            return None;
        };
        let witness = if Some(*id) == self.core_def("Fields", Ns::Type, "field") {
            args.get(1)?
        } else if Some(*id) == self.core_def("Fields", Ns::Type, "slot") {
            args.first()?
        } else {
            return None;
        };
        let t = self.core_def("Type", Ns::Type, "t")?;
        Some(Type::Con(TyCon::Named(t), vec![witness.clone()]))
    }

    /// The `impl` of `trait_def` that `@deriving` at `span` asks for the
    /// type `def`, from the derive written in Hex: generic in the type's
    /// parameters, which need what the derive's `where` asks (D152).
    pub(super) fn user_derive_head(&mut self, trait_def: DefId, def: &TypeDef, span: Span) {
        let Some(&id) = self.res.bindings.get(&def.name.span) else {
            return;
        };
        let trait_name = self.res.def(trait_def).name.clone();
        let shape = match &def.body {
            TypeBody::Record(_) => DeriveShape::Record,
            TypeBody::Variant(_) => DeriveShape::Variant,
            TypeBody::Alias(_) => {
                let text = &def.name.text;
                self.report(
                    Diagnostic::error(
                        format!("`@deriving({trait_name})` needs a record or a variant"),
                        def.name.span,
                    )
                    .with_label(format!("`{text}` is another name for a type"))
                    .with_help(format!(
                        "derive `{trait_name}` for the type it names instead"
                    )),
                );
                return;
            }
        };
        let blocks = self.res.derive_blocks(trait_def);
        let Some(decl) = blocks
            .iter()
            .find(|d| d.shape == shape)
            .map(|d| (*d).clone())
        else {
            let (word, other) = match shape {
                DeriveShape::Record => ("record", "variants"),
                DeriveShape::Variant => ("variant", "records"),
            };
            let text = &def.name.text;
            self.report(
                Diagnostic::error(format!("`{trait_name}` has no derive for a {word}"), span)
                    .with_label(format!(
                        "`{text}` is a {word}; `{trait_name}` derives {other} only"
                    ))
                    .with_help(format!(
                        "implement it by hand: `impl {trait_name} for {text} = {{ ... }}`"
                    )),
            );
            return;
        };
        if shape == DeriveShape::Variant {
            self.report(
                Diagnostic::error(
                    format!("a derive of `{trait_name}` for a variant cannot be used yet"),
                    span,
                )
                .with_label("derives for variants come with T408")
                .with_help("the compiler is still being built; see docs/plan-m7.md"),
            );
            return;
        }
        let params: Vec<Type> = (def.params.iter())
            .map(|p| self.subst.fresh_rigid(&p.text, ITEM_LEVEL))
            .collect();
        let for_type = Type::Con(TyCon::Named(id), params.clone());
        if (self.out.impls.iter()).any(|i| i.trait_def == trait_def && i.span == span) {
            return;
        }
        let hand = (self.out.impls.iter())
            .find(|i| {
                i.trait_def == trait_def
                    && matches!(&i.for_type, Type::Con(TyCon::Named(t), _) if *t == id)
            })
            .map(|i| i.span);
        if let Some(hand) = hand {
            self.report(
                Diagnostic::error(
                    format!(
                        "`{trait_name}` is both derived and implemented by hand for `{}`",
                        def.name.text
                    ),
                    hand,
                )
                .with_label("implemented by hand here")
                .with_secondary(span, "and derived here")
                .with_help(format!(
                    "remove `{trait_name}` from `@deriving(...)`, or remove this `impl`"
                )),
            );
            return;
        }
        let vars: Vec<TyVar> = (params.iter())
            .filter_map(|p| match p {
                Type::Var(v) => Some(*v),
                _ => None,
            })
            .collect();
        let mut bounds = Vec::new();
        let mut declared = Vec::new();
        for &var in &vars {
            let mut traits = Traits::default();
            for &t in &decl.bounds {
                match self.builtin_trait(t) {
                    Some(builtin) => traits.insert(builtin),
                    None => declared.push((var, t, self.bound_args(t))),
                }
            }
            if !traits.is_empty() {
                bounds.push((var, traits));
            }
        }
        let scheme = Scheme {
            vars,
            bounds,
            declared,
            ty: for_type.clone(),
        };
        let args = self.bound_args(trait_def);
        match self.builtin_trait(trait_def) {
            Some(t) => self.subst.builtin_impls.push((t, scheme)),
            None => self.subst.impls.push(ImplHead {
                trait_def,
                scheme,
                args: args.clone(),
            }),
        }
        let members = (self.out.traits.get(&trait_def).cloned())
            .map(|sig| {
                (sig.members.iter())
                    .filter_map(|(member, _)| {
                        let name = &self.res.def(*member).name;
                        (decl.members.iter())
                            .find(|(n, _)| n == name)
                            .map(|(_, op)| (*member, *op))
                    })
                    .collect()
            })
            .unwrap_or_default();
        let self_var = self.derive_self(decl.self_type);
        self.out.impls.push(ImplRecord {
            trait_def,
            for_type,
            args,
            members,
            span,
            self_var: Some(self_var),
        });
        self.derive_requests.push(DeriveRequest {
            type_def: id,
            trait_def,
            key: (self.res.user_derives.iter())
                .find(|(_, d)| d.span == decl.span)
                .map(|(k, _)| *k)
                .unwrap_or(decl.span),
            span,
        });
    }

    /// Once every block is checked: each field of a type that asks for a
    /// derive written in Hex has what the derive's `where` asks, as the
    /// type the derive's functions see it: an optional field whole, as an
    /// `option`, and through `~optional` as what it holds (D335).
    pub(super) fn derive_requests(&mut self) {
        let requests = std::mem::take(&mut self.derive_requests);
        for request in requests {
            let Some(decl) = self.res.user_derives.get(&request.key).cloned() else {
                continue;
            };
            let Some(type_decl) = self.out.types.get(&request.type_def).cloned() else {
                continue;
            };
            let DeclBody::Record(fields) = &type_decl.body else {
                continue;
            };
            let (whole, inner) = self
                .derive_optional
                .get(&request.key)
                .copied()
                .unwrap_or_default();
            let whole = whole || !inner;
            let snapshot = self.subst.snapshot();
            let map: std::collections::HashMap<TyVar, Type> = (type_decl.params.iter())
                .map(|p| {
                    let [name] = self.show(&[&Type::Var(*p)]).try_into().expect("one");
                    let Type::Var(var) = self.subst.fresh_rigid(&name, ITEM_LEVEL) else {
                        unreachable!("a variable");
                    };
                    for &t in &decl.bounds {
                        match self.builtin_trait(t) {
                            Some(builtin) => self.subst.add_bound(var, builtin),
                            None => {
                                let args = self.bound_args(t);
                                self.subst.add_declared(var, t, args);
                            }
                        }
                    }
                    (*p, Type::Var(var))
                })
                .collect();
            let mut missing = Vec::new();
            'fields: for field in fields {
                let ty = substitute(&field.ty, &map);
                let held = match &ty {
                    Type::Con(TyCon::Option, args) if args.len() == 1 => Some(args[0].clone()),
                    _ if field.optional => Some(ty.clone()),
                    _ => None,
                };
                let stored = if field.optional {
                    Type::Con(TyCon::Option, vec![ty.clone()])
                } else {
                    ty.clone()
                };
                let mut seen = Vec::new();
                match held {
                    Some(held) => {
                        if whole {
                            seen.push(stored);
                        }
                        if inner {
                            seen.push(held);
                        }
                    }
                    None => seen.push(stored),
                }
                for ty in seen {
                    for &t in &decl.bounds {
                        let ok = match self.builtin_trait(t) {
                            Some(builtin) => {
                                (self.subst.require(&ty, Traits::of(&[builtin]), field.span))
                                    .is_ok()
                            }
                            None => {
                                let args = self.bound_args(t);
                                !matches!(
                                    self.subst.require_declared(&ty, t, &args, None),
                                    Err(Mismatch::Declared { .. } | Mismatch::Ambiguous { .. })
                                )
                            }
                        };
                        if !ok {
                            // Shown now: the rollback forgets its variables.
                            let [shown] = self.show(&[&ty]).try_into().expect("one");
                            let ty = self.subst.resolve(&ty);
                            missing.push((field.clone(), ty, shown, t));
                            continue 'fields;
                        }
                    }
                }
            }
            self.subst.rollback(snapshot);
            for (field, ty, shown, t) in missing {
                let trait_name = self.res.def(t).name.clone();
                let type_name = type_decl.name.clone();
                let asked = self.res.def(request.trait_def).name.clone();
                let own = match &ty {
                    Type::Con(TyCon::Named(id), _) => {
                        !self.res.stdlib_files.contains(&self.res.def(*id).file)
                            && self.res.user_derive_of(t).is_some()
                    }
                    _ => false,
                };
                let help = if own {
                    format!("add `@deriving({trait_name})` to `{shown}`")
                } else {
                    format!(
                        "implement it with `impl {trait_name} for {shown} = {{ ... }}`, or give \
                         `{}` a type that has it",
                        field.name
                    )
                };
                self.report(
                    Diagnostic::error(
                        format!(
                            "field `{}` of `{type_name}` is {} `{shown}`, which has no \
                             `{trait_name}`",
                            field.name,
                            article(&shown)
                        ),
                        field.span,
                    )
                    .with_label(format!("`{shown}` does not implement `{trait_name}`"))
                    .with_secondary(
                        request.span,
                        format!("the derive of `{asked}` asks it of every field"),
                    )
                    .with_help(help),
                );
            }
        }
    }
}

/// `a` or `an`, before the name `shown`.
fn article(shown: &str) -> &'static str {
    match shown.chars().next() {
        Some('a' | 'e' | 'i' | 'o' | 'u' | 'A' | 'E' | 'I' | 'O' | 'U') => "an",
        _ => "a",
    }
}
