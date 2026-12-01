//! Packages (`hex.toml`, D45, T57, T103).
//!
//! A directory with `hex.toml` is a package: `hex build` and `hex dev`
//! with no file build `src/main.hex`, and modules are loaded from `src/`
//! because that file's directory is the module root (D14). The binary is
//! named after `[package].name`, so a package `todo-api` writes
//! `./todo-api` rather than `./main`. A file argument keeps the M1
//! behavior (D19) and does not read `hex.toml`.
//!
//! `[dependencies]` names other packages (T103). A `path` is a package on
//! disk. A version is downloaded from `[registry]` (T104). `[native]` is a
//! Cargo crate built and linked by `hex build` (T108).

use std::path::{Path, PathBuf};

use hex_syntax::SourceFile;
use hex_types::loader::Mounts;
use hex_types::manifest::{self, ManifestFile};

use crate::cli::{self, FAILED};

/// A package whose manifest parsed and whose `src/main.hex` exists.
pub(crate) struct Package {
    /// `[package].name`, also the binary's file name.
    pub(crate) name: String,
    /// `src/main.hex`.
    pub(crate) main: PathBuf,
    /// What `hex.toml` adds to the module names: dependency packages
    /// mounted as modules (T103), and the names of `[modules]` (D138).
    pub(crate) mounts: Mounts,
}

/// The package in `dir`, if `dir/hex.toml` exists.
///
/// `Ok(None)` means there is no manifest. A manifest that cannot be read
/// or that does not describe a program is printed and returned as `Err`.
pub(crate) fn load(dir: &Path) -> Result<Option<Package>, u8> {
    let Some(pkg) = load_library(dir)? else {
        return Ok(None);
    };
    if !pkg.main.is_file() {
        eprintln!(
            "hex: package `{}` has no `src/main.hex`; add it, with `pub let main`",
            pkg.name
        );
        return Err(FAILED);
    }
    Ok(Some(pkg))
}

/// [`load`] for a command that needs no program, as `hex test` does: a
/// library, which has modules and tests but no `src/main.hex` (T188).
/// `main` is where the file would be.
pub(crate) fn load_library(dir: &Path) -> Result<Option<Package>, u8> {
    let Some((name, mounts)) = read(dir)? else {
        return Ok(None);
    };
    let main = dir.join("src").join("main.hex");
    Ok(Some(Package { name, main, mounts }))
}

/// Whether the package in `dir` has a program (`src/main.hex`), and not
/// only modules for others: a library. `Err` when there is no package.
pub(crate) fn program(dir: &Path) -> Result<bool, ()> {
    if !dir.join("hex.toml").is_file() {
        return Err(());
    }
    Ok(dir.join("src").join("main.hex").is_file())
}

/// The name and the mounts of the package in `dir`, if `dir/hex.toml`
/// exists, whether or not it has `src/main.hex`: `hex db` reads the
/// schemas of a package that is a library too (D140 point 10).
pub(crate) fn read(dir: &Path) -> Result<Option<(String, Mounts)>, u8> {
    let path = dir.join("hex.toml");
    if !path.exists() {
        return Ok(None);
    }
    if !path.is_file() {
        eprintln!("hex: `{}` is not a file", path.display());
        return Err(FAILED);
    }
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) => {
            eprintln!(
                "hex: cannot read `{}`: {}",
                path.display(),
                cli::io_text(&e)
            );
            return Err(FAILED);
        }
    };
    let text = match text.strip_prefix('\u{feff}') {
        Some(rest) => rest.to_string(),
        None => text,
    };
    let file = SourceFile::new("hex.toml", text);
    let parsed = match manifest::parse(file.text()) {
        Ok(parsed) => parsed,
        Err(diagnostics) => {
            return Err(show(&[ManifestFile { file, diagnostics }]));
        }
    };
    if !parsed.has_package {
        eprintln!(
            "hex: `{}` is the root of a workspace and has no `[package]`, so it has no program; \
             run the command in a member's folder",
            path.display()
        );
        return Err(FAILED);
    }
    let mounts = match manifest::mounts(dir, &file, &parsed, false) {
        Ok(mounts) => mounts,
        Err(files) => return Err(show(&files)),
    };
    Ok(Some((parsed.name, mounts)))
}

fn show(files: &[ManifestFile]) -> u8 {
    let mut n = 0;
    for manifest in files {
        for diagnostic in &manifest.diagnostics {
            eprint!("{}", diagnostic.render(&manifest.file));
            eprintln!();
            n += 1;
        }
    }
    let plural = if n == 1 { "error" } else { "errors" };
    eprintln!("hex: could not read `hex.toml` ({n} {plural})");
    FAILED
}
