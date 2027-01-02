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

/// Why each function below runs its closure on the spot, by the start of its
/// line. `ON_THE_SPOT` in `hex_codegen::spot` has what the runtime does.
const WHY: &[(&str, &str)] = &[
    (
        "core/Array.hex.sort ",
        "`Array.toSorted`, written in Hex, does it and calls the closure",
    ),
    (
        "core/Constructors.hex.",
        "the compiler puts the closure's body there for each constructor",
    ),
    (
        "core/Fields.hex.",
        "the compiler puts the closure's body there for each field",
    ),
    (
        "core/Map.hex.update ",
        "`Map.updated`, written in Hex, does it and calls the closure",
    ),
    (
        "core/Shared.hex.givesBack ",
        "gives the closure itself; `Shared.modify` calls it at once",
    ),
    (
        "core/Task.hex.runCaught ",
        "`hex_task_isolate` calls it on this task, and catches it",
    ),
    (
        "core/Task.hex.runScope ",
        "`hex_task_scope` calls it on this task, then waits for the others",
    ),
    (
        "core/Task.hex.runSteady ",
        "`hex_task_steady` calls it on this task, and catches it",
    ),
    (
        "core/Task.hex.runTimed ",
        "`hex_task_timeout` calls it on this task; the alarm holds only the scope",
    ),
    (
        "hex/Crypto.hex.seededRun ",
        "`hex_crypto_seeded_run` calls it once in a scope with the seed",
    ),
    (
        "hex/Env.hex.varsRun ",
        "`hex_env_vars_run` calls it once in a scope with the variables",
    ),
    (
        "hex/Fs.hex.memoryRun ",
        "`hex_fs_memory_run` calls it once in a scope with the files",
    ),
    (
        "hex/Http.hex.mockRun ",
        "`hex_http_mock_run` calls it once in a scope with the answers",
    ),
    (
        "hex/Log.hex.collectRun ",
        "`hex_log_collect_run` calls it once in a scope with the collector",
    ),
    (
        "hex/Process.hex.mockRun ",
        "`hex_process_mock_run` calls it once in a scope with the programs",
    ),
    (
        "hex/Query.hex.",
        "never called: the compiler makes SQL of its body",
    ),
    (
        "hex/Sql.hex.Pool.guard ",
        "its body, followed by `hex_codegen::spot`: `Task.steady` and `Task.undoing`",
    ),
    (
        "hex/Sql.hex.Pool.use ",
        "its body, followed by `hex_codegen::spot`: `Task.steady` and `Task.undoing`",
    ),
    (
        "hex/Sql.hex.transaction",
        "its body, followed by `hex_codegen::spot`: `Task.steady` and `Task.undoing`",
    ),
    (
        "hex/Test.hex.runRaw ",
        "`hex_test_run` calls it once on this task, or drops it",
    ),
    (
        "hex/Time.hex.fixedRun ",
        "`hex_time_fixed_run` calls it once in a scope with the clock",
    ),
];

#[test]
fn stdlib_functions_trusted_to_run_a_closure_on_the_spot() {
    // A new line here is a promise that Rust code (or a body the analysis
    // cannot follow) runs the closure before the call returns, on the same
    // task. If it does not, mark the parameter `@stores` or `@onTask`. If it
    // does, say in `WHY` how you know, from the code that runs it.
    let text: String = stdlib::names().map(|n| format!("open {n}\n")).collect();
    let file = SourceFile::new("all.test.hex", text);
    let parsed = parse(&file);
    let mut res = resolve(&parsed.module);
    let checked = check(&parsed.module, &mut res);
    // Nothing in the stdlib gives a closure that changes a variable to a
    // function nothing is known of, but `Iter`, whose type promises it.
    let closures: Vec<_> = (checked.diagnostics.iter())
        .filter(|d| d.message.contains("closure"))
        .collect();
    assert!(closures.is_empty(), "{closures:?}");
    let mut out = Vec::new();
    for f in &res.files {
        trusted(&f.module.items, f.file.name(), &res, &checked, &mut out);
    }
    out.sort();
    for line in &mut out {
        let why = WHY.iter().find(|(start, _)| line.starts_with(start));
        let (_, why) = why.unwrap_or_else(|| panic!("`WHY` says nothing of {line}"));
        *line = format!("{line}: {why}");
    }
    insta::assert_snapshot!(out.join("\n"));
}
