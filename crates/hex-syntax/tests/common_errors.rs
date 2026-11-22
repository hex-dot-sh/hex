//! The parser errors people are most likely to meet, each with a
//! suggestion. One snapshot holds them all, so the wording can be reviewed
//! side by side.

use hex_syntax::{parse, SourceFile};

const CASES: &[(&str, &str)] = &[
    ("missing closing parenthesis", "let a = Console.log(x\n"),
    ("missing comma in an array", "let a = [1 2, 3]\n"),
    (
        "missing comma in a record",
        "let a = {id: 1 name: \"Ada\"}\n",
    ),
    (
        "unclosed block",
        "let main = () => {\n  let x = 1\n\ntype t = int\n",
    ),
    ("semicolon", "let main = () => {\n  let x = 1; x\n}\n"),
    (
        "two statements on one line",
        "let main = () => {\n  let x = 1 log(x)\n}\n",
    ),
    ("chained comparison", "let ok = 0 <= i < n\n"),
    (
        "assignment as a condition",
        "let f = x => if x = 1 { \"one\" } else { \"other\" }\n",
    ),
    (
        "record in a condition",
        "let f = p => if p == {x: 0} { true } else { false }\n",
    ),
    (
        "case without a bar",
        "let f = x => switch x {\n  Some(y) => y\n  | None => 0\n  }\n",
    ),
    (
        "thin arrow in a case",
        "let f = x => switch x {\n  | Some(y) -> y\n  | None => 0\n  }\n",
    ),
    ("if without braces", "let f = x => if x > 0 1 else 2\n"),
    (
        "else without braces",
        "let f = x => if x > 0 { 1 } else 2\n",
    ),
    ("statement at the top level", "let x = 1\nConsole.log(x)\n"),
    (
        "function keyword from other languages",
        "function add(a, b) {\n  a + b\n}\n",
    ),
    ("comparison instead of binding", "let x == 1\n"),
    ("let mut at the top level", "let mut count = 0\n"),
    ("uppercase type name", "type User = {name: string}\n"),
    ("lowercase module name", "module vec = {}\n"),
    ("unclosed string", "let s = \"hello\nlet t = 1\n"),
    ("single ampersand", "let both = a & b\n"),
    (
        "default on a positional parameter",
        "let f = (x = 1) => x\n",
    ),
    ("open as a name", "let f = () => Fs.open(\"app.log\")\n"),
    ("keyword after a dot", "let f = p => p.type\n"),
];

#[test]
fn common_errors() {
    let mut out = String::new();
    for (title, text) in CASES {
        let file = SourceFile::new("main.hex", *text);
        let parsed = parse(&file);
        assert!(!parsed.diagnostics.is_empty(), "no error for {title}");
        out.push_str(&format!("=== {title}\n"));
        for diagnostic in &parsed.diagnostics {
            assert!(
                diagnostic.help.is_some() || !diagnostic.secondary.is_empty(),
                "{title}: no suggestion in\n{}",
                diagnostic.render(&file)
            );
            out.push_str(&diagnostic.render(&file));
        }
        out.push('\n');
    }
    insta::assert_snapshot!(out);
}
