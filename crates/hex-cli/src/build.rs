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
//! (T95, D69). A `--release` build keeps the objects of its units in
//! `target/cache/<binary>.release` and compiles only the units that
//! changed (FV34, D383).
//!
//! When nothing changed at all, `hex build` stops before it checks the
//! program ([`crate::fresh`], D395).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use hex_codegen::backend::{self, Opt};
use hex_codegen::cache::Cache;
use hex_codegen::target::{Os, Target};
use hex_codegen::threads;
use hex_syntax::{parse, Diagnostic, Severity, SourceFile};
use hex_types::loader::Mounts;
use hex_types::{check, check_main, resolve_program, DirLoader, PackageLoader};

use crate::app::App;
use crate::cli::{self, FAILED};
use crate::fresh::{Fresh, Inputs};
use crate::link::Shape;
use crate::native::Native;
use crate::package;
use crate::workspace::{self, Plan};

const USAGE: &str = "hex build [-p <member>] [--release] [--target <target>] [<file.hex>]";

pub const HELP: &str = "\
hex build - build a binary

Usage: hex build [-p <member>] [--release] [--target <target>] [<file.hex>]

Checks the program and the modules it uses, compiles it, and links it with
the runtime. With a file, the binary goes to the working directory, named
after the file: `hex build app.hex` writes `./app`. Its modules are the
files next to it; the folders below are read only in the `src/` of a
package.

With no file, in a directory that has `hex.toml`, the program is
`src/main.hex` and modules are found in `src/`. The binary is named after
the package, so package `todo-api` writes `./todo-api`. `[native]` builds
that Cargo crate and links it; `src/native.hex` is the generated bindings.
For a phone or a browser a package with `[app]` in `hex.toml` becomes an
app, with the program and the files it needs: `./Hills.app` for iOS,
`./Hills.apk` for Android, and for a browser `./Hills.web`, a folder to put
on any web server.

A build without `--release` keeps what it compiled in `target/cache/`, in
the package's directory or the file's, and the next build compiles only
the functions that changed. A `--release` build keeps the program it
compiled there too, and compiles it again only when the program changed.
When nothing changed since the last build, there is nothing to do and the
binary stays as it is. Deleting `target/` is always safe.

In a workspace (a `hex.toml` with `[workspace]`), `hex build` in the root
builds every member that has `src/main.hex`, each binary in its member's
folder, and `-p <member>` builds one (a member is named by its
`[package].name`). The members share one `target/` in the root, and one
compile cache in it, so a function that two members have in common is
compiled once. A build of one member keeps in that cache only the
functions of that build.

`[browser]` in `hex.toml` names members that are programs for the browser,
each with a folder of the package: with `app = \"public\"`, a build of the
package first builds `app` as `--release --target wasm32-browser` does,
into `public/`. A build of every member then builds `app` only so.

Options:
  --release          Optimize the build with LLVM; without it, Cranelift
                     builds quickly
  --target <target>  Build for another machine: x86_64-linux,
                     aarch64-linux, x86_64-macos, aarch64-macos (arm64
                     is aarch64), x86_64-windows, wasm32-browser,
                     aarch64-ios, aarch64-ios-simulator,
                     aarch64-android or x86_64-android, which is an
                     emulator. A Linux binary is linked statically with
                     musl by `zig cc`, so it runs on any distribution; a
                     Windows one, also by `zig cc`, is an `.exe`; building
                     for macOS on Linux needs SDKROOT, iOS needs a Mac
                     with Xcode, and Android its NDK. A release of `hex`
                     has the runtimes for Windows and the browser; for the
                     others, set HEX_RUNTIME_DIR.
                     wasm32-browser is a web page, with --release only:
                     without `[app]` it writes `<name>.wasm` and
                     `<name>.js`, a module whose `start()` runs the
                     program. It links with `zig` or the linker of an
                     installed Rust.
";

pub fn run(args: &[String]) -> ExitCode {
    if cli::wants_help(args) {
        return cli::help(HELP);
    }
    // From the root of a workspace: every member, or one with `-p` (T188).
    // A file given by name is built where it is.
    let fan_out = !has_file(args);
    let status = match workspace::plan("build", args, fan_out) {
        Err(status) => status,
        Ok(Plan::Here {
            args,
            workspace: root,
        }) => {
            if let Some(root) = root {
                share_cache(root);
            }
            run_here(&args)
        }
        Ok(Plan::Members {
            root,
            folders,
            args,
        }) => {
            share_cache(root);
            let one = folders.len() == 1;
            let mut built = 0;
            // A build that names the browser is for every program.
            let for_browser = match browser_target(&args) {
                true => Vec::new(),
                false => crate::browser::named_by(&folders),
            };
            let status =
                workspace::each(&folders, |member| match package::program(Path::new(".")) {
                    // A library has no binary of its own: it is built into
                    // the members that use it.
                    Ok(false) if !one => ExitCode::SUCCESS,
                    // Built with the member that has it in `[browser]`.
                    _ if !one && for_browser.iter().any(|name| name == member) => ExitCode::SUCCESS,
                    _ => {
                        built += 1;
                        run_here(&args)
                    }
                });
            if built == 0 && status == ExitCode::SUCCESS {
                eprintln!(
                    "hex build: no member of the workspace has `src/main.hex`, so there is \
                     no program to build"
                );
                finish_shared();
                return ExitCode::from(FAILED);
            }
            status
        }
    };
    finish_shared();
    status
}

/// Whether `args` name the browser as the target.
fn browser_target(args: &[String]) -> bool {
    let name = Target::browser().name();
    args.iter()
        .any(|arg| arg.strip_prefix("--target=").unwrap_or(arg) == name)
}

/// Whether `args` give a `.hex` file to build, not a package.
fn has_file(args: &[String]) -> bool {
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        if arg == "--target" || arg == "-p" || arg == "--package" {
            args.next();
        } else if !arg.starts_with('-') {
            return true;
        }
    }
    false
}

/// `hex build` in the working directory.
fn run_here(args: &[String]) -> ExitCode {
    let mut release = false;
    let mut target = Target::host();
    let mut files = Vec::new();
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        let named = match arg.as_str() {
            "--release" => {
                release = true;
                continue;
            }
            "--target" => match rest.next() {
                Some(name) => name.as_str(),
                None => return usage("`--target` needs a target, as in `--target x86_64-linux`"),
            },
            _ if arg.starts_with("--target=") => &arg["--target=".len()..],
            _ if arg.starts_with('-') => return usage(&format!("unknown option `{arg}`")),
            _ => {
                files.push(arg);
                continue;
            }
        };
        match Target::parse(named) {
            Some(t) => target = t,
            None => {
                return usage(&format!(
                    "unknown target `{named}`; the targets are {}",
                    Target::ALL.map(|t| format!("`{t}`")).join(", ")
                ))
            }
        }
    }
    if release && !cfg!(feature = "llvm") {
        eprintln!("hex: {NO_LLVM}");
        return ExitCode::from(FAILED);
    }
    if target.os == Os::Browser && !release {
        eprintln!("hex: {NOT_RELEASE}");
        return ExitCode::from(FAILED);
    }
    let opt = opt_of(release);
    match files.as_slice() {
        [] => match package::load(Path::new(".")) {
            Ok(Some(pkg)) => {
                // First, as the package may hold their files
                // (`Fs.embedBytes`).
                if target.os != Os::Browser {
                    let built = crate::browser::programs(Path::new(".")).and_then(|programs| {
                        programs.map_or(Ok(()), |p| p.build(true).map(|_| ()))
                    });
                    if let Err(status) = built {
                        return ExitCode::from(status);
                    }
                }
                finish(
                    named(
                        &pkg.main,
                        opt,
                        target,
                        Path::new(""),
                        &pkg.name,
                        &pkg.mounts,
                        Purpose::Binary,
                    )
                    .map(|(binary, _)| binary),
                )
            }
            Ok(None) => usage(
                "give one file to build, as in `hex build hello.hex`, \
                 or run it in a directory with `hex.toml`",
            ),
            Err(status) => ExitCode::from(status),
        },
        [file] => finish(
            compile(
                Path::new(file),
                opt,
                target,
                Path::new(""),
                None,
                &Mounts::default(),
                &[],
                Purpose::Binary,
            )
            .map(|(binary, _)| binary),
        ),
        _ => usage("give one file to build, as in `hex build hello.hex`"),
    }
}

/// What a build is for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Purpose {
    /// The binary, which is left as it is when nothing changed: `hex
    /// build`.
    Binary,
    /// The binary, always built: for the commands that build a program to
    /// run it, in a folder of their own.
    Run,
    /// [`Purpose::Run`], with the names of the compiled functions.
    Listed,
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

/// Builds `path` into a binary in the directory `dir`, named after the file.
pub fn build_into(path: &Path, opt: Opt, dir: &Path) -> Result<PathBuf, u8> {
    compile(
        path,
        opt,
        Target::host(),
        dir,
        None,
        &Mounts::default(),
        &[],
        Purpose::Run,
    )
    .map(|(binary, _)| binary)
}

/// Builds `path` into `dir`, naming the binary `name` (a package build).
/// `mounts` are the package's dependencies, mounted as modules (T103),
/// and the names its `hex.toml` gives to built-in modules (D138).
pub(crate) fn build_named(
    path: &Path,
    opt: Opt,
    dir: &Path,
    name: &str,
    mounts: &Mounts,
) -> Result<PathBuf, u8> {
    named(path, opt, Target::host(), dir, name, mounts, Purpose::Run).map(|(binary, _)| binary)
}

/// [`build_named`] for the browser: gives the `.wasm`, with its modules
/// beside it.
pub(crate) fn build_browser(
    path: &Path,
    dir: &Path,
    name: &str,
    mounts: &Mounts,
) -> Result<PathBuf, u8> {
    if !cfg!(feature = "llvm") {
        eprintln!("hex: {NO_LLVM}");
        return Err(FAILED);
    }
    let target = Target::browser();
    named(path, Opt::Speed, target, dir, name, mounts, Purpose::Run).map(|(binary, _)| binary)
}

/// [`build_named`], also giving the name of each compiled function by its
/// symbol, for `hex prof` (T139).
pub(crate) fn build_listed(
    path: &Path,
    opt: Opt,
    dir: &Path,
    name: &str,
    mounts: &Mounts,
) -> Result<(PathBuf, HashMap<String, String>), u8> {
    named(
        path,
        opt,
        Target::host(),
        dir,
        name,
        mounts,
        Purpose::Listed,
    )
}

#[allow(clippy::too_many_arguments)]
fn named(
    path: &Path,
    opt: Opt,
    target: Target,
    dir: &Path,
    name: &str,
    mounts: &Mounts,
    purpose: Purpose,
) -> Result<(PathBuf, HashMap<String, String>), u8> {
    let package_dir = path
        .parent()
        .and_then(Path::parent)
        .unwrap_or(Path::new("."));
    let natives = crate::native::prepare(package_dir, &mounts.deps, opt == Opt::Speed, target)
        .map_err(|message| {
            eprintln!("hex: {message}");
            FAILED
        })?;
    compile(
        path,
        opt,
        target,
        dir,
        Some(name),
        mounts,
        &natives,
        purpose,
    )
}

/// [`build_into`], also giving the name of each compiled function by its
/// index, for `hex prof` (T139).
pub(crate) fn build_into_listed(
    path: &Path,
    opt: Opt,
    dir: &Path,
) -> Result<(PathBuf, HashMap<String, String>), u8> {
    compile(
        path,
        opt,
        Target::host(),
        dir,
        None,
        &Mounts::default(),
        &[],
        Purpose::Listed,
    )
}

/// Whether the file at `path`, given by name, is in no package: not under
/// the `src/` of a folder with a `hex.toml`. Its modules are the files
/// beside it. Its folder may be any, a home folder too, so it is not
/// walked as the `src/` of a package is.
pub(crate) fn alone(path: &Path) -> bool {
    (path.canonicalize().ok()).is_none_or(|whole| hex_types::loader::package_src(&whole).is_none())
}

/// Builds `path` into a binary in the directory `dir`; gives its path and,
/// for [`Purpose::Listed`], the names of its compiled functions, by index.
#[allow(clippy::too_many_arguments)]
fn compile(
    path: &Path,
    opt: Opt,
    target: Target,
    dir: &Path,
    name: Option<&str>,
    mounts: &Mounts,
    natives: &[Native],
    purpose: Purpose,
) -> Result<(PathBuf, HashMap<String, String>), u8> {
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
    // One for the browser that a server has (`[browser]`) is in its page.
    let is_part = target.os == Os::Browser && purpose != Purpose::Binary;
    let app = match (name, &mounts.app) {
        (Some(_), Some(decl)) if !is_part => {
            let package = path.parent().and_then(Path::parent);
            let package = package.unwrap_or(Path::new(""));
            let library = format!("{}.so", cache_name(&stem, opt, target));
            let library = cache_path(&cache_root(path, name), &library);
            App::read(decl, package, dir, &stem, target, natives, library).map_err(fail)?
        }
        _ => None,
    };
    // `cc -o src` cannot replace a directory, and says so badly (T59a).
    let output = match (&app, target.os) {
        (Some(app), _) => app.output(),
        (None, Os::Windows) => dir.join(format!("{stem}.exe")),
        (None, Os::Browser) => dir.join(format!("{stem}.wasm")),
        _ => dir.join(&stem),
    };
    if target.os == Os::Browser {
        crate::browser::check_output(&output, natives).map_err(fail)?;
    } else if output.is_dir() {
        let rename = match name {
            Some(_) => "rename the package in `hex.toml`".to_string(),
            None => format!("rename `{}`", path.display()),
        };
        return Err(fail(format!(
            "cannot write the binary `{}`: a directory has that name; {rename}",
            output.display()
        )));
    }

    let fresh = match purpose {
        // A program for the browser is several files, and is always built.
        Purpose::Binary if target.os != Os::Browser => {
            let stamp = cache_path(
                &cache_root(path, name),
                &format!("{}.stamp", cache_name(&stem, opt, target)),
            );
            let alone = name.is_none() && alone(path);
            Fresh::new(
                stamp,
                path,
                alone,
                opt,
                target,
                &output,
                mounts,
                natives,
                app.as_ref(),
            )
        }
        _ => None,
    };
    if fresh.as_ref().is_some_and(Fresh::is_built) {
        if std::env::var_os("HEX_BUILD_STATS").is_some() {
            eprintln!("hex: {stem}: up to date");
        }
        return Ok((output, HashMap::new()));
    }

    let file = SourceFile::new(path.display().to_string(), text);
    compile_file(
        path,
        file,
        opt,
        target,
        &output,
        &stem,
        name,
        mounts,
        natives,
        purpose,
        fresh,
        app.as_ref(),
    )
}

/// Builds the program `text`, of a package `name` whose source folder is
/// `src`, into `dir`, as `hex build` builds `src/main.hex`: for a program
/// written by a command, such as the one `hex api openapi` runs (T427).
/// `file_name` names it in messages.
pub(crate) fn build_source(
    src: &Path,
    file_name: &str,
    text: String,
    dir: &Path,
    name: &str,
    mounts: &Mounts,
) -> Result<PathBuf, u8> {
    let path = src.join(file_name);
    let package_dir = src.parent().unwrap_or(Path::new("."));
    let natives = crate::native::prepare(package_dir, &mounts.deps, false, Target::host())
        .map_err(|message| {
            eprintln!("hex: {message}");
            FAILED
        })?;
    let file = SourceFile::new(path.display().to_string(), text);
    let output = dir.join(name);
    compile_file(
        &path,
        file,
        Opt::None,
        Target::host(),
        &output,
        name,
        Some(name),
        mounts,
        &natives,
        Purpose::Run,
        None,
        None,
    )
    .map(|(binary, _)| binary)
}

/// The rest of [`compile`], from the text of `path` in `file`.
#[allow(clippy::too_many_arguments)]
fn compile_file(
    path: &Path,
    file: SourceFile,
    opt: Opt,
    target: Target,
    output: &Path,
    stem: &str,
    name: Option<&str>,
    mounts: &Mounts,
    natives: &[Native],
    purpose: Purpose,
    fresh: Option<Fresh>,
    app: Option<&App>,
) -> Result<(PathBuf, HashMap<String, String>), u8> {
    let fail = |message: String| {
        eprintln!("hex: {message}");
        FAILED
    };
    let parsed = parse(&file);
    let root = path.parent().map(Path::to_path_buf).unwrap_or_default();
    let root = if root.as_os_str().is_empty() {
        PathBuf::from(".")
    } else {
        root
    };
    let mut res = if name.is_none() && alone(path) {
        let mut loader = DirLoader::beside(root);
        resolve_program(&file, &parsed.module, &mut loader)
    } else if mounts.is_empty() {
        let mut loader = DirLoader::new(root);
        resolve_program(&file, &parsed.module, &mut loader)
    } else {
        let mut loader = PackageLoader::new(root, mounts);
        resolve_program(&file, &parsed.module, &mut loader)
    };
    let mut checked = check(&parsed.module, &mut res);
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
    let warned = !diagnostics.is_empty();

    // The migrations of each schema (T228): the package's own, from the
    // package of a file given by name too, and its dependencies'.
    let own = match name {
        Some(name) => path
            .parent()
            .and_then(Path::parent)
            .map(|dir| (dir.to_path_buf(), name.to_string())),
        None => crate::migrations::package_of(path),
    };
    let own = own
        .as_ref()
        .map(|(dir, name)| (dir.as_path(), name.as_str()));
    let migrations = crate::migrations::embed(&mut checked, own, mounts).map_err(fail)?;
    // The files of `Fs.embedText` and `Fs.embedBytes` (T447).
    let embedded = crate::embeds::read(&mut checked, &file, &res);
    if !embedded.is_empty() {
        let errors = report(&embedded.iter().collect::<Vec<_>>(), &files);
        return Err(failed(path, errors));
    }

    let lowered = match opt {
        Opt::None => hex_codegen::lower(&file, &parsed.module, &res, &checked),
        Opt::Speed => {
            let width = target.width();
            hex_codegen::lower_release_for(&file, &parsed.module, &res, &checked, width)
        }
    };
    let mut program = lowered.map_err(|diagnostics| {
        let errors = report(&diagnostics.iter().collect::<Vec<_>>(), &files);
        failed(path, errors)
    })?;
    // `[build] tzdata = true` (T165): the copy of the zone database. A
    // browser always has its own.
    if mounts.tzdata && target.os != Os::Browser {
        program.embed_tzdata();
    }
    let root = cache_root(path, name);
    let shape = match app {
        Some(app) if app.is_library() => Shape::Library,
        _ if mounts.windowed => Shape::Windowed,
        _ => Shape::Program,
    };
    if let Some(app) = app {
        app.clear().map_err(fail)?;
    }
    let binary = app.map_or_else(|| output.to_path_buf(), App::binary);
    emit_for(&program, stem, opt, target, shape, &binary, &root, natives).map_err(fail)?;
    if let Some(app) = app {
        let cache = root.join("target").join("cache");
        app.finish(target, opt == Opt::Speed, &cache)
            .map_err(fail)?;
    }
    // A warning is given again by every build, so that program is always
    // built.
    if let (Some(fresh), true) = (fresh, !warned) {
        let mut inputs = Inputs::default();
        inputs.source(&file);
        // The standard library is in `hex` itself.
        for file in &res.files {
            if !res.stdlib_files.contains(&file.id) {
                inputs.source(&file.file);
            }
        }
        for (folder, files) in migrations {
            inputs.migrations(folder, &files);
        }
        crate::embeds::inputs(&checked, &mut inputs);
        fresh.keep(&inputs);
    }
    let names = match purpose {
        Purpose::Listed => symbols(&program, opt),
        _ => HashMap::new(),
    };
    Ok((output.to_path_buf(), names))
}

/// The folder whose `target/` holds the cache of the program at `path`:
/// the package's directory, as its program is `src/main.hex` there, or the
/// file's; the workspace's root for a member of one (T188).
fn cache_root(path: &Path, name: Option<&str>) -> PathBuf {
    if let (Some(shared), Some(_)) = (shared_root(), name) {
        return shared;
    }
    let root = match name {
        Some(_) => path.parent().and_then(Path::parent),
        None => path.parent(),
    };
    root.unwrap_or(Path::new("")).to_path_buf()
}

/// The name of each compiled function by its symbol, for `hex prof`.
fn symbols(program: &hex_codegen::ir::Program, opt: Opt) -> HashMap<String, String> {
    let symbols = match opt {
        Opt::None => backend::symbols(program),
        Opt::Speed => hex_codegen::units::symbols(program),
    };
    let names = program.functions.iter().map(|f| f.name.clone());
    symbols.into_iter().zip(names).collect()
}

/// The compile cache that the members of a workspace share (T188, D69):
/// one file in the root's `target/`, which every member's build reads and
/// adds to, so a function that two members have in common (the code of a
/// package they both use, or one instance of a generic function) is
/// compiled once. A build of several members keeps one [`Cache`] in
/// memory and writes it when the last member is done; the file holds the
/// functions of that build, so a build of one member alone writes only
/// that member's.
struct Shared {
    root: PathBuf,
    caches: Vec<(PathBuf, Cache)>,
}

thread_local! {
    static SHARED: std::cell::RefCell<Option<Shared>> = const { std::cell::RefCell::new(None) };
}

/// From now on the cache of a member of the workspace at `root` is the
/// shared one, until [`finish_shared`].
pub(crate) fn share_cache(root: PathBuf) {
    SHARED.with(|shared| {
        *shared.borrow_mut() = Some(Shared {
            root,
            caches: Vec::new(),
        });
    });
}

pub(crate) fn shared_root() -> Option<PathBuf> {
    SHARED.with(|shared| shared.borrow().as_ref().map(|shared| shared.root.clone()))
}

/// Writes the shared caches.
pub(crate) fn finish_shared() {
    let Some(shared) = SHARED.with(|shared| shared.borrow_mut().take()) else {
        return;
    };
    for (path, cache) in &shared.caches {
        // The members take turns in this cache: what one build did not use
        // is what another does (T262, D310).
        save_cache(cache, path, true);
    }
}

fn save_cache(cache: &Cache, path: &Path, keep_unused: bool) {
    let saved = if keep_unused {
        cache.save_keeping(path, hex_codegen::cache::UNUSED_LIMIT)
    } else {
        cache.save(path)
    };
    if let Err(e) = saved {
        eprintln!(
            "hex: cannot write the build cache `{}`: {}; the next build \
             compiles everything again",
            path.display(),
            cli::io_text(&e)
        );
    }
}

/// The name of the cache of the binary `stem`, for `opt` and `target`.
fn cache_name(stem: &str, opt: Opt, target: Target) -> String {
    let mut name = stem.to_string();
    if !target.native {
        name = format!("{name}-{}", target.name());
    }
    // Apart from the functions of the Cranelift builds, so that neither
    // build pushes out what the other left (D383).
    if opt == Opt::Speed {
        name.push_str(".release");
    }
    name
}

/// Runs `build` with the cache of the binary `stem`, for `opt` and
/// `target`, and keeps what it left there: a file of its own, or the one
/// that the workspace at `root` shares.
fn with_cache<T>(
    stem: &str,
    opt: Opt,
    root: &Path,
    target: Target,
    build: impl FnOnce(&mut Cache) -> Result<T, String>,
) -> Result<T, String> {
    let shared = shared_root().as_deref() == Some(root);
    let name = if shared { "workspace" } else { stem };
    let path = cache_path(root, &cache_name(name, opt, target));
    if !shared {
        let mut cache = Cache::load(&path);
        let built = build(&mut cache)?;
        stats(stem, opt, &cache, 0);
        save_cache(&cache, &path, false);
        return Ok(built);
    }
    SHARED.with(|shared| {
        let mut shared = shared.borrow_mut();
        let shared = shared.as_mut().expect("the caller found it set");
        let at = match shared.caches.iter().position(|(have, _)| *have == path) {
            Some(at) => at,
            None => {
                shared.caches.push((path.clone(), Cache::load(&path)));
                shared.caches.len() - 1
            }
        };
        let cache = &mut shared.caches[at].1;
        let before = cache.misses();
        let built = build(cache)?;
        stats(stem, opt, cache, before);
        Ok(built)
    })
}

/// With `HEX_BUILD_STATS` set, says how many functions a build compiled,
/// or how many units with `--release`, which the tests of the cache read.
fn stats(stem: &str, opt: Opt, cache: &Cache, before: usize) {
    if std::env::var_os("HEX_BUILD_STATS").is_some() {
        let what = match opt {
            Opt::None => "functions",
            Opt::Speed => "units",
        };
        eprintln!("hex: {stem}: {} {what} compiled", cache.misses() - before);
    }
}

/// Where the cache of the binary `stem` is, for the program whose root is
/// `root` (D69).
pub(crate) fn cache_path(root: &Path, stem: &str) -> PathBuf {
    root.join("target").join("cache").join(stem)
}

/// Compiles `program` and links it with the runtime into `output`, using
/// the cache at the program's root, `root`.
pub(crate) fn emit(
    program: &hex_codegen::ir::Program,
    stem: &str,
    opt: Opt,
    output: &Path,
    root: &Path,
    natives: &[Native],
) -> Result<(), String> {
    let host = Target::host();
    let shape = Shape::Program;
    emit_for(program, stem, opt, host, shape, output, root, natives)
}

/// [`emit`] for `target` (T141). Another target keeps its own cache.
#[allow(clippy::too_many_arguments)]
pub(crate) fn emit_for(
    program: &hex_codegen::ir::Program,
    stem: &str,
    opt: Opt,
    target: Target,
    shape: Shape,
    output: &Path,
    root: &Path,
    natives: &[Native],
) -> Result<(), String> {
    // Find the tools and the runtime first, before compiling.
    let runtime = crate::link::runtime_lib(target)?;
    crate::link::check_linker(target)?;
    let objects = match opt {
        Opt::None => vec![with_cache(stem, opt, root, target, |cache| {
            backend::object_cached_on(program, stem, cache, target, threads::count())
        })?],
        Opt::Speed => release_objects(program, stem, root, target)?,
    };
    let temp = cli::TempDir::new("hex-build")
        .map_err(|e| format!("cannot create a temporary directory: {}", cli::io_text(&e)))?;
    let mut paths = Vec::with_capacity(objects.len());
    for (index, object) in objects.into_iter().enumerate() {
        let path = temp.path().join(match index {
            0 => format!("{stem}.o"),
            _ => format!("{stem}.{index}.o"),
        });
        std::fs::write(&path, object)
            .map_err(|e| format!("cannot write `{}`: {}", path.display(), cli::io_text(&e)))?;
        paths.push(path);
    }
    crate::link::link(target, shape, &paths, &runtime, natives, output)?;
    if target.os == Os::Browser {
        crate::browser::write_modules(output, natives)?;
    }
    Ok(())
}

/// Why a build for the browser needs `--release` (D390).
const NOT_RELEASE: &str = "`--target wasm32-browser` needs `--release`: only the LLVM backend \
     writes WebAssembly; run `hex build --release --target wasm32-browser`";

/// Why `--release` fails in a `hex` built without LLVM (D60).
const NO_LLVM: &str = "`--release` builds with LLVM 19, which this `hex` was built without; \
     build `hex` with LLVM (`cargo build -p hex-cli --features llvm`), \
     or leave out `--release` to build with Cranelift";

/// The object files for `--release`, through LLVM (T92, D383).
#[cfg(feature = "llvm")]
fn release_objects(
    program: &hex_codegen::ir::Program,
    stem: &str,
    root: &Path,
    target: Target,
) -> Result<Vec<Vec<u8>>, String> {
    with_cache(stem, Opt::Speed, root, target, |cache| {
        hex_codegen::llvm::objects_for(program, stem, target, cache, threads::count(), limits())
    })
}

/// How large the units of `--release` are: the default, or from
/// `HEX_RELEASE_UNIT` statements on. Not documented for users; the tests
/// cut small programs with it.
#[cfg(feature = "llvm")]
fn limits() -> hex_codegen::units::Limits {
    let mut limits = hex_codegen::units::Limits::default();
    if let Some(least) = std::env::var("HEX_RELEASE_UNIT")
        .ok()
        .and_then(|n| n.trim().parse().ok())
    {
        limits.least = least;
    }
    limits
}

#[cfg(not(feature = "llvm"))]
fn release_objects(
    _: &hex_codegen::ir::Program,
    _: &str,
    _: &Path,
    _: Target,
) -> Result<Vec<Vec<u8>>, String> {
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
