//! Commands from the root of a workspace (T188, D110, D142).
//!
//! `hex build`, `hex test` and `hex fmt` run for every member from the
//! root, or for one member with `-p <member>`, whose name is its
//! `[package].name`. A member runs as it would from its own folder: the
//! command changes to that folder, so a binary is written there. The
//! compile cache is shared: see [`crate::build::share_cache`].

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use hex_types::manifest::{self, ManifestFile, Member, Workspace};
use hex_types::suggest::closest;

use crate::cli::{self, FAILED};

/// What a command with `-p` and a workspace root was asked to run for.
pub(crate) enum Plan {
    /// Run in the working directory as before, with these arguments;
    /// `workspace` is the root when this folder is a member of one.
    Here {
        args: Vec<String>,
        workspace: Option<PathBuf>,
    },
    /// Run in each folder, one after another, with the arguments left
    /// when `-p` was taken out. `root` is the workspace root.
    Members {
        root: PathBuf,
        folders: Vec<(String, PathBuf)>,
        args: Vec<String>,
    },
}

/// Takes `-p <member>` out of `args`. `fan_out` says whether a command
/// from the root with no `-p` runs for every member (`build`, `test`), or
/// once (`fmt`, which walks the folder it is in).
pub(crate) fn plan(command: &str, args: &[String], fan_out: bool) -> Result<Plan, ExitCode> {
    let (package, rest) = take_package(args).map_err(|message| {
        cli::usage_error(
            command,
            &message,
            &format!("hex {command} [-p <member>] ..."),
        )
    })?;
    let workspace = match manifest::find_workspace(Path::new(".")) {
        Ok(workspace) => workspace,
        Err(files) => return Err(show(&files)),
    };
    let Some(workspace) = workspace else {
        if package.is_some() {
            return Err(cli::usage_error(
                command,
                "`-p` names a member of a workspace, and this folder is in none",
                &format!("hex {command} [-p <member>] ..."),
            ));
        }
        return Ok(Plan::Here {
            args: rest,
            workspace: None,
        });
    };
    let here = Path::new(".").canonicalize().unwrap_or_default();
    if let Some(name) = package {
        let member = find_member(command, &workspace, &name)?;
        return Ok(Plan::Members {
            root: workspace.root.clone(),
            folders: vec![(name, member.dir.clone())],
            args: rest,
        });
    }
    if here != workspace.root || !fan_out {
        let member = workspace.members.iter().any(|member| member.dir == here);
        return Ok(Plan::Here {
            args: rest,
            workspace: member.then(|| workspace.root.clone()),
        });
    }
    let folders = workspace
        .members
        .iter()
        .map(|member: &Member| (member.parsed.name.clone(), member.dir.clone()))
        .collect();
    Ok(Plan::Members {
        root: workspace.root,
        folders,
        args: rest,
    })
}

/// The member of `workspace` whose package is `name`; one that is not
/// there is reported.
pub(crate) fn find_member<'a>(
    command: &str,
    workspace: &'a Workspace,
    name: &str,
) -> Result<&'a Member, ExitCode> {
    let members = &workspace.members;
    if let Some(member) = members.iter().find(|member| member.parsed.name == name) {
        return Ok(member);
    }
    let names: Vec<&str> = members
        .iter()
        .map(|member| member.parsed.name.as_str())
        .collect();
    let help = match closest(name, names.iter().copied()) {
        Some(near) => format!("did you mean `{near}`?"),
        None => format!("the members are {}", list(&names)),
    };
    eprintln!("hex {command}: the workspace has no member `{name}`\n  = help: {help}");
    Err(ExitCode::from(FAILED))
}

/// Runs `run` in each folder of `folders`, in order; the status is that of
/// the first that failed, and the rest still run.
pub(crate) fn each(
    folders: &[(String, PathBuf)],
    mut run: impl FnMut(&str) -> ExitCode,
) -> ExitCode {
    let mut status = ExitCode::SUCCESS;
    for (name, dir) in folders {
        if let Err(e) = std::env::set_current_dir(dir) {
            eprintln!(
                "hex: cannot enter `{}`: {}",
                dir.display(),
                cli::io_text(&e)
            );
            return ExitCode::from(FAILED);
        }
        let result = run(name);
        if result != ExitCode::SUCCESS && status == ExitCode::SUCCESS {
            status = result;
        }
    }
    status
}

/// `args` without `-p <name>`, `--package <name>` or `--package=<name>`,
/// and the name.
pub(crate) fn take_package(args: &[String]) -> Result<(Option<String>, Vec<String>), String> {
    let mut package = None;
    let mut rest = Vec::new();
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let value = match arg.as_str() {
            "-p" | "--package" => match args.next() {
                Some(name) if !name.starts_with('-') => name.clone(),
                _ => return Err(format!("`{arg}` needs a member, as in `-p web`")),
            },
            _ if arg.starts_with("--package=") => arg["--package=".len()..].to_string(),
            _ => {
                rest.push(arg.clone());
                continue;
            }
        };
        if package.replace(value).is_some() {
            return Err("give `-p` once".to_string());
        }
    }
    Ok((package, rest))
}

pub(crate) fn list(names: &[&str]) -> String {
    names
        .iter()
        .map(|name| format!("`{name}`"))
        .collect::<Vec<_>>()
        .join(", ")
}

pub(crate) fn show(files: &[ManifestFile]) -> ExitCode {
    show_as(files, "could not read `hex.toml`")
}

/// [`show`] with its own last line: `what` could not be done.
pub(crate) fn show_as(files: &[ManifestFile], what: &str) -> ExitCode {
    let mut n = 0;
    for manifest in files {
        for diagnostic in &manifest.diagnostics {
            eprint!("{}", diagnostic.render(&manifest.file));
            eprintln!();
            n += 1;
        }
    }
    let plural = if n == 1 { "error" } else { "errors" };
    eprintln!("hex: {what} ({n} {plural})");
    ExitCode::from(FAILED)
}
