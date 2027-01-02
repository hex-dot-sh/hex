//! `hex publish`: write this package into a local registry (D72, T104).

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use hex_codegen::target::Target;

use crate::cli::{self, FAILED};

const USAGE: &str = "hex publish --registry <dir> [--name <id>] [--native-targets <targets>]";

pub const HELP: &str = "\
hex publish - write this package to a local registry

Usage: hex publish --registry <dir> [--name <id>] [--native-targets <targets>]

Run it in a package directory. The package's `version` must be `x.y.z`,
and every dependency must be a version, not a path. In a workspace,
`{ workspace = true }` is written out in the archive: a member as `x.y`
of its version, which must be in the registry already (publish it first),
and a line of `[workspace.dependencies]` as its version. The registry gains
`<id>/<version>.tar.gz` and a line in `<id>/index.toml`. `<id>` is
`--name`, or `[package].name` when `--name` is left out. The scope `hex/`
belongs to the compiler: a name in it is not published. Publishing the
same checksum again does nothing. A different checksum for that version
is an error: publish a new version.

The archive is `hex.toml`, `src/`, the files its sources read with
`Fs.embedText` and `Fs.embedBytes`, and the `[native]` crate, if there is
one. Its sha256 is the checksum.

Options:
  --native-targets <targets>
      Also build the `[native]` crate for each target, comma-separated, or
      `all`: x86_64-linux, aarch64-linux (static, with musl, for
      `hex build --target`), x86_64-linux-gnu, aarch64-linux-gnu (for a
      plain build on Linux), x86_64-macos, aarch64-macos. The archive keeps
      them in `<crate>/prebuilt/`, and a program that uses the package
      links the one for its target, so it needs no Rust toolchain. Linux
      targets are built with `zig cc`; each needs `rustup target add`.
";

pub fn run(args: &[String]) -> ExitCode {
    if cli::wants_help(args) {
        return cli::help(HELP);
    }
    let mut registry = None;
    let mut name = None;
    let mut native_targets: Option<String> = None;
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--registry" => match args.next() {
                Some(dir) => registry = Some(dir.clone()),
                None => return usage("`--registry` needs a directory"),
            },
            "--name" => match args.next() {
                Some(id) => name = Some(id.clone()),
                None => return usage("`--name` needs a package id, as in `acme/greet`"),
            },
            "--native-targets" => match args.next() {
                Some(list) => native_targets = Some(list.clone()),
                None => {
                    return usage(
                        "`--native-targets` needs targets, as in \
                         `--native-targets aarch64-macos,x86_64-linux-gnu` or `all`",
                    )
                }
            },
            _ if arg.starts_with('-') => return usage(&format!("unknown option `{arg}`")),
            _ => return usage(&format!("unexpected argument `{arg}`")),
        }
    }
    let Some(registry) = registry else {
        return usage("give the registry with `--registry <dir>`");
    };
    let package = Path::new(".");
    let stage = package.join("target").join("hex-publish");
    if let Err(message) = crate::native::check_crate_is_whole(package) {
        eprintln!("hex publish: {message}");
        return ExitCode::from(FAILED);
    }
    let prebuilt = match &native_targets {
        None => None,
        Some(list) => {
            let names: Vec<&str> = if list == "all" {
                Target::PREBUILT.to_vec()
            } else {
                list.split(',')
                    .map(str::trim)
                    .filter(|t| !t.is_empty())
                    .collect()
            };
            match crate::native::build_prebuilt(package, &names, &stage) {
                Ok(files) => Some(files),
                Err(message) => {
                    eprintln!("hex publish: {message}");
                    return ExitCode::from(FAILED);
                }
            }
        }
    };
    let extra = prebuilt
        .as_ref()
        .map(|files| (stage.as_path(), files.as_slice()));
    match hex_types::registry::publish(
        package,
        PathBuf::from(&registry).as_path(),
        name.as_deref(),
        extra,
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
