//! `hex lsp`: a language server for editors.

use std::process::ExitCode;

use crate::cli::{self, FAILED};

const USAGE: &str = "hex lsp";

pub const HELP: &str = "\
hex lsp - language server for editors

Usage: hex lsp

Speaks the language server protocol on standard input and output.
An editor starts it; there is nothing to pass. Hover shows a type,
and the editor can jump to a definition, list references and format.
";

pub fn run(args: &[String]) -> ExitCode {
    if cli::wants_help(args) {
        return cli::help(HELP);
    }
    if let Some(arg) = args.first() {
        return cli::usage_error("lsp", &format!("unexpected argument `{arg}`"), USAGE);
    }
    match hex_lsp::stdio() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("hex lsp: {message}");
            ExitCode::from(FAILED)
        }
    }
}
