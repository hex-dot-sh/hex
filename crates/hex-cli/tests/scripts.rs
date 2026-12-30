//! `[scripts]` and `hex run` (D463).

use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> TempDir {
        let path = std::env::temp_dir().join(format!("hex-run-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        // The temporary directory may be a link (`/var` on macOS).
        TempDir(path.canonicalize().unwrap())
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// `dir/hex.toml` of a package `name`, with `extra` after `[package]`.
fn package(dir: &Path, name: &str, extra: &str) {
    std::fs::create_dir_all(dir).unwrap();
    let toml = format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n{extra}");
    std::fs::write(dir.join("hex.toml"), toml).unwrap();
}

/// [`package`] that others can depend on: it has a module.
fn library(dir: &Path, name: &str, extra: &str) {
    package(dir, name, extra);
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("src/One.hex"), "pub let one = 1\n").unwrap();
}

fn hex(args: &[&str], dir: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_hex"))
        .args(args)
        .current_dir(dir)
        .output()
        .expect("hex runs")
}

/// Status, stdout and stderr, with the folder `root` written as `<dir>`.
fn shown(args: &[&str], dir: &Path, root: &Path) -> String {
    let out = hex(args, dir);
    let text = format!(
        "$ hex {}\nstatus {}\n-- stdout\n{}-- stderr\n{}",
        args.join(" "),
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    text.replace(&root.display().to_string(), "<dir>")
}

fn all(runs: &[&[&str]], dir: &Path, root: &Path) -> String {
    let runs: Vec<String> = runs.iter().map(|args| shown(args, dir, root)).collect();
    runs.join("\n")
}

/// A workspace whose root has no `[package]`, with a script of its own.
fn workspace(name: &str) -> TempDir {
    let dir = TempDir::new(name);
    let toml = "[workspace]\nmembers = [\"apps/desktop\", \"api\"]\n\n[scripts]\nall = \"pwd\"\n";
    std::fs::write(dir.path().join("hex.toml"), toml).unwrap();
    package(
        &dir.path().join("apps/desktop"),
        "desktop",
        "\n[scripts]\nbundle = \"pwd\"\n",
    );
    package(&dir.path().join("api"), "api", "");
    dir
}

#[test]
fn a_script_runs_in_its_folder_with_the_arguments_after_dashes() {
    let dir = TempDir::new("args");
    package(
        dir.path(),
        "demo",
        "\n[scripts]\n\
         where = \"cd sub && pwd\"\n\
         words = \"true && printf '[%s]\\\\n'\" # a comment\n",
    );
    std::fs::create_dir(dir.path().join("sub")).unwrap();
    insta::assert_snapshot!(all(
        &[
            &["run", "where"],
            &["run", "words", "--", "-p", "My Name", "$HOME", "it's", "--", "--help"],
        ],
        dir.path(),
        dir.path()
    ));
}

#[test]
fn the_status_and_the_signals_are_the_scripts_own() {
    let dir = TempDir::new("status");
    package(
        dir.path(),
        "demo",
        "\n[scripts]\nseven = \"exit 7\"\nkilled = \"kill -TERM $$\"\npid = \"echo $$\"\n",
    );
    assert_eq!(hex(&["run", "seven"], dir.path()).status.code(), Some(7));
    let killed = hex(&["run", "killed"], dir.path()).status;
    assert_eq!(killed.signal(), Some(libc::SIGTERM));
    // No `hex` stays between the caller and the script.
    let child = Command::new(env!("CARGO_BIN_EXE_hex"))
        .args(["run", "pid"])
        .current_dir(dir.path())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let pid = child.id();
    let out = child.wait_with_output().unwrap();
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), pid.to_string());
}

#[test]
fn hex_in_a_script_is_the_hex_that_runs_it() {
    let dir = TempDir::new("path");
    package(
        dir.path(),
        "demo",
        "\n[scripts]\nwhich = \"command -v hex\"\n",
    );
    let out = hex(&["run", "which"], dir.path());
    let found = PathBuf::from(String::from_utf8_lossy(&out.stdout).trim());
    let this = Path::new(env!("CARGO_BIN_EXE_hex")).canonicalize().unwrap();
    assert_eq!(found, this);
}

#[test]
fn wrong_command_lines_say_what_to_write() {
    let dir = TempDir::new("wrong");
    package(
        dir.path(),
        "demo",
        "\n[scripts]\nbundle = \"true\"\nserve = \"true\"\n",
    );
    insta::assert_snapshot!(all(
        &[
            &["run"],
            &["run", "bundel"],
            &["run", "deploy"],
            &["run", "bundle", "--sign"],
            &["run", "--sign"],
            &["run", "bundle", "now"],
            &["run", "main.hex"],
            &["run", "--", "x"],
            &["run", "-p", "web", "bundle"],
        ],
        dir.path(),
        dir.path()
    ));
}

#[test]
fn without_scripts_or_a_manifest() {
    let dir = TempDir::new("none");
    let runs: &[&[&str]] = &[&["run"], &["run", "bundle"]];
    let no_manifest = all(runs, dir.path(), dir.path());
    package(dir.path(), "demo", "");
    let no_scripts = all(runs, dir.path(), dir.path());
    insta::assert_snapshot!(format!("{no_manifest}\n==\n{no_scripts}"));
}

#[test]
fn a_workspace_has_scripts_in_the_root_and_in_members() {
    let dir = workspace("ws");
    let root = dir.path();
    let from_root = all(
        &[
            &["run"],
            &["run", "all"],
            &["run", "-p", "desktop", "bundle"],
            &["run", "-p", "desktop"],
            &["run", "bundle"],
            &["run", "-p", "desk", "bundle"],
        ],
        root,
        root,
    );
    let from_member = all(
        &[&["run"], &["run", "all"], &["run", "bundle"]],
        &root.join("api"),
        root,
    );
    insta::assert_snapshot!(format!("{from_root}\n== in api\n{from_member}"));
}

#[test]
fn a_scripts_section_that_is_wrong_says_what_to_write() {
    let dir = TempDir::new("section");
    package(
        dir.path(),
        "demo",
        "\n[scripts]\n\
         a = [\"hex\", \"build\"]\n\
         \"build:mac\" = \"true\"\n\
         b = \"true\"\n\
         b = \"false\"\n\
         c = \" \"\n\
         \n[scripts]\n\
         \n[scripts.d]\n",
    );
    insta::assert_snapshot!(shown(&["run"], dir.path(), dir.path()));
}

/// The scripts of a dependency are not read: not listed, not run, and in a
/// form this version does not know no error. The build gets as far as the
/// missing program, which it looks for after the dependencies.
#[test]
fn a_dependency_keeps_its_scripts() {
    let dir = TempDir::new("dep");
    let app = dir.path().join("app");
    library(
        &dir.path().join("dep"),
        "dep",
        "\n[scripts]\n\
         build = \"touch ran\"\n\
         postinstall = \"touch ran\"\n\
         later = { windows = \"x\", unix = \"y\" }\n\
         \n[scripts.more]\nx = 1\n",
    );
    package(
        &app,
        "app",
        "\n[dependencies]\ndep = { path = \"../dep\" }\n\n[scripts]\nbuild = \"touch ran\"\n",
    );
    insta::assert_snapshot!(all(
        &[&["run"], &["run", "postinstall"], &["build"], &["fetch"]],
        &app,
        dir.path()
    ));
    assert!(!app.join("ran").exists());
    assert!(!dir.path().join("dep/ran").exists());
}

#[test]
fn hex_add_keeps_the_scripts() {
    let dir = TempDir::new("add");
    let app = dir.path().join("app");
    library(&dir.path().join("dep"), "dep", "\n[scripts]\nlater = [1]\n");
    package(&app, "app", "\n[scripts]\nhello = \"echo hi\"\n");
    let out = hex(&["add", "--path", "../dep"], &app);
    assert!(out.status.success(), "{out:?}");
    let out = hex(&["run", "hello"], &app);
    assert_eq!(String::from_utf8_lossy(&out.stdout), "hi\n");
}
