//! `@deriving(Json)` (reference §8, D48, D49, T61).
//!
//! A type that derives JSON gets `toJson: t => Json.t` and
//! `fromJson: Json.t => result<t, Json.decodeError>` (`createToJson` and
//! `createFromJson` for a type `create`), which the resolver declared. This
//! checks that every field has a JSON form, reads the `@json.*` attributes
//! into a [`JsonField`] per field, and gives those functions their types.
//! The compiler writes their bodies.

use hex_syntax::ast::*;
use hex_syntax::{Diagnostic, Span};

use super::{Checker, ImplRecord};
use crate::resolve::{DefId, Derive, Ns};
use crate::types::{
    CtorPayload, DeclBody, FieldType, ImplHead, JsonDefault, JsonField, Param, Scheme,
};
use crate::{TyCon, Type};

/// The names `@Json.case` accepts.
const CASES: [&str; 3] = ["snake_case", "camelCase", "kebab-case"];

impl Checker<'_> {
    /// Before the items of a file are checked: the `impl Json.Codec` of
    /// each type of `items` with `@deriving(Json)` (D207), whose operations
    /// are the `toJson` and `fromJson` the resolver declared for it, so
    /// that `Http.Request.jsonAs` and `Http.json` find them.
    pub(super) fn json_impl_heads(&mut self, items: &[Item]) {
        for item in items {
            let ItemKind::Type(type_item) = &item.kind else {
                continue;
            };
            let Some((module, span)) = self
                .res
                .derives(&item.decorators)
                .into_iter()
                .find(|(_, d, _)| *d == Derive::Json)
                .map(|(id, _, span)| (id, span))
            else {
                continue;
            };
            let Some(trait_id) = self
                .res
                .modules
                .get(&module)
                .and_then(|m| m.get(Ns::Module, "Codec"))
            else {
                continue;
            };
            let Some(sig) = self.out.traits.get(&trait_id).cloned() else {
                continue;
            };
            for def in &type_item.defs {
                let Some(&id) = self.res.bindings.get(&def.name.span) else {
                    continue;
                };
                let for_type = Type::Con(TyCon::Named(id), Vec::new());
                if let Some(hand) = (self.out.impls.iter())
                    .find(|i| i.trait_def == trait_id && i.for_type == for_type)
                    .map(|i| i.span)
                {
                    self.report(
                        Diagnostic::error(
                            format!(
                                "`Json.Codec` is both derived and implemented by hand for `{}`",
                                def.name.text
                            ),
                            hand,
                        )
                        .with_label("implemented by hand here")
                        .with_secondary(span, "and derived here")
                        .with_help("remove `Json` from `@deriving(...)`, or remove this `impl`"),
                    );
                    continue;
                }
                let mut members = Vec::new();
                for (member, _) in &sig.members {
                    let writes = self.res.def(*member).name == "toJson";
                    let found = self
                        .res
                        .json_values
                        .iter()
                        .find(|(_, (at, w))| *at == def.name.span && *w == writes)
                        .map(|(f, _)| *f);
                    if let Some(function) = found {
                        members.push((*member, function));
                    }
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
                    members,
                    span,
                    self_var: None,
                });
            }
        }
    }

    /// Checks the type item `type_item`, which has `@deriving(Json)`.
    pub(super) fn derive_json(&mut self, item: &Item, type_item: &TypeItem) {
        let Some((json, error)) = self.json_types() else {
            return;
        };
        let case = self.json_case(&item.decorators);
        let ids: Vec<(DefId, &TypeDef)> = type_item
            .defs
            .iter()
            .filter_map(|def| Some((*self.res.bindings.get(&def.name.span)?, def)))
            .collect();
        // Every type of the group first, so they can refer to each other.
        for (id, _) in &ids {
            self.out.json.insert(*id, Vec::new());
        }
        for (id, def) in &ids {
            let ok = self.json_def(*id, def, case.as_deref());
            if !ok {
                self.out.json.remove(id);
            }
            let ty = Type::Con(TyCon::Named(*id), Vec::new());
            let functions: Vec<(DefId, bool)> = self
                .res
                .json_values
                .iter()
                .filter(|(_, (span, _))| *span == def.name.span)
                .map(|(f, (_, writes))| (*f, *writes))
                .collect();
            for (function, writes) in functions {
                let signature = if writes {
                    Type::Fun(vec![Param::positional(ty.clone())], Box::new(json.clone()))
                } else {
                    Type::Fun(
                        vec![Param::positional(json.clone())],
                        Box::new(Type::Con(TyCon::Result, vec![ty.clone(), error.clone()])),
                    )
                };
                self.out.def_types.insert(function, Scheme::mono(signature));
                if ok {
                    self.out.json_values.insert(function, (*id, writes));
                }
            }
        }
    }

    /// `Json.t` and `Json.decodeError`.
    fn json_types(&self) -> Option<(Type, Type)> {
        let members = self.res.modules.get(&self.res.json_module?)?;
        let t = members.get(Ns::Type, "t")?;
        let error = members.get(Ns::Type, "decodeError")?;
        Some((
            Type::Con(TyCon::Named(t), Vec::new()),
            Type::Con(TyCon::Named(error), Vec::new()),
        ))
    }

    /// The `@Json.case` of a type, checked.
    fn json_case(&mut self, decorators: &[Decorator]) -> Option<String> {
        let decorator = decorators
            .iter()
            .find(|d| self.res.attribute(d) == Some((Derive::Json, "case")))?;
        match string_arg(decorator) {
            Some(case) if CASES.contains(&case.as_str()) => Some(case),
            _ => {
                self.report(
                    Diagnostic::error("`@Json.case` needs a case name", decorator.span)
                        .with_label("expected one string")
                        .with_help(
                            "write `@Json.case(\"snake_case\")`, `\"camelCase\"` or \
                             `\"kebab-case\"`",
                        ),
                );
                None
            }
        }
    }

    /// Checks one type of the group; `false` when it cannot derive JSON.
    fn json_def(&mut self, id: DefId, def: &TypeDef, case: Option<&str>) -> bool {
        let Some(decl) = self.out.types.get(&id).cloned() else {
            return false;
        };
        if !decl.params.is_empty() {
            self.report(
                Diagnostic::error(
                    "`@deriving(Json)` does not allow type parameters",
                    def.name.span,
                )
                .with_label(format!("`{}` has type parameters", decl.name))
                .with_help("derive `Json` for a concrete type, as in `type todo = {id: int}`"),
            );
            return false;
        }
        match (&decl.body, &def.body) {
            (DeclBody::Record(fields), TypeBody::Record(_)) => {
                let fields = fields.clone();
                match self.json_fields(&fields, case) {
                    Some(fields) => {
                        self.out.json.insert(id, fields);
                        true
                    }
                    None => false,
                }
            }
            (DeclBody::Variant(ctors), TypeBody::Variant(constructors)) => {
                let mut ok = true;
                for (ctor, constructor) in ctors.clone().iter().zip(constructors) {
                    match (&ctor.payload, &constructor.payload) {
                        (CtorPayload::Tuple(types), Some(Payload::Tuple(exprs))) => {
                            for (ty, expr) in types.iter().zip(exprs) {
                                ok &= self.json_form(
                                    ty,
                                    expr.span,
                                    &format!("the payload of `{}`", ctor.name),
                                );
                            }
                        }
                        (CtorPayload::Record, Some(Payload::Record(_))) => {
                            let fields = match self.out.types.get(&ctor.id).map(|d| &d.body) {
                                Some(DeclBody::Record(fields)) => fields.clone(),
                                _ => continue,
                            };
                            match self.json_fields(&fields, case) {
                                Some(fields) => {
                                    self.out.json.insert(ctor.id, fields);
                                }
                                None => ok = false,
                            }
                        }
                        _ => {}
                    }
                }
                ok
            }
            _ => {
                self.report(
                    Diagnostic::error(
                        "`@deriving(Json)` needs a record or a variant",
                        def.name.span,
                    )
                    .with_label(format!("`{}` is another name for a type", decl.name))
                    .with_help("derive `Json` for the type it names instead"),
                );
                false
            }
        }
    }

    /// The JSON form of each field of a record, from its attributes, which
    /// a type spread copies too (D28); `None` when one has no JSON form or a
    /// wrong attribute.
    fn json_fields(&mut self, fields: &[FieldType], case: Option<&str>) -> Option<Vec<JsonField>> {
        let mut ok = true;
        let mut out: Vec<JsonField> = Vec::new();
        let mut keys: Vec<(String, Span, String)> = Vec::new();
        for field in fields {
            ok &= self.json_form(&field.ty, field.span, &format!("field `{}`", field.name));
            let mut json = JsonField {
                name: field.name.clone(),
                key: rename(&field.name, case),
                skip: false,
                default: None,
                as_string: false,
            };
            for decorator in &field.attributes {
                ok &= self.json_attribute(decorator, field, &mut json);
            }
            if let Some((first, previous)) = keys
                .iter()
                .find_map(|(key, span, name)| (*key == json.key).then_some((*span, name.clone())))
            {
                ok = false;
                self.report(
                    Diagnostic::error(
                        format!(
                            "`{previous}` and `{}` both use the JSON key `{}`",
                            field.name, json.key
                        ),
                        field.span,
                    )
                    .with_label("this key is already used")
                    .with_secondary(first, format!("`{previous}` uses `{}` too", json.key))
                    .with_help("give one of them another key with `@Json.key(\"...\")`"),
                );
            }
            keys.push((json.key.clone(), field.span, field.name.clone()));
            out.push(json);
        }
        ok.then_some(out)
    }

    /// Reads one attribute of `field` into `json`.
    fn json_attribute(
        &mut self,
        decorator: &Decorator,
        field: &FieldType,
        json: &mut JsonField,
    ) -> bool {
        // Another derive's attribute is its own; the place and name of
        // each are checked with the type's decorators (`derive_attribute`).
        let Some((Derive::Json, name)) = self.res.attribute(decorator) else {
            return true;
        };
        let fail = |message: &str, label: &str, help: &str| {
            Diagnostic::error(message, decorator.span)
                .with_label(label)
                .with_help(help)
        };
        let problem = match name {
            "key" => match string_arg(decorator) {
                Some(key) => {
                    json.key = key;
                    None
                }
                None => Some(fail(
                    "`@Json.key` needs the key",
                    "expected one string",
                    "write `@Json.key(\"full_name\")`",
                )),
            },
            "skip" if !field.optional => Some(fail(
                "`@Json.skip` needs an optional field",
                &format!("`{}` must always have a value", field.name),
                &format!(
                    "write `{}?: ...`, so a skipped field reads as `None`",
                    field.name
                ),
            )),
            "skip" => {
                json.skip = true;
                None
            }
            "default" if field.optional => Some(fail(
                "`@Json.default` is for a field that is not optional",
                "an optional field is already `None` when its key is missing",
                "remove `@Json.default`, or make the field required",
            )),
            // An integer literal out of its type's range, as `300u8`, gets
            // the error such a literal gets anywhere else (§2).
            "default" if out_of_range(decorator).is_some() => out_of_range(decorator),
            "default" => match default_arg(decorator, &field.ty) {
                Some(value) => {
                    json.default = Some(value);
                    None
                }
                None => {
                    let [shown] = self.show(&[&field.ty]).try_into().expect("one");
                    // A number other than `int` and `float` needs its suffix.
                    let help = match &field.ty {
                        Type::Con(TyCon::Int | TyCon::Float, _) | Type::Con(TyCon::Named(_), _) => {
                            "write a literal such as `@Json.default(false)` or `@Json.default(0)`"
                                .to_string()
                        }
                        Type::Con(con, _) if con.is_integer() => {
                            format!("write the literal with its suffix, as in `@Json.default(0{shown})`")
                        }
                        Type::Con(con, _) if con.is_float() => {
                            format!("write the literal with its suffix, as in `@Json.default(0.0{shown})`")
                        }
                        _ => "write a literal such as `@Json.default(false)` or `@Json.default(0)`"
                            .to_string(),
                    };
                    Some(fail(
                        "`@Json.default` needs a literal of the field's type",
                        &format!("expected one `{shown}` literal"),
                        &help,
                    ))
                }
            },
            "string" if !is_number(&field.ty) => Some(fail(
                "`@Json.string` is for a number field",
                &format!("`{}` is not a number", field.name),
                "remove it; only numbers are sent as strings",
            )),
            "string" => {
                json.as_string = true;
                None
            }
            _ => return true,
        };
        match problem {
            Some(diagnostic) => {
                self.report(diagnostic);
                false
            }
            None => true,
        }
    }

    /// Whether `ty` has a JSON form, reporting it at `span` for `what`.
    fn json_form(&mut self, ty: &Type, span: Span, what: &str) -> bool {
        let ty = self.subst.resolve(ty);
        let Some(problem) = self.json_problem(&ty) else {
            return true;
        };
        let [shown, inner] = self.show(&[&ty, &problem]).try_into().expect("two");
        let label = if shown == inner {
            format!("`{shown}` has no JSON form")
        } else {
            format!("it contains `{inner}`, which has no JSON form")
        };
        let help = match &problem {
            Type::Con(TyCon::Named(id), _) if self.out.types.contains_key(id) => {
                let name = self.res.def(*id).name.clone();
                format!("add `@deriving(Json)` above `type {name}`")
            }
            _ => "use a number, `bool`, `string`, `option`, `array`, `Json.t`, or a type \
                  with `@deriving(Json)`"
                .to_string(),
        };
        self.report(
            Diagnostic::error(format!("{what} cannot be converted to JSON"), span)
                .with_label(label)
                .with_help(help),
        );
        false
    }

    /// The part of `ty` that has no JSON form, if any.
    fn json_problem(&self, ty: &Type) -> Option<Type> {
        match ty {
            Type::Con(TyCon::Bool | TyCon::String, _) => None,
            // Every number (B9, D209).
            Type::Con(con, _) if con.is_integer() || con.is_float() => None,
            Type::Con(TyCon::Option | TyCon::Array, args) => {
                args.iter().find_map(|arg| self.json_problem(arg))
            }
            Type::Con(TyCon::Named(id), args) if args.is_empty() => {
                let is_json_t = self.json_types().is_some_and(|(json, _)| json == *ty);
                (!is_json_t && !self.out.json.contains_key(id)).then(|| ty.clone())
            }
            Type::Error => None,
            other => Some(other.clone()),
        }
    }
}

/// The only argument of `decorator`, a string literal.
pub(super) fn string_arg(decorator: &Decorator) -> Option<String> {
    match decorator.args.as_deref() {
        Some(
            [Expr {
                kind: ExprKind::String(text),
                ..
            }],
        ) => Some(text.clone()),
        _ => None,
    }
}

/// The error for the argument of `@Json.default` when it is an integer
/// literal outside the range of its type.
fn out_of_range(decorator: &Decorator) -> Option<Diagnostic> {
    let [arg] = decorator.args.as_deref()? else {
        return None;
    };
    let (negative, literal) = match &arg.kind {
        ExprKind::Unary {
            op: UnaryOp::Neg,
            operand,
        } => (true, &operand.kind),
        other => (false, other),
    };
    let ExprKind::Int { digits, suffix } = literal else {
        return None;
    };
    crate::literal::check_int(digits, *suffix, negative, arg.span)
}

/// The only argument of `@Json.default`, a literal of type `ty`.
fn default_arg(decorator: &Decorator, ty: &Type) -> Option<JsonDefault> {
    let [arg] = decorator.args.as_deref()? else {
        return None;
    };
    let (negative, literal) = match &arg.kind {
        ExprKind::Unary {
            op: UnaryOp::Neg,
            operand,
        } => (true, &operand.kind),
        other => (false, other),
    };
    let sign = if negative { -1.0 } else { 1.0 };
    match (literal, ty) {
        // A literal of the field's number type, with its suffix (§2): `0`
        // for an `int`, `0u8` for a `u8` (D209).
        (ExprKind::Int { digits, suffix }, Type::Con(con, _))
            if con.is_integer() && suffix.map_or("int", |s| s.as_str()) == con.name() =>
        {
            let magnitude = crate::literal::int_magnitude(digits)??;
            if crate::literal::check_int(digits, *suffix, negative, arg.span).is_some() {
                return None;
            }
            let value = i128::try_from(magnitude).ok()?;
            Some(JsonDefault::Int(if negative { -value } else { value }))
        }
        (ExprKind::Float { digits, suffix }, Type::Con(con, _))
            if con.is_float() && suffix.map_or("float", |s| s.as_str()) == con.name() =>
        {
            digits
                .replace('_', "")
                .parse::<f64>()
                .ok()
                .map(|v| JsonDefault::Float(sign * v))
        }
        (ExprKind::Bool(value), Type::Con(TyCon::Bool, _)) if !negative => {
            Some(JsonDefault::Bool(*value))
        }
        (ExprKind::String(text), Type::Con(TyCon::String, _)) if !negative => {
            Some(JsonDefault::String(text.clone()))
        }
        _ => None,
    }
}

/// Whether `ty` is a number, which `@Json.string` sends as text.
fn is_number(ty: &Type) -> bool {
    matches!(ty, Type::Con(con, _) if con.is_integer() || con.is_float())
}

/// `name` in the case of `@Json.case`. Field names are camelCase.
pub(super) fn rename(name: &str, case: Option<&str>) -> String {
    let separator = match case {
        Some("snake_case") => '_',
        Some("kebab-case") => '-',
        _ => return name.to_string(),
    };
    let mut out = String::new();
    for (i, c) in name.chars().enumerate() {
        if c.is_ascii_uppercase() && i > 0 {
            out.push(separator);
        }
        out.push(c.to_ascii_lowercase());
    }
    out
}
