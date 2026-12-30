//! The `hex` command: new, init, build, dev, test, verify, prof, db, fmt, and
//! `lsp`
//! for editors. `build`
//! and `dev` also run in a package directory (D45), `test` only there.
//!
//! Every command exits with 0 when it worked, 1 when the program has errors
//! or the work could not be done, and 2 for a wrong command line
//! ([`cli`]).

use std::process::ExitCode;

mod add;
mod api;
mod build;
mod cli;
mod db;
mod dev;
mod doc;
mod embeds;
mod fetch;
mod fmt;
mod fresh;
mod link;
mod lsp;
mod migrations;
mod native;
mod new;
mod package;
mod prof;
mod publish;
mod test;
mod verify;
mod version;
mod versions;
mod workspace;

const USAGE: &str = "\
hex - the Hex language toolchain

Usage:
  hex new [--lib] <name>             Make a package in a new folder
  hex init [--lib] [--name <name>]   Make a package in this folder
  hex add <package>[@<version>]      Add a dependency, then update hex.lock
  hex add --git <url> [--tag t|--rev r|--branch b] [--dir d] [--as M]
  hex add <host>/<path>[@<ref>]      Add a dependency from a git repository
  hex build [-p <member>] [--release] [--target t] [<file.hex>]
                                     Build a binary
  hex dev [<file.hex>] [-- args...]   Run, and rebuild and restart on every save
  hex test [-p <member>] [-v] [-run <pattern>]
                                     Run the package's tests
  hex verify [--json | --html <dir>] [<Module>...]
                                     Write the spec pages of the model checks
  hex db generate|migrate|push       Write and run the migrations of schemas
  hex api openapi [-o <file>]        Write the OpenAPI document of a route contract
  hex api ts [-o <file>]             Write a TypeScript client of a route contract
  hex prof [<file.hex>] [-- args...]  Profile a program: time, allocations, copies
  hex doc                            Write HTML docs to target/doc/
  hex publish --registry <dir>       Write this package to a local registry
  hex fetch [--locked]               Download what hex.lock names, without building
  hex update                         Move the branch dependencies to their newest commits
  hex cache clean                    Remove the cache of downloaded packages
  hex upgrade [--check]              Install the newest version of Hex
  hex use [<version>]                Choose which version of Hex runs, or list them
  hex fmt [-p <member>] [files or directories...]
                                     Format source files in place
  hex lsp                            Language server for editors
  hex help [command]                 Show this help, or a command's
  hex --version                      Print the version

Exit status: 0 when it worked, 1 for errors in the program or a build or
format that failed, 2 for a wrong command line.
";

/// The compiler makes many small objects, on several threads: with
/// mimalloc nearly every stage of a build is faster than with the
/// system's allocator (D402).
#[global_allocator]
static GLOBAL: hex_runtime::alloc::Mimalloc = hex_runtime::alloc::Mimalloc;

/// The stack of the thread that runs a command, in bytes: the compiler
/// passes walk a syntax tree and an IR recursively, so a long chain
/// (`1 + 1 + ...`, `else if`) is as deep as it is long (D240). The memory
/// is only reserved; a page is used when a pass reaches it.
const STACK: usize = 1 << 30;

fn main() -> ExitCode {
    if let Some(code) = versions::forward() {
        return code;
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    // A thread that cannot get the stack (a limit on address space) is
    // tried again with less, and the last try runs here.
    for stack in [STACK, STACK / 4, STACK / 16] {
        let args = &args;
        let ran = std::thread::scope(|scope| {
            let thread = std::thread::Builder::new()
                .name("hex".to_string())
                .stack_size(stack)
                .spawn_scoped(scope, move || run(args));
            thread.map(|t| {
                t.join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
            })
        });
        if let Ok(code) = ran {
            return code;
        }
    }
    run(&args)
}

fn run(args: &[String]) -> ExitCode {
    match args.first().map(String::as_str) {
        Some("--version") | Some("-V") => {
            println!("{}", version::line());
            ExitCode::SUCCESS
        }
        Some("new") => new::run_new(&args[1..]),
        Some("init") => new::run_init(&args[1..]),
        Some("add") => add::run(&args[1..]),
        Some("build") => build::run(&args[1..]),
        Some("fmt") => fmt::run(&args[1..]),
        Some("dev") => dev::run(&args[1..]),
        Some(dev::guard::COMMAND) => {
            dev::guard::run().unwrap_or_else(|| unknown(dev::guard::COMMAND))
        }
        Some("test") => test::run(&args[1..]),
        Some("verify") => verify::run(&args[1..]),
        Some("prof") => prof::run(&args[1..]),
        Some("doc") => doc::run(&args[1..]),
        Some("db") => db::run(&args[1..]),
        Some("api") => api::run(&args[1..]),
        Some("publish") => publish::run(&args[1..]),
        Some("fetch") => fetch::run_fetch(&args[1..]),
        Some("update") => fetch::run_update(&args[1..]),
        Some("cache") => fetch::run_cache(&args[1..]),
        Some("upgrade") => versions::run_upgrade(&args[1..]),
        Some("use") => versions::run_use(&args[1..]),
        Some("lsp") => lsp::run(&args[1..]),
        None | Some("help" | "--help" | "-h") => match args.get(1).map(String::as_str) {
            None => cli::help(USAGE),
            Some("new") => cli::help(new::NEW_HELP),
            Some("init") => cli::help(new::INIT_HELP),
            Some("add") => cli::help(add::HELP),
            Some("build") => cli::help(build::HELP),
            Some("dev") => cli::help(dev::HELP),
            Some("test") => cli::help(test::HELP),
            Some("verify") => cli::help(verify::HELP),
            Some("prof") => cli::help(prof::HELP),
            Some("doc") => cli::help(doc::HELP),
            Some("db") => cli::help(db::HELP),
            Some("api") => cli::help(api::HELP),
            Some("publish") => cli::help(publish::HELP),
            Some("fetch") => cli::help(fetch::FETCH_HELP),
            Some("update") => cli::help(fetch::UPDATE_HELP),
            Some("cache") => cli::help(fetch::CACHE_HELP),
            Some("upgrade") => cli::help(versions::UPGRADE_HELP),
            Some("use") => cli::help(versions::USE_HELP),
            Some("fmt") => cli::help(fmt::HELP),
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
