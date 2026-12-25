//! `hex new` and `hex init`: a package that builds and tests (D327, T448).
//!
//! `hex new <name>` makes a folder and `hex init` fills the folder it runs
//! in. Both write the same files: `hex.toml` (`name`, `version`, `hex`),
//! `src/main.hex` with a `pub let main` and a test file beside it, or with
//! `--lib` a module and its test file and no `main`, and a `.gitignore`.
//! Nothing is overwritten: a command that would is refused before it writes
//! anything. There is no `git init` and no template for a web app.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use hex_types::manifest::LANGUAGE;

use crate::cli::{self, FAILED};

pub const NEW_HELP: &str = "\
hex new - make a package in a new folder

Usage: hex new [--lib] <name>

Makes the folder `<name>` with a package in it: `hex.toml`, `src/main.hex`
with a `pub let main`, a test file beside it, and a `.gitignore`. It
builds with `hex build` and passes `hex test` as it is (a library has no
program to build, and passes `hex test`). It does not run `git init`.

`<name>` is the package's name, and the binary's file name: letters,
digits, `-` and `_`, starting with a letter or digit, as in `todo-api`.
It is an error when the folder exists already; `hex init` makes a package
in a folder that does.

Options:
  --lib   A library, for other packages: `src/greeting.hex` and its test
          file, and no `src/main.hex`.
";

pub const INIT_HELP: &str = "\
hex init - make a package in the current folder

Usage: hex init [--lib] [--name <name>]

Writes what `hex new` writes into the folder it runs in: `hex.toml`,
`src/main.hex` with a `pub let main`, a test file beside it, and a
`.gitignore`. The package is named after the folder; `--name` names it
otherwise, with letters, digits, `-` and `_`, starting with a letter or
digit.

It is an error when the folder has a `hex.toml` already, and it never
overwrites a file: when a file it would write is there, it says which and
writes nothing. A `.gitignore` that is there is left as it is. It does
not run `git init`.

Options:
  --lib          A library, for other packages: `src/greeting.hex` and
                 its test file, and no `src/main.hex`.
  --name <name>  The package's name, in place of the folder's.
";

const NEW_USAGE: &str = "hex new [--lib] <name>";
const INIT_USAGE: &str = "hex init [--lib] [--name <name>]";

/// What a package is made of: the files, in the order they are written.
struct Files {
    /// `(path under the package, text)`.
    list: Vec<(&'static str, String)>,
}

/// The files of a package named `name`: a program, or a library with
/// `lib`. Every file is already in the layout `hex fmt` gives.
fn files(name: &str, lib: bool) -> Files {
    let manifest =
        format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nhex = \"{LANGUAGE}\"\n");
    let mut list = vec![("hex.toml", manifest)];
    if lib {
        list.push((
            "src/greeting.hex",
            "/** The greeting for `name`. */\n\
             pub let greeting = (name: string): string => `Hello, ${name}!`\n"
                .to_string(),
        ));
        list.push((
            "src/greeting.test.hex",
            "let testGreeting = () => Test.equal(greeting(\"Hex\"), \"Hello, Hex!\")\n".to_string(),
        ));
    } else {
        list.push((
            "src/main.hex",
            "/** The greeting for `name`. */\n\
             pub let greeting = (name: string): string => `Hello, ${name}!`\n\
             \n\
             pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
             Console.log(greeting(\"Hex\"))\n  \
             Ok()\n\
             }\n"
            .to_string(),
        ));
        list.push((
            "src/main.test.hex",
            "let testGreeting = () => Test.equal(greeting(\"Hex\"), \"Hello, Hex!\")\n".to_string(),
        ));
    }
    Files { list }
}

/// The `.gitignore`: what the build writes (D69), which is `target/` and,
/// for a program, the binary next to `hex.toml`.
fn gitignore(name: &str, lib: bool) -> String {
    if lib {
        "target/\n".to_string()
    } else {
        format!("target/\n/{name}\n")
    }
}

/// Why `name` cannot name a package, if it cannot: the rule of
/// `[package].name` in `hex.toml`, and the two names a program's binary
/// cannot have, because the package has a folder of that name.
fn name_problem(name: &str) -> Option<String> {
    let mut chars = name.chars();
    let valid = chars.next().is_some_and(|c| c.is_ascii_alphanumeric())
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if name.is_empty() {
        return Some(
            "the name is empty\n  \
             the name is the binary's file name: letters, digits, '-' and '_', \
             starting with a letter or digit, as in \"todo-api\""
                .to_string(),
        );
    }
    if !valid {
        return Some(format!(
            "`{name}` is not a valid package name\n  \
             the name is the binary's file name: letters, digits, '-' and '_', \
             starting with a letter or digit, as in \"todo-api\""
        ));
    }
    if name == "src" || name == "target" {
        return Some(format!(
            "`{name}` cannot name a package: the binary `{name}` and the package's \
             folder `{name}/` would have the same name\n  \
             choose another name, as in \"{name}-app\""
        ));
    }
    None
}

/// What the options of `hex new` and `hex init` said.
struct Options {
    lib: bool,
    name: Option<String>,
    /// Arguments that are not options.
    rest: Vec<String>,
}

/// Reads `--lib`, and `--name` when `allow_name`; `Err` is the status of a
/// wrong command line, already reported.
fn options(
    command: &str,
    usage: &str,
    args: &[String],
    allow_name: bool,
) -> Result<Options, ExitCode> {
    let mut options = Options {
        lib: false,
        name: None,
        rest: Vec::new(),
    };
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--lib" => options.lib = true,
            "--name" if allow_name => match args.next() {
                Some(name) => options.name = Some(name.clone()),
                None => {
                    return Err(cli::usage_error(
                        command,
                        "`--name` needs a package name",
                        usage,
                    ));
                }
            },
            _ if arg.starts_with('-') => {
                let message = format!("unknown option `{arg}`");
                return Err(cli::usage_error(command, &message, usage));
            }
            _ => options.rest.push(arg.clone()),
        }
    }
    Ok(options)
}

pub fn run_new(args: &[String]) -> ExitCode {
    if cli::wants_help(args) {
        return cli::help(NEW_HELP);
    }
    let options = match options("new", NEW_USAGE, args, false) {
        Ok(options) => options,
        Err(status) => return status,
    };
    let name = match options.rest.as_slice() {
        [name] => name,
        [] => return cli::usage_error("new", "give the package's name", NEW_USAGE),
        [_, extra, ..] => {
            return cli::usage_error("new", &format!("unexpected argument `{extra}`"), NEW_USAGE)
        }
    };
    if let Some(problem) = name_problem(name) {
        eprintln!("hex new: {problem}");
        return ExitCode::from(FAILED);
    }
    let dir = Path::new(name);
    if dir.symlink_metadata().is_ok() {
        eprintln!("hex new: `{name}` already exists");
        eprintln!(
            "  to make a package in a folder that is there, run `hex init` in it, \
             or choose another name"
        );
        return ExitCode::from(FAILED);
    }
    if let Err(e) = std::fs::create_dir(dir) {
        eprintln!("hex new: cannot make `{name}`: {}", cli::io_text(&e));
        return ExitCode::from(FAILED);
    }
    match write(dir, name, options.lib) {
        Ok(()) => {
            report(name, options.lib, Some(name));
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("hex new: {message}");
            // A folder this command made and could not fill is not left
            // half made; it was empty or had only what this wrote.
            let _ = std::fs::remove_dir_all(dir);
            ExitCode::from(FAILED)
        }
    }
}

pub fn run_init(args: &[String]) -> ExitCode {
    if cli::wants_help(args) {
        return cli::help(INIT_HELP);
    }
    let options = match options("init", INIT_USAGE, args, true) {
        Ok(options) => options,
        Err(status) => return status,
    };
    if let Some(extra) = options.rest.first() {
        return cli::usage_error(
            "init",
            &format!(
                "unexpected argument `{extra}`; `hex init` works in the current folder, \
                 and `hex new {extra}` makes a new one"
            ),
            INIT_USAGE,
        );
    }
    let dir = Path::new(".");
    let name = match options.name {
        Some(name) => name,
        None => match folder_name() {
            Ok(name) => name,
            Err(message) => {
                eprintln!("hex init: {message}");
                return ExitCode::from(FAILED);
            }
        },
    };
    if let Some(problem) = name_problem(&name) {
        eprintln!("hex init: {problem}");
        if !problem.contains("cannot name") {
            eprintln!("  name the package with `hex init --name <name>`");
        }
        return ExitCode::from(FAILED);
    }
    if dir.join("hex.toml").symlink_metadata().is_ok() {
        eprintln!("hex init: `hex.toml` is here already, so this folder is a package");
        return ExitCode::from(FAILED);
    }
    match write(dir, &name, options.lib) {
        Ok(()) => {
            report(&name, options.lib, None);
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("hex init: {message}");
            ExitCode::from(FAILED)
        }
    }
}

/// The name of the folder `hex init` runs in.
fn folder_name() -> Result<String, String> {
    let here = std::env::current_dir()
        .map_err(|e| format!("cannot find the current folder: {}", cli::io_text(&e)))?;
    here.file_name()
        .and_then(|n| n.to_str())
        .map(str::to_string)
        .ok_or_else(|| {
            "the folder has no name to name the package after; \
             give one with `hex init --name <name>`"
                .to_string()
        })
}

/// Writes the package into `dir`. Nothing is written when a file is there
/// already, except a `.gitignore`, which is left as it is.
fn write(dir: &Path, name: &str, lib: bool) -> Result<(), String> {
    let files = files(name, lib);
    let mut taken = Vec::new();
    for (path, _) in &files.list {
        if dir.join(path).symlink_metadata().is_ok() {
            taken.push(*path);
        }
    }
    if let Some(first) = taken.first() {
        return Err(format!(
            "`{first}` is there already, and this command does not overwrite files{}\n  \
             nothing was written",
            match taken.len() {
                1 => String::new(),
                n => format!(" ({} more are there too)", n - 1),
            }
        ));
    }
    let mut all: Vec<(&str, String)> = files.list.iter().map(|(p, t)| (*p, t.clone())).collect();
    if dir.join(".gitignore").symlink_metadata().is_err() {
        all.push((".gitignore", gitignore(name, lib)));
    }
    for (path, text) in &all {
        let target: PathBuf = dir.join(path);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("cannot make `{}`: {}", parent.display(), cli::io_text(&e)))?;
        }
        std::fs::write(&target, text)
            .map_err(|e| format!("cannot write `{path}`: {}", cli::io_text(&e)))?;
    }
    Ok(())
}

/// What was made, and what to run next. `folder` is where `hex new` made
/// it, which the next steps start from.
fn report(name: &str, lib: bool, folder: Option<&str>) {
    let kind = if lib { "library" } else { "program" };
    match folder {
        Some(folder) => println!("Created {kind} package `{name}` in `{folder}/`"),
        None => println!("Created {kind} package `{name}`"),
    }
    let enter = folder.map_or(String::new(), |f| format!("cd {f} && "));
    if lib {
        println!("  {enter}hex test");
    } else {
        println!("  {enter}hex build && ./{name}");
        println!("  {enter}hex test");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hex_types::manifest;

    #[test]
    fn the_name_rule_is_the_one_of_hex_toml() {
        for name in [
            "hello", "todo-api", "a", "9lives", "a_b", "My-App", "src2", "", " ", "my app", "a.b",
            "-x", "_x", "x/y", "é", "..",
        ] {
            let toml =
                format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n");
            let accepted = manifest::parse(&toml).is_ok();
            let ours = name_problem(name).is_none();
            assert_eq!(accepted, ours, "`{name}`");
        }
    }

    #[test]
    fn a_program_cannot_be_named_after_its_folders() {
        assert!(name_problem("src").unwrap().contains("cannot name"));
        assert!(name_problem("target").unwrap().contains("cannot name"));
        assert!(name_problem("src-app").is_none());
    }

    #[test]
    fn the_manifest_that_is_written_parses() {
        for lib in [false, true] {
            let made = files("hello", lib);
            let (_, toml) = &made.list[0];
            let parsed = manifest::parse(toml).unwrap_or_else(|_| panic!("{toml}"));
            assert!(parsed.has_package);
            assert_eq!(parsed.name, "hello");
        }
    }
}
