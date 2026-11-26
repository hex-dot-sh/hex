//! The `hex` command: build, dev, test, prof, db, fmt, `html-to-hex`, and `lsp`
//! for editors. `build`
//! and `dev` also run in a package directory (D45), `test` only there.
//!
//! Every command exits with 0 when it worked, 1 when the program has errors
//! or the work could not be done, and 2 for a wrong command line
//! ([`cli`]).

use std::process::ExitCode;

mod add;
mod build;
mod cli;
mod db;
mod dev;
mod doc;
mod fmt;
mod html_to_hex;
mod link;
mod lsp;
mod migrations;
mod native;
mod package;
mod prof;
mod publish;
mod test;

const USAGE: &str = "\
hex - the Hex language toolchain

Usage:
  hex add <package>[@<version>]      Add a dependency, then update hex.lock
  hex build [--release] [--target t] [<file.hex>]
                                     Build a binary
  hex dev [<file.hex>] [-- args...]   Run, and rebuild and restart on every save
  hex test [-v] [-run <pattern>]     Run the package's tests
  hex db generate|migrate|push       Write and run the migrations of schemas
  hex prof [<file.hex>] [-- args...]  Profile a program: time, allocations, copies
  hex doc                            Write HTML docs to target/doc/
  hex publish --registry <dir>       Write this package to a local registry
  hex fmt [files or directories...]  Format source files in place
  hex html-to-hex [file.html]        Turn HTML into Hex code
  hex lsp                            Language server for editors
  hex help [command]                 Show this help, or a command's
  hex --version                      Print the version

Exit status: 0 when it worked, 1 for errors in the program or a build or
format that failed, 2 for a wrong command line.
";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("--version") | Some("-V") => {
            println!("hex {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Some("add") => add::run(&args[1..]),
        Some("build") => build::run(&args[1..]),
        Some("fmt") => fmt::run(&args[1..]),
        Some("html-to-hex") => html_to_hex::run(&args[1..]),
        Some("dev") => dev::run(&args[1..]),
        Some("test") => test::run(&args[1..]),
        Some("prof") => prof::run(&args[1..]),
        Some("doc") => doc::run(&args[1..]),
        Some("db") => db::run(&args[1..]),
        Some("publish") => publish::run(&args[1..]),
        Some("lsp") => lsp::run(&args[1..]),
        None | Some("help" | "--help" | "-h") => match args.get(1).map(String::as_str) {
            None => cli::help(USAGE),
            Some("add") => cli::help(add::HELP),
            Some("build") => cli::help(build::HELP),
            Some("dev") => cli::help(dev::HELP),
            Some("test") => cli::help(test::HELP),
            Some("prof") => cli::help(prof::HELP),
            Some("doc") => cli::help(doc::HELP),
            Some("db") => cli::help(db::HELP),
            Some("publish") => cli::help(publish::HELP),
            Some("fmt") => cli::help(fmt::HELP),
            Some("html-to-hex") => cli::help(html_to_hex::HELP),
            Some("lsp") => cli::help(lsp::HELP),
            _ => unknown(&args[1]),
        },
        Some(command) => unknown(command),
    }
}

fn unknown(command: &str) -> ExitCode {
    eprintln!("hex: unknown command `{command}`");
    eprint!("{USAGE}");
    ExitCode::from(cli::USAGE)
}
