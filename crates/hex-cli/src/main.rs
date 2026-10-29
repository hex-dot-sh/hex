//! The `hex` command. M1 commands: build, dev, fmt.

use std::process::ExitCode;

mod build;
mod fmt;

const USAGE: &str = "\
hex - the Hex language toolchain

Usage:
  hex build [--release] <file.hex>   Build a binary
  hex dev <file.hex>                 Rebuild and restart on every save
  hex fmt [files or directories...]  Format source files in place
  hex --version                      Print the version
";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("--version") | Some("-V") => {
            println!("hex {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Some("build") => build::run(&args[1..]),
        Some("fmt") => fmt::run(&args[1..]),
        Some("dev") => {
            eprintln!(
                "hex: `{}` is not implemented yet (see docs/roadmap.md, M1)",
                args[0]
            );
            ExitCode::from(2)
        }
        _ => {
            print!("{USAGE}");
            ExitCode::SUCCESS
        }
    }
}
