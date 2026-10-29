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
