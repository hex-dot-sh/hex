//! Fuzz targets (stdlib §7, D91, D124, T138): a function named `fuzz...`
//! in a `.test.hex` file takes one or more positional parameters and gives
//! `unit`. `hex test -fuzz` generates their values, so each parameter's
//! type must be one whose values can be built from JSON: numbers, `bool`,
//! `char`, `string`, `bytes`, `unit`, and `array`, `option`, `result`,
//! tuples, records and variants of those. An `opaque` type of another
//! module is not one: a value of it is made only by its module, which may
//! promise something about it that a generated one would break.

use std::collections::HashSet;

use hex_syntax::ast::Name;
use hex_syntax::Diagnostic;

use super::Checker;
use crate::types::{code_fits, substitute, CtorPayload, DeclBody, TyCon, Type};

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
                         `unit`, and arrays, options, results, tuples, records and \
                         variants of them, but no `opaque` type of another module; build \
                         anything else inside the target from those",
                    ),
                );
                return;
            }
        }
    }

    /// `Ok` when values of `ty` can be generated and read from JSON;
    /// otherwise the part that cannot. `seen` holds the declared types met
    /// on the way, so a type that uses itself ends.
    fn fuzzable(&self, ty: &Type, seen: &mut HashSet<Type>) -> Result<(), Type> {
        match ty {
            // An error is reported where it is.
            Type::Error => Ok(()),
            Type::Con(con, _) if con.is_integer() || con.is_float() => Ok(()),
            Type::Con(TyCon::Bool | TyCon::Char | TyCon::String, _)
            | Type::Con(TyCon::Bytes | TyCon::Unit, _) => Ok(()),
            Type::Con(TyCon::Array | TyCon::Option | TyCon::Result, args) => {
                args.iter().try_for_each(|arg| self.fuzzable(arg, seen))
            }
            Type::Tuple(items) => items.iter().try_for_each(|t| self.fuzzable(t, seen)),
            Type::Con(TyCon::Named(id), args) => {
                // A type that grows without end is reported where its code
                // is made.
                if !code_fits(args) || !seen.insert(ty.clone()) {
                    return Ok(());
                }
                let Some(decl) = self.out.types.get(id) else {
                    return Err(ty.clone());
                };
                if decl.opaque && !self.is_own(*id) {
                    return Err(ty.clone());
                }
                let given = decl.args_map(args);
                let mut parts = Vec::new();
                match &decl.body {
                    DeclBody::Alias(inner) => parts.push(inner),
                    DeclBody::Record(fields) => parts.extend(fields.iter().map(|f| &f.ty)),
                    DeclBody::Variant(ctors) => {
                        for ctor in ctors {
                            match &ctor.payload {
                                CtorPayload::None => {}
                                CtorPayload::Tuple(types) => parts.extend(types),
                                CtorPayload::Record => {
                                    // The type of the fields has the same
                                    // parameters.
                                    let fields = self.out.types.get(&ctor.id);
                                    let Some(DeclBody::Record(fields)) = fields.map(|d| &d.body)
                                    else {
                                        return Err(ty.clone());
                                    };
                                    parts.extend(fields.iter().map(|f| &f.ty));
                                }
                            }
                        }
                    }
                }
                (parts.into_iter())
                    .try_for_each(|part| self.fuzzable(&substitute(part, &given), seen))
            }
            _ => Err(ty.clone()),
        }
    }
}
