//! `Flag.parse` for a record with `@deriving(flags)` (D39, D126, T59,
//! T140).
//!
//! The parsing itself is Hex, `Flag.run` in `std/flag.hex`. This writes
//! its arguments for the record: a `Flag.spec` for each field (its JSON
//! key, flags, help, and what it holds), the record's JSON writer for
//! `~defaults`, `Json.objectAt` to take the defaults apart, and the
//! record's JSON reader, which builds the record from what `run` read.

use hex_syntax::Span;
use hex_types::types::Param;
use hex_types::{flag_name, CtorPayload, DeclBody, FlagField, TyCon, Type};

use super::Builder;
use crate::ir::{Const, Ty, Value, VarId};

/// What `Flag.addSpec` takes for one field.
struct Spec {
    key: String,
    name: String,
    short: String,
    help: String,
    kind: &'static str,
    choices: String,
    many: bool,
    optional: bool,
    rest: bool,
}

impl Builder<'_, '_> {
    /// `Flag.read(args, defaults)`: `Flag.run` for the record inside the
    /// `option`.
    pub(super) fn flag_read(
        &mut self,
        args: VarId,
        defaults: VarId,
        defaults_ty: &Type,
        span: Span,
    ) -> VarId {
        let record = match self.cx.unfold(defaults_ty) {
            Type::Con(TyCon::Option, args) if !args.is_empty() => args[0].clone(),
            other => other,
        };
        let Some(specs) = self.flag_specs(&record) else {
            self.cx
                .unsupported("`Flag.parse` for this type", "T140", span);
            return self.unit();
        };
        let Some(start) = self.cx.stdlib_instance("Flag", "specs", &Type::Error, span) else {
            self.cx.unsupported("`Flag.specs`", "T140", span);
            return self.unit();
        };
        let Some(add) = self
            .cx
            .stdlib_instance("Flag", "addSpec", &Type::Error, span)
        else {
            self.cx.unsupported("`Flag.addSpec`", "T140", span);
            return self.unit();
        };
        let mut list = self.let_(Ty::Obj, Value::Call(start, Vec::new()));
        for spec in &specs {
            let mut values = vec![list];
            for text in [&spec.key, &spec.name, &spec.short, &spec.help] {
                values.push(self.text_const(text));
            }
            values.push(self.text_const(spec.kind));
            values.push(self.text_const(&spec.choices));
            for flag in [spec.many, spec.optional, spec.rest] {
                values.push(self.let_(Ty::Bool, Value::Const(Const::Bool(flag))));
            }
            list = self.let_(Ty::Obj, Value::Call(add, values));
        }
        let (json, decode_error) = self.cx.json_types();
        let write = self.writer_closure(&record, false, span);
        let Some(object_at) = self
            .cx
            .stdlib_instance("Json", "objectAt", &Type::Error, span)
        else {
            self.cx.unsupported("`Json.objectAt`", "T140", span);
            return self.unit();
        };
        let fields = self.closure_of(object_at, &[Ty::Obj, Ty::Obj]);
        let read = self.reader_closure(&record, false, span);
        let string = Type::Con(TyCon::String, Vec::new());
        let pairs = Type::Con(
            TyCon::Array,
            vec![Type::Tuple(vec![string.clone(), json.clone()])],
        );
        let positional = |ty: Type| Param::positional(ty);
        let signature = Type::Fun(
            vec![
                positional(Type::Error),
                positional(Type::Con(TyCon::Option, vec![record.clone()])),
                positional(Type::Error),
                positional(Type::Fun(
                    vec![positional(record.clone())],
                    Box::new(json.clone()),
                )),
                positional(Type::Fun(
                    vec![positional(json.clone()), positional(string.clone())],
                    Box::new(Type::Con(TyCon::Result, vec![pairs, decode_error.clone()])),
                )),
                positional(self.reader_type(&record)),
            ],
            Box::new(Type::Error),
        );
        let Some(run) = self.cx.stdlib_instance("Flag", "run", &signature, span) else {
            self.cx.unsupported("`Flag.run`", "T140", span);
            return self.unit();
        };
        self.let_(
            Ty::Obj,
            Value::Call(run, vec![args, defaults, list, write, fields, read]),
        )
    }

    /// The spec of each field of the record `ty`; `None` when it does not
    /// derive `flags`.
    fn flag_specs(&self, ty: &Type) -> Option<Vec<Spec>> {
        let Type::Con(TyCon::Named(id), _) = ty else {
            return None;
        };
        let flags: &Vec<FlagField> = self.cx.checked.flag_fields.get(id)?;
        let Some(DeclBody::Record(fields)) = self.cx.checked.types.get(id).map(|d| &d.body) else {
            return None;
        };
        let json = self.cx.checked.json.get(id);
        let mut out = Vec::new();
        for field in fields {
            let flag = flags.iter().find(|f| f.name == field.name)?;
            let key = json
                .and_then(|c| c.iter().find(|j| j.name == field.name))
                .map_or(field.name.clone(), |j| j.key.clone());
            let ty = self.cx.unfold(&field.ty);
            let (inner, many, optional) = if field.optional {
                (ty, false, true)
            } else {
                match ty {
                    Type::Con(TyCon::Option, args) => (args.first()?.clone(), false, true),
                    Type::Con(TyCon::Array, args) => (args.first()?.clone(), true, false),
                    other => (other, false, false),
                }
            };
            let inner = self.cx.unfold(&inner);
            let (kind, choices) = match &inner {
                Type::Con(TyCon::Int, _) => ("int", String::new()),
                Type::Con(TyCon::Float, _) => ("float", String::new()),
                Type::Con(TyCon::Bool, _) => ("bool", String::new()),
                Type::Con(TyCon::String, _) => ("string", String::new()),
                Type::Con(TyCon::Named(choice), _) => {
                    let Some(DeclBody::Variant(ctors)) =
                        self.cx.checked.types.get(choice).map(|d| &d.body)
                    else {
                        return None;
                    };
                    let words: Vec<String> = ctors
                        .iter()
                        .filter(|c| c.payload == CtorPayload::None)
                        .map(|c| format!("{}={}", c.name, flag_name(&c.name)))
                        .collect();
                    ("choice", words.join("|"))
                }
                _ => return None,
            };
            out.push(Spec {
                key,
                name: flag.flag.clone(),
                short: flag.short.clone().unwrap_or_default(),
                help: flag.help.clone(),
                kind,
                choices,
                many,
                optional,
                rest: flag.rest,
            });
        }
        Some(out)
    }
}
