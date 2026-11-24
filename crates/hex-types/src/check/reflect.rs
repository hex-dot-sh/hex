//! The checker's side of the reflection layer (`crate::reflect`, D150,
//! T172): it builds the plain shape of a type, checks the attributes of a
//! derive against the derive's schema, runs the derive, turns its reports
//! into diagnostics at the field, constructor or attribute they name, and
//! registers the `impl` it gives. Nothing here knows what a derive does.

use std::collections::{HashMap, HashSet};

use hex_syntax::ast::*;
use hex_syntax::{Diagnostic, Span};

use super::{Checker, ImplRecord};
use crate::reflect::{
    self, ArgKind, At, Attr, AttrSchema, Constructor, Field, Owner, Payload, Report, Shape,
    ShapeBody, TypeShape, Value,
};
use crate::resolve::{DefId, DefKind, Derive, Ns};
use crate::types::{CtorPayload, DeclBody, FieldType, ImplHead, Scheme};
use crate::{TyCon, Type};

/// The spans of the places of a shape, which the derive never sees.
#[derive(Default)]
struct Places {
    spans: HashMap<At, Span>,
    /// What carries an attribute of the derive that was already reported:
    /// what the derive says about it would only repeat that.
    reported: HashSet<Owner>,
}

impl Places {
    /// Whether `at` is a place whose attributes were already reported.
    fn reported(&self, at: At) -> bool {
        let owner = match at {
            At::Type => Owner::Type,
            At::Constructor(i) => Owner::Constructor(i),
            At::Field(c, f) => Owner::Field(c, f),
            At::Attr(owner, _) | At::Arg(owner, _, _) => owner,
        };
        self.reported.contains(&owner)
    }

    fn span(&self, at: At) -> Span {
        let fallback = match at {
            At::Arg(owner, attr, _) => At::Attr(owner, attr),
            At::Attr(Owner::Constructor(i), _) => At::Constructor(i),
            At::Attr(Owner::Field(c, f), _) => At::Field(c, f),
            _ => At::Type,
        };
        self.spans
            .get(&at)
            .or_else(|| self.spans.get(&fallback))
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
        for item in items {
            let ItemKind::Type(type_item) = &item.kind else {
                continue;
            };
            for (trait_id, derive, span) in self.res.derives(&item.decorators) {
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
        });
        self.out.impls.push(ImplRecord {
            trait_def: trait_id,
            for_type,
            args: Vec::new(),
            members: Vec::new(),
            span,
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
            let Some(index) = (self.out.impls.iter()).position(|i| {
                i.trait_def == trait_id
                    && i.span == span
                    && i.for_type == Type::Con(TyCon::Named(id), Vec::new())
            }) else {
                // Implemented by hand too: reported with the head.
                continue;
            };
            let mut places = Places::default();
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
            if let Some((function, value)) = derived.computed {
                self.out.computed.insert((id, function.to_string()), value);
            }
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
        Some(Shape {
            name: decl.name.clone(),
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
            let (optional, ty) = match &ty {
                Type::Con(TyCon::Option, args) if args.len() == 1 => (true, args[0].clone()),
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
        for decorator in decorators {
            let Some((of, name)) = self.res.attribute(decorator) else {
                continue;
            };
            if of != derive {
                continue;
            }
            let Some(schema) = derive.attributes().iter().find(|s| s.name == name) else {
                // Unknown, or in the wrong place: the checker reported it.
                places.reported.insert(owner);
                continue;
            };
            if schema.place != place_of(owner) {
                places.reported.insert(owner);
                continue;
            }
            let index = out.len();
            places.spans.insert(At::Attr(owner, index), decorator.span);
            for (a, arg) in decorator.args.iter().flatten().enumerate() {
                places.spans.insert(At::Arg(owner, index, a), arg.span);
            }
            match self.attr_args(decorator, schema) {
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
    fn attr_args(&mut self, decorator: &Decorator, schema: &AttrSchema) -> Option<Vec<Value>> {
        let kinds = schema.args?;
        let args = decorator.args.as_deref().unwrap_or(&[]);
        let written = written(decorator);
        let wanted = match kinds {
            [] => "no arguments".to_string(),
            [one] => format!("{}, {}", one.describe(), schema.meaning),
            _ => format!("{} arguments", kinds.len()),
        };
        let example = match kinds {
            [ArgKind::String] => format!("{written}(\"/users/:id\")"),
            _ => written.clone(),
        };
        if args.len() != kinds.len() {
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
                (ExprKind::Bool(b), ArgKind::Bool) => Some(Value::Bool(*b)),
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

    /// `ty` as a derive sees it.
    fn type_shape(&mut self, ty: &Type) -> TypeShape {
        let ty = self.subst.resolve(ty);
        match &ty {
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
                TyCon::I64 => TypeShape::Int {
                    bits: 64,
                    signed: true,
                },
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
