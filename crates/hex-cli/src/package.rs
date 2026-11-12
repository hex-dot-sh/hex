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
use hex_types::loader::DepRoot;
use hex_types::manifest::{self, ManifestFile};

use crate::cli::{self, FAILED};

/// A package whose manifest parsed and whose `src/main.hex` exists.
pub(crate) struct Package {
    /// `[package].name`, also the binary's file name.
    pub(crate) name: String,
    /// `src/main.hex`.
    pub(crate) main: PathBuf,
    /// Dependency packages mounted as modules (T103).
    pub(crate) deps: Vec<DepRoot>,
}

/// The package in `dir`, if `dir/hex.toml` exists.
///
/// `Ok(None)` means there is no manifest. A manifest that cannot be read
/// or that does not describe a program is printed and returned as `Err`.
pub(crate) fn load(dir: &Path) -> Result<Option<Package>, u8> {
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
    let deps = match manifest::mounts(
        dir,
        &parsed.name,
        &file,
        &parsed.dependencies,
        parsed.registry.as_ref(),
        false,
    ) {
        Ok(deps) => deps,
        Err(files) => return Err(show(&files)),
    };
    let main = dir.join("src").join("main.hex");
    if !main.is_file() {
        eprintln!(
            "hex: package `{}` has no `src/main.hex`; add it, with `pub let main`",
            parsed.name
        );
        return Err(FAILED);
    }
    Ok(Some(Package {
        name: parsed.name,
        main,
        deps,
    }))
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
