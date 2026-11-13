//! `Bytes` and `Bytes.Builder` (T117, D90).
//!
//! A buffer is an object pointing at its bytes. `slice` shares that
//! buffer. `push` and `append` change a place, and copy the buffer first
//! unless it owns its bytes and nothing else refers to it.

use hex_syntax::ast::Expr;
use hex_syntax::Span;

use super::Builder;
use crate::ir::{Stmt, Ty, Value, VarId};

impl Builder<'_, '_> {
    /// Replaces the buffer in `var` with a copy unless it can be changed
    /// in place.
    pub(super) fn make_bytes_unique(&mut self, var: VarId) {
        let unique = self.let_(Ty::Bool, Value::Runtime("hex_bytes_is_unique", vec![var]));
        let (else_, _) = self.nested(|s| {
            let copy = s.let_(Ty::Obj, Value::Runtime("hex_bytes_copy", vec![var]));
            s.push(Stmt::Assign(var, copy));
        });
        self.push(Stmt::If {
            cond: unique,
            then: Vec::new(),
            else_,
        });
    }

    /// `Bytes.Builder.push(place, byte)`. Panics at the call when `byte`
    /// is outside 0 to 255.
    pub(super) fn push_byte(&mut self, place: &Expr, value: &Expr, span: Span) -> VarId {
        let value = self.expr(value);
        let args = vec![value];
        let ok = self.let_(Ty::Bool, Value::Runtime("hex_byte_ok", args.clone()));
        let at = self.cx.loc(span);
        let (refused, _) = self.nested(|s| {
            let message = Value::Runtime("hex_byte_message", args.clone());
            let message = s.let_(Ty::Obj, message);
            s.leave(Stmt::Panic(message, at));
        });
        self.push(Stmt::If {
            cond: ok,
            then: Vec::new(),
            else_: refused,
        });
        self.modify(place, &mut |s, buf, _| {
            s.make_bytes_unique(buf);
            s.let_(Ty::Unit, Value::Runtime("hex_bytes_push", vec![buf, value]));
        });
        self.unit()
    }

    /// `Bytes.Builder.append(place, bytes)`.
    pub(super) fn append_bytes(&mut self, place: &Expr, value: &Expr) -> VarId {
        let value = self.expr(value);
        self.modify(place, &mut |s, buf, _| {
            s.make_bytes_unique(buf);
            s.let_(
                Ty::Unit,
                Value::Runtime("hex_bytes_append", vec![buf, value]),
            );
        });
        self.unit()
    }
}
