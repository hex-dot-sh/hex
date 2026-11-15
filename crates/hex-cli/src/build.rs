//! `hex build`: from a `.hex` file, or a package, to a binary (T37, D19, T57).
//!
//! The program and the modules it uses are checked, compiled to an object
//! file with Cranelift, or with LLVM for `--release` (D60, T92), and
//! linked by `cc` with `libhex_runtime.a`, found through `HEX_RUNTIME_LIB`
//! or next to the `hex` executable. The binary is written to the working
//! directory. A file is named after itself (`app.hex` writes `./app`); a
//! package is named after `[package].name`.
//!
//! A Cranelift build keeps its compiled functions in
//! `target/cache/<binary>` at the program's root, the package's directory
//! or the file's, and a rebuild compiles only the functions that changed
//! (T95, D69).

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use hex_codegen::backend::{self, Opt};
use hex_codegen::cache::Cache;
use hex_syntax::{parse, Diagnostic, Severity, SourceFile};
use hex_types::loader::DepRoot;
use hex_types::{check, check_main, resolve_program, DirLoader, PackageLoader};

use crate::cli::{self, FAILED};
use crate::package;

const USAGE: &str = "hex build [--release] [<file.hex>]";

pub const HELP: &str = "\
hex build - build a binary

Usage: hex build [--release] [<file.hex>]

Checks the program and the modules it uses, compiles it, and links it with
the runtime. With a file, the binary goes to the working directory, named
after the file: `hex build app.hex` writes `./app`. Modules are found next
to the file.

With no file, in a directory that has `hex.toml`, the program is
`src/main.hex` and modules are found in `src/`. The binary is named after
the package, so package `todo-api` writes `./todo-api`. `[native]` builds
that Cargo crate and links it; `src/native.hex` is the generated bindings.

A build without `--release` keeps what it compiled in `target/cache/`, in
the package's directory or the file's, and the next build compiles only
the functions that changed. Deleting `target/` is always safe.

Options:
  --release   Optimize the build with LLVM; without it, Cranelift builds
              quickly
";

pub fn run(args: &[String]) -> ExitCode {
    if cli::wants_help(args) {
        return cli::help(HELP);
    }
    let mut release = false;
    let mut files = Vec::new();
    for arg in args {
        match arg.as_str() {
            "--release" => release = true,
            "--target" => {
                return usage("`--target` is not supported yet; M1 builds for this machine");
            }
            _ if arg.starts_with("--target=") => {
                return usage("`--target` is not supported yet; M1 builds for this machine");
            }
            _ if arg.starts_with('-') => return usage(&format!("unknown option `{arg}`")),
            _ => files.push(arg),
        }
    }
    if release && !cfg!(feature = "llvm") {
        eprintln!("hex: {NO_LLVM}");
        return ExitCode::from(FAILED);
    }
    let opt = opt_of(release);
    match files.as_slice() {
        [] => match package::load(Path::new(".")) {
            Ok(Some(pkg)) => finish(build_named(
                &pkg.main,
                opt,
                Path::new(""),
                &pkg.name,
                &pkg.deps,
            )),
            Ok(None) => usage(
                "give one file to build, as in `hex build hello.hex`, \
                 or run it in a directory with `hex.toml`",
            ),
            Err(status) => ExitCode::from(status),
        },
        [file] => finish(build(Path::new(file), opt)),
        _ => usage("give one file to build, as in `hex build hello.hex`"),
    }
}

fn opt_of(release: bool) -> Opt {
    if release {
        Opt::Speed
    } else {
        Opt::None
    }
}

fn finish(built: Result<PathBuf, u8>) -> ExitCode {
    match built {
        Ok(_) => ExitCode::SUCCESS,
        Err(status) => ExitCode::from(status),
    }
}

fn usage(message: &str) -> ExitCode {
    cli::usage_error("build", message, USAGE)
}

/// Builds `path` into a binary in the working directory; on failure, the
/// errors are printed and the exit status returned.
pub fn build(path: &Path, opt: Opt) -> Result<PathBuf, u8> {
    build_into(path, opt, Path::new(""))
}

/// Builds `path` into a binary in the directory `dir`, named after the file.
pub fn build_into(path: &Path, opt: Opt, dir: &Path) -> Result<PathBuf, u8> {
    compile(path, opt, dir, None, &[], &[], false).map(|(binary, _)| binary)
}

/// Builds `path` into `dir`, naming the binary `name` (a package build).
/// `deps` are the package's dependencies, mounted as modules (T103).
pub(crate) fn build_named(
    path: &Path,
    opt: Opt,
    dir: &Path,
    name: &str,
    deps: &[DepRoot],
) -> Result<PathBuf, u8> {
    named(path, opt, dir, name, deps, false).map(|(binary, _)| binary)
}

/// [`build_named`], also giving the name of each compiled function by its
/// index, for `hex prof` (T139).
pub(crate) fn build_listed(
    path: &Path,
    opt: Opt,
    dir: &Path,
    name: &str,
    deps: &[DepRoot],
) -> Result<(PathBuf, Vec<String>), u8> {
    named(path, opt, dir, name, deps, true)
}

fn named(
    path: &Path,
    opt: Opt,
    dir: &Path,
    name: &str,
    deps: &[DepRoot],
    listed: bool,
) -> Result<(PathBuf, Vec<String>), u8> {
    let package_dir = path
        .parent()
        .and_then(Path::parent)
        .unwrap_or(Path::new("."));
    let natives =
        crate::native::prepare(package_dir, deps, opt == Opt::Speed).map_err(|message| {
            eprintln!("hex: {message}");
            FAILED
        })?;
    compile(path, opt, dir, Some(name), deps, &natives, listed)
}

/// [`build_into`], also giving the name of each compiled function by its
/// index, for `hex prof` (T139).
pub(crate) fn build_into_listed(
    path: &Path,
    opt: Opt,
    dir: &Path,
) -> Result<(PathBuf, Vec<String>), u8> {
    compile(path, opt, dir, None, &[], &[], true)
}

/// Builds `path` into a binary in the directory `dir`; gives its path and,
/// when `listed`, the names of its compiled functions, by index.
fn compile(
    path: &Path,
    opt: Opt,
    dir: &Path,
    name: Option<&str>,
    deps: &[DepRoot],
    natives: &[PathBuf],
    listed: bool,
) -> Result<(PathBuf, Vec<String>), u8> {
    let fail = |message: String| {
        eprintln!("hex: {message}");
        FAILED
    };
    if path.extension().is_none_or(|ext| ext != "hex") {
        return Err(fail(format!("`{}` is not a `.hex` file", path.display())));
    }
    let text = std::fs::read_to_string(path).map_err(|e| {
        fail(format!(
            "cannot read `{}`: {}",
            path.display(),
            cli::io_text(&e)
        ))
    })?;
    let stem = match name {
        Some(name) => name.to_string(),
        None => path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("main")
            .to_string(),
    };
    // `cc -o src` cannot replace a directory, and says so badly (T59a).
    let output = dir.join(&stem);
    if output.is_dir() {
        let rename = match name {
            Some(_) => "rename the package in `hex.toml`".to_string(),
            None => format!("rename `{}`", path.display()),
        };
        return Err(fail(format!(
            "cannot write the binary `{}`: a directory has that name; {rename}",
            output.display()
        )));
    }

    let file = SourceFile::new(path.display().to_string(), text);
    let parsed = parse(&file);
    let root = path.parent().map(Path::to_path_buf).unwrap_or_default();
    let root = if root.as_os_str().is_empty() {
        PathBuf::from(".")
    } else {
        root
    };
    let res = if deps.is_empty() {
        let mut loader = DirLoader { root };
        resolve_program(&file, &parsed.module, &mut loader)
    } else {
        let mut loader = PackageLoader {
            root,
            deps: deps.to_vec(),
        };
        resolve_program(&file, &parsed.module, &mut loader)
    };
    let checked = check(&parsed.module, &res);
    let main = check_main(&parsed.module, &res, &checked);
    let files: Vec<&SourceFile> = std::iter::once(&file)
        .chain(res.files.iter().map(|f| &f.file))
        .collect();
    let diagnostics: Vec<&Diagnostic> = parsed
        .diagnostics
        .iter()
        .chain(&res.diagnostics)
        .chain(&checked.diagnostics)
        .chain(&main)
        .collect();
    let errors = report(&diagnostics, &files);
    if errors > 0 {
        return Err(failed(path, errors));
    }

    let program =
        hex_codegen::lower(&file, &parsed.module, &res, &checked).map_err(|diagnostics| {
            let errors = report(&diagnostics.iter().collect::<Vec<_>>(), &files);
            failed(path, errors)
        })?;
    // A package's program is `src/main.hex` in the package's directory.
    let root = match name {
        Some(_) => path.parent().and_then(Path::parent),
        None => path.parent(),
    };
    emit(
        &program,
        &stem,
        opt,
        &output,
        root.unwrap_or(Path::new("")),
        natives,
    )
    .map_err(fail)?;
    let names = match listed {
        true => program.functions.iter().map(|f| f.name.clone()).collect(),
        false => Vec::new(),
    };
    Ok((output, names))
}

/// Where the cache of the binary `stem` is, for the program whose root is
/// `root` (D69).
pub(crate) fn cache_path(root: &Path, stem: &str) -> PathBuf {
    root.join("target").join("cache").join(stem)
}

/// Compiles `program` and links it with the runtime into `output`; a
/// Cranelift build uses the cache at the program's root, `root`.
pub(crate) fn emit(
    program: &hex_codegen::ir::Program,
    stem: &str,
    opt: Opt,
    output: &Path,
    root: &Path,
    natives: &[PathBuf],
) -> Result<(), String> {
    let object = match opt {
        Opt::None => {
            let path = cache_path(root, stem);
            let mut cache = Cache::load(&path);
            let object = backend::object_cached(program, stem, &mut cache)?;
            if let Err(e) = cache.save(&path) {
                eprintln!(
                    "hex: cannot write the build cache `{}`: {}; the next build \
                     compiles everything again",
                    path.display(),
                    cli::io_text(&e)
                );
            }
            object
        }
        Opt::Speed => release_object(program, stem)?,
    };
    let runtime = runtime_lib()?;
    let object_path = std::env::temp_dir().join(format!("hex-{}-{stem}.o", std::process::id()));
    std::fs::write(&object_path, object).map_err(|e| {
        format!(
            "cannot write `{}`: {}",
            object_path.display(),
            cli::io_text(&e)
        )
    })?;
    let linked = link(&object_path, &runtime, natives, output);
    let _ = std::fs::remove_file(&object_path);
    linked
}

/// Why `--release` fails in a `hex` built without LLVM (D60).
const NO_LLVM: &str = "`--release` builds with LLVM 19, which this `hex` was built without; \
     build `hex` with LLVM (`cargo build -p hex-cli --features llvm`), \
     or leave out `--release` to build with Cranelift";

/// The object file for `--release`, through LLVM (T92).
#[cfg(feature = "llvm")]
fn release_object(program: &hex_codegen::ir::Program, stem: &str) -> Result<Vec<u8>, String> {
    hex_codegen::llvm::object(program, stem)
}

#[cfg(not(feature = "llvm"))]
fn release_object(_: &hex_codegen::ir::Program, _: &str) -> Result<Vec<u8>, String> {
    Err(NO_LLVM.to_string())
}

/// Prints the diagnostics; returns how many are errors.
pub(crate) fn report(diagnostics: &[&Diagnostic], files: &[&SourceFile]) -> usize {
    for diagnostic in diagnostics {
        eprint!("{}", diagnostic.render_files(files));
        eprintln!();
    }
    diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .count()
}

pub(crate) fn failed(path: &Path, errors: usize) -> u8 {
    let plural = if errors == 1 { "error" } else { "errors" };
    eprintln!(
        "hex: could not build `{}` ({errors} {plural})",
        path.display()
    );
    FAILED
}

/// `libhex_runtime.a`: from `HEX_RUNTIME_LIB`, or next to `hex`.
fn runtime_lib() -> Result<PathBuf, String> {
    if let Some(path) = std::env::var_os("HEX_RUNTIME_LIB") {
        let path = PathBuf::from(path);
        return if path.is_file() {
            Ok(path)
        } else {
            Err(format!(
                "HEX_RUNTIME_LIB is `{}`, which is not a file",
                path.display()
            ))
        };
    }
    let beside = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join("libhex_runtime.a")));
    match beside {
        Some(path) if path.is_file() => Ok(path),
        _ => Err(
            "cannot find `libhex_runtime.a`; put it next to the `hex` executable, \
                  or set HEX_RUNTIME_LIB to its path"
                .to_string(),
        ),
    }
}

/// Links the program's object with the runtime into `output` with `cc`.
/// `natives` are static libraries from `[native]` crates (T108).
fn link(object: &Path, runtime: &Path, natives: &[PathBuf], output: &Path) -> Result<(), String> {
    let mut cc = Command::new("cc");
    cc.arg(object);
    for native in natives {
        cc.arg(native);
    }
    cc.arg(runtime).arg("-o").arg(output);
    // The runtime is one object file (T83): without this, all of it is in
    // every program, `Json.parse` (T97) too.
    if cfg!(target_os = "macos") {
        cc.arg("-Wl,-dead_strip");
    } else {
        cc.arg("-Wl,--gc-sections");
    }
    // `Tls` reads the system's root certificates from the keychain (T122):
    // programs that do not use it do not load the frameworks.
    if cfg!(target_os = "macos") {
        cc.args(["-framework", "Security", "-framework", "CoreFoundation"]);
        cc.arg("-Wl,-dead_strip_dylibs");
    }
    // What the Rust standard library in the runtime needs.
    if cfg!(target_os = "linux") {
        cc.args(["-lpthread", "-ldl", "-lm", "-lrt", "-lutil"]);
    }
    let result = cc
        .output()
        .map_err(|e| format!("cannot run `cc` to link the program: {e}; install a C compiler"))?;
    if result.status.success() {
        Ok(())
    } else {
        Err(format!(
            "linking failed:\n{}",
            String::from_utf8_lossy(&result.stderr)
        ))
    }
}
