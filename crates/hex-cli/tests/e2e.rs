//! End-to-end tests: `hex build` a program, run it, and compare its output
//! and exit status (T37). Every program runs with `HEX_LEAK_CHECK=1`, so a
//! missing release fails the test.
//!
//! The suite runs twice (T94): as is, with Cranelift, and again with
//! `HEX_E2E_RELEASE=1`, where every program is built with `--release`, with
//! LLVM. [`every_test_passes_with_release_builds`] starts that second run.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::Once;
use std::time::{Duration, Instant};

/// Builds `libhex_runtime.a` next to the `hex` binary, where `hex build`
/// looks for it, once for all tests.
fn runtime() {
    static BUILD: Once = Once::new();
    BUILD.call_once(|| {
        let status = Command::new(env!("CARGO"))
            .args(["build", "--quiet", "-p", "hex-runtime"])
            .status()
            .expect("cargo runs");
        assert!(status.success(), "building the runtime failed");
    });
}

/// A fresh directory for one test.
fn workdir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("hex-e2e-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// What happened to a program.
struct Run {
    status: i32,
    stdout: String,
    stderr: String,
}

fn text(output: &Output) -> (String, String) {
    (
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

fn hex_build(dir: &Path, file: &Path) -> Output {
    hex_build_with(dir, file, &[])
}

fn hex_build_with(dir: &Path, file: &Path, flags: &[&str]) -> Output {
    build_command()
        .args(flags)
        .arg(file)
        .current_dir(dir)
        .output()
        .expect("hex runs")
}

/// Whether this run of the suite builds with `--release` (T94).
fn release() -> bool {
    std::env::var_os("HEX_E2E_RELEASE").is_some()
}

/// `hex build`, with `--release` in the suite's release run.
fn build_command() -> Command {
    runtime();
    let mut command = Command::new(env!("CARGO_BIN_EXE_hex"));
    command.arg("build");
    if release() {
        command.arg("--release");
    }
    command
}

/// The name of this run's build, for messages.
fn build_name() -> &'static str {
    if release() {
        "release"
    } else {
        "debug"
    }
}

#[test]
#[cfg(feature = "llvm")]
fn every_test_passes_with_release_builds() {
    // T94: the suite again, in a second run of this test binary, with every
    // program built with `--release` (LLVM, D60).
    if release() {
        return;
    }
    let output = Command::new(std::env::current_exe().unwrap())
        .env("HEX_E2E_RELEASE", "1")
        .args(["--skip", "every_test_passes_with_release_builds"])
        .output()
        .unwrap();
    let (stdout, stderr) = text(&output);
    assert!(output.status.success(), "{stdout}{stderr}");
}

/// Builds the program `source` and runs it with `args`, labelled with the
/// build (T93).
fn runs(name: &str, source: &str, args: &[&str]) -> Vec<(&'static str, Run)> {
    let dir = workdir(name);
    let file = dir.join(format!("{name}.hex"));
    std::fs::write(&file, source).unwrap();
    vec![(build_name(), run_built(&dir, &file, args, &[]))]
}

/// Builds the program `source` and runs it with `args`.
fn run(name: &str, source: &str, args: &[&str]) -> Run {
    let dir = workdir(name);
    let file = dir.join(format!("{name}.hex"));
    std::fs::write(&file, source).unwrap();
    run_file(&dir, &file, args)
}

fn run_file(dir: &Path, file: &Path, args: &[&str]) -> Run {
    run_built(dir, file, args, &[])
}

/// [`run`], with more environment variables.
fn run_with_env(name: &str, source: &str, args: &[&str], env: &[(&str, &str)]) -> Run {
    let dir = workdir(name);
    let file = dir.join(format!("{name}.hex"));
    std::fs::write(&file, source).unwrap();
    run_built_env(&dir, &file, args, &[], env)
}

fn run_built(dir: &Path, file: &Path, args: &[&str], flags: &[&str]) -> Run {
    run_built_env(dir, file, args, flags, &[])
}

fn run_built_env(
    dir: &Path,
    file: &Path,
    args: &[&str],
    flags: &[&str],
    env: &[(&str, &str)],
) -> Run {
    let built = hex_build_with(dir, file, flags);
    let (_, stderr) = text(&built);
    assert!(built.status.success(), "hex build failed:\n{stderr}");
    let stem = file.file_stem().unwrap();
    let output = Command::new(dir.join(stem))
        .args(args)
        .env("HEX_LEAK_CHECK", "1")
        .envs(env.iter().copied())
        .output()
        .expect("the program runs");
    let (stdout, stderr) = text(&output);
    let _ = std::fs::remove_dir_all(dir);
    Run {
        status: output.status.code().unwrap_or(-1),
        stdout,
        stderr,
    }
}

#[test]
fn hello_runs() {
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/m1");
    let dir = workdir("hello");
    let run = run_file(&dir, &examples.join("hello.hex"), &[]);
    assert_eq!(run.stdout, "Hello, Hex!\n");
    assert_eq!(run.stderr, "");
    assert_eq!(run.status, 0);
}

#[test]
fn functions_strings_and_references() {
    let run = run(
        "refs",
        "let id = x => x\n\
         let twice = (s: string) => {\n  Console.log(s)\n  Console.error(s)\n}\n\
         let pick = (a: string, b: string) => a\n\
         pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
         twice(id(\"one\"))\n  let n = id(42i128)\n  let kept = Some(pick(\"x\", \"y\"))\n  \
         let wide = Some(n)\n  Console.log(\"two\")\n  Ok()\n}\n",
        &["ignored", "args"],
    );
    assert_eq!(run.stdout, "one\ntwo\n");
    assert_eq!(run.stderr, "one\n");
    assert_eq!(run.status, 0);
}

#[test]
fn main_returning_an_error_exits_with_1() {
    let run = run(
        "fails",
        "type problem = Bad\n\
         pub let main = (_args: array<string>): result<unit, problem> => {\n  \
         Console.log(\"before\")\n  Error(Bad)\n}\n",
        &[],
    );
    assert_eq!(run.stdout, "before\n");
    assert_eq!(run.status, 1);
}

#[test]
fn errors_stop_the_build() {
    let dir = workdir("broken");
    let file = dir.join("broken.hex");
    std::fs::write(
        &file,
        "pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
         Console.log(1 + \"a\")\n  Ok()\n}\n",
    )
    .unwrap();
    let output = hex_build(&dir, &file);
    let (_, stderr) = text(&output);
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr.contains("error"), "{stderr}");
    assert!(stderr.contains("hex: could not build"), "{stderr}");
    assert!(!dir.join("broken").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn programs_need_main() {
    let dir = workdir("nomain");
    let file = dir.join("nomain.hex");
    std::fs::write(&file, "let x = 1\n").unwrap();
    let output = hex_build(&dir, &file);
    let (_, stderr) = text(&output);
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr.contains("this program has no `main`"), "{stderr}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn modules_from_other_files() {
    let dir = workdir("modules");
    std::fs::write(
        dir.join("greeting.hex"),
        "pub let say = (s: string) => Console.log(s)\n",
    )
    .unwrap();
    let file = dir.join("app.hex");
    std::fs::write(
        &file,
        "pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
         Greeting.say(\"from a module\")\n  Ok()\n}\n",
    )
    .unwrap();
    let run = run_file(&dir, &file, &[]);
    assert_eq!(run.stdout, "from a module\n");
    assert_eq!(run.status, 0);
}

/// Builds `file` in `dir` and runs it; the directory is kept.
fn build_and_run(dir: &Path, file: &str) -> String {
    let built = hex_build_with(dir, Path::new(file), &[]);
    let (_, stderr) = text(&built);
    assert!(built.status.success(), "hex build failed:\n{stderr}");
    assert_eq!(stderr, "", "a build says nothing");
    let stem = Path::new(file).file_stem().unwrap();
    let output = Command::new(dir.join(stem))
        .output()
        .expect("the program runs");
    assert!(output.status.success());
    text(&output).0
}

#[test]
fn rebuilds_use_the_build_cache() {
    // T95, D69: `target/cache/<binary>` at the program's root, for
    // Cranelift builds only.
    let dir = workdir("cache");
    let greeting =
        |word: &str| format!("pub let say = (s: string) => Console.log(`{word} ${{s}}`)\n");
    std::fs::write(dir.join("greeting.hex"), greeting("hello")).unwrap();
    std::fs::write(
        dir.join("app.hex"),
        "pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
         Greeting.say(\"cache\")\n  Ok()\n}\n",
    )
    .unwrap();
    let cache = dir.join("target/cache/app");
    assert_eq!(build_and_run(&dir, "app.hex"), "hello cache\n");
    if release() {
        assert!(!dir.join("target").exists(), "`--release` keeps no cache");
        let _ = std::fs::remove_dir_all(&dir);
        return;
    }
    assert!(cache.is_file(), "the first build writes the cache");
    let first = std::fs::read(dir.join("app")).unwrap();

    // From the cache, the same binary.
    assert_eq!(build_and_run(&dir, "app.hex"), "hello cache\n");
    assert_eq!(std::fs::read(dir.join("app")).unwrap(), first);

    // A changed module is compiled again.
    std::fs::write(dir.join("greeting.hex"), greeting("goodbye")).unwrap();
    assert_eq!(build_and_run(&dir, "app.hex"), "goodbye cache\n");

    // A damaged cache is ignored, then written again.
    std::fs::write(&cache, b"HEXCACH1 not really").unwrap();
    assert_eq!(build_and_run(&dir, "app.hex"), "goodbye cache\n");
    assert!(std::fs::read(&cache).unwrap().len() > 100);
    let _ = std::fs::remove_dir_all(&dir);

    // A package keeps it in its own directory, not in `src/`.
    let dir = workdir("cache-package");
    std::fs::write(
        dir.join("hex.toml"),
        "[package]\nname = \"cached\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n",
    )
    .unwrap();
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(
        dir.join("src/main.hex"),
        "pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
         Console.log(\"package\")\n  Ok()\n}\n",
    )
    .unwrap();
    let built = build_command().current_dir(&dir).output().unwrap();
    assert!(built.status.success(), "{}", text(&built).1);
    assert!(dir.join("target/cache/cached").is_file());
    assert!(!dir.join("src/target").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn declared_traits_build() {
    // T98: a program may declare traits; until `impl` (T99) nothing calls
    // their operations, and they add no code.
    let run = run(
        "traits",
        "pub trait Describe = {\n  let describe: self => string\n}\n\
         trait Container<'a> = {\n  let first: self => option<'a>\n  let size: self => int\n}\n\
         pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
         Console.log(\"traits declared\")\n  Ok()\n}\n",
        &[],
    );
    assert_eq!(run.stderr, "");
    assert_eq!(run.stdout, "traits declared\n");
    assert_eq!(run.status, 0);
}

#[test]
fn impls_build() {
    // T99: `impl`s are checked; nothing calls their operations yet (T100),
    // so they add no code.
    let run = run(
        "impls",
        "trait Describe = {\n  let describe: self => string\n}\n\
         type point = {x: int}\n\
         impl Describe for point = {\n  let describe = p => `point ${p.x}`\n}\n\
         type box<'a> = {value: 'a}\n\
         impl Describe for box<'a> where 'a: Show = {\n  let describe = b => `box ${b.value}`\n}\n\
         pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
         Console.log(\"impls checked\")\n  Ok()\n}\n",
        &[],
    );
    assert_eq!(run.stderr, "");
    assert_eq!(run.stdout, "impls checked\n");
    assert_eq!(run.status, 0);
}

#[test]
fn calls_through_traits_run() {
    // T100, D70: calls through a trait, with `where`, inferred bounds, an
    // `impl` of a generic type whose bound passes on, trait arguments, and
    // an operation as a function value.
    let run = run("traitcalls", "trait Describe = {\n  let describe: self => string\n  let named: (self, string) => self\n}\n\ntype point = {x: int, y: int, label: string}\n\nimpl Describe for point = {\n  let describe = p => `${p.label}(${p.x}, ${p.y})`\n  let named = (p, label) => {...p, label}\n}\n\nimpl Describe for int = {\n  let describe = n => `int ${n}`\n  let named = (n, _) => n\n}\n\ntype box<'a> = {value: 'a}\n\nimpl Describe for box<'a> where 'a: Describe = {\n  let describe = b => `box of ${b.value->Describe.describe}`\n  let named = (b, label) => {value: b.value->Describe.named(label)}\n}\n\nlet twice = (x: 'a): string where 'a: Describe => `${Describe.describe(x)} ${x->Describe.describe}`\n\nlet inferred = x => Describe.describe(Describe.named(x, \"renamed\"))\n\ntrait Container<'a> = {\n  let first: self => option<'a>\n}\n\nimpl Container<int> for array<int> = {\n  let first = xs => xs->Array.get(0)\n}\n\npub let main = (_args: array<string>): result<unit, Error.t> => {\n  let p = {x: 1, y: 2, label: \"p\"}\n  Console.log(p->Describe.describe)\n  Console.log(twice(7))\n  Console.log(inferred(p))\n  Console.log({value: {value: 3}}->Describe.describe)\n  Console.log([p, {...p, x: 5}]->Array.map(Describe.describe))\n  Console.log([4, 5]->Container.first)\n  Ok()\n}\n", &[]);
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "p(1, 2)\nint 7 int 7\nrenamed(1, 2)\nbox of box of int 3\n\
         [\"p(1, 2)\", \"p(5, 2)\"]\nSome(4)\n"
    );
    assert_eq!(run.status, 0);
}

#[test]
fn trait_parameters_an_impl_decides_run() {
    // B7: operations that leave out a parameter of their trait (`size` of
    // `Sized<'a>`, `count` of `Pair<'k, 'v>`) run with the `impl` of the
    // value's type: called directly, through `where`, an inferred bound and
    // a function value, for a generic `impl` too.
    let run = run(
        "traitparams",
        r#"trait Sized<'a> = {
  let size: self => int
  let first: self => option<'a>
}

trait Pair<'k, 'v> = {
  let count: self => int
  let key: self => 'k
}

type bag = {items: array<string>}
type box<'t> = {value: 't}

impl Sized<string> for bag = {
  let size = b => b.items->Array.length
  let first = b => b.items->Array.at(0)
}

impl Sized<'t> for box<'t> = {
  let size = _ => 1
  let first = b => Some(b.value)
}

impl Sized<int> for array<int> = {
  let size = xs => xs->Array.length * 10
  let first = xs => xs->Array.at(0)
}

impl Pair<string, float> for bag = {
  let count = b => b.items->Array.length + 100
  let key = b => b.items->Array.join("+")
}

let total = (x: 'a): int where 'a: Sized => x->Sized.size + x->Sized.size
let inferred = x => Sized.size(x) * 3
let sizes = (xs: array<'a>): array<int> where 'a: Sized => xs->Array.map(Sized.size)

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let b = {items: ["x", "y"]}
  Console.log((b->Sized.size, [1, 2, 3]->Sized.size, b->Sized.first))
  Console.log((total(b), inferred(b), total({value: 3.5}), inferred({value: "s"})))
  Console.log((sizes([b, b]), [{value: 1}, {value: 2}]->Array.map(Sized.size)))
  Console.log((b->Pair.count, b->Pair.key, {value: [1]}->Sized.first))
  Ok()
}
"#,
        &[],
    );
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "(2, 30, Some(\"x\"))\n(4, 6, 2, 3)\n([2, 2], [1, 1])\n(102, \"x+y\", Some([1]))\n"
    );
    assert_eq!(run.status, 0);
}

#[test]
fn annotated_local_functions_are_generic() {
    // B11, D220: a local function with its own type variables runs for
    // every type it is given: with `where`, `let rec`, an enclosing
    // function's variable beside its own, and as a function value.
    let run = run(
        "localgeneric",
        r#"let outer = (x: 'a): ('a, string) => {
  let pair = (y: 'b): ('a, 'b) => (x, y)
  let twice = (v: 'b): string where 'b: Show => `${v}${v}`
  let rec count = (xs: array<'c>, n: int): int =>
    if n >= xs->Array.length { n } else { count(xs, n + 1) }
  let wrap = (v: 'b): option<'b> => Some(v)
  let (a, _) = pair(1)
  let (_, s) = pair("s")
  let text = `${twice(1)} ${twice("ab")} ${count([1, 2], 0)} ${count(["a"], 0)} ${s}`
  (a, `${text} ${[1, 2]->Array.map(wrap)} ${wrap(2.5)}`)
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(outer(true))
  let id = (x: 'z): 'z => x
  Console.log(([id(1), id(2)]->Array.map(id), id("s"), id([1.5])))
  Ok()
}
"#,
        &[],
    );
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "(true, \"11 abab 2 1 s [Some(1), Some(2)] Some(2.5)\")\n([1, 2], \"s\", [1.5])\n"
    );
    assert_eq!(run.status, 0);
}

#[test]
fn a_changed_impl_is_built_again() {
    // T100 with the cache of T95: a rebuild after an `impl` changed runs
    // the new code.
    if release() {
        return;
    }
    let dir = workdir("implcache");
    let source = |word: &str| {
        format!(
            "trait Describe = {{\n  let describe: self => string\n}}\n\
             type point = {{x: int}}\n\
             impl Describe for point = {{\n  let describe = p => `{word} ${{p.x}}`\n}}\n\
             pub let main = (_args: array<string>): result<unit, Error.t> => {{\n  \
             Console.log({{x: 1}}->Describe.describe)\n  Ok()\n}}\n"
        )
    };
    std::fs::write(dir.join("app.hex"), source("first")).unwrap();
    assert_eq!(build_and_run(&dir, "app.hex"), "first 1\n");
    std::fs::write(dir.join("app.hex"), source("second")).unwrap();
    assert_eq!(build_and_run(&dir, "app.hex"), "second 1\n");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn integer_modules_for_every_width() {
    // T149 (D92): `Int` and `I8` to `U128` from one template: ranges, parse
    // and toString in a radix, abs, pow, sum, checked arithmetic, bits,
    // shifts and conversions to and from `int`, on both backends.
    let run = run(
        "integers",
        r#"pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log([Int.minValue, Int.maxValue])
  Console.log((I8.minValue, I8.maxValue, U8.maxValue, U16.maxValue))
  Console.log((I128.minValue, U128.maxValue))
  Console.log((Int.parse("ff", ~radix=16), U8.parse("256"), I8.parse("-128"), U64.parse("18446744073709551615")))
  Console.log((Int.toString(255, ~radix=16), I8.toString(-128i8, ~radix=2), U128.toString(U128.maxValue, ~radix=36)))
  Console.log((Int.abs(-5), Int.pow(2, 10), I8.pow(2i8, 6), Int.sum([1, 2, 3])))
  Console.log((I8.checkedAdd(100i8, 27i8), I8.checkedAdd(100i8, 28i8), U8.checkedSub(1u8, 2u8), I32.checkedMul(65536i32, 32768i32), I8.checkedDiv(-128i8, -1i8), Int.checkedDiv(7, 0), Int.checkedDiv(7, 2)))
  Console.log((Int.bitAnd(12, 10), Int.bitOr(12, 10), Int.bitXor(12, 10), Int.bitNot(0), U8.bitNot(0u8)))
  Console.log((Int.shiftLeft(1, 62), I8.shiftRight(-128i8, 7), U8.shiftRight(128u8, 7), U128.shiftLeft(1u128, 127)))
  Console.log((I32.fromInt(300), I32.fromInt(5000000000), U8.fromInt(-1), I64.fromInt(-7), U64.toInt(18446744073709551615u64), I8.toInt(-3i8), U128.toInt(5u128)))
  Console.log(["12", "x", "7"]->Array.map(Int.parse(_)))
  Ok()
}
"#,
        &[],
    );
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        r#"[-9223372036854775808, 9223372036854775807]
(-128, 127, 255, 65535)
(-170141183460469231731687303715884105728, 340282366920938463463374607431768211455)
(Some(255), None, Some(-128), Some(18446744073709551615))
("ff", "-10000000", "f5lxx1zz5pnorynqglhzmsp33")
(5, 1024, 64, 6)
(Some(127), None, None, None, None, None, Some(3))
(8, 14, 6, -1, 255)
(4611686018427387904, -1, 1, 170141183460469231731687303715884105728)
(Some(300), None, None, -7, None, -3, Some(5))
[Some(12), None, Some(7)]
"#
    );
    assert_eq!(run.status, 0);

    // A broken contract panics, as JS throws a RangeError.
    let source = r#"pub let main = (args: array<string>): result<unit, Error.t> => {
  switch args->Array.get(0) {
  | Some("shift") => Console.log(Int.shiftLeft(1, 64))
  | Some("shiftI8") => Console.log(I8.shiftRight(1i8, -1))
  | Some("shiftU8") => Console.log(U8.shiftLeft(1u8, 8))
  | Some("shiftU128") => Console.log(U128.shiftRight(1u128, 200))
  | Some("radix") => Console.log(Int.toString(5, ~radix=37))
  | Some("pow") => Console.log(Int.pow(2, -1))
  | Some("abs") => Console.log(I8.abs(I8.minValue))
  | Some("overflow") => Console.log(I8.pow(2i8, 7))
  | _ => ()
  }
  Ok()
}
"#;
    let mut shifts = String::new();
    for (arg, message) in [
        // "an int", and the last place counted (B11).
        ("shift", "cannot shift an int by 64 places; use 0 to 63"),
        ("shiftI8", "cannot shift an i8 by -1 places; use 0 to 7"),
        ("shiftU8", "cannot shift a u8 by 8 places; use 0 to 7"),
        (
            "shiftU128",
            "cannot shift a u128 by 200 places; use 0 to 127",
        ),
        ("radix", "radix 37 is outside 2..36"),
        ("pow", "negative exponent -1"),
        ("abs", "integer overflow"),
        ("overflow", "integer overflow"),
    ] {
        let failed = self::run("integerpanics", source, &[arg]);
        assert_eq!(failed.status, 101, "{arg}: {}", failed.stderr);
        assert!(failed.stderr.contains(message), "{arg}: {}", failed.stderr);
        if arg.starts_with("shift") {
            shifts.push_str(&failed.stderr);
        }
    }
    insta::assert_snapshot!(shifts);
}

#[test]
fn math_float_and_char_like_javascript() {
    // T150 (D92): `Math`, the texts of `Float` as JS writes them, `F32`
    // through `Float`, and `Char` from Unicode.
    let run = run(
        "mathfloat",
        r#"pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log([Math.round(2.5), Math.round(-2.5), Math.round(-0.4), Math.floor(-1.5), Math.ceil(1.2), Math.trunc(-1.7)])
  Console.log([Math.abs(-3.0), Math.sign(-2.0), Math.sqrt(16.0), Math.cbrt(27.0), Math.pow(2.0, 10.0), Math.hypot(3.0, 4.0)])
  Console.log([Math.exp(0.0), Math.log(Math.e), Math.log2(8.0), Math.log10(1000.0), Math.atan2(1.0, 1.0) * 4.0, Math.cos(Math.pi)])
  Console.log((Math.min(3, 7), Math.max(3, 7), Math.clamp(12, 0, 10), Math.min("b", "a"), Math.max(Float.nan, 1.0)))
  Console.log((Float.toFixed(1.005, 2), Float.toFixed(-0.4, 0), Float.toFixed(1e21, 2), Float.toFixed(123.456, 1)))
  Console.log((Float.toPrecision(123456.0, 2), Float.toPrecision(0.000001234, 2), Float.toPrecision(1.5, 4)))
  Console.log((Float.toExponential(1500.0), Float.toExponential(1500.0, ~digits=2), Float.toExponential(-0.00015, ~digits=0)))
  Console.log((Float.toString(1.0), Float.toString(0.1), Float.toString(Float.infinity), Float.toString(-Float.infinity)))
  Console.log((Float.isFinite(1.0), Float.isFinite(Float.nan), Float.isFinite(-Float.infinity), Float.isInteger(3.0), Float.isInteger(3.5), Float.isInteger(Float.infinity)))
  Console.log((Float.toInt(-3.9), Float.toInt(1e19), Float.toInt(Float.nan), Float.toInt(-9223372036854775808.0)))
  Console.log((Float.sum([0.1, 0.2, 0.3]), [0.1, 0.2, 0.3]->Array.reduce(0.0, (a, b) => a + b), Float.sum([]), Float.epsilon))
  Console.log((F32.toFloat(0.5f32), F32.fromFloat(0.1), F32.parse("1.5"), F32.isNaN(F32.nan), F32.toFixed(0.1f32, 10), F32.sum([0.5f32, 0.25f32]), F32.toInt(-2.5f32)))
  Console.log((Char.codePoint('A'), Char.fromCodePoint(233), Char.fromCodePoint(0xD800), Char.fromCodePoint(0x110000), Char.toUpperCase('é'), Char.toUpperCase('ß'), Char.toLowerCase('Σ')))
  Console.log(['a', 'Z', '7', '٣', ' ', '\n', 'é']->Array.map(c => (Char.isLetter(c), Char.isDigit(c), Char.isNumeric(c), Char.isWhitespace(c), Char.isUpperCase(c), Char.isControl(c), Char.isAscii(c))))
  Ok()
}
"#,
        &[],
    );
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        r#"[3.0, -2.0, -0.0, -2.0, 2.0, -1.0]
[3.0, -1.0, 4.0, 3.0, 1024.0, 5.0]
[1.0, 1.0, 3.0, 3.0, 3.141592653589793, -1.0]
(3, 7, 10, "a", NaN)
("1.00", "-0", "1e+21", "123.5")
("1.2e+5", "0.0000012", "1.500")
("1.5e+3", "1.50e+3", "-1e-4")
("1.0", "0.1", "Infinity", "-Infinity")
(true, false, false, true, false, false)
(Some(-3), None, None, Some(-9223372036854775808))
(0.6, 0.6000000000000001, 0.0, 2.220446049250313e-16)
(0.5, 0.1, Some(1.5), true, "0.1000000015", 0.75, Some(-2))
(65, Some('é'), None, None, 'É', 'ß', 'σ')
[(true, false, false, false, false, false, true), (true, false, false, false, true, false, true), (false, true, true, false, false, false, true), (false, false, true, false, false, false, false), (false, false, false, true, false, false, true), (false, false, false, true, false, true, true), (true, false, false, false, false, false, false)]
"#
    );
    assert_eq!(run.status, 0);

    // A broken contract panics, as JS throws a RangeError.
    let source = r#"pub let main = (args: array<string>): result<unit, Error.t> => {
  switch args->Array.get(0) {
  | Some("fixed") => Console.log(Float.toFixed(1.0, 101))
  | Some("precision") => Console.log(Float.toPrecision(1.0, 0))
  | Some("exponential") => Console.log(Float.toExponential(1.0, ~digits=-1))
  | Some("clamp") => Console.log(Math.clamp(5, 10, 0))
  | _ => ()
  }
  Ok()
}
"#;
    for (arg, message) in [
        ("fixed", "toFixed takes 0 to 100 digits, not 101"),
        ("precision", "toPrecision takes 1 to 100 digits, not 0"),
        ("exponential", "toExponential takes 0 to 100 digits, not -1"),
        ("clamp", "Math.clamp: the low bound is above the high one"),
    ] {
        let failed = self::run("floatpanics", source, &[arg]);
        assert_eq!(failed.status, 101, "{arg}: {}", failed.stderr);
        assert!(failed.stderr.contains(message), "{arg}: {}", failed.stderr);
    }
}

#[test]
fn patterns_take_apart_loop_items_and_parameters() {
    // T148 (reference §5, §6, D92): a tuple or record pattern in `for`
    // and in a lambda's parameter, as JavaScript destructures:
    // `for (k, v) in m->Map.entries` and `((k, v)) => ...`, also nested.
    let run = run(
        "destructure",
        r#"type point = {x: int, y: int}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let mut m = Map.make()
  m->Map.set("a", 1)
  m->Map.set("b", 2)
  for (k, v) in m->Map.entries {
    Console.log(`${k}=${v}`)
  }
  let pairs = [(1, "one"), (2, "two")]
  Console.log(pairs->Array.map(((n, s)) => `${s}:${n}`))
  Console.log([{x: 1, y: 2}]->Array.map(({x, y}) => x + y))
  for {x, y} in [{x: 3, y: 4}] {
    Console.log(x * y)
  }
  for ((a, b), {x}) in [((1, 2), {x: 5, y: 0})] {
    Console.log(a + b + x)
  }
  Ok()
}
"#,
        &[],
    );
    assert_eq!(run.stderr, "");
    assert_eq!(run.stdout, "a=1\nb=2\n[\"one:1\", \"two:2\"]\n[3]\n12\n8\n");
    assert_eq!(run.status, 0);
}

#[test]
fn builtin_impls_replace_the_structural_ones() {
    // T101 (§8, D77, D78): `impl`s of Eq, Ord, Hash and Show replace the
    // structural traits everywhere: `==`, `compare` and sorting, keys of
    // `Map` and `HashMap`, interpolation and `Console.log`, and inside
    // tuples, arrays, records and variants that hold the type. A generic
    // `impl` passes its bound on, and the built-in traits can be called
    // by name for any type.
    let run = run(
        "builtinimpls",
        r#"type user = {id: int, name: string}

impl Eq for user = {
  let equal = (a, b) => a.id == b.id
}

impl Hash for user = {
  let hash = u => hash(u.id)
}

impl Ord for user = {
  let compare = (a, b) => b.id - a.id
}

type point = {x: int, y: int}

impl Show for point = {
  let show = p => `<${p.x}|${p.y}>`
}

type box<'a> = {value: 'a, tag: string}

impl Show for box<'a> where 'a: Show = {
  let show = b => `[${b.tag}: ${b.value}]`
}

type shape = Dot(point) | Line(point, point)
type team = {lead: user, size: int}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let a = {id: 1, name: "a"}
  let b = {id: 1, name: "b"}
  let c = {id: 7, name: "c"}
  Console.log(a == b)
  Console.log(a != c)
  Console.log((a, 1) == (b, 1))
  Console.log([a] == [b])
  Console.log({lead: a, size: 2} == {lead: b, size: 2})
  Console.log(Some(a) == Some(c))
  Console.log(compare(a, c))
  Console.log(a < c)
  Console.log([a, c, b]->Array.toSorted(compare)->Array.map(u => u.name))
  Console.log(hash(a) == hash(b))
  let mut byUser = Map.make()
  byUser->Map.set(a, "first")
  byUser->Map.set(b, "second")
  Console.log(byUser->Map.get({id: 1, name: "z"}))
  Console.log(byUser->Map.size)
  let mut byKey = Map.make()
  byKey->Map.set(c, 3)
  byKey->Map.set(a, 1)
  byKey->Map.set(b, 2)
  Console.log(byKey->Map.keys->Array.map(u => u.name))
  let p = {x: 1, y: 2}
  Console.log(p)
  Console.log(`p is ${p}`)
  Console.log(Line(p, {x: 3, y: 4}))
  Console.log({value: p, tag: "t"})
  Console.log({value: {value: 5, tag: "inner"}, tag: "outer"})
  Console.log([Some(p)])
  Console.log((p, "and", Dot(p)))
  Console.log(Show.show(p))
  Console.log(Show.show(3))
  Console.log([p]->Array.map(Show.show))
  Console.log(Eq.equal(a, b))
  Console.log(Ord.compare(1, 2))
  Console.log(Hash.hash(a) == hash(b))
  Console.log(Ord.compare(a, c))
  Ok()
}
"#,
        &[],
    );
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "true\ntrue\ntrue\ntrue\ntrue\nfalse\n1\nfalse\n[\"c\", \"a\", \"b\"]\ntrue\n\
         Some(\"second\")\n1\n[\"c\", \"b\"]\n<1|2>\np is <1|2>\nLine(<1|2>, <3|4>)\n\
         [t: <1|2>]\n[outer: [inner: 5]]\n[Some(<1|2>)]\n(<1|2>, \"and\", Dot(<1|2>))\n\
         <1|2>\n3\n[\"<1|2>\"]\ntrue\n-1\ntrue\n1\n"
    );
    assert_eq!(run.status, 0);
}

#[test]
fn impls_compare_the_types_that_hold_them() {
    // T101, T102: a record that holds a `@noEq` type, or one that holds a
    // function, compares through the held type's `impl Eq`.
    let run = run(
        "heldimpls",
        r#"@noEq
type money = {cents: int}

impl Eq for money = {
  let equal = (a, b) => a.cents == b.cents
}

type wallet = {m: money, owner: string}

type handler = {name: string, run: int => int}

impl Eq for handler = {
  let equal = (a, b) => a.name == b.name
}

type routes = {main: handler, extra: array<handler>}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let w = {m: {cents: 5}, owner: "a"}
  Console.log(w == {m: {cents: 5}, owner: "a"})
  Console.log(w == {m: {cents: 6}, owner: "a"})
  let h = {name: "home", run: n => n}
  let r = {main: h, extra: [h]}
  Console.log(r == {main: {name: "home", run: n => n + 1}, extra: [h]})
  Console.log(r == {main: h, extra: []})
  Ok()
}
"#,
        &[],
    );
    assert_eq!(run.stderr, "");
    assert_eq!(run.stdout, "true\nfalse\ntrue\nfalse\n");
    assert_eq!(run.status, 0);
}

#[test]
fn num_iterable_and_from_impls_run() {
    // T101 (§3, §6, §11, D77): `impl Num` gives the operators to a type,
    // also in generic code; `impl Iterable` gives `for`, with `continue`
    // and `return`, also when the operation is another function; `impl
    // From` converts errors with `?`, one `impl` for each error type.
    let run = run(
        "numiterfrom",
        r#"type money = {cents: int}

impl Num for money = {
  let add = (a, b) => {cents: a.cents + b.cents}
  let subtract = (a, b) => {cents: a.cents - b.cents}
  let multiply = (a, b) => {cents: a.cents * b.cents / 100}
  let divide = (a, b) => {cents: a.cents * 100 / b.cents}
  let remainder = (a, b) => {cents: a.cents % b.cents}
  let negate = m => {cents: -m.cents}
}

let sum = (xs: array<'a>, zero: 'a): 'a where 'a: Num =>
  xs->Array.reduce(zero, (acc, x) => acc + x)

type stack<'a> = {items: array<'a>}

impl Iterable<'a> for stack<'a> = {
  let toArray = s => s.items
}

type rec tree = Leaf | Node(tree, int, tree)

let rec walk = (t: tree): array<int> =>
  switch t {
  | Leaf => []
  | Node(l, v, r) => walk(l)->Array.concat([v])->Array.concat(walk(r))
  }

impl Iterable<int> for tree = {
  let toArray = walk
}

let firstLong = (s: stack<string>): option<string> => {
  for word in s {
    if String.length(word) > 3 {
      return Some(word)
    }
  }
  None
}

type dbError = NotFound(int) | Timeout
type httpProblem = {status: int}
type appError = Database(string) | Http(int)

impl From<dbError> for appError = {
  let from = e =>
    switch e {
    | NotFound(id) => Database(`missing ${id}`)
    | Timeout => Database("timeout")
    }
}

impl From<httpProblem> for appError = {
  let from = p => Http(p.status)
}

let load = (id: int): result<int, dbError> => if id > 0 { Ok(id) } else { Error(NotFound(id)) }
let fetch = (ok: bool): result<string, httpProblem> => if ok { Ok("body") } else { Error({status: 503}) }

let both = (id: int, ok: bool): result<string, appError> => {
  let n = load(id)?
  let body = fetch(ok)?
  Ok(`${body} ${n}`)
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let a = {cents: 150}
  let b = {cents: 275}
  Console.log([a + b, b - a, -a, a * {cents: 200}, b / {cents: 50}, b % a])
  Console.log(sum([a, b, a], {cents: 0}))
  Console.log(sum([1, 2, 3], 0))
  Console.log([Num.add(a, b)]->Array.map(Num.negate))
  Console.log(Num.multiply(6, 7))
  let s = {items: ["a", "bb", "ccc"]}
  for x in s {
    if x == "bb" {
      continue
    }
    Console.log(x)
  }
  Console.log(firstLong({items: ["ab", "abcd", "abcde"]}))
  let mut total = 0
  for v in Node(Node(Leaf, 1, Leaf), 2, Node(Leaf, 3, Leaf)) {
    total = total + v
  }
  Console.log(total)
  Console.log([both(1, true), both(0, true), both(1, false)])
  let converted: appError = From.from(Timeout)
  Console.log(converted)
  Ok()
}
"#,
        &[],
    );
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "[{cents: 425}, {cents: 125}, {cents: -150}, {cents: 300}, {cents: 550}, {cents: 125}]\n\
         {cents: 575}\n6\n[{cents: -425}]\n42\na\nccc\nSome(\"abcd\")\n6\n\
         [Ok(\"body 1\"), Error(Database(\"missing 0\")), Error(Http(503))]\n\
         Database(\"timeout\")\n"
    );
    assert_eq!(run.status, 0);
}

#[test]
fn impls_of_an_opaque_type_see_its_representation() {
    // T101 (D29): in its own file an `opaque` type is its representation,
    // as for the type checker, so `a + b` there is the `int`'s; elsewhere
    // the `impl`s apply, also to a number stored without an object. An
    // `impl Eq` compares a record that holds a function.
    let dir = workdir("opaqueimpls");
    std::fs::write(
        dir.join("cents.hex"),
        r#"pub opaque type t = int

pub let make = (n: int): t => n

impl Num for t = {
  let add = (a, b) => a + b
  let subtract = (a, b) => a - b
  let multiply = (a, b) => a * b
  let divide = (a, b) => a / b
  let remainder = (a, b) => a % b
  let negate = a => -a
}

impl Show for t = {
  let show = c => `${c} cents`
}

impl Eq for t = {
  let equal = (a, b) => a / 10 == b / 10
}

impl Hash for t = {
  let hash = c => c / 10
}

pub type handler = {name: string, run: int => int}

impl Eq for handler = {
  let equal = (a, b) => a.name == b.name
}
"#,
    )
    .unwrap();
    let file = dir.join("opaqueimpls.hex");
    std::fs::write(
        &file,
        r#"pub let main = (_args: array<string>): result<unit, Error.t> => {
  let a = Cents.make(12)
  let b = Cents.make(15)
  Console.log(a + b)
  Console.log(-a)
  Console.log([a, b])
  Console.log(a == b)
  Console.log((a, 1) == (b, 1))
  Console.log(Some(a))
  let mut m = Map.make()
  m->Map.set(a, "x")
  Console.log(m->Map.get(b))
  let h1 = {name: "h", run: n => n}
  let h2 = {name: "h", run: n => n + 1}
  Console.log(h1 == h2)
  Console.log([h1] == [h2])
  Ok()
}
"#,
    )
    .unwrap();
    let run = run_file(&dir, &file, &[]);
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "27 cents\n-12 cents\n[12 cents, 15 cents]\ntrue\ntrue\nSome(12 cents)\n\
         Some(\"x\")\ntrue\ntrue\n"
    );
    assert_eq!(run.status, 0);
}

#[test]
fn operators_through_impls_count_as_plain_calls_do() {
    // T101: a program that uses `==`, `+` and `${}` through `impl`s makes
    // the same allocations and reference counts as one that calls plain
    // functions for them.
    let via_impl = r#"type money = {cents: int, label: string}

impl Eq for money = {
  let equal = (a, b) => a.cents == b.cents
}

impl Num for money = {
  let add = (a, b) => {cents: a.cents + b.cents, label: a.label}
  let subtract = (a, b) => {cents: a.cents - b.cents, label: a.label}
  let multiply = (a, b) => {cents: a.cents * b.cents, label: a.label}
  let divide = (a, b) => {cents: a.cents / b.cents, label: a.label}
  let remainder = (a, b) => {cents: a.cents % b.cents, label: a.label}
  let negate = m => {cents: -m.cents, label: m.label}
}

impl Show for money = {
  let show = m => `${m.cents} ${m.label}`
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let mut total = {cents: 0, label: "usd"}
  let mut same = 0
  for i in 1 to 1000 {
    let m = {cents: i % 7, label: "usd"}
    total = total + m
    if m == ({cents: 3, label: "eur"}) {
      same = same + 1
    }
  }
  Console.log(`${total} ${same}`)
  Ok()
}
"#;
    let by_hand = r#"type money = {cents: int, label: string}

let equal = (a: money, b: money): bool => a.cents == b.cents
let add = (a: money, b: money): money => {cents: a.cents + b.cents, label: a.label}
let show = (m: money): string => `${m.cents} ${m.label}`

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let mut total = {cents: 0, label: "usd"}
  let mut same = 0
  for i in 1 to 1000 {
    let m = {cents: i % 7, label: "usd"}
    total = add(total, m)
    if equal(m, {cents: 3, label: "eur"}) {
      same = same + 1
    }
  }
  Console.log(`${show(total)} ${same}`)
  Ok()
}
"#;
    let stats = |name: &str, source: &str| {
        let dir = workdir(name);
        let file = dir.join(format!("{name}.hex"));
        std::fs::write(&file, source).unwrap();
        let built = hex_build(&dir, &file);
        assert!(built.status.success(), "{}", text(&built).1);
        let output = Command::new(dir.join(name))
            .env("HEX_STATS", "1")
            .env("HEX_LEAK_CHECK", "1")
            .output()
            .unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(output.status.success());
        text(&output)
    };
    let (impl_out, impl_stats) = stats("viaimpl", via_impl);
    let (hand_out, hand_stats) = stats("byhand", by_hand);
    assert_eq!(impl_out, "3003 usd 143\n");
    assert_eq!(impl_out, hand_out);
    assert_eq!(impl_stats, hand_stats);
}

#[test]
fn command_line_errors() {
    for (args, message) in [
        (vec!["build"], "give one file"),
        (
            vec!["build", "--target", "x", "a.hex"],
            "unknown target `x`",
        ),
        (vec!["build", "--fast", "a.hex"], "unknown option"),
        (vec!["build", "a.hex", "b.hex"], "give one file"),
        (vec!["dev"], "give one file"),
        (vec!["dev", "--watch", "a.hex"], "unknown option"),
        (vec!["fmt", "--check"], "`hex fmt` has no options"),
        (vec!["lsp", "now"], "unexpected argument"),
        (vec!["prof", "--fast", "a.hex"], "unknown option"),
        (vec!["prof", "-o"], "`-o` needs a file"),
        (vec!["prof", "a.hex", "b.hex"], "give one file"),
        (vec!["verify", "--fast"], "unknown argument `--fast`"),
        (
            vec!["verify", "--play", "--json"],
            "`--play` serves pages and `--json` writes a document",
        ),
        (
            vec!["verify", "--play", "--port", "x"],
            "`--port` takes a port number from 0 to 65535, not `x`",
        ),
        (
            vec!["verify", "--play", "--port", "70000"],
            "`--port` takes a port number from 0 to 65535, not `70000`",
        ),
        (
            vec!["verify", "--play", "--port"],
            "`--port` needs a port number",
        ),
        (vec!["verify", "--port", "1"], "`--port` goes with `--play`"),
        (vec!["bogus"], "unknown command `bogus`"),
        (vec!["help", "bogus"], "unknown command `bogus`"),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_hex"))
            .args(&args)
            .output()
            .unwrap();
        let (_, stderr) = text(&output);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert!(stderr.contains(message), "{args:?}: {stderr}");
    }
}

#[test]
fn help_for_hex_and_each_command() {
    for (args, first) in [
        (vec![], "hex - the Hex language toolchain"),
        (vec!["help"], "hex - the Hex language toolchain"),
        (vec!["--help"], "hex - the Hex language toolchain"),
        (vec!["help", "build"], "hex build - build a binary"),
        (vec!["build", "--help"], "hex build - build a binary"),
        (vec!["dev", "-h"], "hex dev - run a program"),
        (vec!["fmt", "--help"], "hex fmt - format source files"),
        (vec!["lsp", "--help"], "hex lsp - language server"),
        (vec!["prof", "--help"], "hex prof - profile a program"),
        (vec!["help", "prof"], "hex prof - profile a program"),
        (
            vec!["verify", "--help"],
            "hex verify - write the spec pages",
        ),
        (vec!["help", "verify"], "hex verify - write the spec pages"),
        (vec!["help", "lsp"], "hex lsp - language server"),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_hex"))
            .args(&args)
            .output()
            .unwrap();
        let (stdout, stderr) = text(&output);
        assert_eq!(output.status.code(), Some(0), "{args:?}: {stderr}");
        assert!(stdout.starts_with(first), "{args:?}: {stdout}");
    }
}

#[test]
fn a_missing_file_fails_with_one() {
    let output = Command::new(env!("CARGO_BIN_EXE_hex"))
        .args(["build", "missing.hex"])
        .output()
        .unwrap();
    let (_, stderr) = text(&output);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        stderr,
        "hex: cannot read `missing.hex`: No such file or directory\n"
    );
}

#[test]
#[cfg(feature = "llvm")]
fn release_builds_the_m1_examples_with_llvm() {
    // T92 (D60): `--release` compiles through LLVM, quietly, and the M1
    // examples print what they do in a debug build, with nothing leaked.
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/m1");
    let expected = [
        ("hello", "Hello, Hex!\n"),
        ("fib", "fib(20) = 6765\nfibFast(90) = 2880067194370816120\n"),
        ("shapes", "total area: 25.141592653589793\n"),
        (
            "mutation",
            "total: 10\n[1, 2, 3] [99, 2, 3]\nhome: 1\nsum: 30\n",
        ),
        ("errors", "age: 42\nerror: BadAge(NotANumber(\"abc\"))\n"),
    ];
    runtime();
    for (name, stdout) in expected {
        let dir = workdir(&format!("release-{name}"));
        let built = Command::new(env!("CARGO_BIN_EXE_hex"))
            .args(["build", "--release"])
            .arg(examples.join(format!("{name}.hex")))
            .current_dir(&dir)
            .output()
            .unwrap();
        let (_, stderr) = text(&built);
        assert!(built.status.success(), "{name}: {stderr}");
        assert_eq!(stderr, "", "{name}");
        let output = Command::new(dir.join(name))
            .env("HEX_LEAK_CHECK", "1")
            .output()
            .unwrap();
        let (out, err) = text(&output);
        assert_eq!((out.as_str(), err.as_str()), (stdout, ""), "{name}");
        assert_eq!(output.status.code(), Some(0), "{name}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[test]
#[cfg(not(feature = "llvm"))]
fn release_needs_llvm() {
    // D60: a `hex` built without LLVM says so, and how to go on.
    runtime();
    let dir = workdir("release");
    let file = dir.join("fast.hex");
    std::fs::write(&file, program("  Console.log(\"optimized\")")).unwrap();
    let built = Command::new(env!("CARGO_BIN_EXE_hex"))
        .args(["build", "--release"])
        .arg(&file)
        .current_dir(&dir)
        .output()
        .unwrap();
    let (_, stderr) = text(&built);
    assert_eq!(built.status.code(), Some(1));
    insta::assert_snapshot!(stderr);
    assert!(!dir.join("fast").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

/// A program whose `main` runs `body`.
fn program(body: &str) -> String {
    format!(
        "pub let main = (_args: array<string>): result<unit, Error.t> => {{\n{body}\n  Ok()\n}}\n"
    )
}

/// Checks that the integer expression `expr` equals `expected`, both of
/// type `ty`: `1 / (expr - expected)` divides by zero exactly then, which
/// panics at the outer `/` on line 2, so nothing else can be taken for
/// success. Numbers cannot be printed before Show (T40).
fn equals(name: &str, expr: &str, expected: &str, ty: &str) {
    let source = program(&format!("  let _ = 1{ty} / (({expr}) - ({expected}))"));
    let col = 13 + ty.len();
    let run = run(name, &source, &[]);
    assert_eq!(run.status, 101, "{expr} == {expected}: {}", run.stderr);
    assert!(
        run.stderr.starts_with("panic: division by zero\n")
            && run
                .stderr
                .trim_end()
                .ends_with(&format!("{name}.hex:2:{col}")),
        "{expr} == {expected}: {}",
        run.stderr
    );
}

/// Checks that `body` panics with `message` at `col` of its last line.
fn panics(name: &str, body: &str, message: &str, col: u32) {
    let line = 1 + body.lines().count();
    for (build, run) in runs(name, &program(body), &[]) {
        assert_eq!(run.status, 101, "{build} {body}: {}", run.stderr);
        assert_eq!(run.stdout, "", "{build}");
        let expected = format!("panic: {message}\n  at ");
        assert!(
            run.stderr.starts_with(&expected),
            "{build} {body}: {}",
            run.stderr
        );
        assert!(
            run.stderr
                .trim_end()
                .ends_with(&format!("{name}.hex:{line}:{col}")),
            "{build} {body}: {}",
            run.stderr
        );
    }
}

#[test]
fn integer_division_truncates_toward_zero() {
    equals("div_neg", "-7 / 2", "-3", "");
    equals("rem_neg", "-7 % 3", "-1", "");
    equals("rem_neg_divisor", "7 % -3", "1", "");
    equals("rem_min", "(-9223372036854775807 - 1) % -1", "0", "");
    equals("div_u8", "200u8 / 3u8", "66u8", "u8");
    equals("rem_u32", "4000000000u32 % 7u32", "3u32", "u32");
}

#[test]
fn every_width_computes() {
    equals("min_literal", "-128i8 + 1i8", "-127i8", "i8");
    equals("mul_i16", "-181i16 * 181i16", "-32761i16", "i16");
    equals(
        "sub_i32",
        "-2147483647i32 - 1i32",
        "-2147483647i32 - 1i32",
        "i32",
    );
    equals("mul_u16", "255u16 * 257u16", "65535u16", "u16");
    equals(
        "add_u64",
        "18446744073709551614u64 + 1u64",
        "18446744073709551615u64",
        "u64",
    );
    equals(
        "add_i128",
        "170141183460469231731687303715884105726i128 + 1i128",
        "170141183460469231731687303715884105727i128",
        "i128",
    );
    equals(
        "div_i128",
        "-170141183460469231731687303715884105727i128 / 10i128",
        "-17014118346046923173168730371588410572i128",
        "i128",
    );
    equals(
        "rem_u128",
        "340282366920938463463374607431768211455u128 % 1000u128",
        "455u128",
        "u128",
    );
    equals(
        "mul_u128",
        "18446744073709551616u128 * 3u128",
        "55340232221128654848u128",
        "u128",
    );
}

#[test]
fn wrapping_operators_never_panic() {
    equals("wrap_add", "255u8 +% 1u8", "0u8", "u8");
    equals("wrap_sub", "0u8 -% 1u8", "255u8", "u8");
    equals("wrap_mul", "16i8 *% 16i8", "0i8", "i8");
    equals(
        "wrap_i64",
        "9223372036854775807 +% 1",
        "-9223372036854775807 - 1",
        "",
    );
}

#[test]
fn overflow_panics_with_its_location() {
    panics(
        "overflow_i8",
        "  let _ = 127i8 + 1i8",
        "integer overflow",
        17,
    );
    panics("sub_u8", "  let _ = 0u8 - 1u8", "integer overflow", 15);
    panics(
        "mul_int",
        "  let _ = 4611686018427387904 * 2",
        "integer overflow",
        31,
    );
    panics(
        "overflow_u64",
        "  let _ = 18446744073709551615u64 + 1u64",
        "integer overflow",
        35,
    );
    panics(
        "overflow_i128",
        "  let _ = 170141183460469231731687303715884105727i128 + 1i128",
        "integer overflow",
        55,
    );
    panics(
        "overflow_mul_i128",
        "  let _ = 18446744073709551616i128 * 9223372036854775808i128",
        "integer overflow",
        36,
    );
    panics(
        "min_div",
        "  let _ = (-9223372036854775807 - 1) / -1",
        "integer overflow",
        38,
    );
    panics(
        "neg_min",
        "  let _ = -(-9223372036854775807 - 1)",
        "integer overflow",
        11,
    );
    panics(
        "neg_u8",
        "  let one = 1u8\n  let _ = -one",
        "integer overflow",
        11,
    );
}

#[test]
fn division_by_zero_panics() {
    panics("div_zero", "  let _ = 1 / 0", "division by zero", 13);
    panics("rem_zero", "  let _ = 5u8 % 0u8", "division by zero", 15);
}

#[test]
fn control_flow() {
    let run = run(
        "flow",
        "let classify = (n: int) => if n < 0 { \"negative\" } else if n == 0 { \"zero\" } else { \"positive\" }\n\
         let firstWord = (o: option<string>) => {\n  let Some(w) = o else { return \"nothing\" }\n  w\n}\n\
         let boom = (): bool => panic(\"evaluated\")\n\
         pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
         Console.log(classify(-5))\n  Console.log(classify(0))\n  Console.log(classify(7))\n  \
         let mut total = 0\n  for i in 1 to 10 { total = total + i }\n  \
         if total == 55 { Console.log(\"sum 55\") }\n  \
         let mut down = 0\n  for i in 3 downto 1 { down = down * 10 + i }\n  \
         if down == 321 { Console.log(\"downto 321\") }\n  \
         for i in 5 to 1 { Console.log(\"never\") }\n  \
         let mut n = 0\n  let mut odd = 0\n  while true {\n    n = n + 1\n    if n > 9 { break }\n    \
         if n % 2 == 0 { continue }\n    odd = odd + 1\n  }\n  \
         if odd == 5 { Console.log(\"five odd\") }\n  \
         let mut word = \"before\"\n  if total > 50 { word = \"after\" }\n  Console.log(word)\n  \
         let kept = word\n  word = \"changed\"\n  Console.log(kept)\n  \
         Console.log(firstWord(Some(\"hello\")))\n  Console.log(firstWord(None))\n  \
         if false && boom() { Console.log(\"wrong\") }\n  if true || boom() { Console.log(\"short\") }\n  \
         Ok()\n}\n",
        &[],
    );
    assert_eq!(
        run.stdout,
        "negative\nzero\npositive\nsum 55\ndownto 321\nfive odd\nafter\nafter\nhello\nnothing\nshort\n"
    );
    assert_eq!(run.stderr, "");
    assert_eq!(run.status, 0);
}

#[test]
fn comparisons_and_floats() {
    // Each check prints its name only when it fails.
    let checks = [
        ("nan_eq", "0.0 / 0.0 == 0.0 / 0.0"),
        ("zero_eq", "0.0 == -0.0"),
        ("nan_last", "0.0 / 0.0 > 1.0 / 0.0"),
        ("nan_not_less", "!(0.0 / 0.0 < 1.0)"),
        ("less_than_nan", "1.0 < 0.0 / 0.0"),
        ("zero_not_less", "!(-0.0 < 0.0)"),
        ("le_nan", "0.0 / 0.0 <= 0.0 / 0.0"),
        ("ne", "1.5 != 2.5"),
        ("to_float", "Int.toFloat(3) == 3.0"),
        ("rem", "7.5 % 2.0 == 1.5"),
        ("rem_neg", "-7.5 % 2.0 == -1.5"),
        ("f32", "1.5f32 * 2.0f32 >= 3.0f32"),
        ("f32_rem", "7.5f32 % 2.0f32 == 1.5f32"),
        ("neg", "-(2.0) < 0.0"),
        ("unsigned", "200u8 > 100u8"),
        ("signed", "-1i8 < 0i8"),
        (
            "wide",
            "-170141183460469231731687303715884105727i128 < 1i128",
        ),
        ("char", "'a' < 'b'"),
        ("bool", "false < true"),
        ("unit", "() == ()"),
        ("not", "!(1 >= 2)"),
    ];
    let body: String = checks
        .iter()
        .map(|(name, check)| format!("  if !({check}) {{ Console.log(\"{name}\") }}\n"))
        .collect();
    let run = run(
        "compare",
        &program(&format!("{body}  Console.log(\"done\")")),
        &[],
    );
    assert_eq!(run.stdout, "done\n");
    assert_eq!(run.status, 0);
}

#[test]
fn panic_stops_the_program() {
    let run = run(
        "user_panic",
        &program("  Console.log(\"first\")\n  panic(\"no value\")\n  Console.log(\"never\")"),
        &[],
    );
    // Standard output is flushed first (D7).
    assert_eq!(run.stdout, "first\n");
    assert!(
        run.stderr.starts_with("panic: no value\n  at "),
        "{}",
        run.stderr
    );
    assert!(
        run.stderr.trim_end().ends_with("user_panic.hex:3:3"),
        "{}",
        run.stderr
    );
    assert_eq!(run.status, 101);
}

#[test]
fn tail_calls_never_grow_the_stack() {
    let run = run(
        "tail",
        "let rec count = (n: int, acc: int): int => if n == 0 { acc } else { count(n - 1, acc + 1) }\n\
         let rec even = (n: int): bool => if n == 0 { true } else { odd(n - 1) }\n\
         and odd = (n: int): bool => if n == 0 { false } else { even(n - 1) }\n\
         pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
         if count(10000000, 0) == 10000000 { Console.log(\"counted\") }\n  \
         if even(10000000) { Console.log(\"even\") }\n  Ok()\n}\n",
        &[],
    );
    assert_eq!(run.stdout, "counted\neven\n");
    assert_eq!(run.status, 0);
}

#[test]
fn shared_update_inside_its_own_update_panics() {
    // R21: an `update` or `modify` of a cell inside one of the same cell
    // waited for itself for good. It panics now, a panic `Task.isolate`
    // takes, and the cell's lock is free again afterwards. Another cell
    // inside an update, and many tasks on one cell, work as before.
    let run = run(
        "shared-reentered",
        "pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
         let cell = Shared.make(1)\n  \
         let other = Shared.make(10)\n  \
         Console.log(cell->Shared.update(a => a + other->Shared.update(b => b + 1)))\n  \
         Task.scope(s => {\n    \
         for _ in 1 to 50 {\n      \
         s->Task.spawn(() => {\n        \
         let _ = cell->Shared.update(a => a + 1)\n      \
         })\n    \
         }\n  \
         })\n  \
         Console.log(cell->Shared.get)\n  \
         let inside = Task.isolate(() => cell->Shared.update(a => {\n    \
         let _ = cell->Shared.update(b => b + 10)\n    \
         a + 1\n  \
         }))\n  \
         switch inside {\n  \
         | Ok(n) => Console.log(n)\n  \
         | Error(f) => Console.log(f.message->String.startsWith(\"Shared.update is already running\"))\n  \
         }\n  \
         Console.log(cell->Shared.update(a => a + 1))\n  \
         let again = Task.isolate(() => cell->Shared.modify((mut a) => {\n    \
         let _ = cell->Shared.update(b => b + 10)\n    \
         a\n  \
         }))\n  \
         Console.log(again->Result.isOk)\n  \
         Console.log(cell->Shared.get)\n  \
         Ok()\n}\n",
        &[],
    );
    assert_eq!(run.stdout, "12\n62\ntrue\n63\nfalse\n63\n");
    assert_eq!(run.status, 0);
}

#[test]
fn tail_calls_on_the_right_of_or_and_and() {
    // R20: the right side of `||` and `&&` is a tail position too, as in
    // the reference's own `isEven` and `isOdd` (section 4). A build
    // without `--release` overflowed the stack here.
    let short = run(
        "tail-or-and",
        "let rec isEven = (n: int): bool => n == 0 || isOdd(n - 1)\n\
         and isOdd = (n: int): bool => n != 0 && isEven(n - 1)\n\
         let rec any = (n: int): bool => n == 0 || any(n - 1)\n\
         let rec all = (n: int): bool => n > 0 && (n == 1 || all(n - 1))\n\
         pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
         Console.log(isEven(10000000))\n  \
         Console.log(isEven(10000001))\n  \
         Console.log(any(10000000))\n  \
         Console.log(all(10000000))\n  Ok()\n}\n",
        &[],
    );
    assert_eq!(short.stdout, "true\nfalse\ntrue\ntrue\n");
    assert_eq!(short.status, 0);
}

#[test]
fn a_let_keeps_what_a_let_mut_held() {
    // B1 (D203): `let` never changes (section 4), also when its value is a
    // block, an `if` or a `switch` that ends with a `let mut` variable. A
    // read of the variable used to be the variable itself, so `y` became 5
    // and `ys` grew with `xs`.
    let run = run(
        "let-keeps-value",
        r#"pub let main = (_args: array<string>): result<unit, Error.t> => {
  let mut x = 1
  let y = { x }
  x = 5
  Console.log(`${y} ${x}`)
  let mut xs = [1, 2]
  let ys = { xs }
  xs->Array.push(3)
  Console.log(`${ys} ${xs}`)
  let mut s = "a"
  let t = if x > 0 { s } else { "z" }
  s = "b"
  Console.log(`${t} ${s}`)
  let mut k = 1
  let got = switch k {
  | n => {
      k = 7
      n
    }
  }
  Console.log(`${got} ${k}`)
  let mut n = 3
  let mut total = 0
  while n > 0 {
    let m = { n }
    n = n - 1
    total = total + m
  }
  Console.log(total)
  Ok()
}
"#,
        &[],
    );
    assert_eq!(run.stderr, "");
    assert_eq!(run.stdout, "1 5\n[1, 2] [1, 2, 3]\na b\n1 7\n6\n");
    assert_eq!(run.status, 0);
}

#[test]
fn the_bounds_of_a_for_are_read_once() {
    // B2 (D204): `for i in 0 to hi` reads `hi` before the first round. It
    // was read again each round: a body that raised `hi` stopped early in a
    // debug build and never stopped with `--release` (the `break` here
    // only keeps a wrong build from running for good).
    let run = run(
        "for-bounds-once",
        r#"let upTo = (mut lim: int): array<int> => {
  let mut seen = []
  for i in 0 to lim {
    lim = 0
    seen->Array.push(i)
  }
  seen
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let mut hi = 3
  let mut rounds = 0
  for _ in 0 to hi {
    hi = hi + 1
    rounds = rounds + 1
    if rounds > 100 {
      break
    }
  }
  Console.log(`${rounds} ${hi}`)
  let mut lo = 0
  let mut down = []
  for i in 3 downto lo {
    lo = lo - 1
    down->Array.push(i)
    if down->Array.length > 100 {
      break
    }
  }
  Console.log(down)
  let mut from = 0
  let mut seen = []
  for i in from to 2 {
    from = 10
    seen->Array.push(i)
  }
  Console.log(seen)
  let mut xs = [1, 2, 3]
  for x in xs {
    xs->Array.push(x * 10)
  }
  Console.log(xs)
  Console.log(upTo(2))
  let mut top = 4
  let mut past = []
  for i in 0 to top {
    if i == 2 {
      top = 0
    }
    past->Array.push(i)
    if past->Array.length > 100 {
      break
    }
  }
  Console.log(past)
  Ok()
}
"#,
        &[],
    );
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "4 7\n[3, 2, 1, 0]\n[0, 1, 2]\n[1, 2, 3, 10, 20, 30]\n[0, 1, 2]\n[0, 1, 2, 3, 4]\n"
    );
    assert_eq!(run.status, 0);
}

#[test]
fn for_walks_maps_and_sets() {
    // B8: `for` over a `Map` gives its `(key, value)` pairs and over a
    // `Set` its values, in insertion order, through their `impl Iterable`.
    // The loop walks the map as it was when it started: a body that sets
    // and deletes keys of a `let mut` map changes the map, not the rounds.
    // Empty ones run no round; the leak check covers the copies.
    let run = run(
        "for-maps-sets",
        r#"pub let main = (_args: array<string>): result<unit, Error.t> => {
  let mut ages = Map.fromEntries([("ana", 30), ("bo", 25), ("cy", 41)])
  ages->Map.delete("bo")
  ages->Map.set("bo", 26)
  let mut total = 0
  for (name, age) in ages {
    Console.log(`${name} ${age}`)
    total = total + age
  }
  Console.log(total)
  for pair in ages {
    let (name, _) = pair
    ages->Map.set(`${name}2`, 0)
    ages->Map.delete("cy")
  }
  Console.log(ages)
  let mut seen = Set.fromArray(["b", "a", "b", "c"])
  for x in seen {
    seen->Set.add(`${x}${x}`)
    if x == "a" {
      continue
    }
    Console.log(x)
  }
  Console.log(seen)
  let empty: Map.t<string, array<int>> = Map.make()
  for (k, _) in empty {
    Console.log(k)
  }
  let none: Set.t<string> = Set.make()
  for x in none {
    Console.log(x)
  }
  let nested = Map.fromEntries([(1, [1, 2]), (2, [3])])
  let mut found = None
  for (k, xs) in nested {
    if xs->Array.length == 1 {
      found = Some(k)
      break
    }
  }
  Console.log(found)
  Ok()
}
"#,
        &[],
    );
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "ana 30\ncy 41\nbo 26\n97\n\
         Map.fromEntries([(\"ana\", 30), (\"bo\", 26), (\"ana2\", 0), (\"cy2\", 0), (\"bo2\", 0)])\n\
         b\nc\nSet.fromArray([\"b\", \"a\", \"c\", \"bb\", \"aa\", \"cc\"])\nSome(2)\n"
    );
    assert_eq!(run.status, 0);
}

#[test]
fn json_numbers_of_every_type() {
    // B9 (D209): `@deriving(Json)` writes and reads every number type, at
    // the ends of its range: those that fit in an `int` as numbers, a
    // `u64` too, exactly above `Int.maxValue`, `i128` and `u128` as
    // strings, an `f32` by its shortest text. A
    // number outside the range, with a fraction, or of the wrong kind is
    // an error naming the type, its range and the path. `Json.Codec`,
    // which the derive implements, takes the same form.
    let run = run(
        "json-numbers",
        r#"@deriving(Json)
type nums = {
  a: i8,
  b: i16,
  c: i32,
  d: i64,
  e: u8,
  f: u16,
  g: u32,
  h: i128,
  i: u128,
  j: f32,
  @Json.string k: u8,
  @Json.default(7u16) l: u16,
  m?: i8,
  n: array<u32>,
  o: option<f32>,
  @Json.string p: f32,
  q: u64,
  @Json.string r: u64,
}

let read = (text: string) =>
  switch Json.parse(text) {
  | Ok(json) => {
    let read: result<nums, Json.decodeError> = Json.fromJson(json)
    switch read {
    | Ok(v) => Console.log(Json.print(Json.toJson(v)))
    | Error(e) => Console.log(e)
    }
  }
  | Error(e) => Console.log(e)
  }

let codec = (value: 'a): result<'a, Json.decodeError> where 'a: Json.Codec =>
  Json.Codec.fromJson(Json.Codec.toJson(value))

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let lo = {
    a: I8.minValue,
    b: I16.minValue,
    c: I32.minValue,
    d: I64.minValue,
    e: 0u8,
    f: 0u16,
    g: 0u32,
    h: I128.minValue,
    i: 0u128,
    j: 0.1f32,
    k: 0u8,
    l: 1u16,
    m: -1i8,
    n: [],
    o: Some(-1.5e-45f32),
    p: 1.0e-7f32,
    q: 0u64,
    r: 0u64,
  }
  // Its shortest text reads back as another `f32` through a `float`.
  let odd = {...lo, j: F32.parse("7.038531e-26")->Option.getOr(0.0f32)}
  let hi = {
    a: I8.maxValue,
    b: I16.maxValue,
    c: I32.maxValue,
    d: I64.maxValue,
    e: U8.maxValue,
    f: U16.maxValue,
    g: U32.maxValue,
    h: I128.maxValue,
    i: U128.maxValue,
    j: 3.4028235e38f32,
    k: 255u8,
    l: 2u16,
    n: [U32.maxValue, 1u32],
    o: None,
    p: -0.3f32,
    q: U64.maxValue,
    r: U64.maxValue,
  }
  for v in [lo, hi, odd] {
    let text = Json.print(Json.toJson(v))
    Console.log(text)
    let back: result<nums, Json.decodeError> = Json.parse(text)->Result.flatMap(Json.fromJson)
    Console.log(back == Ok(v) && codec(v) == Ok(v))
  }
  // Above `Int.maxValue`, which a `u64` holds and an `int` does not.
  let mid = {...lo, q: 9223372036854775808u64, r: 9223372036854775807u64}
  Console.log(Json.print(Json.toJson(mid)))
  let again: result<nums, Json.decodeError> =
    Json.parse(Json.print(Json.toJson(mid)))->Result.flatMap(Json.fromJson)
  Console.log(again == Ok(mid))
  let rest = `"h":"1","i":"1","j":1,"k":"1","n":[],"o":null,"p":"1","q":1,"r":"1"`
  let ints = (a: string, d: string, e: string) =>
    `{"a":${a},"b":1,"c":1,"d":${d},"e":${e},"f":1,"g":1,${rest}}`
  read(ints("1", "1", "1"))
  read(ints("128", "1", "1"))
  read(ints("-129", "1", "1"))
  read(ints("1.5", "1", "1"))
  read(ints("\"1\"", "1", "1"))
  read(ints("1", "1e19", "1"))
  read(ints("1", "-9223372036854775809", "1"))
  read(ints("1", "1", "-1"))
  read(ints("1", "1", "256"))
  let others = `"a":1,"b":1,"c":1,"d":1,"e":1,"f":1,"g":1`
  read(`{${others},"h":"x","i":"1","j":1,"k":"1","n":[],"o":null,"p":"1","q":1,"r":"1"}`)
  read(`{${others},"h":1,"i":"1","j":1,"k":"1","n":[],"o":null,"p":"1","q":1,"r":"1"}`)
  read(`{${others},"h":"1","i":"-1","j":1,"k":"1","n":[],"o":null,"p":"1","q":1,"r":"1"}`)
  read(`{${others},"h":"1","i":"1","j":1e39,"k":"1","n":[],"o":null,"p":"1","q":1,"r":"1"}`)
  read(`{${others},"h":"1","i":"1","j":1,"k":"256","n":[],"o":null,"p":"1","q":1,"r":"1"}`)
  read(`{${others},"h":"1","i":"1","j":1,"k":1,"n":[],"o":null,"p":"1","q":1,"r":"1"}`)
  read(`{${others},"h":"1","i":"1","j":1,"k":"1","n":[1,4294967296],"o":null,"p":"1","q":1,"r":"1"}`)
  read(`{${others},"h":"1","i":"1","j":1,"k":"1","n":[],"o":true,"p":"1","q":1,"r":"1"}`)
  read(`{${others},"h":"1","i":"1","j":1,"k":"1","n":[],"o":null,"p":"x","q":1,"r":"1"}`)
  let tail = `"h":"1","i":"1","j":1,"k":"1","n":[],"o":null,"p":"1"`
  read(`{${others},${tail},"q":18446744073709551616,"r":"1"}`)
  read(`{${others},${tail},"q":-1,"r":"1"}`)
  read(`{${others},${tail},"q":1,"r":"18446744073709551616"}`)
  Ok()
}
"#,
        &[],
    );
    assert_eq!(run.stderr, "");
    let lo = "{\"a\":-128,\"b\":-32768,\"c\":-2147483648,\"d\":-9223372036854775808,\
              \"e\":0,\"f\":0,\"g\":0,\"h\":\"-170141183460469231731687303715884105728\",\
              \"i\":\"0\",\"j\":0.1,\"k\":\"0\",\"l\":1,\"m\":-1,\"n\":[],\"o\":-1e-45,\
              \"p\":\"1e-7\",\"q\":0,\"r\":\"0\"}";
    let hi = "{\"a\":127,\"b\":32767,\"c\":2147483647,\"d\":9223372036854775807,\
              \"e\":255,\"f\":65535,\"g\":4294967295,\
              \"h\":\"170141183460469231731687303715884105727\",\
              \"i\":\"340282366920938463463374607431768211455\",\"j\":3.4028235e38,\
              \"k\":\"255\",\"l\":2,\"n\":[4294967295,1],\"p\":\"-0.3\",\
              \"q\":18446744073709551615,\"r\":\"18446744073709551615\"}";
    let read = "{\"a\":1,\"b\":1,\"c\":1,\"d\":1,\"e\":1,\"f\":1,\"g\":1,\"h\":\"1\",\
                \"i\":\"1\",\"j\":1.0,\"k\":\"1\",\"l\":7,\"n\":[],\"p\":\"1.0\",\
                \"q\":1,\"r\":\"1\"}";
    let errors = [
        "expected i8 (-128 to 127) at $.a, found 128",
        "expected i8 (-128 to 127) at $.a, found -129",
        "expected i8 (-128 to 127) at $.a, found 1.5",
        "expected i8 (-128 to 127) at $.a, found string",
        "expected i64 at $.d, found 1e19",
        "expected i64 at $.d, found -9.223372036854776e18",
        "expected u8 (0 to 255) at $.e, found -1",
        "expected u8 (0 to 255) at $.e, found 256",
        "expected an i128 in a string at $.h, found string",
        "expected an i128 in a string at $.h, found number",
        "expected a u128 in a string at $.i, found string",
        "expected f32 at $.j, found 1e39",
        "expected a u8 (0 to 255) in a string at $.k, found string",
        "expected a u8 (0 to 255) in a string at $.k, found number",
        "expected u32 (0 to 4294967295) at $.n[1], found 4294967296",
        "expected f32 at $.o, found bool",
        "expected an f32 in a string at $.p, found string",
        "expected u64 at $.q, found 1.8446744073709552e19",
        "expected u64 at $.q, found -1",
        "expected a u64 in a string at $.r, found string",
    ];
    let odd = lo.replace("\"j\":0.1", "\"j\":7.038530691851209e-26");
    let mid = lo.replace(
        "\"q\":0,\"r\":\"0\"",
        "\"q\":9223372036854775808,\"r\":\"9223372036854775807\"",
    );
    assert_eq!(
        run.stdout,
        format!(
            "{lo}\ntrue\n{hi}\ntrue\n{odd}\ntrue\n{mid}\ntrue\n{read}\n{}\n",
            errors.join("\n")
        )
    );
    assert_eq!(run.status, 0);
}

#[test]
fn operands_are_read_left_to_right() {
    // B3 (D203): an operand's value is taken when it is evaluated, left to
    // right, so a later operand that writes the variable does not change
    // it: arguments, both sides of an operator, tuples, records, arrays,
    // a pipe, a guard. In `xs[i] = value` the index comes before the
    // value. Each read used to see the last write.
    let run = run(
        "operands-in-order",
        r#"type point = {x: int, y: int}

let pair = (a: 'a, b: 'a): ('a, 'a) => (a, b)

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let mut a = 1
  let called = pair(a, {
    a = 5
    a
  })
  let mut b = 1
  let sum = b + {
    b = 10
    b
  }
  let mut j = 0
  let less = j < {
    j = 1
    j
  }
  Console.log(`${called} ${sum} ${less}`)
  let mut c = 1
  let tuple = (c, {
    c = 2
    c
  })
  let mut d = 1
  let p = {x: d, y: {
    d = 2
    d
  }}
  let mut e = 1
  let arr = [e, {
    e = 2
    e
  }]
  let mut q = 1
  let piped = q->pair({
    q = 3
    q
  })
  Console.log(`${tuple} ${p} ${arr} ${piped}`)
  let mut g = 1
  let guarded = switch g {
  | n if n == {
      g = 9
      1
    } => `one ${n} ${g}`
  | n => `other ${n}`
  }
  let mut h = 1
  let failed = switch h {
  | n if {
      h = 5
      false
    } => n
  | m => m
  }
  Console.log(`${guarded} ${failed} ${h}`)
  let mut i = 0
  let mut zs = [0, 0, 0]
  zs[i] = {
    i = 2
    5
  }
  let mut k = 0
  let mut ys = [10, 20, 30]
  ys[k] = {
    k = 2
    ys->Array.unsafeGet(k)
  }
  Console.log(`${zs} ${i} ${ys} ${k}`)
  let mut name = "ada"
  let names = pair(name, {
    name = `${name}!`
    name
  })
  let mut w = [1]
  let arrays = (w, {
    w->Array.push(2)
    w
  })
  Console.log(`${names} ${arrays}`)
  Ok()
}
"#,
        &[],
    );
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "(1, 5) 11 true\n\
         (1, 2) {x: 1, y: 2} [1, 2] (1, 3)\n\
         one 1 9 1 5\n\
         [5, 0, 0] 2 [30, 20, 30] 2\n\
         (\"ada\", \"ada!\") ([1], [1, 2])\n"
    );
    assert_eq!(run.status, 0);
}

#[test]
fn kept_reads_of_let_mut_objects_count_their_references() {
    // B1–B3: a read of a `let mut` that a later write could change keeps a
    // reference of its own, so copy-on-write copies before the write, and
    // the leak check finds every object released once: a variant changed
    // in its own `switch`, a record and its `mut` field, a nested array, a
    // `mut` parameter, a string grown in a loop.
    let run = run(
        "kept-reads-count",
        r#"type state = Idle | Busy(string) | Done(array<int>)

type user = {name: string, mut tags: array<string>}

let grow = (mut v: array<int>, n: int): array<int> => {
  let before = v
  for i in 1 to n {
    v->Array.push(i)
  }
  let after = { v }
  v->Array.push(99)
  Console.log(`${before} ${after}`)
  v
}

let pair = (a: 'a, b: 'a): ('a, 'a) => (a, b)

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let mut s = Busy("a")
  let mut log = []
  for i in 0 to 5 {
    let seen = switch s {
    | Idle => {
        s = Busy(`b${i}`)
        "idle"
      }
    | Busy(name) => {
        s = if i > 3 { Done([i]) } else { Idle }
        name
      }
    | Done(xs) => {
        s = Idle
        `${xs}`
      }
    }
    log->Array.push(seen)
  }
  Console.log(log)
  let mut u = {name: "bo", tags: ["x"]}
  let old = { u }
  u.tags->Array.push("y")
  let both = pair(u, {
    u.tags = []
    u
  })
  Console.log(`${old} ${u} ${both}`)
  Console.log(grow([0], 2))
  let mut text = ""
  for i in 0 to 3 {
    let before = { text }
    text = `${text}${i}`
    if before == text {
      Console.log("same")
    }
  }
  Console.log(text)
  let mut grid = [[1], [2]]
  let rows = { grid }
  grid[0]->Array.push(5)
  Console.log(`${rows} ${grid}`)
  Ok()
}
"#,
        &[],
    );
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "[\"a\", \"idle\", \"b1\", \"idle\", \"b3\", \"[4]\"]\n\
         {name: \"bo\", tags: [\"x\"]} {name: \"bo\", tags: []} \
         ({name: \"bo\", tags: [\"x\", \"y\"]}, {name: \"bo\", tags: []})\n\
         [0] [0, 1, 2]\n[0, 1, 2, 99]\n0123\n[[1], [2]] [[1, 5], [2]]\n"
    );
    assert_eq!(run.status, 0);
}

#[test]
fn long_flat_chains_build_and_run() {
    // B4 (D240): a chain is as deep in the syntax tree as it is long, and
    // the passes walk it recursively. 2,000 terms of `1 + 1 + ...` or 1,600
    // of `else if` overflowed the stack of a debug build of `hex`; the
    // command runs on a thread with room for much more than 10,000.
    let terms: usize = 10_000;
    let shorter: usize = 3_000;
    let sum = vec!["1"; terms].join(" + ");
    let mut pick = String::from("if n == 0 { 0 }");
    for i in 1..terms {
        pick.push_str(&format!(" else if n == {i} {{ {i} }}"));
    }
    pick.push_str(" else { -1 }");
    let any = (0..shorter)
        .map(|i| format!("n == {}", 10_001 + i))
        .collect::<Vec<_>>()
        .join(" || ");
    let all = vec!["n >= 0"; shorter].join(" && ");
    let piped = "->inc".repeat(shorter);
    let run = run(
        "long-chains",
        &format!(
            r#"let inc = (x: int): int => x + 1
let sum = (): int => {sum}
let pick = (n: int): int => {pick}
let any = (n: int): bool => {any}
let all = (n: int): bool => {all}
let piped = (n: int): int => n{piped}
pub let main = (args: array<string>): result<unit, Error.t> => {{
  let n = args->Array.length
  Console.log(`sum ${{sum()}}`)
  Console.log(`pick ${{pick(n)}}`)
  Console.log(`any ${{any(n)}} all ${{all(n)}}`)
  Console.log(`piped ${{piped(n)}}`)
  Ok()
}}
"#
        ),
        &["a", "b", "c"],
    );
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "sum 10000\npick 3\nany false all true\npiped 3003\n"
    );
    assert_eq!(run.status, 0);
}

#[test]
fn compile_time_grows_with_the_size_of_the_program() {
    // B5 (D241): liveness was worked out again below each statement for
    // every level of an `else if` chain, and a literal held all its
    // elements live at once, so a `switch` of 1,000 arms took more than a
    // minute and an array of 4,000 ints 15 seconds. Each of these takes a
    // few seconds at most; the limit is for a quadratic cost to fail, not
    // for a slow machine to.
    let ints = |arms: usize| {
        let mut s = String::from("let f = (n: int): int => switch n {\n");
        for i in 0..arms {
            s.push_str(&format!("  | {i} => {}\n", i * 2));
        }
        s.push_str("  | _ => -1\n}\n");
        s
    };
    let strings = |arms: usize| {
        let mut s = String::from("let g = (n: string): int => switch n {\n");
        for i in 0..arms {
            s.push_str(&format!("  | \"k{i}\" => {i}\n"));
        }
        s.push_str("  | _ => -1\n}\n");
        s
    };
    let table = |len: usize| {
        let items = (0..len).map(|i| (i * 3).to_string()).collect::<Vec<_>>();
        format!("let table = [{}]\n", items.join(", "))
    };
    let made = |len: usize| {
        let items = (0..len).map(|i| format!("name({i})")).collect::<Vec<_>>();
        format!(
            "let name = (i: int): string => `n${{i}}`\nlet names = [{}]\n",
            items.join(", ")
        )
    };
    let cases = [
        ("ints", format!("{}\n", ints(1_000)), "f(500)", "1000"),
        (
            "strings",
            format!("{}\n", strings(1_000)),
            "g(\"k77\")",
            "77",
        ),
        (
            "table",
            table(4_000),
            "table->Array.unsafeGet(3999)",
            "11997",
        ),
        (
            "made",
            made(2_000),
            "names->Array.unsafeGet(1999)->String.length",
            "5",
        ),
    ];
    for (name, definitions, call, expected) in cases {
        let dir = workdir(&format!("grows-{name}"));
        let file = dir.join(format!("grows-{name}.hex"));
        let source = format!(
            "{definitions}pub let main = (_args: array<string>): result<unit, Error.t> => {{\n  \
             Console.log(`${{{call}}}`)\n  Ok()\n}}\n"
        );
        std::fs::write(&file, source).unwrap();
        let started = Instant::now();
        let built = hex_build(&dir, &file);
        let took = started.elapsed();
        let (_, stderr) = text(&built);
        assert!(
            built.status.success(),
            "{name}: hex build failed:\n{stderr}"
        );
        assert!(
            took < Duration::from_secs(60),
            "{name}: {} took {took:?} to build",
            build_name()
        );
        let output = Command::new(dir.join(format!("grows-{name}")))
            .env("HEX_LEAK_CHECK", "1")
            .output()
            .expect("the program runs");
        assert_eq!(text(&output).0, format!("{expected}\n"), "{name}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[test]
fn a_long_literal_released_what_it_had_made_when_an_element_panics() {
    // B5 (D241): a literal of many elements that are not constants is
    // built element by element, so the elements made before a panic are
    // the array's to release, and the leak check finds nothing left.
    let items = (0..200)
        .map(|i| format!("name({i})"))
        .collect::<Vec<_>>()
        .join(", ");
    let run = run(
        "long-literal-panic",
        &format!(
            r#"let name = (i: int): string => if i == 150 {{ panic("at 150") }} else {{ `n${{i}}` }}
pub let main = (_args: array<string>): result<unit, Error.t> => {{
  switch Task.isolate(() => [{items}]) {{
  | Ok(names) => Console.log(names->Array.length)
  | Error(p) => Console.log(`panicked: ${{p.message}}`)
  }}
  let ok = [{ok}]
  Console.log(`${{ok->Array.length}} ${{ok->Array.unsafeGet(0)}} ${{ok->Array.unsafeGet(199)}}`)
  Ok()
}}
"#,
            ok = (0..200)
                .map(|i| format!("name({})", i % 100))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        &[],
    );
    assert_eq!(run.stderr, "");
    assert_eq!(run.stdout, "panicked: at 150\n200 n0 n99\n");
    assert_eq!(run.status, 0);
}

#[test]
fn a_long_literal_of_constants_is_a_new_array_each_time() {
    // T256 (D241): a long literal of constants is copied from a table of
    // read-only data. Each evaluation gives an array of its own, unique,
    // that changes in place without touching the table or another copy,
    // with the same elements as before: numbers of each size, `bool`,
    // `char`, short strings (D131) and strings with a static object,
    // constructors without fields and `None` (D132). The leak check finds
    // nothing left.
    let list =
        |n: usize, item: &dyn Fn(usize) -> String| (0..n).map(item).collect::<Vec<_>>().join(", ");
    let source = format!(
        r#"type color = Red | Green | Blue
let show = (c: color) => switch c {{ | Red => "r" | Green => "g" | Blue => "b" }}
let ints = () => [{ints}]
pub let main = (_args: array<string>): result<unit, Error.t> => {{
  let words = [{words}]
  Console.log(`${{words->Array.unsafeGet(0)}} ${{words->Array.unsafeGet(1)}} ${{words->Array.unsafeGet(69)}} ${{words->Array.join("")->String.length}}`)
  let colors = [{colors}]
  Console.log(colors->Array.map(show)->Array.join(""))
  let none: array<option<string>> = [{none}]
  Console.log(`${{none->Array.length}} ${{none->Array.unsafeGet(69) == None}}`)
  let floats = [{floats}]
  Console.log(`${{floats->Array.unsafeGet(0)}} ${{floats->Array.unsafeGet(1)}} ${{floats->Array.unsafeGet(69)}}`)
  let bools = [{bools}]
  Console.log(`${{bools->Array.unsafeGet(0)}} ${{bools->Array.unsafeGet(1)}} ${{bools->Array.unsafeGet(69)}}`)
  let chars = [{chars}]
  Console.log(`${{chars->Array.unsafeGet(0)}} ${{chars->Array.unsafeGet(69)}}`)
  let bytes = [{bytes}]
  Console.log(`${{bytes->Array.unsafeGet(1)}} ${{bytes->Array.unsafeGet(69)}}`)
  let smalls = [{smalls}]
  Console.log(`${{smalls->Array.unsafeGet(1)}} ${{smalls->Array.unsafeGet(69)}}`)
  let wide = [{wide}]
  Console.log(`${{wide->Array.unsafeGet(0)}} ${{wide->Array.unsafeGet(69)}}`)
  let mut total = 0
  for i in 0 to 9 {{
    let mut xs = ints()
    xs[0] = xs->Array.unsafeGet(0) + i
    let mut ys = [{ints}]
    ys[69] = ys->Array.unsafeGet(69) + i
    total = total + xs->Array.unsafeGet(0) + ys->Array.unsafeGet(69)
  }}
  let kept = ints()
  let mut changed = ints()
  changed[1] = 0
  let mut longer = kept
  longer->Array.push(1)
  Console.log(`${{total}} ${{kept->Array.unsafeGet(1)}} ${{changed->Array.unsafeGet(1)}} ${{kept->Array.length}} ${{longer->Array.length}}`)
  Ok()
}}
"#,
        ints = list(70, &|i| format!("{}", i as i64 * 3 - 100)),
        words = list(70, &|i| if i % 2 == 0 {
            format!("\"w{i}\"")
        } else {
            format!("\"a longer word {i}\"")
        }),
        colors = list(70, &|i| ["Red", "Green", "Blue"][i % 3].to_string()),
        none = list(70, &|_| "None".to_string()),
        floats = list(70, &|i| if i % 2 == 0 {
            format!("-{i}.25")
        } else {
            format!("{i}.5")
        }),
        bools = list(70, &|i| (i % 3 == 0).to_string()),
        chars = list(70, &|i| format!("'{}'", (b'a' + (i % 26) as u8) as char)),
        bytes = list(70, &|i| format!("{}u8", i * 3 % 256)),
        smalls = list(70, &|i| format!("{i}.5f32")),
        wide = list(70, &|i| format!(
            "{}i128",
            (i as i128 - 35) * 10_i128.pow(30)
        )),
    );
    let run = run("long-constant-literal", &source, &[]);
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "w0 a longer word 1 a longer word 69 655\n\
         rgbrgbrgbrgbrgbrgbrgbrgbrgbrgbrgbrgbrgbrgbrgbrgbrgbrgbrgbrgbrgbrgbrgbr\n\
         70 true\n\
         -0.25 1.5 69.5\n\
         true false true\n\
         a r\n\
         3 207\n\
         1.5 69.5\n\
         -35000000000000000000000000000000 34000000000000000000000000000000\n\
         160 -97 0 70 71\n"
    );
    assert_eq!(run.status, 0);
}

#[test]
fn a_long_literal_of_constants_builds_in_seconds() {
    // T256 (D241): LLVM took about 2 ms per element of a literal of
    // constants, scheduling a store of each (4,000 ints: 8 seconds, so
    // these 20,000 about 40); a table of read-only data takes a fraction
    // of a second in both builds. The limit is for the cost per element to
    // fail, not for a slow machine to.
    let items = (0..20_000)
        .map(|i| (i * 7 - 50_000).to_string())
        .collect::<Vec<_>>()
        .join(", ");
    let dir = workdir("long-constant-literal-time");
    let file = dir.join("long-constant-literal-time.hex");
    let source = format!(
        "let table = () => [{items}]\n\
         pub let main = (_args: array<string>): result<unit, Error.t> => {{\n  \
         let xs = table()\n  Console.log(`${{xs->Array.length}} ${{xs->Array.unsafeGet(19999)}}`)\n  Ok()\n}}\n"
    );
    std::fs::write(&file, source).unwrap();
    // The runtime first, which the first build of the suite makes.
    runtime();
    let started = Instant::now();
    let built = hex_build(&dir, &file);
    let took = started.elapsed();
    let (_, stderr) = text(&built);
    assert!(built.status.success(), "hex build failed:\n{stderr}");
    assert!(
        took < Duration::from_secs(20),
        "{} took {took:?} to build",
        build_name()
    );
    let output = Command::new(dir.join("long-constant-literal-time"))
        .env("HEX_LEAK_CHECK", "1")
        .output()
        .expect("the program runs");
    assert_eq!(text(&output).0, "20000 89993\n");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn fib_runs() {
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/m1");
    let dir = workdir("fib");
    let run = run_file(&dir, &examples.join("fib.hex"), &[]);
    assert_eq!(
        run.stdout,
        "fib(20) = 6765\nfibFast(90) = 2880067194370816120\n"
    );
    assert_eq!(run.status, 0);
}

#[test]
fn errors_runs() {
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/m1");
    let dir = workdir("errors");
    let run = run_file(&dir, &examples.join("errors.hex"), &[]);
    assert_eq!(run.stderr, "");
    assert_eq!(run.stdout, "age: 42\nerror: BadAge(NotANumber(\"abc\"))\n");
    assert_eq!(run.status, 0);
}

#[test]
fn shapes_runs() {
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/m1");
    let dir = workdir("shapes");
    let run = run_file(&dir, &examples.join("shapes.hex"), &[]);
    assert_eq!(run.stderr, "");
    assert_eq!(run.stdout, "total area: 25.141592653589793\n");
    assert_eq!(run.status, 0);
}

#[test]
fn mutation_runs() {
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/m1");
    let dir = workdir("mutation");
    let run = run_file(&dir, &examples.join("mutation.hex"), &[]);
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "total: 10\n[1, 2, 3] [99, 2, 3]\nhome: 1\nsum: 30\n"
    );
    assert_eq!(run.status, 0);
}

#[test]
fn show_and_templates() {
    let run = run(
        "show",
        "let label = (n: int) => `n=${n}`\n\
         pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
         Console.log(42)\n  Console.log(-7i8)\n  Console.log(255u8)\n  \
         Console.log(18446744073709551615u64)\n  \
         Console.log(-170141183460469231731687303715884105727i128 - 1i128)\n  \
         Console.log(1.0)\n  Console.log(0.1 + 0.2)\n  Console.log(1e21)\n  Console.log(-0.0)\n  \
         Console.log(0.0 / 0.0)\n  Console.log(-1.0 / 0.0)\n  Console.log(1.5f32)\n  \
         Console.log(true)\n  Console.log('é')\n  Console.log(())\n  Console.log(\"plain\")\n  \
         let name = \"Hex\"\n  Console.log(`hi ${name}, ${label(3)} and ${'x'}${false}!`)\n  \
         Console.log(``)\n  Console.log(`${1}${2}${3}`)\n  Console.error(404)\n  Ok()\n}\n",
        &[],
    );
    assert_eq!(
        run.stdout,
        "42\n-7\n255\n18446744073709551615\n-170141183460469231731687303715884105728\n\
         1.0\n0.30000000000000004\n1e21\n-0.0\nNaN\n-Infinity\n1.5\ntrue\né\n()\nplain\n\
         hi Hex, n=3 and xfalse!\n\n123\n"
    );
    assert_eq!(run.stderr, "404\n");
    assert_eq!(run.status, 0);
}

#[test]
fn heap_values() {
    // Tuples, records with optional fields and spread, `mut` fields changed
    // with copy-on-write, inline records, and a recursive type a million
    // long, freed without a deep recursion. The leak check finds anything
    // not released.
    let run = run(
        "heap",
        "type address = {mut city: string, zip: int}\n\
         type user = {id: int, mut name: string, mut home: address, age?: int, mut score: i128}\n\
         type box<'a> = {value: 'a, note: string}\n\
         type shape = Circle({radius: float, label: string}) | Square(float) | Empty\n\
         type rec chain = End | Link(int, chain)\n\
         \n\
         let swap = ((a, b): (int, string)) => (b, a)\n\
         let first = ({value}: box<string>) => value\n\
         let ageOf = (u: user) => {\n\
           let Some(n) = u.age else { return -1 }\n\
           n\n\
         }\n\
         let radius = (s: shape) => {\n\
           let Circle({radius, label}) = s else { return 0.0 }\n\
           Console.log(label)\n\
           radius\n\
         }\n\
         let rec build = (n: int, acc: chain) => if n == 0 { acc } else { build(n - 1, Link(n, acc)) }\n\
         let rec sum = (c: chain, total: int) => {\n\
           let Link(n, rest) = c else { return total }\n\
           sum(rest, total + n)\n\
         }\n\
         \n\
         pub let main = (_args: array<string>): result<unit, Error.t> => {\n\
           let (word, n) = swap((7, \"seven\"))\n\
           Console.log(`${word} ${n}`)\n\
           let nested = ((\"a\", ()), 2i128, \"b\")\n\
           let ((inner, _), wide, last) = nested\n\
           Console.log(`${inner}${wide}${last}`)\n\
         \n\
           let home = {city: \"London\", zip: 1}\n\
           let ada = {id: 1, name: \"Ada\", home, score: 10i128}\n\
           let linus = {...ada, id: 2, name: \"Linus\", age: 54}\n\
           let maybe = Some(30)\n\
           let grace = {...ada, age: ?maybe}\n\
           Console.log(`${ageOf(ada)} ${ageOf(linus)} ${ageOf(grace)} ${linus.home.city}`)\n\
         \n\
           let mut u = ada\n\
           u.name = \"Ada L.\"\n\
           u.home.city = \"Paris\"\n\
           u.score = u.score + 1i128\n\
           Console.log(`${ada.name} ${ada.home.city} ${ada.score} / ${u.name} ${u.home.city} ${u.score}`)\n\
           Console.log(`${home.city} ${linus.home.city}`)\n\
         \n\
           let mut counter = {id: 0, name: \"c\", home: {city: \"x\", zip: 0}, score: 0i128}\n\
           for i in 1 to 1000 {\n\
             counter.score = counter.score + 1i128\n\
             counter.home.city = `city ${i}`\n\
           }\n\
           Console.log(`${counter.score} ${counter.home.city}`)\n\
         \n\
           let b = {value: \"boxed\", note: \"n\"}\n\
           Console.log(first(b))\n\
           let shapes = (Circle({radius: 2.0, label: \"circle\"}), Square(1.0), Empty)\n\
           let (c, s, e) = shapes\n\
           Console.log(`${radius(c)} ${radius(s)} ${radius(e)}`)\n\
         \n\
           let long = build(1000000, End)\n\
           Console.log(sum(long, 0))\n\
           Ok()\n\
         }\n",
        &[],
    );
    assert_eq!(
        run.stdout,
        "seven 7\na2b\n-1 54 30 London\nAda London 10 / Ada L. Paris 11\nLondon London\n\
         1000 city 1000\nboxed\ncircle\n2.0 0.0 0.0\n500000500000\n"
    );
    assert_eq!(run.stderr, "");
    assert_eq!(run.status, 0);
}

#[test]
fn mut_fields_and_parameters() {
    // `mut` parameters, `unit` and 128-bit fields, a whole record field
    // replaced, and a copy that keeps an earlier value unchanged.
    let run = run(
        "mutfields",
        "type cell<'a> = {mut value: 'a, mut nothing: unit, tag: string}\n\
         type pt = {mut x: i128, mut y: float}\n\
         let bump = (mut c: cell<int>) => {\n\
           c.value = c.value + 1\n\
           c.nothing = ()\n\
           c\n\
         }\n\
         let move = (mut p: pt) => {\n\
           p.x = p.x * 2i128\n\
           p.y = p.y / 2.0\n\
           p\n\
         }\n\
         pub let main = (_args: array<string>): result<unit, Error.t> => {\n\
           let a = {value: 1, nothing: (), tag: \"a\"}\n\
           let b = bump(a)\n\
           let c = bump(bump(b))\n\
           Console.log(`${a.value} ${b.value} ${c.value} ${c.tag}`)\n\
           let mut d = {value: {x: 1i128, y: 1.0}, nothing: (), tag: \"d\"}\n\
           let before = d\n\
           d.value = move(d.value)\n\
           d.value.x = d.value.x + 1i128\n\
           Console.log(`${before.value.x} ${d.value.x} ${d.value.y}`)\n\
           let mut s = {value: \"s\", nothing: (), tag: \"t\"}\n\
           s.value = `${s.value}!`\n\
           let t = s\n\
           s.value = \"changed\"\n\
           Console.log(`${s.value} ${t.value}`)\n\
           Ok()\n\
         }\n",
        &[],
    );
    assert_eq!(run.stdout, "1 2 4 a\n1 3 0.5\nchanged s!\n");
    assert_eq!(run.stderr, "");
    assert_eq!(run.status, 0);
}

#[test]
fn pattern_matching() {
    // Constructors, tuples, records, literals with strings and floats,
    // ranges, or-patterns, `as`, guards, `let ... else`, and a `switch`
    // in tail position a million calls deep.
    let run = run(
        "patterns",
        "type method = Get | Post | Put | Delete\n\
         type route = Home | UserPage(string) | Write | NotFound\n\
         type shape = Circle({radius: float, label: string}) | Square(float) | Rect(float, float)\n\
         type rec tree = Leaf | Node(tree, int, tree)\n\
         \n\
         let routeName = (r: route) => switch r {\n\
         | Home => \"home\"\n\
         | UserPage(p) => `user ${p}`\n\
         | Write => \"write\"\n\
         | NotFound => \"404\"\n\
         }\n\
         \n\
         let isUser = (p: string) => switch p {\n\
         | \"/users/ada\" | \"/users/linus\" => true\n\
         | _ => false\n\
         }\n\
         \n\
         let route = (m: method, path: string) =>\n\
           switch (m, path) {\n\
           | (Get, \"/\") => Home\n\
           | (Get, p) if isUser(p) => UserPage(p)\n\
           | (Post | Put, _) => Write\n\
           | _ => NotFound\n\
           }\n\
         \n\
         let classify = (c: char) => switch c {\n\
         | 'a'..'z' => \"lower\"\n\
         | 'A'..'Z' => \"upper\"\n\
         | '0'..'9' | '_' => \"digitish\"\n\
         | _ => \"other\"\n\
         }\n\
         \n\
         let size = (n: int) => switch n {\n\
         | 0 => \"zero\"\n\
         | 1..9 => \"small\"\n\
         | -1 => \"minus one\"\n\
         | n if n < 0 => \"negative\"\n\
         | _ => \"large\"\n\
         }\n\
         \n\
         let area = (s: shape) => switch s {\n\
         | Circle({radius, label: \"unit\"}) => radius\n\
         | Circle({radius}) => 3.0 * radius * radius\n\
         | Square(w) => w * w\n\
         | Rect(w, h) as whole => w * h\n\
         }\n\
         \n\
         let rec total = (t: tree) => switch t {\n\
         | Leaf => 0\n\
         | Node(l, v, r) => total(l) + v + total(r)\n\
         }\n\
         \n\
         let rec count = (n: int, acc: int) => switch n {\n\
         | 0 => acc\n\
         | _ => count(n - 1, acc + 1)\n\
         }\n\
         \n\
         let describe = (o: option<(int, string)>) => switch o {\n\
         | Some((0, s)) => `zero ${s}`\n\
         | Some((n, \"x\")) => `x ${n}`\n\
         | Some(pair) as whole => {\n\
             let (n, s) = pair\n\
             `${n}:${s}`\n\
           }\n\
         | None => \"none\"\n\
         }\n\
         \n\
         let check = (x: result<int, string>) => {\n\
           let Ok(n) = x else { return -1 }\n\
           n\n\
         }\n\
         \n\
         let flag = (b: bool, f: float) => switch (b, f) {\n\
         | (true, 0.0) => \"true zero\"\n\
         | (true, _) => \"true\"\n\
         | (false, -1.5) => \"false minus\"\n\
         | (false, _) => \"false\"\n\
         }\n\
         \n\
         pub let main = (_args: array<string>): result<unit, Error.t> => {\n\
           Console.log(routeName(route(Get, \"/\")))\n\
           Console.log(routeName(route(Get, \"/users/ada\")))\n\
           Console.log(routeName(route(Get, \"/other\")))\n\
           Console.log(routeName(route(Put, \"/x\")))\n\
           Console.log(routeName(route(Delete, \"/x\")))\n\
           Console.log(`${classify('q')} ${classify('Q')} ${classify('5')} ${classify('_')} ${classify('!')}`)\n\
           Console.log(`${size(0)} ${size(5)} ${size(-1)} ${size(-7)} ${size(100)}`)\n\
           Console.log(`${area(Circle({radius: 2.0, label: \"unit\"}))} ${area(Circle({radius: 1.0, label: \"c\"}))} ${area(Square(3.0))} ${area(Rect(2.0, 5.0))}`)\n\
           Console.log(total(Node(Node(Leaf, 1, Leaf), 2, Node(Leaf, 3, Leaf))))\n\
           Console.log(count(1000000, 0))\n\
           Console.log(`${describe(Some((0, \"a\")))} ${describe(Some((5, \"x\")))} ${describe(Some((7, \"y\")))} ${describe(None)}`)\n\
           Console.log(`${check(Ok(3))} ${check(Error(\"no\"))}`)\n\
           Console.log(`${flag(true, -0.0)} ${flag(true, 2.0)} ${flag(false, -1.5)} ${flag(false, 1.0)}`)\n\
           let mut hits = 0\n\
           for i in 1 to 20 {\n\
             switch i % 3 {\n\
             | 0 => hits = hits + 1\n\
             | _ => continue\n\
             }\n\
           }\n\
           Console.log(hits)\n\
           Ok()\n\
         }\n",
        &[],
    );
    assert_eq!(
        run.stdout,
        "home\nuser /users/ada\n404\nwrite\n404\nlower upper digitish digitish other\n\
         zero small minus one negative large\n2.0 3.0 9.0 10.0\n6\n1000000\n\
         zero a x 5 7:y none\n3 -1\ntrue zero true false minus false\n6\n"
    );
    assert_eq!(run.stderr, "");
    assert_eq!(run.status, 0);
}

#[test]
fn derived_show_eq_and_ord() {
    // Show, Eq and Ord for strings, tuples, records with optional fields,
    // variants with inline records, recursive types, and through a generic
    // function; comparing lists a million long needs no stack (§8, D6, D12).
    let run = run(
        "derived",
        r#"type color = Red | Green | Blue
type shape = Circle({radius: float, label: string}) | Square(float) | Rect(float, float)
type rec tree = Leaf | Node(tree, int, tree)
type user = {id: int, name: string, age?: int, tags: (string, char)}
type rec list = Nil | Cons(int, list)

let rec build = (n: int, acc: list) => switch n {
| 0 => acc
| _ => build(n - 1, Cons(n, acc))
}

let max = (a: 'a, b: 'a): 'a where 'a: Ord => if a > b { a } else { b }

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(Red)
  Console.log(Some("empty"))
  Console.log(Circle({radius: 1.0, label: "say \"hi\"\n"}))
  Console.log(Rect(2.0, 0.5))
  Console.log(Node(Leaf, 1, Node(Leaf, 2, Leaf)))
  let ada = {id: 1, name: "Ada", tags: ("x", '\'')}
  Console.log(ada)
  Console.log({...ada, age: 36})
  Console.log((1, "a", 'c', true, ()))
  Console.log(Ok())
  Console.log(Error(3))
  Console.log(Some(Some(-0.0)))
  Console.log((0.0 / 0.0, 255u8, -5i16, 7i128))
  Console.log(`shape: ${Square(2.0)}, ${"plain"}`)
  Console.log(`${"abc" == "abc"} ${"abc" != "abd"} ${Red == Red} ${Red == Blue}`)
  Console.log(`${ada == {...ada, id: 1}} ${ada == {...ada, age: 1}} ${Some(0.0 / 0.0) == Some(0.0 / 0.0)} ${(0.0, 1) == (-0.0, 1)}`)
  let c = Circle({radius: 1.0, label: "x"})
  Console.log(`${c == Circle({radius: 1.0, label: "x"})} ${c == Circle({radius: 1.0, label: "y"})} ${Square(1.0) != Rect(1.0, 1.0)}`)
  Console.log(`${Red < Green} ${Blue >= Green} ${"apple" < "banana"} ${"b" > "abc"} ${"" < "a"}`)
  Console.log(`${compare(1, 2)} ${compare(2, 2)} ${compare(3, 2)} ${compare(0.0 / 0.0, 1.0 / 0.0)} ${compare("b", "a")}`)
  let ok: result<int, string> = Ok(1)
  Console.log(`${compare((1, "b"), (1, "a"))} ${compare(None, Some(0))} ${compare(ok, Error("x"))} ${compare(ada, {...ada, age: 1})}`)
  Console.log(`${max("pear", "apple")} ${max(Square(2.0), Circle({radius: 9.0, label: ""}))}`)
  Console.log(`${compare(Node(Leaf, 1, Leaf), Node(Leaf, 2, Leaf))} ${Node(Leaf, 1, Leaf) <= Node(Leaf, 1, Leaf)}`)
  let long = build(1000000, Nil)
  Console.log(`${long == build(1000000, Nil)} ${compare(long, build(999999, Nil))}`)
  Ok()
}
"#,
        &[],
    );
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        r#"Red
Some("empty")
Circle({radius: 1.0, label: "say \"hi\"\n"})
Rect(2.0, 0.5)
Node(Leaf, 1, Node(Leaf, 2, Leaf))
{id: 1, name: "Ada", age: None, tags: ("x", '\'')}
{id: 1, name: "Ada", age: Some(36), tags: ("x", '\'')}
(1, "a", 'c', true, ())
Ok()
Error(3)
Some(Some(-0.0))
(NaN, 255, -5, 7)
shape: Square(2.0), plain
true true true false
true false true true
true false true
true true true true true
-1 0 1 1 1
1 -1 -1 -1
pear Square(2.0)
-1 true
true 1
"#
    );
    assert_eq!(run.status, 0);
}

#[test]
fn arrays() {
    // Literals, indexing, `for`, copy-on-write through `let mut`, fields,
    // nested arrays and `mut` parameters, `Array.push` (D9), patterns with
    // slices, and Show, Eq and Ord (§7).
    let run = run(
        "arrays",
        r#"type user = {name: string, mut tags: array<string>}

let rec sum = (xs: array<int>) => switch xs {
| [] => 0
| [x, ...rest] => x + sum(rest)
}

let describe = (xs: array<string>) => switch xs {
| [] => "empty"
| [one] => `one ${one}`
| [a, b] => `two ${a} ${b}`
| [first, ..._] => `many from ${first}`
}

let normalize = (mut v: array<float>) => {
  for i in 0 to Array.length(v) - 1 { v[i] = v->Array.unsafeGet(i) * 2.0 }
  v
}

pub let main = (args: array<string>): result<unit, Error.t> => {
  let mut total = 0
  for x in [1, 2, 3, 4] { total = total + x }
  Console.log(`total: ${total}`)
  let original = [1, 2, 3]
  let mut copy = original
  copy[0] = 99
  Console.log(`${original} ${copy}`)
  Console.log(sum([5, 6, 7]))
  Console.log(`${describe([])} | ${describe(["a"])} | ${describe(["a", "b"])} | ${describe(["x", "y", "z"])}`)
  let mut u = {name: "ada", tags: ["x"]}
  let before = u
  u.tags->Array.push("admin")
  u.tags[0] = "first"
  Console.log(`${before} ${u}`)
  let mut grid = [[1, 2], [3, 4]]
  let old = grid
  grid[1][0] = 30
  Console.log(`${old} ${grid} ${grid == old} ${compare(grid, old)} ${[1, 2] < [1, 2, 0]} ${["b"] > ["a", "z"]}`)
  let buf = [1.0, 2.5]
  let doubled = normalize(buf)
  Console.log(`${buf} ${doubled}`)
  let mut many = []
  for i in 1 to 10 { many->Array.push(i * i) }
  Console.log(`${many} ${Array.length(many)} ${Array.length(args)}`)
  Console.log([Some('a'), None])
  Console.log([(), ()])
  let bytes = [1u8, 255u8]
  Console.log(`${bytes} ${bytes->Array.unsafeGet(1)}`)
  Ok()
}
"#,
        &[],
    );
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        r#"total: 10
[1, 2, 3] [99, 2, 3]
18
empty | one a | two a b | many from x
{name: "ada", tags: ["x"]} {name: "ada", tags: ["first", "admin"]}
[[1, 2], [3, 4]] [[1, 2], [30, 4]] false 1 true true
[1.0, 2.5] [2.0, 5.0]
[1, 4, 9, 16, 25, 36, 49, 64, 81, 100] 10 0
[Some('a'), None]
[(), ()]
[1, 255] 255
"#
    );
    assert_eq!(run.status, 0);
}

#[test]
fn slices_walk_long_arrays() {
    // A million slices of one buffer, each in a tail call; changing the
    // array after copies it once.
    let run = run(
        "slices",
        r#"let rec count = (xs: array<string>, acc: int) => switch xs {
| [] => acc
| [_, ...rest] => count(rest, acc + 1)
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let mut many = []
  for i in 1 to 1000000 { many->Array.push(`${i}`) }
  Console.log(count(many, 0))
  let copy = many
  many[0] = "zero"
  Console.log(`${many->Array.unsafeGet(0)} ${copy->Array.unsafeGet(0)} ${many == copy} ${compare(copy, many)}`)
  Ok()
}
"#,
        &[],
    );
    assert_eq!(run.stderr, "");
    assert_eq!(run.stdout, "1000000\nzero 1 false -1\n");
    assert_eq!(run.status, 0);
}

#[test]
fn arrays_change_in_place_only_when_unique() {
    // T248: the test that makes an array unique before a write or a push
    // is compiled inline, and in a release build done once per loop; a
    // push with room left is inline too; `slice` and `concat` copy in one
    // step. An array that another name, a slice, an arena or a `Shared`
    // value also holds is still copied first, in a loop too, and the leak
    // check finds nothing.
    let run = run(
        "inplace",
        r#"type point = {mut x: int, mut y: int}

let bump = (mut xs: array<int>) => {
  for i in 0 to Array.length(xs) - 1 { xs[i] = xs->Array.unsafeGet(i) + 1 }
  xs
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  // Two names, then a write and a push: the other keeps its elements.
  let mut xs = [1, 2, 3]
  let ys = xs
  xs[0] = 10
  xs->Array.push(4)
  Console.log(`${xs} ${ys}`)
  // In a loop: the first write copies, the others change the copy, and
  // an alias taken inside the loop is copied from again.
  let mut zs = Array.make(4, 0)
  let start = zs
  let mut seen = []
  for i in 0 to 7 {
    zs[i % 4] = i
    zs->Array.push(i)
    if i == 3 { seen->Array.push(zs) }
  }
  Console.log(`${start} ${zs} ${seen}`)
  // Pushed past the capacity, with the other name still there.
  let mut grow = [0]
  let _ = grow->Array.pop
  for i in 0 to 9 {
    let before = grow
    grow->Array.push(i)
    if Array.length(before) + 1 != Array.length(grow) { Console.log("wrong") }
  }
  Console.log(grow)
  // A slice of another array's buffer: written, it is copied.
  let all = [1, 2, 3, 4, 5]
  let mut rest = switch all {
  | [_, ...rest] => rest
  | [] => []
  }
  rest[0] = 20
  rest->Array.push(6)
  Console.log(`${all} ${rest}`)
  // Records and strings as elements, and nested arrays.
  let mut ps = [{x: 1, y: 2}, {x: 3, y: 4}]
  let qs = ps
  for i in 0 to 3 { ps[i % 2].y = i }
  ps->Array.push({x: 5, y: 6})
  Console.log(`${ps} ${qs}`)
  let mut words = ["a"]
  let other = words
  for i in 0 to 4 { words->Array.push(`w${i}`) }
  Console.log(`${words} ${other}`)
  let mut g = [[0, 0], [0, 0]]
  let h = g
  for i in 0 to 3 { g[i % 2][i / 2] = i }
  Console.log(`${g} ${h}`)
  // A `mut` parameter and its caller's array.
  let base = [1, 2]
  Console.log(`${bump(base)} ${base}`)
  // In an arena: the older array is copied in before it changes.
  let mut old = [1, 2, 3]
  let kept = Arena.scope(() => {
    let mut mine = old
    mine[0] = 100
    for i in 0 to 9 { mine->Array.push(i) }
    mine
  })
  old[1] = 200
  Console.log(`${old} ${kept}`)
  // In a `Shared`: the stored array is not changed by a write outside.
  let cell = Shared.make([1, 2])
  let mut got = cell->Shared.get
  got[0] = 50
  got->Array.push(3)
  let _ = cell->Shared.update(a => {
    let mut b = a
    b->Array.push(9)
    b[0] = 7
    b
  })
  Console.log(`${got} ${cell->Shared.get}`)
  // Across tasks: each changes its own.
  let shared = [0, 0, 0]
  let (a, b) = Task.both(() => {
    let mut mine = shared
    for i in 0 to 99 { mine[i % 3] = mine->Array.unsafeGet(i % 3) + 1 }
    mine->Array.push(1)
    mine
  }, () => {
    let mut mine = shared
    for i in 0 to 99 { mine->Array.push(i) }
    Array.length(mine)
  })
  Console.log(`${a} ${b} ${shared}`)
  // A loop inside one that keeps what the inner one changed, and a loop
  // that never runs.
  let mut m = [0, 0]
  let mut snaps = []
  for r in 0 to 2 {
    for i in 0 to 1 { m[i] = m->Array.unsafeGet(i) + r }
    snaps->Array.push(m)
  }
  let frozen = m
  for i in 0 to -1 { m[i] = 9 }
  Console.log(`${m} ${snaps} ${frozen}`)
  // slice and concat.
  let base2 = [1, 2, 3, 4, 5]
  let mut part = base2->Array.slice(1, 4)
  part[0] = 0
  let both = Array.concat(part, base2)
  Console.log(`${base2} ${part} ${both} ${base2->Array.slice(-2, 99)} ${base2->Array.slice(3, 1)}`)
  let strs = ["x", "y", "z"]
  let joined = Array.concat(strs->Array.slice(1, 3), strs)
  Console.log(`${joined} ${Array.concat([], [])} ${Array.concat([[1]], [[2], []])}`)
  Ok()
}
"#,
        &[],
    );
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        r#"[10, 2, 3, 4] [1, 2, 3]
[0, 0, 0, 0] [4, 5, 6, 7, 0, 1, 2, 3, 4, 5, 6, 7] [[0, 1, 2, 3, 0, 1, 2, 3]]
[0, 1, 2, 3, 4, 5, 6, 7, 8, 9]
[1, 2, 3, 4, 5] [20, 3, 4, 5, 6]
[{x: 1, y: 2}, {x: 3, y: 3}, {x: 5, y: 6}] [{x: 1, y: 2}, {x: 3, y: 4}]
["a", "w0", "w1", "w2", "w3", "w4"] ["a"]
[[0, 2], [1, 3]] [[0, 0], [0, 0]]
[2, 3] [1, 2]
[1, 200, 3] [100, 2, 3, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9]
[50, 2, 3] [7, 2, 9]
[34, 33, 33, 1] 103 [0, 0, 0]
[3, 3] [[0, 0], [1, 1], [3, 3]] [3, 3]
[1, 2, 3, 4, 5] [0, 3, 4] [0, 3, 4, 1, 2, 3, 4, 5] [4, 5] []
["y", "z", "x", "y", "z"] [] [[1], [2], []]
"#
    );
    assert_eq!(run.status, 0);
}

#[test]
fn element_fields_are_read_and_changed_without_counting() {
    // T258: `xs[i].f` read only borrows the element, and `xs[i].f = v`
    // takes the record out of the array without a count of its own. A
    // record also held outside the array, an element read as a value and
    // kept, an array in an arena, in a `Shared` and in two tasks still
    // keep their values, and the leak check finds nothing.
    let source = r#"type point = {id: int, mut x: int, mut y: int}
type box = {mut name: string, mut items: array<point>}

let update = (mut xs: array<point>): array<point> => {
  for i in 0 to Array.length(xs) - 1 { xs[i].y = (xs->Array.unsafeGet(i).y + xs->Array.unsafeGet(i).x) % 1000 }
  xs
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let mut xs = [{id: 0, x: 1, y: 2}, {id: 1, x: 3, y: 4}, {id: 2, x: 5, y: 6}]
  // Held outside the array: `p` keeps its `y`.
  let p = xs->Array.unsafeGet(1)
  xs[1].y = 1
  Console.log(`${p.y} ${xs->Array.unsafeGet(1).y}`)
  // A field read, then the array changed, then the value used.
  let before = xs->Array.unsafeGet(0).y
  xs[0].y = before + 100
  xs->Array.push({id: 3, x: 0, y: 0})
  Console.log(`${before} ${xs->Array.unsafeGet(0).y} ${Array.length(xs)}`)
  // An element read as a value and kept, then changed in the array.
  let mut kept = []
  for i in 0 to Array.length(xs) - 1 {
    let q = xs->Array.unsafeGet(i)
    kept->Array.push(q)
    xs[i].y = xs->Array.unsafeGet(i).y + q.x
  }
  Console.log(`${kept} ${xs}`)
  // Read and written in one statement, many times, with a copy taken.
  let copy = xs
  let mut ys = update(update(xs))
  Console.log(`${copy} ${ys}`)
  // A record in a record in an array, and an array in a record.
  let mut boxes = [{name: "a", items: [{id: 9, x: 1, y: 1}]}]
  let b0 = boxes->Array.unsafeGet(0)
  boxes[0].items[0].y = boxes->Array.unsafeGet(0).items->Array.unsafeGet(0).y + boxes->Array.unsafeGet(0).items->Array.unsafeGet(0).x + 40
  boxes[0].name = `${boxes->Array.unsafeGet(0).name}!`
  Console.log(`${boxes} ${b0}`)
  // In an arena: the older array is copied in before it changes.
  let mut old = [{id: 0, x: 1, y: 2}]
  let made = Arena.scope(() => {
    let mut mine = old
    for _ in 1 to 3 { mine[0].y = mine->Array.unsafeGet(0).y + mine->Array.unsafeGet(0).x }
    mine
  })
  old[0].x = 7
  Console.log(`${old} ${made}`)
  // In a `Shared`: a write outside does not reach the stored array.
  let cell = Shared.make([{id: 0, x: 1, y: 2}])
  let mut got = cell->Shared.get
  got[0].y = 50
  let _ = cell->Shared.update(a => {
    let mut b = a
    b[0].y = b->Array.unsafeGet(0).y + b->Array.unsafeGet(0).x
    b
  })
  Console.log(`${got} ${cell->Shared.get}`)
  // Across tasks: each changes its own.
  let start = [{id: 0, x: 1, y: 0}, {id: 1, x: 2, y: 0}]
  let (l, r) = Task.both(() => update(start), () => {
    let mut mine = start
    for i in 0 to 99 { mine[i % 2].y = mine->Array.unsafeGet(i % 2).y + 1 }
    mine
  })
  Console.log(`${l} ${r} ${start}`)
  ys[0].y = 0
  Console.log(ys->Array.unsafeGet(0))
  Ok()
}
"#;
    let run = run("elemfields", source, &[]);
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        r#"4 1
2 102 4
[{id: 0, x: 1, y: 102}, {id: 1, x: 3, y: 1}, {id: 2, x: 5, y: 6}, {id: 3, x: 0, y: 0}] [{id: 0, x: 1, y: 103}, {id: 1, x: 3, y: 4}, {id: 2, x: 5, y: 11}, {id: 3, x: 0, y: 0}]
[{id: 0, x: 1, y: 103}, {id: 1, x: 3, y: 4}, {id: 2, x: 5, y: 11}, {id: 3, x: 0, y: 0}] [{id: 0, x: 1, y: 105}, {id: 1, x: 3, y: 10}, {id: 2, x: 5, y: 21}, {id: 3, x: 0, y: 0}]
[{name: "a!", items: [{id: 9, x: 1, y: 42}]}] {name: "a", items: [{id: 9, x: 1, y: 1}]}
[{id: 0, x: 7, y: 2}] [{id: 0, x: 1, y: 5}]
[{id: 0, x: 1, y: 50}] [{id: 0, x: 1, y: 3}]
[{id: 0, x: 1, y: 1}, {id: 1, x: 2, y: 2}] [{id: 0, x: 1, y: 50}, {id: 1, x: 2, y: 50}] [{id: 0, x: 1, y: 0}, {id: 1, x: 2, y: 0}]
{id: 0, x: 1, y: 0}
"#
    );
    assert_eq!(run.status, 0);
}

#[test]
fn small_returned_values_come_back_without_objects() {
    // T249 (D309): a function that returns a constructor with up to four
    // fields gives back its tag and fields as values, from a copy, to a
    // caller that only reads them; one kept whole (stored, shown, passed
    // on) or with five fields still gets an object. Tuples, records,
    // variants, `option<int>`, `result` through `?` and `let ... else`,
    // generics, closures, tail calls a million deep, and tasks give the
    // same values in both builds, and the leak check finds nothing.
    let source = r#"type point = {x: int, y: float}
type shape = Circle(float) | Rect(int, int) | Named(string, int) | Empty
type big = Big(int, int, int, int, int)
type err = Small(int) | Text(string)

let pair = (a: int, s: string): (int, string) => (a * 2, `${s}!`)
let make = (n: int): point => {x: n, y: Int.toFloat(n) / 2.0}
let shapeOf = (n: int): shape =>
  switch n % 4 { | 0 => Circle(Int.toFloat(n)) | 1 => Rect(n, n + 1) | 2 => Named(`n${n}`, n) | _ => Empty }
let area = (s: shape): string =>
  switch s {
  | Circle(r) => Float.toString(r)
  | Rect(w, h) => Int.toString(w * h)
  | Named(name, k) => `${name}:${k}`
  | Empty => "empty"
  }
let half = (n: int): option<int> => if n % 2 == 0 { Some(n / 2) } else { None }
let parse = (s: string): result<int, err> =>
  switch Int.parse(s) { | Some(n) => Ok(n) | None => Error(Text(s)) }
let checked = (n: int): result<int, err> => if n > 100 { Error(Small(n)) } else { Ok(n) }
let both = (a: string, b: string): result<int, err> => {
  let x = parse(a)?
  let y = checked(parse(b)?)?
  Ok(x + y)
}
let firstHalf = (xs: array<int>): option<int> => {
  let Some(x) = xs->Array.at(0) else { return None }
  let Some(h) = half(x) else { return Some(-1) }
  Some(h)
}
// Deep tail recursion: each round returns what the next one does.
let rec count = (n: int, acc: int): result<int, err> =>
  if n == 0 { Ok(acc) } else if acc < 0 { Error(Small(n)) } else { count(n - 1, acc + 1) }
let rec find = (n: int, target: int): option<(int, string)> =>
  if n == 0 { None } else if n == target { Some((n, "found")) } else { find(n - 1, target) }
let swap = (p: ('a, 'b)): ('b, 'a) => {
  let (a, b) = p
  (b, a)
}
let wrap = (x: 'a): option<'a> => Some(x)
let five = (n: int): big => Big(n, n + 1, n + 2, n + 3, n + 4)
let keep = (s: string): result<string, err> => Ok(s)

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let (n, s) = pair(21, "hi")
  Console.log(`${n} ${s}`)
  let p = make(3)
  Console.log(`${p.x} ${p.y} ${make(4)}`)
  let mut out = []
  for i in 0 to 7 { out->Array.push(area(shapeOf(i))) }
  Console.log(out->Array.join(","))
  // Kept whole: stored in an array, so the original is still called.
  let shapes = [shapeOf(1), shapeOf(2)]
  Console.log(`${shapes}`)
  let mut total = 0
  for i in 0 to 9 { switch half(i) { | Some(h) => total = total + h | None => () } }
  Console.log(Int.toString(total))
  Console.log(`${both("1", "2")} ${both("x", "2")} ${both("1", "200")} ${both("1", "y")}`)
  Console.log(`${firstHalf([4])} ${firstHalf([3])} ${firstHalf([])}`)
  Console.log(`${count(1000000, 0)} ${find(1000000, 3)} ${find(10, 11)}`)
  // Read by `switch` only, so the copies are called, tail calls and all.
  let text = (r: result<int, err>): string =>
    switch r { | Ok(n) => `ok ${n}` | Error(Small(n)) => `small ${n}` | Error(Text(t)) => `text ${t}` }
  let viaSwitch = switch count(1000000, 0) { | Ok(n) => n | Error(_) => -1 }
  let found = switch find(1000000, 3) { | Some((at, what)) => `${at} ${what}` | None => "none" }
  let missing = switch find(1000, 1001) { | Some(_) => "some" | None => "none" }
  let sum = switch both("5", "6") { | Ok(n) => n | Error(_) => -1 }
  let bad = switch both("5", "600") { | Ok(_) => "ok" | Error(Small(n)) => `small ${n}` | Error(Text(t)) => t }
  let fh = switch firstHalf([10, 1]) { | Some(h) => h | None => 0 }
  let kk = switch keep("kept") { | Ok(t) => t | Error(_) => "" }
  Console.log(`${viaSwitch} ${found} ${missing} ${sum} ${bad} ${fh} ${kk} ${text(both("x", "1"))}`)
  let (b, a) = swap((1, "one"))
  let (c, d) = swap(("two", 2.5))
  Console.log(`${b} ${a} ${c} ${d} ${wrap("w")} ${wrap(7)}`)
  let Big(v, _, _, _, w) = five(1)
  Console.log(`${v} ${w}`)
  // Closures: called where they are, and through a value.
  let k = 10
  let addK = (x: int): option<int> => if x > 0 { Some(x + k) } else { None }
  let f = if k > 5 { half } else { addK }
  Console.log(`${addK(1)} ${addK(-1)} ${f(8)} ${[1, 2, 3]->Array.map(half)}`)
  let kept = keep(`k${k}`)
  Console.log(`${kept}`)
  // In tasks.
  let (l, r) = Task.both(() => both("3", "4"), () => count(1000, 1))
  Console.log(`${l} ${r}`)
  let made = Task.both(() => pair(1, "a"), () => make(5))
  let ((m1, m2), mp) = made
  Console.log(`${m1} ${m2} ${mp.x}`)
  Ok()
}
"#;
    let run = run("smallreturns", source, &[]);
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        r#"42 hi!
3 1.5 {x: 4, y: 2.0}
0.0,2,n2:2,empty,4.0,30,n6:6,empty
[Rect(1, 2), Named("n2", 2)]
10
Ok(3) Error(Text("x")) Error(Small(200)) Error(Text("y"))
Some(2) Some(-1) None
Ok(1000000) Some((3, "found")) None
1000000 3 found none 11 small 600 5 kept text x
one 1 2.5 two Some("w") Some(7)
1 5
Some(11) None Some(4) [None, Some(1), None]
Ok("k10")
Ok(7) Ok(1001)
2 a! 5
"#
    );
    assert_eq!(run.status, 0);
}

#[test]
fn indexing_outside_an_array_panics() {
    let message = "index 3 out of bounds for array of length 3";
    panics(
        "index_past",
        "  let xs = [1, 2, 3]\n  let _ = xs->Array.unsafeGet(3)",
        message,
        11,
    );
    let message = "index -1 out of bounds for array of length 0";
    panics(
        "index_negative",
        "  let mut xs: array<int> = []\n  xs[-1] = 5",
        message,
        3,
    );
}

#[test]
fn indexing_outside_an_array_is_none() {
    // D343: a read is `None` outside the array. A negative index is
    // outside it, not from the end (`Array.at` counts that way).
    let source = "\
pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log([1, 2, 3][3])
  Console.log([1, 2][-1])
  Console.log([10, 20][1])
  Ok()
}
";
    let run = run("index_none", source, &[]);
    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(run.stdout, "None\nNone\nSome(20)\n");
}

#[test]
fn closures_and_function_values() {
    // Closures with captured values, named functions and constructors as
    // values, a local `let rec`, a generic local function, and closures
    // that change `let mut` variables on the spot (§5, D10).
    let run = run(
        "closures",
        r#"type shape = Circle({radius: float}) | Square(float)

let area = (s: shape): float => switch s {
| Circle({radius}) => 3.0 * radius * radius
| Square(side) => side * side
}

let map = (xs: array<'a>, f: 'a => 'b): array<'b> => {
  let mut out = []
  for x in xs { out->Array.push(f(x)) }
  out
}

let each = (xs: array<'a>, f: 'a => unit) => {
  for x in xs { f(x) }
}

let rec fold = (xs: array<'a>, acc: 'b, f: ('b, 'a) => 'b): 'b => switch xs {
| [] => acc
| [x, ...rest] => fold(rest, f(acc, x), f)
}

let adder = (n: int) => (x: int) => x + n

let twice = (f: int => int) => x => f(f(x))

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let shapes = [Circle({radius: 1.0}), Square(4.0)]
  Console.log(map(shapes, area))
  let total = fold(map(shapes, area), 0.0, (a, b) => a + b)
  Console.log(`total area: ${total}`)
  let add3 = adder(3)
  Console.log(`${add3(4)} ${twice(add3)(10)} ${twice(x => x * x)(3)}`)
  Console.log(map([1.0, 2.0], Square))
  Console.log(map(["a", "b"], Some))
  let prefix = "item"
  let label = (i: int) => `${prefix} ${i}`
  Console.log(map([1, 2], label))
  let mut sum = 0
  each([10, 20], x => sum = sum + x)
  Console.log(`sum: ${sum}`)
  let mut names = []
  each(["x", "y"], n => names->Array.push(n))
  Console.log(names)
  let rec countdown = (n: int): array<int> => if n == 0 { [] } else {
    let mut rest = countdown(n - 1)
    rest->Array.push(n)
    rest
  }
  Console.log(countdown(3))
  let pair = x => (x, x)
  Console.log(`${pair(1)} ${pair("a")}`)
  let f = area
  Console.log(f(Square(2.0)))
  Console.log(area)
  Ok()
}
"#,
        &[],
    );
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        r#"[3.0, 16.0]
total area: 19.0
7 16 81
[Square(1.0), Square(2.0)]
[Some("a"), Some("b")]
["item 1", "item 2"]
sum: 30
["x", "y"]
[1, 2, 3]
(1, 1) ("a", "a")
4.0
<function>
"#
    );
    assert_eq!(run.status, 0);
}

#[test]
fn no_show_and_no_eq() {
    // T102: `@noShow` prints `<hidden>`, including inside another value,
    // and an `impl Show` replaces that. `@noEq` removes comparison unless
    // an `impl Eq` gives it back. An `opaque` alias of a string stays hidden.
    let run = run(
        "opt-out",
        r#"@noShow
type secret = {value: string}

@noShow
opaque type apiKey = string

type token = {text: string}

impl Show for token = {
  let show = t => `token ${t.text}`
}

@noShow
type hiddenToken = {text: string}

@noShow
type labeled = {text: string}

impl Show for labeled = {
  let show = t => `labeled ${t.text}`
}

type holder = {inner: labeled}

type user = {name: string, password: secret}

type wrapped = Held(secret) | Empty

@noEq
type money = {cents: int}

impl Eq for money = {
  let equal = (a, b) => a.cents == b.cents
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let s = {value: "p@ss"}
  Console.log(s)
  Console.log(s == s)
  Console.log({name: "ada", password: s})
  Console.log([s, {value: "other"}])
  Console.log((s, 1))
  Console.log(Some(s))
  Console.log(Held(s))
  Console.log(Empty)
  let key: apiKey = "sk-live"
  Console.log(key)
  Console.log(`key ${key}`)
  let plain: token = {text: "abc"}
  Console.log(plain)
  let hidden: hiddenToken = {text: "abc"}
  Console.log(hidden)
  let paid = {cents: 10}
  Console.log(paid == {cents: 10})
  Console.log(paid == {cents: 11})
  Console.log(paid)
  Console.log({value: "a"} == {value: "b"})
  let label: labeled = {text: "abc"}
  Console.log(label)
  Console.log({inner: label})
  Console.log(`see ${label}`)
  Ok()
}
"#,
        &[],
    );
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        r#"<hidden>
true
{name: "ada", password: <hidden>}
[<hidden>, <hidden>]
(<hidden>, 1)
Some(<hidden>)
Held(<hidden>)
Empty
<hidden>
key <hidden>
token abc
<hidden>
true
false
{cents: 10}
false
labeled abc
{inner: labeled abc}
see labeled abc
"#
    );
    assert_eq!(run.status, 0);
}

#[test]
fn closures_sharing_let_mut() {
    // A closure that only reads a variable another one changes copies it
    // (D34); nested closures, `mut` parameters, closures in records, and a
    // million closures each calling the next in tail position.
    let run = run(
        "shared",
        r#"type ops = {name: string, run: int => int}

let each = (xs: array<'a>, f: 'a => unit) => {
  for x in xs { f(x) }
}

let rec go = (n: int, k: int => int): int => if n == 0 { k(0) } else { go(n - 1, x => k(x + 1)) }

let count = (mut n: int) => {
  each([1, 2], x => n = n + x)
  n
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let mut n = 1
  let before = () => n
  each([5], x => n = n + x)
  Console.log(`${before()} ${n}`)
  let mut total = 0
  each([1, 2], x => each([10, 100], y => total = total + x * y))
  Console.log(total)
  Console.log(count(10))
  let r = {name: "inc", run: x => x + 1}
  Console.log(`${r.run(41)} ${r}`)
  Console.log(go(1000000, x => x))
  let mut u = ()
  each([1], _ => u = ())
  Console.log(u)
  let mut c = {name: "c", run: x => x}
  each([1], _ => c = {...c, name: "d"})
  Console.log(c.name)
  Ok()
}
"#,
        &[],
    );
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "1 6\n330\n13\n42 {name: \"inc\", run: <function>}\n1000000\n()\nd\n"
    );
    assert_eq!(run.status, 0);
}

#[test]
fn labels_defaults_and_partial_application() {
    // Labeled arguments in any order, defaults and `=?`, `...` and `_`
    // on functions, closures, constructors and the stdlib, labels given in
    // another order than declared, a recursive function with a default in
    // tail position, and a `mut` parameter the caller does not see change.
    let run = run(
        "labels",
        r#"type tag = New | Old

let greet = (~name: string, ~greeting="Hello") => `${greeting}, ${name}`
let dial = (~host: string, ~port: option<int>=?) => {
  let p = switch port { | Some(p) => p | None => 443 }
  `${host}:${p}`
}
let add = (a: int, b: int) => a + b
let box = (x: int, ~label: string, ~suffix="!") => `${label}${x}${suffix}`
let span = (~from: int, ~upto=from + 10) => upto - from
let apply = (name: string, t: tag) => switch t { | New => `new ${name}` | Old => `old ${name}` }
let call = f => f(~b=3, ~a=10)
let rec sum = (~from: int, ~acc=0) => if from == 0 { acc } else { sum(~from=from - 1, ~acc=acc + from) }
let normalize = (mut v: array<int>, ~extra: int) => {
  v[0] = 100
  [extra]->Array.forEach(n => v->Array.push(n))
  v
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let name = "Cy"
  Console.log(`${greet(~name="Ada")} ${greet(~greeting="Hi", ~name="Bob")} ${greet(~name)}`)
  Console.log(`${dial(~host="example.com")} ${dial(~port=8080, ~host="local")}`)
  let add10 = add(10, ...)
  Console.log(add10(5))
  Console.log(["a", "b"]->Array.map(apply(_, New)))
  Console.log("x"->apply(_, Old))
  let labeled = box(4, ...)
  Console.log(`${box(3, ~label="n=")} ${labeled(~label="m=", ~suffix="?")} ${labeled(~label="k=")}`)
  Console.log([1, 2]->Array.map(box(_, ~label="z=")))
  Console.log(`${span(~from=5)} ${span(~upto=7, ~from=5)}`)
  let g = greet
  Console.log(g(~name="Dee"))
  Console.log(call((~a: int, ~b: int) => a - b))
  Console.log(sum(~from=1000000))
  let some = Some(_)
  let log = Console.log(_)
  log(some("hole"))
  let join = Array.join(_, "-")
  Console.log(join(["p", "q"]))
  let later = greet(...)
  Console.log(later(~name="Eve"))
  let orig = [1, 2, 3]
  let changed = normalize(orig, ~extra=7)
  Console.log(`${orig} ${changed}`)
  Ok()
}
"#,
        &[],
    );
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "Hello, Ada Hi, Bob Hello, Cy\n\
         example.com:443 local:8080\n\
         15\n\
         [\"new a\", \"new b\"]\n\
         old x\n\
         n=3! m=4? k=4!\n\
         [\"z=1!\", \"z=2!\"]\n\
         10 2\n\
         Hello, Dee\n\
         7\n\
         500000500000\n\
         Some(\"hole\")\n\
         p-q\n\
         Hello, Eve\n\
         [1, 2, 3] [100, 2, 3, 7]\n"
    );
    assert_eq!(run.status, 0);
}

#[test]
fn stdlib_bodies_and_values() {
    // Stdlib functions written in Hex, compiled with the program, and
    // stdlib functions of any kind used as values (T46).
    let run = run(
        "stdlib",
        r#"pub let main = (args: array<string>): result<unit, Error.t> => {
  ["a", "b"]->Array.forEach(Console.log)
  Console.log(Array.map([1, 2, 3], Int.toFloat))
  Console.log(Array.map([[1], [2, 3]], Array.length))
  let words = Array.map(["x", "yz"], w => `<${w}>`)
  Console.log(Array.join(words, ", "))
  Console.log(Array.map(words, String.length))
  let cmp = compare
  Console.log(cmp(2, 1))
  Console.log(Array.reduce([1, 2, 3], 0, (a, b) => a + b))
  Ok()
}
"#,
        &[],
    );
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "a\nb\n[1.0, 2.0, 3.0]\n[1, 2]\n<x>, <yz>\n[3, 4]\n1\n6\n"
    );
    assert_eq!(run.status, 0);
}

#[test]
fn int_float_and_string() {
    // The M1 functions of `Int`, `Float` and `String` (D12, D13).
    let run = run(
        "numbers_strings",
        r#"pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log([Int.parse("42"), Int.parse("-7"), Int.parse("+3"), Int.parse(""), Int.parse("1_000"), Int.parse("9223372036854775808")])
  Console.log(`${Int.toFloat(3)} ${Int.checkedAdd(1, 2)} ${Int.checkedAdd(9223372036854775807, 1)} ${Int.checkedAdd(-9223372036854775807, -1)} ${Int.checkedAdd(-9223372036854775807, -2)}`)
  Console.log((Int.checkedPow(2, 3), Int.checkedPow(2, -1), Int.checkedAbs(-3), Int.checkedAbs(Int.minValue), Int.checkedShiftLeft(3, 1), Int.checkedShiftLeft(1, -1), Int.checkedShiftRight(8, 1), Int.checkedShiftRight(1, 64)))
  Console.log(`${Math.pi} ${Float.nan} ${Math.sqrt(2.0)} ${Float.isNaN(Float.nan)} ${Float.isNaN(1.0)}`)
  Console.log(`${Float.ieeeEqual(Float.nan, Float.nan)} ${Float.nan == Float.nan} ${Float.ieeeEqual(0.0, -0.0)}`)
  Console.log([Float.parse("1.5"), Float.parse("-2e3"), Float.parse("Infinity"), Float.parse("inf"), Float.parse("x")])
  let s = "  héllo, wörld  "
  Console.log(`[${String.trim(s)}] ${String.length("héllo")} ${s->String.trim->String.length}`)
  Console.log("a,b,,c"->String.split(","))
  Console.log("héllo"->String.split(""))
  Console.log(`${"hex.toml"->String.endsWith(".toml")} ${"hex"->String.startsWith("he")} ${"hex"->String.startsWith("hex!")}`)
  Console.log("héllo"->String.chars)
  Console.log(`${"héllo"->String.slice(0, 1)}|${"héllo"->String.slice(1, 3)}|${"héllo"->String.slice(6, 6)}`)
  Console.log(Array.map(["1", "x", "3"], Int.parse(_)))
  Ok()
}
"#,
        &[],
    );
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        r#"[Some(42), Some(-7), Some(3), None, None, None]
3.0 Some(3) None Some(-9223372036854775808) None
(Some(8), None, Some(3), None, Some(6), None, Some(4), None)
3.141592653589793 NaN 1.4142135623730951 true false
false true true
[Some(1.5), Some(-2000.0), Some(Infinity), None, None]
[héllo, wörld] 6 14
["a", "b", "", "c"]
["h", "é", "l", "l", "o"]
true true false
['h', 'é', 'l', 'l', 'o']
Some("h")|Some("é")|Some("")
[Some(1), None, Some(3)]
"#
    );
    assert_eq!(run.status, 0);
}

#[test]
fn strings_like_javascript() {
    // T151 (D92, D93, D344): the `String` functions of JS, with byte offsets
    // (D13) and padding counted in characters. `slice` is `option`.
    let run = run(
        "strings",
        r#"pub let main = (_args: array<string>): result<unit, Error.t> => {
  let s = "  héllo, wörld  "
  Console.log((s->String.trimStart, s->String.trimEnd))
  Console.log((s->String.includes("wö"), s->String.includes("x"), s->String.indexOf("l"), s->String.lastIndexOf("l"), s->String.indexOf("x")))
  Console.log(("a-b-c"->String.replace("-", "+"), "a-b-c"->String.replaceAll("-", "+"), "ab"->String.replaceAll("", "."), "$1"->String.replace("1", "$&")))
  Console.log(("straße"->String.toUpperCase, "ΣΑΣ"->String.toLowerCase, "ab"->String.repeat(3), "x"->String.repeat(0)))
  Console.log(("7"->String.padStart(3, "0"), "é"->String.padStart(3, " "), "ab"->String.padEnd(5, "xy"), "long"->String.padStart(2, "0"), "a"->String.padEnd(3, "")))
  Console.log((String.fromCodePoint(0x1F600), String.fromCodePoint(0xD800), String.fromCodePoint(-1)))
  let t = "héllo"
  Console.log((t->String.slice(1, 3), t->String.slice(-3, 6), t->String.slice(0, 99), t->String.slice(4, 2), t->String.slice(-99, 1)))
  Ok()
}
"#,
        &[],
    );
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        r#"("héllo, wörld  ", "  héllo, wörld")
(true, false, Some(5), Some(14), None)
("a+b-c", "a+b+c", ".a.b.", "$$&")
("STRASSE", "σας", "ababab", "")
("007", "  é", "abxyx", "long", "a")
(Some("😀"), None, None)
(Some("é"), Some("llo"), Some("héllo"), Some(""), Some("h"))
"#
    );
    assert_eq!(run.status, 0);
}

#[test]
fn integer_text_and_substrings_at_their_edges() {
    // T254, D344: `Int.toString`, `Int.parse`, `String.indexOf` and `slice`
    // at the ends of their ranges: `Some` on a character boundary, including
    // an empty range. A bound inside a character is `None`
    // (`slicing_inside_a_character_is_none`); `unsafeSlice` panics there.
    let run = run(
        "text_edges",
        r#"pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log((Int.toString(0), Int.toString(-1), Int.toString(7), Int.toString(100), Int.toString(99), Int.toString(1000000)))
  Console.log((Int.toString(Int.maxValue), Int.toString(Int.minValue), U64.toString(U64.maxValue), U128.toString(U128.maxValue)))
  Console.log((I128.toString(I128.minValue), I128.toString(I128.maxValue), I8.toString(I8.minValue), U8.toString(U8.maxValue)))
  Console.log((Int.toString(255, ~radix=16), Int.toString(-255, ~radix=16), Int.toString(Int.minValue, ~radix=2), Int.toString(Int.maxValue, ~radix=36), U64.toString(U64.maxValue, ~radix=16), U128.toString(U128.maxValue, ~radix=36)))
  Console.log((Int.parse("0"), Int.parse("-0"), Int.parse("+0"), Int.parse("007"), Int.parse("9223372036854775807"), Int.parse("-9223372036854775808")))
  Console.log((Int.parse("9223372036854775808"), Int.parse("-9223372036854775809"), Int.parse("99999999999999999999999999"), Int.parse(""), Int.parse("+"), Int.parse("-")))
  Console.log((Int.parse(" 1"), Int.parse("1 "), Int.parse("1.5"), Int.parse("--1"), Int.parse("1e3"), Int.parse("é"), Int.parse("١٢")))
  Console.log((Int.parse("ff", ~radix=16), Int.parse("FF", ~radix=16), Int.parse("-zz", ~radix=36), Int.parse("12", ~radix=2), Int.parse("0x10", ~radix=16)))
  Console.log((I8.parse("127"), I8.parse("128"), I8.parse("-128"), I8.parse("-129"), U8.parse("255"), U8.parse("256"), U8.parse("-1"), U8.parse("+5")))
  Console.log((U64.parse("18446744073709551615"), U64.parse("18446744073709551616"), U64.parse("-0"), I64.parse("9223372036854775807")))
  Console.log((U128.parse("340282366920938463463374607431768211455"), U128.parse("340282366920938463463374607431768211456"), I128.parse("-170141183460469231731687303715884105728"), I128.parse("170141183460469231731687303715884105728"), I128.parse("12"), U128.parse("-1")))
  let t = "the quick brown fox"
  Console.log((t->String.slice(4, 9), t->String.slice(0, 3), t->String.slice(4, 5), t->String.slice(-3, 100), t->String.slice(-100, 3), t->String.slice(5, 5), t->String.slice(9, 4), t->String.slice(19, 30), t->String.slice(0, 19)))
  let w = "日本語のテキスト"
  Console.log((w->String.slice(0, 3), w->String.slice(3, 9), w->String.slice(-3, 100), w->String.slice(0, 0), w->String.slice(0, -21), w->String.slice(-24, 6)))
  Console.log(("1234567"->String.slice(0, 7), "12345678"->String.slice(0, 8), "12345678"->String.slice(1, 8), "12345678"->String.slice(0, 7), ""->String.slice(0, 5), ""->String.slice(-2, -1)))
  let hay = `${String.repeat("abcdefghij", 100)}needle${String.repeat("xyz", 10)}`
  Console.log((hay->String.indexOf("needle"), hay->String.indexOf("zzzz"), hay->String.indexOf("j"), hay->String.indexOf("jneedlex"), hay->String.indexOf("xyzxyz"), hay->String.indexOf(""), hay->String.indexOf(hay), hay->String.indexOf(`${hay}x`)))
  Console.log((""->String.indexOf(""), ""->String.indexOf("a"), "a"->String.indexOf("ab"), "日本語のテキスト"->String.indexOf("テ"), "日本語のテキスト"->String.indexOf("本語"), "a😀b😀c"->String.indexOf("😀c"), "héllo, wörld"->String.indexOf("ö")))
  Console.log(("é"->String.slice(0, 1), "é"->String.slice(0, 2)))
  Ok()
}
"#,
        &[],
    );
    assert_eq!(run.stderr, "");
    insta::assert_snapshot!(run.stdout);
    assert_eq!(run.status, 0);
}

#[test]
fn unsafe_slice_inside_a_character_panics_at_the_call() {
    // D344: `slice` is `None` here (`slicing_inside_a_character_is_none`).
    // `unsafeSlice` panics at the call, with the bound already resolved.
    let body =
        |range: &str| format!("  let s = \"héllo\"\n  let _ = s->String.unsafeSlice({range})");
    let message = "slice 0..2 cuts the character at byte 2";
    panics("slice_inside", &body("0, 2"), message, 11);
    // A negative index counts from the end (D92), and may cut one too.
    panics("slice_negative", &body("0, -4"), message, 11);
}

#[test]
fn slicing_inside_a_character_is_none() {
    // D344: a bound that cuts a character is `None`. A bound on a
    // character, and an empty range, are `Some`.
    let source = "\
pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(\"é\"->String.slice(0, 1))
  Console.log(\"é\"->String.slice(0, 2))
  Console.log(\"hello\"->String.slice(1, 3))
  Console.log([1, 2, 3]->Array.with(1, 20))
  Console.log([1, 2, 3]->Array.with(9, 0))
  Console.log([1, 2]->Array.with(-3, 0))
  let b = Bytes.fromString(\"hello\")
  Console.log(Bytes.unsafeGet(b, 0))
  Console.log((Int.checkedPow(2, 3), Int.checkedPow(2, -1), Int.checkedAbs(Int.minValue), Int.checkedShiftLeft(1, -1)))
  Ok()
}
";
    let run = run("partial_none", source, &[]);
    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(
        run.stdout,
        "None\nSome(\"é\")\nSome(\"el\")\nSome([1, 20, 3])\nNone\nNone\n104\n(Some(8), None, None, None)\n"
    );
}

#[test]
fn array_option_and_result() {
    // The M1 functions of `Array`, `Option` and `Result` (D12), written in
    // Hex; `toSorted` is stable, and `compare` puts NaN last (§8).
    let run = run(
        "collections",
        r#"type user = {name: string, age: int}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let xs = [5, 3, 8, 1]
  Console.log(`${xs->Array.get(0)} ${xs->Array.get(4)} ${xs->Array.get(-1)} ${Array.make(3, "x")} ${Array.make(0, 1)} ${Array.make(-2, 1)}`)
  Console.log(`${xs->Array.filter(x => x > 2)} ${Array.concat(xs, [9])} ${xs->Array.find(x => x > 4)} ${xs->Array.find(x => x > 9)}`)
  Console.log(`${xs->Array.toSorted(compare)} ${xs} ${[3.0, Float.nan, 1.0, -0.0]->Array.toSorted(compare)} ${["pear", "apple", "fig"]->Array.toSorted(compare)} ${[]->Array.toSorted(compare)}`)
  let users = [{name: "b", age: 30}, {name: "a", age: 20}, {name: "c", age: 30}, {name: "d", age: 20}]
  Console.log(users->Array.toSorted((u, v) => compare(u.age, v.age))->Array.map(u => u.name)->Array.join(""))
  Console.log(xs->Array.toSorted((a, b) => b - a))
  let mut big = []
  for i in 1 to 100000 { big->Array.push((i * 7919) % 100003) }
  let mut sorted = big
  sorted->Array.sort(compare)
  let mut ok = true
  for i in 1 to Array.length(sorted) - 1 { if sorted->Array.unsafeGet(i - 1) > sorted->Array.unsafeGet(i) { ok = false } }
  Console.log(`${ok} ${Array.length(sorted)}`)
  Console.log(`${Some(2)->Option.map(x => x * 10)} ${None->Option.map(x => x * 10)} ${Some(2)->Option.flatMap(x => if x > 1 { Some(x) } else { None })} ${None->Option.getOr(7)} ${Some(1)->Option.okOr("missing")} ${None->Option.okOr("missing")}`)
  let good: result<int, string> = Ok(2)
  let bad: result<int, string> = Error("no")
  Console.log(`${good->Result.map(x => x + 1)} ${bad->Result.map(x => x + 1)} ${good->Result.flatMap(x => Error(`got ${x}`))} ${bad->Result.mapError(String.length)} ${bad->Result.getOr(0)}`)
  Console.log(`${Result.all([good, Ok(3)])} ${Result.all([good, bad, Error("later")])} ${Result.all([])}`)
  Console.log(["1", "2", "x"]->Array.map(Int.parse(_)))
  Ok()
}
"#,
        &[],
    );
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        r#"Some(5) None None ["x", "x", "x"] [] []
[5, 3, 8] [5, 3, 8, 1, 9] Some(5) None
[1, 3, 5, 8] [5, 3, 8, 1] [-0.0, 1.0, 3.0, NaN] ["apple", "fig", "pear"] []
adbc
[8, 5, 3, 1]
true 100000
Some(20) None Some(2) 7 Ok(1) Error("missing")
Ok(3) Error("no") Error("got 2") Error(2) 0
Ok([2, 3]) Error("no") Ok([])
[Some(1), Some(2), None]
"#
    );
    assert_eq!(run.status, 0);
}

#[test]
fn sort_is_stable_and_a_panic_in_its_comparator_changes_nothing() {
    // T259 (D318): `toSorted` sorts runs of 8 by insertion, then merges
    // them between two buffers. Every length up to 70 and some longer ones
    // come out in the order of a plain stable sort, the array given is
    // unchanged, and so is one a comparator panics on in the middle of a
    // pass, in a `Shared` too; a comparator reads and sets `let mut`
    // variables. Nothing is released twice or left (HEX_LEAK_CHECK).
    let run = run(
        "sortpanic",
        r#"type item = {key: int, name: string}

let shown = (r: result<'a, Task.panic>): string where 'a: Show =>
  switch r {
  | Ok(v) => `ok ${v}`
  | Error(p) => `panic: ${p.message}`
  }

let items = (n: int, keys: int): array<item> =>
  Array.fromInitializer(n, i => {key: (i * 7919 + 13) % keys, name: `${i}`})

// A plain stable sort: the items of each key, in their order.
let reference = (xs: array<item>, keys: int, down: bool): array<item> => {
  let mut out = []
  for k in 0 to keys - 1 {
    let key = if down { keys - 1 - k } else { k }
    xs->Array.forEach(x => if x.key == key { out->Array.push(x) })
  }
  out
}

let names = (xs: array<item>): string => xs->Array.map(x => x.name)->Array.join(",")

let sorts = (n: int, keys: int): bool => {
  let xs = items(n, keys)
  let before = names(xs)
  let up = xs->Array.toSorted((a, b) => compare(a.key, b.key))
  let down = xs->Array.toSorted((a, b) => compare(b.key, a.key))
  let mut inPlace = xs
  inPlace->Array.sort((a, b) => compare(a.key, b.key))
  let want = names(reference(xs, keys, false))
  let again = up->Array.toSorted((a, b) => compare(a.key, b.key))
  let back = down->Array.toSorted((a, b) => compare(a.key, b.key))
  names(up) == want && names(inPlace) == want && names(again) == want
    && names(down) == names(reference(xs, keys, true))
    && names(back) == names(reference(down, keys, false)) && names(xs) == before
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let mut bad = []
  let sizes = Array.concat(Array.fromInitializer(71, i => i), [127, 128, 129, 1000, 4097])
  sizes->Array.forEach(n => {
    let many = if n < 40 { n + 1 } else { 40 }
    if !sorts(n, 5) || !sorts(n, many) { bad->Array.push(n) }
  })
  Console.log(bad)

  let ints = Array.fromInitializer(5000, i => (i * 7919) % 5003 - 2500)
  let sorted = ints->Array.toSorted(compare)
  let mut ordered = true
  for i in 1 to 4999 { if sorted->Array.unsafeGet(i - 1) > sorted->Array.unsafeGet(i) { ordered = false } }
  Console.log((ordered, sorted->Array.reduce(0, (a, x) => a + x) == ints->Array.reduce(0, (a, x) => a + x)))

  // A panic in the insertion runs and one in a merge pass.
  let big = items(1000, 5)
  let before = names(big)
  [10, 5000]->Array.forEach(at => {
    Console.log(shown(Task.isolate(() => {
      let mut ys = big
      let mut calls = 0
      ys->Array.sort((a, b) => {
        calls = calls + 1
        if calls == at { panic(`comparison ${at}`) }
        compare(a.key, b.key)
      })
      Array.length(ys)
    })))
    Console.log(shown(Task.isolate(() => {
      let mut own = items(1000, 5)
      let mut calls = 0
      own->Array.sort((a, b) => {
        calls = calls + 1
        if calls == at { panic(`own ${at}`) }
        compare(a.key, b.key)
      })
      Array.length(own)
    })))
  })
  Console.log(names(big) == before)

  let s = Shared.make(items(300, 5))
  let first = names(s->Shared.get)
  Console.log(shown(Task.isolate(() => s->Shared.modify((mut v) => {
    let mut calls = 0
    v->Array.sort((a, b) => {
      calls = calls + 1
      if calls == 1500 { panic("shared") }
      compare(a.key, b.key)
    })
    calls
  }))))
  Console.log(names(s->Shared.get) == first)
  let _ = s->Shared.update(v => v->Array.toSorted((a, b) => compare(a.key, b.key)))
  s->Shared.modify((mut v) => v->Array.sort((a, b) => compare(b.key, a.key)))
  let wanted = reference(reference(items(300, 5), 5, false), 5, true)
  Console.log(names(s->Shared.get) == names(wanted))

  // The comparator reads a `let mut` set after it was written, and counts.
  let mut descending = false
  let mut calls = 0
  let mut zs = items(100, 5)
  descending = true
  zs->Array.sort((a, b) => {
    calls = calls + 1
    if descending { compare(b.key, a.key) } else { compare(a.key, b.key) }
  })
  Console.log((names(zs) == names(reference(items(100, 5), 5, true)), calls >= 99, calls < 1000))
  Ok()
}
"#,
        &[],
    );
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "\
[]
(true, true)
panic: comparison 10
panic: own 10
panic: comparison 5000
panic: own 5000
true
panic: shared
true
true
(true, true, true)
"
    );
    assert_eq!(run.status, 0);
}

#[test]
fn arrays_options_and_results_like_javascript() {
    // T152 (D92): the in-place functions change a `let mut` array, through
    // a field too; the others return a new array.
    let run = run(
        "arrayjs",
        r#"type stack = {mut items: array<string>}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let mut xs = [3, 1, 2]
  let shared = xs
  xs->Array.push(4)
  Console.log((xs->Array.pop, xs->Array.shift, xs, shared))
  xs->Array.unshift(9)
  xs->Array.sort(compare)
  Console.log(xs)
  xs->Array.reverse
  Console.log(xs)
  xs->Array.fill(0)
  Console.log((xs, shared))
  let mut empty: array<int> = []
  Console.log((empty->Array.pop, empty->Array.shift, empty))
  let mut s = {items: ["a", "b"]}
  s.items->Array.unshift("z")
  Console.log((s.items->Array.pop, s.items))
  let mut words = ["pear", "fig", "apple"]
  let mut calls = 0
  words->Array.sort((a, b) => {
    calls = calls + 1
    compare(String.length(a), String.length(b))
  })
  Console.log((words, calls > 0))
  let ys = [5, 3, 8, 1, 3]
  Console.log((ys->Array.at(-1), ys->Array.at(-9), ys->Array.at(1), ys->Array.toSorted((a, b) => b - a), ys->Array.toReversed, ys->Array.with(-1, 0), ys))
  Console.log((ys->Array.slice(1, 3), ys->Array.slice(-2, 99), ys->Array.slice(3, 1), ys->Array.entries))
  Console.log((ys->Array.findIndex(x => x > 4), ys->Array.findLast(x => x < 5), ys->Array.findLastIndex(x => x == 9), ys->Array.indexOf(3), ys->Array.lastIndexOf(3), ys->Array.includes(8)))
  Console.log((ys->Array.some(x => x > 7), ys->Array.every(x => x > 0), []->Array.every(x => x > 0), [Float.nan]->Array.includes(Float.nan)))
  Console.log((ys->Array.reduceRight("", (acc, x) => `${acc}${x}`), ys->Array.mapWithIndex((x, i) => x * i), Array.fromInitializer(4, i => i * i)))
  let mut seen = []
  ys->Array.forEachWithIndex((x, i) => seen->Array.push(`${i}:${x}`))
  Console.log(seen->Array.join(" "))
  Console.log((Array.zip([1, 2, 3], ["a", "b"]), ys->Array.chunk(2), [[1], [], [2, 3]]->Array.flat, [1, 2]->Array.flatMap(x => [x, x * 10])))
  Console.log(["1", "x", "3"]->Array.filterMap(Int.parse(_)))
  Console.log((Some(1)->Option.isSome, None->Option.isNone, Some(4)->Option.filter(x => x > 5), Some(6)->Option.filter(x => x > 5), None->Option.orElse(Some(2)), Some(1)->Option.orElse(Some(2))))
  let good: result<int, string> = Ok(1)
  let bad: result<int, string> = Error("no")
  Some(3)->Option.forEach(x => Console.log(`some ${x}`))
  good->Result.forEach(x => Console.log(`ok ${x}`))
  bad->Result.forEach(x => Console.log(`never ${x}`))
  Console.log((good->Result.isOk, bad->Result.isError, bad->Result.isOk))
  Ok()
}
"#,
        &[],
    );
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        r#"(Some(4), Some(3), [1, 2], [3, 1, 2])
[1, 2, 9]
[9, 2, 1]
([0, 0, 0], [3, 1, 2])
(None, None, [])
(Some("b"), ["z", "a"])
(["fig", "pear", "apple"], true)
(Some(3), None, Some(3), [8, 5, 3, 3, 1], [3, 1, 8, 3, 5], Some([5, 3, 8, 1, 0]), [5, 3, 8, 1, 3])
([3, 8], [1, 3], [], [(0, 5), (1, 3), (2, 8), (3, 1), (4, 3)])
(Some(0), Some(3), None, Some(1), Some(4), true)
(true, true, true, true)
("31835", [0, 3, 16, 3, 12], [0, 1, 4, 9])
0:5 1:3 2:8 3:1 4:3
([(1, "a"), (2, "b")], [[5, 3], [8, 1], [3]], [1, 2, 3], [1, 10, 2, 20])
[1, 3]
(true, true, None, Some(6), Some(2), Some(1))
some 3
ok 1
(true, true, false)
"#
    );
    assert_eq!(run.status, 0);

    let source = r#"pub let main = (args: array<string>): result<unit, Error.t> => {
  switch args->Array.get(0) {
  | Some("unsafeWith") => Console.log([1, 2]->Array.unsafeWith(2, 0))
  | Some("chunk") => Console.log([1, 2]->Array.chunk(0))
  | _ => ()
  }
  Ok()
}
"#;
    for (arg, message) in [
        ("unsafeWith", "index 2 out of bounds for array of length 2"),
        ("chunk", "chunk size 0 must be positive"),
    ] {
        let failed = self::run("arraypanics", source, &[arg]);
        assert_eq!(failed.status, 101, "{arg}: {}", failed.stderr);
        assert!(failed.stderr.contains(message), "{arg}: {}", failed.stderr);
    }
}

#[test]
fn error_chains_and_main_failing() {
    // `?` into `Error.t` through context, contextWith and fail; `main`
    // returning an error writes it to stderr and exits with 1 (D7, D16).
    let run = run(
        "error_chain",
        r#"type config = {port: int}
type parseError = InvalidPort(int)

let parse = (text: string): result<config, parseError> => {
  let port = Int.parse(text)->Option.getOr(0)
  if port <= 0 { return Error(InvalidPort(port)) }
  Ok({port: port})
}

let load = (text: string): result<config, Error.t> => {
  let config = parse(text)->Error.context("parsing config")?
  if config.port > 9000 { Error.fail(`port ${config.port} is too high`)? }
  Ok(config)
}

let start = (text: string): result<int, Error.t> => {
  let config = load(text)->Error.contextWith(() => "starting server")?
  Ok(config.port)
}

let plain = (): result<int, Error.t> => {
  let n = Error("boom")?
  Ok(n)
}

pub let main = (args: array<string>): result<unit, Error.t> => {
  Console.log(start("8080"))
  switch start("x") {
  | Ok(_) => ()
  | Error(e) => Console.log(`${Error.message(e)} / ${Error.causes(e)}`)
  }
  Console.log(start("9999"))
  Console.log(plain())
  Console.log(Error.make("one"))
  Console.log("before failing")
  let _ = start("3")
  start(Array.get(args, 0)->Option.getOr("-1"))?
  Console.log("not reached")
  Ok()
}
"#,
        &[],
    );
    assert_eq!(
        run.stdout,
        r#"Ok(8080)
starting server / ["parsing config", "InvalidPort(0)"]
Error(starting server
  caused by: port 9999 is too high)
Error(boom)
one
before failing
"#
    );
    assert_eq!(
        run.stderr,
        "error: starting server\n  caused by: parsing config\n  caused by: InvalidPort(-1)\n"
    );
    assert_eq!(run.status, 1);
}

#[test]
fn files_as_text() {
    // `Fs.readText` and `Fs.writeText` in a temporary directory, each
    // `fsError`, `?` into `Error.t`, and `Console.error` (D12, D35).
    let files = workdir("fs_files");
    std::fs::write(files.join("in.txt"), "hello\n").unwrap();
    let locked = files.join("locked.txt");
    std::fs::write(&locked, "secret").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
    }
    // Root can read it anyway.
    let denied = std::fs::read(&locked).is_err();
    let dir = files.to_str().unwrap();
    let run = run(
        "files",
        r#"let copy = (dir: string): result<string, Error.t> => {
  let text = Fs.readText(`${dir}/in.txt`)->Error.context("reading the input")?
  Fs.writeText(`${dir}/out.txt`, `${String.trim(text)}!`)?
  Ok(Fs.readText(`${dir}/out.txt`)?)
}

pub let main = (args: array<string>): result<unit, Error.t> => {
  let dir = Array.get(args, 0)->Option.getOr(".")
  Console.log(copy(dir))
  Console.log(Fs.readText(`${dir}/missing.txt`))
  Console.log(Fs.readText(`${dir}/locked.txt`))
  Console.log(Fs.writeText(`${dir}/no/such/dir.txt`, "x"))
  switch Fs.readText(dir) {
  | Error(Fs.Other(problem)) => Console.log(`other: ${problem->String.startsWith(dir)}`)
  | other => Console.log(other)
  }
  Console.error("to stderr")
  Fs.readText(`${dir}/missing.txt`)->Error.context("loading settings")?
  Ok()
}
"#,
        &[dir],
    );
    let written = std::fs::read_to_string(files.join("out.txt"));
    let _ = std::fs::remove_dir_all(&files);

    let locked_line = if denied {
        format!("Error(PermissionDenied(\"{dir}/locked.txt\"))")
    } else {
        "Ok(\"secret\")".to_string()
    };
    assert_eq!(
        run.stdout,
        format!(
            "Ok(\"hello!\")\nError(NotFound(\"{dir}/missing.txt\"))\n{locked_line}\n\
             Error(NotFound(\"{dir}/no/such/dir.txt\"))\nother: true\n"
        )
    );
    assert_eq!(
        run.stderr,
        format!(
            "to stderr\nerror: loading settings\n  caused by: NotFound(\"{dir}/missing.txt\")\n"
        )
    );
    assert_eq!(run.status, 1);
    assert_eq!(written.unwrap(), "hello!");
}

#[test]
fn files_through_handles() {
    // T160 (stdlib §4, D25, D161): `Fs.openFile` in each mode, with
    // `File.read`, `write`, `writeBytes`, `seek` and `sync`; the lines of
    // stdlib §4 as written; errors with their paths; and the same calls
    // on the files of `Fs.withMemory`.
    let files = workdir("fs_handles");
    std::fs::write(files.join("in.txt"), "hello world").unwrap();
    let dir = files.to_str().unwrap();
    let run = run(
        "handles",
        r#"let spec = (dir: string): result<unit, Fs.fsError> => {
  let log = Fs.openFile(`${dir}/app.log`, ~mode=Fs.Append)?
  log->File.write("started\n")?        // closed when log is dropped
  Ok()
}

let text = (r: result<bytes, Fs.fsError>) =>
  r->Result.map(b => Bytes.toString(b)->Result.getOr("?"))

let modes = (dir: string): result<unit, Fs.fsError> => {
  let r = Fs.openFile(`${dir}/in.txt`)?
  Console.log(r)
  Console.log(text(r->File.read(5)))
  Console.log(r->File.seek(-5, ~from=File.End))
  Console.log(text(r->File.read(100)))
  Console.log(text(r->File.read(100)))
  Console.log(r->File.seek(-1))
  Console.log(r->File.write("x"))

  let w = Fs.openFile(`${dir}/out.bin`, ~mode=Fs.Write)?
  w->File.writeBytes(Bytes.fromString("abc"))?
  Console.log(w->File.seek(5))
  w->File.write("z")?
  Console.log(w->File.sync)
  Console.log(w->File.read(1))

  let rw = Fs.openFile(`${dir}/in.txt`, ~mode=Fs.ReadWrite)?
  rw->File.write("J")?
  Console.log(rw->File.seek(0, ~from=File.Current))
  Console.log(text(rw->File.read(4)))
  Ok()
}

pub let main = (args: array<string>): result<unit, Error.t> => {
  let dir = Array.get(args, 0)->Option.getOr(".")
  spec(dir)?
  spec(dir)?
  modes(dir)?
  Console.log(Fs.openFile(`${dir}/missing.txt`))
  Console.log(Fs.openFile(`${dir}/missing.txt`, ~mode=Fs.ReadWrite))
  Console.log(Fs.openFile(`${dir}/no/such/dir.txt`, ~mode=Fs.Write))
  switch Fs.openFile(dir, ~mode=Fs.Write) {
  | Error(Fs.Other(problem)) => Console.log(`other: ${problem->String.startsWith(dir)}`)
  | other => Console.log(other->Result.isOk)
  }
  let files = Map.fromEntries([("a.txt", "hello")])
  let (got, after) = Fs.withMemory(files, () => {
    let log = Fs.openFile("app.log", ~mode=Fs.Append)?
    log->File.write("one\n")?
    let again = Fs.openFile("app.log", ~mode=Fs.Append)?
    again->File.write("two\n")?
    let a = Fs.openFile("a.txt", ~mode=Fs.ReadWrite)?
    let _ = a->File.seek(1)?
    a->File.write("a")?
    let _ = Fs.writeText("b.txt", "made")
    let b = Fs.openFile("b.txt")?
    let read = text(b->File.read(10))
    Console.log(Fs.openFile("missing.txt"))
    Ok(read)
  })
  Console.log(got)
  Console.log(after->Map.entries)
  Ok()
}
"#,
        &[dir],
    );
    let log = std::fs::read_to_string(files.join("app.log"));
    let out = std::fs::read(files.join("out.bin"));
    let input = std::fs::read_to_string(files.join("in.txt"));
    let _ = std::fs::remove_dir_all(&files);
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        format!(
            "File(\"{dir}/in.txt\")\nOk(\"hello\")\nOk(6)\nOk(\"world\")\nOk(\"\")\n\
             Error(Other(\"{dir}/in.txt: Invalid argument\"))\n\
             Error(Other(\"{dir}/in.txt: Bad file descriptor\"))\n\
             Ok(5)\nOk()\nError(Other(\"{dir}/out.bin: Bad file descriptor\"))\n\
             Ok(1)\nOk(\"ello\")\n\
             Error(NotFound(\"{dir}/missing.txt\"))\nError(NotFound(\"{dir}/missing.txt\"))\n\
             Error(NotFound(\"{dir}/no/such/dir.txt\"))\nother: true\n\
             Error(NotFound(\"missing.txt\"))\nOk(Ok(\"made\"))\n\
             [(\"a.txt\", \"hallo\"), (\"app.log\", \"one\\ntwo\\n\"), (\"b.txt\", \"made\")]\n"
        )
    );
    assert_eq!(run.status, 0);
    assert_eq!(log.unwrap(), "started\nstarted\n");
    assert_eq!(out.unwrap(), b"abc\0\0z");
    assert_eq!(input.unwrap(), "Jello world");
}

#[test]
fn files_as_bytes() {
    // T204a (stdlib §4, D123): `Fs.readBytes` and `Fs.writeBytes` take any
    // bytes, which `readText` refuses when they are not UTF-8; errors carry
    // the path; and memory files hold bytes too, given back with U+FFFD.
    let files = workdir("fs_bytes");
    let dir = files.to_str().unwrap();
    let run = run(
        "binary",
        r#"pub let main = (args: array<string>): result<unit, Error.t> => {
  let dir = Array.get(args, 0)->Option.getOr(".")
  let png = Bytes.fromHex("89504e470d0a1a0a00ff")?
  Fs.writeBytes(`${dir}/logo.png`, png)?
  Console.log(Fs.readBytes(`${dir}/logo.png`) == Ok(png))
  switch Fs.readText(`${dir}/logo.png`) {
  | Error(Fs.Other(problem)) => Console.log(problem->String.endsWith("not UTF-8 text"))
  | other => Console.log(other)
  }
  Fs.writeText(`${dir}/a.txt`, "hé")?
  Console.log(Fs.readBytes(`${dir}/a.txt`)->Result.map(b => Bytes.length(b)))
  Console.log(Fs.readBytes(`${dir}/missing.png`))
  Console.log(Fs.writeBytes(`${dir}/no/such/dir.png`, png))
  let (got, after) = Fs.withMemory(Map.fromEntries([("a.txt", "hi")]), () => {
    Fs.writeBytes("logo.png", png)?
    let back = Fs.readBytes("logo.png")?
    let text = Fs.readText("logo.png")
    Ok((back == png, text->Result.isOk, Fs.readBytes("a.txt")?))
  })
  Console.log(got)
  Console.log(after->Map.get("logo.png")->Option.map(t => String.length(t)))
  Ok()
}
"#,
        &[dir],
    );
    let written = std::fs::read(files.join("logo.png"));
    let _ = std::fs::remove_dir_all(&files);
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        format!(
            "true\ntrue\nOk(3)\nError(NotFound(\"{dir}/missing.png\"))\n\
             Error(NotFound(\"{dir}/no/such/dir.png\"))\nOk((true, false, 6869))\nSome(14)\n"
        )
    );
    assert_eq!(run.status, 0);
    assert_eq!(
        written.unwrap(),
        [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0, 0xff]
    );
}

#[test]
fn folders_on_disk_and_in_memory() {
    // T204 (stdlib §4, D123, D162): `Fs.mkdir`, `readDir`, `copy` and
    // `remove` through nested folders, with every error naming its path.
    // The same steps run on the disk and inside `Fs.withMemory`, and print
    // the same lines. On the disk, a folder that cannot be read fails a
    // copy on that folder, not on the one given.
    let files = workdir("fs_folders");
    let locked = files.join("locked/inner");
    std::fs::create_dir_all(&locked).unwrap();
    std::fs::write(locked.join("x.txt"), "x").unwrap();
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
    }
    // Root reads it anyway.
    let denied = std::fs::read_dir(&locked).is_err();
    let dir = files.join("work");
    let dir = dir.to_str().unwrap();
    let run = run(
        "folders",
        r#"let steps = (root: string): array<string> => {
  let p = (s: string) => Path.join([root, s])
  let mut out = []
  out->Array.push(`${Fs.mkdir(p("a/b/c"))}`)
  out->Array.push(`${Fs.mkdir(p("a/b/c"), ~recursive=true)}`)
  out->Array.push(`${Fs.mkdir(p("a/b/c"), ~recursive=true)}`)
  out->Array.push(`${Fs.mkdir(p("a/b"))}`)
  let _ = Fs.writeText(p("a/b/c/deep.txt"), "deep")
  let _ = Fs.writeText(p("a/top.txt"), "top")
  let _ = Fs.writeBytes(p("a/b/img.bin"), Bytes.alloc(3))
  out->Array.push(`${Fs.readDir(p("a"))}`)
  out->Array.push(`${Fs.readDir(p("a/b"))}`)
  out->Array.push(`${Fs.readDir(p("a/top.txt"))}`)
  out->Array.push(`${Fs.readDir(p("none"))}`)
  out->Array.push(`${Fs.copy(p("a"), p("out/copy"))}`)
  out->Array.push(`${Fs.readText(p("out/copy/b/c/deep.txt"))}`)
  out->Array.push(`${Fs.copy(p("a"), p("a/b/self"))}`)
  out->Array.push(`${Fs.copy(p("a/top.txt"), p("out/copy/b"))}`)
  out->Array.push(`${Fs.copy(p("none"), p("out/none"))}`)
  let _ = Fs.writeText(p("blocker"), "x")
  out->Array.push(`${Fs.mkdir(p("blocker/sub"), ~recursive=true)}`)
  out->Array.push(`${Fs.mkdir(p("blocker"), ~recursive=true)}`)
  out->Array.push(`${Fs.copy(p("a"), p("blocker"))}`)
  let _ = Fs.writeText(p("out/copy/top.txt"), "changed")
  let _ = Fs.writeText(p("out/copy/extra.txt"), "kept")
  out->Array.push(`${Fs.copy(p("a"), p("out/copy"))}`)
  out->Array.push(`${Fs.readText(p("out/copy/top.txt"))}`)
  out->Array.push(`${Fs.readText(p("out/copy/extra.txt"))}`)
  out->Array.push(`${Fs.copy(p("a/top.txt"), p("one/two/top.txt"))}`)
  out->Array.push(`${Fs.remove(p("a"))}`)
  out->Array.push(`${Fs.remove(p("a/b/c/deep.txt"))}`)
  out->Array.push(`${Fs.readDir(p("a/b/c"))}`)
  out->Array.push(`${Fs.remove(p("a"), ~recursive=true)}`)
  out->Array.push(`${Fs.readDir(p("a"))}`)
  out->Array.push(`${Fs.remove(p("a"))}`)
  let names = Fs.readDir(root)->Result.map(es => es->Array.map(e => e.name))
  out->Array.push(`${names}`)
  out->Array.map(line => line->String.replaceAll(root, "<root>"))
}

pub let main = (args: array<string>): result<unit, Error.t> => {
  let dir = Array.get(args, 0)->Option.getOr(".")
  let disk = steps(dir)
  let (memory, _) = Fs.withMemory(Map.make(), () => steps("work"))
  for line in disk { Console.log(line) }
  Console.log(disk == memory)
  for i in 0 to Array.length(disk) - 1 {
    if disk->Array.unsafeGet(i) != memory->Array.unsafeGet(i) { Console.log(`memory: ${memory->Array.unsafeGet(i)}`) }
  }
  Console.log(Fs.copy(`${dir}/../locked`, `${dir}/../copied`))
  Ok()
}
"#,
        &[dir],
    );
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let _ = std::fs::remove_dir_all(&files);
    assert_eq!(run.stderr, "");
    assert_eq!(run.status, 0);
    let (lines, last) = run.stdout.trim_end().rsplit_once('\n').unwrap();
    let locked = format!("{dir}/../locked/inner");
    if denied {
        assert_eq!(last, format!("Error(PermissionDenied(\"{locked}\"))"));
    } else {
        assert_eq!(last, "Ok()");
    }
    insta::assert_snapshot!(lines);
}

#[test]
fn spec_cleanup_runs_in_memory() {
    // T204 (stdlib §4 and §7): the loop of stdlib §4 that removes `.gz`
    // files from `Fs.readDir`, and the test of stdlib §7 that runs it in
    // `Fs.withMemory`, as written.
    let cleanup = r#"pub let run = (dir: string): result<unit, Fs.fsError> => {
  for entry in Fs.readDir(dir)? {
    if entry.name->String.endsWith(".gz") { Fs.remove(entry.path)? }
  }
  Ok()
}
"#;
    let tests = r#"// Cleanup.test.hex
let testRemovesCompressedLogs = () => {
  let files = Map.fromEntries([("logs/a.gz", ""), ("logs/b.txt", "")])
  let (_, after) = Fs.withMemory(files, () => Cleanup.run("logs"))
  Test.equal(after->Map.keys, ["logs/b.txt"])
}
"#;
    let run = hex_test(
        "cleanup",
        &[
            (
                "src/main.hex",
                "pub let main = (_args: array<string>): result<unit, Error.t> => Ok()\n",
            ),
            ("src/Cleanup.hex", cleanup),
            ("src/Cleanup.test.hex", tests),
        ],
        &["-v"],
    );
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "--- PASS: testRemovesCompressedLogs\nok    cleanup  1 test  <t>\n"
    );
}

#[test]
fn appends_from_many_tasks() {
    // T160 (stdlib §4, D161): eight tasks append 400 lines each to one
    // shared `File`, and eight more each through a handle of their own.
    // No line is lost, cut or mixed with another, and each task's lines
    // stay in its order.
    let files = workdir("fs_appends");
    let dir = files.to_str().unwrap();
    let run = run(
        "appends",
        r#"let lines = (log: File.t, task: int): result<unit, Fs.fsError> => {
  for i in 1 to 400 {
    log->File.write(`${task} ${i} ${String.repeat("x", 200)}\n`)?
  }
  Ok()
}

pub let main = (args: array<string>): result<unit, Error.t> => {
  let dir = Array.get(args, 0)->Option.getOr(".")
  let tasks = [1, 2, 3, 4, 5, 6, 7, 8]
  let shared = Fs.openFile(`${dir}/shared.log`, ~mode=Fs.Append)?
  let one = Task.map(tasks, t => lines(shared, t))
  let own = Task.map(tasks, t => {
    let log = Fs.openFile(`${dir}/own.log`, ~mode=Fs.Append)?
    lines(log, t)
  })
  Console.log(Result.all(one))
  Console.log(Result.all(own))
  Ok()
}
"#,
        &[dir],
    );
    let shared = std::fs::read_to_string(files.join("shared.log")).unwrap();
    let own = std::fs::read_to_string(files.join("own.log")).unwrap();
    let _ = std::fs::remove_dir_all(&files);
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "Ok([(), (), (), (), (), (), (), ()])\n".repeat(2)
    );
    let tail = "x".repeat(200);
    for content in [shared, own] {
        let mut next = [1; 9];
        let mut count = 0;
        for line in content.lines() {
            let mut parts = line.splitn(3, ' ');
            let task: usize = parts.next().unwrap().parse().unwrap();
            let i: usize = parts.next().unwrap().parse().unwrap();
            assert_eq!(parts.next(), Some(tail.as_str()), "{line}");
            assert_eq!(i, next[task], "task {task} out of order");
            next[task] += 1;
            count += 1;
        }
        assert_eq!(count, 8 * 400);
        assert!(content.ends_with('\n'));
    }
}

#[test]
fn file_handles_close_when_dropped() {
    // T160 (stdlib §1, principle 3): a `File` is closed when its last
    // reference drops, with no `close`. The program runs with 64 file
    // descriptors, and opens files thousands of times: in a loop, kept in
    // a record, in tasks, in tasks that panic, and failing. Holding 100
    // at once fails, which shows the limit holds, and once they are
    // dropped, opening works again.
    let files = workdir("fs_fds");
    std::fs::write(files.join("a.txt"), "hello").unwrap();
    let dir = files.to_str().unwrap();
    let work = workdir("fds");
    let source = work.join("fds.hex");
    std::fs::write(
        &source,
        r#"type held = {file: File.t, name: string}

let openA = (dir: string) => Fs.openFile(`${dir}/a.txt`)

pub let main = (args: array<string>): result<unit, Error.t> => {
  let dir = Array.get(args, 0)->Option.getOr(".")
  for _ in 1 to 3000 {
    let f = openA(dir)?
    let _ = f->File.read(1)?
  }
  for _ in 1 to 1000 {
    let h = {file: openA(dir)?, name: "a"}
    let _ = h.file->File.seek(1)?
  }
  for _ in 1 to 1000 {
    let _ = Fs.openFile(`${dir}/missing.txt`)
  }
  let mut tasks = []
  for i in 1 to 500 { tasks->Array.push(i) }
  let read = Task.map(tasks, _ => openA(dir)?->File.read(5))
  Console.log(read->Array.every(r => r == Ok(Bytes.fromString("hello"))))
  let panicked = Task.map(tasks, i => Task.isolate(() => {
    let f = openA(dir)
    if i > 0 { panic("dropped while unwinding") }
    f
  }))
  Console.log(panicked->Array.every(r => r->Result.isOk == false))
  let mut held = []
  let mut refused = 0
  for _ in 1 to 100 {
    switch openA(dir) {
    | Ok(f) => held->Array.push(f)
    | Error(_) => refused = refused + 1
    }
  }
  Console.log(refused > 0)
  held = []
  Console.log(Array.length(held))
  for _ in 1 to 1000 { let _ = openA(dir)? }
  Console.log("done")
  Ok()
}
"#,
    )
    .unwrap();
    let built = hex_build(&work, &source);
    assert!(built.status.success(), "{}", text(&built).1);
    let output = Command::new("sh")
        .arg("-c")
        .arg("ulimit -n 64 && exec \"$0\" \"$@\"")
        .arg(work.join("fds"))
        .arg(dir)
        .env("HEX_LEAK_CHECK", "1")
        .output()
        .unwrap();
    let (stdout, stderr) = text(&output);
    let _ = std::fs::remove_dir_all(&files);
    let _ = std::fs::remove_dir_all(&work);
    assert_eq!(stderr, "");
    assert_eq!(stdout, "true\ntrue\ntrue\n0\ndone\n");
    assert!(output.status.success());
}

#[test]
fn processes_through_pipes() {
    // T161 (stdlib §4, D108, D163): `Process.run` and `Process.spawn`
    // with pipes both ways. The line of stdlib §4 as written (with `git`
    // mocked); a MiB through `cat`, more than a pipe holds, written while
    // the output is read; stdout and stderr both filled at once; a process
    // that answers line by line; `~cwd` and `~env`; a child that starts
    // with `SIGPIPE` as it should (`head` ends `yes`, which says nothing);
    // and no descriptor of this program open in the child, not an open
    // file or a socket. Many tasks run processes at once.
    let files = workdir("process_pipes");
    let dir = files.to_str().unwrap();
    let run = run(
        "pipes",
        r#"let spec = (): result<string, Process.processError> => {
  let commit = Process.run("git", ["rev-parse", "HEAD"])?.stdout
  Ok(commit)
}

let listFds = "for f in /dev/fd/*; do [ -e \"$f\" ] && [ ! -d \"$f\" ] && echo \"${f##*/}\"; done; true"

let both = "i=0; while [ $i -lt 3000 ]; do echo out$i; echo err$i >&2; i=$((i+1)); done"

let text = (b: option<bytes>) =>
  b->Option.map(b => Bytes.toString(b)->Result.getOr("?"))

pub let main = (args: array<string>): result<unit, Error.t> => {
  let dir = Array.get(args, 0)->Option.getOr(".")
  let (commit, calls) = Process.withMock([("git", Process.output("abc123\n"))], spec)
  Console.log(commit)
  Console.log(calls)

  let big = String.repeat("0123456789abcdef", 65536)
  let back = Process.run("cat", [], ~stdin=big)?
  Console.log(back.stdout == big)
  let out = Process.run("sh", ["-c", both])?
  let lines = (s: string) => Array.length(s->String.split("\n"))
  Console.log((lines(out.stdout), lines(out.stderr)))

  let cat = Process.spawn("cat", [])?
  let mut answered = 0
  for i in 1 to 200 {
    cat->Process.write(`line ${i}\n`)?
    if text(cat->Process.read?) == Some(`line ${i}\n`) { answered = answered + 1 }
  }
  Console.log(answered)
  cat->Process.end
  Console.log(text(cat->Process.read?))
  Console.log(Process.wait(cat))

  let env = Map.fromEntries([("HEX_A", "1"), ("PATH", Env.get("PATH")->Option.getOr(""))])
  let at = Process.run("sh", ["-c", "pwd; echo $HEX_A ${HOME-none}"], ~cwd="/", ~env)?
  Console.log(at.stdout)
  Console.log(Process.run("sh", ["-c", "yes | head -1"]))

  let held = Fs.openFile(`${dir}/held.txt`, ~mode=Fs.Write)?
  let _server = Net.listen(~port=0)
  Console.log(Process.run("sh", ["-c", listFds])?.stdout)
  held->File.write("still open")?

  let mut ids = []
  for i in 1 to 40 { ids->Array.push(i) }
  let echoed = Task.map(ids, i => Process.run("sh", ["-c", `sleep 0.1; echo ${i}`]))
  Console.log(echoed->Array.every(r => r->Result.isOk))
  Ok()
}
"#,
        &[dir],
    );
    let _ = std::fs::remove_dir_all(&files);
    assert_eq!(run.stderr, "");
    // A shell listing `/dev/fd` also prints descriptors it opened to read
    // that directory. On this macOS those are 3 and 4, so the list is
    // whatever the same command prints by itself. The file and the socket
    // this program holds are not in it.
    let listed = Command::new("sh")
        .arg("-c")
        .arg(
            r#"for f in /dev/fd/*; do [ -e "$f" ] && [ ! -d "$f" ] && echo "${f##*/}"; done; true"#,
        )
        .output()
        .unwrap();
    assert!(listed.status.success(), "{}", text(&listed).1);
    let mut expected = r#"Ok("abc123\n")
[{program: "git", args: ["rev-parse", "HEAD"], stdin: ""}]
true
(3001, 3001)
200
None
Ok({stdout: "", stderr: "", status: Some(0), signal: None})
/
1 none

Ok({stdout: "y\n", stderr: "", status: Some(0), signal: None})
"#
    .to_string();
    expected.push_str(&String::from_utf8(listed.stdout).unwrap());
    expected.push_str("\ntrue\n");
    assert_eq!(run.stdout, expected);
    assert_eq!(run.status, 0);
}

#[test]
fn processes_killed_and_missing() {
    // T161 (stdlib §4, D163): `Process.kill` with `SIGTERM` by default and
    // other signals, read by name the same on macOS and Linux (`SIGUSR1`
    // has another number on each); a process that handles the signal and
    // exits on its own; a process that kills itself; programs that are not
    // there or cannot run, and a missing `~cwd`, as errors and not panics;
    // and a `Process.run` in a task that times out, whose process is killed
    // and reaped.
    let files = workdir("process_kills");
    std::fs::write(files.join("plain.txt"), "not a program").unwrap();
    let dir = files.to_str().unwrap();
    let run = run(
        "kills",
        r#"let trapped = "trap 'echo bye; exit 0' TERM; echo ready; while :; do sleep 0.05; done"

let gone = (pid: string): bool =>
  Process.run("sh", ["-c", "kill -0 $1 2>/dev/null", "sh", pid])->Result.isOk == false

pub let main = (args: array<string>): result<unit, Error.t> => {
  let dir = Array.get(args, 0)->Option.getOr(".")
  let p = Process.spawn("sleep", ["30"])?
  Console.log(p->Process.kill)
  Console.log(Process.wait(p))
  Console.log(p->Process.kill)
  Console.log(p->Process.write("x"))
  let q = Process.spawn("sleep", ["30"])?
  Console.log(q->Process.kill(~signal=Process.SIGKILL))
  Console.log(Process.wait(q))
  Console.log(Process.run("sh", ["-c", "kill -USR1 $$"]))
  Console.log(Process.run("sh", ["-c", "kill -9 $$"]))

  let t = Process.spawn("sh", ["-c", trapped])?
  let _ = t->Process.read?
  Console.log(t->Process.kill)
  Console.log(Process.wait(t))

  Console.log(Process.run("hex-no-such-program", ["x"]))
  Console.log(Process.spawn("/hex/no/such/program", []))
  Console.log(Process.run(dir, []) == Error(Process.PermissionDenied(dir)))
  let plain = `${dir}/plain.txt`
  Console.log(Process.run(plain, []) == Error(Process.PermissionDenied(plain)))
  Console.log(Process.run("pwd", [], ~cwd="/hex-no-such-folder"))

  let timed = Task.timeout(~ms=300, () => {
    Process.run("sh", ["-c", `echo $$ > ${dir}/pid; exec sleep 30`])
  })
  Console.log(timed->Result.isOk)
  let pid = Fs.readText(`${dir}/pid`)?->String.trim
  Task.sleep(~ms=200)
  Console.log(gone(pid))
  Ok()
}
"#,
        &[dir],
    );
    let _ = std::fs::remove_dir_all(&files);
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        r#"true
Error(Failed({stdout: "", stderr: "", status: None, signal: Some("SIGTERM")}))
false
Error(Other("sleep: its stdin is closed (EPIPE)"))
true
Error(Failed({stdout: "", stderr: "", status: None, signal: Some("SIGKILL")}))
Error(Failed({stdout: "", stderr: "", status: None, signal: Some("SIGUSR1")}))
Error(Failed({stdout: "", stderr: "", status: None, signal: Some("SIGKILL")}))
true
Ok({stdout: "bye\n", stderr: "", status: Some(0), signal: None})
Error(NotFound("hex-no-such-program"))
Error(NotFound("/hex/no/such/program"))
true
true
Error(Other("pwd: the cwd /hex-no-such-folder: No such file or directory"))
false
true
"#
    );
    assert_eq!(run.status, 0);
}

#[test]
fn processes_are_reaped_and_close_their_pipes() {
    // T161 (stdlib §1, principle 3): a child is waited for when it ends,
    // also when its handle is dropped unwaited, or the task holding it
    // panics, so no zombie is left (`kill -0` finds a zombie); and its
    // pipes close with the last reference. The program runs with 64 file
    // descriptors and starts processes hundreds of times.
    let work = workdir("process_reaped");
    let source = work.join("reaped.hex");
    std::fs::write(
        &source,
        r#"let gone = (pid: int): bool =>
  Process.run("sh", ["-c", "kill -0 $1 2>/dev/null", "sh", `${pid}`])->Result.isOk == false

pub let main = (args: array<string>): result<unit, Error.t> => {
  let mut dropped = []
  for i in 1 to 200 {
    let c = Process.spawn("true", [])?
    if i % 20 == 0 { dropped->Array.push(Process.pid(c)) }
  }
  for _ in 1 to 100 {
    let cat = Process.spawn("cat", [])?
    cat->Process.write("x")?
    let _ = cat->Process.read?
  }
  for _ in 1 to 100 {
    let _ = Process.run("echo", ["hi"])?
    let _ = Process.run("hex-no-such-program", [])
  }
  let mut tasks = []
  for i in 1 to 100 { tasks->Array.push(i) }
  let panicked = Task.map(tasks, i => Task.isolate(() => {
    let c = Process.spawn("true", [])
    if i > 0 { panic("dropped while unwinding") }
    c
  }))
  Console.log(panicked->Array.every(r => r->Result.isOk == false))
  Task.sleep(~ms=300)
  Console.log(dropped->Array.every(gone))
  let last = Process.run("echo", ["done"])?
  Console.log(last.stdout)
  Ok()
}
"#,
    )
    .unwrap();
    let built = hex_build(&work, &source);
    assert!(built.status.success(), "{}", text(&built).1);
    let output = Command::new("sh")
        .arg("-c")
        .arg("ulimit -n 64 && exec \"$0\" \"$@\"")
        .arg(work.join("reaped"))
        .env("HEX_LEAK_CHECK", "1")
        .output()
        .unwrap();
    let (stdout, stderr) = text(&output);
    let _ = std::fs::remove_dir_all(&work);
    assert_eq!(stderr, "");
    assert_eq!(stdout, "true\ntrue\ndone\n\n");
    assert!(output.status.success());
}

#[test]
fn process_mocks_stay_in_their_task() {
    // T161 (stdlib §7, D163): `Process.withMock` answers the processes of
    // the test's task and the tasks it starts, and gives the calls made.
    // Two tests run at the same time with different answers for the same
    // program, and never see each other's; outside a mock, a program that
    // is not installed is `NotFound`, as is one the mock does not have.
    let tool = r#"pub let version = (): result<string, Process.processError> => {
  let o = Process.run("hex-tool", ["--version"])?
  Task.sleep(~ms=50)
  Ok(String.trim(o.stdout))
}
"#;
    let tests = r#"let testA = () => {
  let (got, calls) = Process.withMock([("hex-tool", Process.output("1.0\n"))], version)
  Test.equal(got, Ok("1.0"))
  Test.equal(Array.length(calls), 1)
  Test.equal(calls->Array.unsafeGet(0).args, ["--version"])
}

let testB = () => {
  let (got, calls) = Process.withMock([("hex-tool", Process.output("2.0\n"))], () => {
    let (a, b) = Task.both(version, version)
    (a, b)
  })
  Test.equal(got, (Ok("2.0"), Ok("2.0")))
  Test.equal(Array.length(calls), 2)
}

let testFailed = () => {
  let broken = Process.output("", ~stderr="bad\n", ~status=2)
  let (got, _) = Process.withMock([("hex-tool", broken)], version)
  switch got {
  | Error(Process.Failed(o)) => Test.equal((o.stderr, o.status), ("bad\n", Some(2)))
  | other => Test.error(`${other}`)
  }
}

let testSpawned = () => {
  let (got, calls) = Process.withMock([("hex-tool", Process.output("hi"))], () => {
    let c = Process.spawn("hex-tool", ["-i"])?
    c->Process.write("one ")?
    c->Process.end
    Console.log(Process.kill(c))
    Process.wait(c)
  })
  Test.equal(got->Result.map(o => o.stdout), Ok("hi"))
  Test.equal(calls->Array.unsafeGet(0).stdin, "one ")
  let (other, _) = Process.withMock([("hex-tool", Process.output(""))], () => Process.run("make", []))
  Test.equal(other, Error(Process.NotFound("make")))
}

let testOutside = () => {
  Test.equal(version(), Error(Process.NotFound("hex-tool")))
}
"#;
    let run = hex_test(
        "processmock",
        &[
            (
                "src/main.hex",
                "pub let main = (_args: array<string>): result<unit, Error.t> => Ok()\n",
            ),
            ("src/tool.hex", tool),
            ("src/tool.test.hex", tests),
        ],
        &["-v"],
    );
    assert_eq!(run.stderr, "");
    assert_eq!(run.status, 0, "{}", run.stdout);
    for name in ["testA", "testB", "testFailed", "testSpawned", "testOutside"] {
        assert!(
            run.stdout.contains(&format!("--- PASS: {name}")),
            "{name}:\n{}",
            run.stdout
        );
    }
}

#[test]
fn time_env_and_log_overrides_stay_in_their_task() {
    // T162 (stdlib §7, D165): `Time.withFixed`, `Env.withVars` and
    // `Log.collect` hold for the test's task and the tasks it starts. Two
    // tests run at the same time with different clocks, variables and
    // collectors, each kept inside its overrides for real time by a
    // `sleep` process, and never see each other's; a third, outside them,
    // sees the real clock and environment all along. A sleep on the frozen
    // clock passes at once, `Task.timeout` keeps to that clock, and every
    // override is let go when its function panics.
    let report = r#"pub let line = (): string => {
  let who = Env.get("HEX_WHO")->Option.getOr("nobody")
  Log.info("report", ~fields=[("who", who)])
  `${who} at ${Date.make()->Date.toISOString}`
}

pub let app = (): Http.router<string> =>
  Http.router()->Http.get("/boom", _ => {
    let xs = [1]
    Ok(Http.text(`${xs->Array.unsafeGet(5)}`))
  })
"#;
    let tests = r#"let at = (ms: int): Time.t => Time.fromDate(Date.fromTime(ms))

let check = (who: string, ms: int, want: string) => {
  for _ in [1, 2, 3, 4, 5] {
    let start = at(ms)
    let ((took, lines), entries) = Time.withFixed(start, () => {
      Env.withVars([("HEX_WHO", who)], () => Log.collect(() => {
        Task.sleep(~ms=1000)
        let _ = Process.run("sleep", ["0.02"])
        let lines = Task.both(Report.line, Report.line)
        (Time.since(start), lines)
      }))
    })
    Test.equal(took, Duration.seconds(1))
    Test.equal(lines, (`${who} at ${want}`, `${who} at ${want}`))
    Test.equal(entries->Array.map(e => e.fields), [[("who", who)], [("who", who)]])
  }
}

let testA = () => check("a", 0, "1970-01-01T00:00:01.000Z")

let testB = () => check("b", 1767225600000, "2026-01-01T00:00:01.000Z")

let testOutside = () => {
  for _ in [1, 2, 3, 4, 5] {
    let start = Time.now()
    Task.sleep(~ms=20)
    Test.equal(Time.since(start) >= Duration.milliseconds(20), true)
    Test.equal(Date.getTime(Date.make()) > 1700000000000, true)
    Test.equal(Env.get("HEX_WHO"), None)
    Test.equal(Env.get("PATH")->Option.isSome, true)
  }
}

let testTimeout = () => {
  let start = Time.now()
  let (got, took) = Time.withFixed(start, () => {
    let got = Task.timeout(~ms=10, () => Task.sleep(~ms=60000))
    (got, Time.since(start))
  })
  Test.equal(got, Error(Timeout))
  Test.equal(took, Duration.milliseconds(10))
  let seen = Time.withFixed(start, () => Task.scope(s => {
    let seen = Shared.make(Duration.seconds(0))
    Time.advance(Duration.seconds(5))
    Task.spawn(s, () => { let _ = Shared.update(seen, _ => Time.since(start)) })
    seen
  }))
  Test.equal(Shared.get(seen), Duration.seconds(5))
  Test.equal(Time.since(start) < Duration.seconds(5), true)
}

let testRuntimeEntries = () => {
  let (status, entries) = Log.collect(() => {
    Http.test(Report.app(), Http.Request.get("/boom")).status
  })
  Test.equal(status, 500)
  Test.equal(entries->Array.map(e => (e.level, e.msg)), [("ERROR", "request panicked")])
}

let testLetGo = () => {
  let start = Time.now()
  let fixed = Task.isolate(() => Time.withFixed(at(0), () => panic("clock")))
  Test.equal(Result.isError(fixed), true)
  Test.equal(Time.since(start) < Duration.seconds(60), true)
  let vars = Task.isolate(() => Env.withVars([], () => panic("vars")))
  Test.equal(Result.isError(vars), true)
  Test.equal(Env.get("PATH")->Option.isSome, true)
  let logs = Task.isolate(() => Log.collect(() => panic("logs")))
  Test.equal(Result.isError(logs), true)
  let advanced = Task.isolate(() => Time.advance(Duration.seconds(1)))
  Test.equal(advanced, Error({message: "Time.advance moves the clock of Time.withFixed, outside it"}))
}
"#;
    let run = hex_test(
        "overrides",
        &[
            (
                "src/main.hex",
                "pub let main = (_args: array<string>): result<unit, Error.t> => Ok()\n",
            ),
            ("src/report.hex", report),
            ("src/report.test.hex", tests),
        ],
        &["-v"],
    );
    assert_eq!(run.stderr, "");
    assert_eq!(run.status, 0, "{}", run.stdout);
    for name in [
        "testA",
        "testB",
        "testOutside",
        "testTimeout",
        "testRuntimeEntries",
        "testLetGo",
    ] {
        assert!(
            run.stdout.contains(&format!("--- PASS: {name}")),
            "{name}:\n{}",
            run.stdout
        );
    }
}

#[test]
fn top_level_values_across_files() {
    // Values are computed before `main`, a module after the modules it
    // uses, and each file in order (D15); two modules may use one name.
    let dir = workdir("values");
    std::fs::write(
        dir.join("config.hex"),
        r#"let _ = Console.log("init config")
pub let port = 8080
pub let name = "app"
pub let hosts = ["a", "b"]
pub let empty = []
pub let label = (s: string) => `${name}:${s}`
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("util.hex"),
        r#"let _ = Console.log("init util")
pub let name = "util"
pub let banner = `${Config.name} on ${Config.port}`
pub let (lo, hi) = (1, Config.port + 1)
pub let tagged = Config.hosts->Array.map(Config.label)
"#,
    )
    .unwrap();
    let file = dir.join("app.hex");
    std::fs::write(
        &file,
        r#"let _ = Console.log("init app")
let greeting = Util.banner
let twice = greeting->String.length * 2

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(`${greeting} ${twice} ${Util.name} ${Config.name}`)
  Console.log(`${Util.lo} ${Util.hi} ${Util.tagged}`)
  let names: array<string> = Config.empty
  let counts: array<int> = Config.empty
  Console.log(`${Array.length(names)} ${Array.length(counts)} ${Config.label("x")}`)
  Ok()
}
"#,
    )
    .unwrap();
    let run = run_file(&dir, &file, &[]);
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "init config\ninit util\ninit app\napp on 8080 22 util app\n\
         1 8081 [\"app:a\", \"app:b\"]\n0 0 app:x\n"
    );
    assert_eq!(run.status, 0);
}

#[test]
fn a_panic_before_main_exits_with_101() {
    let source = "let xs = [1, 2]\nlet third = xs->Array.unsafeGet(2)\n\
                  pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
                  Console.log(third)\n  Ok()\n}\n";
    for (build, run) in runs("init_panic", source, &[]) {
        assert_eq!(run.stdout, "", "{build}");
        assert!(
            run.stderr
                .starts_with("panic: index 2 out of bounds for array of length 2\n  at "),
            "{build}: {}",
            run.stderr
        );
        assert!(
            run.stderr.trim_end().ends_with("init_panic.hex:2:13"),
            "{build}: {}",
            run.stderr
        );
        assert_eq!(run.status, 101, "{build}");
    }
}

#[test]
fn hash_map_set_and_map() {
    // Derived Hash (SameValueZero), HashMap and HashSet changed in place,
    // Map persistent, Show in insertion or key order, and copy-on-write
    // when a collection is shared (D9, D40, D48, D49, T58).
    let run = run(
        "hashmap",
        r#"type point = {x: int, y: int}
type box = {n: float}
type holder = {name: string, mut items: Map.t<string, int>}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(`${hash(0.0) == hash(-0.0)} ${hash(0.0 / 0.0) == hash(0.0 / 0.0)} ${hash(1) == hash(1)} ${hash(1) != hash(2)}`)
  Console.log(`${hash(1) >= 0} ${hash(-5) >= 0} ${hash("a") == hash("a")} ${hash([1, 2]) == hash([1, 2])} ${hash([1, 2]) != hash([2, 1])}`)
  Console.log(`${hash(1i128) == hash(1i128)} ${hash(1u128) >= 0} ${hash({x: 1, y: 2}) == hash({x: 1, y: 2})} ${hash({x: 1, y: 2}) != hash({x: 2, y: 1})}`)
  let empty: Map.t<int, int> = Map.make()
  let noSet: Set.t<int> = Set.make()
  Console.log(empty)
  Console.log(noSet)
  let mut m = Map.fromEntries([(2, "b"), (1, "a")])
  Console.log(m)
  m->Map.set(1, "z")
  Console.log(m)
  Console.log(`${m->Map.get(1)} ${m->Map.get(3)} ${m->Map.size} ${m->Map.keys} ${m->Map.values}`)
  Console.log(`${m->Map.delete(2)} ${m} ${m->Map.delete(2)}`)
  let mut grown = Map.make()
  for i in 1 to 20 { grown->Map.set(i, i * 10) }
  let mut found = 0
  for i in 1 to 20 {
    if grown->Map.get(i) == Some(i * 10) { found = found + 1 }
  }
  for i in 1 to 10 { let _ = grown->Map.delete(i) }
  grown->Map.set(10, 7)
  Console.log(`${found} ${grown->Map.size} ${grown->Map.get(10)} ${grown->Map.get(11)} ${grown->Map.get(1)}`)
  let mut floats = Map.make()
  floats->Map.set(-0.0, "neg")
  floats->Map.set(0.0, "pos")
  floats->Map.set(0.0 / 0.0, "nan")
  floats->Map.set(0.0 / 0.0, "nan2")
  Console.log(`${floats->Map.get(0.0)} ${floats->Map.get(0.0 / 0.0)} ${floats->Map.size}`)
  let a = Map.fromEntries([(1, "a"), (2, "b")])
  let b = Map.fromEntries([(2, "b"), (1, "a")])
  let c = Map.fromEntries([(1, "a")])
  Console.log(`${a == b} ${a == c} ${compare(a, b)} ${compare(c, a)} ${compare(a, Map.fromEntries([(1, "c"), (2, "b")]))}`)
  let mut cow = Map.fromEntries([("x", 1)])
  let saved = cow
  cow->Map.set("y", 2)
  Console.log(`${saved} ${cow}`)
  let mut xs = [Map.make()]
  xs[0]->Map.set(1, "a")
  let shared = xs->Array.unsafeGet(0)
  xs[0]->Map.set(2, "b")
  Console.log(`${shared} ${xs->Array.unsafeGet(0)}`)
  let mut boxes = Map.make()
  boxes->Map.set({n: 0.0}, "z")
  boxes->Map.set({n: -0.0}, "zz")
  boxes->Map.set({n: 0.0 / 0.0}, "nan")
  Console.log(`${boxes->Map.get({n: 0.0})} ${boxes->Map.get({n: 0.0 / 0.0})} ${boxes->Map.size}`)
  let left = Map.fromEntries([(1, "a"), (2, "b")])
  let right = Map.fromEntries([(2, "b"), (1, "a")])
  let mut outer = Map.make()
  outer->Map.set(left, "yes")
  let mut key = Map.fromEntries([(1, "a")])
  outer->Map.set(key, "one")
  key->Map.set(3, "c")
  Console.log(`${outer->Map.get(right)} ${outer->Map.get(Map.fromEntries([(1, "a")]))} ${outer->Map.get(key)}`)
  let mut set = Set.fromArray([1, 2, 2, 3])
  set->Set.add(3)
  set->Set.add(4)
  Console.log(`${set} ${set->Set.has(2)} ${set->Set.delete(2)} ${set} ${set->Set.has(2)} ${Set.size(set)}`)
  Console.log(`${Set.fromArray([3, 1]) == Set.fromArray([1, 3, 3])}`)
  let mut js = Map.fromEntries([(5, "e"), (1, "a"), (3, "c"), (3, "c2")])
  let mut total = 0
  js->Map.forEach((value, key) => total = total + key + String.length(value))
  Console.log(`${js} ${js->Map.has(3)} ${js->Map.has(9)} ${js->Map.entries} ${total}`)
  Console.log(`${js->Map.delete(1)} ${js->Map.delete(1)} ${js->Map.size}`)
  let kept = js
  js->Map.clear
  Console.log(`${js} ${js->Map.size} ${kept->Map.size} ${kept}`)
  let evens = Set.fromArray([2, 4, 6])
  let small = Set.fromArray([1, 2, 3, 4])
  Console.log(`${evens->Set.union(small)} ${evens->Set.intersection(small)} ${evens->Set.difference(small)} ${evens}`)
  Console.log(`${Set.fromArray([2, 4])->Set.isSubsetOf(evens)} ${small->Set.isSubsetOf(evens)} ${small->Set.values}`)
  let mut seen = []
  small->Set.forEach(x => seen->Array.push(x * 10))
  let mut emptied = small
  emptied->Set.clear
  Console.log(`${seen} ${emptied} ${small->Set.size}`)
  let mut holder = {name: "a", items: Map.fromEntries([("x", 1)])}
  let old = holder
  holder.items->Map.set("y", 2)
  Console.log(`${old} ${holder}`)
  Ok()
}
"#,
        &[],
    );
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "\
true true true true
true true true true true
true true true true
Map.fromEntries([])
Set.fromArray([])
Map.fromEntries([(2, \"b\"), (1, \"a\")])
Map.fromEntries([(2, \"b\"), (1, \"z\")])
Some(\"z\") None 2 [2, 1] [\"b\", \"z\"]
true Map.fromEntries([(1, \"z\")]) false
20 11 Some(7) Some(110) None
Some(\"pos\") Some(\"nan2\") 2
true false 0 -1 -1
Map.fromEntries([(\"x\", 1)]) Map.fromEntries([(\"x\", 1), (\"y\", 2)])
Map.fromEntries([(1, \"a\")]) Map.fromEntries([(1, \"a\"), (2, \"b\")])
Some(\"zz\") Some(\"nan\") 2
Some(\"yes\") Some(\"one\") None
Set.fromArray([1, 2, 3, 4]) true true Set.fromArray([1, 3, 4]) false 3
true
Map.fromEntries([(5, \"e\"), (1, \"a\"), (3, \"c2\")]) true false [(5, \"e\"), (1, \"a\"), (3, \"c2\")] 13
true false 2
Map.fromEntries([]) 0 2 Map.fromEntries([(5, \"e\"), (3, \"c2\")])
Set.fromArray([2, 4, 6, 1, 3]) Set.fromArray([2, 4]) Set.fromArray([6]) Set.fromArray([2, 4, 6])
true false [1, 2, 3, 4]
[10, 20, 30, 40] Set.fromArray([]) 4
{name: \"a\", items: Map.fromEntries([(\"x\", 1)])} {name: \"a\", items: Map.fromEntries([(\"x\", 1), (\"y\", 2)])}
"
    );
    assert_eq!(run.status, 0);
}

#[test]
fn maps_and_sets_are_equal_by_their_contents() {
    // FV12, D267 (f): `Formal.verify` finds a state again by `==` and
    // `hash`, so two `Map` or `Set` values with the same contents must be
    // one value whatever their history: filled in another order, with
    // keys added and deleted on the way, grown past a resize and deleted
    // back to three keys, and nested in a `Set`, a `Map` or a record; and
    // different contents are still different. One value means
    // equal both ways, one hash, one member of a `Set` and one key of a
    // `Map`.
    let run = run(
        "same-contents",
        r#"type state = {sessions: Map.t<string, int>, revoked: Set.t<string>}

// Whether `a` and `b` are one value to `Formal.verify`: equal, with one hash,
// found as one member of a `Set` and as one key of a `Map`.
let same = (a: 'a, b: 'a): bool where 'a: Eq, 'a: Hash => {
  let mut seen = Set.make()
  seen->Set.add(a)
  seen->Set.add(b)
  let mut keyed = Map.make()
  keyed->Map.set(a, 1)
  a == b
    && b == a
    && hash(a) == hash(b)
    && seen->Set.size == 1
    && seen->Set.has(b)
    && keyed->Map.get(b) == Some(1)
}

let check = (label: string, ok: bool) => Console.log(`${label} ${ok}`)

pub let main = (_args: array<string>): result<unit, Error.t> => {
  // Insertion orders.
  let up = Map.fromEntries([(1, "a"), (2, "b"), (3, "c")])
  let down = Map.fromEntries([(3, "c"), (2, "b"), (1, "a")])
  let mut middle = Map.make()
  for k in [2, 3, 1] { middle->Map.set(k, ["a", "b", "c"]->Array.unsafeGet(k - 1)) }
  check("map order", same(up, down) && same(up, middle) && compare(up, down) == 0)
  check("set order", same(Set.fromArray([1, 2, 3]), Set.fromArray([3, 1, 2])))

  // Insert-then-delete histories, a key set again with another value, and
  // a map cleared and filled again.
  let mut deleted = Map.make()
  for k in 1 to 9 { deleted->Map.set(k, "x") }
  for k in 4 to 9 { let _ = deleted->Map.delete(k) }
  deleted->Map.set(1, "a")
  deleted->Map.set(3, "c")
  deleted->Map.set(2, "b")
  let mut again = Map.fromEntries([(3, "c"), (1, "a")])
  let _ = again->Map.delete(3)
  again->Map.set(2, "b")
  again->Map.set(3, "c")
  let mut cleared = Map.fromEntries([(7, "q"), (1, "z")])
  cleared->Map.clear
  for k in [3, 2, 1] { cleared->Map.set(k, ["a", "b", "c"]->Array.unsafeGet(k - 1)) }
  check("map history", same(up, deleted) && same(up, again) && same(up, cleared))
  let mut s = Set.fromArray([5, 4, 3, 2, 1])
  let _ = s->Set.delete(5)
  let _ = s->Set.delete(4)
  let _ = s->Set.delete(1)
  s->Set.add(1)
  check("set history", same(Set.fromArray([1, 2, 3]), s))
  check("unequal", up != Map.fromEntries([(1, "a"), (2, "b")]) && up != Map.fromEntries([(1, "a"), (2, "b"), (3, "d")]))
  // FV16a: values swapped between keys hash differently.
  let ab = Map.fromEntries([("a", 1), ("b", 0)])
  let ba = Map.fromEntries([("a", 0), ("b", 1)])
  check("swapped", ab != ba && hash(ab) != hash(ba) && same(ab, Map.fromEntries([("b", 0), ("a", 1)])))

  // Growth past a resize and back.
  let mut big = Map.make()
  for k in 1 to 5000 { big->Map.set(5001 - k, "x") }
  for k in 4 to 5000 { let _ = big->Map.delete(k) }
  for k in 1 to 3 { big->Map.set(k, ["a", "b", "c"]->Array.unsafeGet(k - 1)) }
  check("map resize", same(up, big))
  let mut bigSet = Set.make()
  for k in 1 to 5000 { bigSet->Set.add(k) }
  for k in 1 to 5000 { if k > 3 { let _ = bigSet->Set.delete(k) } }
  check("set resize", same(Set.fromArray([3, 2, 1]), bigSet))
  let mut grownBoth = Map.make()
  let mut grownOne = Map.make()
  for k in 1 to 3000 { grownBoth->Map.set(k, k * 2) }
  for k in 1 to 3000 { grownOne->Map.set(3001 - k, (3001 - k) * 2) }
  check("large", same(grownBoth, grownOne))

  // Nested: a `Map` in a `Set`, a `Set` in a `Map`, and records holding
  // them.
  check("map in set", same(Set.fromArray([up, Map.make()]), Set.fromArray([Map.make(), down, deleted])))
  check("set in map", same(
    Map.fromEntries([("k", Set.fromArray([1, 2])), ("j", Set.make())]),
    Map.fromEntries([("j", Set.fromArray([])), ("k", Set.fromArray([2, 1, 2]))]),
  ))
  let mut sessions = Map.fromEntries([("s2", 8), ("s1", 7), ("s3", 9)])
  let _ = sessions->Map.delete("s3")
  let mut revoked = Set.fromArray(["k2"])
  revoked->Set.add("k1")
  let one: state = {sessions: Map.fromEntries([("s1", 7), ("s2", 8)]), revoked: Set.fromArray(["k1", "k2"])}
  let other: state = {sessions, revoked}
  check("record", same(one, other))
  check("records in set", same(Set.fromArray([one, other]), Set.fromArray([other])))
  check("record unequal", one != {...other, revoked: Set.fromArray(["k1"])})
  Ok()
}"#,
        &[],
    );
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "map order true\nset order true\nmap history true\nset history true\n\
         unequal true\nswapped true\nmap resize true\nset resize true\nlarge true\n\
         map in set true\nset in map true\nrecord true\nrecords in set true\n\
         record unequal true\n"
    );
    assert_eq!(run.status, 0);
}

#[test]
fn map_update_changes_the_value_in_place() {
    // D319, T252: `Map.update` looks the key up once and returns the new
    // value; a new key goes at the end. The map is copied first when it is
    // held elsewhere: a saved map, and a closure that reads it, see the old
    // value. It works on fields and elements, with values of every kind.
    // A panic in `f` stops its task, and inside `Shared.modify` leaves the
    // old value; the slot left empty while `f` ran is never read, and
    // nothing is released twice or left (HEX_LEAK_CHECK).
    let run = run(
        "mapupdate",
        r#"type point = {x: float, y: float}
type holder = {name: string, mut groups: Map.t<string, array<int>>}

let shown = (r: result<'a, Task.panic>): string where 'a: Show =>
  switch r {
  | Ok(v) => `ok ${v}`
  | Error(p) => `panic: ${p.message}`
  }

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let mut counts = Map.make()
  for word in ["a", "b", "a", "c", "a"] {
    let _ = counts->Map.update(word, 0, n => n + 1)
  }
  let tenfold = counts->Map.update("b", 0, n => n * 10)
  Console.log(`${counts} ${tenfold} ${counts->Map.update("d", 5, n => n)}`)

  let mut groups = Map.fromEntries([("x", [1])])
  let saved = groups
  let added = groups->Map.update("x", [], (mut xs) => {
    xs->Array.push(groups->Map.get("x")->Option.getOr([])->Array.length + 1)
    xs
  })
  Console.log(`${added} ${groups} ${saved}`)
  let alone = groups->Map.update("x", [], (mut xs) => {
    xs->Array.push(3)
    xs
  })
  Console.log(`${alone} ${groups} ${saved}`)

  let mut holder = {name: "h", groups: Map.make()}
  let old = holder
  for i in 1 to 4 {
    let _ = holder.groups->Map.update(if i % 2 == 0 { "even" } else { "odd" }, [], (mut xs) => {
      xs->Array.push(i)
      xs
    })
  }
  Console.log(`${old} ${holder}`)
  let mut maps = [Map.fromEntries([(1, "a long text value here")])]
  let kept = maps->Array.unsafeGet(0)
  let _ = maps[0]->Map.update(1, "", s => `${s}!`)
  let _ = maps[0]->Map.update(2, "fresh", s => `${s} value`)
  Console.log(`${kept} ${maps->Array.unsafeGet(0)}`)
  let mut points = Map.make()
  let _ = points->Map.update("p", {x: 1.5, y: 0.0}, p => {...p, y: p.y + 2.0})
  let _ = points->Map.update("p", {x: 0.0, y: 0.0}, p => {...p, x: p.x * 2.0})
  let mut floats = Map.make()
  let _ = floats->Map.update(-0.0, 0.25, f => f * 2.0)
  let half = floats->Map.update(0.0, 1.0, f => f + 1.0)
  Console.log(`${points} ${floats} ${half}`)

  let big = Map.fromEntries([("k", [1, 2]), ("j", [3])])
  Console.log(shown(Task.isolate(() => {
    let mut mine = big
    mine->Map.update("k", [], (mut xs) => {
      xs->Array.push(9)
      if Array.length(xs) > 2 { panic("in f, shared") } else { xs }
    })
  })))
  Console.log(shown(Task.isolate(() => {
    let mut mine = Map.fromEntries([("k", ["a text that is long", "another"])])
    mine->Map.update("k", [], (mut xs) => {
      xs->Array.push("third of them")
      if Array.length(xs) > 2 { panic("in f, alone") } else { xs }
    })
  })))
  let state = Shared.make(big)
  Console.log(shown(Task.isolate(() => state->Shared.modify((mut m) =>
    m->Map.update("j", [], (mut xs) => {
      xs->Array.push(4)
      if Array.length(xs) > 1 { panic("in modify") } else { xs }
    })
  ))))
  let grown = state->Shared.modify((mut m) =>
    m->Map.update("j", [], (mut xs) => {
      xs->Array.push(5)
      xs
    })
  )
  Console.log(`${big} ${state->Shared.get} ${grown}`)
  Ok()
}
"#,
        &[],
    );
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "\
Map.fromEntries([(\"a\", 3), (\"b\", 10), (\"c\", 1)]) 10 5
[1, 2] Map.fromEntries([(\"x\", [1, 2])]) Map.fromEntries([(\"x\", [1])])
[1, 2, 3] Map.fromEntries([(\"x\", [1, 2, 3])]) Map.fromEntries([(\"x\", [1])])
{name: \"h\", groups: Map.fromEntries([])} {name: \"h\", groups: Map.fromEntries([(\"odd\", [1, 3]), (\"even\", [2, 4])])}
Map.fromEntries([(1, \"a long text value here\")]) Map.fromEntries([(1, \"a long text value here!\"), (2, \"fresh value\")])
Map.fromEntries([(\"p\", {x: 3.0, y: 2.0})]) Map.fromEntries([(-0.0, 1.5)]) 1.5
panic: in f, shared
panic: in f, alone
panic: in modify
Map.fromEntries([(\"k\", [1, 2]), (\"j\", [3])]) Map.fromEntries([(\"k\", [1, 2]), (\"j\", [3, 5])]) [3, 5]
"
    );
    assert_eq!(run.status, 0);
}

#[test]
fn map_update_groups_without_copying() {
    // D319, T252: grouping with `get`, `push` and `set` copies the array
    // at every `push`, because the map still holds it; `Map.update` gives
    // `f` the array with no other holder, so nothing is copied. Counted
    // with `HEX_PROF`, which records every copy-on-write copy of an array.
    let source = r#"pub let main = (args: array<string>): result<unit, Error.t> => {
  let n = 20000
  let mut m: Map.t<int, array<int>> = Map.make()
  if args->Array.unsafeGet(0) == "update" {
    for i in 0 to n - 1 {
      let _ = m->Map.update(i % 10, [], (mut xs) => {
        xs->Array.push(i)
        xs
      })
    }
  } else {
    for i in 0 to n - 1 {
      let mut xs = m->Map.get(i % 10)->Option.getOr([])
      xs->Array.push(i)
      m->Map.set(i % 10, xs)
    }
  }
  let mut total = 0
  m->Map.forEach((xs, _) => total = total + Array.length(xs))
  Console.log(total)
  Ok()
}
"#;
    let copies = |mode: &str| {
        let prof = std::env::temp_dir().join(format!(
            "hex-e2e-{}-groupcopies-{mode}.prof",
            std::process::id()
        ));
        let path = prof.to_str().unwrap();
        let run = run_with_env(
            &format!("groupcopies{mode}"),
            source,
            &[mode],
            &[("HEX_PROF", path)],
        );
        assert_eq!((run.status, run.stderr.as_str()), (0, ""), "{mode}");
        assert_eq!(run.stdout, "20000\n", "{mode}");
        let text = std::fs::read_to_string(&prof).unwrap();
        let _ = std::fs::remove_file(&prof);
        text.lines()
            .filter_map(|line| line.strip_prefix("copy "))
            .map(|rest| rest.split(' ').next().unwrap().parse::<u64>().unwrap())
            .sum::<u64>()
    };
    let by_update = copies("update");
    let by_set = copies("set");
    assert!(by_update < 20, "{by_update} copies with Map.update");
    // Every `push` but the first of each key.
    assert!(by_set >= 19990, "{by_set} copies with get, push and set");
}

#[test]
fn shared_map_takes_changes_from_many_tasks() {
    // D320, T252: eight tasks change one `SharedMap` at once, with `set`,
    // `update` and `delete`; every change lands once, a value grows in
    // place under its part's lock, a panic in `update`'s `f` leaves the
    // map as it was, and reads in the tasks see what is there. Show and
    // `entries` cover every part; nothing is left (HEX_LEAK_CHECK).
    let run = run(
        "sharedmap",
        r#"let shown = (r: result<'a, Task.panic>): string where 'a: Show =>
  switch r {
  | Ok(v) => `ok ${v}`
  | Error(p) => `panic: ${p.message}`
  }

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let names: SharedMap.t<int, string> = SharedMap.make()
  let hits = SharedMap.make()
  let lists = SharedMap.make()
  let seen = Shared.make(0)
  Task.scope(s => {
    for w in 0 to 7 {
      s->Task.spawn(() => {
        for i in 0 to 999 {
          let k = (i * 8 + w) % 500
          names->SharedMap.set(k, `name number ${k} from the tasks`)
          let _ = hits->SharedMap.update(k % 10, 0, n => n + 1)
          let _ = lists->SharedMap.update(w, [], (mut xs) => {
            xs->Array.push(i)
            xs
          })
          if names->SharedMap.has(k) { let _ = seen->Shared.update(n => n + 1) }
        }
      })
    }
  })
  let mut total = 0
  hits->SharedMap.forEach((v, _) => total = total + v)
  let mut lengths = []
  for w in 0 to 7 { lengths->Array.push(lists->SharedMap.get(w)->Option.getOr([])->Array.length) }
  Console.log(`${SharedMap.size(names)} ${total} ${hits->SharedMap.get(3)} ${lengths} ${seen->Shared.get}`)
  Console.log(names->SharedMap.get(7))
  Console.log(lists->SharedMap.get(2)->Option.getOr([])->Array.slice(0, 4))
  Task.scope(s => {
    for w in 0 to 3 {
      s->Task.spawn(() => {
        for k in 0 to 499 {
          if k % 4 == w { let _ = names->SharedMap.delete(k) }
        }
      })
    }
  })
  Console.log(`${SharedMap.size(names)} ${names->SharedMap.delete(7)} ${names->SharedMap.has(7)}`)
  Console.log(shown(Task.isolate(() => hits->SharedMap.update(3, 0, n => if n > 0 { panic("in f") } else { n }))))
  Console.log(hits->SharedMap.get(3))
  let pairs = hits->SharedMap.entries->Array.toSorted(compare)
  Console.log(`${hits} ${pairs->Array.length} ${pairs->Array.unsafeGet(0)} ${pairs->Array.unsafeGet(9)}`)
  Ok()
}
"#,
        &[],
    );
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "\
500 8000 Some(800) [1000, 1000, 1000, 1000, 1000, 1000, 1000, 1000] 8000
Some(\"name number 7 from the tasks\")
[0, 1, 2, 3]
0 false false
panic: in f
Some(800)
<SharedMap> 10 (0, 800) (9, 800)
"
    );
    assert_eq!(run.status, 0);
}

#[test]
fn hash_map_remove_keeps_order() {
    // Removing leaves a hole that the next rehash drops, so removal does
    // not shift every entry (T59a). Order, copies and lookups stay right.
    let run = run(
        "hashremove",
        r#"pub let main = (_args: array<string>): result<unit, Error.t> => {
  let mut m = Map.make()
  for i in 1 to 100 { m->Map.set(i, i * 10) }
  for i in 1 to 90 { let _ = m->Map.delete(i) }
  Console.log(`${m->Map.keys} ${m->Map.size} ${m->Map.get(95)} ${m->Map.get(5)}`)
  let _ = m->Map.delete(93)
  m->Map.set(93, 0)
  m->Map.set(1, 1)
  Console.log(m->Map.keys)
  let saved = m
  let _ = m->Map.delete(94)
  Console.log(`${saved->Map.size} ${m->Map.size} ${saved == m}`)
  let mut z = Map.fromEntries([(-0.0, "a")])
  z->Map.set(0.0, "b")
  Console.log(z)
  let mut churn = Map.make()
  for i in 1 to 1000 {
    churn->Map.set(i % 3, i)
    let _ = churn->Map.delete((i + 1) % 3)
  }
  Console.log(churn)
  Ok()
}
"#,
        &[],
    );
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "\
[91, 92, 93, 94, 95, 96, 97, 98, 99, 100] 10 Some(950) None
[91, 92, 94, 95, 96, 97, 98, 99, 100, 93, 1]
11 10 false
Map.fromEntries([(0.0, \"b\")])
Map.fromEntries([(0, 999), (1, 1000)])
"
    );
    assert_eq!(run.status, 0);
}

#[test]
fn hash_map_edges_keep_insertion_order() {
    // T253: slots of a power-of-two length with part of the hash in them,
    // and iteration without a copy of the entries. Order is still JS's:
    // a key removed and set again goes to the end, one set again stays.
    let run = run(
        "hashedges",
        r#"pub let main = (_args: array<string>): result<unit, Error.t> => {
  // Removed and set again, a key goes to the end; set again, it stays.
  let mut m = Map.fromEntries([(1, "a"), (2, "b"), (3, "c")])
  let _ = m->Map.delete(2)
  m->Map.set(2, "B")
  m->Map.set(1, "A")
  Console.log(m)
  // Negative keys and the extremes.
  let mut n = Map.make()
  for k in [-1, -2, 0, Int.minValue, Int.maxValue, -8, 8] { n->Map.set(k, 1) }
  let _ = n->Map.delete(Int.minValue)
  n->Map.set(-2, 2)
  Console.log(`${n->Map.keys} ${n->Map.get(Int.maxValue)} ${n->Map.has(Int.minValue)}`)
  // Growing far past the first capacity, with keys whose low bits agree.
  let mut g = Map.make()
  for i in 0 to 4999 { g->Map.set(i * 1024 - 2500000, i) }
  let mut ok = g->Map.size == 5000 && !(g->Map.has(1))
  let keys = g->Map.keys
  for i in 0 to 4999 {
    if g->Map.get(i * 1024 - 2500000) != Some(i) || keys->Array.unsafeGet(i) != i * 1024 - 2500000 {
      ok = false
    }
  }
  Console.log(ok)
  // Removing and setting again without growing: tombstones, then holes.
  let mut c = Map.make()
  for i in 0 to 5 { c->Map.set(i, i) }
  for round in 1 to 200 {
    let _ = c->Map.delete((round * 5) % 6)
    c->Map.set((round * 5) % 6, round)
    if round % 7 == 0 { let _ = c->Map.delete(round % 6) }
  }
  Console.log(c)
  // Iterating a map with holes.
  let mut h = Map.make()
  for i in 1 to 20 { h->Map.set(i, i * i) }
  for i in 1 to 20 {
    if i % 3 != 0 { let _ = h->Map.delete(i) }
  }
  let mut seen = []
  h->Map.forEach((v, k) => seen->Array.push(`${k}:${v}`))
  Console.log(`${h->Map.keys} ${h->Map.values} ${h->Map.entries} ${seen}`)
  let mut pairs = []
  for (k, v) in h { pairs->Array.push(k + v) }
  Console.log(pairs)
  // A set: removed and added again, negative values, growing.
  let mut s = Set.fromArray([3, -1, 2])
  let _ = s->Set.delete(3)
  s->Set.add(3)
  s->Set.add(-1)
  for i in 0 to 999 { s->Set.add(-i) }
  let mut sum = 0
  s->Set.forEach(v => sum = sum + v)
  let first = s->Set.values->Array.slice(0, 6)
  Console.log(`${s->Set.size} ${sum} ${first} ${s->Set.has(-999)} ${s->Set.has(1)}`)
  for i in 0 to 999 {
    if i % 2 == 0 { let _ = s->Set.delete(-i) }
  }
  let mut order = []
  for v in s { order->Array.push(v) }
  Console.log(`${s->Set.size} ${order->Array.slice(0, 6)}`)
  Ok()
}
"#,
        &[],
    );
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "\
Map.fromEntries([(1, \"A\"), (3, \"c\"), (2, \"B\")])
[-1, -2, 0, 9223372036854775807, -8, 8] Some(1) false
true
Map.fromEntries([(3, 195), (2, 196), (1, 197), (0, 198), (5, 199), (4, 200)])
[3, 6, 9, 12, 15, 18] [9, 36, 81, 144, 225, 324] [(3, 9), (6, 36), (9, 81), (12, 144), (15, 225), (18, 324)] [\"3:9\", \"6:36\", \"9:81\", \"12:144\", \"15:225\", \"18:324\"]
[12, 42, 90, 156, 240, 342]
1002 -499495 [-1, 2, 3, 0, -2, -3] true false
502 [-1, 2, 3, -3, -5, -7]
"
    );
    assert_eq!(run.status, 0);
}

#[test]
fn hash_map_removed_entries_are_dropped_at_once() {
    // T263 (D316): keys and values are arrays of their own, and a removed
    // one is replaced by a value that is not an object. It is dropped at
    // once, so the channel of the last sender ends, and the holes go
    // through copies, `Shared`, an arena and another task.
    let run = run(
        "hashholes",
        r#"type item = {name: string, tags: array<string>}

let nameOf = (i: int): string =>
  if i % 2 == 0 { `k${i}` } else { `a key long enough to live on the heap ${i}` }

// 40 entries, 14 removed: too few holes for a rehash, so they stay.
let build = (): Map.t<string, item> => {
  let mut m = Map.make()
  for i in 0 to 39 {
    let name = nameOf(i)
    m->Map.set(name, {name, tags: [`t${i}`, "x"]})
  }
  for i in 0 to 39 {
    if i % 3 == 0 { let _ = m->Map.delete(nameOf(i)) }
  }
  m
}

let describe = (m: Map.t<string, item>): string => {
  let mut names = 0
  for k in m->Map.keys { names = names + String.length(k) }
  let tags = switch m->Map.get(nameOf(7)) {
  | Some(item) => item.tags
  | None => []
  }
  `${Map.size(m)} ${names} ${tags} ${m->Map.has(nameOf(9))}`
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  // The last sender, removed from a map, is dropped at once: the channel
  // ends there.
  let (tx, rx) = Channel.bounded(1)
  let (other, _) = Channel.bounded(1)
  let mut senders = Map.make()
  senders->Map.set("a", tx)
  senders->Map.set("b", other)
  Console.log(senders->Map.delete("a"))
  let none: option<int> = rx->Channel.receive
  Console.log(`${none} ${Map.size(senders)}`)
  // A map with holes, copied before a change, and as a value.
  let m = build()
  let mut changed = m
  let _ = changed->Map.delete(nameOf(1))
  changed->Map.set("added", {name: "added", tags: []})
  Console.log(`${describe(m)} | ${describe(changed)} | ${m == build()} ${m == changed}`)
  Console.log(hash(m) == hash(build()))
  // In `Shared`, changed there and read back.
  let shared = Shared.make(build())
  let _ = Shared.update(shared, map => {
    let mut map = map
    let _ = map->Map.delete(nameOf(7))
    map->Map.set(nameOf(0), {name: "back", tags: ["b"]})
    map
  })
  Console.log(describe(Shared.get(shared)))
  // Built in an arena and kept after it.
  let kept = Arena.scope(() => build())
  Console.log(describe(kept))
  // Built in another task and sent over a channel.
  let (out, inbox) = Channel.bounded(1)
  Task.scope(s => s->Task.spawn(() => out->Channel.send(build())))
  switch inbox->Channel.receive {
  | Some(sent) => Console.log(describe(sent))
  | None => Console.log("nothing")
  }
  // A set of strings with holes.
  let mut set = Set.fromArray(["one", "two", "a string longer than a word"])
  let _ = set->Set.delete("two")
  Console.log(`${set} ${set->Set.values}`)
  Ok()
}
"#,
        &[],
    );
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "\
true
None 1
26 553 [\"t7\", \"x\"] false | 26 519 [\"t7\", \"x\"] false | true false
true
26 516 [] false
26 553 [\"t7\", \"x\"] false
26 553 [\"t7\", \"x\"] false
Set.fromArray([\"one\", \"a string longer than a word\"]) [\"one\", \"a string longer than a word\"]
"
    );
    assert_eq!(run.status, 0);
}

#[test]
fn flags_parse_without_a_server() {
    // The flag part of `examples/todo-api/src/main.hex`, plus the D39/D48
    // forms: `--name value`, `--name=value`, kebab-case, bool, and errors
    // that name the flag (T59). Values may start with one `-` (T59a), and
    // `--` ends the flags (D52).
    let run = run(
        "flags",
        r#"@deriving(Flag)
type options = {
  port: int,
  verbose: bool,
  name: string,
  rate: float,
  config: option<string>,
  maxConn: int,
}

@deriving(Flag)
type server = {port: int}

@deriving(Flag)
type toggle = {verbose: bool}

let defaults = {
  port: 8080,
  verbose: false,
  name: "hex",
  rate: 1.5,
  config: None,
  maxConn: 4,
}

let show = (o: options): string =>
  `${o.port} ${o.verbose} ${o.name} ${o.rate} ${o.config} ${o.maxConn}`

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let serverDefaults: server = {port: 8080}
  let opts = Flag.parse(["--port", "9090"], ~defaults=serverDefaults)->Error.context("membaca argumen")?
  Console.log(`listening on :${opts.port}`)
  Console.log(Flag.parse(["--help"], ~defaults=serverDefaults)->Error.context("membaca argumen"))
  let again = Flag.parse(["--port", "1", "--port=2"], ~defaults)?
  Console.log(again.port)
  let base = Flag.parse([], ~defaults)?
  Console.log(show(base))
  let full = Flag.parse(
    ["--port", "9", "--verbose", "--name=Ada", "--rate=2.5", "--config", "file", "--max-conn", "8"],
    ~defaults,
  )?
  Console.log(show(full))
  let quiet = Flag.parse(["--verbose=false"], ~defaults={...defaults, verbose: true})?
  Console.log(quiet.verbose)
  Console.log(Flag.parse(["--help"], ~defaults))
  Console.log(Flag.parse(["--port"], ~defaults))
  Console.log(Flag.parse(["--port", "abc"], ~defaults))
  Console.log(Flag.parse(["hello"], ~defaults))
  Console.log(Flag.parse(["-p"], ~defaults))
  Console.log(Flag.parse(["--port", "--verbose"], ~defaults))
  let negative = Flag.parse(["--port", "-5", "--rate", "-0.5", "--name", "-"], ~defaults)?
  Console.log(show(negative))
  Console.log(Flag.parse(["--port="], ~defaults))
  let literal = Flag.parse(["--port", "7"], ~defaults={port: 8080})->Error.context("membaca argumen")?
  Console.log(literal.port)
  let ended = Flag.parse(["--port", "3", "--"], ~defaults)?
  Console.log(ended.port)
  Console.log(Flag.parse(["--", "--port", "3"], ~defaults))
  Console.log(Flag.parse(["--", "-x"], ~defaults))
  Console.log(Flag.parse(["--port", "--", "5"], ~defaults))
  let bare: result<options, Flag.flagError> = Flag.parse([])
  Console.log(bare)
  let off: result<toggle, Flag.flagError> = Flag.parse([])
  let on: result<toggle, Flag.flagError> = Flag.parse(["--verbose"])
  Console.log(`${off} ${on}`)
  Ok()
}
"#,
        &[],
    );
    assert_eq!(run.stderr, "");
    insta::assert_snapshot!(run.stdout);
    assert_eq!(run.status, 0);
}

#[test]
fn json_parse_and_print() {
    // T60, D48: compact printing, strict RFC 8259 parsing, the last of two
    // equal keys wins in the first one's place, and errors name the line and
    // column. Show of `Json.t` is `Json.print`; Show of `decodeError` is its
    // own text.
    let run = run(
        "jsontext",
        r#"let deep = (n: int): string => {
  let mut parts = []
  for _ in 1 to n { parts->Array.push("[") }
  for _ in 1 to n { parts->Array.push("]") }
  Array.join(parts, "")
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let todo = Json.object([
    ("id", Json.int(1)),
    ("title", Json.string("a \"q\" \\ \n\t\u{1}é")),
    ("done", Json.bool(false)),
  ])
  Console.log(Json.print(todo))
  Console.log([Json.null, Json.float(1.5), Json.float(Float.nan), Json.float(1e21), Json.float(-0.0)])
  Console.log(Json.array([1, 2, 3], Json.int))
  let cases = [
    "{\"a\": [1, 2.5, -0, 1e3, true, null], \"b\": {}, \"a\": 7}",
    "\"x\\u00e9\\ud83d\\ude00 é\\/\\b\\f\\r\\t\"",
    "\u{d}\n[1,\u{d}\n2]\t",
    "9223372036854775807",
    "9223372036854775808",
    "-1.5E-3",
    "{title:",
    "[1, 2,]",
    "01",
    "-",
    "1.",
    ".5",
    "+1",
    "tru",
    "\"\\q\"",
    "\"\\ud83d\"",
    "\"\\ude00\"",
    "\"a\u{1}b\"",
    "\"abc",
    "[1 2]",
    "{\"a\" 1}",
    "{\"a\":1,}",
    "[1\n, 2\n x]",
    "",
  ]
  for c in cases {
    switch Json.parse(c) {
    | Ok(json) => Console.log(`ok ${json}`)
    | Error(e) => Console.log(`error ${e}`)
    }
  }
  Console.log(Json.parse(deep(128))->Result.map(_ => "128 levels"))
  Console.log(Json.parse(deep(129)))
  Console.log(Json.parse("[1, {\"a\": null}]") == Json.parse("[1,{\"a\":null}]"))
  Ok()
}
"#,
        &[],
    );
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        r#"{"id":1,"title":"a \"q\" \\ \n\t\u0001é","done":false}
[null, 1.5, null, 1e21, -0.0]
[1,2,3]
ok {"a":7,"b":{}}
ok "xé😀 é/\b\f\r\t"
ok [1,2]
ok 9223372036854775807
ok 9223372036854775808
ok -0.0015
error invalid JSON at line 1, column 2: expected a string key
error invalid JSON at line 1, column 7: expected value
error invalid JSON at line 1, column 2: unexpected text after the value
error invalid JSON at line 1, column 2: unexpected end of input
error invalid JSON at line 1, column 3: unexpected end of input
error invalid JSON at line 1, column 1: expected value
error invalid JSON at line 1, column 1: expected value
error invalid JSON at line 1, column 1: expected value
error invalid JSON at line 1, column 2: unknown escape
error invalid JSON at line 1, column 2: a high surrogate needs a low one after it
error invalid JSON at line 1, column 2: a low surrogate needs a high one before it
error invalid JSON at line 1, column 3: control characters must be escaped in a string
error invalid JSON at line 1, column 5: unexpected end of input
error invalid JSON at line 1, column 4: expected `,` or `]`
error invalid JSON at line 1, column 6: expected `:`
error invalid JSON at line 1, column 8: expected a string key
error invalid JSON at line 3, column 2: expected `,` or `]`
error invalid JSON at line 1, column 1: unexpected end of input
Ok("128 levels")
Error(invalid JSON at line 1, column 129: nested more than 128 levels deep)
true
"#
    );
    assert_eq!(run.status, 0);
}

/// A small xorshift generator, so the fuzz inputs are the same every run.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn pick<'a>(&mut self, items: &[&'a str]) -> &'a str {
        items[self.below(items.len())]
    }
}

fn random_json(rng: &mut Rng, depth: u32) -> String {
    const SCALARS: &[&str] = &[
        "null",
        "true",
        "false",
        "0",
        "-0",
        "7",
        "-12",
        "1.5",
        "-0.0",
        "2.5e-3",
        "1E3",
        "9007199254740993",
        "\"\"",
        "\"a\"",
        "\"\\\"q\\\\\"",
        "\"\\u00e9\\ud83d\\ude00\"",
        "\"é\\n\\t\"",
        "\"\\/\\b\\f\\r\"",
    ];
    if depth == 0 || rng.below(3) == 0 {
        return rng.pick(SCALARS).to_string();
    }
    let n = rng.below(4);
    let items: Vec<String> = (0..n)
        .map(|i| {
            let item = random_json(rng, depth - 1);
            if depth.is_multiple_of(2) {
                item
            } else {
                format!("\"k{}\" : {item}", i % 3)
            }
        })
        .collect();
    let space = rng.pick(&["", " ", "\n", "\t", "\r\n"]);
    if depth.is_multiple_of(2) {
        format!("[{space}{}]", items.join(&format!(",{space}")))
    } else {
        format!("{{{space}{}}}", items.join(&format!(",{space}")))
    }
}

fn mutate(rng: &mut Rng, text: &str) -> String {
    const PIECES: &[&str] = &[
        "{", "}", "[", "]", "\"", ",", ":", "\\", "0", "1", "-", ".", "e", "+", "t", "n", "u", " ",
        "é", "\n",
    ];
    let mut chars: Vec<String> = text.chars().map(String::from).collect();
    for _ in 0..1 + rng.below(3) {
        let at = rng.below(chars.len() + 1);
        match rng.below(3) {
            0 if at < chars.len() => {
                chars.remove(at);
            }
            1 if at < chars.len() => chars[at] = rng.pick(PIECES).to_string(),
            _ => chars.insert(at, rng.pick(PIECES).to_string()),
        }
    }
    chars.concat()
}

#[test]
fn json_fuzz_print_parses_back() {
    // T60: every input parses or fails without a panic or a leak, and a
    // parsed value prints to text that parses back to the same value.
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    let mut inputs = Vec::new();
    for _ in 0..300 {
        let valid = random_json(&mut rng, 5);
        inputs.push(mutate(&mut rng, &valid));
        inputs.push(valid);
    }
    let path = std::env::temp_dir().join(format!("hex-json-fuzz-{}.txt", std::process::id()));
    std::fs::write(&path, inputs.join("\u{1}")).unwrap();
    let run = run(
        "jsonfuzz",
        r#"pub let main = (args: array<string>): result<unit, Error.t> => {
  let inputs = Fs.readText(args->Array.unsafeGet(0))?->String.split("\u{1}")
  let mut parsed = 0
  let mut refused = 0
  for input in inputs {
    switch Json.parse(input) {
    | Ok(json) => {
        parsed = parsed + 1
        let printed = Json.print(json)
        switch Json.parse(printed) {
        | Ok(again) => if again != json || Json.print(again) != printed {
            Console.log(`changed: ${input} -> ${printed}`)
          }
        | Error(e) => Console.log(`does not parse back: ${input} -> ${printed}: ${e}`)
        }
      }
    | Error(_) => refused = refused + 1
    }
  }
  Console.log(`${parsed + refused} ${parsed > 300} ${refused > 0}`)
  Ok()
}
"#,
        &[path.to_str().unwrap()],
    );
    let _ = std::fs::remove_file(&path);
    assert_eq!(run.stderr, "");
    assert_eq!(run.stdout, "600 true true\n");
    assert_eq!(run.status, 0);
}

#[test]
fn json_parse_in_the_runtime_reads_as_the_stdlib_parser() {
    // T97, D76: `Json.parse` reads with `sonic-rs`, and the stdlib's
    // parser reads what it refuses, for the error. The cases give the same
    // lines as the stdlib's parser alone gave before T97. A value it builds
    // prints as that parser's does, which reads `[input,-0]`, since
    // `sonic-rs` refuses a negative zero.
    let mut rng = Rng(0x2545_f491_4f6c_dd1d);
    let mut inputs = Vec::new();
    for _ in 0..300 {
        let valid = random_json(&mut rng, 5);
        inputs.push(mutate(&mut rng, &valid));
        inputs.push(valid);
    }
    let path = std::env::temp_dir().join(format!("hex-json-sonic-{}.txt", std::process::id()));
    std::fs::write(&path, inputs.join("\u{1}")).unwrap();
    let run = run(
        "jsonsonic",
        r###"pub let main = (args: array<string>): result<unit, Error.t> => {
  let cases = [
    "{\"a\": [1, -2, 3.5, true, null, \"x\\u00e9\"], \"a\": {\"b\": 1}}",
    "-0",
    "-0.0",
    "0",
    "-0e0",
    "0.0",
    "1e2",
    "1E2",
    "1.5e-3",
    "10",
    "-5",
    "9223372036854775807",
    "9223372036854775808",
    "-9223372036854775808",
    "-9223372036854775809",
    "18446744073709551616",
    "1e400",
    "-1e400",
    "1e-400",
    "123456789012345678901234567890",
    "0.1",
    "3.141592653589793238",
    "2.2250738585072014e-308",
    "[1,]",
    "{\"a\":1,}",
    "[01]",
    "[-]",
    "[1.]",
    "[.5]",
    "[+1]",
    "[1e]",
    "[NaN]",
    "[Infinity]",
    "nul",
    "tru",
    "true false",
    " [1] ",
    "\t\n\u{d}[1]\u{d}\n",
    "\"\\ud800\"",
    "\"\\udc00\"",
    "\"\\ud83d\\ude00\"",
    "\"\\ud83d\\u0041\"",
    "\"\\u00\"",
    "\"\\x\"",
    "\"\\/\\b\\f\\n\\u{d}\\t\\\"\\\\\"",
    "\"tab\there\"",
    "\"a\\u0000b\"",
    "{\"k\": 1, \"k\": 2, \"j\": 3, \"k\": 4}",
    "{}",
    "[]",
    "[[],[{}]]",
    "{\"a\" 1}",
    "{1: 2}",
    "{\"a\": 1 \"b\": 2}",
    "",
    "   ",
    "\"unterminated",
    "[1, 2",
    "\"é✓😀\"",
    "[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]",
    "[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]",
    "{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":1}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}",
    "{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":{\"a\":1}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}",
    "{\"k0\",\"k1\",\"k2\",\"k3\",\"k4\",\"k5\",\"k6\",\"k7\",\"k8\",\"k9\",\"k10\",\"k11\",\"k12\",\"k13\",\"k14\",\"k15\",\"k16\",\"k17\",\"k18\",\"k19\"}",
    "{\"k0\": 0,\"k1\": 1,\"k2\": 2,\"k3\": 3,\"k4\": 4,\"k5\": 5,\"k6\": 6,\"k7\": 7,\"k8\": 8,\"k9\": 9,\"k10\": 10,\"k11\": 11,\"k0\": 12,\"k1\": 13,\"k2\": 14,\"k3\": 15,\"k4\": 16,\"k5\": 17,\"k6\": 18,\"k7\": 19,\"k8\": 20,\"k9\": 21,\"k10\": 22,\"k11\": 23,\"k0\": 24,\"k1\": 25,\"k2\": 26,\"k3\": 27,\"k4\": 28,\"k5\": 29}",
    "-1e-400",
    "1e-400",
    "-0.0e10",
    "-0.5e-400",
    "[0.0, -0.0, 0, -0]",
    "{\"date\": \"2024-0-05\", \"x\": 0.0}",
    "[\"a-0\", 0.0]",
    "-4.9e-324",
    "4.9e-324",
    "-2.5e-324",
    "1.7976931348623157e308",
    "1.7976931348623159e308",
    "-1.8e308",
    "0e-10",
    "00",
    "-",
    "--1",
    "1.0e+5",
    "1E-0",
    "[1e1,2e-1,3E+1]",
    "123.456e-7",
    "0.30000000000000004",
    "9007199254740993",
    "-9007199254740993",
  ]
  for text in cases {
    switch Json.parse(text) {
    | Ok(json) => Console.log(`ok ${json == Json.null} ${Json.print(json)}`)
    | Error(e) => Console.log(`error: ${e}`)
    }
  }
  let mut read = 0
  let mut same = 0
  for input in Fs.readText(args->Array.unsafeGet(0))?->String.split("\u{1}") {
    switch Json.parse(input) {
    | Ok(json) => {
        read = read + 1
        switch Json.parse(`[${input},-0]`) {
        | Ok(both) =>
          if Json.print(both) == `[${Json.print(json)},0]` {
            same = same + 1
          } else {
            Console.log(`differs: ${input}`)
          }
        | Error(e) => Console.log(`only sonic-rs reads ${input}: ${e}`)
        }
      }
    | Error(_) => {}
    }
  }
  Console.log(`fuzz ${read > 300} ${same == read}`)
  Ok()
}
"###,
        &[path.to_str().unwrap()],
    );
    let _ = std::fs::remove_file(&path);
    assert_eq!(run.stderr, "");
    assert_eq!(run.status, 0);
    insta::assert_snapshot!(run.stdout);
}

#[test]
fn json_deriving_round_trip() {
    // T61: `@deriving(Json)` for records, optional fields, variants with and
    // without payloads, recursive types, `@json.*` attributes, type spread
    // (D28), and errors that name the path.
    let run = run(
        "jsonderive",
        r#"@deriving(Json)
type status = Loading | Failed(string) | Moved(int, string) | Done({at: int, note?: string})

@deriving(Json)
type rec tree = Leaf | Node(tree, int, tree)

@deriving(Json)
@Json.case("snake_case")
type user = {
  userId: int,
  @Json.key("full_name") name: string,
  @Json.skip password?: string,
  @Json.default(false) admin: bool,
  @Json.string bigId: int,
  tags: array<string>,
  scores: array<option<float>>,
  status: status,
  extra: Json.t,
  nick: option<string>,
}

@deriving(Json)
type base = {@Json.key("ID") id: int}

@deriving(Json)
type item = {...base, label: string}

let show = (r: result<user, Json.decodeError>) =>
  switch r {
  | Ok(u) => Console.log(u)
  | Error(e) => Console.log(`error: ${e}`)
  }

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let u: user = {
    userId: 7,
    name: "Ada",
    password: "secret",
    admin: true,
    bigId: 9007199254740993,
    tags: ["a", "b"],
    scores: [Some(1.5), None, Some(2.0)],
    status: Moved(3, "x"),
    extra: Json.object([("k", Json.null)]),
    nick: None,
  }
  let j = Json.toJson(u)
  Console.log(j)
  show(Json.fromJson(j))
  for s in [Loading, Failed("boom"), Done({at: 1}), Done({at: 2, note: "n"})] {
    let back: result<status, Json.decodeError> = Json.fromJson(Json.toJson(s))
    Console.log(`${Json.toJson(s)} ${back}`)
  }
  let t = Node(Node(Leaf, 1, Leaf), 2, Leaf)
  Console.log(`${Json.toJson(t)} ${Json.fromJson(Json.toJson(t)) == Ok(t)}`)
  let x: item = {id: 1, label: "x"}
  let y: result<item, Json.decodeError> = Json.fromJson(Json.parse("{\"ID\": 2, \"label\": \"y\"}")?)
  Console.log(`${Json.toJson(x)} ${y}`)
  let base = "\"user_id\": 1, \"full_name\": \"B\", \"tags\": [], \"scores\": [], \"extra\": 1, \"nick\": null"
  let cases = [
    `{${base}, "big_id": "12", "status": "Loading"}`,
    `{${base}, "big_id": 12, "status": "Loading"}`,
    `{"user_id": 1, "full_name": "B", "big_id": "1", "tags": [1], "scores": [], "status": "Loading", "extra": 1, "nick": null}`,
    `{"user_id": 1, "full_name": "B", "big_id": "1", "tags": [], "scores": [null, "x"], "status": "Loading", "extra": 1, "nick": null}`,
    `{${base}, "big_id": "1", "status": "Nope"}`,
    `{${base}, "big_id": "1", "status": {"tag": "Moved", "value": [1]}}`,
    `{${base}, "big_id": "1", "status": {"tag": "Done", "value": {"note": "x"}}}`,
    `{${base}, "big_id": "1", "status": {"tag": "Failed"}}`,
    `{${base}, "big_id": "1"}`,
    "[]",
  ]
  for c in cases { show(Json.fromJson(Json.parse(c)?)) }
  Ok()
}
"#,
        &[],
    );
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        r#"{"user_id":7,"full_name":"Ada","admin":true,"big_id":"9007199254740993","tags":["a","b"],"scores":[1.5,null,2.0],"status":{"tag":"Moved","value":[3,"x"]},"extra":{"k":null}}
{userId: 7, name: "Ada", password: None, admin: true, bigId: 9007199254740993, tags: ["a", "b"], scores: [Some(1.5), None, Some(2.0)], status: Moved(3, "x"), extra: {"k":null}, nick: None}
"Loading" Ok(Loading)
{"tag":"Failed","value":"boom"} Ok(Failed("boom"))
{"tag":"Done","value":{"at":1}} Ok(Done({at: 1, note: None}))
{"tag":"Done","value":{"at":2,"note":"n"}} Ok(Done({at: 2, note: Some("n")}))
{"tag":"Node","value":[{"tag":"Node","value":["Leaf",1,"Leaf"]},2,"Leaf"]} true
{"ID":1,"label":"x"} Ok({id: 2, label: "y"})
{userId: 1, name: "B", password: None, admin: false, bigId: 12, tags: [], scores: [], status: Loading, extra: 1, nick: None}
error: expected an int in a string at $.big_id, found number
error: expected string at $.tags[0], found number
error: expected float at $.scores[1], found string
error: unknown variant "Nope" at $.status
error: expected an array of 2 at $.status.value, found array
error: missing field "at" at $.status.value
error: missing field "value" at $.status
error: missing field "status" at $
error: expected object at $, found array
"#
    );
    assert_eq!(run.status, 0);
}

#[test]
fn json_codecs_for_built_in_types() {
    // T444 (D323): `Json.Codec` for the numbers, `bool`, `string`, and
    // `array`, `option` and `Map.t<string, 'a>` of such types, both ways
    // and nested, as fields and alone; errors name the path through them,
    // and `Http.json` and `jsonAs` take them.
    let run = run(
        "jsoncodecs",
        r#"@deriving(Json)
type note = {title: string, done?: bool}

@deriving(Json)
type board = {name: string, columns: Map.t<string, array<note>>}

let back = (json: Json.t): string => Json.print(json)

pub let main = (_args: array<string>): result<unit, Error.t> => {
  // Each built-in type, both ways.
  let i: result<int, Json.decodeError> = Json.fromJson(Json.toJson(7))
  let f: result<float, Json.decodeError> = Json.fromJson(Json.toJson(1.5))
  let u: result<u8, Json.decodeError> = Json.fromJson(Json.toJson(200u8))
  let b: result<bool, Json.decodeError> = Json.fromJson(Json.toJson(true))
  let s: result<string, Json.decodeError> = Json.fromJson(Json.toJson("a\"b"))
  Console.log(`${i} ${f} ${u} ${b} ${s}`)
  let xs = [Some({title: "a"}), None, Some({title: "b", done: true})]
  Console.log(back(Json.toJson(xs)))
  let ys: result<array<option<note>>, Json.decodeError> = Json.fromJson(Json.toJson(xs))
  Console.log(`${ys} ${ys == Ok(xs)}`)
  let none: option<int> = None
  Console.log(`${back(Json.toJson(none))} ${back(Json.toJson(Some(3)))}`)
  let m = Map.fromEntries([("z", 1), ("a", 2)])
  Console.log(back(Json.toJson(m)))
  let n: result<Map.t<string, int>, Json.decodeError> = Json.fromJson(Json.toJson(m))
  Console.log(n->Result.map(Map.entries))
  let board: board = {
    name: "work",
    columns: Map.fromEntries([("todo", [{title: "x"}]), ("done", [])]),
  }
  let text = back(Json.toJson(board))
  Console.log(text)
  let again: board = Json.parse(text)?->Json.fromJson->Error.context("board")?
  Console.log(again.columns->Map.entries)
  // Errors name the path through each.
  let cases = [
    "{\"name\": \"w\", \"columns\": {\"todo\": [{\"title\": 1}]}}",
    "{\"name\": \"w\", \"columns\": []}",
    "{\"name\": \"w\", \"columns\": {\"a\": [], \"b\": {}}}",
  ]
  for c in cases {
    let r: result<board, Json.decodeError> = Json.fromJson(Json.parse(c)?)
    Console.log(r->Result.map(_ => "ok"))
  }
  let deep: result<array<option<note>>, Json.decodeError> =
    Json.fromJson(Json.parse("[null, {\"title\": \"a\", \"done\": 1}]")?)
  Console.log(deep)
  // `Http.json` and `jsonAs` take them too.
  let answer = (e: Http.httpError) => Http.text(`${e}`, ~status=Http.errorStatus(e))
  let app = Http.router(~onError=answer)->Http.post("/notes", req => {
    let notes: array<note> = req->Http.Request.jsonAs?
    Ok(Http.json(notes->Array.map(n => {...n, done: true})))
  })
  let headers = [("content-type", "application/json")]
  let reply = Http.test(app, Http.Request.post("/notes", ~body="[{\"title\": \"a\"}]", ~headers=headers))
  Console.log(`${reply.status} ${reply->Http.Response.text}`)
  let wrong = Http.test(app, Http.Request.post("/notes", ~body="{}", ~headers=headers))
  Console.log(`${wrong.status} ${wrong->Http.Response.text}`)
  Ok()
}
"#,
        &[],
    );
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        r#"Ok(7) Ok(1.5) Ok(200) Ok(true) Ok("a\"b")
[{"title":"a"},null,{"title":"b","done":true}]
Ok([Some({title: "a", done: None}), None, Some({title: "b", done: Some(true)})]) true
null 3
{"z":1,"a":2}
Ok([("z", 1), ("a", 2)])
{"name":"work","columns":{"todo":[{"title":"x"}],"done":[]}}
[("todo", [{title: "x", done: None}]), ("done", [])]
Error(expected string at $.columns.todo[0].title, found number)
Error(expected object at $.columns, found array)
Error(expected array at $.columns.b, found object)
Error(expected bool at $[1].done, found number)
200 [{"title":"a","done":true}]
400 JsonBody(expected array at $, found object)
"#
    );
    assert_eq!(run.status, 0);
}

#[test]
fn json_decode_errors_name_the_same_paths() {
    // T255: a read that succeeds builds no path, and an error gets its path
    // from the readers it passes through. Fields are found in one pass
    // while the document keeps the record's order; out of order, with
    // other keys between them, repeated or missing, a key still means what
    // `lookup` said (the first one), and the first error is that of the
    // first field of the record.
    let run = run(
        "jsonpaths",
        r#"@deriving(Json)
type point = {x: int, y: int}

@deriving(Json)
type shape = Dot(point) | Line(point, point) | Named({label: string, at: point})

@deriving(Json)
type tag = {name: string, weight?: int}

@deriving(Json)
type item = {
  id: int,
  at: point,
  tags: array<tag>,
  parent: option<point>,
  kind: shape,
  @Json.default(1) rank: int,
  note?: string,
  last: int,
}

@deriving(Json)
type rec page = {items: array<item>, next: option<page>}

let show = (r: result<item, Json.decodeError>) =>
  switch r {
  | Ok(v) => Console.log(v)
  | Error(e) => Console.log(`error: ${e}`)
  }

let showPage = (r: result<page, Json.decodeError>) =>
  switch r {
  | Ok(v) => Console.log(Array.length(v.items))
  | Error(e) => Console.log(`error: ${e}`)
  }

let id = "\"id\": 1"
let at = "\"at\": {\"x\": 1, \"y\": 2}"
let tags = "\"tags\": [{\"name\": \"a\", \"weight\": 2}, {\"name\": \"b\"}]"
let parent = "\"parent\": null"
let kind = "\"kind\": {\"tag\": \"Dot\", \"value\": {\"x\": 3, \"y\": 4}}"
let rest = "\"rank\": 5, \"note\": \"n\", \"last\": 9"

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let items = [
    // In the record's order, reversed, with other keys between, and without
    // the optional and default fields.
    `{${id}, ${at}, ${tags}, ${parent}, ${kind}, ${rest}}`,
    `{"last": 9, "note": "n", "rank": 5, ${kind}, ${parent}, ${tags}, ${at}, ${id}}`,
    `{"z": 0, ${id}, "z": 1, ${at}, "tags": [], ${parent}, ${kind}, "last": 9, "w": []}`,
    `{${id}, ${at}, ${tags}, ${parent}, ${kind}, "last": 9}`,
    // Without `parent`, an `option` field, which then reads as `None` (D335).
    `{${id}, ${at}, ${tags}, ${kind}, "last": 9}`,
    // The first of two keys of one name.
    `{${id}, "id": "x", ${at}, ${tags}, ${parent}, ${kind}, "last": 9}`,
    `{"id": "x", ${id}, ${at}, ${tags}, ${parent}, ${kind}, "last": 9}`,
    `{${id}, "at": {"x": 1, "x": "s", "y": 2, "y": 3}, ${tags}, ${parent}, ${kind}, "last": 9}`,
    // Wrong parts, at every depth.
    `{${id}, "at": {"x": 1, "y": "s"}, ${tags}, ${parent}, ${kind}, "last": 9}`,
    `{${id}, ${at}, "tags": [{"name": "a"}, {"name": 7}], ${parent}, ${kind}, "last": 9}`,
    `{${id}, ${at}, "tags": [{"name": "a"}, {}], ${parent}, ${kind}, "last": 9}`,
    `{${id}, ${at}, "tags": [{"name": "a", "weight": "w"}], ${parent}, ${kind}, "last": 9}`,
    `{${id}, ${at}, "tags": {}, ${parent}, ${kind}, "last": 9}`,
    `{${id}, ${at}, ${tags}, "parent": {"x": 1}, ${kind}, "last": 9}`,
    `{${id}, ${at}, ${tags}, "parent": {"x": 1, "y": []}, ${kind}, "last": 9}`,
    `{${id}, ${at}, ${tags}, ${parent}, "kind": {"tag": "Dot", "value": {"x": 1, "y": true}}, "last": 9}`,
    `{${id}, ${at}, ${tags}, ${parent}, "kind": {"tag": "Line", "value": [{"x": 1, "y": 2}, {"x": "q", "y": 2}]}, "last": 9}`,
    `{${id}, ${at}, ${tags}, ${parent}, "kind": {"tag": "Line", "value": [{"x": 1, "y": 2}]}, "last": 9}`,
    `{${id}, ${at}, ${tags}, ${parent}, "kind": {"tag": "Named", "value": {"label": "l", "at": {"x": 1}}}, "last": 9}`,
    `{${id}, ${at}, ${tags}, ${parent}, "kind": {"tag": "Named", "value": {"label": 1}}, "last": 9}`,
    `{${id}, ${at}, ${tags}, ${parent}, "kind": {"tag": 5}, "last": 9}`,
    `{${id}, ${at}, ${tags}, ${parent}, "kind": {"tag": "Nope"}, "last": 9}`,
    `{${id}, ${at}, ${tags}, ${parent}, "kind": {"tag": "Dot"}, "last": 9}`,
    `{${id}, ${at}, ${tags}, ${parent}, "kind": {"value": 1}, "last": 9}`,
    `{${id}, ${at}, ${tags}, ${parent}, "kind": 3, "last": 9}`,
    `{${id}, ${at}, ${tags}, ${parent}, ${kind}, "rank": "r", "last": 9}`,
    `{${id}, ${at}, ${tags}, ${parent}, ${kind}, "note": 1, "last": 9}`,
    // Missing keys, and the error of the first field of the record.
    `{${at}, ${tags}, ${parent}, ${kind}, "last": 9}`,
    `{${id}, ${tags}, ${parent}, ${kind}, "last": 9}`,
    `{${id}, ${at}, ${tags}, ${parent}, ${kind}}`,
    `{"last": "l", "kind": 1, "tags": 1, "at": 1, "id": "i"}`,
    `{"last": "l", "kind": 1, "tags": 1, "at": 1}`,
    `{}`,
    `[]`,
    `"item"`,
  ]
  for text in items { show(Json.fromJson(Json.parse(text)?)) }
  let first = `{${id}, ${at}, ${tags}, ${parent}, ${kind}, "last": 9}`
  let pages = [
    `{"items": [${first}, ${first}], "next": null}`,
    `{"items": [${first}, {"id": 1, "at": {"x": "q", "y": 2}}], "next": null}`,
    `{"items": [${first}], "next": {"items": [{}], "next": null}}`,
    `{"items": [${first}], "next": {"items": [${first}], "next": 5}}`,
    `{"items": [${first}, 7]}`,
    `{"next": null}`,
  ]
  for text in pages { showPage(Json.fromJson(Json.parse(text)?)) }
  // `Json.parse` keeps the last of two keys of one name; `Json.object` keeps
  // both, and a read takes the first.
  let pt = Json.object([("x", Json.int(1)), ("y", Json.int(2))])
  let dot = Json.object([("tag", Json.string("Dot")), ("value", pt)])
  let named = [Json.object([("name", Json.string("a"))])]
  let rest = [
    ("at", pt),
    ("tags", Json.array(named, t => t)),
    ("parent", Json.null),
    ("kind", dot),
    ("last", Json.int(9)),
  ]
  let one = ("id", Json.int(1))
  let text = ("id", Json.string("x"))
  show(Json.fromJson(Json.object(Array.concat([one, text], rest))))
  show(Json.fromJson(Json.object(Array.concat([text, one], rest))))
  show(Json.fromJson(Json.object(Array.concat([one, ("at", Json.int(1))], rest))))
  show(Json.fromJson(Json.object(Array.concat([one], Array.concat(rest, [("last", Json.string("s")), ("at", Json.int(2))])))))
  show(Json.fromJson(Json.object(Array.concat([one, ("last", Json.string("s"))], rest))))
  show(Json.fromJson(Json.object(Array.concat([("last", Json.int(8)), one, ("last", Json.string("s")), ("kind", Json.int(1))], rest))))
  show(Json.fromJson(Json.object(Array.concat([("kind", Json.string("Nope")), one], rest))))
  Ok()
}
"#,
        &[],
    );
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        r#"{id: 1, at: {x: 1, y: 2}, tags: [{name: "a", weight: Some(2)}, {name: "b", weight: None}], parent: None, kind: Dot({x: 3, y: 4}), rank: 5, note: Some("n"), last: 9}
{id: 1, at: {x: 1, y: 2}, tags: [{name: "a", weight: Some(2)}, {name: "b", weight: None}], parent: None, kind: Dot({x: 3, y: 4}), rank: 5, note: Some("n"), last: 9}
{id: 1, at: {x: 1, y: 2}, tags: [], parent: None, kind: Dot({x: 3, y: 4}), rank: 1, note: None, last: 9}
{id: 1, at: {x: 1, y: 2}, tags: [{name: "a", weight: Some(2)}, {name: "b", weight: None}], parent: None, kind: Dot({x: 3, y: 4}), rank: 1, note: None, last: 9}
{id: 1, at: {x: 1, y: 2}, tags: [{name: "a", weight: Some(2)}, {name: "b", weight: None}], parent: None, kind: Dot({x: 3, y: 4}), rank: 1, note: None, last: 9}
error: expected int at $.id, found string
{id: 1, at: {x: 1, y: 2}, tags: [{name: "a", weight: Some(2)}, {name: "b", weight: None}], parent: None, kind: Dot({x: 3, y: 4}), rank: 1, note: None, last: 9}
error: expected int at $.at.x, found string
error: expected int at $.at.y, found string
error: expected string at $.tags[1].name, found number
error: missing field "name" at $.tags[1]
error: expected int at $.tags[0].weight, found string
error: expected array at $.tags, found object
error: missing field "y" at $.parent
error: expected int at $.parent.y, found array
error: expected int at $.kind.value.y, found bool
error: expected int at $.kind.value[1].x, found string
error: expected an array of 2 at $.kind.value, found array
error: missing field "y" at $.kind.value.at
error: expected string at $.kind.value.label, found number
error: expected string at $.kind.tag, found number
error: unknown variant "Nope" at $.kind
error: missing field "value" at $.kind
error: missing field "tag" at $.kind
error: expected string or object at $.kind, found number
error: expected int at $.rank, found string
error: expected string at $.note, found number
error: missing field "id" at $
error: missing field "at" at $
error: missing field "last" at $
error: expected int at $.id, found string
error: missing field "id" at $
error: missing field "id" at $
error: expected object at $, found array
error: expected object at $, found string
2
error: expected int at $.items[1].at.x, found string
error: missing field "id" at $.next.items[0]
error: expected object at $.next.next, found number
error: expected object at $.items[1], found number
error: missing field "items" at $
{id: 1, at: {x: 1, y: 2}, tags: [{name: "a", weight: None}], parent: None, kind: Dot({x: 1, y: 2}), rank: 1, note: None, last: 9}
error: expected int at $.id, found string
error: expected object at $.at, found number
{id: 1, at: {x: 1, y: 2}, tags: [{name: "a", weight: None}], parent: None, kind: Dot({x: 1, y: 2}), rank: 1, note: None, last: 9}
error: expected int at $.last, found string
error: expected string or object at $.kind, found number
error: unknown variant "Nope" at $.kind
"#
    );
    assert_eq!(run.status, 0);
}

#[test]
fn json_deriving_todo_example() {
    // `examples/todo-api/src/todo.hex` as written, through `Json.toJson`
    // and `Json.fromJson` (T61, D329).
    let todo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/todo-api/src/todo.hex");
    let dir = workdir("jsontodo");
    std::fs::copy(&todo, dir.join("todo.hex")).unwrap();
    let main = dir.join("main.hex");
    std::fs::write(
        &main,
        r#"pub let main = (_args: array<string>): result<unit, Error.t> => {
  let todo: Todo.t = {id: 1, title: "Write the parser", done: false}
  Console.log(Json.toJson(todo))
  Console.log(Json.toJson([todo]))
  Console.log(Json.fromJson(Json.toJson(todo)) == Ok(todo))
  let input: Todo.create = Json.parse(`{"title": "  Ship v0.1  "}`)?->Json.fromJson?
  Console.log(Todo.validTitle(input.title))
  let empty: result<Todo.create, Json.decodeError> = Json.fromJson(Json.parse("{}")?)
  Console.log(empty)
  let done: result<Todo.patch, Json.decodeError> = Json.fromJson(Json.parse(`{"done": true}`)?)
  Console.log(done)
  let wrong: result<Todo.patch, Json.decodeError> = Json.fromJson(Json.parse(`{"done": "yes"}`)?)
  Console.log(wrong)
  Ok()
}
"#,
    )
    .unwrap();
    let run = run_file(&dir, &main, &[]);
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        r#"{"id":1,"title":"Write the parser","done":false}
[{"id":1,"title":"Write the parser","done":false}]
true
Ok("Ship v0.1")
Error(missing field "title" at $)
Ok({title: None, done: Some(true)})
Error(expected bool at $.done, found string)
"#
    );
    assert_eq!(run.status, 0);
}

#[test]
fn main_runs_as_a_task_with_a_checked_stack() {
    // T63: `main` runs on a task stack of 1 MB. Every function checks the
    // room left (D46) and counts down the task's budget, as every loop
    // round does (D30). Deep recursion fits; endless recursion panics.
    let source = "let rec deep = (n: int): int => if n == 0 { 0 } else { deep(n - 1) + 1 }\n\
                  let rec endless = (n: int): int => endless(n + 1) + 1\n\
                  pub let main = (args: array<string>): result<unit, Error.t> => {\n  \
                  Console.log(deep(10000))\n  \
                  let mut total = 0\n  \
                  for i in 1 to 1000000 { total = total + i }\n  \
                  Console.log(total)\n  \
                  if Array.length(args) > 0 { Console.log(endless(0)) }\n  \
                  Ok()\n}\n";
    for (build, run_ok) in runs("stackok", source, &[]) {
        assert_eq!(run_ok.stdout, "10000\n500000500000\n", "{build}");
        assert_eq!(run_ok.stderr, "", "{build}");
        assert_eq!(run_ok.status, 0, "{build}");
    }
    for (build, overflow) in runs("stackoverflow", source, &["x"]) {
        assert_eq!(overflow.stdout, "10000\n500000500000\n", "{build}");
        assert_eq!(overflow.stderr, "panic: stack overflow\n", "{build}");
        assert_eq!(overflow.status, 101, "{build}");
    }
}

/// Standard error with the directories left out of `  at` lines.
fn short_paths(stderr: &str) -> String {
    stderr
        .lines()
        .map(|line| match line.strip_prefix("  at ") {
            Some(at) => format!("  at {}\n", at.rsplit('/').next().unwrap_or(at)),
            None => format!("{line}\n"),
        })
        .collect()
}

#[test]
fn a_panic_unwinds_and_releases_what_each_frame_holds() {
    // T67a (D22): a panic unwinds its task, and each frame releases the
    // objects it holds, so the leak check finds nothing; then `main` exits
    // with 101 (D7). Each argument panics another way, deep in calls that
    // hold strings, arrays and closures.
    let source = "let label = `items: ${3}`\n\
                  let rec deep = (n: int, keep: array<string>): int => {\n  \
                  let mine = [`level ${n}`, \"x\"]\n  \
                  if n == 0 { panic(`boom with ${keep->Array.length}`) }\n  \
                  deep(n - 1, keep) + mine->Array.length\n}\n\
                  let rec down = (n: int, keep: array<string>): int => {\n  \
                  let mine = [`level ${n}`]\n  \
                  down(n + 1, keep) + mine->Array.length\n}\n\
                  let divide = (a: int, b: int, names: array<string>) => {\n  \
                  let copy = names->Array.map(n => `${n}!`)\n  \
                  a / b + copy->Array.length\n}\n\
                  let grow = (a: int, names: array<string>) => {\n  \
                  let copy = [`${a}`]\n  \
                  a * a * a * a * a + copy->Array.length + names->Array.length\n}\n\
                  pub let main = (args: array<string>): result<unit, Error.t> => {\n  \
                  let names = [\"a\", \"b\"]\n  \
                  let shout = (s: string) => `${s}!`\n  \
                  Console.log(label)\n  \
                  let n = switch args->Array.unsafeGet(0) {\n  \
                  | \"deep\" => deep(5, names)\n  \
                  | \"div\" => divide(1, args->Array.length - 1, names)\n  \
                  | \"overflow\" => grow(1000000, names)\n  \
                  | \"stack\" => down(0, names)\n  \
                  | \"index\" => names->Array.unsafeGet(args->Array.length + 4)->String.length\n  \
                  | _ => names->Array.map(n => if n == \"b\" { panic(shout(n)) } else { 1 })->Array.length\n  \
                  }\n  \
                  Console.log(`${n} ${shout(label)}`)\n  \
                  Ok()\n}\n";
    let cases = [
        ("deep", "panic: boom with 2\n  at unwind.hex:4:15\n"),
        ("div", "panic: division by zero\n  at unwind.hex:13:5\n"),
        (
            "overflow",
            "panic: integer overflow\n  at unwind.hex:17:13\n",
        ),
        ("stack", "panic: stack overflow\n"),
        (
            "index",
            "panic: index 5 out of bounds for array of length 2\n  at unwind.hex:28:16\n",
        ),
        ("map", "panic: b!\n  at unwind.hex:29:46\n"),
    ];
    for (arg, stderr) in cases {
        for (build, run) in runs("unwind", source, &[arg]) {
            assert_eq!(run.stdout, "items: 3\n", "{build} {arg}");
            assert_eq!(short_paths(&run.stderr), stderr, "{build} {arg}");
            assert_eq!(run.status, 101, "{build} {arg}");
        }
    }
}

#[test]
fn tasks_run_at_the_same_time() {
    // T68, after reference §12: `Task.both`, `Task.map` with its results in
    // order, and `Task.scope`, which waits for the tasks spawned in it.
    let source = "let findUser = (id: int): string => `user ${id}`\n\
                  let findOrders = (id: int): array<int> => [id, id + 1]\n\
                  let fetch = (url: string): string => `page of ${url}`\n\
                  pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
                  let id = 7\n  \
                  let (user, orders) = Task.both(() => findUser(id), () => findOrders(id))\n  \
                  Console.log(`${user} ${orders}`)\n  \
                  let urls = [\"a\", \"b\", \"c\", \"d\"]\n  \
                  let pages = urls->Task.map(url => fetch(url))\n  \
                  Console.log(pages)\n  \
                  let total = Task.scope(s => {\n    \
                  s->Task.spawn(() => Console.log(\"spawned\"))\n    \
                  40 + 2\n  \
                  })\n  \
                  Console.log(total)\n  \
                  let squares = Array.make(500, 3)->Task.map(n => [1, 2]->Task.map(m => n * m))\n  \
                  Console.log(squares->Array.length)\n  \
                  Console.log(squares->Array.unsafeGet(499))\n  \
                  Ok()\n}\n";
    let run = run("tasks", source, &[]);
    assert_eq!(
        run.stdout,
        "user 7 [7, 8]\n[\"page of a\", \"page of b\", \"page of c\", \"page of d\"]\n\
         spawned\n42\n500\n[3, 6]\n"
    );
    assert_eq!(run.stderr, "");
    assert_eq!(run.status, 0);
}

#[test]
fn a_panic_in_a_task_fails_its_scope() {
    // T68 (D49): a panic in a task, or in the scope's own closure, waits
    // for the other tasks, then the caller of `Task.scope`, `Task.both` or
    // `Task.map` panics with it. Each task releases what it holds, so the
    // leak check finds nothing.
    let source = "let check = (n: int): int => {\n  \
                  let label = `item ${n}`\n  \
                  if n == 7 { panic(`bad ${label}`) }\n  \
                  n * 2\n}\n\
                  pub let main = (args: array<string>): result<unit, Error.t> => {\n  \
                  let names = [\"x\", \"y\"]\n  \
                  switch args->Array.unsafeGet(0) {\n  \
                  | \"map\" => Console.log([5, 6, 7, 8, 9]->Task.map(check))\n  \
                  | \"both\" => Console.log(Task.both(() => check(1), () => check(7)))\n  \
                  | \"spawn\" => Task.scope(s => {\n      \
                  s->Task.spawn(() => Console.log(check(3)))\n      \
                  s->Task.spawn(() => Console.log(check(7)))\n    \
                  })\n  \
                  | \"own\" => Task.scope(s => {\n      \
                  s->Task.spawn(() => Console.log(check(3)))\n      \
                  Console.log(check(names->Array.length + 5))\n    \
                  })\n  \
                  | _ => Console.log(Task.map([1, 2], n => Task.both(() => check(n), () => Task.map([7], check))))\n  \
                  }\n  \
                  Ok()\n}\n";
    for arg in ["map", "both", "spawn", "own", "nested"] {
        for (build, run) in runs("taskpanic", source, &[arg]) {
            assert_eq!(
                short_paths(&run.stderr),
                "panic: bad item 7\n  at taskpanic.hex:3:15\n",
                "{build} {arg}"
            );
            assert_eq!(run.status, 101, "{build} {arg}");
            assert!(!run.stdout.contains("14"), "{build} {arg}: {}", run.stdout);
        }
    }
}

#[test]
fn a_kept_scope_cannot_start_tasks() {
    let source = program(
        "  let kept = Task.scope(s => s)\n  \
         kept->Task.spawn(() => Console.log(\"never\"))",
    );
    let run = run("keptscope", &source, &[]);
    assert_eq!(run.stdout, "");
    assert!(
        run.stderr
            .starts_with("panic: Task.spawn: this Task.scope has already returned\n"),
        "{}",
        run.stderr
    );
    assert_eq!(run.status, 101);
}

#[test]
fn for_loops_run_every_round_whatever_the_chunks() {
    // T197: a `for` loop runs in chunks of 1024 rounds, with a budget
    // point per chunk. Ranges and arrays of 0, 1, 1023, 1024 and 1025
    // rounds and more, up and down, at the ends of `int`, with `break`
    // and `continue`, alone and nested, give what one loop gave.
    let source = r#"let up = (a: int, b: int): int => {
  let mut n = 0
  for i in a to b { n = n + i }
  n
}

let upW = (a: int, b: int): int => {
  let mut n = 0
  for i in a to b { n = n +% i }
  n
}

let downW = (a: int, b: int): int => {
  let mut n = 0
  for i in a downto b { n = n +% i }
  n
}

let down = (a: int, b: int): int => {
  let mut n = 0
  for i in a downto b { n = n * 3 % 1000003 + i }
  n
}

let upTo = (a: int, b: int, stop: int): int => {
  let mut n = 0
  for i in a to b {
    if i == stop { break }
    if i % 3 == 0 { continue }
    n = n + i
  }
  n
}

let rec fill = (a: array<int>, n: int): array<int> =>
  if n == 0 { a } else { fill(a->Array.concat([n]), n - 1) }

let each = (a: array<int>): int => {
  let mut n = 0
  for x in a { n = n +% x }
  n
}

let eachTo = (a: array<int>, stop: int): int => {
  let mut n = 0
  for x in a {
    if x == stop { break }
    if x % 2 == 0 { continue }
    n = n + x
  }
  n
}

let nested = (rows: int, cols: int): int => {
  let mut n = 0
  for i in 1 to rows {
    for j in 1 to cols {
      if j > i { break }
      n = n + i * j
    }
  }
  n
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(`up ${up(1, 0)} ${up(5, 5)} ${up(1, 1023)} ${up(1, 1024)} ${up(1, 1025)} ${up(-3000, 3000)} ${up(1, 100000)}`)
  Console.log(`down ${down(0, 1)} ${down(5, 5)} ${down(1024, 1)} ${down(1025, 1)} ${down(5000, -5000)}`)
  Console.log(`edge ${upW(9223372036854775805, 9223372036854775807)} ${downW(-9223372036854775806, -9223372036854775807 - 1)} ${upW(9223372036854775807 - 2500, 9223372036854775807)}`)
  Console.log(`upTo ${upTo(1, 5000, 2000)} ${upTo(1, 5000, 1024)} ${upTo(1, 5000, 1025)} ${upTo(1, 5000, 9999)} ${upTo(1, 5000, 1)}`)
  let a = fill([], 3000)
  Console.log(`each ${each([])} ${each([7])} ${each(fill([], 1023))} ${each(fill([], 1024))} ${each(fill([], 1025))} ${each(a)}`)
  Console.log(`eachTo ${eachTo(a, 1500)} ${eachTo(a, 3000)} ${eachTo(a, -1)} ${eachTo(a, 1976)}`)
  Console.log(`nested ${nested(0, 5)} ${nested(3, 3)} ${nested(1500, 1100)}`)
  Ok()
}
"#;
    let run = run("chunks", source, &[]);
    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "up 0 5 523776 524800 525825 0 5000050000\n\
         down 0 5 465875 41878 -33984\n\
         edge 9223372036854775802 -9223372036854775805 9223372036851647057\n\
         upTo 1332667 348843 349867 8336667 0\n\
         each 0 7 523776 524800 525825 4501500\n\
         eachTo 1687500 0 2250000 1273856\n\
         nested 0 25 498574647175\n"
    );
}

#[test]
fn a_long_loop_does_not_hold_up_other_tasks() {
    // T63's budget points: a task that never waits still lets others run.
    // With one worker the order is certain: the busy task starts first,
    // and without the budget points it would print first.
    let source = "let spin = (n: int): int => {\n  \
                  let mut total = 0\n  \
                  for i in 1 to n { total = total + i % 7 }\n  \
                  total\n}\n\
                  pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
                  let (busy, quick) = Task.both(\n    \
                  () => {\n      \
                  let total = spin(3000000)\n      \
                  Console.log(\"busy\")\n      \
                  total\n    \
                  },\n    \
                  () => {\n      \
                  Console.log(\"quick\")\n      \
                  1\n    \
                  },\n  \
                  )\n  \
                  Console.log(busy + quick)\n  \
                  Ok()\n}\n";
    let dir = workdir("busytasks");
    let file = dir.join("busytasks.hex");
    std::fs::write(&file, source).unwrap();
    let built = hex_build(&dir, &file);
    assert!(built.status.success(), "{}", text(&built).1);
    let output = Command::new(dir.join("busytasks"))
        .env("HEX_LEAK_CHECK", "1")
        .env("HEX_WORKERS", "1")
        .output()
        .unwrap();
    let (stdout, stderr) = text(&output);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(stdout, "quick\nbusy\n8999998\n");
    assert_eq!(stderr, "");
    assert_eq!(output.status.code(), Some(0));
}

#[test]
fn a_panic_while_computing_top_level_values_releases_those_set() {
    // `hex_release_globals` runs after the unwind, when the values after
    // the one that panicked are not set yet (D22).
    let source = "let first = `first ${1}`\n\
                  let second: string = if first->String.length > 0 { panic(`at ${first}`) } else { \"no\" }\n\
                  let third = `third ${second}`\n\
                  pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
                  Console.log(third)\n  \
                  Ok()\n}\n";
    for (build, run) in runs("unwindinit", source, &[]) {
        assert_eq!(run.stdout, "", "{build}");
        assert_eq!(
            short_paths(&run.stderr),
            "panic: at first 1\n  at unwindinit.hex:2:52\n",
            "{build}"
        );
        assert_eq!(run.status, 101, "{build}");
    }
}

/// Builds `source` once and runs it with each list of arguments, under
/// the leak check, with every worker and with one
/// (`HEX_WORKERS=1`); gives a label for each run, the run, and how long it
/// took. A first run is not timed: macOS checks a new binary when it first
/// starts.
fn run_each(name: &str, source: &str, args: &[&[&str]]) -> Vec<(String, Run, Duration)> {
    let mut runs = Vec::new();
    let build = build_name();
    let dir = workdir(name);
    let file = dir.join(format!("{name}.hex"));
    std::fs::write(&file, source).unwrap();
    let built = hex_build(&dir, &file);
    assert!(built.status.success(), "{}", text(&built).1);
    let exe = dir.join(name);
    let _ = Command::new(&exe).args(args[0]).output().unwrap();
    for workers in [None, Some("1")] {
        for args in args {
            let mut command = Command::new(&exe);
            command.args(*args).env("HEX_LEAK_CHECK", "1");
            if let Some(workers) = workers {
                command.env("HEX_WORKERS", workers);
            }
            let start = Instant::now();
            let output = command.output().unwrap();
            let took = start.elapsed();
            let (stdout, stderr) = text(&output);
            let label = format!("{build} {args:?} with {} workers", workers.unwrap_or("all"));
            let run = Run {
                status: output.status.code().unwrap_or(-1),
                stdout,
                stderr,
            };
            runs.push((label, run, took));
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    runs
}

#[test]
fn timeout_sleep_and_isolate() {
    // T69 (reference §12, D49).
    let source = r#"let rec deep = (n: int): int => if n == 0 { 0 } else { 1 + deep(n - 1) }

pub let main = (_args: array<string>): result<unit, Error.t> => {
  // Each sleeps, so the shorter one finishes first.
  let (a, b) = Task.both(
    () => {
      Task.sleep(~ms=60)
      Console.log("slow")
      1
    },
    () => {
      Task.sleep(~ms=10)
      Console.log("fast")
      2
    },
  )
  Console.log(a + b)
  Console.log(Task.timeout(~ms=1000, () => "in time"))
  switch Task.timeout(~ms=20, () => {
    Task.sleep(~ms=5000)
    "late"
  }) {
  | Ok(text) => Console.log(text)
  | Error(Timeout) => Console.log("timed out")
  }
  Console.log(Task.isolate(() => [1, 2]->Array.length))
  switch Task.isolate(() => [1, 2]->Array.unsafeGet(5)) {
  | Ok(n) => Console.log(n)
  | Error(panic) => Console.log(`isolated: ${panic.message}`)
  }
  switch Task.isolate(() => deep(100000000)) {
  | Ok(n) => Console.log(n)
  | Error(panic) => Console.log(`isolated: ${panic.message}`)
  }
  switch Task.isolate(() => panic("in a job")) {
  | Ok() => Console.log("no panic")
  | Error(panic) => Console.log(`isolated: ${panic.message}`)
  }
  Ok()
}
"#;
    for (label, run, took) in run_each("tasktime", source, &[&[]]) {
        assert_eq!(
            run.stdout,
            "fast\nslow\n3\nOk(\"in time\")\ntimed out\nOk(2)\n\
             isolated: index 5 out of bounds for array of length 2\n\
             isolated: stack overflow\nisolated: in a job\n",
            "{label}"
        );
        assert_eq!(run.stderr, "", "{label}");
        assert_eq!(run.status, 0, "{label}");
        assert!(took < Duration::from_secs(3), "{label} took {took:?}");
    }
}

#[test]
fn woken_tasks_and_the_shared_lock() {
    // T251 (D321): a task woken by a worker runs next on that worker, and a
    // `Shared` update that finds the lock held tries again for a moment,
    // then waits in no fixed order. Two tasks passing a message back and
    // forth do not starve a third (at most 61 woken tasks in a row on one
    // worker); sixteen tasks changing one value, through the lock and a
    // `SharedMap`, all land every change; a panic in `f` while others
    // wait leaves the value, and the lock goes on; a task cancelled while
    // it waits never runs its `f`; an addition whose `e` calls nothing is
    // atomic and adds the same. With every worker and with one, nothing
    // left (HEX_LEAK_CHECK).
    let source = r#"type counters = {mut hits: int, misses: int}

let shown = (r: result<'a, Task.panic>): string where 'a: Show =>
  switch r {
  | Ok(v) => `ok ${v}`
  | Error(p) => `panic: ${p.message}`
  }

pub let main = (_args: array<string>): result<unit, Error.t> => {
  // Two tasks pass a number back and forth while a third works; the third
  // finishes long before the last round.
  let (pingTx, pingRx) = Channel.bounded(1)
  let (pongTx, pongRx) = Channel.bounded(1)
  let rounds = Shared.make(0)
  let seen = Shared.make(-1)
  let sum = Shared.make(0)
  Task.scope(s => {
    s->Task.spawn(() => for x in pingRx { pongTx->Channel.send(x + 1) })
    s->Task.spawn(() => {
      let mut acc = 0
      for i in 0 to 99999 {
        pingTx->Channel.send(i)
        switch pongRx->Channel.receive {
        | Some(v) => acc = acc + v
        | None => ()
        }
        let _ = rounds->Shared.update(t => t + 1)
      }
      let _ = sum->Shared.update(t => t + acc)
    })
    s->Task.spawn(() => {
      let mut acc = 0
      for i in 0 to 19 {
        for j in 0 to 99999 { acc = (acc * 31 + j + i) % 1000003 }
      }
      let r = rounds->Shared.get
      let _ = seen->Shared.update(_ => r + acc * 0)
    })
  })
  Console.log(`${sum->Shared.get} ${rounds->Shared.get} ${seen->Shared.get < 100000}`)

  // Sixteen tasks change one record, one int through the lock and one
  // `SharedMap` on four keys; every change lands, and each task gets its
  // turns.
  let state = Shared.make({hits: 0, misses: 0})
  let locked = Shared.make(0)
  let parts: SharedMap.t<int, int> = SharedMap.make()
  let turns = Shared.make([])
  Task.scope(s => {
    for w in 0 to 15 {
      s->Task.spawn(() => {
        let mut mine = 0
        for i in 0 to 1999 {
          let _ = state->Shared.update(c => if (i + w) % 2 == 0 { {...c, hits: c.hits + 1} } else { {...c, misses: c.misses + 1} })
          let _ = locked->Shared.update(t => if i >= 0 { t + 1 } else { t })
          let _ = parts->SharedMap.update(i % 4, 0, n => n + 1)
          mine = mine + 1
        }
        let _ = turns->Shared.modify((mut xs) => xs->Array.push(mine))
      })
    }
  })
  let c = state->Shared.get
  Console.log(`${c.hits} ${c.misses} ${locked->Shared.get} ${parts->SharedMap.get(0)} ${parts->SharedMap.get(3)} ${turns->Shared.get->Array.length} ${turns->Shared.get->Array.every(n => n == 2000)}`)

  // A panic in `f` while others wait leaves the value as it was, and the
  // lock goes to the next.
  let total = Shared.make(0)
  let panics = Shared.make(0)
  Task.scope(s => {
    for w in 0 to 7 {
      s->Task.spawn(() => {
        for i in 0 to 499 {
          let r = Task.isolate(() => total->Shared.update(t => if (i + w) % 50 == 0 { panic("in f") } else { t + 1 }))
          switch r {
          | Ok(_) => ()
          | Error(_) => { let _ = panics->Shared.update(n => n + 1) }
          }
        }
      })
    }
  })
  Console.log(`${total->Shared.get} ${panics->Shared.get} ${shown(Task.isolate(() => total->Shared.update(t => t * 2)))}`)

  // Cancelled while it waits for the lock: its `f` never runs, and the
  // lock still works.
  let slow = Shared.make(0)
  let timedOut = Shared.make(0)
  Task.scope(s => {
    s->Task.spawn(() => {
      let _ = slow->Shared.update(t => {
        Task.sleep(~ms=50)
        t + 1000
      })
    })
    for _ in 0 to 7 {
      s->Task.spawn(() => {
        Task.sleep(~ms=5)
        switch Task.timeout(~ms=10, () => slow->Shared.update(t => t * 1000 + 1)) {
        | Ok(_) => ()
        | Error(_) => { let _ = timedOut->Shared.update(n => n + 1) }
        }
      })
    }
  })
  let _ = slow->Shared.update(t => if t > 0 { t + 1 } else { t })
  Console.log(`${slow->Shared.get} ${timedOut->Shared.get}`)

  // Additions with no call in `e` are atomic, and add the same.
  let xs = [1, 2, 3]
  let r = {hits: 5, misses: 0}
  let added = Shared.make(0)
  Task.scope(s => {
    for w in 0 to 7 {
      s->Task.spawn(() => {
        for i in 0 to 999 {
          let _ = added->Shared.update(t => t + xs->Array.unsafeGet(i % 3) * 2 + r.hits - (if w > 3 { 1 } else { 0 }))
        }
      })
    }
  })
  Console.log(`${added->Shared.get} ${shown(Task.isolate(() => added->Shared.update(t => t + xs->Array.unsafeGet(7))))} ${added->Shared.get}`)
  Ok()
}
"#;
    for (label, run, took) in run_each("wakeshared", source, &[&[]]) {
        assert_eq!(
            run.stdout,
            "5000050000 100000 true\n\
             16000 16000 32000 Some(8000) Some(8000) 16 true\n\
             3920 80 ok 7840\n\
             1001 8\n\
             67984 panic: index 7 out of bounds for array of length 3 67984\n",
            "{label}"
        );
        assert_eq!(run.stderr, "", "{label}");
        assert_eq!(run.status, 0, "{label}");
        assert!(took < Duration::from_secs(20), "{label} took {took:?}");
    }
}

#[test]
fn stacks_of_finished_tasks_are_used_again() {
    // T250: a finished task's stack goes to the next task, whatever way
    // the first one ended: returned, panicked, overflowed its stack, or
    // cancelled by a timeout; on one worker or moving between workers.
    // Far more tasks than are kept, so stacks go to every thread's list
    // and to the shared one, and come back from both.
    let source = r#"let rec deep = (n: int): int => if n == 0 { 0 } else { 1 + deep(n - 1) }

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let mut ok = 0
  let mut panicked = 0
  let mut overflowed = 0
  let mut timedOut = 0
  let mut mapped = 0
  for i in 0 to 199 {
    switch Task.isolate(() => deep(1000) + i) {
    | Ok(n) => ok = ok + n - 1000 - i + 1
    | Error(_) => ()
    }
    switch Task.isolate(() => if i >= 0 { panic("boom") } else { i }) {
    | Ok(_) => ()
    | Error(p) => if p.message == "boom" { panicked = panicked + 1 }
    }
    if i % 4 == 0 {
      switch Task.isolate(() => deep(100000000)) {
      | Ok(_) => ()
      | Error(p) => if p.message == "stack overflow" { overflowed = overflowed + 1 }
      }
    }
    if i % 10 == 0 {
      switch Task.timeout(~ms=1, () => {
        Task.sleep(~ms=1000)
        i
      }) {
      | Ok(_) => ()
      | Error(Timeout) => timedOut = timedOut + 1
      }
    }
    let ys = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20]
      ->Task.map(x => deep(x * 50) - x * 50 + 1)
    mapped = mapped + ys->Array.reduce(0, (a, b) => a + b)
  }
  Console.log([ok, panicked, overflowed, timedOut, mapped])
  Ok()
}
"#;
    for (label, run, _) in run_each("stackreuse", source, &[&[]]) {
        assert_eq!(run.stdout, "[200, 200, 50, 20, 4000]\n", "{label}");
        assert_eq!(run.stderr, "", "{label}");
        assert_eq!(run.status, 0, "{label}");
    }
}

#[test]
fn cancelled_tasks_stop_and_release_what_they_hold() {
    // T69 (D49): a cancelled task stops at its next suspension point, a
    // budget point or a sleep, and unwinds without a message, releasing
    // what it holds: the leak check finds nothing, and none of the 5 s
    // sleeps or long loops runs to the end.
    let source = r#"let busy = (label: string): int => {
  let mut total = 0
  let mut words = [label]
  for i in 1 to 2000000000 {
    total = total + i % 7
    if i % 1000000 == 0 {
      words = [`${label} ${i}`]
    }
  }
  Console.log(`busy ${label} finished`)
  total + Array.length(words)
}

let sleepy = (label: string): int => {
  let held = [label, label]
  Task.sleep(~ms=5000)
  Console.log(`sleepy ${label} finished`)
  Array.length(held)
}

let failing = (): int => {
  Task.sleep(~ms=20)
  panic("boom")
}

let report = (r: result<'a, taskError>) =>
  switch r {
  | Ok(_) => Console.log("finished")
  | Error(Timeout) => Console.log("timed out")
  }

pub let main = (args: array<string>): result<unit, Error.t> => {
  switch args->Array.unsafeGet(0) {
  | "busy" => report(Task.timeout(~ms=50, () => busy("a")))
  | "sleep" => report(Task.timeout(~ms=50, () => sleepy("a")))
  // The tasks of a scope inside the timeout are cancelled with it.
  | "tasks" => report(Task.timeout(~ms=50, () => Task.both(() => sleepy("a"), () => busy("b"))))
  // A cancellation is not a panic: `isolate` passes it on.
  | "isolate" => report(Task.timeout(~ms=50, () => Task.isolate(() => sleepy("a"))))
  // The outer time is up first.
  | "nested" => report(Task.timeout(~ms=50, () => Task.timeout(~ms=5000, () => sleepy("a"))))
  | "sleeping" => Console.log(Task.both(() => sleepy("a"), failing))
  | "looping" => Console.log(["a", "b", "c"]->Task.map(x => if x == "b" { failing() } else { busy(x) }))
  // The scope's own closure is cancelled too.
  | _ => Task.scope(s => {
      s->Task.spawn(() => Console.log(failing()))
      Console.log(busy("body"))
    })
  }
  Ok()
}
"#;
    let cases: [&[&str]; 8] = [
        &["busy"],
        &["sleep"],
        &["tasks"],
        &["isolate"],
        &["nested"],
        &["sleeping"],
        &["looping"],
        &["body"],
    ];
    for (case, run, took) in run_each("taskcancel", source, &cases) {
        if ["sleeping", "looping", "body"]
            .iter()
            .any(|c| case.contains(&format!("\"{c}\"")))
        {
            assert_eq!(run.stdout, "", "{case}");
            assert_eq!(
                short_paths(&run.stderr),
                "panic: boom\n  at taskcancel.hex:23:3\n",
                "{case}"
            );
            assert_eq!(run.status, 101, "{case}");
        } else {
            assert_eq!(run.stdout, "timed out\n", "{case}");
            assert_eq!(run.stderr, "", "{case}");
            assert_eq!(run.status, 0, "{case}");
        }
        assert!(took < Duration::from_secs(30), "{case} took {took:?}");
    }
}

#[test]
fn shared_values_of_every_kind() {
    // T70 (reference §12, D56): `make`, `get`, `update` and `modify` on a
    // number, a float, a bool, a char, a small integer, a string and a
    // record; Show is `<Shared>` (D48). A `return` or `?` in the closure of
    // `modify` keeps what it changed, as any return does.
    let source = r#"type state = {mut a: int, mut b: int, mut names: array<string>}
type holder = {hits: Shared.t<int>}

let check = (n: int): result<int, string> => if n > 0 { Ok(n) } else { Error("not positive") }

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let hits = Shared.make(0)
  Console.log(hits->Shared.update(n => n + 1))
  Console.log(hits->Shared.update(n => 10 + n))
  Console.log(hits->Shared.update(n => n - 20))
  Console.log(hits->Shared.update(n => n * 3))
  Console.log(hits->Shared.get)
  let step = 5
  Console.log(hits->Shared.update(n => n + step))
  Console.log(Shared.make(1.5)->Shared.update(x => x * 2.0))
  Console.log(Shared.make(true)->Shared.update(x => !x))
  Console.log(Shared.make('a')->Shared.update(c => if c == 'a' { 'b' } else { c }))
  Console.log(Shared.make(200u8)->Shared.update(n => n + 55u8))
  Console.log(Shared.make("hi")->Shared.update(s => `${s}!`))
  Console.log(Shared.make(())->Shared.get)
  let s = Shared.make({a: 1, b: 0, names: []})
  let r = s->Shared.modify((mut v) => {
    v.a = v.a + 1
    v.names->Array.push("x")
    "changed"
  })
  Console.log((r, s->Shared.get))
  Console.log(s->Shared.modify((mut v) => {
    v.b = 1
    v.a = check(-1)?
    Ok(v.a)
  }))
  Console.log(s->Shared.modify((mut v) => {
    if v.b == 1 { return "early" }
    v.b = 2
    "late"
  }))
  Console.log(s->Shared.get)
  let held: holder = {hits: hits}
  Console.log(held)
  Ok()
}
"#;
    let run = run("sharedkinds", source, &[]);
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        r#"1
11
-9
-27
-27
-22
3.0
false
b
255
hi!
()
("changed", {a: 2, b: 0, names: ["x"]})
Error("not positive")
early
{a: 2, b: 1, names: ["x"]}
{hits: <Shared>}
"#
    );
    assert_eq!(run.status, 0);
}

#[test]
fn shared_updates_run_one_at_a_time() {
    // T70 (reference §12, D22, D56): additions, which are atomic, and other
    // updates from many tasks lose nothing; readers always see a whole
    // value; a panic in `modify` leaves the old value; a timeout stops an
    // update while its `f` runs, or while it waits for the lock. The lock
    // is held until the waiting update has timed out, whatever the order
    // the tasks run in; and the update stopped while it runs would sleep
    // for a minute, far past the limit on the whole run.
    let source = r#"type state = {mut a: int, mut b: int, mut log: array<int>}

let receive = (rx: Channel.receiver<unit>) => {
  for _ in rx { break }
}

pub let main = (args: array<string>): result<unit, Error.t> => {
  let hits = Shared.make(0)
  let _ = Array.make(2000, 0)->Task.map(_ => {
    let _ = hits->Shared.update(n => n + 1)
    hits->Shared.update(n => n * 1 + 1)
  })
  Console.log(hits->Shared.get)
  let s = Shared.make({a: 100, b: 0, log: []})
  let torn = Shared.make(0)
  let _ = Array.make(200, 0)->Task.map(_ => {
    s->Shared.modify((mut v) => {
      v.a = v.a - 1
      v.log->Array.push(v.a)
      v.b = v.b + 1
    })
    let seen = s->Shared.get
    if seen.a + seen.b != 100 || Array.length(seen.log) != seen.b {
      let _ = torn->Shared.update(n => n + 1)
    }
  })
  let last = s->Shared.get
  Console.log((last.a, last.b, Array.length(last.log), torn->Shared.get))
  Console.log(Task.isolate(() => s->Shared.modify((mut v) => {
    v.a = 999
    if v.a > 0 { panic("boom") }
  })))
  Console.log(s->Shared.get.a)
  Console.log(Task.timeout(~ms=50, () => s->Shared.modify((mut v) => {
    v.a = 7
    Task.sleep(~ms=60000)
  })))
  Console.log(s->Shared.get.a)
  let (holding, held) = Channel.bounded(1)
  let (timedOut, letGo) = Channel.bounded(1)
  let waited = Task.scope(sc => {
    sc->Task.spawn(() => s->Shared.modify((mut v) => {
      holding->Channel.send(())
      receive(letGo)
      v.a = 1
    }))
    receive(held)
    let more = Task.timeout(~ms=50, () => s->Shared.update(v => {...v, a: 2}))
    let added = Task.timeout(~ms=10000, () => hits->Shared.update(n => n + 1))
    timedOut->Channel.send(())
    (more, added)
  })
  Console.log(waited)
  Console.log((s->Shared.get.a, hits->Shared.get))
  Ok()
}
"#;
    for (case, run, took) in run_each("sharedtasks", source, &[&[]]) {
        assert_eq!(run.stderr, "", "{case}");
        assert_eq!(
            run.stdout,
            "4000\n(-100, 200, 200, 0)\nError({message: \"boom\"})\n-100\nError(Timeout)\n\
             -100\n(Error(Timeout), Ok(4001))\n(1, 4001)\n",
            "{case}"
        );
        assert_eq!(run.status, 0, "{case}");
        assert!(took < Duration::from_secs(30), "{case} took {took:?}");
    }
}

#[test]
fn shared_todo_store_example() {
    // `examples/todo-api/src/store.hex` as written (T70), used by many tasks.
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/todo-api/src");
    let dir = workdir("sharedstore");
    for file in ["todo.hex", "store.hex"] {
        std::fs::copy(examples.join(file), dir.join(file)).unwrap();
    }
    let main = dir.join("main.hex");
    std::fs::write(
        &main,
        r#"pub let main = (_args: array<string>): result<unit, Error.t> => {
  let store = Store.make()
  let added = Array.make(100, 0)->Task.map(_ => Store.add(store, "todo"))
  Console.log(Array.length(added))
  let all = Store.all(store)
  Console.log((Array.length(all), all->Array.get(0), all->Array.get(99)))
  Console.log(Task.map([1, 2, 500], id => Store.update(store, id, t => {...t, done: true})))
  Console.log(Store.get(store, 2))
  let removed = Task.map([1, 1, 4, 500], id => Store.remove(store, id))
  Console.log(removed->Array.filter(r => r)->Array.length)
  Console.log((Array.length(Store.all(store)), Store.get(store, 1)))
  Console.log(Store.add(store, "last"))
  Ok()
}
"#,
    )
    .unwrap();
    let run = run_file(&dir, &main, &[]);
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        r#"100
(100, Some({id: 1, title: "todo", done: false}), Some({id: 100, title: "todo", done: false}))
[Some({id: 1, title: "todo", done: true}), Some({id: 2, title: "todo", done: true}), None]
Some({id: 2, title: "todo", done: true})
2
(98, None)
{id: 101, title: "last", done: false}
"#
    );
    assert_eq!(run.status, 0);
}

#[test]
fn channel_reference_example() {
    // Reference §12 as written (T71, D31): the receiver ends once the
    // sending task is done and its `tx` is released.
    let source = r#"pub let main = (_args: array<string>): result<unit, Error.t> => {
  let (tx, rx) = Channel.bounded(100)
  Task.scope(s => {
    s->Task.spawn(() => for i in 1 to 1000 { tx->Channel.send(i) })
    s->Task.spawn(() => for n in rx { Console.log(n * n) })
  })
  Ok()
}
"#;
    let want: String = (1..=1000).map(|i: i64| format!("{}\n", i * i)).collect();
    for (case, run, took) in run_each("channelref", source, &[&[]]) {
        assert_eq!(run.stderr, "", "{case}");
        assert_eq!(run.stdout, want, "{case}");
        assert_eq!(run.status, 0, "{case}");
        assert!(took < Duration::from_secs(30), "{case} took {took:?}");
    }
}

#[test]
fn channel_receive_and_try_send() {
    // T193 (reference §12, D98, D99): request-reply with `receive` and
    // `Task.timeout`, where a reply that comes too late goes to a receiver
    // already released and is dropped; a pubsub whose `publish` never
    // waits, dropping messages for a slow subscriber and forgetting one
    // that is gone; and a channel full and closed at once gives `Closed`.
    // `HEX_LEAK_CHECK` checks that what `trySend` refused was released.
    let source = r#"type msg = Add(int) | Get(Channel.sender<int>) | Slow(Channel.sender<int>)

let counter = (inbox: Channel.receiver<msg>) => {
  let mut n = 0
  for m in inbox {
    switch m {
    | Add(k) => n = n + k
    | Get(reply) => reply->Channel.send(n)
    | Slow(reply) => {
        Task.sleep(~ms=100)
        reply->Channel.send(n)
      }
    }
  }
}

let ask = (tx: Channel.sender<msg>, make: Channel.sender<int> => msg) => {
  let (reply, answer) = Channel.bounded(1)
  tx->Channel.send(make(reply))
  Task.timeout(~ms=30, () => answer->Channel.receive)
}

type sub = {name: string, tx: Channel.sender<string>}

let publish = (subs: Shared.t<array<sub>>, text: string) => {
  for s in subs->Shared.get {
    switch s.tx->Channel.trySend(text) {
    | Ok() => ()
    | Error(Channel.Full) => Console.log(`${s.name} is behind: dropped ${text}`)
    | Error(Channel.Closed) => {
        Console.log(`${s.name} is gone`)
        let _ = subs->Shared.update(all => all->Array.filter(x => x.name != s.name))
      }
    }
  }
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  // Request-reply.
  let (tx, inbox) = Channel.bounded(4)
  Task.scope(s => {
    s->Task.spawn(() => counter(inbox))
    tx->Channel.send(Add(2))
    tx->Channel.send(Add(3))
    Console.log(ask(tx, r => Get(r)))
    Console.log(ask(tx, r => Slow(r)))
    // The late reply goes to a receiver already released, and is dropped.
    Task.sleep(~ms=150)
    tx->Channel.send(Add(1))
    Console.log(ask(tx, r => Get(r)))
  })
  // Pubsub.
  let (fastTx, fastRx) = Channel.bounded(8)
  let (slowTx, slowRx) = Channel.bounded(1)
  let (goneTx, _goneRx) = Channel.bounded(8)
  let subs = Shared.make([
    {name: "fast", tx: fastTx},
    {name: "slow", tx: slowTx},
    {name: "gone", tx: goneTx},
  ])
  publish(subs, "a")
  publish(subs, "b")
  publish(subs, "c")
  Console.log((subs->Shared.get)->Array.map(s => s.name))
  Console.log((fastRx->Channel.receive, fastRx->Channel.receive, fastRx->Channel.receive))
  Console.log(slowRx->Channel.receive)
  // Closed and full at once.
  let (ctx, crx) = Channel.bounded(1)
  Console.log(ctx->Channel.trySend([1]))
  Console.log(ctx->Channel.trySend([2]))
  // The receiver's last use: it is released right after (D31).
  Console.log(crx)
  Console.log(ctx->Channel.trySend([3]))
  Ok()
}
"#;
    for (case, run, took) in run_each("channeltry", source, &[&[]]) {
        assert_eq!(run.stderr, "", "{case}");
        assert_eq!(
            run.stdout,
            r#"Ok(Some(5))
Error(Timeout)
Ok(Some(6))
gone is gone
slow is behind: dropped b
slow is behind: dropped c
["fast", "slow"]
(Some("a"), Some("b"), Some("c"))
Some("a")
Ok()
Error(Full)
<Channel.receiver>
Error(Closed)
"#,
            "{case}"
        );
        assert_eq!(run.status, 0, "{case}");
        assert!(took < Duration::from_secs(30), "{case} took {took:?}");
    }
}

#[test]
fn channel_ends_values_and_cancellation() {
    // T71 (reference §12, D31, D49): many senders and receivers, each value
    // received once; tuples and floats; a value sent with no receiver left
    // is dropped; what is left in a channel is released; waiting for a
    // value or for room stops at a timeout; a receiver that panics cancels
    // a sender waiting for room. `bounded(0)` panics.
    let source = r#"type job = {id: int, name: string}

pub let main = (args: array<string>): result<unit, Error.t> => {
  if Array.length(args) > 0 {
    let _ = Channel.bounded(0)
  }
  let (tx, rx) = Channel.bounded(4)
  let total = Shared.make(0)
  let count = Shared.make(0)
  Task.scope(s => {
    for k in 0 to 3 {
      s->Task.spawn(() => for i in 1 to 250 { tx->Channel.send({id: k * 250 + i, name: `job${i}`}) })
    }
    for _ in 1 to 3 {
      s->Task.spawn(() => for j in rx {
        let _ = total->Shared.update(t => t + j.id)
        let _ = count->Shared.update(c => c + 1)
      })
    }
  })
  Console.log((total->Shared.get, count->Shared.get))
  let (ptx, prx) = Channel.bounded(8)
  ptx->Channel.send(("a", 1.5))
  ptx->Channel.send(("b", -2.0))
  Task.scope(s => s->Task.spawn(() => for (name, x) in prx { Console.log((name, x)) }))
  let (lonely, _gone) = Channel.bounded(1)
  lonely->Channel.send("one")
  lonely->Channel.send("two")
  Console.log("sent to no one")
  let (ltx, lrx) = Channel.bounded(5)
  ltx->Channel.send("x")
  ltx->Channel.send("y")
  Console.log((ltx, lrx))
  let (wtx, wrx) = Channel.bounded(1)
  Console.log(Task.timeout(~ms=50, () => for x in wrx { Console.log(x) }))
  wtx->Channel.send(1)
  Console.log(Task.timeout(~ms=50, () => wtx->Channel.send(2)))
  // `wtx` is not used again, so it is released and the loop ends (D31).
  Console.log(Task.timeout(~ms=50, () => for x in wrx { Console.log(x) }))
  let (ftx, frx) = Channel.bounded(1)
  Console.log(Task.isolate(() => Task.scope(s => {
    s->Task.spawn(() => for i in 1 to 100 { ftx->Channel.send(i) })
    s->Task.spawn(() => for x in frx { if x == 3 { panic("boom") } })
  })))
  Ok()
}
"#;
    let runs = run_each("channelends", source, &[&[], &["zero"]]);
    for (case, run, took) in runs {
        if case.contains("zero") {
            assert_eq!(run.stdout, "", "{case}");
            assert_eq!(
                run.stderr,
                "panic: Channel.bounded: room for 0 values; there must be room for at least 1\n  \
                 at core/Channel.hex:71:5\n",
                "{case}"
            );
            assert_eq!(run.status, 101, "{case}");
            continue;
        }
        assert_eq!(run.stderr, "", "{case}");
        assert_eq!(
            run.stdout,
            r#"(500500, 1000)
("a", 1.5)
("b", -2.0)
sent to no one
(<Channel.sender>, <Channel.receiver>)
Error(Timeout)
Error(Timeout)
1
Ok()
Error({message: "boom"})
"#,
            "{case}"
        );
        assert_eq!(run.status, 0, "{case}");
        assert!(took < Duration::from_secs(30), "{case} took {took:?}");
    }
}

/// `stderr` with each log line's time, which changes from run to run, as
/// `<time>`, after checking it is RFC 3339 in UTC with milliseconds.
fn log_lines(stderr: &str) -> String {
    stderr
        .lines()
        .map(|line| match line.strip_prefix("time=") {
            Some(rest) => {
                let (time, rest) = rest.split_once(' ').unwrap_or((rest, ""));
                assert_eq!(time.len(), 24, "{time}");
                assert!(
                    time.ends_with('Z')
                        && time.as_bytes()[10] == b'T'
                        && time.as_bytes()[19] == b'.',
                    "{time}"
                );
                format!("time=<time> {rest}\n")
            }
            None => format!("{line}\n"),
        })
        .collect()
}

#[test]
fn log_time_duration_and_env() {
    // T72 (D48, D49, D58): `Log` lines in the text format of Go's `slog`,
    // quoted only when needed; `Time.now`, `Time.since` and comparing
    // times by the monotonic clock; `Duration` shown as Go shows it;
    // `Env.get`.
    let source = r#"type stamp = {at: Time.t, took: Duration.t}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let started = Time.now()
  Task.sleep(~ms=20)
  let took = Time.since(started)
  Console.log(took >= Duration.milliseconds(20) && took < Duration.seconds(5))
  Console.log((started < Time.now(), started == started))
  Console.log([Duration.seconds(90), Duration.milliseconds(1500), Duration.milliseconds(0)])
  Console.log((Duration.seconds(1) == Duration.milliseconds(1000), Duration.seconds(3700)))
  let s: stamp = {at: started, took: Duration.milliseconds(2)}
  Console.log((String.length(`${s.at}`), s.took))
  Console.log((Env.get("HEX_T72"), Env.get("HEX_T72_UNSET"), Env.get(""), Env.get("A=B")))
  Log.info("request", ~fields=[("method", "GET"), ("path", "/todos"), ("status", "200")])
  Log.warn("slow request", ~fields=[("note", "two words"), ("empty", ""), ("say", `"hi"`)])
  Log.error("job panicked", ~fields=[("a=b", "line\nbreak"), ("path", "C:\\dir")])
  Log.info("done")
  Ok()
}
"#;
    let dir = workdir("logtime");
    let file = dir.join("logtime.hex");
    std::fs::write(&file, source).unwrap();
    let built = hex_build(&dir, &file);
    assert!(built.status.success(), "{}", text(&built).1);
    let output = Command::new(dir.join("logtime"))
        .env("HEX_LEAK_CHECK", "1")
        .env("HEX_T72", "a b")
        .env_remove("HEX_T72_UNSET")
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    let (stdout, stderr) = text(&output);
    assert_eq!(
        stdout,
        "true\n(true, true)\n[1m30s, 1.5s, 0s]\n(true, 1h1m40s)\n(24, 2ms)\n\
         (Some(\"a b\"), None, None, None)\n"
    );
    insta::assert_snapshot!(log_lines(&stderr));
    assert_eq!(output.status.code(), Some(0));
}

/// A port no one listens on now, for a server under test.
fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

/// A Hex server under test, running until it is sent SIGTERM.
struct Served {
    child: std::process::Child,
    port: u16,
    dir: PathBuf,
    /// The readers of its stdout and stderr, which drain them as it runs,
    /// so a server that logs much never waits on a full pipe.
    output: [std::thread::JoinHandle<Vec<u8>>; 2],
}

/// Reads all of `pipe` on a thread of its own.
fn drained(pipe: Option<impl std::io::Read + Send + 'static>) -> std::thread::JoinHandle<Vec<u8>> {
    std::thread::spawn(move || {
        let mut all = Vec::new();
        if let Some(mut pipe) = pipe {
            let _ = pipe.read_to_end(&mut all);
        }
        all
    })
}

impl Served {
    /// Builds `source` and runs it with the port as its argument, once it
    /// listens.
    fn start(name: &str, source: &str) -> Served {
        Served::start_with(name, source, &[])
    }

    /// [`Served::start`], with more environment variables.
    fn start_with(name: &str, source: &str, env: &[(&str, &str)]) -> Served {
        let dir = workdir(name);
        let file = dir.join(format!("{name}.hex"));
        std::fs::write(&file, source).unwrap();
        let built = hex_build(&dir, &file);
        assert!(built.status.success(), "{}", text(&built).1);
        let port = free_port();
        let child = Command::new(dir.join(name))
            .arg(port.to_string())
            .env("HEX_LEAK_CHECK", "1")
            .envs(env.iter().copied())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        Served::wait(child, port, dir)
    }

    /// Copies the package in `examples/<name>`, builds it with `hex build`,
    /// and runs it with `args` and `--port`, once it listens.
    fn package(name: &str, args: &[&str]) -> Served {
        let dir = copy_package(name, name);
        let port = free_port();
        let child = Command::new(dir.join(name))
            .args(args)
            .arg("--port")
            .arg(port.to_string())
            .env("HEX_LEAK_CHECK", "1")
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        Served::wait(child, port, dir)
    }

    fn wait(mut child: std::process::Child, port: u16, dir: PathBuf) -> Served {
        // A new binary can wait seconds before it runs, while macOS
        // assesses it, more so when many tests start programs at once.
        let start = Instant::now();
        while std::net::TcpStream::connect(("127.0.0.1", port)).is_err() {
            if start.elapsed() > Duration::from_secs(30) {
                // Not left running once the test has failed.
                let _ = child.kill();
                let output = child.wait_with_output().unwrap();
                panic!(
                    "the server never listened:\n{}",
                    String::from_utf8_lossy(&output.stderr)
                );
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let output = [drained(child.stdout.take()), drained(child.stderr.take())];
        Served {
            child,
            port,
            dir,
            output,
        }
    }

    /// Sends `method path` with a JSON `body`, and gives the status and the
    /// body of the answer.
    fn json(&self, method: &str, path: &str, body: &str) -> (u16, String) {
        let answer = self.send(&format!(
            "{method} {path} HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\
             Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        ));
        let status = answer[9..12].parse().unwrap();
        let body = answer.split_once("\n\n").map_or("", |(_, b)| b).to_string();
        (status, body)
    }

    /// Sends `request`, and gives the answer without its `date`.
    fn send(&self, request: &str) -> String {
        use std::io::{Read, Write};
        let mut stream = std::net::TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        stream.write_all(request.as_bytes()).unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
        answer
            .split("\r\n")
            .filter(|line| !line.starts_with("date: "))
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn get(&self, method: &str, path: &str) -> String {
        self.send(&format!(
            "{method} {path} HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n"
        ))
    }

    /// Stops the server with SIGTERM, and gives how it ended.
    fn stop(self) -> Run {
        let killed = Command::new("kill")
            .arg("-TERM")
            .arg(self.child.id().to_string())
            .status()
            .unwrap();
        assert!(killed.success());
        self.ended()
    }

    /// Waits for the server to end, as a signal sent already ends it, and
    /// gives how it ended.
    fn ended(mut self) -> Run {
        let status = self.child.wait().unwrap();
        let [stdout, stderr] = self.output.map(|reader| reader.join().unwrap());
        let _ = std::fs::remove_dir_all(&self.dir);
        Run {
            status: status.code().unwrap_or(-1),
            stdout: String::from_utf8_lossy(&stdout).into_owned(),
            stderr: String::from_utf8_lossy(&stderr).into_owned(),
        }
    }
}

/// Log lines as [`log_lines`] gives them, with durations as `<d>`, and
/// places in the stdlib without their line, which moves as it changes.
fn request_log(stderr: &str) -> String {
    log_lines(stderr)
        .lines()
        .map(|line| {
            let line = match [" at=core/", " at=hex/"]
                .into_iter()
                .find_map(|prefix| Some((prefix, line.split_once(prefix)?)))
            {
                Some((prefix, (before, at))) => {
                    let file = at.split(':').next().unwrap_or(at);
                    format!("{before}{prefix}{file}")
                }
                None => line.to_string(),
            };
            match line.split_once(" duration=") {
                Some((before, _)) => format!("{before} duration=<d>\n"),
                None => format!("{line}\n"),
            }
        })
        .collect()
}

#[test]
fn router_routes_errors_and_middleware() {
    // T74 (stdlib §5, D48, D49, D50): routes and `:param`, a static segment
    // before a parameter, 404 and 405, `HEAD`, `~onError`, a panic as a
    // logged 500, middleware in the order added, and the logger.
    let source = r#"type error = NotFound(string) | Broken

let toResponse = (e: error): Http.response =>
  switch e {
  | NotFound(what) => Http.text(`no ${what}`, ~status=404)
  | Broken => Http.text("broken", ~status=503)
  }

let tag = (name: string): Http.middleware => (req, next) => {
  let res = next(req)
  let mut headers = res.headers
  headers->Http.Headers.append("x-mw", name)
  {...res, headers}
}

pub let main = (args: array<string>): result<unit, Error.t> => {
  let port = args->Array.unsafeGet(0)->Int.parse->Option.getOr(0)
  let app =
    Http.router(~onError=toResponse)
    ->Http.use(Http.Middleware.logger)
    ->Http.use(tag("outer"))
    ->Http.use(tag("inner"))
    ->Http.get("/", _ => Ok(Http.text("home")))
    ->Http.get("/users/:id", req => Ok(Http.text(`user ${req->Http.param("id")}`)))
    ->Http.get("/users/new", _ => Ok(Http.text("new user form")))
    ->Http.post("/users/:id", req => Ok(Http.text(`posted ${req->Http.param("id")}`, ~status=201)))
    ->Http.patch("/users/:id/:field", req =>
        Ok(Http.text(`${req->Http.param("id")}.${req->Http.param("field")}`)))
    ->Http.get("/missing/:x", req => Error(NotFound(req->Http.param("x"))))
    ->Http.get("/broken", _ => Error(Broken))
    ->Http.get("/panic", req => Ok(Http.text(req->Http.param("nope"))))
  Http.serve(app, ~port)->Error.context("serving")?
  Console.log("stopped")
  Ok()
}
"#;
    let server = Served::start("router", source);
    let ok = |body: &str| {
        format!(
            "HTTP/1.1 200 OK\ncontent-type: text/plain; charset=utf-8\nx-mw: inner\nx-mw: outer\n\
             content-length: {}\nconnection: close\n\n{body}",
            body.len()
        )
    };
    assert_eq!(server.get("GET", "/"), ok("home"));
    assert_eq!(server.get("GET", "/users/42?x=1"), ok("user 42"));
    assert_eq!(server.get("GET", "/users/new"), ok("new user form"));
    assert_eq!(server.get("GET", "/users/a%20b%2Fc"), ok("user a b/c"));
    assert_eq!(server.get("PATCH", "/users/7/name"), ok("7.name"));
    let head = server.get("HEAD", "/users/9");
    assert!(
        head.ends_with("content-length: 6\nconnection: close\n\n"),
        "{head}"
    );
    let posted = server.get("POST", "/users/7");
    assert!(posted.starts_with("HTTP/1.1 201 Created\n") && posted.ends_with("posted 7"));
    let missing = server.get("GET", "/nope");
    assert!(missing.starts_with("HTTP/1.1 404 Not Found\n") && missing.ends_with("\n\nnot found"));
    assert!(server.get("GET", "/users/").starts_with("HTTP/1.1 404 "));
    let wrong = server.get("DELETE", "/users/7");
    assert!(
        wrong.starts_with("HTTP/1.1 405 Method Not Allowed\n"),
        "{wrong}"
    );
    assert!(wrong.contains("\nallow: GET, POST\n"), "{wrong}");
    assert!(wrong.ends_with("method not allowed"));
    let mapped = server.get("GET", "/missing/cat");
    assert!(
        mapped.starts_with("HTTP/1.1 404 ") && mapped.ends_with("no cat"),
        "{mapped}"
    );
    assert!(server.get("GET", "/broken").starts_with("HTTP/1.1 503 "));
    let panicked = server.get("GET", "/panic");
    assert!(
        panicked.starts_with("HTTP/1.1 500 Internal Server Error\n"),
        "{panicked}"
    );
    assert!(panicked.ends_with("\n\ninternal server error"));
    // A panic leaves the server running.
    assert_eq!(server.get("GET", "/"), ok("home"));
    let run = server.stop();
    assert_eq!(run.stdout, "stopped\n");
    assert_eq!(run.status, 0, "{}", run.stderr);
    insta::assert_snapshot!(request_log(&run.stderr));
}

#[test]
fn router_without_on_error_logs_and_hides_errors() {
    // stdlib §3: an `Error.t` no `~onError` maps is logged with its whole
    // chain, and the client gets a plain 500.
    let source = r#"pub let main = (args: array<string>): result<unit, Error.t> => {
  let port = args->Array.unsafeGet(0)->Int.parse->Option.getOr(0)
  let app =
    Http.router()
    ->Http.get("/config", _ => {
        let text = Fs.readText("/no/such/config.toml")->Error.context("reading config")?
        Ok(Http.text(text))
      })
  Http.serve(app, ~port)->Error.context("serving")?
  Ok()
}
"#;
    let server = Served::start("unmapped", source);
    let answer = server.get("GET", "/config");
    assert!(
        answer.starts_with("HTTP/1.1 500 Internal Server Error\n"),
        "{answer}"
    );
    assert!(answer.ends_with("\n\ninternal server error"), "{answer}");
    assert!(!answer.contains("config.toml"));
    let run = server.stop();
    assert_eq!(run.status, 0, "{}", run.stderr);
    insta::assert_snapshot!(request_log(&run.stderr));
}

#[test]
fn router_mistakes_panic_and_bind_errors_return() {
    // The same route twice panics as the router is built; a port in use is
    // `Error(Bind(...))`.
    let source = r#"pub let main = (args: array<string>): result<unit, Error.t> => {
  if args->Array.unsafeGet(0) == "twice" {
    let _ = Http.router()
      ->Http.get("/users/:id", _ => Ok(Http.text("a")))
      ->Http.get("/users/:name", _ => Ok(Http.text("b")))
  }
  if args->Array.unsafeGet(0) == "pattern" {
    let _ = Http.router()->Http.get("users", _ => Ok(Http.text("a")))
  }
  let port = args->Array.unsafeGet(1)->Int.parse->Option.getOr(0)
  let result = Http.serve(Http.router()->Http.get("/", _ => Ok(Http.text("a"))), ~port)
  switch result {
  | Error(Http.Bind({port: p, message: _})) => Console.log(`cannot bind ${p}`)
  | other => Console.log(other)
  }
  Ok()
}
"#;
    let taken = std::net::TcpListener::bind("[::]:0")
        .or_else(|_| std::net::TcpListener::bind("0.0.0.0:0"))
        .unwrap();
    let port = taken.local_addr().unwrap().port().to_string();
    let twice = run("routetwice", source, &["twice", &port]);
    assert_eq!(twice.stdout, "");
    let shown = short_paths(&twice.stderr);
    assert!(
        shown.starts_with(
            "panic: Http.get: the route GET /users/:name is already in the router, as \
             /users/:id\n  at Http.hex:"
        ),
        "{shown}"
    );
    assert_eq!(twice.status, 101);
    let pattern = run("routepattern", source, &["pattern", &port]);
    assert!(
        pattern
            .stderr
            .starts_with("panic: Http.get: the route \"users\" must start with \"/\"\n"),
        "{}",
        pattern.stderr
    );
    let bound = run("routebind", source, &["bind", &port]);
    assert_eq!(bound.stdout, format!("cannot bind {port}\n"));
    assert_eq!(bound.status, 0);
    drop(taken);
}

/// A copy of the package in `examples/<name>` in a fresh directory, built
/// with `hex build`.
fn copy_package(name: &str, dir_name: &str) -> PathBuf {
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples")
        .join(name);
    let dir = workdir(dir_name);
    std::fs::copy(source.join("hex.toml"), dir.join("hex.toml")).unwrap();
    std::fs::create_dir_all(dir.join("src")).unwrap();
    for entry in std::fs::read_dir(source.join("src")).unwrap() {
        let entry = entry.unwrap();
        std::fs::copy(entry.path(), dir.join("src").join(entry.file_name())).unwrap();
    }
    let built = build_command().current_dir(&dir).output().unwrap();
    assert!(built.status.success(), "{}", text(&built).1);
    dir
}

#[test]
fn todo_api_example_end_to_end() {
    // T75: `examples/todo-api` as written (`main.hex`, `api.hex`,
    // `store.hex`, `todo.hex`), built as a package and driven over HTTP:
    // every route, and every error `api.hex` maps (D48).
    let server = Served::package("todo-api", &[]);
    assert_eq!(server.json("GET", "/todos", ""), (200, "[]".into()));
    assert_eq!(
        server.json("POST", "/todos", r#"{"title": "  Write the parser  "}"#),
        (
            201,
            r#"{"id":1,"title":"Write the parser","done":false}"#.into()
        )
    );
    assert_eq!(
        server.json("POST", "/todos", r#"{"title": "Ship v0.1"}"#),
        (201, r#"{"id":2,"title":"Ship v0.1","done":false}"#.into())
    );
    assert_eq!(
        server.json("GET", "/todos/1", ""),
        (
            200,
            r#"{"id":1,"title":"Write the parser","done":false}"#.into()
        )
    );
    assert_eq!(
        server.json("PATCH", "/todos/1", r#"{"done": true}"#),
        (
            200,
            r#"{"id":1,"title":"Write the parser","done":true}"#.into()
        )
    );
    assert_eq!(
        server.json("PATCH", "/todos/2", r#"{"title": "Ship it"}"#),
        (200, r#"{"id":2,"title":"Ship it","done":false}"#.into())
    );
    assert_eq!(
        server.json("GET", "/todos", ""),
        (
            200,
            r#"[{"id":1,"title":"Write the parser","done":true},{"id":2,"title":"Ship it","done":false}]"#
                .into()
        )
    );
    let error = |message: &str| format!(r#"{{"error":"{message}"}}"#);
    assert_eq!(
        server.json("POST", "/todos", "{title:"),
        (400, error("request body is not valid JSON"))
    );
    assert_eq!(
        server.json("POST", "/todos", "{}"),
        (
            400,
            error(r#"unexpected JSON: missing field \"title\" at $"#)
        )
    );
    assert_eq!(
        server.json("POST", "/todos", r#"{"title": "   "}"#),
        (422, error("title must not be empty"))
    );
    let long = format!(r#"{{"title": "{}"}}"#, "x".repeat(201));
    assert_eq!(
        server.json("POST", "/todos", &long),
        (422, error("title is 201 characters; the limit is 200"))
    );
    assert_eq!(
        server.json("PATCH", "/todos/1", r#"{"done": "yes"}"#),
        (
            400,
            error("unexpected JSON: expected bool at $.done, found string")
        )
    );
    assert_eq!(
        server.json("GET", "/todos/abc", ""),
        (400, error(r#"\"abc\" is not a todo id"#))
    );
    assert_eq!(
        server.json("GET", "/todos/9", ""),
        (404, error("no todo with id 9"))
    );
    assert_eq!(server.json("DELETE", "/todos/2", ""), (204, String::new()));
    assert_eq!(
        server.json("DELETE", "/todos/2", ""),
        (404, error("no todo with id 2"))
    );
    let wrong = server.get("PUT", "/todos");
    assert!(
        wrong.starts_with("HTTP/1.1 405 ") && wrong.contains("\nallow: GET, POST\n"),
        "{wrong}"
    );
    // JSON answers say so.
    let answer = server.get("GET", "/todos/1");
    assert!(
        answer.contains("\ncontent-type: application/json\n"),
        "{answer}"
    );
    let port = server.port;
    let run = server.stop();
    assert_eq!(run.stdout, format!("listening on :{port}\n"));
    assert_eq!(run.status, 0, "{}", run.stderr);
    insta::assert_snapshot!(request_log(&run.stderr));
}

#[test]
fn todo_api_main_reports_a_port_in_use() {
    // `main.hex` returns the error of `Http.serve` with its context.
    let taken = std::net::TcpListener::bind("[::]:0")
        .or_else(|_| std::net::TcpListener::bind("0.0.0.0:0"))
        .unwrap();
    let port = taken.local_addr().unwrap().port();
    let dir = copy_package("todo-api", "todoport");
    let output = Command::new(dir.join("todo-api"))
        .args(["--port", &port.to_string()])
        .env("HEX_LEAK_CHECK", "1")
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    let (stdout, stderr) = text(&output);
    assert_eq!(stdout, format!("listening on :{port}\n"));
    let prefix =
        format!("error: menjalankan server\n  caused by: Bind({{port: {port}, message: \"");
    assert!(stderr.starts_with(&prefix), "{stderr}");
    assert_eq!(output.status.code(), Some(1));
    drop(taken);
}

/// Writes a package `name` with `files` (paths under the package), runs
/// `hex test` with `args` in it, and gives how it went, with the time of
/// the package line as `<t>`.
fn hex_test(name: &str, files: &[(&str, &str)], args: &[&str]) -> Run {
    without_times(hex_test_raw(name, files, args))
}

/// `run`, with the time of each package line written `<t>`.
fn without_times(mut run: Run) -> Run {
    run.stdout = run
        .stdout
        .lines()
        .map(|line| {
            // The share of `-cover` comes after the time (T164).
            let (line, coverage) = match line.split_once("  coverage: ") {
                Some((line, share)) => (line, format!("  coverage: {share}")),
                None => (line, String::new()),
            };
            match line.rsplit_once("  ") {
                Some((before, time))
                    if time.ends_with('s') && time[..time.len() - 1].parse::<f64>().is_ok() =>
                {
                    format!("{before}  <t>{coverage}\n")
                }
                _ => format!("{line}{coverage}\n"),
            }
        })
        .collect();
    run
}

/// [`hex_test`], with the time of the package line as it was printed.
fn hex_test_raw(name: &str, files: &[(&str, &str)], args: &[&str]) -> Run {
    let dir = test_package(name, files);
    let run = hex_test_dir(&dir, args);
    let _ = std::fs::remove_dir_all(&dir);
    run
}

/// A new package `name` in a fresh directory, with `files`.
fn test_package(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = workdir(name);
    std::fs::write(
        dir.join("hex.toml"),
        format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n"),
    )
    .unwrap();
    for (path, text) in files {
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    dir
}

/// `hex test args` in the package `dir`, which stays.
fn hex_test_dir(dir: &Path, args: &[&str]) -> Run {
    runtime();
    let output = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("test")
        .args(args)
        .current_dir(dir)
        .env("HEX_LEAK_CHECK", "1")
        .output()
        .unwrap();
    let (stdout, stderr) = text(&output);
    Run {
        status: output.status.code().unwrap_or(-1),
        stdout,
        stderr,
    }
}

const CALC_MAIN: &str = "pub let main = (_args: array<string>): result<unit, Error.t> => {\n  Console.log(Calc.add(1, 2))\n  Ok()\n}\n";
const CALC: &str =
    "pub let add = (a: int, b: int): int => a + b\nlet secret = (n: int): int => n * 2\n";

#[test]
fn test_equal_uses_builtin_impls() {
    // T101: `Test.equal` compares through an `impl Eq`, and shows the two
    // values of a failure through an `impl Show`.
    let money = "pub type t = {cents: int, note: string}\n\n\
                 impl Eq for t = {\n  let equal = (a, b) => a.cents == b.cents\n}\n\n\
                 impl Show for t = {\n  let show = m => `${m.cents} cents`\n}\n";
    let tests = "let testSame = () => Test.equal({cents: 5, note: \"a\"}, {cents: 5, note: \"b\"})\n\n\
                 let testDifferent = () => Test.equal({cents: 5, note: \"a\"}, {cents: 6, note: \"a\"})\n";
    let run = hex_test(
        "money",
        &[
            (
                "src/main.hex",
                "pub let main = (_args: array<string>): result<unit, Error.t> => Ok()\n",
            ),
            ("src/money.hex", money),
            ("src/money.test.hex", tests),
        ],
        &[],
    );
    assert_eq!(run.stderr, "");
    assert_eq!(run.status, 1);
    insta::assert_snapshot!(run.stdout);
}

/// `hex test` output with each benchmark's time as `<ns>` and its columns
/// joined by one space.
fn bench_masked(stdout: &str) -> String {
    stdout
        .lines()
        .map(|line| {
            let words: Vec<&str> = line.split_whitespace().collect();
            match words.iter().position(|w| *w == "ns/op") {
                Some(at) if at > 0 => {
                    let mut words: Vec<String> = words.iter().map(|w| w.to_string()).collect();
                    words[at - 1] = "<ns>".to_string();
                    format!("{}\n", words.join(" "))
                }
                _ => format!("{line}\n"),
            }
        })
        .collect()
}

#[test]
fn hex_test_reads_dot_test_files() {
    // A test file is named after its module, `Words.test.hex` for
    // `words.hex`, in whatever folder it is. Its tests, examples,
    // benchmarks and fuzz targets are all found, name `Test` and `Bench`,
    // and see the module's private `separator`. `hex build` leaves the
    // file out.
    let words = "let separator = \",\"\n\
                 pub let split = (text: string): array<string> => text->String.split(separator)\n";
    let tests = r#"let testSplit = () => Test.equal(split(`a${separator}b`), ["a", "b"])

let testNamesItsModule = () => Test.equal(Words.split("a"), ["a"])

let exampleSplit = () => {
  Console.log(split("a,b"))
  // Output:
  // ["a", "b"]
}

let benchSplit = () => Bench.loop(() => split("a,b,c"))

let fuzzSplitJoin = (parts: array<int>) => {
  let text = parts->Array.map(n => `${n}`)->Array.join(separator)
  if Array.length(parts) > 0 {
    Test.equal(split(text)->Array.join(separator), text)
  }
}
"#;
    let files = [
        (
            "src/main.hex",
            "pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
             Console.log(Words.split(\"a,b\"))\n  Ok()\n}\n",
        ),
        ("src/text/words.hex", words),
        ("src/checks/Words.test.hex", tests),
    ];
    let all = hex_test(
        "dottest",
        &files,
        &["-v", "-bench", ".", "-benchtime", "10x"],
    );
    assert_eq!((all.status, all.stderr.as_str()), (0, ""), "{}", all.stdout);
    insta::assert_snapshot!(bench_masked(&all.stdout));

    let one = hex_test("dottest-run", &files, &["-run", "Names"]);
    assert_eq!(one.stdout, "ok    dottest-run  1 test  <t>\n");

    let fuzzed = hex_test(
        "dottest-fuzz",
        &files,
        &["-fuzz", "SplitJoin", "-fuzztime", "200x"],
    );
    assert_eq!(fuzzed.status, 0, "{}{}", fuzzed.stdout, fuzzed.stderr);

    // The program is built without the test file.
    let dir = workdir("dottest-build");
    std::fs::write(
        dir.join("hex.toml"),
        "[package]\nname = \"dottest\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n",
    )
    .unwrap();
    for (path, text) in files {
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        // A test file that would not build, were it read.
        let text = text.replace("Test.equal(split(`a", "Test.missing(split(`a");
        std::fs::write(path, text).unwrap();
    }
    runtime();
    let built = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("build")
        .current_dir(&dir)
        .output()
        .unwrap();
    let (_, stderr) = text(&built);
    assert!(built.status.success(), "{stderr}");
    let ran = Command::new(dir.join("dottest")).output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(text(&ran).0, "[\"a\", \"b\"]\n");
}

/// A module whose doc comments have examples (D114): two that pass, one
/// on a JSDoc comment, one that is not run, and a fence that is text.
const SHELF: &str = r#"/***
A shelf of numbers.

## Examples

```hex
let shelf = Shelf.add([1], 2)
shelf == [1, 2]
Shelf.count(shelf) == 2
```
*/

/**
`add(shelf, n)` returns `shelf` with `n` at its end.

```hex
this fence is not under the heading, so it is text
```

## Examples

```hex
Shelf.add([], 7) == [7]
[Shelf.add([1], 2), []]->Array.length == 2
```

```hex ignore
Shelf.add(fromTheNetwork(), 1) == [1]
```

```text
neither is this one compiled
```
*/
pub let add = (shelf: array<int>, n: int): array<int> => shelf->Array.concat([n])

/**
An example on an item that no other file sees is text.

## Examples

```hex
this is not compiled either
```
*/
let hidden = (shelf: array<int>): int => Array.length(shelf)

/**
 * `count(shelf)` returns how many numbers `shelf` has.
 *
 * ## Examples
 *
 * ```hex
 * Shelf.count([]) == 0
 * Shelf.count([4, 5]) > 1
 * ```
 */
pub let count = (shelf: array<int>): int => hidden(shelf)
"#;

const SHELF_MAIN: &str = "pub let main = (_args: array<string>): result<unit, Error.t> => {\n  Console.log(Shelf.count(Shelf.add([], 1)))\n  Ok()\n}\n";

#[test]
fn hex_test_runs_the_examples_of_doc_comments() {
    // D114 (stdlib §7): each `hex` fence under `## Examples`, in the doc
    // comment of a `pub` item or of the module, is a test named as its
    // item. A module needs no test file for them to run; they run beside
    // the tests of one that has, and count with them.
    let files = [("src/main.hex", SHELF_MAIN), ("src/Shelf.hex", SHELF)];
    let run = hex_test("shelf", &files, &["-v"]);
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "--- PASS: Shelf\n--- PASS: Shelf.add\n--- PASS: Shelf.count\nok    shelf  3 tests  <t>\n"
    );
    assert_eq!(run.status, 0);

    // `-run` picks them by name.
    let picked = hex_test("shelf-run", &files, &["-v", "-run", "Shelf.count"]);
    assert_eq!(
        picked.stdout, "--- PASS: Shelf.count\nok    shelf-run  1 test  <t>\n",
        "{}",
        picked.stderr
    );

    // With the tests of a test file, which see the private items.
    let with_tests = [
        ("src/main.hex", SHELF_MAIN),
        ("src/Shelf.hex", SHELF),
        (
            "src/Shelf.test.hex",
            "let testHidden = () => Test.equal(hidden([1, 2]), 2)\n",
        ),
    ];
    let both = hex_test("shelf-both", &with_tests, &["-v"]);
    assert_eq!(
        both.stdout,
        "--- PASS: testHidden\n--- PASS: Shelf\n--- PASS: Shelf.add\n--- PASS: Shelf.count\n\
         ok    shelf-both  4 tests  <t>\n",
        "{}",
        both.stderr
    );
}

#[test]
fn hex_test_runs_the_examples_of_a_constructor_s_doc() {
    // FV13b: the doc comment of a constructor of a `pub` type is read as
    // an item's is; its examples are tests named as it is written in
    // another file. Those of an opaque type's constructors, which no other
    // file sees, are not.
    let orders = "\
pub type status =
  /**
   * Nothing is paid yet.
   *
   * ## Examples
   *
   * ```hex
   * Orders.isOpen(Orders.Cart)
   * ```
   */
  | Cart
  /**
  Paid in full.

  ## Examples

  ```hex
  !Orders.isOpen(Orders.Paid(10))
  Orders.isOpen(Orders.Paid(0)) == false
  ```
  */
  | Paid(int)

pub opaque type id =
  /**
  ## Examples

  ```hex
  false
  ```
  */
  | Id(int)

pub let isOpen = (s: status): bool =>
  switch s {
  | Cart => true
  | Paid(_) => false
  }
";
    let main = "pub let main = (_args: array<string>): result<unit, Error.t> => Ok()\n";
    let files = [("src/main.hex", main), ("src/Orders.hex", orders)];
    let run = hex_test("orders", &files, &["-v"]);
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "--- PASS: Orders.Cart\n--- PASS: Orders.Paid\nok    orders  2 tests  <t>\n"
    );
    assert_eq!(run.status, 0);

    let failing = orders.replace(
        "!Orders.isOpen(Orders.Paid(10))",
        "Orders.isOpen(Orders.Paid(10))",
    );
    let files = [files[0], ("src/Orders.hex", &*failing)];
    let run = hex_test("orders-fails", &files, &[]);
    assert_eq!(run.status, 1, "{}", run.stdout);
    assert!(run.stdout.contains("Orders.Paid"), "{}", run.stdout);
    assert!(run.stdout.contains("src/Orders.hex:18:"), "{}", run.stdout);
}

#[test]
fn hex_test_reports_the_failed_line_of_an_example() {
    // A line that is `false` fails its example at the line in the doc
    // comment, with the expression; `a == b` shows both values. The
    // example stops there, and the others run. A second example of one
    // item is named `#2`.
    let shelf = SHELF
        .replace("Shelf.add([], 7) == [7]", "Shelf.add([], 7) == [7, 8]")
        .replace("Shelf.count([4, 5]) > 1", "Shelf.count([4, 5]) > 2")
        .replace(
            "```hex ignore\nShelf.add(fromTheNetwork(), 1) == [1]",
            "```hex\nlet long = Shelf.add(\n  [1, 2],\n  3,\n)\n!(Shelf.count(long) == 3)\nShelf.count(long) == 0",
        );
    let files = [("src/main.hex", SHELF_MAIN), ("src/Shelf.hex", &*shelf)];
    let run = hex_test("shelf-fails", &files, &[]);
    assert_eq!(run.stderr, "");
    assert_eq!(run.status, 1);
    insta::assert_snapshot!(run.stdout);
}

#[test]
fn an_example_that_does_not_compile_stops_hex_test() {
    // An example is checked as code in another file of the package: a
    // type error and a name that is not found point at the line in the
    // doc comment, and a private item of its own module is private to it.
    // `hex build` never reads the examples.
    let shelf = SHELF
        .replace("Shelf.add([], 7) == [7]", "Shelf.add([], \"seven\") == [7]")
        .replace("Shelf.count([]) == 0", "Shelf.hidden([]) == 0")
        .replace("Shelf.count(shelf) == 2", "Shelves.count(shelf) == 2");
    let files = [("src/main.hex", SHELF_MAIN), ("src/Shelf.hex", &*shelf)];
    let run = hex_test("shelf-errors", &files, &[]);
    assert_eq!(run.stdout, "");
    assert_eq!(run.status, 1);
    insta::assert_snapshot!(run.stderr);

    // A fence that the comment ends in is said, not skipped; so is a
    // bracket that an example leaves open.
    let open = SHELF
        .replace(
            "Shelf.count(shelf) == 2\n```\n",
            "Shelf.count(shelf) == 2\n",
        )
        .replace("Shelf.add([], 7) == [7]", "Shelf.add([], 7 == [7]");
    let files = [("src/main.hex", SHELF_MAIN), ("src/Shelf.hex", &*open)];
    let run = hex_test("shelf-open", &files, &[]);
    assert_eq!(run.status, 1);
    insta::assert_snapshot!(run.stderr);

    let dir = workdir("shelf-build");
    std::fs::write(
        dir.join("hex.toml"),
        "[package]\nname = \"shelf\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n",
    )
    .unwrap();
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("src/main.hex"), SHELF_MAIN).unwrap();
    std::fs::write(dir.join("src/Shelf.hex"), &shelf).unwrap();
    runtime();
    let built = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("build")
        .current_dir(&dir)
        .output()
        .unwrap();
    let (_, stderr) = text(&built);
    assert!(built.status.success(), "{stderr}");
    let ran = Command::new(dir.join("shelf")).output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(text(&ran).0, "1\n");
}

#[test]
fn only_the_standard_library_s_test_modules_use_them_in_examples() {
    // T424: the examples of `PageTest` use it (above), but an example in a
    // package's own module is no test file, so `PageTest` is refused there.
    let shelf = "/**\n`size` is one.\n\n## Examples\n\n```hex\n\
                 let l = PageTest.Any(PageTest.Button)\nsize == 1\n```\n*/\n\
                 pub let size = 1\n";
    let run = hex_test_raw(
        "examples-page-test",
        &[
            (
                "src/main.hex",
                "pub let main = (_args: array<string>): result<unit, Error.t> => Ok()\n",
            ),
            ("src/shelf.hex", shelf),
        ],
        &[],
    );
    assert_eq!(run.status, 1, "{}", run.stdout);
    assert!(
        run.stderr.contains(
            "error: `PageTest` is only available in `.test.hex` files\n --> src/shelf.hex:7:9"
        ),
        "{}",
        run.stderr
    );
}

#[test]
fn the_examples_of_the_standard_library_run() {
    // D114: the examples in the doc comments of `lib/core` and `lib/hex`
    // are run here, by `hex test -std`, and in no package's `hex test`:
    // a package that only uses `Option` runs none of them.
    let files = [("src/main.hex", SHELF_MAIN), ("src/Shelf.hex", SHELF)];
    let run = hex_test("std-examples", &files, &["-std", "-v"]);
    assert_eq!(run.stderr, "");
    assert_eq!(run.status, 0, "{}", run.stdout);
    // The package's own tests are not in this run.
    assert!(!run.stdout.contains("Shelf"), "{}", run.stdout);
    let passed = |name: &str| run.stdout.contains(&format!("--- PASS: {name}\n"));
    for name in [
        "Option",
        "Option.map",
        "Option.forEach",
        "Result",
        "Result.all",
        // A module for test files runs its examples too (T424).
        "PageTest.click",
        // `Env.all` (T418), `formAs` (T419) and `hex/validate` (T416).
        "Env.all",
        "Http.Request.formAs",
        "Validate.Length",
        "Validate.isEmail",
        "Validate.isUrl",
    ] {
        assert!(passed(name), "`{name}` did not run:\n{}", run.stdout);
    }
    let last = run.stdout.lines().last().unwrap_or_default();
    assert!(last.starts_with("ok    std  "), "{last}");

    let uses = "/**\n`some(n)` wraps it.\n\n## Examples\n\n```hex\nUses.some(1)->Option.isSome\n```\n*/\npub let some = (n: int): option<int> => Some(n)->Option.map(x => x)\n";
    let own = hex_test(
        "std-not-here",
        &[
            ("src/main.hex", CALC_MAIN),
            ("src/calc.hex", CALC),
            ("src/Uses.hex", uses),
        ],
        &["-v"],
    );
    assert_eq!(
        own.stdout, "--- PASS: Uses.some\nok    std-not-here  1 test  <t>\n",
        "{}",
        own.stderr
    );
}

#[test]
fn hex_test_runs_benchmarks() {
    // T137 (stdlib §7): `bench...` functions with `Bench.loop`, run by
    // `-bench` after the tests, one at a time, as Go's: iterations, time,
    // bytes and allocations per iteration. `-benchtime 100x` runs 100; a
    // time grows the rounds until one lasts it. A benchmark that never
    // calls `Bench.loop`, or fails a check, fails; `Bench.loop` outside a
    // benchmark panics. Without `-bench`, none run.
    let words = "pub let split = (text: string): array<string> => text->String.split(\",\")\n\
                 pub let add = (a: int, b: int): int => a + b\n";
    let tests = r#"let testSplit = () => Test.equal(Words.split("a,b"), ["a", "b"])

let testLoopOutside = () => Bench.loop(() => 1)

let benchSplit = () => Bench.loop(() => Words.split("a,b,c,d"))

let benchAdd = () => Bench.loop(() => Words.add(1, 2))

let benchChecked = () => {
  Test.equal(Words.add(1, 1), 3)
  Bench.loop(() => Words.add(1, 2))
}

let benchNothing = () => ()
"#;
    let files = [
        (
            "src/main.hex",
            "pub let main = (_args: array<string>): result<unit, Error.t> => Ok()\n",
        ),
        ("src/words.hex", words),
        ("src/words.test.hex", tests),
    ];
    let counted = hex_test("benches", &files, &["-bench", ".", "-benchtime", "100x"]);
    assert_eq!(counted.status, 1, "{}", counted.stderr);
    assert_eq!(counted.stderr, "");
    insta::assert_snapshot!(bench_masked(&counted.stdout));

    // A time: the rounds grow past one iteration.
    let timed = hex_test(
        "benches-timed",
        &files,
        &["-run", "Split", "-bench", "Split", "-benchtime", "20ms"],
    );
    assert_eq!(timed.status, 0, "{}", timed.stdout);
    let line = timed.stdout.lines().next().unwrap_or_default();
    let words: Vec<&str> = line.split_whitespace().collect();
    assert_eq!(words.first(), Some(&"benchSplit"), "{}", timed.stdout);
    let n: u64 = words[1].parse().unwrap();
    assert!(n > 1, "{line}");
    // The array; its four parts are short strings, held in their values
    // (D131).
    assert!(line.ends_with("B/op       1 allocs/op"), "{line}");
    assert_eq!(
        timed.stdout.lines().nth(1),
        Some("ok    benches-timed  1 test, 1 benchmark  <t>")
    );

    // Without `-bench`, only the tests.
    let plain = hex_test("benches-plain", &files, &["-run", "Split"]);
    assert_eq!(plain.stdout, "ok    benches-plain  1 test  <t>\n");

    // A `-benchtime` that is neither a time nor a count.
    let bad = hex_test(
        "benches-bad",
        &files,
        &["-bench", ".", "-benchtime", "soon"],
    );
    assert_eq!(bad.status, 2);
    assert!(
        bad.stderr
            .contains("`-benchtime soon` is not a time or a count"),
        "{}",
        bad.stderr
    );

    // A benchmark must be `() => unit`.
    let wrong = hex_test(
        "benches-wrong",
        &[
            files[0],
            files[1],
            (
                "src/words.test.hex",
                "let benchWords = (n: int) => Bench.loop(() => n)\n",
            ),
        ],
        &["-bench", "."],
    );
    assert_eq!(wrong.status, 1);
    assert!(
        wrong
            .stderr
            .contains("error: the benchmark `benchWords` must take nothing and give `unit`"),
        "{}",
        wrong.stderr
    );
}

/// Runs `hex test` with `args` in the package `dir`, with the time of the
/// package line as `<t>` and the count of runs before a failure as `<n>`.
fn hex_test_in(dir: &Path, args: &[&str]) -> Run {
    runtime();
    let output = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("test")
        .args(args)
        .current_dir(dir)
        .env("HEX_LEAK_CHECK", "1")
        .env("HEX_FUZZ_SEED", "11")
        .output()
        .unwrap();
    let (stdout, stderr) = text(&output);
    let stdout = stdout
        .lines()
        .map(|line| {
            let line = match line.rsplit_once("  ") {
                Some((before, time))
                    if time.ends_with('s') && time[..time.len() - 1].parse::<f64>().is_ok() =>
                {
                    format!("{before}  <t>")
                }
                _ => line.to_string(),
            };
            match line.split_once("input after ") {
                Some((before, rest)) => match rest.split_once(" runs") {
                    Some((_, after)) => format!("{before}input after <n> runs{after}\n"),
                    None => format!("{line}\n"),
                },
                None => format!("{line}\n"),
            }
        })
        .collect();
    Run {
        status: output.status.code().unwrap_or(-1),
        stdout,
        stderr,
    }
}

#[test]
fn hex_test_fuzzes_targets() {
    // T138 (stdlib §7, D91, D124): `fuzz...` functions take values of any
    // type made of numbers, strings, arrays, options, tuples, records and
    // variants. `-fuzz` generates them until a run fails, shrinks the
    // input to the simplest that still fails, and keeps it in
    // `testdata/fuzz/<name>/` as JSON; `hex test` then runs each kept
    // input as a subtest. A target that holds runs for `-fuzztime`.
    let dir = workdir("fuzz");
    let words =
        "pub let split = (text: string, sep: string): array<string> => text->String.split(sep)\n";
    let tests = r#"let fuzzSplitJoin = (s: string, sep: string) =>
  if sep != "" {
    Test.equal(Words.split(s, sep)->Array.join(sep), s)
  }

type rec shape = Circle(float) | Rect({w: int, h: int}) | Group(array<shape>)

let fuzzNoBigRect = (shapes: array<shape>, label: option<(string, char)>) =>
  for s in shapes {
    switch s {
    | Rect({w, h}) if w > 50 && h < 0 => Test.error(`a ${w} by ${h} rect, ${label}`)
    | _ => ()
    }
  }
"#;
    for (path, text) in [
        (
            "hex.toml",
            "[package]\nname = \"fuzz\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n",
        ),
        (
            "src/main.hex",
            "pub let main = (_args: array<string>): result<unit, Error.t> => Ok()\n",
        ),
        ("src/words.hex", words),
        ("src/words.test.hex", tests),
    ] {
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    // Without `-fuzz`, a target with no kept inputs passes.
    let plain = hex_test_in(&dir, &[]);
    assert_eq!(
        plain.stdout, "ok    fuzz  2 tests  <t>\n",
        "{}",
        plain.stderr
    );

    // A target that holds, for a number of runs.
    let held = hex_test_in(&dir, &["-fuzz", "SplitJoin", "-fuzztime", "3000x"]);
    assert_eq!(
        held.stdout, "fuzzSplitJoin  3000 runs, no failure\nok    fuzz  2 tests  <t>\n",
        "{}",
        held.stderr
    );

    // One that fails: the simplest input, kept.
    let found = hex_test_in(&dir, &["-fuzz", "BigRect", "-fuzztime", "60s"]);
    assert_eq!(found.status, 1, "{}", found.stderr);
    insta::assert_snapshot!(found.stdout);
    let kept: Vec<_> = std::fs::read_dir(dir.join("src/testdata/fuzz/fuzzNoBigRect"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    assert_eq!(kept.len(), 1);
    assert_eq!(
        std::fs::read_to_string(&kept[0]).unwrap(),
        "hex fuzz v1\n[{\"tag\":\"Rect\",\"value\":{\"w\":51,\"h\":-1}}]\nnull\n"
    );

    // From now on, an ordinary subtest; a broken file fails by name.
    std::fs::write(
        dir.join("src/testdata/fuzz/fuzzNoBigRect/broken"),
        "hex fuzz v1\n[]\n",
    )
    .unwrap();
    let again = hex_test_in(&dir, &["-v"]);
    assert_eq!(again.status, 1);
    insta::assert_snapshot!("hex_test_fuzzes_targets_corpus", again.stdout);

    // `-fuzz` names one target.
    let none = hex_test_in(&dir, &["-fuzz", "Nothing"]);
    assert_eq!(none.status, 1);
    assert!(
        none.stderr
            .contains("no fuzz target matches `-fuzz Nothing`"),
        "{}",
        none.stderr
    );
    let many = hex_test_in(&dir, &["-fuzz", "fuzz"]);
    assert!(
        many.stderr
            .contains("`-fuzz fuzz` matches fuzzSplitJoin, fuzzNoBigRect; name one of them"),
        "{}",
        many.stderr
    );

    // A parameter whose values cannot be made.
    std::fs::write(
        dir.join("src/words.test.hex"),
        "let fuzzCalls = (f: int => int) => Test.equal(f(1), 1)\n",
    )
    .unwrap();
    let wrong = hex_test_in(&dir, &[]);
    assert_eq!(wrong.status, 1);
    assert!(
        wrong
            .stderr
            .contains("error: the fuzz target `fuzzCalls` takes a value that cannot be fuzzed"),
        "{}",
        wrong.stderr
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn hex_test_reports_failures() {
    // T76 (stdlib §7, D42, D48.8, D49): a failed `Test.equal` with the
    // place of the call, and a `^` where long lines differ; subtests by
    // name; `Test.error` goes on and `Test.fatal` stops; a returned
    // `Error`, with its chain; a panic; a check from a task the test
    // started. The tests see the module's private items.
    let tests = r#"type point = {x: int, label: string}

let testAdd = () => Test.equal(add(1, 2), 3)

let testSecret = () => Test.equal(secret(4), 9)

let testTable = () => {
  let cases = [(1, 1, 2), (2, 2, 5), (0, 0, 0)]
  for (a, b, want) in cases {
    Test.run(`${a}+${b}`, () => Test.equal(add(a, b), want))
  }
}

let testStrings = () => Test.equal("hello world, this is long text", "hello world, this is lung text")

let testRecord = () => Test.equal({x: 1, label: "a"}, {x: 1, label: "b"})

let testErrors = () => {
  Test.error("first problem")
  Test.error("second problem")
}

let testFatal = () => {
  Test.fatal("stop here")
  Test.error("never")
}

let testReturns = () => {
  let text = Fs.readText("/no/such/file")->Error.context("reading the input")?
  Test.equal(text, "")
  Ok()
}

let testReturnsOk = (): result<unit, string> => Ok()

let testPanics = () => {
  let xs = [1]
  Test.equal(xs->Array.unsafeGet(3), 1)
}

let testInTask = () => {
  let (a, b) = Task.both(() => add(1, 1), () => {
    Test.equal(add(2, 2), 5)
    0
  })
  Test.equal(a + b, 2)
}

let helper = () => 1
let tester = (n: int) => n
"#;
    let run = hex_test(
        "calc",
        &[
            ("src/main.hex", CALC_MAIN),
            ("src/calc.hex", CALC),
            ("src/calc.test.hex", tests),
        ],
        &[],
    );
    assert_eq!(run.stderr, "");
    assert_eq!(run.status, 1);
    insta::assert_snapshot!(run.stdout);
}

#[test]
fn hex_test_passes_and_picks_tests() {
    // Passing tests print only the package line, or every test with `-v`;
    // `-run` picks tests, and subtests after a `/`. Tests run at the same
    // time; tests of modules in directories are found too.
    let tests = r#"let testAdd = () => Test.equal(add(1, 2), 3)

let testSlowA = () => Task.sleep(~ms=300)

let testSlowB = () => Task.sleep(~ms=300)

let testTable = () => {
  for n in 1 to 3 {
    Test.run(`n${n}`, () => Test.equal(add(n, 0), n))
  }
}
"#;
    let files = [
        ("src/main.hex", CALC_MAIN),
        ("src/calc.hex", CALC),
        ("src/calc.test.hex", tests),
        ("src/net/wire.hex", "pub let size = 4\n"),
        (
            "src/net/wire.test.hex",
            "let testSize = () => Test.equal(size, 4)\n",
        ),
    ];
    let start = Instant::now();
    let all = hex_test("calcok", &files, &[]);
    assert_eq!(all.stdout, "ok    calcok  5 tests (3 subtests)  <t>\n");
    assert_eq!(all.status, 0, "{}", all.stderr);
    assert!(start.elapsed() < Duration::from_secs(30));
    let verbose = hex_test("calcv", &files, &["-v", "-run", "Table/2"]);
    assert_eq!(
        verbose.stdout,
        "--- PASS: testTable\n--- PASS: testTable/n2\nok    calcv  1 test (1 subtest)  <t>\n"
    );
    let none = hex_test("calcnone", &files, &["-run", "Nothing"]);
    assert_eq!(none.stdout, "ok    calcnone  0 tests  <t>\n");
    let empty = hex_test(
        "calcempty",
        &[("src/main.hex", CALC_MAIN), ("src/calc.hex", CALC)],
        &[],
    );
    assert_eq!(empty.stdout, "?     calcempty  no test files\n");
    assert_eq!(empty.status, 0);
}

#[test]
fn hex_test_runs_tests_at_the_same_time() {
    let tests: String = (0..4)
        .map(|i| format!("let testSleep{i} = () => Task.sleep(~ms=400)\n"))
        .collect();
    let dir_files = [
        ("src/main.hex", CALC_MAIN),
        ("src/calc.hex", CALC),
        ("src/calc.test.hex", tests.as_str()),
    ];
    // The runner's own time, without the compiler's.
    let run = hex_test_raw("calcpar", &dir_files, &[]);
    let line = run.stdout.trim();
    let seconds: f64 = line
        .rsplit_once("  ")
        .and_then(|(_, t)| t.strip_suffix('s'))
        .and_then(|t| t.parse().ok())
        .unwrap_or_else(|| panic!("no time in {line:?}"));
    assert!(line.starts_with("ok    calcpar  4 tests  "), "{line}");
    assert!(
        (0.39..1.2).contains(&seconds),
        "the tests ran one after another: {line}"
    );
}

/// The package of `hex doc`'s tests: `guide`, with a path dependency
/// `side`, a module with a doc comment, an example and a type that a
/// signature names, and one without a doc comment.
fn guide_package(name: &str) -> PathBuf {
    let dir = workdir(name);
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::create_dir_all(dir.join("side/src")).unwrap();
    std::fs::write(
        dir.join("hex.toml"),
        "[package]\nname = \"guide\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n\n\
         [dependencies]\nside = { path = \"side\" }\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("side/hex.toml"),
        "[package]\nname = \"side\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.hex"),
        "pub let main = (_args: array<string>): result<unit, Error.t> => Ok()\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("side/src/main.hex"),
        "pub let main = (_args: array<string>): result<unit, Error.t> => Ok()\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("src/greet.hex"),
        "/***\nGreetings and colors.\n*/\n\n\
         /**\n`hello(name)` greets someone by name.\n\n\
         ## Examples\n\n```hex\nhello(\"Hex\") == \"hi Hex\"\n```\n*/\n\
         pub let hello = (name: string): string => `hi ${name}`\n\n\
         /** A color. */\n\
         pub type color =\n  \
         | Red\n  \
         | Blue\n\n\
         /**\n * Gives the same color back.\n */\n\
         pub let paint = (c: color): color => c\n\n\
         /// Three slashes are a comment, so this has no description.\n\
         pub let plain = 1\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("src/greet.test.hex"),
        "let exampleHello = () => {\n  \
         Console.log(hello(\"Hex\"))\n  \
         // Output: hi Hex\n}\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("side/src/note.hex"),
        "/** A short note. */\npub let shout = (text: string): string => text\n",
    )
    .unwrap();
    dir
}

#[test]
fn hex_doc_writes_pages_for_the_package_deps_and_std() {
    // T113 (D75): `hex doc` writes one HTML page per module to `target/doc`,
    // for this package, a path dependency, and `std`. A `pub` item shows
    // its signature, its `/** */` comment, and the `example...` that names it.
    // The `/*** */` at the top of a file is shown under the module's name (D103).
    let dir = guide_package("hexdoc");
    let output = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("doc")
        .current_dir(&dir)
        .output()
        .unwrap();
    let (stdout, stderr) = text(&output);
    assert_eq!(stderr, "", "{stderr}");
    assert_eq!(output.status.code(), Some(0), "{stdout}");
    let index = std::fs::read_to_string(dir.join("target/doc/index.html")).unwrap();
    assert!(index.contains("std/Array.html"), "{index}");
    assert!(index.contains("guide/Greet.html"), "{index}");
    let greet = std::fs::read_to_string(dir.join("target/doc/guide/Greet.html")).unwrap();
    let note = std::fs::read_to_string(dir.join("target/doc/Side/Side.Note.html")).unwrap();
    insta::assert_snapshot!(greet);
    insta::assert_snapshot!(note);
    let _ = std::fs::remove_dir_all(&dir);
}

fn hex_doc_in(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("doc")
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap()
}

/// `target/doc/doc.json` of `hex doc --json` in `dir`, as text.
fn doc_json_text(dir: &Path) -> String {
    let output = hex_doc_in(dir, &["--json"]);
    let (stdout, stderr) = text(&output);
    assert_eq!(stderr, "", "{stderr}");
    assert_eq!(output.status.code(), Some(0), "{stdout}");
    assert_eq!(stdout, "wrote target/doc/doc.json\n");
    std::fs::read_to_string(dir.join("target/doc/doc.json")).unwrap()
}

#[test]
fn hex_doc_json_writes_one_file_with_the_modules_of_the_html() {
    // DOC5 (D211): `hex doc --json` writes `target/doc/doc.json` and no
    // HTML, the same text on every run. Its modules and items are those of
    // the HTML pages of the same package, and every link is a byte range
    // of its signature that names the item it points to.
    let dir = guide_package("hexdoc-json");
    let raw = doc_json_text(&dir);
    assert_eq!(doc_json_text(&dir), raw, "the file differs between runs");
    let listed: Vec<String> = std::fs::read_dir(dir.join("target/doc"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(listed, ["doc.json"], "no HTML is written");

    // The package and its dependency, in full: the modules before those
    // of `std`, which is too large to keep in a snapshot (61 modules).
    // For `std`, the number of modules and one small module.
    let json: serde_json::Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(json["version"], 1);
    assert_eq!(json["package"], "guide");
    let modules = json["modules"].as_array().unwrap();
    let first_std = raw.find("    {\n      \"group\": \"std\"").unwrap();
    insta::assert_snapshot!(&raw[..first_std]);
    let std_modules: Vec<&serde_json::Value> =
        modules.iter().filter(|m| m["group"] == "std").collect();
    assert_eq!(std_modules.len(), modules.len() - 4);
    let env = std_modules.iter().find(|m| m["module"] == "Env").unwrap();
    insta::assert_snapshot!(serde_json::to_string_pretty(env).unwrap());

    // Where a module comes from.
    let origin = |module: &str| {
        let found = std_modules.iter().find(|m| m["module"] == module);
        found.unwrap()["origin"].to_string()
    };
    assert_eq!(origin("Http"), r#"{"kind":"builtin","path":"hex/http"}"#);
    assert_eq!(origin("Map"), r#"{"kind":"core","path":null}"#);
    assert_eq!(origin("Test"), r#"{"kind":"tests","path":null}"#);
    assert!(modules[0]["origin"].is_null());

    // Every link: a range that `String.slice` takes, over the name of an
    // item that is in the file.
    let item_of = |group: &str, module: &str, name: &str| {
        modules
            .iter()
            .filter(|m| m["group"] == group && m["module"] == module)
            .flat_map(|m| m["items"].as_array().unwrap())
            .any(|item| item["name"] == name)
    };
    let mut links = 0;
    for module in modules {
        for item in module["items"].as_array().unwrap() {
            assert!(
                // `impl` for a type of the module with a derive written
                // in Hex, as `Validate.error` (T411, T416).
                ["let", "type", "trait", "module", "derive", "impl"]
                    .contains(&item["kind"].as_str().unwrap()),
                "{item}"
            );
            let signature = item["signature"].as_str().unwrap();
            let mut end_before = 0;
            for link in item["links"].as_array().unwrap() {
                let (start, end) = (
                    link["start"].as_u64().unwrap(),
                    link["end"].as_u64().unwrap(),
                );
                let (start, end) = (start as usize, end as usize);
                assert!(end_before <= start, "links overlap in {signature:?}");
                end_before = end;
                let (group, target) = (link["group"].as_str().unwrap(), link["module"].as_str());
                let (target, name) = (target.unwrap(), link["item"].as_str().unwrap());
                assert_eq!(
                    signature.get(start..end),
                    Some(&*format!("{target}.{name}"))
                );
                assert!(item_of(group, target, name), "{link} is not in the file");
                links += 1;
            }
        }
    }
    assert!(links > 100, "only {links} links in the standard library");

    // An item brought in by `include` keeps the comment of the file that
    // declares it: `Html.href` is `Attr.Standard.href`.
    let html = std_modules.iter().find(|m| m["module"] == "Html").unwrap();
    let href = (html["items"].as_array().unwrap().iter())
        .find(|item| item["name"] == "href")
        .unwrap();
    let doc = href["doc"].as_str().unwrap_or_default();
    assert!(doc.starts_with("`href(url)` returns"), "{doc:?}");

    // The pages `hex doc` writes for the same package: one for each
    // module, with a heading for each item. `hex doc` clears `target/doc`
    // first, `doc.json` too.
    let output = hex_doc_in(&dir, &[]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output).1);
    assert!(!dir.join("target/doc/doc.json").exists());
    let mut pages = 0;
    for module in modules {
        let file = format!("{}.html", module["module"].as_str().unwrap());
        let group = module["group"].as_str().unwrap();
        let html = std::fs::read_to_string(dir.join("target/doc").join(group).join(file)).unwrap();
        let items = module["items"].as_array().unwrap().len();
        assert_eq!(html.matches("<h2 id=\"").count(), items, "{module}");
        pages += 1;
    }
    let html_files: usize = std::fs::read_dir(dir.join("target/doc"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.is_dir())
        .map(|path| std::fs::read_dir(path).unwrap().count())
        .sum();
    assert_eq!(html_files, pages, "a page that doc.json has no module for");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn hex_doc_json_is_read_by_a_hex_program() {
    // DOC5: `doc.json` is what `@deriving(Json)` reads back. The reader
    // counts what the file holds and cuts each signature at its links
    // with `String.unsafeSlice`: the offsets are character boundaries, and
    // `String.slice` counts the same bytes and returns `option`.
    let dir = guide_package("hexdoc-json-read");
    let raw = doc_json_text(&dir);
    let json: serde_json::Value = serde_json::from_str(&raw).unwrap();
    let modules = json["modules"].as_array().unwrap();
    let items: usize = modules
        .iter()
        .map(|m| m["items"].as_array().unwrap().len())
        .sum();
    let links: usize = modules
        .iter()
        .flat_map(|m| m["items"].as_array().unwrap())
        .map(|item| item["links"].as_array().unwrap().len())
        .sum();
    let source = r#"@deriving(Json)
type origin = {kind: string, path: option<string>}

@deriving(Json)
type link = {
  start: int,
  @Json.key("end") stop: int,
  group: string,
  @Json.key("module") moduleName: string,
  item: string,
}

@deriving(Json)
type item = {
  name: string,
  kind: string,
  signature: string,
  links: array<link>,
  doc: option<string>,
  examples: array<string>,
}

@deriving(Json)
type docModule = {
  group: string,
  @Json.key("module") name: string,
  origin: option<origin>,
  hidden: bool,
  doc: option<string>,
  examples: array<string>,
  items: array<item>,
}

@deriving(Json)
type docFile = {version: int, package: string, modules: array<docModule>}

let check = (file: docFile): string => {
  let mut items = 0
  let mut links = 0
  let mut cut = 0
  let mut examples = 0
  for m in file.modules {
    for item in m.items {
      items = items + 1
      examples = examples + Array.length(item.examples)
      for l in item.links {
        links = links + 1
        if String.unsafeSlice(item.signature, l.start, l.stop) == `${l.moduleName}.${l.item}` {
          cut = cut + 1
        }
      }
    }
  }
  `v${file.version} ${file.package}: ${Array.length(file.modules)} modules, ${items} items, ${links} links, ${cut} cut right, ${examples} item examples`
}

pub let main = (args: array<string>): result<unit, Error.t> => {
  let text = Fs.readText(Array.get(args, 0)->Option.getOr("doc.json"))?
  switch Json.parse(text) {
  | Error(e) => Console.log(e)
  | Ok(json) => {
    let read: result<docFile, Json.decodeError> = Json.fromJson(json)
    switch read {
    | Error(e) => Console.log(e)
    | Ok(file) => {
      Console.log(check(file))
      for m in file.modules {
        if m.group != "std" {
          Console.log(`${m.group} ${m.name} ${Array.length(m.items)} ${m.doc}`)
        }
      }
    }
    }
  }
  }
  Ok()
}
"#;
    let examples: usize = modules
        .iter()
        .flat_map(|m| m["items"].as_array().unwrap())
        .map(|item| item["examples"].as_array().unwrap().len())
        .sum();
    let file = dir.join("reader.hex");
    std::fs::write(&file, source).unwrap();
    let json_path = dir.join("target/doc/doc.json");
    let run = run_file(&dir, &file, &[json_path.to_str().unwrap()]);
    assert_eq!(run.status, 0, "{}", run.stderr);
    let counts = format!(
        "v1 guide: {} modules, {items} items, {links} links, {links} cut right, \
         {examples} item examples",
        modules.len()
    );
    let mut lines = run.stdout.lines();
    assert_eq!(lines.next(), Some(counts.as_str()), "{}", run.stdout);
    let rest: Vec<&str> = lines.collect();
    assert_eq!(
        rest,
        [
            "guide Greet 4 Some(\"Greetings and colors.\")",
            "guide Main 1 None",
            "Side Side.Main 1 None",
            "Side Side.Note 1 None",
        ],
        "{}",
        run.stdout
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn hex_doc_json_takes_no_other_argument() {
    // DOC5: `--json` is the one flag; any other argument is a usage error
    // that writes nothing, and `--help` shows the shape of the file.
    let dir = guide_package("hexdoc-json-args");
    for args in [&["--nope"][..], &["--json", "--nope"], &["extra"]] {
        let output = hex_doc_in(&dir, args);
        let (stdout, stderr) = text(&output);
        assert_eq!(output.status.code(), Some(2), "{args:?}: {stderr}");
        assert_eq!(stdout, "");
        let bad = args.iter().find(|arg| **arg != "--json").unwrap();
        assert_eq!(
            stderr,
            format!(
                "hex doc: unknown argument `{bad}`\nusage: hex doc [--json]\n\
                 run `hex doc --help` for more\n"
            ),
        );
        assert!(!dir.join("target").exists());
    }
    let help = text(&hex_doc_in(&dir, &["--help"])).0;
    assert!(help.contains("Usage: hex doc [--json]"), "{help}");
    assert!(help.contains("target/doc/doc.json"), "{help}");
    assert!(help.contains("`version` is 1"), "{help}");
    // It still wants a `hex.toml`.
    let bare = workdir("hexdoc-json-bare");
    let output = hex_doc_in(&bare, &["--json"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(text(&output)
        .1
        .contains("run it in a directory with `hex.toml`"));
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&bare);
}

#[test]
fn test_golden_matches_differs_and_is_missing() {
    // T163 (stdlib §7, D166): `Test.golden(name, output)` compares the
    // output with `testdata/<name>.golden` beside the test file. A match
    // passes, a difference names the file and the first line that
    // differs, a missing file and a name that leaves `testdata/` say what
    // to do; a failed golden does not stop its test.
    let tests = r#"let testMatch = () => Test.golden("match", "a\nb\n")

let testNested = () => Test.golden("api/list", "[]")

let testDiffers = () => {
  Test.golden("differs", "a\nB\nc\n")
  Test.error("goes on")
}

let testLonger = () => Test.golden("longer", "a\nb\nc")

let testTail = () => Test.golden("tail", "a\n")

let testMissing = () => Test.golden("missing", "one\ntwo\n")

let testOutside = () => Test.golden("../secret", "x")
"#;
    let files = [
        ("src/main.hex", CALC_MAIN),
        ("src/calc.hex", CALC),
        ("src/calc.test.hex", tests),
        ("src/testdata/match.golden", "a\nb\n"),
        ("src/testdata/api/list.golden", "[]"),
        ("src/testdata/differs.golden", "a\nb\nc\n"),
        ("src/testdata/longer.golden", "a\nb"),
        ("src/testdata/tail.golden", "a"),
    ];
    let run = hex_test("golden", &files, &[]);
    assert_eq!(run.status, 1, "{}", run.stderr);
    insta::assert_snapshot!(run.stdout);
}

#[test]
fn test_update_writes_the_golden_files() {
    // T163: `-update` writes the golden files that differ or are missing,
    // folders too, says which, and leaves one that matches alone; the
    // next run without it passes. `-run` limits what is written.
    let tests = r#"let testSame = () => Test.golden("same", "kept\n")

let testChanged = () => Test.golden("changed", "new\n")

let testNew = () => Test.golden("deep/new", "fresh")
"#;
    let files = [
        ("src/main.hex", CALC_MAIN),
        ("src/calc.hex", CALC),
        ("src/calc.test.hex", tests),
        ("src/testdata/same.golden", "kept\n"),
        ("src/testdata/changed.golden", "old\n"),
    ];
    let dir = test_package("goldenupdate", &files);
    let read = |name: &str| std::fs::read_to_string(dir.join("src/testdata").join(name)).ok();
    let before = std::fs::metadata(dir.join("src/testdata/same.golden"))
        .unwrap()
        .modified()
        .unwrap();
    let limited = hex_test_in(&dir, &["-update", "-run", "testNew"]);
    assert_eq!(limited.status, 0, "{}", limited.stderr);
    assert_eq!(
        limited.stdout,
        "updated src/testdata/deep/new.golden\nok    goldenupdate  1 test  <t>\n"
    );
    assert_eq!(read("changed.golden").as_deref(), Some("old\n"));
    let all = hex_test_in(&dir, &["-update"]);
    assert_eq!(all.status, 0, "{}", all.stderr);
    assert_eq!(
        all.stdout,
        "updated src/testdata/changed.golden\n\
         ok    goldenupdate  3 tests  <t>\n"
    );
    assert_eq!(read("changed.golden").as_deref(), Some("new\n"));
    assert_eq!(read("deep/new.golden").as_deref(), Some("fresh"));
    let same = std::fs::metadata(dir.join("src/testdata/same.golden"))
        .unwrap()
        .modified()
        .unwrap();
    assert_eq!(before, same, "a golden that matches is not written");
    let again = hex_test_in(&dir, &[]);
    assert_eq!(again.stdout, "ok    goldenupdate  3 tests  <t>\n");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_serial_tests_do_not_overlap() {
    // T163 (D166): tests that call `Test.serial()` wait for each other,
    // however long they take, while the other tests go on at the same
    // time. Each serial test makes sure the marker file is not there,
    // makes it, sleeps, and removes it, so an overlap shows. One calls it
    // twice and one in a subtest; neither stops the others from running.
    let tests = r#"let hold = (what: string) => {
  if Fs.readText("busy.txt")->Result.isOk {
    Test.error(`${what} started while another serial test ran`)
  }
  let _ = Fs.writeText("busy.txt", what)
  Task.sleep(~ms=200)
  switch Fs.readText("busy.txt") {
  | Ok(text) => Test.equal(text, what)
  | Error(_) => Test.error(`${what} lost the marker`)
  }
  let _ = Fs.remove("busy.txt")
}

let testA = () => {
  Test.serial()
  Test.serial()
  hold("a")
}

let testB = () => {
  Test.serial()
  hold("b")
}

let testC = () => Test.run("sub", () => {
  Test.serial()
  hold("c")
})

let testD = () => {
  Test.serial()
  hold("d")
}

let testFree = () => Task.sleep(~ms=10)
"#;
    let files = [
        ("src/main.hex", CALC_MAIN),
        ("src/calc.hex", CALC),
        ("src/calc.test.hex", tests),
    ];
    let start = Instant::now();
    let run = hex_test("serial", &files, &[]);
    assert_eq!(run.stdout, "ok    serial  5 tests (1 subtest)  <t>\n");
    assert_eq!(run.status, 0, "{}", run.stderr);
    assert!(start.elapsed() < Duration::from_secs(60));
}

#[test]
fn hex_test_runs_one_subtree() {
    // T163 (D166): `./net/...` runs the tests under `src/net`, `./net`
    // only those in it, `src/` may be written, several folders add up,
    // and a subtree with no tests is a warning, not a failure.
    let files = [
        ("src/main.hex", CALC_MAIN),
        ("src/calc.hex", CALC),
        (
            "src/calc.test.hex",
            "let testRoot = () => Test.equal(add(1, 1), 2)\n",
        ),
        ("src/net/wire.hex", "pub let size = 4\n"),
        (
            "src/net/wire.test.hex",
            "let testWire = () => Test.equal(size, 4)\n",
        ),
        ("src/net/http/Url.hex", "pub let scheme = \"http\"\n"),
        (
            "src/net/http/Url.test.hex",
            "let testUrl = () => Test.equal(scheme, \"http\")\n",
        ),
        ("src/web/Page.hex", "pub let title = \"hex\"\n"),
        (
            "src/web/Page.test.hex",
            "let testPage = () => Test.equal(title, \"hex\")\n",
        ),
    ];
    let dir = test_package("subtree", &files);
    let ran = |args: &[&str]| {
        let mut all = vec!["-v"];
        all.extend_from_slice(args);
        let run = hex_test_in(&dir, &all);
        let names: Vec<&str> = run
            .stdout
            .lines()
            .filter_map(|l| l.strip_prefix("--- PASS: "))
            .collect();
        (names.join(" "), run)
    };
    assert_eq!(ran(&["./net/..."]).0, "testUrl testWire");
    assert_eq!(ran(&["./src/net/..."]).0, "testUrl testWire");
    assert_eq!(ran(&["net/..."]).0, "testUrl testWire");
    assert_eq!(ran(&["./net"]).0, "testWire");
    assert_eq!(ran(&["./net/http"]).0, "testUrl");
    assert_eq!(ran(&["./web/..."]).0, "testPage");
    assert_eq!(ran(&["./net/http/...", "./web/..."]).0, "testPage testUrl");
    assert_eq!(ran(&["./src"]).0, "testRoot");
    assert_eq!(ran(&["./..."]).0, "testRoot testPage testUrl testWire");
    let all = ran(&[]);
    assert_eq!(all.0, "testRoot testPage testUrl testWire");
    let (_, none) = ran(&["./nope/..."]);
    assert_eq!(none.status, 0);
    assert_eq!(none.stdout, "?     subtree  no test files\n");
    insta::assert_snapshot!(none.stderr);
    let (_, not_a_folder) = ran(&["./net/wire.hex"]);
    assert_eq!(not_a_folder.status, 2, "{}", not_a_folder.stderr);
    insta::assert_snapshot!(not_a_folder.stderr);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A package whose tests leave some branches of `src/shapes.hex` and a
/// function of `src/util.hex` unrun, for `-cover` (T164). `src/other.hex`
/// is used by no test, and the doc example of `twice` is a test, not a
/// function of the package.
const COVER_SHAPES: &str = r#"pub type shape = Circle(float) | Square(float)

pub let area = (s: shape): float => switch s {
| Circle(r) => r * r * 3.0
| Square(w) => w * w
}

pub let describe = (n: int): string => {
  let doubled = Util.twice(n)
  if doubled > 10 {
    "big"
  } else {
    let x = doubled + 1
    `small ${x->Int.toString}`
  }
}

pub let first = (items: array<int>): result<int, string> => {
  let Some(x) = items->Array.at(0) else {
    return Error("empty")
  }
  Ok(x)
}

pub let sum = (items: array<int>): int => {
  let mut total = 0
  for x in items {
    if x < 0 {
      continue
    }
    total = total + x
  }
  total
}

module Inner = {
  pub let sign = (n: int): int => if n < 0 { -1 } else if n == 0 { 0 } else { 1 }
}

pub let handlers = [(n: int) => n + 1, (n: int) => n - 1]
"#;

const COVER_UTIL: &str = r#"/**
 * Doubles.
 *
 * ## Examples
 *
 * ```hex
 * Util.twice(2) == 4
 * ```
 */
pub let twice = (n: int): int => n * 2

pub let never = (n: int): int => {
  let m = n + 1
  m * m
}
"#;

const COVER_TESTS: &str = r#"let testArea = () => Test.equal(area(Square(2.0)), 4.0)

let testDescribe = () => Test.equal(describe(1), "small 3")

let testFirst = () => Test.equal(first([]), Error("empty"))

let testSum = () => Test.equal(sum([1, -2, 3]), 4)

let testSign = () => Test.equal(Inner.sign(5), 1)
"#;

fn cover_files() -> Vec<(&'static str, &'static str)> {
    vec![
        (
            "src/main.hex",
            "pub let main = (_args: array<string>): result<unit, Error.t> => Ok()\n",
        ),
        ("src/shapes.hex", COVER_SHAPES),
        ("src/util.hex", COVER_UTIL),
        ("src/other.hex", "pub let alone = (n: int): int => n\n"),
        ("src/shapes.test.hex", COVER_TESTS),
    ]
}

#[test]
fn test_cover_reports_functions_files_and_a_profile() {
    // T164 (stdlib §7, D167): `-cover` prints a line for each function of
    // the package the tests load, one for each file and the total, and
    // the share on the package line; `-coverprofile` writes Go's profile,
    // whose blocks point at the lines and byte columns of the source.
    let dir = test_package("cover", &cover_files());
    let run = without_times(hex_test_dir(&dir, &["-cover", "-coverprofile=c.out"]));
    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(run.stderr, "");
    insta::assert_snapshot!(run.stdout);
    let profile = std::fs::read_to_string(dir.join("c.out")).unwrap();
    insta::assert_snapshot!(profile);
    // Each block's place is where its text is.
    let line = |n: usize| COVER_SHAPES.lines().nth(n - 1).unwrap();
    let at = |place: &str| {
        let (start, end) = place.split_once(',').unwrap();
        let pos = |p: &str| {
            let (l, c) = p.split_once('.').unwrap();
            (l.parse::<usize>().unwrap(), c.parse::<usize>().unwrap())
        };
        let ((l1, c1), (l2, c2)) = (pos(start), pos(end));
        assert_eq!(l1, l2, "{place}");
        line(l1)[c1 - 1..c2 - 1].to_string()
    };
    assert_eq!(at("4.16,4.27"), "r * r * 3.0");
    assert_eq!(at("10.3,10.19"), "if doubled > 10 ");
    assert_eq!(at("19.3,19.41"), "let Some(x) = items->Array.at(0) else ");
    assert_eq!(at("37.46,37.48"), "-1");
    // The same with LLVM, and in `count` mode the counts.
    #[cfg(feature = "llvm")]
    {
        let release = without_times(hex_test_dir(
            &dir,
            &["-release", "-cover", "-coverprofile", "r.out"],
        ));
        assert_eq!(release.stdout, run.stdout, "{}", release.stderr);
        let released = std::fs::read_to_string(dir.join("r.out")).unwrap();
        assert_eq!(released, profile);
    }
    let counted = hex_test_dir(&dir, &["-covermode", "count", "-coverprofile", "n.out"]);
    assert_eq!(counted.status, 0, "{}", counted.stderr);
    let counts = std::fs::read_to_string(dir.join("n.out")).unwrap();
    assert!(counts.starts_with("mode: count\n"), "{counts}");
    // `sum([1, -2, 3])`: three rounds, one `continue`.
    assert!(
        counts.contains("src/shapes.hex:28.5,28.14 1 3\n"),
        "{counts}"
    );
    assert!(
        counts.contains("src/shapes.hex:29.7,29.15 1 1\n"),
        "{counts}"
    );
    assert!(
        counts.contains("src/shapes.hex:31.5,31.22 1 2\n"),
        "{counts}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_cover_counts_tasks_on_every_thread() {
    // T164: tests run at the same time, and their tasks on several
    // threads; in `atomic` mode no count is lost, also once LLVM puts
    // `step` in place of its calls.
    let files = [
        (
            "src/main.hex",
            "pub let main = (_args: array<string>): result<unit, Error.t> => Ok()\n",
        ),
        (
            "src/hot.hex",
            "pub let step = (n: int): int => n + 1\n\n\
             pub let spin = (rounds: int): int => {\n  \
             let mut total = 0\n  \
             for i in 1 to rounds {\n    \
             total = step(total)\n  \
             }\n  \
             total\n}\n",
        ),
        (
            "src/hot.test.hex",
            "let testOne = () => {\n  \
             let totals = Array.make(16, 50000)->Task.map(n => spin(n))\n  \
             Test.equal(totals, Array.make(16, 50000))\n}\n\n\
             let testTwo = () => {\n  \
             let totals = Array.make(16, 50000)->Task.map(n => spin(n))\n  \
             Test.equal(totals, Array.make(16, 50000))\n}\n",
        ),
    ];
    let dir = test_package("coverhot", &files);
    let mut builds = vec![vec!["-covermode=atomic", "-coverprofile", "c.out"]];
    if cfg!(feature = "llvm") {
        builds.push(vec![
            "-release",
            "-covermode=atomic",
            "-coverprofile",
            "c.out",
        ]);
    }
    for args in builds {
        let run = hex_test_dir(&dir, &args);
        assert_eq!(run.status, 0, "{args:?}: {}", run.stderr);
        let profile = std::fs::read_to_string(dir.join("c.out")).unwrap();
        assert_eq!(
            profile,
            "mode: atomic\n\
             src/hot.hex:1.33,1.38 1 1600000\n\
             src/hot.hex:4.3,5.24 2 32\n\
             src/hot.hex:6.5,6.24 1 1600000\n\
             src/hot.hex:8.3,8.8 1 32\n",
            "{args:?}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_std_cover_measures_the_standard_library() {
    // T235, D168: `-std -cover` measures the modules of `lib/` that the
    // examples in the doc comments run, which `-cover` alone leaves out,
    // and changes no result.
    let files = [("src/main.hex", SHELF_MAIN), ("src/Shelf.hex", SHELF)];
    let dir = test_package("stdcover", &files);
    let plain = without_times(hex_test_dir(&dir, &["-std"]));
    let covered = without_times(hex_test_dir(
        &dir,
        &["-std", "-covermode", "count", "-coverprofile", "std.out"],
    ));
    let profile = std::fs::read_to_string(dir.join("std.out")).unwrap_or_default();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(covered.stderr, plain.stderr);
    assert_eq!(covered.status, plain.status);
    let package = |stdout: &str| stdout.lines().last().unwrap().to_string();
    let (head, share) = package(&covered.stdout)
        .split_once("  coverage: ")
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .unwrap();
    assert_eq!(head, package(&plain.stdout));
    assert!(share.ends_with("% of statements"), "{share}");
    // The report has the functions of the library, and not the package.
    assert!(covered.stdout.contains("Option.hex:"), "{}", covered.stdout);
    assert!(covered.stdout.contains("(file)"), "{}", covered.stdout);
    assert!(!covered.stdout.contains("Shelf"), "{}", covered.stdout);
    assert!(profile.starts_with("mode: count\n"), "{profile}");
    assert!(profile.contains("Option.hex:"), "{profile}");
    // Without `-std` the library stays out of `-cover` (D167).
    let dir = test_package("stdcoverno", &files);
    let own = hex_test_dir(&dir, &["-cover"]);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(!own.stdout.contains("Option.hex:"), "{}", own.stdout);
}

#[test]
fn test_cover_keeps_what_the_tests_do() {
    // T164: measuring changes no result: failures, a panic, the output of
    // an example and the status are the same as without `-cover`, which
    // only adds its lines.
    let tests = r#"let testPasses = () => Test.equal(describe(1), "small 3")

let testFails = () => Test.equal(describe(9), "small 19")

let testPanics = () => {
  let items: array<int> = []
  Test.equal(items->Array.unsafeGet(sum([1])), 1)
}

let exampleSum = () => {
  Console.log(sum([1, 2]))
  // Output: 3
}
"#;
    let mut files = cover_files();
    files.retain(|(path, _)| *path != "src/shapes.test.hex");
    files.push(("src/shapes.test.hex", tests));
    let dir = test_package("coversame", &files);
    let plain = without_times(hex_test_dir(&dir, &[]));
    let covered = without_times(hex_test_dir(&dir, &["-cover"]));
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(plain.status, 1, "{}", plain.stderr);
    assert_eq!(covered.status, plain.status);
    assert_eq!(covered.stderr, plain.stderr);
    let package = |stdout: &str| stdout.lines().last().unwrap().to_string();
    assert_eq!(
        package(&covered.stdout),
        format!("{}  coverage: 40.7% of statements", package(&plain.stdout))
    );
    let report_start = covered.stdout.find("src/shapes.hex:3:").unwrap();
    assert_eq!(
        &covered.stdout[..report_start],
        &plain.stdout[..plain.stdout.len() - package(&plain.stdout).len() - 1]
    );
    insta::assert_snapshot!(covered.stdout);
}

#[test]
fn test_cover_flags() {
    // T164: `-covermode` takes `set`, `count` or `atomic`; `-coverprofile`
    // needs a file, and one it cannot write fails the run.
    let files = cover_files();
    let bad = hex_test("covermode", &files, &["-covermode", "often"]);
    assert_eq!(bad.status, 2);
    assert!(
        bad.stderr
            .contains("`-covermode often` is not a mode; write `set`, `count` or `atomic`"),
        "{}",
        bad.stderr
    );
    let missing = hex_test("coverfile", &files, &["-coverprofile"]);
    assert_eq!(missing.status, 2);
    assert!(
        missing.stderr.contains("`-coverprofile` needs a file"),
        "{}",
        missing.stderr
    );
    let unwritable = hex_test("coverdir", &files, &["-coverprofile", "no/such/dir/c.out"]);
    assert_eq!(unwritable.status, 1);
    assert!(
        unwritable
            .stderr
            .starts_with("hex test: cannot write the coverage profile `no/such/dir/c.out`: "),
        "{}",
        unwritable.stderr
    );
    assert!(
        unwritable
            .stdout
            .ends_with("coverage: 66.7% of statements\n"),
        "{}",
        unwritable.stdout
    );
}

/// A package whose doc comments use what Markdown has (DOC6): inline code,
/// emphasis, lists, a table, a link, `## Examples` with a `hex` fence, a
/// task list, a footnote, a comment with raw HTML in it, and items with
/// no comment or an empty one.
fn markdown_package(name: &str) -> PathBuf {
    let dir = workdir(name);
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(
        dir.join("hex.toml"),
        "[package]\nname = \"notes\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.hex"),
        "pub let main = (_args: array<string>): result<unit, Error.t> => Ok()\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("src/text.hex"),
        r#"/***
# About this module

Text helpers: *emphasis*, **strong**, ~~gone~~ and `code`.
*/

/**
`shout(text)` upper-cases a text. It is *loud*, **very** loud, and ~~quiet~~.

- the first point, with `inline code`
- the second point, with a [link](https://example.com/hex "The Hex site")

3. the third step
4. the fourth step

| name  | size |
|:------|-----:|
| `a`   |    1 |
| `b`   |   22 |

## Examples

```hex
shout("hex") == "HEX"
```

    indented code, without a language

> A quote.

---

Line one,
line two.
*/
pub let shout = (text: string): string => text

/**
Raw HTML shows as text: <b>bold</b> and <script>alert(1)</script> inline.

<script>alert("block")</script>

[bad](javascript:alert(2)) and ![an *image*](pic.png) and <https://example.com>.

- [x] done
- [ ] to do

A note.[^1]

[^1]: The note.
*/
pub let raw = 1

/** */
pub let empty = 2

/**

*/
pub let blank = 3

pub let plain = 4
"#,
    )
    .unwrap();
    dir
}

#[test]
fn hex_doc_renders_doc_comments_as_markdown() {
    // DOC6 (D211 (e)): the doc comment of a module and of an item is
    // Markdown on the page: code, emphasis, lists, a table, a link, the
    // `hex` fence under `## Examples`. A heading of a comment is two
    // levels lower than written, under the `h1` of the module and the
    // `h2` of an item. Raw HTML is text. `hex doc --json` still has the
    // Markdown as written.
    let dir = markdown_package("hexdoc-markdown");
    let output = hex_doc_in(&dir, &[]);
    let (stdout, stderr) = text(&output);
    assert_eq!(stderr, "", "{stderr}");
    assert_eq!(output.status.code(), Some(0), "{stdout}");
    let page = std::fs::read_to_string(dir.join("target/doc/notes/Text.html")).unwrap();
    insta::assert_snapshot!(page);
    // Nothing of the comments gets through as HTML, only as text.
    for tag in ["<b>", "<script", "href=\"javascript"] {
        assert!(!page.contains(tag), "{tag} is in the page");
    }
    assert!(page.contains("&lt;b&gt;bold&lt;/b&gt;"));
    assert!(page.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
    // D243 (f): a destination that runs a script is `about:invalid`, as
    // `Attr.href` writes it, not an empty `href`.
    assert!(page.contains("<a href=\"about:invalid\">bad</a>"), "{page}");
    // Only the `doc` of an item that shows something has a `<div>`: the
    // module, `shout` and `raw`.
    assert_eq!(page.matches("<div class=\"doc\">").count(), 3, "{page}");

    // The same package as JSON: the comments are the text written.
    let raw = doc_json_text(&dir);
    let json: serde_json::Value = serde_json::from_str(&raw).unwrap();
    let modules = json["modules"].as_array().unwrap();
    let module = modules
        .iter()
        .find(|module| module["group"] == "notes" && module["module"] == "Text")
        .unwrap();
    let module_doc = module["doc"].as_str().unwrap();
    assert!(
        module_doc.starts_with("# About this module\n"),
        "{module_doc}"
    );
    assert!(
        module_doc.contains("*emphasis*, **strong**"),
        "{module_doc}"
    );
    let items = module["items"].as_array().unwrap();
    let doc_of = |name: &str| {
        let item = items.iter().find(|item| item["name"] == name).unwrap();
        item["doc"].clone()
    };
    let shout = doc_of("shout");
    let shout = shout.as_str().unwrap();
    assert!(shout.starts_with("`shout(text)` upper-cases"), "{shout}");
    assert!(
        shout.contains("## Examples\n\n```hex\nshout(\"hex\")"),
        "{shout}"
    );
    assert!(shout.contains("| `a`   |    1 |"), "{shout}");
    let raw_doc = doc_of("raw");
    let raw_doc = raw_doc.as_str().unwrap();
    assert!(raw_doc.contains("<b>bold</b> and <script>alert(1)</script>"));
    let written = module.to_string();
    assert!(
        !written.contains("<p>") && !written.contains("<h4>") && !written.contains("<code>"),
        "the comments of `Text` are not HTML in the JSON: {written}"
    );
    // An empty comment is no comment in the JSON, as before.
    assert_eq!(doc_of("empty"), serde_json::Value::Null);
    assert_eq!(doc_of("plain"), serde_json::Value::Null);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn hex_doc_shows_the_docs_of_constructors() {
    // FV13b: the page of a type lists its documented constructors, each
    // with its doc as an item's is shown, under the type's own doc. A type
    // with none, and an opaque one, show only their signature, as before.
    // `hex doc --json` has them in the type's `constructors`.
    let dir = workdir("hexdoc-constructors");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(
        dir.join("hex.toml"),
        "[package]\nname = \"shop\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.hex"),
        "pub let main = (_args: array<string>): result<unit, Error.t> => Ok()\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("src/Orders.hex"),
        r#"pub type note = Note(string) | NoNote

/** Where an order is. */
pub type status =
  /** Nothing is paid yet; the cart can still change. */
  | Cart
  /**
   * The provider was asked to charge, and has not answered:
   * see `Paid`.
   */
  | AwaitingPayment({since: int})
  | Paid(int, note)
  /** Sent, with *its* code. */
  | Shipped(string)

pub opaque type id =
  /** Hidden with the type. */
  | Id(int)
"#,
    )
    .unwrap();
    let output = hex_doc_in(&dir, &[]);
    assert_eq!(output.status.code(), Some(0), "{:?}", text(&output));
    let page = std::fs::read_to_string(dir.join("target/doc/shop/Orders.html")).unwrap();
    let body = &page[page.find("<h1>").unwrap()..];
    insta::assert_snapshot!(body);
    assert!(!page.contains("Hidden with the type"), "{page}");

    let raw = doc_json_text(&dir);
    let json: serde_json::Value = serde_json::from_str(&raw).unwrap();
    let module = (json["modules"].as_array().unwrap().iter())
        .find(|m| m["group"] == "shop" && m["module"] == "Orders")
        .unwrap();
    let items = module["items"].as_array().unwrap();
    let item = |name: &str| items.iter().find(|item| item["name"] == name).unwrap();
    assert_eq!(
        item("status")["constructors"],
        serde_json::json!([
            {"name": "Cart", "signature": "Cart",
             "doc": "Nothing is paid yet; the cart can still change."},
            {"name": "AwaitingPayment", "signature": "AwaitingPayment({ since: int })",
             "doc": "The provider was asked to charge, and has not answered:\nsee `Paid`."},
            {"name": "Shipped", "signature": "Shipped(string)", "doc": "Sent, with *its* code."},
        ])
    );
    assert!(item("note").get("constructors").is_none(), "{raw}");
    assert!(item("id").get("constructors").is_none(), "{raw}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn hex_doc_shows_derives_written_in_hex() {
    // T411 (D329): the page of a module shows its `pub` derives, with the
    // `where` and the attributes of each and its comment, and the page of
    // a type shows the `impl` a derive written in Hex gives it, right
    // after the type.
    let dir = workdir("hexdoc-derive");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(
        dir.join("hex.toml"),
        "[package]\nname = \"shapes\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.hex"),
        "pub let main = (_args: array<string>): result<unit, Error.t> => Ok()\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("src/codec.hex"),
        r#"/** Writes a value as text. */
pub trait Encode = { let encode: self => string }

impl Encode for int = { let encode = n => Int.toString(n) }

/** Each field as `name=value`, in order. */
pub derive Encode for record where 'field: Encode = {
  /** The name to write in place of the field's. */
  @attribute(Field)
  let rename: string => string = name => name

  let encode = value =>
    Fields.fold(value, "", (text, f) => `${text}${f.name}=${Encode.encode(f.value)} `)
}

derive Encode for variant = {
  let encode = value => Constructors.match(value, c => c.name)
}
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("src/shapes.hex"),
        "/** A point. */\n@deriving(Codec.Encode)\npub type point = {x: int, @rename(\"why\") y: int}\n\n\
         pub let origin: point = {x: 0, y: 0}\n",
    )
    .unwrap();
    let raw = doc_json_text(&dir);
    let json: serde_json::Value = serde_json::from_str(&raw).unwrap();
    let modules = json["modules"].as_array().unwrap();
    let items = |name: &str| {
        let module = modules
            .iter()
            .find(|m| m["group"] == "shapes" && m["module"] == name)
            .unwrap_or_else(|| panic!("no module {name}: {raw}"));
        let items = module["items"].as_array().unwrap();
        items
            .iter()
            .map(|item| {
                format!(
                    "{} {} | {} | {}",
                    item["kind"].as_str().unwrap(),
                    item["name"].as_str().unwrap(),
                    item["signature"].as_str().unwrap(),
                    item["doc"].as_str().unwrap_or("-")
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    insta::assert_snapshot!(format!("{}\n--\n{}", items("Codec"), items("Shapes")));
    let output = hex_doc_in(&dir, &[]);
    assert_eq!(output.status.code(), Some(0), "{:?}", text(&output));
    let page = std::fs::read_to_string(dir.join("target/doc/shapes/Codec.html")).unwrap();
    assert!(page.contains("<h2 id=\"derive.Encode.record\">"), "{page}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn hex_doc_says_what_a_shipped_module_is() {
    // The page of a built-in module shows its path under its name, and a
    // core module says that it is one. A module of the package that has
    // the name of one of them hides it in the package's code, yet both
    // have a page, and the index lists the shipped one apart: a built-in
    // module by its path, which is how `[modules]` names it.
    let dir = workdir("hexdoc-shipped");
    std::fs::create_dir_all(dir.join("src/web")).unwrap();
    std::fs::write(
        dir.join("hex.toml"),
        "[package]\nname = \"shop\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.hex"),
        "pub let main = (_args: array<string>): result<unit, Error.t> => Ok()\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("src/web/Http.hex"),
        "/*** The pages of the shop. */\n\npub let port = 8080\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("src/Array.hex"),
        "pub let pair = (n: int): (int, int) => (n, n)\n",
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("doc")
        .current_dir(&dir)
        .output()
        .unwrap();
    let (stdout, stderr) = text(&output);
    assert_eq!(stderr, "", "{stderr}");
    assert_eq!(output.status.code(), Some(0), "{stdout}");
    let page = |file: &str| std::fs::read_to_string(dir.join("target/doc").join(file)).unwrap();
    // A whole page of a small built-in module.
    insta::assert_snapshot!(page("std/Env.html"));
    // The index: its groups, and the lines of the names that are there
    // twice, beside one built-in and one core module that are not.
    let index = page("index.html");
    let shown: Vec<&str> = (index.lines())
        .filter(|line| {
            let named = |name: &str| line.contains(&format!("/{name}.html"));
            let heading = line.starts_with("<h1>") || line.starts_with("<h2>");
            heading
                || ["Http", "Array", "Env", "Map", "Test"]
                    .into_iter()
                    .any(named)
        })
        .collect();
    insta::assert_snapshot!(shown.join("\n"));
    // What is under the name on the other pages.
    let origin = |file: &str| -> String {
        let page = page(file);
        let line = page
            .lines()
            .find(|line| line.starts_with("<p class=\"origin\">"));
        line.unwrap_or("").to_string()
    };
    assert_eq!(origin("shop/Http.html"), "");
    assert!(page("shop/Http.html").contains("The pages of the shop."));
    assert_eq!(
        origin("std/Http.html"),
        "<p class=\"origin\">Built-in module <code>hex/http</code>. In this package, \
         <code>Http</code> is the package's own module</p>"
    );
    assert!(page("std/Http.html").contains("id=\"serve\""));
    assert_eq!(
        origin("std/Array.html"),
        "<p class=\"origin\">Core module. In this package, <code>Array</code> is the \
         package's own module</p>"
    );
    assert_eq!(
        origin("std/Map.html"),
        "<p class=\"origin\">Core module</p>"
    );
    assert_eq!(
        origin("std/Test.html"),
        "<p class=\"origin\">Built-in module, for test files only</p>"
    );
    // A signature on a page of the standard library names the standard
    // library's module, not the package's.
    let html = page("std/Html.html");
    assert!(!html.contains("../shop/Http.html"), "{html}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn examples_are_checked_against_their_output() {
    // T112 (stdlib §7): `example...` runs, and what it prints is compared
    // with the `// Output:` comment at the end. A mismatch is a diff like
    // `Test.equal`. A missing comment, or a comment that is not last, or
    // the wrong signature, is an error.
    let strings =
        "pub let join = (parts: array<string>, sep: string): string => parts->Array.join(sep)\n";
    let tests = r#"let exampleSplit = () => {
  Console.log("a,b"->String.split(","))
  // Output: ["a", "b"]
}

let exampleLines = () => {
  Console.log("a")
  Console.log("b")
  // Output: a
  // b
}

let exampleBlock = () => {
  Console.log("a ")
  Console.log("b")
  // Output:
  // a
  // b
}

let testStillRuns = () => Test.equal(join(["a", "b"], ","), "a,b")

let exampleWrong = () => {
  Console.log("no")
  // Output: yes
}
"#;
    let files = [
        (
            "src/main.hex",
            "pub let main = (_args: array<string>): result<unit, Error.t> => Ok()\n",
        ),
        ("src/strings.hex", strings),
        ("src/strings.test.hex", tests),
    ];
    let run = hex_test("examples", &files, &[]);
    assert_eq!(run.stderr, "");
    assert_eq!(run.status, 1);
    insta::assert_snapshot!(run.stdout);
    let only = hex_test("examples", &files, &["-run", "Split"]);
    assert_eq!(only.stderr, "");
    assert_eq!(only.status, 0, "{}", only.stdout);
    assert!(only.stdout.contains("1 test"), "{}", only.stdout);

    let bad = hex_test(
        "examplebad",
        &[
            (
                "src/main.hex",
                "pub let main = (_args: array<string>): result<unit, Error.t> => Ok()\n",
            ),
            ("src/strings.hex", strings),
            (
                "src/strings.test.hex",
                "let exampleNoOutput = () => { Console.log(\"x\") }\n\
                 let exampleArgs = (n: int) => {\n  Console.log(n)\n  // Output: 1\n}\n\
                 let exampleEarly = () => {\n  // Output: hi\n  Console.log(\"hi\")\n}\n",
            ),
        ],
        &[],
    );
    assert_eq!(bad.status, 1);
    insta::assert_snapshot!(bad.stderr);
}

#[test]
fn hex_test_errors() {
    // A test must take nothing; `-run` needs a pattern; `Test.equal`
    // outside a test file is an error.
    let bad = hex_test(
        "calcbad",
        &[
            ("src/main.hex", CALC_MAIN),
            ("src/calc.hex", CALC),
            (
                "src/calc.test.hex",
                "let testTwo = (n: int) => Test.equal(n, 2)\n",
            ),
        ],
        &[],
    );
    assert_eq!(bad.status, 1);
    insta::assert_snapshot!(short_paths(&bad.stderr));
    let usage = hex_test("calcusage", &[("src/main.hex", CALC_MAIN)], &["-run"]);
    assert_eq!(usage.status, 2);
    assert!(
        usage.stderr.contains("`-run` needs a pattern"),
        "{}",
        usage.stderr
    );
    // Outside a test file there is no `Test`, so the program is not built.
    let dir = workdir("outside");
    let file = dir.join("outside.hex");
    std::fs::write(
        &file,
        "pub let main = (_args: array<string>): result<unit, Error.t> => {\n  Test.equal(1, 2)\n  Ok()\n}\n",
    )
    .unwrap();
    let outside = hex_build(&dir, &file);
    let (_, stderr) = text(&outside);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(outside.status.code(), Some(1));
    assert!(
        stderr.contains("`Test` is only available in `.test.hex` files"),
        "{stderr}"
    );
}

#[test]
fn hex_test_verify_signature() {
    // FV7, D267 (c): a model check takes nothing and returns the report of
    // `Formal.verify`; one that returns nothing, or something else, is an
    // error at its name.
    let bad = hex_test(
        "calcverify",
        &[
            ("src/main.hex", CALC_MAIN),
            ("src/calc.hex", CALC),
            (
                "src/calc.test.hex",
                "let verifyCounter = () => {\n  \
                 let _ = Formal.verify(~init=0, ~actions=[1], ~step=(n, a) => Ok(n + a), ~maxDepth=2)\n\
                 }\n\
                 let verifyAnswer = () => 42\n",
            ),
        ],
        &[],
    );
    assert_eq!(bad.status, 1);
    insta::assert_snapshot!(short_paths(&bad.stderr));
}

#[test]
fn fs_with_memory_is_per_task() {
    // T77 (stdlib §7, D49): `Fs.withMemory` gives a test files of its own:
    // `readText` and `writeText` use them, on the test's task and the tasks
    // it starts, and gives the files as the function left them. Tests run
    // at the same time and never see each other's files; outside, the
    // disk is used again. A panic inside goes on out.
    let store = "pub let bump = (path: string): result<int, Fs.fsError> => {\n  \
                 let n = Fs.readText(path)?->Int.parse->Option.getOr(0)\n  \
                 Task.sleep(~ms=50)\n  \
                 Fs.writeText(path, `${n + 1}`)?\n  Ok(n + 1)\n}\n";
    let tests = r#"let files = (n: string) => Map.fromEntries([("count", n), ("other", "x")])

let testA = () => {
  let (got, after) = Fs.withMemory(files("1"), () => bump("count"))
  Test.equal(got, Ok(2))
  Test.equal(after->Map.entries, [("count", "2"), ("other", "x")])
}

let testB = () => {
  let (got, after) = Fs.withMemory(files("10"), () => {
    let (a, b) = Task.both(() => Fs.readText("other"), () => Fs.readText("count"))
    let _ = Fs.writeText("new", "made")
    (a, b)
  })
  Test.equal(got, (Ok("x"), Ok("10")))
  Test.equal(after->Map.get("new"), Some("made"))
}

let testMissing = () => {
  let (got, _) = Fs.withMemory(Map.make(), () => Fs.readText("count"))
  Test.equal(got, Error(Fs.NotFound("count")))
  // Outside, the disk again: there is no `count` here.
  Test.equal(Fs.readText("count"), Error(Fs.NotFound("count")))
}

let testPanicGoesOn = () => {
  let _ = Fs.withMemory(Map.make(), () => {
    let xs = [1]
    xs->Array.unsafeGet(2)
  })
}
"#;
    let run = hex_test(
        "memfs",
        &[
            (
                "src/main.hex",
                "pub let main = (_args: array<string>): result<unit, Error.t> => Ok()\n",
            ),
            ("src/store.hex", store),
            ("src/store.test.hex", tests),
        ],
        &[],
    );
    assert_eq!(run.stderr, "");
    assert_eq!(run.status, 1);
    insta::assert_snapshot!(run.stdout);
}

#[test]
fn todo_api_tests_pass() {
    // T77: `examples/todo-api/src/api.test.hex` as written passes with
    // `hex test`, through `Http.test` and `Http.Request.*` (D48.8).
    let dir = copy_package("todo-api", "todotests");
    let output = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("test")
        .current_dir(&dir)
        .env("HEX_LEAK_CHECK", "1")
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    let (stdout, _) = text(&output);
    assert!(
        stdout.starts_with("ok    todo-api  4 tests (3 subtests)  "),
        "{stdout}"
    );
    assert_eq!(output.status.code(), Some(0));
}

#[test]
fn http_test_turns_a_panic_into_500() {
    let api = r#"pub let app = (): Http.router<string> =>
  Http.router()
  ->Http.get("/boom", _ => {
      let xs = [1]
      Ok(Http.text(`${xs->Array.unsafeGet(5)}`))
    })
  ->Http.get("/hi/:name", req => Ok(Http.text(`hi ${req->Http.param("name")}`)))
"#;
    let tests = r#"let testRoutes = () => {
  Test.equal(Http.test(app(), Http.Request.get("/hi/ann?x=1"))->Http.Response.text, "hi ann")
  Test.equal(Http.test(app(), Http.Request.get("/boom")).status, 500)
  Test.equal(Http.test(app(), Http.Request.delete("/hi/ann")).status, 405)
}
"#;
    let run = hex_test(
        "httptest",
        &[
            (
                "src/main.hex",
                "pub let main = (_args: array<string>): result<unit, Error.t> => Ok()\n",
            ),
            ("src/api.hex", api),
            ("src/api.test.hex", tests),
        ],
        &[],
    );
    assert_eq!(run.stdout, "ok    httptest  1 test  <t>\n");
    assert!(
        log_lines(&run.stderr).starts_with(
            "time=<time> level=ERROR msg=\"request panicked\" method=GET path=/boom \
             panic=\"index 5 out of bounds for array of length 1\""
        ),
        "{}",
        run.stderr
    );
}

/// The processes whose parent is `pid`.
fn children(pid: u32) -> Vec<u32> {
    if cfg!(target_os = "linux") {
        let mut found = Vec::new();
        for entry in std::fs::read_dir("/proc").into_iter().flatten().flatten() {
            let Ok(stat) = std::fs::read_to_string(entry.path().join("stat")) else {
                continue;
            };
            // `pid (name) state ppid ...`; the name may hold spaces.
            let Some((_, rest)) = stat.rsplit_once(") ") else {
                continue;
            };
            let parent = rest.split(' ').nth(1).and_then(|p| p.parse::<u32>().ok());
            if parent == Some(pid) {
                if let Ok(child) = entry.file_name().to_string_lossy().parse() {
                    found.push(child);
                }
            }
        }
        found
    } else {
        let out = Command::new("pgrep")
            .arg("-P")
            .arg(pid.to_string())
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .filter_map(|l| l.trim().parse().ok())
            .collect()
    }
}

/// One request to `port`: the status, the head (without `date`) and the
/// body of the answer.
fn http(port: u16, method: &str, path: &str, body: Option<&str>) -> (u16, String, String) {
    use std::io::{Read, Write};
    let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let body = body.unwrap_or("");
    let request = format!(
        "{method} {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\
         Content-Length: {}\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(request.as_bytes()).unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    let (head, body) = answer.split_once("\r\n\r\n").unwrap_or((&answer, ""));
    let status = head[9..12].parse().unwrap();
    let head = head
        .split("\r\n")
        .filter(|l| !l.starts_with("date: "))
        .collect::<Vec<_>>()
        .join("\n");
    (status, head, body.to_string())
}

/// Copies the directory `from` into `to`, without build output.
fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name();
        let path = entry.path();
        if name == "target" || name == "Cargo.lock" {
            continue;
        }
        if path.is_dir() {
            copy_tree(&path, &to.join(&name));
        } else {
            std::fs::copy(&path, to.join(&name)).unwrap();
        }
    }
}

#[test]
fn m4_acceptance_shelf() {
    // T116: the acceptance of M4, as `docs/plan-m4.md` writes it, in a
    // copy of `examples/m4`. `hex add tally` writes the `[dependencies]`
    // and `hex.lock` the example has; the program, with its trait,
    // `impl Iterable`, `impl Eq`, registry dependency and native crate,
    // prints what the README says, with no leak (Cranelift here, LLVM in
    // the release run); `hex test` runs its tests and examples; `hex doc`
    // writes the pages.
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/m4");
    let dir = workdir("m4accept");
    copy_tree(&source, &dir);
    let shelf = dir.join("shelf");
    let _ = std::fs::remove_file(shelf.join("shelf"));
    // The copy finds the bridge crate where the example's path points.
    let ffi = Path::new(env!("CARGO_MANIFEST_DIR")).join("../hex-ffi");
    let cargo = shelf.join("native/Cargo.toml");
    let manifest = std::fs::read_to_string(&cargo).unwrap().replace(
        "../../../../crates/hex-ffi",
        &ffi.canonicalize().unwrap().display().to_string(),
    );
    std::fs::write(&cargo, manifest).unwrap();
    let cache = dir.join("cache");
    let hex = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_hex"))
            .args(args)
            .current_dir(&shelf)
            .env("HEX_CACHE", &cache)
            .env_remove("CARGO_TARGET_DIR")
            .output()
            .unwrap()
    };
    runtime();

    let toml = std::fs::read_to_string(shelf.join("hex.toml")).unwrap();
    let lock = std::fs::read_to_string(shelf.join("hex.lock")).unwrap();
    let before = toml.replace("\n[dependencies]\ntally = \"1.0\"\n", "");
    assert_ne!(before, toml, "the example depends on tally");
    std::fs::write(shelf.join("hex.toml"), &before).unwrap();
    std::fs::remove_file(shelf.join("hex.lock")).unwrap();
    let added = hex(&["add", "tally"]);
    assert!(added.status.success(), "{}", text(&added).1);
    assert_eq!(
        std::fs::read_to_string(shelf.join("hex.toml")).unwrap(),
        toml
    );
    assert_eq!(
        std::fs::read_to_string(shelf.join("hex.lock")).unwrap(),
        lock
    );

    let built = build_command()
        .current_dir(&shelf)
        .env("HEX_CACHE", &cache)
        .env_remove("CARGO_TARGET_DIR")
        .output()
        .unwrap();
    assert!(built.status.success(), "{}", text(&built).1);
    let ran = Command::new(shelf.join("shelf"))
        .env("HEX_LEAK_CHECK", "1")
        .output()
        .unwrap();
    let (stdout, stderr) = text(&ran);
    assert_eq!(stderr, "");
    assert_eq!(
        stdout,
        "Dune (412 pages), Emma (474 pages)\n2 books, 886 pages\ntrue\nSome(1)\nNone\nDUNE x3\n"
    );
    assert!(ran.status.success());
    let readme = std::fs::read_to_string(source.join("README.md")).unwrap();
    assert!(readme.contains(&stdout), "the README shows what it prints");

    let tested = hex(&["test"]);
    let (stdout, stderr) = text(&tested);
    assert!(tested.status.success(), "{stdout}{stderr}");
    assert!(stdout.contains("4 tests"), "{stdout}");

    let documented = hex(&["doc"]);
    assert!(documented.status.success(), "{}", text(&documented).1);
    let pages = shelf.join("target/doc");
    assert!(pages.join("index.html").is_file());
    let mut found = String::new();
    for entry in std::fs::read_dir(pages.join("shelf")).unwrap() {
        found.push_str(&std::fs::read_to_string(entry.unwrap().path()).unwrap_or_default());
    }
    assert!(found.contains("Describe"), "the trait is documented");
    let _ = std::fs::remove_dir_all(&dir);
}

/// What `links report` of `examples/m5` prints.
const M5_REPORT: &str = "example.com: An example
hex.sh: Blog, Overview
Some(\"https://example.com/a%20path?q=1#top\")
session=1795078800.ann.twHTKIktOIuvPxEZYKIlxT_pNQew9ii0Q39-J-xBAhI; Max-Age=3600; Path=/; HttpOnly; SameSite=Lax
Some(\"ann\")
None
None
";

/// A browser's part in `m5_acceptance_links`: the page, the form without
/// and with the page's session, the page again, and the protocol.
const M5_CLIENT: &str = r#"let form = [("content-type", "application/x-www-form-urlencoded")]

pub let main = (args: array<string>): result<unit, Error.t> => {
  let port = args->Array.unsafeGet(0)->Int.parse->Option.getOr(0)
  let base = `https://localhost:${port}`
  let home = Http.fetch(base)?
  let page = home->Http.Response.text
  Console.log(`${home.status} ${page->String.includes("<h1>0 links</h1>")} ${page->String.includes("hx-post=\"/links\"")}`)
  let body = Http.Text(`url=${Url.encodeURIComponent(`${base}/`)}`)
  let refused = Http.fetch(`${base}/links`, ~method="POST", ~headers=form, ~body)?
  Console.log(`${refused.status} ${refused->Http.Response.text}`)
  let cookie = home.headers->Http.Headers.get("set-cookie")->Option.getOr("")->String.split(";")
  let signed = Array.concat(form, [("cookie", cookie->Array.unsafeGet(0))])
  let saved = Http.fetch(`${base}/links`, ~method="POST", ~headers=signed, ~body)?
  let item = saved->Http.Response.text
  Console.log(`${saved.status} ${item->String.includes(`<a href="${base}/">Links</a>`)}`)
  let again = Http.fetch(base)?->Http.Response.text
  Console.log(`${again->String.includes("<h1>1 links</h1>")} ${again->String.includes("<h2>localhost</h2>")}`)
  let ca = Fs.readText(`${args->Array.unsafeGet(1)}/ca.pem`)?
  let socket = Tls.connect(~host="localhost", ~port, ~ca, ~alpnProtocols=["h2", "http/1.1"])?
  Console.log(socket->Tls.Socket.alpnProtocol)
  Ok()
}
"#;

#[test]
fn m5_acceptance_links() {
    // T146: the acceptance of M5, as `docs/plan-m5.md` writes it, in a
    // copy of `examples/m5`. Its drivers are built in since T226, so it
    // has no `[dependencies]` and no `hex.lock`; the program
    // (Cranelift here, LLVM in the release run) prints what the README
    // says, with no leak; it serves its page over TLS with HTTP/2, takes
    // the form with the page's session, and asks the linked page for its
    // title with `Http.fetch`; `hex test` runs its tests, its benchmark
    // and a fuzz target; `hex prof` profiles it.
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/m5");
    let dir = workdir("m5accept");
    copy_tree(&source, &dir);
    let links = dir.join("links");
    for written in ["links", "links.db", "hex.pprof"] {
        let _ = std::fs::remove_file(links.join(written));
    }
    // The drivers are built in (T226): the example has no dependencies,
    // and so no lock.
    let toml = std::fs::read_to_string(links.join("hex.toml")).unwrap();
    assert!(!toml.contains("[dependencies]"), "{toml}");
    assert!(!links.join("hex.lock").exists());
    let hex = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_hex"))
            .args(args)
            .current_dir(&links)
            .output()
            .unwrap()
    };
    runtime();

    let built = build_command().current_dir(&links).output().unwrap();
    assert!(built.status.success(), "{}", text(&built).1);
    let ran = Command::new(links.join("links"))
        .arg("report")
        .env("HEX_LEAK_CHECK", "1")
        .output()
        .unwrap();
    let (stdout, stderr) = text(&ran);
    assert_eq!(stderr, "");
    assert_eq!(stdout, M5_REPORT);
    assert!(ran.status.success());
    let readme = std::fs::read_to_string(source.join("README.md")).unwrap();
    assert!(readme.contains(&stdout), "the README shows what it prints");

    // The server, over TLS: its own certificate authority is the one it
    // trusts when it asks a linked page, here its own, for its title.
    let tls = tls_dir();
    let ca = format!("{tls}/ca.pem");
    let port = free_port();
    let child = Command::new(links.join("links"))
        .arg(port.to_string())
        .env("HEX_LEAK_CHECK", "1")
        .env("LINKS_TLS", &tls)
        .env(
            "LINKS_DB",
            format!("file:{}", dir.join("links.db").display()),
        )
        .env("SSL_CERT_FILE", &ca)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    // `stop` removes the folder it is given.
    let served = Served::wait(child, port, workdir("m5served"));
    let client = run_with_env(
        "m5client",
        M5_CLIENT,
        &[&port.to_string(), &tls],
        &[("SSL_CERT_FILE", ca.as_str())],
    );
    let server = served.stop();
    assert_eq!(
        client.stdout,
        "200 true true\n403 open the page again\n200 true\ntrue true\nSome(\"h2\")\n",
        "{}\nserver: {}",
        client.stderr,
        server.stderr
    );
    assert_eq!(client.status, 0, "{}", client.stderr);
    assert_eq!(server.stderr, "");
    assert_eq!(server.stdout, format!("listening on :{port}\n"));
    assert_eq!(server.status, 0);

    let tested = hex(&["test"]);
    let (stdout, stderr) = text(&tested);
    assert!(tested.status.success(), "{stdout}{stderr}");
    assert!(stdout.contains("7 tests"), "{stdout}");
    let benched = hex(&["test", "-bench", ".", "-benchtime", "20x"]);
    let (stdout, stderr) = text(&benched);
    assert!(benched.status.success(), "{stdout}{stderr}");
    assert!(stdout.contains("benchRenderThePage"), "{stdout}");
    assert!(stdout.contains("7 tests, 1 benchmark"), "{stdout}");
    let fuzzed = hex(&["test", "-fuzz", "fuzzATitleComesBack", "-fuzztime", "500x"]);
    let (stdout, stderr) = text(&fuzzed);
    assert!(fuzzed.status.success(), "{stdout}{stderr}");
    assert!(stdout.contains("500 runs, no failure"), "{stdout}");

    let mut args = vec!["prof"];
    if release() {
        args.push("--release");
    }
    args.extend(["--", "report"]);
    let profiled = hex(&args);
    let (stdout, stderr) = text(&profiled);
    assert!(profiled.status.success(), "{stderr}");
    assert_eq!(stdout, M5_REPORT);
    assert!(stderr.contains("wrote hex.pprof"), "{stderr}");
    assert!(links.join("hex.pprof").is_file());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn m2_acceptance_todo_api() {
    // T79: the acceptance of M2, as `docs/plan-m2.md` writes it. In a copy
    // of `examples/todo-api`, `hex dev -- --port N` prints `listening on
    // :N`; the requests of the table, in order on that server, get their
    // status and body; each logs one line; SIGTERM stops the program, which
    // exits with 0 and no leak; and `hex test` passes. In the release run
    // (T94, T96), the server is the binary of `hex build --release`, run
    // directly, since `hex dev` builds with Cranelift.
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/todo-api");
    let dir = workdir("m2accept");
    std::fs::copy(source.join("hex.toml"), dir.join("hex.toml")).unwrap();
    std::fs::create_dir_all(dir.join("src")).unwrap();
    for entry in std::fs::read_dir(source.join("src")).unwrap() {
        let entry = entry.unwrap();
        std::fs::copy(entry.path(), dir.join("src").join(entry.file_name())).unwrap();
    }
    runtime();
    let port = free_port();
    let mut server = if release() {
        let built = build_command().current_dir(&dir).output().unwrap();
        assert!(built.status.success(), "{}", text(&built).1);
        let mut program = Command::new(dir.join("todo-api"));
        program.args(["--port", &port.to_string()]);
        program
    } else {
        let mut dev = Command::new(env!("CARGO_BIN_EXE_hex"));
        dev.args(["dev", "--", "--port", &port.to_string()]);
        dev
    };
    let mut dev = server
        .current_dir(&dir)
        .env("HEX_LEAK_CHECK", "1")
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    // What the server prints, as it comes, and whether the pipe has closed.
    let collect = |pipe: Box<dyn std::io::Read + Send>| {
        let text = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
        let ended = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (out, end) = (text.clone(), ended.clone());
        std::thread::spawn(move || {
            use std::io::BufRead;
            for line in std::io::BufReader::new(pipe).lines().map_while(Result::ok) {
                let mut text = out.lock().unwrap();
                text.push_str(&line);
                text.push('\n');
            }
            end.store(true, std::sync::atomic::Ordering::SeqCst);
        });
        (text, ended)
    };
    let (stdout, stdout_ended) = collect(Box::new(dev.stdout.take().unwrap()));
    let (stderr, stderr_ended) = collect(Box::new(dev.stderr.take().unwrap()));
    // Whether the server is gone: its pipes closed, or `hex dev` waits for
    // a change after a failed build or after the program exited.
    let gone = || {
        stdout_ended.load(std::sync::atomic::Ordering::SeqCst)
            || stderr_ended.load(std::sync::atomic::Ordering::SeqCst)
            || stderr.lock().unwrap().contains("; waiting for a change")
            || stderr.lock().unwrap().contains("hex dev: cannot start")
    };
    // However slowly a busy machine builds and starts it, `what` comes
    // unless the server is gone; the limit only keeps a server that hangs
    // from hanging the test.
    let hang = Duration::from_secs(600);
    let wait_for = |text: &std::sync::Mutex<String>, what: &str| {
        let start = Instant::now();
        loop {
            let over = gone();
            if text.lock().unwrap().contains(what) {
                return;
            }
            assert!(
                !over && start.elapsed() < hang,
                "never saw {what:?}; stderr:\n{}",
                stderr.lock().unwrap()
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    wait_for(&stdout, &format!("listening on :{port}\n"));
    // It prints before it listens: wait for the socket too.
    let start = Instant::now();
    while std::net::TcpStream::connect(("127.0.0.1", port)).is_err() {
        assert!(
            !gone() && start.elapsed() < hang,
            "never listened; stderr:\n{}",
            stderr.lock().unwrap()
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    let table: [(&str, &str, Option<&str>, u16, &str); 13] = [
        (
            "POST",
            "/todos",
            Some(r#"{"title": "Write the parser"}"#),
            201,
            r#"{"id":1,"title":"Write the parser","done":false}"#,
        ),
        (
            "GET",
            "/todos",
            None,
            200,
            r#"[{"id":1,"title":"Write the parser","done":false}]"#,
        ),
        (
            "GET",
            "/todos/1",
            None,
            200,
            r#"{"id":1,"title":"Write the parser","done":false}"#,
        ),
        (
            "PATCH",
            "/todos/1",
            Some(r#"{"done": true}"#),
            200,
            r#"{"id":1,"title":"Write the parser","done":true}"#,
        ),
        (
            "GET",
            "/todos/abc",
            None,
            400,
            r#"{"error":"\"abc\" is not a todo id"}"#,
        ),
        (
            "GET",
            "/todos/42",
            None,
            404,
            r#"{"error":"no todo with id 42"}"#,
        ),
        (
            "POST",
            "/todos",
            Some(r#"{"title": "   "}"#),
            422,
            r#"{"error":"title must not be empty"}"#,
        ),
        (
            "POST",
            "/todos",
            Some("{title:"),
            400,
            r#"{"error":"request body is not valid JSON"}"#,
        ),
        (
            "POST",
            "/todos",
            Some("{}"),
            400,
            r#"{"error":"unexpected JSON: missing field \"title\" at $"}"#,
        ),
        ("DELETE", "/todos/1", None, 204, ""),
        (
            "DELETE",
            "/todos/1",
            None,
            404,
            r#"{"error":"no todo with id 1"}"#,
        ),
        ("GET", "/tidak-ada", None, 404, "not found"),
        ("PUT", "/todos/1", None, 405, "method not allowed"),
    ];
    for (method, path, body, status, want) in table {
        let (got, head, text) = http(port, method, path, body);
        assert_eq!((got, text.as_str()), (status, want), "{method} {path}");
        if status == 405 {
            assert!(head.contains("\nallow: GET, PATCH, DELETE\n"), "{head}");
        }
        if path == "/tidak-ada" {
            assert!(
                head.contains("\ncontent-type: text/plain; charset=utf-8\n"),
                "{head}"
            );
        }
    }
    // SIGTERM to the program, which `hex dev` runs as its child.
    let program = if release() {
        vec![dev.id()]
    } else {
        children(dev.id())
    };
    assert_eq!(program.len(), 1, "{program:?}");
    let killed = Command::new("kill")
        .args(["-TERM", &program[0].to_string()])
        .status()
        .unwrap();
    assert!(killed.success());
    if release() {
        assert_eq!(dev.wait().unwrap().code(), Some(0));
        // The pipes close as the program ends: read them to the end.
        let start = Instant::now();
        while !(stdout_ended.load(std::sync::atomic::Ordering::SeqCst)
            && stderr_ended.load(std::sync::atomic::Ordering::SeqCst))
        {
            assert!(start.elapsed() < hang, "the pipes stayed open");
            std::thread::sleep(Duration::from_millis(20));
        }
    } else {
        wait_for(&stderr, "hex dev: the program exited with status 0");
        let _ = dev.kill();
        let _ = dev.wait();
    }
    let log = stderr.lock().unwrap().clone();
    assert!(!log.contains("leak check"), "{log}");
    let requests: String = request_log(&log)
        .lines()
        .filter(|l| l.starts_with("time="))
        .map(|l| format!("{l}\n"))
        .collect();
    insta::assert_snapshot!(requests);

    let tested = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("test")
        .current_dir(&dir)
        .env("HEX_LEAK_CHECK", "1")
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    let (out, err) = text(&tested);
    assert!(
        out.starts_with("ok    todo-api  4 tests (3 subtests)  "),
        "{out}{err}"
    );
    assert!(!err.contains("leak check"), "{err}");
    assert_eq!(tested.status.code(), Some(0));
}

#[test]
fn m2_acceptance_no_leaks_after_panics_and_cancellation() {
    // T79: the leak check finds nothing after panics that are caught and
    // tasks that are cancelled while they hold objects, with every worker
    // and with one.
    let source = r#"type state = {mut names: array<string>}

let rec spin = (names: array<string>, n: int): int => {
  let more = names->Array.map(s => `${s}!`)
  if n == 0 { Array.length(more) } else { spin(more, n - 1) }
}

let busy = (word: string): int => {
  let mut held = [word, `${word}?`]
  let mut i = 0
  while true {
    held = held->Array.map(s => s)
    i = i + 1
  }
  i
}

let app = (): Http.router<string> =>
  Http.router()->Http.get("/boom", _ => {
    let names = ["a", "b"]
    Ok(Http.text(names->Array.unsafeGet(spin(names, 3))))
  })

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(Task.isolate(() => spin(["x", "y"], 3) + [1]->Array.unsafeGet(4)))
  Console.log(Task.timeout(~ms=30, () => busy("a")))
  Console.log(Task.timeout(~ms=30, () => Task.both(() => busy("b"), () => busy("c"))))
  let (tx, rx) = Channel.bounded(1)
  tx->Channel.send(["kept"])
  Console.log(Task.timeout(~ms=30, () => tx->Channel.send(["waiting"])))
  Console.log(Task.timeout(~ms=30, () => {
    for x in rx { Console.log(x) }
  }))
  // Used again, so it is still open while the loop waits (D31).
  Console.log(tx)
  let s = Shared.make({names: ["one"]})
  Console.log(Task.isolate(() => s->Shared.modify((mut v) => {
    v.names->Array.push("two")
    if Array.length(v.names) > 1 { panic("boom") }
  })))
  Console.log(s->Shared.get)
  Console.log(Task.scope(sc => {
    sc->Task.spawn(() => s->Shared.modify((mut v) => {
      v.names->Array.push("slow")
      Task.sleep(~ms=200)
    }))
    Task.sleep(~ms=20)
    Task.timeout(~ms=30, () => s->Shared.update(v => v))
  }))
  Console.log(Http.test(app(), Http.Request.get("/boom")).status)
  Ok()
}
"#;
    for (case, run, _) in run_each("noleaks", source, &[&[]]) {
        assert_eq!(
            run.stdout,
            "Error({message: \"index 4 out of bounds for array of length 1\"})\n\
             Error(Timeout)\nError(Timeout)\nError(Timeout)\n[\"kept\"]\nError(Timeout)\n\
             <Channel.sender>\nError({message: \"boom\"})\n{names: [\"one\"]}\nError(Timeout)\n500\n",
            "{case}"
        );
        assert!(!run.stderr.contains("leak check"), "{case}: {}", run.stderr);
        assert_eq!(run.status, 0, "{case}: {}", run.stderr);
    }
}

#[test]
fn matching_a_unique_value_moves_its_fields() {
    // T83: a `switch` on a pair nothing else holds moves its fields out
    // and frees the pair, so the loop's thousand pairs add no `inc`; a
    // pair also held elsewhere gives its field a new reference instead,
    // and both stay correct, with nothing leaked.
    let source = "type pair = Pair(string, string)\n\
                  let make = (i: int): pair => Pair(`${i}`, `${i + 1}`)\n\
                  let size = (p: pair): int => switch p { | Pair(a, b) => String.length(a) + String.length(b) }\n\
                  let first = (p: pair): string => switch p { | Pair(a, _) => a }\n\
                  pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
                  let mut total = 0\n  \
                  for i in 1 to 1000 {\n    \
                  switch make(i) { | Pair(a, b) => total = total + String.length(a) + String.length(b) }\n  \
                  }\n  \
                  let kept = make(7)\n  \
                  let again = kept\n  \
                  let x = switch kept { | Pair(a, _) => a }\n  \
                  Console.log(total + String.length(x) + String.length(first(again)) + size(again))\n  \
                  Ok()\n}\n";
    let dir = workdir("moved");
    let file = dir.join("moved.hex");
    std::fs::write(&file, source).unwrap();
    let built = hex_build(&dir, &file);
    assert!(built.status.success(), "{}", text(&built).1);
    let output = Command::new(dir.join("moved"))
        .env("HEX_STATS", "1")
        .env("HEX_LEAK_CHECK", "1")
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    let (stdout, stderr) = text(&output);
    assert!(output.status.success(), "{stderr}");
    assert_eq!(stdout, "5793\n");
    let counts: std::collections::HashMap<&str, u64> = stderr
        .trim()
        .trim_start_matches("hex stats: ")
        .split(' ')
        .filter_map(|pair| pair.split_once('='))
        .map(|(k, v)| (k, v.parse().unwrap()))
        .collect();
    // Without moving, each of the thousand pairs would add two.
    assert!(counts["inc"] < 10, "{stderr}");
    assert_eq!(counts["freed"], counts["allocated"], "{stderr}");
}

#[test]
fn a_string_a_variable_alone_holds_grows_in_place() {
    // R17: ``s = `${s}ab` `` writes in `s` when nothing else holds it, so
    // twenty thousand appends make a few dozen strings, not one each of
    // the whole length; a template with numbers in it is one string, not
    // one for each number. A string something else holds (another
    // variable, an array, a literal, another task) is never changed.
    let source = "type entry = {mut text: string}\n\
                  let line = (id: int, name: string, done: bool, score: float): string =>\n  \
                  `{\"id\":${id},\"name\":\"${name}\",\"done\":${done},\"score\":${score}}`\n\
                  let shout = (s: string): string => `${s}!`\n\
                  pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
                  let mut s = \"\"\n  \
                  let mut t = \"\"\n  \
                  for i in 1 to 20000 {\n    \
                  s = `${s}ab`\n    \
                  t = `${t}${i},`\n  \
                  }\n  \
                  Console.log(`${String.length(s)} ${String.length(t)} ${String.unsafeSlice(t, 0, 12)}`)\n  \
                  let mut total = 0\n  \
                  for i in 1 to 1000 { total = total + String.length(line(i, \"milk\", i % 2 == 0, 1.5)) }\n  \
                  Console.log(`${total} ${line(-7, \"a\", false, -0.0)}`)\n  \
                  let kept = `k${1}`\n  \
                  let mut grown = kept\n  \
                  grown = `${grown}+`\n  \
                  grown = `${grown}+`\n  \
                  let words = [`w${1}`, \"lit\"]\n  \
                  let mut first = words->Array.unsafeGet(0)\n  \
                  first = `${first}${first}?`\n  \
                  let mut lit = words->Array.unsafeGet(1)\n  \
                  lit = `${lit}${2}`\n  \
                  let mut e = {text: `e${1}`}\n  \
                  let before = e.text\n  \
                  e.text = `${e.text}${e.text}.`\n  \
                  Console.log(`${kept} ${grown} ${words} ${first} ${lit} ${before} ${e.text} ${shout(kept)} ${shout(\"x\")}`)\n  \
                  let cell = Shared.make(`c${0}`)\n  \
                  let seen = cell->Shared.get\n  \
                  let (tx, rx) = Channel.bounded(4)\n  \
                  Task.scope(scope => {\n    \
                  for n in 1 to 4 {\n      \
                  scope->Task.spawn(() => {\n        \
                  for _ in 1 to 100 { let _ = cell->Shared.update(text => `${text}${n}`) }\n        \
                  let _ = tx->Channel.send(`from ${n}`)\n      \
                  })\n    \
                  }\n  \
                  })\n  \
                  let mut got = 0\n  \
                  let mut texts = 0\n  \
                  for text in rx {\n    \
                  got = got + String.length(`${text}${text}`)\n    \
                  texts = texts + 1\n    \
                  if texts == 4 { break }\n  \
                  }\n  \
                  Console.log(`${seen} ${String.length(cell->Shared.get)} ${got}`)\n  \
                  Ok()\n}\n";
    let dir = workdir("append");
    let file = dir.join("append.hex");
    std::fs::write(&file, source).unwrap();
    let built = hex_build(&dir, &file);
    assert!(built.status.success(), "{}", text(&built).1);
    let output = Command::new(dir.join("append"))
        .env("HEX_STATS", "1")
        .env("HEX_LEAK_CHECK", "1")
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    let (stdout, stderr) = text(&output);
    assert!(output.status.success(), "{stderr}");
    assert_eq!(
        stdout,
        "40000 108894 1,2,3,4,5,6,\n\
         48393 {\"id\":-7,\"name\":\"a\",\"done\":false,\"score\":-0.0}\n\
         k1 k1++ [\"w1\", \"lit\"] w1w1? lit2 e1 e1e1. k1! x!\n\
         c0 402 48\n"
    );
    let counts: std::collections::HashMap<&str, u64> = stderr
        .trim()
        .trim_start_matches("hex stats: ")
        .split(' ')
        .filter_map(|pair| pair.split_once('='))
        .map(|(k, v)| (k, v.parse().unwrap()))
        .collect();
    // Before: 40000 for the two loops of appends, each of the whole
    // length (2.6 GB in all), and 5000 for the thousand lines.
    assert!(counts["allocated"] < 2500, "{stderr}");
    assert!(counts["bytes"] < 2_000_000, "{stderr}");
    assert_eq!(counts["freed"], counts["allocated"], "{stderr}");
}

#[test]
fn elements_only_read_are_not_counted() {
    // R17: what a loop only reads from an array or a record its function
    // owns takes no reference: 3000 elements, their fields and their
    // tags, read 20 times, added 180 000 `inc`s before. What is kept,
    // returned, or read from something that is then changed still gets
    // its own, and nothing is used after it is freed or leaked.
    let source = "type item = {name: string, tags: array<string>}\n\
                  let make = (n: int): array<item> => {\n  \
                  let mut items = []\n  \
                  for i in 1 to n { items->Array.push({name: `item ${i}`, tags: [`t${i}`, `u${i}`]}) }\n  \
                  items\n}\n\
                  let longest = (items: array<item>): string => {\n  \
                  let mut best = \"\"\n  \
                  for it in items { if String.length(it.name) > String.length(best) { best = it.name } }\n  \
                  best\n}\n\
                  let firstLong = (n: int): string => {\n  \
                  let items = make(n)\n  \
                  for it in items {\n    \
                  if String.length(it.name) > 6 {\n      \
                  let found = it.tags\n      \
                  return `${it.name} ${found}`\n    \
                  }\n  \
                  }\n  \
                  \"none\"\n}\n\
                  pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
                  let items = make(3000)\n  \
                  let mut total = 0\n  \
                  for _ in 1 to 20 {\n    \
                  for it in items {\n      \
                  total = total + String.length(it.name)\n      \
                  for tag in it.tags { total = total + String.length(tag) }\n    \
                  }\n  \
                  }\n  \
                  let mut grown = make(2)\n  \
                  let first = grown->Array.unsafeGet(0)\n  \
                  let name = first.name\n  \
                  grown->Array.push({name: `${name}!`, tags: first.tags})\n  \
                  grown[0] = {name: \"new\", tags: []}\n  \
                  let mut kept = []\n  \
                  for it in grown { kept->Array.push(it.name) }\n  \
                  Console.log(`${total} ${longest(items)} ${firstLong(12)} ${name} ${first.tags} ${kept}`)\n  \
                  Ok()\n}\n";
    let dir = workdir("lent");
    let file = dir.join("lent.hex");
    std::fs::write(&file, source).unwrap();
    let built = hex_build(&dir, &file);
    assert!(built.status.success(), "{}", text(&built).1);
    let output = Command::new(dir.join("lent"))
        .env("HEX_STATS", "1")
        .env("HEX_LEAK_CHECK", "1")
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    let (stdout, stderr) = text(&output);
    assert!(output.status.success(), "{stderr}");
    assert_eq!(
        stdout,
        "1073580 item 1000 item 10 [\"t10\", \"u10\"] item 1 [\"t1\", \"u1\"] \
         [\"new\", \"item 2\", \"item 1!\"]\n"
    );
    let counts: std::collections::HashMap<&str, u64> = stderr
        .trim()
        .trim_start_matches("hex stats: ")
        .split(' ')
        .filter_map(|pair| pair.split_once('='))
        .map(|(k, v)| (k, v.parse().unwrap()))
        .collect();
    assert!(counts["inc"] < 4000, "{stderr}");
    assert_eq!(counts["freed"], counts["allocated"], "{stderr}");
}

#[test]
fn top_level_values_are_never_counted() {
    // T88: top-level values, and what they hold, are immortal, so tasks on
    // other threads read them without a single atomic count, where each
    // read took two before: 24005 atomic `inc`s before T88. Only the
    // `Shared` cell the tasks read in each round is counted. Immortal
    // objects are never freed, and the leak check does not count them.
    let source = "type config = {name: string, limits: array<int>}\n\
                  let config = {name: `cfg ${1}`, limits: [1, 2, 3]}\n\
                  let words = [\"a\", \"b\"]\n\
                  pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
                  let total = Shared.make(0)\n  \
                  Task.scope(s => {\n    \
                  for _ in 1 to 4 {\n      \
                  s->Task.spawn(() => {\n        \
                  for i in 1 to 1000 {\n          \
                  let _ = total->Shared.update(t => t + config.limits->Array.unsafeGet(i % 3) + String.length(config.name) + Array.length(words))\n        \
                  }\n      \
                  })\n    \
                  }\n  \
                  })\n  \
                  Console.log(total->Shared.get)\n  \
                  Ok()\n}\n";
    let dir = workdir("immortal");
    let file = dir.join("immortal.hex");
    std::fs::write(&file, source).unwrap();
    let built = hex_build(&dir, &file);
    assert!(built.status.success(), "{}", text(&built).1);
    let output = Command::new(dir.join("immortal"))
        .env("HEX_STATS", "1")
        .env("HEX_LEAK_CHECK", "1")
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    let (stdout, stderr) = text(&output);
    assert!(output.status.success(), "{stderr}");
    assert_eq!(stdout, "36000\n");
    let counts: std::collections::HashMap<&str, u64> = stderr
        .trim()
        .trim_start_matches("hex stats: ")
        .split(' ')
        .filter_map(|pair| pair.split_once('='))
        .map(|(k, v)| (k, v.parse().unwrap()))
        .collect();
    // The config, its string and array, and the array of words, whose
    // strings are literals already.
    assert_eq!(counts["immortal"], 4, "{stderr}");
    assert!(counts["atomic_inc"] < 4100, "{stderr}");
    assert!(counts["atomic_dec"] < 4100, "{stderr}");
    assert_eq!(counts["freed"], counts["allocated"] - 4, "{stderr}");
}

#[test]
fn arena_scope_frees_in_one_step() {
    // T87 (D65): what `Arena.scope` allocates goes in an arena, freed in
    // one step; its result is copied out, as are a value put in a `Shared`
    // value and one sent on a channel, and one put in a `let mut` from
    // outside. Nested scopes copy into the one around them. A panic inside
    // ends the arena as it unwinds. The leak check finds nothing.
    let source = r#"type item = {name: string, tags: array<string>}

let build = (n: int): array<item> => {
  let mut items = []
  for i in 1 to n {
    items->Array.push({name: `item ${i}`, tags: [`t${i}`, "x"]})
  }
  items
}

pub let main = (args: array<string>): result<unit, Error.t> => {
  let kept = Arena.scope(() => build(2))
  Console.log(kept)
  Console.log(Arena.scope(() => build(1000)->Array.length))
  let mut names = []
  let _ = Arena.scope(() => build(2)->Array.forEach(it => names->Array.push(it.name)))
  Console.log(names)
  let cache = Shared.make([])
  let (tx, rx) = Channel.bounded(4)
  let _ = Arena.scope(() => {
    let items = build(2)
    let _ = cache->Shared.update(old => Array.concat(old, items))
    tx->Channel.send(items->Array.unsafeGet(1))
  })
  Console.log(cache->Shared.get)
  Console.log(Task.timeout(~ms=1000, () => for got in rx { Console.log(got) }))
  Console.log(Arena.scope(() => Arena.scope(() => build(1))))
  if Array.length(args) > 0 {
    Console.log(Task.isolate(() => Arena.scope(() => {
      let items = build(5)
      if Array.length(items) == 5 { panic("inside") }
      items
    })))
  }
  Ok()
}
"#;
    let dir = workdir("arenascope");
    let file = dir.join("arenascope.hex");
    std::fs::write(&file, source).unwrap();
    let built = hex_build(&dir, &file);
    assert!(built.status.success(), "{}", text(&built).1);
    let run = |args: &[&str]| {
        Command::new(dir.join("arenascope"))
            .args(args)
            .env("HEX_STATS", "1")
            .env("HEX_LEAK_CHECK", "1")
            .output()
            .unwrap()
    };
    let (plain, panicked) = (run(&[]), run(&["panic"]));
    let _ = std::fs::remove_dir_all(&dir);
    let want = "[{name: \"item 1\", tags: [\"t1\", \"x\"]}, {name: \"item 2\", tags: [\"t2\", \"x\"]}]\n\
                1000\n\
                [\"item 1\", \"item 2\"]\n\
                [{name: \"item 1\", tags: [\"t1\", \"x\"]}, {name: \"item 2\", tags: [\"t2\", \"x\"]}]\n\
                {name: \"item 2\", tags: [\"t2\", \"x\"]}\n\
                Ok()\n\
                [{name: \"item 1\", tags: [\"t1\", \"x\"]}]\n";
    let (stdout, stderr) = text(&plain);
    assert!(plain.status.success(), "{stderr}");
    assert_eq!(stdout, want);
    let counts: std::collections::HashMap<&str, u64> = stderr
        .trim()
        .trim_start_matches("hex stats: ")
        .split(' ')
        .filter_map(|pair| pair.split_once('='))
        .map(|(k, v)| (k, v.parse().unwrap()))
        .collect();
    // Four for each of the thousand items: the record, its tags, and one
    // string for each template (two before R17).
    assert!(counts["arena"] > 4000, "{stderr}");
    assert!(counts["allocated"] < 200, "{stderr}");
    assert!(counts["promoted"] > 0, "{stderr}");
    // A release build keeps `build(2)` and `build(1)`, constants, as
    // immortal values (T261), which are never freed before the end.
    assert_eq!(
        counts["freed"] + counts["immortal"],
        counts["allocated"],
        "{stderr}"
    );
    let (stdout, stderr) = text(&panicked);
    assert!(panicked.status.success(), "{stderr}");
    assert_eq!(stdout, format!("{want}Error({{message: \"inside\"}})\n"));
    assert!(!stderr.contains("leak"), "{stderr}");
}

#[test]
fn each_request_allocates_in_an_arena() {
    // T87 (D65): a request allocates in an arena of its own, so the heap
    // sees only the raw request: one object a request, where JSON took 60.
    // What a request puts in a `Shared` value is copied out; a panic ends
    // the arena as it unwinds. The leak check finds nothing.
    let source = r#"type item = {id: string, tags: array<string>}

pub let main = (args: array<string>): result<unit, Error.t> => {
  let port = args->Array.unsafeGet(0)->Int.parse->Option.getOr(0)
  let seen = Shared.make([])
  let app =
    Http.router()
    ->Http.get("/json/:id", req => {
        let id = req->Http.param("id")
        let item = {id, tags: [`t${id}`, "x"]}
        Ok(Http.json(Json.object([("id", Json.string(item.id)), ("tags", item.tags->Json.array(Json.string))])))
      })
    ->Http.get("/keep/:id", req => {
        let id = req->Http.param("id")
        let all = seen->Shared.update(old => Array.concat(old, [{id, tags: [`k${id}`]}]))
        Ok(Http.text(`${Array.length(all)}`))
      })
    ->Http.get("/seen", _ => Ok(Http.text(`${seen->Shared.get}`)))
    ->Http.get("/panic", req => Ok(Http.text(req->Http.param("nope"))))
  Http.serve(app, ~port)->Error.context("serving")?
  Ok()
}
"#;
    let server = Served::start_with("arenareq", source, &[("HEX_STATS", "1")]);
    for i in 0..200 {
        let (_, body) = server.json("GET", &format!("/json/{i}"), "");
        assert_eq!(
            body,
            format!("{{\"id\":\"{i}\",\"tags\":[\"t{i}\",\"x\"]}}")
        );
    }
    for i in 0..3 {
        let (_, body) = server.json("GET", &format!("/keep/{i}"), "");
        assert_eq!(body, format!("{}", i + 1));
    }
    assert!(server.get("GET", "/panic").starts_with("HTTP/1.1 500"));
    let (_, seen) = server.json("GET", "/seen", "");
    assert_eq!(
        seen,
        "[{id: \"0\", tags: [\"k0\"]}, {id: \"1\", tags: [\"k1\"]}, {id: \"2\", tags: [\"k2\"]}]"
    );
    let run = server.stop();
    assert!(!run.stderr.contains("leak"), "{}", run.stderr);
    let stats = run
        .stderr
        .lines()
        .find_map(|line| line.strip_prefix("hex stats: "))
        .expect("the stats");
    let counts: std::collections::HashMap<&str, u64> = stats
        .split(' ')
        .filter_map(|pair| pair.split_once('='))
        .map(|(k, v)| (k, v.parse().unwrap()))
        .collect();
    // 205 requests: the raw request each, the router and the cell, and
    // what `Shared` keeps.
    assert!(counts["allocated"] < 300, "{stats}");
    assert!(counts["arena"] > 205 * 20, "{stats}");
    assert!(counts["promoted"] >= 6, "{stats}");
}

#[test]
fn objects_that_stay_in_their_function_live_on_the_stack() {
    // T86: the tuple a `switch` matches, local records, one changed in
    // place, and one holding a string are built in their function's stack
    // frame, so the loop allocates only the `Some`s it passes on and the
    // strings: 4 objects a round instead of 8. A panic, and a stack
    // overflow (D46) in a recursion whose frames each hold such a record,
    // release what those records hold, so the leak check finds nothing.
    let source = r#"type point = {x: int, mut y: int}
type label = {name: string, size: int}

let pair = (a: option<int>, b: option<int>): int =>
  switch (a, b) {
  | (Some(x), Some(y)) => x + y
  | _ => 0
  }

let area = (x: int): int => {
  let p = {x: x, y: x + 1}
  p.x * p.y
}

let grow = (x: int): int => {
  let mut r = {x, y: 0}
  r.y = x * 2
  r.x + r.y
}

let check = (n: int): int => {
  let r = {name: `item ${n}`, size: n}
  if n == 7 { panic(`bad ${r.name}`) }
  String.length(r.name) + r.size
}

let rec endless = (n: int): int => {
  let r = {name: `n${n}`, size: n}
  String.length(r.name) + endless(n + 1) + r.size
}

pub let main = (args: array<string>): result<unit, Error.t> => {
  let mut total = 0
  for i in 1 to 1000 {
    total = total + pair(Some(i), Some(1)) + area(i) + grow(i) + check(i % 5)
  }
  Console.log(total)
  switch args->Array.get(0) {
  | Some("panic") => Console.log(check(7))
  | Some("deep") => Console.log(endless(0))
  | _ => Console.log(check(3))
  }
  Ok()
}
"#;
    let dir = workdir("stackobj");
    let file = dir.join("stackobj.hex");
    std::fs::write(&file, source).unwrap();
    let built = hex_build(&dir, &file);
    assert!(built.status.success(), "{}", text(&built).1);
    let run = |arg: &[&str]| {
        Command::new(dir.join("stackobj"))
            .args(arg)
            .env("HEX_STATS", "1")
            .env("HEX_LEAK_CHECK", "1")
            .output()
            .unwrap()
    };
    let (plain, panicked, deep) = (run(&[]), run(&["panic"]), run(&["deep"]));
    let _ = std::fs::remove_dir_all(&dir);
    let total = "336345000\n";
    let (stdout, stderr) = text(&plain);
    assert!(plain.status.success(), "{stderr}");
    assert_eq!(stdout, format!("{total}9\n"));
    let counts: std::collections::HashMap<&str, u64> = stderr
        .trim()
        .trim_start_matches("hex stats: ")
        .split(' ')
        .filter_map(|pair| pair.split_once('='))
        .map(|(k, v)| (k, v.parse().unwrap()))
        .collect();
    assert!(counts["allocated"] < 4100, "{stderr}");
    assert_eq!(counts["freed"], counts["allocated"], "{stderr}");
    let (stdout, stderr) = text(&panicked);
    assert_eq!(panicked.status.code(), Some(101));
    assert_eq!(stdout, total);
    assert!(
        short_paths(&stderr).starts_with("panic: bad item 7\n  at stackobj.hex:23:15\nhex stats: "),
        "{stderr}"
    );
    assert!(!stderr.contains("leak"), "{stderr}");
    let (stdout, stderr) = text(&deep);
    assert_eq!(deep.status.code(), Some(101));
    assert_eq!(stdout, total);
    assert!(
        stderr.starts_with("panic: stack overflow\nhex stats: "),
        "{stderr}"
    );
    assert!(!stderr.contains("leak"), "{stderr}");
}

#[test]
fn values_no_other_task_holds_change_in_place() {
    // T85: an array received from a channel, and one a task captured that
    // nothing else holds, are shared but have one reference: the task that
    // holds it changes it in place instead of copying it, and it stops
    // being shared. One the scope's own task still reads is copied, so that
    // task sees no change. Without T85 the program allocates 534 objects.
    let source = "pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
                  let (tx, rx) = Channel.bounded(4)\n  \
                  let total = Shared.make(0)\n  \
                  Task.scope(s => {\n    \
                  s->Task.spawn(() => for i in 1 to 100 { tx->Channel.send(Array.make(1000, i)) })\n    \
                  s->Task.spawn(() => for got in rx {\n      \
                  let mut a = got\n      \
                  for j in 0 to 999 { a[j] = a->Array.unsafeGet(j) + 1 }\n      \
                  let _ = total->Shared.update(t => t + a->Array.unsafeGet(0) + a->Array.unsafeGet(999))\n    \
                  })\n  \
                  })\n  \
                  let kept = Array.make(1000, 5)\n  \
                  let mut big = Array.make(1000, 1)\n  \
                  big[1] = 2\n  \
                  let seen = Task.scope(s => {\n    \
                  s->Task.spawn(() => {\n      \
                  let mut b = big\n      \
                  b[0] = 7\n      \
                  Console.log(b->Array.unsafeGet(0) + b->Array.unsafeGet(1))\n    \
                  })\n    \
                  s->Task.spawn(() => {\n      \
                  let mut k = kept\n      \
                  k[0] = 9\n      \
                  Console.log(k->Array.unsafeGet(0) * 10)\n    \
                  })\n    \
                  kept->Array.unsafeGet(0)\n  \
                  })\n  \
                  Console.log((total->Shared.get, seen))\n  \
                  Ok()\n}\n";
    let dir = workdir("alone");
    let file = dir.join("alone.hex");
    std::fs::write(&file, source).unwrap();
    let built = hex_build(&dir, &file);
    assert!(built.status.success(), "{}", text(&built).1);
    let output = Command::new(dir.join("alone"))
        .env("HEX_STATS", "1")
        .env("HEX_LEAK_CHECK", "1")
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    let (stdout, stderr) = text(&output);
    assert!(output.status.success(), "{stderr}");
    let mut lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.pop(), Some("(10300, 5)"));
    lines.sort();
    assert_eq!(lines, ["9", "90"]);
    let counts: std::collections::HashMap<&str, u64> = stderr
        .trim()
        .trim_start_matches("hex stats: ")
        .split(' ')
        .filter_map(|pair| pair.split_once('='))
        .map(|(k, v)| (k, v.parse().unwrap()))
        .collect();
    // The hundred arrays received and `big`, at least.
    assert!(counts["unshared"] >= 101, "{stderr}");
    assert!(counts["allocated"] < 480, "{stderr}");
    assert_eq!(counts["freed"], counts["allocated"], "{stderr}");
}

#[test]
fn dead_nodes_are_rebuilt_in_place() {
    // T84: inserting into a tree nothing else holds rebuilds the path in
    // the memory of the nodes it replaces, and so does `map`; mapping a
    // tree still held elsewhere builds a new one. Without reuse the
    // program allocates 20871 objects. A panic while a node's memory is
    // held for a constructor releases it, so the leak check finds nothing.
    let source = "type rec tree = Leaf | Node(tree, int, tree)\n\
                  let rec insert = (t: tree, x: int): tree =>\n  switch t {\n  \
                  | Leaf => Node(Leaf, x, Leaf)\n  \
                  | Node(l, v, r) =>\n    \
                  if x < v { Node(insert(l, x), v, r) } else if x > v { Node(l, v, insert(r, x)) } else { t }\n  }\n\
                  let rec map = (t: tree, f: int => int): tree =>\n  switch t {\n  \
                  | Leaf => Leaf\n  \
                  | Node(l, v, r) => Node(map(l, f), f(v), map(r, f))\n  }\n\
                  let rec sum = (t: tree): int =>\n  switch t {\n  | Leaf => 0\n  | Node(l, v, r) => sum(l) + v + sum(r)\n  }\n\
                  pub let main = (args: array<string>): result<unit, Error.t> => {\n  \
                  let mut t = Leaf\n  \
                  for i in 0 to 999 { t = insert(t, (i * 7919) % 1000) }\n  \
                  if args->Array.length > 0 {\n    \
                  let _ = map(t, x => if x == 500 { panic(\"boom\") } else { x })\n  \
                  }\n  \
                  let kept = t\n  \
                  let doubled = map(t, x => x * 2)\n  \
                  let shifted = map(doubled, x => x + 1)\n  \
                  Console.log(`${sum(kept)} ${sum(shifted)}`)\n  \
                  Ok()\n}\n";
    let dir = workdir("reuse");
    let file = dir.join("reuse.hex");
    std::fs::write(&file, source).unwrap();
    let built = hex_build(&dir, &file);
    assert!(built.status.success(), "{}", text(&built).1);
    let output = Command::new(dir.join("reuse"))
        .env("HEX_STATS", "1")
        .env("HEX_LEAK_CHECK", "1")
        .output()
        .unwrap();
    let panicked = Command::new(dir.join("reuse"))
        .arg("panic")
        .env("HEX_LEAK_CHECK", "1")
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    let (stdout, stderr) = text(&output);
    assert!(output.status.success(), "{stderr}");
    assert_eq!(stdout, "499500 1000000\n");
    let counts: std::collections::HashMap<&str, u64> = stderr
        .trim()
        .trim_start_matches("hex stats: ")
        .split(' ')
        .filter_map(|pair| pair.split_once('='))
        .map(|(k, v)| (k, v.parse().unwrap()))
        .collect();
    assert!(counts["allocated"] < 7000, "{stderr}");
    assert_eq!(counts["freed"], counts["allocated"], "{stderr}");
    let (stdout, stderr) = text(&panicked);
    assert_eq!(panicked.status.code(), Some(101), "{stderr}");
    assert_eq!(stdout, "");
    assert_eq!(short_paths(&stderr), "panic: boom\n  at reuse.hex:22:39\n");
}

#[test]
fn borrowed_parameters_count_nothing() {
    // T82: functions that only read their tree or chain borrow it, the
    // fields `switch` binds too, so walking them counts nothing: the only
    // `dec` frees each object once. The chain is walked by mutual tail
    // calls a million deep, which must stay tail calls (§5).
    let source = "type rec tree = Leaf | Node(tree, tree)\n\
                  type rec chain = End | Link(int, chain)\n\
                  let rec make = (d: int): tree => if d == 0 { Leaf } else { Node(make(d - 1), make(d - 1)) }\n\
                  let rec size = (t: tree): int => switch t { | Leaf => 0 | Node(l, r) => 1 + size(l) + size(r) }\n\
                  let rec build = (n: int, acc: chain): chain => if n == 0 { acc } else { build(n - 1, Link(n, acc)) }\n\
                  let rec evens = (c: chain, n: int): int => switch c { | End => n | Link(_, rest) => odds(rest, n + 1) }\n\
                  and odds = (c: chain, n: int): int => switch c { | End => n | Link(_, rest) => evens(rest, n) }\n\
                  pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
                  let t = make(10)\n  \
                  let c = build(1000000, End)\n  \
                  Console.log(size(t) + size(t))\n  \
                  Console.log(evens(c, 0))\n  \
                  Ok()\n}\n";
    let dir = workdir("borrowed");
    let file = dir.join("borrowed.hex");
    std::fs::write(&file, source).unwrap();
    let built = hex_build(&dir, &file);
    assert!(built.status.success(), "{}", text(&built).1);
    let output = Command::new(dir.join("borrowed"))
        .env("HEX_STATS", "1")
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    let (stdout, stderr) = text(&output);
    assert_eq!(stdout, "2046\n500000\n");
    let counts: std::collections::HashMap<&str, u64> = stderr
        .trim()
        .trim_start_matches("hex stats: ")
        .split(' ')
        .filter_map(|pair| pair.split_once('='))
        .map(|(k, v)| (k, v.parse().unwrap()))
        .collect();
    assert_eq!(counts["inc"], 0, "{stderr}");
    assert_eq!(counts["dec"], counts["allocated"], "{stderr}");
    assert_eq!(counts["freed"], counts["allocated"], "{stderr}");
}

#[test]
fn hex_stats_counts_allocations_and_counts() {
    // T80: `HEX_STATS=1` prints what the program allocated and how often
    // counts changed, the same on every run, on any number of workers.
    let source = "type rec tree = Leaf | Node(tree, tree)\n\
                  let rec make = (d: int): tree => if d == 0 { Node(Leaf, Leaf) } else { Node(make(d - 1), make(d - 1)) }\n\
                  let rec size = (t: tree): int => switch t { | Leaf => 0 | Node(l, r) => 1 + size(l) + size(r) }\n\
                  pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
                  Console.log(size(make(4)))\n  \
                  let s = Shared.make([1, 2])\n  \
                  let _ = Task.both(() => s->Shared.get, () => s->Shared.get)\n  \
                  Ok()\n}\n";
    let dir = workdir("stats");
    let file = dir.join("stats.hex");
    std::fs::write(&file, source).unwrap();
    let built = hex_build(&dir, &file);
    assert!(built.status.success(), "{}", text(&built).1);
    let mut lines = Vec::new();
    for workers in ["1", "4", "1"] {
        let output = Command::new(dir.join("stats"))
            .env("HEX_STATS", "1")
            .env("HEX_WORKERS", workers)
            .output()
            .unwrap();
        let (stdout, stderr) = text(&output);
        assert_eq!(stdout, "31\n");
        lines.push(stderr);
    }
    let quiet = Command::new(dir.join("stats")).output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(lines.iter().all(|l| *l == lines[0]), "{lines:?}");
    let line = &lines[0];
    assert!(line.starts_with("hex stats: allocated="), "{line}");
    let counts: std::collections::HashMap<&str, u64> = line
        .trim()
        .trim_start_matches("hex stats: ")
        .split(' ')
        .filter_map(|pair| pair.split_once('='))
        .map(|(k, v)| (k, v.parse().unwrap()))
        .collect();
    assert_eq!(counts["allocated"], counts["freed"]);
    assert!(counts["allocated"] >= 31, "{line}");
    assert!(counts["atomic_inc"] > 0 && counts["shared"] > 0, "{line}");
    assert_eq!(text(&quiet).1, "", "nothing without HEX_STATS");
}

#[test]
fn bytes_share_slice_and_compare() {
    // T117: `Bytes` is its own buffer. Show is lowercase hex. A slice
    // shares it, `push` copies on the first write when another name still
    // holds the buffer (T118), and Eq, Ord and Hash follow the bytes.
    let run = run(
        "bytebuf",
        r#"pub let main = (_args: array<string>): result<unit, Error.t> => {
  let hi = Bytes.fromString("hi")
  Console.log(hi)
  Console.log(hi->Bytes.length())
  Console.log(hi->Bytes.get(1))
  Console.log(hi->Bytes.get(2))
  let part = hi->Bytes.slice(1, 2)
  Console.log(part)
  Console.log(part == Bytes.fromString("i"))
  Console.log(hi->Bytes.slice(2, 2)->Bytes.length())
  let joined = Bytes.concat([hi, part])
  Console.log(joined)
  Console.log(joined->Bytes.toString())
  Console.log(Bytes.fromArray([255u8])->Bytes.toString())
  let mut buf = Bytes.withCapacity(1)
  buf->Bytes.push(65)
  let saved = buf
  buf->Bytes.push(66)
  buf->Bytes.append(part)
  Console.log(`${saved} ${buf}`)
  let mut map = Map.make()
  map->Map.set(hi, 1)
  map->Map.set(Bytes.fromString("hi"), 2)
  Console.log(map->Map.get(Bytes.fromString("hi")))
  Console.log(Bytes.fromArray([1u8, 2u8])->Bytes.toArray())
  Console.log(`${Bytes.fromString("a") < Bytes.fromString("b")} ${Bytes.fromString("a") < Bytes.fromString("ab")} ${compare(Bytes.fromString("b"), Bytes.fromString("a"))}`)
  Ok()
}
"#,
        &[],
    );
    assert_eq!(run.stderr, "", "{}", run.stderr);
    assert_eq!(
        run.stdout,
        "\
6869
2
Some(105)
None
69
true
0
686969
Ok(\"hii\")
Error(\"invalid UTF-8 at byte 0\")
41 414269
Some(2)
[1, 2]
true true 1
"
    );
    assert_eq!(run.status, 0);
}

#[test]
fn bytes_like_node_buffer() {
    // T118 (D94): `slice` and `at` read indexes as JS does, binary numbers
    // at an offset, base64 and hex with the names of `Uint8Array`, and
    // UTF-16LE and Latin-1 as Node's `Buffer` stores them.
    let run = run(
        "nodebuffer",
        r#"pub let main = (_args: array<string>): result<unit, Error.t> => {
  let hi = Bytes.fromString("hello")
  Console.log(hi->Bytes.slice(-3, 100)->Bytes.toString())
  Console.log(hi->Bytes.slice(3, 1)->Bytes.length())
  Console.log(`${hi->Bytes.at(-1)} ${hi->Bytes.at(5)}`)
  Console.log(Bytes.concat([hi, Bytes.fromString(" "), Bytes.fromString("world")])->Bytes.toString())
  Console.log(Bytes.concat([])->Bytes.length())
  Console.log(`${hi->Bytes.indexOf(Bytes.fromString("ll"))} ${hi->Bytes.indexOf(Bytes.fromString("x"))} ${hi->Bytes.includes(Bytes.fromString("lo"))}`)
  let mut b = Bytes.alloc(8)
  let zero = b
  b->Bytes.writeUInt32BE(0, 0xdeadbeef)
  b->Bytes.writeInt16LE(4, -2)
  b->Bytes.writeUInt8(6, 255)
  b->Bytes.writeInt8(7, -1)
  b->Bytes.push(7)
  Console.log(`${zero} ${b}`)
  Console.log(`${b->Bytes.readUInt32BE(0)} ${b->Bytes.readUInt32LE(0)} ${b->Bytes.readInt32BE(0)}`)
  Console.log(`${b->Bytes.readInt16LE(4)} ${b->Bytes.readUInt16LE(4)} ${b->Bytes.readUInt16BE(4)} ${b->Bytes.readInt16BE(4)}`)
  Console.log(`${b->Bytes.readUInt8(6)} ${b->Bytes.readInt8(7)} ${b->Bytes.readUInt32BE(6)} ${b->Bytes.readUInt8(-1)}`)
  let mut w = Bytes.alloc(16)
  w->Bytes.writeUInt64BE(0, 18446744073709551615u64)
  w->Bytes.writeInt64LE(8, -5)
  w->Bytes.writeUInt64LE(8, 258u64)
  Console.log(`${w->Bytes.readUInt64BE(0)} ${w->Bytes.readInt64BE(0)} ${w->Bytes.readUInt64LE(8)} ${w->Bytes.readInt64LE(9)}`)
  Console.log(Bytes.fromString("foobar")->Bytes.toBase64())
  Console.log(Bytes.fromString("fo")->Bytes.toBase64(~omitPadding=true))
  Console.log(Bytes.fromArray([251u8, 255u8])->Bytes.toBase64(~alphabet=Bytes.Base64Url))
  Console.log(Bytes.fromBase64(" Zm9v\nYmE=")->Result.map(x => x->Bytes.toString()))
  Console.log(Bytes.fromBase64("-_8", ~alphabet=Bytes.Base64Url))
  Console.log(`${Bytes.fromBase64("Zm9v!")} ${Bytes.fromBase64("Zm9vY")} ${Bytes.fromBase64("-_8")}`)
  Console.log(`${Bytes.fromHex("00ffAB")} ${Bytes.fromString("hi")->Bytes.toHex()} ${Bytes.fromHex("abc")} ${Bytes.fromHex("0x")}`)
  let u = Bytes.fromString("h\u{e9}llo \u{1F600}", ~encoding=Bytes.Utf16le)
  Console.log(`${u->Bytes.length()} ${u->Bytes.toString(~encoding=Bytes.Utf16le)}`)
  Console.log(Bytes.fromString("\u{e9}\u{20ac}", ~encoding=Bytes.Latin1))
  Console.log(Bytes.fromArray([233u8])->Bytes.toString(~encoding=Bytes.Latin1))
  Console.log(Bytes.fromArray([0u8, 216u8])->Bytes.toString(~encoding=Bytes.Utf16le))
  Console.log(Bytes.fromArray([65u8])->Bytes.toString(~encoding=Bytes.Utf16le))
  Ok()
}
"#,
        &[],
    );
    assert_eq!(run.stderr, "", "{}", run.stderr);
    assert_eq!(
        run.stdout,
        "\
Ok(\"llo\")
0
Some(111) None
Ok(\"hello world\")
0
Some(2) None true
0000000000000000 deadbeeffeffffff07
Some(3735928559) Some(4022250974) Some(-559038737)
Some(-2) Some(65534) Some(65279) Some(-257)
Some(255) Some(-1) None None
Some(18446744073709551615) Some(-1) Some(258) None
Zm9vYmFy
Zm8
-_8=
Ok(Ok(\"fooba\"))
Ok(fbff)
Error(InvalidCharacter(4)) Error(InvalidLength(5)) Error(InvalidCharacter(0))
Ok(00ffab) 6869 Error(InvalidLength(3)) Error(InvalidCharacter(1))
16 Ok(\"h\u{e9}llo \u{1F600}\")
e9ac
Ok(\"\u{e9}\")
Error(\"invalid UTF-16 at byte 0\")
Error(\"invalid UTF-16 at byte 0\")
"
    );
    assert_eq!(run.status, 0);
}

#[test]
fn bytes_check_writes_and_sizes() {
    panics(
        "bytes_push",
        "  let mut b = Bytes.withCapacity(0)\n  b->Bytes.push(256)",
        "byte 256 is outside 0 to 255",
        3,
    );
    panics(
        "bytes_offset",
        "  let mut b = Bytes.alloc(2)\n  b->Bytes.writeUInt16BE(1, 5)",
        "cannot write 2 bytes at offset 1 of bytes of length 2",
        3,
    );
    panics(
        "bytes_value",
        "  let mut b = Bytes.alloc(2)\n  b->Bytes.writeUInt8(0, 256)",
        "value 256 is outside 0 to 255",
        3,
    );
    panics(
        "bytes_signed",
        "  let mut b = Bytes.alloc(2)\n  b->Bytes.writeInt16LE(0, 40000)",
        "value 40000 is outside -32768 to 32767",
        3,
    );
}

#[test]
fn net_dns_and_dgram_like_node() {
    // T119 (D94): a TCP echo through `Net.listen`, `accept` and `connect`,
    // errors with Node's codes, `Dns.lookup`, UDP through `Dgram`, a read
    // that times out, and a read that a `Task.timeout` cancels. Nothing
    // leaves this machine.
    let run = run(
        "netnode",
        r#"let echo = (conn: Net.socket): result<unit, Net.netError> => {
  let mut going = true
  while going {
    switch conn->Net.Socket.read? {
    | Some(data) => conn->Net.Socket.write(data)?
    | None => going = false
    }
  }
  conn->Net.Socket.end
  Ok()
}

let serveOne = (server: Net.server): result<unit, Net.netError> => {
  let conn = server->Net.Server.accept?
  echo(conn)
}

let client = (port: int): result<unit, Error.t> => {
  let conn = Net.connect(~host="127.0.0.1", ~port, ~timeout=Duration.seconds(5))?
  conn->Net.Socket.setNoDelay(true)
  conn->Net.Socket.setKeepAlive(true, ~initialDelay=Duration.seconds(30))
  let remote = conn->Net.Socket.remoteAddress
  let local = conn->Net.Socket.localAddress
  Console.log(`${remote.address} ${remote.port == port} ${local.address} ${local.family}`)
  conn->Net.Socket.write(Bytes.fromString("hello "))?
  conn->Net.Socket.write(Bytes.fromString("world"))?
  conn->Net.Socket.end
  let mut got = Bytes.alloc(0)
  let mut going = true
  while going {
    switch conn->Net.Socket.read? {
    | Some(part) => got->Bytes.append(part)
    | None => going = false
    }
  }
  Console.log(got->Bytes.toString?)
  Ok()
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let server = Net.listen(~port=0, ~host="127.0.0.1")?
  let at = server->Net.Server.address
  Console.log(`${at.address} ${at.family} ${at.port > 0}`)
  Task.scope(s => {
    s->Task.spawn(() =>
      switch serveOne(server) {
      | Ok() => ()
      | Error(e) => Console.log(`server ${e}`)
      }
    )
    client(at.port)
  })?
  switch Net.listen(~port=at.port, ~host="127.0.0.1") {
  | Ok(_) => Console.log("listened twice")
  | Error(e) => Console.log(`${Net.code(e)} ${Net.message(e) == `listen EADDRINUSE 127.0.0.1:${at.port}`}`)
  }
  let free = Net.listen(~port=0, ~host="127.0.0.1")?->Net.Server.address
  switch Net.connect(~host="127.0.0.1", ~port=free.port) {
  | Ok(_) => Console.log("connected to nothing")
  | Error(Net.ConnectionRefused(m)) => Console.log(m == `connect ECONNREFUSED 127.0.0.1:${free.port}`)
  | Error(e) => Console.log(`other ${e}`)
  }
  let local = Dns.lookup("localhost")?
  Console.log(local.family == 4 || local.family == 6)
  Console.log(Dns.lookupAll("127.0.0.1")?)
  switch Dns.lookup("no such host") {
  | Ok(_) => Console.log("found")
  | Error(e) => Console.log(`${Net.code(e)} ${e}`)
  }
  let a = Dgram.createSocket(Dgram.Udp4)
  a->Dgram.bind(~port=0, ~address="127.0.0.1")?
  let b = Dgram.createSocket(Dgram.Udp4)
  Console.log(b->Dgram.address.port)
  b->Dgram.send(Bytes.fromString("ping"), ~port=a->Dgram.address.port, ~address="127.0.0.1")?
  let (msg, from) = a->Dgram.receive?
  Console.log(`${msg->Bytes.toString?} ${from.address} ${from.family} ${from.size} ${from.port == b->Dgram.address.port}`)
  switch a->Dgram.bind(~port=0) {
  | Ok() => Console.log("bound twice")
  | Error(e) => Console.log(Net.code(e))
  }
  let quiet = Net.listen(~port=0, ~host="127.0.0.1")?
  let port = quiet->Net.Server.address.port
  let slow = Net.connect(~host="127.0.0.1", ~port)?
  slow->Net.Socket.setTimeout(Duration.milliseconds(50))
  switch slow->Net.Socket.read {
  | Error(Net.TimedOut(m)) => Console.log(m)
  | _ => Console.log("read something")
  }
  let waiting = Net.connect(~host="127.0.0.1", ~port)?
  Console.log(Task.timeout(~ms=50, () => waiting->Net.Socket.read))
  // A server closes when its last reference goes: these two were open
  // until here.
  Console.log(server->Net.Server.address.port == at.port && quiet->Net.Server.address.port == port)
  Ok()
}
"#,
        &[],
    );
    assert_eq!(run.stderr, "", "{}", run.stderr);
    assert_eq!(
        run.stdout,
        "\
127.0.0.1 4 true
127.0.0.1 true 127.0.0.1 4
hello world
EADDRINUSE true
true
true
[{address: \"127.0.0.1\", family: 4}]
ENOTFOUND getaddrinfo ENOTFOUND no such host
0
ping 127.0.0.1 4 4 true
ERR_SOCKET_ALREADY_BOUND
read ETIMEDOUT 127.0.0.1:PORT
Error(Timeout)
true
"
        .replace("PORT", &port_of(&run.stdout))
    );
    assert_eq!(run.status, 0);
}

/// The port in the `read ETIMEDOUT` line, which the test cannot know.
fn port_of(stdout: &str) -> String {
    stdout
        .lines()
        .find_map(|l| l.strip_prefix("read ETIMEDOUT 127.0.0.1:"))
        .unwrap_or("")
        .to_string()
}

#[test]
fn net_serve_runs_a_task_per_connection() {
    // T119: `Net.serve` runs the handler for each connection on a task of
    // its own, logs an `Error` it gives, and stops on SIGTERM.
    let served = Served::start(
        "netserve",
        r#"let shout = (conn: Net.socket): result<unit, string> => {
  let mut got = Bytes.alloc(0)
  let mut going = true
  while going {
    switch conn->Net.Socket.read {
    | Ok(Some(part)) => got->Bytes.append(part)
    | Ok(None) => going = false
    | Error(e) => return Error(Net.message(e))
    }
  }
  let text = got->Bytes.toString->Result.getOr("")
  if text == "fail" {
    return Error("asked to fail")
  }
  let _ = conn->Net.Socket.write(Bytes.fromString(text->String.toUpperCase))
  Ok()
}

pub let main = (args: array<string>): result<unit, Error.t> => {
  let port = args->Array.at(0)->Option.flatMap(p => Int.parse(p))->Option.getOr(0)
  Console.log("listening")
  Net.serve(shout, ~port)?
  Console.log("stopped")
  Ok()
}
"#,
    );
    let talk = |message: &str| {
        use std::io::{Read, Write};
        let mut stream = std::net::TcpStream::connect(("127.0.0.1", served.port)).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        stream.write_all(message.as_bytes()).unwrap();
        stream.shutdown(std::net::Shutdown::Write).unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
        answer
    };
    let answers: Vec<String> = std::thread::scope(|s| {
        let handles: Vec<_> = ["one", "two", "three"]
            .iter()
            .map(|m| s.spawn(move || talk(m)))
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });
    assert_eq!(answers, ["ONE", "TWO", "THREE"]);
    assert_eq!(talk("fail"), "");
    let run = served.stop();
    assert_eq!(run.stdout, "listening\nstopped\n");
    assert!(
        run.stderr.contains("connection failed") && run.stderr.contains("asked to fail"),
        "{}",
        run.stderr
    );
    assert_eq!(run.status, 0, "{}", run.stderr);
}

#[test]
fn url_like_whatwg() {
    // T120 (D94): `Url.parse` as WHATWG's `URL`: special and other
    // schemes, IPv4 and IPv6 hosts, Punycode, percent-encoding, `.` and
    // `..`, and RFC 3986's relative examples; then the setters,
    // `SearchParams`, and JS's `encodeURIComponent` and friends. The
    // expected text is what Node 24 prints for the same calls.
    let run = run(
        "urlwhatwg",
        r##"let show = (u: Url.t): string => {
  let port = switch u->Url.port { | Some(p) => `${p}` | None => "" }
  [u->Url.href, u->Url.protocol, u->Url.username, u->Url.password, u->Url.host, u->Url.hostname, port, u->Url.pathname, u->Url.search, u->Url.hash, u->Url.origin]->Array.join(" | ")
}

let line = (r: result<Url.t, Url.urlError>): string =>
  switch r {
  | Ok(u) => show(u)
  | Error(_) => "invalid"
  }

let shown = (r: result<string, Url.urlError>): string =>
  switch r {
  | Ok(t) => t
  | Error(_) => "URIError"
  }

let cases = [
  "https://example.com",
  "HTTPS://User:Pa ss@EXAMPLE.com:443/a/./b/../c?x=1 2&y='#frag ment",
  "http://example.com:8080/path/to/file.html?q=a+b#top",
  "http://[::1]:3000/x",
  "http://[2001:DB8:0:0:0:0:0:1]/",
  "http://[::ffff:192.168.1.1]/",
  "http://192.168.0.257/",
  "http://0x7f.1/",
  "http://127.1/",
  "http://2130706433/",
  "http://例え.テスト/パス",
  "http://bücher.de/",
  "http://a/b/c/../../../../d",
  "http://a/%2e%2E/b/%2e/c",
  "http://example.com/a b/{c}^`",
  "mailto:Joe@Example.COM",
  "foo://host/path?q#f",
  "foo://user@host:99/p",
  "foo:/a/../b",
  "file:///etc/passwd",
  "file://localhost/x",
  "file:foo",
  "ws://a:80/",
  "wss://a:443/x",
  "ftp://a:21/",
  "http://a:65536/",
  "http://a b/",
  "http://",
  "http:/x/y",
  "http:\\\\x\\y",
  "//no/scheme",
  "not a url",
  "http://user@/x",
  "data:text/plain,hi",
  "http://a/?%41",
  "http://a/#%41 b",
  "http://[1:2:3:4:5:6:7::]/",
  "http://[::1:2:3:4:5:6:7]/",
  "http://[0:0:1:0:0:0:0:1]/",
  "http://[1:0:0:2:0:0:0:3]/",
  "http://[::1.2.3.4]/",
  "http://[g::1]/",
  "  http://trim.me/  ",
  "http://ta\tb/x",
]

let relative = [
  ("g", "http://a/b/c/d;p?q"),
  ("./g", "http://a/b/c/d;p?q"),
  ("g/", "http://a/b/c/d;p?q"),
  ("/g", "http://a/b/c/d;p?q"),
  ("//g", "http://a/b/c/d;p?q"),
  ("?y", "http://a/b/c/d;p?q"),
  ("g?y", "http://a/b/c/d;p?q"),
  ("#s", "http://a/b/c/d;p?q"),
  ("g#s", "http://a/b/c/d;p?q"),
  ("", "http://a/b/c/d;p?q"),
  (".", "http://a/b/c/d;p?q"),
  ("..", "http://a/b/c/d;p?q"),
  ("../g", "http://a/b/c/d;p?q"),
  ("../../../../g", "http://a/b/c/d;p?q"),
  ("http:g", "http://a/b/c/d;p?q"),
  ("#x", "mailto:a@b"),
  ("x", "mailto:a@b"),
  ("/x", "file:///a/b"),
]

pub let main = (_args: array<string>): result<unit, Error.t> => {
  for c in cases {
    Console.log(line(Url.parse(c)))
  }
  for (input, base) in relative {
    Console.log(line(Url.parse(input, ~base)))
  }
  let mut u = Url.parse("https://user:pw@example.com:8443/a/b?x=1#h")?
  u->Url.setPathname("/c/./d/../e f")
  Console.log(u->Url.href)
  u->Url.setSearch("?q=a b&r='")
  Console.log(u->Url.href)
  u->Url.setSearch("")
  Console.log(u->Url.href)
  u->Url.setHash("top x")
  Console.log(u->Url.href)
  u->Url.setHash("")
  Console.log(u->Url.href)
  u->Url.setPort(Some(443))
  Console.log(u->Url.href)
  u->Url.setPort(Some(99999))
  Console.log(u->Url.href)
  u->Url.setPort(Some(8080))
  Console.log(u->Url.href)
  u->Url.setHostname("EXAMPLE.org")
  Console.log(u->Url.href)
  u->Url.setHost("other.net:9090")
  Console.log(u->Url.href)
  u->Url.setUsername("a b")
  u->Url.setPassword("p@ss")
  Console.log(u->Url.href)
  u->Url.setProtocol("http")
  Console.log(u->Url.href)
  u->Url.setProtocol("foo")
  Console.log(u->Url.href)
  u->Url.setPort(None)
  Console.log(u->Url.href)
  let mut p = Url.SearchParams.fromString("?a=1&b=2&a=3&c=x+y%20z&d")
  let get = (name: string): string => switch p->Url.SearchParams.get(name) { | Some(v) => v | None => "null" }
  Console.log(`${get("a")} ${get("zz")} ${p->Url.SearchParams.getAll("a")->Array.join(",")} ${p->Url.SearchParams.has("d")} ${p->Url.SearchParams.size} ${p->Url.SearchParams.toString}`)
  p->Url.SearchParams.append("e", "\u{e9} &=")
  p->Url.SearchParams.set("a", "9")
  p->Url.SearchParams.delete("b")
  Console.log(p->Url.SearchParams.toString)
  p->Url.SearchParams.sort
  Console.log(p->Url.SearchParams.toString)
  Console.log(`${p->Url.SearchParams.keys->Array.join(",")} ${p->Url.SearchParams.values->Array.join(",")}`)
  let mut v = Url.parse("http://h/p?x=1")?
  let mut q = v->Url.searchParams
  q->Url.SearchParams.append("y", "2 3")
  v->Url.setSearchParams(q)
  Console.log(v->Url.href)
  Console.log(`${Url.encodeURIComponent("a b&c=d/\u{e9}?#'()*!~")} ${Url.encodeURI("http://h/a b?c=d&e=\u{e9}#f")}`)
  Console.log(`${shown(Url.decodeURIComponent("a%20b%26%C3%A9"))} ${shown(Url.decodeURI("a%20b%26%2F%23"))}`)
  for t in ["%", "%zz", "%C3"] {
    Console.log(switch Url.decodeURIComponent(t) { | Ok(_) => "ok" | Error(_) => "URIError" })
  }
  Console.log(`${Url.canParse("http://x")} ${Url.canParse("nope")} ${Url.canParse("/a", ~base="http://h")}`)
    Ok()
}
"##,
        &[],
    );
    assert_eq!(run.stderr, "", "{}", run.stderr);
    assert_eq!(
        run.stdout,
        r##"https://example.com/ | https: |  |  | example.com | example.com |  | / |  |  | https://example.com
https://User:Pa%20ss@example.com/a/c?x=1%202&y=%27#frag%20ment | https: | User | Pa%20ss | example.com | example.com |  | /a/c | ?x=1%202&y=%27 | #frag%20ment | https://example.com
http://example.com:8080/path/to/file.html?q=a+b#top | http: |  |  | example.com:8080 | example.com | 8080 | /path/to/file.html | ?q=a+b | #top | http://example.com:8080
http://[::1]:3000/x | http: |  |  | [::1]:3000 | [::1] | 3000 | /x |  |  | http://[::1]:3000
http://[2001:db8::1]/ | http: |  |  | [2001:db8::1] | [2001:db8::1] |  | / |  |  | http://[2001:db8::1]
http://[::ffff:c0a8:101]/ | http: |  |  | [::ffff:c0a8:101] | [::ffff:c0a8:101] |  | / |  |  | http://[::ffff:c0a8:101]
invalid
http://127.0.0.1/ | http: |  |  | 127.0.0.1 | 127.0.0.1 |  | / |  |  | http://127.0.0.1
http://127.0.0.1/ | http: |  |  | 127.0.0.1 | 127.0.0.1 |  | / |  |  | http://127.0.0.1
http://127.0.0.1/ | http: |  |  | 127.0.0.1 | 127.0.0.1 |  | / |  |  | http://127.0.0.1
http://xn--r8jz45g.xn--zckzah/%E3%83%91%E3%82%B9 | http: |  |  | xn--r8jz45g.xn--zckzah | xn--r8jz45g.xn--zckzah |  | /%E3%83%91%E3%82%B9 |  |  | http://xn--r8jz45g.xn--zckzah
http://xn--bcher-kva.de/ | http: |  |  | xn--bcher-kva.de | xn--bcher-kva.de |  | / |  |  | http://xn--bcher-kva.de
http://a/d | http: |  |  | a | a |  | /d |  |  | http://a
http://a/b/c | http: |  |  | a | a |  | /b/c |  |  | http://a
http://example.com/a%20b/%7Bc%7D%5E%60 | http: |  |  | example.com | example.com |  | /a%20b/%7Bc%7D%5E%60 |  |  | http://example.com
mailto:Joe@Example.COM | mailto: |  |  |  |  |  | Joe@Example.COM |  |  | null
foo://host/path?q#f | foo: |  |  | host | host |  | /path | ?q | #f | null
foo://user@host:99/p | foo: | user |  | host:99 | host | 99 | /p |  |  | null
foo:/b | foo: |  |  |  |  |  | /b |  |  | null
file:///etc/passwd | file: |  |  |  |  |  | /etc/passwd |  |  | null
file:///x | file: |  |  |  |  |  | /x |  |  | null
file:///foo | file: |  |  |  |  |  | /foo |  |  | null
ws://a/ | ws: |  |  | a | a |  | / |  |  | ws://a
wss://a/x | wss: |  |  | a | a |  | /x |  |  | wss://a
ftp://a/ | ftp: |  |  | a | a |  | / |  |  | ftp://a
invalid
invalid
invalid
http://x/y | http: |  |  | x | x |  | /y |  |  | http://x
http://x/y | http: |  |  | x | x |  | /y |  |  | http://x
invalid
invalid
invalid
data:text/plain,hi | data: |  |  |  |  |  | text/plain,hi |  |  | null
http://a/?%41 | http: |  |  | a | a |  | / | ?%41 |  | http://a
http://a/#%41%20b | http: |  |  | a | a |  | / |  | #%41%20b | http://a
http://[1:2:3:4:5:6:7:0]/ | http: |  |  | [1:2:3:4:5:6:7:0] | [1:2:3:4:5:6:7:0] |  | / |  |  | http://[1:2:3:4:5:6:7:0]
http://[0:1:2:3:4:5:6:7]/ | http: |  |  | [0:1:2:3:4:5:6:7] | [0:1:2:3:4:5:6:7] |  | / |  |  | http://[0:1:2:3:4:5:6:7]
http://[0:0:1::1]/ | http: |  |  | [0:0:1::1] | [0:0:1::1] |  | / |  |  | http://[0:0:1::1]
http://[1:0:0:2::3]/ | http: |  |  | [1:0:0:2::3] | [1:0:0:2::3] |  | / |  |  | http://[1:0:0:2::3]
http://[::102:304]/ | http: |  |  | [::102:304] | [::102:304] |  | / |  |  | http://[::102:304]
invalid
http://trim.me/ | http: |  |  | trim.me | trim.me |  | / |  |  | http://trim.me
http://tab/x | http: |  |  | tab | tab |  | /x |  |  | http://tab
http://a/b/c/g | http: |  |  | a | a |  | /b/c/g |  |  | http://a
http://a/b/c/g | http: |  |  | a | a |  | /b/c/g |  |  | http://a
http://a/b/c/g/ | http: |  |  | a | a |  | /b/c/g/ |  |  | http://a
http://a/g | http: |  |  | a | a |  | /g |  |  | http://a
http://g/ | http: |  |  | g | g |  | / |  |  | http://g
http://a/b/c/d;p?y | http: |  |  | a | a |  | /b/c/d;p | ?y |  | http://a
http://a/b/c/g?y | http: |  |  | a | a |  | /b/c/g | ?y |  | http://a
http://a/b/c/d;p?q#s | http: |  |  | a | a |  | /b/c/d;p | ?q | #s | http://a
http://a/b/c/g#s | http: |  |  | a | a |  | /b/c/g |  | #s | http://a
http://a/b/c/d;p?q | http: |  |  | a | a |  | /b/c/d;p | ?q |  | http://a
http://a/b/c/ | http: |  |  | a | a |  | /b/c/ |  |  | http://a
http://a/b/ | http: |  |  | a | a |  | /b/ |  |  | http://a
http://a/b/g | http: |  |  | a | a |  | /b/g |  |  | http://a
http://a/g | http: |  |  | a | a |  | /g |  |  | http://a
http://a/b/c/g | http: |  |  | a | a |  | /b/c/g |  |  | http://a
mailto:a@b#x | mailto: |  |  |  |  |  | a@b |  | #x | null
invalid
file:///x | file: |  |  |  |  |  | /x |  |  | null
https://user:pw@example.com:8443/c/e%20f?x=1#h
https://user:pw@example.com:8443/c/e%20f?q=a%20b&r=%27#h
https://user:pw@example.com:8443/c/e%20f#h
https://user:pw@example.com:8443/c/e%20f#top%20x
https://user:pw@example.com:8443/c/e%20f
https://user:pw@example.com/c/e%20f
https://user:pw@example.com/c/e%20f
https://user:pw@example.com:8080/c/e%20f
https://user:pw@example.org:8080/c/e%20f
https://user:pw@other.net:9090/c/e%20f
https://a%20b:p%40ss@other.net:9090/c/e%20f
http://a%20b:p%40ss@other.net:9090/c/e%20f
http://a%20b:p%40ss@other.net:9090/c/e%20f
http://a%20b:p%40ss@other.net/c/e%20f
1 null 1,3 true 5 a=1&b=2&a=3&c=x+y+z&d=
a=9&c=x+y+z&d=&e=%C3%A9+%26%3D
a=9&c=x+y+z&d=&e=%C3%A9+%26%3D
a,c,d,e 9,x y z,,é &=
http://h/p?x=1&y=2+3
a%20b%26c%3Dd%2F%C3%A9%3F%23'()*!~ http://h/a%20b?c=d&e=%C3%A9#f
a b&é a b%26%2F%23
URIError
URIError
URIError
true false true
"##
    );
    assert_eq!(run.status, 0);
}

#[test]
fn slicing_bytes_does_not_copy() {
    // Fifty slices of one 8000-byte buffer. A copy would add 8000 bytes
    // to the `bytes` count each time; a slice adds only its small object.
    let source = "pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
                  let raw = Array.make(8000, 7u8)\n  \
                  let big = Bytes.fromArray(raw)\n  \
                  let mut n = 0\n  \
                  let mut view = big\n  \
                  for _ in 1 to 50 {\n    \
                  view = view->Bytes.slice(0, Bytes.length(view))\n    \
                  n = n + view->Bytes.length()\n  \
                  }\n  \
                  Console.log(n)\n  \
                  Ok()\n}\n";
    let dir = workdir("bytesslice");
    let file = dir.join("bytesslice.hex");
    std::fs::write(&file, source).unwrap();
    let built = hex_build(&dir, &file);
    assert!(built.status.success(), "{}", text(&built).1);
    let output = Command::new(dir.join("bytesslice"))
        .env("HEX_STATS", "1")
        .env("HEX_LEAK_CHECK", "1")
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    let (stdout, stderr) = text(&output);
    assert!(output.status.success(), "{stderr}");
    assert_eq!(stdout, "400000\n");
    let line = stderr.lines().next().unwrap_or("");
    let counts: std::collections::HashMap<&str, u64> = line
        .trim()
        .trim_start_matches("hex stats: ")
        .split(' ')
        .filter_map(|pair| pair.split_once('='))
        .map(|(k, v)| (k, v.parse().unwrap()))
        .collect();
    assert!(
        counts["bytes"] < 100_000,
        "a slice copied the buffer: {stderr}"
    );
    assert_eq!(counts["freed"], counts["allocated"], "{stderr}");
}

#[test]
fn crypto_with_short_names() {
    // T121 (D85, D95, D96): hashes against NIST's examples, HMAC against
    // RFC 4231, PBKDF2 against RFC 7914, Ed25519 against RFC 8032; AES-GCM
    // refuses a changed byte, other additional data and another key;
    // `withSeed` repeats its values; keys never show their bytes.
    let run = run(
        "cryptoshort",
        r#"let text = (s: string): bytes => Bytes.fromString(s)
let hex = (s: string): bytes => Bytes.fromHex(s)->Result.getOr(Bytes.alloc(0))

let draw = (): string => {
  let k = Crypto.generateKey()
  let pair = Crypto.ed25519KeyPair()
  [
    Crypto.randomBytes(4)->Bytes.toHex,
    `${Crypto.randomInt(0, 1000)}`,
    Crypto.uuid(),
    k->Crypto.keyBytes->Bytes.toHex,
    pair.publicKey->Crypto.publicKeyBytes->Bytes.toHex,
    k->Crypto.seal(text("x"))->Bytes.toHex,
  ]->Array.join(" ")
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(Crypto.sha256(text("abc"))->Bytes.toHex)
  Console.log(Crypto.sha256(text("abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"))->Bytes.toHex)
  Console.log(Crypto.sha256(Bytes.alloc(0))->Bytes.toHex)
  Console.log(Crypto.sha512(text("abc"))->Bytes.toHex)
  Console.log(Crypto.hmacSha256(text("Jefe"), text("what do ya want for nothing?"))->Bytes.toHex)
  Console.log(Crypto.hmacSha512(text("Jefe"), text("what do ya want for nothing?"))->Bytes.toHex)
  Console.log(Crypto.pbkdf2Sha256(text("passwd"), text("salt"), ~iterations=1, ~length=64)->Bytes.toHex)
  Console.log(Crypto.pbkdf2Sha256(text("Password"), text("NaCl"), ~iterations=80000, ~length=64)->Bytes.toHex)

  let k = Crypto.generateKey()
  let sealed = k->Crypto.seal(text("attack at dawn"), ~additionalData=text("id=7"))
  Console.log(`${sealed->Bytes.length} ${k->Crypto.unseal(sealed, ~additionalData=text("id=7"))->Result.map(Bytes.toString(_))}`)
  let mut changed = sealed
  changed->Bytes.writeUInt8(20, (changed->Bytes.readUInt8(20)->Option.getOr(0) + 1) % 256)
  Console.log(`${k->Crypto.unseal(changed, ~additionalData=text("id=7"))}`)
  Console.log(`${k->Crypto.unseal(sealed)} ${Crypto.generateKey()->Crypto.unseal(sealed, ~additionalData=text("id=7"))}`)
  Console.log(`${k->Crypto.unseal(Bytes.alloc(3))}`)
  Console.log(`${Crypto.key(Bytes.alloc(16))} ${k}`)
  let again = Crypto.key(k->Crypto.keyBytes)?
  Console.log(again->Crypto.unseal(sealed, ~additionalData=text("id=7"))->Result.map(Bytes.toString(_)))

  let secret = Crypto.ed25519PrivateKey(hex("4ccd089b28ff96da9db6c346ec114e0f5b8a319f35aba624da8cf6ed4fb8a6fb"))?
  let public = Crypto.ed25519PublicKey(hex("3d4017c3e843895a92b70aa74d1b7ebc9c982ccf2ec4968cc0cd55f12af4660c"))?
  let signature = secret->Crypto.sign(hex("72"))
  Console.log(signature->Bytes.toHex)
  Console.log(`${public->Crypto.verify(hex("72"), signature)} ${public->Crypto.verify(hex("73"), signature)}`)
  let pair = Crypto.ed25519KeyPair()
  let mine = pair.privateKey->Crypto.sign(text("hello"))
  Console.log(`${pair.publicKey->Crypto.verify(text("hello"), mine)} ${public->Crypto.verify(text("hello"), mine)}`)
  Console.log(`${Crypto.ed25519PublicKey(Bytes.alloc(31))} ${pair.publicKey} ${pair.privateKey}`)
  Console.log(pair.privateKey->Crypto.privateKeyBytes->Bytes.length)

  Console.log(`${Crypto.equal(text("token"), text("token"))} ${Crypto.equal(text("token"), text("tokem"))} ${Crypto.equal(text("token"), text("toke"))}`)
  let ints = Array.fromInitializer(2000, _ => Crypto.randomInt(-2, 3))
  Console.log(`${ints->Array.every(n => n >= -2 && n < 3)} ${ints->Array.includes(-2)} ${ints->Array.includes(2)}`)
  let id = Crypto.uuid()
  Console.log(`${id->String.length} ${id->String.unsafeSlice(14, 15)} ${id != Crypto.uuid()}`)
  Console.log(Crypto.randomBytes(0)->Bytes.length)

  let first = Crypto.withSeed(42, draw)
  let second = Crypto.withSeed(42, () => Task.map([0], _ => draw())->Array.unsafeGet(0))
  let other = Crypto.withSeed(43, draw)
  Console.log(`${first == second} ${first != other} ${first != draw()}`)
  Ok()
}
"#,
        &[],
    );
    assert_eq!(run.stderr, "", "{}", run.stderr);
    assert_eq!(
        run.stdout,
        "\
ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad
248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1
e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855
ddaf35a193617abacc417349ae20413112e6fa4e89a97ea20a9eeee64b55d39a2192992a274fc1a836ba3c23a3feebbd454d4423643ce80e2a9ac94fa54ca49f
5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843
164b7a7bfcf819e2e395fbe73b56e0a387bd64222e831fd610270cd7ea2505549758bf75c05a994a6d034f65f8f0e6fdcaeab1a34d4a6b4b636e070a38bce737
55ac046e56e3089fec1691c22544b605f94185216dde0465e68b9d57c20dacbc49ca9cccf179b645991664b39d77ef317c71b845b1e30bd509112041d3a19783
4ddcd8f60b98be21830cee5ef22701f9641a4418d04c0414aeff08876b34ab56a1d425a1225833549adb841b51c9b3176a272bdebba1d078478f62b397f33c8d
42 Ok(Ok(\"attack at dawn\"))
Error(unable to authenticate data: the key, the additional data or the sealed bytes are wrong)
Error(unable to authenticate data: the key, the additional data or the sealed bytes are wrong) Error(unable to authenticate data: the key, the additional data or the sealed bytes are wrong)
Error(unable to authenticate data: the key, the additional data or the sealed bytes are wrong)
Error(an AES-256 key is 32 bytes, not 16) <AES-256 key>
Ok(Ok(\"attack at dawn\"))
92a009a9f0d4cab8720e820b5f642540a2b27b5416503f8fb3762223ebdb69da085ac1e43e15996e458f3613d0f11d8c387b2eaeb4302aeeb00d291612bb0c00
true false
true false
Error(an Ed25519 public key is 32 bytes, not 31) <Ed25519 public key> <Ed25519 private key>
32
true false false
true true true
36 4 true
0
true true true
"
    );
}

#[test]
fn crypto_checks_its_arguments() {
    // T121: a range Node refuses with a RangeError panics, with the values.
    for (name, call, message) in [
        (
            "cryptoint",
            "Crypto.randomInt(5, 5)",
            "max 5 must be greater than min 5",
        ),
        (
            "cryptosize",
            "Crypto.randomBytes(-1)",
            "size -1 must not be negative",
        ),
        (
            "cryptorounds",
            "Crypto.pbkdf2Sha256(Bytes.alloc(1), Bytes.alloc(1), ~iterations=0, ~length=32)",
            "iterations 0 must be from 1 to 4294967295",
        ),
    ] {
        let source = format!(
            "pub let main = (_args: array<string>): result<unit, Error.t> => {{\n  Console.log({call})\n  Ok()\n}}\n"
        );
        let run = run(name, &source, &[]);
        assert_eq!(run.status, 101, "{}", run.stderr);
        assert!(
            run.stderr.starts_with(&format!("panic: {message}\n")),
            "{}",
            run.stderr
        );
    }
}

/// The TLS server of the `Tls` tests: answers the first thing each
/// connection sends in uppercase, with the certificate `HEX_TLS_CERT` and
/// the chain `HEX_TLS_CA` from `HEX_TLS_DIR`.
const TLS_SERVER: &str = r#"let shout = (conn: Tls.socket): result<unit, Tls.tlsError> => {
  let got = conn->Tls.Socket.read?->Option.getOr(Bytes.alloc(0))
  let text = got->Bytes.toString->Result.getOr("")
  conn->Tls.Socket.write(Bytes.fromString(text->String.toUpperCase))?
  conn->Tls.Socket.end
  Ok()
}

pub let main = (args: array<string>): result<unit, Error.t> => {
  let port = args->Array.at(0)->Option.flatMap(p => Int.parse(p))->Option.getOr(0)
  let dir = Env.get("HEX_TLS_DIR")->Option.getOr(".")
  let file = (name: string): result<string, Error.t> => Fs.readText(`${dir}/${name}`)->Error.context(name)
  let key = file("server-key.pem")?
  let cert = file(Env.get("HEX_TLS_CERT")->Option.getOr("server.pem"))?
  let context = switch Env.get("HEX_TLS_CA") {
  | Some(ca) => Tls.createSecureContext(~key, ~cert, ~ca=file(ca)?)?
  | None => Tls.createSecureContext(~key, ~cert)?
  }
  Console.log("listening")
  Tls.serve(shout, ~port, ~context)?
  Console.log("stopped")
  Ok()
}
"#;

fn tls_dir() -> String {
    format!("{}/tests/tls", env!("CARGO_MANIFEST_DIR"))
}

fn tls_server(name: &str, cert: &str, ca: Option<&str>) -> Served {
    let dir = tls_dir();
    let mut env = vec![("HEX_TLS_DIR", dir.as_str()), ("HEX_TLS_CERT", cert)];
    if let Some(ca) = ca {
        env.push(("HEX_TLS_CA", ca));
    }
    Served::start_with(name, TLS_SERVER, &env)
}

#[test]
fn tls_clients_check_certificates() {
    // T122 (D83, D95): `Tls.connect` against servers with a test CA's
    // certificates: one for localhost and 127.0.0.1, an expired one, and
    // one signed by an intermediate the server sends from `~ca`. The
    // server stays up after handshakes that fail; `~socket` upgrades a
    // `Net` connection; `~rejectUnauthorized=false` warns once.
    let good = tls_server("tlsgood", "server.pem", None);
    let expired = tls_server("tlsexpired", "expired.pem", None);
    let chained = tls_server("tlschained", "chained.pem", Some("inter.pem"));
    let closed = free_port();
    let run = run(
        "tlsclient",
        r#"let kind = (e: Tls.tlsError): string =>
  switch e {
  | Tls.CertificateExpired(_) => "CertificateExpired"
  | Tls.HostnameMismatch(_) => "HostnameMismatch"
  | Tls.UnknownAuthority(_) => "UnknownAuthority"
  | Tls.HandshakeFailed(_) => "HandshakeFailed"
  | Tls.InvalidCertificate(_) => "InvalidCertificate"
  | Tls.Network(n) => `Network(${Net.code(n)})`
  }

let ask = (s: Tls.socket): result<string, Tls.tlsError> => {
  s->Tls.Socket.write(Bytes.fromString("hello"))?
  let mut got = Bytes.alloc(0)
  let mut going = true
  while going {
    switch s->Tls.Socket.read? {
    | Some(part) => got->Bytes.append(part)
    | None => going = false
    }
  }
  Ok(got->Bytes.toString->Result.getOr("?"))
}

let line = (name: string, r: result<Tls.socket, Tls.tlsError>): unit => {
  let said = switch r {
  | Ok(s) => switch ask(s) {
    | Ok(answer) => answer
    | Error(e) => `${kind(e)}: ${e}`
    }
  | Error(e) => `${kind(e)}: ${e}`
  }
  Console.log(`${name}: ${said}`)
}

pub let main = (args: array<string>): result<unit, Error.t> => {
  let port = (i: int) => args->Array.at(i)->Option.flatMap(p => Int.parse(p))->Option.getOr(0)
  let dir = args->Array.at(4)->Option.getOr(".")
  let ca = Fs.readText(`${dir}/ca.pem`)?
  let other = Fs.readText(`${dir}/other-ca.pem`)?
  let (good, expired, chained, closed) = (port(0), port(1), port(2), port(3))

  line("good", Tls.connect(~host="localhost", ~port=good, ~ca))
  line("address", Tls.connect(~host="127.0.0.1", ~port=good, ~ca))
  line("name", Tls.connect(~host="127.0.0.1", ~port=good, ~ca, ~servername="example.com"))
  line("other", Tls.connect(~host="localhost", ~port=good, ~ca=other))
  line("system", Tls.connect(~host="localhost", ~port=good))
  line("expired", Tls.connect(~host="localhost", ~port=expired, ~ca))
  line("unchecked", Tls.connect(~host="localhost", ~port=expired, ~rejectUnauthorized=false))
  line("again", Tls.connect(~host="localhost", ~port=good, ~rejectUnauthorized=false))
  line("chained", Tls.connect(~host="localhost", ~port=chained, ~ca))
  line("closed", Tls.connect(~host="127.0.0.1", ~port=closed, ~ca))
  line("pem", Tls.connect(~host="localhost", ~port=good, ~ca="nonsense"))

  let net = Net.connect(~host="127.0.0.1", ~port=good)?
  let upgraded = Tls.connect(~host="localhost", ~port=good, ~socket=net, ~ca, ~alpnProtocols=["h2"])?
  Console.log(`upgraded: ${upgraded->Tls.Socket.alpnProtocol} ${upgraded->Tls.Socket.remoteAddress.port == good}`)
  switch upgraded->Tls.Socket.getPeerCertificate {
  | Some(c) => {
      Console.log(`${c.subject->Map.get("CN")} ${c.issuer->Map.get("CN")} ${c.subject->Map.get("O")}`)
      Console.log(c.subjectAltName)
      Console.log(`${c.validFrom} | ${c.validTo} | ${c.serialNumber}`)
      Console.log(c.fingerprint256)
      Console.log(Bytes.length(c.raw) > 100)
    }
  | None => Console.log("no certificate")
  }
  Console.log(ask(upgraded))
  Ok()
}
"#,
        &[
            &good.port.to_string(),
            &expired.port.to_string(),
            &chained.port.to_string(),
            &closed.to_string(),
            &tls_dir(),
        ],
    );
    let servers: Vec<Run> = [good, expired, chained].map(Served::stop).into();
    assert_eq!(
        run.stdout,
        format!(
            "\
good: HELLO
address: HELLO
name: HostnameMismatch: Hostname/IP does not match certificate's altnames: Host: example.com. is not in the cert's altnames: DNS:localhost, IP Address:127.0.0.1, IP Address:0:0:0:0:0:0:0:1
other: UnknownAuthority: unable to verify the first certificate
system: UnknownAuthority: unable to verify the first certificate
expired: CertificateExpired: certificate has expired
unchecked: HELLO
again: HELLO
chained: HELLO
closed: Network(ECONNREFUSED): connect ECONNREFUSED 127.0.0.1:{closed}
pem: InvalidCertificate: ~ca has no PEM certificate (-----BEGIN CERTIFICATE-----)
upgraded: None true
Some(\"localhost\") Some(\"Hex Test CA\") Some(\"Hex\")
DNS:localhost, IP Address:127.0.0.1, IP Address:0:0:0:0:0:0:0:1
Jan  1 00:00:00 2020 GMT | Jan  1 00:00:00 2126 GMT | 1001
65:0F:A1:5E:6F:A5:E5:4A:EB:B9:79:9D:E8:6F:3A:9A:B1:4C:84:C6:13:34:1F:C6:41:89:5D:67:25:70:ED:DB
true
Ok(\"HELLO\")
"
        ),
        "{}",
        run.stderr
    );
    assert_eq!(
        run.stderr.matches("~rejectUnauthorized=false").count(),
        1,
        "{}",
        run.stderr
    );
    assert_eq!(run.status, 0, "{}", run.stderr);
    for server in servers {
        assert_eq!(server.stdout, "listening\nstopped\n", "{}", server.stderr);
        assert_eq!(server.status, 0, "{}", server.stderr);
    }
}

#[test]
fn http_serves_over_tls() {
    // T123 (D95): `Http.serve(~tls)` with a context from `Tls.fromFiles`.
    // Requests over TLS, keep-alive and `connection: close`, ALPN
    // `http/1.1`; a client that refuses the certificate, and one that
    // speaks plain HTTP, leave the server serving; SIGTERM stops it.
    let dir = tls_dir();
    let served = Served::start_with(
        "httpstls",
        r#"pub let main = (args: array<string>): result<unit, Error.t> => {
  let port = args->Array.unsafeGet(0)->Int.parse->Option.getOr(0)
  let dir = Env.get("HEX_TLS_DIR")->Option.getOr(".")
  let tls = Tls.fromFiles(`${dir}/server.pem`, `${dir}/server-key.pem`)?
  let app =
    Http.router()
    ->Http.get("/", _ => Ok(Http.text("secure home")))
    ->Http.get("/users/:id", req => Ok(Http.text(`user ${req->Http.param("id")}`)))
  Console.log("listening")
  Http.serve(app, ~port, ~tls)?
  Console.log("stopped")
  Ok()
}
"#,
        &[("HEX_TLS_DIR", dir.as_str())],
    );
    // Plain HTTP to the TLS port: no answer in HTTP.
    {
        use std::io::{Read, Write};
        let mut stream = std::net::TcpStream::connect(("127.0.0.1", served.port)).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        stream
            .write_all(b"GET / HTTP/1.1\r\nhost: x\r\n\r\n")
            .unwrap();
        let mut answer = Vec::new();
        let _ = stream.read_to_end(&mut answer);
        assert!(!answer.starts_with(b"HTTP/"), "{answer:?}");
    }
    let run = run(
        "httpsclient",
        r#"let answer = (s: Tls.socket, request: string): result<string, Tls.tlsError> => {
  s->Tls.Socket.write(Bytes.fromString(request))?
  let mut got = Bytes.alloc(0)
  let mut going = true
  while going {
    switch s->Tls.Socket.read? {
    | Some(part) => {
        got->Bytes.append(part)
        let text = got->Bytes.toString->Result.getOr("")
        // One whole answer: its head and a body as long as it says.
        going = !(text->String.includes("\u{d}\n\u{d}\n") && (text->String.endsWith("home") || text->String.endsWith("7")))
      }
    | None => going = false
    }
  }
  let text = got->Bytes.toString->Result.getOr("")
  let lines = text->String.split("\u{d}\n")
  let body = lines->Array.at(-1)->Option.getOr("")
  Ok(`${lines->Array.unsafeGet(0)} | ${body} | ${text->String.includes("connection: close")}`)
}

pub let main = (args: array<string>): result<unit, Error.t> => {
  let port = args->Array.unsafeGet(0)->Int.parse->Option.getOr(0)
  let dir = args->Array.unsafeGet(1)
  let ca = Fs.readText(`${dir}/ca.pem`)?
  switch Tls.connect(~host="localhost", ~port, ~ca=Fs.readText(`${dir}/other-ca.pem`)?) {
  | Ok(_) => Console.log("other CA: connected")
  | Error(e) => Console.log(`other CA: ${e}`)
  }
  let s = Tls.connect(~host="localhost", ~port, ~ca, ~alpnProtocols=["http/1.1"])?
  Console.log(s->Tls.Socket.alpnProtocol)
  Console.log(answer(s, "GET / HTTP/1.1\u{d}\nhost: localhost\u{d}\n\u{d}\n")?)
  Console.log(answer(s, "GET /users/7 HTTP/1.1\u{d}\nhost: localhost\u{d}\nconnection: close\u{d}\n\u{d}\n")?)
  Console.log(s->Tls.Socket.read?)
  Console.log(Tls.fromFiles(`${dir}/missing.pem`, `${dir}/server-key.pem`))
  Ok()
}
"#,
        &[&served.port.to_string(), &dir],
    );
    let server = served.stop();
    assert_eq!(
        run.stdout,
        format!(
            "\
other CA: unable to verify the first certificate
Some(\"http/1.1\")
HTTP/1.1 200 OK | secure home | false
HTTP/1.1 200 OK | user 7 | true
None
Error(cannot read {dir}/missing.pem: not found)
"
        ),
        "{}",
        run.stderr
    );
    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(server.stdout, "listening\nstopped\n", "{}", server.stderr);
    assert_eq!(server.status, 0, "{}", server.stderr);
}

/// A plain HTTP/1.1 server for `Http.fetch`, in the test's own process: it
/// answers by path and counts the connections it accepted.
struct Origin {
    port: u16,
    connections: std::sync::Arc<std::sync::atomic::AtomicUsize>,
}

impl Origin {
    fn start() -> Origin {
        use std::sync::atomic::Ordering;
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let connections = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counted = connections.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                counted.fetch_add(1, Ordering::SeqCst);
                let counted = counted.clone();
                std::thread::spawn(move || Origin::serve(stream, port, &counted));
            }
        });
        Origin { port, connections }
    }

    fn serve(
        mut stream: std::net::TcpStream,
        port: u16,
        connections: &std::sync::atomic::AtomicUsize,
    ) {
        use std::io::{Read, Write};
        let mut buf = Vec::new();
        loop {
            let end = loop {
                if let Some(at) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                    break at + 4;
                }
                let mut chunk = [0u8; 4096];
                match stream.read(&mut chunk) {
                    Ok(0) | Err(_) => return,
                    Ok(n) => buf.extend_from_slice(&chunk[..n]),
                }
            };
            let head = String::from_utf8_lossy(&buf[..end]).to_string();
            buf.drain(..end);
            let mut lines = head.split("\r\n");
            let mut start = lines.next().unwrap().split(' ');
            let (method, path) = (start.next().unwrap(), start.next().unwrap());
            let headers: Vec<(String, String)> = lines
                .filter_map(|l| l.split_once(':'))
                .map(|(n, v)| (n.trim().to_ascii_lowercase(), v.trim().to_string()))
                .collect();
            let header = |name: &str| {
                headers
                    .iter()
                    .find(|(n, _)| n == name)
                    .map_or("-".to_string(), |(_, v)| v.clone())
            };
            let length: usize = header("content-length").parse().unwrap_or(0);
            while buf.len() < length {
                let mut chunk = [0u8; 4096];
                match stream.read(&mut chunk) {
                    Ok(0) | Err(_) => return,
                    Ok(n) => buf.extend_from_slice(&chunk[..n]),
                }
            }
            let body: Vec<u8> = buf.drain(..length).collect();
            let ok = |text: &str| {
                format!(
                    "HTTP/1.1 200 OK\r\ncontent-type: text/plain\r\ncontent-length: {}\r\n\r\n{text}",
                    text.len()
                )
                .into_bytes()
            };
            let moved = |status: &str, to: &str| {
                format!("HTTP/1.1 {status}\r\nlocation: {to}\r\ncontent-length: 0\r\n\r\n")
                    .into_bytes()
            };
            let answer = match path {
                "/hello" => ok("hello"),
                "/echo" => ok(&format!(
                    "{method} type={} auth={} agent={} accept={} x-a={} body={}",
                    header("content-type"),
                    header("authorization"),
                    header("user-agent"),
                    header("accept"),
                    header("x-a"),
                    String::from_utf8_lossy(&body)
                )),
                "/connection" => ok(&header("connection")),
                "/count" => ok(&connections
                    .load(std::sync::atomic::Ordering::SeqCst)
                    .to_string()),
                "/loop" => moved("302 Found", "/loop"),
                "/see-other" => moved("303 See Other", "/echo"),
                "/moved" => moved("301 Moved Permanently", "/echo"),
                "/kept" => moved("307 Temporary Redirect", "echo"),
                "/away" => moved(
                    "308 Permanent Redirect",
                    &format!("http://localhost:{port}/echo"),
                ),
                "/slow" => {
                    std::thread::sleep(Duration::from_secs(3));
                    ok("late")
                }
                "/chunked" => b"HTTP/1.1 200 OK\r\ntransfer-encoding: chunked\r\n\r\n\
                    3\r\nhel\r\n2\r\nlo\r\n0\r\n\r\n"
                    .to_vec(),
                "/close" => {
                    let _ = stream.write_all(b"HTTP/1.0 200 OK\r\n\r\nuntil the end");
                    return;
                }
                "/headers" => b"HTTP/1.1 204 No Content\r\nset-cookie: a=1\r\nX-Multi: 1\r\n\
                    set-cookie: b=2\r\nx-multi: 2\r\n\r\n"
                    .to_vec(),
                "/bytes" => b"HTTP/1.1 500 Oops\r\ncontent-length: 3\r\n\r\n\xff\x00A".to_vec(),
                // T234: answers in each encoding, whatever the request
                // asked for; `/enc/sees` says what it asked for.
                "/enc/sees" => ok(&format!("accept-encoding={}", header("accept-encoding"))),
                p if p.starts_with("/enc/") => Origin::encoded(&p[5..]),
                "/garbage" => b"NOT HTTP AT ALL\r\n\r\n".to_vec(),
                p if p.starts_with("/to/") => {
                    let n: u32 = p[4..].parse().unwrap_or(0);
                    if n == 0 {
                        ok("arrived")
                    } else {
                        moved("302 Found", &format!("/to/{}", n - 1))
                    }
                }
                _ => b"HTTP/1.1 404 Not Found\r\ncontent-length: 0\r\n\r\n".to_vec(),
            };
            if stream.write_all(&answer).is_err() {
                return;
            }
        }
    }

    /// An answer for `/enc/<kind>`: the text of `ENCODED`, packed as
    /// `content-encoding` says.
    fn encoded(kind: &str) -> Vec<u8> {
        use std::io::Write;
        let gzip = |data: &[u8]| {
            let mut z = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
            z.write_all(data).unwrap();
            z.finish().unwrap()
        };
        let deflate = |data: &[u8]| {
            let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
            z.write_all(data).unwrap();
            z.finish().unwrap()
        };
        let raw = |data: &[u8]| {
            let mut z =
                flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
            z.write_all(data).unwrap();
            z.finish().unwrap()
        };
        let brotli = |data: &[u8]| {
            let mut out = Vec::new();
            {
                let mut z = brotli::CompressorWriter::new(&mut out, 4096, 5, 22);
                z.write_all(data).unwrap();
            }
            out
        };
        let text = ENCODED.as_bytes();
        let (coding, body): (&str, Vec<u8>) = match kind {
            "gzip" => ("gzip", gzip(text)),
            "x-gzip" => ("X-GZIP", gzip(text)),
            "deflate" => ("deflate", deflate(text)),
            "raw" => ("deflate", raw(text)),
            "br" => ("br", brotli(text)),
            // Applied in the order written: gzip first, then brotli.
            "both" => ("gzip, br", brotli(&gzip(text))),
            "identity" => ("identity", text.to_vec()),
            "zstd" => ("zstd", text.to_vec()),
            "bad" => ("gzip", b"this is not gzip at all".to_vec()),
            "cut" => {
                let all = brotli(text);
                ("br", all[..all.len() / 2].to_vec())
            }
            "empty" => ("gzip", Vec::new()),
            _ => return b"HTTP/1.1 404 Not Found\r\ncontent-length: 0\r\n\r\n".to_vec(),
        };
        let mut out = format!(
            "HTTP/1.1 200 OK\r\ncontent-type: text/plain\r\ncontent-encoding: {coding}\r\n\
             content-length: {}\r\n\r\n",
            body.len()
        )
        .into_bytes();
        out.extend_from_slice(&body);
        out
    }

    fn connections(&self) -> usize {
        self.connections.load(std::sync::atomic::Ordering::SeqCst)
    }
}

/// The text `Origin`'s `/enc/...` answers pack.
const ENCODED: &str = "the quick brown fox jumps over the lazy dog, again and again and again";

#[test]
fn fetch_opens_gzip_deflate_and_brotli() {
    // T234 (stdlib §5, D160): `Http.fetch` asks for `gzip, deflate, br`
    // when the caller wrote no `accept-encoding`, and opens the body as
    // `content-encoding` says (many encodings, last first); a caller's own
    // `accept-encoding` is sent as written and the body kept as it came;
    // what it does not open, and an empty body, stay as they are; a body
    // that is not what it says is `InvalidResponse`.
    let origin = Origin::start();
    let run = run(
        "fetchencoded",
        r#"let shown = (r: result<Http.response, Http.httpError>): string =>
  switch r {
  | Ok(res) => `${res.status} ${res.headers->Http.Headers.get("content-encoding")->Option.getOr("-")} | ${res->Http.Response.text}`
  | Error(e) => `error ${e}`
  }

pub let main = (args: array<string>): result<unit, Error.t> => {
  let base = `http://127.0.0.1:${args->Array.unsafeGet(0)}/enc`
  let say = (name: string, r: result<Http.response, Http.httpError>) => Console.log(`${name}: ${shown(r)}`)
  for kind in ["gzip", "x-gzip", "deflate", "raw", "br", "both", "identity", "zstd", "empty", "bad", "cut"] {
    say(kind, Http.fetch(`${base}/${kind}`))
  }
  say("sees", Http.fetch(`${base}/sees`))
  say("own", Http.fetch(`${base}/sees`, ~headers=[("Accept-Encoding", "identity")]))
  switch Http.fetch(`${base}/gzip`, ~headers=[("accept-encoding", "gzip")]) {
  | Ok(res) => Console.log(`kept: ${res.status} ${Compress.gunzip(Http.Response.bytes(res))->Result.map(d => Bytes.length(d))}`)
  | Error(e) => Console.log(`kept: error ${e}`)
  }
  say("head", Http.fetch(`${base}/gzip`, ~method="HEAD"))
  Ok()
}
"#,
        &[&origin.port.to_string()],
    );
    let t = ENCODED;
    assert_eq!(
        run.stdout,
        format!(
            "\
gzip: 200 gzip | {t}
x-gzip: 200 X-GZIP | {t}
deflate: 200 deflate | {t}
raw: 200 deflate | {t}
br: 200 br | {t}
both: 200 gzip, br | {t}
identity: 200 identity | {t}
zstd: 200 zstd | {t}
empty: 200 gzip | 
bad: error InvalidResponse(\"the body of http://127.0.0.1:{port}/enc/bad is not valid gzip: incorrect header check\")
cut: error InvalidResponse(\"the body of http://127.0.0.1:{port}/enc/cut is not valid br: unexpected end of file\")
sees: 200 - | accept-encoding=gzip, deflate, br
own: 200 - | accept-encoding=identity
kept: 200 Ok({len})
head: 200 gzip | 
",
            port = origin.port,
            len = t.len()
        ),
        "{}",
        run.stderr
    );
    assert_eq!(run.status, 0, "{}", run.stderr);
}

#[test]
fn fetch_like_whatwg() {
    // T124 (stdlib §5, D44, D95, D100): `Http.fetch` against a server in
    // this process. Connections are kept and used again; redirects are
    // followed (up to 20), changed to GET as the fetch standard says, and
    // lose credentials on another origin; `~redirect` and `~timeout`;
    // bodies of each kind with JS's content-type; 4xx and 5xx are `Ok`.
    let origin = Origin::start();
    let closed = free_port();
    let run = run(
        "fetchplain",
        r#"let shown = (r: result<Http.response, Http.httpError>): string =>
  switch r {
  | Ok(res) => `${res.status} "${res.statusText}" ok=${res->Http.Response.ok} redirected=${res.redirected} ${res.url} | ${res->Http.Response.text}`
  | Error(e) => `error ${e}`
  }

pub let main = (args: array<string>): result<unit, Error.t> => {
  let base = `http://127.0.0.1:${args->Array.unsafeGet(0)}`
  let say = (name: string, r: result<Http.response, Http.httpError>) => Console.log(`${name}: ${shown(r)}`)
  say("hello", Http.fetch(`${base}/hello`))
  say("hello", Http.fetch(`${base}/hello#top`))
  say("count", Http.fetch(`${base}/count`))
  say("text", Http.fetch(`${base}/echo`, ~method="post", ~body=Http.Text("hi"), ~headers=[("X-A", " 1 ")]))
  say("json", Http.fetch(`${base}/echo`, ~method="PUT", ~body=Http.Json(Json.object([("n", Json.int(7))]))))
  say("form", Http.fetch(`${base}/echo`, ~method="POST", ~body=Http.Form(Url.SearchParams.fromEntries([("a", "1"), ("b", "x y")]))))
  say("bytes", Http.fetch(`${base}/echo`, ~method="patch", ~body=Http.Bytes(Bytes.fromString("raw")), ~headers=[("content-type", "app/x"), ("accept", "text/plain"), ("user-agent", "me")]))
  say("empty", Http.fetch(`${base}/echo`, ~method="DELETE"))
  say("chain", Http.fetch(`${base}/to/3`))
  say("twenty", Http.fetch(`${base}/to/20`))
  say("loop", Http.fetch(`${base}/loop`))
  say("manual", Http.fetch(`${base}/to/1`, ~redirect=Http.Redirect.Manual))
  say("refused", Http.fetch(`${base}/to/1`, ~redirect=Http.Redirect.Error))
  say("303", Http.fetch(`${base}/see-other`, ~method="POST", ~body=Http.Text("gone")))
  say("301", Http.fetch(`${base}/moved`, ~method="POST", ~body=Http.Text("gone")))
  say("307", Http.fetch(`${base}/kept`, ~method="POST", ~body=Http.Text("kept"), ~headers=[("authorization", "secret")]))
  say("308", Http.fetch(`${base}/away`, ~method="POST", ~body=Http.Text("kept"), ~headers=[("authorization", "secret")]))
  say("chunked", Http.fetch(`${base}/chunked`))
  say("close", Http.fetch(`${base}/close`))
  say("missing", Http.fetch(`${base}/nothing`))
  say("bytes", Http.fetch(`${base}/bytes`))
  switch Http.fetch(`${base}/headers`) {
  | Ok(res) => {
      Console.log(res.headers->Http.Headers.get("X-MULTI"))
      Console.log(res.headers->Http.Headers.get("set-cookie"))
      Console.log(res.headers->Http.Headers.has("nope"))
      Console.log(res.headers->Http.Headers.entries)
      Console.log(res->Http.Response.bytes->Bytes.length)
    }
  | Error(e) => Console.log(e)
  }
  say("garbage", Http.fetch(`${base}/garbage`))
  say("timeout", Http.fetch(`${base}/slow`, ~timeout=Duration.milliseconds(300)))
  Console.log(Task.timeout(~ms=300, () => shown(Http.fetch(`${base}/slow`))))
  say("closed", Http.fetch(`http://127.0.0.1:${args->Array.unsafeGet(1)}/`))
  say("unknown", Http.fetch("http://no-such-host.invalid/"))
  say("url", Http.fetch("not a url"))
  say("scheme", Http.fetch("ftp://example.com/x"))
  say("user", Http.fetch(`http://me:pw@127.0.0.1:${args->Array.unsafeGet(0)}/hello`))
  say("count", Http.fetch(`${base}/count`))
  let panics = (f: () => result<Http.response, Http.httpError>) =>
    switch Task.isolate(f) {
    | Ok(_) => Console.log("no panic")
    | Error(p) => Console.log(p.message)
    }
  panics(() => Http.fetch(`${base}/echo`, ~body=Http.Text("x")))
  panics(() => Http.fetch(`${base}/echo`, ~headers=[("x-a", "1\u{d}\nx-b: 2")]))
  panics(() => Http.fetch(`${base}/echo`, ~headers=[("x a", "1")]))
  panics(() => Http.fetch(`${base}/echo`, ~method="GET /x"))
  Ok()
}
"#,
        &[&origin.port.to_string(), &closed.to_string()],
    );
    let base = format!("http://127.0.0.1:{}", origin.port);
    let echo = format!("{base}/echo");
    let away = format!("http://localhost:{}/echo", origin.port);
    assert_eq!(
        run.stdout,
        format!(
            "\
hello: 200 \"OK\" ok=true redirected=false {base}/hello | hello
hello: 200 \"OK\" ok=true redirected=false {base}/hello | hello
count: 200 \"OK\" ok=true redirected=false {base}/count | 1
text: 200 \"OK\" ok=true redirected=false {echo} | POST type=text/plain;charset=UTF-8 auth=- agent=hex accept=*/* x-a=1 body=hi
json: 200 \"OK\" ok=true redirected=false {echo} | PUT type=application/json auth=- agent=hex accept=*/* x-a=- body={{\"n\":7}}
form: 200 \"OK\" ok=true redirected=false {echo} | POST type=application/x-www-form-urlencoded;charset=UTF-8 auth=- agent=hex accept=*/* x-a=- body=a=1&b=x+y
bytes: 200 \"OK\" ok=true redirected=false {echo} | patch type=app/x auth=- agent=me accept=text/plain x-a=- body=raw
empty: 200 \"OK\" ok=true redirected=false {echo} | DELETE type=- auth=- agent=hex accept=*/* x-a=- body=
chain: 200 \"OK\" ok=true redirected=true {base}/to/0 | arrived
twenty: 200 \"OK\" ok=true redirected=true {base}/to/0 | arrived
loop: error TooManyRedirects(\"{base}/loop\")
manual: 302 \"Found\" ok=false redirected=false {base}/to/1 | 
refused: error RedirectNotAllowed(\"{base}/to/1\")
303: 200 \"OK\" ok=true redirected=true {echo} | GET type=- auth=- agent=hex accept=*/* x-a=- body=
301: 200 \"OK\" ok=true redirected=true {echo} | GET type=- auth=- agent=hex accept=*/* x-a=- body=
307: 200 \"OK\" ok=true redirected=true {echo} | POST type=text/plain;charset=UTF-8 auth=secret agent=hex accept=*/* x-a=- body=kept
308: 200 \"OK\" ok=true redirected=true {away} | POST type=text/plain;charset=UTF-8 auth=- agent=hex accept=*/* x-a=- body=kept
chunked: 200 \"OK\" ok=true redirected=false {base}/chunked | hello
close: 200 \"OK\" ok=true redirected=false {base}/close | until the end
missing: 404 \"Not Found\" ok=false redirected=false {base}/nothing | 
bytes: 500 \"Oops\" ok=false redirected=false {base}/bytes | \u{fffd}\u{0}A
Some(\"1, 2\")
Some(\"a=1, b=2\")
false
[(\"set-cookie\", \"a=1\"), (\"set-cookie\", \"b=2\"), (\"x-multi\", \"1, 2\")]
0
garbage: error InvalidResponse(\"the answer is not HTTP: invalid HTTP version\")
timeout: error TimedOut
Error(Timeout)
closed: error Network(connect ECONNREFUSED 127.0.0.1:{closed})
unknown: error Network(getaddrinfo ENOTFOUND no-such-host.invalid)
url: error InvalidUrl(\"Failed to parse URL from not a url\")
scheme: error InvalidUrl(\"fetch cannot load ftp://example.com/x: the scheme must be http: or https:\")
user: error InvalidUrl(\"http://me:pw@127.0.0.1:{port}/hello includes credentials: send them in a header instead\")
count: 200 \"OK\" ok=true redirected=false {base}/count | {count}
Http.fetch: a GET request cannot have a body
Http.fetch: \"1\\r\\nx-b: 2\" is an invalid header value
Http.fetch: \"x a\" is an invalid header name
Http.fetch: 'GET /x' is not a valid HTTP method
",
            closed = closed,
            port = origin.port,
            count = 6,
        ),
        "{}",
        run.stderr
    );
    assert_eq!(run.status, 0, "{}", run.stderr);
    assert!(origin.connections() >= 6);
}

#[test]
fn fetch_with_connection_close_opens_a_new_connection() {
    // `connection: close` on a request is sent, and its connection is not
    // kept, as Node's `fetch` does: the next request opens a new one, even
    // to a server that keeps it open (as a proxy that carries TCP may).
    let origin = Origin::start();
    let run = run(
        "fetchclose",
        r#"let text = (r: result<Http.response, Http.httpError>): string =>
  switch r {
  | Ok(res) => res->Http.Response.text
  | Error(e) => `error ${e}`
  }

pub let main = (args: array<string>): result<unit, Error.t> => {
  let base = `http://127.0.0.1:${args->Array.unsafeGet(0)}`
  let close = [("Connection", "close")]
  Console.log(text(Http.fetch(`${base}/connection`, ~headers=close)))
  Console.log(text(Http.fetch(`${base}/count`, ~headers=close)))
  Console.log(text(Http.fetch(`${base}/count`, ~method="POST", ~body=Http.Text("x"), ~headers=close)))
  Console.log(text(Http.fetch(`${base}/count`)))
  Console.log(text(Http.fetch(`${base}/count`)))
  Console.log(text(Http.fetch(`${base}/connection`, ~headers=[("connection", "keep-alive")])))
  Console.log(text(Http.fetch(`${base}/count`)))
  Ok()
}
"#,
        &[&origin.port.to_string()],
    );
    assert_eq!(run.stdout, "close\n2\n3\n4\n4\n-\n4\n", "{}", run.stderr);
    assert_eq!(run.status, 0, "{}", run.stderr);
}

#[test]
fn fetch_over_https() {
    // T124 (D83, D95): `Http.fetch("https://...")` to `Http.serve(~tls)`,
    // trusting the test CA through `SSL_CERT_FILE` as the system's roots
    // do; an expired certificate fails with `Tls`, and a plain request to
    // a TLS port gets an answer that is not HTTP.
    let dir = tls_dir();
    let served = Served::start_with(
        "fetchtlsserver",
        r#"pub let main = (args: array<string>): result<unit, Error.t> => {
  let port = args->Array.unsafeGet(0)->Int.parse->Option.getOr(0)
  let dir = Env.get("HEX_TLS_DIR")->Option.getOr(".")
  let tls = Tls.fromFiles(`${dir}/server.pem`, `${dir}/server-key.pem`)?
  let app =
    Http.router()
    ->Http.get("/", _ => Ok(Http.text("secure home")))
    ->Http.post("/json", req => Ok(Http.json(req->Http.Request.json?)))
  Console.log("listening")
  Http.serve(app, ~port, ~tls)?
  Console.log("stopped")
  Ok()
}
"#,
        &[("HEX_TLS_DIR", dir.as_str())],
    );
    let expired = tls_server("fetchexpired", "expired.pem", None);
    let ca = format!("{dir}/ca.pem");
    let run = run_with_env(
        "fetchtls",
        r#"pub let main = (args: array<string>): result<unit, Error.t> => {
  let home = Http.fetch(`https://localhost:${args->Array.unsafeGet(0)}/`)?
  Console.log(`${home.status} ${home->Http.Response.text} ${home.url}`)
  let json = Http.fetch(`https://127.0.0.1:${args->Array.unsafeGet(0)}/json`, ~method="POST", ~body=Http.Json(Json.array([1, 2], Json.int)))?
  Console.log(json->Http.Response.json)
  Console.log(Http.fetch(`https://localhost:${args->Array.unsafeGet(1)}/`))
  Console.log(Http.fetch(`http://localhost:${args->Array.unsafeGet(0)}/`))
  Ok()
}
"#,
        &[&served.port.to_string(), &expired.port.to_string()],
        &[("SSL_CERT_FILE", ca.as_str())],
    );
    let port = served.port;
    let server = served.stop();
    let _ = expired.stop();
    assert_eq!(
        run.stdout,
        format!(
            "\
200 secure home https://localhost:{port}/
Ok([1,2])
Error(Tls(certificate has expired))
Error(InvalidResponse(\"the answer is not HTTP: invalid HTTP version\"))
",
            port = port
        ),
        "{}",
        run.stderr
    );
    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(server.stdout, "listening\nstopped\n", "{}", server.stderr);
}

#[test]
fn http_with_mock_is_per_task() {
    // T125 (stdlib §7, D100): `Http.withMock` answers `Http.fetch` from
    // canned responses by URL, on the test's task and the tasks it starts,
    // and gives the requests made. Two tests run at the same time with
    // different answers for the same URL, and never see each other's; a
    // redirect in a mock is followed; a URL with no answer panics; outside,
    // the network is used again.
    let client = r#"pub let version = (): result<string, Http.httpError> => {
  let res = Http.fetch("https://api.example.com/version", ~headers=[("authorization", "token")])?
  if !(res->Http.Response.ok) {
    return Ok(`failed with ${res.status}`)
  }
  Task.sleep(~ms=50)
  Ok(res->Http.Response.text)
}
"#;
    let tests = r#"let testA = () => {
  let (got, sent) = Http.withMock([("https://api.example.com/version", Http.text("1.0"))], version)
  Test.equal(got, Ok("1.0"))
  Test.equal(Array.length(sent), 1)
  Test.equal(sent->Array.unsafeGet(0).method, "GET")
  Test.equal(sent->Array.unsafeGet(0).url, "https://api.example.com/version")
  Test.equal(sent->Array.unsafeGet(0).headers->Http.Headers.get("Authorization"), Some("token"))
}

let testB = () => {
  let routes = [
    ("https://api.example.com/version", Http.text("down", ~status=503)),
  ]
  let (got, _) = Http.withMock(routes, () => {
    let (a, b) = Task.both(version, version)
    (a, b)
  })
  Test.equal(got, (Ok("failed with 503"), Ok("failed with 503")))
}

let testRedirect = () => {
  let moved = {...Http.noContent(), status: 302, headers: Http.Headers.fromArray([("location", "/new?x=1")])}
  let routes = [
    ("https://old.example.com", moved),
    ("https://old.example.com/new?x=1", Http.json(Json.string("here"))),
  ]
  let (got, sent) = Http.withMock(routes, () => Http.fetch("https://old.example.com", ~method="POST", ~body=Http.Text("hi")))
  switch got {
  | Ok(res) => {
      Test.equal(res->Http.Response.json, Ok(Json.string("here")))
      Test.equal((res.url, res.redirected), ("https://old.example.com/new?x=1", true))
    }
  | Error(e) => Test.error(`${e}`)
  }
  Test.equal(sent->Array.map(s => `${s.method} ${s.url} ${Bytes.length(s.body)}`), ["POST https://old.example.com/ 2", "GET https://old.example.com/new?x=1 0"])
}

let testUnmocked = () => {
  let _ = Http.withMock([("https://a.example.com/", Http.text("a"))], () => Http.fetch("https://b.example.com/x"))
}

let testOutside = () => {
  // Outside, the network: nothing listens on port 1.
  switch Http.fetch("http://127.0.0.1:1/") {
  | Error(Http.Network(_)) => ()
  | other => Test.error(`${other}`)
  }
}
"#;
    let run = hex_test(
        "httpmock",
        &[
            (
                "src/main.hex",
                "pub let main = (_args: array<string>): result<unit, Error.t> => Ok()\n",
            ),
            ("src/client.hex", client),
            ("src/client.test.hex", tests),
        ],
        &[],
    );
    assert_eq!(run.stderr, "");
    assert_eq!(run.status, 1);
    // Where in `hex/Http.hex` it panics moves as that file changes.
    let stdout: String = run
        .stdout
        .lines()
        .map(|l| match l.find("at hex/Http.hex:") {
            Some(at) => format!("{}at hex/Http.hex:<line>\n", &l[..at]),
            None => format!("{l}\n"),
        })
        .collect();
    insta::assert_snapshot!(stdout);
}

/// Forwards each connection to `target` on 127.0.0.1, byte for byte, and
/// counts them: TLS passes through untouched.
struct Proxy {
    port: u16,
    connections: std::sync::Arc<std::sync::atomic::AtomicUsize>,
}

impl Proxy {
    fn start(target: u16) -> Proxy {
        use std::sync::atomic::Ordering;
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let connections = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counted = connections.clone();
        std::thread::spawn(move || {
            for client in listener.incoming().flatten() {
                counted.fetch_add(1, Ordering::SeqCst);
                let Ok(server) = std::net::TcpStream::connect(("127.0.0.1", target)) else {
                    continue;
                };
                let pipe = |mut from: std::net::TcpStream, mut to: std::net::TcpStream| {
                    std::thread::spawn(move || {
                        let _ = std::io::copy(&mut from, &mut to);
                        let _ = to.shutdown(std::net::Shutdown::Write);
                    });
                };
                pipe(client.try_clone().unwrap(), server.try_clone().unwrap());
                pipe(server, client);
            }
        });
        Proxy { port, connections }
    }

    fn connections(&self) -> usize {
        self.connections.load(std::sync::atomic::Ordering::SeqCst)
    }
}

#[test]
fn http2_serves_and_fetches_over_one_connection() {
    // T126, T127 (stdlib §5, D84): `Http.serve(~tls)` speaks HTTP/2 to a
    // client that offers `h2`, each stream on a task of its own, and
    // HTTP/1.1 to one that does not; `Http.fetch` chooses HTTP/2 and sends
    // parallel requests to one host over one connection, counted by a
    // proxy in between. Parallel, not by the clock: each request is
    // answered once all 20 are in at the server, and one that waited for
    // the others in vain says `alone`.
    let dir = tls_dir();
    let served = Served::start_with(
        "h2server",
        r#"pub let main = (args: array<string>): result<unit, Error.t> => {
  let port = args->Array.unsafeGet(0)->Int.parse->Option.getOr(0)
  let dir = Env.get("HEX_TLS_DIR")->Option.getOr(".")
  let tls = Tls.fromFiles(`${dir}/server.pem`, `${dir}/server-key.pem`)?
  let arrived = Shared.make(0)
  let app =
    Http.router()
    ->Http.get("/n/:n", req => {
        let _ = arrived->Shared.update(k => k + 1)
        let mut waits = 0
        while arrived->Shared.get < 20 && waits < 2000 {
          Task.sleep(~ms=10)
          waits = waits + 1
        }
        let alone = if arrived->Shared.get < 20 { " alone" } else { "" }
        Ok(Http.text(`stream ${req->Http.param("n")}${alone}`))
      })
    ->Http.get("/big", _ => Ok(Http.text(String.repeat("x", 1000000))))
    ->Http.post("/json", req => Ok(Http.json(req->Http.Request.json?, ~status=201)))
  Console.log("listening")
  Http.serve(app, ~port, ~tls)?
  Console.log("stopped")
  Ok()
}
"#,
        &[("HEX_TLS_DIR", dir.as_str())],
    );
    let proxy = Proxy::start(served.port);
    let ca = format!("{dir}/ca.pem");
    let run = run_with_env(
        "h2client",
        r#"pub let main = (args: array<string>): result<unit, Error.t> => {
  let base = `https://localhost:${args->Array.unsafeGet(0)}`
  let ns = Array.fromInitializer(20, i => i)
  let answers = ns->Task.map(n => Http.fetch(`${base}/n/${n}`))
  let mut texts = []
  for r in answers {
    switch r {
    | Ok(res) => texts->Array.push(`${res.status} "${res.statusText}" ${res->Http.Response.text}`)
    | Error(e) => texts->Array.push(`${e}`)
    }
  }
  Console.log(`parallel: ${texts->Array.every(t => !t->String.endsWith(" alone"))}`)
  Console.log(texts->Array.unsafeGet(0))
  Console.log(texts->Array.unsafeGet(19))
  Console.log(texts->Array.filter(t => t->String.startsWith("200 ")) ->Array.length)
  let big = Http.fetch(`${base}/big`)?
  Console.log(`${big.status} ${big->Http.Response.bytes->Bytes.length} ${big.headers->Http.Headers.get("content-length")}`)
  let posted = Http.fetch(`${base}/json`, ~method="POST", ~body=Http.Json(Json.array([1, 2], Json.int)))?
  Console.log(`${posted.status} ${posted->Http.Response.text}`)
  Ok()
}
"#,
        &[&proxy.port.to_string()],
        &[("SSL_CERT_FILE", ca.as_str())],
    );
    let connections = proxy.connections();
    // HTTP/1.1 to the same server, for a client that offers only it.
    let h1 = run_with_env(
        "h2fallback",
        r#"pub let main = (args: array<string>): result<unit, Error.t> => {
  let dir = args->Array.unsafeGet(1)
  let ca = Fs.readText(`${dir}/ca.pem`)?
  let s = Tls.connect(~host="localhost", ~port=args->Array.unsafeGet(0)->Int.parse->Option.getOr(0), ~ca, ~alpnProtocols=["http/1.1"])?
  Console.log(s->Tls.Socket.alpnProtocol)
  let h2 = Tls.connect(~host="localhost", ~port=args->Array.unsafeGet(0)->Int.parse->Option.getOr(0), ~ca, ~alpnProtocols=["h2", "http/1.1"])?
  Console.log(h2->Tls.Socket.alpnProtocol)
  Ok()
}
"#,
        &[&served.port.to_string(), &dir],
        &[],
    );
    let server = served.stop();
    assert_eq!(
        run.stdout,
        "\
parallel: true
200 \"\" stream 0
200 \"\" stream 19
20
200 1000000 Some(\"1000000\")
201 [1,2]
",
        "{}",
        run.stderr
    );
    assert_eq!(run.status, 0, "{}", run.stderr);
    // One connection for all of it.
    assert_eq!(connections, 1);
    assert_eq!(
        h1.stdout, "Some(\"http/1.1\")\nSome(\"h2\")\n",
        "{}",
        h1.stderr
    );
    assert_eq!(server.stdout, "listening\nstopped\n", "{}", server.stderr);
    assert_eq!(server.status, 0, "{}", server.stderr);
}

#[test]
fn html_pages_render_and_escape() {
    // T128 (stdlib §5, D101, D104): pages built from `Html`, with the
    // attributes of `Attr` brought by `open Html`, typed `Htmx` (routes of
    // `@deriving(Http.Route)`, T172, and targets as values). Attributes of other libraries (`x-*`, `@click`)
    // are `Attr.custom` (D133).
    // Text and attribute values are escaped, `javascript:` URLs refused,
    // `</` in a script cannot end it; `Html.t` compares with `==`; names
    // that are not names panic.
    let run = run(
        "htmlpage",
        r##"open Html

type todo = {title: string, done: bool}

let list = Htmx.Id("list")

@deriving(Http.Route)
type route =
  | @Http.Route.post("/todos") AddTodo
  | @Http.Route.get("/todos/:id") ShowTodo({id: string})

let layout = (~title: string, children: array<Html.t>) =>
  html([lang("en")], [
    head([], [meta([charset("utf-8")]), Html.title([], [text(title)]), script([src("/htmx.min.js"), defer(true)], [])]),
    body([], children),
  ])

let todoItem = (todo: todo) =>
  li([classList([("todo", true), ("done", todo.done)])], [text(todo.title)])

let menu = () =>
  div([Attr.custom("x-data", "{ open: false }"), Attr.flag("x-cloak", true)], [
    button([Attr.custom("@click", "open = !open"), Attr.custom(":class", "{ 'active': open }")], [text("Menu")]),
    ul([Attr.custom("x-show", "open")], [li([], [a([href(" JavaScript:alert(1)")], [text("bad")]), a([href("/ok?a=1&b=2")], [text("ok")])])]),
    input([Attr.custom("x-model", "it's \"quoted\""), type_("search"), disabled(false), required(true)]),
    div([Attr.custom("@click.outside", "open = false")], []),
  ])

let todoPage = (todos: array<todo>) =>
  layout(~title="Todos <&>", [
    h1([], [text(`${todos->Array.length} todos`)]),
    ul([id("list")], todos->Array.map(todoItem)),
    form([Htmx.request(AddTodo), Htmx.target(list), Htmx.swap(Htmx.BeforeEnd), Htmx.trigger(Htmx.Submit, ~delay=Duration.milliseconds(300))], [
      label([for_("title")], [text("Title")]),
      input([id("title"), name("title"), Attr.custom("data-x", "a\"b")]),
      button([], [text("Add")]),
    ]),
    a([Htmx.request(ShowTodo({id: "7 / 8"})), Htmx.target(Htmx.Closest(Htmx.Css.Li)), Attr.title("O'Brien")], [text("Seven")]),
    menu(),
    script([], [text("if (a < b) { x = '</script><b>' }")]),
    p([], [raw("<b>trusted</b>"), text("<b>untrusted</b>"), fragment([br([]), text("after")])]),
    Html.node("my-widget", [Attr.data("n", "1")], [text("custom")]),
  ])

let panics = (f: () => Html.t) =>
  switch Task.isolate(f) {
  | Ok(_) => Console.log("no panic")
  | Error(p) => Console.log(p.message)
  }

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let todos = [{title: "Buy <milk>", done: true}, {title: "Walk", done: false}]
  let page = todoPage(todos)
  Console.log(Html.toString(page))
  Console.log(page == todoPage(todos))
  Console.log(page == todoPage([]))
  Console.log(div([], [text("a")]))
  Console.log(Http.href(ShowTodo({id: "a b"})))
  panics(() => Html.node("bad name", [], []))
  panics(() => Html.node("img", [], [text("x")]))
  panics(() => div([Attr.custom("on click", "x")], []))
  panics(() => div([Htmx.target(Htmx.Id("#list"))], []))
  Ok()
}
"##,
        &[],
    );
    assert_eq!(run.status, 0, "{}", run.stderr);
    // One element per line, to read.
    insta::assert_snapshot!(run.stdout.replace("><", ">\n<"));
}

#[test]
fn htmx_4_attributes_and_headers() {
    // T210 (stdlib §5, D133, D134, D191): `Htmx` for htmx 4. Every
    // attribute renders as htmx 4 reads it: requests from routes
    // (`hx-get` and the others, or `hx-action` with `hx-method`), the new
    // swaps, `hx-include`, `hx-sync`, `hx-validate`, `hx-config` and
    // `hx-status:<code>` in HCON with quotes where a value needs them,
    // `:inherited` and `:append`, and `<hx-partial>`. A handler reads
    // `HX-Request`, `HX-Request-Type`, `HX-Source` and `HX-Target`, and
    // answers with `HX-Trigger` (events add up, with details as JSON),
    // `HX-Retarget`, `HX-Reswap` and `HX-Reselect`. Values htmx cannot
    // read panic.
    let run = run(
        "htmx4",
        r##"open Html

@deriving(Http.Route)
type route =
  | @Http.Route.get("/todos") Todos
  | @Http.Route.post("/todos") AddTodo
  | @Http.Route.patch("/todos/:id") SaveTodo({id: int})
  | @Http.Route.delete("/todos/:id") DropTodo({id: int})

let show = (a: Attr.t) => Console.log(div([a], [])->Html.toString)

let panics = (f: () => Attr.t) =>
  switch Task.isolate(f) {
  | Ok(_) => Console.log("no panic")
  | Error(p) => Console.log(p.message)
  }

let handle = (req: Http.request, route: route) =>
  switch route {
  | Todos => {
      let kind = switch Htmx.Request.kind(req) {
      | Some(Htmx.Request.Partial) => "partial"
      | Some(Htmx.Request.Full) => "full"
      | None => "none"
      }
      let source = Htmx.Request.source(req)->Option.map(e => `${e.tag} ${e.id}`)->Option.getOr("-")
      let target = Htmx.Request.target(req)->Option.map(e => `${e.tag} ${e.id}`)->Option.getOr("-")
      Ok(Http.text(`htmx=${Htmx.Request.isHtmx(req)} kind=${kind} source=${source} target=${target} boosted=${Htmx.Request.boosted(req)}`))
    }
  | AddTodo =>
    Ok(
      Http.html(Htmx.partial(Htmx.Id("count"), [text("1")]), ~status=422)
      ->Htmx.Response.retarget(Htmx.Id("errors"))
      ->Htmx.Response.reswap(Htmx.InnerMorph)
      ->Htmx.Response.reselect(Htmx.Css.Class("error"))
      ->Htmx.Response.trigger("invalid")
      ->Htmx.Response.trigger("toast", ~detail=Json.object([("message", Json.string("No title"))]))
      ->Htmx.Response.trigger("counted"),
    )
  | SaveTodo(_) => Ok(Http.text("saved")->Htmx.Response.trigger("saved")->Htmx.Response.trigger("closed"))
  | DropTodo(_) => Ok(Http.noContent())
  }

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(Htmx.version)
  show(Htmx.request(Todos))
  show(Htmx.request(SaveTodo({id: 3})))
  show(Htmx.request(AddTodo))
  show(Htmx.request(DropTodo({id: 3})))
  show(Htmx.action(AddTodo))
  show(Htmx.method(AddTodo))
  for s in [Htmx.InnerHTML, Htmx.OuterHTML, Htmx.BeforeBegin, Htmx.AfterBegin, Htmx.BeforeEnd, Htmx.AfterEnd, Htmx.TextContent, Htmx.InnerMorph, Htmx.OuterMorph, Htmx.OuterSync, Htmx.Delete, Htmx.NoSwap] {
    show(Htmx.swap(s))
  }
  show(Htmx.include_(Htmx.Closest(Htmx.Css.Form)))
  show(Htmx.include_(Htmx.Find(Htmx.Css.Input)))
  for s in [Htmx.Drop, Htmx.Abort, Htmx.Replace, Htmx.QueueFirst, Htmx.QueueLast, Htmx.QueueAll] {
    show(Htmx.sync(Htmx.Closest(Htmx.Css.Form), s))
  }
  show(Htmx.validate(true))
  show(Htmx.config(~timeout=Duration.seconds(5), ~credentials=Htmx.SameOrigin, ~cache=Htmx.NoStore, ~redirect=Http.Redirect.Manual, ~referrer="no-referrer", ~integrity="sha384-abc", ~validate=false))
  show(Htmx.config())
  show(Htmx.status("422", ~swap=Htmx.InnerHTML, ~target=Htmx.Id("errors"), ~select=Htmx.Css.Id("validation-errors")))
  show(Htmx.status("50x", ~target=Htmx.Closest(Htmx.Css.Tr), ~transition=true))
  show(Htmx.status("5xx", ~swap=Htmx.NoSwap))
  show(Htmx.status("4xx", ~select=Htmx.Css.AttributeIs("name", "x")))
  show(Htmx.status("4xx", ~select=Htmx.Css.AttributeIs("title", "' \" x")))
  show(Htmx.inherited(Htmx.confirm("Sure?")))
  show(Htmx.inherited(Htmx.boost(true)))
  show(Htmx.append(Htmx.vals(Json.object([("draft", Json.bool(true))]))))
  show(Htmx.inherited(Htmx.append(Htmx.indicator(Htmx.Id("spinner")))))
  show(Htmx.inherited(Htmx.swap(Htmx.OuterMorph)))
  Console.log(Htmx.partial(Htmx.Id("messages"), ~swap=Htmx.BeforeEnd, [div([class("message")], [text("New <message>")])])->Html.toString)
  Console.log(Htmx.partial(Htmx.Closest(Htmx.Css.Li), [])->Html.toString)
  panics(() => Htmx.status("422 ", ~swap=Htmx.NoSwap))
  panics(() => Htmx.status("6xx", ~swap=Htmx.NoSwap))
  panics(() => Htmx.status("4x2", ~swap=Htmx.NoSwap))
  panics(() => Htmx.inherited(Attr.id("x")))
  panics(() => Htmx.inherited(Htmx.inherited(Htmx.confirm("?"))))
  panics(() => Htmx.append(Htmx.append(Htmx.confirm("?"))))
  panics(() => Htmx.inherited(Attr.none))
  panics(() => Htmx.sync(Htmx.Id("1st"), Htmx.Drop))

  let app = Http.router()->Http.routes(handle)
  let ask = (label: string, req: Http.request) => {
    let res = Http.test(app, req)
    let hx = res.headers->Http.Headers.entries->Array.filter(((n, _)) => n->String.startsWith("hx-"))
    Console.log(`${label}: ${res.status} ${Http.Response.text(res)} ${hx}`)
  }
  ask("plain", Http.Request.get("/todos"))
  ask("htmx", Http.Request.get("/todos", ~headers=[("HX-Request", "true"), ("HX-Request-Type", "partial"), ("HX-Source", "button#load%20more"), ("HX-Target", "ul"), ("HX-Boosted", "true")]))
  ask("full", Http.Request.get("/todos", ~headers=[("HX-Request", "true"), ("HX-Request-Type", "full"), ("HX-Source", "a")]))
  ask("add", Http.Request.post("/todos"))
  ask("save", Http.Request.patch("/todos/3"))
  ask("drop", Http.Request.delete("/todos/3"))
  let saved = Http.text("x")->Htmx.Response.trigger("saved")
  switch Task.isolate(() => saved->Htmx.Response.trigger("a,b")) {
  | Ok(_) => Console.log("no panic")
  | Error(p) => Console.log(p.message)
  }
  Ok()
}
"##,
        &[],
    );
    assert_eq!(run.status, 0, "{}", run.stderr);
    insta::assert_snapshot!(run.stdout);
}

#[test]
fn query_routes_and_htmx_script() {
    // T243 (D191): `QUERY` is a method like the others. A route written as
    // a string (`Http.query`) and a typed one (`@Http.Route.query`) answer
    // a `QUERY` request with its body and a 405 with `allow` for another
    // method on the same path; `Htmx.request` writes `hx-query` and
    // `Htmx.method` `query`; `Http.Route.parse` reads the route back; and
    // `Htmx.script()` is the CDN tag of `Htmx.version`, with `integrity`
    // and `crossorigin` (no copy of `htmx.js` comes with the compiler).
    let run = run(
        "queryroutes",
        r##"open Html

@deriving(Http.Route)
type route =
  | @Http.Route.get("/people") People
  | @Http.Route.query("/people/search") Search({limit?: int})

let handle = (req: Http.request, route: route) =>
  switch route {
  | People => Ok(Http.text("people"))
  | Search({limit}) => Ok(Http.text(`search ${limit} ${Http.Request.text(req)}`))
  }

let app =
  Http.router()
  ->Http.query("/raw", req => Ok(Http.text(`raw ${Http.Request.text(req)}`)))
  ->Http.routes(handle)

let show = (label: string, req: Http.request) => {
  let res = Http.test(app, req)
  let allow = res.headers->Http.Headers.get("allow")->Option.getOr("-")
  Console.log(`${label}: ${res.status} ${Http.Response.text(res)} allow=${allow}`)
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let search = Search({limit: 5})
  Console.log(Http.href(search))
  Console.log(Http.Route.method(search))
  Console.log(div([Htmx.request(search)], [])->Html.toString)
  Console.log(div([Htmx.method(search)], [])->Html.toString)
  Console.log(Http.Route.parse(Http.Request.query("/people/search?limit=5")) == Some(search))
  Console.log(Http.Route.parse(Http.Request.get("/people/search?limit=5")) == Some(search))
  show("raw", Http.Request.query("/raw", ~body="name=ana"))
  show("raw get", Http.Request.get("/raw"))
  show("raw post", Http.Request.post("/raw"))
  show("typed", Http.Request.query("/people/search?limit=5", ~body="q=a"))
  show("typed no limit", Http.Request.query("/people/search"))
  show("typed get", Http.Request.get("/people/search"))
  show("people query", Http.Request.query("/people"))
  show("nowhere", Http.Request.query("/nowhere"))
  Console.log(Htmx.script()->Html.toString)
  Ok()
}
"##,
        &[],
    );
    assert_eq!(run.status, 0, "{}", run.stderr);
    insta::assert_snapshot!(run.stdout);
}

#[test]
fn htmx_4_extensions() {
    // T211 (stdlib §5, D134, D191, D193): each extension of htmx 4 is a
    // module of `Htmx` with the `script` tag of its file on jsDelivr
    // (`integrity`, `crossorigin`, `defer`), and its attributes render as
    // the extension reads them: `hx-sse:connect` and `hx-multipart:connect`
    // from a `GET` route, `hx-preload` with htmx's own events or one with a
    // timeout, `hx-history`, `hx-head`, `hx-targets`, `hx-pending` and
    // `hx-live`. `Upsert` and `Download` are swaps like the others, also in
    // `<hx-partial>`, `hx-status` and `HX-Reswap`, and `HX-Download` names
    // a route. A route that is not a `GET`, an id or an event name htmx
    // cannot read panic.
    let run = run(
        "htmxext",
        r##"open Html

@deriving(Http.Route)
type route =
  | @Http.Route.get("/events") Events
  | @Http.Route.get("/feed") Feed
  | @Http.Route.post("/save") Save
  | @Http.Route.get("/reports/:id") Report({id: int})

let show = (a: Attr.t) => Console.log(div([a], [])->Html.toString)

let panics = (f: () => 'a) =>
  switch Task.isolate(f) {
  | Ok(_) => Console.log("no panic")
  | Error(p) => Console.log(p.message)
  }

let handle = (_req: Http.request, route: route) =>
  switch route {
  | Save =>
    Ok(
      Http.html(text("Your report is coming"))
      ->Htmx.Download.file(Report({id: 7}))
      ->Htmx.Response.reswap(Htmx.Upsert),
    )
  | _ => Ok(Http.html(text("other")))
  }

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let page = head(
    [],
    [
      Htmx.script(),
      Htmx.Sse.script(),
      Htmx.Multipart.script(),
      Htmx.Preload.script(),
      Htmx.HistoryCache.script(),
      Htmx.Head.script(),
      Htmx.Targets.script(),
      Htmx.Download.script(),
      Htmx.Pending.script(),
      Htmx.Upsert.script(),
      Htmx.Live.script(),
    ],
  )
  Console.log(page->Html.toString->String.replaceAll("><", ">\n<"))
  show(Htmx.Sse.connect(Events))
  show(Htmx.Sse.close("done"))
  show(Htmx.Multipart.connect(Feed))
  show(Htmx.Multipart.close("done"))
  show(Htmx.Preload.on())
  show(Htmx.Preload.on(~event=Htmx.Preload.Mousedown))
  show(Htmx.Preload.on(~event=Htmx.Preload.Mouseover, ~timeout=Duration.seconds(2)))
  show(Htmx.Preload.on(~event=Htmx.Preload.Focus))
  show(Htmx.Preload.on(~event=Htmx.Preload.Event("touchend")))
  show(Htmx.Preload.on(~timeout=Duration.milliseconds(1500)))
  show(Htmx.inherited(Htmx.Preload.on()))
  show(Htmx.HistoryCache.exclude())
  show(Htmx.Head.merge())
  show(Htmx.Head.append())
  show(Htmx.Head.reEval())
  show(Htmx.Targets.all(Htmx.Find(Htmx.Css.Class("status"))))
  show(Htmx.inherited(Htmx.Targets.all(Htmx.Closest(Htmx.Css.Section))))
  show(Htmx.Pending.show("sending"))
  show(Htmx.Live.unchecked("this.textContent = `${data.count} left`"))
  show(Htmx.swap(Htmx.Upsert))
  show(Htmx.swap(Htmx.Download))
  show(Htmx.status("2xx", ~swap=Htmx.Download))
  Console.log(Htmx.partial(Htmx.Id("items"), ~swap=Htmx.Upsert, [li([Attr.id("item-2")], [text("2")])])->Html.toString)
  let res = Http.test(Http.router()->Http.routes(handle), Http.Request.post("/save"))
  let hx = res.headers->Http.Headers.entries->Array.filter(((n, _)) => n->String.startsWith("hx-"))
  Console.log(`save: ${res.status} ${Http.Response.text(res)} ${hx}`)
  panics(() => Htmx.Sse.connect(Save))
  panics(() => Htmx.Multipart.connect(Save))
  panics(() => Http.text("x")->Htmx.Download.file(Save))
  panics(() => Htmx.Sse.close("a b"))
  panics(() => Htmx.Multipart.close(""))
  panics(() => Htmx.Preload.on(~event=Htmx.Preload.Event("a,b")))
  panics(() => Htmx.Pending.show("1st"))
  panics(() => Htmx.Targets.all(Htmx.Id("no id")))
  Ok()
}
"##,
        &[],
    );
    assert_eq!(run.status, 0, "{}", run.stderr);
    insta::assert_snapshot!(run.stdout);
}

#[test]
fn htmx_live_and_selectors() {
    // T244 (stdlib §5, D134, D193): `Htmx.Live` writes the expressions of
    // hx-live from types: bindings (`class`, `hidden`, `text`) over a
    // `state` (`Class`, `Aria`, `Data`, and `at` another element) and a
    // `cond` (`Is`, `Not`, `Equals`), and the actions `toggle` and `take`
    // as `hx-on:<event>`. Every text in an expression is a JavaScript
    // string written by `Json.print`, so a quote, a backslash or
    // `</script>` stays inside it. A target of `at` is any `Htmx.target`,
    // `Find` as `q("... in this")` (T245, D194). What hx-live cannot read
    // and a name HTML would change panic when rendered.
    let run = run(
        "htmxlive",
        r##"open Html

let show = (a: Attr.t) => Console.log(div([a], [])->Html.toString)

let panics = (f: () => 'a) =>
  switch Task.isolate(f) {
  | Ok(_) => Console.log("no panic")
  | Error(p) => Console.log(p.message)
  }

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let count = Htmx.Live.Data("count")
  let on = Htmx.Live.Is(Htmx.Live.Data("open"))
  let busy = Htmx.Live.Equals(Htmx.Live.Data("state"), Json.string("busy"))
  Console.log("-- bindings")
  show(Htmx.Live.text(count))
  show(Htmx.Live.text(Htmx.Live.Data("first-name")))
  show(Htmx.Live.text(Htmx.Live.Aria("valuenow")))
  show(Htmx.Live.text(Htmx.Live.Class("done")))
  show(Htmx.Live.hidden(Htmx.Live.Not(on)))
  show(Htmx.Live.hidden(on))
  show(Htmx.Live.hidden(Htmx.Live.Is(Htmx.Live.Aria("expanded"))))
  show(Htmx.Live.hidden(Htmx.Live.Not(Htmx.Live.Is(Htmx.Live.Aria("expanded")))))
  show(Htmx.Live.hidden(Htmx.Live.Not(Htmx.Live.Is(Htmx.Live.Class("loaded")))))
  show(Htmx.Live.hidden(Htmx.Live.Equals(count, Json.int(0))))
  show(Htmx.Live.hidden(Htmx.Live.Not(Htmx.Live.Equals(count, Json.int(0)))))
  show(Htmx.Live.hidden(Htmx.Live.Not(Htmx.Live.Not(Htmx.Live.Is(Htmx.Live.Class("a"))))))
  show(Htmx.Live.class("active", Htmx.Live.Is(Htmx.Live.Aria("selected"))))
  show(Htmx.Live.class("is-busy", busy))
  show(Htmx.Live.class("empty", Htmx.Live.Equals(count, Json.null)))
  Console.log("-- at")
  show(Htmx.Live.text(Htmx.Live.at(Htmx.Id("cart"), count)))
  show(Htmx.Live.text(Htmx.Live.at(Htmx.This, count)))
  show(Htmx.Live.hidden(Htmx.Live.Is(Htmx.Live.at(Htmx.Closest(Htmx.Css.Li), Htmx.Live.Class("done")))))
  show(Htmx.Live.hidden(Htmx.Live.Is(Htmx.Live.at(Htmx.Next(Htmx.Css.Class("panel")), Htmx.Live.Data("open")))))
  show(Htmx.Live.hidden(Htmx.Live.Is(Htmx.Live.at(Htmx.Previous(Htmx.Css.H2), Htmx.Live.Aria("expanded")))))
  show(Htmx.Live.text(Htmx.Live.at(Htmx.Matches(Htmx.Css.Attribute("data-cart")), count)))
  show(Htmx.Live.text(Htmx.Live.at(Htmx.Find(Htmx.Css.Class("count")), count)))
  show(Htmx.Live.text(Htmx.Live.at(Htmx.Find(Htmx.Css.Any([Htmx.Css.Output, Htmx.Css.Class("n")])), count)))
  show(Htmx.Live.hidden(Htmx.Live.Not(Htmx.Live.Is(Htmx.Live.At(Htmx.Id("menu"), Htmx.Live.Aria("expanded"))))))
  Console.log("-- actions")
  show(Htmx.Live.toggle(~on=Htmx.Click, Htmx.Live.Class("open")))
  show(Htmx.Live.toggle(~on=Htmx.Click, Htmx.Live.Aria("expanded")))
  show(Htmx.Live.toggle(~on=Htmx.Change, Htmx.Live.Data("open")))
  show(Htmx.Live.toggle(~on=Htmx.Click, Htmx.Live.Data("view"), ~values=["grid", "list", "table"]))
  show(Htmx.Live.toggle(~on=Htmx.Click, Htmx.Live.Data("open"), ~values=["on", ""]))
  show(Htmx.Live.toggle(~on=Htmx.Click, Htmx.Live.Class("size"), ~values=["sm", "md", "lg"]))
  show(Htmx.Live.toggle(~on=Htmx.Event("toolbar:open"), Htmx.Live.at(Htmx.Id("menu"), Htmx.Live.Aria("expanded"))))
  show(Htmx.Live.toggle(~on=Htmx.Event("htmx:after:swap"), Htmx.Live.Class("fresh")))
  show(Htmx.Live.toggle(~on=Htmx.Load, Htmx.Live.Class("loaded")))
  show(Htmx.Live.toggle(~on=Htmx.Revealed, Htmx.Live.Class("seen")))
  show(Htmx.Live.toggle(~on=Htmx.Submit, Htmx.Live.Class("sent")))
  show(Htmx.Live.toggle(~on=Htmx.Input, Htmx.Live.at(Htmx.Closest(Htmx.Css.Form), Htmx.Live.Data("dirty"))))
  show(Htmx.Live.toggle(~on=Htmx.Click, Htmx.Live.at(Htmx.Find(Htmx.Css.Details), Htmx.Live.Data("open"))))
  show(Htmx.Live.take(~on=Htmx.Click, Htmx.Live.Class("active")))
  show(Htmx.Live.take(~on=Htmx.Click, Htmx.Live.Aria("selected")))
  show(Htmx.Live.take(~on=Htmx.Click, Htmx.Live.Data("current"), ~among=Htmx.Css.Descendant(Htmx.Css.Nav, Htmx.Css.A)))
  show(Htmx.Live.take(~on=Htmx.Click, Htmx.Live.Class("active"), ~among=Htmx.Css.Class("tab")))
  show(Htmx.Live.take(~on=Htmx.Click, Htmx.Live.at(Htmx.Id("first"), Htmx.Live.Class("active")), ~among=Htmx.Css.Class("tab")))
  show(Htmx.Live.unchecked("this.textContent = `${data.count} left`"))
  Console.log("-- text stays in its string")
  let hostile = "a\"b\\c'd</script><b>`${x}"
  show(Htmx.Live.hidden(Htmx.Live.Equals(Htmx.Live.Data("name"), Json.string(hostile))))
  show(Htmx.Live.hidden(Htmx.Live.Equals(Htmx.Live.Data("name"), Json.array([hostile, "ok"], Json.string))))
  show(Htmx.Live.hidden(Htmx.Live.Is(Htmx.Live.Class(hostile))))
  show(Htmx.Live.text(Htmx.Live.at(Htmx.Matches(Htmx.Css.Class(hostile)), count)))
  show(Htmx.Live.text(Htmx.Live.at(Htmx.Matches(Htmx.Css.AttributeIs("title", hostile)), count)))
  show(Htmx.Live.text(Htmx.Live.at(Htmx.Matches(Htmx.Css.Child(Htmx.Css.And([Htmx.Css.A, Htmx.Css.AttributeIs("title", "x")]), Htmx.Css.B)), count)))
  show(Htmx.Live.toggle(~on=Htmx.Click, Htmx.Live.Class(hostile)))
  show(Htmx.Live.toggle(~on=Htmx.Click, Htmx.Live.Data("view"), ~values=[hostile, "list"]))
  show(Htmx.Live.take(~on=Htmx.Click, Htmx.Live.Class("active"), ~among=Htmx.Css.Class(hostile)))
  Console.log("-- matches")
  show(Htmx.target(Htmx.Matches(Htmx.Css.Child(Htmx.Css.Class("alert"), Htmx.Css.P))))
  show(Htmx.indicator(Htmx.Matches(Htmx.Css.Class("spinner"))))
  show(Htmx.include_(Htmx.Matches(Htmx.Css.Any([Htmx.Css.AttributeIs("name", "csrf"), Htmx.Css.Id("token")]))))
  show(Htmx.sync(Htmx.Matches(Htmx.Css.And([Htmx.Css.Form, Htmx.Css.Class("search")])), Htmx.Abort))
  show(Htmx.status("4xx", ~target=Htmx.Matches(Htmx.Css.Class("errors")), ~select=Htmx.Css.Class("msg")))
  show(Htmx.status("5xx", ~target=Htmx.Matches(Htmx.Css.Descendant(Htmx.Css.Ul, Htmx.Css.Li))))
  show(Htmx.Targets.all(Htmx.Matches(Htmx.Css.Class("alert-box"))))
  show(Htmx.Targets.all(Htmx.Matches(Htmx.Css.Body)))
  Console.log(Htmx.partial(Htmx.Matches(Htmx.Css.Class("counter")), [text("5")])->Html.toString)
  let res = Http.html(text("x"))->Htmx.Response.retarget(Htmx.Matches(Htmx.Css.Class("alert")))
  Console.log(res.headers->Http.Headers.get("hx-retarget"))
  Console.log("-- panics")
  panics(() => show(Htmx.Live.text(Htmx.Live.at(Htmx.Id("a"), Htmx.Live.At(Htmx.Id("b"), count)))))
  panics(() => show(Htmx.Live.text(Htmx.Live.at(Htmx.Id("no id"), count))))
  panics(() => show(Htmx.Live.text(Htmx.Live.Class(""))))
  panics(() => show(Htmx.Live.text(Htmx.Live.Data("Count"))))
  panics(() => show(Htmx.Live.text(Htmx.Live.Aria("a b"))))
  panics(() => show(Htmx.Live.hidden(Htmx.Live.Is(Htmx.Live.Class("a b")))))
  panics(() => show(Htmx.Live.class("Active", on)))
  panics(() => show(Htmx.Live.class("a b", on)))
  panics(() => show(Htmx.Live.class("", on)))
  panics(() => show(Htmx.Live.toggle(~on=Htmx.Event("Click"), Htmx.Live.Class("a"))))
  panics(() => show(Htmx.Live.toggle(~on=Htmx.Event("a b"), Htmx.Live.Class("a"))))
  panics(() => show(Htmx.Live.toggle(~on=Htmx.Event(""), Htmx.Live.Class("a"))))
  panics(() => show(Htmx.Live.toggle(~on=Htmx.Every(Duration.seconds(1)), Htmx.Live.Class("a"))))
  panics(() => show(Htmx.Live.toggle(~on=Htmx.Click, Htmx.Live.Class(".a"))))
  panics(() => show(Htmx.Live.toggle(~on=Htmx.Click, Htmx.Live.Data("view"), ~values=["a"])))
  panics(() => show(Htmx.Live.toggle(~on=Htmx.Click, Htmx.Live.Data("view"), ~values=[])))
  panics(() => show(Htmx.Live.take(~on=Htmx.Click, Htmx.Live.Class("a"), ~among=Htmx.Css.Class(""))))
  panics(() => show(Htmx.Live.take(~on=Htmx.Click, Htmx.Live.Class("a"), ~among=Htmx.Css.Any([]))))
  panics(() => show(Htmx.Live.text(Htmx.Live.at(Htmx.Find(Htmx.Css.And([])), count))))
  panics(() => show(Htmx.target(Htmx.Matches(Htmx.Css.Class("a b")))))
  panics(() => show(Htmx.target(Htmx.Closest(Htmx.Css.Id("a\nb")))))
  panics(() => Htmx.Response.retarget(Http.text("x"), Htmx.Matches(Htmx.Css.Any([]))))
  Ok()
}
"##,
        &[],
    );
    assert_eq!(run.status, 0, "{}", run.stderr);
    insta::assert_snapshot!(run.stdout);
}

#[test]
fn http_cookies() {
    // T212 (stdlib §5, D135, D197): `Http.Cookie` reads a request's
    // cookies and sets them on a response, `HttpOnly` and `SameSite=Lax`
    // unless told otherwise; a signed cookie is `exp.value.mac`, an HMAC
    // of its name under a key (`Http.Cookie.key`), which refuses a value
    // that was changed, a cookie moved to another name, another key and a
    // cookie that has expired, and takes a key before the current one.
    let run = run(
        "httpcookies",
        r##"let secret = Bytes.fromString("0123456789abcdef0123456789abcdef")
let other = Bytes.fromString("fedcba9876543210fedcba9876543210")

let headersOf = (res: Http.response) =>
  res.headers->Http.Headers.entries->Array.filter(((n, _)) => n == "set-cookie")->Array.map(((_, v)) => v)

let show = (res: Http.response) =>
  for line in headersOf(res) { Console.log(`  ${line}`) }

let panics = (f: () => 'a) =>
  switch Task.isolate(f) {
  | Ok(_) => Console.log("no panic")
  | Error(p) => Console.log(p.message)
  }

// The request a browser sends back for the cookies a response set.
let back = (res: Http.response): Http.request => {
  let pairs = headersOf(res)->Array.map(h => h->String.split(";")->Array.unsafeGet(0))
  Http.Request.get("/", ~headers=[("cookie", pairs->Array.join("; "))])
}

let key = (raw: bytes) =>
  switch Http.Cookie.key(raw) {
  | Ok(k) => k
  | Error(e) => panic(Http.Cookie.message(e))
  }

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let res = Http.text("ok")
  Console.log("-- set")
  show(res->Http.Cookie.set("theme", "dark"))
  show(res->Http.Cookie.set("id", "7", ~maxAge=Duration.seconds(3600), ~path="/app", ~domain="hex.sh", ~sameSite=Http.Cookie.Strict, ~secure=true))
  show(res->Http.Cookie.set("t", "x", ~httpOnly=false, ~sameSite=Http.Cookie.CrossSite, ~secure=true))
  show(res->Http.Cookie.set("__Host-sid", "s", ~secure=true))
  show(res->Http.Cookie.set("q", "a b; c=d, é\"\\"))
  show(res->Http.Cookie.set("m", "x", ~maxAge=Duration.milliseconds(1999)))
  Console.log("-- several cookies in one response")
  let many =
    res
    ->Http.Cookie.set("a", "1")
    ->Http.Cookie.set("b", "2")
    ->Http.Cookie.set("a", "3")
    ->Http.Cookie.set("a", "4", ~path="/x")
    ->Http.Cookie.delete("b")
    ->Http.Cookie.delete("c", ~path="/x", ~domain="hex.sh")
  show(many)
  Console.log(many.headers->Http.Headers.get("content-type"))
  Console.log("-- read")
  let req = Http.Request.get("/", ~headers=[("cookie", "theme=dark; q=a%20b%3B; theme=light; bad; =x; quoted=\"hi\"; broken=%zz"), ("cookie", "late=1")])
  let all = Http.Cookie.all(req)
  Console.log(all->Map.entries)
  Console.log(Http.Cookie.get(req, "q"))
  Console.log(Http.Cookie.get(req, "none"))
  Console.log(Http.Cookie.get(Http.Request.get("/"), "theme"))
  Console.log("-- signed")
  let k = key(secret)
  let signed = res->Http.Cookie.setSigned(k, "user", "ann", ~now=1000000)
  show(signed)
  Console.log(Http.Cookie.getSigned(back(signed), k, "user"))
  let timed = res->Http.Cookie.setSigned(k, "user", "a.n n;é", ~maxAge=Duration.seconds(60), ~now=1000000)
  show(timed)
  Console.log(Http.Cookie.getSigned(back(timed), k, "user", ~now=1000000))
  Console.log(Http.Cookie.getSigned(back(timed), k, "user", ~now=1059999))
  Console.log(Http.Cookie.getSigned(back(timed), k, "user", ~now=1060000))
  Console.log("-- altered")
  let line = headersOf(signed)->Array.unsafeGet(0)->String.split(";")->Array.unsafeGet(0)
  let tamper = (cookie: string) => Http.Request.get("/", ~headers=[("cookie", cookie)])
  Console.log(Http.Cookie.getSigned(tamper(line->String.replace("ann", "bob")), k, "user"))
  Console.log(Http.Cookie.getSigned(tamper(line->String.replace("user=", "user=1.")), k, "user"))
  let lastDot = line->String.lastIndexOf(".")->Option.getOr(0)
  let cut = line->String.unsafeSlice(0, lastDot + 5)
  Console.log(Http.Cookie.getSigned(tamper(cut), k, "user"))
  let last = String.unsafeSlice(line, String.length(line) - 1, String.length(line))
  let swapped = if last == "A" { "B" } else { "A" }
  let flipped = String.unsafeSlice(line, 0, String.length(line) - 1)
  Console.log(Http.Cookie.getSigned(tamper(`${flipped}${swapped}`), k, "user"))
  Console.log(Http.Cookie.getSigned(tamper("user=garbage"), k, "user"))
  Console.log(Http.Cookie.getSigned(tamper("user=a.b.c"), k, "user"))
  Console.log(Http.Cookie.getSigned(tamper("user=."), k, "user"))
  Console.log(Http.Cookie.getSigned(tamper(""), k, "user"))
  Console.log("-- another key, and a key before")
  let changed = key(other)
  Console.log(Http.Cookie.getSigned(back(signed), changed, "user"))
  let Ok(rotated) = Http.Cookie.key(other, ~previous=[secret]) else { return Ok() }
  Console.log(Http.Cookie.getSigned(back(signed), rotated, "user"))
  let renewed = res->Http.Cookie.setSigned(rotated, "user", "ann", ~now=1000000)
  Console.log(Http.Cookie.getSigned(back(renewed), rotated, "user"))
  Console.log(Http.Cookie.getSigned(back(renewed), k, "user"))
  Console.log(Http.Cookie.getSigned(back(renewed), changed, "user"))
  Console.log("-- another name")
  let moved = Http.Request.get("/", ~headers=[("cookie", line->String.replace("user=", "admin="))])
  Console.log(Http.Cookie.getSigned(moved, k, "admin"))
  Console.log("-- sign and unsign")
  let text = Http.Cookie.sign(k, ~context="component/counter", "{\"n\":1}")
  Console.log(text)
  Console.log(Http.Cookie.unsign(k, ~context="component/counter", text))
  Console.log(Http.Cookie.unsign(k, ~context="component/other", text))
  Console.log(Http.Cookie.unsign(changed, ~context="component/counter", text))
  Console.log(Http.Cookie.unsign(rotated, ~context="component/counter", text))
  Console.log(Http.Cookie.unsign(k, ~context="component/counter", "{\"n\":2}." ))
  Console.log("-- keys")
  let text = "0123456789abcdef0123456789abcdef"
  let fromEnv = (vars: array<(string, string)>) =>
    Env.withVars(vars, () => Http.Cookie.keyFromEnv())
  let said = (r: result<Http.Cookie.key, Http.Cookie.cookieError>) =>
    switch r {
    | Ok(_) => "ok"
    | Error(e) => `${e}`
    }
  Console.log(said(fromEnv([])))
  Console.log(said(fromEnv([("HEX_COOKIE_KEY", "")])))
  Console.log(said(fromEnv([("HEX_COOKIE_KEY", " , ")])))
  Console.log(said(fromEnv([("HEX_COOKIE_KEY", "short")])))
  Console.log(said(fromEnv([("HEX_COOKIE_KEY", text)])))
  Console.log(said(fromEnv([("HEX_COOKIE_KEY", `${text}, fedcba9876543210fedcba9876543210`)])))
  Console.log(said(fromEnv([("HEX_COOKIE_KEY", `${text},short`)])))
  Console.log(said(Env.withVars([("LINKS_KEY", text)], () => Http.Cookie.keyFromEnv(~name="LINKS_KEY"))))
  Console.log(said(Env.withVars([], () => Http.Cookie.keyFromEnv(~name="LINKS_KEY"))))
  let envKey = Env.withVars([("HEX_COOKIE_KEY", `fedcba9876543210fedcba9876543210,${text}`)], () => Http.Cookie.keyFromEnv())
  let Ok(fromList) = envKey else { return Ok() }
  Console.log(Http.Cookie.getSigned(back(signed), fromList, "user"))
  Console.log(said(Http.Cookie.key(Bytes.alloc(31))))
  Console.log("-- panics")
  panics(() => res->Http.Cookie.set("", "x"))
  panics(() => res->Http.Cookie.set("a b", "x"))
  panics(() => res->Http.Cookie.set("a;b", "x"))
  panics(() => res->Http.Cookie.set("é", "x"))
  panics(() => res->Http.Cookie.set("a", "x", ~sameSite=Http.Cookie.CrossSite))
  panics(() => res->Http.Cookie.set("__Host-a", "x"))
  panics(() => res->Http.Cookie.set("__Host-a", "x", ~secure=true, ~path="/a"))
  panics(() => res->Http.Cookie.set("__host-a", "x", ~secure=true, ~domain="hex.sh"))
  panics(() => res->Http.Cookie.set("__Secure-a", "x"))
  panics(() => res->Http.Cookie.set("a", "x", ~maxAge=Duration.seconds(-1)))
  panics(() => res->Http.Cookie.set("a", "x", ~path="/a;b"))
  panics(() => res->Http.Cookie.set("a", "x", ~path=""))
  panics(() => res->Http.Cookie.set("a", "x", ~path="/a\u{d}\nset-cookie: b=1"))
  panics(() => res->Http.Cookie.set("a", "x", ~domain="hex.sh; Path=/x"))
  panics(() => res->Http.Cookie.set("a", "x", ~domain=""))
  panics(() => res->Http.Cookie.delete("__Host-a"))
  panics(() => res->Http.Cookie.setSigned(k, "a b", "x"))
  panics(() => Http.Cookie.sign(k, ~context="a\nb", "x"))
  panics(() => Http.Cookie.unsign(k, ~context="a\nb", "x.y"))
  Ok()
}
"##,
        &[],
    );
    assert_eq!(run.status, 0, "{}", run.stderr);
    insta::assert_snapshot!(run.stdout);
}

#[test]
fn http_streams_events_and_parts() {
    // T213 (stdlib §5, D135, D193, D199): `Http.stream` answers with the
    // bytes a channel gives, `Http.sse` with server-sent events and
    // `Http.multipart` with the parts htmx 4's `hx-multipart` swaps in,
    // each fed by a function the server runs beside the answer. Through
    // `Http.test`: the events and parts as a browser reads them, the
    // bytes on the wire, `Last-Event-ID` and `HX-Last-Part-ID` to go on
    // where a client was, keepalive comments, a client that goes away (the
    // feed is cancelled, and a publisher's `trySend` gives `Closed`), a
    // feed that panics, and every panic of the API.
    let run = run(
        "httpstreams",
        r##"open Html

@deriving(Http.Route)
type route =
  | @Http.Route.get("/") Home
  | @Http.Route.get("/clock") Clock
  | @Http.Route.get("/feed") Feed
  | @Http.Route.get("/raw") Raw
  | @Http.Route.get("/quiet") Quiet
  | @Http.Route.get("/broken") Broken
  | @Http.Route.get("/ticks") Ticks
  | @Http.Route.get("/news") News
  | @Http.Route.get("/bad") Bad

let panics = (f: () => 'a) =>
  switch Task.isolate(f) {
  | Ok(_) => Console.log("no panic")
  | Error(p) => Console.log(p.message)
  }

// Bytes as a JSON string, so line ends show.
let shown = (b: bytes): string => Json.print(Json.string(Bytes.toString(b)->Result.getOr("?")))

let showEvent = (e: Http.Sse.event) =>
  Console.log(`  id=${e.id} event=${e.event} retry=${e.retry} data=${Json.print(Json.string(e.data))}`)

let showPart = (res: Http.response) => {
  let headers = res.headers->Http.Headers.entries->Array.map(((n, v)) => `${n}: ${v}`)
  Console.log(`  ${headers->Array.join(" | ")} || ${res->Http.Response.text}`)
}

let get = (path: string, ~headers: array<(string, string)>=[]) =>
  Http.Request.get(path, ~headers)

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let ticks = Shared.make(0)
  let subscribers: Shared.t<array<Channel.sender<Http.Sse.event>>> = Shared.make([])
  let handle = (req: Http.request, route: route) =>
    switch route {
    | Home =>
      Ok(
        Http.html(
          body(
            [],
            [
              div([Htmx.Sse.connect(Clock), Htmx.Sse.close("done")], []),
              div([Htmx.Multipart.connect(Feed)], []),
            ],
          ),
        ),
      )
    | Clock => {
      let from = Http.Sse.lastEventId(req)->Option.flatMap(Int.parse(_))->Option.getOr(0)
      let (tx, rx) = Channel.bounded(2)
      Ok(Http.sse(rx, ~feed=() => {
        for i in from + 1 to from + 3 {
          tx->Channel.send(Http.Sse.html(p([], [text(`tick ${i}`)]), ~id=`${i}`))
        }
        tx->Channel.send(Http.Sse.message("two\nlines\u{d}\nthree", ~event="note", ~retry=Duration.seconds(3)))
        tx->Channel.send(Http.Sse.message("", ~event="done"))
      }))
    }
    | Feed => {
      let from = Http.Multipart.lastPartId(req)->Option.flatMap(Int.parse(_))->Option.getOr(0)
      let (tx, rx) = Channel.bounded(2)
      Ok(Http.multipart(rx, ~feed=() => {
        for i in from + 1 to from + 2 {
          let part = Http.html(li([], [text(`item ${i}`)]))->Htmx.Response.retarget(Htmx.Id("list"))
          tx->Channel.send(Http.Multipart.part(part, ~id=`${i}`))
        }
        tx->Channel.send(Http.html(text("caf\u{e9}"))->Htmx.Response.trigger("loaded"))
      }))
    }
    | Raw => {
      let (tx, rx) = Channel.bounded(1)
      Ok(Http.stream(rx, ~status=201, ~headers=[("Content-Type", "text/plain")], ~feed=() => {
        for word in ["one", "", "two"] { tx->Channel.send(Bytes.fromString(word)) }
      }))
    }
    | Quiet => {
      let (tx, rx) = Channel.bounded(1)
      Ok(Http.sse(rx, ~keepAlive=Duration.milliseconds(20), ~feed=() => {
        Task.sleep(~ms=150)
        tx->Channel.send(Http.Sse.message("late"))
      }))
    }
    | Broken => {
      let (tx, rx) = Channel.bounded(1)
      Ok(Http.sse(rx, ~feed=() => {
        tx->Channel.send(Http.Sse.message("first"))
        panic("the feed broke")
      }))
    }
    | Ticks => {
      let (tx, rx) = Channel.bounded(1)
      Ok(Http.sse(rx, ~feed=() => {
        while true {
          let n = Shared.update(ticks, n => n + 1)
          tx->Channel.send(Http.Sse.message(`${n}`))
        }
      }))
    }
    | News => {
      let (tx, rx) = Channel.bounded(4)
      let _ = Shared.update(subscribers, s => Array.concat(s, [tx]))
      Ok(Http.sse(rx))
    }
    | Bad => {
      let (tx, rx) = Channel.bounded(1)
      Ok(Http.sse(rx, ~feed=() => {
        tx->Channel.send({event: Some("a\nb"), data: "x", id: None, retry: None})
      }))
    }
    }
  let app = Http.router()->Http.routes(handle)

  Console.log("the page:")
  Console.log(Http.test(app, get("/"))->Http.Response.text)

  Console.log("events:")
  let res = Http.test(app, get("/clock"))
  for (n, v) in Http.Headers.entries(res.headers) { Console.log(`  ${n}: ${v}`) }
  Http.Sse.events(res, ~count=10)->Array.forEach(showEvent)
  Console.log("after Last-Event-ID: 41, two of them:")
  Http.Sse.events(Http.test(app, get("/clock", ~headers=[("Last-Event-ID", "41")])), ~count=2)
  ->Array.forEach(showEvent)
  Console.log("on the wire:")
  Http.Response.parts(Http.test(app, get("/clock")), ~count=10)
  ->Array.forEach(part => Console.log(`  ${shown(part)}`))

  Console.log("parts:")
  let res = Http.test(app, get("/feed"))
  let contentType = Http.Headers.get(res.headers, "content-type")->Option.getOr("")
  Console.log(`  multipart/mixed: ${contentType->String.startsWith("multipart/mixed; boundary=hex-")}`)
  Http.Multipart.parts(res, ~count=10)->Array.forEach(showPart)
  Console.log("after HX-Last-Part-ID: 7, one of them:")
  Http.Multipart.parts(Http.test(app, get("/feed", ~headers=[("HX-Last-Part-ID", "7")])), ~count=1)
  ->Array.forEach(showPart)
  Console.log("on the wire:")
  let res = Http.test(app, get("/feed"))
  let boundary = Http.Headers.get(res.headers, "content-type")->Option.getOr("")->String.split("boundary=")->Array.unsafeGet(1)
  Http.Response.parts(res, ~count=10)
  ->Array.forEach(part => Console.log(`  ${shown(part)->String.replaceAll(boundary, "BOUNDARY")}`))

  Console.log("bytes:")
  let res = Http.test(app, get("/raw"))
  Console.log(`  ${res.status} ${Http.Headers.get(res.headers, "content-type")}`)
  Console.log(`  ${Http.Response.parts(res, ~count=10)->Array.map(shown)}`)
  Console.log(`  ${Http.Response.text(Http.test(app, get("/raw")))}`)
  let (_, nothing) = Channel.bounded(1)
  Console.log(`  ${Http.Headers.get(Http.stream(nothing).headers, "content-type")}`)

  Console.log("keepalive:")
  Console.log(`  ${Http.Response.parts(Http.test(app, get("/quiet")), ~count=2)->Array.map(shown)}`)
  Console.log(`  events: ${Http.Sse.events(Http.test(app, get("/quiet")), ~count=1)->Array.map(e => e.data)}`)

  Console.log("a client that goes away:")
  let got = Http.Sse.events(Http.test(app, get("/ticks")), ~count=3)
  Console.log(`  got ${got->Array.map(e => e.data)}`)
  let sent = Shared.get(ticks)
  Task.sleep(~ms=100)
  // Besides the three read, a few wait in the channels on the way. The
  // feed is stopped at a send even once the channel's receiver is gone,
  // which drops the value without waiting.
  Console.log(`  the feed stopped: ${Shared.get(ticks) == sent && sent <= 10}`)

  Console.log("a publisher learns the client went away:")
  let closed = Task.scope(s => {
    let (seen, saw) = Channel.bounded(1)
    s->Task.spawn(() => {
      let mut going = true
      while going {
        let _ = Shared.update(subscribers, subs =>
          subs->Array.filter(tx =>
            switch tx->Channel.trySend(Http.Sse.message("news")) {
            | Error(Channel.Closed) => {
              going = false
              false
            }
            | _ => true
            }
          )
        )
        Task.sleep(~ms=5)
      }
      seen->Channel.send(true)
    })
    let got = Http.Sse.events(Http.test(app, get("/news")), ~count=2)
    Console.log(`  got ${got->Array.map(e => e.data)}`)
    switch Task.timeout(~ms=5000, () => saw->Channel.receive) {
    | Ok(Some(c)) => c
    | _ => false
    }
  })
  Console.log(`  trySend gave Closed: ${closed}, subscribers left: ${Array.length(Shared.get(subscribers))}`)

  Console.log("a feed that panics:")
  panics(() => Http.Sse.events(Http.test(app, get("/broken")), ~count=5))
  panics(() => Http.Sse.events(Http.test(app, get("/bad")), ~count=5))
  // A feed lets go of its sender as it unwinds, before its task has
  // finished: the parts end and the reading stops the feeds while this
  // one still lets go of the rest, and the panic is still the feed's.
  panics(() => {
    let (tx, rx) = Channel.bounded(1)
    let held = Array.fromInitializer(100000, i => `held ${i}`)
    let res = Http.stream(rx, ~feed=() => {
      tx->Channel.send(Bytes.fromString("one"))
      if Array.length(held) > 0 { panic("the feed broke as it let go") }
    })
    Http.Response.parts(res, ~count=5)
  })

  Console.log("panics:")
  panics(() => Http.Sse.message("x", ~event="a\nb"))
  panics(() => Http.Sse.message("x", ~id="1\u{d}"))
  panics(() => Http.Sse.message("x", ~id="a\u{0}b"))
  panics(() => Http.Sse.message("x", ~retry=Duration.milliseconds(-5)))
  panics(() => Http.Sse.html(text("x"), ~event="x\ny"))
  panics(() => Http.Multipart.part(Http.html(text("x")), ~id="1\n2"))
  panics(() => Http.Multipart.parts(Http.text("x"), ~count=1))
  panics(() => {
    let (tx, rx) = Channel.bounded(1)
    let res = Http.multipart(rx, ~feed=() => {
      tx->Channel.send({...Http.html(text("x")), headers: Http.Headers.fromArray([("x-a", "1\n2")])})
    })
    Http.Multipart.parts(res, ~count=1)
  })
  Ok()
}
"##,
        &[],
    );
    assert_eq!(run.status, 0, "{}", run.stderr);
    insta::assert_snapshot!(run.stdout);
}

/// The server of [`server_sent_events_over_the_wire`] and
/// [`a_thousand_event_streams`]: events as they come, a stream that never
/// ends, one that stays quiet, a publisher with subscribers, and parts.
const EVENT_SERVER: &str = r##"open Html

pub let main = (args: array<string>): result<unit, Error.t> => {
  let port = args->Array.unsafeGet(0)->Int.parse->Option.getOr(0)
  let keepAlive = Duration.milliseconds(50)
  let ticks = Shared.make(0)
  let subscribers: Shared.t<array<Channel.sender<Http.Sse.event>>> = Shared.make([])
  let serving = Shared.make(true)
  let app = Http.router()
    ->Http.get("/events", req => {
      let from = Http.Sse.lastEventId(req)->Option.flatMap(Int.parse(_))->Option.getOr(0)
      let (tx, rx) = Channel.bounded(1)
      Ok(Http.sse(rx, ~feed=() => {
        for i in from + 1 to from + 3 {
          Task.sleep(~ms=100)
          tx->Channel.send(Http.Sse.html(p([], [text(`tick ${i}`)]), ~id=`${i}`))
        }
      }))
    })
    ->Http.get("/ticks", _ => {
      let (tx, rx) = Channel.bounded(1)
      Ok(Http.sse(rx, ~feed=() => {
        while true {
          let n = Shared.update(ticks, n => n + 1)
          tx->Channel.send(Http.Sse.message(`${n}`))
          Task.sleep(~ms=10)
        }
      }))
    })
    ->Http.get("/ticked", _ => Ok(Http.text(`${Shared.get(ticks)}`)))
    ->Http.get("/quiet", _ => {
      let (tx, rx) = Channel.bounded(1)
      Ok(Http.sse(rx, ~keepAlive, ~feed=() => {
        Task.sleep(~ms=600000)
        tx->Channel.send(Http.Sse.message("never"))
      }))
    })
    ->Http.get("/news", _ => {
      let (tx, rx) = Channel.bounded(4)
      let _ = Shared.update(subscribers, s => Array.concat(s, [tx]))
      Ok(Http.sse(rx, ~keepAlive))
    })
    ->Http.get("/subscribers", _ => Ok(Http.text(`${Array.length(Shared.get(subscribers))}`)))
    ->Http.get("/parts", req => {
      let from = Http.Multipart.lastPartId(req)->Option.flatMap(Int.parse(_))->Option.getOr(0)
      let (tx, rx) = Channel.bounded(1)
      Ok(Http.multipart(rx, ~feed=() => {
        for i in from + 1 to from + 2 {
          Task.sleep(~ms=50)
          tx->Channel.send(Http.Multipart.part(Http.html(li([], [text(`item ${i}`)])), ~id=`${i}`))
        }
      }))
    })
  Console.log("listening")
  let served = Task.scope(s => {
    // The publisher: one event to every subscriber now and then; one
    // that is gone is forgotten, one that is behind misses it.
    s->Task.spawn(() => {
      let mut n = 0
      while Shared.get(serving) {
        n = n + 1
        let message = Http.Sse.message(`news ${n}`)
        let _ = Shared.update(subscribers, subs =>
          subs->Array.filter(tx => tx->Channel.trySend(message) != Error(Channel.Closed))
        )
        Task.sleep(~ms=20)
      }
    })
    let served = Http.serve(app, ~port)
    let _ = Shared.update(serving, _ => false)
    served
  })
  served?
  Console.log("stopped")
  Ok()
}
"##;

/// A connection that reads an answer as it comes.
struct Reading {
    stream: std::net::TcpStream,
    got: Vec<u8>,
}

impl Reading {
    fn open(port: u16, request: &str) -> Reading {
        use std::io::Write;
        let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        // Long, for emulated x86-64 under load.
        stream
            .set_read_timeout(Some(Duration::from_secs(60)))
            .unwrap();
        stream.write_all(request.as_bytes()).unwrap();
        Reading {
            stream,
            got: Vec::new(),
        }
    }

    fn get(port: u16, path: &str) -> Reading {
        Reading::open(port, &format!("GET {path} HTTP/1.1\r\nhost: x\r\n\r\n"))
    }

    /// What came so far, as text.
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.got).into_owned()
    }

    /// Reads until what came holds `needle` `times` times; false at the
    /// end of the stream or after the read timeout.
    fn until(&mut self, needle: &str, times: usize) -> bool {
        use std::io::Read;
        let mut chunk = [0u8; 4096];
        while self.text().matches(needle).count() < times {
            match self.stream.read(&mut chunk) {
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Ok(0) | Err(_) => return false,
                Ok(n) => self.got.extend_from_slice(&chunk[..n]),
            }
        }
        true
    }

    /// Reads to the end of the stream.
    fn rest(&mut self) -> String {
        use std::io::Read;
        let _ = self.stream.read_to_end(&mut self.got);
        self.text()
    }
}

/// The body of a chunked answer: its chunks, joined.
fn unchunked(body: &str) -> String {
    let mut out = String::new();
    let mut rest = body;
    while let Some((size, after)) = rest.split_once("\r\n") {
        let Ok(size) = usize::from_str_radix(size, 16) else {
            break;
        };
        if size == 0 || after.len() < size + 2 {
            break;
        }
        out.push_str(&after[..size]);
        rest = &after[size + 2..];
    }
    out
}

/// Waits until `check` holds, for up to 20 s.
fn eventually(mut check: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(20) {
        if check() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    false
}

#[test]
fn server_sent_events_over_the_wire() {
    // T213 (stdlib §5, D135, D199): `Http.serve` writes the head of an
    // event stream at once and each event as it comes, with chunked
    // transfer; `Last-Event-ID` goes on where a client was; a client that
    // goes away is noticed at the next write, and the feed is cancelled;
    // a quiet stream sends keepalive comments; a publisher forgets a
    // subscriber that is gone, as `trySend` gives `Closed`; `HEAD` gets the
    // head alone, HTTP/1.0 the stream whole once it ends; and
    // `Http.multipart` sends `multipart/mixed` parts as they come.
    let served = Served::start("ssewire", EVENT_SERVER);
    let port = served.port;
    let body = |answer: &str| answer.split_once("\n\n").map_or("", |(_, b)| b).to_string();

    // Events as they come: the head first, then each event.
    let mut events = Reading::get(port, "/events");
    assert!(events.until("\r\n\r\n", 1), "{}", events.text());
    let first = events.text();
    assert!(first.starts_with("HTTP/1.1 200 OK\r\n"), "{first}");
    for header in [
        "content-type: text/event-stream\r\n",
        "cache-control: no-cache\r\n",
        "x-accel-buffering: no\r\n",
        "transfer-encoding: chunked\r\n",
    ] {
        assert!(first.contains(header), "{first}");
    }
    assert!(
        !first.contains("tick 3"),
        "the events came with the head: {first}"
    );
    let all = events.rest();
    let (_, chunks) = all.split_once("\r\n\r\n").unwrap();
    assert_eq!(
        unchunked(chunks),
        "id: 1\ndata: <p>tick 1</p>\n\nid: 2\ndata: <p>tick 2</p>\n\nid: 3\ndata: <p>tick 3</p>\n\n"
    );
    assert!(chunks.ends_with("0\r\n\r\n"), "{chunks:?}");

    // Going on from `Last-Event-ID`.
    let again = Reading::open(
        port,
        "GET /events HTTP/1.1\r\nhost: x\r\nlast-event-id: 41\r\nconnection: close\r\n\r\n",
    )
    .rest();
    assert!(
        again.contains("id: 42\n") && again.contains("id: 44\n"),
        "{again}"
    );
    assert!(!again.contains("id: 41\n"), "{again}");

    // A client that goes away: the feed stops ticking.
    let mut ticking = Reading::get(port, "/ticks");
    assert!(ticking.until("data: ", 5), "{}", ticking.text());
    drop(ticking);
    let ticked = || body(&served.get("GET", "/ticked")).parse::<u64>().unwrap();
    let mut last = ticked();
    let stopped = eventually(|| {
        std::thread::sleep(Duration::from_millis(200));
        let now = ticked();
        let same = now == last;
        last = now;
        same
    });
    assert!(stopped, "the feed kept ticking: {last}");

    // Keepalive comments on a quiet stream, then away.
    let mut quiet = Reading::get(port, "/quiet");
    assert!(quiet.until(": keepalive\n\n", 2), "{}", quiet.text());
    assert!(!quiet.text().contains("data:"), "{}", quiet.text());
    drop(quiet);

    // A publisher forgets the subscribers that are gone.
    let subscribers = || body(&served.get("GET", "/subscribers"));
    let mut readers: Vec<Reading> = (0..3).map(|_| Reading::get(port, "/news")).collect();
    for reader in &mut readers {
        assert!(reader.until("data: news", 1), "{}", reader.text());
    }
    assert_eq!(subscribers(), "3");
    readers.truncate(1);
    assert!(eventually(|| subscribers() == "1"), "{}", subscribers());
    assert!(readers[0].until("data: news", 3), "{}", readers[0].text());
    readers.clear();
    assert!(eventually(|| subscribers() == "0"), "{}", subscribers());

    // `HEAD`: the head alone, at once.
    let head = served.get("HEAD", "/quiet");
    assert!(head.starts_with("HTTP/1.1 200 OK\n"), "{head}");
    assert!(head.contains("content-type: text/event-stream\n"), "{head}");
    assert!(head.ends_with("\n\n"), "{head:?}");

    // HTTP/1.0, which has no chunks: the stream whole once it ends.
    let old = served.send("GET /events HTTP/1.0\r\nhost: x\r\n\r\n");
    assert!(old.contains("content-length: 81\n"), "{old}");
    assert!(old.ends_with("id: 3\ndata: <p>tick 3</p>\n\n"), "{old}");

    // Parts, as `hx-multipart` reads them, from `HX-Last-Part-ID` on.
    let parts = Reading::open(
        port,
        "GET /parts HTTP/1.1\r\nhost: x\r\nhx-last-part-id: 4\r\nconnection: close\r\n\r\n",
    )
    .rest();
    let (head, chunks) = parts.split_once("\r\n\r\n").unwrap();
    let boundary = head
        .split("boundary=")
        .nth(1)
        .and_then(|rest| rest.split("\r\n").next())
        .unwrap();
    assert!(
        head.contains(&format!(
            "content-type: multipart/mixed; boundary={boundary}\r\n"
        )),
        "{head}"
    );
    assert_eq!(
        unchunked(chunks).replace(boundary, "B"),
        "--B\r\ncontent-type: text/html; charset=utf-8\r\nhx-part-id: 5\r\ncontent-length: 15\r\n\r\n\
         <li>item 5</li>\r\n\
         --B\r\ncontent-type: text/html; charset=utf-8\r\nhx-part-id: 6\r\ncontent-length: 15\r\n\r\n\
         <li>item 6</li>\r\n\
         --B--\r\n"
    );

    let stopped = served.stop();
    assert_eq!(stopped.status, 0, "{}", stopped.stderr);
    assert_eq!(stopped.stdout, "listening\nstopped\n");
    assert!(!stopped.stderr.contains("leak"), "{}", stopped.stderr);
    assert!(!stopped.stderr.contains("panic"), "{}", stopped.stderr);
}

/// How many descriptors the process `pid` has open.
fn open_files(pid: u32) -> usize {
    if let Ok(entries) = std::fs::read_dir(format!("/proc/{pid}/fd")) {
        return entries.count();
    }
    let out = Command::new("lsof")
        .args(["-n", "-P", "-F", "f", "-p", &pid.to_string()])
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter(|l| {
            l.strip_prefix('f')
                .is_some_and(|f| f.parse::<u32>().is_ok())
        })
        .count()
}

/// The memory the process `pid` holds, in KB.
fn resident(pid: u32) -> u64 {
    let out = Command::new("ps")
        .args(["-o", "rss=", "-p", &pid.to_string()])
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).trim().parse().unwrap()
}

#[test]
fn a_thousand_event_streams() {
    // T213 (D199): 1000 event streams at once, six times over, each
    // getting the publisher's events; once they are gone the publisher has
    // forgotten them, and the server holds no more memory after the sixth
    // round than after the third.
    const STREAMS: usize = 1000;
    // Room for the streams on both ends: the server inherits the limit.
    // SAFETY: plain calls with a struct they fill or read.
    unsafe {
        let mut limit = libc::rlimit {
            rlim_cur: 0,
            rlim_max: 0,
        };
        libc::getrlimit(libc::RLIMIT_NOFILE, &mut limit);
        let wanted = (4 * STREAMS) as libc::rlim_t;
        if limit.rlim_cur < wanted {
            limit.rlim_cur = wanted.min(limit.rlim_max);
            libc::setrlimit(libc::RLIMIT_NOFILE, &limit);
        }
    }
    let served = Served::start(
        "ssethousand",
        &EVENT_SERVER.replace("milliseconds(50)", "milliseconds(1000)"),
    );
    let port = served.port;
    let pid = served.child.id();
    let subscribers = || {
        let answer = served.get("GET", "/subscribers");
        answer.split_once("\n\n").map_or("", |(_, b)| b).to_string()
    };
    let mut after = Vec::new();
    for _ in 0..6 {
        let mut readers: Vec<Reading> = (0..STREAMS).map(|_| Reading::get(port, "/news")).collect();
        for reader in &mut readers {
            assert!(reader.until("data: news", 1), "{}", reader.text());
        }
        assert_eq!(subscribers(), STREAMS.to_string());
        readers.clear();
        assert!(eventually(|| subscribers() == "0"), "{}", subscribers());
        // The connections' tasks end after their last write fails.
        std::thread::sleep(Duration::from_millis(500));
        after.push(resident(pid));
    }
    // A round leaves nothing behind: the sixth ends where the third did,
    // give or take what the allocator keeps. The first rounds are left
    // out: on Linux under load the allocator still grows there, by how
    // many threads have run the connections so far (T251: from 33 or 40
    // MB after the first round to 52-55 MB after the sixth, with the
    // slot of D321 and without it).
    assert!(
        after[5] <= after[2] + after[2] / 5 + 4096,
        "resident KB after each round: {after:?}"
    );
    let stopped = served.stop();
    assert_eq!(stopped.status, 0, "{}", stopped.stderr);
    assert!(!stopped.stderr.contains("leak"), "{}", stopped.stderr);
}

#[test]
fn http_websockets() {
    // T214 (stdlib §5, D135, D200): `Http.WebSocket.upgrade` answers a
    // handshake with `101` and a `sec-websocket-accept` made with SHA-1
    // and base64, refuses what is no handshake (400), another version
    // (426) and another site's page (403, unless in `~origins`); `talk`
    // runs a handler with a client in memory; `Htmx.Ws` writes the page
    // and the messages `hx-ws` swaps in, and reads what `hx-ws:send`
    // sends; and every panic of the API.
    let run = run(
        "httpwebsockets",
        r##"open Html

@deriving(Http.Route)
type route =
  | @Http.Route.get("/") Home
  | @Http.Route.get("/echo") Echo
  | @Http.Route.get("/small") Small
  | @Http.Route.get("/partner") Partner
  | @Http.Route.get("/broken") Broken
  | @Http.Route.get("/todos") Todos

let panics = (f: () => 'a) =>
  switch Task.isolate(f) {
  | Ok(_) => Console.log("  no panic")
  | Error(p) => Console.log(`  ${p.message}`)
  }

let show = (m: option<Http.WebSocket.message>): string =>
  switch m {
  | Some(Http.WebSocket.Text(s)) => `text ${Json.print(Json.string(s))}`
  | Some(Http.WebSocket.Bytes(b)) => `bytes ${Bytes.toHex(b)}`
  | None => "none"
  }

let echo = (conn: Http.WebSocket.conn): unit => {
  let mut going = true
  while going {
    switch Http.WebSocket.receive(conn) {
    | Some(m) => Http.WebSocket.send(conn, m)
    | None => going = false
    }
  }
}

let headers = (res: Http.response) =>
  for (n, v) in Http.Headers.entries(res.headers) { Console.log(`  ${n}: ${v}`) }

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let handle = (req: Http.request, route: route) =>
    switch route {
    | Home =>
      Ok(
        Http.html(
          body(
            [],
            [
              Htmx.script(),
              Htmx.Ws.script(),
              ul([Attr.id("items")], []),
              div(
                [Htmx.Ws.connect(Todos)],
                [form([Htmx.Ws.send()], [input([Attr.name("title")])])],
              ),
            ],
          ),
        ),
      )
    | Echo => Ok(Http.WebSocket.upgrade(req, echo))
    | Small => Ok(Http.WebSocket.upgrade(req, echo, ~maxMessage=8))
    | Partner => Ok(Http.WebSocket.upgrade(req, echo, ~origins=["https://partner.example"]))
    | Broken =>
      Ok(Http.WebSocket.upgrade(req, conn => {
        let _ = Http.WebSocket.receive(conn)
        panic("the handler broke")
      }))
    | Todos =>
      Ok(Http.WebSocket.upgrade(req, conn => {
        let mut going = true
        while going {
          switch Http.WebSocket.receive(conn) {
          | Some(m) =>
            switch Htmx.Ws.read(m) {
            | Some(sent) => {
              let title = sent.values
              ->Array.find(((name, _)) => name == "title")
              ->Option.map(((_, v)) => Json.print(v))
              ->Option.getOr("?")
              let from = Http.Headers.get(sent.headers, "hx-current-url")->Option.getOr("?")
              let item = li([], [text(`${title} from ${from}`)])
              Http.WebSocket.send(
                conn,
                Htmx.Ws.message(item, ~target=Htmx.Id("items"), ~swap=Htmx.BeforeEnd, ~select=Htmx.Css.Li),
              )
            }
            | None => Http.WebSocket.send(conn, Http.WebSocket.Text(Html.toString(p([], [text("what?")]))))
            }
          | None => going = false
          }
        }
      }))
    }
  let app = Http.router()->Http.routes(handle)

  Console.log("the page:")
  Console.log(Http.test(app, Http.Request.get("/"))->Http.Response.text)

  Console.log("a handshake (RFC 6455's key):")
  let key = [("sec-websocket-key", "dGhlIHNhbXBsZSBub25jZQ==")]
  let res = Http.test(app, Http.WebSocket.request("/echo", ~headers=key))
  Console.log(`  ${res.status}, body ${Json.print(Json.string(Http.Response.text(res)))}`)
  headers(res)

  Console.log("refused:")
  let status = (req: Http.request) => {
    let res = Http.test(app, req)
    Console.log(`  ${res.status} ${Http.Response.text(res)} ${Http.Headers.get(res.headers, "sec-websocket-version")}`)
  }
  status(Http.Request.get("/echo"))
  status(Http.WebSocket.request("/echo", ~headers=[("sec-websocket-key", "c2hvcnQ=")]))
  status(Http.WebSocket.request("/echo", ~headers=[("upgrade", "h2c")]))
  status(Http.WebSocket.request("/echo", ~headers=[("connection", "keep-alive")]))
  status(Http.WebSocket.request("/echo", ~headers=[("sec-websocket-version", "8")]))
  status(Http.WebSocket.request("/echo", ~origin="https://evil.example"))
  status(Http.WebSocket.request("/echo", ~origin="null"))
  status(Http.WebSocket.request("/echo", ~origin="https://partner.example"))
  Console.log("let in:")
  status(Http.WebSocket.request("/echo", ~origin="http://localhost"))
  status(Http.WebSocket.request("/echo", ~origin="https://LOCALHOST:443"))
  status(Http.WebSocket.request("/echo", ~headers=[("Connection", "keep-alive, Upgrade"), ("Upgrade", "WebSocket")]))
  status(Http.WebSocket.request("/partner", ~origin="https://partner.example"))

  Console.log("an echo:")
  let got = Http.WebSocket.talk(Http.test(app, Http.WebSocket.request("/echo")), conn => {
    Http.WebSocket.send(conn, Http.WebSocket.Text("h\u{e9}llo"))
    Http.WebSocket.send(conn, Http.WebSocket.Bytes(Bytes.fromHex("00ff")->Result.getOr(Bytes.alloc(0))))
    let big = String.repeat("x", 100000)
    Http.WebSocket.send(conn, Http.WebSocket.Text(big))
    let first = Http.WebSocket.receive(conn)
    let second = Http.WebSocket.receive(conn)
    let third = Http.WebSocket.receive(conn) == Some(Http.WebSocket.Text(big))
    [show(first), show(second), `big back whole: ${third}`]
  })
  got->Array.forEach(line => Console.log(`  ${line}`))

  Console.log("too large closes both ends:")
  let got = Http.WebSocket.talk(Http.test(app, Http.WebSocket.request("/small")), conn => {
    Http.WebSocket.send(conn, Http.WebSocket.Text("8 bytes!"))
    let fits = Http.WebSocket.receive(conn)
    Http.WebSocket.send(conn, Http.WebSocket.Text("9 bytes!!"))
    [show(fits), show(Http.WebSocket.receive(conn))]
  })
  got->Array.forEach(line => Console.log(`  ${line}`))

  Console.log("hx-ws:")
  let sent = `{"title":"milk","n":[1,2],"headers":{"HX-Request":"true","HX-Current-URL":"http://localhost/"}}`
  let got = Http.WebSocket.talk(Http.test(app, Http.WebSocket.request("/todos")), conn => {
    Http.WebSocket.send(conn, Http.WebSocket.Text(sent))
    Http.WebSocket.send(conn, Http.WebSocket.Text("[1]"))
    [show(Http.WebSocket.receive(conn)), show(Http.WebSocket.receive(conn))]
  })
  got->Array.forEach(line => Console.log(`  ${line}`))
  let read = Htmx.Ws.read(Http.WebSocket.Text(`{ "a" : "x\\ny\\u00e9\\ud83d\\ude00" , "b":{"c":[true,null]}, "headers": {"x": 1, "y": "z"} }`))
  switch read {
  | Some(r) => {
    for (n, v) in r.values { Console.log(`  ${n} = ${Json.print(v)}`) }
    for (n, v) in Http.Headers.entries(r.headers) { Console.log(`  header ${n}: ${v}`) }
  }
  | None => Console.log("  none")
  }
  Console.log(`  ${Htmx.Ws.read(Http.WebSocket.Bytes(Bytes.alloc(2)))} ${Htmx.Ws.read(Http.WebSocket.Text("{"))}`)
  Console.log(`  ${show(Some(Htmx.Ws.message(text("<&>"), ~select=Htmx.Css.And([Htmx.Css.Li, Htmx.Css.Class("new")]))))}`)

  Console.log("panics:")
  panics(() => Http.WebSocket.talk(Http.test(app, Http.WebSocket.request("/broken")), conn => {
    Http.WebSocket.send(conn, Http.WebSocket.Text("x"))
    Http.WebSocket.receive(conn)
  }))
  panics(() => Http.WebSocket.talk(Http.test(app, Http.Request.get("/echo")), conn => Http.WebSocket.receive(conn)))
  panics(() => Http.WebSocket.upgrade(Http.WebSocket.request("/echo"), echo, ~maxMessage=0))
  let closing = (code: int, reason: string) =>
    panics(() => Http.WebSocket.talk(Http.test(app, Http.WebSocket.request("/echo")), conn => {
      Http.WebSocket.close(conn, ~code, ~reason)
    }))
  closing(1005, "")
  closing(999, "")
  closing(2000, "")
  closing(5000, "")
  closing(1000, String.repeat("\u{e9}", 62))
  closing(4999, "fine")
  Ok()
}
"##,
        &[],
    );
    assert_eq!(run.status, 0, "{}", run.stderr);
    insta::assert_snapshot!(run.stdout);
}

/// A WebSocket client for [`websockets_over_the_wire`]: frames masked, as
/// RFC 6455 has a client send them.
struct WsClient {
    stream: std::net::TcpStream,
    /// The head of the server's answer.
    head: String,
}

impl WsClient {
    fn open(port: u16, path: &str, headers: &str) -> WsClient {
        use std::io::{Read, Write};
        let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(60)))
            .unwrap();
        let request = format!(
            "GET {path} HTTP/1.1\r\nhost: 127.0.0.1:{port}\r\nupgrade: websocket\r\n\
             connection: Upgrade\r\nsec-websocket-key: dGhlIHNhbXBsZSBub25jZQ==\r\n\
             sec-websocket-version: 13\r\n{headers}\r\n"
        );
        stream.write_all(request.as_bytes()).unwrap();
        let mut head = Vec::new();
        let mut byte = [0u8; 1];
        while !head.ends_with(b"\r\n\r\n") {
            match stream.read(&mut byte) {
                Ok(1) => head.push(byte[0]),
                _ => break,
            }
        }
        WsClient {
            stream,
            head: String::from_utf8_lossy(&head).into_owned(),
        }
    }

    fn frame(&mut self, first: u8, payload: &[u8], masked: bool) {
        use std::io::Write;
        let mask = [0x37u8, 0xfa, 0x21, 0x3d];
        let bit = if masked { 0x80 } else { 0 };
        let mut out = vec![first];
        match payload.len() {
            n if n < 126 => out.push(bit | n as u8),
            n if n <= 0xffff => {
                out.push(bit | 126);
                out.extend_from_slice(&(n as u16).to_be_bytes());
            }
            n => {
                out.push(bit | 127);
                out.extend_from_slice(&(n as u64).to_be_bytes());
            }
        }
        if masked {
            out.extend_from_slice(&mask);
            out.extend(payload.iter().enumerate().map(|(i, b)| b ^ mask[i & 3]));
        } else {
            out.extend_from_slice(payload);
        }
        // A server that fails the connection may close before all of it.
        let _ = self.stream.write_all(&out);
    }

    fn send(&mut self, opcode: u8, payload: &[u8]) {
        self.frame(0x80 | opcode, payload, true);
    }

    /// The next frame: its opcode and payload, or `None` at the end.
    fn receive(&mut self) -> Option<(u8, Vec<u8>)> {
        use std::io::Read;
        let mut two = [0u8; 2];
        self.stream.read_exact(&mut two).ok()?;
        let length = match two[1] & 0x7f {
            126 => {
                let mut n = [0u8; 2];
                self.stream.read_exact(&mut n).ok()?;
                u16::from_be_bytes(n) as usize
            }
            127 => {
                let mut n = [0u8; 8];
                self.stream.read_exact(&mut n).ok()?;
                u64::from_be_bytes(n) as usize
            }
            n => n as usize,
        };
        let mut payload = vec![0u8; length];
        self.stream.read_exact(&mut payload).ok()?;
        Some((two[0] & 0x0f, payload))
    }

    /// The code of the close frame that comes next.
    fn closed(&mut self) -> Option<u16> {
        match self.receive()? {
            (8, payload) if payload.len() >= 2 => {
                Some(u16::from_be_bytes([payload[0], payload[1]]))
            }
            other => panic!("not a close: {other:?}"),
        }
    }

    /// Whether the server has closed the connection.
    fn ended(&mut self) -> bool {
        use std::io::Read;
        let mut rest = Vec::new();
        matches!(self.stream.read_to_end(&mut rest), Ok(0))
    }
}

/// The server of [`websockets_over_the_wire`]: an echo, one with a small
/// limit, one for another site, one that counts its connections, one that
/// panics, one that closes with a code of its own, and a chat room whose
/// connections pass what each says to the others through channels.
const WS_SERVER: &str = r##"let echo = (conn: Http.WebSocket.conn): unit => {
  let mut going = true
  while going {
    switch Http.WebSocket.receive(conn) {
    | Some(m) => Http.WebSocket.send(conn, m)
    | None => going = false
    }
  }
}

pub let main = (args: array<string>): result<unit, Error.t> => {
  let port = args->Array.unsafeGet(0)->Int.parse->Option.getOr(0)
  let held = Shared.make(0)
  let ids = Shared.make(0)
  let room: Shared.t<array<(int, Channel.sender<string>)>> = Shared.make([])
  let app = Http.router()
    ->Http.get("/echo", req => Ok(Http.WebSocket.upgrade(req, echo, ~maxMessage=2097152)))
    ->Http.get("/small", req => Ok(Http.WebSocket.upgrade(req, echo, ~maxMessage=16)))
    ->Http.get("/partner", req =>
      Ok(Http.WebSocket.upgrade(req, echo, ~origins=["https://partner.example"]))
    )
    ->Http.get("/held", req => Ok(Http.WebSocket.upgrade(req, conn => {
      let _ = Shared.update(held, n => n + 1)
      echo(conn)
      let _ = Shared.update(held, n => n - 1)
    })))
    ->Http.get("/held/count", _ => Ok(Http.text(`${Shared.get(held)}`)))
    ->Http.get("/broken", req => Ok(Http.WebSocket.upgrade(req, conn => {
      let _ = Http.WebSocket.receive(conn)
      panic("the handler broke")
    })))
    ->Http.get("/bye", req => Ok(Http.WebSocket.upgrade(req, conn => {
      Http.WebSocket.close(conn, ~code=4001, ~reason="done")
    })))
    ->Http.get("/chat", req => Ok(Http.WebSocket.upgrade(req, conn => {
      let id = Shared.update(ids, n => n + 1)
      let (tx, rx) = Channel.bounded(16)
      let _ = Shared.update(room, r => Array.concat(r, [(id, tx)]))
      let _ = Task.both(
        // What the others say, passed on.
        () => {
          let mut going = true
          while going {
            switch Channel.receive(rx) {
            | Some(line) => Http.WebSocket.send(conn, Http.WebSocket.Text(line))
            | None => going = false
            }
          }
        },
        () => {
          let mut going = true
          while going {
            switch Http.WebSocket.receive(conn) {
            | Some(Http.WebSocket.Text(line)) => {
              let said = `${id}: ${line}`
              let _ = Shared.update(room, r =>
                r->Array.filter(((_, t)) => t->Channel.trySend(said) != Error(Channel.Closed))
              )
            }
            | Some(_) => ()
            | None => going = false
            }
          }
          // Leaving: the channel ends once its sender is out of the room.
          let _ = Shared.update(room, r => r->Array.filter(((other, _)) => other != id))
        },
      )
    })))
    ->Http.get("/room", _ => Ok(Http.text(`${Array.length(Shared.get(room))}`)))
  Console.log("listening")
  Http.serve(app, ~port)?
  Console.log("stopped")
  Ok()
}
"##;

#[test]
fn websockets_over_the_wire() {
    // T214 (stdlib §5, D135, D200): `Http.serve` hands a connection
    // answered with `101` to its handler: an echo of text, bytes,
    // fragments and a large message, pings answered, the client's close
    // answered and the connection closed; refused origins; a message too
    // large (1009), an unmasked frame (1002) and text that is not UTF-8
    // (1007); a client that goes away without a close; a chat room through
    // channels; a handler that panics (1011, logged); a close with a code
    // of its own; and a shutdown, which closes each WebSocket with 1001.
    let served = Served::start("wswire", WS_SERVER);
    let port = served.port;
    let body = |answer: &str| answer.split_once("\n\n").map_or("", |(_, b)| b).to_string();

    // The handshake, then an echo.
    let mut ws = WsClient::open(port, "/echo", "");
    assert!(
        ws.head.starts_with("HTTP/1.1 101 Switching Protocols\r\n"),
        "{}",
        ws.head
    );
    for header in [
        "upgrade: websocket\r\n",
        "connection: Upgrade\r\n",
        "sec-websocket-accept: s3pPLMBiTxaQ9kYGzzhZRbK+xOo=\r\n",
    ] {
        assert!(ws.head.contains(header), "{}", ws.head);
    }
    ws.send(1, "héllo".as_bytes());
    assert_eq!(ws.receive(), Some((1, "héllo".as_bytes().to_vec())));
    ws.send(2, &[0, 1, 255]);
    assert_eq!(ws.receive(), Some((2, vec![0, 1, 255])));
    ws.send(9, b"are you there");
    assert_eq!(ws.receive(), Some((10, b"are you there".to_vec())));
    // Fragments, with a ping between them.
    ws.frame(0x01, b"frag", true);
    ws.send(9, b"p");
    ws.frame(0x00, b"men", true);
    ws.frame(0x80, b"ts", true);
    assert_eq!(ws.receive(), Some((10, b"p".to_vec())));
    assert_eq!(ws.receive(), Some((1, b"fragments".to_vec())));
    // A large message, in three fragments.
    let large: Vec<u8> = (0..1_500_000u32).map(|i| (i % 251) as u8).collect();
    ws.frame(0x02, &large[..500_000], true);
    ws.frame(0x00, &large[500_000..1_000_000], true);
    ws.frame(0x80, &large[1_000_000..], true);
    assert_eq!(ws.receive(), Some((2, large)));
    // The client's close is answered with its code, then the server closes.
    ws.send(8, b"\x03\xe8bye");
    assert_eq!(ws.closed(), Some(1000));
    assert!(ws.ended());

    // Origins.
    let evil = WsClient::open(port, "/echo", "origin: https://evil.example\r\n");
    assert!(
        evil.head.starts_with("HTTP/1.1 403 Forbidden\r\n"),
        "{}",
        evil.head
    );
    let own = WsClient::open(
        port,
        "/echo",
        &format!("origin: http://127.0.0.1:{port}\r\n"),
    );
    assert!(own.head.starts_with("HTTP/1.1 101 "), "{}", own.head);
    let partner = WsClient::open(port, "/partner", "origin: https://partner.example\r\n");
    assert!(
        partner.head.starts_with("HTTP/1.1 101 "),
        "{}",
        partner.head
    );
    drop((own, partner));

    // No handshake, another version, HTTP/1.0.
    let plain = served.get("GET", "/echo");
    assert!(plain.starts_with("HTTP/1.1 400 Bad Request\n"), "{plain}");
    let eight = served.send(
        "GET /echo HTTP/1.1\r\nhost: x\r\nupgrade: websocket\r\nconnection: upgrade\r\n\
         sec-websocket-key: dGhlIHNhbXBsZSBub25jZQ==\r\nsec-websocket-version: 8\r\n\
         connection: close\r\n\r\n",
    );
    assert!(
        eight.starts_with("HTTP/1.1 426 Upgrade Required\n"),
        "{eight}"
    );
    assert!(eight.contains("sec-websocket-version: 13\n"), "{eight}");
    let ten = served.send(
        "GET /echo HTTP/1.0\r\nhost: x\r\nupgrade: websocket\r\nconnection: upgrade\r\n\
         sec-websocket-key: dGhlIHNhbXBsZSBub25jZQ==\r\nsec-websocket-version: 13\r\n\r\n",
    );
    assert!(ten.starts_with("HTTP/1.1 400 Bad Request\n"), "{ten}");
    assert_eq!(body(&ten), "bad request: a WebSocket needs HTTP/1.1");

    // What fails the connection, with its code.
    let mut small = WsClient::open(port, "/small", "");
    small.send(1, b"just sixteen.:-)");
    assert_eq!(small.receive(), Some((1, b"just sixteen.:-)".to_vec())));
    small.send(1, b"seventeen bytes!!");
    assert_eq!(small.closed(), Some(1009));
    assert!(small.ended());
    let mut bare = WsClient::open(port, "/echo", "");
    bare.frame(0x81, b"unmasked", false);
    assert_eq!(bare.closed(), Some(1002));
    let mut bad = WsClient::open(port, "/echo", "");
    bad.send(1, b"caf\xe9");
    assert_eq!(bad.closed(), Some(1007));

    // A client that goes away without a close.
    let held = || body(&served.get("GET", "/held/count"));
    // A connection the server closes lingers a moment (`Conn::close`, a
    // failed WebSocket's drain): the count is taken once it holds still.
    let settled = || {
        let mut last = open_files(served.child.id());
        for _ in 0..20 {
            std::thread::sleep(Duration::from_millis(1200));
            let now = open_files(served.child.id());
            if now == last {
                break;
            }
            last = now;
        }
        last
    };
    let before = settled();
    let mut gone = WsClient::open(port, "/held", "");
    gone.send(1, b"hi");
    assert_eq!(gone.receive(), Some((1, b"hi".to_vec())));
    assert_eq!(held(), "1");
    // One descriptor per WebSocket, as the limit of connections counts.
    assert_eq!(settled(), before + 1);
    drop(gone);
    assert!(eventually(|| held() == "0"), "{}", held());

    // A chat room: each connection passes on what the others say.
    let room = || body(&served.get("GET", "/room"));
    let mut ada = WsClient::open(port, "/chat", "");
    let mut bob = WsClient::open(port, "/chat", "");
    assert!(eventually(|| room() == "2"), "{}", room());
    ada.send(1, b"hi");
    assert_eq!(ada.receive(), Some((1, b"1: hi".to_vec())));
    assert_eq!(bob.receive(), Some((1, b"1: hi".to_vec())));
    bob.send(1, b"yo");
    assert_eq!(ada.receive(), Some((1, b"2: yo".to_vec())));
    assert_eq!(bob.receive(), Some((1, b"2: yo".to_vec())));
    drop(ada);
    assert!(eventually(|| room() == "1"), "{}", room());
    bob.send(8, b"\x03\xe8");
    assert_eq!(bob.closed(), Some(1000));
    assert!(eventually(|| room() == "0"), "{}", room());

    // A handler that panics, and one that closes with its own code.
    let mut broken = WsClient::open(port, "/broken", "");
    broken.send(1, b"x");
    assert_eq!(broken.closed(), Some(1011));
    let mut bye = WsClient::open(port, "/bye", "");
    match bye.receive() {
        Some((8, payload)) => assert_eq!(payload, b"\x0f\xa1done"),
        other => panic!("{other:?}"),
    }

    // A shutdown closes each WebSocket with 1001.
    let mut last = WsClient::open(port, "/held", "");
    last.send(1, b"still here");
    assert_eq!(last.receive(), Some((1, b"still here".to_vec())));
    let killed = Command::new("kill")
        .arg("-TERM")
        .arg(served.child.id().to_string())
        .status()
        .unwrap();
    assert!(killed.success());
    assert_eq!(last.closed(), Some(1001));
    last.send(8, b"\x03\xe9");
    assert!(last.ended());
    let stopped = served.ended();
    assert_eq!(stopped.status, 0, "{}", stopped.stderr);
    assert!(stopped.stdout.ends_with("stopped\n"), "{}", stopped.stdout);
    assert!(!stopped.stderr.contains("leak"), "{}", stopped.stderr);
    let log = request_log(&stopped.stderr);
    assert!(
        log.contains(
            "level=ERROR msg=\"websocket panicked\" method=GET path=/broken panic=\"the handler broke\""
        ),
        "{log}"
    );
}

#[test]
fn websockets_over_tls() {
    // T214 (D200): `Http.serve(~tls)` hands a connection to a WebSocket
    // with its TLS state, which reads and writes frames as a plain one
    // does: an echo, a ping, and the client's close, after which the
    // server ends TLS and the connection.
    let dir = tls_dir();
    let served = Served::start_with(
        "wsstls",
        r#"pub let main = (args: array<string>): result<unit, Error.t> => {
  let port = args->Array.unsafeGet(0)->Int.parse->Option.getOr(0)
  let dir = Env.get("HEX_TLS_DIR")->Option.getOr(".")
  let tls = Tls.fromFiles(`${dir}/server.pem`, `${dir}/server-key.pem`)?
  let app = Http.router()->Http.get("/echo", req => Ok(Http.WebSocket.upgrade(req, conn => {
    let mut going = true
    while going {
      switch Http.WebSocket.receive(conn) {
      | Some(m) => Http.WebSocket.send(conn, m)
      | None => going = false
      }
    }
  })))
  Console.log("listening")
  Http.serve(app, ~port, ~tls)?
  Console.log("stopped")
  Ok()
}
"#,
        &[("HEX_TLS_DIR", dir.as_str())],
    );
    let run = run(
        "wssclient",
        r#"// Reads until `got` holds `n` bytes, or the connection ends.
let atLeast = (s: Tls.socket, got: bytes, n: int): result<bytes, Tls.tlsError> => {
  let mut all = got
  let mut going = Bytes.length(all) < n
  while going {
    switch s->Tls.Socket.read? {
    | Some(part) => {
      all->Bytes.append(part)
      going = Bytes.length(all) < n
    }
    | None => going = false
    }
  }
  Ok(all)
}

// Sends a frame (masked with a key of zeros, so the payload is as it is)
// and gives the hex of the `n` bytes that come back.
let exchange = (s: Tls.socket, frame: string, n: int): result<string, Tls.tlsError> => {
  s->Tls.Socket.write(Bytes.fromHex(frame)->Result.getOr(Bytes.alloc(0)))?
  Ok(atLeast(s, Bytes.alloc(0), n)?->Bytes.toHex)
}

pub let main = (args: array<string>): result<unit, Error.t> => {
  let port = args->Array.unsafeGet(0)->Int.parse->Option.getOr(0)
  let ca = Fs.readText(`${args->Array.unsafeGet(1)}/ca.pem`)?
  let s = Tls.connect(~host="localhost", ~port, ~ca, ~alpnProtocols=["http/1.1"])?
  let crlf = "\u{d}\n"
  let lines = [
    "GET /echo HTTP/1.1", "host: localhost", "origin: https://localhost", "upgrade: websocket",
    "connection: Upgrade", "sec-websocket-key: dGhlIHNhbXBsZSBub25jZQ==", "sec-websocket-version: 13",
  ]
  s->Tls.Socket.write(Bytes.fromString(`${lines->Array.join(crlf)}${crlf}${crlf}`))?
  let mut head = ""
  while !(head->String.includes(`${crlf}${crlf}`)) {
    switch s->Tls.Socket.read? {
    | Some(part) => head = `${head}${part->Bytes.toString->Result.getOr("?")}`
    | None => head = `${head}${crlf}${crlf}`
    }
  }
  Console.log(head->String.split(crlf)->Array.unsafeGet(0))
  Console.log(head->String.includes("sec-websocket-accept: s3pPLMBiTxaQ9kYGzzhZRbK+xOo="))
  Console.log(exchange(s, "818600000000736563757265", 8)?)
  Console.log(exchange(s, "89810000000070", 3)?)
  Console.log(exchange(s, "88820000000003e8", 4)?)
  Console.log(s->Tls.Socket.read?)
  Ok()
}
"#,
        &[&served.port.to_string(), &dir],
    );
    let server = served.stop();
    assert_eq!(
        run.stdout,
        "HTTP/1.1 101 Switching Protocols\ntrue\n8106736563757265\n8a0170\n880203e8\nNone\n",
        "{}",
        run.stderr
    );
    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(server.stdout, "listening\nstopped\n", "{}", server.stderr);
    assert_eq!(server.status, 0, "{}", server.stderr);
    assert!(!server.stderr.contains("leak"), "{}", server.stderr);
}

#[test]
fn htmx_css_selectors() {
    // T245 (stdlib §5, D194, D195): `Htmx` takes no CSS selector as a
    // string. `Htmx.Css` is the typed selector: elements as constructors,
    // classes, ids and attributes as checked names, and `And`,
    // `Descendant`, `Child` and `Any`. Names are escaped with hex escapes,
    // so no comma, colon, quote or " in " that htmx or hx-live's `q()`
    // would cut at comes from a name; a list is `:is(...)` where htmx
    // would cut it.
    let run = run(
        "htmxcss",
        r##"open Html

let css = (s: Htmx.Css.t) => {
  let res = Http.text("")->Htmx.Response.reselect(s)
  Console.log(res.headers->Http.Headers.get("hx-reselect")->Option.getOr("-"))
}

let show = (a: Attr.t) => Console.log(div([a], [])->Html.toString)

let panics = (f: () => 'a) =>
  switch Task.isolate(f) {
  | Ok(_) => Console.log("no panic")
  | Error(p) => Console.log(p.message)
  }

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log("-- elements")
  css(Htmx.Css.Form)
  css(Htmx.Css.Li)
  css(Htmx.Css.H1)
  css(Htmx.Css.Option)
  css(Htmx.Css.Html)
  css(Htmx.Css.Custom("my-card"))
  css(Htmx.Css.Custom("x-2"))
  Console.log("-- names")
  css(Htmx.Css.Class("alert"))
  css(Htmx.Css.Id("main"))
  css(Htmx.Css.Attribute("disabled"))
  css(Htmx.Css.AttributeIs("name", "csrf"))
  css(Htmx.Css.AttributeIs("data-open", ""))
  Console.log("-- escapes")
  css(Htmx.Css.Class("md:flex"))
  css(Htmx.Css.Class("w-1/2"))
  css(Htmx.Css.Class("2xl"))
  css(Htmx.Css.Class("-2x"))
  css(Htmx.Css.Class("-"))
  css(Htmx.Css.Class("--x"))
  css(Htmx.Css.Class("a,b"))
  css(Htmx.Css.Class("a:"))
  css(Htmx.Css.Class("élan-ü"))
  css(Htmx.Css.Class("a\"b'c"))
  css(Htmx.Css.Class("a\\b"))
  css(Htmx.Css.Id("x.y"))
  css(Htmx.Css.Attribute("hx-on:click"))
  css(Htmx.Css.AttributeIs("title", "a in b, c:d"))
  css(Htmx.Css.AttributeIs("href", "/a?b=\"c\""))
  css(Htmx.Css.AttributeIs("x", "\\"))
  css(Htmx.Css.AttributeIs("x", "1a"))
  Console.log("-- combinations")
  css(Htmx.Css.And([Htmx.Css.Form, Htmx.Css.Class("search")]))
  css(Htmx.Css.And([Htmx.Css.Class("a"), Htmx.Css.Li]))
  css(Htmx.Css.And([Htmx.Css.And([Htmx.Css.Li, Htmx.Css.Class("a")]), Htmx.Css.Id("x")]))
  css(Htmx.Css.And([Htmx.Css.Li, Htmx.Css.Div]))
  css(Htmx.Css.And([Htmx.Css.Class("a"), Htmx.Css.Descendant(Htmx.Css.Nav, Htmx.Css.A)]))
  css(Htmx.Css.And([Htmx.Css.Class("a"), Htmx.Css.Any([Htmx.Css.Li, Htmx.Css.Dt])]))
  css(Htmx.Css.Descendant(Htmx.Css.Nav, Htmx.Css.A))
  css(Htmx.Css.Child(Htmx.Css.Ul, Htmx.Css.Li))
  css(Htmx.Css.Child(Htmx.Css.Descendant(Htmx.Css.Nav, Htmx.Css.Ul), Htmx.Css.Li))
  css(Htmx.Css.Descendant(Htmx.Css.Any([Htmx.Css.Nav, Htmx.Css.Aside]), Htmx.Css.A))
  css(Htmx.Css.Any([Htmx.Css.Class("a"), Htmx.Css.Id("b")]))
  css(Htmx.Css.Any([Htmx.Css.Any([Htmx.Css.P]), Htmx.Css.Descendant(Htmx.Css.Ul, Htmx.Css.Li)]))
  Console.log("-- in htmx")
  let list = Htmx.Css.Any([Htmx.Css.Form, Htmx.Css.Dialog])
  show(Htmx.target(Htmx.Closest(list)))
  show(Htmx.target(Htmx.Find(list)))
  show(Htmx.target(Htmx.Next(list)))
  show(Htmx.target(Htmx.Previous(list)))
  show(Htmx.target(Htmx.Matches(list)))
  show(Htmx.select(list))
  show(Htmx.sync(Htmx.Closest(Htmx.Css.Class("md:x")), Htmx.Abort))
  show(Htmx.status("4xx", ~select=Htmx.Css.AttributeIs("title", "a b")))
  show(Htmx.Live.take(~on=Htmx.Click, Htmx.Live.Class("on"), ~among=list))
  show(Htmx.Live.text(Htmx.Live.at(Htmx.Matches(Htmx.Css.AttributeIs("title", "a in b")), Htmx.Live.Data("n"))))
  show(Htmx.Live.text(Htmx.Live.at(Htmx.Closest(Htmx.Css.Class("w-1/2")), Htmx.Live.Data("n"))))
  show(Htmx.Live.text(Htmx.Live.at(Htmx.Find(list), Htmx.Live.Data("n"))))
  Console.log("-- panics")
  panics(() => css(Htmx.Css.Class("")))
  panics(() => css(Htmx.Css.Class("a b")))
  panics(() => css(Htmx.Css.Id("a\tb")))
  panics(() => css(Htmx.Css.Attribute("")))
  panics(() => css(Htmx.Css.AttributeIs("a b", "x")))
  panics(() => css(Htmx.Css.Custom("card")))
  panics(() => css(Htmx.Css.Custom("My-card")))
  panics(() => css(Htmx.Css.Custom("1-x")))
  panics(() => css(Htmx.Css.And([])))
  panics(() => css(Htmx.Css.Any([])))
  panics(() => show(Htmx.target(Htmx.Closest(Htmx.Css.Child(Htmx.Css.Ul, Htmx.Css.Any([]))))))
  Ok()
}
"##,
        &[],
    );
    assert_eq!(run.status, 0, "{}", run.stderr);
    insta::assert_snapshot!(run.stdout);
}

#[test]
fn constant_values_are_computed_once_in_a_release_build() {
    // T261 (D295): with `--release`, a pure call with constant arguments
    // (`style()`, `framed()`, `Html.css` of a literal) is computed the
    // first time it is reached and kept, by every task: what eight tasks
    // allocate does not grow with their rounds. The output is the debug
    // build's; a value first reached in an arena outlives it; a constant
    // that panics panics each time it is reached, with the same message
    // and status; a call with a variable argument (`sized`) is computed
    // each time, and so is one whose value reaches too many objects to
    // keep (`build(2000)`).
    let source = r##"open Html.Css

let style = (): Attr.t => Html.css({display: Display.Flex, padding: Px(8), color: Var("ink")})
let sized = (n: int): Attr.t => Html.css({padding: Px(n)})
let bad = (): Attr.t => Html.css({color: Hex("blue")})
let framed = (): Attr.t => Html.css({margin: Px(4), borderColor: Hex("0af")})
let item = (i: int): Html.t => Html.li([Attr.class("row"), style()], [Html.text(`${i}`)])
let build = (n: int): array<string> => {
  let mut out = []
  for i in 1 to n { out->Array.push(`item number ${i}`) }
  out
}
let bigs = (rounds: int): int => {
  let mut n = 0
  for _ in 1 to rounds { n = n + Array.length(build(2000)) }
  n
}

pub let main = (args: array<string>): result<unit, Error.t> => {
  let rounds = args->Array.get(0)->Option.flatMap(t => Int.parse(t))->Option.getOr(1)
  let total = Shared.make(0)
  Task.scope(s => {
    for _ in 1 to 8 {
      s->Task.spawn(() => {
        let mut n = 0
        for _ in 1 to rounds {
          n = n + switch style() { | _ => 1 }
        }
        let _ = total->Shared.update(t => t + n)
      })
    }
  })
  if args->Array.get(1) == Some("quiet") { return Ok() }
  if args->Array.get(1) == Some("big") {
    Console.log(bigs(rounds))
    return Ok()
  }
  Console.log(total->Shared.get)
  // First reached in an arena, then read after the arena is gone.
  let inside = Arena.scope(() => Html.div([framed()], [])->Html.toString)
  Console.log(inside == Html.div([framed()], [])->Html.toString)
  Console.log(Html.div([framed()], [])->Html.toString)
  Console.log(Html.div([], [item(1), item(2)])->Html.toString)
  Console.log(Html.div([sized(1)], [])->Html.toString)
  Console.log(Html.div([sized(2)], [])->Html.toString)
  for _ in 1 to 2 {
    switch Task.isolate(bad) {
    | Ok(_) => Console.log("no panic")
    | Error(p) => Console.log(p.message)
    }
  }
  Console.log(Html.div([bad()], [])->Html.toString)
  Ok()
}
"##;
    let build = |name: &str, args: &[&str], flags: &[&str], env: &[(&str, &str)]| {
        let dir = workdir(name);
        let file = dir.join("once.hex");
        std::fs::write(&file, source).unwrap();
        run_built_env(&dir, &file, args, flags, env)
    };
    let debug = build("once-debug", &["10"], &[], &[]);
    let release = build("once-release", &["10"], &["--release"], &[]);
    assert_eq!(
        debug.stdout,
        r##"80
true
<div style="margin: 4px; border-color: #0af"></div>
<div><li class="row" style="display: flex; padding: 8px; color: var(--ink)">1</li><li class="row" style="display: flex; padding: 8px; color: var(--ink)">2</li></div>
<div style="padding: 1px"></div>
<div style="padding: 2px"></div>
Html.css: "blue" is not a hex color: 3, 4, 6 or 8 hex digits, without "#"
Html.css: "blue" is not a hex color: 3, 4, 6 or 8 hex digits, without "#"
"##
    );
    assert_eq!(release.stdout, debug.stdout);
    assert_eq!((debug.status, release.status), (101, 101));
    let panic = "panic: Html.css: \"blue\" is not a hex color";
    assert!(debug.stderr.starts_with(panic), "{}", debug.stderr);
    assert_eq!(release.stderr, debug.stderr);
    let allocated = |rounds: &str, mode: &str| {
        let run = build(
            &format!("once-stats-{rounds}-{mode}"),
            &[rounds, mode],
            &["--release"],
            &[("HEX_STATS", "1")],
        );
        assert_eq!(run.status, 0, "{}", run.stderr);
        let count = run
            .stderr
            .split_whitespace()
            .find_map(|w| w.strip_prefix("allocated="));
        count.expect("HEX_STATS").parse::<u64>().unwrap()
    };
    let (few, many) = (allocated("10", "quiet"), allocated("5000", "quiet"));
    // Each of the eight tasks may compute `style()` the first time it is
    // reached, before one of them keeps it (about 16 objects each, so up to
    // 128 more in either run, by the order the tasks run in). Computed each
    // time, the 4,990 rounds more would allocate some 640,000 more.
    assert!(many < few + 1000, "{few} then {many}");
    // `build(2000)` reaches more objects than a kept value may: it is
    // computed each time: two thousand strings and an array a round.
    let (few, many) = (allocated("2", "big"), allocated("4", "big"));
    assert!(many > few + 3500, "{few} then {many}");
}

#[test]
fn attr_safe_url_drops_leading_controls() {
    // B15: a browser drops the control characters and spaces (U+0000 to
    // U+0020) at the start of a URL, and the tab, LF and CR anywhere in it,
    // before it reads the scheme; `Attr` must see the scheme it sees.
    let run = run(
        "attrsafeurl",
        r##"let blocked = (u: string): string =>
  if Attr.href(u) == Attr.custom("href", "about:invalid") { "blocked" } else { "kept" }

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let urls = [
    "\u{1}javascript:alert(1)",
    "\u{0}javascript:alert(1)",
    "\u{1f}JavaScript:alert(1)",
    " javascript:alert(1)",
    "\u{1}\u{2} \u{3}\t\n\u{d}\u{0}javascript:alert(1)",
    "\u{1}\u{1}\u{1}\u{1}\u{1}\u{1}\u{1}\u{1}\u{1}\u{1}\u{1}\u{1}vbscript:x",
    "\u{1} vbscript:x",
    "java\tscript:alert(1)",
    "\u{1}java\tscr\nipt:alert(1)",
    "\u{1}jav\u{d}ascript:x",
    "\u{1}https://a.b/c:d",
    "\u{1}javascripts:x",
    "\u{1}javascript",
    "\u{1}/a:b",
    "\u{1}",
    "https://example.com/a?b=c:d",
    "/relative/path:x",
    "relative",
    "mailto:me@example.com",
    "tel:+123456789",
    "#top",
    "",
  ]
  for u in urls {
    Console.log(blocked(u))
  }
  Console.log(Html.a([Attr.href("\u{1}javascript:alert(1)")], [])->Html.toString)
  Console.log(Html.img([Attr.src("\u{0}javascript:x")])->Html.toString)
  Console.log(Html.form([Attr.action("\u{1f}vbscript:x")], [])->Html.toString)
  Ok()
}
"##,
        &[],
    );
    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(
        run.stdout,
        r##"blocked
blocked
blocked
blocked
blocked
blocked
blocked
blocked
blocked
blocked
kept
kept
kept
kept
kept
kept
kept
kept
kept
kept
kept
kept
<a href="about:invalid"></a>
<img src="about:invalid">
<form action="about:invalid"></form>
"##
    );
}

#[test]
fn html_attribute_checks_read_bytes() {
    // T260: `safeUrl` reads only what comes before the first `:`, and
    // attribute names, `Hex` and `Var` are checked byte by byte; the output
    // and the panics are those of the versions before T260.
    let run = run(
        "htmlbytes",
        r##"open Html.Css

let panics = (f: () => 'a) =>
  switch Task.isolate(f) {
  | Ok(_) => Console.log("no panic")
  | Error(p) => Console.log(p.message)
  }

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let urls = ["java\tscript:alert(1)", "\n javaScript:x", " VBScript:x", "vb\u{d}script:x", "https://a.b/c:d", "mailto:x@y", "/a:b", "javascript", "javascripts:x", "", "\u{a0}javascript:x", "jav\u{212a}script:x"]
  for u in urls {
    Console.log(Html.a([Attr.href(u)], [])->Html.toString)
  }
  Console.log(Html.div([Attr.custom("@click", "go"), Attr.custom("x-on:a.b", "1"), Attr.custom("_x", "\"'<>&")], [Html.text("a<b>&c")])->Html.toString)
  panics(() => Attr.custom("1a", "x"))
  panics(() => Attr.custom("x-é", "x"))
  panics(() => Attr.custom("", "x"))
  panics(() => Attr.custom("a b", "x"))
  Console.log(Html.div([Html.css({color: Var("ñame"), backgroundColor: Hex("ABCdef12")})], [])->Html.toString)
  panics(() => Html.css({color: Hex("ééé")}))
  panics(() => Html.css({color: Hex("12g")}))
  panics(() => Html.css({color: Var("a b")}))
  panics(() => Html.css({color: Var("")}))
  Ok()
}
"##,
        &[],
    );
    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(
        run.stdout,
        r##"<a href="about:invalid"></a>
<a href="about:invalid"></a>
<a href="about:invalid"></a>
<a href="about:invalid"></a>
<a href="https://a.b/c:d"></a>
<a href="mailto:x@y"></a>
<a href="/a:b"></a>
<a href="javascript"></a>
<a href="javascripts:x"></a>
<a href=""></a>
<a href="about:invalid"></a>
<a href="javKscript:x"></a>
<div @click="go" x-on:a.b="1" _x="&quot;&#39;&lt;&gt;&amp;">a&lt;b&gt;&amp;c</div>
Attr.custom: "1a" is not an attribute name
Attr.custom: "x-é" is not an attribute name
Attr.custom: "" is not an attribute name
Attr.custom: "a b" is not an attribute name
<div style="color: var(--ñame); background-color: #ABCdef12"></div>
Html.css: "ééé" is not a hex color: 3, 4, 6 or 8 hex digits, without "#"
Html.css: "12g" is not a hex color: 3, 4, 6 or 8 hex digits, without "#"
Html.css: "a b" is not the name of a CSS variable: letters, digits, "-" and "_", without its "--" (Var("accent") is var(--accent))
Html.css: "" is not the name of a CSS variable: letters, digits, "-" and "_", without its "--" (Var("accent") is var(--accent))
"##
    );
}

#[test]
fn html_css_inline_and_sheets() {
    // T257 (stdlib §5, D274-D277): `Html.Css.t` is one record with
    // optional fields, written inline by `Html.css` and as rules by
    // `Html.Css.sheet`, in the order of its fields. Values are typed and
    // checked when written; `unsafe` and free text lose what could end a
    // declaration or a rule. The selectors are `Html.Css.Selector`, which
    // `Htmx.Css` is too, and its short functions join them with `->`.
    let run = run(
        "htmlcss",
        r##"open Htmx.Css
open Html.Css

let show = (css: Html.Css.t) => Console.log(Html.div([Html.css(css)], [])->Html.toString)

let panics = (f: () => 'a) =>
  switch Task.isolate(f) {
  | Ok(_) => Console.log("no panic")
  | Error(p) => Console.log(p.message)
  }

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log("-- inline")
  show(empty)
  show({display: Display.Flex, padding: Px(8)})
  show({padding: Px(8), display: Display.Flex})
  show({width: Percent(50.0), height: Vh(100.0), maxWidth: Rem(40.5), margin: Auto, top: Zero, left: Px(-4), fontSize: Em(1.25), minWidth: Vw(10.0)})
  show({color: Hex("0af"), backgroundColor: Rgb(0, 170, 255), borderColor: Rgba(0, 0, 0, 0.5), outlineColor: Var("accent"), textDecorationColor: Hex("12345678")})
  show({opacity: 0.0, flexGrow: 1.0, flexShrink: 0.5, lineHeight: 1.5, aspectRatio: 1.75, zIndex: -1, order: 2})
  show({fontWeight: FontWeight.Weight(600), textAlign: TextAlign.Center, alignItems: Align.Center, justifyContent: Content.SpaceBetween, whiteSpace: WhiteSpace.NoWrap, gridAutoFlow: GridAutoFlow.RowDense})
  show({fontFamily: "\"Inter\", sans-serif", gridTemplateColumns: "repeat(3, 1fr)", transition: "opacity 0.2s"})
  Console.log("-- unsafe")
  show(empty->unsafe("scroll-snap-type", "x mandatory")->unsafe("--gap", "4px"))
  show({display: Display.Block}->unsafe("color", "red; } body { color: blue"))
  show(empty->unsafe("a:b c", "x</style><script>"))
  show(empty->unsafe(";{}", "dropped"))
  show({fontFamily: "a/*b*/c\\;\nd"})
  Console.log("-- sheet")
  let done = Class("show-active")->descendant(Li)->dot("done")
  Console.log(sheet([
    rule(done, {display: Display.None}),
    rule(Ul->dot("todo")->child(Li), {padding: Px(4), borderStyle: LineStyle.Solid, borderWidth: Px(1)}),
    rule(Form->hash("search")->descendant(Input)->attrIs("type", "text"), {width: Percent(100.0)}),
    rule(Input->attr("disabled")->or(Button->attr("disabled")), {cursor: Cursor.NotAllowed}),
    rule(Nav->descendant(A)->with(Class("on")), empty),
    rule(H1->or(H2)->dot("x"), {fontStyle: FontStyle.Italic}),
    rule(Class("md:flex"), {display: Display.Flex}),
  ]))
  Console.log(sheet([]))
  Console.log(Html.style([], [Html.text(sheet([rule(P, {fontFamily: "</style>"})]))])->Html.toString)
  Console.log(`${Html.Css.Selector.Li == Htmx.Css.Li}`)
  Console.log("-- panics")
  panics(() => show({color: Hex("blue")}))
  panics(() => show({color: Hex("#fff")}))
  panics(() => show({color: Hex("12345")}))
  panics(() => show({color: Rgb(256, 0, 0)}))
  panics(() => show({color: Rgb(0, -1, 0)}))
  panics(() => show({color: Rgba(0, 0, 0, 1.5)}))
  panics(() => show({color: Var("--accent")}))
  panics(() => show({color: Var("a b")}))
  panics(() => show({color: Var("")}))
  panics(() => show({width: Rem(0.0 / 0.0)}))
  panics(() => show({opacity: 1.0 / 0.0}))
  panics(() => show({fontWeight: FontWeight.Weight(0)}))
  panics(() => sheet([rule(Class(""), {color: Hex("fff")})]))
  panics(() => sheet([rule(Li, {padding: Percent(0.0 / 0.0)})]))
  Ok()
}
"##,
        &[],
    );
    assert_eq!(run.status, 0, "{}", run.stderr);
    insta::assert_snapshot!(run.stdout);
}

#[test]
fn html_css_pseudo_classes_media_and_keyframes() {
    // WEB2-WEB4 (stdlib §5, D289): pseudo-classes and pseudo-elements are
    // selector constructors joined with `with`; a pseudo-element is only the
    // last part of a rule's selector, and never in a selector htmx takes.
    // `media` and `keyframes` are rules of a sheet, written nested; lengths
    // `Ch`, `Clamp`, `Raw`, colors `CurrentColor`, `Transparent`, and the
    // new properties, with `content` quoted.
    let run = run(
        "htmlcsspseudo",
        r##"open Htmx.Css
open Html.Css

let panics = (f: () => 'a) =>
  switch Task.isolate(f) {
  | Ok(_) => Console.log("no panic")
  | Error(p) => Console.log(p.message)
  }

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log("-- selectors")
  Console.log(sheet([
    rule(Root->with(Not(AttributeIs("data-theme", "light"))), empty->unsafe("--bg", "#fbfaf6")),
    rule(Universal->or(Universal->with(Before))->or(Universal->with(After)), {boxSizing: BoxSizing.BorderBox}),
    rule(A->with(Hover)->or(A->with(FocusVisible)), {color: Var("accent")}),
    rule(Button->with(Not(Disabled))->with(Active), {transform: "scale(0.98)"}),
    rule(Nav->descendant(Li)->with(LastChild)->with(After), {content: ""}),
    rule(Tr->with(NthChild(2, 1)), empty),
    rule(Li->with(NthChild(1, 0))->or(Li->with(NthChild(-1, 3)))->or(Li->with(NthChild(0, 4))), empty),
    rule(Label->with(Has(Input->with(Checked))), {fontWeight: FontWeight.Weight(600)}),
    rule(Input->with(Placeholder), {color: Var("ink-tertiary")}),
    rule(Dialog->with(Backdrop), {backdropFilter: "blur(4px)"}),
    rule(Li->with(Marker)->or(Selection), {color: CurrentColor}),
    rule(Details->with(FocusWithin)->or(A->with(Visited))->or(Input->with(Focus))->or(Ul->with(FirstChild)), empty),
  ]))
  Console.log(Html.div([Htmx.select(Li->with(Hover)->with(Not(Class("done"))))], [])->Html.toString)
  Console.log("-- values")
  let p = {
    content: "\"<\\\n",
    fontSize: Clamp(Px(44), Vw(6.5), Px(72)),
    maxWidth: Ch(62.0),
    borderWidth: Raw("0.5px"),
    width: Raw("calc(100% - 2rem)"),
    color: CurrentColor,
    backgroundColor: Transparent,
    background: "linear-gradient(180deg, #fff 0%, #e9d6a7 100%)",
    border: "0.5px solid var(--stroke-hair)",
    borderTop: "1px solid red",
    borderRight: "none",
    borderBottom: "none",
    borderLeft: "none",
    textWrap: TextWrap.Balance,
    textUnderlineOffset: Em(0.2),
    fontVariationSettings: "\"SOFT\" 0, \"WONK\" 0",
    animation: "spin 1s linear infinite",
    transformOrigin: "center",
    fill: Var("ink"),
    stroke: Hex("000"),
  }
  Console.log(sheet([rule(P->with(Before), p)]))
  Console.log(Html.div([Html.css({width: Raw("1px; } body {"), content: "</style>"})], [])->Html.toString)
  Console.log("-- media and keyframes")
  Console.log(sheet([
    media(Media.Dark, [rule(Root, empty->unsafe("--bg", "#1b1b19"))]),
    media(Media.Both([Media.MaxWidth(Px(900)), Media.Print]), [rule(Nav, {display: Display.None})]),
    media(Media.Either([Media.ReducedMotion, Media.Both([Media.CanHover, Media.MinWidth(Rem(40.0))])]), [
      media(Media.Light, [rule(A, {transition: "none"})]),
    ]),
    keyframes("au-spin", [(0.0, {transform: "rotate(0)"}), (37.5, {opacity: 0.5}), (100.0, {transform: "rotate(360deg)"})]),
  ]))
  Console.log("-- panics")
  panics(() => sheet([rule(P->with(Before)->with(Hover), empty)]))
  panics(() => sheet([rule(P->with(Before)->descendant(Span), empty)]))
  panics(() => sheet([rule(P->with(Not(Before)), empty)]))
  panics(() => Html.div([Htmx.select(P->with(After))], [])->Html.toString)
  panics(() => sheet([rule(P, {width: Raw(";{}")})]))
  panics(() => sheet([media(Media.Both([Media.Either([Media.Dark])]), [])]))
  panics(() => sheet([media(Media.Either([]), [])]))
  panics(() => sheet([media(Media.Both([]), [])]))
  panics(() => sheet([keyframes("1x", [])]))
  panics(() => sheet([keyframes("a b", [])]))
  panics(() => sheet([keyframes("x", [(100.5, empty)])]))
  Ok()
}
"##,
        &[],
    );
    assert_eq!(run.status, 0, "{}", run.stderr);
    insta::assert_snapshot!(run.stdout);
}

#[test]
fn typed_routes_answer_link_and_refuse() {
    // T172 (D109, D143): the routes of `@deriving(Http.Route)` are written
    // once: `Http.routes` answers each through one `switch`, and
    // `Http.href` and `Htmx.request` give the path the router reads back.
    // A parameter that does not read (`/users/x`, an unknown state, a
    // number in the query that is not one) matches no route; a static
    // segment wins over a parameter; a route written as a string is tried
    // first; another method is a 405 with `allow`.
    let run = run(
        "typedroutes",
        r##"type state = Open | Done

@deriving(Http.Route)
type route =
  | @Http.Route.get("/") Home
  | @Http.Route.get("/users/:id") User({id: int})
  | @Http.Route.get("/users/me") Me
  | @Http.Route.get("/search") Search({q?: string, page?: i32})
  | @Http.Route.post("/todos/:state") AddTodo({state: state, title: string})
  | @Http.Route.patch("/files/:name") File({name: string, size: float})
  | @Http.Route.delete("/todos") Clear

let handle = (req: Http.request, route: route) =>
  switch route {
  | Home => Ok(Http.text("home"))
  | User({id}) => Ok(Http.text(`user ${id}`))
  | Me => Ok(Http.text("me"))
  | Search({q, page}) => Ok(Http.text(`search ${q} ${page}`))
  | AddTodo({state, title}) =>
    if title == "" {
      Error("no title")
    } else {
      Ok(Http.text(`add ${state} ${title} ${Http.Request.text(req)}`, ~status=201))
    }
  | File({name, size}) => Ok(Http.text(`file ${name} ${size}`))
  | Clear => Ok(Http.noContent())
  }

let app =
  Http.router(~onError=(e: string) => Http.text(e, ~status=422))
  ->Http.get("/users/admin", _ => Ok(Http.text("string route")))
  ->Http.routes(handle)

let show = (label: string, req: Http.request) => {
  let res = Http.test(app, req)
  let allow = res.headers->Http.Headers.get("allow")->Option.getOr("-")
  Console.log(`${label}: ${res.status} ${Http.Response.text(res)} allow=${allow}`)
}

let routes = [
  Home,
  User({id: 42}),
  Me,
  Search({page: 1i32}),
  Search({q: "a b&c", page: 2i32}),
  AddTodo({state: Done, title: "milk"}),
  File({name: "a b/c.txt", size: 1.5}),
  Clear,
]

let request = (method: string, path: string) =>
  switch method {
  | "GET" => Http.Request.get(path)
  | "POST" => Http.Request.post(path)
  | "PATCH" => Http.Request.patch(path)
  | _ => Http.Request.delete(path)
  }

pub let main = (_args: array<string>): result<unit, Error.t> => {
  for route in routes {
    let path = Http.href(route)
    let method = Http.Route.method(route)
    let parsed = Http.Route.parse(request(method, path))
    Console.log(`${method} ${path} ${Htmx.request(route)} reads back: ${parsed == Some(route)}`)
  }
  show("home", Http.Request.get("/"))
  show("user", Http.Request.get("/users/42"))
  show("me", Http.Request.get("/users/me"))
  show("admin", Http.Request.get("/users/admin"))
  show("not a number", Http.Request.get("/users/x"))
  show("negative", Http.Request.get("/users/-3"))
  show("search", Http.Request.get("/search?q=a+b%26c&page=2&other=1"))
  show("search empty", Http.Request.get("/search"))
  show("bad page", Http.Request.get("/search?page=two"))
  show("add", Http.Request.post("/todos/Open?title=milk", ~body="b"))
  show("unknown state", Http.Request.post("/todos/Lost?title=milk"))
  show("no title", Http.Request.post("/todos/Open"))
  show("handler error", Http.Request.post("/todos/Open?title="))
  show("file", Http.Request.patch("/files/a%20b?size=2"))
  show("clear", Http.Request.delete("/todos"))
  show("wrong method", Http.Request.delete("/users/42"))
  show("missing", Http.Request.get("/nowhere"))
  show("trailing slash", Http.Request.get("/users/"))
  Ok()
}
"##,
        &[],
    );
    assert_eq!(run.status, 0, "{}", run.stderr);
    insta::assert_snapshot!(run.stdout);
}

#[test]
fn empty_record_builds_an_all_optional_payload() {
    // T429 (D331 (1)): where a record whose fields are all optional is
    // expected, `{}` is that record, every field `None`. A typed route
    // with only optional query parameters links to its bare path through
    // `Http.href`, reads back equal, and answers through `Http.test`; the
    // same `{}` under an annotation, as an argument, as a field and as a
    // function's result is the record too, and elsewhere still `unit`.
    let run = run(
        "emptyrecord",
        r##"@deriving(Http.Route)
type route =
  | @Http.Route.get("/") Home
  | @Http.Route.get("/search") Search({q?: string, page?: i32})

let handle = (_req: Http.request, route: route) =>
  switch route {
  | Home => Ok(Http.text("home"))
  | Search({q, page}) => Ok(Http.text(`search ${q} ${page}`))
  }

let app: Http.router<string> = Http.router()->Http.routes(handle)

type opts = {limit?: int, verbose?: bool}
type outer = {inner: opts, label: string}

let render = (o: opts) => `${o.limit->Option.getOr(10)} ${o.verbose}`
let defaults = (): opts => {}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let path = Http.href(Search({}))
  let parsed = Http.Route.parse(Http.Request.get(path))
  Console.log(`${path} reads back: ${parsed == Some(Search({}))}`)
  Console.log(`same as ?None: ${Search({}) == Search({q: ?None})}`)
  let res = Http.test(app, Http.Request.get(Http.href(Search({}))))
  Console.log(`${res.status} ${Http.Response.text(res)}`)
  let o: opts = {}
  let nested: outer = {inner: {}, label: "x"}
  Console.log(render(o))
  Console.log(render({}))
  Console.log(render(nested.inner))
  Console.log(render(defaults()))
  let u = {}
  Console.log(`${u}`)
  Ok()
}
"##,
        &[],
    );
    assert_eq!(run.status, 0, "{}", run.stderr);
    insta::assert_snapshot!(run.stdout);
}

#[test]
fn short_derive_attributes_run() {
    // T238 (D177): attributes written without their derive's name do what
    // the full form does: routes of `@get` and `@post` answer through
    // `Http.test` and link back, `@case` and `@key` rename JSON keys,
    // `@column` names a column, and `@short` and `@name` name flags. The
    // two forms mix on one type.
    let run = run(
        "shortattrs",
        r##"@deriving(Http.Route)
type route =
  | @get("/") Home
  | @get("/users/:id") User({id: int})
  | @Http.Route.post("/todos") AddTodo({title: string})
  | @post("/todos/:id/done") Done({id: int})

let handle = (_req: Http.request, route: route) =>
  switch route {
  | Home => Ok(Http.text("home"))
  | User({id}) => Ok(Http.text(`user ${id}`))
  | AddTodo({title}) => Ok(Http.text(`add ${title}`, ~status=201))
  | Done({id}) => Ok(Http.text(`done ${id}`))
  }

let app: Http.router<string> = Http.router()->Http.routes(handle)

@deriving(Json)
@case("snake_case")
type user = {
  userId: int,
  @key("full_name") name: string,
  @Json.skip password?: string,
}

@deriving(Sql)
type row = {id: int, @column("seen") lastSeen: float}

@deriving(Flag)
type options = {@short("p") port: int, @name("max-conn") maxConn: int}

let show = (label: string, req: Http.request) => {
  let res = Http.test(app, req)
  Console.log(`${label}: ${res.status} ${Http.Response.text(res)}`)
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  show("home", Http.Request.get("/"))
  show("user", Http.Request.get("/users/7"))
  show("add", Http.Request.post("/todos?title=milk"))
  show("done", Http.Request.post("/todos/3/done"))
  show("wrong method", Http.Request.get("/todos/3/done"))
  Console.log(Http.href(Done({id: 3})))
  let ada: user = {userId: 1, name: "Ada", password: "x"}
  Console.log(Json.print(Json.toJson(ada)))
  let back: user = Json.fromJson(Json.parse(`{"user_id": 2, "full_name": "Bo"}`)?)?
  Console.log(`${back.userId} ${back.name} ${back.password}`)
  for (name, _) in rowToSql({id: 1, lastSeen: 2.5}) {
    Console.log(name)
  }
  let opts = Flag.parse(["-p", "9090", "--max-conn", "8"], ~defaults={port: 80, maxConn: 1})?
  Console.log(`${opts.port} ${opts.maxConn}`)
  Ok()
}
"##,
        &[],
    );
    assert_eq!(run.status, 0, "{}", run.stderr);
    insta::assert_snapshot!(run.stdout);
}

#[test]
fn html_pages_read_as_nodes() {
    // T445 (D324, D333 (e)): `Html.nodes` gives the public shape of a
    // page, `Html.Node.t`, while `Html.t` stays opaque. Each kind of node:
    // an element with its attributes in order, text unescaped, raw HTML not
    // parsed; a fragment melts into its parent, an element with no content
    // has no children, a boolean attribute is `""` and one left out is not
    // there; the attributes of htmx and of a component (D149) read as names
    // and values.
    let run = run(
        "htmlnodes",
        r##"open Html

@deriving(Http.Route)
type route = | @Http.Route.post("/todos") AddTodo

let show = (n: Html.Node.t): string =>
  switch n {
  | Html.Node.Element({tag, attributes, children}) =>
    `<${tag} ${attributes->Array.map(((k, v)) => `${k}=${v}`)->Array.join(" ")}> ${children->Array.length}`
  | Html.Node.Text(s) => `text ${s}`
  | Html.Node.Raw(s) => `raw ${s}`
  }

let rec walk = (nodes: array<Html.Node.t>, depth: int): unit =>
  for n in nodes {
    Console.log(`${String.repeat("  ", depth)}${show(n)}`)
    switch n {
    | Html.Node.Element({children}) => walk(children, depth + 1)
    | _ => ()
    }
  }

let update = (_req: Http.request, _m: Json.t, msg: Json.t): result<Json.t, string> => Ok(msg)
let view = (m: Json.t, on: Json.t => Attr.t): Html.t =>
  button([on(Json.string("b"))], [text(Json.print(m))])

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let page = div([id("top"), class("a b"), hidden(false)], [
    fragment([text("a < b & c"), fragment([]), raw("<b>not <i>parsed</b>")]),
    input([type_("checkbox"), checked(true), required(false), name("x")]),
    br([]),
    form([Htmx.request(AddTodo), Htmx.target(Htmx.Id("list")), Htmx.swap(Htmx.BeforeEnd)], [
      Html.node("my-widget", [Attr.data("n", "1")], []),
    ]),
    script([], [text("if (a < b) {}")]),
  ])
  walk(Html.nodes(page), 0)
  // A fragment at the root gives its children; nothing gives nothing.
  Console.log(Html.nodes(fragment([text("x"), br([])]))->Array.length)
  Console.log(Html.nodes(fragment([]))->Array.length)
  Console.log(Html.nodes(text("x")) == [Html.Node.Text("x")])
  let secret = Bytes.fromString("0123456789abcdef0123456789abcdef")
  let Ok(key) = Http.Cookie.key(secret) else { return Ok() }
  let picker = Htmx.Component.make(~name="picker", ~update, ~view)
  let component = Htmx.Component.render(picker, key, Json.string("a"))
  // The model is signed, so only its name is shown.
  let rec names = (nodes: array<Html.Node.t>, depth: int): unit =>
    for n in nodes {
      switch n {
      | Html.Node.Element({tag, attributes, children}) => {
        let shown = attributes->Array.map(((k, v)) =>
          if k == "data-model" { k } else if k == "hx-on:htmx:before:request" { `${k}=...` } else { `${k}=${v}` })
        Console.log(`${String.repeat("  ", depth)}<${tag} ${shown->Array.join(" ")}>`)
        names(children, depth + 1)
      }
      | other => Console.log(`${String.repeat("  ", depth)}${show(other)}`)
      }
    }
  names(Html.nodes(component), 0)
  Ok()
}
"##,
        &[],
    );
    assert_eq!(run.status, 0, "{}", run.stderr);
    insta::assert_snapshot!(run.stdout);
}

/// The router of the tests of `PageTest` (T421): a sign-in page, a room
/// with lists, a form, two buttons of one name and raw HTML, and an answer
/// that is no page.
const PAGE_APP: &str = r##"open Html

let signIn = () =>
  html([lang("en")], [
    head([], [Html.title([], [text("Sign in here")])]),
    body([], [
      h1([], [text("Sign in")]),
      form([action("/login"), method("post")], [
        Html.label([for_("name")], [text("Your name")]),
        input([id("name"), name("name")]),
        input([type_("hidden"), name("csrf"), value("t0k3n")]),
        button([], [text("Sign in")]),
      ]),
    ]),
  ])

let room = () =>
  html([lang("en")], [
    body([], [
      header([], [nav([Html.aria("label", "Main")], [a([href("/")], [text("Home")])])]),
      main([], [
        h1([], [text("Room")]),
        p([], [text("Signed in as "), strong([], [text("ann")])]),
        ul([id("results")], [li([], [a([href("/n/1")], [text("WebSockets")])]), li([], [text("Two")])]),
        ul([id("others")], [li([], [text("Three")])]),
        p([id("note")], [text("  give a\n   title  ")]),
        Html.label([], [text("Title "), input([name("title"), placeholder("ignored")])]),
        input([type_("search"), placeholder("Search notes")]),
        input([type_("submit"), value("Add a note")]),
        span([id("tag")], [text("Tags")]),
        input([Html.aria("labelledby", "tag"), name("tags")]),
        img([src("/a.png"), alt("A cat")]),
        button([class("a")], [text("Save")]),
        div([id("box")], [button([class("b")], [text("Save")])]),
        button([hidden(true)], [text("Ghost")]),
        div([], [raw("<p>inside raw</p>")]),
      ]),
    ]),
  ])

pub let app = (): Http.router<string> =>
  Http.router()
  ->Http.get("/", _ => Ok(Http.html(signIn())))
  ->Http.get("/room", _ => Ok(Http.html(room())))
  ->Http.get("/api", _ => Ok(Http.json(Json.string("hi"))))
"##;

#[test]
fn page_tests_find_and_check() {
    // T421 (stdlib §7, D333 (a) to (e), (i)): `PageTest` sessions, the
    // locators and the checks. The passing test reads by role, name,
    // label, text and typed selector; each failing one shows the line of
    // the call, what was looked for, what the page has, the steps and the
    // last answer: nothing found, two found, raw HTML, an answer that is
    // no page, `expectNone`, and `within` that finds nothing.
    let tests = r##"open PageTest

let testFindsWhatAVisitorSees = () => {
  let s = PageTest.visit(app(), "/")
  Test.equal(s->PageTest.path, "/")
  Test.equal(s->PageTest.status, 200)
  s->PageTest.expect(Role(Heading, "Sign in"))
  s->PageTest.expect(Label("Your name"))
  s->PageTest.expect(Role(Textbox, "Your name"))
  // The title is in `head`, and a hidden field is not seen.
  s->PageTest.expectNone(Text("Sign in here"))
  s->PageTest.expectNone(Css(Html.Css.Selector.AttributeIs("name", "csrf")))
  let r = s->PageTest.goto("/room")
  Test.equal(r->PageTest.path, "/room")
  r->PageTest.expect(Role(Heading, "Room"))
  r->PageTest.expect(Text("Signed in as ann"))
  Test.equal(r->PageTest.count(Text("Signed in as ann")), 1)
  r->PageTest.expect(Role(Navigation, "Main"))
  r->PageTest.expect(Role(Link, "Home"))
  r->PageTest.expect(Any(Banner))
  r->PageTest.expect(Label("Title"))
  r->PageTest.expect(Role(Searchbox, "Search notes"))
  r->PageTest.expect(Role(Button, "Add a note"))
  r->PageTest.expect(Label("Tags"))
  r->PageTest.expect(Role(Img, "A cat"))
  r->PageTest.expectNone(Role(Button, "Ghost"))
  let list = r->PageTest.within(Css(Html.Css.Selector.Id("results")))
  list->PageTest.expect(Role(Link, "WebSockets"))
  Test.equal(list->PageTest.count(Any(ListItem)), 2)
  Test.equal(r->PageTest.count(Any(ListItem)), 3)
  let li = Html.Css.Selector.Child(Html.Css.Selector.Id("results"), Html.Css.Selector.Li)
  Test.equal(r->PageTest.count(Css(li)), 2)
  let first = Html.Css.Selector.And([Html.Css.Selector.Li, Html.Css.Selector.FirstChild])
  Test.equal(r->PageTest.count(Css(first)), 2)
  Test.equal(r->PageTest.text(Css(Html.Css.Selector.Id("note"))), "give a title")
  Test.equal(r->PageTest.find(Any(Link))->Array.length, 2)
  Test.equal(r->PageTest.within(Css(Html.Css.Selector.Id("box")))->PageTest.text(Role(Button, "Save")), "Save")
  Test.equal(PageTest.visit(app(), "/api")->PageTest.status, 200)
  Ok()
}

let testAButtonThatIsNotThere = () => {
  let s = PageTest.visit(app(), "/")
  s->PageTest.expect(Role(Button, "Sign up"))
}

let testTwoButtonsOfOneName = () => {
  let r = PageTest.visit(app(), "/")->PageTest.goto("/room")
  let _ = r->PageTest.text(Role(Button, "Save"))
}

let testRawHtmlIsNotSearched = () =>
  PageTest.visit(app(), "/room")->PageTest.expect(Text("inside raw"))

let testAnAnswerThatIsNoPage = () =>
  PageTest.visit(app(), "/api")->PageTest.expect(Any(Heading))

let testExpectNoneFindsOne = () =>
  PageTest.visit(app(), "/room")->PageTest.expectNone(Role(Heading, "Room"))

let testWithinFindsNothing = () => {
  let r = PageTest.visit(app(), "/room")
  let _ = r->PageTest.within(Css(Html.Css.Selector.Id("missing")))
}

let testNoFieldOfThatLabel = () =>
  PageTest.visit(app(), "/")->PageTest.expect(Label("Password"))

let testNoDialog = () =>
  PageTest.visit(app(), "/")->PageTest.expect(Any(Dialog))
"##;
    let run = hex_test(
        "pagetest",
        &[
            (
                "src/main.hex",
                "pub let main = (_args: array<string>): result<unit, Error.t> => Ok()\n",
            ),
            ("src/app.hex", PAGE_APP),
            ("src/app.test.hex", tests),
        ],
        &[],
    );
    assert_eq!(run.stderr, "");
    assert_eq!(run.status, 1, "{}", run.stdout);
    insta::assert_snapshot!(run.stdout);
}

/// The routers of the tests of `PageTest`'s actions (T422): sign in and out
/// with a signed cookie behind the CSRF middleware, redirects that loop and
/// that leave the app, and forms of every kind of field.
const PAGE_FORMS_APP: &str = r##"open Html

let key = switch Http.Cookie.key(Bytes.fromString("0123456789abcdef0123456789abcdef")) {
| Ok(k) => k
| Error(_) => panic("a weak key")
}

let goTo = (status: int, path: string): Http.response => {
  ...Http.text("", ~status),
  headers: Http.Headers.fromArray([("location", path)]),
}

let page = (title: string, content: array<Html.t>) =>
  html([lang("en")], [head([], [Html.title([], [text(title)])]), body([], content)])

let home = (req: Http.request): Http.response => {
  let token = Http.Request.csrfToken(req)
  switch Http.Cookie.getSigned(req, key, "session") {
  | Some(who) =>
    Http.html(page("Room", [
      h1([], [text("Room")]),
      p([], [text(`Signed in as ${who}`)]),
      form([method("post"), action("/logout")], [
        input([type_("hidden"), name("_csrf"), value(token)]),
        button([], [text("Sign out")]),
      ]),
    ]))
  | None =>
    Http.html(page("Sign in", [
      h1([], [text("Sign in")]),
      form([method("post"), action("/login")], [
        input([type_("hidden"), name("_csrf"), value(token)]),
        Html.label([for_("name")], [text("Your name")]),
        input([id("name"), name("name")]),
        button([], [text("Sign in")]),
      ]),
    ]))
  }
}

let login = (req: Http.request): result<Http.response, string> => {
  let form = req->Http.Request.formData->Result.mapError(e => `${e}`)?
  let who = form->Form.get("name")->Option.getOr("")->String.trim
  if who == "" {
    return Ok(Http.html(page("Sign in", [p([], [text("give a name")])]), ~status=400))
  }
  Ok(
    goTo(303, "/")->Http.Cookie.setSigned(key, "session", who, ~maxAge=Duration.seconds(12 * 3600)),
  )
}

pub let app = (): Http.router<string> =>
  Http.router()
  ->Http.use(Http.Middleware.csrf(key))
  ->Http.get("/", req => Ok(home(req)))
  ->Http.post("/login", login)
  ->Http.post("/logout", _ => Ok(goTo(303, "/")->Http.Cookie.delete("session")))
  ->Http.get("/loop/a", _ => Ok(goTo(302, "/loop/b")))
  ->Http.get("/loop/b", _ => Ok(goTo(302, "/loop/a")))
  ->Http.get("/away", _ => Ok(goTo(302, "https://example.com/x")))

let formsPage = () =>
  page("Forms", [
    h1([], [text("Forms")]),
    form([action("/search")], [
      Html.label([for_("q")], [text("Search")]),
      input([id("q"), name("q"), type_("search")]),
      Html.label([], [input([type_("checkbox"), name("tags"), value("a"), checked(true)]), text("Tag a")]),
      Html.label([], [input([type_("checkbox"), name("tags"), value("b")]), text("Tag b")]),
      button([], [text("Find")]),
    ]),
    form([method("post"), action("/upload"), enctype("multipart/form-data")], [
      Html.label([for_("doc")], [text("Document")]),
      input([id("doc"), name("doc"), type_("file")]),
      Html.label([for_("kind")], [text("Kind")]),
      select([id("kind"), name("kind")], [
        option([value("note")], [text("Note")]),
        option([value("pic")], [text("Picture")]),
      ]),
      Html.label([], [input([type_("radio"), name("size"), value("s"), checked(true)]), text("Small")]),
      Html.label([], [input([type_("radio"), name("size"), value("l")]), text("Large")]),
      Html.label([for_("about")], [text("About")]),
      textarea([id("about"), name("about")], [text("nothing yet")]),
      button([], [text("Send")]),
    ]),
    form([method("post"), action("/echo")], [
      input([name("x"), value("1"), Html.aria("label", "X")]),
      input([type_("hidden"), name("y"), value("2")]),
    ]),
    form([method("post"), action("/moved")], [
      input([name("x"), value("3"), Html.aria("label", "Z")]),
    ]),
    a([href("/admin/")], [text("Admin")]),
  ])

let got = (fields: array<(string, string)>) =>
  page("Got", [
    h1([], [text("Got")]),
    ul([], fields->Array.map(((k, v)) => li([], [text(`${k}=${v}`)]))),
  ])

let upload = (req: Http.request): result<Http.response, string> => {
  let form = req->Http.Request.formData->Result.mapError(e => `${e}`)?
  let doc = switch form->Form.getFile("doc") {
  | Some(f) => {
    let body = switch Form.bytes(f) {
    | Ok(b) => Bytes.toString(b)->Result.getOr("?")
    | Error(_) => "?"
    }
    `${f.filename} ${f.contentType} ${body}`
  }
  | None => "none"
  }
  let fields = ["kind", "size", "about"]->Array.map(k => (k, form->Form.get(k)->Option.getOr("-")))
  Ok(Http.html(got(Array.concat(fields, [("doc", doc)]))))
}

let echo = (req: Http.request): result<Http.response, string> => {
  let form = req->Http.Request.formData->Result.mapError(e => `${e}`)?
  Ok(Http.html(got(["x", "y"]->Array.map(k => (k, form->Form.get(k)->Option.getOr("-"))))))
}

pub let forms = (): Http.router<string> =>
  Http.router()
  ->Http.get("/", _ => Ok(Http.html(formsPage())))
  ->Http.get("/search", _ => Ok(Http.html(page("Found", [h1([], [text("Found")])]))))
  ->Http.post("/upload", upload)
  ->Http.post("/echo", echo)
  ->Http.post("/moved", _ => Ok(goTo(307, "/echo")))
  ->Http.get("/admin/", _ =>
    Ok(Http.html(page("Admin", [h1([], [text("Admin")])]))->Http.Cookie.set("admin", "1", ~path="/admin")))
  ->Http.get("/admin/who", req => Ok(Http.text(Http.Cookie.get(req, "admin")->Option.getOr("nobody"))))
  ->Http.get("/who", req => Ok(Http.text(Http.Cookie.get(req, "admin")->Option.getOr("nobody"))))
"##;

#[test]
fn page_tests_follow_links_and_send_forms() {
    // T422 (stdlib §7, D333 (f), (g)): `click`, `fill`, `check`,
    // `uncheck`, `select`, `attach` and `submit`; forms sent as a browser
    // sends them, with their hidden fields (the CSRF token), urlencoded,
    // multipart and by `GET`; redirects followed, 307 with its form, at
    // most 20, and an address outside the app ends the session; cookies
    // kept by their `Path` and until they expire on the task's clock;
    // `cookies`, `setCookie` and `fetch`. The failing tests show the
    // messages: a redirect loop, a click that does nothing, a missing
    // option, `fill` on a button, and looking after leaving the app.
    let tests = r##"open PageTest

let signIn = (app: Http.router<string>, who: string): PageTest.t =>
  PageTest.visit(app, "/")
  ->PageTest.fill(Label("Your name"), who)
  ->PageTest.click(Role(Button, "Sign in"))

let testSignInAndOut = () => {
  let room = signIn(app(), "ann")
  Test.equal(room->PageTest.path, "/")
  room->PageTest.expect(Role(Heading, "Room"))
  room->PageTest.expect(Text("Signed in as ann"))
  Test.equal(room->PageTest.cookies->Map.has("session"), true)
  let out = room->PageTest.click(Role(Button, "Sign out"))
  Test.equal(out->PageTest.path, "/")
  out->PageTest.expect(Role(Heading, "Sign in"))
  Test.equal(out->PageTest.cookies->Map.has("session"), false)
  // The session before is still signed in: a session is a value.
  room->PageTest.goto("/")->PageTest.expect(Role(Heading, "Room"))
}

let testTheSessionEndsAfterTwelveHours = () =>
  Time.withFixed(Time.now(), () => {
    let room = signIn(app(), "ann")
    Time.advance(Duration.seconds(11 * 3600))
    room->PageTest.goto("/")->PageTest.expect(Role(Heading, "Room"))
    Time.advance(Duration.seconds(3600))
    room->PageTest.goto("/")->PageTest.expect(Role(Heading, "Sign in"))
    Test.equal(room->PageTest.cookies->Map.has("session"), false)
  })

let testAFormWithoutItsTokenIsRefused = () => {
  let s = PageTest.visit(app(), "/")
  Test.equal(s->PageTest.cookies->Map.has("csrf"), true)
  let form = Form.fromEntries([("name", "eve")])
  let forged = Http.Request.post("/login", ~form=form)
  let (answer, _) = Log.collect(() => s->PageTest.fetch(forged))
  Test.equal(answer.status, 403)
  // The page is as it was.
  s->PageTest.expect(Role(Heading, "Sign in"))
  let unsigned = s->PageTest.setCookie("session", "eve")->PageTest.goto("/")
  unsigned->PageTest.expect(Role(Heading, "Sign in"))
}

let testAnAddressOutsideEndsTheSession = () => {
  let s = PageTest.visit(app(), "/away")
  Test.equal(s->PageTest.path, "https://example.com/x")
  Test.equal(s->PageTest.status, 302)
}

let testFormsAreSentAsABrowserSendsThem = () => {
  let s = PageTest.visit(forms(), "/")
  let found =
    s
    ->PageTest.fill(Label("Search"), "web sockets")
    ->PageTest.click(Role(Checkbox, "Tag b"))
    ->PageTest.uncheck(Label("Tag a"))
    ->PageTest.click(Role(Button, "Find"))
  Test.equal(found->PageTest.path, "/search?q=web+sockets&tags=b")
  found->PageTest.expect(Role(Heading, "Found"))
  let sent =
    s
    ->PageTest.attach(Label("Document"), Bytes.fromString("hello"), ~filename="a.txt", ~contentType="text/plain")
    ->PageTest.select(Label("Kind"), "Picture")
    ->PageTest.check(Role(Radio, "Large"))
    ->PageTest.fill(Label("About"), "a cat")
    ->PageTest.click(Role(Button, "Send"))
  sent->PageTest.expect(Text("kind=pic"))
  sent->PageTest.expect(Text("size=l"))
  sent->PageTest.expect(Text("about=a cat"))
  sent->PageTest.expect(Text("doc=a.txt text/plain hello"))
  let plain = s->PageTest.submit(Label("X"))
  plain->PageTest.expect(Text("x=1"))
  plain->PageTest.expect(Text("y=2"))
  // A 307 sends the form again, to where it points.
  let moved = s->PageTest.submit(Label("Z"))
  Test.equal(moved->PageTest.path, "/echo")
  moved->PageTest.expect(Text("x=3"))
  let empty = s->PageTest.click(Role(Button, "Send"))
  empty->PageTest.expect(Text("kind=note"))
  empty->PageTest.expect(Text("about=nothing yet"))
}

let testACookieGoesByItsPath = () => {
  let admin = PageTest.visit(forms(), "/")->PageTest.click(Role(Link, "Admin"))
  Test.equal(admin->PageTest.path, "/admin/")
  Test.equal(admin->PageTest.cookies->Map.get("admin"), Some("1"))
  let ask = (path: string) =>
    admin->PageTest.fetch(Http.Request.get(path))->Http.Response.text
  Test.equal(ask("/admin/who"), "1")
  Test.equal(ask("/who"), "nobody")
}

let testARedirectLoop = () => {
  let _ = PageTest.visit(app(), "/loop/a")
}

let testAClickThatDoesNothing = () => {
  let _ = PageTest.visit(app(), "/")->PageTest.click(Role(Heading, "Sign in"))
}

let testAnOptionThatIsNotThere = () => {
  let _ = PageTest.visit(forms(), "/")->PageTest.select(Label("Kind"), "Video")
}

let testFillingAButton = () => {
  let _ = PageTest.visit(forms(), "/")->PageTest.fill(Role(Button, "Send"), "x")
}

let testLookingAfterLeaving = () =>
  PageTest.visit(app(), "/away")->PageTest.expect(Any(Heading))
"##;
    let run = hex_test(
        "pageforms",
        &[
            (
                "src/main.hex",
                "pub let main = (_args: array<string>): result<unit, Error.t> => Ok()\n",
            ),
            ("src/app.hex", PAGE_FORMS_APP),
            ("src/app.test.hex", tests),
        ],
        &[],
    );
    assert_eq!(run.stderr, "");
    assert_eq!(run.status, 1, "{}", run.stdout);
    insta::assert_snapshot!(run.stdout);
}

const PAGE_HTMX_APP: &str = r##"open Html

let key = switch Http.Cookie.key(Bytes.fromString("0123456789abcdef0123456789abcdef")) {
| Ok(k) => k
| Error(_) => panic("a weak key")
}

@deriving(Http.Route)
type route =
  | @Http.Route.get("/") Home
  | @Http.Route.post("/items") Add
  | @Http.Route.get("/items/:id/edit") Edit({id: int, text?: string})
  | @Http.Route.put("/items/:id") Save({id: int})
  | @Http.Route.delete("/items/:id") Remove({id: int})
  | @Http.Route.get("/later") Later
  | @Http.Route.get("/search") Search({q?: string})
  | @Http.Route.get("/boosted") Boosted

@deriving(Json)
type count = {n: int}

@deriving(Json)
type countMsg = Up

@deriving(Json)
type pollMsg = Yes

let counter = (): Htmx.Component.t<count, countMsg, string> => {
  let update = (_req: Http.request, m: count, _msg: countMsg): result<count, string> =>
    Ok({n: m.n + 1})
  let view = (m: count, on: countMsg => Attr.t): Html.t =>
    span([], [output([], [text(`${m.n}`)]), button([on(Up), Html.aria("label", "Count up")], [text("+")])])
  Htmx.Component.make(~name="counter", ~update, ~view)
}

let poll = (): Htmx.Component.t<count, pollMsg, string> => {
  let update = (_req: Http.request, m: count, _msg: pollMsg): result<count, string> =>
    Ok({n: m.n + 1})
  let view = (m: count, on: pollMsg => Attr.t): Html.t =>
    section([], [
      p([], [text(`${m.n} votes`)]),
      button([on(Yes)], [text("Yes")]),
      Htmx.Component.render(counter(), key, {n: 0}),
    ])
  Htmx.Component.make(~name="poll", ~update, ~view)
}

let item = (id: int, label: string) =>
  li([Html.id(`item-${id}`)], [
    span([], [text(label)]),
    button([
      Htmx.request(Edit({id, text: label})),
      Htmx.target(Htmx.Closest(Htmx.Css.Li)),
      Htmx.swap(Htmx.OuterHTML),
      Html.aria("label", `Edit ${label}`),
    ], [text("Edit")]),
    button([
      Htmx.request(Remove({id: id})),
      Htmx.target(Htmx.Closest(Htmx.Css.Li)),
      Htmx.swap(Htmx.Delete),
      Html.aria("label", `Delete ${label}`),
    ], [text("Delete")]),
  ])

let home = (req: Http.request) => {
  let token = Http.Request.csrfToken(req)
  html([lang("en")], [
    head([], [Html.title([], [text("List")])]),
    body([Htmx.inherited(Htmx.headers([("x-csrf-token", token)]))], [
      h1([], [text("List")]),
      nav([Htmx.inherited(Htmx.boost(true))], [a([href("/boosted")], [text("Boosted")])]),
      form([
        Htmx.request(Add),
        Htmx.target(Htmx.Id("items")),
        Htmx.swap(Htmx.BeforeEnd),
        Htmx.status("4xx", ~target=Htmx.Id("error"), ~swap=Htmx.InnerHTML),
      ], [
        Html.label([for_("text")], [text("New item")]),
        input([id("text"), name("text")]),
        button([], [text("Add")]),
      ]),
      p([id("error")], []),
      p([id("last")], [text("last: none")]),
      ul([id("items")], [item(1, "milk")]),
      div([Attr.custom("hx-get", "/later"), Htmx.trigger(Htmx.Load)], [text("Loading")]),
      div([id("more"), Attr.custom("hx-get", "/later"), Htmx.trigger(Htmx.Revealed)], []),
      input([
        type_("search"),
        name("q"),
        Htmx.request(Search({q: ?None})),
        Htmx.trigger(Htmx.Input, ~delay=Duration.milliseconds(200)),
        Htmx.target(Htmx.Id("found")),
        Html.aria("label", "Search"),
      ]),
      button([
        Htmx.request(Later),
        Htmx.target(Htmx.Id("found")),
        Htmx.select(Htmx.Css.Class("pick")),
      ], [text("Pick")]),
      div([id("found")], []),
      Htmx.Component.render(poll(), key, {n: 0}),
      button([Attr.custom("hx-on:click", "alert(1)")], [text("Help")]),
      button([Attr.custom("hx-get", "/later"), Attr.custom("hx-target", "#found ~ p")], [text("Broken")]),
    ]),
  ])
}

pub let app = (): Http.router<string> => {
  let next = Shared.make(1)
  let handle = (req: Http.request, r: route): result<Http.response, string> =>
    switch r {
    | Home => Ok(Http.html(home(req)))
    | Add => {
      let form = req->Http.Request.formData->Result.mapError(e => `${e}`)?
      let label = form->Form.get("text")->Option.getOr("")->String.trim
      if label == "" {
        Ok(Http.html(text("give a text"), ~status=422))
      } else if label == "milk" {
        Ok(
          Http.html(text("milk is there already"))
          ->Htmx.Response.retarget(Htmx.Id("error"))
          ->Htmx.Response.reswap(Htmx.InnerHTML),
        )
      } else {
        let n = Shared.update(next, k => k + 1)
        Ok(Http.html(fragment([
          item(n, label),
          span([id("last"), Htmx.swapOob(true)], [text(`last: ${label}`)]),
          Htmx.partial(Htmx.Id("error"), []),
        ])))
      }
    }
    | Edit({id, text: label}) => {
      let old = label->Option.getOr("")
      Ok(Http.html(li([Html.id(`item-${id}`)], [
        form([
          Htmx.request(Save({id: id})),
          Htmx.target(Htmx.Closest(Htmx.Css.Li)),
          Htmx.swap(Htmx.OuterHTML),
        ], [
          input([name("text"), value(old), Html.aria("label", "Text")]),
          button([], [text("Save")]),
        ]),
      ])))
    }
    | Save({id}) => {
      let form = req->Http.Request.formData->Result.mapError(e => `${e}`)?
      Ok(Http.html(item(id, form->Form.get("text")->Option.getOr(""))))
    }
    | Remove(_) => Ok(Http.html(fragment([])))
    | Later => Ok(Http.html(fragment([p([class("pick")], [text("Loaded")]), p([], [text("Not picked")])])))
    | Search({q}) => {
      let into = Htmx.Request.target(req)->Option.map(e => `${e.tag}#${e.id->Option.getOr("")}`)->Option.getOr("-")
      let how = if Htmx.Request.isHtmx(req) { "htmx" } else { "page" }
      Ok(Http.html(p([], [text(`found ${q->Option.getOr("")} (${how}, into ${into})`)])))
    }
    | Boosted => {
      let by = if Htmx.Request.boosted(req) { "by htmx" } else { "by hand" }
      Ok(Http.html(html([], [body([], [h1([], [text("Boosted")]), p([], [text(`boosted page, ${by}`)])])])))
    }
    }
  Http.router()
  ->Http.use(Http.Middleware.csrf(key))
  ->Htmx.Component.mount(poll(), ~key)
  ->Htmx.Component.mount(counter(), ~key)
  ->Http.routes(handle)
}
"##;

const PAGE_HTMX_MORE: &str = r##"open Html

let withHeader = (res: Http.response, name: string, value: string): Http.response => {
  let mut h = res.headers
  h->Http.Headers.set(name, value)
  {...res, headers: h}
}

let echo = (req: Http.request): result<Http.response, string> => {
  let form = req->Http.Request.formData->Result.mapError(e => `${e}`)?
  let fields =
    Form.entries(form)->Array.map(((k, v)) => `${k}=${v}`)->Array.join(" ")
  let header = (n: string) =>
    Http.Request.headers(req)->Http.Headers.get(n)->Option.getOr("-")
  let line = `${fields} | x-a=${header("x-a")} x-b=${header("x-b")} type=${header("hx-request-type")} source=${header("hx-source")}`
  Ok(Http.html(text(line)))
}

let row = (id: string, label: string) => li([Html.id(id)], [text(label)])

let page = () =>
  html([], [
    body([Htmx.inherited(Htmx.headers([("x-a", "1")]))], [
      h1([], [text("More")]),
      input([id("extra"), name("extra"), value("yes"), Html.aria("label", "Extra")]),
      div([Htmx.inherited(Htmx.append(Htmx.headers([("x-b", "2")])))], [
        button([
          id("tag"),
          name("which"),
          value("tag"),
          Attr.custom("hx-post", "/echo"),
          Htmx.include_(Htmx.Id("extra")),
          Htmx.vals(Json.object([("kind", Json.string("x"))])),
          Htmx.target(Htmx.Id("echo")),
          Htmx.swap(Htmx.TextContent),
        ], [text("Tag")]),
      ]),
      p([id("echo")], []),
      ul([id("rows")], [row("r1", "one"), row("r2", "two")]),
      button([
        Attr.custom("hx-get", "/rows"),
        Htmx.target(Htmx.Id("rows")),
        Htmx.swap(Htmx.Upsert),
      ], [text("Upsert")]),
      section([class("box")], [p([class("note")], [text("first")])]),
      button([
        Attr.custom("hx-get", "/top"),
        Htmx.target(Htmx.Matches(Htmx.Css.Section->Htmx.Css.dot("box")->Htmx.Css.child(Htmx.Css.P))),
        Htmx.swap(Htmx.BeforeBegin),
      ], [text("Top")]),
      button([Attr.custom("hx-get", "/go"), Htmx.target(Htmx.Id("echo"))], [text("Go")]),
      button([Attr.custom("hx-get", "/push"), Htmx.target(Htmx.Id("echo"))], [text("Push")]),
      button([Attr.custom("hx-get", "/swapped"), Htmx.target(Htmx.Id("echo"))], [text("Reswap")]),
      button([Attr.custom("hx-get", "/empty"), Htmx.target(Htmx.Id("echo"))], [text("Nothing")]),
    ]),
  ])

pub let app = (): Http.router<string> =>
  Http.router()
  ->Http.get("/", _ => Ok(Http.html(page())))
  ->Http.post("/echo", echo)
  ->Http.get("/rows", _ => Ok(Http.html(fragment([row("r2", "TWO"), row("r3", "three")]))))
  ->Http.get("/top", _ => Ok(Http.html(p([], [text("above")]))))
  ->Http.get("/go", _ => Ok(Http.html(fragment([]))->withHeader("HX-Redirect", "/done")))
  ->Http.get("/done", _ => Ok(Http.html(h1([], [text("Done")]))))
  ->Http.get("/push", _ => Ok(Http.html(text("pushed"))->withHeader("HX-Push-Url", "/pushed")))
  ->Http.get("/swapped", _ =>
    Ok(
      Http.html(span([], [text("swapped")]))
      ->Htmx.Response.retarget(Htmx.Id("rows"))
      ->Htmx.Response.reswap(Htmx.AfterBegin),
    )
  )
  ->Http.get("/empty", _ => Ok(Http.text("", ~status=204)))
"##;

const PAGE_HTMX_SELECTORS: &str = r##"open Html
module S = {
  include Html.Css.Selector
}

// Each selector, with the page part it must find: the element the
// selector matches holds "here".
let cases: array<(S.t, Html.t)> = [
  (S.Class("a-b_c"), div([class("a-b_c")], [text("here")])),
  (S.Id("x:1"), div([id("x:1")], [text("here")])),
  (S.Attribute("data-k"), div([Attr.custom("data-k", "")], [text("here")])),
  (S.AttributeIs("data-k", "a \"q\" b"), div([Attr.custom("data-k", "a \"q\" b")], [text("here")])),
  (S.And([S.Li, S.Class("done")]), ul([], [li([], []), li([class("done")], [text("here")])])),
  (S.Descendant(S.Nav, S.A), nav([], [p([], [a([href("/")], [text("here")])])])),
  (S.Child(S.Ul, S.Li->S.dot("on")), ul([], [li([class("on")], [text("here")])])),
  (S.Any([S.Section, S.Article]), article([], [text("here")])),
  (S.Custom("my-box"), Html.node("my-box", [], [text("here")])),
  (S.And([S.Li, S.FirstChild]), ul([], [li([], [text("here")]), li([], [])])),
  (S.And([S.Li, S.LastChild]), ul([], [li([], []), li([], [text("here")])])),
  (S.And([S.Li, S.NthChild(2, 0)]), ul([], [li([], []), li([], [text("here")])])),
  (S.And([S.Li, S.NthChild(0, 3)]), ul([], [li([], []), li([], []), li([], [text("here")])])),
  (S.And([S.Li, S.NthChild(-1, 1)]), ul([], [li([], [text("here")]), li([], [])])),
  (S.And([S.Div, S.Not(S.Class("off"))]), fragment([div([class("off")], []), div([], [text("here")])])),
  (S.And([S.Div, S.Has(S.Strong)]), fragment([div([], []), div([], [strong([], [text("here")])])])),
  (S.And([S.Input, S.Checked]), fragment([input([]), input([checked(true)]), p([], [text("here")])])),
  (S.And([S.Button, S.Disabled]), fragment([button([], []), button([disabled(true)], [text("here")])])),
  (S.And([S.Div, S.Not(S.Any([S.Class("a"), S.Class("b")]))]), fragment([div([class("a")], []), div([class("b")], []), div([], [text("here")])])),
]

let page = (k: int): Html.t => {
  let (sel, part) = cases->Array.unsafeGet(k)
  html([], [body([], [
    part,
    button([Attr.custom("hx-get", "/x"), Htmx.target(Htmx.Matches(sel)), Htmx.swap(Htmx.AfterEnd)], [text("Go")]),
  ])])
}

pub let app = (): Http.router<string> =>
  Http.router()
  ->Http.get("/:k", req => {
    let k = Http.param(req, "k")->Int.parse(_)->Option.getOr(0)
    Ok(Http.html(page(k)))
  })
  ->Http.get("/x", _ => Ok(Http.html(span([class("got")], [text("got")]))))

pub let total = Array.length(cases)
"##;

#[test]
fn page_tests_follow_htmx() {
    // T423 (stdlib §7, D333 (g), (h)): actions make the events a browser
    // makes, `load` comes when its element enters the page and `trigger`
    // makes the rest; the element that waits sends its request as htmx 4
    // does (form values, `hx-include`, `hx-vals`, `hx-headers` with
    // `:inherited` and `:append`, the `HX-*` headers), and the answer is
    // swapped in: a list with add, edit and delete, a 4xx where
    // `hx-status` says, `hx-swap-oob` and `<hx-partial>`, `hx-select`,
    // `hx-boost`, a component with one inside it that keeps its model, the
    // answer headers, and every selector `Html.Css.Selector` writes read
    // back. The failing tests show the messages: a click that only runs
    // JavaScript, a selector written by hand that does not read, and a
    // trigger nothing waits for.
    let run = hex_test(
        "pagehtmx",
        &[
            (
                "src/main.hex",
                "pub let main = (_args: array<string>): result<unit, Error.t> => Ok()\n",
            ),
            ("src/app.hex", PAGE_HTMX_APP),
            (
                "src/app.test.hex",
                r##"open PageTest

let testAListWithAddEditAndDelete = () => {
  let s = PageTest.visit(app(), "/")
  // The element that waits for `load` has sent its request.
  s->PageTest.expectNone(Text("Loading"))
  let added = s->PageTest.fill(Label("New item"), "bread")->PageTest.click(Role(Button, "Add"))
  Test.equal(added->PageTest.count(Any(ListItem)), 2)
  added->PageTest.expect(Role(Button, "Edit bread"))
  // An element of the answer with `hx-swap-oob` goes to its own place.
  added->PageTest.expect(Text("last: bread"))
  let editing = added->PageTest.click(Role(Button, "Edit bread"))
  let saved =
    editing->PageTest.fill(Label("Text"), "rye bread")->PageTest.click(Role(Button, "Save"))
  saved->PageTest.expect(Role(Button, "Edit rye bread"))
  let gone = saved->PageTest.click(Role(Button, "Delete milk"))
  Test.equal(gone->PageTest.count(Any(ListItem)), 1)
  gone->PageTest.expectNone(Text("milk"))
  Test.equal(gone->PageTest.path, "/")
}

let testAnErrorGoesWhereHxStatusSays = () => {
  let refused = PageTest.visit(app(), "/")->PageTest.click(Role(Button, "Add"))
  Test.equal(refused->PageTest.status, 422)
  Test.equal(refused->PageTest.text(Css(Html.Css.Selector.Id("error"))), "give a text")
  Test.equal(refused->PageTest.count(Any(ListItem)), 1)
  let taken = refused->PageTest.fill(Label("New item"), "milk")->PageTest.click(Role(Button, "Add"))
  Test.equal(taken->PageTest.text(Css(Html.Css.Selector.Id("error"))), "milk is there already")
  Test.equal(taken->PageTest.count(Any(ListItem)), 1)
  // A `<hx-partial>` empties the error of the try before.
  let fine = taken->PageTest.fill(Label("New item"), "eggs")->PageTest.click(Role(Button, "Add"))
  Test.equal(fine->PageTest.text(Css(Html.Css.Selector.Id("error"))), "")
}

let testSearchAsYouTypeAndSelect = () => {
  let s = PageTest.visit(app(), "/")->PageTest.fill(Label("Search"), "socket")
  s->PageTest.expect(Text("found socket (htmx, into div#found)"))
  let picked = s->PageTest.click(Role(Button, "Pick"))
  // `hx-select` keeps only `.pick` of the answer.
  let found = picked->PageTest.within(Css(Html.Css.Selector.Id("found")))
  found->PageTest.expect(Text("Loaded"))
  found->PageTest.expectNone(Text("Not picked"))
  let more = picked->PageTest.trigger(Css(Html.Css.Selector.Id("more")), Htmx.Revealed)
  Test.equal(more->PageTest.count(Text("Not picked")), 2)
}

let testAComponentKeepsItsModel = () => {
  let s = PageTest.visit(app(), "/")
  let counted =
    s->PageTest.click(Role(Button, "Count up"))->PageTest.click(Role(Button, "Count up"))
  Test.equal(counted->PageTest.text(Css(Html.Css.Selector.Output)), "2")
  let voted = counted->PageTest.click(Role(Button, "Yes"))
  voted->PageTest.expect(Text("1 votes"))
  // The counter inside the poll keeps its own model (`hx-morph-skip`).
  Test.equal(voted->PageTest.text(Css(Html.Css.Selector.Output)), "2")
  let again = voted->PageTest.click(Role(Button, "Count up"))
  Test.equal(again->PageTest.text(Css(Html.Css.Selector.Output)), "3")
  again->PageTest.expect(Text("1 votes"))
}

let testABoostedLink = () => {
  let s = PageTest.visit(app(), "/")->PageTest.click(Role(Link, "Boosted"))
  Test.equal(s->PageTest.path, "/boosted")
  s->PageTest.expect(Text("boosted page, by htmx"))
}

let testAClickThatOnlyRunsJavaScript = () => {
  let _ = PageTest.visit(app(), "/")->PageTest.click(Role(Button, "Help"))
}

let testATargetThatDoesNotRead = () => {
  let _ = PageTest.visit(app(), "/")->PageTest.click(Role(Button, "Broken"))
}

let testATriggerNothingWaitsFor = () => {
  let _ = PageTest.visit(app(), "/")->PageTest.trigger(Role(Button, "Pick"), Htmx.Revealed)
}
"##,
            ),
            ("src/more.hex", PAGE_HTMX_MORE),
            (
                "src/more.test.hex",
                r##"open PageTest

let testWhatARequestCarries = () => {
  let s = PageTest.visit(More.app(), "/")->PageTest.fill(Label("Extra"), "sure")
  let sent = s->PageTest.click(Role(Button, "Tag"))
  Test.equal(
    sent->PageTest.text(Css(Html.Css.Selector.Id("echo"))),
    "which=tag extra=sure kind=x | x-a=1 x-b=2 type=partial source=button#tag",
  )
}

let testSwapsAndAnswerHeaders = () => {
  let s = PageTest.visit(More.app(), "/")
  let up = s->PageTest.click(Role(Button, "Upsert"))
  Test.equal(up->PageTest.count(Any(ListItem)), 3)
  up->PageTest.expect(Text("TWO"))
  up->PageTest.expectNone(Text("two"))
  let top = s->PageTest.click(Role(Button, "Top"))
  top->PageTest.expect(Text("above"))
  let gone = s->PageTest.click(Role(Button, "Go"))
  Test.equal(gone->PageTest.path, "/done")
  gone->PageTest.expect(Role(Heading, "Done"))
  let pushed = s->PageTest.click(Role(Button, "Push"))
  Test.equal(pushed->PageTest.path, "/pushed")
  pushed->PageTest.expect(Text("pushed"))
  let re = s->PageTest.click(Role(Button, "Reswap"))
  Test.equal(re->PageTest.count(Any(ListItem)), 2)
  Test.equal(re->PageTest.text(Css(Html.Css.Selector.Id("rows"))), "swapped one two")
  let none = s->PageTest.click(Role(Button, "Nothing"))
  Test.equal(none->PageTest.status, 204)
  none->PageTest.expect(Role(Heading, "More"))
}
"##,
            ),
            ("src/sel.hex", PAGE_HTMX_SELECTORS),
            (
                "src/sel.test.hex",
                r##"open PageTest

let testSelectorsReadBack = () => {
  for k in 0 to Sel.total - 1 {
    let s = PageTest.visit(Sel.app(), `/${k}`)->PageTest.click(Role(Button, "Go"))
    let html = Html.toString(s->PageTest.html)
    let span = html->String.indexOf("<span class=\"got\">")->Option.getOr(-1)
    let before = html->String.unsafeSlice(0, span)
    let here = before->String.lastIndexOf("here</")->Option.getOr(-1000)
    let right = if k == 16 { before->String.endsWith("<input checked=\"\">") } else { span - here < 26 }
    Test.equal((k, right), (k, true))
  }
}
"##,
            ),
        ],
        &[],
    );
    assert_eq!(run.stderr, "");
    assert_eq!(run.status, 1, "{}", run.stdout);
    insta::assert_snapshot!(run.stdout);
}

#[test]
fn html_values_in_tests() {
    // T128: `Test.equal` on `Html.t` passes for equal pages and shows both
    // pages rendered when they differ.
    let page = r#"open Html

pub let greeting = (name: string) => p([class("hi")], [text(`Hello, ${name}`)])
"#;
    let tests = r#"open Html

let testSame = () => Test.equal(greeting("Ann"), p([class("hi")], [text("Hello, Ann")]))

let testDifferent = () => Test.equal(greeting("Bob"), p([class("hi")], [text("Hello, <Bob>")]))
"#;
    let run = hex_test(
        "htmltest",
        &[
            (
                "src/main.hex",
                "pub let main = (_args: array<string>): result<unit, Error.t> => Ok()\n",
            ),
            ("src/page.hex", page),
            ("src/page.test.hex", tests),
        ],
        &[],
    );
    assert_eq!(run.stderr, "");
    assert_eq!(run.status, 1);
    insta::assert_snapshot!(run.stdout);
}

#[test]
fn html_pages_stream_and_forms_read() {
    // T129 (stdlib §5, D104): `Http.html` renders the page into the
    // connection in parts with chunked transfer, so a large page starts
    // arriving long before it is all written; HTTP/1.0 and `HEAD` get the
    // page whole or no body. `Http.Request.formData` reads urlencoded and
    // multipart forms, and refuses other bodies with `UnsupportedMediaType`
    // (T215).
    let served = Served::start(
        "htmlstream",
        r#"open Html

let rows = (n: int) =>
  html([], [body([], [ul([], Array.fromInitializer(n, i => li([class("row")], [text(`row ${i} <&>`)])))])])

let fields = (req: Http.request): result<Http.response, Http.httpError> => {
  let form = req->Http.Request.formData?
  let shown = form->Form.entries->Array.map(((n, v)) => `${n}=${v}`)->Array.join("|")
  Ok(Http.text(`${shown} has(b)=${form->Form.has("b")} all(a)=${form->Form.getAll("a")}`))
}

pub let main = (args: array<string>): result<unit, Error.t> => {
  let port = args->Array.unsafeGet(0)->Int.parse->Option.getOr(0)
  let app =
    Http.router(~onError=(e: Http.httpError) => Http.text(`${e}`, ~status=400))
    ->Http.get("/big", _ => Ok(Http.html(rows(30000))))
    ->Http.get("/small", _ => Ok(Http.html(p([], [text("hi")]), ~status=201)))
    ->Http.post("/form", fields)
  Console.log("listening")
  Http.serve(app, ~port)?
  Console.log("stopped")
  Ok()
}
"#,
    );
    use std::io::{Read, Write};
    // The large page, chunk by chunk, timed.
    let mut stream = std::net::TcpStream::connect(("127.0.0.1", served.port)).unwrap();
    stream
        // Long, for emulated x86-64 under load.
        .set_read_timeout(Some(Duration::from_secs(300)))
        .unwrap();
    let started = Instant::now();
    stream
        .write_all(b"GET /big HTTP/1.1\r\nhost: x\r\nconnection: close\r\n\r\n")
        .unwrap();
    let mut got = Vec::new();
    let mut first = None;
    let mut chunk = [0u8; 65536];
    loop {
        match stream.read(&mut chunk) {
            // A signal, such as another test's child ending, is no end.
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Ok(0) | Err(_) => break,
            Ok(n) => {
                got.extend_from_slice(&chunk[..n]);
                if first.is_none() && got.windows(4).any(|w| w == b"\r\n\r\n") {
                    first = Some(started.elapsed());
                }
            }
        }
    }
    let total = started.elapsed();
    let text = String::from_utf8_lossy(&got).to_string();
    let Some((head, body)) = text.split_once("\r\n\r\n") else {
        let shown: String = text.chars().take(300).collect();
        let server = served.stop();
        panic!(
            "no head in {} bytes after {total:?}: {shown:?}\nserver: {}",
            got.len(),
            server.stderr
        );
    };
    assert!(head.starts_with("HTTP/1.1 200 OK\r\n"), "{head}");
    assert!(head.contains("transfer-encoding: chunked"), "{head}");
    assert!(
        head.contains("content-type: text/html; charset=utf-8"),
        "{head}"
    );
    assert!(!head.contains("content-length"), "{head}");
    // Unchunk the body.
    let mut page = String::new();
    let mut rest = body;
    let mut chunks = 0;
    loop {
        let size = rest
            .split_once("\r\n")
            .and_then(|(size, after)| Some((usize::from_str_radix(size, 16).ok()?, after)))
            .filter(|(size, after)| after.len() >= size + 2);
        let Some((size, after)) = size else {
            let tail: String = rest
                .chars()
                .rev()
                .take(200)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect();
            let server = served.stop();
            panic!(
                "the body ends after {chunks} chunks and {} bytes, at {total:?}: {tail:?}\nserver: {}",
                got.len(),
                server.stderr
            );
        };
        if size == 0 {
            break;
        }
        chunks += 1;
        page.push_str(&after[..size]);
        rest = &after[size + 2..];
    }
    assert!(page
        .starts_with("<!DOCTYPE html><html><body><ul><li class=\"row\">row 0 &lt;&amp;&gt;</li>"));
    assert!(page.ends_with("<li class=\"row\">row 29999 &lt;&amp;&gt;</li></ul></body></html>"));
    assert_eq!(page.matches("<li").count(), 30000);
    assert!(chunks > 50, "{chunks} chunks");
    // The head came while the rest was still being rendered: most of the
    // time went after it. Rendered whole, the page would come at once.
    let first = first.unwrap();
    assert!(
        (total - first) * 2 > total,
        "first part after {first:?} of {total:?}"
    );
    // HTTP/1.0, which has no chunks: the page whole, with its length.
    let old = served.send("GET /small HTTP/1.0\r\nhost: x\r\n\r\n");
    assert!(old.starts_with("HTTP/1.1 201 Created\n"), "{old}");
    assert!(old.contains("content-length: 9\n"), "{old}");
    assert!(old.ends_with("\n<p>hi</p>"), "{old}");
    // HEAD: the head of a page, and no body.
    let head = served.get("HEAD", "/small");
    assert!(head.contains("transfer-encoding: chunked"), "{head}");
    assert!(head.ends_with("connection: close\n\n"), "{head:?}");
    // Forms.
    let form = |content_type: &str, body: &str| {
        served.send(&format!(
            "POST /form HTTP/1.1\r\nhost: x\r\nconnection: close\r\ncontent-type: {content_type}\r\n\
             content-length: {}\r\n\r\n{body}",
            body.len()
        ))
    };
    let body = |answer: String| answer.split_once("\n\n").unwrap().1.to_string();
    assert_eq!(
        body(form(
            "application/x-www-form-urlencoded",
            "a=1&b=caf%C3%A9+%26+%3Ctea%3E&a=%E2%9C%93"
        )),
        "a=1|b=café & <tea>|a=✓ has(b)=true all(a)=[\"1\", \"✓\"]"
    );
    assert_eq!(
        body(form(
            "multipart/form-data; boundary=----x",
            "------x\r\nContent-Disposition: form-data; name=\"a\"\r\n\r\nline\r\nnext & <b>\r\n\
             ------x\r\nContent-Disposition: form-data; name=\"f\"; filename=\"f.txt\"\r\n\r\nfile\r\n\
             ------x--\r\n"
        )),
        // `send` reads lines; Hex shows a carriage return as `\u{D}`.
        "a=line\nnext & <b> has(b)=false all(a)=[\"line\\u{D}\\nnext & <b>\"]"
    );
    assert_eq!(
        body(form("application/json", "{}")),
        "UnsupportedMediaType(\"application/json\")"
    );
    let server = served.stop();
    assert_eq!(server.stdout, "listening\nstopped\n", "{}", server.stderr);
    assert_eq!(server.status, 0, "{}", server.stderr);
}

#[test]
fn html_and_forms_in_http_test() {
    // T129: `Http.test` reads a page whole, and requests for it carry
    // headers, so a form can be tested with no socket.
    let api = r#"open Html

pub let app = (): Http.router<Http.httpError> =>
  Http.router()
  ->Http.get("/", _ => Ok(Http.html(p([], [text("<home>")]))))
  ->Http.post("/hi", req => {
      let name = req->Http.Request.formData?->Form.get("name")->Option.getOr("nobody")
      Ok(Http.html(p([], [text(`hi ${name}`)])))
    })
"#;
    let tests = r#"let urlencoded = [("content-type", "application/x-www-form-urlencoded")]

let testPages = () => {
  let home = Http.test(app(), Http.Request.get("/"))
  Test.equal(home->Http.Response.text, "<p>&lt;home&gt;</p>")
  Test.equal(home.headers->Http.Headers.get("content-type"), Some("text/html; charset=utf-8"))
  let hi = Http.test(app(), Http.Request.post("/hi", ~body="name=Ann+Lee", ~headers=urlencoded))
  Test.equal(hi->Http.Response.text, "<p>hi Ann Lee</p>")
  let req = Http.Request.post("/hi", ~body="x", ~headers=[("X-Id", "7")])
  Test.equal(req->Http.Request.headers->Http.Headers.get("x-id"), Some("7"))
  Test.equal(req->Http.Request.bytes->Bytes.length, 1)
  // No content type: 415 (T215, D206).
  Test.equal(Http.test(app(), Http.Request.post("/hi", ~body="name=Bo")).status, 415)
}
"#;
    let run = hex_test(
        "htmlhttptest",
        &[
            (
                "src/main.hex",
                "pub let main = (_args: array<string>): result<unit, Error.t> => Ok()\n",
            ),
            ("src/api.hex", api),
            ("src/api.test.hex", tests),
        ],
        &["-v"],
    );
    assert_eq!(run.status, 0, "{}{}", run.stdout, run.stderr);
    assert!(run.stdout.contains("--- PASS: testPages"), "{}", run.stdout);
}

#[test]
fn forms_and_json_in_http_test() {
    // T215 (stdlib §5, D205–D207): `Http.Request.jsonAs` reads a body into
    // a type with `@deriving(Json)` and its error names the field that is
    // wrong; `Http.json` writes one. `formData` gives the files of a form
    // that `Http.Request.post(~form)` sends, one and many, keeps a file
    // over 64 KB in a temporary file (in the memory folder here) and
    // removes it once the answer is written; `~maxFiles` and `~maxBytes`
    // refuse with 413, another content type with 415, and a router
    // without `~onError` answers those itself.
    let run = run(
        "formsjson",
        r##"@deriving(Json)
type kind = Book | Pen

@deriving(Json)
type item = {id: int, kind: kind}

@deriving(Json)
type order = {customer: string, rush: bool, items: array<item>, note?: string}

let headers = [("content-type", "application/json")]

let read = (body: string): string => {
  let req = Http.Request.post("/orders", ~body=body, ~headers=headers)
  let got: result<order, Http.httpError> = Http.Request.jsonAs(req)
  `${got}`
}

// The temporary files in the memory folder, by their names' start.
let uploads = (): int =>
  switch Fs.readDir("/uploads") {
  | Ok(entries) => entries->Array.filter(e => e.name->String.startsWith("hex-upload-"))->Array.length
  | Error(_) => 0
  }

let describe = (file: Form.file): string => {
  let text = file->Form.bytes->Result.map(b => Bytes.length(b))
  `${file.name}=${file.filename}/${file.contentType}/${file.size}/${text}`
}

let upload = (req: Http.request): result<Http.response, Http.httpError> => {
  let form = req->Http.Request.formData(~maxBytes=300000, ~maxFiles=3)?
  let files = form->Form.files->Array.map(describe)->Array.join(" ")
  let saved = switch form->Form.getFile("big") {
  | Some(f) => `${Form.saveTo(f, "kept.bin")}`
  | None => "-"
  }
  Ok(Http.text(`title=${form->Form.get("title")} files=[${files}] temp=${uploads()} saved=${saved}`))
}

let answer = (e: Http.httpError) => Http.text(`${e}`, ~status=Http.errorStatus(e))

let file = (name: string, size: int, filename: string): Form.file =>
  Form.makeFile(name, Bytes.alloc(size), ~filename=filename, ~contentType="application/x-test")

let show = (res: Http.response): string => `${res.status} ${res->Http.Response.text}`

pub let main = (args: array<string>): result<unit, Error.t> => {
  // Errors per field.
  Console.log(read("{\"customer\":\"Ana\",\"rush\":true,\"items\":[{\"id\":1,\"kind\":\"Book\"}]}"))
  Console.log(read("{\"rush\":true,\"items\":[]}"))
  Console.log(read("{\"customer\":7,\"rush\":true,\"items\":[]}"))
  Console.log(read("{\"customer\":\"Ana\",\"rush\":\"yes\",\"items\":[]}"))
  Console.log(read("{\"customer\":\"Ana\",\"rush\":true,\"items\":[{\"id\":1,\"kind\":\"Book\"},{\"id\":\"2\",\"kind\":\"Pen\"}]}"))
  Console.log(read("{\"customer\":\"Ana\",\"rush\":true,\"items\":[{\"id\":1,\"kind\":\"Cup\"}]}"))
  Console.log(read("{\"customer\":\"Ana\",\"rush\":true,\"items\":[{\"id\":1}]}"))
  Console.log(read("{\"customer\":\"Ana\",\"rush\":true,\"items\":{}}"))
  Console.log(read("{\"customer\":"))
  Console.log(read("[]"))
  Console.log(Http.json({customer: "Ana", rush: false, items: [{id: 1, kind: Pen}]})->Http.Response.text)
  let app =
    Http.router(~onError=answer)
    ->Http.post("/upload", upload)
    ->Http.post("/orders", req => {
      let o: order = req->Http.Request.jsonAs(~maxBytes=200)?
      Ok(Http.json(o, ~status=201))
    })
  let post = (form: Form.t) => Http.test(app, Http.Request.post("/upload", ~form=form))
  let (shown, after) = Env.withVars([("TMPDIR", "/uploads")], () => Fs.withMemory(Map.make(), () => {
    let one = Form.fromEntries([("title", "One")])->Form.appendFile(file("doc", 10, "a.txt"))
    let many =
      Form.fromEntries([("title", "Many")])
      ->Form.appendFile(file("docs", 1, "1.bin"))
      ->Form.appendFile(file("docs", 2, "2.bin"))
      ->Form.appendFile(file("big", 100000, "../../etc/big.bin"))
    let four = many->Form.appendFile(file("docs", 3, "3.bin"))
    let tooLarge = Form.fromEntries([])->Form.appendFile(file("big", 300001, "x.bin"))
    let empty = Form.fromEntries([])->Form.appendFile(file("doc", 0, ""))
    [
      show(post(one)),
      show(post(many)),
      show(post(four)),
      show(post(tooLarge)),
      show(post(empty)),
      show(post(Form.fromEntries([("a", "1"), ("b", "x y&z")]))),
    ]
  }))
  for line in shown {
    Console.log(line)
  }
  Console.log(`after: ${after->Map.keys}`)
  let long = Http.Request.post("/orders", ~body=`{"customer":"${String.repeat("a", 300)}"}`, ~headers=headers)
  Console.log(show(Http.test(app, long)))
  Console.log(show(Http.test(app, Http.Request.post("/orders", ~body="{}"))))
  Console.log(show(Http.test(app, Http.Request.post("/upload", ~body="{}", ~headers=headers))))
  // Without `~onError`: 413 and 415 all the same.
  let plain =
    Http.router()
    ->Http.post("/upload", req => {
      let form = req->Http.Request.formData(~maxBytes=10)?
      Ok(Http.text(`${Array.length(Form.files(form))}`))
    })
    ->Http.post("/orders", req => {
      let o: order = req->Http.Request.jsonAs?
      Ok(Http.text(o.customer))
    })
  Console.log(show(Http.test(plain, Http.Request.post("/upload", ~form=Form.fromEntries([("a", "0123456789")])))))
  Console.log(show(Http.test(plain, Http.Request.post("/orders", ~body="{}"))))
  Console.log(show(Http.test(plain, Http.Request.post("/orders", ~body="{}", ~headers=headers))))
  Console.log(show(Http.test(plain, Http.Request.post("/orders", ~body="{}", ~headers=[("content-type", "application/vnd.api+json; charset=utf-8")]))))
  Ok()
}
"##,
        &[],
    );
    assert_eq!(run.status, 0, "{}", run.stderr);
    insta::assert_snapshot!(format!("{}\n{}", run.stdout, request_log(&run.stderr)));
}

/// The answer to `request` on a new connection to `port`, which the
/// request closes, without its `date`.
fn exchange(port: u16, request: &[u8]) -> String {
    use std::io::{Read, Write};
    let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(60)))
        .unwrap();
    stream.write_all(request).unwrap();
    let mut answer = Vec::new();
    let _ = stream.read_to_end(&mut answer);
    answer_text(&answer)
}

/// An answer as text, without its `date`, lines ending in `\n`, and its
/// body unchunked when it was sent in chunks.
fn answer_text(answer: &[u8]) -> String {
    let text = String::from_utf8_lossy(answer).into_owned();
    let Some((head, body)) = text.split_once("\r\n\r\n") else {
        return text;
    };
    let head: Vec<&str> = head
        .split("\r\n")
        .filter(|line| !line.starts_with("date: "))
        .collect();
    let mut out = String::new();
    if head.contains(&"transfer-encoding: chunked") {
        let mut rest = body;
        while let Some((size, after)) = rest.split_once("\r\n") {
            let size = usize::from_str_radix(size, 16).unwrap();
            if size == 0 {
                break;
            }
            out.push_str(&after[..size]);
            rest = &after[size + 2..];
        }
    } else {
        out.push_str(body);
    }
    format!("{}\n\n{out}", head.join("\n"))
}

/// A part of a form for [`multipart`]: its name, for a file its file
/// name and type, and its contents.
type Part<'a> = (&'a str, Option<(&'a str, &'a str)>, &'a [u8]);

/// A `multipart/form-data` body of `parts`, with boundary `XyZ`.
fn multipart(parts: &[Part]) -> Vec<u8> {
    let mut body = Vec::new();
    for (name, file, contents) in parts {
        body.extend_from_slice(b"--XyZ\r\ncontent-disposition: form-data; name=\"");
        body.extend_from_slice(name.as_bytes());
        body.push(b'"');
        if let Some((filename, kind)) = file {
            body.extend_from_slice(
                format!("; filename=\"{filename}\"\r\ncontent-type: {kind}").as_bytes(),
            );
        }
        body.extend_from_slice(b"\r\n\r\n");
        body.extend_from_slice(contents);
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(b"--XyZ--\r\n");
    body
}

/// A `POST` of `body` with `content-type`, closing the connection.
fn posted(path: &str, content_type: &str, body: &[u8]) -> Vec<u8> {
    let mut request = format!(
        "POST {path} HTTP/1.1\r\nhost: x\r\nconnection: close\r\ncontent-type: {content_type}\r\n\
         content-length: {}\r\n\r\n",
        body.len()
    )
    .into_bytes();
    request.extend_from_slice(body);
    request
}

#[test]
fn forms_and_json_over_the_wire() {
    // T215 (D205, D206, D207): a multipart form is read as it arrives,
    // while the handler runs, so an upload may be larger than the
    // server's 1 MB; a file over 64 KB goes to a temporary file in
    // `TMPDIR` that is gone once the answer is written; `Form.saveTo`
    // keeps it. `Expect: 100-continue` is answered when the form is read,
    // chunked bodies work, a body the handler leaves unread is dropped so
    // the connection serves its next request, and the limits answer 413
    // and 415. JSON bodies, as the page's script sends them, read into a
    // type with an error per field. The page is the htmx example: a form
    // with `hx-encoding="multipart/form-data"` and one sent as JSON.
    let dir = workdir("uploads-tmp");
    let tmp = dir.join("tmp");
    std::fs::create_dir_all(&tmp).unwrap();
    let kept = dir.join("kept.bin");
    let served = Served::start_with(
        "uploads",
        r##"open Html

@deriving(Json)
type item = {id: int, name: string}

@deriving(Json)
type order = {customer: string, rush: bool, items: array<item>, note?: string}

@deriving(Http.Route)
type route =
  | @get("/") Home
  | @post("/upload") Upload
  | @post("/orders") AddOrder

// The page's own script: a form marked `data-json` is sent as JSON, as
// htmx 2's json-enc did; htmx 4 has no such extension (D207 c). A value
// that reads as JSON (a number, `true`) is sent as one.
let jsonForms = [
  "document.addEventListener(\"htmx:before:request\", (e) => {",
  "  const ctx = e.detail.ctx;",
  "  if (!ctx.sourceElement.closest(\"[data-json]\")) return;",
  "  const value = (v) => { try { return JSON.parse(v); } catch { return v; } };",
  "  const out = {};",
  "  for (const [k, v] of ctx.request.body) out[k] = value(v);",
  "  out.items = [{id: 1, name: String(out.item ?? \"\")}];",
  "  delete out.item;",
  "  ctx.request.body = JSON.stringify(out);",
  "  ctx.request.headers[\"Content-Type\"] = \"application/json\";",
  "});",
]->Array.join("\n")

let page = (): Html.t =>
  html([], [
    head([], [Html.title([], [text("Uploads")]), Htmx.script(), script([], [raw(jsonForms)])]),
    body([], [
      form(
        [Htmx.request(Upload), Attr.custom("hx-encoding", "multipart/form-data"), Htmx.target(Htmx.Id("uploaded"))],
        [
          input([type_("text"), name("title")]),
          input([type_("file"), name("docs"), Attr.custom("multiple", "")]),
          button([id("send")], [text("Upload")]),
        ],
      ),
      div([id("uploaded")], []),
      form(
        [Htmx.request(AddOrder), Attr.custom("data-json", ""), Htmx.target(Htmx.Id("ordered"))],
        [
          input([type_("text"), name("customer")]),
          input([type_("text"), name("rush")]),
          input([type_("text"), name("item")]),
          button([id("order")], [text("Order")]),
        ],
      ),
      div([id("ordered")], []),
    ]),
  ])

let tempFiles = (): int => {
  let dir = Env.get("TMPDIR")->Option.getOr("/tmp")
  switch Fs.readDir(dir) {
  | Ok(entries) => entries->Array.filter(e => e.name->String.startsWith("hex-upload-"))->Array.length
  | Error(_) => -1
  }
}

let describe = (file: Form.file): string => {
  let read = file->Form.bytes->Result.map(Bytes.length)
  `${file.name}: ${file.filename} (${file.contentType}, ${file.size} bytes, read ${read})`
}

let answer = (e: Http.httpError): Http.response => {
  let status = Http.errorStatus(e)
  Http.html(p([class("error")], [text(`${status}: ${e}`)]), ~status=status)
}

let handle = (req: Http.request, r: route): result<Http.response, Http.httpError> =>
  switch r {
  | Home => Ok(Http.html(page()))
  | Upload => {
    let form = req->Http.Request.formData(~maxBytes=8388608, ~maxFiles=3)?
    let title = form->Form.get("title")->Option.getOr("-")
    let files = form->Form.files->Array.map(f => li([], [text(describe(f))]))
    let kept = switch form->Form.getFile("docs") {
    | Some(f) if Env.get("KEEP")->Option.isSome =>
      switch Form.saveTo(f, Env.get("KEEP")->Option.getOr("")) {
      | Ok() => "saved"
      | Error(e) => `${e}`
      }
    | _ => "-"
    }
    Ok(Http.html(div([], [p([], [text(`${title}; temp files now: ${tempFiles()}; kept: ${kept}`)]), ul([], files)])))
  }
  | AddOrder => {
    let o: order = req->Http.Request.jsonAs?
    let names = o.items->Array.map(i => `${i.id}:${i.name}`)->Array.join(",")
    Ok(Http.html(p([], [text(`${o.customer} rush=${o.rush} items=${names} note=${o.note}`)]), ~status=201))
  }
  }

pub let main = (args: array<string>): result<unit, Error.t> => {
  let port = args->Array.unsafeGet(0)->Int.parse->Option.getOr(0)
  let app =
    Http.router(~onError=answer)
    ->Http.post("/raw", req => Ok(Http.text(`raw ${Bytes.length(Http.Request.bytes(req))}`)))
    ->Http.post("/ignore", _ => Ok(Http.text("ignored")))
    ->Http.routes(handle)
  Console.log("listening")
  Http.serve(app, ~port=port)?
  Console.log("stopped")
  Ok()
}
"##,
        &[
            ("TMPDIR", tmp.to_str().unwrap()),
            ("KEEP", kept.to_str().unwrap()),
        ],
    );
    let port = served.port;
    let body = |answer: &str| answer.split_once("\n\n").map_or("", |(_, b)| b).to_string();
    let temps = || std::fs::read_dir(&tmp).unwrap().count();
    // The page.
    // HTTP/1.0, which gets the page whole.
    let page = body(&served.send("GET / HTTP/1.0\r\nhost: x\r\n\r\n"));
    insta::assert_snapshot!("forms_and_json_over_the_wire_page", page);
    // 3 MB, past the server's limit, after `100 Continue`.
    let big: Vec<u8> = (0..3_000_000u32).map(|i| (i * 7 % 251) as u8).collect();
    let form = multipart(&[
        ("title", None, b"Report"),
        (
            "docs",
            Some(("C:\\docs\\big.bin", "application/x-big")),
            &big,
        ),
    ]);
    {
        use std::io::{Read, Write};
        let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(60)))
            .unwrap();
        stream
            .write_all(
                format!(
                    "POST /upload HTTP/1.1\r\nhost: x\r\nconnection: close\r\nexpect: 100-continue\r\n\
                     content-type: multipart/form-data; boundary=XyZ\r\ncontent-length: {}\r\n\r\n",
                    form.len()
                )
                .as_bytes(),
            )
            .unwrap();
        let mut interim = [0u8; 25];
        stream.read_exact(&mut interim).unwrap();
        assert_eq!(&interim, b"HTTP/1.1 100 Continue\r\n\r\n");
        stream.write_all(&form).unwrap();
        let mut answer = Vec::new();
        let _ = stream.read_to_end(&mut answer);
        let answer = answer_text(&answer);
        assert!(answer.starts_with("HTTP/1.1 200 OK\n"), "{answer}");
        assert!(
            answer.ends_with(
                "<div><p>Report; temp files now: 1; kept: saved</p><ul><li>docs: big.bin \
                 (application/x-big, 3000000 bytes, read Ok(3000000))</li></ul></div>"
            ),
            "{answer}"
        );
    }
    assert_eq!(std::fs::read(&kept).unwrap(), big);
    assert_eq!(temps(), 0);
    // Several files, one of a field that has `multiple`, sent chunked.
    let mid = vec![b'm'; 100_000];
    let form = multipart(&[
        ("title", None, b"Three"),
        ("docs", Some(("a.txt", "text/plain")), b"hello"),
        ("docs", Some(("mid.bin", "application/octet-stream")), &mid),
        ("docs", Some(("", "application/octet-stream")), b""),
    ]);
    let mut chunked = b"POST /upload HTTP/1.1\r\nhost: x\r\nconnection: close\r\n\
        transfer-encoding: chunked\r\ncontent-type: multipart/form-data; boundary=XyZ\r\n\r\n"
        .to_vec();
    for piece in form.chunks(7_000) {
        chunked.extend_from_slice(format!("{:x}\r\n", piece.len()).as_bytes());
        chunked.extend_from_slice(piece);
        chunked.extend_from_slice(b"\r\n");
    }
    chunked.extend_from_slice(b"0\r\n\r\n");
    assert_eq!(
        body(&exchange(port, &chunked)),
        "<div><p>Three; temp files now: 1; kept: saved</p><ul>\
         <li>docs: a.txt (text/plain, 5 bytes, read Ok(5))</li>\
         <li>docs: mid.bin (application/octet-stream, 100000 bytes, read Ok(100000))</li>\
         <li>docs:  (application/octet-stream, 0 bytes, read Ok(0))</li></ul></div>"
    );
    assert_eq!(std::fs::read(&kept).unwrap(), b"hello");
    assert_eq!(temps(), 0);
    // The limits, and what is no form.
    let four = multipart(&[
        ("docs", Some(("1", "a/b")), b"1"),
        ("docs", Some(("2", "a/b")), b"2"),
        ("docs", Some(("3", "a/b")), b"3"),
        ("docs", Some(("4", "a/b")), b"4"),
    ]);
    let refused = exchange(
        port,
        &posted("/upload", "multipart/form-data; boundary=XyZ", &four),
    );
    assert!(
        refused.starts_with("HTTP/1.1 413 Content Too Large\n"),
        "{refused}"
    );
    assert_eq!(
        body(&refused),
        "<p class=\"error\">413: TooManyFiles(3)</p>"
    );
    let huge = multipart(&[("docs", Some(("huge", "a/b")), &vec![0u8; 9_000_000])]);
    let refused = exchange(
        port,
        &posted("/upload", "multipart/form-data; boundary=XyZ", &huge),
    );
    assert_eq!(
        body(&refused),
        "<p class=\"error\">413: BodyTooLarge(8388608)</p>"
    );
    let refused = exchange(port, &posted("/upload", "application/json", b"{}"));
    assert!(
        refused.starts_with("HTTP/1.1 415 Unsupported Media Type\n"),
        "{refused}"
    );
    assert_eq!(
        body(&refused),
        "<p class=\"error\">415: UnsupportedMediaType(\"application/json\")</p>"
    );
    let broken = exchange(
        port,
        &posted("/upload", "multipart/form-data; boundary=XyZ", b"no"),
    );
    assert_eq!(
        body(&broken),
        "<p class=\"error\">400: InvalidForm(\"the multipart form has no part\")</p>"
    );
    assert_eq!(temps(), 0);
    // A form's body read whole, and one larger than 1 MB, which is a
    // panic: such a body is read with `formData`.
    let small = multipart(&[("docs", Some(("a", "a/b")), b"abc")]);
    let raw = exchange(
        port,
        &posted("/raw", "multipart/form-data; boundary=XyZ", &small),
    );
    assert_eq!(body(&raw), format!("raw {}", small.len()));
    // 1.5 MB: the server reads 1 MB, then drops the rest, up to 1 MB.
    let large = form_of(&big[..1_500_000]);
    let raw = exchange(
        port,
        &posted("/raw", "multipart/form-data; boundary=XyZ", &large),
    );
    assert!(raw.starts_with("HTTP/1.1 500 "), "{raw}");
    // A body the handler does not read is dropped, and the connection
    // serves the next request; one the client has not sent, as it waits
    // for `100 Continue`, closes the connection instead.
    let unread = multipart(&[("docs", Some(("mid", "a/b")), &mid)]);
    let mut two = format!(
        "POST /ignore HTTP/1.1\r\nhost: x\r\ncontent-type: multipart/form-data; boundary=XyZ\r\n\
         content-length: {}\r\n\r\n",
        unread.len()
    )
    .into_bytes();
    two.extend_from_slice(&unread);
    two.extend_from_slice(b"GET /missing HTTP/1.1\r\nhost: x\r\nconnection: close\r\n\r\n");
    let both = exchange(port, &two);
    assert!(
        both.contains("\n\nignoredHTTP/1.1 404 Not Found\r\n"),
        "{both}"
    );
    let waiting = exchange(
        port,
        format!(
            "POST /ignore HTTP/1.1\r\nhost: x\r\nexpect: 100-continue\r\n\
             content-type: multipart/form-data; boundary=XyZ\r\ncontent-length: {}\r\n\r\n",
            unread.len()
        )
        .as_bytes(),
    );
    assert!(waiting.contains("connection: close\n"), "{waiting}");
    assert!(waiting.ends_with("\n\nignored"), "{waiting}");
    // JSON, as the page's script sends it.
    let json = |_: &str, path: &str, sent: &str| {
        let answer = exchange(port, &posted(path, "application/json", sent.as_bytes()));
        (answer[9..12].parse::<u16>().unwrap(), body(&answer))
    };
    let (status, text) = json(
        "POST",
        "/orders",
        r#"{"customer":"Ana","rush":true,"items":[{"id":1,"name":"tea"}]}"#,
    );
    assert_eq!(
        (status, text.as_str()),
        (201, "<p>Ana rush=true items=1:tea note=None</p>")
    );
    let (status, text) = json(
        "POST",
        "/orders",
        r#"{"customer":"Ana","rush":"soon","items":[]}"#,
    );
    assert_eq!(
        (status, text.as_str()),
        (
            400,
            "<p class=\"error\">400: JsonBody(expected bool at $.rush, found string)</p>"
        )
    );
    let (status, text) = json(
        "POST",
        "/orders",
        r#"{"customer":"Ana","rush":true,"items":[{"id":"1","name":"tea"}]}"#,
    );
    assert_eq!(
        (status, text.as_str()),
        (
            400,
            "<p class=\"error\">400: JsonBody(expected int at $.items[0].id, found string)</p>"
        )
    );
    let server = served.stop();
    assert_eq!(server.stdout, "listening\nstopped\n", "{}", server.stderr);
    assert_eq!(server.status, 0, "{}", server.stderr);
    assert_eq!(temps(), 0);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A form with one file of `contents`.
fn form_of(contents: &[u8]) -> Vec<u8> {
    multipart(&[("docs", Some(("f", "a/b")), contents)])
}

#[test]
fn html_to_hex_turns_snippets_into_code() {
    // T130 (stdlib §5, overview, D101): `hex html-to-hex` on a messy
    // snippet: elements and attributes as functions, htmx with routes and
    // targets as values, `x-*` and `@event` as plain attributes (D133), an
    // element left open and a stray end tag reported. The code it prints builds,
    // and renders the same page.
    use std::io::Write;
    runtime();
    let snippet = format!("{}/tests/html-to-hex.html", env!("CARGO_MANIFEST_DIR"));
    let mut child = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("html-to-hex")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(&std::fs::read(&snippet).unwrap())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    let (code, warnings) = text(&output);
    assert_eq!(output.status.code(), Some(0), "{warnings}");
    insta::assert_snapshot!(format!("{warnings}\n{code}"));
    // The same from a file.
    let from_file = Command::new(env!("CARGO_BIN_EXE_hex"))
        .args(["html-to-hex", &snippet])
        .output()
        .unwrap();
    assert_eq!(text(&from_file).0, code);
    // It builds, after `open Html`, and renders the page.
    let run = run(
        "htmltohex",
        &format!(
            "open Html\n\n{code}\npub let main = (_args: array<string>): result<unit, Error.t> => {{\n  \
             Console.log(Html.toString(view))\n  Ok()\n}}\n"
        ),
        &[],
    );
    assert_eq!(run.status, 0, "{}", run.stderr);
    insta::assert_snapshot!("html_to_hex_rendered", run.stdout.replace("><", ">\n<"));
    // Errors.
    let missing = Command::new(env!("CARGO_BIN_EXE_hex"))
        .args(["html-to-hex", "no-such.html"])
        .output()
        .unwrap();
    assert_eq!(missing.status.code(), Some(1));
    assert!(text(&missing)
        .1
        .starts_with("hex: cannot read `no-such.html`"));
}

#[test]
fn sql_runs_statements_through_a_driver() {
    // T131 (stdlib §6, D87, D95, D115): `Sql` over a driver written in Hex,
    // in memory: positional and named arguments, the database's error,
    // `batch` all or nothing, `transaction` rolled back on `Error` and on a
    // panic (which goes on), `Sql.get`, and a pool that opens at most its
    // size and replaces a connection that broke.
    let run = run(
        "sqldriver",
        r##"// A database in memory, as a driver would give one: one table of names.
type dialect = Fake

let fake = (): Sql.t<dialect> => {
  let rows = Shared.make([])
  let rec db = (inTx: bool): Sql.t<dialect> => {
    dialect: "fake",
    execute: (sql, args, named) =>
      if sql == "insert" {
        let name = switch named->Array.find(((n, _)) => n == "name") {
        | Some((_, v)) => Some(v)
        | None => args->Array.at(0)
        }
        switch name {
        | Some(Sql.Text("")) => Error(Sql.Database({code: "CONSTRAINT", message: "empty name"}))
        | Some(v) => {
            let n = rows->Shared.update(rs => Array.concat(rs, [v]))->Array.length
            Ok({columns: [], rows: [], rowsAffected: 1, lastInsertRowid: Some(n)})
          }
        | None => Error(Sql.Database({code: "MISUSE", message: "no name"}))
        }
      } else {
        Ok({columns: ["name"], rows: rows->Shared.get->Array.map(v => [v]), rowsAffected: 0, lastInsertRowid: None})
      },
    executeMultiple: _ => Ok(),
    begin: () => {
      let saved = rows->Shared.get
      Ok((db(true), commit => {
        if !commit { let _ = rows->Shared.update(_ => saved) }
        Ok()
      }))
    },
    close: () => (),
  }
  db(false)
}

let names = (db: Sql.t<'d>) =>
  switch db->Sql.execute("select", []) {
  | Ok(rs) => rs.rows->Array.map(r => `${r}`)->Array.join(",")
  | Error(e) => `${e}`
  }

let match_get = (db: Sql.t<'d>) =>
  switch db->Sql.execute("select", []) {
  | Ok(rs) => Console.log((rs->Sql.get(1, "name"), rs->Sql.get(9, "name"), rs->Sql.get(0, "nope")))
  | Error(e) => Console.log(e)
  }

let receive = (rx: Channel.receiver<unit>) => {
  for _ in rx { break }
}

// A pool of at most 2 connections for 10 tasks; a connection that fails
// with `Connection` is dropped. The order does not hang on timing: the
// first use waits until a second one runs beside it, and breaks; the
// second waits until the broken connection is given back, so the eight
// uses still waiting open one in its place.
let poolCheck = () => {
  let opened = Shared.make(0)
  let busy = Shared.make(0)
  let most = Shared.make(0)
  let turns = Shared.make(0)
  let (beside, secondIn) = Channel.bounded(1)
  let (gaveBack, brokenBack) = Channel.bounded(1)
  let p = Sql.Pool.make(~max=2, () => Ok(opened->Shared.update(n => n + 1)))
  let results = Array.fromInitializer(10, i => i)->Task.map(_ => {
    let r = p->Sql.Pool.use(conn => {
      let turn = turns->Shared.update(n => n + 1)
      let now = busy->Shared.update(n => n + 1)
      let _ = most->Shared.update(m => if now > m { now } else { m })
      if turn == 1 {
        receive(secondIn)
      } else if turn == 2 {
        beside->Channel.send(())
        receive(brokenBack)
      }
      let _ = busy->Shared.update(n => n - 1)
      if turn == 1 { Error(Sql.Connection(`connection ${conn} broke`)) } else { Ok(conn) }
    })
    switch r {
    | Error(Sql.Connection(_)) => gaveBack->Channel.send(())
    | _ => ()
    }
    r
  })
  Console.log(`opened ${opened->Shared.get}, at most ${most->Shared.get} at once`)
  let broken = results->Array.filter(r => switch r { | Error(Sql.Connection(_)) => true | _ => false })
  Console.log(`${broken->Array.length} broke, ${results->Array.length} ran`)
  // Held across calls, as a transaction does, then given back: the one
  // kept is lent next; the one dropped is not.
  let held = p->Sql.Pool.connect
  let other = p->Sql.Pool.connect
  switch (held, other) {
  | (Ok(a), Ok(b)) => {
      p->Sql.Pool.release(a)
      p->Sql.Pool.release(b, ~broken=true)
      let again = p->Sql.Pool.use(c => Ok(c))
      Console.log(`held two: ${a != b}; then the kept one: ${again == Ok(a)}; opened ${opened->Shared.get}`)
    }
  | _ => Console.log("no connection")
  }
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let db = fake()
  Console.log(db->Sql.execute("insert", [Sql.Text("ann")]))
  Console.log(db->Sql.execute("insert", [], ~named=[("name", Sql.Text("bob"))]))
  Console.log(db->Sql.execute("insert", [Sql.Text("")]))
  Console.log(names(db))
  Console.log(db->Sql.batch([Sql.statement("insert", ~args=[Sql.Text("cy")]), Sql.statement("insert", ~args=[Sql.Text("")])]))
  Console.log(names(db))
  Console.log(db->Sql.batch([Sql.statement("insert", ~args=[Sql.Int(4)]), Sql.statement("insert", ~args=[Sql.Bool(true)])])->Result.map(sets => sets->Array.length))
  Console.log(names(db))
  let kept: result<result<int, string>, Sql.sqlError> = db->Sql.transaction(tx => {
    let _ = tx->Sql.execute("insert", [Sql.Text("dee")])
    Error("changed my mind")
  })
  Console.log(kept)
  Console.log(names(db))
  let panicked = Task.isolate(() => db->Sql.transaction(tx => {
    let _ = tx->Sql.execute("insert", [Sql.Text("eve")])
    let xs = [1]
    Ok(xs->Array.unsafeGet(3))
  }))
  Console.log(panicked->Result.map(_ => "no panic")->Result.mapError(p => p.message))
  Console.log(names(db))
  match_get(db)
  poolCheck()
  Ok()
}

"##,
        &[],
    );
    assert_eq!(run.status, 0, "{}", run.stderr);
    insta::assert_snapshot!(run.stdout);
}

#[test]
fn sql_rows_read_into_derived_records() {
    // T132 (stdlib §6, D115): `@deriving(Sql)` with `@Sql.case` and
    // `@Sql.column`: `toSql` gives named arguments, with `None` as NULL;
    // `Sql.rows` reads rows back into records, SQLite's 0 and 1 as bools
    // and variants by name; a missing column, NULL where no `option` is,
    // and an unknown name are `Decode`, naming the column.
    let run = run(
        "sqlrows",
        r##"type status = Active | Deleted

@deriving(Sql)
@Sql.case("snake_case")
type user = {
  id: int,
  fullName: string,
  score: option<float>,
  nick?: string,
  admin: bool,
  avatar: bytes,
  status: status,
  @Sql.column("created") createdAt: int,
}

let rs = (columns: array<string>, rows: array<array<Sql.value>>): Sql.resultSet => {
  columns,
  rows,
  rowsAffected: 0,
  lastInsertRowid: None,
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let ann = {id: 1, fullName: "Ann", score: Some(1.5), admin: true, avatar: Bytes.fromString("hi"), status: Active, createdAt: 7}
  Console.log(userToSql(ann))
  let cols = ["id", "full_name", "score", "nick", "admin", "avatar", "status", "created"]
  let good = rs(cols, [
    [Sql.Int(1), Sql.Text("Ann"), Sql.Float(1.5), Sql.Null, Sql.Int(1), Sql.Blob(Bytes.fromString("hi")), Sql.Text("Active"), Sql.Int(7)],
    [Sql.Int(2), Sql.Text("Bo"), Sql.Null, Sql.Text("b"), Sql.Bool(false), Sql.Blob(Bytes.alloc(0)), Sql.Text("Deleted"), Sql.Int(8)],
  ])
  let users: array<user> = good->Sql.rows?
  Console.log(users)
  Console.log(users->Array.unsafeGet(0) == ann)
  let missing: result<array<user>, Sql.sqlError> = rs(["id"], [[Sql.Int(1)]])->Sql.rows
  Console.log(missing)
  let nulled: result<array<user>, Sql.sqlError> = rs(cols, [[Sql.Int(1), Sql.Null, Sql.Null, Sql.Null, Sql.Int(1), Sql.Blob(Bytes.alloc(0)), Sql.Text("Active"), Sql.Int(1)]])->Sql.rows
  Console.log(nulled)
  let odd: result<array<user>, Sql.sqlError> = rs(cols, [[Sql.Int(1), Sql.Text("x"), Sql.Null, Sql.Null, Sql.Int(1), Sql.Blob(Bytes.alloc(0)), Sql.Text("Gone"), Sql.Int(1)]])->Sql.rows
  Console.log(odd)
  Ok()
}
"##,
        &[],
    );
    assert_eq!(run.status, 0, "{}", run.stderr);
    insta::assert_snapshot!(run.stdout);
}

#[test]
fn flags_from_the_command_line() {
    // T140 (D126): short flags, renamed flags, `--no-...`, repeated flags,
    // choices, the arguments that are not flags, `--help` (to standard
    // output, with status 0) and the errors, as a program prints them.
    let source = r#"type level = Debug | Info | VeryLoud

@deriving(Flag)
type options = {
  @Flag.short("p") @Flag.help("the port to listen on") port: int,
  @Flag.short("v") verbose: bool,
  color: bool,
  name: string,
  @Flag.name("rate-limit") rate: float,
  config?: string,
  tag: array<string>,
  level: level,
  @Flag.rest files: array<string>,
}

let defaults = {
  port: 8080,
  verbose: false,
  color: true,
  name: "hex",
  rate: 1.5,
  tag: [],
  level: Info,
  files: [],
}

pub let main = (args: array<string>): result<unit, Error.t> => {
  let o = Flag.parse(args, ~defaults)->Error.context("reading the arguments")?
  Console.log(o)
  Ok()
}
"#;
    let dir = workdir("flagcli");
    let file = dir.join("serve.hex");
    std::fs::write(&file, source).unwrap();
    let built = hex_build(&dir, &file);
    assert!(built.status.success(), "{}", text(&built).1);
    let mut transcript = String::new();
    for args in [
        "",
        "-p 9 -v --no-color --tag a --tag=b --level very-loud x y -- -z",
        "-p=7 --name - --config c.toml --rate-limit 0.25",
        "--help",
        "-h",
        "--prot 1",
        "--level loud",
        "--port",
        "-q",
        "--rate-limit abc",
        "--verbose=maybe",
        "--no-color=1",
        "-p -v",
    ] {
        let output = Command::new(dir.join("serve"))
            .args(args.split_whitespace())
            .env("HEX_LEAK_CHECK", "1")
            .output()
            .unwrap();
        let (stdout, stderr) = text(&output);
        transcript.push_str(&format!(
            "$ serve {args}\n{stdout}{stderr}[status {}]\n\n",
            output.status.code().unwrap_or(-1)
        ));
    }
    let _ = std::fs::remove_dir_all(&dir);
    insta::assert_snapshot!(transcript);
}

#[test]
fn hex_prof_shows_the_hot_function_first() {
    // T139 (overview, D125): `hex prof` builds and runs the program, writes
    // a pprof profile, and prints where the time went, where the heap was
    // allocated and what copy-on-write copied. `spin` takes nearly all of
    // the time; `grow` copies a 100 000-element array 50 times.
    runtime();
    let source = r#"let rec spin = (n: int, acc: int): int =>
  if n == 0 { acc } else { spin(n - 1, (acc * 31 + n) % 1000003) }

let grow = (a: array<int>): array<int> => {
  let mut b = a
  b[0] = b->Array.unsafeGet(0) + 1
  b
}

pub let main = (args: array<string>): result<unit, Error.t> => {
  let big = Array.make(100000, 1)
  let mut total = 0
  for _ in 0 to 49 { total = total + grow(big)->Array.unsafeGet(0) }
  let n = args->Array.at(0)->Option.flatMap(s => Int.parse(s))->Option.getOr(0)
  Console.log(`${spin(n, 1)} ${total}`)
  Ok()
}
"#;
    let dir = workdir("prof");
    std::fs::write(dir.join("hot.hex"), source).unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_hex"));
    command.arg("prof");
    if release() {
        command.arg("--release");
    }
    let output = command
        .args(["-o", "hot.pprof", "hot.hex", "--", "60000000"])
        .current_dir(&dir)
        .env("HEX_LEAK_CHECK", "1")
        .output()
        .expect("hex runs");
    let (stdout, stderr) = text(&output);
    assert_eq!(output.status.code(), Some(0), "{stderr}");
    assert_eq!(stdout, "115080 100\n");
    // The program's own output, then the summary.
    assert!(stderr.starts_with("hex prof: "), "{stderr}");
    assert!(stderr.contains("wrote hot.pprof"), "{stderr}");
    let profile = std::fs::read(dir.join("hot.pprof")).unwrap();
    // A `profile.proto` message starts with its first sample type.
    assert_eq!(profile.first(), Some(&0x0a), "{stderr}");
    let after = |title: &str| -> Vec<String> {
        let start = stderr.find(title).unwrap_or_else(|| panic!("{stderr}"));
        stderr[start..]
            .lines()
            .skip(2)
            .take_while(|l| !l.is_empty())
            .map(str::to_string)
            .collect()
    };
    let hottest = after("Time, by Hex function:");
    let copies = after("Copy-on-write copies");
    if release() {
        // LLVM puts `spin` and `grow` inside `main`, and `main` inside the
        // entry.
        assert!(hottest[0].ends_with("hex_main"), "{stderr}");
        assert!(copies[0].ends_with("hex_main"), "{stderr}");
    } else {
        assert!(hottest[0].ends_with("  Hot.spin"), "{stderr}");
        assert!(copies[0].ends_with("Hot.main > Hot.grow"), "{stderr}");
    }
    assert!(copies[0].contains("38.1 MiB           50"), "{stderr}");
    let allocations = after("Heap allocations");
    assert!(!allocations.is_empty(), "{stderr}");

    // A program that does not run: its status, and no profile.
    std::fs::write(
        dir.join("fails.hex"),
        "pub let main = (_args: array<string>): result<unit, Error.t> => Error(Error.make(\"no\"))\n",
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_hex"))
        .args(["prof", "-o", "fails.pprof", "fails.hex"])
        .current_dir(&dir)
        .output()
        .expect("hex runs");
    let (_, stderr) = text(&output);
    assert_eq!(output.status.code(), Some(1), "{stderr}");
    assert!(stderr.starts_with("error: no\nhex prof: "), "{stderr}");
    assert!(dir.join("fails.pprof").is_file());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn cross_build_errors_say_what_is_missing() {
    // T141 (D127): an unknown target lists the targets; a target without
    // its runtime says where it looked; a Linux target without `zig` says
    // how to get it. None of them needs the runtimes built.
    runtime();
    let dir = workdir("crosserr");
    std::fs::write(
        dir.join("hello.hex"),
        "pub let main = (_args: array<string>): result<unit, Error.t> => Ok()\n",
    )
    .unwrap();
    let runtimes = dir.join("runtimes");
    std::fs::create_dir_all(runtimes.join("x86_64-linux")).unwrap();
    std::fs::write(runtimes.join("x86_64-linux/libhex_runtime.a"), "").unwrap();
    let mut transcript = String::new();
    for (args, path) in [
        (vec!["--target", "riscv64-linux"], None),
        (vec!["--target"], None),
        (vec!["--target", "aarch64-linux"], None),
        (vec!["--target=x86_64-linux"], Some("/usr/bin:/bin")),
    ] {
        let mut command = Command::new(env!("CARGO_BIN_EXE_hex"));
        command
            .arg("build")
            .args(&args)
            .arg("hello.hex")
            .current_dir(&dir)
            .env("HEX_RUNTIME_DIR", &runtimes);
        if let Some(path) = path {
            command.env("PATH", path);
        }
        let output = command.output().unwrap();
        let (_, stderr) = text(&output);
        let stderr = stderr.replace(&runtimes.display().to_string(), "<runtimes>");
        transcript.push_str(&format!(
            "$ hex build {} hello.hex\n{stderr}[status {}]\n\n",
            args.join(" "),
            output.status.code().unwrap_or(-1)
        ));
    }
    let _ = std::fs::remove_dir_all(&dir);
    insta::assert_snapshot!(transcript);
}

/// What a binary is for, from its header: `ELF x86_64`, `Mach-O arm64`.
fn binary_kind(path: &Path) -> String {
    let bytes = std::fs::read(path).unwrap();
    if bytes.starts_with(b"\x7fELF") {
        let machine = u16::from_le_bytes([bytes[18], bytes[19]]);
        let arch = match machine {
            62 => "x86_64",
            183 => "aarch64",
            _ => "other",
        };
        return format!("ELF {arch}");
    }
    if bytes.starts_with(&[0xcf, 0xfa, 0xed, 0xfe]) {
        let cpu = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
        let arch = match cpu {
            0x0100_0007 => "x86_64",
            0x0100_000c => "arm64",
            _ => "other",
        };
        return format!("Mach-O {arch}");
    }
    "unknown".to_string()
}

#[test]
fn cross_builds_for_every_target() {
    // T141 (D88, D127): `hex build --target` for each of the four Unix
    // targets, in debug and --release. It runs when HEX_TEST_CROSS is set,
    // with the runtimes built (`scripts/cross.sh` does both). A binary for
    // this OS runs here (an x86-64 one on Apple silicon under Rosetta); a
    // Linux one built on macOS runs in Docker when HEX_TEST_CROSS_DOCKER
    // is set, in the `hex-linux:<arch>` image of scripts/linux.sh.
    if std::env::var_os("HEX_TEST_CROSS").is_none() {
        eprintln!("skipped: set HEX_TEST_CROSS, or run scripts/cross.sh");
        return;
    }
    runtime();
    let dir = workdir("cross");
    let source = std::fs::read_to_string("../../examples/m1/fib.hex").unwrap();
    std::fs::write(dir.join("fib.hex"), source).unwrap();
    let want = "fib(20) = 6765\nfibFast(90) = 2880067194370816120\n";
    let on_macos = cfg!(target_os = "macos");
    for (target, kind) in [
        ("x86_64-linux", "ELF x86_64"),
        ("aarch64-linux", "ELF aarch64"),
        ("x86_64-macos", "Mach-O x86_64"),
        ("aarch64-macos", "Mach-O arm64"),
    ] {
        let for_macos = target.ends_with("-macos");
        if for_macos && !on_macos && std::env::var_os("SDKROOT").is_none() {
            eprintln!("{target}: skipped, building for macOS on Linux needs SDKROOT");
            continue;
        }
        for flags in [&[][..], &["--release"][..]] {
            let name = format!("fib-{target}{}", flags.join(""));
            let built = Command::new(env!("CARGO_BIN_EXE_hex"))
                .arg("build")
                .args(flags)
                .args(["--target", target, "fib.hex"])
                .current_dir(&dir)
                .output()
                .unwrap();
            assert!(
                built.status.success(),
                "{target} {flags:?}: {}",
                text(&built).1
            );
            std::fs::rename(dir.join("fib"), dir.join(&name)).unwrap();
            assert_eq!(binary_kind(&dir.join(&name)), kind, "{name}");
            assert_eq!(debug_sections(&dir.join(&name)), [""; 0], "{name}");
            let Some(output) = run_cross(&dir, &name, target, &[]) else {
                continue;
            };
            let (stdout, stderr) = text(&output);
            assert_eq!(stdout, want, "{name}: {stderr}");
            assert_eq!(output.status.code(), Some(0), "{name}: {stderr}");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The sections of debug info in the program at `path`: `.debug_info` and
/// the like in ELF, `__debug_info` in Mach-O.
fn debug_sections(path: &Path) -> Vec<String> {
    use object::{Object, ObjectSection};
    let data = std::fs::read(path).unwrap();
    let file = object::File::parse(&*data).unwrap();
    file.sections()
        .filter_map(|section| section.name().ok().map(str::to_string))
        .filter(|name| name.starts_with(".debug_") || name.starts_with("__debug_"))
        .collect()
}

#[test]
fn a_program_carries_no_debug_info() {
    // D148: a program holds no debug info, which on Linux is that of the
    // C library and of Rust's standard library (most of a hello world
    // before); its symbols stay, since `hex prof` names functions by them.
    use object::{Object, ObjectSymbol};
    let dir = workdir("nodebug");
    let source = std::fs::read_to_string("../../examples/m1/fib.hex").unwrap();
    std::fs::write(dir.join("fib.hex"), source).unwrap();
    let built = hex_build_with(&dir, Path::new("fib.hex"), &[]);
    assert!(built.status.success(), "{}", text(&built).1);
    let binary = dir.join("fib");
    assert_eq!(debug_sections(&binary), [""; 0]);
    let data = std::fs::read(&binary).unwrap();
    let file = object::File::parse(&*data).unwrap();
    let hex_functions = file
        .symbols()
        .filter_map(|symbol| symbol.name().ok())
        .filter(|name| name.trim_start_matches('_').starts_with("hx"))
        .count();
    assert!(hex_functions > 0, "the symbols of Hex functions are gone");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Runs the binary `name` in `dir`, built for `target`, with `args`: here
/// when this machine runs such binaries (an x86-64 one on Apple silicon
/// under Rosetta), a Linux one built on macOS in Docker when
/// HEX_TEST_CROSS_DOCKER is set, in the `hex-linux:<arch>` image of
/// scripts/linux.sh. `None` when it can run in neither.
fn run_cross(dir: &Path, name: &str, target: &str, args: &[&str]) -> Option<Output> {
    let for_macos = target.ends_with("-macos");
    let on_macos = cfg!(target_os = "macos");
    let native_arch = if cfg!(target_arch = "x86_64") {
        "x86_64"
    } else {
        "aarch64"
    };
    let runs_here = if for_macos {
        on_macos
    } else {
        !on_macos && target.starts_with(native_arch)
    };
    if runs_here {
        return Some(
            Command::new(dir.join(name))
                .args(args)
                .env("HEX_LEAK_CHECK", "1")
                .output()
                .unwrap(),
        );
    }
    if std::env::var_os("HEX_TEST_CROSS_DOCKER").is_none() || for_macos {
        return None;
    }
    let platform = if target.starts_with("x86_64") {
        "amd64"
    } else {
        "arm64"
    };
    Some(
        Command::new("docker")
            .args(["run", "--rm", "--platform"])
            .arg(format!("linux/{platform}"))
            .args(["-e", "HEX_LEAK_CHECK=1", "-v"])
            .arg(format!("{}:/w", dir.display()))
            .arg(format!("hex-linux:{platform}"))
            .arg(format!("/w/{name}"))
            .args(args)
            .output()
            .unwrap(),
    )
}

#[test]
fn m5_cross_builds_run() {
    // T146: the M5 example, with SQLite from each target's runtime, built for each
    // of the four Unix targets in debug and --release; every binary this
    // machine or Docker can run prints its report. It runs when
    // HEX_TEST_CROSS is set, as `cross_builds_for_every_target` does
    // (`scripts/cross.sh`).
    if std::env::var_os("HEX_TEST_CROSS").is_none() {
        eprintln!("skipped: set HEX_TEST_CROSS, or run scripts/cross.sh");
        return;
    }
    runtime();
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/m5");
    let dir = workdir("m5cross");
    copy_tree(&source, &dir);
    let links = dir.join("links");
    let on_macos = cfg!(target_os = "macos");
    let mut ran = Vec::new();
    for (target, kind) in [
        ("x86_64-linux", "ELF x86_64"),
        ("aarch64-linux", "ELF aarch64"),
        ("x86_64-macos", "Mach-O x86_64"),
        ("aarch64-macos", "Mach-O arm64"),
    ] {
        if target.ends_with("-macos") && !on_macos && std::env::var_os("SDKROOT").is_none() {
            eprintln!("{target}: skipped, building for macOS on Linux needs SDKROOT");
            continue;
        }
        for flags in [&[][..], &["--release"][..]] {
            let name = format!("links-{target}{}", flags.join(""));
            let built = Command::new(env!("CARGO_BIN_EXE_hex"))
                .arg("build")
                .args(flags)
                .args(["--target", target])
                .current_dir(&links)
                .output()
                .unwrap();
            assert!(
                built.status.success(),
                "{target} {flags:?}: {}",
                text(&built).1
            );
            std::fs::rename(links.join("links"), links.join(&name)).unwrap();
            assert_eq!(binary_kind(&links.join(&name)), kind, "{name}");
            let Some(output) = run_cross(&links, &name, target, &["report"]) else {
                continue;
            };
            let (stdout, stderr) = text(&output);
            assert_eq!(stdout, M5_REPORT, "{name}: {stderr}");
            assert_eq!(stderr, "", "{name}");
            assert_eq!(output.status.code(), Some(0), "{name}");
            ran.push(name);
        }
    }
    assert!(!ran.is_empty(), "no binary could run here");
    eprintln!("ran: {}", ran.join(", "));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn dates_match_javascript() {
    // T153 (stdlib §4, D92, D129): `Date` as JavaScript's, in several time
    // zones: constructors that carry parts over, clocks that skip or repeat
    // an hour (Lord Howe's by half an hour), every setter, extreme years,
    // and ISO 8601 text. The snapshot is what Node 24 prints for the same
    // cases, `tests/date_cases.js`: `TZ=... node tests/date_cases.js`.
    let source = include_str!("date_cases.hex");
    let dir = workdir("dates");
    let file = dir.join("cases.hex");
    std::fs::write(&file, source).unwrap();
    let built = hex_build(&dir, &file);
    assert!(built.status.success(), "{}", text(&built).1);
    let mut transcript = String::new();
    for tz in [
        "America/New_York",
        "Australia/Lord_Howe",
        "Asia/Kolkata",
        "America/St_Johns",
        "UTC",
    ] {
        let output = Command::new(dir.join("cases"))
            .env("TZ", tz)
            .env("HEX_LEAK_CHECK", "1")
            .output()
            .unwrap();
        let (stdout, stderr) = text(&output);
        assert!(output.status.success(), "{tz}: {stderr}");
        transcript.push_str(&format!("TZ={tz}\n{stdout}\n"));
    }
    let _ = std::fs::remove_dir_all(&dir);
    insta::assert_snapshot!(transcript);
}

/// A package named `name` in a fresh directory, with `main` as its
/// `src/main.hex` and `build` after its `[package]` (T165).
fn zone_package(name: &str, main: &str, build: &str) -> PathBuf {
    let dir = workdir(name);
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("src/main.hex"), main).unwrap();
    std::fs::write(
        dir.join("hex.toml"),
        format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n{build}"),
    )
    .unwrap();
    let built = build_command().current_dir(&dir).output().unwrap();
    assert!(built.status.success(), "{}", text(&built).1);
    dir
}

/// Runs the package `name` built in `dir`, with `TZDIR` set to `tzdir` if
/// given.
fn run_zones(dir: &Path, name: &str, args: &[&str], tzdir: Option<&Path>) -> Run {
    let mut command = Command::new(dir.join(name));
    command.args(args).env("HEX_LEAK_CHECK", "1");
    if let Some(tzdir) = tzdir {
        command.env("TZDIR", tzdir);
    }
    let output = command.output().unwrap();
    let (stdout, stderr) = text(&output);
    Run {
        status: output.status.code().unwrap_or(-1),
        stdout,
        stderr,
    }
}

#[test]
fn named_zones_match_node() {
    // T165 (stdlib §4, D107, D170): `Date.toLocaleString(~timeZone)` and
    // the getters with `~timeZone` give what Node's `Intl` gives, around
    // every change of offset in 2024 in 22 zones (the hour that is
    // skipped and the one that is repeated, half-hour and 45-minute
    // offsets, a zone that left daylight saving time, offsets and a name
    // in lower case): from the system's database, and from the copy in
    // the binary on a machine without one (`TZDIR` at an empty folder).
    // `tests/zone_cases.gen.js` wrote `tests/zone_cases.node` with Node 24.
    let cases = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/zone_cases.node");
    let dir = zone_package(
        "zonecases",
        include_str!("zone_cases.hex"),
        "\n[build]\ntzdata = true\n",
    );
    let empty = dir.join("no-zoneinfo");
    std::fs::create_dir_all(&empty).unwrap();
    let system = ["/usr/share/zoneinfo", "/share/zoneinfo", "/etc/zoneinfo"]
        .iter()
        .any(|d| Path::new(d).join("UTC").is_file());
    let mut databases = vec![("the copy in the binary", Some(empty.as_path()))];
    if system {
        databases.push(("the system's database", None));
    } else {
        eprintln!("named_zones_match_node: no zone database on this machine");
    }
    for (database, tzdir) in databases {
        let run = run_zones(&dir, "zonecases", &[cases.to_str().unwrap()], tzdir);
        assert_eq!(run.status, 0, "{database}: {}", run.stderr);
        for line in run.stdout.lines() {
            assert!(
                line.starts_with("ok ") || line.starts_with("checked "),
                "{database}: {line}"
            );
        }
        assert!(run.stdout.ends_with("checked 220\n"), "{}", run.stdout);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

const JAKARTA: &str = r#"pub let main = (_args: array<string>): result<unit, Error.t> => {
  let d = Date.fromTime(1709806830123)
  Console.log(Date.toLocaleString(d, ~timeZone="UTC")?)
  Console.log(Date.toLocaleString(d, ~timeZone="+07:00")?)
  Console.log(Date.toLocaleString(d, ~timeZone="Asia/Jakarta")?)
  Ok(())
}
"#;

#[test]
fn a_named_zone_without_a_database_suggests_tzdata() {
    // T165 (D107, D170): on a machine without a zone database (`TZDIR` at
    // an empty folder), `UTC` and offsets still work, and a name is an
    // `Error` that says to add `tzdata = true` under `[build]`; with it,
    // the program and its tests read the copy in the binary.
    let test = r#"let d = Date.fromTime(1709806830123)

let testJakarta = () => Test.equal(Date.toLocaleString(d, ~timeZone="Asia/Jakarta"), Ok("3/7/2024, 5:20:30 PM"))
"#;
    for (build, ok) in [("", false), ("\n[build]\ntzdata = true\n", true)] {
        let dir = zone_package("nozones", JAKARTA, build);
        std::fs::write(dir.join("src/zones.test.hex"), test).unwrap();
        let empty = dir.join("no-zoneinfo");
        std::fs::create_dir_all(&empty).unwrap();
        let run = run_zones(&dir, "nozones", &[], Some(&empty));
        let tested = Command::new(env!("CARGO_BIN_EXE_hex"))
            .arg("test")
            .current_dir(&dir)
            .env("TZDIR", &empty)
            .output()
            .unwrap();
        let (tested_out, tested_err) = text(&tested);
        if ok {
            assert_eq!(run.status, 0, "{}", run.stderr);
            assert_eq!(
                run.stdout,
                "3/7/2024, 10:20:30 AM\n3/7/2024, 5:20:30 PM\n3/7/2024, 5:20:30 PM\n"
            );
            assert!(tested.status.success(), "{tested_out}{tested_err}");
            assert!(tested_out.contains(" 1 test "), "{tested_out}");
        } else {
            assert_eq!(run.status, 1, "{}", run.stderr);
            assert_eq!(run.stdout, "3/7/2024, 10:20:30 AM\n3/7/2024, 5:20:30 PM\n");
            insta::assert_snapshot!(run.stderr);
            assert!(!tested.status.success(), "{tested_out}");
            assert!(tested_out.contains("tzdata = true"), "{tested_out}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[test]
fn tzdata_puts_the_database_in_the_binary_only_with_the_key() {
    // T165 (D107): without `tzdata = true` the binary is byte for byte
    // the one `tzdata = false` gives, and holds none of the database; with
    // it, the binary carries `jiff-tzdb`'s copy, some 250 KB.
    let binary = |name: &str, build: &str| {
        let dir = zone_package(name, JAKARTA, build);
        let bytes = std::fs::read(dir.join(name)).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        bytes
    };
    let without = binary("tzsize", "");
    let off = binary("tzsize", "\n[build]\ntzdata = false\n");
    let with = binary("tzsize", "\n[build]\ntzdata = true\n");
    assert!(without == off, "{} and {} bytes", without.len(), off.len());
    // A zone only the database names, in its table of names.
    let marker = b"America/Argentina/ComodRivadavia";
    let holds = |bytes: &[u8]| bytes.windows(marker.len()).any(|w| w == marker);
    assert!(!holds(&without));
    assert!(holds(&with));
    let grown = with.len() as i64 - without.len() as i64;
    assert!(
        (150_000..600_000).contains(&grown),
        "{} bytes without the key, {} with it",
        without.len(),
        with.len()
    );
}

#[test]
fn a_panic_while_a_place_changes_stops_only_its_task() {
    // R6: an index out of bounds in `x.items[n] = ...`, `x.grid[1][n]`, a
    // `let mut` a closure changes, a comparator that panics while
    // `Array.sort` changes a field, and a task cancelled in the middle of
    // such a sort: each panics in its own task, and nothing is released
    // twice (HEX_LEAK_CHECK is on). Before, the part taken out of its
    // record was released again with the record, and the process ended.
    let isolated = run(
        "placepanic",
        r#"type box = {mut items: array<string>, mut grid: array<array<int>>}

let rec spin = (n: int): int => if n < 0 { n } else { spin(n + 1) }

let shown = (r: result<'a, Task.panic>): string where 'a: Show =>
  switch r {
  | Ok(v) => `ok ${v}`
  | Error(p) => `panic: ${p.message}`
  }

pub let main = (args: array<string>): result<unit, Error.t> => {
  let n = Array.length(args) + 5
  Console.log(shown(Task.isolate(() => {
    let mut x = {items: ["a", "b"], grid: [[1]]}
    x.items[n] = "q"
    x.items
  })))
  Console.log(shown(Task.isolate(() => {
    let mut x = {items: ["a"], grid: [[1], [2]]}
    x.grid[1][n] = 3
    x.grid
  })))
  Console.log(shown(Task.isolate(() => {
    let mut xs = ["a", "b"]
    [1]->Array.forEach(_ => xs[n] = "q")
    xs
  })))
  Console.log(shown(Task.isolate(() => {
    let mut x = {items: ["b", "a", "c"], grid: []}
    x.items->Array.sort((a, b) => if a == "c" || b == "c" { panic("no c") } else { compare(a, b) })
    x.items
  })))
  Console.log(Task.timeout(~ms=50, () => {
    let mut kept = {items: ["b", "a"], grid: []}
    kept.items->Array.sort((a, b) => spin(0) + compare(a, b))
    kept.items
  }))
  let mut fine = {items: ["b", "a"], grid: [[2, 1]]}
  fine.items->Array.sort(compare)
  fine.grid[0]->Array.sort(compare)
  fine.grid[0][1] = 9
  Console.log((fine.items, fine.grid))
  Ok()
}
"#,
        &[],
    );
    assert_eq!(isolated.stderr, "");
    assert_eq!(
        isolated.stdout,
        "\
panic: index 5 out of bounds for array of length 2
panic: index 5 out of bounds for array of length 1
panic: index 5 out of bounds for array of length 2
panic: no c
Error(Timeout)
([\"a\", \"b\"], [[1, 9]])
"
    );
    assert_eq!(isolated.status, 0);

    // Outside an isolated task, the program ends as any panic in `main`
    // does: its message and status 101.
    let ended = run(
        "placepanicmain",
        "type box = {mut items: array<string>}\n\n\
         pub let main = (args: array<string>): result<unit, Error.t> => {\n  \
         let mut x = {items: [\"a\"]}\n  x.items[Array.length(args) + 3] = \"q\"\n  Ok()\n}\n",
        &[],
    );
    assert_eq!(ended.status, 101, "{}", ended.stderr);
    assert!(
        ended
            .stderr
            .starts_with("panic: index 3 out of bounds for array of length 1"),
        "{}",
        ended.stderr
    );
}

#[test]
fn sizes_too_big_are_out_of_memory_not_corruption() {
    // R7: an array whose size in bytes overflows (2^61 + 1 elements of 8
    // bytes) is out of memory, as one too big to allocate (2^60) is,
    // rather than a small buffer written past its end. `String.repeat`
    // whose result could not be sized panics as Hex code does, so
    // `Task.isolate` catches it, instead of aborting in the runtime.
    for n in ["2305843009213693953", "1152921504606846976"] {
        let run = run(
            "toobig",
            &format!(
                "pub let main = (_args: array<string>): result<unit, Error.t> => {{\n  \
                 let xs = Array.make({n}, \"x\")\n  Console.log(Array.length(xs))\n  Ok()\n}}\n"
            ),
            &[],
        );
        assert_eq!(run.status, 101, "{n}: {}", run.stderr);
        assert_eq!(run.stderr, "panic: out of memory\n", "{n}");
        assert_eq!(run.stdout, "");
    }
    let repeated = run(
        "repeatbig",
        r#"pub let main = (_args: array<string>): result<unit, Error.t> => {
  switch Task.isolate(() => "ab"->String.repeat(4611686018427387904)) {
  | Ok(s) => Console.log(String.length(s))
  | Error(p) => Console.log(`isolated: ${p.message}`)
  }
  Console.log("é-"->String.repeat(3))
  Ok()
}
"#,
        &[],
    );
    assert_eq!(repeated.stderr, "");
    assert_eq!(
        repeated.stdout,
        "isolated: repeat count 4611686018427387904 makes a string too long\né-é-é-\n"
    );
    assert_eq!(repeated.status, 0);
}

#[test]
fn pads_too_long_panic_and_sizes_too_big_are_out_of_memory() {
    // B6: `padStart` and `padEnd` collected into a Rust `String`, which
    // aborted the process when it could not be allocated. A length past
    // what a string can be sized for panics as `String.repeat` does, so
    // `Task.isolate` catches it; an empty pad leaves the text as it is,
    // as in JS.
    let caught = run(
        "padbig",
        r#"pub let main = (_args: array<string>): result<unit, Error.t> => {
  switch Task.isolate(() => "7"->String.padStart(Int.maxValue, "0")) {
  | Ok(s) => Console.log(String.length(s))
  | Error(p) => Console.log(`isolated: ${p.message}`)
  }
  switch Task.isolate(() => "ab"->String.padEnd(4611686018427387904, "é")) {
  | Ok(s) => Console.log(String.length(s))
  | Error(p) => Console.log(`isolated: ${p.message}`)
  }
  Console.log("ab"->String.padEnd(Int.maxValue, ""))
  Console.log("7"->String.padStart(3, "0"))
  Console.log("ab"->String.padEnd(7, "éx€"))
  Console.log("ab"->String.padStart(12, "0123456789"))
  Console.log("a-b--c"->String.replaceAll("-", "<->"))
  Console.log("héllo"->String.replaceAll("", "|"))
  Ok()
}
"#,
        &[],
    );
    assert_eq!(caught.stderr, "");
    assert_eq!(
        caught.stdout,
        "isolated: pad length 9223372036854775807 makes a string too long\n\
         isolated: pad length 4611686018427387904 makes a string too long\n\
         ab\n007\nabéx€éx\n0123456789ab\na<->b<-><->c\n|h|é|l|l|o|\n"
    );
    assert_eq!(caught.status, 0);
    // Sizes that can be counted but not allocated are out of memory,
    // which ends the program as `Array.make` does (D214), rather than a
    // Rust allocation that aborts it: a pad of 2^61 two-byte characters,
    // and random or derived bytes as many as an int holds. Also sizes the
    // address space holds but the machine does not (D332): mimalloc got
    // them from a system that overcommits, and the program wrote 100 TB
    // until it was killed.
    for call in [
        r#"String.length("é"->String.padEnd(2305843009213693952, "é"))"#,
        r#""a"->String.padStart(100000000000000, "x")->String.length"#,
        r#""abcdefgh"->String.repeat(1000000000000)->String.length"#,
        "Array.make(10000000000000, 0)->Array.length",
        "Bytes.alloc(100000000000000)->Bytes.length",
        "Bytes.length(Crypto.randomBytes(Int.maxValue))",
        r#"Bytes.length(Crypto.pbkdf2Sha256(Bytes.fromString("pw"), Bytes.fromString("salt"), ~iterations=1, ~length=Int.maxValue))"#,
    ] {
        let run = run(
            "oom",
            &format!(
                "pub let main = (_args: array<string>): result<unit, Error.t> => {{\n  \
                 Console.log({call})\n  Ok()\n}}\n"
            ),
            &[],
        );
        assert_eq!(run.stderr, "panic: out of memory\n", "{call}");
        assert_eq!(run.status, 101, "{call}");
        assert_eq!(run.stdout, "");
    }
}

#[test]
fn many_short_tasks_that_sleep_and_read_files() {
    // R8: a task woken by a blocking job (`Fs`) or a timer
    // (`Task.sleep`) may see it is done, go on and end before the job or
    // the reactor has finished waking it. The wake now happens under the
    // lock the task takes before it goes on. Thousands of short tasks on
    // eight workers, run a few times, each sleeping 0 ms and reading a file.
    for round in 0..3 {
        let dir = workdir(&format!("wakers{round}"));
        let data = dir.join("data.txt");
        std::fs::write(&data, "x").unwrap();
        let source = format!(
            "pub let main = (_args: array<string>): result<unit, Error.t> => {{\n  \
             let lengths = Array.make(3000, 0)->Task.map(_ => {{\n    \
             Task.sleep(~ms=0)\n    \
             switch Fs.readText(\"{}\") {{\n    \
             | Ok(text) => String.length(text)\n    \
             | Error(_) => -1\n    }}\n  }})\n  \
             let mut total = 0\n  \
             for n in lengths {{ total = total + n }}\n  \
             Console.log(total)\n  Ok()\n}}\n",
            data.display()
        );
        let file = dir.join("wakers.hex");
        std::fs::write(&file, source).unwrap();
        let run = run_built_env(&dir, &file, &[], &[], &[("HEX_WORKERS", "8")]);
        assert_eq!(run.stderr, "", "round {round}");
        assert_eq!(run.stdout, "3000\n", "round {round}");
        assert_eq!(run.status, 0, "round {round}");
    }
}

#[test]
fn a_server_at_its_connection_limit_closes_idle_ones() {
    // R10 (D120): with `ulimit -n 128`, `Http.serve` keeps at most 64
    // connections (128 less a reserve of 64). Clients that connect and say
    // nothing fill it; the server then closes the longest idle one to take
    // a new one, so a client that asks is still answered, rather than
    // every descriptor being held. A connection that sends nothing is
    // closed after the header time (10 s), not the idle time (60 s).
    use std::io::{Read, Write};
    let source = r#"pub let main = (args: array<string>): result<unit, Error.t> => {
  let port = args->Array.unsafeGet(0)->Int.parse->Option.getOr(0)
  let app = Http.router()->Http.get("/", _ => Ok(Http.text("ok")))
  Http.serve(app, ~port)->Error.context("serving")?
  Ok()
}
"#;
    let dir = workdir("connlimit");
    let file = dir.join("connlimit.hex");
    std::fs::write(&file, source).unwrap();
    let built = hex_build(&dir, &file);
    assert!(built.status.success(), "{}", text(&built).1);
    let port = free_port();
    let child = Command::new("sh")
        .arg("-c")
        .arg(format!("ulimit -n 128 && exec ./connlimit {port}"))
        .current_dir(&dir)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let server = Served::wait(child, port, dir);
    let started = Instant::now();
    let mut silent = Vec::new();
    for _ in 0..150 {
        let stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(40)))
            .unwrap();
        silent.push(stream);
    }
    // Asking still works: an idle connection makes room.
    let answer = server.get("GET", "/");
    assert!(answer.ends_with("\n\nok"), "{answer}");
    // A read that ends when the server closes the connection; a signal
    // (another test's child ending) may interrupt it first.
    let closed = |stream: &mut std::net::TcpStream| loop {
        let mut buf = [0u8; 16];
        match stream.read(&mut buf) {
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            other => break other,
        }
    };
    // The first silent ones were closed to make room, at once.
    let mut first = silent.remove(0);
    assert_eq!(closed(&mut first).unwrap_or(0), 0);
    assert!(
        started.elapsed() < Duration::from_secs(8),
        "{:?}",
        started.elapsed()
    );
    // The last ones are closed by the header time.
    let mut last = silent.pop().unwrap();
    let _ = last.write_all(b"");
    let ended = closed(&mut last);
    let waited = started.elapsed();
    assert!(
        waited >= Duration::from_secs(8) && waited < Duration::from_secs(30),
        "{waited:?}: {ended:?}"
    );
    drop(silent);
    let run = server.stop();
    assert_eq!(run.status, 0, "{}", run.stderr);
}

#[test]
fn fetch_gives_up_on_answers_without_end() {
    // R11 (D121): `Http.fetch` without `~timeout` waits for the head of an
    // answer and for each part of its body no longer than a limit (300 s,
    // made 400 ms here), and reads at most a body limit (64 MB, made 1000
    // bytes here), whether the length is given, the body is chunked, or
    // it runs until the connection closes; and it takes no more than 32
    // informational answers before the real one.
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            std::thread::spawn(move || {
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                let request = String::from_utf8_lossy(&buf[..n]).to_string();
                let path = request.split(' ').nth(1).unwrap_or("/").to_string();
                let big = vec![b'x'; 1500];
                match path.as_str() {
                    "/silent" => std::thread::sleep(Duration::from_secs(5)),
                    "/stall" => {
                        let _ =
                            stream.write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 10\r\n\r\nab");
                        std::thread::sleep(Duration::from_secs(5));
                    }
                    "/length" => {
                        let _ =
                            stream.write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 1500\r\n\r\n");
                        let _ = stream.write_all(&big);
                    }
                    "/chunked" => {
                        let _ = stream.write_all(
                            b"HTTP/1.1 200 OK\r\ntransfer-encoding: chunked\r\n\r\n5dc\r\n",
                        );
                        let _ = stream.write_all(&big);
                        let _ = stream.write_all(b"\r\n0\r\n\r\n");
                    }
                    "/close" => {
                        let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nconnection: close\r\n\r\n");
                        for _ in 0..100 {
                            if stream.write_all(&big).is_err() {
                                break;
                            }
                        }
                    }
                    "/early" => {
                        for _ in 0..100 {
                            if stream
                                .write_all(b"HTTP/1.1 103 Early Hints\r\n\r\n")
                                .is_err()
                            {
                                break;
                            }
                        }
                    }
                    _ => {
                        let _ = stream.write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\n\r\nok");
                    }
                }
            });
        }
    });
    let source = r#"pub let main = (args: array<string>): result<unit, Error.t> => {
  let base = args->Array.unsafeGet(0)
  for path in ["/fine", "/silent", "/stall", "/length", "/chunked", "/close", "/early"] {
    switch Http.fetch(`${base}${path}`) {
    | Ok(res) => Console.log(`${path}: ${res.status}`)
    | Error(e) => Console.log(`${path}: ${e}`)
    }
  }
  Ok()
}
"#;
    let base = format!("http://127.0.0.1:{port}");
    let run = run_with_env(
        "fetchlimits",
        source,
        &[&base],
        &[
            ("HEX_FETCH_HEAD_MS", "400"),
            ("HEX_FETCH_GAP_MS", "400"),
            ("HEX_FETCH_MAX_BODY", "1000"),
        ],
    );
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "\
/fine: 200
/silent: TimedOut
/stall: TimedOut
/length: InvalidResponse(\"the answer's body is larger than 1000 bytes\")
/chunked: InvalidResponse(\"the answer's body is larger than 1000 bytes\")
/close: InvalidResponse(\"the answer's body is larger than 1000 bytes\")
/early: InvalidResponse(\"the server sent more than 32 informational answers\")
"
    );
    assert_eq!(run.status, 0);
}

#[test]
fn fetch_over_http2_keeps_the_body_limit() {
    // R11 (D121): the body limit of `Http.fetch` holds over HTTP/2 too
    // (64 MB, made 1000 bytes here); a body within it still arrives.
    let dir = tls_dir();
    let served = Served::start_with(
        "h2limit",
        r#"pub let main = (args: array<string>): result<unit, Error.t> => {
  let port = args->Array.unsafeGet(0)->Int.parse->Option.getOr(0)
  let dir = Env.get("HEX_TLS_DIR")->Option.getOr(".")
  let tls = Tls.fromFiles(`${dir}/server.pem`, `${dir}/server-key.pem`)?
  let app =
    Http.router()
    ->Http.get("/big", _ => Ok(Http.text(String.repeat("x", 1500))))
    ->Http.get("/small", _ => Ok(Http.text(String.repeat("y", 900))))
  Http.serve(app, ~port, ~tls)?
  Ok()
}
"#,
        &[("HEX_TLS_DIR", dir.as_str())],
    );
    let ca = format!("{dir}/ca.pem");
    let run = run_with_env(
        "h2limitclient",
        r#"pub let main = (args: array<string>): result<unit, Error.t> => {
  let base = `https://localhost:${args->Array.unsafeGet(0)}`
  for path in ["/small", "/big"] {
    switch Http.fetch(`${base}${path}`) {
    | Ok(res) => Console.log(`${path}: ${res.status} ${res->Http.Response.text->String.length}`)
    | Error(e) => Console.log(`${path}: ${e}`)
    }
  }
  Ok()
}
"#,
        &[&served.port.to_string()],
        &[
            ("SSL_CERT_FILE", ca.as_str()),
            ("HEX_FETCH_MAX_BODY", "1000"),
        ],
    );
    let _ = served.stop();
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "/small: 200 900\n/big: InvalidResponse(\"the answer's body is larger than 1000 bytes\")\n"
    );
}

/// A program whose calls a `--release` build replaces by what they call
/// (T200), where each replaced call could change what the program does.
const INLINED: &str = r#"type point = {x: int, y: int}

let add = (a: point, b: point): point => {x: a.x + b.x, y: a.y + b.y}
let twice = (f: int => int): (int => int) => x => f(f(x))
let apply = (f: int => int, x: int): int => f(x)
let rec depth = (n: int): int => if n == 0 { 0 } else { apply(m => 1 + depth(m), n - 1) }
let rec step = (n: int, acc: int): int => if n == 0 { acc } else { down(n - 1, acc + n) }
and down = (n: int, acc: int): int => step(n, acc)
let first = (xs: array<string>): string => xs->Array.get(0)->Option.getOr("none")
let grown = (xs: array<int>): array<int> => {
  let mut ys = xs
  ys->Array.push(0)
  ys
}

pub let main = (args: array<string>): result<unit, Error.t> => {
  let rounds = args->Array.get(0)->Option.getOr("1")->Int.parse->Option.getOr(1)
  let mut xs = []
  for i in 1 to 100 { xs->Array.push(i) }
  let mut sums = 0
  for round in 1 to rounds {
    // Set on two paths, and captured.
    let k = if round % 2 == 0 { 7 } else { 3 }
    let ys = xs->Array.map(x => x * k)
    let zs = ys->Array.filter(y => y % 2 == 0)
    let total = zs->Array.reduce(0, (acc, z) => acc + z)
    // A `let mut` a closure changes, and an array it grows.
    let mut count = 0
    let mut names = []
    zs->Array.forEach(z => {
      count = count + 1
      if z < 20 { names->Array.push(`z${z}`) }
    })
    sums = sums + total + count + Array.length(names)
  }
  Console.log(sums)
  // Records that only go from one small function to the next.
  Console.log(add(add({x: 1, y: 2}, {x: 3, y: 4}), {x: 5, y: 6}))
  // A closure a function gives back, and one named before it is given.
  let inc = x => x + 1
  let add2 = twice(inc)
  Console.log(`${add2(40)} ${[1, 2, 3]->Array.map(inc)}`)
  // Recursion through a closure, through two functions that call each
  // other in tail position, and of a local function.
  let rec fact = (m: int): int => if m <= 1 { 1 } else { m * fact(m - 1) }
  Console.log(`${depth(1000)} ${step(1000000, 0)} ${[1, 5]->Array.map(fact)}`)
  // A small function that copies before it changes: `xs` stays as it was.
  Console.log(`${Array.length(grown(xs))} ${Array.length(xs)} ${first(["a"])}`)
  // A sender is open until its last use, which here reads nothing of it.
  let (tx, rx) = Channel.bounded(1)
  tx->Channel.send("kept")
  Console.log(Task.timeout(~ms=30, () => for got in rx { Console.log(got) }))
  Console.log(tx)
  // A panic inside an arena releases what it allocated before the arena.
  Console.log(Task.isolate(() => Arena.scope(() => {
    let made = [1, 2, 3]->Array.map(n => `n${n}`)
    if Array.length(made) == 3 { panic("inside") }
    made
  })))
  Ok()
}
"#;

#[test]
fn calls_put_in_place_change_nothing() {
    // T200: a `--release` build replaces calls to small functions, to the
    // `Array` functions given a closure, and to closures built where they
    // are called. The program prints what it printed, and leaks nothing.
    for (case, run, _) in run_each("inlined", INLINED, &[&["3"]]) {
        assert_eq!(
            run.stdout,
            "33307\n{x: 9, y: 12}\n42 [2, 3, 4]\n1000 500000500000 [1, 120]\n101 100 a\n\
             kept\nError(Timeout)\n<Channel.sender>\nError({message: \"inside\"})\n",
            "{case}"
        );
        assert_eq!(run.stderr, "", "{case}");
        assert_eq!(run.status, 0, "{case}");
    }
}

#[test]
#[cfg(feature = "llvm")]
fn release_builds_no_closure_for_an_array_function() {
    // T200: each round of the loop gives a closure to `map`, `filter`,
    // `reduce` and `forEach`, and one of them changes a `let mut` of the
    // round. A debug build allocates those; a `--release` build has their
    // code in the loop and allocates none of them.
    runtime();
    let dir = workdir("noclosures");
    let file = dir.join("noclosures.hex");
    std::fs::write(&file, INLINED).unwrap();
    let mut allocated = Vec::new();
    for flags in [&[][..], &["--release"][..]] {
        let built = Command::new(env!("CARGO_BIN_EXE_hex"))
            .arg("build")
            .args(flags)
            .arg(&file)
            .current_dir(&dir)
            .output()
            .unwrap();
        assert!(built.status.success(), "{}", text(&built).1);
        let mut counts = Vec::new();
        for rounds in ["1", "101"] {
            let output = Command::new(dir.join("noclosures"))
                .arg(rounds)
                .env("HEX_STATS", "1")
                .output()
                .unwrap();
            let (_, stderr) = text(&output);
            let line = (stderr.lines())
                .find(|line| line.starts_with("hex stats: allocated="))
                .unwrap_or_else(|| panic!("no stats in {stderr}"));
            let count: u64 = line["hex stats: allocated=".len()..]
                .split(' ')
                .next()
                .and_then(|n| n.parse().ok())
                .expect("a count");
            counts.push(count);
        }
        // What a hundred rounds more allocate.
        allocated.push(counts[1] - counts[0]);
    }
    let _ = std::fs::remove_dir_all(&dir);
    let (debug, release) = (allocated[0], allocated[1]);
    // Four closures and the box of `count` each round, at least.
    assert!(release + 500 <= debug, "debug {debug}, release {release}");
}

#[test]
fn short_strings_are_held_in_their_values() {
    // T201 (D131): a string of at most seven bytes is in its value, with
    // nothing allocated or counted. It reads, compares, hashes and prints
    // as any other, also next to the same text in an object (a template
    // leaves one), through a channel, a `Shared` cell, another task and
    // an arena.
    let source = r#"type item = {name: string, tags: array<string>}

let kind = (s: string): string =>
  switch s {
  | "" => "empty"
  | "GET" => "get"
  | "a longer one" => "long"
  | _ => "other"
  }

pub let main = (args: array<string>): result<unit, Error.t> => {
  let rounds = args->Array.get(0)->Option.getOr("0")->Int.parse->Option.getOr(0)
  let abc = "abc"
  // Grows past seven bytes, part by part.
  let mut grown = abc
  for i in 1 to 6 { grown = `${grown}${i}` }
  Console.log(`${grown} ${String.length(grown)} ${String.length(abc)}`)
  // A template leaves an object, which equals the same text in a value.
  let made = `${abc}`
  Console.log(made == "abc" && "abc" == made && made != "abd" && "ab" < made && made < "abcd")
  let parts = "a,bb,ccc,dddddddd,,héllo"->String.split(",")
  Console.log(parts)
  Console.log(parts->Array.map(p => String.toUpperCase(p))->Array.join("-"))
  Console.log(`${kind("")} ${kind("GET")} ${kind(`${"G"}ET`)} ${kind("a longer one")} ${kind("x")}`)
  let mut seen = Map.make()
  for p in parts { seen->Map.set(p, String.length(p)) }
  seen->Map.set(`${"b"}b`, 22)
  Console.log(`${seen->Map.get("bb")} ${seen->Map.get("héllo")} ${seen->Map.get("zz")} ${Map.size(seen)}`)
  let it = {name: "widget", tags: ["red", "round", "a much longer tag"]}
  let it = {...it, name: `${it.name}!`}
  Console.log(it)
  switch Json.parse(`{"id":7,"name":"wid","tags":["a","b0","a longer value"]}`) {
  | Ok(json) => Console.log(json)
  | Error(e) => Console.log(e)
  }
  let cell = Shared.make(["one", "two"])
  let (tx, rx) = Channel.bounded(2)
  let got = Task.both(() => {
    tx->Channel.send("sent")
    cell->Shared.get
  }, () => "three")
  Console.log(got)
  Console.log(Task.timeout(~ms=1000, () => for word in rx { Console.log(word) }))
  Console.log(Arena.scope(() => ["in", "an arena", `made ${abc}`]))
  Console.log(`${Int.toString(42) == "42"} ${Int.parse("1234567")} ${"é"->String.chars}`)
  // Each round splits into four short strings: only the array is new.
  let mut total = 0
  for _ in 1 to rounds { total = total + Array.length("a,b,c,d"->String.split(",")) }
  Console.log(total)
  Ok()
}
"#;
    let expected = "abc123456 9 3\ntrue\n[\"a\", \"bb\", \"ccc\", \"dddddddd\", \"\", \"héllo\"]\n\
                    A-BB-CCC-DDDDDDDD--HÉLLO\nempty get get long other\n\
                    Some(22) Some(6) None 6\n{name: \"widget!\", tags: [\"red\", \"round\", \"a much longer tag\"]}\n\
                    {\"id\":7,\"name\":\"wid\",\"tags\":[\"a\",\"b0\",\"a longer value\"]}\n\
                    ([\"one\", \"two\"], \"three\")\nsent\nOk()\n[\"in\", \"an arena\", \"made abc\"]\n\
                    true Some(1234567) ['é']\n";
    for (case, run, _) in run_each("shortstrings", source, &[&["0"]]) {
        assert_eq!(run.stdout, format!("{expected}0\n"), "{case}");
        assert_eq!(run.stderr, "", "{case}");
        assert_eq!(run.status, 0, "{case}");
    }
    // What a thousand rounds more allocate: an array each, no string.
    let dir = workdir("shortstats");
    let file = dir.join("shortstats.hex");
    std::fs::write(&file, source).unwrap();
    let built = hex_build(&dir, &file);
    assert!(built.status.success(), "{}", text(&built).1);
    let allocated = |rounds: &str| -> u64 {
        let output = Command::new(dir.join("shortstats"))
            .arg(rounds)
            .env("HEX_STATS", "1")
            .output()
            .unwrap();
        let (_, stderr) = text(&output);
        let line = (stderr.lines())
            .find(|line| line.starts_with("hex stats: allocated="))
            .unwrap_or_else(|| panic!("no stats in {stderr}"));
        line["hex stats: allocated=".len()..]
            .split(' ')
            .next()
            .and_then(|n| n.parse().ok())
            .expect("a count")
    };
    let more = allocated("1000") - allocated("0");
    let _ = std::fs::remove_dir_all(&dir);
    assert!(more <= 1000, "{more} objects for 1000 splits");
}

#[test]
fn constructors_without_fields_are_values() {
    // T202 (D132): a constructor without fields (`None`, `Ok()`, a case of
    // an enum, the `Leaf` of a tree) is its value, and no object. It
    // compares, sorts, hashes and prints as before, next to the cases
    // that have fields, through a channel, a `Shared` cell and JSON, and
    // making one allocates nothing.
    let source = r#"type color = Red | Green | Blue
type rec tree = Leaf | Node(tree, tree)
type shape = Dot | Circle(int) | Named(string)

let rec size = (t: tree): int =>
  switch t {
  | Leaf => 0
  | Node(l, r) => 1 + size(l) + size(r)
  }

let name = (c: color): string =>
  switch c {
  | Red => "red"
  | Green => "green"
  | Blue => "blue"
  }

let half = (n: int): option<int> => if n % 2 == 0 { Some(n / 2) } else { None }
let done = (n: int): result<unit, string> => if n > 0 { Ok() } else { Error("none left") }

pub let main = (args: array<string>): result<unit, Error.t> => {
  let rounds = args->Array.get(0)->Option.getOr("0")->Int.parse->Option.getOr(0)
  let colors = [Blue, Red, Green, Red]
  Console.log(`${colors} ${colors->Array.map(name)} ${Red == Red} ${Red == Blue} ${Red < Blue}`)
  Console.log(colors->Array.toSorted((a, b) => compare(a, b)))
  let mut seen = Map.make()
  for c in colors { seen->Map.set(c, name(c)) }
  Console.log(`${Map.size(seen)} ${seen->Map.get(Green)} ${seen->Map.get(Blue)}`)
  let shapes = [Dot, Circle(2), Named("n"), Dot]
  Console.log(`${shapes} ${Dot == Dot} ${Dot == Circle(0)} ${Dot < Circle(0)}`)
  Console.log(`${size(Node(Node(Leaf, Leaf), Leaf))} ${Node(Leaf, Leaf)} ${Leaf == Leaf}`)
  Console.log(`${half(4)} ${half(3)} ${half(3) == None} ${done(1)} ${done(0)} ${Some(None) == Some(half(1))}`)
  let cell = Shared.make(Green)
  let (tx, rx) = Channel.bounded(2)
  let got = Task.both(() => {
    tx->Channel.send(Blue)
    cell->Shared.get
  }, () => Leaf)
  Console.log(got)
  Console.log(Task.timeout(~ms=1000, () => for c in rx { Console.log(c) }))
  Console.log(Json.parse(`[null, {"a": null}]`))
  // Each round makes a `Leaf`, a `None`, an `Ok()` and a `Red`.
  let mut total = 0
  let mut kept = []
  for i in 1 to rounds {
    kept = [Leaf]
    total = total + size(kept->Array.unsafeGet(0)) + Option.getOr(half(1), 1)
    if done(i) == Ok() && name(Red) == "red" { total = total + 1 }
  }
  Console.log(total)
  Ok()
}
"#;
    let expected =
        "[Blue, Red, Green, Red] [\"blue\", \"red\", \"green\", \"red\"] true false true\n\
                    [Red, Red, Green, Blue]\n3 Some(\"green\") Some(\"blue\")\n\
                    [Dot, Circle(2), Named(\"n\"), Dot] true false true\n\
                    2 Node(Leaf, Leaf) true\n\
                    Some(2) None true Ok() Error(\"none left\") true\n\
                    (Green, Leaf)\nBlue\nOk()\n\
                    Ok([null,{\"a\":null}])\n";
    for (case, run, _) in run_each("emptyctors", source, &[&["0"]]) {
        assert_eq!(run.stdout, format!("{expected}0\n"), "{case}");
        assert_eq!(run.stderr, "", "{case}");
        assert_eq!(run.status, 0, "{case}");
    }
    let dir = workdir("emptystats");
    let file = dir.join("emptystats.hex");
    std::fs::write(&file, source).unwrap();
    let built = hex_build(&dir, &file);
    assert!(built.status.success(), "{}", text(&built).1);
    let allocated = |rounds: &str| -> u64 {
        let output = Command::new(dir.join("emptystats"))
            .arg(rounds)
            .env("HEX_STATS", "1")
            .output()
            .unwrap();
        let (_, stderr) = text(&output);
        let line = (stderr.lines())
            .find(|line| line.starts_with("hex stats: allocated="))
            .unwrap_or_else(|| panic!("no stats in {stderr}"));
        line["hex stats: allocated=".len()..]
            .split(' ')
            .next()
            .and_then(|n| n.parse().ok())
            .expect("a count")
    };
    // The array of each round, and nothing for what it holds.
    let more = allocated("1000") - allocated("0");
    let _ = std::fs::remove_dir_all(&dir);
    assert!(more <= 1000, "{more} objects for 1000 rounds");
}

#[test]
fn an_option_of_an_object_is_what_it_holds() {
    // T202 (D132): `Some(x)` of what is stored as an object is `x` itself,
    // and `None` a value of its own, one for each depth of nesting, so
    // `Some(None)`, `Some(Leaf)` and `Some("")` are not `None`. Options of
    // numbers keep their object. Everything an option does stays as it
    // was: matching, `==`, order, hash, printing, optional fields and
    // parameters, `Some` as a function, JSON, a channel, a `Shared` cell.
    let source = r#"type rec tree = Leaf | Node(tree, tree)

@deriving(Json)
type user = {name: string, nick?: string, age?: int}

let pick = (xs: array<string>, i: int): option<string> => xs->Array.get(i)
let greet = (~name: option<string>=?, ~times: option<int>=?): string =>
  switch (name, times) {
  | (Some(n), Some(t)) => `${n} x${t}`
  | (Some(n), None) => n
  | (None, Some(t)) => `nobody x${t}`
  | (None, None) => "nobody"
  }
let deep = (o: option<option<string>>): string =>
  switch o {
  | None => "none"
  | Some(None) => "some(none)"
  | Some(Some(s)) => `some(some(${s}))`
  }
let leafy = (o: option<tree>): string =>
  switch o {
  | None => "none"
  | Some(Leaf) => "leaf"
  | Some(Node(_, _)) => "node"
  }

pub let main = (args: array<string>): result<unit, Error.t> => {
  let rounds = args->Array.get(0)->Option.getOr("0")->Int.parse->Option.getOr(0)
  let words = ["", "a", "a much longer word"]
  Console.log(`${pick(words, 0)} ${pick(words, 2)} ${pick(words, 9)} ${pick(words, 0) == Some("")}`)
  Console.log(`${pick(words, 9) == None} ${pick(words, 1) < pick(words, 2)} ${None < pick(words, 0)}`)
  Console.log(`${deep(None)} ${deep(Some(None))} ${deep(Some(Some("x")))} ${Some(None) == Some(pick(words, 9))}`)
  Console.log(`${leafy(None)} ${leafy(Some(Leaf))} ${leafy(Some(Node(Leaf, Leaf)))}`)
  Console.log(`${greet()} / ${greet(~name="Ada")} / ${greet(~times=2)} / ${greet(~name="Ada", ~times=3)}`)
  Console.log(words->Array.map(Some))
  Console.log([Some([1, 2]), None]->Array.map(o => o->Option.map(xs => Array.length(xs))->Option.getOr(-1)))
  let mut seen = Map.make()
  seen->Map.set(Some("k"), 1)
  seen->Map.set(None, 2)
  seen->Map.set(Some(`${"k"}`), 3)
  Console.log(`${Map.size(seen)} ${seen->Map.get(Some("k"))} ${seen->Map.get(None)} ${seen->Map.get(Some("z"))}`)
  let ada = {name: "Ada", nick: "countess"}
  let bob = {name: "Bob", age: 41}
  Console.log(`${ada} ${bob} ${ada.nick} ${bob.nick} ${bob.age}`)
  Console.log(`${Json.toJson(ada)->Json.print} ${Json.toJson(bob)->Json.print}`)
  let cy: result<user, Json.decodeError> =
    Json.parse(`{"name":"Cy","nick":"c"}`)->Result.flatMap(Json.fromJson)
  switch cy {
  | Ok(cy) => Console.log(`${cy.nick} ${cy.age}`)
  | Error(e) => Console.log(e)
  }
  let cell = Shared.make(Some("shared"))
  let (tx, rx) = Channel.bounded(2)
  let got = Task.both(() => {
    tx->Channel.send(Some("sent"))
    tx->Channel.send(None)
    cell->Shared.get
  }, () => pick(words, 9))
  Console.log(got)
  Console.log(Task.timeout(~ms=1000, () => for o in rx { Console.log(o) }))
  // Each round holds a `Some` of a string and one of an array: no object
  // of their own.
  let mut total = 0
  let shared = [1, 2, 3]
  for i in 1 to rounds {
    let word = pick(words, 2 - i % 2)
    let list = if i % 3 == 0 { None } else { Some(shared) }
    total = total + String.length(Option.getOr(word, "")) + Array.length(Option.getOr(list, []))
  }
  Console.log(total)
  Ok()
}
"#;
    let expected = "Some(\"\") Some(\"a much longer word\") None true\ntrue true true\n\
                    none some(none) some(some(x)) true\nnone leaf node\n\
                    nobody / Ada / nobody x2 / Ada x3\n\
                    [Some(\"\"), Some(\"a\"), Some(\"a much longer word\")]\n[2, -1]\n\
                    2 Some(3) Some(2) None\n\
                    {name: \"Ada\", nick: Some(\"countess\"), age: None} {name: \"Bob\", nick: None, age: Some(41)} \
                    Some(\"countess\") None Some(41)\n\
                    {\"name\":\"Ada\",\"nick\":\"countess\"} {\"name\":\"Bob\",\"age\":41}\n\
                    Some(\"c\") None\n\
                    (Some(\"shared\"), None)\nSome(\"sent\")\nNone\nOk()\n";
    for (case, run, _) in run_each("bareoptions", source, &[&["0"]]) {
        assert_eq!(run.stdout, format!("{expected}0\n"), "{case}");
        assert_eq!(run.stderr, "", "{case}");
        assert_eq!(run.status, 0, "{case}");
    }
    let dir = workdir("barestats");
    let file = dir.join("barestats.hex");
    std::fs::write(&file, source).unwrap();
    let built = hex_build(&dir, &file);
    assert!(built.status.success(), "{}", text(&built).1);
    let allocated = |rounds: &str| -> u64 {
        let output = Command::new(dir.join("barestats"))
            .arg(rounds)
            .env("HEX_STATS", "1")
            .output()
            .unwrap();
        let (_, stderr) = text(&output);
        let line = (stderr.lines())
            .find(|line| line.starts_with("hex stats: allocated="))
            .unwrap_or_else(|| panic!("no stats in {stderr}"));
        line["hex stats: allocated=".len()..]
            .split(' ')
            .next()
            .and_then(|n| n.parse().ok())
            .expect("a count")
    };
    // The empty array each round gives to `getOr`, and no option.
    let more = allocated("1000") - allocated("0");
    let _ = std::fs::remove_dir_all(&dir);
    assert!(more <= 1000, "{more} objects for 1000 rounds");
}

#[test]
fn bounds_checks_that_can_fail_still_panic() {
    // T203: a `--release` build reads `xs[i]` with no test where the loop
    // keeps `i` in the indexes of `xs`. Where it does not (an end one too
    // far, an array that shrinks or is replaced in the loop, the length of
    // another array, a negative start), the panic and its message are
    // the ones of a debug build.
    let source = r#"let sum = (xs: array<int>): int => {
  let mut t = 0
  for i in 0 to Array.length(xs) - 1 { t = t + xs->Array.unsafeGet(i) }
  for i in Array.length(xs) - 1 downto 0 { t = t + xs->Array.unsafeGet(i) * 2 }
  t
}
let pastEnd = (xs: array<int>): int => {
  let mut t = 0
  for i in 0 to Array.length(xs) { t = t + xs->Array.unsafeGet(i) }
  t
}
let shrinks = (xs: array<int>): int => {
  let mut xs = xs
  let mut t = 0
  for i in 0 to Array.length(xs) - 1 {
    t = t + xs->Array.unsafeGet(i)
    let _ = xs->Array.pop
  }
  t
}
let replaced = (xs: array<int>): int => {
  let mut xs = xs
  let mut t = 0
  for i in 0 to Array.length(xs) - 1 {
    t = t + xs->Array.unsafeGet(i)
    xs = [t]
  }
  t
}
let other = (xs: array<int>, ys: array<int>): int => {
  let mut t = 0
  for i in 0 to Array.length(xs) - 1 { t = t + ys->Array.unsafeGet(i) }
  t
}
let below = (xs: array<int>): int => {
  let mut t = 0
  for i in -1 to Array.length(xs) - 1 { t = t + xs->Array.unsafeGet(i) }
  t
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let xs = [1, 2, 3, 4]
  let none: array<int> = []
  Console.log(`${sum(xs)} ${sum(none)} ${other(xs, [5, 6, 7, 8, 9])}`)
  Console.log(Task.isolate(() => pastEnd(xs)))
  Console.log(Task.isolate(() => shrinks(xs)))
  Console.log(Task.isolate(() => replaced(xs)))
  Console.log(Task.isolate(() => other(xs, [1])))
  Console.log(Task.isolate(() => below(xs)))
  Ok()
}
"#;
    for (case, run, _) in run_each("boundschecks", source, &[&[]]) {
        assert_eq!(
            run.stdout,
            "30 0 26\n\
             Error({message: \"index 4 out of bounds for array of length 4\"})\n\
             Error({message: \"index 2 out of bounds for array of length 2\"})\n\
             Error({message: \"index 1 out of bounds for array of length 1\"})\n\
             Error({message: \"index 1 out of bounds for array of length 1\"})\n\
             Error({message: \"index -1 out of bounds for array of length 4\"})\n",
            "{case}"
        );
        assert_eq!(run.status, 0, "{case}");
    }
}

#[test]
fn path_like_node_posix() {
    // T155 (stdlib §4, D108): `Path` as Node's `path.posix`, over 580
    // cases of every function (`tests/path_cases.gen.js` wrote them and
    // `tests/path_cases.expected` is what Node 24 prints). Resolved paths
    // are shown relative to the working directory, so any folder will do.
    let run = run("pathnode", include_str!("path_cases.hex"), &[]);
    assert_eq!(run.status, 0, "{}", run.stderr);
    let expected = include_str!("path_cases.expected");
    for (i, (got, want)) in run.stdout.lines().zip(expected.lines()).enumerate() {
        assert_eq!(got, want, "case {}", i + 1);
    }
    assert_eq!(run.stdout.lines().count(), expected.lines().count());
}

#[test]
fn path_resolves_from_the_working_directory() {
    // D155: `Env.cwd` is the directory the program runs in, and
    // `Path.resolve` and `Path.relative` start from it.
    let run = run(
        "pathcwd",
        r#"pub let main = (_args: array<string>): result<unit, Error.t> => {
  let cwd = Env.cwd()
  Console.log(`${cwd == Path.resolve(["."])} ${Path.resolve(["a", "b"]) == `${cwd}/a/b`}`)
  Console.log(Path.relative(cwd, `${cwd}/x/y`))
  Ok(())
}
"#,
        &[],
    );
    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(run.stdout, "true true\nx/y\n");
}

#[test]
fn iter_gives_what_array_gives() {
    // T156 (stdlib §3, D157): every `Iter` function next to the `Array`
    // one, chains kept in a variable and run twice, laziness (`made` is
    // printed only for the elements the end asked for), the sources, and
    // `for` and `Iter.forEach`. A wrong result prints `WRONG`.
    let run = run("itercases", include_str!("iter_cases.hex"), &[]);
    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(run.stderr, "");
    assert!(!run.stdout.contains("WRONG"), "{}", run.stdout);
    insta::assert_snapshot!(run.stdout);
}

/// Chains of `Iter` over `n` elements, one for each count of arguments.
const FUSED: &str = r#"let c0 = (n: int): int =>
  Iter.range(1, n)->Iter.map(x => x * 3)->Iter.filter(x => x % 2 == 0)->Iter.reduce(0, (acc, x) => acc + x)
let c1 = (n: int): int =>
  Iter.range(1, n)->Iter.filter(x => x % 2 == 0)->Iter.skip(5)->Iter.take(1000)->Iter.reduce(0, (acc, x) => acc + x)
let c2 = (n: int): int =>
  Iter.range(1, n)->Iter.map(x => x * 3)->Iter.filter(x => x % 2 == 0)->Iter.skip(3)->Iter.enumerate->Iter.take(40000)->Iter.reduce(0, (acc, (i, x)) => acc + x + i)
let c3 = (n: int): int => {
  let mut t = 0
  Iter.range(1, n)->Iter.takeWhile(x => x < 50000)->Iter.forEach(x => t = t + x)
  t
}
let c4 = (n: int): int =>
  switch Iter.range(1, n)->Iter.map(x => x * 2)->Iter.find(x => x > 70000) { | Some(x) => x | None => 0 }
let c5 = (n: int): int => {
  let xs = Array.make(1000, n)
  Iter.fromArray(xs)->Iter.map(x => x + 1)->Iter.zip(xs)->Iter.reduce(0, (acc, (a, b)) => acc + a * b)
}
let c6 = (n: int): int => {
  let evens = Iter.range(1, n)->Iter.filter(x => x % 2 == 0)
  let a = evens->Iter.map(x => x + 1)->Iter.reduce(0, (acc, x) => acc + x)
  if evens->Iter.some(x => x == 77) || evens->Iter.every(x => x > 0) { a } else { 0 }
}

pub let main = (args: array<string>): result<unit, Error.t> => {
  let n = args->Array.get(0)->Option.flatMap(text => Int.parse(text))->Option.getOr(10)
  let fs = [c0, c1, c2, c3, c4, c5, c6]
  Console.log(fs->Array.unsafeGet(Array.length(args) - 1)(n))
  Ok(())
}
"#;

#[test]
#[cfg(feature = "llvm")]
fn release_fuses_an_iter_chain_into_one_loop() {
    // T156: a chain of `Iter` written in one place is one loop in a
    // `--release` build (T200 puts each closure where it is called), so a
    // hundred thousand elements allocate what ten do, and count no more
    // references: no iterator, no closure, no pair for `enumerate` or
    // `zip`, no box for a count.
    runtime();
    let dir = workdir("iterfused");
    let file = dir.join("iterfused.hex");
    std::fs::write(&file, FUSED).unwrap();
    let built = Command::new(env!("CARGO_BIN_EXE_hex"))
        .args(["build", "--release"])
        .arg(&file)
        .current_dir(&dir)
        .output()
        .unwrap();
    assert!(built.status.success(), "{}", text(&built).1);
    // What a run allocates, and how often it counts a reference.
    let counts = |n: &str, case: usize| {
        let mut args = vec![n];
        args.resize(case + 1, "x");
        let output = Command::new(dir.join("iterfused"))
            .args(&args)
            .env("HEX_STATS", "1")
            .output()
            .unwrap();
        let (_, stderr) = text(&output);
        assert!(output.status.success(), "{stderr}");
        let line = (stderr.lines())
            .find(|line| line.starts_with("hex stats: allocated="))
            .unwrap_or_else(|| panic!("no stats in {stderr}"));
        let count = |key: &str| {
            (line.split(' ').filter_map(|pair| pair.split_once('=')))
                .find(|(k, _)| *k == key)
                .and_then(|(_, n)| n.parse::<u64>().ok())
                .expect("a count")
        };
        (count("allocated"), count("inc") + count("dec"))
    };
    for case in 0..7 {
        let (few, many) = (counts("10", case), counts("100000", case));
        // The text of a longer number is an object (D131); nothing else.
        assert!(
            many.0 <= few.0 + 1,
            "case {case}: allocated {few:?}, then {many:?}"
        );
        assert!(
            many.1 <= few.1 + 16,
            "case {case}: counted {few:?}, then {many:?}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn regex_like_node() {
    // T157 (stdlib §6, D158): `Regex` next to Node's `RegExp` with `u`,
    // over 135 patterns: every function on each, byte offsets for
    // indices, and the patterns Hex refuses (`tests/regex_cases.gen.js`
    // wrote the cases and `tests/regex_cases.expected` is what Node 24
    // gives).
    let run = run("regexnode", include_str!("regex_cases.hex"), &[]);
    assert_eq!(run.status, 0, "{}", run.stderr);
    let expected = include_str!("regex_cases.expected");
    for (i, (got, want)) in run.stdout.lines().zip(expected.lines()).enumerate() {
        assert_eq!(got, want, "line {}", i + 1);
    }
    assert_eq!(run.stdout.lines().count(), expected.lines().count());
}

#[test]
fn regex_stays_linear_on_big_input() {
    // T157 (D107): patterns that take a backtracking engine such as
    // Node's exponential time finish at once on 200,000 characters,
    // through every function that searches.
    let run = run(
        "regexbig",
        r#"pub let main = (_args: array<string>): result<unit, Error.t> => {
  let text = `${"a"->String.repeat(200_000)}!`
  let nested = Regex.make("^(a+)+$")?
  let either = Regex.make("(a|aa)*b")?
  let spaces = Regex.make("\\s*,\\s*$")?
  Console.log(`${nested->Regex.test(text)} ${either->Regex.exec(text)}`)
  Console.log(`${text->Regex.matchAll(either)->Array.length}`)
  let blank = `x${" "->String.repeat(200_000)}y`
  Console.log(`${blank->Regex.replaceAll(spaces, "")->String.length}`)
  Console.log(`${text->Regex.split(Regex.make("a")?)->Array.length}`)
  Ok(())
}
"#,
        &[],
    );
    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(run.stdout, "false None\n0\n200002\n200001\n");
}

/// `a` and `b`, two values of toml-test's tagged JSON, as toml-test
/// compares them: floats by value (NaN with NaN, zeros by sign) and dates
/// and times with `T` or a space, and without trailing zeros of the
/// fraction.
fn same_toml_value(a: &serde_json::Value, b: &serde_json::Value) -> bool {
    use serde_json::Value;
    fn normal(kind: &str, text: &str) -> String {
        let text = text.replace([' ', 't'], "T").replace('z', "Z");
        if !kind.contains("time") && kind != "datetime" {
            return text;
        }
        match text.split_once('.') {
            Some((head, rest)) => {
                let digits = rest.chars().take_while(char::is_ascii_digit).count();
                let (fraction, tail) = rest.split_at(digits);
                let fraction = fraction.trim_end_matches('0');
                let dot = if fraction.is_empty() { "" } else { "." };
                format!("{head}{dot}{fraction}{tail}")
            }
            None => text,
        }
    }
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            let leaf = |m: &serde_json::Map<String, Value>| {
                m.len() == 2
                    && m.get("type").is_some_and(Value::is_string)
                    && m.contains_key("value")
            };
            if leaf(x) && leaf(y) {
                let kind = x["type"].as_str().unwrap_or("");
                if kind != y["type"].as_str().unwrap_or("") {
                    return false;
                }
                let (u, v) = (
                    x["value"].as_str().unwrap_or(""),
                    y["value"].as_str().unwrap_or(""),
                );
                if kind == "float" {
                    return match (u.parse::<f64>(), v.parse::<f64>()) {
                        (Ok(p), Ok(q)) => (p.is_nan() && q.is_nan()) || p.to_bits() == q.to_bits(),
                        _ => false,
                    };
                }
                return normal(kind, u) == normal(kind, v);
            }
            x.len() == y.len()
                && x.iter()
                    .all(|(k, v)| y.get(k).is_some_and(|w| same_toml_value(v, w)))
        }
        (Value::Array(x), Value::Array(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(v, w)| same_toml_value(v, w))
        }
        _ => a == b,
    }
}

#[test]
fn toml_passes_the_official_suite() {
    // T158 (stdlib §6, D107): the cases of `toml-test` for TOML 1.1, in
    // one program: every valid file is read into the value its JSON says
    // (`Toml.parse`), and every invalid file is an error.
    let dir = workdir("tomlsuite");
    let cases = dir.join("cases");
    let _ = std::fs::remove_dir_all(&cases);
    std::fs::create_dir_all(&cases).unwrap();
    let wanted: std::collections::HashSet<String> = toml_test_data::version("1.1.0")
        .map(|p| p.to_string_lossy().into_owned())
        .collect();
    let mut expected: std::collections::BTreeMap<String, Option<serde_json::Value>> =
        Default::default();
    let mut write = |name: &str, bytes: &[u8], want: Option<serde_json::Value>| {
        let file = cases.join(name.replace('/', "__"));
        std::fs::write(&file, bytes).unwrap();
        expected.insert(file.to_string_lossy().into_owned(), want);
    };
    for case in toml_test_data::valid() {
        let name = case.name().to_string_lossy().into_owned();
        if wanted.contains(&name) {
            let json = serde_json::from_slice(case.expected()).unwrap();
            write(&name, case.fixture(), Some(json));
        }
    }
    for case in toml_test_data::invalid() {
        let name = case.name().to_string_lossy().into_owned();
        if wanted.contains(&name) {
            write(&name, case.fixture(), None);
        }
    }
    let (valid, invalid) = (
        expected.values().filter(|w| w.is_some()).count(),
        expected.values().filter(|w| w.is_none()).count(),
    );
    assert!(
        valid > 200 && invalid > 400,
        "{valid} valid, {invalid} invalid"
    );
    let paths: Vec<String> = expected.keys().cloned().collect();
    let args: Vec<&str> = paths.iter().map(String::as_str).collect();
    let file = dir.join("tomlsuite.hex");
    std::fs::write(&file, include_str!("toml_cases.hex")).unwrap();
    let run = run_file(&dir, &file, &args);
    assert_eq!(run.status, 0, "{}", run.stderr);
    let mut got = std::collections::BTreeMap::new();
    for line in run.stdout.lines() {
        let (path, value) = line.split_once('\t').expect("a path, a tab, a value");
        got.insert(path.to_string(), value.to_string());
    }
    assert_eq!(got.len(), expected.len());
    let mut wrong = Vec::new();
    for (path, want) in &expected {
        let name = path.rsplit('/').next().unwrap_or(path);
        let result = &got[path];
        match want {
            None if result != "ERR" => wrong.push(format!("{name}: read, but invalid")),
            Some(_) if result == "ERR" => wrong.push(format!("{name}: refused, but valid")),
            Some(json) => {
                let value: serde_json::Value = serde_json::from_str(result).unwrap();
                if !same_toml_value(json, &value) {
                    wrong.push(format!("{name}: read as {result}, want {json}"));
                }
            }
            None => {}
        }
    }
    assert!(
        wrong.is_empty(),
        "{} of {} wrong:\n{}",
        wrong.len(),
        expected.len(),
        wrong.join("\n")
    );
    let _ = std::fs::remove_dir_all(&cases);
}

#[test]
fn toml_reads_every_example_manifest_as_the_compiler_does() {
    // T158 (D107): `Toml` and the compiler's own reader of `hex.toml`
    // agree on the name, the version, the dependencies and the modules of
    // each `hex.toml` of the examples and benchmarks.
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut manifests = Vec::new();
    for top in ["examples", "bench"] {
        let mut stack = vec![root.join(top)];
        while let Some(dir) = stack.pop() {
            for entry in std::fs::read_dir(&dir).unwrap().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    if path
                        .file_name()
                        .is_some_and(|n| n != "target" && n != "node_modules")
                    {
                        stack.push(path);
                    }
                } else if path.file_name().is_some_and(|n| n == "hex.toml") {
                    manifests.push(path.canonicalize().unwrap());
                }
            }
        }
    }
    manifests.sort();
    assert!(manifests.len() >= 8, "{manifests:?}");
    let dir = workdir("tomlmanifest");
    let file = dir.join("tomlmanifest.hex");
    std::fs::write(&file, include_str!("toml_manifest.hex")).unwrap();
    let args: Vec<String> = manifests
        .iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let run = run_file(&dir, &file, &args);
    assert_eq!(run.status, 0, "{}", run.stderr);
    let mut want = String::new();
    for path in &manifests {
        let text = std::fs::read_to_string(path).unwrap();
        let parsed = hex_types::manifest::parse(&text)
            .unwrap_or_else(|_| panic!("{} is not read by the compiler", path.display()));
        let keys: Vec<&str> = parsed.dependencies.iter().map(|d| d.key.as_str()).collect();
        let names: Vec<&str> = parsed.modules.iter().map(|m| m.name.as_str()).collect();
        want.push_str(&format!(
            "{}\t{}\t{}\t{}\t{}\n",
            path.display(),
            parsed.name,
            parsed.version,
            keys.join(","),
            names.join(",")
        ));
    }
    assert_eq!(run.stdout, want);
}

#[test]
fn toml_writes_and_reads_back() {
    // T158 (D107, D159): `stringify` keeps the order of keys, writes every
    // kind of value, and `parse` gives the value back; what is not a table
    // and a key twice are errors.
    let run = run(
        "tomlround",
        r#"let show = (r: result<string, Toml.stringifyError>): string =>
  switch r {
  | Ok(text) => text
  | Error(e) => `error: ${e}`
  }

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let moment = Toml.datetime("1979-05-27T07:32:00Z")?
  let doc = Toml.table([
    ("zebra", Toml.string("a \"quoted\"\nline")),
    ("count", Toml.int(-7)),
    ("ratio", Toml.float(0.5)),
    ("on", Toml.bool(true)),
    ("born", moment),
    ("tags", Toml.array(["x", "y"], Toml.string)),
    ("owner", Toml.table([("name", Toml.string("Tom")), ("deep", Toml.table([("k", Toml.int(1))]))])),
    ("apple", Toml.array([1, 2], x => Toml.table([("n", Toml.int(x))]))),
  ])
  let text = Toml.stringify(doc)?
  Console.log(text)
  let back = Toml.parse(text)?
  Console.log(`${Toml.stringify(back)? == text}`)
  Console.log(`${back->Toml.asTable->Option.map(pairs => pairs->Array.map(((k, _)) => k))}`)
  Console.log(show(Toml.stringify(Toml.int(1))))
  Console.log(show(Toml.stringify(Toml.table([("a", Toml.int(1)), ("a", Toml.int(2))]))))
  Console.log(`${Toml.float(0.0 / 0.0)} ${Toml.int(5)} ${Toml.string("s")}`)
  switch Toml.parse("a = 1\nb = \n") {
  | Error(e) => Console.log(Toml.message(e))
  | Ok(_) => Console.log("read")
  }
  Ok(())
}
"#,
        &[],
    );
    assert_eq!(run.status, 0, "{}", run.stderr);
    insta::assert_snapshot!(run.stdout);
}

#[test]
fn compress_like_node() {
    // T159 (stdlib §6, D107, D160): `Compress` reads what Node's `zlib`
    // writes, in every format and level, whole and in chunks of 7 bytes,
    // and fails where Node fails, with the same kind of error
    // (`tests/compress_cases.gen.js` wrote `tests/compress_cases.node`
    // with Node 24). What Hex compresses, whole and flushed in chunks,
    // reads back, and when `node` is installed, Node reads it too.
    let cases = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/compress_cases.node");
    let run = run(
        "compressnode",
        include_str!("compress_cases.hex"),
        &[cases.to_str().unwrap()],
    );
    assert_eq!(run.status, 0, "{}", run.stderr);
    let (packed, checked): (Vec<&str>, Vec<&str>) =
        run.stdout.lines().partition(|l| l.starts_with("hex\t"));
    // zlib refuses a back reference to before the start of the data;
    // miniz_oxide reads it as zeros, and raw deflate has no checksum to
    // catch it (D160).
    let known = "differs damaged deflateRaw:";
    for line in &checked {
        assert!(line.starts_with("ok ") || line.starts_with(known), "{line}");
    }
    assert_eq!(checked.len(), 111, "{}", run.stdout);
    assert_eq!(packed.len(), 75);
    let node = Command::new("node").arg("--version").output();
    if !node.is_ok_and(|o| o.status.success()) {
        eprintln!("compress_like_node: no `node`, so Node does not read Hex's output");
        return;
    }
    use std::io::Write;
    let mut check = Command::new("node")
        .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/compress_cases.gen.js"))
        .arg("--check")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let input: String = packed.iter().map(|l| format!("{}\n", &l[4..])).collect();
    check
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let output = check.wait_with_output().unwrap();
    let read = String::from_utf8_lossy(&output.stdout);
    assert_eq!(read.lines().count(), 75, "{read}");
    for line in read.lines() {
        assert!(line.starts_with("ok "), "{line}");
    }
}

/// Sends `request` and gives the answer's head and its body, unchunked,
/// with the chunks as they came.
fn answer_of(port: u16, request: &str) -> (String, Vec<u8>, Vec<Vec<u8>>) {
    use std::io::{Read, Write};
    let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(300)))
        .unwrap();
    stream.write_all(request.as_bytes()).unwrap();
    let mut got = Vec::new();
    loop {
        let mut buffer = [0u8; 65536];
        match stream.read(&mut buffer) {
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Ok(0) | Err(_) => break,
            Ok(n) => got.extend_from_slice(&buffer[..n]),
        }
    }
    let end = got.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
    let head: String = String::from_utf8_lossy(&got[..end])
        .split("\r\n")
        .filter(|l| !l.starts_with("date: "))
        .collect::<Vec<_>>()
        .join("\n");
    let mut rest = &got[end + 4..];
    if !head.contains("transfer-encoding: chunked") {
        return (head, rest.to_vec(), Vec::new());
    }
    let mut chunks = Vec::new();
    loop {
        let line = rest.windows(2).position(|w| w == b"\r\n").unwrap();
        let size = usize::from_str_radix(std::str::from_utf8(&rest[..line]).unwrap(), 16).unwrap();
        if size == 0 {
            break;
        }
        chunks.push(rest[line + 2..line + 2 + size].to_vec());
        rest = &rest[line + 4 + size..];
    }
    (head, chunks.concat(), chunks)
}

fn gunzipped(data: &[u8]) -> String {
    use std::io::Read;
    let mut out = String::new();
    flate2::read::GzDecoder::new(data)
        .read_to_string(&mut out)
        .unwrap();
    out
}

fn unbrotlied(data: &[u8]) -> String {
    use std::io::Read;
    let mut out = String::new();
    brotli::Decompressor::new(data, 4096)
        .read_to_string(&mut out)
        .unwrap();
    out
}

#[test]
fn http_serve_compresses_what_the_client_takes() {
    // T159 (stdlib §5, D160): `Http.serve(app, ~compress=true)` sends
    // text, JSON and pages in brotli or gzip, as `accept-encoding` ranks
    // them, with `vary`; a page streams, each part flushed so that the
    // first chunk already reads as the page's start. Small bodies, other
    // types, bodies already encoded and `no-transform` go as they are.
    use std::io::Write;
    let served = Served::start(
        "compressserve",
        r#"open Html

let rows = (n: int) =>
  html([], [body([], [ul([], Array.fromInitializer(n, i => li([class("row")], [text(`row ${i}`)])))])])

let big = "abcdefgh "->String.repeat(400)

pub let main = (args: array<string>): result<unit, Error.t> => {
  let port = args->Array.unsafeGet(0)->Int.parse->Option.getOr(0)
  let app =
    Http.router()
    ->Http.get("/page", _ => Ok(Http.html(rows(20000))))
    ->Http.get("/json", _ => Ok(Http.json(Json.string(big))))
    ->Http.get("/small", _ => Ok(Http.text("hi")))
    ->Http.get("/png", _ => {
      let res = Http.text(big)
      let mut headers = res.headers
      headers->Http.Headers.set("content-type", "image/png")
      Ok({...res, headers})
    })
    ->Http.get("/tagged", _ => {
      let res = Http.text(big)
      let mut headers = res.headers
      headers->Http.Headers.set("etag", "\"v1\"")
      Ok({...res, headers})
    })
    ->Http.get("/fixed", _ => {
      let res = Http.text(big)
      let mut headers = res.headers
      headers->Http.Headers.set("cache-control", "no-transform")
      Ok({...res, headers})
    })
    ->Http.get("/encoded", _ => {
      let res = Http.text(big)
      let mut headers = res.headers
      headers->Http.Headers.set("content-encoding", "zstd")
      Ok({...res, headers})
    })
  Http.serve(app, ~port, ~compress=true)?
  Ok()
}
"#,
    );
    let get = |path: &str, accept: &str| {
        let accept = if accept.is_empty() {
            String::new()
        } else {
            format!("accept-encoding: {accept}\r\n")
        };
        answer_of(
            served.port,
            &format!("GET {path} HTTP/1.1\r\nhost: x\r\n{accept}connection: close\r\n\r\n"),
        )
    };
    let big = "abcdefgh ".repeat(400);
    let json = format!("\"{big}\"");

    // A page, in brotli, chunk by chunk.
    let (head, body, chunks) = get("/page", "gzip, deflate, br");
    assert!(head.contains("content-encoding: br"), "{head}");
    assert!(head.contains("vary: Accept-Encoding"), "{head}");
    assert!(head.contains("transfer-encoding: chunked"), "{head}");
    let page = unbrotlied(&body);
    assert!(
        page.starts_with("<!DOCTYPE html><html><body><ul>"),
        "{}",
        &page[..80]
    );
    assert!(page.ends_with("row 19999</li></ul></body></html>"));
    assert!(
        body.len() * 10 < page.len(),
        "{} of {}",
        body.len(),
        page.len()
    );
    assert!(chunks.len() > 3, "{}", chunks.len());
    let mut first = Vec::new();
    brotli::DecompressorWriter::new(&mut first, 4096)
        .write_all(&chunks[0])
        .unwrap();
    assert!(String::from_utf8_lossy(&first).starts_with("<!DOCTYPE html>"));

    // The same page in gzip when the client ranks it higher.
    let (head, body, _) = get("/page", "br;q=0.5, gzip");
    assert!(head.contains("content-encoding: gzip"), "{head}");
    assert_eq!(gunzipped(&body), page);

    // JSON whole, with its length.
    let (head, body, _) = get("/json", "br");
    assert!(head.contains("content-encoding: br"), "{head}");
    assert!(
        head.contains(&format!("content-length: {}", body.len())),
        "{head}"
    );
    assert_eq!(unbrotlied(&body), json);
    let (head, body, _) = get("/json", "*");
    assert!(head.contains("content-encoding: br"), "{head}");
    assert_eq!(unbrotlied(&body), json);
    let (head, body, _) = get("/json", "gzip;q=1, br;q=0");
    assert!(head.contains("content-encoding: gzip"), "{head}");
    assert_eq!(gunzipped(&body), json);

    // Nothing the client takes: as it is, but still varying.
    for accept in ["", "identity", "deflate", "br;q=0, gzip;q=0", "*;q=0"] {
        let (head, body, _) = get("/json", accept);
        assert!(!head.contains("content-encoding"), "{accept}: {head}");
        assert!(head.contains("vary: Accept-Encoding"), "{accept}: {head}");
        assert_eq!(String::from_utf8(body).unwrap(), json);
    }

    // Small, not text, or not to be changed: never compressed, no vary.
    for path in ["/small", "/png", "/fixed", "/encoded"] {
        let (head, _, _) = get(path, "br, gzip");
        let zstd = path == "/encoded";
        assert_eq!(
            head.contains("content-encoding: zstd"),
            zstd,
            "{path}: {head}"
        );
        assert!(!head.contains("content-encoding: br"), "{path}: {head}");
        assert!(!head.contains("vary"), "{path}: {head}");
    }

    // A strong ETag becomes weak, as the bytes are not the ones it names.
    let (head, body, _) = get("/tagged", "gzip");
    assert!(head.contains("etag: W/\"v1\""), "{head}");
    assert_eq!(gunzipped(&body), big);
    let (head, _, _) = get("/tagged", "");
    assert!(head.contains("etag: \"v1\""), "{head}");

    // HEAD: the head of the compressed answer, with no body.
    let (head, body, _) = answer_of(
        served.port,
        "HEAD /json HTTP/1.1\r\nhost: x\r\naccept-encoding: gzip\r\nconnection: close\r\n\r\n",
    );
    assert!(head.contains("content-encoding: gzip"), "{head}");
    assert!(body.is_empty());

    let stopped = served.stop();
    assert_eq!(stopped.status, 0, "{}", stopped.stderr);
}

/// A server with one route, of `big` text, that serves with `serve` (the
/// rest of the call to `Http.serve`, after `~port`).
fn small_server(serve: &str) -> String {
    format!(
        r#"pub let main = (args: array<string>): result<unit, Error.t> => {{
  let port = args->Array.unsafeGet(0)->Int.parse->Option.getOr(0)
  let app = Http.router()->Http.get("/", _ => Ok(Http.text("abcdefgh "->String.repeat(400))))
  Http.serve(app, ~port{serve})?
  Ok()
}}
"#
    )
}

#[test]
fn http_serve_without_compress_is_plain() {
    // T233 (D160): `Http.serve` called without `~compress` is built with
    // `compress` as the constant `false` (the call's default), and answers
    // as before, whatever the client takes; `~compress=false` and `true`
    // are the instance that takes the argument.
    for (name, serve, packs) in [
        ("serveplain", "", false),
        ("servefalse", ", ~compress=false", false),
        ("servetrue", ", ~compress=true", true),
    ] {
        let served = Served::start(name, &small_server(serve));
        let (head, body, _) = answer_of(
            served.port,
            "GET / HTTP/1.1\r\nhost: x\r\naccept-encoding: br, gzip\r\nconnection: close\r\n\r\n",
        );
        assert_eq!(
            head.contains("content-encoding: br"),
            packs,
            "{name}: {head}"
        );
        assert_eq!(
            head.contains("vary: Accept-Encoding"),
            packs,
            "{name}: {head}"
        );
        if !packs {
            assert_eq!(body, "abcdefgh ".repeat(400).into_bytes(), "{name}");
        }
        let stopped = served.stop();
        assert_eq!(stopped.status, 0, "{}", stopped.stderr);
    }
}

#[test]
#[cfg(feature = "llvm")]
fn a_server_without_compress_has_no_encoders() {
    // T233 (D160): the `--release` binary of a server that leaves out
    // `~compress` does not hold the brotli and deflate encoders, which
    // the runtime links for the one that gives it (T159 made every
    // server larger by about 1.2 MB on macOS arm64).
    if release() {
        return;
    }
    runtime();
    let size = |name: &str, serve: &str| {
        let dir = workdir(name);
        let file = dir.join(format!("{name}.hex"));
        std::fs::write(&file, small_server(serve)).unwrap();
        let built = Command::new(env!("CARGO_BIN_EXE_hex"))
            .args(["build", "--release"])
            .arg(&file)
            .current_dir(&dir)
            .output()
            .unwrap();
        let (_, stderr) = text(&built);
        assert!(built.status.success(), "{name}: {stderr}");
        let size = std::fs::metadata(dir.join(name)).unwrap().len();
        let _ = std::fs::remove_dir_all(&dir);
        size
    };
    let without = size("sizeplain", "");
    let with = size("sizepacking", ", ~compress=true");
    eprintln!("server without ~compress: {without} bytes, with: {with}");
    assert!(without + 800_000 < with, "{without} against {with}");
}

/// The paths of `Http.prerender`, each in memory (`Fs.withMemory`).
const PRERENDER_PATHS: &str = r#"let app = Http.router()
  ->Http.get("/", _ => Ok(Http.text("home")))
  ->Http.get("/about", _ => Ok(Http.text("about")))
  ->Http.get("/docs/:name", req => Ok(Http.text(`doc ${Http.param(req, "name")}`)))
  ->Http.get("/v1.2", _ => Ok(Http.text("ver")))
  ->Http.get("/feed.xml", _ => Ok(Http.text("<feed/>")))
  ->Http.get("/old", _ => Ok(Http.text("", ~status=301)))
  ->Http.get("/boom", _ => Ok(Http.text("x", ~status=500)))
  ->Http.post("/form", _ => Ok(Http.text("posted")))

let build = (paths: array<string>, files: Map.t<string, string>) => {
  let (res, after) = Fs.withMemory(files, () => Http.prerender(app, ~paths, ~outDir="dist"))
  Console.log(res)
  Console.log(Map.keys(after))
  switch res {
  | Error(e) => Console.log(`${e}`)
  | Ok(_) => ()
  }
}

pub let main = (_a: array<string>): result<unit, Error.t> => {
  build(["/", "/about", "/docs/a%20b", "/feed.xml", "/v1.2"], Map.make())
  build(["/", "/about", "/about/"], Map.make())
  build(["/about", "/about/index.html"], Map.make())
  build(["/old"], Map.make())
  build(["/boom"], Map.make())
  build(["/form"], Map.make())
  build(["about"], Map.make())
  build(["/a?x=1"], Map.make())
  build(["/a//b"], Map.make())
  build(["/a/../b"], Map.make())
  build(["/docs/%2e%2e"], Map.make())
  build(["/docs/a%2Fb"], Map.make())
  build(["/docs/%zz"], Map.make())
  build([], Map.make())
  build(["/about"], Map.fromEntries([("dist", "a file")]))
  build(["/", "/gone", "/about"], Map.make())
  Ok()
}"#;

#[test]
fn prerender_paths_and_errors() {
    // T205 (stdlib §5, D123, D164): `Http.prerender` writes what the
    // router answers. `/` is `index.html`, a name is a folder with one,
    // and a name with an extension stays; a path is cut at its slashes
    // and each name is decoded, as a static host looks for it. A status
    // other than 200 names the path and what to change, the paths that
    // cannot be file names are refused before the router is asked, and
    // two paths for one file, or a folder that cannot be made, are
    // errors that name the path.
    let run = run("prerender_paths", PRERENDER_PATHS, &[]);
    assert_eq!(run.stderr, "", "{}", run.stderr);
    assert_eq!(run.status, 0);
    insta::assert_snapshot!(run.stdout);
}

/// Every file under `dir`, with its text, in the order of its path.
fn tree_text(dir: &Path) -> String {
    fn walk(dir: &Path, root: &Path, out: &mut Vec<(String, String)>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(&path, root, out);
            } else {
                let name = path
                    .strip_prefix(root)
                    .unwrap()
                    .to_str()
                    .unwrap()
                    .to_string();
                out.push((name, std::fs::read_to_string(&path).unwrap()));
            }
        }
    }
    let mut files = Vec::new();
    walk(dir, dir, &mut files);
    files.sort();
    files
        .iter()
        .map(|(name, text)| format!("== {name}\n{}\n", text.trim_end()))
        .collect()
}

#[test]
fn site_example_builds_and_serves() {
    // T205: `examples/site` as written. The same router serves and
    // builds, chosen by `--build`: the files of `dist/` are the ones the
    // server answers for the same paths (the pages, the feed and
    // `public/`), a post with a slug nobody listed is a 404 in both, and
    // `hex test` runs its tests (the build and a failing route in memory).
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/site");
    let dir = workdir("site_example");
    copy_tree(&source, &dir);
    let _ = std::fs::remove_file(dir.join("site"));
    let built = build_command().current_dir(&dir).output().unwrap();
    assert!(built.status.success(), "{}", text(&built).1);

    let ran = Command::new(dir.join("site"))
        .args(["--build", "--out-dir", "www"])
        .env("HEX_LEAK_CHECK", "1")
        .current_dir(&dir)
        .output()
        .unwrap();
    let (stdout, stderr) = text(&ran);
    assert_eq!(stderr, "");
    assert_eq!(stdout, "wrote www/\n");
    assert!(ran.status.success());
    let tree = tree_text(&dir.join("www"));
    insta::assert_snapshot!(tree);

    // A second build over the first changes nothing.
    let again = Command::new(dir.join("site"))
        .args(["--build", "--out-dir", "www"])
        .current_dir(&dir)
        .output()
        .unwrap();
    assert!(again.status.success());
    assert_eq!(tree_text(&dir.join("www")), tree);

    // The server answers the same: each file of the build is what the
    // server sends for its address.
    let port = free_port();
    let child = Command::new(dir.join("site"))
        .args(["--port", &port.to_string()])
        .env("HEX_LEAK_CHECK", "1")
        .current_dir(&dir)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let served = Served::wait(child, port, workdir("site_served"));
    let get = |path: &str| {
        let (head, body, _) = answer_of(
            port,
            &format!("GET {path} HTTP/1.1\r\nhost: x\r\nconnection: close\r\n\r\n"),
        );
        (head, String::from_utf8(body).unwrap())
    };
    for (path, file) in [
        ("/", "index.html"),
        ("/about", "about/index.html"),
        ("/posts", "posts/index.html"),
        ("/posts/one-router", "posts/one-router/index.html"),
        ("/feed.xml", "feed.xml"),
        ("/style.css", "style.css"),
    ] {
        let (head, body) = get(path);
        assert!(head.starts_with("HTTP/1.1 200"), "{path}: {head}");
        let written = std::fs::read_to_string(dir.join("www").join(file)).unwrap();
        assert_eq!(body, written, "{path}");
    }
    let (head, _) = get("/posts/none");
    assert!(head.starts_with("HTTP/1.1 404"), "{head}");
    let (head, _) = get("/..%2fhex.toml");
    assert!(head.starts_with("HTTP/1.1 404"), "{head}");
    let stopped = served.stop();
    assert_eq!(stopped.status, 0, "{}", stopped.stderr);
    assert_eq!(stopped.stderr, "");

    let tested = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("test")
        .current_dir(&dir)
        .output()
        .unwrap();
    let (stdout, stderr) = text(&tested);
    assert!(tested.status.success(), "{stdout}{stderr}");
    assert!(stdout.contains("4 tests"), "{stdout}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_table_with_a_date_needs_only_its_derive() {
    // T179 (D102, D153): a record with a `Date.t` that writes only
    // `@deriving(Query.Table)` gets the value of its table, also through
    // the trait from generic code and from another module, and the type
    // of a row to insert, without `@deriving(Sql)`.
    let run = run(
        "tablederive",
        r##"type status = Active | Deleted

@deriving(Query.Table)
@name("users")
type user = {
  @primary @uuid id: string,
  @Query.Table.unique email: string,
  @default(Active) status: status,
  joinedAt: Date.t,
}

@deriving(Query.Table)
@name("visits")
type t = {@primary id: int, @references(user) owner: string, seen?: Date.t}

let tableOf = (): Query.table<'a> where 'a: Query.Table => Query.Table.table()

pub let main = (_args: array<string>): result<unit, string> => {
  Console.log(users)
  let same: Query.table<user> = tableOf()
  Console.log(same == users)
  Console.log(visits)
  let row: userInsert = {email: "ana@example.com", joinedAt: Date.fromTime(0)}
  Console.log(`${row.email} ${row.id} ${row.status}`)
  let other: insert = {id: 1, owner: "u"}
  Console.log(other.seen)
  Ok()
}
"##,
        &[],
    );
    assert_eq!(run.stderr, "");
    assert_eq!(run.status, 0);
    assert_eq!(
        run.stdout,
        "{queryNumber: 0, queryArgs: [], queryInner: []}\ntrue\n\
         {queryNumber: 1, queryArgs: [], queryInner: []}\n\
         ana@example.com None None\nNone\n"
    );
}

/// A database that prints each statement it is given and has no rows,
/// for any dialect: what `Query` sends, without a server.
const PRINTING_DATABASE: &str = r#"let printing = (dialect: string): Sql.t<'d> => {
  dialect,
  execute: (sql, args, _) => {
    Console.log(`${dialect}: ${sql} ${args}`)
    Ok({columns: [], rows: [], rowsAffected: 0, lastInsertRowid: None})
  },
  executeMultiple: _ => Ok(),
  begin: () => Error(Sql.Connection("no")),
  close: () => (),
}
"#;

#[test]
fn queries_are_written_for_the_dialect_of_the_database() {
    // T180 (D140 point 5): the first experiment of the plan. One query,
    // run on a `Postgres.t`, a `Sqlite.t` and through a function generic
    // in the database, is written in the dialect of each when the program
    // is built; also when it is built again from the cache (D69), where a
    // changed lambda gives its new SQL.
    let dir = workdir("querydialects");
    let program = |filter: &str| {
        format!(
            "@deriving(Query.Table)\n@name(\"users\")\ntype user = {{@primary id: int, name: string, age: int}}\n\
             {PRINTING_DATABASE}\n\
             let adults = (minAge: int) => users->Query.filter({filter})\n\
             let run = (db: Sql.t<'d>): result<unit, Sql.sqlError> => {{\n  \
               let rows = db->Query.all(adults(18))?\n  Console.log(Array.length(rows))\n  Ok()\n}}\n\
             pub let main = (_args: array<string>): result<unit, Sql.sqlError> => {{\n  \
               let pg: Postgres.t = printing(\"postgres\")\n  \
               let lite: Sqlite.t = printing(\"sqlite\")\n  \
               let _ = pg->Query.first(adults(21))?\n  \
               let _ = lite->Query.all(adults(21))?\n  \
               run(pg)?\n  run(lite)\n}}\n"
        )
    };
    std::fs::write(dir.join("app.hex"), program("u => u.age >= minAge")).unwrap();
    let columns = "select \"id\", \"name\", \"age\" from \"users\"";
    assert_eq!(
        build_and_run(&dir, "app.hex"),
        format!(
            "postgres: {columns} where \"age\" >= $1::bigint limit 1 [Int(21)]\n\
             sqlite: {columns} where \"age\" >= ?1 [Int(21)]\n\
             postgres: {columns} where \"age\" >= $1::bigint [Int(18)]\n0\n\
             sqlite: {columns} where \"age\" >= ?1 [Int(18)]\n0\n"
        )
    );
    if release() {
        let _ = std::fs::remove_dir_all(&dir);
        return;
    }
    assert!(dir.join("target/cache/app").is_file());
    let first = std::fs::read(dir.join("app")).unwrap();
    std::fs::write(dir.join("app.hex"), program("u => u.name != \"x\"")).unwrap();
    let changed = build_and_run(&dir, "app.hex");
    assert!(
        changed.starts_with(&format!(
            "postgres: {columns} where \"name\" <> 'x' limit 1 []\n"
        )),
        "{changed}"
    );
    // A literal of the same length: the same code, other text.
    std::fs::write(dir.join("app.hex"), program("u => u.name != \"y\"")).unwrap();
    let changed = build_and_run(&dir, "app.hex");
    assert!(
        changed.contains(
            "sqlite: select \"id\", \"name\", \"age\" from \"users\" where \"name\" <> 'y' []"
        ),
        "{changed}"
    );
    std::fs::write(dir.join("app.hex"), program("u => u.age >= minAge")).unwrap();
    build_and_run(&dir, "app.hex");
    assert_eq!(std::fs::read(dir.join("app")).unwrap(), first);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_query_needs_a_database_with_a_dialect() {
    // T180, T182 (D140 point 5): `Query.all`, `first` and `run` on a
    // database whose driver the compiler knows no dialect for is an error
    // where it runs, also through a function generic in the database and
    // for a query that writes.
    let dir = workdir("querynodialect");
    let file = dir.join("app.hex");
    std::fs::write(
        &file,
        format!(
            "@deriving(Query.Table)\ntype item = {{@primary id: int, name: string}}\n\
             type mine = Mine\n{PRINTING_DATABASE}\n\
             let save = (db: Sql.t<'d>, name: string) =>\n  \
               db->Query.run(Query.insert(item, {{id: 1, name}}))\n\
             pub let main = (_args: array<string>): result<unit, Sql.sqlError> => {{\n  \
               let db: Sql.t<mine> = printing(\"mine\")\n  \
               let _ = db->Query.all(item)?\n  \
               let _ = db->Query.first(item->Query.filter(i => i.id > 1)->Query.delete)?\n  \
               let _ = save(db, \"a\")?\n  \
               let lite: Sqlite.t = printing(\"sqlite\")\n  \
               let _ = save(lite, \"b\")?\n  Ok()\n}}\n"
        ),
    )
    .unwrap();
    let built = hex_build(&dir, &file);
    let (_, stderr) = text(&built);
    assert!(!built.status.success());
    insta::assert_snapshot!(stderr.replace(&dir.display().to_string(), "<dir>"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn queries_write_rows() {
    // T182 (D102, D181): the rows of `query_cases/crud.hex`, written and
    // read on SQLite: what the database fills in, `insert`, `update` and
    // `delete` with `Query.all`, `first` and `run`, in transactions, a
    // `Date.t`, the errors a database gives, and foreign keys, which
    // `Sqlite.connect` turns on (`Cascade` and `SetNull`).
    // `scripts/postgres.sh` runs the same on PostgreSQL and SQLite in one
    // program (`postgres_and_sqlite_write_the_same_rows` in `package.rs`).
    let dir = workdir("querycrud");
    std::fs::write(dir.join("crud.hex"), include_str!("query_cases/crud.hex")).unwrap();
    std::fs::write(
        dir.join("app.hex"),
        "pub let main = (_args: array<string>): result<unit, Sql.sqlError> => {\n  \
           let db = Sqlite.connect(\"sqlite::memory:\")?\n  \
           for line in Crud.crud(db)? { Console.log(line) }\n  Ok()\n}\n",
    )
    .unwrap();
    assert_eq!(
        build_and_run(&dir, "app.hex"),
        include_str!("query_cases/crud.expected")
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn queries_write_limited_rows() {
    // T240 (D182 (b)): the rows of `query_cases/limited.hex` on SQLite:
    // `update` and `delete` after `sortBy`, `take` and `skip`, written by
    // primary key in a select, in Hex's order (`None` first, strings by
    // bytes), with a filter before and after `take`, `Query.run` and a
    // transaction. `scripts/postgres.sh` runs the same on PostgreSQL and
    // SQLite in one program (`postgres_and_sqlite_write_the_same_limited_rows`).
    let dir = workdir("querylimited");
    std::fs::write(
        dir.join("limited.hex"),
        include_str!("query_cases/limited.hex"),
    )
    .unwrap();
    std::fs::write(
        dir.join("app.hex"),
        "pub let main = (_args: array<string>): result<unit, Sql.sqlError> => {\n  \
           let db = Sqlite.connect(\"sqlite::memory:\")?\n  \
           for line in Limited.limited(db)? { Console.log(line) }\n  Ok()\n}\n",
    )
    .unwrap();
    assert_eq!(
        build_and_run(&dir, "app.hex"),
        include_str!("query_cases/limited.expected")
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn queries_write_rows_by_other_keys() {
    // T241 (D184 (b), D185): the rows of `query_cases/keys.hex` on SQLite:
    // tables without a primary key, created by the DDL `Query.Table`
    // writes with indexes and a unique key over three columns, whose rows
    // are updated and deleted after `sortBy`, `take` and `skip` by a
    // required `@unique` field and by that key. `scripts/postgres.sh` runs
    // the same on PostgreSQL and SQLite in one program
    // (`postgres_and_sqlite_write_the_same_rows_by_other_keys`).
    let dir = workdir("querykeys");
    std::fs::write(dir.join("keys.hex"), include_str!("query_cases/keys.hex")).unwrap();
    std::fs::write(
        dir.join("app.hex"),
        "pub let main = (_args: array<string>): result<unit, Sql.sqlError> => {\n  \
           let db = Sqlite.connect(\"sqlite::memory:\")?\n  \
           for line in Keys.keys(db)? { Console.log(line) }\n  Ok()\n}\n",
    )
    .unwrap();
    assert_eq!(
        build_and_run(&dir, "app.hex"),
        include_str!("query_cases/keys.expected")
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn queries_join_and_are_built_while_running() {
    // T181 (D102): the rows of `query_cases/joins.hex` on SQLite:
    // `Query.find` in `Query.map` as `inner join` and `left join`, also on
    // the same table and by a unique column, and queries built from query
    // values by `if` and `switch`, put together when they run. A database
    // that counts its statements shows one for each query, whatever its
    // rows (no N+1). `scripts/postgres.sh` runs the same on PostgreSQL and
    // SQLite in one program (`postgres_and_sqlite_join_the_same_rows`).
    let dir = workdir("queryjoins");
    std::fs::write(dir.join("joins.hex"), include_str!("query_cases/joins.hex")).unwrap();
    std::fs::write(
        dir.join("app.hex"),
        "pub let main = (_args: array<string>): result<unit, Sql.sqlError> => {\n  \
           let db = Sqlite.connect(\"sqlite::memory:\")?\n  \
           for line in Joins.joins(db)? { Console.log(line) }\n  Ok()\n}\n",
    )
    .unwrap();
    assert_eq!(
        build_and_run(&dir, "app.hex"),
        include_str!("query_cases/joins.expected")
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn queries_give_what_arrays_give() {
    // T180 (D102): the queries of `query_cases/people.hex`, run by SQLite
    // and by `Array` on random rows (`-fuzz`, T138), give the same: filters
    // with options, variants and strings (`like` characters among them),
    // sorts, `take` and `skip` before a filter, `map`, `count`, `exists`
    // and `Query.first`. `scripts/postgres.sh` runs them on PostgreSQL.
    let dir = workdir("queryfuzz");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(
        dir.join("hex.toml"),
        "[package]\nname = \"queries\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n",
    )
    .unwrap();
    for (name, text) in [
        ("main.hex", include_str!("query_cases/main.hex")),
        ("people.hex", include_str!("query_cases/people.hex")),
        (
            "people.test.hex",
            include_str!("query_cases/people.test.hex"),
        ),
    ] {
        std::fs::write(dir.join("src").join(name), text).unwrap();
    }
    let fuzzed = hex_test_in(&dir, &["-fuzz", "Queries", "-fuzztime", "1000x"]);
    assert_eq!(
        fuzzed.stdout, "fuzzQueries  1000 runs, no failure\nok    queries  1 test  <t>\n",
        "{}",
        fuzzed.stderr
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A Markdown document with every case of `Markdown.block` and
/// `Markdown.inline` (DOC3).
const MARKDOWN_EVERY_CASE: &str = r##"Setext heading
==============

## ATX *heading* with `code`

A paragraph with *emphasis*, **strong**, ~~struck~~ and ~struck~, `` a `code` span ``,
a [link](https://hex.sh "Hex"), a [reference][hex], an ![image *alt*](cat.png 'Cat'),
autolinks <https://hex.sh> and <ana@hex.sh>, a bare https://hex.sh, a footnote[^note],
<span class="x">inline HTML</span>, entities &amp; &copy; &#35; and escapes \* \_ \`.  
After two spaces\
and a backslash.

> A quote
>
> > nested

- tight
- [ ] open task
- [x] done task
  - nested

3. loose
   and long

4. list

```hex ignore
let a = 1
```

    indented code

| left | center | right | none |
|:-----|:------:|------:|------|
| a | **b** | c | d |
| short |
| one | two | three | four | five |

[^note]: The footnote, with *emphasis*.

<div>
an HTML block
</div>

***

[hex]: https://hex.sh "Hex site"
"##;

#[test]
fn markdown_parses_every_kind_of_block_and_inline() {
    // DOC3 (stdlib §6, D192, D212): each case of `Markdown.t` from one
    // document: setext and ATX headings, tight and loose lists, task
    // items, a table with each alignment and rows padded and cut to the
    // header, a footnote, raw HTML, soft and hard breaks, autolinks,
    // entities and escapes. No leak, with Cranelift and with LLVM.
    let dir = workdir("mdcases");
    std::fs::write(dir.join("doc.md"), MARKDOWN_EVERY_CASE).unwrap();
    let file = dir.join("mdcases.hex");
    std::fs::write(
        &file,
        r#"pub let main = (args: array<string>): result<unit, Error.t> => {
  let doc = Markdown.parse(Fs.readText(args->Array.unsafeGet(0))?)
  for block in doc {
    Console.log(`${block}`)
  }
  Ok(())
}
"#,
    )
    .unwrap();
    let doc = dir.join("doc.md").to_string_lossy().into_owned();
    let run = run_file(&dir, &file, &[&doc]);
    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(run.stderr, "");
    for case in [
        "Paragraph(",
        "Heading(",
        "BlockQuote(",
        "List(",
        "CodeBlock(",
        "Table(",
        "FootnoteDefinition(",
        "HtmlBlock(",
        "Rule",
        "Text(",
        "Code(",
        "Emphasis(",
        "Strong(",
        "Strikethrough(",
        "Link(",
        "Image(",
        "FootnoteReference(",
        "InlineHtml(",
        "SoftBreak",
        "HardBreak",
        "Some(Left)",
        "Some(Center)",
        "Some(Right)",
        "checked: Some(true)",
        "checked: Some(false)",
        "tight: true",
        "tight: false",
        "start: Some(3)",
    ] {
        assert!(run.stdout.contains(case), "{case} in\n{}", run.stdout);
    }
    insta::assert_snapshot!(run.stdout);
}

/// Headings, tables and code blocks of a Markdown file, counted line by
/// line without a parser: an ATX heading (`#` to `######`), a delimiter
/// row of a table, and an opening fence; nothing inside a fence counts.
fn markdown_counts(text: &str) -> (usize, usize, usize) {
    let (mut headings, mut tables, mut fences) = (0, 0, 0);
    let mut fence: Option<String> = None;
    for line in text.lines() {
        let trimmed = line.trim_start();
        let run: String = trimmed
            .chars()
            .take_while(|&c| c == '`' || c == '~')
            .collect();
        if let Some(open) = &fence {
            if run.len() >= open.len() && run.starts_with(&open[..1]) && trimmed == run {
                fence = None;
            }
            continue;
        }
        if run.len() >= 3 && run.chars().all(|c| c == run.chars().next().unwrap()) {
            fence = Some(run);
            fences += 1;
        } else if line.starts_with('#') {
            let hashes = line.chars().take_while(|&c| c == '#').count();
            if hashes <= 6 && line[hashes..].starts_with(' ') {
                headings += 1;
            }
        } else if trimmed.starts_with('|')
            && trimmed.contains("---")
            && trimmed.chars().all(|c| matches!(c, '|' | '-' | ':' | ' '))
        {
            tables += 1;
        }
    }
    (headings, tables, fences)
}

#[test]
fn markdown_reads_the_spec_files() {
    // DOC3: each file of `docs/spec` has as many headings, tables and
    // code blocks in `Markdown.t` (at any depth) as a count of its lines
    // finds; a `#` inside a code block is no heading.
    let spec = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/spec");
    let mut files: Vec<PathBuf> = std::fs::read_dir(&spec)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "md"))
        .collect();
    files.sort();
    assert!(files.len() >= 3, "{files:?}");
    let mut want = String::new();
    for path in &files {
        let (h, t, c) = markdown_counts(&std::fs::read_to_string(path).unwrap());
        assert!(h > 0, "{}", path.display());
        want.push_str(&format!("{h} {t} {c}\n"));
    }
    let names: Vec<String> = files
        .iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect();
    let args: Vec<&str> = names.iter().map(String::as_str).collect();
    let run = run(
        "mdspec",
        r#"type counts = {headings: int, tables: int, code: int}

let rec count = (blocks: array<Markdown.block>, n: counts): counts => {
  let mut c = n
  for b in blocks {
    c = switch b {
    | Markdown.Heading(_) => {...c, headings: c.headings + 1}
    | Markdown.Table(_) => {...c, tables: c.tables + 1}
    | Markdown.CodeBlock(_) => {...c, code: c.code + 1}
    | Markdown.BlockQuote(inner) => count(inner, c)
    | Markdown.FootnoteDefinition({children}) => count(children, c)
    | Markdown.List({items}) => {
        let mut d = c
        for item in items { d = count(item.children, d) }
        d
      }
    | _ => c
    }
  }
  c
}

pub let main = (args: array<string>): result<unit, Error.t> => {
  for path in args {
    let doc = Markdown.parse(Fs.readText(path)?)
    let c = count(doc, {headings: 0, tables: 0, code: 0})
    Console.log(`${c.headings} ${c.tables} ${c.code}`)
  }
  Ok(())
}
"#,
        &args,
    );
    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(run.stdout, want);
}

#[test]
fn markdown_reads_empty_long_and_deep_text() {
    // DOC3: an empty text is no block; a long one (some 3 MB) and one
    // nested 100,000 deep (quotes, emphasis, links, brackets) or 3,000
    // deep (lists) are read without a stack overflow, a panic or a leak,
    // on a task's stack of 1 MB.
    let run = run(
        "mddeep",
        r#"let quoteDepth = (doc: Markdown.t): int => {
  let mut n = 0
  let mut level = doc
  let mut going = true
  while going {
    switch level->Array.at(0) {
    | Some(Markdown.BlockQuote(inner)) => {
        n = n + 1
        level = inner
      }
    | _ => going = false
    }
  }
  n
}

let listDepth = (doc: Markdown.t): int => {
  let mut n = 0
  let mut level = doc
  let mut going = true
  while going {
    switch level->Array.at(0) {
    | Some(Markdown.List({items})) =>
      switch items->Array.at(0) {
      | Some(item) => {
          n = n + 1
          level = item.children->Array.slice(1, Array.length(item.children))
        }
      | None => going = false
      }
    | _ => going = false
    }
  }
  n
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(`${Markdown.parse("") == []} ${Markdown.parse("\n \n") == []}`)
  let line = "Some *text* with a [link](x) and `code`.\n\n"
  let long = Markdown.parse(String.repeat(line, 70000))
  Console.log(`${Array.length(long)}`)
  let deep = 100000
  let quotes = Markdown.parse(`${String.repeat(">", deep)} x`)
  Console.log(`${quoteDepth(quotes)}`)
  let stars = String.repeat("*", deep)
  Console.log(`${Array.length(Markdown.parse(`${stars}x${stars}`))}`)
  let links = `${String.repeat("[", deep)}x${String.repeat("](y)", deep)}`
  Console.log(`${Array.length(Markdown.parse(links))}`)
  Console.log(`${Array.length(Markdown.parse(String.repeat("[", deep)))}`)
  let mut lines = []
  let mut i = 0
  while i < 3000 {
    lines->Array.push(`${String.repeat(" ", i * 2)}- x\n`)
    i = i + 1
  }
  Console.log(`${listDepth(Markdown.parse(lines->Array.join("")))}`)
  Ok(())
}
"#,
        &[],
    );
    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(run.stdout, "true true\n70000\n100000\n1\n1\n1\n3000\n");
}

#[test]
fn markdown_slugs_and_heading_ids() {
    // DOC3 (stdlib §6, D192 (c), D212 (g)): `Markdown.slug` as GitHub's
    // `github-slugger`, and heading ids unique within one text, the
    // `-1`, `-2` skipping an id already taken.
    let run = run(
        "mdslug",
        r##"let rec idsIn = (blocks: array<Markdown.block>): array<string> =>
  blocks->Array.flatMap(b =>
    switch b {
    | Markdown.Heading({id}) => [id]
    | Markdown.BlockQuote(inner) => idsIn(inner)
    | Markdown.FootnoteDefinition({children}) => idsIn(children)
    | Markdown.List({items}) => items->Array.flatMap(i => idsIn(i.children))
    | _ => []
    })

let ids = (text: string): array<string> => idsIn(Markdown.parse(text))

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(Markdown.slug("6. Data, security and tooling"))
  Console.log(Markdown.slug("Hello, World!"))
  Console.log(Markdown.slug("  Two  spaces  "))
  Console.log(Markdown.slug("Ünïcode Ω and émoji 🎉 stay_or-go"))
  Console.log(Markdown.slug(""))
  let twins = "# Intro\n## Intro\n### Intro-1\n# Intro\n# `Markdown.t` *type*\n# ![Logo](x.png)\nSetext\n---\n"
  Console.log(`${ids(twins)}`)
  let nested = "# a\n> # a\n- # a\n\n[^n]: # a\n\nx[^n]\n"
  Console.log(`${ids(nested)}`)
  Ok(())
}
"##,
        &[],
    );
    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(
        run.stdout,
        "6-data-security-and-tooling\nhello-world\n--two--spaces--\n\
         ünïcode-ω-and-émoji--stay_or-go\n\n\
         [\"intro\", \"intro-1\", \"intro-1-1\", \"intro-2\", \"markdownt-type\", \"logo\", \"setext\"]\n\
         [\"a\", \"a-1\", \"a-2\", \"a-3\"]\n"
    );
}

#[test]
fn markdown_is_left_out_of_programs_that_do_not_name_it() {
    // DOC3 (D192 point 2): `pulldown-cmark` is in the runtime, but a
    // program that does not call `Markdown` does not carry it; its table
    // of entities marks where it is.
    let marker = b"CounterClockwiseContourIntegral";
    let holds = |bytes: &[u8]| bytes.windows(marker.len()).any(|w| w == marker);
    let built = |name: &str, source: &str| {
        let dir = workdir(name);
        let file = dir.join(format!("{name}.hex"));
        std::fs::write(&file, source).unwrap();
        let out = hex_build(&dir, &file);
        assert!(out.status.success(), "{}", text(&out).1);
        let bytes = std::fs::read(dir.join(name)).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        bytes
    };
    let without = built(
        "mdwithout",
        "pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
         Console.log(\"hi\")\n  Ok(())\n}\n",
    );
    let with = built(
        "mdwith",
        "pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
         Console.log(`${Markdown.parse(\"hi\")}`)\n  Ok(())\n}\n",
    );
    assert!(!holds(&without), "{} bytes", without.len());
    assert!(holds(&with), "{} bytes", with.len());
}

#[test]
fn static_files_in_http_test() {
    // T216 (stdlib §5, D222, D223, D224): `Http.static` under
    // `Fs.withMemory` (time of change 0, so the tags and dates are fixed):
    // the headers of an answer, `If-None-Match` and `If-Modified-Since`
    // (the tag first), one range of each form, several ranges, a range
    // past the end, `If-Range`, the compressed file chosen by
    // `Accept-Encoding`, a folder's `index.html`, the paths that are
    // never served (they go on to the routes), prefixes, and a file over
    // 1 MB, which is a stream with its length known. And `Mime`.
    let run = run(
        "staticmem",
        r##"let show = (res: Http.response): string => {
  let heads = Http.Headers.entries(res.headers)->Array.map(((n, v)) => `${n}: ${v}`)->Array.join(" | ")
  let body = Http.Response.text(res)
  `${res.status} ${heads} => ${body}`
}

let headersOf = (pairs: array<(string, string)>) => pairs

let get = (app: Http.router<string>, path: string, headers: array<(string, string)>): Http.response =>
  Http.test(app, Http.Request.get(path, ~headers=headers))

let tagOf = (res: Http.response): string => Http.Headers.get(res.headers, "etag")->Option.getOr("")

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let big = String.repeat("0123456789", 150000)
  let files = Map.fromEntries([
    ("public/index.html", "<p>home</p>"),
    ("public/hello.txt", "hello world"),
    ("public/data.bin", "0123456789"),
    ("public/app.js", "console.log(1)"),
    ("public/app.js.br", "BROTLI"),
    ("public/app.js.gz", "GZIP"),
    ("public/only.css", "a{}"),
    ("public/only.css.gz", "GZ"),
    ("public/.env", "SECRET"),
    ("public/docs/index.html", "<p>docs</p>"),
    ("public/sub/page.html", "<p>page</p>"),
    ("public/no-ext", "x"),
    ("public/big.bin", big),
    ("public/empty.txt", ""),
    ("secret.txt", "outside"),
  ])
  let app = Http.router()
    ->Http.static("public")
    ->Http.get("/:name", req => Ok(Http.text(`route ${Http.param(req, "name")}`)))
    ->Http.post("/hello.txt", _ => Ok(Http.text("posted")))
  let (_, _) = Fs.withMemory(files, () => {
    let say = (label: string, res: Http.response) => Console.log(`${label}: ${show(res)}`)
    let hello = get(app, "/hello.txt", [])
    say("hello", hello)
    let tag = tagOf(hello)
    say("none-match hit", get(app, "/hello.txt", [("If-None-Match", tag)]))
    say("none-match list", get(app, "/hello.txt", [("If-None-Match", `"x", W/${tag}`)]))
    say("none-match star", get(app, "/hello.txt", [("If-None-Match", "*")]))
    say("none-match miss", get(app, "/hello.txt", [("If-None-Match", "\"zzz\"")]))
    say("since equal", get(app, "/hello.txt", [("If-Modified-Since", "Thu, 01 Jan 1970 00:00:00 GMT")]))
    say("since later", get(app, "/hello.txt", [("If-Modified-Since", "Fri, 02 Jan 1970 00:00:00 GMT")]))
    say("since earlier", get(app, "/hello.txt", [("If-Modified-Since", "Wed, 31 Dec 1969 23:59:59 GMT")]))
    say("since garbage", get(app, "/hello.txt", [("If-Modified-Since", "yesterday")]))
    say("tag wins over date", get(app, "/hello.txt", [("If-None-Match", "\"zzz\""), ("If-Modified-Since", "Fri, 02 Jan 1970 00:00:00 GMT")]))
    for range in ["bytes=2-5", "bytes=7-", "bytes=-3", "bytes=-100", "bytes=0-0", "bytes=4-99", "bytes=10-", "bytes=100-200", "bytes=-0", "bytes=0-3,6-8", "bytes=5-2", "items=1-2", "bytes=a-b", "bytes=", "bytes=+1-2"] {
      say(`range ${range}`, get(app, "/data.bin", [("Range", range)]))
    }
    say("empty file", get(app, "/empty.txt", []))
    say("empty file range", get(app, "/empty.txt", [("Range", "bytes=0-1")]))
    say("empty file suffix", get(app, "/empty.txt", [("Range", "bytes=-1")]))
    let dataTag = tagOf(get(app, "/data.bin", []))
    say("if-range tag", get(app, "/data.bin", [("Range", "bytes=0-1"), ("If-Range", dataTag)]))
    say("if-range other tag", get(app, "/data.bin", [("Range", "bytes=0-1"), ("If-Range", "\"other\"")]))
    say("if-range weak", get(app, "/data.bin", [("Range", "bytes=0-1"), ("If-Range", `W/${dataTag}`)]))
    say("if-range date", get(app, "/data.bin", [("Range", "bytes=0-1"), ("If-Range", "Thu, 01 Jan 1970 00:00:00 GMT")]))
    say("if-range other date", get(app, "/data.bin", [("Range", "bytes=0-1"), ("If-Range", "Fri, 02 Jan 1970 00:00:00 GMT")]))
    for encoding in ["br", "gzip", "gzip, br", "gzip;q=1, br;q=0.5", "br;q=0, gzip", "*", "identity", "br;q=0, gzip;q=0"] {
      say(`encoding ${encoding}`, get(app, "/app.js", [("Accept-Encoding", encoding)]))
    }
    say("encoding none", get(app, "/app.js", []))
    say("gz only, asks br", get(app, "/only.css", [("Accept-Encoding", "br, gzip")]))
    say("no variant", get(app, "/hello.txt", [("Accept-Encoding", "br")]))
    say("variant range", get(app, "/app.js", [("Accept-Encoding", "br"), ("Range", "bytes=1-2")]))
    let brTag = tagOf(get(app, "/app.js", [("Accept-Encoding", "br")]))
    say("variant 304", get(app, "/app.js", [("Accept-Encoding", "br"), ("If-None-Match", brTag)]))
    say("other variant tag", get(app, "/app.js", [("Accept-Encoding", "gzip"), ("If-None-Match", brTag)]))
    say("index", get(app, "/", []))
    say("folder", get(app, "/docs", []))
    say("folder slash", get(app, "/docs/", []))
    say("folder no index", get(app, "/sub", []))
    say("nested", get(app, "/sub/page.html", []))
    say("no extension", get(app, "/no-ext", []))
    say("query ignored", get(app, "/hello.txt?v=1", []))
    say("encoded name", get(app, "/hello%2Etxt", []))
    // No route here, so what is not served shows as the 404.
    let plain = Http.router()->Http.static("public")
    for path in ["/.env", "/%2eenv", "/..%2fsecret.txt", "/%2e%2e/secret.txt", "/sub/%2e%2e/%2e%2e/secret.txt", "/sub/../hello.txt", "/sub/./page.html", "/sub%2fpage.html", "/sub%5cpage.html", "/hello.txt%00", "/%00", "//hello.txt", "/sub//page.html", "/%ff.txt", "/.git/config"] {
      say(`never ${path}`, get(plain, path, []))
    }
    say("post falls through", Http.test(app, Http.Request.post("/data.bin", ~body="x")))
    say("post route", Http.test(app, Http.Request.post("/hello.txt", ~body="x")))
    say("missing file", get(app, "/nothing.txt", []))
    let big = get(app, "/big.bin", [])
    let all = Http.Response.text(big)
    Console.log(`big: ${big.status} ${Http.Headers.get(big.headers, "content-length")} ${String.length(all)} ${all == String.repeat("0123456789", 150000)}`)
    let part = get(app, "/big.bin", [("Range", "bytes=1000003-1000012")])
    Console.log(`big part: ${show(part)}`)
    let tail = get(app, "/big.bin", [("Range", "bytes=-5")])
    Console.log(`big tail: ${show(tail)}`)
    Console.log(`big past: ${show(get(app, "/big.bin", [("Range", "bytes=1500000-")]))}`)
  })
  // Prefixes, a second folder, `cacheControl`.
  let prefixed = Http.router()
    ->Http.static("public", ~prefix="/assets/", ~cacheControl="public, max-age=60")
    ->Http.static("other", ~prefix="/")
    ->Http.get("/assets", _ => Ok(Http.text("assets route")))
  let more = Map.fromEntries([("public/a.css", "a{}"), ("other/b.txt", "bee"), ("other/index.html", "other home")])
  let (_, _) = Fs.withMemory(more, () => {
    let say = (label: string, res: Http.response) => Console.log(`${label}: ${show(res)}`)
    say("prefix file", get(prefixed, "/assets/a.css", []))
    say("prefix root", get(prefixed, "/assets", []))
    say("prefix other", get(prefixed, "/assets/b.txt", []))
    say("second folder", get(prefixed, "/b.txt", []))
    say("second index", get(prefixed, "/", []))
    say("like prefix", get(prefixed, "/assetsx", []))
  })
  // No folder, panics.
  let (_, _) = Fs.withMemory(Map.make(), () => {
    Console.log(`no folder: ${show(get(Http.router()->Http.static("nowhere"), "/x", []))}`)
  })
  let again = Task.isolate(() => Http.router()->Http.static("a", ~prefix="/p")->Http.static("b", ~prefix="/p/"))
  switch again {
  | Error(e) => Console.log(e.message)
  | Ok(_) => ()
  }
  let bad = Task.isolate(() => Http.router()->Http.static("a", ~prefix="x"))
  switch bad {
  | Error(e) => Console.log(e.message)
  | Ok(_) => ()
  }
  // `Mime`.
  Console.log(`${Mime.fromPath("a/b/Style.CSS")} ${Mime.fromPath("x.tar.gz")} ${Mime.fromPath("Makefile")} ${Mime.fromPath("dir.d/file")} ${Mime.fromPath("a.")} ${Mime.fromPath(".hidden.png")} ${Mime.fromPath(".png")}`)
  Console.log(`${Mime.extension("text/html")} ${Mime.extension("IMAGE/JPEG; q=1")} ${Mime.extension("application/octet-stream")} ${Mime.extension("")}`)
  Ok()
}
"##,
        &[],
    );
    assert_eq!(run.status, 0, "{}{}", run.stdout, run.stderr);
    insta::assert_snapshot!(run.stdout);
}

/// The answer to each request in `requests`, sent at once on one
/// connection to `port` (the last one closes it): the head of each, as
/// text without its `date`, and its body, cut by its `content-length` or
/// unchunked.
fn pipelined(port: u16, requests: &str) -> Vec<(String, Vec<u8>)> {
    use std::io::{Read, Write};
    let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(60)))
        .unwrap();
    stream.write_all(requests.as_bytes()).unwrap();
    let mut raw = Vec::new();
    let _ = stream.read_to_end(&mut raw);
    let mut answers = Vec::new();
    let mut rest = &raw[..];
    while !rest.is_empty() {
        let end = rest
            .windows(4)
            .position(|w| w == b"\r\n\r\n")
            .expect("an answer with no end of head");
        let head = String::from_utf8_lossy(&rest[..end]).into_owned();
        rest = &rest[end + 4..];
        let lines: Vec<&str> = head.split("\r\n").collect();
        let status = lines[0];
        let head_only = status.starts_with("HTTP/1.1 304") || status.starts_with("HTTP/1.1 416");
        let length: Option<usize> = lines
            .iter()
            .find_map(|l| l.strip_prefix("content-length: "))
            .map(|n| n.parse().unwrap());
        let body = if lines.contains(&"transfer-encoding: chunked") {
            let mut body = Vec::new();
            loop {
                let line = rest.windows(2).position(|w| w == b"\r\n").unwrap();
                let size =
                    usize::from_str_radix(std::str::from_utf8(&rest[..line]).unwrap(), 16).unwrap();
                rest = &rest[line + 2..];
                if size == 0 {
                    rest = &rest[2..];
                    break;
                }
                body.extend_from_slice(&rest[..size]);
                rest = &rest[size + 2..];
            }
            body
        } else if head_only && length.is_none() {
            Vec::new()
        } else {
            // A `HEAD` answer has a length and no body: the caller names
            // it by sending nothing after, so what follows is the next head.
            let n = length.unwrap_or(0).min(if requests_head_only(&lines) {
                0
            } else {
                usize::MAX
            });
            let (body, after) = rest.split_at(n.min(rest.len()));
            rest = after;
            body.to_vec()
        };
        let head = lines
            .into_iter()
            .filter(|l| !l.starts_with("date: "))
            .collect::<Vec<_>>()
            .join("\n");
        answers.push((head, body));
    }
    answers
}

/// Whether the answer is to a `HEAD`: its head says `x-test-head`, which
/// no server sends, so the test marks it by the path asked (the caller
/// asks for `/head/...`, a route that answers with that header).
fn requests_head_only(lines: &[&str]) -> bool {
    lines.contains(&"x-test-head: 1")
}

#[test]
fn static_files_over_the_wire() {
    // T216 (stdlib §5, D222, D223): `Http.static` on the disk, over HTTP/1.1
    // with `~compress=true`. The tag and date come from the file's size and
    // time of change; the compressed file is sent as it is, the stale one is
    // not; a symlink that leaves the folder, a folder of one, and a loop are
    // not served, one that stays is; a file of 3 MB goes out with its length
    // known, a `HEAD` gets the length and no body, a range of it comes whole,
    // and the connection serves the next request after each; a range is
    // not compressed, and a text file is, with the tag made weak.
    use std::time::{Duration as Age, SystemTime};
    let dir = workdir("staticwire-files");
    let site = dir.join("site");
    let outside = dir.join("outside");
    std::fs::create_dir_all(site.join("docs")).unwrap();
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("secret.txt"), "outside secret").unwrap();
    let hello = "hello ".repeat(300);
    std::fs::write(site.join("hello.txt"), &hello).unwrap();
    std::fs::write(site.join("docs/index.html"), "<h1>docs</h1>").unwrap();
    std::fs::write(site.join("app.js"), "console.log(1)").unwrap();
    std::fs::write(site.join("app.js.br"), "BROTLI-BYTES").unwrap();
    std::fs::write(site.join("app.js.gz"), "STALE-GZIP").unwrap();
    let big: Vec<u8> = (0..3_145_728u32).map(|i| (i % 251) as u8).collect();
    std::fs::write(site.join("big.bin"), &big).unwrap();
    // 6 Nov 1994 08:49:37 GMT, the date of RFC 9110's examples.
    let then = SystemTime::UNIX_EPOCH + Age::from_secs(784_111_777);
    let touch = |path: std::path::PathBuf, time: SystemTime| {
        let file = std::fs::OpenOptions::new().write(true).open(path).unwrap();
        file.set_modified(time).unwrap();
    };
    touch(site.join("app.js"), then);
    touch(site.join("app.js.br"), then);
    touch(site.join("app.js.gz"), then - Age::from_secs(100));
    touch(site.join("hello.txt"), then);
    for name in ["big.bin", "docs/index.html"] {
        touch(site.join(name), then);
    }
    std::os::unix::fs::symlink("../outside/secret.txt", site.join("leak.txt")).unwrap();
    std::os::unix::fs::symlink("../outside", site.join("leakdir")).unwrap();
    std::os::unix::fs::symlink("hello.txt", site.join("inside.txt")).unwrap();
    std::os::unix::fs::symlink("loop", site.join("loop")).unwrap();
    // A symlink to the site itself is the site.
    std::os::unix::fs::symlink("..", site.join("docs/up")).unwrap();
    let served = Served::start_with(
        "staticwire",
        r##"pub let main = (args: array<string>): result<unit, Error.t> => {
  let port = args->Array.unsafeGet(0)->Int.parse->Option.getOr(0)
  let app =
    Http.router()
    ->Http.static(Env.get("SITE")->Option.getOr("site"))
    ->Http.get("/route", _ => Ok(Http.text("route")))
  Console.log("listening")
  Http.serve(app, ~port=port, ~compress=true)?
  Console.log("stopped")
  Ok()
}
"##,
        &[("SITE", site.to_str().unwrap())],
    );
    let port = served.port;
    let get = |path: &str, headers: &str| {
        format!("GET {path} HTTP/1.1\r\nhost: x\r\nconnection: close\r\n{headers}\r\n")
    };
    let one = |path: &str, headers: &str| {
        let mut answers = pipelined(port, &get(path, headers));
        assert_eq!(answers.len(), 1);
        answers.remove(0)
    };
    let mut report = String::new();
    let mut note = |label: &str, answer: &(String, Vec<u8>), body: &str| {
        report.push_str(&format!("== {label}\n{}\n{body}\n", answer.0));
    };

    let text = one("/hello.txt", "");
    note("text", &text, "-");
    assert!(text.1 == hello.as_bytes(), "{}", text.0);
    let tag = text
        .0
        .lines()
        .find_map(|l| l.strip_prefix("etag: "))
        .unwrap()
        .to_string();
    let zipped = one("/hello.txt", "accept-encoding: gzip\r\n");
    note("text compressed by the server", &zipped, "-");
    assert!(zipped.0.contains("content-encoding: gzip"));
    assert!(zipped.1.len() < hello.len());
    let partial = one(
        "/hello.txt",
        "accept-encoding: gzip\r\nrange: bytes=6-10\r\n",
    );
    note(
        "range of text, not compressed",
        &partial,
        &String::from_utf8_lossy(&partial.1),
    );
    let cached = one("/hello.txt", &format!("if-none-match: {tag}\r\n"));
    note("304 from the tag", &cached, "-");
    assert!(cached.1.is_empty());
    let dated = one(
        "/hello.txt",
        "if-modified-since: Sun, 06 Nov 1994 08:49:37 GMT\r\n",
    );
    note("304 from the date", &dated, "-");
    let script = one("/app.js", "accept-encoding: br, gzip\r\n");
    note(
        "compressed beforehand",
        &script,
        &String::from_utf8_lossy(&script.1),
    );
    assert!(script.1 == b"BROTLI-BYTES", "{}", script.0);
    let stale = one("/app.js", "accept-encoding: gzip\r\n");
    note(
        "stale gzip is not sent",
        &stale,
        &String::from_utf8_lossy(&stale.1),
    );
    assert!(stale.1 == b"console.log(1)", "{}", stale.0);
    let folder = one("/docs", "");
    note("folder", &folder, &String::from_utf8_lossy(&folder.1));
    let inside = one("/inside.txt", "");
    assert!(inside.1 == hello.as_bytes(), "{}", inside.0);
    let up = one("/docs/up/docs/index.html", "");
    assert!(up.0.starts_with("HTTP/1.1 200"), "{}", up.0);
    for path in [
        "/leak.txt",
        "/leakdir/secret.txt",
        "/loop",
        "/%2e%2e/outside/secret.txt",
        "/docs/..%2f..%2foutside%2fsecret.txt",
    ] {
        let refused = one(path, "");
        note(
            &format!("not served {path}"),
            &refused,
            &String::from_utf8_lossy(&refused.1),
        );
        assert!(
            refused.0.starts_with("HTTP/1.1 404"),
            "{path}: {}",
            refused.0
        );
        assert!(!String::from_utf8_lossy(&refused.1).contains("outside secret"));
    }
    let route = one("/route", "");
    assert!(route.1 == b"route", "{}", route.0);

    // 3 MB: length known, not chunked, and the next request on the same
    // connection is served after it.
    let answers = pipelined(
        port,
        &format!(
            "{}{}{}",
            "GET /big.bin HTTP/1.1\r\nhost: x\r\n\r\n",
            "GET /big.bin HTTP/1.1\r\nhost: x\r\nrange: bytes=1000000-1000999\r\n\r\n",
            get("/hello.txt", "range: bytes=0-5\r\n"),
        ),
    );
    assert_eq!(answers.len(), 3);
    note("3 MB", &(answers[0].0.clone(), vec![]), "-");
    assert!(
        answers[0].0.contains("content-length: 3145728"),
        "{}",
        answers[0].0
    );
    assert!(!answers[0].0.contains("transfer-encoding"));
    assert!(answers[0].1 == big, "3 MB body differs");
    note("3 MB range", &(answers[1].0.clone(), vec![]), "-");
    assert!(answers[1].0.starts_with("HTTP/1.1 206"), "{}", answers[1].0);
    assert!(
        answers[1].1 == big[1_000_000..1_001_000],
        "range body differs"
    );
    assert!(answers[2].1 == b"hello ", "{}", answers[2].0);
    // `HEAD`: the length, and no body.
    let head = {
        use std::io::{Read, Write};
        let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(60)))
            .unwrap();
        stream
            .write_all(
                b"HEAD /big.bin HTTP/1.1\r\nhost: x\r\n\r\nHEAD /hello.txt HTTP/1.1\r\nhost: x\r\nconnection: close\r\n\r\n",
            )
            .unwrap();
        let mut raw = Vec::new();
        let _ = stream.read_to_end(&mut raw);
        String::from_utf8_lossy(&raw)
            .split("\r\n")
            .filter(|l| !l.starts_with("date: "))
            .collect::<Vec<_>>()
            .join("\n")
    };
    report.push_str(&format!("== HEAD\n{head}\n"));
    assert!(head.contains("content-length: 3145728"), "{head}");
    assert!(head.contains("content-length: 1800"), "{head}");
    insta::assert_snapshot!(report);
    let ended = served.stop();
    assert_eq!(ended.status, 0, "{}", ended.stderr);
    assert_eq!(ended.stdout, "listening\nstopped\n");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn put_and_head_in_http_test() {
    // T237 (D176, D235 (h)): `Http.Request.put` reaches a typed
    // `@Http.Route.put` and a string route of `Http.put`; `Http.Request.head`
    // is answered by the `GET` route, with its status and headers and no
    // body, also for a file of `Http.static` and a path no route takes.
    let run = run(
        "puthead",
        r##"@deriving(Http.Route)
type route =
  | @Http.Route.put("/items/:id") SaveItem({id: int})
  | @Http.Route.get("/items/:id") ShowItem({id: int})

let show = (res: Http.response): string => {
  let heads = Http.Headers.entries(res.headers)->Array.map(((n, v)) => `${n}: ${v}`)->Array.join(" | ")
  `${res.status} ${heads} => [${Http.Response.text(res)}]`
}

let handle = (req: Http.request, r: route): result<Http.response, string> =>
  switch r {
  | SaveItem({id}) => Ok(Http.text(`saved ${id}: ${Http.Request.text(req)}`))
  | ShowItem({id}) => Ok(Http.text(`item ${id}`))
  }

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let app = Http.router()
    ->Http.static("public")
    ->Http.put("/notes/:name", req => Ok(Http.text(`put ${Http.param(req, "name")}: ${Http.Request.text(req)}`, ~status=201)))
    ->Http.get("/notes/:name", req => Ok(Http.json(Json.string(Http.param(req, "name")))))
    ->Http.post("/only-post", _ => Ok(Http.text("posted")))
    ->Http.routes(handle)
  let files = Map.fromEntries([("public/hello.txt", "hello world")])
  let (_, _) = Fs.withMemory(files, () => {
    let say = (label: string, res: Http.response) => Console.log(`${label}: ${show(res)}`)
    say("typed put", Http.test(app, Http.Request.put("/items/7", ~body="seven")))
    say("typed put form", Http.test(app, Http.Request.put("/items/8", ~form=Form.fromEntries([("a", "1 2")]))))
    say("typed get", Http.test(app, Http.Request.get("/items/7")))
    say("typed head", Http.test(app, Http.Request.head("/items/7")))
    say("typed put bad id", Http.test(app, Http.Request.put("/items/x", ~body="")))
    say("string put", Http.test(app, Http.Request.put("/notes/a", ~body="text", ~headers=[("x-a", "1")])))
    say("string get", Http.test(app, Http.Request.get("/notes/a")))
    say("string head", Http.test(app, Http.Request.head("/notes/a")))
    say("put where post", Http.test(app, Http.Request.put("/only-post")))
    say("head where post", Http.test(app, Http.Request.head("/only-post")))
    say("head missing", Http.test(app, Http.Request.head("/nothing/here")))
    say("static get", Http.test(app, Http.Request.get("/hello.txt")))
    say("static head", Http.test(app, Http.Request.head("/hello.txt")))
  })
  let twice = Task.isolate(() => Http.router()->Http.put("/a/:x", _ => Ok(Http.noContent()))->Http.put("/a/:y", _ => Ok(Http.noContent())))
  switch twice {
  | Error(e) => Console.log(e.message)
  | Ok(_) => ()
  }
  Ok()
}
"##,
        &[],
    );
    assert_eq!(run.status, 0, "{}{}", run.stdout, run.stderr);
    insta::assert_snapshot!(run.stdout);
}

#[test]
fn middleware_in_http_test() {
    // T217 (stdlib §5, D235–D239): each middleware of `Http.Middleware`
    // through `Http.test`, their order, `Http.notFound` through them, and
    // `Http.prerender` with `~notFound`. Random ids and tokens are shown
    // by their length or by whether they match.
    let run = run(
        "middleware",
        r##"let show = (res: Http.response): string => {
  let heads = Http.Headers.entries(res.headers)
    ->Array.filter(((n, _)) => n != "x-request-id" && n != "set-cookie")
    ->Array.map(((n, v)) => `${n}: ${v}`)
    ->Array.join(" | ")
  `${res.status} ${heads} => [${Http.Response.text(res)}]`
}

let logs = (entries: array<Log.entry>): string =>
  entries
  ->Array.map(e => {
    let fields = e.fields
      ->Array.filter(((n, _)) => n != "duration" && n != "id")
      ->Array.map(((n, v)) => `${n}=${v}`)
      ->Array.join(" ")
    `${e.level} ${e.msg} ${fields}`
  })
  ->Array.join("; ")

let say = (label: string, f: () => Http.response) => {
  let (res, entries) = Log.collect(f)
  let logged = if Array.length(entries) == 0 { "" } else { ` {${logs(entries)}}` }
  Console.log(`${label}: ${show(res)}${logged}`)
}

let panics = (label: string, f: () => 'a) =>
  switch Task.isolate(f) {
  | Error(e) => Console.log(`${label}: panic: ${e.message}`)
  | Ok(_) => Console.log(`${label}: no panic`)
  }

let cookieOf = (res: Http.response): string =>
  Http.Headers.get(res.headers, "set-cookie")->Option.getOr("")->String.split(";")->Array.at(0)->Option.getOr("")

let byUser = (req: Http.request) =>
  Http.Request.headers(req)->Http.Headers.get("x-user")->Option.getOr("anon")

pub let main = (_args: array<string>): result<unit, Error.t> => {
  // recover and requestId, in both orders, with the logger.
  let boom = Http.router()
    ->Http.use(Http.Middleware.logger)
    ->Http.use(Http.Middleware.requestId)
    ->Http.use(Http.Middleware.recover)
    ->Http.get("/boom", _ => panic("boom"))
    ->Http.get("/id", req => Ok(Http.text(Http.Request.id(req)->Option.getOr("none"))))
  say("recover", () => Http.test(boom, Http.Request.get("/boom")))
  let (res, entries) = Log.collect(() => Http.test(boom, Http.Request.get("/boom")))
  let id = Http.Headers.get(res.headers, "x-request-id")->Option.getOr("")
  // The logger runs outside `requestId` here, and reads the id from the
  // answer; `recover` runs inside it, and has it (T218).
  let logged = entries->Array.every(e => e.fields->Array.some(((n, v)) => n == "id" && v == id))
  Console.log(`recover id: ${String.length(id)} logged with it: ${logged}`)
  say("id given", () => Http.test(boom, Http.Request.get("/id", ~headers=[("x-request-id", "abc.123_X")])))
  let given = Http.test(boom, Http.Request.get("/id", ~headers=[("x-request-id", "abc.123_X")]))
  Console.log(`id header: ${Http.Headers.get(given.headers, "x-request-id")}`)
  for bad in ["", "has space", String.repeat("a", 201), "é", "tab\tin"] {
    let res = Http.test(boom, Http.Request.get("/id", ~headers=[("x-request-id", bad)]))
    let made = Http.Response.text(res)
    Console.log(`id refused ${String.length(bad)}: ${String.length(made)} ${made != bad} ${Http.Headers.get(res.headers, "x-request-id") == Some(made)}`)
  }
  Console.log(`id ${String.length(Http.Response.text(Http.test(boom, Http.Request.get("/id", ~headers=[("x-request-id", String.repeat("a", 200))]))))}`)
  // recover outermost: the logger inside it sees no answer, the 500 still comes.
  let outer = Http.router()
    ->Http.use(Http.Middleware.recover)
    ->Http.use((req, next) => {
      let res = next(req)
      {...res, headers: Http.Headers.fromArray([("x-inner", "seen")])}
    })
    ->Http.get("/boom", _ => panic("deep"))
  say("recover outermost", () => Http.test(outer, Http.Request.get("/boom")))
  // Without recover, the 500 of Http.test, with no header from the middleware.
  let bare = Http.router()->Http.use(Http.Middleware.requestId)->Http.get("/boom", _ => panic("bare"))
  let res = Http.test(bare, Http.Request.get("/boom"))
  Console.log(`no recover: ${show(res)} id: ${Http.Headers.has(res.headers, "x-request-id")}`)
  // Order: the first added is outermost.
  let mark = (name: string): Http.middleware => (req, next) => {
    let res = next(req)
    Http.text(`${name}(${Http.Response.text(res)})`, ~status=res.status)
  }
  let ordered = Http.router()->Http.use(mark("a"))->Http.use(mark("b"))->Http.use(mark("c"))
    ->Http.get("/", _ => Ok(Http.text("route")))
  say("order", () => Http.test(ordered, Http.Request.get("/")))
  say("order 404", () => Http.test(ordered, Http.Request.get("/none")))

  // cors.
  let api = Http.router()
    ->Http.use(Http.Middleware.cors(~origins=["https://app.example.com", "HTTP://Other.Example:8080"], ~exposeHeaders=["x-total"]))
    ->Http.get("/data", _ => Ok(Http.text("data")))
    ->Http.post("/data", _ => Ok(Http.text("posted")))
  let app = [("origin", "https://app.example.com")]
  say("cors allowed", () => Http.test(api, Http.Request.get("/data", ~headers=app)))
  say("cors case", () => Http.test(api, Http.Request.get("/data", ~headers=[("origin", "http://other.example:8080")])))
  say("cors other", () => Http.test(api, Http.Request.get("/data", ~headers=[("origin", "https://evil.example")])))
  say("cors no origin", () => Http.test(api, Http.Request.get("/data")))
  let asks = [("access-control-request-method", "POST"), ("access-control-request-headers", "content-type, hx-request")]
  say("cors preflight", () => Http.test(api, Http.Request.options("/data", ~headers=Array.concat(app, asks))))
  say("cors preflight other", () => Http.test(api, Http.Request.options("/data", ~headers=Array.concat([("origin", "https://evil.example")], asks))))
  say("cors preflight unknown path", () => Http.test(api, Http.Request.options("/nowhere", ~headers=Array.concat(app, asks))))
  say("cors options not preflight", () => Http.test(api, Http.Request.options("/data", ~headers=app)))
  say("cors post", () => Http.test(api, Http.Request.post("/data", ~headers=app)))
  let wide = Http.router()
    ->Http.use(Http.Middleware.cors(~origins=["*"], ~methods=["GET", "PUT"], ~headers=["content-type", "hx-request"], ~maxAge=Duration.seconds(600)))
    ->Http.get("/data", _ => Ok(Http.text("data")))
  say("cors any", () => Http.test(wide, Http.Request.get("/data", ~headers=[("origin", "https://x.example")])))
  say("cors any preflight", () => Http.test(wide, Http.Request.options("/data", ~headers=[("origin", "https://x.example"), ("access-control-request-method", "PUT"), ("access-control-request-headers", "x-other")])))
  let cred = Http.router()
    ->Http.use(Http.Middleware.cors(~origins=["https://app.example.com"], ~credentials=true))
    ->Http.get("/data", _ => Ok(Http.text("data")))
  say("cors credentials", () => Http.test(cred, Http.Request.get("/data", ~headers=app)))
  say("cors credentials preflight", () => Http.test(cred, Http.Request.options("/data", ~headers=Array.concat(app, [("access-control-request-method", "GET")]))))
  panics("cors empty", () => Http.Middleware.cors(~origins=[]))
  panics("cors any credentials", () => Http.Middleware.cors(~origins=["*"], ~credentials=true))

  // csrf.
  let secret = Bytes.fromString("0123456789abcdef0123456789abcdef")
  let Ok(k) = Http.Cookie.key(secret) else { return Ok() }
  let Ok(other) = Http.Cookie.key(Bytes.fromString("fedcba9876543210fedcba9876543210")) else { return Ok() }
  let site = Http.router()
    ->Http.use(Http.Middleware.csrf(k, ~origins=["https://admin.example.com"]))
    ->Http.get("/form", req => Ok(Http.text(Http.Request.csrfToken(req))))
    ->Http.post("/save", req => {
      let form = Http.Request.formData(req)
      let title = switch form {
      | Ok(f) => Form.get(f, "title")->Option.getOr("-")
      | Error(e) => `${e}`
      }
      Ok(Http.text(`saved ${title}`))
    })
    ->Http.put("/save", _ => Ok(Http.text("put")))
    ->Http.patch("/save", _ => Ok(Http.text("patched")))
    ->Http.delete("/save", _ => Ok(Http.text("deleted")))
    ->Http.query("/save", _ => Ok(Http.text("queried")))
  let page = Http.test(site, Http.Request.get("/form"))
  let setCookie = Http.Headers.get(page.headers, "set-cookie")->Option.getOr("")
  let parts = setCookie->String.split("; ")
  Console.log(`csrf cookie: ${parts->Array.slice(1, Array.length(parts))->Array.join("; ")} name ${parts->Array.unsafeGet(0)->String.startsWith("csrf=")}`)
  let cookie = cookieOf(page)
  let token = Http.Response.text(page)
  let again = Http.test(site, Http.Request.get("/form", ~headers=[("cookie", cookie)]))
  Console.log(`csrf token: ${String.length(token)} new each time: ${Http.Response.text(again) != token} cookie kept: ${!Http.Headers.has(again.headers, "set-cookie")}`)
  let withCookie = [("cookie", cookie)]
  let form = (pairs: array<(string, string)>) => Form.fromEntries(pairs)
  say("csrf form", () => Http.test(site, Http.Request.post("/save", ~form=form([("_csrf", token), ("title", "milk")]), ~headers=withCookie)))
  say("csrf second token", () => Http.test(site, Http.Request.post("/save", ~form=form([("_csrf", Http.Response.text(again)), ("title", "eggs")]), ~headers=withCookie)))
  say("csrf no token", () => Http.test(site, Http.Request.post("/save", ~form=form([("title", "milk")]), ~headers=withCookie)))
  say("csrf bad token", () => Http.test(site, Http.Request.post("/save", ~form=form([("_csrf", "x"), ("title", "milk")]), ~headers=withCookie)))
  // A character in the middle: the last one also carries unused bits.
  let middle = if token->String.unsafeSlice(40, 41) == "A" { "B" } else { "A" }
  let tampered = `${token->String.unsafeSlice(0, 40)}${middle}${token->String.unsafeSlice(41, 86)}`
  say("csrf changed token", () => Http.test(site, Http.Request.post("/save", ~form=form([("_csrf", tampered)]), ~headers=withCookie)))
  say("csrf no cookie", () => Http.test(site, Http.Request.post("/save", ~form=form([("_csrf", token)]))))
  let foreign = Http.test(Http.router()->Http.use(Http.Middleware.csrf(other))->Http.get("/form", _ => Ok(Http.text(""))), Http.Request.get("/form"))
  say("csrf cookie of another key", () => Http.test(site, Http.Request.post("/save", ~form=form([("_csrf", token)]), ~headers=[("cookie", cookieOf(foreign))])))
  say("csrf header", () => Http.test(site, Http.Request.put("/save", ~headers=[("cookie", cookie), ("x-csrf-token", token)])))
  say("csrf patch no token", () => Http.test(site, Http.Request.patch("/save", ~headers=withCookie)))
  say("csrf delete header", () => Http.test(site, Http.Request.delete("/save", ~headers=[("cookie", cookie), ("x-csrf-token", token)])))
  say("csrf delete no token", () => Http.test(site, Http.Request.delete("/save", ~headers=withCookie)))
  say("csrf query", () => Http.test(site, Http.Request.query("/save", ~headers=withCookie)))
  let read = Http.test(site, Http.Request.get("/form", ~headers=withCookie))
  Console.log(`csrf get: ${read.status} ${String.length(Http.Response.text(read))}`)
  let own = [("cookie", cookie), ("x-csrf-token", token), ("host", "shop.example.com")]
  say("csrf own origin", () => Http.test(site, Http.Request.put("/save", ~headers=Array.concat(own, [("origin", "https://shop.example.com")]))))
  say("csrf listed origin", () => Http.test(site, Http.Request.put("/save", ~headers=Array.concat(own, [("origin", "https://admin.example.com")]))))
  say("csrf other origin", () => Http.test(site, Http.Request.put("/save", ~headers=Array.concat(own, [("origin", "https://evil.example")]))))
  say("csrf null origin", () => Http.test(site, Http.Request.put("/save", ~headers=Array.concat(own, [("origin", "null")]))))
  let file = Form.makeFile("doc", Bytes.fromString("hello"), ~filename="a.txt")
  let multipart = form([("_csrf", token), ("title", "upload")])->Form.appendFile(file)
  say("csrf multipart field only", () => Http.test(site, Http.Request.post("/save", ~form=multipart, ~headers=withCookie)))
  say("csrf multipart header", () => Http.test(site, Http.Request.post("/save", ~form=multipart, ~headers=[("cookie", cookie), ("x-csrf-token", token)])))
  let plain = Http.router()->Http.get("/", req => Ok(Http.text(Http.Request.csrfToken(req))))
  say("csrf token without middleware", () => Http.test(plain, Http.Request.get("/")))
  panics("csrf bad cookie name", () => Http.Middleware.csrf(k, ~cookie="bad name"))
  panics("csrf __Host- without secure", () => Http.Middleware.csrf(k, ~cookie="__Host-csrf"))
  let custom = Http.router()
    ->Http.use(Http.Middleware.csrf(k, ~cookie="__Host-csrf", ~field="token", ~header="x-token", ~secure=true))
    ->Http.get("/form", req => Ok(Http.text(Http.Request.csrfToken(req))))
    ->Http.post("/save", _ => Ok(Http.text("saved")))
  let page = Http.test(custom, Http.Request.get("/form"))
  let c = cookieOf(page)
  Console.log(`csrf custom cookie: ${c->String.startsWith("__Host-csrf=")} ${Http.Headers.get(page.headers, "set-cookie")->Option.getOr("")->String.includes("Secure")}`)
  say("csrf custom field", () => Http.test(custom, Http.Request.post("/save", ~form=form([("token", Http.Response.text(page))]), ~headers=[("cookie", c)])))
  say("csrf custom header", () => Http.test(custom, Http.Request.post("/save", ~headers=[("cookie", c), ("x-token", Http.Response.text(page))])))

  // rateLimit.
  let limited = Http.router()
    ->Http.use(Http.Middleware.rateLimit(~limit=2, ~window=Duration.seconds(600), ~key=byUser))
    ->Http.get("/", _ => Ok(Http.text("hi")))
  let ann = Http.Request.get("/", ~headers=[("x-user", "ann")])
  for i in 1 to 4 {
    let (res, entries) = Log.collect(() => Http.test(limited, ann))
    let reset = Http.Headers.get(res.headers, "ratelimit-reset")->Option.flatMap(Int.parse(_))->Option.getOr(-1)
    let retry = Http.Headers.get(res.headers, "retry-after")
    Console.log(`rate ann ${i}: ${res.status} limit ${Http.Headers.get(res.headers, "ratelimit-limit")} remaining ${Http.Headers.get(res.headers, "ratelimit-remaining")} reset ok ${reset > 590 && reset <= 600} retry ${retry->Option.isSome} ${Http.Response.text(res)} {${logs(entries)}}`)
  }
  let bob = Http.test(limited, Http.Request.get("/", ~headers=[("x-user", "bob")]))
  Console.log(`rate bob: ${bob.status} ${Http.Headers.get(bob.headers, "ratelimit-remaining")}`)
  let quick = Http.router()
    ->Http.use(Http.Middleware.rateLimit(~limit=1, ~window=Duration.seconds(1), ~key=byUser))
    ->Http.get("/", _ => Ok(Http.text("hi")))
  Console.log(`rate window: ${Http.test(quick, ann).status} ${Http.test(quick, ann).status}`)
  Task.sleep(~ms=1100)
  Console.log(`rate next window: ${Http.test(quick, ann).status}`)
  panics("rate limit 0", () => Http.Middleware.rateLimit(~limit=0, ~window=Duration.seconds(1), ~key=byUser))
  panics("rate window short", () => Http.Middleware.rateLimit(~limit=1, ~window=Duration.milliseconds(500), ~key=byUser))

  // notFound, through the middleware, after Http.static, with ~onError.
  let files = Map.fromEntries([("public/hello.txt", "hello")])
  let pages = Http.router(~onError=(e: string) => Http.text(`error ${e}`, ~status=500))
    ->Http.use(Http.Middleware.requestId)
    ->Http.use(mark("mw"))
    ->Http.static("public")
    ->Http.get("/", _ => Ok(Http.text("home")))
    ->Http.post("/only-post", _ => Ok(Http.text("posted")))
    ->Http.notFound(req => {
      if Http.Request.headers(req)->Http.Headers.has("x-fail") { return Error("lost") }
      Ok(Http.html(Html.p([], [Html.text("No such page")]), ~status=404))
    })
  let (_, _) = Fs.withMemory(files, () => {
    say("notFound", () => Http.test(pages, Http.Request.get("/missing")))
    let res = Http.test(pages, Http.Request.get("/missing"))
    Console.log(`notFound id: ${Http.Headers.has(res.headers, "x-request-id")}`)
    say("notFound static", () => Http.test(pages, Http.Request.get("/hello.txt")))
    say("notFound static missing", () => Http.test(pages, Http.Request.get("/nothing.txt")))
    say("notFound head", () => Http.test(pages, Http.Request.head("/missing")))
    say("notFound post", () => Http.test(pages, Http.Request.post("/missing")))
    say("notFound 405 stays", () => Http.test(pages, Http.Request.get("/only-post")))
    say("notFound error", () => Http.test(pages, Http.Request.get("/missing", ~headers=[("x-fail", "1")])))
  })
  let moved = Http.router()->Http.notFound(_ => Ok({...Http.text("", ~status=301), headers: Http.Headers.fromArray([("location", "/")])}))
  say("notFound redirect", () => Http.test(moved, Http.Request.get("/old")))
  panics("notFound twice", () => Http.router()->Http.notFound(_ => Ok(Http.noContent()))->Http.notFound(_ => Ok(Http.noContent())))

  // prerender with ~notFound.
  let static = Http.router()
    ->Http.use(mark("mw"))
    ->Http.get("/", _ => Ok(Http.text("home")))
    ->Http.get("/:name", req => Ok(Http.text(`page ${Http.param(req, "name")}`)))
    ->Http.notFound(_ => Ok(Http.text("missing page", ~status=404)))
  let (built, out) = Fs.withMemory(Map.make(), () => Http.prerender(static, ~paths=["/", "/about"], ~outDir="dist", ~notFound="404.html"))
  Console.log(`prerender: ${built} ${out->Map.entries}`)
  let (nested, out) = Fs.withMemory(Map.make(), () => Http.prerender(static, ~paths=[], ~outDir="dist", ~notFound="errors/404.html"))
  Console.log(`prerender nested: ${nested} ${out->Map.entries}`)
  let plainSite = Http.router()->Http.get("/", _ => Ok(Http.text("home")))
  let (noHandler, out) = Fs.withMemory(Map.make(), () => Http.prerender(plainSite, ~paths=["/"], ~outDir="dist", ~notFound="404.html"))
  Console.log(`prerender without notFound: ${noHandler} ${out->Map.entries}`)
  let wrong = plainSite->Http.notFound(_ => Ok(Http.text("oops")))
  let (status, _) = Fs.withMemory(Map.make(), () => Http.prerender(wrong, ~paths=[], ~outDir="dist", ~notFound="404.html"))
  Console.log(`prerender 200: ${status}`)
  switch status {
  | Error(e) => Console.log(`${e}`)
  | Ok(_) => ()
  }
  for name in ["../404.html", "", "errors/", "a//b.html"] {
    let (bad, _) = Fs.withMemory(Map.make(), () => Http.prerender(static, ~paths=[], ~outDir="dist", ~notFound=name))
    Console.log(`prerender ${name}: ${bad}`)
  }
  let (same, _) = Fs.withMemory(Map.make(), () => Http.prerender(static, ~paths=["/404.html"], ~outDir="dist", ~notFound="404.html"))
  Console.log(`prerender same file: ${same}`)
  Ok()
}
"##,
        &[],
    );
    assert_eq!(run.status, 0, "{}{}", run.stdout, run.stderr);
    insta::assert_snapshot!(run.stdout);
}

#[test]
fn middleware_over_the_wire() {
    // T217 (D235–D239): the middleware of `Http.Middleware` in a real
    // server: `recover` runs the rest on a task of its own, so a large
    // multipart upload read as it arrives, through `csrf`, still works
    // there; a panic is a 500 with the headers of the middleware outside
    // `recover`, and the server goes on; the keys `rateLimit` keeps come
    // from requests whose arenas are freed, and are still counted; a
    // preflight; `Http.notFound`. The leak check runs at the end.
    let served = Served::start(
        "mwwire",
        r##"let byKey = (req: Http.request) =>
  Http.Request.headers(req)->Http.Headers.get("x-key")->Option.getOr("anon")

pub let main = (args: array<string>): result<unit, Error.t> => {
  let port = args->Array.unsafeGet(0)->Int.parse->Option.getOr(0)
  let Ok(k) = Http.Cookie.key(Bytes.fromString("0123456789abcdef0123456789abcdef")) else { return Ok() }
  let app = Http.router()
    ->Http.use(Http.Middleware.logger)
    ->Http.use(Http.Middleware.requestId)
    ->Http.use(Http.Middleware.recover)
    ->Http.use(Http.Middleware.cors(~origins=["https://app.example.com"]))
    ->Http.use(Http.Middleware.rateLimit(~limit=1000, ~window=Duration.seconds(600), ~key=byKey))
    ->Http.use(Http.Middleware.csrf(k))
    ->Http.get("/form", req => Ok(Http.text(Http.Request.csrfToken(req))))
    ->Http.post("/save", req => {
      let form = req->Http.Request.formData?
      Ok(Http.text(`saved ${Form.get(form, "title")->Option.getOr("-")}`))
    })
    ->Http.post("/upload", req => {
      let form = req->Http.Request.formData?
      let sizes = Form.files(form)->Array.map(f => `${f.filename}=${f.size}`)->Array.join(",")
      Ok(Http.text(`${Form.get(form, "title")->Option.getOr("-")} ${sizes}`))
    })
    ->Http.get("/boom", _ => panic("boom"))
    ->Http.get("/hi", _ => Ok(Http.text("hi")))
    ->Http.notFound(_ => Ok(Http.text("custom 404", ~status=404)))
  Console.log("listening")
  Http.serve(app, ~port=port)?
  Console.log("stopped")
  Ok()
}
"##,
    );
    let port = served.port;
    let one = |request: &str| {
        let mut answers = pipelined(port, request);
        assert_eq!(answers.len(), 1, "{request}");
        answers.remove(0)
    };
    let header = |head: &str, name: &str| -> String {
        head.lines()
            .find_map(|l| l.strip_prefix(&format!("{name}: ")))
            .unwrap_or("")
            .to_string()
    };

    // The token and its cookie.
    let page = one("GET /form HTTP/1.1\r\nhost: x\r\nconnection: close\r\n\r\n");
    assert!(page.0.starts_with("HTTP/1.1 200"), "{}", page.0);
    let cookie = header(&page.0, "set-cookie");
    let cookie = cookie.split(';').next().unwrap().to_string();
    let token = String::from_utf8(page.1.clone()).unwrap();
    assert_eq!(token.len(), 86);
    assert_eq!(header(&page.0, "x-request-id").len(), 36);

    // An urlencoded form with the token, and one without.
    let body = format!("title=milk&_csrf={token}");
    let saved = one(&format!(
        "POST /save HTTP/1.1\r\nhost: x\r\nconnection: close\r\ncookie: {cookie}\r\ncontent-type: application/x-www-form-urlencoded\r\ncontent-length: {}\r\n\r\n{body}",
        body.len()
    ));
    assert_eq!(saved.1, b"saved milk", "{}", saved.0);
    let forged = one(&format!(
        "POST /save HTTP/1.1\r\nhost: x\r\nconnection: close\r\ncookie: {cookie}\r\norigin: http://x\r\ncontent-type: application/x-www-form-urlencoded\r\ncontent-length: 10\r\n\r\ntitle=milk"
    ));
    assert!(forged.0.starts_with("HTTP/1.1 403"), "{}", forged.0);
    let elsewhere = one(&format!(
        "POST /save HTTP/1.1\r\nhost: x\r\nconnection: close\r\ncookie: {cookie}\r\norigin: https://evil.example\r\nx-csrf-token: {token}\r\ncontent-length: 0\r\n\r\n"
    ));
    assert!(elsewhere.0.starts_with("HTTP/1.1 403"), "{}", elsewhere.0);

    // A multipart upload of 300 KB, written to a temporary file as it
    // arrives, on the task `recover` runs it on.
    let file: Vec<u8> = (0..300_000u32).map(|i| (i % 251) as u8).collect();
    let boundary = "----hexwire";
    let mut upload = Vec::new();
    upload.extend_from_slice(format!("--{boundary}\r\ncontent-disposition: form-data; name=\"title\"\r\n\r\ndoc\r\n--{boundary}\r\ncontent-disposition: form-data; name=\"f\"; filename=\"a.bin\"\r\ncontent-type: application/octet-stream\r\n\r\n").as_bytes());
    upload.extend_from_slice(&file);
    upload.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    let mut request = format!(
        "POST /upload HTTP/1.1\r\nhost: x\r\nconnection: close\r\ncookie: {cookie}\r\nx-csrf-token: {token}\r\ncontent-type: multipart/form-data; boundary={boundary}\r\ncontent-length: {}\r\n\r\n",
        upload.len()
    )
    .into_bytes();
    request.extend_from_slice(&upload);
    let uploaded = {
        use std::io::{Read, Write};
        let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(60)))
            .unwrap();
        stream.write_all(&request).unwrap();
        let mut raw = Vec::new();
        let _ = stream.read_to_end(&mut raw);
        String::from_utf8_lossy(&raw).to_string()
    };
    assert!(uploaded.starts_with("HTTP/1.1 200"), "{uploaded}");
    assert!(uploaded.ends_with("doc a.bin=300000"), "{uploaded}");

    // A panic: a 500 that `requestId` outside `recover` still marks, and
    // the next request on the same connection is answered.
    let answers = pipelined(
        port,
        "GET /boom HTTP/1.1\r\nhost: x\r\nx-request-id: wire-1\r\n\r\nGET /hi HTTP/1.1\r\nhost: x\r\nconnection: close\r\n\r\n",
    );
    assert_eq!(answers.len(), 2);
    assert!(answers[0].0.starts_with("HTTP/1.1 500"), "{}", answers[0].0);
    assert_eq!(header(&answers[0].0, "x-request-id"), "wire-1");
    assert_eq!(answers[1].1, b"hi");

    // 300 keys, twice, on one connection: the second round finds the
    // counts of the first.
    let mut requests = String::new();
    for round in 0..2 {
        for i in 0..300 {
            let close = if round == 1 && i == 299 {
                "connection: close\r\n"
            } else {
                ""
            };
            requests.push_str(&format!(
                "GET /hi HTTP/1.1\r\nhost: x\r\nx-key: key-{i}-{}\r\n{close}\r\n",
                "k".repeat(i % 40)
            ));
        }
    }
    let answers = pipelined(port, &requests);
    assert_eq!(answers.len(), 600);
    for (n, answer) in answers.iter().enumerate() {
        let want = if n < 300 { "999" } else { "998" };
        assert_eq!(
            header(&answer.0, "ratelimit-remaining"),
            want,
            "{n}: {}",
            answer.0
        );
    }

    // A preflight, and a path no route takes.
    let preflight = one("OPTIONS /save HTTP/1.1\r\nhost: x\r\nconnection: close\r\norigin: https://app.example.com\r\naccess-control-request-method: POST\r\n\r\n");
    assert!(preflight.0.starts_with("HTTP/1.1 204"), "{}", preflight.0);
    assert_eq!(
        header(&preflight.0, "access-control-allow-origin"),
        "https://app.example.com"
    );
    let missing = one("GET /nowhere HTTP/1.1\r\nhost: x\r\nconnection: close\r\n\r\n");
    assert!(missing.0.starts_with("HTTP/1.1 404"), "{}", missing.0);
    assert_eq!(missing.1, b"custom 404");
    assert_eq!(header(&missing.0, "x-request-id").len(), 36);

    let ended = served.stop();
    assert_eq!(ended.status, 0, "{}", ended.stderr);
    assert_eq!(ended.stdout, "listening\nstopped\n");
    assert!(
        ended
            .stderr
            .contains("msg=\"request panicked\" method=GET path=/boom id=wire-1 panic=boom"),
        "{}",
        ended.stderr
    );
    assert!(
        ended
            .stderr
            .contains("msg=request method=GET path=/boom id=wire-1 status=500"),
        "{}",
        ended.stderr
    );
    assert!(
        ended
            .stderr
            .contains("msg=\"csrf refused\" method=POST path=/save"),
        "{}",
        ended.stderr
    );
}

/// One exchange with the server of `m6_acceptance`, on a connection of
/// its own that `request` closes: the head of the answer, and its body,
/// unchunked when it came in chunks.
fn m6_exchange(port: u16, request: &str) -> (String, String) {
    let all = Reading::open(port, request).rest();
    let (head, body) = all.split_once("\r\n\r\n").unwrap_or((&all, ""));
    let body = if head.contains("transfer-encoding: chunked") {
        unchunked(body)
    } else {
        body.to_string()
    };
    (head.to_string(), body)
}

/// The `name=value` of each cookie the head of an answer sets.
fn m6_cookies(head: &str) -> Vec<String> {
    head.lines()
        .filter_map(|line| line.strip_prefix("set-cookie: "))
        .map(|value| value.split(';').next().unwrap_or("").to_string())
        .collect()
}

/// What `./web report` prints, as `examples/m6/README.md` shows it.
const M6_REPORT: &str = "9 notes, then one of ann's
/notes/4 WebSockets, by hex
/notes/10 Hello, by ann
GET /api/notes?q=socket: 200 gzip
4 WebSockets (hex, 2026-12-04T09:00:00.000Z)
10 Hello (ann, 2026-12-04T09:00:00.000Z)
";

/// The server of `m6_acceptance` on its settings `test.toml`, in `web`.
fn m6_serve(web: &Path, port: u16) -> Served {
    let child = Command::new(web.join("web"))
        .arg("test.toml")
        .current_dir(web)
        .env("HEX_LEAK_CHECK", "1")
        .env("WEB_COOKIE_KEY", "a cookie key of 32 bytes or more")
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    // `stop` removes the folder it is given.
    Served::wait(child, port, workdir("m6served"))
}

/// The head and the bytes of the body of one answer, on a connection of
/// its own: for a body that is not text.
fn m6_bytes(port: u16, request: &str) -> (String, Vec<u8>) {
    use std::io::{Read, Write};
    let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(60)))
        .unwrap();
    stream.write_all(request.as_bytes()).unwrap();
    let mut all = Vec::new();
    stream.read_to_end(&mut all).unwrap();
    let end = all
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .unwrap_or(all.len());
    let head = String::from_utf8_lossy(&all[..end]).into_owned();
    (head, all[(end + 4).min(all.len())..].to_vec())
}

/// Runs `git` in `dir`, with no settings of this machine, and checks it
/// went well.
fn m6_git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_AUTHOR_NAME", "Test")
        .env("GIT_AUTHOR_EMAIL", "test@example.com")
        .env("GIT_COMMITTER_NAME", "Test")
        .env("GIT_COMMITTER_EMAIL", "test@example.com")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {}", text(&out).1);
}

#[test]
fn m6_acceptance() {
    // T186: the acceptance of M6, as `docs/plan-m6.md` writes it, in a
    // copy of `examples/m6`, a workspace of `contract`, `api` and `web`.
    // `hex db generate --check` finds the migrations up to date; `hex
    // build` from the root builds `web` (Cranelift here, LLVM in the
    // release run), whose `report` prints what the README says, with no
    // leak. The server, on the settings of a TOML file, is tried over
    // the wire: the login with its CSRF token and signed cookie (T218),
    // the style sheet of `public/`, the page for a path no route takes,
    // the search, a note added, the notes as JSON with gzip, an upload
    // in a multipart form, saved in the folder of uploads, whose progress
    // comes as server-sent events (and goes on after `Last-Event-ID`),
    // the chat over two WebSockets, and a vote in the poll component
    // (T232); started again on the same database, it keeps the notes and
    // the files. `web backup` archives the uploads with `tar`; `hex test
    // -cover` runs the tests of every member; and a git dependency from a
    // repository on this machine, added to `web`, goes into the one
    // `hex.lock` of the root.
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/m6");
    let dir = workdir("m6accept");
    copy_tree(&source, &dir);
    let web = dir.join("web");
    let api = dir.join("api");
    for written in ["web", "web.db", "uploads.tar.gz"] {
        let _ = std::fs::remove_file(web.join(written));
    }
    let _ = std::fs::remove_dir_all(web.join("uploads"));
    let hex = |args: &[&str], at: &Path| {
        Command::new(env!("CARGO_BIN_EXE_hex"))
            .args(args)
            .current_dir(at)
            .env("HEX_CACHE", dir.join("cache"))
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .output()
            .unwrap()
    };

    // The workspace: three members, and no lock while nothing outside it
    // is a dependency; the migrations of both schemas match the tables.
    let root = std::fs::read_to_string(dir.join("hex.toml")).unwrap();
    assert!(
        root.contains("members = [\"contract\", \"api\", \"web\"]"),
        "{root}"
    );
    for member in [".", "contract", "api", "web"] {
        assert!(!dir.join(member).join("hex.lock").exists(), "{member}");
    }
    for schema in ["notes", "notes-pg"] {
        let folder = api.join("migrations").join(schema);
        assert!(folder.join("0001_init.sql").is_file(), "{schema}");
        assert!(folder.join("snapshot.json").is_file(), "{schema}");
    }
    let checked = hex(&["db", "generate", "--check"], &api);
    let (stdout, stderr) = text(&checked);
    assert!(checked.status.success(), "{stdout}{stderr}");
    assert!(
        stdout.contains("every schema matches its migrations"),
        "{stdout}"
    );

    // Built from the root: `web`, the one program of the workspace.
    let built = build_command().current_dir(&dir).output().unwrap();
    assert!(built.status.success(), "{}", text(&built).1);
    assert!(web.join("web").is_file());
    assert!(!api.join("api").exists());
    let ran = Command::new(web.join("web"))
        .arg("report")
        .current_dir(&web)
        .env("HEX_LEAK_CHECK", "1")
        .output()
        .unwrap();
    let (stdout, stderr) = text(&ran);
    assert_eq!(stderr, "");
    assert_eq!(stdout, M6_REPORT);
    assert!(ran.status.success());
    let readme = std::fs::read_to_string(source.join("README.md")).unwrap();
    assert!(readme.contains(&stdout), "the README shows what it prints");

    // The server, on settings of its own: a free port, a database file,
    // and a folder of uploads beside them.
    let port = free_port();
    std::fs::write(
        web.join("test.toml"),
        format!(
            "[server]\nport = {port}\n\n[database]\nurl = \"sqlite:{}\"\n\n\
             [uploads]\nfolder = \"files\"\nstep_ms = 20\n",
            web.join("test.db").display()
        ),
    )
    .unwrap();
    let served = m6_serve(&web, port);
    let get = |path: &str, headers: &str| {
        m6_exchange(
            port,
            &format!("GET {path} HTTP/1.1\r\nhost: x\r\nconnection: close\r\n{headers}\r\n"),
        )
    };
    let post = |path: &str, headers: &str, body: &str| {
        m6_exchange(
            port,
            &format!(
                "POST {path} HTTP/1.1\r\nhost: x\r\nconnection: close\r\n{headers}\
                 content-length: {}\r\n\r\n{body}",
                body.len()
            ),
        )
    };

    // The login page, with the token of its form and the cookie it goes
    // with; the form without the token, then with a name that is none,
    // then with one.
    let (head, page) = get("/", "");
    assert!(head.starts_with("HTTP/1.1 200"), "{head}");
    assert!(page.contains("<h1>Sign in</h1>"), "{page}");
    let csrf = m6_cookies(&head);
    assert_eq!(csrf.len(), 1, "{head}");
    assert!(csrf[0].starts_with("csrf="), "{head}");
    let marker = "name=\"_csrf\" value=\"";
    let token = page
        .split(marker)
        .nth(1)
        .unwrap()
        .split('"')
        .next()
        .unwrap();
    let form = "content-type: application/x-www-form-urlencoded\r\n";
    let with_csrf = format!("{form}cookie: {}\r\n", csrf[0]);
    let (head, _) = post("/login", &with_csrf, "name=ann");
    assert!(head.starts_with("HTTP/1.1 403"), "{head}");
    let (head, refused) = post(
        "/login",
        &with_csrf,
        &format!("_csrf={token}&name=%3Cann%3E"),
    );
    assert!(head.starts_with("HTTP/1.1 400"), "{head}");
    assert!(refused.contains("a name is a letter"), "{refused}");
    let (head, _) = post("/login", &with_csrf, &format!("_csrf={token}&name=ann"));
    assert!(head.starts_with("HTTP/1.1 303"), "{head}");
    assert!(head.contains("\r\nlocation: /\r\n"), "{head}");
    let session = m6_cookies(&head);
    assert!(session[0].starts_with("session="), "{head}");
    let cookie = format!("cookie: {}; {}\r\n", csrf[0], session[0]);
    let (_, room) = get("/", &cookie);
    assert!(room.contains("Signed in as ann "), "{room}");
    assert!(room.contains("hx-ws:connect=\"/chat\""), "{room}");
    assert!(room.contains(">Typed queries</a>"), "{room}");

    // The style sheet, and a path no route takes.
    let (head, style) = get("/assets/style.css", "");
    assert!(head.starts_with("HTTP/1.1 200"), "{head}");
    assert!(
        head.contains("content-type: text/css; charset=utf-8"),
        "{head}"
    );
    assert_eq!(
        style,
        std::fs::read_to_string(source.join("web/public/style.css")).unwrap()
    );
    let (head, missing) = get("/no/such/page", "");
    assert!(head.starts_with("HTTP/1.1 404"), "{head}");
    assert!(missing.contains("<h1>No such page</h1>"), "{missing}");

    // The search, as htmx asks it; a note added, which the search finds
    // then, with its writer.
    let (_, found) = get("/search?q=socket", "hx-request: true\r\n");
    assert_eq!(
        found,
        "<li><a href=\"/notes/4\" hx-get=\"/notes/4\" hx-target=\"#detail\" \
         hx-preload=\"mouseover\">WebSockets</a></li>"
    );
    let htmx = format!("{form}{cookie}hx-request: true\r\nx-csrf-token: {token}\r\n");
    let (head, added) = post("/notes", &htmx, "title=Sockets&body=One+per+page.");
    assert!(head.starts_with("HTTP/1.1 200"), "{head}");
    assert!(added.contains(">Sockets</a></li>"), "{added}");
    let (_, found) = get("/search?q=socket", "hx-request: true\r\n");
    assert!(found.contains(">Sockets</a>"), "{found}");
    let (_, shown) = get("/notes/10", "hx-request: true\r\n");
    assert!(
        shown.contains("<p>One per page.</p><small>ann, "),
        "{shown}"
    );

    // The notes as JSON, compressed with gzip for a client that takes it.
    let ask_json = |accept: &str| {
        m6_bytes(
            port,
            &format!(
                "GET /api/notes?q=socket HTTP/1.1\r\nhost: x\r\nconnection: close\r\n\
                 accept-encoding: {accept}\r\n\r\n"
            ),
        )
    };
    let (head, zipped) = ask_json("gzip, br");
    assert!(head.starts_with("HTTP/1.1 200"), "{head}");
    assert!(head.contains("\r\ncontent-encoding: gzip\r\n"), "{head}");
    assert!(head.contains("\r\nvary: accept-encoding\r\n"), "{head}");
    let mut json = String::new();
    std::io::Read::read_to_string(&mut flate2::read::GzDecoder::new(&zipped[..]), &mut json)
        .unwrap();
    let (head, plain) = ask_json("identity");
    assert!(!head.contains("content-encoding"), "{head}");
    assert_eq!(json.as_bytes(), &plain[..]);
    let notes: serde_json::Value = serde_json::from_str(&json).unwrap();
    let titles: Vec<&str> = notes["notes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["title"].as_str().unwrap())
        .collect();
    assert_eq!(titles, ["WebSockets", "Sockets"], "{json}");

    // An upload: the token in the header, as the page has htmx send it.
    let boundary = "----hexboundary7";
    let upload = |name: &str| {
        format!(
            "--{boundary}\r\ncontent-disposition: form-data; name=\"file\"; filename=\"{name}\"\r\n\
             content-type: text/plain\r\n\r\none\ntwo\nthree\r\n--{boundary}--\r\n"
        )
    };
    let multipart = format!(
        "content-type: multipart/form-data; boundary={boundary}\r\n{cookie}hx-request: true\r\n"
    );
    let (head, _) = post("/uploads", &multipart, &upload("lines.txt"));
    assert!(head.starts_with("HTTP/1.1 403"), "{head}");
    let (head, uploaded) = post(
        "/uploads",
        &format!("{multipart}x-csrf-token: {token}\r\n"),
        &upload("lines.txt"),
    );
    assert!(head.starts_with("HTTP/1.1 200"), "{head}");
    assert!(
        uploaded.contains("<strong>lines.txt</strong> 13 bytes"),
        "{uploaded}"
    );
    assert!(
        uploaded.contains("hx-sse:connect=\"/uploads/1/progress\""),
        "{uploaded}"
    );

    // Its progress, as events, a step every 20 ms, until `done`; then again
    // after the ninth.
    let progress = |headers: &str| {
        let mut reading = Reading::open(
            port,
            &format!("GET /uploads/1/progress HTTP/1.1\r\nhost: x\r\n{cookie}{headers}\r\n"),
        );
        assert!(reading.until("event: done", 1), "{}", reading.text());
        reading.text()
    };
    let events = progress("");
    assert!(
        events.contains("content-type: text/event-stream"),
        "{events}"
    );
    for step in 1..=10 {
        assert!(events.contains(&format!("id: {step}\n")), "{events}");
    }
    assert!(
        events.contains("data: <progress max=\"10\" value=\"10\">100%</progress>\n"),
        "{events}"
    );
    assert!(
        events.contains("data: <small>3 lines</small>\n"),
        "{events}"
    );
    let rest = progress("last-event-id: 9\r\n");
    assert!(!rest.contains("id: 9\n"), "{rest}");
    assert!(rest.contains("id: 10\n"), "{rest}");
    assert!(rest.contains("data: <small>3 lines</small>\n"), "{rest}");

    // The chat: refused without a session and from another origin; Ann
    // says hello, Bob comes in and gets it, and both get what he says.
    let origin = format!("origin: http://127.0.0.1:{port}\r\n");
    let refused = WsClient::open(port, "/chat", &origin);
    assert!(refused.head.starts_with("HTTP/1.1 401"), "{}", refused.head);
    let elsewhere = WsClient::open(
        port,
        "/chat",
        &format!("{cookie}origin: https://evil.example\r\n"),
    );
    assert!(
        elsewhere.head.starts_with("HTTP/1.1 403"),
        "{}",
        elsewhere.head
    );
    // Closed here, not left open until the server stops.
    drop((refused, elsewhere));
    let said = |text: &str| {
        format!(
            r#"{{"text":"{text}","headers":{{"HX-Request":"true","HX-Current-URL":"http://127.0.0.1/"}}}}"#
        )
    };
    let message = |name: &str, text: &str| {
        Some((
            1,
            format!(
                r##"{{"content":"<li><b>{name}</b>{text}</li>","target":"#messages","swap":"beforeend"}}"##
            )
            .into_bytes(),
        ))
    };
    let mut ann = WsClient::open(port, "/chat", &format!("{cookie}{origin}"));
    assert!(ann.head.starts_with("HTTP/1.1 101"), "{}", ann.head);
    ann.send(1, said("hello").as_bytes());
    assert_eq!(ann.receive(), message("ann", "hello"));
    let (head, _) = post("/login", &with_csrf, &format!("_csrf={token}&name=bob"));
    let bob_cookie = format!("cookie: {}; {}\r\n", csrf[0], m6_cookies(&head)[0]);
    let mut bob = WsClient::open(port, "/chat", &format!("{bob_cookie}{origin}"));
    assert!(bob.head.starts_with("HTTP/1.1 101"), "{}", bob.head);
    assert_eq!(bob.receive(), message("ann", "hello"));
    bob.send(1, said("<hi>").as_bytes());
    assert_eq!(bob.receive(), message("bob", "&lt;hi&gt;"));
    assert_eq!(ann.receive(), message("bob", "&lt;hi&gt;"));
    for client in [&mut ann, &mut bob] {
        client.send(8, &1000u16.to_be_bytes());
        assert_eq!(client.closed(), Some(1000));
    }

    // T232 (D149, D270–D273): the poll is a component whose model is in
    // the page, signed; a vote is a POST with the model the page has and
    // the token htmx sends, and a changed model is refused.
    let (head, page) = get("/poll", &cookie);
    assert!(head.starts_with("HTTP/1.1 200"), "{head}");
    assert!(page.contains("data-component=\"poll\""), "{page}");
    let model = page
        .split("data-model=\"")
        .nth(1)
        .and_then(|rest| rest.split('"').next())
        .unwrap_or_default()
        .replace("&quot;", "\"");
    let encode = |text: &str| -> String {
        text.bytes()
            .map(|b| match b {
                b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' => {
                    (b as char).to_string()
                }
                _ => format!("%{b:02X}"),
            })
            .collect()
    };
    let (head, answer) = post(
        "/_component/poll/%22Yes%22",
        &htmx,
        &format!("model={}", encode(&model)),
    );
    assert!(head.starts_with("HTTP/1.1 200"), "{head}");
    assert!(answer.contains("yes 1"), "{answer}");
    let forged = model.replace("\"yes\":0", "\"yes\":9");
    let (head, _) = post(
        "/_component/poll/%22Yes%22",
        &htmx,
        &format!("model={}", encode(&forged)),
    );
    assert!(head.starts_with("HTTP/1.1 400"), "{head}");

    let ended = served.stop();
    assert_eq!(ended.status, 0, "{}", ended.stderr);
    assert_eq!(ended.stdout, format!("listening on :{port}\n"));
    // The first notes are written once; then each request is logged with
    // its id, and the forms refused say why; nothing else, and no leak.
    assert!(
        ended.stderr.starts_with("time=")
            && ended
                .stderr
                .lines()
                .next()
                .unwrap()
                .contains("level=INFO msg=\"wrote the first notes\" notes=9"),
        "{}",
        ended.stderr
    );
    for line in ended.stderr.lines().skip(1) {
        let request = line.contains("level=INFO msg=request ") && line.contains(" id=");
        assert!(
            request || line.contains("msg=\"csrf refused\""),
            "{}",
            ended.stderr
        );
    }
    assert!(
        ended.stderr.contains("method=POST path=/uploads id="),
        "{}",
        ended.stderr
    );
    // The upload is in the folder the settings name.
    assert_eq!(
        std::fs::read_to_string(web.join("files/1-lines.txt")).unwrap(),
        "one\ntwo\nthree"
    );

    // Started again on the same database and folder, with the same key,
    // so the cookies still hold: the notes are kept and not written again,
    // and a new upload does not take the id of the one saved before.
    let served = m6_serve(&web, port);
    let (_, found) = get("/search?q=socket", "hx-request: true\r\n");
    assert!(found.contains(">Sockets</a>"), "{found}");
    let (head, uploaded) = post(
        "/uploads",
        &format!("{multipart}x-csrf-token: {token}\r\n"),
        &upload("more.txt"),
    );
    assert!(head.starts_with("HTTP/1.1 200"), "{head}");
    assert!(
        uploaded.contains("hx-sse:connect=\"/uploads/2/progress\""),
        "{uploaded}"
    );
    let ended = served.stop();
    assert_eq!(ended.status, 0, "{}", ended.stderr);
    assert!(
        !ended.stderr.contains("wrote the first notes"),
        "{}",
        ended.stderr
    );
    assert!(!ended.stderr.contains("leak"), "{}", ended.stderr);
    assert!(web.join("files/2-more.txt").is_file());

    // A backup of the uploads, made by `tar`.
    let backed = Command::new(web.join("web"))
        .args(["backup", "files.tar.gz", "test.toml"])
        .current_dir(&web)
        .env("HEX_LEAK_CHECK", "1")
        .output()
        .unwrap();
    let (stdout, stderr) = text(&backed);
    assert!(backed.status.success(), "{stderr}");
    assert_eq!(stdout, "files.tar.gz: 2 files of files/\n");
    let listed = Command::new("tar")
        .args(["-tzf", "files.tar.gz"])
        .current_dir(&web)
        .output()
        .unwrap();
    assert!(
        text(&listed).0.contains("1-lines.txt"),
        "{}",
        text(&listed).0
    );

    // The tests of every member, with coverage. A PostgreSQL server in
    // HEX_TEST_POSTGRES is passed on to them, for `api`'s `testPostgres`.
    let tested = hex(&["test", "-cover"], &dir);
    let (stdout, stderr) = text(&tested);
    assert!(tested.status.success(), "{stdout}{stderr}");
    for line in [
        "ok    contract  1 test",
        "ok    api  3 tests",
        "ok    web  25 tests",
    ] {
        assert!(stdout.contains(line), "{stdout}");
    }
    assert!(stdout.contains("coverage: "), "{stdout}");
    assert!(stdout.contains("src/store.hex:"), "{stdout}");

    // A git dependency from a repository on this machine, added to `web`:
    // its `hex.toml` names it, and the one `hex.lock`, in the root, has
    // its commit, and the folder relative to the root.
    let slug = dir.join("slug");
    std::fs::create_dir_all(slug.join("src")).unwrap();
    std::fs::write(
        slug.join("hex.toml"),
        "[package]\nname = \"slug\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n",
    )
    .unwrap();
    std::fs::write(
        slug.join("src/words.hex"),
        "/** `text` in lower case, with a `-` between its words. */\n\
         pub let slug = (text: string): string =>\n  \
         text->String.toLowerCase->String.split(\" \")->Array.filter(w => w != \"\")->Array.join(\"-\")\n",
    )
    .unwrap();
    m6_git(&slug, &["init", "-q", "."]);
    m6_git(&slug, &["add", "-A"]);
    m6_git(&slug, &["commit", "-q", "-m", "slug"]);
    m6_git(&slug, &["tag", "v0.1.0"]);
    let added = hex(&["add", "--git", "../slug", "--tag", "v0.1.0"], &web);
    assert!(added.status.success(), "{}", text(&added).1);
    let manifest = std::fs::read_to_string(web.join("hex.toml")).unwrap();
    assert!(
        manifest.contains("slug = { git = \"../slug\", tag = \"v0.1.0\" }"),
        "{manifest}"
    );
    assert!(!web.join("hex.lock").exists());
    let lock = std::fs::read_to_string(dir.join("hex.lock")).unwrap();
    assert!(
        lock.contains("[[git]]\nname = \"slug\"\ngit = \"slug\"\ntag = \"v0.1.0\"\ncommit = "),
        "{lock}"
    );
    std::fs::write(
        web.join("src/tags.hex"),
        "/** The tag of a note's title. */\n\
         pub let of = (title: string): string => Slug.Words.slug(title)\n",
    )
    .unwrap();
    std::fs::write(
        web.join("src/tags.test.hex"),
        "let testATagIsTheSlugOfTheTitle = () =>\n  \
         Test.equal(of(\"Typed  Queries\"), \"typed-queries\")\n",
    )
    .unwrap();
    let mut build = build_command();
    let built = build
        .current_dir(&dir)
        .env("HEX_CACHE", dir.join("cache"))
        .output()
        .unwrap();
    assert!(built.status.success(), "{}", text(&built).1);
    let tested = hex(&["test", "-p", "web"], &dir);
    let (stdout, stderr) = text(&tested);
    assert!(tested.status.success(), "{stdout}{stderr}");
    assert!(stdout.contains("ok    web  26 tests"), "{stdout}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_debug_build_is_the_same_on_one_thread_and_on_many() {
    // T451: `HEX_BUILD_THREADS` sets how many threads compile functions;
    // the binaries of the M1 examples and of `examples/m6` (its `web`) are
    // byte for byte the same on one thread and on eight, each from an
    // empty cache, and so is the number of functions compiled.
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let dir = workdir("threads");
    let m1 = dir.join("m1");
    copy_tree(&examples.join("m1"), &m1);
    let m6 = dir.join("m6");
    copy_tree(&examples.join("m6"), &m6);
    let _ = std::fs::remove_file(m6.join("web").join("web"));
    let build = |args: &[&str], at: &Path, threads: &str| {
        let _ = std::fs::remove_dir_all(at.join("target"));
        let built = Command::new(env!("CARGO_BIN_EXE_hex"))
            .arg("build")
            .args(args)
            .current_dir(at)
            .env("HEX_BUILD_THREADS", threads)
            .env("HEX_BUILD_STATS", "1")
            .env("HEX_CACHE", dir.join("cache"))
            .output()
            .unwrap();
        let (stdout, stderr) = text(&built);
        assert!(built.status.success(), "{stdout}{stderr}");
        stderr
    };
    for name in ["errors", "fib", "hello", "mutation", "shapes"] {
        let file = format!("{name}.hex");
        let mut built = Vec::new();
        for threads in ["1", "8"] {
            let stats = build(&[&file], &m1, threads);
            built.push((std::fs::read(m1.join(name)).unwrap(), stats));
        }
        assert!(
            built[0] == built[1],
            "{name}: {} and {}",
            built[0].1,
            built[1].1
        );
    }
    let mut built = Vec::new();
    for threads in ["1", "8"] {
        let stats = build(&[], &m6, threads);
        assert!(stats.contains("functions compiled"), "{stats}");
        built.push((std::fs::read(m6.join("web").join("web")).unwrap(), stats));
    }
    assert!(
        built[0] == built[1],
        "web: {} and {}",
        built[0].1,
        built[1].1
    );
}

#[test]
fn derives_written_in_hex_encode_and_decode() {
    // T407 (D329): derives written in Hex give an `impl` to each record
    // that asks for them, generic ones and nested ones too; each
    // intrinsic of `Fields` is unrolled for the record's fields, with the
    // optional ones through `~optional`, `?` leaving its own function, and
    // a `let mut` changed from a fold.
    let run = run(
        "derives_in_hex",
        r#"pub trait Encode = { let encode: self => Json.t }

impl Encode for int = { let encode = n => Json.int(n) }
impl Encode for string = { let encode = s => Json.string(s) }
impl Encode for array<'a> where 'a: Encode = {
  let encode = xs => Json.array(xs, x => Encode.encode(x))
}

pub derive Encode for record where 'field: Encode = {
  let encode = value =>
    Json.object(
      Fields.map(
        value,
        f => (f.name, Encode.encode(f.value)),
        ~optional=f =>
          switch f.value {
          | Some(x) => (f.name, Encode.encode(x))
          | None => (f.name, Json.null)
          },
      ),
    )
}

pub trait Decode = { let decode: string => result<self, string> }
impl Decode for int = {
  let decode = s => Int.parse(s)->Option.okOr(`not an int: ${s}`)
}
impl Decode for string = { let decode = s => Ok(s) }

pub trait FromRow = { let fromRow: Map.t<string, string> => result<self, string> }

pub derive FromRow for record where 'field: Decode = {
  let fromRow = row =>
    Fields.tryBuild(
      f => {
        let text = row->Map.get(f.name)->Option.okOr(`missing ${f.name}`)?
        Decode.decode(text)
      },
      ~optional=f =>
        switch row->Map.get(f.name) {
        | None => Ok(None)
        | Some(text) => Decode.decode(text)->Result.map(x => Some(x))
        },
    )
}

pub trait Shape = {
  let names: Type.t<self> => array<string>
  let count: self => int
}

pub derive Shape for record = {
  let names = _ => Fields.list(f => if f.optional { `${f.name}?` } else { f.name })
  let count = value => {
    let mut n = 0
    Fields.fold(value, (), ((), f) => {
      n = n + f.index + 1
    })
    n
  }
}

pub trait Empty = { let empty: () => self }
impl Empty for int = { let empty = () => 0 }
impl Empty for string = { let empty = () => "" }
impl Empty for option<'a> = { let empty = () => None }

pub derive Empty for record where 'field: Empty = {
  let empty = () => Fields.build(_ => Empty.empty())
}

@deriving(Encode, FromRow, Shape, Empty)
type user = {id: int, name: string, age?: int}

@deriving(Encode)
type page<'a> = {items: array<'a>, total: int}

@deriving(Encode)
type team = {lead: user, members: array<user>}

pub let main = (_args: array<string>): result<unit, string> => {
  let ada = {id: 1, name: "Ada", age: 36}
  Console.log(Json.print(Encode.encode(ada)))
  Console.log(Json.print(Encode.encode({items: [1, 2], total: 2})))
  Console.log(Json.print(Encode.encode({lead: ada, members: [{id: 2, name: "Bo"}]})))
  let mut row = Map.make()
  row->Map.set("id", "7")
  row->Map.set("name", "Cy")
  let cy: user = FromRow.fromRow(row)?
  Console.log(Json.print(Encode.encode(cy)))
  let mut other = Map.make()
  other->Map.set("id", "x")
  let bad: result<user, string> = FromRow.fromRow(other)
  Console.log(bad)
  let witness: Type.t<user> = Type.make()
  Console.log(Shape.names(witness))
  Console.log(Shape.count(ada))
  let blank: user = Empty.empty()
  Console.log(Json.print(Encode.encode(blank)))
  Ok()
}
"#,
        &[],
    );
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        concat!(
            "{\"id\":1,\"name\":\"Ada\",\"age\":36}\n",
            "{\"items\":[1,2],\"total\":2}\n",
            "{\"lead\":{\"id\":1,\"name\":\"Ada\",\"age\":36},",
            "\"members\":[{\"id\":2,\"name\":\"Bo\",\"age\":null}]}\n",
            "{\"id\":7,\"name\":\"Cy\",\"age\":null}\n",
            "Error(\"not an int: x\")\n",
            "[\"id\", \"name\", \"age?\"]\n",
            "6\n",
            "{\"id\":0,\"name\":\"\",\"age\":null}\n",
        )
    );
    assert_eq!(run.status, 0);
}

#[test]
fn derives_written_in_hex_for_variants() {
    // T408 (D329): `Constructors.match`, `find` and `list` unrolled for
    // each constructor, its payload read and built as fields (by position
    // and as an inline record, optional ones too), `c.name`, `c.index`,
    // `c.payload` and `self.name`, a generic variant and variants nested
    // in a record.
    let run = run(
        "derives_in_hex_variants",
        r#"pub trait Encode = { let encode: self => Json.t }

impl Encode for int = { let encode = n => Json.int(n) }
impl Encode for string = { let encode = s => Json.string(s) }
impl Encode for option<'a> where 'a: Encode = {
  let encode = o =>
    switch o {
    | Some(x) => Encode.encode(x)
    | None => Json.null
    }
}

pub derive Encode for record where 'field: Encode = {
  let encode = value =>
    Json.object(Fields.map(value, f => (f.name, Encode.encode(f.value))))
}

pub derive Encode for variant where 'field: Encode = {
  let encode = value =>
    Constructors.match(value, c =>
      switch c.payload {
      | Constructors.None => Json.string(c.name)
      | Constructors.Tuple =>
        Json.object([
          ("tag", Json.string(c.name)),
          ("value", Json.array(Fields.map(c, f => Encode.encode(f.value)), x => x)),
        ])
      | Constructors.Record =>
        Json.object([
          ("tag", Json.string(c.name)),
          ("value", Json.object(Fields.map(c, f => (f.name, Encode.encode(f.value))))),
        ])
      })
}

pub trait Named = {
  let typeName: Type.t<self> => string
  let names: Type.t<self> => array<string>
  let index: self => int
}

pub derive Named for variant = {
  let typeName = _ => self.name
  let names = _ => Constructors.list(c => `${c.name}/${Int.toString(c.index)}`)
  let index = value => Constructors.match(value, c => c.index)
}

pub trait Empty = { let empty: () => self }
impl Empty for int = { let empty = () => 0 }
impl Empty for string = { let empty = () => "" }
impl Empty for option<'a> = { let empty = () => None }

pub trait Make = { let make: string => option<self> }

pub derive Make for variant where 'field: Empty = {
  let make = name => Constructors.find(name, c => Fields.build(c, _ => Empty.empty()))
}

pub trait Decode = { let decode: string => result<self, string> }
impl Decode for int = {
  let decode = s => Int.parse(s)->Option.okOr(`not an int: ${s}`)
}
impl Decode for string = { let decode = s => Ok(s) }

pub trait Parse = { let parse: (string, array<string>) => result<self, string> }

pub derive Parse for variant where 'field: Decode = {
  let parse = (name, texts) => {
    let found = Constructors.find(name, c =>
      Fields.tryBuild(c, f => {
        let i = Int.parse(f.name)->Option.getOr(0)
        let text = texts->Array.at(i)->Option.okOr(`missing ${f.name} of ${c.name}`)?
        Decode.decode(text)
      }, ~optional=_ => Ok(None)))
    switch found {
    | Some(r) => r
    | None => Error(`no ${name} in ${self.name}`)
    }
  }
}


@deriving(Encode, Named, Make, Parse)
type shape =
  | Dot
  | Circle(int)
  | Rect(int, int)
  | Label({text: string, size?: int})

@deriving(Encode)
type box<'a> = Empty | Full('a)

@deriving(Encode)
type scene = {shapes: array<shape>, first: box<shape>}

impl Encode for array<'a> where 'a: Encode = {
  let encode = xs => Json.array(xs, x => Encode.encode(x))
}

pub let main = (_args: array<string>): result<unit, string> => {
  let shapes = [Dot, Circle(2), Rect(3, 4), Label({text: "hi"}), Label({text: "yo", size: 9})]
  for s in shapes {
    Console.log(Json.print(Encode.encode(s)))
  }
  Console.log(Json.print(Encode.encode({shapes: [Dot], first: Full(Circle(1))})))
  let w: Type.t<shape> = Type.make()
  Console.log(Named.typeName(w))
  Console.log(Named.names(w))
  Console.log(Named.index(Rect(1, 2)))
  let made: option<shape> = Make.make("Rect")
  Console.log(made->Option.map(s => Json.print(Encode.encode(s))))
  let none: option<shape> = Make.make("Hexagon")
  Console.log(none->Option.isSome)
  let parsed: result<shape, string> = Parse.parse("Rect", ["5", "6"])
  Console.log(parsed->Result.map(s => Json.print(Encode.encode(s))))
  let bad: result<shape, string> = Parse.parse("Rect", ["5"])
  Console.log(bad)
  let wrong: result<shape, string> = Parse.parse("Nope", [])
  Console.log(wrong)
  Ok()
}
"#,
        &[],
    );
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        concat!(
            "\"Dot\"\n",
            "{\"tag\":\"Circle\",\"value\":[2]}\n",
            "{\"tag\":\"Rect\",\"value\":[3,4]}\n",
            "{\"tag\":\"Label\",\"value\":{\"text\":\"hi\",\"size\":null}}\n",
            "{\"tag\":\"Label\",\"value\":{\"text\":\"yo\",\"size\":9}}\n",
            "{\"shapes\":[\"Dot\"],\"first\":{\"tag\":\"Full\",\"value\":",
            "[{\"tag\":\"Circle\",\"value\":[1]}]}}\n",
            "shape\n",
            "[\"Dot/0\", \"Circle/1\", \"Rect/2\", \"Label/3\"]\n",
            "2\n",
            "Some(\"{\\\"tag\\\":\\\"Rect\\\",\\\"value\\\":[0,0]}\")\n",
            "false\n",
            "Ok(\"{\\\"tag\\\":\\\"Rect\\\",\\\"value\\\":[5,6]}\")\n",
            "Error(\"missing 1 of Rect\")\n",
            "Error(\"no Nope in shape\")\n",
        )
    );
    assert_eq!(run.status, 0);
}

/// The types `Values.all` is tried on (D267 (ah)): nested variants,
/// payloads by position and as a record, a record, an option, an
/// optional field, a type of another module, a generic one, and strings.
const VALUES_DOMAIN: &str = r#"@deriving(Values)
pub type actor = Customer(int) | Agent

@deriving(Values)
pub type action = Answer(actor) | Reply(actor) | Close(actor) | Reopen(actor)

@deriving(Values)
pub type email = Owner | A | B

@deriving(Values)
pub type mailbox = Mb0 | Mb1

@deriving(Values)
pub type act = SignOut | Invite(email) | Accept(email, mailbox, bool) | Pay(int)

@deriving(Values)
pub type move = Stay | Move({from: int, dest: int})

@deriving(Values)
pub type flag = {id: int, on: bool}

@deriving(Values)
pub type opts = {maybe: option<bool>, note?: string}

@deriving(Values)
pub type order = OnOrder(int, Shop.request) | Browse(Shop.page<bool>)

@deriving(Values)
pub type named = Browser(string, Shop.request) | System
"#;

/// A module beside it: a type used inside `Domain`'s, and a generic one.
const VALUES_SHOP: &str = r#"@deriving(Values)
pub type request = Checkout | Cancel

@deriving(Values)
pub type page<'a> = {items: 'a, more: bool}
"#;

/// An opaque type whose module asks for the derive.
const VALUES_SECRET: &str = r#"@deriving(Values)
pub opaque type t = Hidden(int) | Shown

pub let show = (s: t): string =>
  switch s {
  | Hidden(n) => `Hidden(${n})`
  | Shown => "Shown"
  }
"#;

const VALUES_TESTS: &str = r#"let testNestedVariants = () => {
  let xs: array<action> = Values.all(~ints=[1, 2])
  Test.equal(
    xs,
    [
      Answer(Customer(1)),
      Answer(Customer(2)),
      Answer(Agent),
      Reply(Customer(1)),
      Reply(Customer(2)),
      Reply(Agent),
      Close(Customer(1)),
      Close(Customer(2)),
      Close(Agent),
      Reopen(Customer(1)),
      Reopen(Customer(2)),
      Reopen(Agent),
    ],
  )
}

let testPayloadsByPosition = () => {
  let xs: array<act> = Values.all(~ints=[5])
  // 1 + 3 + 3 x 2 x 2 + 1
  Test.equal(xs->Array.length, 17)
  Test.equal(
    xs->Array.slice(0, 7),
    [
      SignOut,
      Invite(Owner),
      Invite(A),
      Invite(B),
      Accept(Owner, Mb0, false),
      Accept(Owner, Mb0, true),
      Accept(Owner, Mb1, false),
    ],
  )
  Test.equal(xs->Array.slice(15, 17), [Accept(B, Mb1, true), Pay(5)])
}

let testRecordPayload = () => {
  let xs: array<move> = Values.all(~ints=[1, 2])
  Test.equal(
    xs,
    [
      Stay,
      Move({from: 1, dest: 1}),
      Move({from: 1, dest: 2}),
      Move({from: 2, dest: 1}),
      Move({from: 2, dest: 2}),
    ],
  )
}

let testRecord = () => {
  let xs: array<flag> = Values.all(~ints=[1, 2])
  Test.equal(
    xs,
    [
      {id: 1, on: false},
      {id: 1, on: true},
      {id: 2, on: false},
      {id: 2, on: true},
    ],
  )
}

let testOptionAndOptionalField = () => {
  let bools: array<option<bool>> = Values.all()
  Test.equal(bools, [None, Some(false), Some(true)])
  let xs: array<opts> = Values.all(~strings=["x"])
  Test.equal(
    xs,
    [
      {maybe: None},
      {maybe: None, note: "x"},
      {maybe: Some(false)},
      {maybe: Some(false), note: "x"},
      {maybe: Some(true)},
      {maybe: Some(true), note: "x"},
    ],
  )
}

let testOtherModuleAndGeneric = () => {
  let xs: array<order> = Values.all(~ints=[1, 2])
  Test.equal(
    xs,
    [
      OnOrder(1, Shop.Checkout),
      OnOrder(1, Shop.Cancel),
      OnOrder(2, Shop.Checkout),
      OnOrder(2, Shop.Cancel),
      Browse({items: false, more: false}),
      Browse({items: false, more: true}),
      Browse({items: true, more: false}),
      Browse({items: true, more: true}),
    ],
  )
}

let testStrings = () => {
  let xs: array<named> = Values.all(~strings=["s1", "s2"])
  Test.equal(
    xs,
    [
      Browser("s1", Shop.Checkout),
      Browser("s1", Shop.Cancel),
      Browser("s2", Shop.Checkout),
      Browser("s2", Shop.Cancel),
      System,
    ],
  )
}

let testOpaque = () => {
  let xs: array<Secret.t> = Values.all(~ints=[1, 2])
  Test.equal(xs->Array.map(Secret.show), ["Hidden(1)", "Hidden(2)", "Shown"])
}

// A type without an int needs no ints, and the trait can be called alone.
let testCountAndNth = () => {
  let w: Type.t<act> = Type.make()
  let d: Values.domain = {ints: [5], strings: []}
  Test.equal(Values.Values.count(w, d), 17)
  Test.equal(Values.Values.nth(w, d, 16), Pay(5))
  let requests: array<Shop.request> = Values.all()
  Test.equal(requests, [Shop.Checkout, Shop.Cancel])
}
"#;

#[test]
fn values_lists_every_small_value_of_a_type() {
    // FV8, D267 (ah), (ai): `Values.all`, a derive written in Hex in a
    // core module, lists every value of a type that asks for
    // `@deriving(Values)`: constructors in the order they are declared,
    // the first field changing slowest, ints and strings from the lists
    // given.
    let run = hex_test(
        "values-all",
        &[
            (
                "src/main.hex",
                "pub let main = (_args: array<string>): result<unit, Error.t> => Ok()\n",
            ),
            ("src/Domain.hex", VALUES_DOMAIN),
            ("src/Shop.hex", VALUES_SHOP),
            ("src/Secret.hex", VALUES_SECRET),
            ("src/Domain.test.hex", VALUES_TESTS),
        ],
        &[],
    );
    assert_eq!(run.stderr, "");
    assert_eq!(run.status, 0, "{}", run.stdout);
    assert_eq!(run.stdout, "ok    values-all  9 tests  <t>\n");
}

#[test]
fn values_with_an_empty_list_panics_with_what_to_pass() {
    // FV8: an `int` met with `~ints` empty would drop every constructor
    // that holds one, so it panics and says what to pass.
    let run = run(
        "values_empty",
        r#"@deriving(Values)
type actor = Customer(int) | Agent

pub let main = (_args: array<string>): result<unit, string> => {
  let xs: array<actor> = Values.all()
  Console.log(xs)
  Ok()
}
"#,
        &[],
    );
    assert_eq!(run.stdout, "");
    assert_eq!(run.status, 101, "{}", run.stderr);
    insta::assert_snapshot!(run.stderr);
}

/// Builds the package `dir` with `hex build`, `--release` in the
/// suite's release run, and runs its binary `name`; the directory goes.
fn build_package_and_run(dir: &Path, name: &str) -> Run {
    let built = build_command().current_dir(dir).output().unwrap();
    let (_, stderr) = text(&built);
    assert!(built.status.success(), "hex build failed:\n{stderr}");
    let output = Command::new(dir.join(name))
        .env("HEX_LEAK_CHECK", "1")
        .output()
        .expect("the program runs");
    let (stdout, stderr) = text(&output);
    let _ = std::fs::remove_dir_all(dir);
    Run {
        status: output.status.code().unwrap_or(-1),
        stdout,
        stderr,
    }
}

const DOC_ORDERS: &str = r#"/** The state of an order. */
@deriving(Doc)
pub type status =
  /** Nothing is paid yet; the cart can still change. */
  | Cart
  | Paid
  /**
   * Shipped, with its tracking code.
   *
   * See `track`.
   */
  | Shipped(string)
  /**
    Returned, and why:
      in the customer's words.
  */
  | Returned({why: string})
  /**   */
  | Lost

/** Only this module builds one. */
@deriving(Doc)
pub opaque type ticket =
  /** Opened by a customer. */
  | Opened
  | Closed

pub let opened = Opened
pub let ticketDoc = (t: ticket) => Doc.of(t)
"#;

const DOC_SHAPES: &str = r#"@deriving(Doc)
pub type shape =
  /** A point, with no size. */
  | Dot
  | Square(float)
"#;

const DOC_MAIN: &str = r#"@deriving(Doc)
type box<'a> =
  /** A box with one thing in it. */
  | Full('a)
  | Empty

let show = (doc: option<string>) => Console.log(doc)

pub let main = (_args: array<string>): result<unit, Error.t> => {
  show(Doc.of(Orders.Cart))
  show(Doc.of(Orders.Paid))
  show(Doc.of(Orders.Shipped("ab12")))
  show(Doc.of(Orders.Returned({why: "too small"})))
  show(Doc.of(Orders.Lost))
  show(Orders.ticketDoc(Orders.opened))
  show(Doc.of(Orders.opened))
  show(Doc.of(Full(Orders.Paid)))
  show(Doc.of(Full(1)))
  let empty: box<string> = Empty
  show(Doc.of(empty))
  show(Doc.of(Side.Shapes.Dot))
  show(Doc.of(Side.Shapes.Square(2.0)))
  Ok()
}
"#;

#[test]
fn doc_of_reads_the_doc_comment_of_a_constructor() {
    // FV13b, D267 (j), (aq): `Doc.of(value)`, a derive written in Hex in a core
    // module, gives the doc comment of the outermost constructor of a
    // value, as a hover shows it: on one line, on several, with `*` line
    // starts, with a payload, of a generic variant, of a type of another
    // module, of an opaque one, and of one in a dependency. Without one,
    // or with an empty one, it is `None`.
    let dir = test_package(
        "doc-of",
        &[
            ("src/main.hex", DOC_MAIN),
            ("src/Orders.hex", DOC_ORDERS),
            (
                "side/hex.toml",
                "[package]\nname = \"side\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n",
            ),
            ("side/src/Shapes.hex", DOC_SHAPES),
        ],
    );
    let toml = std::fs::read_to_string(dir.join("hex.toml")).unwrap();
    std::fs::write(
        dir.join("hex.toml"),
        format!("{toml}\n[dependencies]\nside = {{ path = \"side\" }}\n"),
    )
    .unwrap();
    let run = build_package_and_run(&dir, "doc-of");
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        concat!(
            "Some(\"Nothing is paid yet; the cart can still change.\")\n",
            "None\n",
            "Some(\"Shipped, with its tracking code.\\n\\nSee `track`.\")\n",
            "Some(\"Returned, and why:\\n  in the customer's words.\")\n",
            "None\n",
            "Some(\"Opened by a customer.\")\n",
            "Some(\"Opened by a customer.\")\n",
            "Some(\"A box with one thing in it.\")\n",
            "Some(\"A box with one thing in it.\")\n",
            "None\n",
            "Some(\"A point, with no size.\")\n",
            "None\n",
        )
    );
    assert_eq!(run.status, 0);
}

#[test]
fn derives_written_in_hex_read_the_doc_of_a_constructor() {
    // FV13b, D267 (j), (aq): `c.doc` in a derive written in Hex, read as a
    // property in `Constructors.list`, `find` and `match`, and with `c`
    // used whole, as a `Constructors.constructor`; a type of another
    // module and a generic one.
    let run = run(
        "derive_reads_doc",
        r#"pub trait Described = {
  let docs: Type.t<self> => array<(string, option<string>)>
  let docOf: (Type.t<self>, string) => option<option<string>>
  let whole: self => Constructors.constructor
  let all: Type.t<self> => array<Constructors.constructor>
}

pub derive Described for variant = {
  let docs = _ => Constructors.list(c => (c.name, c.doc))
  let docOf = (_, name) => Constructors.find(name, c => c.doc)
  let whole = value => Constructors.match(value, c => c)
  let all = _ => Constructors.list(c => c)
}

@deriving(Described)
type light<'a> =
  /** Stop. */
  | Red
  /**
   * Go, at
   * a speed.
   */
  | Green('a)
  | Off

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let w: Type.t<light<int>> = Type.make()
  Console.log(Described.docs(w))
  Console.log(Described.docOf(w, "Green"))
  Console.log(Described.docOf(w, "Off"))
  Console.log(Described.docOf(w, "Blue"))
  let c = Described.whole(Green(3))
  Console.log(`${c.name} ${Int.toString(c.index)} ${c.doc->Option.getOr("-")}`)
  Console.log(Described.all(w)->Array.map(c => c.doc))
  Ok()
}
"#,
        &[],
    );
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        concat!(
            "[(\"Red\", Some(\"Stop.\")), (\"Green\", Some(\"Go, at\\na speed.\")), ",
            "(\"Off\", None)]\n",
            "Some(Some(\"Go, at\\na speed.\"))\n",
            "Some(None)\n",
            "None\n",
            "Green 1 Go, at\na speed.\n",
            "[Some(\"Stop.\"), Some(\"Go, at\\na speed.\"), None]\n",
        )
    );
    assert_eq!(run.status, 0);
}

/// The types of a state for `Symmetry` (D267 (am)): every built-in type it
/// supports, a recursive variant, a generic record with an optional field,
/// and two groups of ids, members and orders.
const SYMMETRY_DOMAIN: &str = r##"@deriving(Symmetry)
pub type member = M1 | M2 | M3

@deriving(Symmetry)
pub type order = Order(int)

@deriving(Symmetry)
pub type rec node = Leaf(member) | Branch(array<node>)

@deriving(Symmetry)
pub type box<'a> = {item: 'a, note?: string}

@deriving(Symmetry)
pub type t = {
  held: Map.t<member, int>,
  token: option<member>,
  owners: Map.t<order, member>,
  pairs: Set.t<(member, order)>,
  last: (member, string, float),
  outcome: result<member, string>,
  flags: array<bool>,
  done: unit,
  tree: node,
  boxed: box<order>,
}

pub let members = [M1, M2, M3]

pub let orders = [Order(1), Order(2)]
"##;

/// The round trip of each type, and the key of every renaming of a state.
const SYMMETRY_TESTS: &str = r##"let back = (value: 'a): 'a where 'a: Symmetry.Rename => {
  let w: Type.t<'a> = Type.make()
  Symmetry.Rename.fromTree(w, Symmetry.Rename.toTree(value))
}

let state: t = {
  held: Map.fromEntries([(M2, 1), (M3, 2)]),
  token: Some(M3),
  owners: Map.fromEntries([(Order(2), M3), (Order(1), M2)]),
  pairs: Set.fromArray([(M2, Order(2)), (M3, Order(1))]),
  last: (M3, "x", 1.5),
  outcome: Ok(M2),
  flags: [true, false],
  done: (),
  tree: Branch([Leaf(M3), Branch([Leaf(M2)])]),
  boxed: {item: Order(2), note: "n"},
}

// Every value comes back equal from its tree.
let testRoundTrip = () => {
  Test.equal(back(7), 7)
  Test.equal(back(-1.25), -1.25)
  Test.equal(back(Float.nan), Float.nan)
  Test.equal(back(true), true)
  Test.equal(back("ä b"), "ä b")
  Test.equal(back(()), ())
  Test.equal(back(Some(M2)), Some(M2))
  let none: option<member> = None
  Test.equal(back(none), none)
  let bad: result<int, string> = Error("e")
  Test.equal(back(bad), bad)
  Test.equal(back([Order(3), Order(1)]), [Order(3), Order(1)])
  Test.equal(back((M1, 2)), (M1, 2))
  Test.equal(back((M1, "a", false)), (M1, "a", false))
  Test.equal(back(Set.fromArray([M3, M1])), Set.fromArray([M1, M3]))
  Test.equal(back(Map.fromEntries([(M2, "b")])), Map.fromEntries([(M2, "b")]))
  let plain: box<int> = {item: 1}
  Test.equal(back(plain), plain)
  Test.equal(back(state), state)
}

let rec renamedNode = (n: node, m: member => member): node =>
  switch n {
  | Leaf(x) => Leaf(m(x))
  | Branch(xs) => Branch(xs->Array.map(x => renamedNode(x, m)))
  }

// `state` with the members renamed by `m` and the orders by `o`.
let renamedBy = (s: t, m: member => member, o: order => order): t => {
  held: Map.fromEntries(s.held->Map.entries->Array.map(((k, v)) => (m(k), v))),
  token: s.token->Option.map(m),
  owners: Map.fromEntries(
    s.owners->Map.entries->Array.map(((k, v)) => (o(k), m(v))),
  ),
  pairs: Set.fromArray(s.pairs->Set.values->Array.map(((a, b)) => (m(a), o(b)))),
  last: {
    let (a, b, c) = s.last
    (m(a), b, c)
  },
  outcome: s.outcome->Result.map(m),
  flags: s.flags,
  done: s.done,
  tree: renamedNode(s.tree, m),
  boxed: {...s.boxed, item: o(s.boxed.item)},
}

// `xs[i]` becomes `xs[order[i]]`.
let by = (xs: array<'a>, order: array<int>): ('a => 'a) where 'a: Eq => x =>
  switch xs->Array.indexOf(x) {
  | Some(i) => xs->Array.unsafeGet(order->Array.unsafeGet(i))
  | None => x
  }

let memberOrders = [[0, 1, 2], [0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]]

let groups = [Symmetry.ids(members), Symmetry.ids(orders)]

// Members that sit alike, which only trying both orders tells apart: the
// pairs say which order each holds.
let tied: t = {
  ...state,
  held: Map.fromEntries([(M1, 5), (M3, 5)]),
  token: None,
  owners: Map.make(),
  pairs: Set.fromArray([(M1, Order(2)), (M3, Order(1))]),
  last: (M2, "x", 1.5),
  outcome: Error("e"),
  tree: Branch([]),
}

// Every renaming of the members and the orders gives one form, which is
// a renaming of the state, and its own form.
let testOneFormForEveryRenaming = () => {
  let key: t => t = Symmetry.key(groups)
  for start in [state, tied] {
    let first = key(start)
    let mut forms = []
    for mo in memberOrders {
      for oo in [[0, 1], [1, 0]] {
        let s = renamedBy(start, by(members, mo), by(orders, oo))
        forms->Array.push(key(s))
        Test.equal(Symmetry.canonical(s, groups), first)
      }
    }
    Test.equal(forms->Array.every(f => f == first), true)
    Test.equal(key(first), first)
    let isRenaming = memberOrders->Array.some(mo =>
      [[0, 1], [1, 0]]->Array.some(oo =>
        renamedBy(start, by(members, mo), by(orders, oo)) == first))
    Test.equal(isRenaming, true)
  }
}

// A state that is its own form comes back as it is; one that holds no id
// too.
let testNothingRenamed = () => {
  let key: t => t = Symmetry.key(groups)
  let form = key(state)
  Test.equal(Symmetry.canonical(form, groups), form)
  let empty: t = {
    held: Map.make(),
    token: None,
    owners: Map.make(),
    pairs: Set.make(),
    last: (M1, "", 0.0),
    outcome: Error("none"),
    flags: [],
    done: (),
    tree: Branch([]),
    boxed: {item: Order(9)},
  }
  Test.equal(key(empty), {...empty, last: (M1, "", 0.0)})
}

// Two groups at once: each is renamed on its own, so two states that need
// different renamings of the members and of the orders get one key, and
// two that differ in what an order holds do not.
let testTwoGroups = () => {
  let key: t => t = Formal.symmetric(groups)
  let a = renamedBy(state, by(members, [2, 0, 1]), by(orders, [0, 1]))
  let b = renamedBy(state, by(members, [1, 2, 0]), by(orders, [1, 0]))
  Test.equal(key(a), key(b))
  let c = {...state, owners: Map.fromEntries([(Order(1), M3), (Order(2), M3)])}
  Test.equal(key(c) == key(state), false)
  let onlyMembers: t => t = Formal.symmetric([Symmetry.ids(members)])
  Test.equal(onlyMembers(a) == onlyMembers(b), false)
}
"##;

/// Two types named `id`, in two modules.
const SYMMETRY_LEFT: &str = "@deriving(Symmetry)\npub type id = X | Y\n";
const SYMMETRY_RIGHT: &str = "@deriving(Symmetry)\npub type id = P | Q\n";

/// Each mistake in the groups, and what it panics with.
const SYMMETRY_ERRORS: &str = r##"@deriving(Symmetry)
type both = {left: Left.id, right: Right.id}

@deriving(Symmetry)
type few = {held: array<Domain.member>}

// What each mistake panics with, one a line.
let testMistakes = () => {
  let says = (what: string, f: () => 'a) =>
    switch Task.isolate(f) {
    | Ok(_) => Console.log(`${what}: no panic`)
    | Error(e) => Console.log(`${what}: ${e.message}`)
    }
  let none: array<Domain.member> = []
  says("empty", () => Symmetry.ids(none))
  says("twice", () => Symmetry.ids([Domain.Order(1), Domain.Order(1)]))
  says("int", () => Symmetry.ids([1, 2]))
  says("option", () => Symmetry.ids([Some(Domain.M1), None]))
  says("two groups", () => {
    let key: Domain.t => Domain.t = Formal.symmetric([
      Symmetry.ids([Domain.M1, Domain.M2]),
      Symmetry.ids([Domain.M2, Domain.M3]),
    ])
    key
  })
  says("not held", () => {
    let key: few => few = Formal.symmetric([Symmetry.ids(Domain.orders)])
    key
  })
  says("one name", () => {
    let key: both => both = Formal.symmetric([Symmetry.ids([Left.X, Left.Y])])
    key
  })
}
"##;

#[test]
fn symmetry_gives_one_form_to_every_renaming() {
    // FV16b, D267 (am): `Symmetry`, a derive written in Hex in a core
    // module, turns a value into a tree and back (every supported type
    // comes back equal), and `Symmetry.canonical` gives every renaming of
    // the ids of its groups one form, a renaming of the state, which is
    // its own form; members that sit alike are told apart by trying both
    // orders. Two groups are renamed each on its own.
    let run = hex_test(
        "symmetry-key",
        &[
            (
                "src/main.hex",
                "pub let main = (_args: array<string>): result<unit, Error.t> => Ok()\n",
            ),
            ("src/Domain.hex", SYMMETRY_DOMAIN),
            ("src/Domain.test.hex", SYMMETRY_TESTS),
        ],
        &[],
    );
    assert_eq!(run.stderr, "");
    assert_eq!(run.status, 0, "{}", run.stdout);
    assert_eq!(run.stdout, "ok    symmetry-key  4 tests  <t>\n");
}

#[test]
fn symmetry_mistakes_panic_with_what_to_change() {
    // FV16b: an empty group, an id given twice, a value of a built-in type,
    // an id in two groups, a group the state cannot hold, and two types of
    // one name in the state each panic with what to change; `Symmetry`
    // tells types apart by name only, so the last is never a silent merge.
    let run = hex_test(
        "symmetry-mistakes",
        &[
            (
                "src/main.hex",
                "pub let main = (_args: array<string>): result<unit, Error.t> => Ok()\n",
            ),
            ("src/Domain.hex", SYMMETRY_DOMAIN),
            ("src/Left.hex", SYMMETRY_LEFT),
            ("src/Right.hex", SYMMETRY_RIGHT),
            ("src/Errors.test.hex", SYMMETRY_ERRORS),
        ],
        &["-run", "testMistakes"],
    );
    assert_eq!(run.stderr, "");
    assert_eq!(run.status, 0, "{}", run.stdout);
    insta::assert_snapshot!(run.stdout);
}

#[test]
fn derives_written_in_hex_round_trip_variants() {
    // T408: a value encoded and decoded again by derives written in Hex is
    // the same value: nested variants, `option`, a generic `box<'a>`, and a
    // recursive variant; and decoding says where it failed.
    let run = run(
        "derives_in_hex_round_trip",
        r#"type rec value =
  | Num(int)
  | Text(string)
  | List(array<value>)
  | Obj(array<(string, value)>)
  | Tag(string, array<value>)

pub trait Encode = { let encode: self => value }
pub trait Decode = { let decode: value => result<self, string> }

impl Encode for int = { let encode = n => Num(n) }
impl Encode for string = { let encode = s => Text(s) }
impl Encode for array<'a> where 'a: Encode = {
  let encode = xs => List(xs->Array.map(x => Encode.encode(x)))
}
impl Encode for option<'a> where 'a: Encode = {
  let encode = o =>
    switch o {
    | Some(x) => Tag("Some", [Encode.encode(x)])
    | None => Tag("None", [])
    }
}

impl Decode for int = {
  let decode = v =>
    switch v {
    | Num(n) => Ok(n)
    | _ => Error("expected a number")
    }
}
impl Decode for string = {
  let decode = v =>
    switch v {
    | Text(s) => Ok(s)
    | _ => Error("expected a text")
    }
}
impl Decode for array<'a> where 'a: Decode = {
  let decode = v =>
    switch v {
    | List(xs) => xs->Array.map(x => Decode.decode(x))->Result.all
    | _ => Error("expected a list")
    }
}
impl Decode for option<'a> where 'a: Decode = {
  let decode = v =>
    switch v {
    | Tag("None", []) => Ok(None)
    | Tag("Some", [x]) => Decode.decode(x)->Result.map(x => Some(x))
    | _ => Error("expected an option")
    }
}

let lookup = (pairs: array<(string, value)>, name: string): option<value> =>
  pairs->Array.find(((k, _)) => k == name)->Option.map(((_, v)) => v)

pub derive Encode for record where 'field: Encode = {
  let encode = value => Obj(Fields.map(value, f => (f.name, Encode.encode(f.value))))
}

pub derive Decode for record where 'field: Decode = {
  let decode = v =>
    switch v {
    | Obj(pairs) =>
      Fields.tryBuild(f => {
        let found = lookup(pairs, f.name)->Option.okOr(`${self.name}: no ${f.name}`)?
        Decode.decode(found)
      })
    | _ => Error(`${self.name}: expected an object`)
    }
}

pub derive Encode for variant where 'field: Encode = {
  let encode = value =>
    Constructors.match(value, c => Tag(c.name, Fields.map(c, f => Encode.encode(f.value))))
}

pub derive Decode for variant where 'field: Decode = {
  let decode = v =>
    switch v {
    | Tag(name, args) => {
        let found = Constructors.find(name, c =>
          Fields.tryBuild(c, f => {
            let arg = args->Array.at(f.index)->Option.okOr(`${c.name}: no ${f.name}`)?
            Decode.decode(arg)
          }))
        found->Option.getOr(Error(`${self.name}: no constructor ${name}`))
      }
    | _ => Error(`${self.name}: expected a tag`)
    }
}

@deriving(Encode, Decode)
type color = Red | Green | Rgb(int, int, int)

@deriving(Encode, Decode)
type rec shape =
  | Dot
  | Circle({radius: int, color: color})
  | Group(array<shape>)
  | Label({text: string, size: option<int>})

@deriving(Encode, Decode)
type box<'a> = Empty | Full('a)

@deriving(Encode, Decode)
type scene = {name: string, shapes: array<shape>, focus: box<shape>, note: option<string>}

pub let main = (_args: array<string>): result<unit, string> => {
  let scene = {
    name: "s",
    shapes: [
      Dot,
      Circle({radius: 2, color: Rgb(1, 2, 3)}),
      Group([Dot, Circle({radius: 1, color: Red})]),
      Label({text: "hi", size: None}),
      Label({text: "yo", size: Some(9)}),
    ],
    focus: Full(Group([])),
    note: Some("n"),
  }
  let encoded = Encode.encode(scene)
  let back: scene = Decode.decode(encoded)?
  Console.log(back == scene)
  let boxes: array<box<color>> = [Empty, Full(Green)]
  let again: array<box<color>> = Decode.decode(Encode.encode(boxes))?
  Console.log(again == boxes)
  let bad: result<shape, string> = Decode.decode(Tag("Circle", [Num(1)]))
  Console.log(bad)
  let unknown: result<color, string> = Decode.decode(Tag("Blue", []))
  Console.log(unknown)
  let missing: result<scene, string> = Decode.decode(Obj([("name", Text("x"))]))
  Console.log(missing)
  Ok()
}
"#,
        &[],
    );
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        concat!(
            "true\n",
            "true\n",
            "Error(\"Circle: no color\")\n",
            "Error(\"color: no constructor Blue\")\n",
            "Error(\"scene: no shapes\")\n",
        )
    );
    assert_eq!(run.status, 0);
}

#[test]
fn derived_encode_counts_what_hand_written_encode_counts() {
    // T410 (D329): a derive written in Hex, unrolled for a record, does
    // at run time what the same `impl` written by hand does: the counts of
    // `HEX_STATS` (allocations, bytes, reference counts) are the same, for
    // a thousand records with a number, a string and an optional field.
    let common = "pub trait Encode = { let encode: self => Json.t }\n\
         impl Encode for int = { let encode = n => Json.int(n) }\n\
         impl Encode for string = { let encode = s => Json.string(s) }\n";
    let main = "pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
         let mut total = 0\n  \
         for i in 1 to 1000 {\n    \
         let u = {id: i, name: `user ${i}`, note: if i % 2 == 0 { Some(\"x\") } else { None }}\n    \
         total = total + String.length(Json.print(Encode.encode(u)))\n  \
         }\n  \
         Console.log(total)\n  Ok()\n}\n";
    let derived = format!(
        "{common}pub derive Encode for record where 'field: Encode = {{\n  \
         let encode = value =>\n    \
         Json.object(Fields.map(value, f => (f.name, Encode.encode(f.value)),\n      \
         ~optional=f => (f.name, switch f.value {{ | Some(x) => Encode.encode(x) | None => Json.null }})))\n}}\n\
         @deriving(Encode)\ntype user = {{id: int, name: string, note: option<string>}}\n{main}"
    );
    let hand = format!(
        "{common}type user = {{id: int, name: string, note: option<string>}}\n\
         impl Encode for user = {{\n  \
         let encode = value =>\n    \
         Json.object([\n      \
         (\"id\", Encode.encode(value.id)),\n      \
         (\"name\", Encode.encode(value.name)),\n      \
         (\"note\", switch value.note {{ | Some(x) => Encode.encode(x) | None => Json.null }}),\n    \
         ])\n}}\n{main}"
    );
    let stats = |name: &str, source: &str| {
        let dir = workdir(name);
        let file = dir.join(format!("{name}.hex"));
        std::fs::write(&file, source).unwrap();
        let built = hex_build(&dir, &file);
        assert!(built.status.success(), "{}", text(&built).1);
        let output = Command::new(dir.join(name))
            .env("HEX_STATS", "1")
            .env("HEX_LEAK_CHECK", "1")
            .output()
            .unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        let (stdout, stderr) = text(&output);
        assert!(output.status.success(), "{stderr}");
        (stdout, stderr)
    };
    let derived = stats("derived_encode", &derived);
    let hand = stats("hand_encode", &hand);
    assert_eq!(derived.0, "39286\n");
    assert!(derived.1.starts_with("hex stats: "), "{}", derived.1);
    assert_eq!(derived, hand);
}

#[test]
fn changing_a_derive_compiles_its_types_again() {
    // T410 (D69): the cache keys a function by its code after the derive
    // is unrolled, so changing a derive in its own module compiles again
    // the instances of the types that ask for it, in another module, and
    // a build with nothing changed compiles nothing. Debug builds only:
    // the cache is Cranelift's.
    if release() {
        return;
    }
    let dir = workdir("derive-cache");
    std::fs::write(
        dir.join("hex.toml"),
        "[package]\nname = \"shapes\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n",
    )
    .unwrap();
    std::fs::create_dir_all(dir.join("src")).unwrap();
    let encode = |name: &str| {
        format!(
            "pub trait Encode = {{ let encode: self => Json.t }}\n\
             impl Encode for int = {{ let encode = n => Json.int(n) }}\n\
             pub derive Encode for record where 'field: Encode = {{\n  \
             let encode = value => Json.object(Fields.map(value, f => ({name}, Encode.encode(f.value))))\n}}\n"
        )
    };
    std::fs::write(dir.join("src/codec.hex"), encode("f.name")).unwrap();
    std::fs::write(
        dir.join("src/main.hex"),
        "@deriving(Codec.Encode)\ntype point = {x: int, y: int}\n\
         @deriving(Codec.Encode)\ntype size = {width: int}\n\
         pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
         Console.log(Json.print(Codec.Encode.encode({x: 1, y: 2})))\n  \
         Console.log(Json.print(Codec.Encode.encode({width: 3})))\n  Ok()\n}\n",
    )
    .unwrap();
    let build = || {
        let built = build_command()
            .current_dir(&dir)
            .env("HEX_BUILD_STATS", "1")
            .output()
            .unwrap();
        let (_, stderr) = text(&built);
        assert!(built.status.success(), "{stderr}");
        let compiled: usize = (stderr.lines())
            .find_map(|line| line.strip_prefix("hex: shapes: "))
            .and_then(|line| line.split_whitespace().next())
            .and_then(|n| n.parse().ok())
            .unwrap_or_else(|| panic!("no statistics:\n{stderr}"));
        let ran = Command::new(dir.join("shapes")).output().unwrap();
        (compiled, text(&ran).0)
    };
    let (first, printed) = build();
    assert!(first > 0);
    assert_eq!(printed, "{\"x\":1,\"y\":2}\n{\"width\":3}\n");
    assert_eq!(build(), (0, printed.clone()));
    std::fs::write(
        dir.join("src/codec.hex"),
        encode("String.toUpperCase(f.name)"),
    )
    .unwrap();
    let (again, printed) = build();
    assert_eq!(printed, "{\"X\":1,\"Y\":2}\n{\"WIDTH\":3}\n");
    // The two instances, and nothing like the whole program.
    assert!((2..first).contains(&again), "{again} of {first}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn env_load_reads_text_strictly() {
    // T417 (D156 (3)) through T418: the readers of the basic types read a
    // variable's text strictly. A whole number is plain decimal within its
    // type's range (each type's edges), a float a JSON number that is
    // finite (`NaN`, infinities and `1e999` refused, `-0` kept), a `bool`
    // `true` or `false`, a `string` as it is, and a `Json.t` a string. An
    // empty variable is not set; an array, a nested record and a variant
    // are not read from text.
    let run = run(
        "env_load_text",
        r#"@deriving(Json, Validate)
type one<'a> = {value: 'a}

@deriving(Json, Validate)
type opt = {value?: int}

@deriving(Json)
type inner = {a: int}

@deriving(Json, Validate)
type nested = {value: inner}

@deriving(Json, Validate)
type list = {value: array<int>}

@deriving(Json)
type mode = Fast | Slow

@deriving(Json, Validate)
type pick = {value: mode}

let load = (text: string): result<'a, Env.loadError> where 'a: Json.Codec, 'a: Validate.Rules =>
  Env.withVars([("VALUE", text)], () => Env.load())

let row = (label: string, text: string, r: result<one<'a>, Env.loadError>) where 'a: Show =>
  switch r {
  | Ok(o) => Console.log(`${label} ${text}: ${o.value}`)
  | Error(e) => Console.log(`${label} ${text}: ${e}`)
  }

let int = (t: string): result<one<int>, Env.loadError> => load(t)
let float = (t: string): result<one<float>, Env.loadError> => load(t)
let f32 = (t: string): result<one<f32>, Env.loadError> => load(t)
let bool = (t: string): result<one<bool>, Env.loadError> => load(t)
let string = (t: string): result<one<string>, Env.loadError> => load(t)
let i8 = (t: string): result<one<i8>, Env.loadError> => load(t)
let u8 = (t: string): result<one<u8>, Env.loadError> => load(t)
let i16 = (t: string): result<one<i16>, Env.loadError> => load(t)
let u16 = (t: string): result<one<u16>, Env.loadError> => load(t)
let i32 = (t: string): result<one<i32>, Env.loadError> => load(t)
let u32 = (t: string): result<one<u32>, Env.loadError> => load(t)
let i64 = (t: string): result<one<i64>, Env.loadError> => load(t)
let u64 = (t: string): result<one<u64>, Env.loadError> => load(t)
let i128 = (t: string): result<one<i128>, Env.loadError> => load(t)
let u128 = (t: string): result<one<u128>, Env.loadError> => load(t)
let json = (t: string): result<one<Json.t>, Env.loadError> => load(t)

pub let main = (_args: array<string>): result<unit, Error.t> => {
  for t in ["8080", "-1", "0", "-0", "9223372036854775807", "08080", "1e3", "8080 ", " 1", "+1", "1.0", "", "-", "99999999999999999999"] { row("int", t, int(t)) }
  for t in ["1.5", "-0", "1e3", "2E-2", "0.1", "NaN", "Infinity", "-Infinity", "1e999", ".5", "1.", "01", "0x10", "1 "] { row("float", t, float(t)) }
  for t in ["1.5", "3.5e38", "1e39"] { row("f32", t, f32(t)) }
  for t in ["true", "false", "TRUE", "1", "yes"] { row("bool", t, bool(t)) }
  for t in [" a b ", "08080", "true"] { row("string", t, string(t)) }
  for t in ["-128", "127", "-129", "128"] { row("i8", t, i8(t)) }
  for t in ["0", "255", "256", "-1", "300"] { row("u8", t, u8(t)) }
  for t in ["-32768", "32767", "32768"] { row("i16", t, i16(t)) }
  for t in ["65535", "65536"] { row("u16", t, u16(t)) }
  for t in ["-2147483648", "2147483648"] { row("i32", t, i32(t)) }
  for t in ["4294967295", "4294967296"] { row("u32", t, u32(t)) }
  for t in ["-9223372036854775808", "9223372036854775808"] { row("i64", t, i64(t)) }
  for t in ["18446744073709551615", "18446744073709551616", "-1", "010"] { row("u64", t, u64(t)) }
  for t in ["-170141183460469231731687303715884105728", "170141183460469231731687303715884105728", "1e3"] { row("i128", t, i128(t)) }
  for t in ["340282366920938463463374607431768211455", "340282366920938463463374607431768211456", "-1"] { row("u128", t, u128(t)) }
  for t in ["x", "{\"a\":1}"] { row("Json.t", t, json(t)) }
  let none: result<opt, Env.loadError> = Env.withVars([], () => Env.load())
  Console.log(`opt unset: ${none}`)
  let empty: result<opt, Env.loadError> = Env.withVars([("VALUE", "")], () => Env.load())
  Console.log(`opt empty: ${empty}`)
  let n: result<nested, Env.loadError> = load("1")
  Console.log(`nested: ${n}`)
  let l: result<list, Env.loadError> = load("1,2")
  Console.log(`array: ${l}`)
  let p: result<pick, Env.loadError> = load("Fast")
  Console.log(`variant: ${p}`)
  Ok()
}
"#,
        &[],
    );
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        concat!(
            "int 8080: 8080\n",
            "int -1: -1\n",
            "int 0: 0\n",
            "int -0: 0\n",
            "int 9223372036854775807: 9223372036854775807\n",
            "int 08080: environment: VALUE: expected int, found \"08080\"\n",
            "int 1e3: environment: VALUE: expected int, found \"1e3\"\n",
            "int 8080 : environment: VALUE: expected int, found \"8080 \"\n",
            "int  1: environment: VALUE: expected int, found \" 1\"\n",
            "int +1: environment: VALUE: expected int, found \"+1\"\n",
            "int 1.0: environment: VALUE: expected int, found \"1.0\"\n",
            "int : environment: VALUE: missing\n",
            "int -: environment: VALUE: expected int, found \"-\"\n",
            "int 99999999999999999999: environment: VALUE: expected int, found \"99999999999999999999\"\n",
            "float 1.5: 1.5\n",
            "float -0: -0.0\n",
            "float 1e3: 1000.0\n",
            "float 2E-2: 0.02\n",
            "float 0.1: 0.1\n",
            "float NaN: environment: VALUE: expected float, found \"NaN\"\n",
            "float Infinity: environment: VALUE: expected float, found \"Infinity\"\n",
            "float -Infinity: environment: VALUE: expected float, found \"-Infinity\"\n",
            "float 1e999: environment: VALUE: expected float, found \"1e999\"\n",
            "float .5: environment: VALUE: expected float, found \".5\"\n",
            "float 1.: environment: VALUE: expected float, found \"1.\"\n",
            "float 01: environment: VALUE: expected float, found \"01\"\n",
            "float 0x10: environment: VALUE: expected float, found \"0x10\"\n",
            "float 1 : environment: VALUE: expected float, found \"1 \"\n",
            "f32 1.5: 1.5\n",
            "f32 3.5e38: environment: VALUE: expected f32, found \"3.5e38\"\n",
            "f32 1e39: environment: VALUE: expected f32, found \"1e39\"\n",
            "bool true: true\n",
            "bool false: false\n",
            "bool TRUE: environment: VALUE: expected bool (true or false), found \"TRUE\"\n",
            "bool 1: environment: VALUE: expected bool (true or false), found \"1\"\n",
            "bool yes: environment: VALUE: expected bool (true or false), found \"yes\"\n",
            "string  a b :  a b \n",
            "string 08080: 08080\n",
            "string true: true\n",
            "i8 -128: -128\n",
            "i8 127: 127\n",
            "i8 -129: environment: VALUE: expected i8 (-128 to 127), found \"-129\"\n",
            "i8 128: environment: VALUE: expected i8 (-128 to 127), found \"128\"\n",
            "u8 0: 0\n",
            "u8 255: 255\n",
            "u8 256: environment: VALUE: expected u8 (0 to 255), found \"256\"\n",
            "u8 -1: environment: VALUE: expected u8 (0 to 255), found \"-1\"\n",
            "u8 300: environment: VALUE: expected u8 (0 to 255), found \"300\"\n",
            "i16 -32768: -32768\n",
            "i16 32767: 32767\n",
            "i16 32768: environment: VALUE: expected i16 (-32768 to 32767), found \"32768\"\n",
            "u16 65535: 65535\n",
            "u16 65536: environment: VALUE: expected u16 (0 to 65535), found \"65536\"\n",
            "i32 -2147483648: -2147483648\n",
            "i32 2147483648: environment: VALUE: expected i32 (-2147483648 to 2147483647), found \"2147483648\"\n",
            "u32 4294967295: 4294967295\n",
            "u32 4294967296: environment: VALUE: expected u32 (0 to 4294967295), found \"4294967296\"\n",
            "i64 -9223372036854775808: -9223372036854775808\n",
            "i64 9223372036854775808: environment: VALUE: expected i64, found \"9223372036854775808\"\n",
            "u64 18446744073709551615: 18446744073709551615\n",
            "u64 18446744073709551616: environment: VALUE: expected u64, found \"18446744073709551616\"\n",
            "u64 -1: environment: VALUE: expected u64, found \"-1\"\n",
            "u64 010: environment: VALUE: expected u64, found \"010\"\n",
            "i128 -170141183460469231731687303715884105728: -170141183460469231731687303715884105728\n",
            "i128 170141183460469231731687303715884105728: environment: VALUE: expected i128, found \"170141183460469231731687303715884105728\"\n",
            "i128 1e3: environment: VALUE: expected i128, found \"1e3\"\n",
            "u128 340282366920938463463374607431768211455: 340282366920938463463374607431768211455\n",
            "u128 340282366920938463463374607431768211456: environment: VALUE: expected u128, found \"340282366920938463463374607431768211456\"\n",
            "u128 -1: environment: VALUE: expected u128, found \"-1\"\n",
            "Json.t x: \"x\"\n",
            "Json.t {\"a\":1}: \"{\\\"a\\\":1}\"\n",
            "opt unset: Ok({value: None})\n",
            "opt empty: Ok({value: None})\n",
            "nested: Error(environment: VALUE: expected object, found text, from which only a number, a bool or a string is read)\n",
            "array: Error(environment: VALUE: expected array, found text, from which only a number, a bool or a string is read)\n",
            "variant: Error(environment: VALUE: expected string or object, found text, from which only a number, a bool or a string is read)\n",
        )
    );
    assert_eq!(run.status, 0);
}

#[test]
fn env_load_reports_and_stops() {
    // T418 (D156, D339): `Env.all` sorted, through `withVars`; `Env.load`
    // with names in upper snake case (others not seen), the first read
    // error, then every rule broken, each with its variable; and a
    // program whose `main` stops at `Env.load()?` with status 1 before
    // it serves anything.
    let source = r#"@deriving(Json, Validate)
type config = {
  @min(1) @max(65535) port: int,
  @url databaseUrl: string,
  @minLength(2) http2Name?: string,
  debug?: bool,
}

let try = (vars: array<(string, string)>) => {
  let r: result<config, Env.loadError> = Env.withVars(vars, () => Env.load())
  switch r {
  | Ok(c) => Console.log(c)
  | Error(Env.Invalid(errors)) => Console.log(`invalid ${Array.length(errors)}: ${Env.Invalid(errors)}`)
  | Error(e) => Console.log(`${e}`)
  }
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(Env.withVars([("B", "2"), ("A", "1"), ("a", "3")], () => Env.all()))
  try([("PORT", "8080"), ("DATABASE_URL", "https://db"), ("DEBUG", "true"), ("port", "1"), ("HTTP2_NAME", "ab")])
  try([("PORT", "8080"), ("database_url", "https://db")])
  try([("PORT", "x"), ("DATABASE_URL", "")])
  try([("PORT", "0"), ("DATABASE_URL", "db"), ("HTTP2_NAME", "a"), ("DEBUG", "")])
  let config: config = Env.load()?
  Console.log(`serving on ${config.port}`)
  Ok()
}
"#;
    let dir = workdir("env_load_stops");
    let file = dir.join("env_load_stops.hex");
    std::fs::write(&file, source).unwrap();
    let run = run_built_env(
        &dir,
        &file,
        &[],
        &[],
        &[("PORT", "70000"), ("DATABASE_URL", "https://db")],
    );
    assert_eq!(
        run.stdout,
        concat!(
            "Map.fromEntries([(\"A\", \"1\"), (\"B\", \"2\"), (\"a\", \"3\")])\n",
            "{port: 8080, databaseUrl: \"https://db\", http2Name: Some(\"ab\"), debug: Some(true)}\n",
            "environment: DATABASE_URL: missing\n",
            "environment: PORT: expected int, found \"x\"\n",
            "invalid 3: environment: PORT: must be at least 1; ",
            "DATABASE_URL: must be an http or https URL; HTTP2_NAME: must have at least 2 characters\n",
        )
    );
    assert_eq!(
        run.stderr,
        "error: environment: PORT: must be at most 65535\n"
    );
    assert_eq!(run.status, 1);
}

#[test]
fn validate_checks_every_rule() {
    // T416 (D154, D338): `@deriving(Validate)` from `hex/validate`, a
    // derive written in Hex. Every rule, with its default message and one
    // replaced by `~message=`; every error collected, in the order of the
    // fields and, for one field, of the rules in `Validate`; a `@with`
    // on the type last, at `$`; `@nested` into a record, an `array` (with
    // `[i]`) and an `option`; an optional field checked only when it holds
    // a value; lengths in characters; and the errors as JSON.
    let run = run(
        "validate_rules",
        r#"@deriving(Json, Validate)
type tag = {@minLength(2) name: string}

let slug = (s: string): result<unit, string> =>
  if String.includes(s, " ") { Error("no spaces") } else { Ok() }

@deriving(Json, Validate)
@with((s: signup) =>
  if s.password == s.confirm { Ok() } else { Error("passwords differ") })
type signup = {
  @nonEmpty @minLength(2) @maxLength(5) name: string,
  @min(13, ~message="too young") @max(130) age: int,
  @min(0.5) @max(2.0) ratio: float,
  @email contact?: string,
  @url site?: string,
  @pattern("^[a-z-]+$") @with(slug) handle: string,
  @oneOf(["a", "b"]) kind: string,
  @oneOf([1, 2]) level: int,
  @maxLength(2) @nested tags: array<tag>,
  @nested main?: tag,
  @nonEmpty(~message="say something") note?: string,
  password: string,
  confirm: string,
}

@deriving(Validate)
type tagged = {@nested tags: array<tag>}

let show = (r: result<signup, Validate.errors>) =>
  switch r {
  | Ok(_) => Console.log("ok")
  | Error(errors) => for e in errors { Console.log(`${e.path} ${e.rule}: ${e.message}`) }
  }

pub let main = (_args: array<string>): result<unit, Error.t> => {
  show(Validate.check({
    name: "",
    age: 9,
    ratio: 3.0,
    contact: "ana@",
    site: "ftp://example.com",
    handle: "A b",
    kind: "c",
    level: 3,
    tags: [{name: "ok"}, {name: "x"}, {name: "éé"}],
    main: {name: "y"},
    note: "",
    password: "a",
    confirm: "b",
  }))
  Console.log("--")
  show(Validate.check({
    name: "héllo",
    age: 13,
    ratio: 0.5,
    contact: "ana@example.com",
    site: "https://example.com",
    handle: "a-b",
    kind: "a",
    level: 2,
    tags: [],
    password: "p",
    confirm: "p",
  }))
  let one: tagged = {tags: [{name: ""}]}
  let errors = switch Validate.check(one) {
  | Ok(_) => []
  | Error(e) => e
  }
  Console.log(Json.print(Json.toJson(errors)))
  Console.log(Validate.isEmail("a.b+c@example.co") && !Validate.isEmail("a@b@c"))
  Ok()
}
"#,
        &[],
    );
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        concat!(
            "$.name nonEmpty: must not be empty\n",
            "$.name minLength: must have at least 2 characters\n",
            "$.age min: too young\n",
            "$.ratio max: must be at most 2.0\n",
            "$.contact email: must be an email address\n",
            "$.site url: must be an http or https URL\n",
            "$.handle pattern: must match ^[a-z-]+$\n",
            "$.handle with: no spaces\n",
            "$.kind oneOf: must be one of \"a\", \"b\"\n",
            "$.level oneOf: must be one of 1, 2\n",
            "$.tags maxLength: must have at most 2 items\n",
            "$.tags[1].name minLength: must have at least 2 characters\n",
            "$.main.name minLength: must have at least 2 characters\n",
            "$.note nonEmpty: say something\n",
            "$ with: passwords differ\n",
            "--\n",
            "ok\n",
            "[{\"path\":\"$.tags[0].name\",\"rule\":\"minLength\",",
            "\"message\":\"must have at least 2 characters\"}]\n",
            "true\n",
        )
    );
    assert_eq!(run.status, 0);
}

#[test]
fn derive_attributes_take_labeled_arguments() {
    // T458 (D338 (a)): an attribute's function may have labeled
    // parameters, given as `~label=value` after the positional ones; an
    // optional one left out takes its default, computed in the function,
    // and one given in any order goes to its parameter. Before T458 the
    // default was not filled, and Cranelift refused the call.
    let run = run(
        "derive_labeled_attributes",
        r#"pub trait Check = { let check: self => array<string> }

pub derive Check for record = {
  @attribute(Field, OptionalField)
  let min = (n: 'field, ~message: string="too small", ~code: int=0): ('field => option<string>)
    where 'field: Ord =>
    v => if v < n { Some(`${message} (${Int.toString(code)})`) } else { None }

  @attribute(Type)
  let title = (~name: string) => name

  let check = value => {
    let head = switch self.attrs.title { | Some(t) => t | None => self.name }
    Fields.fold(
      value,
      [],
      (out, f) =>
        switch f.attrs.min {
        | Some(rule) =>
          switch rule(f.value) { | Some(m) => Array.concat(out, [`${head}.${f.name}: ${m}`]) | None => out }
        | None => out
        },
      ~optional=(out, f) =>
        switch (f.attrs.min, f.value) {
        | (Some(rule), Some(v)) =>
          switch rule(v) { | Some(m) => Array.concat(out, [`${head}.${f.name}: ${m}`]) | None => out }
        | _ => out
        },
    )
  }
}

@deriving(Check)
@title(~name="Form")
type form = {
  @min(1) a: int,
  @min(1, ~message="a port") b: int,
  @min(1, ~code=7, ~message="both") c: int,
  @min("m", ~code=2) d: string,
  @min(5, ~message="optional") e?: int,
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(Check.check({a: 0, b: 0, c: 0, d: "a", e: 1}))
  Console.log(Check.check({a: 1, b: 1, c: 1, d: "z"}))
  Ok()
}
"#,
        &[],
    );
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        concat!(
            "[\"Form.a: too small (0)\", \"Form.b: a port (0)\", \"Form.c: both (7)\", ",
            "\"Form.d: too small (2)\", \"Form.e: optional (0)\"]\n",
            "[]\n",
        )
    );
    assert_eq!(run.status, 0);
}

#[test]
fn derive_attributes_written_in_hex() {
    // T409 (D329): the attributes of a derive written in Hex are read by
    // name where the type writes them, as `Some` of what the call gave, or
    // `None`: on the type (`self.attrs`), a field, an optional field
    // (`~optional`), a constructor (`c.attrs`) and a field of its inline
    // record; a function as an argument; a generic record; and those of
    // another derive, `f.attrs.Check.key`.
    let run = run(
        "derive_attributes",
        r#"pub trait Encode = { let encode: self => Json.t }
impl Encode for int = { let encode = n => Json.int(n) }
impl Encode for string = { let encode = s => Json.string(s) }

pub trait Check = { let check: self => array<string> }

pub derive Check for record where 'field: Encode = {
  @attribute(Field)
  let min: 'field => 'field = x => x

  @attribute(Field)
  let rule: ('field => bool) => ('field => bool) = f => f

  @attribute(OptionalField)
  let fallback: 'field => 'field = x => x

  @attribute(Type)
  let title: string => string = s => s

  @attribute(Field)
  let key: string => string = s => s

  let check = value => {
    let head = switch self.attrs.title { | Some(t) => t | None => self.name }
    Fields.map(
      value,
      f => {
        let ok = switch f.attrs.rule { | Some(r) => r(f.value) | None => true }
        let named = switch f.attrs.key { | Some(k) => k | None => f.name }
        `${head}.${named}: ${if ok { "ok" } else { "bad" }}`
      },
      ~optional=f =>
        switch f.value {
        | Some(_) => `${head}.${f.name}: set`
        | None => switch f.attrs.fallback {
          | Some(x) => `${head}.${f.name}: fallback ${Json.print(Encode.encode(x))}`
          | None => `${head}.${f.name}: none`
          }
        },
    )
  }
}

pub trait Tags = { let tags: self => array<string> }

pub derive Tags for record = {
  let tags = value => Fields.map(value, f => switch f.attrs.Check.key { | Some(k) => k | None => "-" })
}

pub derive Tags for variant = {
  @attribute(Constructor)
  let label: string => string = s => s

  let tags = value => Constructors.match(value, c => [switch c.attrs.label { | Some(l) => l | None => c.name }])
}

let isEmail = (s: string) => String.includes(s, "@")

@deriving(Check, Tags)
@title("Login")
type login = {
  @rule(isEmail) @key("mail") email: string,
  @min(3) age: int,
  @fallback(7) level?: int,
  nick?: string,
}

@deriving(Check)
type box<'a> = {@key("v") value: 'a, count: int}

@deriving(Tags)
type shape = | @label("round") Circle(int) | Square(int)

pub derive Check for variant = {
  @attribute(Field)
  let key: string => string = s => s

  let check = value =>
    Constructors.match(value, c =>
      Fields.map(c, f => {
        let named = switch f.attrs.key { | Some(k) => k | None => f.name }
        `${c.name}.${named}`
      }))
}

@deriving(Check)
type event = | Moved({@key("dx") x: int, y: int}) | Stopped

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(Check.check({email: "a@b", age: 4}))
  Console.log(Check.check({email: "ab", age: 4, level: 2, nick: "x"}))
  Console.log(Check.check({value: "s", count: 1}))
  Console.log(Tags.tags({email: "a@b", age: 4}))
  Console.log(Tags.tags(Circle(1)))
  Console.log(Tags.tags(Square(1)))
  Console.log(Check.check(Moved({x: 1, y: 2})))
  Console.log(Check.check(Stopped))
  Ok()
}
"#,
        &[],
    );
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        concat!(
            "[\"Login.mail: ok\", \"Login.age: ok\", \"Login.level: fallback 7\", \"Login.nick: none\"]\n",
            "[\"Login.mail: bad\", \"Login.age: ok\", \"Login.level: set\", \"Login.nick: set\"]\n",
            "[\"box.v: ok\", \"box.count: ok\"]\n",
            "[\"mail\", \"-\", \"-\", \"-\"]\n",
            "[\"round\"]\n",
            "[\"Square\"]\n",
            "[\"Moved.dx\", \"Moved.y\"]\n",
            "[]\n",
        )
    );
    assert_eq!(run.status, 0);
}

/// The app of T419: one signup read from JSON, from a form and from an htmx
/// form, checked with `Validate`.
const SIGNUP_APP: &str = r##"open Html

@deriving(Json, Validate)
type signup = {
  @minLength(2) name: string,
  @email email: string,
  @min(13) age: int,
  news?: bool,
}

pub type appError =
  | Bad(Http.httpError)
  | Invalid(Validate.errors)

// The 422 is the app's (D154): `Validate.errors` as JSON.
let toResponse = (e: appError): Http.response =>
  switch e {
  | Bad(e) => Http.text(`${e}`, ~status=Http.errorStatus(e))
  | Invalid(errors) => Http.json(errors, ~status=422)
  }

let checked = (read: result<signup, Http.httpError>): result<signup, appError> => {
  let s = read->Result.mapError(e => Bad(e))?
  Validate.check(s)->Result.mapError(errors => Invalid(errors))
}

let welcome = (s: signup): Http.response =>
  Http.text(`welcome ${s.name}, ${s.age}, ${s.news}`, ~status=201)

// One field of the htmx form, with what was sent: marked `aria-invalid`
// with its message when `Validate` names it.
let field = (key: string, label: string, kind: string, sent: string, errors: Validate.errors) => {
  let mine = errors->Array.filter(e => e.path == `$.${key}`)
  let marks = if Array.length(mine) > 0 {
    [Html.aria("invalid", "true"), Html.aria("describedby", `${key}-error`)]
  } else {
    []
  }
  div([], [
    Html.label([for_(key)], [text(label)]),
    input(Array.concat([id(key), name(key), type_(kind), value(sent)], marks)),
    p([id(`${key}-error`)], mine->Array.map(e => text(e.message))),
  ])
}

let signupForm = (sent: signup, errors: Validate.errors) =>
  form([
    id("signup"),
    Attr.custom("hx-post", "/page"),
    Htmx.target(Htmx.Id("signup")),
    Htmx.swap(Htmx.OuterHTML),
    Htmx.status("422", ~target=Htmx.Id("signup"), ~swap=Htmx.OuterHTML),
  ], [
    field("name", "Name", "text", sent.name, errors),
    field("email", "Email", "email", sent.email, errors),
    field("age", "Age", "number", `${sent.age}`, errors),
    button([], [text("Sign up")]),
  ])

pub let app = (): Http.router<appError> =>
  Http.router(~onError=toResponse)
  ->Http.post("/api", req => Ok(welcome(checked(req->Http.Request.jsonAs)?)))
  ->Http.post("/form", req => Ok(welcome(checked(req->Http.Request.formAs)?)))
  ->Http.get("/", _ => Ok(Http.html(html([lang("en")], [body([], [h1([], [text("Sign up")]), signupForm({name: "", email: "", age: 18}, [])])]))))
  ->Http.post("/page", req => {
    let sent: signup = req->Http.Request.formAs->Result.mapError(e => Bad(e))?
    switch Validate.check(sent) {
    | Ok(s) => Ok(Http.html(p([id("signup")], [text(`welcome ${s.name}`)])))
    | Error(errors) => Ok(Http.html(signupForm(sent, errors), ~status=422))
    }
  })
"##;

#[test]
fn validate_on_the_web_path() {
    // T419 (D154, D341): a JSON body read with `jsonAs` and a form read
    // with `formAs` (text mode of `Env.load`: an empty field is not sent,
    // a name sent twice gives its first text, `_csrf` left alone), then
    // `Validate.check`, with its errors as the app's 422 in `toResponse`;
    // a text that does not read is a 400 with its path. And an htmx form
    // whose 422 is swapped in, marking each wrong field.
    let tests = r##"open PageTest

let json = [("content-type", "application/json")]

let post = (path: string, pairs: array<(string, string)>) =>
  Http.test(app(), Http.Request.post(path, ~form=Form.fromEntries(pairs)))

let testJson = () => {
  let good = Http.Request.post("/api", ~body="{\"name\":\"ana\",\"email\":\"ana@example.com\",\"age\":30}", ~headers=json)
  let res = Http.test(app(), good)
  Test.equal(res.status, 201)
  Test.equal(res->Http.Response.text, "welcome ana, 30, None")
  let bad = Http.Request.post("/api", ~body="{\"name\":\"a\",\"email\":\"ana\",\"age\":9}", ~headers=json)
  let res = Http.test(app(), bad)
  Test.equal(res.status, 422)
  let errors = [
    "{\"path\":\"$.name\",\"rule\":\"minLength\",\"message\":\"must have at least 2 characters\"}",
    "{\"path\":\"$.email\",\"rule\":\"email\",\"message\":\"must be an email address\"}",
    "{\"path\":\"$.age\",\"rule\":\"min\",\"message\":\"must be at least 13\"}",
  ]
  Test.equal(res->Http.Response.text, `[${errors->Array.join(",")}]`)
  let wrong = Http.Request.post("/api", ~body="{\"name\":\"ana\",\"email\":\"a@b.c\",\"age\":\"x\"}", ~headers=json)
  Test.equal(Http.test(app(), wrong).status, 400)
  Ok()
}

let testForm = () => {
  let res = post("/form", [("_csrf", "t"), ("name", "ana"), ("email", "ana@example.com"), ("age", "30"), ("news", "true"), ("age", "x")])
  Test.equal(res.status, 201)
  Test.equal(res->Http.Response.text, "welcome ana, 30, Some(true)")
  let res = post("/form", [("name", "ana"), ("email", "ana@example.com"), ("age", "30"), ("news", "")])
  Test.equal(res->Http.Response.text, "welcome ana, 30, None")
  let res = post("/form", [("name", "a"), ("email", "ana"), ("age", "9")])
  Test.equal(res.status, 422)
  let read: result<array<Validate.error>, Json.decodeError> = Json.fromJson(Json.parse(res->Http.Response.text)?)
  Test.equal(read->Result.map(es => es->Array.map(e => e.path)), Ok(["$.name", "$.email", "$.age"]))
  let res = post("/form", [("name", "ana"), ("email", "ana@example.com"), ("age", "thirty")])
  Test.equal(res.status, 400)
  Test.equal(res->Http.Response.text, "JsonBody(expected int at $.age, found \"thirty\")")
  let res = post("/form", [("name", ""), ("email", "ana@example.com"), ("age", "30")])
  Test.equal(res.status, 400)
  Test.equal(res->Http.Response.text, "JsonBody(missing field \"name\" at $)")
  let res = Http.test(app(), Http.Request.post("/form", ~body="name=ana", ~headers=json))
  Test.equal(res.status, 415)
  Ok()
}

let testTheFormMarksEachWrongField = () => {
  let marked = Css(Html.Css.Selector.AttributeIs("aria-invalid", "true"))
  let page = PageTest.visit(app(), "/")
  page->PageTest.expect(Role(Heading, "Sign up"))
  Test.equal(page->PageTest.count(marked), 0)
  let wrong =
    page
    ->PageTest.fill(Label("Name"), "a")
    ->PageTest.fill(Label("Email"), "ana@example.com")
    ->PageTest.fill(Label("Age"), "9")
    ->PageTest.click(Role(Button, "Sign up"))
  Test.equal(wrong->PageTest.status, 422)
  Test.equal(wrong->PageTest.count(marked), 2)
  Test.equal(wrong->PageTest.text(Css(Html.Css.Selector.Id("name-error"))), "must have at least 2 characters")
  Test.equal(wrong->PageTest.text(Css(Html.Css.Selector.Id("email-error"))), "")
  Test.equal(wrong->PageTest.text(Css(Html.Css.Selector.Id("age-error"))), "must be at least 13")
  let right =
    wrong
    ->PageTest.fill(Label("Name"), "ana")
    ->PageTest.fill(Label("Age"), "30")
    ->PageTest.click(Role(Button, "Sign up"))
  right->PageTest.expect(Text("welcome ana"))
  right->PageTest.expectNone(Role(Button, "Sign up"))
  Ok()
}
"##;
    let run = hex_test(
        "validate_web",
        &[
            (
                "src/main.hex",
                "pub let main = (_args: array<string>): result<unit, Error.t> => Ok()\n",
            ),
            ("src/app.hex", SIGNUP_APP),
            ("src/app.test.hex", tests),
        ],
        &["-v"],
    );
    assert_eq!(run.stderr, "");
    assert_eq!(run.status, 0, "{}", run.stdout);
}

#[test]
fn files_read_when_building() {
    // D326, D346, T447: `Fs.embedText` and `Fs.embedBytes` put a file of
    // the package in the program, as a string and as bytes (any bytes),
    // from the folder of `hex.toml` whatever folder the call is in; a file
    // built alone reads from its own folder. A changed file is in the next
    // build, which compiles no function again (D69); `hex test` reads them
    // too.
    let dir = test_package(
        "embed",
        &[
            (
                "src/main.hex",
                "pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
                 Console.log(Pages.home)\n  \
                 let logo = Fs.embedBytes(\"assets/logo.bin\")\n  \
                 Console.log(`${Bytes.length(logo)} ${Bytes.toHex(logo)}`)\n  \
                 Ok()\n}\n",
            ),
            (
                "src/web/pages.hex",
                "pub let home = Fs.embedText(`content/home.md`)\n",
            ),
            (
                "src/pages.test.hex",
                "let testHome = () => {\n  \
                 Test.equal(Pages.home, \"# Home\\n\\nlines kept\\n\")\n  Ok()\n}\n",
            ),
            ("content/home.md", "# Home\n\nlines kept\n"),
        ],
    );
    std::fs::create_dir_all(dir.join("assets")).unwrap();
    std::fs::write(dir.join("assets/logo.bin"), [0x89u8, 0, 0xff, b'P']).unwrap();
    let build = || {
        let built = build_command()
            .current_dir(&dir)
            .env("HEX_BUILD_STATS", "1")
            .output()
            .unwrap();
        let (stdout, stderr) = text(&built);
        assert!(built.status.success(), "{stdout}{stderr}");
        let ran = Command::new(dir.join("embed"))
            .env("HEX_LEAK_CHECK", "1")
            .output()
            .unwrap();
        let (stdout, ran_err) = text(&ran);
        assert!(ran.status.success(), "{stdout}{ran_err}");
        (stdout, stderr)
    };
    let (first, _) = build();
    assert_eq!(first, "# Home\n\nlines kept\n\n4 8900ff50\n");
    std::fs::write(dir.join("content/home.md"), "# Changed\n").unwrap();
    let (second, stats) = build();
    assert_eq!(second, "# Changed\n\n4 8900ff50\n");
    if !release() {
        assert!(stats.contains("embed: 0 functions compiled"), "{stats}");
    }
    std::fs::write(dir.join("content/home.md"), "# Home\n\nlines kept\n").unwrap();
    let tested = hex_test_dir(&dir, &[]);
    assert_eq!(tested.status, 0, "{}{}", tested.stdout, tested.stderr);
    let _ = std::fs::remove_dir_all(&dir);

    // A file in no package reads beside itself.
    let run = {
        let dir = workdir("embed-alone");
        std::fs::write(dir.join("note.txt"), "beside").unwrap();
        let file = dir.join("alone.hex");
        std::fs::write(
            &file,
            "pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
             Console.log(Fs.embedText(\"note.txt\"))\n  Ok()\n}\n",
        )
        .unwrap();
        run_file(&dir, &file, &[])
    };
    assert_eq!(run.stdout, "beside\n");
}

#[test]
fn files_read_when_building_that_cannot_be() {
    // T447: a file that is not there, a folder, text that is not UTF-8, a
    // file over 16 MiB and a symlink out of the package are errors at the
    // call, with what to do.
    let dir = test_package(
        "embed-errors",
        &[(
            "src/main.hex",
            "let missing = Fs.embedText(\"content/nope.md\")\n\
             let folder = Fs.embedBytes(\"content\")\n\
             let binary = Fs.embedText(\"content/b.bin\")\n\
             let big = Fs.embedBytes(\"content/big.bin\")\n\
             let outside = Fs.embedText(\"content/link.txt\")\n\
             pub let main = (_args: array<string>): result<unit, Error.t> => Ok()\n",
        )],
    );
    std::fs::create_dir_all(dir.join("content")).unwrap();
    std::fs::write(dir.join("content/b.bin"), [0xffu8, 0xfe]).unwrap();
    let big = std::fs::File::create(dir.join("content/big.bin")).unwrap();
    big.set_len((16 << 20) + 1).unwrap();
    let elsewhere = workdir("embed-elsewhere");
    std::fs::write(elsewhere.join("secret.txt"), "secret").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(elsewhere.join("secret.txt"), dir.join("content/link.txt")).unwrap();
    let built = build_command().current_dir(&dir).output().unwrap();
    assert_eq!(built.status.code(), Some(1));
    let (_, stderr) = text(&built);
    let folder = dir.canonicalize().unwrap();
    let stderr = stderr.replace(&folder.display().to_string(), "<package>");
    insta::assert_snapshot!(stderr);
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&elsewhere);
}

#[test]
fn contracts_answer_their_routes() {
    // D330, T425: `Http.contract(handlers)` answers the routes of a
    // contract with JSON: 200, or for an answer that is a `result`, 422 for
    // `Error`; a handler's own `Error` goes to `~onError`; a body that does
    // not read is 400, or 415 for another media type; another method is
    // still 405, and the other routes go on to `Http.routes`. Without it,
    // the `switch` of `Http.routes` hands them to `Http.Contract.handle`.
    let run = run(
        "contracts",
        r#"@deriving(Json, Http.Schema)
type user = {id: int, name: string}
@deriving(Json, Http.Schema)
type todoInput = {title: string}
@deriving(Json, Http.Schema)
type todo = {title: string}
@deriving(Json, Http.Schema)
type rejected = TitleEmpty

@deriving(Http.Route)
type route =
  | @Http.Route.get("/users/:id") User({id: int})
  | @Http.Route.post("/todos") AddTodo
  | @Http.Route.get("/") Home

@deriving(Http.Contract)
@routes(route)
type api = {
  user: user,
  addTodo: todoInput => result<todo, rejected>,
}

let handlers: apiHandlers<string> = {
  user: (_req, {id}) => if id == 0 { Error("no user 0") } else { Ok({id, name: "Ana"}) },
  addTodo: (_req, input) => Ok(if input.title == "" { Error(TitleEmpty) } else { { let t: todo = {title: input.title}
    Ok(t) } }),
}

let pages = (req: Http.request, r: route) =>
  switch r {
  | Home => Ok(Http.text("home"))
  | User(_) | AddTodo => Http.Contract.handle(handlers, req, r)
  }

let app = Http.router(~onError=(e: string) => Http.text(e, ~status=500))->Http.contract(handlers)->Http.routes(pages)

// Without `Http.contract`, the `switch` passes the routes with a contract
// on to `Http.Contract.handle`.
let handled = Http.router(~onError=(e: string) => Http.text(e, ~status=500))->Http.routes(pages)

let show = (label: string, res: Http.response) =>
  Console.log(`${label}: ${res.status} ${res->Http.Response.text}`)

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let json = [("content-type", "application/json")]
  show("home", Http.test(app, Http.Request.get("/")))
  show("user", Http.test(app, Http.Request.get("/users/7")))
  show("user0", Http.test(app, Http.Request.get("/users/0")))
  show("add", Http.test(app, Http.Request.post("/todos", ~body="{\"title\":\"Milk\"}", ~headers=json)))
  show("empty", Http.test(app, Http.Request.post("/todos", ~body="{\"title\":\"\"}", ~headers=json)))
  show("bad", Http.test(app, Http.Request.post("/todos", ~body="{\"title\":1}", ~headers=json)))
  show("type", Http.test(app, Http.Request.post("/todos", ~body="x")))
  show("405", Http.test(app, Http.Request.post("/users/7")))
  show("handled", Http.test(handled, Http.Request.get("/users/3")))
  show("handled", Http.test(handled, Http.Request.post("/todos", ~body="{\"title\":\"\"}", ~headers=json)))
  show("handled", Http.test(handled, Http.Request.get("/")))
  Ok()
}
"#,
        &[],
    );
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "home: 200 home\n\
         user: 200 {\"id\":7,\"name\":\"Ana\"}\n\
         user0: 500 no user 0\n\
         add: 200 {\"title\":\"Milk\"}\n\
         empty: 422 \"TitleEmpty\"\n\
         bad: 400 JsonBody(expected string at $.title, found number)\n\
         type: 415 UnsupportedMediaType(\"\")\n\
         405: 405 method not allowed\n\
         handled: 200 {\"id\":3,\"name\":\"Ana\"}\n\
         handled: 422 \"TitleEmpty\"\n\
         handled: 200 home\n"
    );
    assert_eq!(run.status, 0);
}

#[test]
fn clients_read_the_answers_of_their_contract() {
    // D330, T426: `Http.client` gives the `client` of a contract: each
    // route is a function over `Http.fetch`, from its parameters, then its
    // body as JSON, to the answer: `Decode` for a body that does not read,
    // `Status` for another status, and for an answer that is a `result`, a
    // 422 is `Ok(Error(...))`.
    let run = run(
        "clients",
        r#"@deriving(Json, Http.Schema)
type user = {id: int, name: string}
@deriving(Json, Http.Schema)
type todoInput = {title: string}
@deriving(Json, Http.Schema)
type todo = {title: string}
@deriving(Json, Http.Schema)
type rejected = TitleEmpty

@deriving(Http.Route)
type route =
  | @Http.Route.get("/users/:id") User({id: int})
  | @Http.Route.post("/todos") AddTodo
  | @Http.Route.get("/") Home

@deriving(Http.Contract)
@routes(route)
type api = {
  user: user,
  addTodo: todoInput => result<todo, rejected>,
}

let api: apiClient = Http.client("http://api.test/")

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let routes = [
    ("http://api.test/users/7", Http.text("{\"id\":7,\"name\":\"Ana\"}")),
    ("http://api.test/users/8", Http.text("{\"id\":\"x\"}")),
    ("http://api.test/users/9", Http.text("gone", ~status=404)),
    ("http://api.test/todos", Http.text("\"TitleEmpty\"", ~status=422)),
  ]
  let (got, sent) = Http.withMock(routes, () => {
    Console.log(`${api.user({id: 7})}`)
    Console.log(`${api.user({id: 8})}`)
    Console.log(`${api.user({id: 9})}`)
    Console.log(`${api.addTodo({title: ""})}`)
    1
  })
  Console.log(`${got}`)
  for s in sent {
    Console.log(`${s.method} ${s.url} ${Bytes.toString(s.body)}`)
  }
  Ok()
}
"#,
        &[],
    );
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "Ok({id: 7, name: \"Ana\"})\n\
         Error(Decode(expected int at $.id, found string))\n\
         Error(Status({status: 404, body: \"gone\"}))\n\
         Ok(Error(TitleEmpty))\n\
         1\n\
         GET http://api.test/users/7 Ok(\"\")\n\
         GET http://api.test/users/8 Ok(\"\")\n\
         GET http://api.test/users/9 Ok(\"\")\n\
         POST http://api.test/todos Ok(\"{\\\"title\\\":\\\"\\\"}\")\n"
    );
    assert_eq!(run.status, 0);
}

/// The files of a workspace with a contract shared by a server and its
/// client (T426).
const CONTRACT_WORKSPACE: &[(&str, &str)] = &[
    (
        "hex.toml",
        "[workspace]\nmembers = [\"contract\", \"api\", \"web\"]\n",
    ),
    (
        "contract/hex.toml",
        "[package]\nname = \"contract\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n",
    ),
    (
        "api/hex.toml",
        "[package]\nname = \"api\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n\n\
         [dependencies]\ncontract = { workspace = true }\n",
    ),
    (
        "web/hex.toml",
        "[package]\nname = \"web\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n\n\
         [dependencies]\ncontract = { workspace = true }\n",
    ),
    (
        "contract/src/note.hex",
        r#"@deriving(Json, Http.Schema)
pub type user = {id: int, name: string}
@deriving(Json, Http.Schema)
pub type create = {title: string}
@deriving(Json, Http.Schema)
pub type todo = {id: int, title: string}
@deriving(Json, Http.Schema)
pub type rejected = TitleEmpty | TitleTooLong(int)
"#,
    ),
    (
        "contract/src/routes.hex",
        r#"@deriving(Http.Route)
pub type t =
  | @Http.Route.get("/users/:id") User({id: int})
  | @Http.Route.post("/todos") AddTodo
  | @Http.Route.put("/todos/:id") Rename({id: int})
  | @Http.Route.get("/health") Health
  | @Http.Route.get("/") Home
"#,
    ),
    (
        "contract/src/api.hex",
        r#"@deriving(Http.Contract)
@routes(Routes.t)
pub type t = {
  user: Note.user,
  addTodo: Note.create => result<Note.todo, Note.rejected>,
  rename: Note.create => Note.todo,
  health: string,
}
"#,
    ),
    (
        "api/src/main.hex",
        r#"let handlers: Contract.Api.handlers<string> = {
  user: (_req, {id}) => if id == 0 { Error("no user 0") } else { Ok({id, name: "Ana"}) },
  addTodo: (_req, input) =>
    Ok(
      if input.title == "" {
        Error(Contract.Note.TitleEmpty)
      } else if String.length(input.title) > 10 {
        Error(Contract.Note.TitleTooLong(10))
      } else {
        Ok({id: 1, title: input.title})
      },
    ),
  rename: (_req, {id}, input) => Ok({id, title: input.title}),
  health: _req => Ok("ok"),
}

let pages = (req: Http.request, r: Contract.Routes.t) =>
  switch r {
  | Home => Ok(Http.text("home"))
  | User(_) | AddTodo | Rename(_) | Health => Http.Contract.handle(handlers, req, r)
  }

let app =
  Http.router(~onError=(e: string) => Http.text(e, ~status=500))
  ->Http.contract(handlers)
  ->Http.routes(pages)

pub let main = (args: array<string>): result<unit, Error.t> => {
  let port = args->Array.unsafeGet(0)->Int.parse->Option.getOr(0)
  Http.serve(app, ~port)->Error.context("serving")?
  Ok()
}
"#,
    ),
    (
        "web/src/main.hex",
        r#"pub let main = (args: array<string>): result<unit, Error.t> => {
  let api: Contract.Api.client = Http.client(`http://127.0.0.1:${args->Array.unsafeGet(0)}`)
  Console.log(`${api.health()}`)
  Console.log(`${api.user({id: 7})}`)
  Console.log(`${api.user({id: 0})}`)
  Console.log(`${api.addTodo({title: "Milk"})}`)
  Console.log(`${api.addTodo({title: ""})}`)
  Console.log(`${api.addTodo({title: "a very long title"})}`)
  Console.log(`${api.rename({id: 3}, {title: "Eggs"})}`)
  // No one listens on the second port.
  let away: Contract.Api.client = Http.client(`http://127.0.0.1:${args->Array.unsafeGet(1)}`)
  switch away.health() {
  | Error(Http.Transport(_)) => Console.log("transport")
  | other => Console.log(`${other}`)
  }
  Ok()
}
"#,
    ),
];

#[test]
fn a_client_calls_a_service_of_its_workspace() {
    // D330, T426: two programs of one workspace, a server that answers the
    // routes of a contract with `Http.contract` and a client of it, with
    // the types of the member `contract`; a server that is not there is
    // `Transport`.
    let dir = workdir("contractws");
    for (name, text) in CONTRACT_WORKSPACE {
        let file = dir.join(name);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }
    for member in ["api", "web"] {
        let built = build_command()
            .current_dir(dir.join(member))
            .output()
            .unwrap();
        assert!(built.status.success(), "{member}: {}", text(&built).1);
    }
    let port = free_port();
    let child = Command::new(dir.join("api/api"))
        .arg(port.to_string())
        .env("HEX_LEAK_CHECK", "1")
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let server = Served::wait(child, port, dir.join("api"));
    let away = free_port();
    let client = Command::new(dir.join("web/web"))
        .args([port.to_string(), away.to_string()])
        .env("HEX_LEAK_CHECK", "1")
        .output()
        .unwrap();
    let (stdout, stderr) = text(&client);
    let ended = server.stop();
    assert_eq!(stderr, "");
    assert_eq!(
        stdout,
        "Ok(\"ok\")\n\
         Ok({id: 7, name: \"Ana\"})\n\
         Error(Status({status: 500, body: \"no user 0\"}))\n\
         Ok(Ok({id: 1, title: \"Milk\"}))\n\
         Ok(Error(TitleEmpty))\n\
         Ok(Error(TitleTooLong(10)))\n\
         Ok({id: 3, title: \"Eggs\"})\n\
         transport\n"
    );
    assert_eq!(client.status.code(), Some(0));
    assert_eq!(ended.stderr, "");
    let _ = std::fs::remove_dir_all(&dir);
}
