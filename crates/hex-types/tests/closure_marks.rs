//! Which closures a function of the stdlib may keep, or run on another
//! task, is read from its body (`escape.rs`), except where there is none: a
//! native function says it by hand, with `@stores` or `@onTask`. One that
//! keeps a closure without saying so lets a program change a `let mut`
//! variable from two tasks at once.

use hex_syntax::ast::*;
use hex_syntax::{parse, SourceFile};
use hex_types::types::DeclBody;
use hex_types::{check, resolve, stdlib, Checked, Resolution, TyCon, Type};

/// Whether `ty` holds a function a call could be given a closure for.
fn takes_function(ty: &Type, checked: &Checked, depth: u32) -> bool {
    match ty {
        Type::Fun(..) => true,
        Type::Con(con, args) => {
            args.iter().any(|t| takes_function(t, checked, depth))
                || match con {
                    TyCon::Named(id) if depth < 4 => match checked.types.get(id).map(|d| &d.body) {
                        Some(DeclBody::Alias(t)) => takes_function(t, checked, depth + 1),
                        _ => false,
                    },
                    _ => false,
                }
        }
        Type::Tuple(ts) => ts.iter().any(|t| takes_function(t, checked, depth)),
        _ => false,
    }
}

/// The native functions with an unmarked parameter that takes a closure,
/// and the ones marked `@runsHere` against what their body says.
fn trusted(
    items: &[Item],
    module: &str,
    res: &Resolution,
    checked: &Checked,
    out: &mut Vec<String>,
) {
    for item in items {
        match &item.kind {
            ItemKind::Module { name, items } => {
                trusted(items, &format!("{module}.{}", name.text), res, checked, out)
            }
            ItemKind::LetDecl { name, .. } => {
                let id = res.bindings[&name.span];
                let Type::Fun(params, _) = &checked.def_types[&id].ty else {
                    continue;
                };
                for (index, param) in params.iter().enumerate() {
                    let marked = res
                        .closure_marks
                        .get(&id)
                        .is_some_and(|marks| marks.iter().any(|(i, _)| *i == index));
                    if !marked && takes_function(&param.ty, checked, 0) {
                        out.push(format!("{module}.{} {index}: native", name.text));
                    }
                }
            }
            ItemKind::Let(Let {
                pattern:
                    Pattern {
                        kind: PatternKind::Var(name),
                        ..
                    },
                ..
            }) => {
                let marks = res.closure_marks.get(&res.bindings[&name.span]);
                for (index, mark) in marks.into_iter().flatten() {
                    if matches!(mark, hex_types::ClosureMark::Here) {
                        out.push(format!("{module}.{} {index}: @runsHere", name.text));
                    }
                }
            }
            _ => {}
        }
    }
}

#[test]
fn stdlib_functions_trusted_to_run_a_closure_on_the_spot() {
    // A new line here is a promise that Rust code (or a body the analysis
    // cannot follow) runs the closure before the call returns, on the same
    // task. If it does not, mark the parameter `@stores` or `@onTask`.
    let text: String = stdlib::names().map(|n| format!("open {n}\n")).collect();
    let file = SourceFile::new("all.test.hex", text);
    let parsed = parse(&file);
    let mut res = resolve(&parsed.module);
    let checked = check(&parsed.module, &mut res);
    let mut out = Vec::new();
    for f in &res.files {
        trusted(&f.module.items, f.file.name(), &res, &checked, &mut out);
    }
    out.sort();
    insta::assert_snapshot!(out.join("\n"));
}
