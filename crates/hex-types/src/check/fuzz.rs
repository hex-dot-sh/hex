//! Fuzz targets (stdlib §7, D91, D124, T138): a function named `fuzz...`
//! in a `.test.hex` file takes one or more positional parameters and gives
//! `unit`. `hex test -fuzz` generates their values, so each parameter's
//! type must be one whose values can be built from JSON: numbers, `bool`,
//! `char`, `string`, `bytes`, and `array`, `option`, `result`, tuples,
//! records and variants of those.

use std::collections::HashSet;

use hex_syntax::ast::Name;
use hex_syntax::Diagnostic;

use super::Checker;
use crate::resolve::DefId;
use crate::types::{CtorPayload, DeclBody, TyCon, Type};

impl Checker<'_> {
    /// Checks the fuzz target `name` of type `value`.
    pub(super) fn fuzz_signature(&mut self, name: &Name, value: &Type) {
        let text = &name.text;
        let help = "a fuzz target takes the values to try, as in \
                    `(s: string, sep: string) => Test.equal(...)`, and gives `unit` (stdlib §7)";
        let Type::Fun(params, ret) = self.subst.resolve(value) else {
            return;
        };
        let gives_unit = match self.subst.resolve(&ret) {
            Type::Con(TyCon::Unit, _) => true,
            Type::Var(_) => self.subst.unify(&ret, &Type::unit()).is_ok(),
            Type::Error => true,
            _ => false,
        };
        if params.is_empty() || !gives_unit || params.iter().any(|p| p.label.is_some()) {
            let [shown] = self.show(&[value]).try_into().expect("one");
            self.report(
                Diagnostic::error(
                    format!("the fuzz target `{text}` must take positional values and give `unit`"),
                    name.span,
                )
                .with_label(format!("its type is `{shown}`"))
                .with_help(help),
            );
            return;
        }
        for param in &params {
            let ty = self.subst.resolve(&param.ty);
            if let Err(bad) = self.fuzzable(&ty, &mut HashSet::new()) {
                let [shown, whole] = self.show(&[&bad, &ty]).try_into().expect("two");
                let label = if shown == whole {
                    format!("`{shown}` cannot be generated")
                } else {
                    format!("`{whole}` holds `{shown}`, which cannot be generated")
                };
                self.report(
                    Diagnostic::error(
                        format!("the fuzz target `{text}` takes a value that cannot be fuzzed"),
                        name.span,
                    )
                    .with_label(label)
                    .with_help(
                        "a fuzz target takes numbers, `bool`, `char`, `string`, `bytes`, \
                         and arrays, options, results, tuples, records and variants of \
                         them; build anything else inside the target from those",
                    ),
                );
                return;
            }
        }
    }

    /// `Ok` when values of `ty` can be generated and read from JSON;
    /// otherwise the part that cannot.
    fn fuzzable(&self, ty: &Type, seen: &mut HashSet<DefId>) -> Result<(), Type> {
        match ty {
            // An error is reported where it is.
            Type::Error => Ok(()),
            Type::Con(TyCon::Int | TyCon::Float | TyCon::Bool | TyCon::Char, _)
            | Type::Con(TyCon::String | TyCon::Bytes, _) => Ok(()),
            Type::Con(TyCon::Array | TyCon::Option | TyCon::Result, args) => {
                for arg in args {
                    self.fuzzable(arg, seen)?;
                }
                Ok(())
            }
            Type::Tuple(items) => {
                for item in items {
                    self.fuzzable(item, seen)?;
                }
                Ok(())
            }
            Type::Con(TyCon::Named(id), args) if args.is_empty() => {
                if !seen.insert(*id) {
                    return Ok(());
                }
                let Some(decl) = self.out.types.get(id) else {
                    return Err(ty.clone());
                };
                if decl.opaque && self.is_foreign(*id) {
                    return Err(ty.clone());
                }
                match &decl.body {
                    DeclBody::Record(fields) => {
                        for field in fields {
                            self.fuzzable(&field.ty, seen)?;
                        }
                        Ok(())
                    }
                    DeclBody::Variant(ctors) => {
                        for ctor in ctors {
                            match &ctor.payload {
                                CtorPayload::None => {}
                                CtorPayload::Tuple(types) => {
                                    for t in types {
                                        self.fuzzable(t, seen)?;
                                    }
                                }
                                CtorPayload::Record => {
                                    let Some(record) = self.out.types.get(&ctor.id) else {
                                        return Err(ty.clone());
                                    };
                                    if let DeclBody::Record(fields) = &record.body {
                                        for field in fields {
                                            self.fuzzable(&field.ty, seen)?;
                                        }
                                    }
                                }
                            }
                        }
                        Ok(())
                    }
                    DeclBody::Alias(inner) => self.fuzzable(inner, seen),
                }
            }
            _ => Err(ty.clone()),
        }
    }

    /// Whether the type `id` is declared in the stdlib, whose `opaque`
    /// types (`Shared.t`, `Sql.pool`) are never built from outside.
    fn is_foreign(&self, id: DefId) -> bool {
        let file = self.res.def(id).file;
        self.res.stdlib_files.contains(&file)
    }
}
