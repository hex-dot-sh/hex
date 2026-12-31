//! The second look at the closures that change a `let mut`
//! ([`hex_codegen::spot`]). `hex_types::escape` refuses the programs here;
//! each is lowered all the same, as if it had missed them.

use hex_codegen::lower;
use hex_syntax::{parse, SourceFile};
use hex_types::{check, resolve_program, NoFiles};

/// What lowering says of a program whose only errors are those of the
/// closures it keeps; empty when it says nothing.
fn second_look(text: &str) -> String {
    let file = SourceFile::new("main.hex", text);
    let parsed = parse(&file);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let mut res = resolve_program(&file, &parsed.module, &mut NoFiles);
    let checked = check(&parsed.module, &mut res);
    let shown = |ds: &[hex_syntax::Diagnostic]| -> Vec<String> {
        ds.iter().map(|d| d.render(&file)).collect()
    };
    let others: Vec<_> = (res.diagnostics.iter().chain(&checked.diagnostics))
        .map(|d| d.render(&file))
        .filter(|d| !d.contains("closure"))
        .collect();
    assert!(others.is_empty(), "{}", others.join("\n"));
    match lower(&file, &parsed.module, &res, &checked) {
        Ok(_) => String::new(),
        Err(diagnostics) => shown(&diagnostics).join("\n"),
    }
}

/// `body` in a function where `xs` is a `let mut` array and `change` the
/// text of a closure that adds to it, after `functions`.
fn program(functions: &str, body: &str) -> String {
    let body = body.replace("$change", "() => { xs->Array.push(1) }");
    format!(
        "{functions}\nlet run = () => {{\nlet mut xs = [0]\n{body}\nxs->Array.length\n}}\n\
         pub let main = (_args: array<string>): result<unit, Error.t> => {{\nConsole.log(`${{run()}}`)\nOk()\n}}\n"
    )
}

#[test]
fn a_closure_run_on_the_spot_is_no_problem() {
    for (functions, body) in [
        ("", "[1, 2]->Array.forEach(_ => { xs->Array.push(1) })"),
        ("let twice = f => {\nf()\nf()\n}", "twice($change)"),
        ("let through = f => [1]->Array.forEach(_ => f())", "through($change)"),
        ("let rec again = (n: int, f: () => unit): unit => if n > 0 {\nf()\nagain(n - 1, f)\n}", "again(3, $change)"),
        ("", "Task.scope(_ => { xs->Array.push(1) })"),
        ("", "[1]->Array.forEach(_ => [2]->Array.forEach(n => { xs->Array.push(n) }))"),
        ("", "let s = Shared.make(1)\ns->Shared.modify((mut v) => {\nv = 2\nxs->Array.push(v)\n})"),
        // A local function, also one that another closure captured.
        ("", "let each = (f: () => unit): unit => f()\neach($change)\n[1]->Array.forEach(_ => each($change))"),
        ("", "let rec down = (n: int, f: () => unit): unit => if n > 0 {\nf()\ndown(n - 1, f)\n}\ndown(2, $change)"),
        // A closure that only reads it has its value.
        ("", "[1]->Array.forEach(_ => { xs->Array.push(1) })\nlet keep = [() => xs->Array.length]\nlet _ = keep"),
    ] {
        assert_eq!(second_look(&program(functions, body)), "", "{body}");
    }
}

#[test]
fn each_way_to_keep_a_closure_is_found() {
    // The first four are holes `hex_types::escape` once had.
    let ways = [
        ("let keep = (g as h) => h", "let f = keep($change)\nf()"),
        (
            "let call = (n: int, f: () => unit) => { if n > 0 { f() } }",
            "let f = call(_, $change)\nlet fs = [f]\nlet _ = fs",
        ),
        (
            "",
            "let mut ys: array<() => unit> = []\nys->Array.push($change)",
        ),
        (
            "let later = (s, (g as h)) => s->Task.spawn(() => h())",
            "Task.scope(s => later(s, $change))",
        ),
        ("let id = x => x", "let f = id($change)\nf()"),
        (
            "type held = {f: () => unit}",
            "let h = {f: $change}\nlet _ = h",
        ),
        ("", "let t = ($change, 1)\nlet _ = t"),
        ("", "let s = Shared.make($change)\nlet _ = s"),
        ("", "let _ = Task.both($change, () => 1)"),
        (
            "let give = (f: () => unit, k: (() => unit) => unit) => k(f)",
            "give($change, f => f())",
        ),
        (
            "",
            "let mut f = () => ()\nf = $change\nlet g = [f]\nlet _ = g",
        ),
        // Through a local function, which is followed like any other.
        ("", "let id = (f: () => unit): (() => unit) => f\nlet g = id($change)\ng()"),
        (
            "",
            "let later = (f: () => unit) => Task.scope(s => {\nlet _ = s->Task.spawn(() => f())\n})\nlater($change)",
        ),
        (
            "",
            "let each = (f: () => unit): unit => f()\nlet other = (f: () => unit): unit => { let _ = [f] }\nlet one = if Array.length(xs) > 0 { each } else { other }\none($change)",
        ),
    ];
    let mut out = Vec::new();
    for (functions, body) in ways {
        let found = second_look(&program(functions, body));
        assert!(
            found.contains("internal error"),
            "not found: {functions}\n{body}"
        );
        out.push(format!("{functions}\n{body}\n\n{found}"));
    }
    // Where a closure of the stdlib is written changes with its comments.
    let out: Vec<String> = (out.iter())
        .map(|text| match text.split_once(".closure@") {
            Some((before, after)) => {
                let end = after.find('`').expect("the name ends");
                format!("{before}.closure{}", &after[end..])
            }
            None => text.clone(),
        })
        .collect();
    insta::assert_snapshot!(out.join("\n"));
}
