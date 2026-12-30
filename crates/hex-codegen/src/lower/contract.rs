//! The code generator's side of `@deriving(Http.Contract)` (D330, T425).
//! For the type `handlers<'e>` of a contract, it writes once:
//!
//! - `contractCall(handlers, req, route)`: by the route's constructor, the
//!   handler of its field, called with the request, the route (whose
//!   parameters are its own object, §7) when it carries them, and the body
//!   when it takes one, read by `Http.contractBody`; its answer is made a
//!   response by `Http.contractReply`, or `Http.contractResultReply` for an
//!   answer that is a `result`. `None` for a route without a contract.
//! - `contractServe(handlers, req)`: the route `req` asks for, read by
//!   `Http.routeParse` at the contract's routes, answered as above.
//! - `contractReads(handlers, req)`: whether `req` asks for a route of the
//!   contract.
//!
//! For the type `client` of a contract (T426), `contractClient(baseUrl)`
//! gives a record of closures, one per route, which capture `baseUrl`:
//! each makes the route from its parameters (their own object) or its
//! constructor, sends it with `Http.clientFetch`, or `Http.clientFetchWith`
//! and the JSON of the body from `Http.clientBody`, and reads the answer
//! with `Http.clientAnswer`, or `Http.clientResultAnswer`.
//!
//! For `Http.Contract.openapi` (T427), on the contract type itself:
//! `contractTable` gives the table of its routes, `contractEntry(i)` the
//! field `i` (its name, its route's constructor, and the schemas of its
//! body, answer and error, from `Http.docSchema`), and `contractField(i,
//! k)` the field `k` of the parameters of that route.
//!
//! The checker gives the contract ([`hex_types::check::Contract`]); the
//! rest is written in Hex, in `lib/hex/Http.hex`.

use std::collections::HashMap;

use hex_syntax::Span;
use hex_types::check::{Contract, ContractEntry};
use hex_types::types::Param;
use hex_types::{TyCon, Type};

use super::{slots, Builder, Lowerer};
use crate::ir::{CmpOp, Const, Conv, FuncId, Function, Stmt, Ty, Value, VarId};

const I32: Ty = Ty::Int {
    bits: 32,
    signed: true,
};

const U64: Ty = Ty::Int {
    bits: 64,
    signed: false,
};

const I64: Ty = Ty::Int {
    bits: 64,
    signed: true,
};

/// What [`Lowerer::doc_function`] writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Doc {
    Entry,
    Field,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Call,
    Serve,
    Reads,
}

fn fun(params: Vec<Type>, ret: Type) -> Type {
    let params = params
        .into_iter()
        .map(|ty| Param {
            label: None,
            optional: false,
            ty,
        })
        .collect();
    Type::Fun(params, Box::new(ret))
}

fn result(ok: Type, error: Type) -> Type {
    Type::Con(TyCon::Result, vec![ok, error])
}

/// Whether the answer of `entry` is a `result`, whose `Error` is a 422, as
/// the type checker sees it: an `opaque` type that stands for one is a type
/// of its own, with its own `Json.Codec` and `Http.Schema`.
fn answers_result(entry: &ContractEntry) -> bool {
    matches!(entry.answer, Type::Con(TyCon::Result, _))
}

impl Lowerer<'_> {
    /// The contract of the handlers type `handlers`, with its error type.
    fn contract_of(&self, handlers: &Type) -> Option<(Contract, Type)> {
        let Type::Con(TyCon::Named(id), args) = self.unfold(handlers) else {
            return None;
        };
        let contract = self.checked.contracts.get(&id)?.clone();
        Some((contract, args.first().cloned().unwrap_or(Type::Error)))
    }

    /// `contractClient(baseUrl)` for the client type `client`, written the
    /// first time.
    fn client_function(&mut self, client: &Type, at: Span) -> Option<FuncId> {
        let client = self.unfold(client);
        let key = format!("contract client {client:?}");
        if let Some(func) = self.wrappers.get(&key) {
            return Some(*func);
        }
        let Type::Con(TyCon::Named(id), _) = &client else {
            return None;
        };
        let contract = self.checked.clients.get(id)?.clone();
        let name = format!("contractClient({})", self.show(&client));
        let func = self.add(Function {
            name: name.clone(),
            export: None,
            conv: Conv::Hex,
            params: vec![VarId(0)],
            ret: Ty::Obj,
            vars: Vec::new(),
            body: Vec::new(),
            entry_cleanup: Vec::new(),
            parts: Vec::new(),
            borrowed: Vec::new(),
            boxes: Vec::new(),
        });
        self.wrappers.insert(key, func);
        let mut codes = Vec::new();
        for (i, entry) in contract.entries.iter().enumerate() {
            codes.push(self.client_call_function(&contract, &client, i, entry, at));
        }
        let mut builder = Builder::new(self, name, HashMap::new());
        builder.vars = vec![Ty::Obj];
        let base = VarId(0);
        let mut calls = Vec::new();
        for code in codes {
            let address = builder.let_(U64, Value::FuncAddr(code));
            calls.push(builder.construct_fields(0, vec![address, base]));
        }
        let made = builder.construct_fields(0, calls);
        builder.leave(Stmt::Return(made));
        let (vars, body) = builder.into_parts();
        let target = &mut self.program.functions[func.0 as usize];
        target.vars = vars;
        target.body = body;
        Some(func)
    }

    /// The code of the closure of `client` for the route `entry`, the
    /// `index`th: it takes the closure, then the route's parameters when
    /// it carries them, then the body when it takes one.
    fn client_call_function(
        &mut self,
        contract: &Contract,
        client: &Type,
        index: usize,
        entry: &ContractEntry,
        at: Span,
    ) -> FuncId {
        let routes = Type::Con(TyCon::Named(contract.routes), Vec::new());
        let route_ty = self.ty(&routes, at);
        let mut vars = vec![Ty::Obj];
        if entry.params {
            vars.push(route_ty);
        }
        let body_ty = entry.body.as_ref().map(|body| self.ty(body, at));
        vars.extend(body_ty);
        let field = (self.record(client).map(|(_, fields)| fields))
            .and_then(|fields| fields.get(index).map(|f| f.name.clone()))
            .unwrap_or_default();
        let name = format!("contractClient({}).{field}", self.show(client));
        let func = self.add(Function {
            name: name.clone(),
            export: None,
            conv: Conv::Hex,
            params: (0..vars.len() as u32).map(VarId).collect(),
            ret: Ty::Obj,
            vars: Vec::new(),
            body: Vec::new(),
            entry_cleanup: Vec::new(),
            parts: Vec::new(),
            borrowed: Vec::new(),
            boxes: Vec::new(),
        });
        let mut builder = Builder::new(self, name, HashMap::new());
        builder.vars = vars;
        builder.client_call_body(entry, &routes, at);
        let (vars, body) = builder.into_parts();
        let target = &mut self.program.functions[func.0 as usize];
        target.vars = vars;
        target.body = body;
        func
    }

    /// The contract whose type is `table`, the record with the derive.
    fn contract_by_table(&self, table: &Type) -> Option<Contract> {
        let Type::Con(TyCon::Named(id), _) = self.unfold(table) else {
            return None;
        };
        (self.checked.contracts.values())
            .find(|c| c.table == id)
            .cloned()
    }

    /// `contractEntry` or `contractField` for the contract type `table`,
    /// which give `ret`, written the first time: it takes the index of
    /// the field, and for `contractField` that of the parameter.
    fn doc_function(&mut self, part: Doc, table: &Type, ret: &Type, at: Span) -> Option<FuncId> {
        let table = self.unfold(table);
        let key = format!("contract doc {part:?} {table:?}");
        if let Some(func) = self.wrappers.get(&key) {
            return Some(*func);
        }
        let contract = self.contract_by_table(&table)?;
        let vars = match part {
            Doc::Entry => vec![I64],
            Doc::Field => vec![I64, I64],
        };
        let name = format!("{part:?}({})", self.show(&table));
        let func = self.add(Function {
            name: name.clone(),
            export: None,
            conv: Conv::Hex,
            params: (0..vars.len() as u32).map(VarId).collect(),
            ret: Ty::Obj,
            vars: Vec::new(),
            body: Vec::new(),
            entry_cleanup: Vec::new(),
            parts: Vec::new(),
            borrowed: Vec::new(),
            boxes: Vec::new(),
        });
        self.wrappers.insert(key, func);
        let mut builder = Builder::new(self, name, HashMap::new());
        builder.vars = vars;
        match part {
            Doc::Entry => builder.doc_entry_body(&contract, &table, ret, at),
            Doc::Field => builder.doc_field_body(&contract, ret, at),
        }
        let (vars, body) = builder.into_parts();
        let target = &mut self.program.functions[func.0 as usize];
        target.vars = vars;
        target.body = body;
        Some(func)
    }

    /// The function writing `part` for the handlers type `handlers`, with
    /// requests of type `request`, written the first time. `answer` is
    /// `option<result<response, 'e>>`.
    fn contract_function(
        &mut self,
        part: Part,
        handlers: &Type,
        request: &Type,
        answer: &Type,
        at: Span,
    ) -> Option<FuncId> {
        let handlers = self.unfold(handlers);
        let key = format!("contract {part:?} {handlers:?}");
        if let Some(func) = self.wrappers.get(&key) {
            return Some(*func);
        }
        let (contract, _) = self.contract_of(&handlers)?;
        let routes = Type::Con(TyCon::Named(contract.routes), Vec::new());
        let route_ty = self.ty(&routes, at);
        let (vars, ret) = match part {
            Part::Call => (vec![Ty::Obj, Ty::Obj, route_ty], Ty::Obj),
            Part::Serve => (vec![Ty::Obj, Ty::Obj], Ty::Obj),
            Part::Reads => (vec![Ty::Obj, Ty::Obj], Ty::Bool),
        };
        let verb = match part {
            Part::Call => "contractCall",
            Part::Serve => "contractServe",
            Part::Reads => "contractReads",
        };
        let func = self.add(Function {
            name: format!("{verb}({})", self.show(&handlers)),
            export: None,
            conv: Conv::Hex,
            params: (0..vars.len() as u32).map(VarId).collect(),
            ret,
            vars: Vec::new(),
            body: Vec::new(),
            entry_cleanup: Vec::new(),
            parts: Vec::new(),
            borrowed: Vec::new(),
            boxes: Vec::new(),
        });
        self.wrappers.insert(key, func);
        let name = self.program.functions[func.0 as usize].name.clone();
        let mut builder = Builder::new(self, name, HashMap::new());
        builder.vars = vars;
        match part {
            Part::Call => builder.contract_call_body(&contract, &handlers, request, answer, at),
            Part::Serve => builder.contract_serve_body(&handlers, request, answer, at),
            Part::Reads => builder.contract_reads_body(&contract, request, at),
        }
        let (vars, body) = builder.into_parts();
        let target = &mut self.program.functions[func.0 as usize];
        target.vars = vars;
        target.body = body;
        Some(func)
    }
}

impl Builder<'_, '_> {
    /// `Http.contractCall`, `Http.contractServe` or `Http.contractReads`
    /// on `args`, whose types are `types`.
    pub(super) fn contract_intrinsic(
        &mut self,
        name: &str,
        args: &[VarId],
        types: &[Type],
        ret: &Type,
        at: Span,
    ) -> VarId {
        let part = match name {
            "contractCall" => Part::Call,
            "contractServe" => Part::Serve,
            _ => Part::Reads,
        };
        let (handlers, request) = (&types[0], &types[1]);
        // `contractReads` answers nothing, so its `ret` is not used.
        match self.cx.contract_function(part, handlers, request, ret, at) {
            Some(func) => {
                let stored = self.cx.program.functions[func.0 as usize].ret;
                self.let_(stored, Value::Call(func, args.to_vec()))
            }
            None => {
                let shown = self.cx.show(handlers);
                self.cx.unsupported(
                    &format!(
                        "`Http.{name}` for `{shown}`, which is not the handlers of a contract"
                    ),
                    "T425",
                    at,
                );
                self.unit()
            }
        }
    }

    /// `Http.contractClient(baseUrl)`, whose type is `ret`.
    pub(super) fn client_intrinsic(&mut self, args: &[VarId], ret: &Type, at: Span) -> VarId {
        match self.cx.client_function(ret, at) {
            Some(func) => self.let_(Ty::Obj, Value::Call(func, args.to_vec())),
            None => {
                let shown = self.cx.show(ret);
                self.cx.unsupported(
                    &format!("`Http.client` for `{shown}`, which is not the client of a contract"),
                    "T426",
                    at,
                );
                self.unit()
            }
        }
    }

    /// A call of the client's closure for `entry`: see
    /// [`Lowerer::client_call_function`].
    fn client_call_body(&mut self, entry: &ContractEntry, routes: &Type, at: Span) {
        let env = VarId(0);
        let stored = [U64, Ty::Obj];
        self.shape(env, 0, &stored);
        let base = self.field(env, slots(&stored)[1], Ty::Obj);
        let route = if entry.params {
            VarId(1)
        } else {
            let tag = self.cx.tags[&entry.constructor];
            self.construct_fields(tag, Vec::new())
        };
        let any = Type::Error;
        let sent = match &entry.body {
            Some(body) => {
                let encoder = fun(vec![body.clone()], any.clone());
                let Some(encode) = self.cx.stdlib_instance("Http", "clientBody", &encoder, at)
                else {
                    return;
                };
                let value = VarId(if entry.params { 2 } else { 1 });
                let json = self.let_(Ty::Obj, Value::Call(encode, vec![value]));
                let fetcher = fun(vec![any.clone(), routes.clone(), any.clone()], any.clone());
                let Some(fetch) = self
                    .cx
                    .stdlib_instance("Http", "clientFetchWith", &fetcher, at)
                else {
                    return;
                };
                self.let_(Ty::Obj, Value::Call(fetch, vec![base, route, json]))
            }
            None => {
                let fetcher = fun(vec![any.clone(), routes.clone()], any.clone());
                let Some(fetch) = self.cx.stdlib_instance("Http", "clientFetch", &fetcher, at)
                else {
                    return;
                };
                self.let_(Ty::Obj, Value::Call(fetch, vec![base, route]))
            }
        };
        let read = if answers_result(entry) {
            "clientResultAnswer"
        } else {
            "clientAnswer"
        };
        let reader = fun(vec![any.clone()], result(entry.answer.clone(), any));
        let Some(read_fn) = self.cx.stdlib_instance("Http", read, &reader, at) else {
            return;
        };
        let answer = self.let_(Ty::Obj, Value::Call(read_fn, vec![sent]));
        self.leave(Stmt::Return(answer));
    }

    /// `Http.contractTable`, `Http.contractEntry` or `Http.contractField`
    /// on `args`, whose types are `types`: the first is `Type.t<'c>`.
    pub(super) fn doc_intrinsic(
        &mut self,
        name: &str,
        args: &[VarId],
        types: &[Type],
        ret: &Type,
        at: Span,
    ) -> VarId {
        // `Type.t<'c>` is opaque: its argument, not what it stands for.
        let table = match &types[0] {
            Type::Con(_, inner) if inner.len() == 1 => inner[0].clone(),
            _ => Type::Error,
        };
        let Some(contract) = self.cx.contract_by_table(&table) else {
            let shown = self.cx.show(&table);
            self.cx.unsupported(
                &format!("`Http.{name}` for `{shown}`, which is not a contract"),
                "T427",
                at,
            );
            return self.unit();
        };
        if name == "contractTable" {
            // The table of the routes; its type parameter only names them.
            let routes = Type::Con(TyCon::Named(contract.routes), Vec::new());
            let wanted = match self.cx.unfold(ret) {
                Type::Con(con, _) => Type::Con(con, vec![routes]),
                other => other,
            };
            return self.computed_value("routeTable", &wanted, at);
        }
        let (part, given) = match name {
            "contractEntry" => (Doc::Entry, vec![args[1]]),
            _ => (Doc::Field, vec![args[1], args[2]]),
        };
        match self.cx.doc_function(part, &table, ret, at) {
            Some(func) => self.let_(Ty::Obj, Value::Call(func, given)),
            None => self.unit(),
        }
    }

    /// The schema of `ty`, from `Http.docSchema`, whose result is of type
    /// `schema`.
    fn doc_schema(&mut self, ty: &Type, schema: &Type, at: Span) -> VarId {
        let opt = Type::Con(TyCon::Option, vec![ty.clone()]);
        let typed = fun(vec![opt.clone()], schema.clone());
        let Some(func) = self.cx.stdlib_instance("Http", "docSchema", &typed, at) else {
            return self.unit();
        };
        let none = self.none_of(&opt, at);
        self.let_(Ty::Obj, Value::Call(func, vec![none]))
    }

    /// `if VarId(0) == index { then }`, and `VarId(1) == inner` too when
    /// it is given.
    fn doc_when(&mut self, index: usize, inner: Option<usize>, then: impl FnOnce(&mut Self)) {
        let want = self.let_(I64, Value::Const(Const::Int(index as i128)));
        let is = self.let_(Ty::Bool, Value::Compare(CmpOp::Eq, VarId(0), want));
        match inner {
            None => self.contract_when(is, then),
            Some(inner) => self.contract_when(is, |s| {
                let want = s.let_(I64, Value::Const(Const::Int(inner as i128)));
                let is = s.let_(Ty::Bool, Value::Compare(CmpOp::Eq, VarId(1), want));
                s.contract_when(is, then);
            }),
        }
    }

    /// `contractEntry(i)`: `Some` of the `docEntry` of the field `i`.
    fn doc_entry_body(&mut self, contract: &Contract, table: &Type, ret: &Type, at: Span) {
        let entry_ty = match self.cx.unfold(ret) {
            Type::Con(TyCon::Option, args) => args[0].clone(),
            _ => Type::Error,
        };
        let Some((tag, parts)) = self.cx.record(&entry_ty) else {
            return;
        };
        let (body_opt, schema) = (parts[2].ty.clone(), parts[3].ty.clone());
        let names: Vec<String> = (self.cx.record(table).map(|(_, fields)| fields))
            .unwrap_or_default()
            .into_iter()
            .map(|f| f.name)
            .collect();
        for (i, entry) in contract.entries.iter().enumerate() {
            let field = names.get(i).cloned().unwrap_or_default();
            self.doc_when(i, None, |s| {
                let name = s.text_const(&field);
                let tag_of = s.cx.tags[&entry.constructor];
                let constructor = s.let_(I64, Value::Const(Const::Int(tag_of.into())));
                let body = match &entry.body {
                    Some(body) => {
                        let made = s.doc_schema(body, &schema, at);
                        s.some_of(&body_opt, made, at)
                    }
                    None => s.none_of(&body_opt, at),
                };
                let (answer, error) = match &entry.answer {
                    Type::Con(TyCon::Result, args) => {
                        let answer = s.doc_schema(&args[0], &schema, at);
                        let error = s.doc_schema(&args[1], &schema, at);
                        (answer, s.some_of(&body_opt, error, at))
                    }
                    other => {
                        let answer = s.doc_schema(other, &schema, at);
                        (answer, s.none_of(&body_opt, at))
                    }
                };
                let made = s.construct_fields(tag, vec![name, constructor, body, answer, error]);
                let some = s.some_of(ret, made, at);
                s.leave(Stmt::Return(some));
            });
        }
        let none = self.none_of(ret, at);
        self.leave(Stmt::Return(none));
    }

    /// `contractField(i, k)`: `Some` of the `docField` of the parameter
    /// `k` of the route of the field `i`.
    fn doc_field_body(&mut self, contract: &Contract, ret: &Type, at: Span) {
        let field_ty = match self.cx.unfold(ret) {
            Type::Con(TyCon::Option, args) => args[0].clone(),
            _ => Type::Error,
        };
        let Some((tag, parts)) = self.cx.record(&field_ty) else {
            return;
        };
        let schema = parts[1].ty.clone();
        for (i, entry) in contract.entries.iter().enumerate() {
            if !entry.params {
                continue;
            }
            let params = Type::Con(TyCon::Named(entry.constructor), Vec::new());
            let fields = (self.cx.record(&params).map(|(_, fields)| fields)).unwrap_or_default();
            for (k, field) in fields.iter().enumerate() {
                // An optional parameter, `q?: string` or `q: option<string>`,
                // has the schema of what it holds.
                let (inner, optional) = match self.cx.unfold(&field.ty) {
                    Type::Con(TyCon::Option, args) => (args[0].clone(), true),
                    other => (other, field.optional),
                };
                self.doc_when(i, Some(k), |s| {
                    let name = s.text_const(&field.name);
                    let made = s.doc_schema(&inner, &schema, at);
                    let optional = s.let_(Ty::Bool, Value::Const(Const::Bool(optional)));
                    let made = s.construct_fields(tag, vec![name, made, optional]);
                    let some = s.some_of(ret, made, at);
                    s.leave(Stmt::Return(some));
                });
            }
        }
        let none = self.none_of(ret, at);
        self.leave(Stmt::Return(none));
    }

    /// `contractCall(handlers, req, route)`.
    fn contract_call_body(
        &mut self,
        contract: &Contract,
        handlers: &Type,
        request: &Type,
        answer: &Type,
        at: Span,
    ) {
        let (h, req, route) = (VarId(0), VarId(1), VarId(2));
        let routes = Type::Con(TyCon::Named(contract.routes), Vec::new());
        let (replied, error) = match self.cx.unfold(answer) {
            Type::Con(TyCon::Option, args) => match self.cx.unfold(&args[0]) {
                Type::Con(TyCon::Result, inner) => (args[0].clone(), inner[1].clone()),
                other => (other, Type::Error),
            },
            other => (other, Type::Error),
        };
        let response = match self.cx.unfold(&replied) {
            Type::Con(TyCon::Result, args) => args[0].clone(),
            _ => Type::Error,
        };
        let (_, fields) = self.cx.record(handlers).unwrap_or((0, Vec::new()));
        let stored: Vec<Ty> = fields.iter().map(|f| self.cx.ty(&f.ty, at)).collect();
        let places = slots(&stored);
        let tag = self.tag_of(route, &routes, at);
        for (i, entry) in contract.entries.iter().enumerate() {
            let want = self.int_const_i32(self.cx.tags[&entry.constructor]);
            let is = self.let_(Ty::Bool, Value::Compare(CmpOp::Eq, tag, want));
            self.contract_when(is, |s| {
                let handler = s.field(h, places[i], stored[i]);
                let mut args = vec![req];
                if entry.params {
                    args.push(route);
                }
                if let Some(body) = &entry.body {
                    let read_ty = result(body.clone(), response.clone());
                    let reader = fun(vec![request.clone()], read_ty.clone());
                    let Some(read_fn) = s.cx.stdlib_instance("Http", "contractBody", &reader, at)
                    else {
                        return;
                    };
                    let read = s.let_(Ty::Obj, Value::Call(read_fn, vec![req]));
                    let read_tag = s.tag_of(read, &read_ty, at);
                    let refused = s.int_const_i32(1);
                    let bad = s.let_(Ty::Bool, Value::Compare(CmpOp::Eq, read_tag, refused));
                    s.contract_when(bad, |s| {
                        s.shape(read, 1, &[Ty::Obj]);
                        let answer_res = s.field(read, Some(0), Ty::Obj);
                        let ok = s.construct_fields(0, vec![answer_res]);
                        let some = s.some_of(answer, ok, at);
                        s.leave(Stmt::Return(some));
                    });
                    let body_ty = s.cx.ty(body, at);
                    s.shape(read, 0, &[body_ty]);
                    let value = s.field(read, (body_ty != Ty::Unit).then_some(0), body_ty);
                    args.push(value);
                }
                let handled_ty = result(entry.answer.clone(), error.clone());
                let handled_stored = s.cx.ty(&handled_ty, at);
                let handled = s.let_(handled_stored, Value::CallClosure(handler, args));
                let reply = if answers_result(entry) {
                    "contractResultReply"
                } else {
                    "contractReply"
                };
                let replier = fun(vec![handled_ty], replied.clone());
                let Some(reply_fn) = s.cx.stdlib_instance("Http", reply, &replier, at) else {
                    return;
                };
                let replied_var = s.let_(Ty::Obj, Value::Call(reply_fn, vec![handled]));
                let some = s.some_of(answer, replied_var, at);
                s.leave(Stmt::Return(some));
            });
        }
        let none = self.none_of(answer, at);
        self.leave(Stmt::Return(none));
    }

    /// `contractServe(handlers, req)`.
    fn contract_serve_body(&mut self, handlers: &Type, request: &Type, answer: &Type, at: Span) {
        let (h, req) = (VarId(0), VarId(1));
        let Some((contract, _)) = self.cx.contract_of(handlers) else {
            return;
        };
        let Some(route) = self.contract_parse(
            contract.routes,
            req,
            request,
            |s| {
                let none = s.none_of(answer, at);
                s.leave(Stmt::Return(none));
            },
            at,
        ) else {
            return;
        };
        let Some(call) = self
            .cx
            .contract_function(Part::Call, handlers, request, answer, at)
        else {
            return;
        };
        let answered = self.let_(Ty::Obj, Value::Call(call, vec![h, req, route]));
        self.leave(Stmt::Return(answered));
    }

    /// `contractReads(handlers, req)`.
    fn contract_reads_body(&mut self, contract: &Contract, request: &Type, at: Span) {
        let req = VarId(1);
        let no = self.let_(Ty::Bool, Value::Const(Const::Bool(false)));
        let Some(route) = self.contract_parse(
            contract.routes,
            req,
            request,
            |s| {
                s.leave(Stmt::Return(no));
            },
            at,
        ) else {
            return;
        };
        let routes = Type::Con(TyCon::Named(contract.routes), Vec::new());
        let tag = self.tag_of(route, &routes, at);
        for entry in &contract.entries {
            let want = self.int_const_i32(self.cx.tags[&entry.constructor]);
            let is = self.let_(Ty::Bool, Value::Compare(CmpOp::Eq, tag, want));
            self.contract_when(is, |s| {
                let yes = s.let_(Ty::Bool, Value::Const(Const::Bool(true)));
                s.leave(Stmt::Return(yes));
            });
        }
        self.leave(Stmt::Return(no));
    }

    /// The route of type `routes` that `req` asks for, read by
    /// `Http.routeParse`; `missing` leaves when it asks for none.
    fn contract_parse(
        &mut self,
        routes: hex_types::DefId,
        req: VarId,
        request: &Type,
        missing: impl FnOnce(&mut Self),
        at: Span,
    ) -> Option<VarId> {
        let routes = Type::Con(TyCon::Named(routes), Vec::new());
        let parsed_ty = Type::Con(TyCon::Option, vec![routes.clone()]);
        let parser = fun(vec![request.clone()], parsed_ty.clone());
        let parse = self.cx.stdlib_instance("Http", "routeParse", &parser, at)?;
        let parsed = self.let_(Ty::Obj, Value::Call(parse, vec![req]));
        let tag = self.tag_of(parsed, &parsed_ty, at);
        let zero = self.int_const_i32(0);
        let none = self.let_(Ty::Bool, Value::Compare(CmpOp::Eq, tag, zero));
        self.contract_when(none, missing);
        let stored = self.cx.ty(&routes, at);
        Some(self.payload_of(parsed, &parsed_ty, stored, at))
    }

    fn int_const_i32(&mut self, n: u32) -> VarId {
        self.let_(I32, Value::Const(Const::Int(n.into())))
    }

    /// `if cond { then }`.
    fn contract_when(&mut self, cond: VarId, then: impl FnOnce(&mut Self)) {
        let (then, _) = self.nested(then);
        self.push(Stmt::If {
            cond,
            then,
            else_: Vec::new(),
        });
    }
}
