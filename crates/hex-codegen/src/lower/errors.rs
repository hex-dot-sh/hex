//! Errors (T49): `try`, the conversions it makes (D16), `Error.t` and what
//! happens when `main` returns an error (D7).
//!
//! `try x` reads the tag of `x`: `Ok` gives its value, `Error` returns from
//! the function with the error converted to the function's error type.
//! The conversion is the first that fits, as type checking chose it: none
//! for the same type, the constructor `@deriving(From)` made for a type
//! that wraps it, or `Error.t`. An error that is already an `Error.t` stays
//! as it is; any other becomes `Error.make` of its Show.
//!
//! `Error.t` is written in Hex in `lib/core/Error.hex`; its Show is the
//! chain of stdlib §3, built there by the private function `text`.

use std::collections::HashMap;

use hex_syntax::ast::Expr;
use hex_syntax::Span;
use hex_types::types::{substitute, Param};
use hex_types::{Conversion, DefId, TyCon, TyVar, Type};

use super::arrays::{I64, U64};
use super::{Builder, Lowerer};
use crate::ir::{CmpOp, Const, Conv, FuncId, Function, Stmt, Ty, Value, VarId};

const I32: Ty = Ty::Int {
    bits: 32,
    signed: true,
};

impl Lowerer<'_> {
    /// Whether `ty` is `Error.t`.
    pub(super) fn is_error_t(&self, ty: &Type) -> bool {
        match self.unfold(ty) {
            Type::Con(TyCon::Named(id), _) => Some(id) == self.res.error_type,
            _ => false,
        }
    }

    /// The instance of the function `name` of `lib/core/Error.hex`.
    fn error_function(&mut self, name: &str, at: Span) -> Option<FuncId> {
        let id = (0..self.res.defs.len() as u32).map(DefId).find(|id| {
            let def = self.res.def(*id);
            def.name == name
                && self.res.stdlib_files.contains(&def.file)
                && self.res.file_modules[def.file as usize] == "Error"
                && self.bodies.contains_key(id)
        })?;
        Some(self.instance(id, HashMap::new(), at))
    }

    /// `hex_main`, which the runtime calls with the program's arguments:
    /// computes the top-level values, runs `main` and returns the tag of
    /// its `result` as the exit status,
    /// 0 for `Ok` and 1 for `Error`, after writing an error to stderr as
    /// `error: <Show>` (D7).
    /// `main` is used at the types `at` ([`hex_types::main_at`]).
    pub(super) fn entry(&mut self, main: FuncId, main_id: DefId, at: &HashMap<TyVar, Type>) {
        let error_type = match substitute(&self.checked.def_types[&main_id].ty, at) {
            Type::Fun(_, ret) => match self.unfold(&ret) {
                Type::Con(TyCon::Result, args) => args[1].clone(),
                _ => Type::Error,
            },
            _ => Type::Error,
        };
        let func = self.add(Function {
            name: "hex_main".to_string(),
            export: Some("hex_main"),
            conv: Conv::C,
            params: Vec::new(),
            ret: I32,
            vars: Vec::new(),
            body: Vec::new(),
            entry_cleanup: Vec::new(),
            parts: Vec::new(),
            borrowed: Vec::new(),
            boxes: Vec::new(),
        });
        let init = self.init_function();
        let release = self.release_function();
        let mut b = Builder::new(self, "hex_main".to_string(), HashMap::new());
        let args = b.var(Ty::Obj);
        if let Some(init) = init {
            b.let_(Ty::Unit, Value::Call(init, Vec::new()));
        }
        let result = b.let_(Ty::Obj, Value::Call(main, vec![args]));
        let status = b.let_(I32, Value::Tag(result));
        let one = b.let_(I32, Value::Const(Const::Int(1)));
        let failed = b.let_(Ty::Bool, Value::Compare(CmpOp::Eq, status, one));
        // A program that reads flags also prints the `--help` it was asked
        // for, with status 0 (D126).
        let flags =
            b.cx.stdlib_instance("Flag", "reportMain", &Type::Error, Span::empty(0));
        let (report, _) = b.nested(|s| {
            let stored = s.cx.ty(&error_type, Span::empty(0));
            s.shape(result, 1, &[stored]);
            let error = s.field(result, (stored != Ty::Unit).then_some(0), stored);
            let Some(text) = s.show(error, &error_type, Span::empty(0)) else {
                return;
            };
            if let Some(report) = flags {
                let reported = s.let_(I64, Value::Call(report, vec![text]));
                let narrowed = s.let_(I32, Value::IntToInt(reported));
                s.push(Stmt::Assign(status, narrowed));
                return;
            }
            let id = s.cx.string("error: ");
            let prefix = s.let_(Ty::Obj, Value::Const(Const::Str(id)));
            let line = s.let_(
                Ty::Obj,
                Value::Runtime("hex_string_concat", vec![prefix, text]),
            );
            s.let_(
                Ty::Unit,
                Value::Runtime("hex_console_error_string", vec![line]),
            );
        });
        b.push(Stmt::If {
            cond: failed,
            then: report,
            else_: Vec::new(),
        });
        b.let_(Ty::Unit, Value::Call(release, Vec::new()));
        b.leave(Stmt::Return(status));
        let (vars, body) = b.into_parts();
        let target = &mut self.program.functions[func.0 as usize];
        target.params = vec![args];
        target.vars = vars;
        target.body = body;
    }
}

impl Builder<'_, '_> {
    /// `try value catch { arms }` at `expr` (§11, D410); in tail position
    /// the value and each arm's are returned.
    pub(super) fn catch(
        &mut self,
        expr: &Expr,
        value: &Expr,
        arms: &[hex_syntax::ast::Arm],
        tail: bool,
    ) -> VarId {
        let tried = self.expr(value);
        let (ok_type, error_type) = match self.cx.unfold(&self.type_at(value.span)) {
            Type::Con(TyCon::Result, args) => (args[0].clone(), args[1].clone()),
            _ => (Type::Error, Type::Error),
        };
        let result_ty = if tail {
            Ty::Unit
        } else {
            self.ty_at(expr.span)
        };
        let result = self.var(result_ty);
        let tag = self.let_(I32, Value::Tag(tried));
        let zero = self.let_(I32, Value::Const(Const::Int(0)));
        let ok = self.let_(Ty::Bool, Value::Compare(CmpOp::Eq, tag, zero));
        let payload = |s: &mut Self, tag: u32, ty: &Type| {
            let stored = s.cx.ty(ty, value.span);
            s.shape(tried, tag, &[stored]);
            s.field(tried, (stored != Ty::Unit).then_some(0), stored)
        };
        let (then, _) = self.nested(|s| {
            let value = payload(s, 0, &ok_type);
            if tail {
                s.return_(value);
            } else {
                s.push(Stmt::Assign(result, value));
            }
        });
        let (else_, _) = self.nested(|s| {
            let error = payload(s, 1, &error_type);
            s.arms(error, &error_type, arms, (!tail).then_some(result));
        });
        self.push(Stmt::If {
            cond: ok,
            then,
            else_,
        });
        self.dead |= tail;
        result
    }

    /// `try value` at `expr` (§11, D16).
    pub(super) fn try_(&mut self, expr: &Expr, value: &Expr) -> VarId {
        let result = self.expr(value);
        let (ok_type, from) = match self.cx.unfold(&self.type_at(value.span)) {
            Type::Con(TyCon::Result, args) => (args[0].clone(), args[1].clone()),
            _ => (Type::Error, Type::Error),
        };
        let to = match self.cx.unfold(&self.ret) {
            Type::Con(TyCon::Result, args) => args[1].clone(),
            _ => Type::Error,
        };
        let tag = self.let_(I32, Value::Tag(result));
        let zero = self.let_(I32, Value::Const(Const::Int(0)));
        let ok = self.let_(Ty::Bool, Value::Compare(CmpOp::Eq, tag, zero));
        let (failed, _) = self.nested(|s| {
            let stored = s.cx.ty(&from, value.span);
            s.shape(result, 1, &[stored]);
            let error = s.field(result, (stored != Ty::Unit).then_some(0), stored);
            let converted = s.convert_error(error, &from, &to, expr.span);
            let returned = s.construct_fields(1, vec![converted]);
            s.return_(returned);
        });
        self.push(Stmt::If {
            cond: ok,
            then: Vec::new(),
            else_: failed,
        });
        let stored = self.cx.ty(&ok_type, expr.span);
        self.shape(result, 0, &[stored]);
        self.field(result, (stored != Ty::Unit).then_some(0), stored)
    }

    /// `error`, of type `from`, as an error of type `to` (D16), the way the
    /// type checker chose for the `try` at `at`.
    fn convert_error(&mut self, error: VarId, from: &Type, to: &Type, at: Span) -> VarId {
        let checked = self.cx.checked;
        match self.cx.notes(at).conversions.get(&at) {
            Some(Conversion::Same) => error,
            Some(Conversion::Show) => self.as_error_value(error, from, at),
            // An `impl From<from> for to` (§11, T101).
            Some(Conversion::Impl(index)) => {
                let record = &checked.impls[*index];
                let (_, operation) = record.members[0];
                // A constructor, in one `@deriving(From)` gives.
                if let Some(&tag) = self.cx.tags.get(&operation) {
                    return self.construct_fields(tag, vec![error]);
                }
                let Some(mut subst) = self.cx.head_at(record, to, &[Some(from)], self.file) else {
                    unreachable!("the type checker found the `impl` that fits");
                };
                let scheme = &checked.def_types[&operation];
                self.cx.bind_declared(scheme, &mut subst, self.file);
                let concrete = substitute(&scheme.ty, &subst);
                let func = (self.cx).operation_function(operation, subst, &concrete, at);
                // An `opaque` type of a number is stored as one.
                let stored = self.cx.ty(to, at);
                self.let_(stored, Value::Call(func, vec![error]))
            }
            None => {
                self.cx
                    .unsupported("this conversion of an error", "a later milestone", at);
                error
            }
        }
    }

    /// `error`, of type `from`, as an `Error.t`: itself, or an `Error.t`
    /// whose message is its Show (D16).
    pub(super) fn as_error_value(&mut self, error: VarId, from: &Type, at: Span) -> VarId {
        if self.cx.is_error_t(from) {
            return error;
        }
        // `try` does the same in every file, and for an `'e` too: an
        // `opaque` type is shown by its own `impl`.
        let outer = std::mem::replace(&mut self.variable, true);
        let text = self.show(error, from, at);
        self.variable = outer;
        let Some(text) = text else {
            return error;
        };
        let Some(make) = self.cx.error_function("make", at) else {
            self.cx.unsupported("`Error.make`", "T49", at);
            return error;
        };
        self.let_(Ty::Obj, Value::Call(make, vec![text]))
    }

    /// The Show of the `Error.t` in `value` at the top level: its chain of
    /// causes (stdlib §3).
    pub(super) fn show_error_t(&mut self, value: VarId, at: Span) -> VarId {
        match self.cx.error_function("text", at) {
            Some(text) => self.let_(Ty::Obj, Value::Call(text, vec![value])),
            None => value,
        }
    }

    /// Adds the Show of the `Error.t` in `value` to the buffer `buf`, in a
    /// derived function, which borrows `value` and counts by hand.
    pub(super) fn show_error_t_into(&mut self, value: VarId, buf: VarId, at: Span) {
        let Some(text) = self.cx.error_function("text", at) else {
            return;
        };
        // The call takes a reference of its own.
        self.push(Stmt::Inc(value));
        let shown = self.let_(Ty::Obj, Value::Call(text, vec![value]));
        self.let_(Ty::Unit, Value::Runtime("hex_buf_text", vec![buf, shown]));
        self.push(Stmt::Dec(shown));
    }
}

impl Lowerer<'_> {
    /// The `hex_main` of a test program (T76): registers each test with
    /// `Test.registerUnit` or `Test.registerResult`, which runs it as a
    /// `() => unit`, then runs them all; its status is the runner's.
    pub(super) fn test_entry(&mut self) {
        let func = self.add(Function {
            name: "hex_main".to_string(),
            export: Some("hex_main"),
            conv: Conv::C,
            params: Vec::new(),
            ret: I32,
            vars: Vec::new(),
            body: Vec::new(),
            entry_cleanup: Vec::new(),
            parts: Vec::new(),
            borrowed: Vec::new(),
            boxes: Vec::new(),
        });
        let init = self.init_function();
        let release = self.release_function();
        // The examples in doc comments run as tests, each under the name
        // of its item (D114).
        let tests: Vec<(DefId, String)> = (self.res.tests.iter())
            .map(|&id| (id, self.res.def(id).name.clone()))
            .chain(self.res.doc_examples.iter().cloned())
            .collect();
        let examples: Vec<(DefId, String, Span)> = self
            .res
            .examples
            .iter()
            .filter_map(|example| {
                example
                    .output
                    .as_ref()
                    .map(|(text, at)| (example.id, text.clone(), *at))
            })
            .collect();
        let mut b = Builder::new(self, "hex_main".to_string(), HashMap::new());
        let args = b.var(Ty::Obj);
        // The coverage counters first (T164): a top-level value may run
        // a closure that marks them.
        if let Some(described) = b.cx.cover.as_ref().map(|plan| plan.describe()) {
            let counters = b.let_(U64, Value::CoverCounters);
            let text = b.cx.string(&described);
            let text = b.let_(Ty::Obj, Value::Const(Const::Str(text)));
            b.let_(
                Ty::Unit,
                Value::Runtime("hex_test_cover", vec![counters, text]),
            );
        }
        if let Some(init) = init {
            b.let_(Ty::Unit, Value::Call(init, Vec::new()));
        }
        for (id, name) in tests {
            let Some(scheme) = b.cx.checked.def_types.get(&id) else {
                continue;
            };
            // The error of a test that ends in `Ok()` may be any type: it
            // is `unit`, as that of `main` is.
            let at: HashMap<TyVar, Type> =
                (scheme.vars.iter().map(|var| (*var, Type::unit()))).collect();
            let Type::Fun(_, ret) = b.cx.unfold(&substitute(&scheme.ty, &at)) else {
                continue;
            };
            let span = b.cx.res.def(id).span.unwrap_or(Span::empty(0));
            // The test as a closure, as when it is named as a value.
            let instance = b.cx.instance(id, at, span);
            let stored = b.cx.ty(&ret, span);
            let code = b.cx.function_code(instance, &[], stored);
            let address = b.let_(U64, Value::FuncAddr(code));
            let closure = b.construct_fields(0, vec![address]);
            let text = b.cx.string(&name);
            let text = b.let_(Ty::Obj, Value::Const(Const::Str(text)));
            let register = match b.cx.unfold(&ret) {
                Type::Con(TyCon::Result, _) => "registerResult",
                _ => "registerUnit",
            };
            let signature = Type::Fun(
                vec![
                    Param::positional(Type::con(TyCon::String)),
                    Param::positional(Type::Fun(Vec::new(), ret.clone())),
                ],
                Box::new(Type::unit()),
            );
            let Some(f) = b.cx.stdlib_instance("Test", register, &signature, span) else {
                b.cx.unsupported("this test", "T76", span);
                continue;
            };
            b.let_(Ty::Unit, Value::Call(f, vec![text, closure]));
        }
        // A model check is a test that fails when the report it returns
        // has a problem: `Formal.registerVerify` wraps it (D267 (c)). The
        // program of `hex verify --play` or `--html`, which loads
        // `FormalPlay` or `FormalHtml`, hands every model check to that
        // module instead, then registers the one test that computes their
        // reports and serves or writes them (stdlib §7).
        let handed: Option<(&str, Type)> =
            ["FormalPlay", "FormalHtml"].into_iter().find_map(|name| {
                let scheme = b.cx.stdlib_scheme(name, "models")?;
                if b.cx.res.verifies.is_empty() {
                    return None;
                }
                match b.cx.unfold(&scheme) {
                    Type::Fun(_, all) => Some((name, *all)),
                    _ => None,
                }
            });
        let mut played = None;
        if let Some((name, all)) = &handed {
            let signature = Type::Fun(Vec::new(), Box::new(all.clone()));
            let span = Span::empty(0);
            if let Some(f) = b.cx.stdlib_instance(name, "models", &signature, span) {
                let ty = b.cx.ty(all, span);
                played = Some((b.let_(ty, Value::Call(f, Vec::new())), ty));
            }
        }
        for id in b.cx.res.verifies.clone() {
            let Some(scheme) = b.cx.checked.def_types.get(&id) else {
                continue;
            };
            let Type::Fun(_, ret) = b.cx.unfold(&scheme.ty.clone()) else {
                continue;
            };
            let span = b.cx.res.def(id).span.unwrap_or(Span::empty(0));
            let name = b.cx.res.def(id).name.clone();
            let instance = b.cx.instance(id, HashMap::new(), span);
            let stored = b.cx.ty(&ret, span);
            let code = b.cx.function_code(instance, &[], stored);
            let address = b.let_(U64, Value::FuncAddr(code));
            let closure = b.construct_fields(0, vec![address]);
            let name_id = b.cx.string(&name);
            let text = b.let_(Ty::Obj, Value::Const(Const::Str(name_id)));
            let place = b.cx.place_text(span);
            let place_id = b.cx.string(&place);
            let place = b.let_(Ty::Obj, Value::Const(Const::Str(place_id)));
            if let (Some((name, all)), Some((models, ty))) = (&handed, played) {
                let signature = Type::Fun(
                    vec![
                        Param::positional(all.clone()),
                        Param::positional(Type::con(TyCon::String)),
                        Param::positional(Type::Fun(Vec::new(), ret.clone())),
                        Param::positional(Type::con(TyCon::String)),
                    ],
                    Box::new(all.clone()),
                );
                let Some(f) = b.cx.stdlib_instance(name, "add", &signature, span) else {
                    let task = if *name == "FormalHtml" {
                        "FV28"
                    } else {
                        "FV23"
                    };
                    b.cx.unsupported("this model check", task, span);
                    continue;
                };
                let more = b.let_(ty, Value::Call(f, vec![models, text, closure, place]));
                played = Some((more, ty));
                continue;
            }
            let signature = Type::Fun(
                vec![
                    Param::positional(Type::con(TyCon::String)),
                    Param::positional(Type::Fun(Vec::new(), ret.clone())),
                    Param::positional(Type::con(TyCon::String)),
                ],
                Box::new(Type::unit()),
            );
            let Some(f) =
                b.cx.stdlib_instance("Formal", "registerVerify", &signature, span)
            else {
                b.cx.unsupported("this model check", "FV7", span);
                continue;
            };
            b.let_(Ty::Unit, Value::Call(f, vec![text, closure, place]));
        }
        if let (Some((name, all)), Some((models, _))) = (&handed, played) {
            let signature = Type::Fun(vec![Param::positional(all.clone())], Box::new(Type::unit()));
            let span = Span::empty(0);
            if let Some(f) = b.cx.stdlib_instance(name, "serve", &signature, span) {
                b.let_(Ty::Unit, Value::Call(f, vec![models]));
            }
        }
        for (id, output, at) in examples {
            let Some(scheme) = b.cx.checked.def_types.get(&id) else {
                continue;
            };
            let Type::Fun(_, ret) = b.cx.unfold(&scheme.ty.clone()) else {
                continue;
            };
            let span = b.cx.res.def(id).span.unwrap_or(at);
            let name = b.cx.res.def(id).name.clone();
            let instance = b.cx.instance(id, HashMap::new(), span);
            let stored = b.cx.ty(&ret, span);
            let code = b.cx.function_code(instance, &[], stored);
            let address = b.let_(U64, Value::FuncAddr(code));
            let closure = b.construct_fields(0, vec![address]);
            let name_id = b.cx.string(&name);
            let text = b.let_(Ty::Obj, Value::Const(Const::Str(name_id)));
            let caller = b.cx.unit_caller();
            let call = b.let_(U64, Value::FuncAddr(caller));
            let expected_id = b.cx.string(&output);
            let expected = b.let_(Ty::Obj, Value::Const(Const::Str(expected_id)));
            let place = b.cx.place_text(at);
            let place_id = b.cx.string(&place);
            let place = b.let_(Ty::Obj, Value::Const(Const::Str(place_id)));
            b.let_(
                Ty::Unit,
                Value::Runtime(
                    "hex_test_add_example",
                    vec![text, closure, call, expected, place],
                ),
            );
        }
        for id in b.cx.res.benches.clone() {
            let span = b.cx.res.def(id).span.unwrap_or(Span::empty(0));
            let name = b.cx.res.def(id).name.clone();
            let instance = b.cx.instance(id, HashMap::new(), span);
            let code = b.cx.function_code(instance, &[], Ty::Unit);
            let address = b.let_(U64, Value::FuncAddr(code));
            let closure = b.construct_fields(0, vec![address]);
            let name_id = b.cx.string(&name);
            let text = b.let_(Ty::Obj, Value::Const(Const::Str(name_id)));
            let caller = b.cx.unit_caller();
            let call = b.let_(U64, Value::FuncAddr(caller));
            b.let_(
                Ty::Unit,
                Value::Runtime("hex_test_add_bench", vec![text, closure, call]),
            );
        }
        for id in b.cx.res.fuzzes.clone() {
            let span = b.cx.res.def(id).span.unwrap_or(Span::empty(0));
            let place = b.cx.place_text(span);
            let file = place.split(':').next().unwrap_or("");
            let dir = std::path::Path::new(file)
                .parent()
                .map(|d| d.display().to_string())
                .unwrap_or_default();
            b.register_fuzz(id, &dir);
        }
        let status = b.let_(I32, Value::Runtime("hex_test_main", Vec::new()));
        b.let_(Ty::Unit, Value::Call(release, Vec::new()));
        b.leave(Stmt::Return(status));
        let (vars, body) = b.into_parts();
        let target = &mut self.program.functions[func.0 as usize];
        target.params = vec![args];
        target.vars = vars;
        target.body = body;
    }
}
