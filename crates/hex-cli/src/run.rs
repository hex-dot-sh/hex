//! `hex run`: the commands a package names in `[scripts]` (D463).
//!
//! A script is one line for `/bin/sh`, run in the folder of the `hex.toml`
//! that has it. `hex` replaces itself with the shell, so the exit status and
//! the signals are the script's own.
//!
//! Nothing else runs a script: no other command does, there are no hooks,
//! and the scripts of a dependency are not even read
//! ([`manifest::parse_dependency`]).

use std::ffi::OsString;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, ExitCode};

use hex_syntax::SourceFile;
use hex_types::manifest::{self, ManifestFile, Workspace};
use hex_types::suggest::closest;

use crate::cli::{self, FAILED};
use crate::workspace;

const USAGE: &str = "hex run [-p <member>] [<script>] [-- script arguments...]";

pub const HELP: &str = "\
hex run - run a script of hex.toml

Usage: hex run [-p <member>] [<script>] [-- script arguments...]

A script is a command with a name, in the `hex.toml` of a package or of
the root of a workspace:

  [scripts]
  bundle = \"cd bundle && hex build && ./bundle\"

`hex run bundle` prints the command and runs it with `/bin/sh`, in the
folder of that `hex.toml`. `hex` in a script is the `hex` that runs it.
The arguments after `--` are added to the end of the command. The exit
status is the script's. With no script, `hex run` lists them.

In the root of a workspace, `hex run` runs the root's own scripts, once;
`-p` runs a script of a member, in the member's folder.

A script runs only when it is named here: no other command runs one, and
the scripts of a dependency are never run.

Options:
  -p, --package <member>  Run a script of one member of the workspace
";

type Scripts = [(String, String)];

pub fn run(args: &[String]) -> ExitCode {
    if cli::wants_help(args) {
        return cli::help(HELP);
    }
    let (ours, script_args) = match args.iter().position(|a| a == "--") {
        Some(i) => (&args[..i], &args[i + 1..]),
        None => (args, &[][..]),
    };
    let (package, ours) = match workspace::take_package(ours) {
        Ok(taken) => taken,
        Err(message) => return usage(&message),
    };
    let name = match named(&ours) {
        Ok(name) => name,
        Err(status) => return status,
    };
    if name.is_none() && !script_args.is_empty() {
        return usage("name the script before `--`, as in `hex run bundle -- --release`");
    }
    match find(package.as_deref(), name, script_args) {
        Ok(status) | Err(status) => status,
    }
}

/// The script `ours` names, if any; anything else in it is an error.
fn named(ours: &[String]) -> Result<Option<&str>, ExitCode> {
    let name = ours.iter().find(|arg| !arg.starts_with('-'));
    let mut extra = ours.iter();
    let wrong = match name {
        Some(name) => extra.find(|arg| !std::ptr::eq(*arg, name)),
        None => extra.next(),
    };
    let name = name.map(String::as_str);
    if let Some(wrong) = wrong {
        let what = if wrong.starts_with('-') {
            format!("`{wrong}` is not an option of `hex run`")
        } else {
            format!("unexpected argument `{wrong}`")
        };
        eprintln!(
            "hex run: {what}\n  = help: put arguments of the script after `--`: \
             `hex run {} -- {wrong}`",
            name.unwrap_or("<script>")
        );
        return Err(ExitCode::from(cli::USAGE));
    }
    if let Some(file) = name.filter(|name| name.ends_with(".hex")) {
        eprintln!(
            "hex run: `{file}` is a file, and `hex run` runs the scripts of `hex.toml`\n  \
             = help: `hex dev {file}` runs a program, and `hex build {file}` makes its binary"
        );
        return Err(ExitCode::from(cli::USAGE));
    }
    Ok(name)
}

/// Finds the manifest, then runs its script `name` or lists its scripts.
fn find(package: Option<&str>, name: Option<&str>, args: &[String]) -> Result<ExitCode, ExitCode> {
    let here = Path::new(".").canonicalize().map_err(|e| {
        eprintln!("hex run: cannot read this folder: {}", cli::io_text(&e));
        ExitCode::from(FAILED)
    })?;
    let workspace = manifest::find_workspace(&here).map_err(|files| workspace::show(&files))?;
    let Some(workspace) = workspace else {
        if package.is_some() {
            return Err(usage(
                "`-p` names a member of a workspace, and this folder is in none",
            ));
        }
        let scripts = read(&here)?;
        return Ok(match name {
            Some(name) => run_in(&here, &scripts, name, args, None),
            None => list(&scripts, &[]),
        });
    };
    let (dir, scripts) = match package {
        Some(package) => {
            let member = workspace::find_member("run", &workspace, package)?;
            (member.dir.as_path(), &member.parsed.scripts)
        }
        None if here == workspace.root => (here.as_path(), &workspace.parsed.scripts),
        None => {
            let member = workspace.members.iter().find(|member| member.dir == here);
            let member = member.expect("`find_workspace` found the workspace by this member");
            (here.as_path(), &member.parsed.scripts)
        }
    };
    if let Some(name) = name {
        return Ok(run_in(dir, scripts, name, args, Some(&workspace)));
    }
    let mut members = Vec::new();
    if package.is_none() && here == workspace.root {
        for member in workspace.members.iter().filter(|member| member.dir != here) {
            for (name, command) in &member.parsed.scripts {
                members.push((format!("-p {} {name}", member.parsed.name), command.clone()));
            }
        }
    }
    Ok(list(scripts, &members))
}

/// The scripts of `hex.toml` in `dir`, a folder in no workspace.
fn read(dir: &Path) -> Result<Vec<(String, String)>, ExitCode> {
    let text = match std::fs::read_to_string(dir.join("hex.toml")) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(usage("run it in a directory with `hex.toml`"));
        }
        Err(e) => {
            eprintln!("hex run: cannot read `hex.toml`: {}", cli::io_text(&e));
            return Err(ExitCode::from(FAILED));
        }
    };
    let file = SourceFile::new("hex.toml", text.trim_start_matches('\u{feff}').to_string());
    match manifest::parse(file.text()) {
        Ok(parsed) => Ok(parsed.scripts),
        Err(diagnostics) => Err(workspace::show(&[ManifestFile { file, diagnostics }])),
    }
}

/// Prints `scripts` and then those of the `members`, one on a line.
fn list(scripts: &Scripts, members: &Scripts) -> ExitCode {
    let all = || scripts.iter().chain(members);
    let Some(width) = all().map(|(name, _)| name.len()).max() else {
        eprintln!(
            "hex run: there are no scripts here\n  = help: write one in `hex.toml`: \
             `[scripts]`, then `bundle = \"./bundle.sh\"` on the next line"
        );
        return ExitCode::SUCCESS;
    };
    for (name, command) in all() {
        println!("{name:width$}  {}", command.replace('\n', "\\n"));
    }
    ExitCode::SUCCESS
}

/// Runs the script `name` of `scripts` in `dir`. It returns only when the
/// script cannot run.
fn run_in(
    dir: &Path,
    scripts: &Scripts,
    name: &str,
    args: &[String],
    workspace: Option<&Workspace>,
) -> ExitCode {
    let Some((_, command)) = scripts.iter().find(|(script, _)| script == name) else {
        let help = missing(dir, scripts, name, workspace);
        eprintln!("hex run: there is no script `{name}`\n  = help: {help}");
        return ExitCode::from(FAILED);
    };
    let command = with_args(command, args);
    eprintln!("$ {command}");
    let mut shell = Command::new("/bin/sh");
    shell.arg("-c").arg(&command).current_dir(dir);
    if let Some(path) = path_with_this_hex() {
        shell.env("PATH", path);
    }
    // Only a failure comes back from `exec`.
    let e = shell.exec();
    eprintln!("hex run: cannot run `/bin/sh`: {}", cli::io_text(&e));
    ExitCode::from(FAILED)
}

/// What to do about a script that `scripts`, those of `dir`, does not have.
fn missing(dir: &Path, scripts: &Scripts, name: &str, workspace: Option<&Workspace>) -> String {
    let has = |scripts: &Scripts| scripts.iter().any(|(script, _)| script == name);
    if let Some(workspace) = workspace {
        let member = workspace.members.iter().find(|m| has(&m.parsed.scripts));
        if let Some(member) = member {
            let member = &member.parsed.name;
            return format!("the member `{member}` has it: `hex run -p {member} {name}`");
        }
        if dir != workspace.root && has(&workspace.parsed.scripts) {
            return format!(
                "the root of the workspace has it: run it in `{}`",
                workspace.root.display()
            );
        }
    }
    let names: Vec<&str> = scripts.iter().map(|(name, _)| name.as_str()).collect();
    if let Some(near) = closest(name, names.iter().copied()) {
        return format!("did you mean `{near}`?");
    }
    match names.as_slice() {
        [] => format!("write it in `hex.toml`: `[scripts]`, then `{name} = \"...\"`"),
        [only] => format!("the only script is `{only}`"),
        names => format!("the scripts are {}", workspace::list(names)),
    }
}

/// `command` with `args` at its end, each as one word of the shell.
fn with_args(command: &str, args: &[String]) -> String {
    let mut out = command.trim_end().to_string();
    for arg in args {
        out.push(' ');
        out.push_str(&quote(arg));
    }
    out
}

/// `arg` as one word of a POSIX shell that means itself.
fn quote(arg: &str) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || "-_./:=,@%+".contains(c);
    if !arg.is_empty() && arg.chars().all(plain) {
        return arg.to_string();
    }
    format!("'{}'", arg.replace('\'', "'\\''"))
}

/// `PATH` with the folder of this `hex` first, so that a script builds with
/// the compiler that runs it. Links are followed: the folder of a link to
/// `hex` may hold other programs, which would move ahead too.
fn path_with_this_hex() -> Option<OsString> {
    let hex = std::env::current_exe().ok()?.canonicalize().ok()?;
    let path = std::env::var_os("PATH").unwrap_or_default();
    let folders = std::iter::once(hex.parent()?.to_path_buf()).chain(std::env::split_paths(&path));
    std::env::join_paths(folders).ok()
}

fn usage(message: &str) -> ExitCode {
    cli::usage_error("run", message, USAGE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arguments_are_words_of_the_shell() {
        let args = ["--sign", "My Name", "$HOME", "it's", ""].map(String::from);
        assert_eq!(
            with_args("./bundle\n", &args),
            r"./bundle --sign 'My Name' '$HOME' 'it'\''s' ''"
        );
        assert_eq!(with_args("./bundle", &[]), "./bundle");
    }
}
