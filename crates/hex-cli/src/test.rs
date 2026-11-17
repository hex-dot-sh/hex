//! `hex test`: runs the tests of the package in the working directory
//! (stdlib §7, D42, D48.8, T76).
//!
//! Every `_test.hex` file under `src/` holds the tests of the module
//! beside it, and sees that module's private items. They are built with
//! their modules into one test program, which runs every function named
//! `test...` at once, each on its own task (see `hex_runtime::test`), and
//! prints the failures and a line for the package.

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use hex_codegen::backend::Opt;
use hex_syntax::{parse, Diagnostic, SourceFile};
use hex_types::loader::DepRoot;
use hex_types::{check, module_name, resolve_tests, DirLoader, PackageLoader};

use crate::build;
use crate::cli::{self, FAILED};
use crate::package;

const USAGE: &str = "hex test [-v] [-run <pattern>] [-bench <pattern>] [-benchtime <time>] [-fuzz <pattern>] [-fuzztime <time>]";

pub const HELP: &str = "\
hex test - run the package's tests

Usage: hex test [-v] [-run <pattern>] [-bench <pattern>] [-benchtime <time>]
                [-fuzz <pattern>] [-fuzztime <time>]

In a directory that has `hex.toml`, builds the tests in every `_test.hex`
file under `src/` with the modules they test, and runs them. A test is a
top-level function named `test...` that takes nothing and gives `unit` or
a `result`; it fails on a failed check, a returned `Error`, or a panic.
A function named `example...` is a checked example: `hex test` runs it and
compares what it prints with the `// Output:` comment at its end.
Tests run at the same time. Only failures are printed, then one line for
the package; the exit status is 1 when a test failed.
A function named `bench...` is a benchmark: it calls `Bench.loop` with
the code to measure. With `-bench`, the benchmarks run after the tests,
one at a time, and each prints its iterations, time, bytes and
allocations per iteration, as `go test -bench` does.
A function named `fuzz...` is a fuzz target: it takes values of any type
made of numbers, strings, bytes, arrays, options, results, tuples,
records and variants. Each input kept in `testdata/fuzz/<name>/` beside
its test file runs as a subtest. With `-fuzz`, the one target named runs
on generated inputs until one fails; that input is shrunk and kept there.

Options:
  -v               Print every test, passed or not
  -run <pattern>   Run only the tests whose name contains the pattern;
                   `testSplit/empty` also picks subtests by name
  -bench <pattern> Run the benchmarks whose name contains the pattern;
                   `.` runs them all
  -benchtime <t>   How long each benchmark runs, as `1s` (the default),
                   `500ms` or `2m`; or how many times, as `100x`
  -fuzz <pattern>  Fuzz the one target whose name contains the pattern
  -fuzztime <t>    How long to fuzz, as `30s` or `10000x`; without it,
                   until an input fails or you stop it
";

pub fn run(args: &[String]) -> ExitCode {
    if cli::wants_help(args) {
        return cli::help(HELP);
    }
    let mut verbose = false;
    let mut pattern = None;
    let mut bench = None;
    let mut benchtime = None;
    let mut fuzz = None;
    let mut fuzztime = None;
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-v" => verbose = true,
            "-run" => match args.next() {
                Some(p) => pattern = Some(p.clone()),
                None => return usage("`-run` needs a pattern, as in `-run Split`"),
            },
            "-bench" => match args.next() {
                Some(p) => bench = Some(p.clone()),
                None => {
                    return usage("`-bench` needs a pattern, as in `-bench Split`, or `.` for all")
                }
            },
            "-fuzz" => match args.next() {
                Some(p) => fuzz = Some(p.clone()),
                None => return usage("`-fuzz` needs a target, as in `-fuzz fuzzSplit`"),
            },
            "-fuzztime" => match args.next() {
                Some(t) if is_benchtime(t) => fuzztime = Some(t.clone()),
                Some(t) => {
                    return usage(&format!(
                        "`-fuzztime {t}` is not a time or a count; write `30s` or `10000x`"
                    ))
                }
                None => return usage("`-fuzztime` needs a time, as in `-fuzztime 30s`"),
            },
            "-benchtime" => match args.next() {
                Some(t) if is_benchtime(t) => benchtime = Some(t.clone()),
                Some(t) => {
                    return usage(&format!(
                        "`-benchtime {t}` is not a time or a count; write `1s`, `500ms` or `100x`"
                    ))
                }
                None => return usage("`-benchtime` needs a time, as in `-benchtime 2s`"),
            },
            _ => return usage(&format!("unknown argument `{arg}`")),
        }
    }
    let pkg = match package::load(Path::new(".")) {
        Ok(Some(pkg)) => pkg,
        Ok(None) => return usage("run it in a directory with `hex.toml`"),
        Err(status) => return ExitCode::from(status),
    };
    // `src`, not `./src`: places read `src/x_test.hex:3:5` (D48.8).
    let src = pkg
        .main
        .parent()
        .map(|dir| dir.strip_prefix(".").unwrap_or(dir).to_path_buf())
        .filter(|dir| !dir.as_os_str().is_empty())
        .unwrap_or_else(|| PathBuf::from("src"));
    let mut modules = Vec::new();
    find_tests(&src, &mut Vec::new(), &mut modules);
    modules.sort();
    if modules.is_empty() {
        println!("?     {}  no test files", pkg.name);
        return ExitCode::SUCCESS;
    }
    let natives = match crate::native::prepare(
        Path::new("."),
        &pkg.deps,
        false,
        hex_codegen::target::Target::host(),
    ) {
        Ok(natives) => natives,
        Err(message) => {
            eprintln!("hex: {message}");
            return ExitCode::from(FAILED);
        }
    };
    let temp = match crate::cli::TempDir::new("hex-test") {
        Ok(temp) => temp,
        Err(e) => {
            eprintln!(
                "hex test: cannot create a temporary directory: {}",
                crate::cli::io_text(&e)
            );
            return ExitCode::from(FAILED);
        }
    };
    let binary = temp.path().join(&pkg.name);
    if let Err(status) = build_tests(&src, &modules, &pkg.name, &binary, &pkg.deps, &natives) {
        return ExitCode::from(status);
    }
    let mut command = Command::new(&binary);
    command.arg("-package").arg(&pkg.name);
    if verbose {
        command.arg("-v");
    }
    if let Some(pattern) = &pattern {
        command.arg("-run").arg(pattern);
    }
    if let Some(bench) = &bench {
        command.arg("-bench").arg(bench);
    }
    if let Some(benchtime) = &benchtime {
        command.arg("-benchtime").arg(benchtime);
    }
    if let Some(fuzz) = &fuzz {
        command.arg("-fuzz").arg(fuzz);
    }
    if let Some(fuzztime) = &fuzztime {
        command.arg("-fuzztime").arg(fuzztime);
    }
    let status = command.status();
    let _ = std::fs::remove_file(&binary);
    match status {
        Ok(status) => match status.code() {
            Some(0) => ExitCode::SUCCESS,
            Some(code) => ExitCode::from(u8::try_from(code).unwrap_or(FAILED)),
            None => ExitCode::from(FAILED),
        },
        Err(e) => {
            eprintln!("hex: cannot run the tests: {}", cli::io_text(&e));
            ExitCode::from(FAILED)
        }
    }
}

/// Whether `text` is a `-benchtime`: a count such as `100x`, or a positive
/// number with `ns`, `us`, `ms`, `s` or `m`, as the runner reads it.
fn is_benchtime(text: &str) -> bool {
    if let Some(count) = text.strip_suffix('x') {
        return count.parse::<u64>().is_ok_and(|n| n > 0);
    }
    ["ns", "us", "ms", "s", "m"].iter().any(|unit| {
        text.strip_suffix(unit)
            .and_then(|n| n.parse::<f64>().ok())
            .is_some_and(|n| n > 0.0 && n.is_finite())
    })
}

fn usage(message: &str) -> ExitCode {
    cli::usage_error("test", message, USAGE)
}

/// The module paths of the `_test.hex` files under `dir`, whose module
/// path is `prefix`: `src/net/http_test.hex` is `Net.Http`.
fn find_tests(dir: &Path, prefix: &mut Vec<String>, modules: &mut Vec<Vec<String>>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = entries.filter_map(Result::ok).collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let path = entry.path();
        let Some(name) = path
            .file_name()
            .and_then(|n| n.to_str())
            .map(str::to_string)
        else {
            continue;
        };
        if path.is_dir() {
            prefix.push(module_name(&name));
            find_tests(&path, prefix, modules);
            prefix.pop();
        } else if let Some(stem) = name.strip_suffix("_test.hex") {
            let mut module = prefix.clone();
            module.push(module_name(stem));
            modules.push(module);
        }
    }
}

/// Builds the test program of `modules` into `binary`.
fn build_tests(
    src: &Path,
    modules: &[Vec<String>],
    name: &str,
    binary: &Path,
    deps: &[DepRoot],
    natives: &[PathBuf],
) -> Result<(), u8> {
    let root = SourceFile::new("<tests>", "");
    let parsed = parse(&root);
    let res = if deps.is_empty() {
        let mut loader = DirLoader {
            root: src.to_path_buf(),
        };
        resolve_tests(&root, &mut loader, modules)
    } else {
        let mut loader = PackageLoader {
            root: src.to_path_buf(),
            deps: deps.to_vec(),
        };
        resolve_tests(&root, &mut loader, modules)
    };
    let checked = check(&parsed.module, &res);
    let files: Vec<&SourceFile> = std::iter::once(&root)
        .chain(res.files.iter().map(|f| &f.file))
        .collect();
    let diagnostics: Vec<&Diagnostic> =
        res.diagnostics.iter().chain(&checked.diagnostics).collect();
    let errors = build::report(&diagnostics, &files);
    let label = Path::new(name);
    if errors > 0 {
        return Err(build::failed(label, errors));
    }
    let program = hex_codegen::lower_tests(&root, &parsed.module, &res, &checked).map_err(|d| {
        let errors = build::report(&d.iter().collect::<Vec<_>>(), &files);
        build::failed(label, errors)
    })?;
    // The package is the working directory.
    let stem = format!("{name}-test");
    build::emit(&program, &stem, Opt::None, binary, Path::new(""), natives).map_err(|message| {
        eprintln!("hex: {message}");
        FAILED
    })
}
