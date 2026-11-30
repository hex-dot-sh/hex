//! The documentation site (`docs/site/`, DOC7, DOC8): the package builds with
//! both backends, `docs --build` writes the same files with each (a page for
//! every `##` of the three spec files), a second build changes nothing, and
//! the package's own `hex test` passes.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::Once;

/// Builds `libhex_runtime.a` next to the `hex` binary, where `hex build`
/// looks for it, once for all tests.
fn runtime() {
    static BUILD: Once = Once::new();
    BUILD.call_once(|| {
        let status = Command::new(env!("CARGO"))
            .args(["build", "--quiet", "-p", "hex-runtime"])
            .status()
            .expect("cargo runs");
        assert!(status.success(), "building the runtime failed");
    });
}

/// A fresh directory for one test.
fn workdir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("hex-docs-site-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn text(output: &Output) -> (String, String) {
    (
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

/// Copies a package, leaving out what a build writes.
fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name();
        let path = entry.path();
        if name == "target" || name == "Cargo.lock" || name == "dist" || name == "docs" {
            continue;
        }
        if path.is_dir() {
            copy_tree(&path, &to.join(&name));
        } else {
            std::fs::copy(&path, to.join(&name)).unwrap();
        }
    }
}

/// Every file under `dir` with its text, ordered by path.
fn files_of(dir: &Path) -> Vec<(String, String)> {
    fn walk(dir: &Path, root: &Path, out: &mut Vec<(String, String)>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(&path, root, out);
            } else {
                let name = path
                    .strip_prefix(root)
                    .unwrap()
                    .to_str()
                    .unwrap()
                    .to_string();
                out.push((name, std::fs::read_to_string(&path).unwrap()));
            }
        }
    }
    let mut files = Vec::new();
    walk(dir, dir, &mut files);
    files.sort();
    files
}

/// `hex build` in `dir`, with Cranelift or with LLVM (`--release`), then
/// `docs --build` into `out`; the files it wrote.
fn built_files(dir: &Path, release: bool, out: &str) -> Vec<(String, String)> {
    runtime();
    let _ = std::fs::remove_file(dir.join("docs"));
    let mut build = Command::new(env!("CARGO_BIN_EXE_hex"));
    build.arg("build");
    if release {
        build.arg("--release");
    }
    let built = build.current_dir(dir).output().unwrap();
    assert!(built.status.success(), "{}", text(&built).1);

    let ran = Command::new(dir.join("docs"))
        .args(["--build", "--out-dir", out])
        .env("HEX_LEAK_CHECK", "1")
        .current_dir(dir)
        .output()
        .unwrap();
    let (stdout, stderr) = text(&ran);
    assert_eq!(stderr, "");
    assert_eq!(stdout, format!("wrote {out}/\n"));
    assert!(ran.status.success());
    files_of(&dir.join(out))
}

#[test]
fn docs_site_builds() {
    // DOC7, DOC8: `docs/site` as written. `docs --build` reads the spec
    // files and writes a page for each book and chapter, the pages of the
    // modules and `public/` beside them, the same with Cranelift and with
    // LLVM, and a second build over the first changes nothing.
    // The package sits in `site/` beside a copy of `spec/`, as in the
    // repository, because it reads `../spec/*.md` (DOC8, DOC10).
    let docs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs");
    let root = workdir("site");
    let dir = root.join("site");
    copy_tree(&docs.join("site"), &dir);
    copy_tree(&docs.join("spec"), &root.join("spec"));

    let files = built_files(&dir, false, "www");
    let names: Vec<&str> = files.iter().map(|(name, _)| name.as_str()).collect();
    insta::assert_snapshot!(names.join("\n"));
    for (name, body) in &files {
        if name.ends_with(".html") {
            assert!(
                body.starts_with("<!DOCTYPE html><html lang=\"en\">"),
                "{name}"
            );
        }
    }
    // Every `##` of the spec files has a page (the line scanner knows
    // fences, so a `##` in a code block is not one), and the code of Hex in
    // them is coloured.
    for (file, book) in [
        ("overview.md", "overview"),
        ("reference.md", "reference"),
        ("stdlib.md", "stdlib"),
    ] {
        let chapters = std::fs::read_to_string(root.join("spec").join(file))
            .unwrap()
            .lines()
            .scan(false, |fenced, line| {
                if line.starts_with("```") {
                    *fenced = !*fenced;
                }
                Some((*fenced, line.to_string()))
            })
            .filter(|(fenced, line)| !fenced && line.starts_with("## "))
            .count();
        let pages = names
            .iter()
            .filter(|name| name.starts_with(&format!("{book}/")) && name.ends_with("/index.html"))
            .filter(|name| **name != format!("{book}/index.html"))
            .count();
        assert!(chapters > 5, "{file}: {chapters} chapters");
        assert_eq!(pages, chapters, "{book}: a page for each `##` of {file}");
        assert!(names.contains(&format!("{book}/index.html").as_str()));
    }
    let traits = files
        .iter()
        .find(|(name, _)| name == "reference/8-traits/index.html")
        .map(|(_, body)| body)
        .expect("a page for `## 8. Traits`");
    assert!(traits.contains("<span class=\"tok-keyword\">"), "{traits}");
    let css = std::fs::read_to_string(dir.join("public/style.css")).unwrap();
    assert!(files.contains(&("style.css".to_string(), css)));

    // A second build over the first changes nothing.
    let again = Command::new(dir.join("docs"))
        .args(["--build", "--out-dir", "www"])
        .current_dir(&dir)
        .output()
        .unwrap();
    assert!(again.status.success());
    assert_eq!(files_of(&dir.join("www")), files);

    // The other backend writes the same files.
    #[cfg(feature = "llvm")]
    {
        let release = built_files(&dir, true, "www-release");
        assert_eq!(release, files);
    }

    // The package's own tests pass. Some read `target/doc/doc.json`, so it
    // is written first, and the others read the spec files copied beside the
    // package: the highlighter must keep whole every code block of both.
    let doc = Command::new(env!("CARGO_BIN_EXE_hex"))
        .args(["doc", "--json"])
        .current_dir(&dir)
        .output()
        .unwrap();
    assert!(doc.status.success(), "{}", text(&doc).1);
    let tested = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("test")
        .current_dir(&dir)
        .output()
        .unwrap();
    let (stdout, stderr) = text(&tested);
    assert!(tested.status.success(), "{stdout}{stderr}");
    assert!(stdout.contains(" tests"), "{stdout}");
    assert!(stdout.contains("rescript blocks checked"), "{stdout}");
    assert!(stdout.contains(" hex blocks ("), "{stdout}");
    let _ = std::fs::remove_dir_all(&root);
}
