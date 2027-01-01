//! What a program for the browser cannot use (WA7, D390): the errors, and
//! the list of the runtime's functions behind them.

use std::collections::BTreeSet;
use std::path::Path;

use hex_codegen::ir::Width;
use hex_codegen::lower::browser::has;
use hex_codegen::lower_release_for;
use hex_syntax::{parse, SourceFile};
use hex_types::{check, resolve_program, NoFiles};

/// What the build for the browser says of the program `text`.
fn errors(text: &str) -> String {
    let file = SourceFile::new("main.hex", text);
    let parsed = parse(&file);
    let mut res = resolve_program(&file, &parsed.module, &mut NoFiles);
    let checked = check(&parsed.module, &mut res);
    let found: Vec<_> = (parsed.diagnostics.iter())
        .chain(&res.diagnostics)
        .chain(&checked.diagnostics)
        .collect();
    assert!(found.is_empty(), "{found:?}");
    let mut files = vec![&file];
    files.extend(res.files.iter().map(|f| &f.file));
    match lower_release_for(&file, &parsed.module, &res, &checked, Width::W32) {
        Ok(_) => String::new(),
        Err(found) => (found.iter())
            .map(|d| d.render_files(&files) + "\n")
            .collect(),
    }
}

#[test]
fn the_error_is_where_the_program_uses_it() {
    insta::assert_snapshot!(errors(
        r#"
let load = (path: string): result<string, Error.t> => {
  let text = try Fs.readText(path)
  Ok(text)
}

let waits = (n: int): int => {
  Task.sleep(~ms=n)
  n
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let total = Task.scope(s => {
    s->Task.spawn(() => Console.log("x"))
    1
  })
  let n = total + 1
  let texts = ["a"]->Array.map(load)
  let waited = [1]->Array.map(waits)->Array.map(waits)
  let answers = ["a.example"]->Array.map(Dns.lookup)
  Console.log(`${n} ${Array.length(texts)} ${Array.length(waited)} ${Array.length(answers)}`)
  Ok()
}
"#
    ));
}

#[test]
fn only_what_the_program_reaches_counts() {
    let text = |main: &str| {
        format!(
            "let unused = (path: string): result<string, Error.t> => Ok(try Fs.readText(path))\n\
             pub let main = (_args: array<string>): result<unit, Error.t> => {{\n{main}\n  Ok()\n}}\n"
        )
    };
    for main in [
        "  Console.log(\"a\")",
        "  let m = Map.fromEntries([(1, \"b\")])\n  Console.log(`${m}`)",
        "  Console.log(Html.toString(Html.p([], [Html.text(\"a < b\")])))",
        "  Console.log(`${Date.make()} ${Time.now()->Time.since}`)",
        "  Console.log(`${Date.zone(\"Asia/Jakarta\")->Result.isOk}`)",
        "  Console.log(`${Crypto.uuid()} ${Bytes.length(Crypto.randomBytes(8))}`)",
        "  Log.info(\"a\", ~fields=[(\"b\", \"c\")])",
        "  Console.log(Path.join([\"a\", \"b\"]))",
        "  Console.log(Json.print(Json.object([(\"a\", Json.int(1))])))",
        "  Console.log(`${Math.sqrt(2.0)} ${Float.toFixed(1.5, 2)}`)",
        "  Console.log(`${\"a,b\"->String.split(\",\")}`)",
        "  let m = SharedMap.make()\n  Console.log(`${m->SharedMap.update(1, 0, n => n + 1)}`)",
        "  let s = Shared.make([1])\n  Console.log(`${s->Shared.update(xs => xs->Array.concat([2]))}`)",
    ] {
        assert_eq!(errors(&text(main)), "", "{main}");
    }
}

/// The names after `fn ` in the source `text` that start with `hex_`.
fn functions(text: &str) -> BTreeSet<String> {
    (text.split("fn hex_").skip(1))
        .map(|rest| {
            let end = rest.find(|c: char| !c.is_ascii_alphanumeric() && c != '_');
            format!("hex_{}", &rest[..end.unwrap_or(rest.len())])
        })
        .collect()
}

#[test]
fn every_function_of_the_runtime_is_there_or_not() {
    // A function in a module that a browser has is there; one of the
    // modules that only native programs have, or that `wasm/` replaces and
    // does not write again, is on the list. So a new function of the
    // runtime needs a decision, and this fails until it has one.
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../hex-runtime/src");
    let read = |path: &Path| std::fs::read_to_string(path).unwrap_or_default();
    let modules = read(&src.join("lib.rs"));
    let (mut there, mut native) = (BTreeSet::new(), BTreeSet::new());
    let mut condition = "";
    for line in modules.lines() {
        if line.starts_with("#[cfg") {
            condition = line;
        }
        let Some(name) = (line.strip_prefix("pub mod ")).and_then(|l| l.strip_suffix(';')) else {
            continue;
        };
        let mut text = read(&src.join(format!("{name}.rs")));
        for entry in std::fs::read_dir(src.join(name)).into_iter().flatten() {
            text += &read(&entry.unwrap().path());
        }
        let found = functions(&text);
        if condition.is_empty() {
            there.extend(found);
        } else {
            native.extend(found);
            there.extend(functions(&read(&src.join(format!("wasm/{name}.rs")))));
        }
        condition = "";
    }
    assert!(there.len() > 100 && native.len() > 100);
    // The assembly that switches the stacks of tasks.
    for name in ["hex_enter", "hex_switch"] {
        assert!(native.remove(name), "{name}");
    }
    let missing: Vec<_> = there.iter().filter(|f| !has(f)).collect();
    assert!(missing.is_empty(), "there, but on the list: {missing:?}");
    let unlisted: Vec<_> = (native.difference(&there)).filter(|f| has(f)).collect();
    assert!(
        unlisted.is_empty(),
        "only in native programs, and not on the list of `lower/browser.rs`: {unlisted:?}"
    );
}

/// The program `text` for the browser.
fn lowered(text: &str) -> hex_codegen::ir::Program {
    let file = SourceFile::new("/home/ana/shop/src/main.hex", text);
    let parsed = parse(&file);
    let mut res = resolve_program(&file, &parsed.module, &mut NoFiles);
    let checked = check(&parsed.module, &mut res);
    lower_release_for(&file, &parsed.module, &res, &checked, Width::W32).expect("it compiles")
}

/// The functions with a body whose name has `part` in it.
fn kept<'a>(program: &'a hex_codegen::ir::Program, part: &str) -> Vec<&'a str> {
    (program.functions.iter())
        .filter(|f| f.name.contains(part) && f.body != [hex_codegen::ir::Stmt::Unreachable])
        .map(|f| f.name.as_str())
        .collect()
}

#[test]
fn instances_that_are_the_same_are_one_function() {
    // `even` and `odd` call each other, and are the same for any object;
    // an `int` is stored another way, and `other` calls another function.
    let program = lowered(
        r#"
let rec even = (x: 'a, n: int): array<'a> =>
  if n > 90 { [x, x] } else { odd(x, n + 1)->Array.concat(even(x, n + 2)) }
and odd = (x: 'a, n: int): array<'a> =>
  if n > 91 { [x] } else { even(x, n + 1)->Array.concat(even(x, n + 3)) }

let rec up = (n: int): int => if n > 90 { n } else { up(n + 1) + up(n + 2) }
let rec other = (n: int): int => if n > 90 { n } else { up(n + 1) + other(n + 2) }

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let texts = even("a", 1)->Array.length
  let lists = even([1], 1)->Array.length
  let numbers = even(1, 1)->Array.length
  Console.log(`${texts} ${lists} ${numbers} ${up(1)} ${other(1)}`)
  Ok()
}
"#,
    );
    assert_eq!(
        kept(&program, "even").len(),
        2,
        "{:?}",
        kept(&program, "even")
    );
    assert_eq!(
        kept(&program, "odd").len(),
        2,
        "{:?}",
        kept(&program, "odd")
    );
    assert_eq!(kept(&program, "up").len(), 1);
    assert_eq!(kept(&program, "other").len(), 1);
}

#[test]
fn a_program_does_not_say_where_it_was_built() {
    let program = lowered(
        r#"
pub let main = (args: array<string>): result<unit, Error.t> => {
  if Array.length(args) > 5 { panic("no") }
  Ok()
}
"#,
    );
    let files: Vec<_> = program.locations.iter().map(|at| &at.file).collect();
    assert!(
        files.iter().any(|file| *file == "shop/src/main.hex"),
        "{files:?}"
    );
    assert!(files.iter().all(|file| !file.starts_with('/')), "{files:?}");
}
