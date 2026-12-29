//! `@deriving(Flag)` (stdlib §6; D39, D126, T59, T140): a record whose
//! fields are read from the command line by `Flag.parse`.
//!
//! A field is an `int`, `float`, `bool`, `string` or a choice (a variant
//! whose constructors carry nothing), an `option` of one of those, or an
//! `array` of one but `bool`, which a flag given again adds to. Attributes:
//! `@Flag.name("listen")` and `@Flag.short("p")` rename its flags,
//! `@Flag.help("...")` describes it in `--help`, and `@Flag.rest` takes the
//! arguments that are not flags, into an `array<string>`.

use hex_syntax::ast::{Decorator, TypeItem};
use hex_syntax::{Diagnostic, Span};

use super::derives::string_arg;
use super::Checker;
use crate::resolve::Derive;
use crate::types::{flag_name, CtorPayload, DeclBody, FieldType, FlagField, TyCon, Type};

/// What a field holds, as a flag.
#[derive(PartialEq)]
enum Shape {
    One,
    Option,
    Array,
}

impl Checker<'_> {
    pub(super) fn check_flags(&mut self, type_item: &TypeItem) {
        for def in &type_item.defs {
            let Some(id) = self.res.bindings.get(&def.name.span).copied() else {
                continue;
            };
            let Some(decl) = self.out.types.get(&id).cloned() else {
                continue;
            };
            if !decl.params.is_empty() {
                self.report(
                    Diagnostic::error(
                        "`@deriving(Flag)` does not allow type parameters",
                        def.name.span,
                    )
                    .with_label(format!("`{}` has type parameters", decl.name))
                    .with_help("write a concrete record, as in `type options = {port: int}`"),
                );
                continue;
            }
            let DeclBody::Record(fields) = &decl.body else {
                self.report(
                    Diagnostic::error("`@deriving(Flag)` needs a record", def.name.span)
                        .with_label(format!("`{}` is not a record", decl.name))
                        .with_help("declare a record, as in `type options = {port: int}`"),
                );
                continue;
            };
            let mut ok = true;
            let mut out: Vec<FlagField> = Vec::new();
            // Each flag, short flag and rest, with the field that has it.
            let mut used: Vec<(String, Span, String)> = Vec::new();
            for field in fields {
                let shape = self.flag_shape(field);
                ok &= shape.is_some();
                let mut flag = FlagField {
                    name: field.name.clone(),
                    flag: flag_name(&field.name),
                    short: None,
                    help: String::new(),
                    rest: false,
                };
                for decorator in &field.attributes {
                    ok &= self.flag_attribute(decorator, &mut flag);
                }
                if flag.rest && shape.is_some() && !self.is_strings(field) {
                    ok = false;
                    self.report(
                        Diagnostic::error("`@Flag.rest` needs an `array<string>`", field.span)
                            .with_label(format!("`{}` is not an `array<string>`", field.name))
                            .with_help(format!("write `@Flag.rest {}: array<string>`", field.name)),
                    );
                }
                let mut spellings = Vec::new();
                if flag.rest {
                    spellings.push("the arguments that are not flags".to_string());
                } else {
                    spellings.push(format!("--{}", flag.flag));
                    if let Some(short) = &flag.short {
                        spellings.push(format!("-{short}"));
                    }
                    if self.is_switch(field) {
                        spellings.push(format!("--no-{}", flag.flag));
                    }
                }
                for spelling in spellings {
                    if spelling == "--help" || spelling == "-h" {
                        ok = false;
                        self.report(
                            Diagnostic::error(
                                format!("`{}` cannot use `{spelling}`", field.name),
                                field.span,
                            )
                            .with_label(format!("`{spelling}` shows the help"))
                            .with_help(
                                "rename the field, or give it another flag with \
                                 `@Flag.name(\"...\")` or `@Flag.short(\"...\")`",
                            ),
                        );
                        continue;
                    }
                    if let Some((first, previous)) =
                        used.iter().find_map(|(name, span, previous)| {
                            (*name == spelling).then_some((*span, previous.clone()))
                        })
                    {
                        ok = false;
                        let both = if flag.rest {
                            format!("`{previous}` and `{}` both take {spelling}", field.name)
                        } else {
                            format!(
                                "`{previous}` and `{}` both use the flag `{spelling}`",
                                field.name
                            )
                        };
                        let help = "rename one of the fields, or give it `@Flag.name`";
                        self.report(
                            Diagnostic::error(both, field.span)
                                .with_label("this is already used")
                                .with_secondary(first, format!("`{previous}` uses it too"))
                                .with_help(match spelling.strip_prefix("--no-") {
                                    Some(on) => format!("{help}: `{spelling}` turns `--{on}` off"),
                                    None => help.to_string(),
                                }),
                        );
                    }
                    used.push((spelling, field.span, field.name.clone()));
                }
                out.push(flag);
            }
            if ok {
                self.out.flags.insert(id);
                self.out.flag_fields.insert(id, out);
            }
        }
    }

    /// What `field` holds as a flag; `None`, reported, when it cannot be
    /// one.
    fn flag_shape(&mut self, field: &FieldType) -> Option<Shape> {
        let ty = self.subst.resolve(&field.ty);
        let shape = if field.optional {
            self.flag_scalar(&ty).then_some(Shape::Option)
        } else {
            match &ty {
                Type::Con(TyCon::Option, args) => args
                    .first()
                    .filter(|t| self.flag_scalar(t))
                    .map(|_| Shape::Option),
                Type::Con(TyCon::Array, args) => args
                    .first()
                    .filter(|t| !matches!(t, Type::Con(TyCon::Bool, _)) && self.flag_scalar(t))
                    .map(|_| Shape::Array),
                Type::Error => Some(Shape::One),
                other => self.flag_scalar(other).then_some(Shape::One),
            }
        };
        if shape.is_none() {
            let stored = if field.optional {
                Type::Con(TyCon::Option, vec![field.ty.clone()])
            } else {
                field.ty.clone()
            };
            let [shown] = self.show(&[&stored]).try_into().expect("one");
            self.report(
                Diagnostic::error(
                    format!("field `{}` cannot be a flag", field.name),
                    field.span,
                )
                .with_label(format!(
                    "`{shown}` is not `int`, `float`, `bool`, `string` or a choice, nor an \
                         `option` or `array` of those"
                ))
                .with_help(format!(
                    "change `{}` to one of those types; a choice is a variant whose \
                         constructors carry nothing, as in `type level = Debug | Info`",
                    field.name
                )),
            );
        }
        shape
    }

    /// `int`, `float`, `bool`, `string`, or a variant whose constructors
    /// carry nothing.
    fn flag_scalar(&self, ty: &Type) -> bool {
        match ty {
            Type::Con(TyCon::Int | TyCon::Float | TyCon::Bool | TyCon::String, _) => true,
            Type::Con(TyCon::Named(id), args) if args.is_empty() => {
                matches!(
                    self.out.types.get(id).map(|d| &d.body),
                    Some(DeclBody::Variant(ctors))
                        if !ctors.is_empty()
                            && ctors.iter().all(|c| c.payload == CtorPayload::None)
                )
            }
            Type::Error => true,
            _ => false,
        }
    }

    /// A `bool`, or an `option` of one: `--no-verbose` turns it off.
    fn is_switch(&mut self, field: &FieldType) -> bool {
        match self.subst.resolve(&field.ty) {
            Type::Con(TyCon::Bool, _) => true,
            Type::Con(TyCon::Option, args) => {
                matches!(args.first(), Some(Type::Con(TyCon::Bool, _)))
            }
            _ => false,
        }
    }

    fn is_strings(&mut self, field: &FieldType) -> bool {
        !field.optional
            && matches!(
                self.subst.resolve(&field.ty),
                Type::Con(TyCon::Array, args)
                    if matches!(args.first(), Some(Type::Con(TyCon::String, _)))
            )
    }

    /// Reads one attribute of a field into `flag`.
    fn flag_attribute(&mut self, decorator: &Decorator, flag: &mut FlagField) -> bool {
        let Some((Derive::Flag, name)) = self.res.attribute(decorator) else {
            return true;
        };
        let fail = |message: &str, label: &str, help: &str| {
            Diagnostic::error(message, decorator.span)
                .with_label(label)
                .with_help(help)
        };
        let problem = match name {
            "name" => match string_arg(decorator) {
                Some(text) if valid_name(&text) => {
                    flag.flag = text;
                    None
                }
                Some(_) => Some(fail(
                    "`@Flag.name` needs a name of letters, digits and `-`",
                    "not a flag name",
                    "write it without the dashes, as in `@Flag.name(\"max-conn\")`",
                )),
                None => Some(fail(
                    "`@Flag.name` needs the name",
                    "expected one string",
                    "write `@Flag.name(\"listen\")`",
                )),
            },
            "short" => match string_arg(decorator) {
                Some(text)
                    if text.chars().count() == 1
                        && text.chars().all(|c| c.is_ascii_alphabetic()) =>
                {
                    flag.short = Some(text);
                    None
                }
                _ => Some(fail(
                    "`@Flag.short` needs one letter",
                    "expected one letter, as a string",
                    "write `@Flag.short(\"p\")` for `-p`",
                )),
            },
            "help" => match string_arg(decorator) {
                Some(text) if !text.contains('\n') => {
                    flag.help = text;
                    None
                }
                _ => Some(fail(
                    "`@Flag.help` needs one line of text",
                    "expected one string without line breaks",
                    "write `@Flag.help(\"the port to listen on\")`",
                )),
            },
            "rest" if decorator.args.is_some() => Some(fail(
                "`@Flag.rest` takes no arguments",
                "remove the parentheses",
                "write `@Flag.rest files: array<string>`",
            )),
            "rest" => {
                flag.rest = true;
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
}

/// Letters, digits and `-`, starting with a letter.
fn valid_name(text: &str) -> bool {
    text.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
        && text.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}
