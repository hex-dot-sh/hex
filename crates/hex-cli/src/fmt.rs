//! `hex fmt`: formats source files in place, with no options (overview,
//! D18).
//!
//! Each argument is a `.hex` file, or a directory whose `.hex` files are all
//! formatted, skipping hidden directories and `target`. Without arguments,
//! the working directory is formatted. A file that does not parse is left
//! as it is and its errors are printed.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use hex_syntax::format::{format, FormatError};
use hex_syntax::SourceFile;

use crate::cli::{self, FAILED};
use crate::workspace::{self, Plan};

pub const HELP: &str = "\
hex fmt - format source files in place

Usage: hex fmt [-p <member>] [files or directories...]

Gives every file the one layout of Hex; the only option is `-p`. A directory
means all its `.hex` files, skipping hidden directories and `target`;
without arguments, the working directory. A file that does not parse is
left as it is, and its errors are shown.

In a workspace, `-p <member>` formats that member's folder, with the
arguments read there; from the root with none, the working directory is
the whole workspace, which is every member.
";

pub fn run(args: &[String]) -> ExitCode {
    if cli::wants_help(args) {
        return cli::help(HELP);
    }
    // `-p <member>` formats that member's folder; from the root with no
    // `-p`, the folder is the whole workspace, which is every member (T188).
    match workspace::plan("fmt", args, false) {
        Err(status) => status,
        Ok(Plan::Here { args, .. }) => run_here(&args),
        Ok(Plan::Members { folders, args, .. }) => workspace::each(&folders, |_| run_here(&args)),
    }
}

fn run_here(args: &[String]) -> ExitCode {
    if let Some(option) = args.iter().find(|a| a.starts_with('-')) {
        return cli::usage_error(
            "fmt",
            &format!("unknown option `{option}`; `hex fmt` has no options"),
            "hex fmt [-p <member>] [files or directories...]",
        );
    }
    let roots: Vec<PathBuf> = if args.is_empty() {
        vec![PathBuf::from(".")]
    } else {
        args.iter().map(PathBuf::from).collect()
    };
    let mut files = Vec::new();
    for root in &roots {
        if root.is_dir() {
            collect(root, &mut files);
        } else {
            files.push(root.clone());
        }
    }
    let mut failed = false;
    for file in &files {
        if let Err(message) = format_file(file) {
            eprint!("{message}");
            failed = true;
        }
    }
    if failed {
        ExitCode::from(FAILED)
    } else {
        ExitCode::SUCCESS
    }
}

/// The `.hex` files under `dir`, in a stable order.
fn collect(dir: &Path, files: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
    paths.sort();
    for path in paths {
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if path.is_dir() {
            if !name.starts_with('.') && name != "target" {
                collect(&path, files);
            }
        } else if path.extension().is_some_and(|e| e == "hex") {
            files.push(path);
        }
    }
}

/// Formats `path` in place; the text to print when it cannot.
fn format_file(path: &Path) -> Result<(), String> {
    let shown = path.display();
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("hex fmt: cannot read `{shown}`: {}\n", cli::io_text(&e)))?;
    let file = SourceFile::new(shown.to_string(), text);
    match format(&file) {
        Ok(out) if out == file.text() => Ok(()),
        Ok(out) => std::fs::write(path, out)
            .map_err(|e| format!("hex fmt: cannot write `{shown}`: {}\n", cli::io_text(&e))),
        Err(FormatError::Syntax(diagnostics)) => {
            let mut message = String::new();
            for d in &diagnostics {
                message.push_str(&d.render(&file));
                message.push('\n');
            }
            message.push_str(&format!(
                "hex fmt: `{shown}` was not formatted ({} error{})\n",
                diagnostics.len(),
                if diagnostics.len() == 1 { "" } else { "s" }
            ));
            Err(message)
        }
        Err(FormatError::Internal(problem)) => Err(format!(
            "hex fmt: `{shown}` was not formatted: {problem}\n\
             this is a bug in hex fmt; please report it with the file\n"
        )),
    }
}
