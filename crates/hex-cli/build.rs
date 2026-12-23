//! Gives `hex --version` the commit it was built from and that commit's
//! date (REL1), as `HEX_BUILD_COMMIT` and `HEX_BUILD_DATE`.
//!
//! They come from git. A build with no repository, as from a source
//! archive, takes `HEX_COMMIT` and `HEX_COMMIT_DATE` from the environment,
//! or writes `unknown`; it never fails for want of them. Changes that are
//! not committed do not show: `scripts/install.sh` refuses to build them.
//!
//! On macOS it also links zstd, which LLVM uses, into `hex` (REL2).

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
    link_zstd();
}

/// Homebrew's LLVM needs zstd, and `llvm-sys` links Homebrew's dynamic one,
/// so `hex` would not start on a Mac without Homebrew (REL2). This puts the
/// static one, of the same package, into the binary whole; the linker then
/// finds nothing left to take from the dynamic one and drops it, and drops
/// what of the static one no code reaches. `HEX_ZSTD_STATIC` names another
/// `libzstd.a`. Without any, `hex` is linked as before, which is enough on
/// this machine; `scripts/release-check.sh` refuses such a binary.
fn link_zstd() {
    println!("cargo::rerun-if-env-changed=HEX_ZSTD_STATIC");
    let var = |name| std::env::var(name).unwrap_or_default();
    if var("CARGO_CFG_TARGET_OS") != "macos" || std::env::var_os("CARGO_FEATURE_LLVM").is_none() {
        return;
    }
    let library = match std::env::var("HEX_ZSTD_STATIC") {
        Ok(path) if !path.is_empty() => path,
        _ if var("CARGO_CFG_TARGET_ARCH") == "x86_64" => "/usr/local/opt/zstd/lib/libzstd.a".into(),
        _ => "/opt/homebrew/opt/zstd/lib/libzstd.a".into(),
    };
    if !Path::new(&library).is_file() {
        println!(
            "cargo::warning=no {library}: this `hex` needs the zstd of this machine \
             (`brew install zstd`, or set HEX_ZSTD_STATIC)"
        );
        return;
    }
    println!("cargo::rerun-if-changed={library}");
    println!("cargo::rustc-link-arg-bins=-Wl,-force_load,{library}");
    println!("cargo::rustc-link-arg-bins=-Wl,-dead_strip_dylibs");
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
