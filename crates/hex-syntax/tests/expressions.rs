//! Snapshot tests for expressions (reference §3).

use hex_syntax::print::print_module;
use hex_syntax::{parse, SourceFile};

/// Parses `let e<n> = <line>` for each line, then prints the tree and any
/// diagnostics.
fn dump(lines: &str) -> String {
    let text: String = lines
        .lines()
        .enumerate()
        .map(|(i, line)| format!("let e{i} = {line}\n"))
        .collect();
    let file = SourceFile::new("test.hex", text);
    let parsed = parse(&file);
    let mut out = print_module(&parsed.module);
    for diagnostic in &parsed.diagnostics {
        out.push('\n');
        out.push_str(&diagnostic.render(&file));
    }
    out
}

#[test]
fn literals_and_names() {
    insta::assert_snapshot!(dump(
        "42\n-7\n3.14\n\"hi\"\n'a'\ntrue\n()\nx\nFloat.pi\nNone\nNet.Http.Get\n`plain`\n``"
    ));
}

#[test]
fn templates() {
    insta::assert_snapshot!(dump(
        "`total: ${total}`\n`${a}${b}`\n`${a + 1} and ${f(x)->g} end`\n`outer ${`inner ${n}`}`"
    ));
}

#[test]
fn tuples_arrays_and_grouping() {
    insta::assert_snapshot!(dump(
        "(1, \"a\")\n(a, b, c,)\n(a + b) * c\n[]\n[1, 2, 3]\n[x, [y],]\n((a))"
    ));
}

#[test]
fn constructors_and_calls() {
    insta::assert_snapshot!(dump(
        "Some(x)\nOk()\nError(NotFound(id))\nf()\nf(a, b)\nf(a)(b)\nConsole.log(x)\nHttp.Get"
    ));
}

#[test]
fn postfix_chains() {
    insta::assert_snapshot!(dump(
        "u.name\nu.address.city\nitems[0]\nitems[i + 1].done\nmatrix[i][j]\ntry parse(s)\n(try x).y\n(try f(x))[0]"
    ));
}

#[test]
fn pipes() {
    insta::assert_snapshot!(dump(
        "x->f\nx->f(a)\ntry x->f(a)\nxs->Array.map(area)->Array.reduce(0.0, add)\n\
         port->Option.getOr(443)\nx->Some\nx->f()\n-x->abs"
    ));
}

#[test]
fn precedence_and_associativity() {
    insta::assert_snapshot!(dump(
        "a + b * c\na * b + c\na - b - c\na / b / c\na + b == c * d\n\
         a < b && c >= d || !e\na || b && c\n-a * b\n!f(x)\n- -x\n\
         a +% b *% c -% d\na % b\na != b"
    ));
}

#[test]
fn operators_continue_across_lines() {
    let file = SourceFile::new(
        "test.hex",
        "let a = 1 +\n  2\nlet b = 1\n  + 2\nlet c = xs\n  ->Array.map(f)\n  ->Array.length\nlet d = x\n  ?? y ??\n  0\n",
    );
    let parsed = parse(&file);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    insta::assert_snapshot!(print_module(&parsed.module));
}

#[test]
fn chained_comparisons() {
    insta::assert_snapshot!(dump("a < b < c\nx == y == z\n0 <= i < n && ok"));
}

#[test]
fn coalesce() {
    // `??` is the loosest operator above `=` and groups from the right; `try`
    // binds tighter (D409, D410).
    insta::assert_snapshot!(dump(
        "a ?? b\na ?? b ?? 0\n(a ?? b) ?? 0\ntry f(x) ?? b\na ?? b + 1 == c\n\
         a ?? return x\na ?? return\nx = a ?? b\n(a ?? b) || c\na ?? (b && c)"
    ));
}

#[test]
fn try_and_catch() {
    // `try` takes a whole `->` chain and binds tighter than every binary
    // operator, as `await` does in JavaScript (D410).
    insta::assert_snapshot!(dump(
        "try x\ntry a->f(b)->g\n(try a)->g\ntry x + 1\n!try x\ntry try x\ntry (x + y)\n\
         try x catch { | A => 1 | B(n) if n > 0 => n }\ntry a->f catch { | _ => return 0 } ?? b\n\
         if try x { 1 } else { 2 }\nswitch try x { | A => 1 }\ntry x catch {}"
    ));
}

#[test]
fn try_errors() {
    insta::assert_snapshot!(dump(
        "f(x?)\nx->f?->g\nf(x)?.y\nx? ?? y\ntry x catch 0\ntry\ncatch"
    ));
}

#[test]
fn coalesce_errors() {
    insta::assert_snapshot!(dump(
        "a ?? b || c\na && b ?? c\na || b && c ?? d\na ?? b || c || d\n\
         a && (b || c) ?? d\na || b ?? c || d\nf(x??)\nx??->f"
    ));
}

#[test]
fn expression_errors() {
    insta::assert_snapshot!(dump(
        "f(a, b\n(a,)\n[1, 2\nu.Name\nx->1\na +\n`${a b}`\n(a b)"
    ));
}
