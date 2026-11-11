//! Snapshot tests for name resolution.

use std::path::Path;

use hex_syntax::{parse, SourceFile};
use hex_types::{resolve, resolve_program, DefKind, DirLoader};

/// One line per resolved name: where it is used, and where it is defined
/// (or `prelude`). Then the resolution errors, rendered.
fn dump(text: &str) -> String {
    let file = SourceFile::new("test.hex", text);
    let parsed = parse(&file);
    if let Some(d) = parsed.diagnostics.first() {
        panic!("parse error:\n{}", d.render(&file));
    }
    let res = resolve(&parsed.module);
    // Only the names in this file, not in the stdlib files it loads.
    let mut uses: Vec<_> = res
        .uses
        .iter()
        .filter(|(span, _)| file.contains(span.start))
        .collect();
    uses.sort_by_key(|(span, _)| span.start);
    let mut out = String::new();
    for (span, id) in uses {
        let def = res.def(*id);
        let at = file.line_col(span.start);
        let kind = match def.kind {
            DefKind::Value { mutable: true, .. } => "mut value",
            DefKind::Value { .. } => "value",
            DefKind::Constructor => "constructor",
            DefKind::Type => "type",
            DefKind::TypeVar => "type var",
            DefKind::Module => "module",
            DefKind::Trait => "trait",
        };
        let place = match def.span {
            Some(def_span) if file.contains(def_span.start) => {
                let d = file.line_col(def_span.start);
                format!("{}:{}", d.line, d.col)
            }
            // A definition in a loaded file, such as the stdlib.
            Some(def_span) => {
                let other = res
                    .files
                    .iter()
                    .find(|f| f.file.contains(def_span.start))
                    .expect("a loaded file");
                let d = other.file.line_col(def_span.start);
                format!("{}:{}:{}", other.file.name(), d.line, d.col)
            }
            None => "prelude".to_string(),
        };
        out.push_str(&format!(
            "{}:{} {} -> {kind} {place}\n",
            at.line,
            at.col,
            file.slice(*span)
        ));
    }
    let files: Vec<&SourceFile> = std::iter::once(&file)
        .chain(res.files.iter().map(|f| &f.file))
        .collect();
    for diagnostic in &res.diagnostics {
        out.push('\n');
        out.push_str(&diagnostic.render_files(&files));
    }
    out
}

#[test]
fn scopes_and_shadowing() {
    insta::assert_snapshot!(dump(
        "let port = 8080\n\
         let port = port + 1\n\
         let f = (a, b) => {\n  let a = a + b\n  let c = {\n    let b = a\n    b\n  }\n  a + c\n}\n\
         let g = x => x\n\
         let h = x => panic(\"no\")\n"
    ));
}

#[test]
fn patterns_bind_names() {
    insta::assert_snapshot!(dump(
        "let (host, path) = (\"hex.sh\", \"/docs\")\n\
         let f = r => {\n  let {name, id: userId} = r\n  name\n}\n\
         let g = x => switch x {\n  | Some(n) if n > 0 => n\n  | Some(_) as whole => whole\n  \
         | None => 0\n  }\n\
         let h = xs => {\n  let mut total = 0\n  for (k, v) in xs { total = total + v }\n  total\n}\n\
         let i = xs => switch xs { | [first, ...rest] => rest | [] => xs }\n"
    ));
}

#[test]
fn let_else_does_not_see_its_names() {
    insta::assert_snapshot!(dump(
        "let f = repo => {\n  let Some(owner) = repo else { return owner }\n  owner\n}\n"
    ));
}

#[test]
fn let_rec_and() {
    insta::assert_snapshot!(dump(
        "let rec isEven = n => n == 0 || isOdd(n - 1)\nand isOdd = n => n != 0 && isEven(n - 1)\n\
         let rec fib = n => if n < 2 { n } else { fib(n - 1) + fib(n - 2) }\n"
    ));
}

#[test]
fn missing_rec_suggests_it() {
    insta::assert_snapshot!(dump(
        "let fib = n => if n < 2 { n } else { fib(n - 1) }\n\
         let main = () => helper(1)\n\
         let helper = x => x\n\
         let f = () => {\n  let a = b\n  let b = 1\n  let c = c + 1\n  a\n}\n"
    ));
}

#[test]
fn types_and_constructors() {
    insta::assert_snapshot!(dump(
        "type id = int\n\
         type rec tree<'a> = Leaf | Node(tree<'a>, 'a, tree<'a>)\n\
         type shape = Circle({radius: float}) | Square(float)\n\
         type pair<'a, 'b> = ('a, 'b)\n\
         let f = (s: shape): float => switch s { | Circle({radius}) => radius | Square(x) => x }\n\
         let t: tree<int> = Node(Leaf, 1, Leaf)\n\
         let max = (a: 'a, b: 'a): 'a where 'a: Ord => a\n"
    ));
}

#[test]
fn separate_namespaces() {
    insta::assert_snapshot!(dump(
        "type user = {name: string}\n\
         let user = {name: \"Ada\"}\n\
         let e = Error(\"x\")\n\
         let m = Error.make(\"x\")\n\
         let n: Error.t = m\n"
    ));
}

#[test]
fn type_errors() {
    insta::assert_snapshot!(dump(
        "type list = Nil | Cons(int, list)\n\
         type a = b\n\
         type b = int\n\
         type t = 'a\n\
         type s = strng\n\
         let x: usr = 1\n\
         type user = int\n"
    ));
}

#[test]
fn unknown_names_and_suggestions() {
    insta::assert_snapshot!(dump(
        "let name = \"Ada\"\n\
         let a = nmae\n\
         let b = none\n\
         let c = Nope\n\
         let d = Som(1)\n\
         let e = int\n\
         let f = completelyUnknown\n\
         let g = (count: int) => cuont\n"
    ));
}

#[test]
fn duplicate_and_or_pattern_bindings() {
    insta::assert_snapshot!(dump(
        "let f = (x, x) => x\n\
         let g = p => switch p { | (a, a) => a | _ => 0 }\n\
         let h = v => switch v { | Ok(x) | Error(x) => x }\n\
         let i = v => switch v { | Ok(x) | Error(_) => 0 }\n"
    ));
}

#[test]
fn open_defers_unknown_names() {
    insta::assert_snapshot!(dump(
        "let a = {\n  open Float\n  pi\n}\nlet b = pi\nopen Int\nlet c = parse(\"1\")\n"
    ));
}

#[test]
fn labeled_arguments_and_defaults() {
    insta::assert_snapshot!(dump(
        "let greet = (~name, ~greeting=\"Hello\", ~loud=greeting) => name\n\
         let a = name => greet(~name, ~greeting=name)\n"
    ));
}

#[test]
fn examples_resolve_without_errors() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    // `examples/todo-api` is the target of M2 (see `check.rs`).
    for dir in ["examples/m1"] {
        for entry in std::fs::read_dir(root.join(dir)).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_none_or(|ext| ext != "hex") {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            let file = SourceFile::new(path.display().to_string(), text);
            // Each file is a main file, loading the modules it uses (D14).
            let mut loader = DirLoader {
                root: path.parent().unwrap().to_path_buf(),
            };
            let res = resolve_program(&file, &parse(&file).module, &mut loader);
            let files: Vec<&SourceFile> = std::iter::once(&file)
                .chain(res.files.iter().map(|f| &f.file))
                .collect();
            let errors: Vec<String> = res
                .diagnostics
                .iter()
                .map(|d| d.render_files(&files))
                .collect();
            assert!(errors.is_empty(), "{}", errors.join("\n"));
        }
    }
}

#[test]
fn duplicate_types_and_constructors() {
    insta::assert_snapshot!(dump(
        "type color = Red | Green\n\
         type color = Blue\n\
         type light = Red | Off\n\
         type rec t = A\nand t = B\n\
         type v = C | C\n"
    ));
}
