//! `@deriving(Sql)` (stdlib §6, D115, T132).
//!
//! A record that derives `Sql` gets `toSql: t => Sql.named`, its fields as
//! named arguments for `:name` placeholders, and `fromSql: (array<string>,
//! array<Sql.value>) => result<t, Sql.sqlError>`, which `Sql.rows` uses for
//! each row (`userToSql` and `userFromSql` for a type `user`). The resolver
//! declared them; this checks that each field can be a column, reads
//! `@Sql.case` and `@Sql.column` into an [`SqlField`] per field, and gives
//! the functions their types. The compiler writes their bodies.

use hex_syntax::ast::*;
use hex_syntax::Diagnostic;

use super::derives::{rename, string_arg};
use super::Checker;
use crate::resolve::Derive;
use crate::resolve::{DefId, Ns};
use crate::types::{CtorPayload, DeclBody, FieldType, Param, Scheme, SqlField};
use crate::{TyCon, Type};

/// The names `@Sql.case` accepts.
const CASES: [&str; 3] = ["snake_case", "camelCase", "kebab-case"];

impl Checker<'_> {
    /// Checks the type item `type_item`, which has `@deriving(Sql)`.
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

    /// The `@Sql.case` of a type, checked.
    fn sql_case(&mut self, decorators: &[Decorator]) -> Option<String> {
        let decorator = decorators
            .iter()
            .find(|d| self.res.attribute(d) == Some((Derive::Sql, "case")))?;
        match string_arg(decorator) {
            Some(case) if CASES.contains(&case.as_str()) => Some(case),
            _ => {
                self.report(
                    Diagnostic::error("`@Sql.case` needs a case name", decorator.span)
                        .with_label("expected one string")
                        .with_help(
                            "write `@Sql.case(\"snake_case\")`, `\"camelCase\"` or \
                             `\"kebab-case\"`",
                        ),
                );
                None
            }
        }
    }

    /// Checks one type of the group; `false` when it cannot derive `Sql`.
    fn sql_def(&mut self, id: DefId, def: &TypeDef, case: Option<&str>) -> bool {
        let Some(decl) = self.out.types.get(&id).cloned() else {
            return false;
        };
        if !decl.params.is_empty() {
            self.report(
                Diagnostic::error(
                    "`@deriving(Sql)` does not allow type parameters",
                    def.name.span,
                )
                .with_label(format!("`{}` has type parameters", decl.name))
                .with_help("derive `Sql` for a concrete record, as in `type user = {id: int}`"),
            );
            return false;
        }
        let DeclBody::Record(fields) = &decl.body else {
            self.report(
                Diagnostic::error("`@deriving(Sql)` is for records", def.name.span)
                    .with_label(format!("`{}` is not a record", decl.name))
                    .with_help(
                        "a row is a record, as in `type user = {id: int, name: string}`; \
                         a variant without payloads can be a field of one",
                    ),
            );
            return false;
        };
        let mut ok = true;
        let mut columns: Vec<SqlField> = Vec::new();
        for field in fields.clone() {
            let column = self.sql_column(&field, case);
            ok &= column.is_some();
            ok &= self.sql_type_ok(&field);
            if let Some(column) = column {
                // Of two values for one column, a row keeps one.
                let earlier = columns.iter().find(|c| c.column == column);
                let first = earlier.and_then(|c| fields.iter().find(|f| f.name == c.name));
                if let Some(first) = first {
                    self.report(
                        Diagnostic::error(
                            format!(
                                "`{}` and `{}` both use the column `{column}`",
                                first.name, field.name
                            ),
                            field.span,
                        )
                        .with_label("this column is already used")
                        .with_secondary(first.span, format!("`{}` uses `{column}` too", first.name))
                        .with_help("give one of them another column with `@Sql.column(\"...\")`"),
                    );
                    ok = false;
                }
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

    /// The column of `field`: its `@Sql.column`, or its name after
    /// `@Sql.case`; `None` after an error in its attributes.
    fn sql_column(&mut self, field: &FieldType, case: Option<&str>) -> Option<String> {
        let mut column = rename(&field.name, case);
        let mut ok = true;
        for decorator in &field.attributes {
            // Others are checked with the type's decorators.
            if self.res.attribute(decorator) == Some((Derive::Sql, "column")) {
                match string_arg(decorator) {
                    Some(text) if !text.is_empty() => column = text,
                    _ => {
                        self.report(
                            Diagnostic::error("`@Sql.column` needs a column name", decorator.span)
                                .with_label("expected one string")
                                .with_help("write `@Sql.column(\"user_id\")`"),
                        );
                        ok = false;
                    }
                }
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
