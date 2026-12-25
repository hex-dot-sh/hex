//! Every Run of the site works (D372): the test of the site that presses the
//! buttons (`testEveryRunOfTheSite` in `site/web/src/runall.test.hex`) runs
//! with the `hex` of this tree. It takes each program of the lessons, the
//! guides, the language books and the landing page, and of the library the
//! `hex ignore` examples that still have a Run (the others already run with
//! `hex test`).

use std::path::{Path, PathBuf};
use std::process::Command;

#[path = "common/htmx.rs"]
mod htmx;

/// Builds `libhex_runtime.a` next to the `hex` binary, where `hex build`
/// looks for it.
fn runtime() {
    let status = Command::new(env!("CARGO"))
        .args(["build", "--quiet", "-p", "hex-runtime"])
        .status()
        .expect("cargo runs");
    assert!(status.success(), "building the runtime failed");
}

/// Copies a package, leaving out what a build writes.
fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name();
        if name == "target" || name == "dist" || name == "web" {
            continue;
        }
        let path = entry.path();
        if path.is_dir() {
            copy_tree(&path, &to.join(&name));
        } else {
            std::fs::copy(&path, to.join(&name)).unwrap();
        }
    }
}

fn workdir() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("hex-docs-run-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

#[test]
fn every_run_of_the_site_works() {
    runtime();
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let root = workdir();
    // As in the repository: the site reads `../../docs/spec/*.md`.
    let dir = root.join("site/web");
    copy_tree(&repo.join("site/web"), &dir);
    copy_tree(&repo.join("site/aurelle"), &root.join("site/aurelle"));
    copy_tree(&repo.join("docs/spec"), &root.join("docs/spec"));
    let hex = env!("CARGO_BIN_EXE_hex");
    let doc = Command::new(hex)
        .args(["doc", "--json"])
        .current_dir(&dir)
        .output()
        .unwrap();
    assert!(
        doc.status.success(),
        "{}",
        String::from_utf8_lossy(&doc.stderr)
    );
    // As the image of Run has it (D387).
    let package = root.join("htmx.hex");
    std::fs::write(&package, htmx::source()).unwrap();
    let ran = Command::new(hex)
        .env("RUN_HTMX", &package)
        // The machine of Run has no internet, so no package is fetched.
        .env("GIT_ALLOW_PROTOCOL", "none")
        .args(["test", "-v", "-run", "testEveryRunOfTheSite"])
        .env("HEX", hex)
        .env("HEX_RUN_PAGES", "some")
        .current_dir(&dir)
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&ran.stdout);
    let stderr = String::from_utf8_lossy(&ran.stderr);
    assert!(ran.status.success(), "{stdout}\n{stderr}");
    // The variable was read: without it the test returns at once.
    assert!(
        stdout.contains("programs of the pages, 0 failed"),
        "{stdout}"
    );
    let _ = std::fs::remove_dir_all(&root);
}
