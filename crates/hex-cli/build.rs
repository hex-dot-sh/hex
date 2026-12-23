//! Gives `hex --version` the commit it was built from and that commit's
//! date (REL1), as `HEX_BUILD_COMMIT` and `HEX_BUILD_DATE`.
//!
//! They come from git. A build with no repository, as from a source
//! archive, takes `HEX_COMMIT` and `HEX_COMMIT_DATE` from the environment,
//! or writes `unknown`; it never fails for want of them. Changes that are
//! not committed do not show: `scripts/install.sh` refuses to build them.

use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-env-changed=HEX_COMMIT");
    println!("cargo::rerun-if-env-changed=HEX_COMMIT_DATE");
    let manifest = std::env::var("CARGO_MANIFEST_DIR").expect("cargo sets it");
    let root = Path::new(&manifest).join("../..");
    let given = |name| std::env::var(name).ok().filter(|v| !v.is_empty());
    let (commit, date) = match given("HEX_COMMIT") {
        Some(commit) => (
            commit.chars().take(7).collect(),
            given("HEX_COMMIT_DATE").unwrap_or_default(),
        ),
        None => from_git(&root).unwrap_or_default(),
    };
    let or_unknown = |v: String| if v.is_empty() { "unknown".into() } else { v };
    println!("cargo::rustc-env=HEX_BUILD_COMMIT={}", or_unknown(commit));
    println!("cargo::rustc-env=HEX_BUILD_DATE={}", or_unknown(date));
}

/// The commit checked out at `root` and its date, in UTC.
fn from_git(root: &Path) -> Option<(String, String)> {
    let top = PathBuf::from(git(root, &["rev-parse", "--show-toplevel"])?);
    // An archive unpacked inside some other repository is not that
    // repository's commit.
    if top.canonicalize().ok()? != root.canonicalize().ok()? {
        return None;
    }
    // Written at every commit and checkout, in a worktree too. A path that
    // does not exist would make cargo run this at every build.
    for name in ["HEAD", "logs/HEAD"] {
        let path = root.join(git(root, &["rev-parse", "--git-path", name])?);
        if path.exists() {
            println!("cargo::rerun-if-changed={}", path.display());
        }
    }
    let args = [
        "log",
        "-1",
        "--abbrev=7",
        "--date=format-local:%Y-%m-%d",
        "--format=%h %cd",
    ];
    let line = git(root, &args)?;
    let (commit, date) = line.split_once(' ')?;
    Some((commit.into(), date.into()))
}

fn git(root: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new("git")
        .args(args)
        .current_dir(root)
        .env("TZ", "UTC0")
        .output()
        .ok()?;
    let text = String::from_utf8(out.stdout).ok()?;
    (out.status.success() && !text.trim().is_empty()).then(|| text.trim().to_string())
}
