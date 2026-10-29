//! Snapshot tests for lowering to the IR (T35).

use hex_codegen::lower;
use hex_syntax::{parse, SourceFile};
use hex_types::{check, resolve_program, NoFiles};

/// The IR of a program, or its errors.
fn ir(text: &str) -> String {
    let file = SourceFile::new("main.hex", text);
    let parsed = parse(&file);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let res = resolve_program(&file, &parsed.module, &mut NoFiles);
    let checked = check(&parsed.module, &res);
    let errors: Vec<_> = res.diagnostics.iter().chain(&checked.diagnostics).collect();
    assert!(errors.is_empty(), "{errors:?}");
    match lower(&parsed.module, &res, &checked) {
        Ok(program) => program.to_string(),
        Err(diagnostics) => diagnostics
            .iter()
            .map(|d| d.render(&file))
            .collect::<Vec<_>>()
            .join("\n"),
    }
}

#[test]
fn hello() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/m1/hello.hex");
    insta::assert_snapshot!(ir(&std::fs::read_to_string(path).unwrap()));
}

#[test]
fn instances_and_reference_counts() {
    insta::assert_snapshot!(ir("let id = x => x\n\
         let greet = (name: string) => Console.log(name)\n\
         let twice = (s: string) => {\n  greet(s)\n  greet(s)\n}\n\
         let pick = (a: string, b: string) => a\n\
         pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
         let hi = id(\"hi\")\n  twice(hi)\n  let _ = pick(\"a\", \"b\")\n  \
         let n = id(42)\n  let o = Some(\"x\")\n  Ok()\n}\n"));
}

#[test]
fn forms_of_later_tasks() {
    insta::assert_snapshot!(ir(
        "pub let main = (args: array<string>): result<unit, Error.t> => {\n  \
         Console.log(`${1 + 2}`)\n  let f = x => x\n  Ok()\n}\n"
    ));
}
