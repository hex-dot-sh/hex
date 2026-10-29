//! End-to-end tests: `hex build` a program, run it, and compare its output
//! and exit status (T37). Every program runs with `HEX_LEAK_CHECK=1`, so a
//! missing release fails the test.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::Once;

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
    runtime();
    Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("build")
        .arg(file)
        .current_dir(dir)
        .output()
        .expect("hex runs")
}

/// Builds the program `source` and runs it with `args`.
fn run(name: &str, source: &str, args: &[&str]) -> Run {
    let dir = workdir(name);
    let file = dir.join(format!("{name}.hex"));
    std::fs::write(&file, source).unwrap();
    run_file(&dir, &file, args)
}

fn run_file(dir: &Path, file: &Path, args: &[&str]) -> Run {
    let built = hex_build(dir, file);
    let (_, stderr) = text(&built);
    assert!(built.status.success(), "hex build failed:\n{stderr}");
    let stem = file.file_stem().unwrap();
    let output = Command::new(dir.join(stem))
        .args(args)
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

#[test]
fn command_line_errors() {
    for (args, message) in [
        (vec!["build"], "give one file"),
        (
            vec!["build", "--target", "x", "a.hex"],
            "`--target` is not supported yet",
        ),
        (vec!["build", "--fast", "a.hex"], "unknown option"),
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
    let run = run(name, &program(body), &[]);
    assert_eq!(run.status, 101, "{body}: {}", run.stderr);
    assert_eq!(run.stdout, "");
    let expected = format!("panic: {message}\n  at ");
    assert!(run.stderr.starts_with(&expected), "{body}: {}", run.stderr);
    assert!(
        run.stderr
            .trim_end()
            .ends_with(&format!("{name}.hex:{line}:{col}")),
        "{body}: {}",
        run.stderr
    );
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
