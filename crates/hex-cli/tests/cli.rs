//! Smoke tests for the `hex` binary.

use std::path::Path;
use std::process::Command;

/// `hex 0.1.0 (abc1234 2026-12-02, aarch64-macos)` (REL1); the commit and
/// date are those of this checkout, so only their shape is checked here.
#[test]
fn version_names_the_commit_and_the_target() {
    let output = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("--version")
        .output()
        .expect("failed to run hex");
    assert!(output.status.success());
    assert!(output.stderr.is_empty());
    let line = String::from_utf8(output.stdout).expect("UTF-8");
    let start = format!("hex {} (", env!("CARGO_PKG_VERSION"));
    let built = (line.strip_prefix(&start))
        .and_then(|rest| rest.strip_suffix(")\n"))
        .unwrap_or_else(|| panic!("{line}"));
    let (build, target) = built.split_once(", ").expect("a target");
    let target = hex_codegen::target::Target::parse(target).expect("a target hex knows");
    assert_eq!(target.name(), hex_codegen::target::Target::host().name());
    if build != "unknown" {
        let (commit, date) = build.split_once(' ').expect("a date");
        assert!(commit.len() >= 7 && commit.chars().all(|c| c.is_ascii_hexdigit()));
        assert_eq!(date.len(), "2026-12-02".len(), "{line}");
    }
}

/// `build.rs` of this crate, compiled and run for a checkout at `root`: the
/// commit and date it gives.
fn build_script(script: &Path, root: &Path, env: &[(&str, &str)]) -> (String, String) {
    let member = root.join("crates/hex-cli");
    std::fs::create_dir_all(&member).unwrap();
    let output = Command::new(script)
        .env("CARGO_MANIFEST_DIR", &member)
        .env_remove("HEX_COMMIT")
        .env_remove("HEX_COMMIT_DATE")
        .envs(env.iter().copied())
        .output()
        .expect("runs");
    assert!(output.status.success(), "{output:?}");
    let text = String::from_utf8(output.stdout).unwrap();
    let value = |name: &str| {
        let start = format!("cargo::rustc-env={name}=");
        (text.lines().find_map(|l| l.strip_prefix(&start)))
            .unwrap_or_else(|| panic!("no {name}: {text}"))
            .to_string()
    };
    (value("HEX_BUILD_COMMIT"), value("HEX_BUILD_DATE"))
}

/// A build from a source archive, with no `.git`, still works (REL1).
#[test]
fn a_build_outside_git_says_unknown() {
    let dir = std::env::temp_dir().join(format!("hex-version-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (archive, repo) = (dir.join("archive"), dir.join("repo"));
    std::fs::create_dir_all(&archive).unwrap();
    std::fs::create_dir_all(&repo).unwrap();
    let script = dir.join("build-script");
    let rustc = Command::new("rustc")
        .args(["--edition", "2021", "-o"])
        .arg(&script)
        .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/build.rs"))
        .status()
        .expect("rustc runs");
    assert!(rustc.success());
    let unknown = ("unknown".to_string(), "unknown".to_string());

    assert_eq!(build_script(&script, &archive, &[]), unknown);
    let given = [
        ("HEX_COMMIT", "0123456789abcdef"),
        ("HEX_COMMIT_DATE", "2026-12-02"),
    ];
    let expected = ("0123456".to_string(), "2026-12-02".to_string());
    assert_eq!(build_script(&script, &archive, &given), expected);

    let git = |args: &[&str]| {
        let done = Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args(["-c", "commit.gpgsign=false"])
            .args(args)
            // Still December 2 in UTC.
            .env("GIT_COMMITTER_DATE", "2026-12-03T01:00:00+07:00")
            .current_dir(&repo)
            .output()
            .expect("git runs");
        assert!(done.status.success(), "{done:?}");
    };
    git(&["init", "-q"]);
    git(&["commit", "-q", "--allow-empty", "-m", "one"]);
    let (commit, date) = build_script(&script, &repo, &[]);
    assert!(commit.len() >= 7 && commit != "unknown", "{commit}");
    assert_eq!(date, "2026-12-02");
    // An archive unpacked inside another repository is not its commit.
    assert_eq!(build_script(&script, &repo.join("inner"), &[]), unknown);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// `scripts/release-check.sh` on `binary`: its status and what it wrote.
fn release_check(binary: &Path) -> (Option<i32>, String) {
    let output = Command::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../scripts/release-check.sh"
    ))
    .arg(binary)
    .output()
    .expect("runs");
    let text = [output.stdout, output.stderr].concat();
    (output.status.code(), String::from_utf8(text).unwrap())
}

/// `hex` starts on a Mac without Homebrew (REL2).
#[cfg(target_os = "macos")]
#[test]
fn hex_needs_only_the_libraries_of_macos() {
    let (status, text) = release_check(Path::new(env!("CARGO_BIN_EXE_hex")));
    assert_eq!(status, Some(0), "{text}");
}

/// On Linux too, where `hex` of a checkout is not checked: it needs the
/// libraries of the machine that built it (REL3).
#[test]
fn the_release_check_refuses_other_libraries() {
    let dir = std::env::temp_dir().join(format!("hex-release-check-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let cc = |args: &[&str]| {
        let status = Command::new("cc").args(args).current_dir(&dir).status();
        assert!(status.expect("cc runs").success());
    };
    std::fs::write(dir.join("own.c"), "int own(void) { return 0; }\n").unwrap();
    std::fs::write(
        dir.join("main.c"),
        "int own(void);\nint main(void) { return own(); }\n",
    )
    .unwrap();
    let (library, needed) = if cfg!(target_os = "macos") {
        ("libown.dylib", "/opt/other/libown.dylib")
    } else {
        ("libown.so", "libown.so.1")
    };
    let name = if cfg!(target_os = "macos") {
        format!("-Wl,-install_name,{needed}")
    } else {
        format!("-Wl,-soname,{needed}")
    };
    cc(&["-shared", "-fPIC", &name, "-o", library, "own.c"]);
    cc(&["-o", "main", "main.c", library]);
    let (status, text) = release_check(&dir.join("main"));
    assert_eq!(status, Some(1), "{text}");
    assert!(text.contains(&format!("\n  {needed}\n")), "{text}");
    assert!(
        !text.contains("libSystem") && !text.contains("libc.so"),
        "{text}"
    );
    let (status, text) = release_check(&dir.join("own.c"));
    assert_eq!(status, Some(2), "{text}");
    std::fs::remove_dir_all(&dir).unwrap();
}
