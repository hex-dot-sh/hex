//! Fuzz targets (stdlib §7, D91, D124, T138).
//!
//! For each `fuzz...` function the test program registers, through
//! `Fuzz.register`:
//! - a description of the types of its parameters, as JSON, from which
//!   the runtime generates inputs (`hex-runtime/src/fuzz.rs`);
//! - the JSON reader of those values: of the one parameter, or of a tuple
//!   of them when it takes several;
//! - the target as a function of those values: itself, or an adapter that
//!   takes the tuple apart.
//!
//! The description is `{"args": [..], "types": [..]}`. A type is `"int"`,
//! `"float"`, `"bool"`, `"char"`, `"string"`, `"bytes"`, `{"option": t}`,
//! `{"array": t}`, `{"tuple": [..]}`, `{"result": [ok, error]}`, or
//! `{"ref": i}`, the `i`th of `types`: `{"record": [field..]}` with each
//! field `{"key", "type", "optional"}`, or `{"variant": [case..]}` with
//! each case `{"name", "payload"}`, the payload `null`, `{"one": t}`,
//! `{"many": [..]}` or `{"record": [field..]}`. Recursive types refer to
//! themselves by number.

use std::collections::HashMap;

use hex_syntax::Span;
use hex_types::types::Param;
use hex_types::{CtorPayload, DeclBody, DefId, TyCon, Type};

use super::{slots, Builder, Lowerer};
use crate::ir::{Const, Conv, Function, Stmt, Ty, Value, VarId};

/// A JSON string literal of `text`.
fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The types of a description, numbered as they are first met.
#[derive(Default)]
struct Schema {
    numbers: HashMap<DefId, usize>,
    types: Vec<String>,
}

impl Lowerer<'_> {
    /// The description of the parameters `args`.
    fn fuzz_schema(&self, args: &[Type]) -> String {
        let mut schema = Schema::default();
        let args: Vec<String> = args
            .iter()
            .map(|a| self.schema_of(a, &mut schema))
            .collect();
        format!(
            "{{\"args\":[{}],\"types\":[{}]}}",
            args.join(","),
            schema.types.join(",")
        )
    }

    fn schema_of(&self, ty: &Type, schema: &mut Schema) -> String {
        let ty = self.unfold(ty);
        let one = |s: &Self, inner: Option<&Type>, schema: &mut Schema| {
            inner.map_or("\"int\"".to_string(), |t| s.schema_of(t, schema))
        };
        match &ty {
            Type::Con(TyCon::Int, _) => "\"int\"".to_string(),
            Type::Con(TyCon::Float, _) => "\"float\"".to_string(),
            Type::Con(TyCon::Bool, _) => "\"bool\"".to_string(),
            Type::Con(TyCon::Char, _) => "\"char\"".to_string(),
            Type::Con(TyCon::String, _) => "\"string\"".to_string(),
            Type::Con(TyCon::Bytes, _) => "\"bytes\"".to_string(),
            Type::Con(TyCon::Option, args) => {
                format!("{{\"option\":{}}}", one(self, args.first(), schema))
            }
            Type::Con(TyCon::Array, args) => {
                format!("{{\"array\":{}}}", one(self, args.first(), schema))
            }
            Type::Con(TyCon::Result, args) => format!(
                "{{\"result\":[{},{}]}}",
                one(self, args.first(), schema),
                one(self, args.get(1), schema)
            ),
            Type::Tuple(items) => {
                let items: Vec<String> = items.iter().map(|t| self.schema_of(t, schema)).collect();
                format!("{{\"tuple\":[{}]}}", items.join(","))
            }
            Type::Con(TyCon::Named(id), _) => {
                if let Some(n) = schema.numbers.get(id) {
                    return format!("{{\"ref\":{n}}}");
                }
                let n = schema.types.len();
                schema.numbers.insert(*id, n);
                schema.types.push(String::new());
                let described = match self.checked.types.get(id).map(|d| &d.body) {
                    Some(DeclBody::Record(_)) => {
                        format!("{{\"record\":{}}}", self.schema_fields(*id, schema))
                    }
                    Some(DeclBody::Variant(ctors)) => {
                        let cases: Vec<String> = ctors
                            .iter()
                            .map(|ctor| {
                                let payload = match &ctor.payload {
                                    CtorPayload::None => "null".to_string(),
                                    CtorPayload::Tuple(types) if types.len() == 1 => {
                                        format!("{{\"one\":{}}}", self.schema_of(&types[0], schema))
                                    }
                                    CtorPayload::Tuple(types) => {
                                        let parts: Vec<String> = types
                                            .iter()
                                            .map(|t| self.schema_of(t, schema))
                                            .collect();
                                        format!("{{\"many\":[{}]}}", parts.join(","))
                                    }
                                    CtorPayload::Record => format!(
                                        "{{\"record\":{}}}",
                                        self.schema_fields(ctor.id, schema)
                                    ),
                                };
                                format!("{{\"name\":{},\"payload\":{payload}}}", quoted(&ctor.name))
                            })
                            .collect();
                        format!("{{\"variant\":[{}]}}", cases.join(","))
                    }
                    _ => "\"int\"".to_string(),
                };
                schema.types[n] = described;
                format!("{{\"ref\":{n}}}")
            }
            _ => "\"int\"".to_string(),
        }
    }

    /// The fields of the record type `id`, by their JSON keys (after
    /// `@Json.key` when it derives `Json`), without `@Json.skip` ones.
    fn schema_fields(&self, id: DefId, schema: &mut Schema) -> String {
        let Some(DeclBody::Record(fields)) = self.checked.types.get(&id).map(|d| &d.body) else {
            return "[]".to_string();
        };
        let config = self.checked.json.get(&id);
        let mut out = Vec::new();
        for field in fields {
            let json = config.and_then(|c| c.iter().find(|j| j.name == field.name));
            if json.is_some_and(|j| j.skip) {
                continue;
            }
            let key = json.map_or(field.name.as_str(), |j| j.key.as_str());
            out.push(format!(
                "{{\"key\":{},\"type\":{},\"optional\":{}}}",
                quoted(key),
                self.schema_of(&field.ty, schema),
                field.optional
            ));
        }
        format!("[{}]", out.join(","))
    }
}

impl Builder<'_, '_> {
    /// Registers the fuzz target `id`, whose file is in `dir`.
    pub(super) fn register_fuzz(&mut self, id: DefId, dir: &str) {
        let span = self.cx.res.def(id).span.unwrap_or(Span::empty(0));
        let Some(scheme) = self.cx.checked.def_types.get(&id) else {
            return;
        };
        let Type::Fun(params, _) = self.cx.unfold(&scheme.ty.clone()) else {
            return;
        };
        let types: Vec<Type> = params.iter().map(|p| p.ty.clone()).collect();
        let values = match &types[..] {
            [one] => one.clone(),
            _ => Type::Tuple(types.clone()),
        };
        let name = self.cx.res.def(id).name.clone();
        let schema = self.cx.fuzz_schema(&types);
        let instance = self.cx.instance(id, HashMap::new(), span);
        let stored: Vec<Ty> = types.iter().map(|t| self.cx.ty(t, span)).collect();
        let target = if types.len() == 1 {
            let code = self.cx.function_code(instance, &stored, Ty::Unit);
            let address = self.let_(super::arrays::U64, Value::FuncAddr(code));
            self.construct_fields(0, vec![address])
        } else {
            let adapter = self.cx.fuzz_adapter(instance, &name, &stored);
            let code = self.cx.function_code(adapter, &[Ty::Obj], Ty::Unit);
            let address = self.let_(super::arrays::U64, Value::FuncAddr(code));
            self.construct_fields(0, vec![address])
        };
        let read = self.reader_closure(&values, span);
        let text = |s: &mut Self, t: &str| {
            let id = s.cx.string(t);
            s.let_(Ty::Obj, Value::Const(Const::Str(id)))
        };
        let name_var = text(self, &name);
        let schema_var = text(self, &schema);
        let dir_var = text(self, dir);
        let arity = self.let_(
            super::arrays::I64,
            Value::Const(Const::Int(types.len() as i128)),
        );
        let reader = self.reader_type(&values);
        let signature = Type::Fun(
            vec![
                Param::positional(Type::Error),
                Param::positional(Type::Error),
                Param::positional(Type::Error),
                Param::positional(Type::Error),
                Param::positional(reader),
                Param::positional(Type::Fun(
                    vec![Param::positional(values.clone())],
                    Box::new(Type::unit()),
                )),
            ],
            Box::new(Type::unit()),
        );
        let Some(register) = self
            .cx
            .stdlib_instance("Fuzz", "register", &signature, span)
        else {
            self.cx.unsupported("this fuzz target", "T138", span);
            return;
        };
        self.let_(
            Ty::Unit,
            Value::Call(
                register,
                vec![name_var, schema_var, dir_var, arity, read, target],
            ),
        );
    }
}

impl Lowerer<'_> {
    /// A function of a tuple that calls the target `target` with its
    /// elements, stored as `stored`.
    fn fuzz_adapter(
        &mut self,
        target: crate::ir::FuncId,
        name: &str,
        stored: &[Ty],
    ) -> crate::ir::FuncId {
        let func = self.add(Function {
            name: format!("{name}(tuple)"),
            export: None,
            conv: Conv::Hex,
            params: vec![VarId(0)],
            ret: Ty::Unit,
            vars: Vec::new(),
            body: Vec::new(),
            entry_cleanup: Vec::new(),
            parts: Vec::new(),
            borrowed: Vec::new(),
            boxes: Vec::new(),
        });
        let fn_name = self.program.functions[func.0 as usize].name.clone();
        let mut b = Builder::new(self, fn_name, HashMap::new());
        b.vars = vec![Ty::Obj];
        let places = slots(stored);
        let mut args = Vec::new();
        for (k, ty) in stored.iter().enumerate() {
            args.push(b.field(VarId(0), places[k], *ty));
        }
        let done = b.let_(Ty::Unit, Value::Call(target, args));
        b.leave(Stmt::Return(done));
        let (vars, body) = b.into_parts();
        let f = &mut self.program.functions[func.0 as usize];
        f.vars = vars;
        f.body = body;
        func
    }
}
