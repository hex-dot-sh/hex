//! `@deriving(sql)` (stdlib §6, D115, T132).
//!
//! A record that derives `sql` gets `toSql: t => Sql.named`, its fields as
//! named arguments for `:name` placeholders, and `fromSql: (array<string>,
//! array<Sql.value>) => result<t, Sql.sqlError>`, which `Sql.rows` uses for
//! each row (`userToSql` and `userFromSql` for a type `user`). The resolver
//! declared them; this checks that each field can be a column, reads
//! `@sql.case` and `@sql.column` into an [`SqlField`] per field, and gives
//! the functions their types. The compiler writes their bodies.

use hex_syntax::ast::*;
use hex_syntax::{Diagnostic, Span};

use super::json::{decorator_name, rename, string_arg};
use super::Checker;
use crate::resolve::{DefId, Ns};
use crate::types::{CtorPayload, DeclBody, FieldType, Param, Scheme, SqlField};
use crate::{TyCon, Type};

/// The names `@sql.case` accepts.
const CASES: [&str; 3] = ["snake_case", "camelCase", "kebab-case"];

impl Checker<'_> {
    /// Checks the type item `type_item`, which has `@deriving(sql)`.
    pub(super) fn derive_sql(&mut self, item: &Item, type_item: &TypeItem) {
        let Some((value, error)) = self.sql_types() else {
            return;
        };
        let case = self.sql_case(&item.decorators);
        for def in &type_item.defs {
            let Some(&id) = self.res.bindings.get(&def.name.span) else {
                continue;
            };
            let ok = self.sql_def(id, def, case.as_deref());
            let ty = Type::Con(TyCon::Named(id), Vec::new());
            let string = Type::con(TyCon::String);
            let array = |t: Type| Type::Con(TyCon::Array, vec![t]);
            let functions: Vec<(DefId, bool)> = self
                .res
                .sql_values
                .iter()
                .filter(|(_, (span, _))| *span == def.name.span)
                .map(|(f, (_, writes))| (*f, *writes))
                .collect();
            for (function, writes) in functions {
                let signature = if writes {
                    let pair = Type::Tuple(vec![string.clone(), value.clone()]);
                    Type::Fun(vec![Param::positional(ty.clone())], Box::new(array(pair)))
                } else {
                    Type::Fun(
                        vec![
                            Param::positional(array(string.clone())),
                            Param::positional(array(value.clone())),
                        ],
                        Box::new(Type::Con(TyCon::Result, vec![ty.clone(), error.clone()])),
                    )
                };
                self.out.def_types.insert(function, Scheme::mono(signature));
                if ok {
                    self.out.sql_values.insert(function, (id, writes));
                }
            }
        }
    }

    /// `Sql.value` and `Sql.sqlError`.
    pub(super) fn sql_types(&self) -> Option<(Type, Type)> {
        let members = self.res.modules.get(&self.res.sql_module?)?;
        let value = members.get(Ns::Type, "value")?;
        let error = members.get(Ns::Type, "sqlError")?;
        Some((
            Type::Con(TyCon::Named(value), Vec::new()),
            Type::Con(TyCon::Named(error), Vec::new()),
        ))
    }

    /// The `@sql.case` of a type, checked.
    fn sql_case(&mut self, decorators: &[Decorator]) -> Option<String> {
        let decorator = decorators
            .iter()
            .find(|d| decorator_name(d) == "sql.case")?;
        match string_arg(decorator) {
            Some(case) if CASES.contains(&case.as_str()) => Some(case),
            _ => {
                self.report(
                    Diagnostic::error("`@sql.case` needs a case name", decorator.span)
                        .with_label("expected one string")
                        .with_help(
                            "write `@sql.case(\"snake_case\")`, `\"camelCase\"` or \
                             `\"kebab-case\"`",
                        ),
                );
                None
            }
        }
    }

    /// Checks one type of the group; `false` when it cannot derive `sql`.
    fn sql_def(&mut self, id: DefId, def: &TypeDef, case: Option<&str>) -> bool {
        let Some(decl) = self.out.types.get(&id).cloned() else {
            return false;
        };
        if !decl.params.is_empty() {
            self.report(
                Diagnostic::error(
                    "`@deriving(sql)` does not allow type parameters",
                    def.name.span,
                )
                .with_label(format!("`{}` has type parameters", decl.name))
                .with_help("derive `sql` for a concrete record, as in `type user = {id: int}`"),
            );
            return false;
        }
        let DeclBody::Record(fields) = &decl.body else {
            self.report(
                Diagnostic::error("`@deriving(sql)` is for records", def.name.span)
                    .with_label(format!("`{}` is not a record", decl.name))
                    .with_help(
                        "a row is a record, as in `type user = {id: int, name: string}`; \
                         a variant without payloads can be a field of one",
                    ),
            );
            return false;
        };
        let mut ok = true;
        let mut columns = Vec::new();
        for field in fields.clone() {
            let column = self.sql_column(&field, case);
            ok &= column.is_some();
            ok &= self.sql_type_ok(&field);
            if let Some(column) = column {
                columns.push(SqlField {
                    name: field.name.clone(),
                    column,
                });
            }
        }
        if ok {
            self.out.sql.insert(id, columns);
        }
        ok
    }

    /// The column of `field`: its `@sql.column`, or its name after
    /// `@sql.case`; `None` after an error in its attributes.
    fn sql_column(&mut self, field: &FieldType, case: Option<&str>) -> Option<String> {
        let mut column = rename(&field.name, case);
        let mut ok = true;
        for decorator in &field.attributes {
            let name = decorator_name(decorator);
            if !name.starts_with("sql.") {
                continue;
            }
            if name == "sql.column" {
                match string_arg(decorator) {
                    Some(text) if !text.is_empty() => column = text,
                    _ => {
                        self.report(
                            Diagnostic::error("`@sql.column` needs a column name", decorator.span)
                                .with_label("expected one string")
                                .with_help("write `@sql.column(\"user_id\")`"),
                        );
                        ok = false;
                    }
                }
            } else {
                self.report(
                    Diagnostic::error(format!("unknown attribute `@{name}`"), decorator.span)
                        .with_label("not an SQL attribute")
                        .with_help(
                            "the field attribute is `@sql.column`; `@sql.case` goes on the type",
                        ),
                );
                ok = false;
            }
        }
        ok.then_some(column)
    }

    /// Whether `field` can be a column; reports it when it cannot.
    fn sql_type_ok(&mut self, field: &FieldType) -> bool {
        let ty = if field.optional {
            Type::Con(TyCon::Option, vec![field.ty.clone()])
        } else {
            field.ty.clone()
        };
        if self.column_form(&ty, true) {
            return true;
        }
        let [shown] = self.show(&[&field.ty]).try_into().expect("one");
        self.report(
            Diagnostic::error(
                format!("the field `{}` cannot be a column", field.name),
                field.span,
            )
            .with_label(format!("`{shown}` has no SQL form"))
            .with_help(
                "a column holds `int`, `float`, `string`, `bool`, `bytes`, an `option` of \
                 one of them, or a variant without payloads; store anything else as JSON \
                 text, with `Json.print`",
            ),
        );
        false
    }

    /// Whether `ty` is a column's type; `option` only at the top.
    fn column_form(&self, ty: &Type, top: bool) -> bool {
        match ty {
            Type::Con(
                TyCon::Int | TyCon::Float | TyCon::Bool | TyCon::String | TyCon::Bytes,
                _,
            ) => true,
            Type::Con(TyCon::Option, args) if top => args
                .first()
                .is_some_and(|inner| self.column_form(inner, false)),
            Type::Con(TyCon::Named(id), args) if args.is_empty() => {
                match self.out.types.get(id).map(|d| &d.body) {
                    Some(DeclBody::Variant(ctors)) => {
                        ctors.iter().all(|c| matches!(c.payload, CtorPayload::None))
                    }
                    _ => false,
                }
            }
            _ => false,
        }
    }
}

impl Checker<'_> {
    /// Each driver of `Sql.connect` (`[sql] schemes`) must have
    /// `pub let connect: string => result<Sql.t, Sql.sqlError>` (D87, T133).
    pub(super) fn check_sql_drivers(&mut self) {
        let Some(sql) = self.res.sql_module.or_else(|| {
            self.res
                .files
                .iter()
                .find(|f| f.path == ["Sql"] && self.res.stdlib_files.contains(&f.id))
                .map(|f| f.def)
        }) else {
            return;
        };
        let Some(members) = self.res.modules.get(&sql) else {
            return;
        };
        let (Some(t), Some(error)) = (
            members.get(Ns::Type, "t"),
            members.get(Ns::Type, "sqlError"),
        ) else {
            return;
        };
        let expected = Type::Fun(
            vec![Param::positional(Type::con(TyCon::String))],
            Box::new(Type::Con(
                TyCon::Result,
                vec![
                    Type::Con(TyCon::Named(t), Vec::new()),
                    Type::Con(TyCon::Named(error), Vec::new()),
                ],
            )),
        );
        for (schemes, name, connect) in self.res.sql_drivers.clone() {
            let fits = connect
                .and_then(|id| self.out.def_types.get(&id).cloned())
                .is_some_and(|scheme| {
                    let trial = self.subst.snapshot();
                    let ty = self.subst.instantiate(&scheme, Span::empty(0));
                    let ok = self.subst.unify(&ty, &expected).is_ok();
                    self.subst.rollback(trial);
                    ok
                });
            if fits {
                continue;
            }
            let at = connect
                .and_then(|id| self.res.def(id).span)
                .unwrap_or(Span::empty(0));
            let schemes = schemes.join(", ");
            let (message, label) = match connect {
                Some(_) => (
                    format!("`{name}.Driver.connect` is not what `Sql.connect` calls"),
                    "it must be `string => result<Sql.t, Sql.sqlError>`".to_string(),
                ),
                None => (
                    format!("the database driver `{name}` has no `Driver.connect`"),
                    format!("its `hex.toml` names it a driver of {schemes}"),
                ),
            };
            self.report(Diagnostic::error(message, at).with_label(label).with_help(
                "a driver has `src/driver.hex` with `pub let connect = (url: string): \
                         result<Sql.t, Sql.sqlError> => ...`",
            ));
        }
    }
}

/// Whether `decorators` include `@deriving(sql)`.
pub(super) fn derives_sql(decorators: &[Decorator]) -> bool {
    decorators.iter().any(|d| {
        matches!(d.name.segments.as_slice(), [n] if n.text == "deriving")
            && d.args.iter().flatten().any(|arg| {
                matches!(&arg.kind, ExprKind::Var(path)
                    if matches!(path.segments.as_slice(), [n] if n.text == "sql"))
            })
    })
}
