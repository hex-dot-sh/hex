//! Completion and signature help (T114). `$0` marks the cursor.

use std::collections::HashMap;

use hex_types::{complete, signature_help, MemoryLoader, ModuleName, ModuleOrigin};

fn loader() -> MemoryLoader {
    let mut files = HashMap::new();
    files.insert(
        "geometry.hex".to_string(),
        "/** A point in the plane. */\npub type point = {x: float, y: float}\n\
         pub let origin = {x: 0.0, y: 0.0}\n\
         pub let distance = (a: point, b: point): float => a.x - b.x\n\
         let hidden = 1\n"
            .to_string(),
    );
    MemoryLoader { files }
}

/// The module `name` of the package, whose file is `file`.
fn own(name: &str, file: &str) -> ModuleName {
    ModuleName {
        name: name.to_string(),
        origin: ModuleOrigin::Own {
            file: file.to_string(),
        },
    }
}

/// The completions at `$0`, one per line: label, kind and type.
fn completions(source: &str) -> String {
    completions_in("main.hex", source, &[own("Geometry", "geometry.hex")])
}

/// The same in the file `name` of a package whose own modules and
/// `hex.toml` give the names `modules`.
fn completions_in(name: &str, source: &str, modules: &[ModuleName]) -> String {
    let offset = source.find("$0").expect("a cursor") as u32;
    let text = source.replace("$0", "");
    let items = complete(&text, offset, name, &mut loader(), modules);
    items
        .iter()
        .map(|item| {
            let detail = item.detail.as_deref().unwrap_or("");
            let insert = if item.insert == item.label {
                String::new()
            } else {
                format!(" -> {}", item.insert)
            };
            format!("{} ({}){insert}: {detail}", item.label, item.kind.label())
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn labels(source: &str) -> Vec<String> {
    completions(source)
        .lines()
        .map(|line| line.split(' ').next().unwrap_or("").to_string())
        .collect()
}

#[test]
fn names_in_scope() {
    // Locals, parameters, top-level items and modules; the prefix filters.
    let source = "let total = 3\n\
                  let twice = (count: int) => {\n  let tally = count * 2\n  t$0\n}\n";
    insta::assert_snapshot!(completions(source));
    // With nothing typed, every name in scope is offered.
    let all = labels("let total = 3\nlet f = (count: int) => $0\n");
    // `f` is not in scope in its own body: it is not `let rec`.
    for name in ["total", "count", "Some", "Array", "Geometry"] {
        assert!(all.contains(&name.to_string()), "{name} in {all:?}");
    }
}

/// The labels of the completions at `$0` in the file `name`.
fn labels_in(name: &str, source: &str) -> Vec<String> {
    let offset = source.find("$0").expect("a cursor") as u32;
    let text = source.replace("$0", "");
    complete(&text, offset, name, &mut loader(), &[])
        .into_iter()
        .map(|item| item.label)
        .collect()
}

#[test]
fn test_modules_are_offered_in_test_files_only() {
    // `Test` and `Bench` are modules of a `.test.hex` file alone.
    let source = "let testArea = () => $0\n";
    let ordinary = labels_in("main.hex", source);
    let tests = labels_in("geometry.test.hex", source);
    for name in ["Test", "Bench"] {
        assert!(!ordinary.contains(&name.to_string()), "{name} in main.hex");
        assert!(tests.contains(&name.to_string()), "{name} in {tests:?}");
    }
    assert!(ordinary.contains(&"Array".to_string()));
    // Their members too.
    let members = labels_in("geometry.test.hex", "let testArea = () => Test.eq$0\n");
    assert_eq!(members, ["equal"]);
    let none = labels_in("main.hex", "let area = () => Test.eq$0\n");
    assert!(none.is_empty(), "{none:?}");
    // Not what the compiler calls, which the library keeps for itself.
    for source in [
        "let testArea = () => Test.reg$0\n",
        "let a = () => Formal.reg$0\n",
    ] {
        let kept = labels_in("geometry.test.hex", source);
        assert!(kept.is_empty(), "{kept:?}");
    }
}

#[test]
fn module_names_say_what_they_are() {
    // Where a path may start: the package's own modules with their files,
    // the names of its `hex.toml`, then the built-in modules with their
    // paths and the core modules. The package's `Http` hides the built-in
    // one, which is offered under the name `[modules]` gives it only.
    let modules = [
        own("Http", "src/web/Http.hex"),
        ModuleName {
            name: "HexHttp".to_string(),
            origin: ModuleOrigin::of_stdlib("Http"),
        },
        ModuleName {
            name: "Helpers".to_string(),
            origin: ModuleOrigin::Dependency {
                package: "acme/helpers".to_string(),
                module: false,
            },
        },
    ];
    insta::assert_snapshot!(completions_in("main.hex", "let x = H$0\n", &modules));
    // A core module, and one that only a test file has.
    insta::assert_snapshot!(completions_in(
        "geometry.test.hex",
        "let testArea = () => Be$0\n",
        &modules
    ));
    let all = completions_in("main.hex", "let x = $0\n", &modules);
    for line in [
        "Array (module): core module",
        "Int (module): core module",
        "Postgres (module): built-in module `hex/postgres`",
        "Date (module): built-in module `hex/date`",
        "Toml (module): built-in module `hex/toml`",
    ] {
        assert!(all.lines().any(|l| l == line), "{line} in\n{all}");
    }
    // Each name once, and none that is no module of this compiler.
    let https = all.lines().filter(|l| l.starts_with("Http ")).count();
    assert_eq!(https, 1, "{all}");
    assert!(!all.lines().any(|l| l.starts_with("Zstd ")), "{all}");
}

#[test]
fn members_of_a_module_and_a_trait() {
    // The public members after `Module.`, also of a file module and of a
    // trait; private ones are left out.
    insta::assert_snapshot!(completions("let p = Geometry.$0\n"));
    let trait_items = labels(
        "trait Describe = {\n  let describe: self => string\n  let short: self => string\n}\n\
         let d = Describe.de$0\n",
    );
    assert_eq!(trait_items, ["describe"]);
    let array = labels("let n = Array.len$0\n");
    assert_eq!(array, ["length"]);
}

#[test]
fn fields_of_a_record() {
    let source = "type user = {name: string, age: int}\n\
                  let show = (u: user) => u.$0\n";
    insta::assert_snapshot!(completions(source));
}

#[test]
fn functions_that_take_the_piped_value() {
    // After `->`: functions whose first argument takes the value on the
    // left, in scope and in the modules.
    let source = "type user = {name: string}\n\
                  let greet = (u: user): string => u.name\n\
                  let count = (n: int): int => n\n\
                  let go = (u: user) => u->$0\n";
    let items = labels(source);
    assert!(items.contains(&"greet".to_string()), "{items:?}");
    assert!(!items.contains(&"count".to_string()), "{items:?}");
    let on_array = labels("let go = (xs: array<int>) => xs->$0\n");
    assert!(on_array.contains(&"Array.map".to_string()), "{on_array:?}");
    // After `->Array.` it is the module's members.
    let members = labels("let go = (xs: array<int>) => xs->Array.ma$0\n");
    assert!(members.contains(&"map".to_string()), "{members:?}");
    let on_string = labels("let go = (s: string) => s->$0\n");
    assert!(
        on_string.contains(&"String.length".to_string()),
        "{on_string:?}"
    );
    assert!(
        !on_string.contains(&"Array.map".to_string()),
        "{on_string:?}"
    );
}

/// The signature at `$0`, with the active parameter in brackets.
fn signature(source: &str) -> String {
    let offset = source.find("$0").expect("a cursor") as u32;
    let text = source.replace("$0", "");
    let Some(help) = signature_help(&text, offset, "main.hex", &mut loader()) else {
        return "none".to_string();
    };
    match help.active {
        Some(i) => {
            let (start, end) = help.params[i];
            let (start, end) = (start as usize, end as usize);
            format!(
                "{}[{}]{}",
                &help.label[..start],
                &help.label[start..end],
                &help.label[end..]
            )
        }
        None => help.label,
    }
}

#[test]
fn signature_help_marks_the_argument() {
    let decl =
        "let resize = (bytes: array<u8>, ~width: int, ~height: option<int>=?): string => \"\"\n";
    insta::assert_snapshot!([
        format!("{decl}let a = resize($0"),
        format!("{decl}let a = resize([1u8], $0)"),
        format!("{decl}let a = resize([1u8], ~height=$0"),
        format!("{decl}let a = [1u8]->resize(~wid$0"),
        "let a = Geometry.distance(Geometry.origin, $0)".to_string(),
        "let a = (\"x\")".to_string() + "$0",
    ]
    .iter()
    .map(|s| signature(s))
    .collect::<Vec<_>>()
    .join("\n"));
}

/// Analyzes `text` as `main.hex` next to `geometry.hex`.
fn analysis(text: &str) -> hex_types::Analysis {
    hex_types::analyze(hex_syntax::SourceFile::new("main.hex", text), &mut loader())
}

#[test]
fn inlay_hints_show_inferred_types() {
    // T115: names written without a type get one; annotated names and
    // functions bound with `let` do not.
    let text = "let total = 3\n\
                let typed: int = 4\n\
                let double = (n, m: int) => {\n  let sum = n + m\n  switch Some(sum) {\n  | Some(v) => v\n  | None => 0\n  }\n}\n\
                let local = () => {\n  let inner = x => x\n  inner(1)\n}\n";
    let analysis = analysis(text);
    let hints: Vec<String> = hex_types::inlay_hints(&analysis, 0, text.len() as u32)
        .iter()
        .map(|hint| {
            let line = text[..hint.offset as usize].lines().last().unwrap_or("");
            format!("{line}<{}>", hint.label)
        })
        .collect();
    insta::assert_snapshot!(hints.join("\n"));
}

#[test]
fn occurrences_are_found_across_files() {
    // T115: the uses of `Geometry.distance` in this file and its binding
    // in `geometry.hex`, by file name and a span inside that file.
    let text = "let a = Geometry.distance(Geometry.origin, Geometry.origin)\n\
                let b = Geometry.distance\n";
    let analysis = analysis(text);
    let offset = text.find("distance").unwrap() as u32;
    let target = hex_types::definition_place(&analysis, offset).expect("a definition");
    assert_eq!(target.file, "geometry.hex");
    let found: Vec<(String, u32)> = hex_types::occurrences(&analysis, &target)
        .into_iter()
        .map(|p| (p.file, p.span.start))
        .collect();
    let second = text.rfind("distance").unwrap() as u32;
    assert_eq!(
        found,
        [
            ("geometry.hex".to_string(), target.span.start),
            ("main.hex".to_string(), offset),
            ("main.hex".to_string(), second),
        ]
    );
    // The stdlib cannot be renamed.
    let text = "let n = Array.length([1])\n";
    let analysis = self::analysis(text);
    let offset = text.find("length").unwrap() as u32;
    assert_eq!(hex_types::definition_place(&analysis, offset), None);
}

#[test]
fn quick_fixes_are_certain_fixes() {
    // T115: a misspelled name, field or module member, a `let` that is
    // assigned to, and a record that needs parentheses.
    let text = "type user = {name: string}\n\
                let total = 1\n\
                let f = (u: user) => {\n  let count = 0\n  count = totl\n  Console.log(u.nme)\n  Array.lenght([1])\n  if u == {name: \"a\"} { () }\n}\n";
    let analysis = analysis(text);
    let mut fixes: Vec<String> = Vec::new();
    for diagnostic in &analysis.diagnostics {
        for fix in diagnostic.fixes() {
            let edits: Vec<String> = fix
                .edits
                .iter()
                .map(|(span, new)| {
                    format!(
                        "{:?} -> {new:?}",
                        &text[span.start as usize..span.end as usize]
                    )
                })
                .collect();
            fixes.push(format!("{}: {}", fix.title, edits.join(", ")));
        }
    }
    fixes.sort();
    insta::assert_snapshot!(fixes.join("\n"));
}

const CHECK: &str = "pub trait Check = { let check: self => int }\n\
                     pub derive Check for record = {\n  \
                     @attribute(Field)\n  let min: 'field => 'field = x => x\n  \
                     @attribute(Type)\n  let title: string => string = s => s\n  \
                     let check = _ => 0\n}\n";

#[test]
fn derive_names_are_completed_in_deriving() {
    // T411: in `@deriving(...)`, the built-in derives and the traits with
    // a derive written in Hex.
    insta::assert_snapshot!(completions(&format!(
        "{CHECK}@deriving(Json, $0)\ntype t = {{a: int}}\n"
    )));
}

#[test]
fn attributes_are_completed_after_an_at() {
    // T411: after `@`, the decorators of the language and the attributes
    // of the derives the type names, short; a type further down sees none.
    insta::assert_snapshot!(completions(&format!(
        "{CHECK}@deriving(Check, Json)\ntype t = {{@$0 a: int}}\n"
    )));
    insta::assert_snapshot!(completions(&format!(
        "{CHECK}@deriving(Check)\ntype t = {{a: int}}\ntype u = {{@$0 a: int}}\n"
    )));
}

#[test]
fn constructors_filtered_by_the_expected_type() {
    // D331 (2), T430: where a variant is expected, completion offers that
    // type's constructors and no others, also one not in scope; with no
    // expected type, every constructor in scope, from either type.
    let source = "type align = Start | Center | End\n\
                  type textAlign = Left | Center | Right\n\
                  let a: textAlign = $0\n";
    assert_eq!(constructors(source), ["Center", "Left", "Right"]);
    let source = "type align = Start | Center | End\n\
                  let f = (x: option<align>) => x == $0\n";
    assert_eq!(constructors(source), ["None", "Some"]);
    let source = "let f = (s: Html.Css.Display.t) => s == Fl$0\n";
    assert_eq!(constructors(source), ["Flex"]);
    let source = "type align = Start | Center | End\n\
                  type textAlign = Left | Center | Right\n\
                  let a = $0\n";
    let found = constructors(source);
    for name in ["Start", "End", "Left", "Right", "Center", "Some", "None"] {
        assert!(found.iter().any(|f| f == name), "{name} in {found:?}");
    }
}

/// The labels of the constructors offered at `$0`.
fn constructors(source: &str) -> Vec<String> {
    completions(source)
        .lines()
        .filter(|line| line.contains(" (constructor)"))
        .map(|line| line.split(' ').next().unwrap_or("").to_string())
        .collect()
}
