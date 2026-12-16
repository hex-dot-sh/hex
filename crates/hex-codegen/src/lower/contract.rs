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
//! The checker gives the contract ([`hex_types::check::Contract`]); the
//! rest is written in Hex, in `lib/hex/Http.hex`.

use std::collections::HashMap;

use hex_syntax::Span;
use hex_types::check::Contract;
use hex_types::types::Param;
use hex_types::{TyCon, Type};

use super::{slots, Builder, Lowerer};
use crate::ir::{CmpOp, Const, Conv, FuncId, Function, Stmt, Ty, Value, VarId};

const I32: Ty = Ty::Int {
    bits: 32,
    signed: true,
};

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

impl Lowerer<'_> {
    /// The contract of the handlers type `handlers`, with its error type.
    fn contract_of(&self, handlers: &Type) -> Option<(Contract, Type)> {
        let Type::Con(TyCon::Named(id), args) = self.unfold(handlers) else {
            return None;
        };
        let contract = self.checked.contracts.get(&id)?.clone();
        Some((contract, args.first().cloned().unwrap_or(Type::Error)))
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
                        s.shape(read, &[Ty::Obj]);
                        let answer_res = s.field(read, Some(0), Ty::Obj);
                        let ok = s.construct_fields(0, vec![answer_res]);
                        let some = s.some_of(answer, ok, at);
                        s.leave(Stmt::Return(some));
                    });
                    let body_ty = s.cx.ty(body, at);
                    s.shape(read, &[body_ty]);
                    let value = s.field(read, (body_ty != Ty::Unit).then_some(0), body_ty);
                    args.push(value);
                }
                let handled_ty = result(entry.answer.clone(), error.clone());
                let handled_stored = s.cx.ty(&handled_ty, at);
                let handled = s.let_(handled_stored, Value::CallClosure(handler, args));
                let reply = match s.cx.unfold(&entry.answer) {
                    Type::Con(TyCon::Result, _) => "contractResultReply",
                    _ => "contractReply",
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
