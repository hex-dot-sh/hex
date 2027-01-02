//! `hex check`: the errors and warnings of a build, without the build.
//!
//! Every module of the package is checked, also one `src/main.hex` does
//! not reach, and a library is checked as well as a program. What was
//! found to have no error is kept in `target/cache/<package>.check`, as a
//! hash of each such file and of what the rest of the program looks like
//! to it, and the next check looks again only into the files that changed
//! ([`hex_types::check_trusting`]). Nothing is kept for a file named on
//! the command line.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use hex_syntax::ast::SourceModule;
use hex_syntax::{parse, Diagnostic, SourceFile};
use hex_types::loader::Mounts;
use hex_types::registry::{hex_encode, sha256};
use hex_types::resolve::resolve_program_at;
use hex_types::{
    check_main, check_trusting, interface, DirLoader, Loader, Modules, PackageLoader, Resolution,
};

use crate::build::{alone, cache_path, cache_root, report};
use crate::cli::{self, FAILED};
use crate::package;
use crate::workspace::{self, Plan};

const USAGE: &str = "hex check [-p <member>] [<file.hex>]";

pub const HELP: &str = "\
hex check - find the errors in a program without building it

Usage: hex check [-p <member>] [<file.hex>]

Checks every module in `src/`, of a program or a library, and prints the
errors and warnings that `hex build` would. Nothing is compiled or linked.
With a file, it checks that program and the modules it uses. Test files
are checked by `hex test`.

It remembers in `target/cache/` which files had no errors, so the next
check looks again only into the functions of files that changed. Deleting
`target/` is always safe.

In the root of a workspace it checks every member, and `-p <member>`
checks one.
";

pub fn run(args: &[String]) -> ExitCode {
    if cli::wants_help(args) {
        return cli::help(HELP);
    }
    let named = args.iter().any(|arg| arg.ends_with(".hex"));
    match workspace::plan("check", args, !named) {
        Err(status) => status,
        Ok(Plan::Here { args, .. }) => run_here(&args),
        Ok(Plan::Members { folders, args, .. }) => workspace::each(&folders, |_| run_here(&args)),
    }
}

fn run_here(args: &[String]) -> ExitCode {
    if let Some(option) = args.iter().find(|arg| arg.starts_with('-')) {
        return cli::usage_error("check", &format!("unknown option `{option}`"), USAGE);
    }
    let checked = match args {
        [] => match package::load_library(Path::new(".")) {
            Ok(Some(pkg)) => check_package(&pkg),
            Ok(None) => {
                return cli::usage_error(
                    "check",
                    "give one file to check, as in `hex check hello.hex`, \
                     or run it in a directory with `hex.toml`",
                    USAGE,
                )
            }
            Err(status) => Err(status),
        },
        [file] => check_file(Path::new(file)),
        _ => return cli::usage_error("check", "give one file to check", USAGE),
    };
    match checked {
        Ok(()) => ExitCode::SUCCESS,
        Err(status) => ExitCode::from(status),
    }
}

fn read(path: &Path) -> Result<SourceFile, u8> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(SourceFile::new(path.display().to_string(), text)),
        Err(e) => {
            eprintln!(
                "hex: cannot read `{}`: {}",
                path.display(),
                cli::io_text(&e)
            );
            Err(FAILED)
        }
    }
}

fn check_file(path: &Path) -> Result<(), u8> {
    let root = match path.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => dir.to_path_buf(),
        _ => PathBuf::from("."),
    };
    let mut loader = match alone(path) {
        true => DirLoader::beside(root),
        false => DirLoader::new(root),
    };
    Program {
        root: read(path)?,
        has_main: true,
        modules: Vec::new(),
        seen: None,
        settings: String::new(),
        name: path.display().to_string(),
        own: crate::migrations::package_of(path),
        mounts: &Mounts::default(),
    }
    .check(&mut loader)
}

fn check_package(pkg: &package::Package) -> Result<(), u8> {
    let src = pkg.main.parent().expect("`main` is in `src/`");
    crate::native::write_bindings(src.parent().unwrap_or(Path::new(".")), &pkg.mounts.deps)
        .map_err(|message| {
            eprintln!("hex: {message}");
            FAILED
        })?;
    let listed = Modules::read(src);
    let mut misnamed = listed.old_test_errors(src);
    misnamed.extend(listed.twice_errors(src));
    for error in &misnamed {
        eprintln!("hex: {error}");
    }
    if !misnamed.is_empty() {
        return Err(FAILED);
    }
    let has_main = pkg.main.is_file();
    let modules = (listed.names())
        .filter(|name| !has_main || *name != "Main")
        .map(|name| vec![name.to_string()])
        .collect();
    let program = Program {
        root: match has_main {
            true => read(&pkg.main)?,
            false => SourceFile::new("<check>", ""),
        },
        has_main,
        modules,
        seen: Some(cache_path(
            &cache_root(&pkg.main, Some(&pkg.name)),
            &format!("{}.check", pkg.name),
        )),
        settings: settings(&pkg.mounts),
        name: pkg.name.clone(),
        own: (src.parent()).map(|dir| (dir.to_path_buf(), pkg.name.clone())),
        mounts: &pkg.mounts,
    };
    match pkg.mounts.is_empty() {
        true => program.check(&mut DirLoader::new(src.to_path_buf())),
        false => program.check(&mut PackageLoader::new(src.to_path_buf(), &pkg.mounts)),
    }
}

/// What besides the files an answer depends on: this `hex`, in which the
/// standard library is, and the names `hex.toml` gives to modules.
fn settings(mounts: &Mounts) -> String {
    let hex = std::env::current_exe()
        .ok()
        .and_then(|path| crate::fresh::identity(&path));
    format!("{} {hex:?} {mounts:?}", env!("CARGO_PKG_VERSION"))
}

struct Program<'a> {
    root: SourceFile,
    /// Whether `root` is `src/main.hex`, and not an empty file.
    has_main: bool,
    /// The modules to check besides those `root` uses.
    modules: Vec<Vec<String>>,
    /// Where what had no errors is kept.
    seen: Option<PathBuf>,
    settings: String,
    name: String,
    /// The folder and name of the package, whose migrations are read.
    own: Option<(PathBuf, String)>,
    mounts: &'a Mounts,
}

impl Program<'_> {
    fn check(&self, loader: &mut dyn Loader) -> Result<(), u8> {
        let parsed = parse(&self.root);
        let module = &parsed.module;
        let mut res = resolve_program_at(&self.root, module, loader, None, &self.modules);

        let keys = self.keys(module, &res);
        let seen: HashSet<String> = (self.seen.as_ref())
            .and_then(|path| std::fs::read_to_string(path).ok())
            .map(|text| text.lines().map(str::to_string).collect())
            .unwrap_or_default();
        let trusted = (keys.iter())
            .filter(|(_, key)| key.as_ref().is_none_or(|key| seen.contains(key)))
            .map(|(id, _)| *id)
            .collect();
        let mut checked = check_trusting(module, &mut res, trusted);
        let main = match self.has_main {
            true => check_main(module, &res, &checked),
            false => Vec::new(),
        };

        let mut embedded = Vec::new();
        if checked.diagnostics.is_empty() && res.diagnostics.is_empty() {
            let own = (self.own.as_ref()).map(|(dir, name)| (dir.as_path(), name.as_str()));
            if let Err(message) = crate::migrations::embed(&mut checked, own, self.mounts) {
                eprintln!("hex: {message}");
                return Err(FAILED);
            }
            embedded = crate::embeds::read(&mut checked, &self.root, &res);
        }

        let files: Vec<&SourceFile> = std::iter::once(&self.root)
            .chain(res.files.iter().map(|f| &f.file))
            .collect();
        let diagnostics: Vec<&Diagnostic> = (parsed.diagnostics.iter())
            .chain(&res.diagnostics)
            .chain(&checked.diagnostics)
            .chain(&main)
            .chain(&embedded)
            .collect();
        if let Some(path) = &self.seen {
            let clean = keys
                .iter()
                // A file embedded in the program can change with no `.hex`
                // file changing.
                .filter(|(id, _)| checked.embeds.iter().all(|embed| embed.file != *id))
                .filter(|(id, _)| {
                    let file = match *id {
                        0 => &self.root,
                        id => match res.files.iter().find(|f| f.id == id) {
                            Some(loaded) => &loaded.file,
                            None => return false,
                        },
                    };
                    diagnostics.iter().all(|d| {
                        std::iter::once(&d.primary)
                            .chain(&d.secondary)
                            .all(|label| !file.contains(label.span.start))
                    })
                })
                .filter_map(|(_, key)| key.as_deref())
                .collect::<Vec<_>>()
                .join("\n");
            keep(path, &clean);
        }
        match report(&diagnostics, &files) {
            0 => Ok(()),
            errors => {
                let plural = if errors == 1 { "error" } else { "errors" };
                eprintln!("hex: `{}` has {errors} {plural}", self.name);
                Err(FAILED)
            }
        }
    }

    /// Each file with what it is kept under: its text, and the rest of the
    /// program without the bodies that say nothing of it. `None` for the
    /// standard library, which is in `hex` and has no errors.
    fn keys(&self, module: &SourceModule, res: &Resolution) -> Vec<(u32, Option<String>)> {
        let own = [(0, &self.root, module)];
        let files = own
            .into_iter()
            .chain(res.files.iter().map(|f| (f.id, &f.file, &f.module)))
            .filter(|(id, ..)| !res.stdlib_files.contains(id));
        let mut shape = self.settings.clone();
        for (_, file, module) in files.clone() {
            shape.push_str(&format!("\0{}\0", file.name()));
            shape.push_str(&interface(file, &module.items));
        }
        let shape = hash(&shape);
        files
            .map(|(id, file, _)| {
                (
                    id,
                    Some(hash(&format!("{shape}{}\0{}", file.name(), file.text()))),
                )
            })
            .chain(res.stdlib_files.iter().map(|id| (*id, None)))
            .collect()
    }
}

fn hash(text: &str) -> String {
    hex_encode(&sha256(text.as_bytes()))
}

/// Writes `text` to `path`, whole or not at all. One that cannot be
/// written is one the next check does without.
fn keep(path: &Path, text: &str) {
    let partial = path.with_extension(format!("check.{}", std::process::id()));
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if std::fs::write(&partial, text).is_err() || std::fs::rename(&partial, path).is_err() {
        let _ = std::fs::remove_file(&partial);
    }
}
