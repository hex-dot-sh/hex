//! The stdlib declarations without a body (T46): each becomes a few
//! instructions or a call to the runtime.
//!
//! Most of the stdlib is written in Hex in `lib/std` and compiled with the
//! program like any module: only the functions used, one instance per list
//! of types. What Hex cannot write itself is declared there without a body
//! (D33) and lowered here, on arguments already computed, so the same code
//! serves a call and a function value (`xs->Array.forEach(Console.log)`).
//! `Array.push` changes a place (D9), so it is lowered from its argument
//! expressions instead (see `Builder::push_element`).

use hex_syntax::ast::Expr;
use hex_syntax::Span;
use hex_types::{DefId, Type};

use super::arrays::U64;
use super::Builder;
use crate::backend::element_size;
use crate::ir::{Const, Conv, Function, Stmt, Ty, Value, VarId};

/// The declarations the runtime implements: module, name, and the runtime
/// function, which borrows its arguments and returns a new object.
const RUNTIME: &[(&str, &str, &str)] = &[
    ("Array", "join", "hex_array_join"),
    ("String", "length", "hex_string_length"),
];

impl Builder<'_, '_> {
    /// The call of the bodiless stdlib declaration `module.name` with
    /// `args` of types `types`, giving a `ret`; `None` when it has no
    /// lowering yet.
    pub(super) fn intrinsic(
        &mut self,
        (module, name): (&str, &str),
        args: &[VarId],
        types: &[Type],
        ret: &Type,
        span: Span,
    ) -> Option<VarId> {
        let stored = self.cx.ty(ret, span);
        Some(match ((module, name), args) {
            // `compare(a, b)` from Ord (D12).
            (("", "compare"), [a, b]) => self.ordering(*a, *b, &types[0], span),
            // Conversions are single instructions (§2).
            (("Int", "toFloat"), [n]) => self.let_(stored, Value::IntToFloat(*n)),
            // Any value with Show, as text (D12).
            (("Console", "log" | "error"), [value]) => {
                let symbol = if name == "log" {
                    "hex_console_log_string"
                } else {
                    "hex_console_error_string"
                };
                let text = self.show(*value, &types[0], span)?;
                self.let_(stored, Value::Runtime(symbol, vec![text]))
            }
            (("Array", "length"), [array]) => self.let_(stored, Value::Length(*array)),
            // An empty array with room for `n` elements, for the stdlib.
            (("Array", "withCapacity"), [n]) => {
                let element = self.cx.element_type(ret)?;
                let element = self.cx.ty(&element, span);
                let size = element_size(element);
                let size = self.let_(U64, Value::Const(Const::Int(size.into())));
                let objects = Const::Bool(element == Ty::Obj);
                let objects = self.let_(Ty::Bool, Value::Const(objects));
                self.let_(
                    Ty::Obj,
                    Value::Runtime("hex_array_with_capacity", vec![*n, size, objects]),
                )
            }
            _ => {
                let (_, _, symbol) = RUNTIME
                    .iter()
                    .find(|(m, n, _)| (*m, *n) == (module, name))?;
                self.let_(stored, Value::Runtime(symbol, args.to_vec()))
            }
        })
    }

    /// The bodiless stdlib declaration `id`, used as a function value at
    /// `expr`: a closure whose code lowers it on its parameters.
    pub(super) fn intrinsic_value(&mut self, expr: &Expr, id: DefId) -> VarId {
        let def = self.cx.res.def(id);
        let module = self.cx.res.file_modules[def.file as usize].clone();
        let name = def.name.clone();
        let shown = if module.is_empty() {
            format!("`{name}`")
        } else {
            format!("`{module}.{name}`")
        };
        let used = self.type_at(expr.span);
        let Type::Fun(params, ret) = self.cx.unfold(&used) else {
            self.cx
                .unsupported(&format!("{shown} as a value"), "T47–T50", expr.span);
            return self.unit();
        };
        if self.cx.res.inout.contains_key(&id) {
            // It changes its caller's variable, which a value cannot do.
            self.cx.unsupported(
                &format!("{shown} as a value"),
                "a later milestone",
                expr.span,
            );
            return self.unit();
        }
        let key = format!("intrinsic {} {used:?}", id.0);
        let code = match self.cx.wrappers.get(&key) {
            Some(code) => *code,
            None => {
                let types: Vec<Type> = params.into_iter().map(|p| p.ty).collect();
                let stored: Vec<Ty> = types.iter().map(|t| self.cx.ty(t, expr.span)).collect();
                let ret_stored = self.cx.ty(&ret, expr.span);
                let label = format!("{}.value", shown.trim_matches('`'));
                let code = self.cx.add(Function {
                    name: label.clone(),
                    export: None,
                    conv: Conv::Hex,
                    params: Vec::new(),
                    ret: ret_stored,
                    vars: Vec::new(),
                    body: Vec::new(),
                });
                self.cx.wrappers.insert(key, code);
                let mut inner = Builder::new(self.cx, label, self.subst.clone());
                let mut params = vec![inner.var(Ty::Obj)];
                params.extend(stored.iter().map(|t| inner.var(*t)));
                let lowered =
                    inner.intrinsic((&module, &name), &params[1..], &types, &ret, expr.span);
                match lowered {
                    Some(result) => {
                        inner.leave(Stmt::Return(result));
                    }
                    None => {
                        inner.cx.unsupported(&shown, "T47–T50", expr.span);
                        inner.leave(Stmt::Unreachable);
                    }
                }
                let (vars, body) = (inner.vars, inner.body);
                let target = &mut self.cx.program.functions[code.0 as usize];
                target.params = params;
                target.vars = vars;
                target.body = body;
                code
            }
        };
        let address = self.let_(U64, Value::FuncAddr(code));
        self.construct_fields(0, vec![address])
    }
}
