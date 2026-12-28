//! The files a program reads when it is built (D326, D346, T447): for each
//! call of `Fs.embedText` and `Fs.embedBytes` the checker recorded, the
//! file at its path, from the folder of the package of the file the call
//! is in (the one with its `hex.toml`), or of that file when it is in no
//! package.
//!
//! Its contents go in the program as a constant, which every build writes
//! again, as migrations do (`crate::migrations`): a changed file is in the
//! next binary, and the functions that use it stay in the build cache, as
//! their code names the constant, not its text (D69).

use std::cell::RefCell;
use std::path::{Path, PathBuf};

use hex_syntax::{Diagnostic, SourceFile};
use hex_types::check::EMBED_LIMIT;
use hex_types::resolve::Resolution;
use hex_types::Checked;

use crate::cli;

thread_local! {
    /// The files the last build asked for, there or not, which `hex dev`
    /// watches with the program's sources.
    static WANTED: RefCell<Vec<PathBuf>> = const { RefCell::new(Vec::new()) };
}

/// The files the last build on this thread asked for (`hex dev`).
pub(crate) fn wanted() -> Vec<PathBuf> {
    WANTED.with(|wanted| wanted.borrow().clone())
}

/// Reads into each call of `checked.embeds` its file. `main` is the file
/// numbered 0; the others are in `res`. Gives an error at the call for each
/// file that cannot be read or is not what the call takes.
pub(crate) fn read(checked: &mut Checked, main: &SourceFile, res: &Resolution) -> Vec<Diagnostic> {
    let mut diagnostics = Vec::new();
    let mut wanted = Vec::new();
    for embed in &mut checked.embeds {
        if res.stdlib_files.contains(&embed.file) {
            continue;
        }
        let name = if embed.file == 0 {
            Some(main.name())
        } else {
            (res.files.iter())
                .find(|f| f.id == embed.file)
                .map(|f| f.file.name())
        };
        let Some(name) = name else {
            continue;
        };
        let (dir, in_package) = folder_of(Path::new(name));
        let folder = if in_package {
            "the folder of the package's `hex.toml`"
        } else {
            "the folder of the file, which is in no package"
        };
        let path = dir.join(&embed.path);
        wanted.push(path.clone());
        let function = if embed.bytes {
            "embedBytes"
        } else {
            "embedText"
        };
        let shown = &embed.path;
        let error = |message: String, label: &str, help: String| {
            Diagnostic::error(message, embed.path_span)
                .with_label(label.to_string())
                .with_help(help)
        };
        let real = match path.canonicalize() {
            Ok(real) => real,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                diagnostics.push(error(
                    format!("there is no file `{shown}` to read"),
                    "not found",
                    format!(
                        "the path starts at `{}`, {folder}; add the file there or correct \
                         the path",
                        dir.display()
                    ),
                ));
                continue;
            }
            Err(e) => {
                diagnostics.push(error(
                    format!("cannot read `{shown}`: {}", cli::io_text(&e)),
                    "read when building",
                    "check the file's permissions".to_string(),
                ));
                continue;
            }
        };
        if !real.starts_with(&dir) {
            diagnostics.push(error(
                format!("`{shown}` leaves the package's folder"),
                "a symlink on this path goes outside it",
                format!(
                    "a file read when building is in `{}`, so `hex publish` takes it along; \
                     copy the file into the package",
                    dir.display()
                ),
            ));
            continue;
        }
        let meta = match std::fs::metadata(&real) {
            Ok(meta) => meta,
            Err(e) => {
                diagnostics.push(error(
                    format!("cannot read `{shown}`: {}", cli::io_text(&e)),
                    "read when building",
                    "check the file's permissions".to_string(),
                ));
                continue;
            }
        };
        if meta.is_dir() {
            diagnostics.push(error(
                format!("`{shown}` is a folder, not a file"),
                "one file is read, not a folder",
                format!("name one file in it, as in `Fs.{function}(\"{shown}/index.html\")`"),
            ));
            continue;
        }
        if meta.len() > EMBED_LIMIT {
            diagnostics.push(error(
                format!(
                    "`{shown}` is {} MiB, over the 16 MiB a file read when building may be",
                    meta.len().div_ceil(1 << 20)
                ),
                "too big to keep in the program",
                "read it when the program runs instead, with `Fs.readBytes`".to_string(),
            ));
            continue;
        }
        let contents = match std::fs::read(&real) {
            Ok(contents) => contents,
            Err(e) => {
                diagnostics.push(error(
                    format!("cannot read `{shown}`: {}", cli::io_text(&e)),
                    "read when building",
                    "check the file's permissions".to_string(),
                ));
                continue;
            }
        };
        if !embed.bytes && std::str::from_utf8(&contents).is_err() {
            diagnostics.push(error(
                format!("`{shown}` is not UTF-8 text"),
                "`Fs.embedText` reads text",
                format!("use `Fs.embedBytes(\"{shown}\")`, which gives the bytes as they are"),
            ));
            continue;
        }
        embed.contents = Some(contents);
    }
    WANTED.with(|w| *w.borrow_mut() = wanted);
    diagnostics
}

/// Adds to `inputs` each file [`read`] has just put in `checked`, on this
/// thread.
pub(crate) fn inputs(checked: &Checked, inputs: &mut crate::fresh::Inputs) {
    let read = (checked.embeds.iter()).filter_map(|embed| embed.contents.as_deref());
    for (path, contents) in wanted().into_iter().zip(read) {
        let real = path.canonicalize().unwrap_or_default();
        inputs.embedded(path, real, contents);
    }
}

/// The folder a path read when building starts at, for the source file
/// `source`, and whether it is a package's: that of the package's
/// `hex.toml` when the file is in its `src/`, else the file's own. Given
/// whole, with symlinks followed, so a file's real place can be compared
/// with it.
fn folder_of(source: &Path) -> (PathBuf, bool) {
    let whole = source
        .canonicalize()
        .unwrap_or_else(|_| source.to_path_buf());
    if let Some(dir) =
        hex_types::loader::package_src(&whole).and_then(|src| src.parent().map(Path::to_path_buf))
    {
        return (dir, true);
    }
    let dir = match whole.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => dir.to_path_buf(),
        _ => PathBuf::from(".").canonicalize().unwrap_or_default(),
    };
    (dir, false)
}
