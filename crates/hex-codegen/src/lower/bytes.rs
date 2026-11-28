//! `Bytes` (T117, T118, D90, D94).
//!
//! A buffer is an object pointing at its bytes. `slice` shares that
//! buffer. `push`, `append` and the `write...` functions change a place,
//! and copy the buffer first unless it owns its bytes and nothing else
//! refers to it.

use hex_syntax::ast::Expr;
use hex_syntax::Span;

use super::Builder;
use crate::ir::{CmpOp, Const, Stmt, Ty, Value, VarId};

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

    /// The `Bytes` functions that change a place: `push`, `append`, and
    /// `writeUInt32BE` and the others; `None` for any other function.
    pub(super) fn bytes_inout(
        &mut self,
        name: &str,
        values: &[&Expr],
        span: Span,
    ) -> Option<VarId> {
        Some(match values {
            [place, value] if name == "push" => self.push_byte(place, value, span),
            [place, value] if name == "append" => self.append_bytes(place, value),
            [place, offset, value] => {
                let (width, flags) = write_shape(name)?;
                self.write_number(place, offset, value, width, flags, span)
            }
            _ => return None,
        })
    }

    /// `Bytes.writeUInt16BE(place, offset, value)` and the others: writes
    /// in place, then panics at the call when the write was refused.
    fn write_number(
        &mut self,
        place: &Expr,
        offset: &Expr,
        value: &Expr,
        width: i64,
        flags: i64,
        span: Span,
    ) -> VarId {
        let site = self.place(place);
        let offset = self.expr(offset);
        let value = self.expr(value);
        let width = self.let_(
            Ty::Int {
                bits: 64,
                signed: true,
            },
            Value::Const(Const::Int(width.into())),
        );
        let flags = self.let_(
            Ty::Int {
                bits: 64,
                signed: true,
            },
            Value::Const(Const::Int(flags.into())),
        );
        let status = self.var(Ty::Int {
            bits: 64,
            signed: true,
        });
        self.modify(place, site, &mut |s, buf, _| {
            s.make_bytes_unique(buf);
            let args = vec![buf, offset, width, flags, value];
            let written = s.let_(
                Ty::Int {
                    bits: 64,
                    signed: true,
                },
                Value::Runtime("hex_bytes_write", args),
            );
            s.push(Stmt::Assign(status, written));
        });
        let done = self.let_(
            Ty::Int {
                bits: 64,
                signed: true,
            },
            Value::Const(Const::Int(-1)),
        );
        let ok = self.let_(Ty::Bool, Value::Compare(CmpOp::Eq, status, done));
        let at = self.cx.loc(span);
        let (refused, _) = self.nested(|s| {
            let args = vec![status, offset, width, flags, value];
            let message = s.let_(Ty::Obj, Value::Runtime("hex_bytes_write_message", args));
            s.leave(Stmt::Panic(message, at));
        });
        self.push(Stmt::If {
            cond: ok,
            then: Vec::new(),
            else_: refused,
        });
        self.unit()
    }

    /// `Bytes.push(place, byte)`. Panics at the call when `byte` is
    /// outside 0 to 255.
    pub(super) fn push_byte(&mut self, place: &Expr, value: &Expr, span: Span) -> VarId {
        let site = self.place(place);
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
        self.modify(place, site, &mut |s, buf, _| {
            s.make_bytes_unique(buf);
            s.let_(Ty::Unit, Value::Runtime("hex_bytes_push", vec![buf, value]));
        });
        self.unit()
    }

    /// `Bytes.append(place, bytes)`.
    pub(super) fn append_bytes(&mut self, place: &Expr, value: &Expr) -> VarId {
        let site = self.place(place);
        let value = self.expr(value);
        self.modify(place, site, &mut |s, buf, _| {
            s.make_bytes_unique(buf);
            s.let_(
                Ty::Unit,
                Value::Runtime("hex_bytes_append", vec![buf, value]),
            );
        });
        self.unit()
    }
}

/// The width in bytes and the flags (1 signed, 2 little-endian) of
/// `writeUInt16BE` and the other `write...` functions.
fn write_shape(name: &str) -> Option<(i64, i64)> {
    let rest = name.strip_prefix("write")?;
    let (signed, rest) = match rest.strip_prefix("UInt") {
        Some(rest) => (0, rest),
        None => (1, rest.strip_prefix("Int")?),
    };
    let (bits, little) = match rest {
        "8" => ("8", 0),
        _ => match (rest.strip_suffix("BE"), rest.strip_suffix("LE")) {
            (Some(bits), _) => (bits, 0),
            (_, Some(bits)) => (bits, 2),
            _ => return None,
        },
    };
    let width = match bits {
        "8" => 1,
        "16" => 2,
        "32" => 4,
        "64" => 8,
        _ => return None,
    };
    Some((width, signed | little))
}
