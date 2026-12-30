//! `hex fetch` and `hex cache clean` (T189, D110, D301, D302).
//!
//! `hex fetch` downloads every package `hex.lock` names into the cache and
//! builds nothing, so that a build afterwards needs no network. In a
//! workspace it covers all members, from any folder of it: the lock is one
//! for all of them (D287 (d)). It resolves and writes `hex.lock` as `hex
//! build` does, unless `--locked`, which fails instead of changing it.
//! `hex cache clean` empties the cache.

use std::path::Path;
use std::process::ExitCode;

use hex_syntax::SourceFile;
use hex_types::manifest::{self, ManifestFile};
use hex_types::registry;

use crate::cli::{self, FAILED};

const FETCH_USAGE: &str = "hex fetch [--locked]";
const CACHE_USAGE: &str = "hex cache clean";

pub const FETCH_HELP: &str = "\
hex fetch - download the packages that hex.lock names

Usage: hex fetch [--locked]

Run it in a package, or anywhere in a workspace, where it covers every
member. Each package of `hex.lock` that the cache lacks is downloaded
into `~/.hex/cache`; nothing is built. A build afterwards needs no
network. If `hex.lock` is missing or does not fit `hex.toml`, it is
written first, as `hex build` writes it.

Options:
  --locked
      Fail, without downloading or writing anything, if `hex.lock` is
      missing or would change. For CI.
";

pub const CACHE_HELP: &str = "\
hex cache - the cache of downloaded packages and compiled functions

Usage: hex cache clean

  clean   Remove the whole cache, `~/.hex/cache`, and say how much it held:
          the downloaded packages, and in `.build` the functions that
          builds without `--release` compiled. There is no partial clean,
          and `target/` is left alone. The next build downloads what it
          needs again and compiles everything.

`HEX_CACHE` names another directory for the cache.
";

const UPDATE_USAGE: &str = "hex update";

pub const UPDATE_HELP: &str = "\
hex update - move the branch dependencies to their newest commits

Usage: hex update

A dependency `{ git = \"...\", branch = \"main\" }` stays at the commit that
`hex.lock` records, so a build can be repeated; only `hex update` moves
it. It looks at every `branch` of the package, or of every member of a
workspace, downloads the new commits, writes `hex.lock`, and says what
moved. A `tag` or a `rev` never changes, and nothing of the registry is
updated.
";

/// `hex update` (T190, D139 d, D317 (l)).
pub fn run_update(args: &[String]) -> ExitCode {
    if cli::wants_help(args) {
        return cli::help(UPDATE_HELP);
    }
    if let Some(arg) = args.first() {
        let message = if arg.starts_with('-') {
            format!("unknown option `{arg}`")
        } else {
            format!("unexpected argument `{arg}`: every branch is updated")
        };
        return cli::usage_error("update", &message, UPDATE_USAGE);
    }
    let here = Path::new(".");
    // One resolution covers the whole workspace (D287 (d)).
    let (lock_dir, result) = match manifest::find_workspace(here) {
        Err(files) => return crate::workspace::show(&files),
        Ok(Some(workspace)) => {
            let result = match workspace.members.first() {
                Some(member) => {
                    manifest::mounts_for_update(&member.dir, &member.file, &member.parsed)
                }
                None => Ok(Vec::new()),
            };
            (workspace.root.clone(), result)
        }
        Ok(None) => {
            let (file, parsed) = match read_package(here) {
                Ok(read) => read,
                Err(code) => return code,
            };
            (
                here.to_path_buf(),
                manifest::mounts_for_update(here, &file, &parsed),
            )
        }
    };
    let moved = match result {
        Ok(moved) => moved,
        Err(files) => return crate::workspace::show_as(&files, "could not update"),
    };
    let branches = match registry::read_lock(&lock_dir.join("hex.lock")) {
        Ok(lock) => lock.map_or(0, |lock| {
            lock.git
                .iter()
                .filter(|entry| entry.kind == hex_types::git::RefKind::Branch)
                .count()
        }),
        Err(message) => {
            eprintln!("hex update: {message}");
            return ExitCode::from(FAILED);
        }
    };
    if branches == 0 {
        println!("no branch dependencies to update");
        return ExitCode::SUCCESS;
    }
    if moved.is_empty() {
        println!("all branches are up to date");
        return ExitCode::SUCCESS;
    }
    for item in &moved {
        println!(
            "updated {} {} -> {}",
            item.name,
            hex_types::git::short(&item.from),
            hex_types::git::short(&item.to)
        );
    }
    ExitCode::SUCCESS
}

pub fn run_fetch(args: &[String]) -> ExitCode {
    if cli::wants_help(args) {
        return cli::help(FETCH_HELP);
    }
    let mut locked = false;
    for arg in args {
        match arg.as_str() {
            "--locked" => locked = true,
            _ if arg.starts_with('-') => {
                return cli::usage_error("fetch", &format!("unknown option `{arg}`"), FETCH_USAGE)
            }
            _ => {
                return cli::usage_error(
                    "fetch",
                    &format!("unexpected argument `{arg}`"),
                    FETCH_USAGE,
                )
            }
        }
    }
    let here = Path::new(".");
    let (lock_dir, result) = match manifest::find_workspace(here) {
        Err(files) => return crate::workspace::show(&files),
        Ok(Some(workspace)) => {
            let mut result = Ok(());
            for member in &workspace.members {
                result =
                    manifest::mounts_for_fetch(&member.dir, &member.file, &member.parsed, locked)
                        .map(|_| ());
                if result.is_err() {
                    break;
                }
            }
            (workspace.root.clone(), result)
        }
        Ok(None) => {
            let (file, parsed) = match read_package(here) {
                Ok(read) => read,
                Err(code) => return code,
            };
            let result = manifest::mounts_for_fetch(here, &file, &parsed, locked).map(|_| ());
            (here.to_path_buf(), result)
        }
    };
    if let Err(files) = result {
        return crate::workspace::show_as(&files, "could not fetch");
    }
    let lock = match registry::read_lock(&lock_dir.join("hex.lock")) {
        Ok(lock) => lock,
        Err(message) => {
            eprintln!("hex fetch: {message}");
            return ExitCode::from(FAILED);
        }
    };
    let packages = lock
        .as_ref()
        .map_or(0, |lock| lock.packages.len() + lock.git.len());
    let mut downloaded = registry::take_downloads();
    downloaded.sort();
    let mut commits = hex_types::git::take_downloads();
    commits.sort();
    if packages == 0 {
        println!("nothing to fetch");
        return ExitCode::SUCCESS;
    }
    for (id, version) in &downloaded {
        println!("downloaded {id} {version}");
    }
    // One line for a commit, however many packages of the lock it holds
    // (D317 (k)).
    for (repo, commit) in &commits {
        println!("downloaded {repo} {}", hex_types::git::short(commit));
    }
    let from_git = lock.as_ref().map_or(0, |lock| {
        lock.git
            .iter()
            .filter(|entry| commits.iter().any(|(_, commit)| *commit == entry.commit))
            .count()
    });
    let cached = packages.saturating_sub(downloaded.len() + from_git);
    let noun = if packages == 1 { "package" } else { "packages" };
    match cached {
        0 => println!("fetched {packages} {noun}"),
        1 => println!("fetched {packages} {noun} (1 was already in the cache)"),
        n => println!("fetched {packages} {noun} ({n} were already in the cache)"),
    }
    ExitCode::SUCCESS
}

/// The manifest of the package in `dir`, or the error printed.
fn read_package(dir: &Path) -> Result<(SourceFile, manifest::Parsed), ExitCode> {
    let path = dir.join("hex.toml");
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            eprintln!(
                "hex fetch: no package here: there is no `hex.toml` in this folder\n  \
                 = help: run it in a package, or in a workspace"
            );
            return Err(ExitCode::from(FAILED));
        }
        Err(e) => {
            eprintln!(
                "hex fetch: cannot read `{}`: {}",
                path.display(),
                cli::io_text(&e)
            );
            return Err(ExitCode::from(FAILED));
        }
    };
    let text = match text.strip_prefix('\u{feff}') {
        Some(rest) => rest.to_string(),
        None => text,
    };
    let file = SourceFile::new("hex.toml", text);
    match manifest::parse(file.text()) {
        Ok(parsed) => Ok((file, parsed)),
        Err(diagnostics) => Err(crate::workspace::show(&[ManifestFile {
            file,
            diagnostics,
        }])),
    }
}

pub fn run_cache(args: &[String]) -> ExitCode {
    if cli::wants_help(args) {
        return cli::help(CACHE_HELP);
    }
    match args {
        [clean] if clean == "clean" => {}
        [] => return cli::usage_error("cache", "say what to do: `clean`", CACHE_USAGE),
        [other, ..] => {
            return cli::usage_error("cache", &format!("unknown command `{other}`"), CACHE_USAGE)
        }
    }
    match registry::clean_cache() {
        Ok(cleaned) if cleaned.packages == 0 && cleaned.git_repos == 0 && cleaned.bytes == 0 => {
            println!("the cache is empty ({})", cleaned.dir.display());
            ExitCode::SUCCESS
        }
        Ok(cleaned) => {
            let mut what = Vec::new();
            if cleaned.packages > 0 || cleaned.git_repos == 0 {
                let noun = if cleaned.packages == 1 {
                    "package"
                } else {
                    "packages"
                };
                what.push(format!("{} {noun}", cleaned.packages));
            }
            if cleaned.git_repos > 0 {
                let noun = if cleaned.git_repos == 1 {
                    "git repository"
                } else {
                    "git repositories"
                };
                what.push(format!("{} {noun}", cleaned.git_repos));
            }
            println!(
                "removed {} ({}) from {}",
                what.join(" and "),
                size(cleaned.bytes),
                cleaned.dir.display()
            );
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("hex cache: {message}");
            ExitCode::from(FAILED)
        }
    }
}

/// `1.2 MiB`, `340 KiB`, `12 B`.
fn size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KiB", "MiB", "GiB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

#[cfg(test)]
mod tests {
    use super::size;

    #[test]
    fn sizes_are_short() {
        assert_eq!(size(12), "12 B");
        assert_eq!(size(1536), "1.5 KiB");
        assert_eq!(size(3 * 1024 * 1024), "3.0 MiB");
    }
}
