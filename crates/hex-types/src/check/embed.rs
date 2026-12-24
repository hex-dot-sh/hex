//! `Fs.embedText` and `Fs.embedBytes` (D326, D346, T447): a file of the
//! package, read when the program is built.
//!
//! The checker takes the path, which must be written in the call as a
//! string, and refuses one that is absolute or leaves the package's folder
//! by its `..`. It records each call as an [`Embed`]; `hex build` and
//! `hex test` read the file, which they report at the call when it is not
//! there, and the code generator puts its contents in the program.

use hex_syntax::ast::*;
use hex_syntax::{Diagnostic, Span};

use super::Checker;

/// The most a file read when building may hold (D346).
pub const EMBED_LIMIT: u64 = 16 << 20;

/// A call of `Fs.embedText` or `Fs.embedBytes` with a literal path.
#[derive(Clone, Debug)]
pub struct Embed {
    /// The call, which the code generator builds as the contents.
    pub call: Span,
    /// The path as written, from the package's folder: `samples/hello.hex`.
    pub path: String,
    /// The string the path is written with.
    pub path_span: Span,
    /// `Fs.embedBytes`, which gives `bytes`; `Fs.embedText` gives a string.
    pub bytes: bool,
    /// The file the call is in, whose package's folder the path starts
    /// from.
    pub file: u32,
    /// The contents, once the build has read them.
    pub contents: Option<Vec<u8>>,
}

impl Checker<'_> {
    /// Whether `callee` is `Fs.embedBytes` (`Some(true)`) or `Fs.embedText`
    /// (`Some(false)`).
    pub(super) fn embed_function(&self, callee: &Expr) -> Option<bool> {
        if self.is_stdlib(callee, "Fs", "embedText") {
            Some(false)
        } else if self.is_stdlib(callee, "Fs", "embedBytes") {
            Some(true)
        } else {
            None
        }
    }

    /// Checks the path of the call `span` of `Fs.embedText` or
    /// `Fs.embedBytes`, its first argument, and records the call.
    pub(super) fn embed_call(&mut self, span: Span, bytes: bool, path: Option<&Expr>) {
        let function = if bytes { "embedBytes" } else { "embedText" };
        let Some(path) = path else {
            return;
        };
        let Some(text) = literal_text(path) else {
            self.report(
                Diagnostic::error(
                    format!("the path of `Fs.{function}` is written in the call"),
                    path.span,
                )
                .with_label("not a string written here")
                .with_help(format!(
                    "write the path as a string, as in `Fs.{function}(\"assets/logo.svg\")`: the \
                     file is read when the program is built, so its path must be known then; \
                     to read a file named only when the program runs, use `Fs.readText` or \
                     `Fs.readBytes`"
                )),
            );
            return;
        };
        if let Err((message, label)) = check_path(&text) {
            self.report(
                Diagnostic::error(message, path.span)
                    .with_label(label)
                    .with_help(
                        "write the path from the folder of the package's `hex.toml`, as in \
                         `\"assets/logo.svg\"`; a file read when building is in the package, \
                         so `hex publish` takes it along",
                    ),
            );
            return;
        }
        self.out.embeds.push(Embed {
            call: span,
            path: text,
            path_span: path.span,
            bytes,
            file: self.file,
            contents: None,
        });
    }

    /// `Fs.embedText` and `Fs.embedBytes` named other than as the callee
    /// of a call: there is no path to read then.
    pub(super) fn check_embed_refs(&mut self) {
        for (span, bytes) in std::mem::take(&mut self.embed_refs) {
            if self.embed_callees.contains(&span) {
                continue;
            }
            let function = if bytes { "embedBytes" } else { "embedText" };
            self.report(
                Diagnostic::error(format!("`Fs.{function}` must be called directly"), span)
                    .with_label("used here as a value")
                    .with_help(format!(
                        "call it with the path of the file, as in `Fs.{function}(\"notes.md\")`: \
                         the file is read when the program is built"
                    )),
            );
        }
    }
}

/// The text of a string written as `"..."`, or as a template string with
/// no `${ }`.
fn literal_text(expr: &Expr) -> Option<String> {
    match &expr.kind {
        ExprKind::String(text) => Some(text.clone()),
        ExprKind::Template(parts) => {
            let mut text = String::new();
            for part in parts {
                match part {
                    TemplatePart::Text(part) => text.push_str(part),
                    TemplatePart::Expr(_) => return None,
                }
            }
            Some(text)
        }
        _ => None,
    }
}

/// Whether `path` names a file in the package's folder, by its text: not
/// empty, not absolute, and not above the folder by its `..`. A symlink
/// that leaves the folder is found when the file is read.
fn check_path(path: &str) -> Result<(), (String, &'static str)> {
    if path.is_empty() {
        return Err(("the path is empty".to_string(), "no file named"));
    }
    let bytes = path.as_bytes();
    if path.starts_with('/')
        || path.starts_with('\\')
        || (bytes.len() > 1 && bytes[1] == b':' && bytes[0].is_ascii_alphabetic())
    {
        return Err((
            format!("`{path}` is an absolute path"),
            "a path from the package's folder is expected",
        ));
    }
    let mut depth = 0usize;
    for part in path.split(['/', '\\']) {
        match part {
            "" | "." => {}
            ".." => {
                if depth == 0 {
                    return Err((
                        format!("`{path}` leaves the package's folder"),
                        "this `..` goes above the package's folder",
                    ));
                }
                depth -= 1;
            }
            _ => depth += 1,
        }
    }
    if depth == 0 {
        return Err((
            format!("`{path}` is a folder, not a file"),
            "one file is read, not a folder",
        ));
    }
    Ok(())
}
