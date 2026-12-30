//! `@deriving(Http.Contract)` (D143, D330, T425): a record type as the
//! contract of routes, a table of types beside them.
//!
//! ```rescript
//! @deriving(Http.Contract)
//! @routes(Routes.t)
//! pub type t = {
//!   user: Note.user,                                       // its answer
//!   addTodo: Todo.create => result<Todo.t, Todo.rejected>, // a body, then
//! }
//! ```
//!
//! Each field names a constructor of the routes, with its first letter in
//! lower case. The derive checks the table against the routes (the
//! constructor is there, a `GET` takes no body, every type has
//! `Json.Codec`), and writes beside the type `handlers<'e>`: a record with
//! one function per field, from the request, the route's parameters when
//! it carries them and the body when it has one, to `result<answer,
//! 'e>`. The checker ties `Http.contract` and `Http.Contract.handle` to
//! the contract of the handlers they are given ([`Checker::serving_call`]),
//! and the code generator writes the call of each handler from
//! [`Contract`] (`hex-codegen`, `lower/contract.rs`).
//!
//! `Http.Schema` comes with `hex api openapi` (T427), which checks it.

use hex_syntax::ast::{ExprKind, Item, TypeDef, TypeItem};
use hex_syntax::{Diagnostic, Span};

use super::{Checker, ITEM_LEVEL};
use crate::resolve::{DefId, Derive};
use crate::suggest::closest;
use crate::types::{CtorPayload, DeclBody, FieldType, Param, TyCon, Type};

/// What the code generator needs of a contract, by its `handlers` type.
#[derive(Clone, Debug)]
pub struct Contract {
    /// The record type with the derive.
    pub table: DefId,
    /// The variant of its routes.
    pub routes: DefId,
    /// A route with a contract for each field, in the order of the fields
    /// (which `handlers` has too).
    pub entries: Vec<ContractEntry>,
}

#[derive(Clone, Debug)]
pub struct ContractEntry {
    /// The constructor of the routes.
    pub constructor: DefId,
    /// Whether the constructor carries a record of parameters, which the
    /// handler takes after the request.
    pub params: bool,
    /// The type of the body, when the route takes one.
    pub body: Option<Type>,
    /// The answer, as written: a `result` is sent with 200 or 422.
    pub answer: Type,
}

const METHODS: [(&str, &str); 6] = [
    ("get", "GET"),
    ("post", "POST"),
    ("put", "PUT"),
    ("patch", "PATCH"),
    ("delete", "DELETE"),
    ("query", "QUERY"),
];

impl Checker<'_> {
    /// Runs `@deriving(Http.Contract)`, named at `span` by the module
    /// `module`, on each type of `type_item`.
    pub(super) fn derive_contract(
        &mut self,
        item: &Item,
        type_item: &TypeItem,
        module: DefId,
        span: Span,
    ) {
        for def in &type_item.defs {
            let Some(&id) = self.res.bindings.get(&def.name.span) else {
                continue;
            };
            let names = self.declare_derived_names(id, def, Derive::Contract, module);
            let Some(&(handlers, _)) = names.iter().find(|(_, role)| *role == "handlers") else {
                continue;
            };
            // `handlers<'e>`, generic in the handlers' error.
            let error = self.subst.fresh();
            let Type::Var(error_var) = error else {
                unreachable!("a fresh variable")
            };
            self.generic.insert(error_var);
            if let Some(decl) = self.out.types.get_mut(&handlers) {
                decl.params = vec![error_var];
            }
            let client = (names.iter()).find(|(_, role)| *role == "client");
            if let Some(contract) = self.contract_of(item, def, id, span) {
                let bodies = self.contract_handlers(&contract, id, &error);
                self.set_body(handlers, DeclBody::Record(bodies));
                if let Some(&(client, _)) = client {
                    let calls = self.contract_client(&contract, id);
                    self.set_body(client, DeclBody::Record(calls));
                    self.out.clients.insert(client, contract.clone());
                }
                self.out.contracts.insert(handlers, contract);
            }
        }
    }

    /// The contract of the record `id`, or `None` after reporting what is
    /// wrong with it.
    fn contract_of(
        &mut self,
        item: &Item,
        def: &TypeDef,
        id: DefId,
        span: Span,
    ) -> Option<Contract> {
        let type_name = def.name.text.clone();
        let fields = match self.out.types.get(&id).map(|d| d.body.clone()) {
            Some(DeclBody::Record(fields)) => fields,
            _ => {
                self.report(
                    Diagnostic::error(
                        format!("`@deriving(Http.Contract)` is for a record, and `{type_name}` is not one"),
                        def.name.span,
                    )
                    .with_label("not a record")
                    .with_secondary(span, "asked here")
                    .with_help(
                        "write the contract as a record with a field per route, as in \
                         `type t = {user: Note.user}`",
                    ),
                );
                return None;
            }
        };
        if !def.params.is_empty() {
            self.report(
                Diagnostic::error(
                    format!("the contract `{type_name}` has type parameters"),
                    def.name.span,
                )
                .with_label("a contract names its types")
                .with_help("remove the type parameters: each route's types are written out"),
            );
            return None;
        }
        let routes_attr = item
            .decorators
            .iter()
            .find(|d| d.name.last().text == "routes");
        let Some(routes_attr) = routes_attr else {
            self.report(
                Diagnostic::error(format!("the contract `{type_name}` names no routes"), span)
                    .with_label("needs `@routes(...)`")
                    .with_help(
                        "name the variant of the routes on the type, as in `@routes(Routes.t)`, \
                     one with `@deriving(Http.Route)`",
                    ),
            );
            return None;
        };
        let arg = routes_attr.args.as_deref().and_then(|args| match args {
            [one] => Some(one),
            _ => None,
        });
        let Some(arg) = arg else {
            self.report(
                Diagnostic::error("`@routes` takes the type of the routes", routes_attr.span)
                    .with_label("one type expected")
                    .with_help("write `@routes(Routes.t)`"),
            );
            return None;
        };
        let ExprKind::Var(path) = &arg.kind else {
            self.report(
                Diagnostic::error("`@routes` takes the type of the routes", arg.span)
                    .with_label("not a type")
                    .with_help("write `@routes(Routes.t)`"),
            );
            return None;
        };
        // Not found: the resolver reported it.
        let routes = *self.res.uses.get(&path.last().span)?;
        let shown_routes = (path.segments.iter())
            .map(|n| n.text.as_str())
            .collect::<Vec<_>>()
            .join(".");
        let found = match self.type_items.get(&routes).cloned() {
            Some(found) => Some(found),
            None => self.declare_later(routes),
        };
        let derives_route = found.as_ref().is_some_and(|(_, decorators)| {
            (self.res.derives(decorators).iter()).any(|(_, d, _)| *d == Derive::Route)
        });
        let ctors = match self.out.types.get(&routes).map(|d| d.body.clone()) {
            Some(DeclBody::Variant(ctors)) if derives_route => ctors,
            _ => {
                self.report(
                    Diagnostic::error(
                        format!("`{shown_routes}` is not a type of routes"),
                        arg.span,
                    )
                    .with_label("no `@deriving(Http.Route)`")
                    .with_help(format!(
                        "a contract names a variant with `@deriving(Http.Route)`; add it to \
                             `{shown_routes}`"
                    )),
                );
                return None;
            }
        };
        // The method of each constructor, from its attribute.
        let route_def = found.map(|(def, _)| def);
        let method_of = |name: &str| -> Option<&'static str> {
            let hex_syntax::ast::TypeBody::Variant(decls) = &route_def.as_ref()?.body else {
                return None;
            };
            let decl = decls.iter().find(|c| c.name.text == name)?;
            decl.decorators.iter().find_map(|d| {
                let written = d.name.last().text.as_str();
                METHODS.iter().find(|(w, _)| *w == written).map(|(_, m)| *m)
            })
        };
        let codec = (0..self.res.defs.len() as u32)
            .map(DefId)
            .find(|&t| self.res.is_json_codec(t));
        let schema = (0..self.res.defs.len() as u32).map(DefId).find(|&t| {
            let def = self.res.def(t);
            def.kind == crate::resolve::DefKind::Trait
                && def.name == "Schema"
                && self.res.stdlib_files.contains(&def.file)
                && self
                    .res
                    .file_modules
                    .get(def.file as usize)
                    .map(String::as_str)
                    == Some("Http")
        });
        let mut entries = Vec::new();
        let mut failed = false;
        for field in &fields {
            let wanted = upper_first(&field.name);
            let Some(ctor) = ctors.iter().find(|c| c.name == wanted) else {
                let near = closest(&wanted, ctors.iter().map(|c| c.name.as_str())).map(lower_first);
                let help = match near {
                    Some(near) => format!("did you mean `{near}`?"),
                    None => format!(
                        "a field of a contract is named after a constructor of \
                         `{shown_routes}`, with its first letter in lower case: {}",
                        (ctors.iter())
                            .map(|c| format!("`{}`", lower_first(&c.name)))
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                };
                self.report(
                    Diagnostic::error(
                        format!("no route `{wanted}` in `{shown_routes}`"),
                        field.span,
                    )
                    .with_label(format!("`{shown_routes}` has no constructor `{wanted}`"))
                    .with_help(help),
                );
                failed = true;
                continue;
            };
            if field.optional {
                self.report(
                    Diagnostic::error(
                        format!(
                            "the route `{}` of a contract cannot be optional",
                            field.name
                        ),
                        field.span,
                    )
                    .with_label("a field of a contract is a route it answers")
                    .with_help(format!(
                        "remove the `?`; a route without a contract is left out of the record \
                         (`{wanted}` is then answered by `Http.routes`)"
                    )),
                );
                failed = true;
                continue;
            }
            let ty = self.subst.resolve(&field.ty);
            let (body, answer) = match &ty {
                Type::Fun(params, ret) if params.len() == 1 && params[0].label.is_none() => {
                    (Some(params[0].ty.clone()), (**ret).clone())
                }
                Type::Fun(..) => {
                    self.report(
                        Diagnostic::error(
                            format!("the route `{}` takes one body", field.name),
                            field.span,
                        )
                        .with_label("a function of one type, then the answer")
                        .with_help(format!(
                            "write the body's type, then the answer's, as in `{}: Todo.create => \
                             Todo.t`",
                            field.name
                        )),
                    );
                    failed = true;
                    continue;
                }
                _ => (None, ty.clone()),
            };
            let method = method_of(&ctor.name);
            if body.is_some() && method == Some("GET") {
                self.report(
                    Diagnostic::error(
                        format!("the route `{wanted}` is a `GET`, which takes no body"),
                        field.span,
                    )
                    .with_label("a body, then the answer")
                    .with_help(format!(
                        "write the answer alone, as in `{}: ...`, or give `{wanted}` a method \
                         that takes a body, as `@Http.Route.post`",
                        field.name
                    )),
                );
                failed = true;
                continue;
            }
            // Every type of the table goes through JSON, an answer that is
            // a `result` either way.
            let mut sent = Vec::new();
            if let Some(body) = &body {
                sent.push(("body", body.clone()));
            }
            match &answer {
                Type::Con(TyCon::Result, args) => {
                    sent.push(("answer", args[0].clone()));
                    sent.push(("error", args[1].clone()));
                }
                other => sent.push(("answer", other.clone())),
            }
            let mut without_codec = Vec::new();
            if let Some(codec) = codec {
                for (what, ty) in &sent {
                    let (what, ty) = (*what, ty.clone());
                    if self.lacks_codec(codec, &ty) {
                        without_codec.push(what);
                        let [shown] = self.show(&[&ty]).try_into().expect("one");
                        self.report(
                            Diagnostic::error(
                                format!(
                                    "the {what} of `{}` is `{shown}`, which has no `Json.Codec`",
                                    field.name
                                ),
                                field.span,
                            )
                            .with_label(format!("`{shown}` does not implement `Json.Codec`"))
                            .with_secondary(span, "`@deriving(Http.Contract)` sends it as JSON")
                            .with_help(format!(
                                "add `@deriving(Json)` to `{shown}`, or implement `Json.Codec` \
                                 for it"
                            )),
                        );
                        failed = true;
                    }
                }
            }
            // And its schema, for `hex api openapi` (D330 (4) (a)): a
            // derive turns on no other, so the type says it.
            // A type without `Json.Codec` has its error already.
            if let Some(schema) = schema {
                let sent = (sent.into_iter())
                    .filter(|(what, _)| !without_codec.contains(what))
                    .map(|(what, ty)| (what.to_string(), ty));
                // An optional parameter has the schema of what it holds.
                let params = match self.out.types.get(&ctor.id).map(|d| &d.body) {
                    Some(DeclBody::Record(fields)) => fields.clone(),
                    _ => Vec::new(),
                };
                let params = params.into_iter().map(|p| match p.ty {
                    Type::Con(TyCon::Option, args) => (p.name, args[0].clone()),
                    ty => (p.name, ty),
                });
                let params = params.map(|(name, ty)| (format!("parameter `{name}`"), ty));
                for (what, ty) in sent.chain(params) {
                    if self.lacks_codec(schema, &ty) {
                        let [shown] = self.show(&[&ty]).try_into().expect("one");
                        self.report(
                            Diagnostic::error(
                                format!(
                                    "the {what} of `{}` is `{shown}`, which has no `Http.Schema`",
                                    field.name
                                ),
                                field.span,
                            )
                            .with_label(format!("`{shown}` does not implement `Http.Schema`"))
                            .with_secondary(
                                span,
                                "`@deriving(Http.Contract)` describes it in `hex api openapi`",
                            )
                            .with_help(format!(
                                "add `Http.Schema` to the derives of `{shown}`, as in \
                                 `@deriving(Json, Http.Schema)`"
                            )),
                        );
                        failed = true;
                    }
                }
            }
            let params = matches!(ctor.payload, CtorPayload::Record);
            if let CtorPayload::Tuple(_) = ctor.payload {
                // `@deriving(Http.Route)` takes records only.
                failed = true;
                continue;
            }
            entries.push(ContractEntry {
                constructor: ctor.id,
                params,
                body,
                answer,
            });
        }
        (!failed).then_some(Contract {
            table: id,
            routes,
            entries,
        })
    }

    /// Whether `ty` does not implement the trait `codec` (`Json.Codec` or
    /// `Http.Schema`).
    fn lacks_codec(&mut self, codec: DefId, ty: &Type) -> bool {
        let snapshot = self.subst.snapshot();
        let args = self.bound_args(codec, ITEM_LEVEL);
        let lacks = self.subst.require_declared(ty, codec, &args, None).is_err();
        self.subst.rollback(snapshot);
        lacks
    }

    /// The fields of `handlers<'e>`: for each route, a function from the
    /// request, its parameters and its body to `result<answer, 'e>`.
    fn contract_handlers(
        &mut self,
        contract: &Contract,
        table: DefId,
        error: &Type,
    ) -> Vec<FieldType> {
        let Some(DeclBody::Record(fields)) = self.out.types.get(&table).map(|d| d.body.clone())
        else {
            return Vec::new();
        };
        let request = self.http_type("request");
        let mut out = Vec::new();
        for (field, entry) in fields.iter().zip(&contract.entries) {
            let positional = |ty: Type| Param {
                label: None,
                optional: false,
                ty,
            };
            let mut params = vec![positional(request.clone())];
            if entry.params {
                params.push(positional(Type::Con(
                    TyCon::Named(entry.constructor),
                    Vec::new(),
                )));
            }
            if let Some(body) = &entry.body {
                params.push(positional(body.clone()));
            }
            let ret = Type::Con(TyCon::Result, vec![entry.answer.clone(), error.clone()]);
            out.push(FieldType {
                name: field.name.clone(),
                span: field.span,
                mutable: false,
                optional: false,
                ty: Type::Fun(params, Box::new(ret)),
                attributes: Vec::new(),
            });
        }
        out
    }

    /// The fields of `client`: for each route, a function from its
    /// parameters and its body to `result<answer, Http.callError>`.
    fn contract_client(&mut self, contract: &Contract, table: DefId) -> Vec<FieldType> {
        let Some(DeclBody::Record(fields)) = self.out.types.get(&table).map(|d| d.body.clone())
        else {
            return Vec::new();
        };
        let error = self.http_type("callError");
        let mut out = Vec::new();
        for (field, entry) in fields.iter().zip(&contract.entries) {
            let positional = |ty: Type| Param {
                label: None,
                optional: false,
                ty,
            };
            let mut params = Vec::new();
            if entry.params {
                params.push(positional(Type::Con(
                    TyCon::Named(entry.constructor),
                    Vec::new(),
                )));
            }
            if let Some(body) = &entry.body {
                params.push(positional(body.clone()));
            }
            let ret = Type::Con(TyCon::Result, vec![entry.answer.clone(), error.clone()]);
            out.push(FieldType {
                name: field.name.clone(),
                span: field.span,
                mutable: false,
                optional: false,
                ty: Type::Fun(params, Box::new(ret)),
                attributes: Vec::new(),
            });
        }
        out
    }

    /// `Http.request`, or an error type when `hex/http` is not loaded.
    fn http_type(&self, name: &str) -> Type {
        let found = (self.res.defs.iter().enumerate()).find(|(_, def)| {
            def.name == name
                && def.kind == crate::resolve::DefKind::Type
                && self.res.stdlib_files.contains(&def.file)
                && self
                    .res
                    .file_modules
                    .get(def.file as usize)
                    .map(String::as_str)
                    == Some("Http")
        });
        match found {
            Some((i, _)) => Type::Con(TyCon::Named(DefId(i as u32)), Vec::new()),
            None => Type::Error,
        }
    }
}

fn upper_first(name: &str) -> String {
    let mut chars = name.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

fn lower_first(name: &str) -> String {
    let mut chars = name.chars();
    match chars.next() {
        Some(first) => first.to_lowercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// `Http.contract(r, handlers)` or `Http.Contract.handle(handlers, req,
/// route)`, whose types the checker ties to the contract of `handlers`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Serving {
    Contract,
    Handle,
    Client,
    /// `Http.Contract.openapi`, which writes the document of a contract.
    Document,
}

impl Checker<'_> {
    /// Which of the functions that serve a contract `callee` is.
    pub(super) fn serving(&self, callee: &hex_syntax::ast::Expr) -> Option<Serving> {
        // A `let` of the module, not a parameter named `handle`.
        let top_level = match &callee.kind {
            hex_syntax::ast::ExprKind::Var(path) => (self.res.uses.get(&path.last().span))
                .is_some_and(|id| {
                    matches!(
                        self.res.def(*id).kind,
                        crate::resolve::DefKind::Value {
                            top_level: true,
                            ..
                        }
                    )
                }),
            _ => false,
        };
        if !top_level {
            None
        } else if self.is_stdlib(callee, "Http", "contract") {
            Some(Serving::Contract)
        } else if self.is_stdlib(callee, "Http", "handle") {
            Some(Serving::Handle)
        } else if self.is_stdlib(callee, "Http", "client") {
            Some(Serving::Client)
        } else if self.is_stdlib(callee, "Http", "openapi") {
            Some(Serving::Document)
        } else {
            None
        }
    }

    /// Ties the call `span` of `which`, with its positional arguments
    /// `values` and its type `ret`, to the contract of its handlers: their
    /// error is the router's (or the answer's), and the route of `handle`
    /// is one of the contract's routes. Hex has no type that says so
    /// (D330 gives `handlers<'e>` one parameter), so it is checked here.
    pub(super) fn serving_call(
        &mut self,
        which: Serving,
        values: &[&hex_syntax::ast::Expr],
        ret: &Type,
        span: Span,
    ) {
        let (handlers_at, name) = match which {
            Serving::Contract => (1, "Http.contract"),
            Serving::Handle => (0, "Http.Contract.handle"),
            Serving::Client => return self.client_calls.push(span),
            // Checked wherever it is named, called or not.
            Serving::Document => return,
        };
        let Some(handlers) = values.get(handlers_at) else {
            return;
        };
        let Some(ty) = self.out.expr_types.get(&handlers.span).cloned() else {
            return;
        };
        let ty = self.subst.resolve(&ty);
        let found = match &ty {
            Type::Con(TyCon::Named(id), args) if args.len() == 1 => self
                .out
                .contracts
                .get(id)
                .map(|c| (c.routes, args[0].clone())),
            Type::Error => return,
            _ => None,
        };
        let Some((routes, error)) = found else {
            let [shown] = self.show(&[&ty]).try_into().expect("one");
            self.report(
                Diagnostic::error(
                    format!("`{name}` takes the handlers of a contract"),
                    handlers.span,
                )
                .with_label(format!("this is `{shown}`"))
                .with_help(
                    "give it a record of the type `@deriving(Http.Contract)` writes beside a \
                     contract, as `let handlers: Api.handlers<appError> = {...}`",
                ),
            );
            return;
        };
        let wanted = match self.subst.resolve(ret) {
            Type::Con(_, args) => args.last().cloned(),
            _ => None,
        };
        if let Some(wanted) = wanted {
            self.expect(&error, handlers.span, &wanted, None);
        }
        if which == Serving::Handle {
            if let Some(route) = values.get(2) {
                if let Some(found) = self.out.expr_types.get(&route.span).cloned() {
                    let routes = Type::Con(TyCon::Named(routes), Vec::new());
                    self.expect(&found, route.span, &routes, None);
                }
            }
        }
    }
}

impl Checker<'_> {
    /// `Http.contract` and `Http.Contract.handle` are tied to the contract of
    /// their handlers at a call ([`Checker::serving_call`]). As a value, or
    /// with `_` or `...`, nothing would say that the error of the handlers is
    /// the router's.
    pub(super) fn check_serving_refs(&mut self) {
        for (span, which) in std::mem::take(&mut self.serving_refs) {
            let (name, call) = match which {
                Serving::Contract => ("Http.contract", "router->Http.contract(handlers)"),
                Serving::Handle => (
                    "Http.Contract.handle",
                    "Http.Contract.handle(handlers, req, route)",
                ),
                // Its type is all there is to check, also as a value.
                Serving::Client => {
                    let ty = self.out.expr_types.get(&span).cloned();
                    let called = self.serving_callees.contains(&span);
                    if let (false, Some(ty)) = (called, ty) {
                        if let Type::Fun(_, client) = self.subst.resolve(&ty) {
                            self.client_call(&client, span);
                        }
                    }
                    continue;
                }
                Serving::Document => {
                    self.document_ref(span);
                    continue;
                }
            };
            if self.serving_callees.contains(&span) {
                continue;
            }
            self.report(
                Diagnostic::error(format!("`{name}` must be called directly"), span)
                    .with_label("used here as a value")
                    .with_help(format!("call it with all its arguments: `{call}`")),
            );
        }
    }

    /// `Http.Contract.openapi`, named at `span`: the document is written from
    /// the contract its `Type.t<'c>` names, so that has to be one.
    fn document_ref(&mut self, span: Span) {
        let Some(ty) = self.out.expr_types.get(&span).cloned() else {
            return;
        };
        let Type::Fun(params, _) = self.subst.resolve(&ty) else {
            return;
        };
        let Some(Type::Con(_, named)) = params.first().map(|p| &p.ty) else {
            return;
        };
        let Some(ty) = named.first() else {
            return;
        };
        let ty = &self.unfold_alias(ty);
        let help = "give it the type `@deriving(Http.Contract)` is written on: \
                    `let api: Type.t<Api.t> = Type.make()`";
        match ty {
            Type::Con(TyCon::Named(id), _)
                if (self.out.contracts.values()).any(|c| c.table == *id) => {}
            Type::Error => {}
            Type::Var(_) => self.report(
                Diagnostic::error(
                    "the contract of `Http.Contract.openapi(...)` is not known",
                    span,
                )
                .with_label("the document of which contract?")
                .with_help(help),
            ),
            _ => {
                let [shown] = self.show(&[ty]).try_into().expect("one");
                self.report(
                    Diagnostic::error(
                        "`Http.Contract.openapi` writes the document of a contract",
                        span,
                    )
                    .with_label(format!("`{shown}` is not one"))
                    .with_help(help),
                );
            }
        }
    }

    /// The calls `Http.client(baseUrl)`: each gives the `client` of a
    /// contract, which its type must say.
    pub(super) fn check_client_calls(&mut self) {
        for span in std::mem::take(&mut self.client_calls) {
            if let Some(ty) = self.out.expr_types.get(&span).cloned() {
                self.client_call(&ty, span);
            }
        }
    }

    fn client_call(&mut self, ret: &Type, span: Span) {
        let ty = self.subst.resolve(ret);
        let help = "write the client type of a contract, which `@deriving(Http.Contract)` \
                    writes beside it: `let api: Api.client = Http.client(url)`";
        match &ty {
            Type::Con(TyCon::Named(id), _) if self.out.clients.contains_key(id) => {}
            Type::Error => {}
            Type::Var(_) => self.report(
                Diagnostic::error("the type of `Http.client(...)` is not known", span)
                    .with_label("a client of which contract?")
                    .with_help(help),
            ),
            _ => {
                let [shown] = self.show(&[&ty]).try_into().expect("one");
                self.report(
                    Diagnostic::error("`Http.client` gives the client of a contract", span)
                        .with_label(format!("`{shown}` is not one"))
                        .with_help(help),
                );
            }
        }
    }
}
