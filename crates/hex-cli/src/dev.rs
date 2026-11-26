//! `hex dev`: builds and runs a program, and on every save rebuilds and
//! restarts it, so its state in memory starts fresh (overview, T54).
//!
//! The files watched are the `.hex` files under the module root, the
//! directory of the file built (D14), polled about every 200 ms; hidden
//! directories and `target` are skipped. For a package that directory is
//! `src/` (D45). A change stops the running program, rebuilds, and starts
//! it again; when the build fails, its errors are printed and `hex dev`
//! waits for the next change. Arguments after `--` go to the program. The
//! binary is built into a temporary directory, not the working directory.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitCode};
use std::time::{Duration, SystemTime};

use hex_codegen::backend::Opt;

use crate::cli;
use crate::package;

const USAGE: &str = "hex dev [<file.hex>] [-- program arguments...]";

pub const HELP: &str = "\
hex dev - run a program, and rebuild and restart it on every save

Usage: hex dev [<file.hex>] [-- program arguments...]

Builds the program and runs it with the arguments after `--`. The `.hex`
files next to the program are watched, which are its modules; when one
changes, the program is stopped, rebuilt and started again, so its state
in memory starts fresh. When the build fails, its errors are shown and
`hex dev` waits for the next change. Stop it with Ctrl-C.

With no file, in a directory that has `hex.toml`, the program is
`src/main.hex`, and `src/` is watched with the folders in it. A `[native]`
crate is watched too, so a change to its Rust sources rebuilds the
program.
";

/// How often the files are looked at.
const POLL: Duration = Duration::from_millis(200);

/// What the watched files looked like: each one's last change and size.
pub type Snapshot = BTreeMap<PathBuf, (Option<SystemTime>, u64)>;

/// The `.hex` files under `root`, as they are now.
#[cfg(test)]
pub fn snapshot(root: &Path) -> Snapshot {
    snapshot_all(&[root.to_path_buf()])
}

/// The `.hex` files under every directory in `roots`.
#[cfg(test)]
pub fn snapshot_all(roots: &[PathBuf]) -> Snapshot {
    snapshot_dev(roots, &[], true)
}

/// `.hex` files under `roots`, plus Rust sources under `native_dirs`.
/// Without `below`, the roots are the folder of a file that is in no
/// package: only the files in it are its modules, and no folder below is
/// read, as that folder may be any.
fn snapshot_dev(roots: &[PathBuf], native_dirs: &[PathBuf], below: bool) -> Snapshot {
    let mut files = Snapshot::new();
    for root in roots {
        walk(root, &mut files, false, below);
        // The migrations a build puts in the program (T228), in
        // `migrations/` beside a package's `src/`.
        if below && root.ends_with("src") {
            if let Some(package) = root.parent() {
                walk_sql(&package.join("migrations"), &mut files);
            }
        }
    }
    for dir in native_dirs {
        walk(dir, &mut files, true, true);
    }
    files
}

/// The `.sql` files under `dir`.
fn walk_sql(dir: &Path, files: &mut Snapshot) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if meta.is_dir() {
            walk_sql(&path, files);
        } else if path.extension().is_some_and(|e| e == "sql") {
            files.insert(path, (meta.modified().ok(), meta.len()));
        }
    }
}

fn walk(dir: &Path, files: &mut Snapshot, code: bool, below: bool) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if meta.is_dir() {
            if below && !name.starts_with('.') && name != "target" {
                walk(&path, files, code, below);
            }
        } else if path.extension().is_some_and(|e| e == "hex")
            || (code
                && (name == "Cargo.toml"
                    || name == "Cargo.lock"
                    || path.extension().is_some_and(|e| e == "rs")))
        {
            files.insert(path, (meta.modified().ok(), meta.len()));
        }
    }
}

pub fn run(args: &[String]) -> ExitCode {
    if cli::wants_help(args) {
        return cli::help(HELP);
    }
    let (ours, program_args) = match args.iter().position(|a| a == "--") {
        Some(i) => (&args[..i], &args[i + 1..]),
        None => (args, &[][..]),
    };
    if let Some(option) = ours.iter().find(|a| a.starts_with('-')) {
        return usage(&format!("unknown option `{option}`"));
    }
    let (path, name, mounts) = match ours {
        [] => match package::load(Path::new(".")) {
            Ok(Some(pkg)) => (pkg.main, Some(pkg.name), pkg.mounts),
            Ok(None) => {
                return usage(
                    "give one file to run, as in `hex dev main.hex`, \
                     or run it in a directory with `hex.toml`",
                );
            }
            Err(status) => return ExitCode::from(status),
        },
        [file] => {
            let path = PathBuf::from(file);
            if !path.is_file() {
                return usage(&format!("`{file}` is not a file"));
            }
            (path, None, hex_types::loader::Mounts::default())
        }
        _ => return usage("give one file to run, as in `hex dev main.hex`"),
    };
    let root = match path.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => dir.to_path_buf(),
        _ => PathBuf::from("."),
    };
    let temp = match cli::TempDir::new("hex-dev") {
        Ok(temp) => temp,
        Err(e) => {
            eprintln!(
                "hex dev: cannot create a temporary directory: {}",
                cli::io_text(&e)
            );
            return ExitCode::from(cli::FAILED);
        }
    };
    let out = temp.path().to_path_buf();
    eprintln!(
        "hex dev: watching `{}`; press Ctrl-C to stop",
        root.display()
    );
    // A file in no package has the files beside it for modules: its
    // folder is not walked every poll, as the `src/` of a package is.
    let below = name.is_some() || !crate::build::alone(&path);
    let mut watch = vec![root.clone()];
    for dep in &mounts.deps {
        watch.push(dep.src.clone());
    }
    let native_dirs = if name.is_some() {
        crate::native::crate_dirs(root.parent().unwrap_or(Path::new(".")), &mounts.deps)
    } else {
        Vec::new()
    };
    let mut dev = Dev {
        path,
        name,
        mounts,
        out,
        args: program_args.to_vec(),
        child: None,
    };
    dev.restart();
    // After the first build, so a generated `src/native.hex` is already
    // part of what we compare (T108).
    let mut seen = snapshot_dev(&watch, &native_dirs, below);
    loop {
        std::thread::sleep(POLL);
        dev.check_exit();
        let now = snapshot_dev(&watch, &native_dirs, below);
        if now == seen {
            continue;
        }
        // An editor may save in several writes: wait until the files are
        // still for one poll.
        seen = now;
        loop {
            std::thread::sleep(POLL);
            let now = snapshot_dev(&watch, &native_dirs, below);
            if now == seen {
                break;
            }
            seen = now;
        }
        eprintln!("hex dev: change detected; rebuilding");
        dev.restart();
    }
}

fn usage(message: &str) -> ExitCode {
    cli::usage_error("dev", message, USAGE)
}

/// The program being developed, and its running process.
struct Dev {
    path: PathBuf,
    /// Set for a package, whose binary is `[package].name`. A file build is
    /// named after the file.
    name: Option<String>,
    mounts: hex_types::loader::Mounts,
    out: PathBuf,
    args: Vec<String>,
    child: Option<Child>,
}

impl Dev {
    /// Stops the program if it runs, rebuilds it, and starts it again.
    fn restart(&mut self) {
        self.stop();
        let binary = match &self.name {
            Some(name) => {
                crate::build::build_named(&self.path, Opt::None, &self.out, name, &self.mounts)
            }
            None => crate::build::build_into(&self.path, Opt::None, &self.out),
        };
        let binary = match binary {
            Ok(binary) => binary,
            Err(_) => {
                eprintln!("hex dev: the build failed; waiting for a change");
                return;
            }
        };
        match Command::new(&binary).args(&self.args).spawn() {
            Ok(child) => self.child = Some(child),
            Err(e) => eprintln!(
                "hex dev: cannot start `{}`: {}",
                binary.display(),
                cli::io_text(&e)
            ),
        }
    }

    fn stop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    /// Reports the program's exit, once.
    fn check_exit(&mut self) {
        let Some(child) = &mut self.child else {
            return;
        };
        if let Ok(Some(status)) = child.try_wait() {
            let code = status
                .code()
                .map_or("a signal".to_string(), |c| format!("status {c}"));
            eprintln!("hex dev: the program exited with {code}; waiting for a change");
            self.child = None;
        }
    }
}

impl Drop for Dev {
    fn drop(&mut self) {
        self.stop();
        let _ = std::fs::remove_dir_all(&self.out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changes_to_hex_files_are_seen() {
        let dir = std::env::temp_dir().join(format!("hex-dev-watch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("net")).unwrap();
        std::fs::create_dir_all(dir.join(".git")).unwrap();
        std::fs::create_dir_all(dir.join("target")).unwrap();
        std::fs::write(dir.join("main.hex"), "let a = 1\n").unwrap();
        std::fs::write(dir.join("net/http.hex"), "let b = 1\n").unwrap();

        let first = snapshot(&dir);
        assert_eq!(first.len(), 2, "{first:?}");
        assert_eq!(snapshot(&dir), first, "nothing changed");

        // Files that are not watched.
        std::fs::write(dir.join("notes.txt"), "x").unwrap();
        std::fs::write(dir.join(".git/x.hex"), "x").unwrap();
        std::fs::write(dir.join("target/y.hex"), "x").unwrap();
        assert_eq!(snapshot(&dir), first);

        // A module in a subdirectory changes, a file is added, one removed.
        std::fs::write(dir.join("net/http.hex"), "let b = 22\n").unwrap();
        let changed = snapshot(&dir);
        assert_ne!(changed, first);
        std::fs::write(dir.join("util.hex"), "let c = 1\n").unwrap();
        let added = snapshot(&dir);
        assert_eq!(added.len(), 3);
        std::fs::remove_file(dir.join("util.hex")).unwrap();
        assert_eq!(snapshot(&dir), changed);

        // For a file in no package, only the files beside it are watched.
        let beside = snapshot_dev(std::slice::from_ref(&dir), &[], false);
        assert_eq!(
            beside.keys().collect::<Vec<_>>(),
            [&dir.join("main.hex")],
            "{beside:?}"
        );
        std::fs::write(dir.join("net/http.hex"), "let b = 333\n").unwrap();
        assert_eq!(snapshot_dev(std::slice::from_ref(&dir), &[], false), beside);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn migrations_of_a_package_are_seen() {
        // T228: a build puts them in the program.
        let dir = std::env::temp_dir().join(format!("hex-dev-sql-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::create_dir_all(dir.join("migrations/main")).unwrap();
        std::fs::write(dir.join("src/main.hex"), "let a = 1\n").unwrap();
        std::fs::write(dir.join("migrations/main/snapshot.json"), "{}").unwrap();
        let src = [dir.join("src")];
        let first = snapshot_all(&src);
        assert_eq!(first.len(), 1, "{first:?}");
        std::fs::write(dir.join("migrations/main/0001_init.sql"), "x").unwrap();
        let added = snapshot_all(&src);
        assert_eq!(added.len(), 2, "{added:?}");
        std::fs::write(dir.join("migrations/main/0001_init.sql"), "xy").unwrap();
        assert_ne!(snapshot_all(&src), added);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
