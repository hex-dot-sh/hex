//! Snapshot tests for patterns (reference §6).

use hex_syntax::print::print_module;
use hex_syntax::{parse, SourceFile};

fn dump(text: &str) -> String {
    let file = SourceFile::new("test.hex", text);
    let parsed = parse(&file);
    let mut out = print_module(&parsed.module);
    for diagnostic in &parsed.diagnostics {
        out.push('\n');
        out.push_str(&diagnostic.render(&file));
    }
    out
}

/// One `switch` case per line of `patterns`, each with body `0`.
fn cases(patterns: &str) -> String {
    let arms: String = patterns
        .lines()
        .map(|p| format!("  | {p} => 0\n"))
        .collect();
    dump(&format!("let f = switch x {{\n{arms}  }}\n"))
}

#[test]
fn literals_and_ranges() {
    insta::assert_snapshot!(cases(
        "0\n-1\n42i8\n1.5\n\"GET\"\n'a'\ntrue\nfalse\n()\n'a'..'z'\n1..9\n-5..5"
    ));
}

#[test]
fn names_wildcards_constructors() {
    insta::assert_snapshot!(cases(
        "_\nn\nNone\nSome(x)\nNode(l, v, r)\nOk()\nHttp.Get\nError(NotFound(id))\nSome(_)"
    ));
}

#[test]
fn tuples_records_arrays() {
    insta::assert_snapshot!(cases(
        "(0, y)\n(Get, \"/\")\n(a, (b, c))\n{name, age: 18}\n{user: {name}}\n\
         []\n[a, b]\n[first, ...rest]\n[...all]\n[_, ..._]\n(x)"
    ));
}

#[test]
fn or_and_as() {
    insta::assert_snapshot!(cases(
        "A | B\n(Post | Put, _)\nSome(x) as whole\nA | B as either\nSome(1 | 2)\n[Some(x) as y, ...rest]"
    ));
}

#[test]
fn spec_route_example() {
    insta::assert_snapshot!(dump(
        "let route = (req: request) =>\n  switch (req.method, req.path) {\n  | (Get, \"/\") => Home\n  \
         | (Get, path) if path->String.startsWith(\"/users/\") => UserPage(path)\n  \
         | (Post | Put, _) => Write\n  | _ => NotFound\n  }\n"
    ));
}

#[test]
fn or_pattern_cases_across_lines() {
    insta::assert_snapshot!(dump(
        "let f = switch x {\n  | A\n  | B => 1\n  | C => 2\n  }\n"
    ));
}

#[test]
fn patterns_in_let_params_and_for() {
    insta::assert_snapshot!(dump(
        "let (host, path) = (\"hex.sh\", \"/docs\")\n\
         let {name, id} = user\n\
         let f = () => {\n  let Some(owner) = repo.owner else { return Error(NoOwner(repo.id)) }\n  \
         for (k, v) in pairs { log(k) }\n  owner\n}\n\
         let g = ((a, b), {x}: point, [first, ..._]) => a\n\
         let h = (Circle({radius})) => radius\n"
    ));
}

#[test]
fn pattern_errors() {
    insta::assert_snapshot!(cases(
        "`x`\n\"a\"..\"z\"\n1..'z'\n{...u}\n[...rest, last]\n[...a, ...b]\nFloat.pi\n- x\nSome(x) as Y\n(a,)"
    ));
}
