//! `hex test`: runs the tests of the package in the working directory
//! (stdlib §7, D42, D48.8, T76).
//!
//! Every `.test.hex` file under `src/` holds the tests of the module
//! beside it, and sees that module's private items. They are built with
//! their modules into one test program, which runs every function named
//! `test...` at once, each on its own task (see `hex_runtime::test`), and
//! prints the failures and a line for the package.
//!
//! Each `hex` fence under `## Examples` in a doc comment of the package
//! is a test of the same program (D114, see `hex_types::examples`), so a
//! module with such a comment is built too.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use hex_codegen::backend::Opt;
use hex_runtime::note::Note;
use hex_syntax::{parse, Diagnostic, SourceFile};
use hex_types::loader::Mounts;
use hex_types::{check, resolve_program, resolve_tests_with, DirLoader, Modules, PackageLoader};

use crate::build;
use crate::cli::{self, FAILED};
use crate::package;
use crate::workspace::{self, Plan};

const USAGE: &str = "hex test [-p <member>] [-v] [-update] [-release] [-cover] [-covermode <mode>] [-coverprofile <file>] [-run <pattern>] [-bench <pattern>] [-benchtime <time>] [-fuzz <pattern>] [-fuzztime <time>] [./folder/...]";

pub const HELP: &str = "\
hex test - run the package's tests

Usage: hex test [-p <member>] [-v] [-update] [-release] [-cover]
                [-covermode <mode>] [-coverprofile <file>] [-run <pattern>]
                [-bench <pattern>] [-benchtime <time>] [-fuzz <pattern>]
                [-fuzztime <time>] [./folder/...]

In the root of a workspace, `hex test` runs the tests of every member, each
under a line `==> <member>`, or of one with `-p <member>`; a member may be
a library, with no `src/main.hex`.

In a directory that has `hex.toml`, builds the tests in every `.test.hex`
file under `src/` with the modules they test, and runs them. A test is a
top-level function named `test...` that takes nothing and gives `unit` or
a `result`; it fails on a failed check, a returned `Error`, or a panic.
A function named `example...` is a checked example: `hex test` runs it and
compares what it prints with the `// Output:` comment at its end.
Each block fenced with ```hex under `## Examples` in the doc comment of a
`pub` item or of a module is a test too, named as its item (`Store.add`):
it is written as code in another file would be, and every line that is a
`bool` must be `true`. A block fenced with ```hex ignore is not run.
Tests run at the same time, but for those that call `Test.serial()`, which
wait for each other. Only failures are printed, then one line for the
package; the exit status is 1 when a test failed. What a test prints with
`Console.log` is shown above its failure, or with `-v`; a test that passes
shows only the line with the bounds of each `Formal.verify`.
`Test.golden(name, output)` compares `output` with the file
`testdata/<name>.golden` in the folder of the test file; it fails when the
file differs or is missing. `-update` writes those files instead.
A folder after the options picks what runs: `./net/...` is the tests under
`net/` (below `src/`, which may be written: `./src/net/...`), `./net` only
those in it, and `./...` all of them. Several may be given.
A function named `bench...` is a benchmark: it calls `Bench.loop` with
the code to measure. With `-bench`, the benchmarks run after the tests,
one at a time, and each prints its iterations, time, bytes and
allocations per iteration, as `go test -bench` does.
A function named `fuzz...` is a fuzz target: it takes values of any type
made of numbers, strings, bytes, arrays, options, results, tuples,
records and variants. Each input kept in `testdata/fuzz/<name>/` beside
its test file runs as a subtest. With `-fuzz`, the one target named runs
on generated inputs until one fails; that input is shrunk and kept there.
A function named `verify...` is a model check: it takes nothing and
returns the report of `Formal.verify`, and runs as a test that also fails
when that report has a problem.
With `-cover`, the tests measure which statements of the package they run
(not those of the test files, the standard library or dependencies): a
line for each function and file gives its share, and the package line
the share in all, as `go test -cover` does.

Options:
  -v               Print every test, passed or not, with what it printed
  -update          Write the golden files of `Test.golden`, new and
                   changed, and print each one written
  -release         Build the tests with LLVM, as `hex build --release`
                   does, rather than with Cranelift
  -cover           Report the share of statements the tests run
  -covermode <m>   `set` (the default): whether each statement ran;
                   `count` or `atomic`: how many times. Sets `-cover`
  -coverprofile <file>
                   Write what ran to the file, in Go's profile format,
                   which `go tool cover` reads. Sets `-cover`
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
    // From the root of a workspace: the tests of every member, or of one
    // with `-p` (T188).
    match workspace::plan("test", args, true) {
        Err(status) => status,
        Ok(Plan::Here { args, .. }) => run_here(&args),
        Ok(Plan::Members { folders, args, .. }) => {
            let several = folders.len() > 1;
            workspace::each(&folders, |name| {
                if several {
                    println!("==> {name}");
                }
                run_here(&args)
            })
        }
    }
}

fn run_here(args: &[String]) -> ExitCode {
    let mut verbose = false;
    let mut pattern = None;
    let mut bench = None;
    let mut benchtime = None;
    let mut fuzz = None;
    let mut fuzztime = None;
    let mut library = false;
    let mut update = false;
    let mut cover = false;
    let mut covermode = None;
    let mut coverprofile = None;
    let mut release = false;
    let mut folders: Vec<String> = Vec::new();
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        // `-coverprofile=c.out` as well as `-coverprofile c.out`, as Go
        // takes them.
        let (arg, inline) = match arg.split_once('=') {
            Some((flag, value)) if flag == "-coverprofile" || flag == "-covermode" => {
                (flag, Some(value.to_string()))
            }
            _ => (arg.as_str(), None),
        };
        let value =
            |args: &mut std::slice::Iter<String>| inline.clone().or_else(|| args.next().cloned());
        match arg {
            "-v" => verbose = true,
            "-update" => update = true,
            "-cover" => cover = true,
            "-covermode" => match value(&mut args) {
                Some(mode) => match hex_codegen::cover::Mode::parse(&mode) {
                    Some(mode) => covermode = Some(mode),
                    None => {
                        return usage(&format!(
                            "`-covermode {mode}` is not a mode; write `set`, `count` or `atomic`"
                        ))
                    }
                },
                None => return usage("`-covermode` needs a mode: `set`, `count` or `atomic`"),
            },
            "-coverprofile" => match value(&mut args) {
                Some(file) if !file.is_empty() => coverprofile = Some(file),
                _ => return usage("`-coverprofile` needs a file, as in `-coverprofile cover.out`"),
            },
            // The test program built with LLVM (T164, D267 (o)).
            "-release" => release = true,
            // Not in the help: the compiler's own tests ask with it for
            // the examples in the standard library's doc comments, in
            // place of the package's tests. No package runs them (D114).
            "-std" => library = true,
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
            other if !other.starts_with('-') => folders.push(other.to_string()),
            _ => return usage(&format!("unknown argument `{arg}`")),
        }
    }
    let pkg = match package::load_library(Path::new(".")) {
        Ok(Some(pkg)) => pkg,
        Ok(None) => return usage("run it in a directory with `hex.toml`"),
        Err(status) => return ExitCode::from(status),
    };
    // `src`, not `./src`: places read `src/x.test.hex:3:5` (D48.8).
    let src = pkg
        .main
        .parent()
        .map(|dir| dir.strip_prefix(".").unwrap_or(dir).to_path_buf())
        .filter(|dir| !dir.as_os_str().is_empty())
        .unwrap_or_else(|| PathBuf::from("src"));
    // Every module with a `.test.hex` file, wherever the file is in `src/`.
    // A file named `x_test.hex`, as test files were, is told its new name.
    let listed = Modules::read(&src);
    let mut misnamed = listed.old_test_errors(&src);
    misnamed.extend(listed.twice_errors(&src));
    misnamed.extend(listed.hidden_test_errors(&src, &pkg.mounts));
    if !misnamed.is_empty() {
        for error in &misnamed {
            eprintln!("hex: {error}");
        }
        return ExitCode::from(FAILED);
    }
    // And every module whose doc comments have an example (D114).
    let documented = |module: &&str| {
        (listed.file(module))
            .and_then(|file| std::fs::read_to_string(src.join(file)).ok())
            .is_some_and(|text| may_have_examples(&text))
    };
    let (name, modules, library): (&str, Vec<Vec<String>>, Vec<String>) = if library {
        let library = hex_types::stdlib::names()
            .filter(|module| {
                hex_types::stdlib::module(module).is_some_and(|(_, text)| may_have_examples(text))
            })
            .map(str::to_string)
            .collect();
        ("std", Vec::new(), library)
    } else {
        // The modules with tests first, as before there were examples.
        let tested: Vec<&str> = listed.tested().collect();
        let others =
            (listed.names()).filter(|module| !tested.contains(module) && documented(module));
        let modules = (tested.iter().copied())
            .chain(others)
            .map(|module| vec![module.to_string()])
            .collect();
        (&pkg.name, modules, Vec::new())
    };
    let modules = if folders.is_empty() {
        modules
    } else {
        let patterns = match folders
            .iter()
            .map(|folder| Subtree::parse(folder, &src))
            .collect::<Result<Vec<_>, _>>()
        {
            Ok(patterns) => patterns,
            Err(message) => return usage(&message),
        };
        let (kept, unmatched) = select(&listed, modules, &patterns);
        for pattern in unmatched {
            eprintln!(
                "hex test: warning: `{}` matched no test files",
                pattern.text
            );
        }
        kept
    };
    if modules.is_empty() && library.is_empty() {
        println!("?     {name}  no test files");
        return ExitCode::SUCCESS;
    }
    let natives = match crate::native::prepare(
        Path::new("."),
        &pkg.mounts.deps,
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
    let binary = temp.path().join(name);
    let sources = Sources {
        src: &src,
        modules: &modules,
        library: &library,
    };
    let cover = (cover || covermode.is_some() || coverprofile.is_some())
        .then(|| covermode.unwrap_or(hex_codegen::cover::Mode::Set));
    let build = Build {
        cover,
        release,
        purpose: "test",
    };
    if let Err(status) = build_tests(
        &sources,
        name,
        &binary,
        &pkg.mounts,
        &natives,
        build,
        &mut |_| true,
    ) {
        return ExitCode::from(status);
    }
    let mut command = Command::new(&binary);
    command.arg("-package").arg(name);
    if verbose {
        command.arg("-v");
    }
    if update {
        command.arg("-update");
    }
    if let Some(file) = &coverprofile {
        command.arg("-coverprofile").arg(file);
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
    let ended = run_program(command, temp.path(), "run the tests");
    let _ = std::fs::remove_file(&binary);
    ended
}

/// Runs a test program, which has `temp` for its note, and gives the status
/// of `hex`. What the program ended with is that of its tests only when they
/// were done (D500).
pub(crate) fn run_program(mut command: Command, temp: &Path, what: &str) -> ExitCode {
    // No name of a program, which has no dot: on Linux a program that runs
    // cannot be written.
    let note = temp.join("done.note");
    let status = match command.arg("-note").arg(&note).status() {
        Ok(status) => status,
        Err(e) => {
            eprintln!("hex: cannot {what}: {}", cli::io_text(&e));
            return ExitCode::from(FAILED);
        }
    };
    let said = hex_runtime::note::read(&note);
    let _ = std::fs::remove_file(&note);
    let done = match said {
        Some(Note::Done(status)) => Some(status),
        _ => None,
    };
    match status.code() {
        Some(0) if done == Some(0) => return ExitCode::SUCCESS,
        // A crate had it end with 0 after all: the tests said what failed.
        Some(0) if done.is_some() => {}
        Some(0) => eprintln!(
            "hex: the test program ended before its tests were done; a native crate may have called `exit`"
        ),
        // It said itself why: a test that failed, or a panic.
        Some(code) if done == Some(code) => {}
        Some(code) => {
            let when = if done.is_some() { "after" } else { "before" };
            eprintln!("hex: the test program ended with status {code} {when} its tests were done")
        }
        // It said nothing itself: a fault, or somebody stopped it.
        None => eprintln!("hex: the test program did not end by itself: {status}"),
    }
    if let Some(Note::Fuzzed { folder, input }) = said.filter(|_| !was_stopped(status)) {
        let (path, kept) = hex_runtime::fuzz::keep(&folder, &input);
        let values: Vec<&str> = input.lines().skip(1).collect();
        eprintln!("    input: {}", values.join(", "));
        match kept {
            Ok(()) => eprintln!(
                "    kept as {}; `hex test` runs it from now on",
                path.display()
            ),
            Err(e) => eprintln!("    cannot keep it as {}: {e}", path.display()),
        }
    }
    let code = status.code().filter(|code| *code != 0);
    let code = code.or(done.filter(|_| status.code().is_some()));
    ExitCode::from(code.map_or(FAILED, |code| u8::try_from(code).unwrap_or(FAILED)))
}

/// Whether somebody stopped the program, rather than what it ran.
fn was_stopped(status: std::process::ExitStatus) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        // Those of a fault are SIGILL, SIGTRAP, SIGABRT, SIGFPE, SIGBUS and
        // SIGSEGV; the number of SIGBUS is not the same everywhere.
        const FAULTS: [i32; 7] = [4, 5, 6, 7, 8, 10, 11];
        status
            .signal()
            .is_some_and(|signal| !FAULTS.contains(&signal))
    }
    #[cfg(not(unix))]
    {
        let _ = status;
        false
    }
}

/// A folder given to `hex test` (D166): `./net/...` for the folder and
/// all below it, `./net` for the files in it alone. It is relative to the
/// package, and `src/` may be left out of it.
struct Subtree {
    /// As it was written, for what is said about it.
    text: String,
    /// The folder below `src/`, with `/` and none at the end; empty for
    /// `src/` itself.
    folder: String,
    /// Whether the folders below it count too.
    deep: bool,
}

impl Subtree {
    fn parse(text: &str, src: &Path) -> Result<Subtree, String> {
        let mut rest = text.replace('\\', "/");
        let deep = rest.ends_with("...");
        if deep {
            rest.truncate(rest.len() - 3);
        }
        let mut parts: Vec<&str> = rest
            .split('/')
            .filter(|part| !part.is_empty() && *part != ".")
            .collect();
        if parts.contains(&"..") {
            return Err(format!("`{text}` leaves the package; write a folder of it"));
        }
        if parts.first() == Some(&"src") {
            parts.remove(0);
        }
        let folder = parts.join("/");
        if !deep && !src.join(&folder).is_dir() {
            let shown = text.trim_end_matches('/');
            return Err(format!(
                "`{text}` is not a folder of `{}`; write `{shown}/...` for a folder and \
                 all below it",
                src.display()
            ));
        }
        Ok(Subtree {
            text: text.to_string(),
            folder,
            deep,
        })
    }

    /// Whether a file in `folder` (below `src/`) is in it.
    fn contains(&self, folder: &str) -> bool {
        if self.deep {
            self.folder.is_empty()
                || folder == self.folder
                || folder
                    .strip_prefix(&self.folder)
                    .is_some_and(|rest| rest.starts_with('/'))
        } else {
            folder == self.folder
        }
    }
}

/// The modules of `modules` with a file in one of `patterns`: their test
/// file, or the file whose doc comments have examples. Also the patterns
/// that name no module.
fn select<'a>(
    listed: &Modules,
    modules: Vec<Vec<String>>,
    patterns: &'a [Subtree],
) -> (Vec<Vec<String>>, Vec<&'a Subtree>) {
    let folder_of = |file: &str| file.rsplit_once('/').map_or("", |(dir, _)| dir).to_string();
    let mut used = vec![false; patterns.len()];
    let kept = modules
        .into_iter()
        .filter(|module| {
            let files = module.iter().flat_map(|name| {
                [listed.file(name), listed.test_file(name)]
                    .into_iter()
                    .flatten()
                    .map(folder_of)
                    .collect::<Vec<_>>()
            });
            let mut any = false;
            for folder in files {
                for (i, pattern) in patterns.iter().enumerate() {
                    if pattern.contains(&folder) {
                        used[i] = true;
                        any = true;
                    }
                }
            }
            any
        })
        .collect();
    let unmatched = (patterns.iter().zip(used))
        .filter_map(|(pattern, used)| (!used).then_some(pattern))
        .collect();
    (kept, unmatched)
}

/// Whether `text` is a `-benchtime`: a count such as `100x`, or a positive
/// number with `ns`, `us`, `ms`, `s` or `m`, as the runner reads it.
fn is_benchtime(text: &str) -> bool {
    hex_runtime::bench::parse_benchtime(text).is_some()
}

fn usage(message: &str) -> ExitCode {
    cli::usage_error("test", message, USAGE)
}

/// Whether a file with the text `text` may have an example in a doc
/// comment: only its doc comments, once read, say whether it has.
pub(crate) fn may_have_examples(text: &str) -> bool {
    text.contains(hex_types::examples::HEADING)
}

/// What a test program is built from: the modules of the package in
/// `src`, and the modules of the standard library whose examples it runs.
pub(crate) struct Sources<'a> {
    pub(crate) src: &'a Path,
    pub(crate) modules: &'a [Vec<String>],
    pub(crate) library: &'a [String],
}

/// `./src/Store.hex` and `src/Store.hex` are one file.
fn file_key(name: &str) -> String {
    name.strip_prefix("./").unwrap_or(name).to_string()
}

/// The program's uses of a test-only module that the test resolution did
/// not already see (FV32). `None` when there is no `src/main.hex`, or no
/// such use outside `seen`. The message is the one `hex build` prints.
fn ordinary_test_modules(
    src: &Path,
    mounts: &Mounts,
    seen: &HashSet<String>,
) -> Option<(Vec<Diagnostic>, Vec<SourceFile>)> {
    let main_path = src.join("main.hex");
    let text = std::fs::read_to_string(&main_path).ok()?;
    let main = SourceFile::new(main_path.display().to_string(), text);
    let parsed = parse(&main);
    let res = if mounts.is_empty() {
        let mut loader = DirLoader::new(src.to_path_buf());
        resolve_program(&main, &parsed.module, &mut loader)
    } else {
        let mut loader = PackageLoader::new(src.to_path_buf(), mounts);
        resolve_program(&main, &parsed.module, &mut loader)
    };
    let mut files = vec![main];
    files.extend(res.files.into_iter().map(|loaded| loaded.file));
    let found: Vec<Diagnostic> = parsed
        .diagnostics
        .into_iter()
        .chain(res.diagnostics)
        .filter(|diagnostic| {
            diagnostic
                .message
                .contains("only available in `.test.hex` files")
                && files
                    .iter()
                    .find(|file| file.contains(diagnostic.primary.span.start))
                    .is_some_and(|file| !seen.contains(&file_key(file.name())))
        })
        .collect();
    if found.is_empty() {
        None
    } else {
        Some((found, files))
    }
}

/// How the test program is built: measured with `-cover` in a mode, and
/// with LLVM (`-release`, for the compiler's own tests). `purpose` names
/// the cache of the build: `test`, or `verify` for `hex verify`, whose
/// program registers its model checks only.
#[derive(Clone, Copy)]
pub(crate) struct Build {
    pub(crate) cover: Option<hex_codegen::cover::Mode>,
    pub(crate) release: bool,
    pub(crate) purpose: &'static str,
}

/// Builds the test program of `sources` into `binary`. Once the program
/// is checked, `adjust` may change what it registers (`hex verify`), or
/// give `false` to build nothing, which gives `Ok(false)`.
pub(crate) fn build_tests(
    sources: &Sources,
    name: &str,
    binary: &Path,
    mounts: &Mounts,
    natives: &[crate::native::Library],
    build: Build,
    adjust: &mut dyn FnMut(&mut hex_types::Resolution) -> bool,
) -> Result<bool, u8> {
    let Sources {
        src,
        modules,
        library,
    } = *sources;
    let root = SourceFile::new("<tests>", "");
    let parsed = parse(&root);
    let res = if mounts.is_empty() {
        let mut loader = DirLoader::new(src.to_path_buf());
        resolve_tests_with(&root, &mut loader, modules, library)
    } else {
        let mut loader = PackageLoader::new(src.to_path_buf(), mounts);
        resolve_tests_with(&root, &mut loader, modules, library)
    };
    let mut res = res;
    let mut checked = check(&parsed.module, &mut res);
    let files: Vec<&SourceFile> = std::iter::once(&root)
        .chain(res.files.iter().map(|f| &f.file))
        .collect();
    let diagnostics: Vec<&Diagnostic> =
        res.diagnostics.iter().chain(&checked.diagnostics).collect();
    let errors = build::report(&diagnostics, &files);
    // A module the tests never reach is still part of the program. `hex
    // build` rejects `Test`, `Bench`, `Fuzz`, `Formal` and `PageTest`
    // there; `hex test` does too (FV32).
    let seen: HashSet<String> = res.files.iter().map(|f| file_key(f.file.name())).collect();
    let ordinary = ordinary_test_modules(src, mounts, &seen);
    let more = match &ordinary {
        Some((found, files)) => {
            let found: Vec<&Diagnostic> = found.iter().collect();
            let files: Vec<&SourceFile> = files.iter().collect();
            build::report(&found, &files)
        }
        None => 0,
    };
    let label = Path::new(name);
    if errors + more > 0 {
        return Err(build::failed(label, errors + more));
    }
    crate::native::as_read(natives, res.files.iter().map(|f| &f.file)).map_err(|message| {
        eprintln!("hex: {message}");
        FAILED
    })?;
    if !adjust(&mut res) {
        return Ok(false);
    }
    let files: Vec<&SourceFile> = std::iter::once(&root)
        .chain(res.files.iter().map(|f| &f.file))
        .collect();
    // The migrations of each schema (T228); the package is the working
    // directory.
    let own = src.parent().map(|dir| (dir, name));
    crate::migrations::embed(&mut checked, own, mounts).map_err(|message| {
        eprintln!("hex: {message}");
        FAILED
    })?;
    // The files of `Fs.embedText` and `Fs.embedBytes` (T447).
    let embedded = crate::embeds::read(&mut checked, &root, &res);
    if !embedded.is_empty() {
        let errors = build::report(&embedded.iter().collect::<Vec<_>>(), &files);
        return Err(build::failed(label, errors));
    }
    // What `-cover` measures: the package's own files that the tests
    // load, not the test files, nor the standard library or dependencies
    // (D167).
    let cover = build.cover.map(|mode| hex_codegen::cover::Options {
        files: (res.files.iter())
            .filter(|f| measured(f, src, &res, !library.is_empty()))
            .map(|f| f.id)
            .collect(),
        mode,
    });
    let mut program = hex_codegen::lower_tests_with(
        &root,
        &parsed.module,
        &res,
        &checked,
        cover.as_ref(),
        build.release,
    )
    .map_err(|d| {
        let errors = build::report(&d.iter().collect::<Vec<_>>(), &files);
        build::failed(label, errors)
    })?;
    if mounts.tzdata {
        program.embed_tzdata();
    }
    // The package is the working directory. A measured build keeps a
    // cache of its own, so that one does not push the other out.
    let stem = match cover {
        Some(_) => format!("{name}-{}-cover", build.purpose),
        None => format!("{name}-{}", build.purpose),
    };
    let opt = if build.release { Opt::Speed } else { Opt::None };
    build::emit(&program, &stem, opt, binary, Path::new(""), natives)
        .map(|()| true)
        .map_err(|message| {
            eprintln!("hex: {message}");
            FAILED
        })
}

/// Whether `-cover` measures the file `file`: a module of the package in
/// `src`, not a test file. With `-std` (`std_run`) it is the standard
/// library that is measured instead, by the examples in its doc
/// comments (D168).
fn measured(
    file: &hex_types::resolve::LoadedFile,
    src: &Path,
    res: &hex_types::Resolution,
    std_run: bool,
) -> bool {
    if std_run {
        return res.stdlib_files.contains(&file.id);
    }
    let name = file.file.name();
    !res.stdlib_files.contains(&file.id)
        && file.path.len() == 1
        && name.ends_with(".hex")
        && !name.ends_with(".test.hex")
        && Path::new(name).starts_with(src)
}
