//! `hex publish`: write this package into a local registry (D72, T104).

use std::path::PathBuf;
use std::process::ExitCode;

use crate::cli::{self, FAILED};

const USAGE: &str = "hex publish --registry <dir> [--name <id>]";

pub const HELP: &str = "\
hex publish - write this package to a local registry

Usage: hex publish --registry <dir> [--name <id>]

Run it in a package directory. The package's `version` must be `x.y.z`,
and every dependency must be a version, not a path. The registry gains
`<id>/<version>.tar.gz` and a line in `<id>/index.toml`. `<id>` is
`--name`, or `[package].name` when `--name` is left out. Publishing the
same checksum again does nothing. A different checksum for that version
is an error: publish a new version.

The archive is `hex.toml` and `src/`. Its sha256 is the checksum.
";

pub fn run(args: &[String]) -> ExitCode {
    if cli::wants_help(args) {
        return cli::help(HELP);
    }
    let mut registry = None;
    let mut name = None;
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--registry" => match args.next() {
                Some(dir) => registry = Some(dir.clone()),
                None => return usage("`--registry` needs a directory"),
            },
            "--name" => match args.next() {
                Some(id) => name = Some(id.clone()),
                None => return usage("`--name` needs a package id, as in `hex/postgres`"),
            },
            _ if arg.starts_with('-') => return usage(&format!("unknown option `{arg}`")),
            _ => return usage(&format!("unexpected argument `{arg}`")),
        }
    }
    let Some(registry) = registry else {
        return usage("give the registry with `--registry <dir>`");
    };
    match hex_types::registry::publish(
        PathBuf::from(".").as_path(),
        PathBuf::from(&registry).as_path(),
        name.as_deref(),
    ) {
        Ok(message) => {
            println!("{message}");
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("hex publish: {message}");
            ExitCode::from(FAILED)
        }
    }
}

fn usage(message: &str) -> ExitCode {
    cli::usage_error("publish", message, USAGE)
}
