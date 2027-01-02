//! The checker's side of the reflection layer (`crate::reflect`, D150,
//! T172): it builds the plain shape of a type, checks the attributes of a
//! derive against the derive's schema, runs the derive, turns its reports
//! into diagnostics at the field, constructor or attribute they name, and
//! registers the `impl` it gives. For a derive with new names (tier 3,
//! T179), it gives the values the resolver declared their types and the
//! new record types their fields. Nothing here knows what a derive does.

use std::collections::{HashMap, HashSet};

use hex_syntax::ast::*;
use hex_syntax::{Diagnostic, Span};

use super::{Checker, ImplRecord};
use crate::reflect::{
    self, ArgKind, At, Attr, AttrSchema, Constructor, Derived, Field, NewKind, Owner, Payload,
    Report, Shape, ShapeBody, Target, TypeRef, TypeShape, Value,
};
use crate::resolve::{DefId, DefKind, Derive, Ns};
use crate::types::{CtorPayload, DeclBody, FieldType, ImplHead, Scheme, TypeDecl};
use crate::{TyCon, Type};

/// The spans of the places of a shape, which the derive never sees.
#[derive(Default)]
struct Places {
    spans: HashMap<At, Span>,
    /// What carries an attribute of the derive that was already reported:
    /// what the derive says about it would only repeat that.
    reported: HashSet<Owner>,
    /// The type the derive runs on, which an attribute may name.
    itself: Option<DefId>,
    /// The types on the way to this one, when it is one an attribute names:
    /// its own derive reports.
    on_the_way: Vec<DefId>,
    /// Reading the attributes of a field that is a key ([`KEY`]).
    of_key: bool,
}

/// The attribute of a field by which the rows of its type are named. What
/// it is may be told by the type that the field names in turn, as a key
/// that is a reference.
const KEY: &str = "primary";

impl Places {
    /// Whether `at` is a place whose attributes were already reported.
    fn reported(&self, at: At) -> bool {
        let owner = match at {
            At::Type => Owner::Type,
            At::Constructor(i) => Owner::Constructor(i),
            At::Field(c, f) => Owner::Field(c, f),
            At::Attr(owner, _) | At::Arg(owner, _, _) | At::Item(owner, _, _, _) => owner,
        };
        self.reported.contains(&owner)
    }

    fn span(&self, at: At) -> Span {
        let fallback = match at {
            At::Item(owner, attr, arg, _) => At::Arg(owner, attr, arg),
            At::Arg(owner, attr, _) => At::Attr(owner, attr),
            At::Attr(Owner::Constructor(i), _) => At::Constructor(i),
            At::Attr(Owner::Field(c, f), _) => At::Field(c, f),
            _ => At::Type,
        };
        let farther = match fallback {
            At::Arg(owner, attr, _) => At::Attr(owner, attr),
            other => other,
        };
        self.spans
            .get(&at)
            .or_else(|| self.spans.get(&fallback))
            .or_else(|| self.spans.get(&farther))
            .or_else(|| self.spans.get(&At::Type))
            .copied()
            .unwrap_or(Span::empty(0))
    }
}

impl Checker<'_> {
    /// Before the items of a file are checked: the `impl` of each derive
    /// of the layer on a type of `items`, without its operations yet, so
    /// that code above the type, or in a file checked before its uses are,
    /// finds it (as for an `impl` written by hand, T100).
    pub(super) fn derived_impl_heads(&mut self, items: &[Item]) {
        // Each type of a `type rec` with its own derives (R25, D368).
        for view in items.iter().flat_map(Item::type_views) {
            let item = view.as_ref();
            let ItemKind::Type(type_item) = &item.kind else {
                continue;
            };
            for (trait_id, derive, span) in self.res.derives(&item.decorators) {
                if let Derive::User(trait_def) = derive {
                    for def in &type_item.defs {
                        self.user_derive_head(trait_def, def, &item.decorators, span);
                    }
                    continue;
                }
                if reflect::deriver(derive).is_none()
                    || self.res.def(trait_id).kind != DefKind::Trait
                {
                    continue;
                }
                for def in &type_item.defs {
                    self.derived_impl_head(trait_id, derive, def, span);
                }
            }
        }
    }

    fn derived_impl_head(&mut self, trait_id: DefId, derive: Derive, def: &TypeDef, span: Span) {
        let Some(&id) = self.res.bindings.get(&def.name.span) else {
            return;
        };
        let for_type = Type::Con(TyCon::Named(id), Vec::new());
        // Derived twice is reported with the decorators (D152).
        if (self.out.impls.iter()).any(|i| i.trait_def == trait_id && i.span == span) {
            return;
        }
        let name = derive.name();
        if let Some(hand) = self
            .out
            .impls
            .iter()
            .find(|i| i.trait_def == trait_id && i.for_type == for_type)
            .map(|i| i.span)
        {
            self.report(
                Diagnostic::error(
                    format!(
                        "`{name}` is both derived and implemented by hand for `{}`",
                        def.name.text
                    ),
                    hand,
                )
                .with_label("implemented by hand here")
                .with_secondary(span, "and derived here")
                .with_help(format!(
                    "remove `{name}` from `@deriving(...)`, or remove this `impl`"
                )),
            );
            return;
        }
        self.subst.impls.push(ImplHead {
            trait_def: trait_id,
            scheme: Scheme::mono(for_type.clone()),
            args: Vec::new(),
            record: self.out.impls.len(),
        });
        self.out.impls.push(ImplRecord {
            trait_def: trait_id,
            for_type,
            args: Vec::new(),
            members: Vec::new(),
            span,
            self_var: None,
        });
    }

    /// Runs the derive `derive` of the reflection layer, named at `span`,
    /// on each type of `type_item`.
    pub(super) fn derive_reflected(
        &mut self,
        item: &Item,
        type_item: &TypeItem,
        derive: Derive,
        span: Span,
    ) {
        let Some(deriver) = reflect::deriver(derive) else {
            return;
        };
        let Some(trait_id) = self
            .res
            .derives(&item.decorators)
            .into_iter()
            .find(|(_, d, _)| *d == derive)
            .map(|(id, _, _)| id)
        else {
            return;
        };
        for def in &type_item.defs {
            let Some(&id) = self.res.bindings.get(&def.name.span) else {
                continue;
            };
            let names = self.declare_derived_names(id, def, derive, trait_id);
            let Some(index) = (self.out.impls.iter()).position(|i| {
                i.trait_def == trait_id
                    && i.span == span
                    && i.for_type == Type::Con(TyCon::Named(id), Vec::new())
            }) else {
                // Implemented by hand too: reported with the head.
                continue;
            };
            let mut places = Places {
                itself: Some(id),
                ..Places::default()
            };
            let Some(shape) = self.shape_of(id, def, &item.decorators, derive, &mut places) else {
                continue;
            };
            let (derived, reports) = reflect::run(deriver, &shape);
            for report in reports {
                if !places.reported(report.at) {
                    self.layer_report(&report, &places);
                }
            }
            if !places.reported.is_empty() {
                continue;
            }
            let Some(derived) = derived else {
                continue;
            };
            let Some(module) = self.module_members(trait_id) else {
                continue;
            };
            let Some(sig) = self.out.traits.get(&trait_id).cloned() else {
                continue;
            };
            let mut members = Vec::new();
            for (operation, function) in &derived.members {
                let member = sig
                    .members
                    .iter()
                    .find(|(m, _)| self.res.def(*m).name == *operation)
                    .map(|(m, _)| *m);
                let found = module.get(Ns::Value, function);
                match (member, found) {
                    (Some(member), Some(function)) => members.push((member, function)),
                    _ => panic!(
                        "the derive `{}` names `{operation}`, or a function its module lacks",
                        deriver.name()
                    ),
                }
            }
            self.out.impls[index].members = members;
            self.new_type_fields(id, &derived, &names);
            if let Some((function, value)) = derived.computed {
                self.out.computed.insert((id, function.to_string()), value);
            }
            if let Some(table) = derived.table {
                self.out.tables.insert(id, table);
            }
        }
    }

    /// The names the resolver declared for `derive` on the type `id`
    /// (tier 3), with their role, each given its type: a value the type of
    /// the trait's module applied to the type, and a new record type with
    /// no fields until the derive gives them ([`Checker::new_type_fields`]).
    pub(super) fn declare_derived_names(
        &mut self,
        id: DefId,
        def: &TypeDef,
        derive: Derive,
        trait_id: DefId,
    ) -> Vec<(DefId, &'static str)> {
        let mut names: Vec<(DefId, &'static str, NewKind)> = (self.res.derived_names.iter())
            .filter(|(_, n)| n.type_span == def.name.span && n.derive == derive)
            .map(|(new, n)| (*new, n.role, n.kind))
            .collect();
        names.sort_by_key(|(new, ..)| *new);
        let row = Type::Con(TyCon::Named(id), Vec::new());
        for &(new, role, kind) in &names {
            match kind {
                NewKind::Value { ty, function } => {
                    let found = (self.module_members(trait_id)).and_then(|m| m.get(Ns::Type, ty));
                    let ty = match found {
                        // Another name for a type stands for it: `table<'a>`
                        // is `query<'a>` (T180).
                        Some(ty) => match self.out.types.get(&ty) {
                            Some(
                                decl @ TypeDecl {
                                    body: DeclBody::Alias(body),
                                    opaque: false,
                                    ..
                                },
                            ) => crate::types::substitute(
                                body,
                                &decl.args_map(std::slice::from_ref(&row)),
                            ),
                            _ => Type::Con(TyCon::Named(ty), vec![row.clone()]),
                        },
                        None => Type::Error,
                    };
                    self.out.def_types.insert(new, Scheme::mono(ty));
                    (self.out.derived_values).insert(new, (id, function.to_string()));
                }
                NewKind::Type => {
                    let decl = TypeDecl {
                        name: self.res.def(new).name.clone(),
                        params: Vec::new(),
                        body: DeclBody::Record(Vec::new()),
                        opaque: false,
                        no_show: false,
                        no_eq: false,
                        no_wildcard: false,
                    };
                    self.out.types.insert(new, decl);
                    (self.out.derived_types).insert((id, role.to_string()), new);
                }
            }
        }
        names
            .into_iter()
            .map(|(new, role, _)| (new, role))
            .collect()
    }

    /// The fields of the new record types `derived` gives for the type
    /// `id`: some of the type's own, made optional where it says so. Their
    /// fields are never looked for by name, so a record literal is one of
    /// them only where its type is known, as in a call.
    fn new_type_fields(&mut self, id: DefId, derived: &Derived, names: &[(DefId, &'static str)]) {
        let Some(DeclBody::Record(fields)) = self.out.types.get(&id).map(|d| d.body.clone()) else {
            return;
        };
        for new_type in &derived.types {
            let Some(&(new, _)) = names.iter().find(|(_, role)| *role == new_type.role) else {
                continue;
            };
            let body = (new_type.fields.iter())
                .filter_map(|f| {
                    let mut field = fields.get(f.field)?.clone();
                    field.attributes.clear();
                    field.mutable = false;
                    if f.optional && !field.optional {
                        field.optional = true;
                        if let Type::Con(TyCon::Option, args) = &field.ty {
                            field.ty = args[0].clone();
                        }
                    }
                    Some(field)
                })
                .collect();
            self.set_body(new, DeclBody::Record(body));
        }
    }

    /// The members of the module that declares the trait `trait_id`.
    fn module_members(&self, trait_id: DefId) -> Option<crate::resolve::Members> {
        let file = self.res.def(trait_id).file;
        let loaded = self.res.files.iter().find(|f| f.id == file)?;
        self.res.modules.get(&loaded.def).cloned()
    }

    fn layer_report(&mut self, report: &Report, places: &Places) {
        let mut diagnostic = Diagnostic::error(report.message.clone(), places.span(report.at))
            .with_label(report.label.clone());
        if let Some((at, label)) = &report.also {
            diagnostic = diagnostic.with_secondary(places.span(*at), label.clone());
        }
        if !report.help.is_empty() {
            diagnostic = diagnostic.with_help(report.help.clone());
        }
        self.report(diagnostic);
    }

    /// The shape of the declared type `id`, with the attributes of
    /// `derive`; `None` after reporting an attribute that does not fit its
    /// schema.
    fn shape_of(
        &mut self,
        id: DefId,
        def: &TypeDef,
        decorators: &[Decorator],
        derive: Derive,
        places: &mut Places,
    ) -> Option<Shape> {
        let decl = self.out.types.get(&id)?.clone();
        places.spans.insert(At::Type, def.name.span);
        let mut ok = true;
        let attrs = self.attrs(decorators, derive, Owner::Type, places, &mut ok);
        let body =
            match &decl.body {
                DeclBody::Alias(_) => ShapeBody::Alias,
                DeclBody::Record(fields) => {
                    ShapeBody::Record(self.fields(fields, None, derive, places, &mut ok))
                }
                DeclBody::Variant(ctors) => {
                    let written = match &def.body {
                        TypeBody::Variant(constructors) => constructors.as_slice(),
                        _ => &[],
                    };
                    let mut constructors = Vec::new();
                    for (i, ctor) in ctors.iter().enumerate() {
                        let decl = written.iter().find(|c| c.name.text == ctor.name);
                        let mut ctor_attrs = Vec::new();
                        if let Some(decl) = decl {
                            places.spans.insert(At::Constructor(i), decl.name.span);
                            let owner = Owner::Constructor(i);
                            ctor_attrs =
                                self.attrs(&decl.decorators, derive, owner, places, &mut ok);
                        }
                        let payload =
                            match &ctor.payload {
                                CtorPayload::None => Payload::None,
                                CtorPayload::Tuple(types) => Payload::Tuple(
                                    types.iter().map(|t| self.type_shape(t)).collect(),
                                ),
                                CtorPayload::Record => {
                                    match self.out.types.get(&ctor.id).map(|d| d.body.clone()) {
                                        Some(DeclBody::Record(fields)) => Payload::Record(
                                            self.fields(&fields, Some(i), derive, places, &mut ok),
                                        ),
                                        _ => Payload::Record(Vec::new()),
                                    }
                                }
                            };
                        constructors.push(Constructor {
                            name: ctor.name.clone(),
                            attrs: ctor_attrs,
                            payload,
                        });
                    }
                    ShapeBody::Variant(constructors)
                }
            };
        let _ = ok;
        // The innermost module: a nested one, or the file's.
        let module = match self.res.enclosing.get(&id).copied().flatten() {
            Some(module) => self.res.def(module).name.clone(),
            None => (self.res.own_module(self.res.def(id).file)).to_string(),
        };
        Some(Shape {
            name: decl.name.clone(),
            module,
            params: decl.params.len(),
            body,
            attrs,
        })
    }

    fn fields(
        &mut self,
        fields: &[FieldType],
        ctor: Option<usize>,
        derive: Derive,
        places: &mut Places,
        ok: &mut bool,
    ) -> Vec<Field> {
        let mut out = Vec::new();
        for (j, field) in fields.iter().enumerate() {
            places.spans.insert(At::Field(ctor, j), field.span);
            let attrs = self.attrs(&field.attributes, derive, Owner::Field(ctor, j), places, ok);
            let ty = self.subst.resolve(&field.ty);
            // `n?: option<int>` holds an `option` in an `option`, which is
            // not the same as `n: option<int>`.
            let (optional, ty) = match &ty {
                Type::Con(TyCon::Option, args) if args.len() == 1 && !field.optional => {
                    (true, args[0].clone())
                }
                _ => (field.optional, ty.clone()),
            };
            out.push(Field {
                name: field.name.clone(),
                ty: self.type_shape(&ty),
                optional,
                attrs,
            });
        }
        out
    }

    /// The attributes of `derive` among `decorators`, each checked against
    /// its schema; the checker reported those of the wrong name or place.
    fn attrs(
        &mut self,
        decorators: &[Decorator],
        derive: Derive,
        owner: Owner,
        places: &mut Places,
        ok: &mut bool,
    ) -> Vec<Attr> {
        let mut out = Vec::new();
        places.of_key = matches!(owner, Owner::Field(..))
            && (decorators.iter()).any(|d| self.res.attribute(d) == Some((derive, KEY)));
        for decorator in decorators {
            let Some((of, name)) = self.res.attribute(decorator) else {
                continue;
            };
            if of != derive {
                continue;
            }
            // A name may be in two places, each with its own arguments
            // (`@unique` on a field and on the type, T241).
            let Some(schema) =
                (derive.attributes().iter()).find(|s| s.name == name && s.place == place_of(owner))
            else {
                // Unknown, or in the wrong place: the checker reported it.
                places.reported.insert(owner);
                continue;
            };
            let index = out.len();
            places.spans.insert(At::Attr(owner, index), decorator.span);
            for (a, arg) in decorator.args.iter().flatten().enumerate() {
                places.spans.insert(At::Arg(owner, index, a), arg.span);
                if let ExprKind::Array(items) = &arg.kind {
                    for (e, item) in items.iter().enumerate() {
                        places.spans.insert(At::Item(owner, index, a, e), item.span);
                    }
                }
            }
            match self.attr_args(decorator, schema, derive, places) {
                Some(args) => out.push(Attr {
                    name: name.to_string(),
                    written: written(decorator),
                    args,
                }),
                None => {
                    *ok = false;
                    places.reported.insert(owner);
                }
            }
        }
        out
    }

    /// The arguments of `decorator` as values, when they are the literals
    /// its schema asks for.
    fn attr_args(
        &mut self,
        decorator: &Decorator,
        schema: &AttrSchema,
        derive: Derive,
        places: &Places,
    ) -> Option<Vec<Value>> {
        let kinds = schema.args?;
        let args = decorator.args.as_deref().unwrap_or(&[]);
        let written = written(decorator);
        let required = kinds.len() - schema.optional.min(kinds.len());
        let wanted = match (kinds, required) {
            ([], _) => "no arguments".to_string(),
            ([one], 1) => format!("{}, {}", one.describe(), schema.meaning),
            ([one], _) => format!("no arguments, or {}, {}", one.describe(), schema.meaning),
            (_, required) if required == kinds.len() => format!("{} arguments", kinds.len()),
            (_, required) if required + 1 == kinds.len() => {
                format!("{required} or {} arguments", kinds.len())
            }
            (_, required) => format!("{required} to {} arguments", kinds.len()),
        };
        let example = format!("{written}{}", schema.example);
        if args.len() < required || args.len() > kinds.len() {
            self.report(
                Diagnostic::error(format!("`{written}` takes {wanted}"), decorator.span)
                    .with_label(format!("{} given", args.len()))
                    .with_help(format!("write `{example}`")),
            );
            return None;
        }
        let mut values = Vec::new();
        for (arg, kind) in args.iter().zip(kinds) {
            let value = match (&arg.kind, kind) {
                (ExprKind::String(text), ArgKind::String) => Some(Value::String(text.clone())),
                (ExprKind::Int { digits, .. }, ArgKind::Int) => {
                    digits.replace('_', "").parse::<i128>().ok().map(Value::Int)
                }
                (ExprKind::Bool(b), ArgKind::Bool | ArgKind::Literal) => Some(Value::Bool(*b)),
                (_, ArgKind::Literal) => literal(arg),
                (ExprKind::Array(items), ArgKind::Strings) => (items.iter())
                    .map(|item| match &item.kind {
                        ExprKind::String(text) => Some(text.clone()),
                        _ => None,
                    })
                    .collect::<Option<Vec<String>>>()
                    .map(Value::Strings),
                (ExprKind::Constructor(path), ArgKind::Constructor) if path.segments.len() == 1 => {
                    Some(Value::Name(path.last().text.clone()))
                }
                (ExprKind::Var(path), ArgKind::Type) => {
                    // Not found: the resolver reported it.
                    let target = *self.res.uses.get(&path.last().span)?;
                    let name = (path.segments.iter())
                        .map(|n| n.text.as_str())
                        .collect::<Vec<_>>()
                        .join(".");
                    let target = self.target(target, derive, places);
                    Some(Value::Type(TypeRef { name, target }))
                }
                _ => None,
            };
            match value {
                Some(value) => values.push(value),
                None => {
                    self.report(
                        Diagnostic::error(
                            format!("`{written}` takes {}, written as it is", kind.describe()),
                            arg.span,
                        )
                        .with_label(format!("not {}", kind.describe()))
                        .with_help(format!(
                            "the attributes of a derive are read when compiling, so they take \
                             literals: write `{example}`"
                        )),
                    );
                    return None;
                }
            }
        }
        Some(values)
    }

    /// What an attribute of `derive` that names the type `target` reads of
    /// it: the shape of its own derive's attributes, if it has `derive`.
    fn target(&mut self, target: DefId, derive: Derive, places: &Places) -> Target {
        if places.itself == Some(target) {
            return Target::Itself;
        }
        let nested = !places.on_the_way.is_empty();
        // The first of the way is the type that the derive runs on.
        if nested && places.of_key && places.on_the_way.first() == Some(&target) {
            return Target::Itself;
        }
        if nested && (!places.of_key || places.on_the_way.contains(&target)) {
            return Target::Unread;
        }
        let mut on_the_way = places.on_the_way.clone();
        on_the_way.extend(places.itself);
        on_the_way.push(target);
        // A table declared below, in the same file (D186).
        let declared = self.early.len();
        let found = self.declared_or_later(target);
        let read = self.target_shape(target, found, derive, on_the_way);
        self.undeclare(declared);
        read
    }

    /// [`Checker::target`] of the type `target`, as `found` declares it, the
    /// last of the types `on_the_way`.
    fn target_shape(
        &mut self,
        target: DefId,
        found: Option<(TypeDef, Vec<Decorator>)>,
        derive: Derive,
        on_the_way: Vec<DefId>,
    ) -> Target {
        let Some((def, decorators)) = found else {
            return Target::Other;
        };
        if !self
            .res
            .derives(&decorators)
            .iter()
            .any(|(_, d, _)| *d == derive)
        {
            return Target::Other;
        }
        // Its own derive reported what is wrong with it.
        let reported = self.out.diagnostics.len();
        let mut nested = Places {
            on_the_way,
            ..Places::default()
        };
        let shape = self.shape_of(target, &def, &decorators, derive, &mut nested);
        self.out.diagnostics.truncate(reported);
        match shape {
            Some(shape) => Target::Derives(Box::new(shape)),
            None => Target::Other,
        }
    }

    /// `ty` as a derive sees it.
    pub(super) fn type_shape(&mut self, ty: &Type) -> TypeShape {
        let ty = self.subst.resolve(ty);
        match &ty {
            Type::Error => TypeShape::Unknown,
            Type::Con(con, args) => match con {
                TyCon::Int => TypeShape::Int {
                    bits: 64,
                    signed: true,
                },
                TyCon::I8 => TypeShape::Int {
                    bits: 8,
                    signed: true,
                },
                TyCon::I16 => TypeShape::Int {
                    bits: 16,
                    signed: true,
                },
                TyCon::I32 => TypeShape::Int {
                    bits: 32,
                    signed: true,
                },
                TyCon::I64 => TypeShape::I64,
                TyCon::I128 => TypeShape::Int {
                    bits: 128,
                    signed: true,
                },
                TyCon::U8 => TypeShape::Int {
                    bits: 8,
                    signed: false,
                },
                TyCon::U16 => TypeShape::Int {
                    bits: 16,
                    signed: false,
                },
                TyCon::U32 => TypeShape::Int {
                    bits: 32,
                    signed: false,
                },
                TyCon::U64 => TypeShape::Int {
                    bits: 64,
                    signed: false,
                },
                TyCon::U128 => TypeShape::Int {
                    bits: 128,
                    signed: false,
                },
                TyCon::Float => TypeShape::Float { bits: 64 },
                TyCon::F32 => TypeShape::Float { bits: 32 },
                TyCon::Bool => TypeShape::Bool,
                TyCon::Char => TypeShape::Char,
                TyCon::String => TypeShape::String,
                TyCon::Bytes => TypeShape::Bytes,
                TyCon::Option if args.len() == 1 => {
                    TypeShape::Option(Box::new(self.type_shape(&args[0])))
                }
                TyCon::Array if args.len() == 1 => {
                    TypeShape::Array(Box::new(self.type_shape(&args[0])))
                }
                TyCon::Named(id) => {
                    if self.is_date(*id) {
                        return TypeShape::Date;
                    }
                    let [shown] = self.show(&[&ty]).try_into().expect("one");
                    match self.out.types.get(id).map(|d| &d.body) {
                        Some(DeclBody::Variant(ctors))
                            if args.is_empty()
                                && ctors.iter().all(|c| c.payload == CtorPayload::None) =>
                        {
                            TypeShape::Enum {
                                name: shown,
                                constructors: ctors.iter().map(|c| c.name.clone()).collect(),
                            }
                        }
                        Some(DeclBody::Variant(_)) => TypeShape::Variant(shown),
                        Some(DeclBody::Record(_)) => TypeShape::Record(shown),
                        _ => TypeShape::Other(shown),
                    }
                }
                _ => {
                    let [shown] = self.show(&[&ty]).try_into().expect("one");
                    TypeShape::Other(shown)
                }
            },
            _ => {
                let [shown] = self.show(&[&ty]).try_into().expect("one");
                TypeShape::Other(shown)
            }
        }
    }
}

impl Checker<'_> {
    /// Whether `id` is `Date.t` of the standard library.
    fn is_date(&self, id: DefId) -> bool {
        let def = self.res.def(id);
        def.name == "t"
            && self.res.stdlib_files.contains(&def.file)
            && self
                .res
                .file_modules
                .get(def.file as usize)
                .map(String::as_str)
                == Some("Date")
    }
}

/// A literal argument (`ArgKind::Literal`): a number, possibly negative, a
/// string, or a constructor without payload.
fn literal(arg: &Expr) -> Option<Value> {
    let number = |expr: &Expr, negative: bool| -> Option<Value> {
        let sign = if negative { "-" } else { "" };
        match &expr.kind {
            ExprKind::Int { digits, .. } => {
                let text = format!("{sign}{}", digits.replace('_', ""));
                text.parse::<i128>().ok().map(Value::Int)
            }
            ExprKind::Float { digits, .. } => {
                let text = format!("{sign}{}", digits.replace('_', ""));
                text.parse::<f64>().ok().map(Value::Float)
            }
            _ => None,
        }
    };
    match &arg.kind {
        ExprKind::String(text) => Some(Value::String(text.clone())),
        ExprKind::Int { .. } | ExprKind::Float { .. } => number(arg, false),
        ExprKind::Unary {
            op: UnaryOp::Neg,
            operand,
        } => number(operand, true),
        ExprKind::Constructor(path) if path.segments.len() == 1 => {
            Some(Value::Name(path.last().text.clone()))
        }
        _ => None,
    }
}

/// Where an attribute of `owner` sits.
fn place_of(owner: Owner) -> crate::resolve::Place {
    use crate::resolve::Place;
    match owner {
        Owner::Type => Place::Type,
        Owner::Constructor(_) => Place::Constructor,
        Owner::Field(..) => Place::Field,
    }
}

/// `@Http.Route.get`, as written.
fn written(decorator: &Decorator) -> String {
    let segments: Vec<&str> = decorator
        .name
        .segments
        .iter()
        .map(|n| n.text.as_str())
        .collect();
    format!("@{}", segments.join("."))
}
