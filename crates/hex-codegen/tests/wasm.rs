//! Programs for the browser (D390): what the LLVM backend writes for
//! WebAssembly, and what they do. Those that run need Node 22 or newer,
//! Rust's `wasm32-unknown-unknown` target and its `rust-lld`; without them
//! they are skipped, so `cargo test` on a machine with only Rust still
//! passes; set `HEX_REQUIRE_WASM=1` (as `scripts/linux.Dockerfile` does)
//! to make that an error. Every program is linked with `--fatal-warnings`,
//! which refuses a runtime function called with a signature that is not
//! its own.
#![cfg(feature = "llvm")]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use hex_codegen::ir::{Program, Width};
use hex_codegen::llvm::{ir_for, object_for, objects_for};
use hex_codegen::lower_release_for;
use hex_codegen::target::Target;
use hex_syntax::{parse, SourceFile};
use hex_types::{check, resolve_program, NoFiles};

fn program(text: &str, width: Width) -> Program {
    let file = SourceFile::new("main.hex", text);
    let parsed = parse(&file);
    let mut res = resolve_program(&file, &parsed.module, &mut NoFiles);
    let checked = check(&parsed.module, &mut res);
    let errors: Vec<_> = (parsed.diagnostics.iter())
        .chain(&res.diagnostics)
        .chain(&checked.diagnostics)
        .collect();
    assert!(errors.is_empty(), "{errors:?}");
    lower_release_for(&file, &parsed.module, &res, &checked, width).expect("lowers")
}

fn browser(text: &str) -> Program {
    program(text, Target::browser().width())
}

/// Runs `command` and gives its status and what it wrote.
fn run(command: &mut Command) -> Result<(Option<i32>, String, String), String> {
    let output = (command.output()).map_err(|e| format!("cannot run {command:?}: {e}"))?;
    let text = |bytes| String::from_utf8_lossy(bytes).into_owned();
    Ok((
        output.status.code(),
        text(&output.stdout),
        text(&output.stderr),
    ))
}

/// What a program is linked with and run by.
struct Tools {
    linker: PathBuf,
    runtime: PathBuf,
}

fn tools() -> Option<&'static Tools> {
    static TOOLS: OnceLock<Result<Tools, String>> = OnceLock::new();
    match TOOLS.get_or_init(find_tools) {
        Ok(tools) => Some(tools),
        Err(why) if std::env::var_os("HEX_REQUIRE_WASM").is_some() => {
            panic!("programs for the browser cannot run: {why}")
        }
        Err(why) => {
            eprintln!("wasm: skipped, {why} (set HEX_REQUIRE_WASM=1 to make this an error)");
            None
        }
    }
}

fn find_tools() -> Result<Tools, String> {
    let (_, version, _) = run(Command::new("node").arg("--version"))?;
    let major = (version.trim().strip_prefix('v'))
        .and_then(|v| v.split('.').next()?.parse::<u32>().ok())
        .ok_or("`node --version` gives no version")?;
    if major < 22 {
        return Err(format!("Node {} is older than 22", version.trim()));
    }
    let (_, sysroot, _) = run(Command::new("rustc").args(["--print", "sysroot"]))?;
    let rustlib = Path::new(sysroot.trim()).join("lib/rustlib");
    if !rustlib.join("wasm32-unknown-unknown").is_dir() {
        return Err("Rust has no target `wasm32-unknown-unknown`".to_string());
    }
    let (_, about, _) = run(Command::new("rustc").arg("-vV"))?;
    let host = (about.lines())
        .find_map(|line| line.strip_prefix("host: "))
        .ok_or("`rustc -vV` names no host")?;
    let linker = rustlib.join(host).join("bin/rust-lld");
    if !linker.is_file() {
        return Err(format!("there is no {}", linker.display()));
    }
    // The runtime as programs get it, in a folder of its own: `cargo test`
    // holds the lock of its own one.
    let target = Path::new(env!("CARGO_TARGET_TMPDIR")).join("wasm-runtime");
    let triple = Target::browser().rust_triple();
    let (status, _, errors) = run(Command::new(env!("CARGO"))
        .args(["rustc", "--release", "-p", "hex-runtime"])
        .args(["--target", triple, "--target-dir"])
        .arg(&target)
        .env("CARGO_PROFILE_RELEASE_OPT_LEVEL", "2")
        .env("CARGO_PROFILE_RELEASE_PANIC", "abort")
        .current_dir(env!("CARGO_MANIFEST_DIR")))?;
    // Not a reason to skip: the runtime must compile.
    assert_eq!(status, Some(0), "the runtime does not compile:\n{errors}");
    Ok(Tools {
        linker,
        runtime: target.join(triple).join("release/libhex_runtime.a"),
    })
}

/// Links `objects` as the program `name` and runs it: its status, what it
/// printed, and what it wrote to stderr. `None` when the tools are missing.
fn execute(name: &str, objects: &[Vec<u8>]) -> Option<(Option<i32>, String, String)> {
    let tools = tools()?;
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("wasm-{name}"));
    std::fs::create_dir_all(&dir).unwrap();
    let mut link = Command::new(&tools.linker);
    link.args(["-flavor", "wasm", "--no-entry", "--fatal-warnings"])
        .args(["--export=hex_start", "--export=hex_finish"])
        .args(["--gc-sections", "--stack-first", "-z", "stack-size=262144"]);
    for (i, object) in objects.iter().enumerate() {
        let path = dir.join(format!("{i}.o"));
        std::fs::write(&path, object).unwrap();
        link.arg(path);
    }
    let output = dir.join("main.wasm");
    link.arg(&tools.runtime).arg("-o").arg(&output);
    let (status, _, errors) = run(&mut link).unwrap();
    assert_eq!(status, Some(0), "{name} does not link:\n{errors}");
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/wasm/run.mjs");
    Some(run(Command::new("node").arg(script).arg(output)).unwrap())
}

/// Checks that the program `text` prints `expected` in Node, with nothing
/// left allocated.
fn prints(name: &str, text: &str, expected: &str) {
    let object = object_for(&browser(text), "main", Target::browser()).expect("compiles");
    if let Some((status, out, errors)) = execute(name, &[object]) {
        assert_eq!(
            (status, out.as_str(), errors.as_str()),
            (Some(0), expected, ""),
            "{name}"
        );
    }
}

const TAILS: &str = include_str!("wasm/tails.hex");
const SHARED: &str = include_str!("wasm/shared.hex");
const VALUES: &str = include_str!("wasm/values.hex");

#[test]
fn the_m1_examples_run() {
    for (name, text, expected) in [
        (
            "hello",
            include_str!("../../../examples/m1/hello.hex"),
            "Hello, Hex!\n",
        ),
        (
            "fib",
            include_str!("../../../examples/m1/fib.hex"),
            "fib(20) = 6765\nfibFast(90) = 2880067194370816120\n",
        ),
        (
            "shapes",
            include_str!("../../../examples/m1/shapes.hex"),
            "total area: 25.141592653589793\n",
        ),
        (
            "mutation",
            include_str!("../../../examples/m1/mutation.hex"),
            "total: 10\n[1, 2, 3] [99, 2, 3]\nhome: 1\nsum: 30\n",
        ),
        (
            "errors",
            include_str!("../../../examples/m1/errors.hex"),
            "age: 42\nerror: BadAge(NotANumber(\"abc\"))\n",
        ),
    ] {
        prints(name, text, expected);
    }
}

#[test]
fn every_kind_of_value_is_as_in_a_native_program() {
    prints("values", VALUES, include_str!("wasm/values.txt"));
}

#[test]
fn a_tail_call_never_grows_the_stack() {
    // 3 million deep, which no stack of a browser holds.
    prints(
        "tails",
        TAILS,
        "steps 3000000\n1000000\n1200001 middle 1.0\n",
    );
    prints(
        "many_parts",
        include_str!("../../hex-cli/tests/many_parts.hex"),
        include_str!("wasm/many_parts.txt"),
    );
}

#[test]
fn a_change_inside_an_element_leaves_the_others() {
    // The hole that the part leaves is as wide as an element, which is 4
    // bytes here: one of 8 wrote over the next element, or past the array.
    prints(
        "inside_elements",
        "type frame = {name: string, mut parts: array<string>}\n\
         let make = (n: int): array<frame> => Array.fromInitializer(n, i => \
         {name: `the frame with number ${i}`, parts: []})\n\
         pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
         let mut kept = []\n  \
         for size in 1 to 5 {\n    \
         let mut frames = make(size)\n    \
         for round in 1 to 9 {\n      \
         for i in 0 to size - 1 {\n        \
         frames[i].parts->Array.push(`part ${round} of ${i}`)\n      }\n    }\n    \
         kept->Array.push(frames)\n  }\n  \
         let good = kept->Array.every(frames => frames->Array.entries->Array.every(((i, f)) => \
         f.name == `the frame with number ${i}` && f.parts->Array.length == 9 && \
         f.parts->Array.at(-1) == Some(`part 9 of ${i}`)))\n  \
         Console.log(`${good}`)\n  Ok()\n}\n",
        "true\n",
    );
}

#[test]
fn a_shared_value_is_a_cell() {
    prints(
        "shared",
        SHARED,
        "7 [1, 2, 3] [1, 2] 2.5 b\n[\"a\", \"b\"]\n0\n",
    );
    let again = "pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
         let s = Shared.make(\"a\")\n  \
         let t = s->Shared.update(x => `${x}${s->Shared.update(y => y)}`)\n  \
         Console.log(t)\n  Ok()\n}\n";
    let object = object_for(&browser(again), "main", Target::browser()).expect("compiles");
    let Some((status, _, stderr)) = execute("shared_again", &[object]) else {
        return;
    };
    assert_ne!(status, Some(0));
    assert!(stderr.contains("already running on this value"), "{stderr}");
}

#[test]
fn a_panic_stops_the_program_with_its_message() {
    let text = "let half = (n: int): int => 100 / n\n\
                pub let main = (args: array<string>): result<unit, Error.t> => {\n  \
                let held = args->Array.map((a) => `${a}!`)\n  \
                Console.log(\"before\")\n  \
                Console.log(`${half(Array.length(args))} ${held}`)\n  Ok()\n}\n";
    let object = object_for(&browser(text), "main", Target::browser()).expect("compiles");
    if let Some((status, out, errors)) = execute("panic", &[object]) {
        assert_eq!((status, out.as_str()), (Some(101), "before\n"));
        assert_eq!(
            errors,
            "panic: division by zero\n  at main.hex:1:33\nstopped: unreachable\n"
        );
    }
}

#[test]
fn a_program_in_several_units_is_one_program() {
    // As `--release` compiles it: each unit a module of its own (D383).
    let program = browser(VALUES);
    let limits = hex_codegen::units::Limits {
        least: 300,
        ..Default::default()
    };
    let mut cache = hex_codegen::cache::Cache::default();
    let objects =
        objects_for(&program, "main", Target::browser(), &mut cache, 2, limits).expect("compiles");
    assert!(objects.len() > 1, "one unit");
    if let Some((status, out, errors)) = execute("units", &objects) {
        assert_eq!((status, errors.as_str()), (Some(0), ""));
        assert_eq!(out, include_str!("wasm/values.txt"));
    }
}

#[test]
fn nothing_asks_the_browser_for_what_it_lacks() {
    for text in [TAILS, VALUES] {
        let ir = ir_for(&browser(text), "main", Target::browser()).expect("compiles");
        assert!(ir.contains("target triple = \"wasm32-unknown-unknown\""));
        assert!(ir.contains("musttail call"));
        for lacking in [
            // Unwinding, and what finds the way through the stack.
            "invoke ",
            "landingpad",
            "uwtable",
            "frame-pointer",
            "llvm.frameaddress",
            "hex_code",
            "@hex_raise",
            // Tasks, their arenas and their stacks.
            "@hex_preempt",
            "@hex_stack_overflow",
            "@hex_alloc_fields",
            "@HEX_STATS_ON",
            // The runtime starts the program.
            "@main(",
        ] {
            assert!(!ir.contains(lacking), "`{lacking}` in:\n{ir}");
        }
    }
}

#[test]
fn a_field_is_read_with_its_place_in_the_load() {
    // `local.get; i32.const 40; i32.add; i32.load 0` otherwise, which LLVM
    // writes when it is not told that the sum stays in the object (D413).
    let ir = ir_for(&browser(VALUES), "main", Target::browser()).expect("compiles");
    let plain = (ir.lines())
        .filter(|line| line.contains("getelementptr i8, ptr"))
        .find(|line| {
            line.trim_end()
                .rsplit(' ')
                .next()
                .is_some_and(|n| n.parse::<u64>().is_ok())
        });
    assert_eq!(plain, None);
    assert!(ir.contains("getelementptr inbounds i8, ptr"));
}

/// Constructors that nothing builds, and those that are built in ways that
/// are easy to miss (D414).
const UNBUILT: &str = r#"
type shape =
  | Dot
  | Circle({radius: int})
  | Square(int)
  | Star(int)

type job = Draw(shape) | Send(string) | Wait

@deriving(Json)
type color = Red | Green | Blue

@deriving(From)
type why = Parsed(Json.decodeError) | Other(string)

let starArea = (n: int): int => n * 97 + 13

let sent = (text: string): int => String.length(text) * 89

// Its own case is all that builds a `Star`, but for `run`.
let rec grown = (s: shape): shape =>
  switch s {
  | Star(n) if n < 9 => grown(Star(n + 1))
  | s => s
  }

let area = (s: shape): int =>
  switch grown(s) {
  | Dot => 0
  | Circle({radius}) => radius * radius * 3
  | Square(side) => side * side
  // Only `run` of a `Send` would build one.
  | Star(n) => starArea(n)
  }

type mark = Mark({size: int, name: string})

// Nothing builds a `Mark`, so neither gets past its first line.
let sizeOf = (m: option<mark>): int => {
  let Some(Mark({size, name})) = m else { return 0 }
  let longer = [size]->Array.map(n => n + String.length(name))
  size + Array.length(longer)
}

let nameOf = (m: mark): string => {
  let Mark({name}) = m
  `${name}!`
}

let run = (j: job): int =>
  switch j {
  | Draw(s) => area(s)
  | Send(text) => sent(text) + area(Star(2))
  | Wait => 1
  }

let isWarm = (c: color): bool =>
  switch c {
  | Red => true
  | Green => false
  | Blue => false
  }

let read = (text: string): result<color, why> => {
  let json = try Json.parse(text)
  json->Json.fromJson->Result.mapError(_ => Other("no colour"))
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let squares = [2, 3]->Array.map(Square)
  let shapes = [Dot, Circle({radius: 2})]->Array.concat(squares)
  Console.log(`${shapes->Array.map(s => run(Draw(s)))} ${run(Wait)}`)
  Console.log(`${shapes} ${shapes == [Dot]} ${shapes->Array.indexOf(Square(3))}`)
  for text in ["\"Red\"", "\"Blue\"", "\"Pink\"", "{"] {
    switch read(text) {
    | Ok(c) => Console.log(`${c} ${isWarm(c)}`)
    | Error(Parsed(_)) => Console.log("no JSON")
    | Error(Other(why)) => Console.log(why)
    }
  }
  let marks: array<mark> = []
  Console.log(`${sizeOf(None)} ${marks->Array.map(nameOf)}`)
  Ok()
}
"#;

#[test]
fn a_case_that_nothing_leads_to_is_left_out() {
    let program = browser(UNBUILT);
    let has = |name: &str| (program.functions.iter()).any(|f| f.name.contains(name));
    assert!(has("area") && !has("starArea") && !has("sent"));
    // On the machine itself every case stays, for a profile and a debugger.
    let native = self::program(UNBUILT, Width::W64);
    assert!(native.functions.iter().any(|f| f.name.contains("starArea")));
    prints(
        "unbuilt",
        UNBUILT,
        "[0, 12, 4, 9] 1\n\
         [Dot, Circle({radius: 2}), Square(2), Square(3)] false Some(3)\n\
         Red true\nBlue false\nno colour\nno JSON\n0 []\n",
    );
}

#[test]
fn a_program_is_compiled_for_the_width_it_was_lowered_for() {
    let hello = include_str!("../../../examples/m1/hello.hex");
    let wide = object_for(&program(hello, Width::W64), "main", Target::browser());
    assert_eq!(
        wide.unwrap_err(),
        "the program is not lowered for the addresses of wasm32-browser"
    );
    let narrow = object_for(&browser(hello), "main", Target::host());
    assert!(narrow.unwrap_err().contains("is not lowered for"));
}
