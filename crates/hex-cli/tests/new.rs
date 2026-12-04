//! `hex new` and `hex init` (D327, T448): the package they make builds,
//! tests and is formatted as it is, and what they refuse says why.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;

struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> TempDir {
        let path = std::env::temp_dir().join(format!("hex-new-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        TempDir(path)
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

/// `hex build` links with the runtime, which cargo builds for the
/// integration tests only on request.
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

/// Runs `hex args` in `dir`: the status, stdout and stderr.
fn hex(dir: &Path, args: &[&str]) -> (i32, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_hex"))
        .args(args)
        .current_dir(dir)
        .output()
        .expect("hex runs");
    (
        output.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

/// Every file under `dir` except what a build writes, as `path: text`.
fn tree(dir: &Path) -> Vec<(String, String)> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<(String, String)>) {
        let mut paths: Vec<PathBuf> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        paths.sort();
        for path in paths {
            let shown = path.strip_prefix(root).unwrap().display().to_string();
            if path.is_dir() {
                if shown != "target" {
                    walk(root, &path, out);
                }
            } else if !shown.contains("target") {
                out.push((shown, std::fs::read_to_string(&path).unwrap_or_default()));
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out
}

fn names(files: &[(String, String)]) -> Vec<&str> {
    files.iter().map(|(name, _)| name.as_str()).collect()
}

/// `hex fmt` has no `--check`, so the files are formatted and compared
/// with what they were.
fn assert_formatted(dir: &Path) {
    let before = tree(dir);
    let (status, stdout, stderr) = hex(dir, &["fmt"]);
    assert_eq!(status, 0, "{stdout}{stderr}");
    assert_eq!(tree(dir), before, "`hex fmt` changed the files");
}

fn assert_tests_pass(dir: &Path, package: &str) {
    let (status, stdout, stderr) = hex(dir, &["test"]);
    assert_eq!(status, 0, "{stdout}{stderr}");
    assert!(
        stdout.starts_with(&format!("ok    {package}  1 test")),
        "{stdout}"
    );
}

#[test]
fn a_new_program_builds_tests_and_is_formatted() {
    runtime();
    let root = TempDir::new("program");
    let (status, stdout, stderr) = hex(root.path(), &["new", "hello"]);
    assert_eq!(status, 0, "{stderr}");
    assert_eq!(
        stdout,
        "Created program package `hello` in `hello/`\n  \
         cd hello && hex build && ./hello\n  cd hello && hex test\n"
    );
    assert_eq!(stderr, "");
    let dir = root.path().join("hello");
    let files = tree(&dir);
    assert_eq!(
        names(&files),
        [
            ".gitignore",
            "hex.toml",
            "src/main.hex",
            "src/main.test.hex"
        ]
    );
    assert_eq!(
        files[1].1,
        "[package]\nname = \"hello\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n"
    );
    assert_eq!(files[0].1, "target/\n/hello\n");
    assert!(files[2].1.contains("pub let main"));

    let (status, stdout, stderr) = hex(&dir, &["build"]);
    assert_eq!(status, 0, "{stdout}{stderr}");
    let ran = Command::new(dir.join("hello")).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "Hello, Hex!\n");
    assert_tests_pass(&dir, "hello");
    assert_formatted(&dir);
}

#[test]
fn a_new_library_tests_and_is_formatted_and_another_package_uses_it() {
    runtime();
    let root = TempDir::new("library");
    let (status, stdout, stderr) = hex(root.path(), &["new", "--lib", "my-lib"]);
    assert_eq!(status, 0, "{stderr}");
    assert_eq!(
        stdout,
        "Created library package `my-lib` in `my-lib/`\n  cd my-lib && hex test\n"
    );
    let lib = root.path().join("my-lib");
    let files = tree(&lib);
    assert_eq!(
        names(&files),
        [
            ".gitignore",
            "hex.toml",
            "src/greeting.hex",
            "src/greeting.test.hex"
        ]
    );
    assert_eq!(files[0].1, "target/\n");
    assert!(!lib.join("src/main.hex").exists());
    assert_tests_pass(&lib, "my-lib");
    assert_formatted(&lib);

    // A program of another package builds against it, under its name.
    let (status, _, stderr) = hex(root.path(), &["new", "app"]);
    assert_eq!(status, 0, "{stderr}");
    let app = root.path().join("app");
    let manifest = std::fs::read_to_string(app.join("hex.toml")).unwrap();
    std::fs::write(
        app.join("hex.toml"),
        format!("{manifest}\n[dependencies]\nmy-lib = {{ path = \"../my-lib\" }}\n"),
    )
    .unwrap();
    std::fs::write(
        app.join("src/main.hex"),
        "pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
         Console.log(MyLib.Greeting.greeting(\"lib\"))\n  Ok()\n}\n",
    )
    .unwrap();
    std::fs::remove_file(app.join("src/main.test.hex")).unwrap();
    let (status, stdout, stderr) = hex(&app, &["build"]);
    assert_eq!(status, 0, "{stdout}{stderr}");
    let ran = Command::new(app.join("app")).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "Hello, lib!\n");
}

#[test]
fn init_makes_a_package_of_the_folder_it_runs_in() {
    runtime();
    let root = TempDir::new("init");
    let dir = root.path().join("my_tool");
    std::fs::create_dir(&dir).unwrap();
    let (status, stdout, stderr) = hex(&dir, &["init"]);
    assert_eq!(status, 0, "{stderr}");
    assert_eq!(
        stdout,
        "Created program package `my_tool`\n  hex build && ./my_tool\n  hex test\n"
    );
    let files = tree(&dir);
    assert_eq!(
        names(&files),
        [
            ".gitignore",
            "hex.toml",
            "src/main.hex",
            "src/main.test.hex"
        ]
    );
    assert!(files[1].1.contains("name = \"my_tool\""));
    let (status, stdout, stderr) = hex(&dir, &["build"]);
    assert_eq!(status, 0, "{stdout}{stderr}");
    assert_tests_pass(&dir, "my_tool");
    assert_formatted(&dir);

    // `--lib` and `--name`: a folder whose name is not a package's.
    let odd = root.path().join("My Lib");
    std::fs::create_dir(&odd).unwrap();
    let (status, stdout, stderr) = hex(&odd, &["init", "--lib", "--name", "my-lib"]);
    assert_eq!(status, 0, "{stderr}");
    assert_eq!(stdout, "Created library package `my-lib`\n  hex test\n");
    assert!(!odd.join("src/main.hex").exists());
    assert_tests_pass(&odd, "my-lib");
    assert_formatted(&odd);
}

#[test]
fn init_leaves_a_gitignore_that_is_there() {
    let root = TempDir::new("gitignore");
    std::fs::write(root.path().join(".gitignore"), "mine\n").unwrap();
    let (status, _, stderr) = hex(root.path(), &["init", "--name", "kept"]);
    assert_eq!(status, 0, "{stderr}");
    assert_eq!(
        std::fs::read_to_string(root.path().join(".gitignore")).unwrap(),
        "mine\n"
    );
    assert!(root.path().join("hex.toml").is_file());
}

/// What a command printed to stderr, with its status.
fn failure(dir: &Path, args: &[&str], status: i32) -> String {
    let (code, stdout, stderr) = hex(dir, args);
    assert_eq!(code, status, "{args:?}\n{stdout}{stderr}");
    assert_eq!(stdout, "", "{args:?}");
    format!("$ hex {}\n{stderr}", args.join(" "))
}

#[test]
fn what_hex_new_and_init_refuse() {
    let root = TempDir::new("refuse");
    let dir = root.path();
    let mut shown = String::new();
    let mut add = |text: String| {
        shown.push_str(&text);
        shown.push('\n');
    };

    // Names that are not a package's.
    for name in ["my app", "_x", "a/b", "src", "target", ""] {
        add(failure(dir, &["new", name], 1));
    }
    assert!(!dir.join("my app").exists(), "no folder for a bad name");

    // A folder that is there, empty or not.
    std::fs::create_dir(dir.join("taken")).unwrap();
    add(failure(dir, &["new", "taken"], 1));
    std::fs::write(dir.join("file"), "x").unwrap();
    add(failure(dir, &["new", "file"], 1));
    assert_eq!(tree(&dir.join("taken")), []);

    // `hex init` where there is a package already, or a file in its way.
    let package = dir.join("package");
    std::fs::create_dir(&package).unwrap();
    assert_eq!(hex(&package, &["init"]).0, 0);
    add(failure(&package, &["init"], 1));
    let program = dir.join("program");
    std::fs::create_dir_all(program.join("src")).unwrap();
    std::fs::write(program.join("src/main.hex"), "// mine\n").unwrap();
    add(failure(&program, &["init"], 1));
    assert_eq!(names(&tree(&program)), ["src/main.hex"], "nothing written");
    let spaced = dir.join("spaced out");
    std::fs::create_dir(&spaced).unwrap();
    add(failure(&spaced, &["init"], 1));
    add(failure(&spaced, &["init", "--name", "src"], 1));
    assert_eq!(tree(&spaced), []);

    insta::assert_snapshot!(shown);
}

#[test]
fn command_line_errors_of_new_and_init() {
    let root = TempDir::new("usage");
    let dir = root.path();
    let mut shown = String::new();
    for args in [
        vec!["new"],
        vec!["new", "a", "b"],
        vec!["new", "--bogus", "a"],
        vec!["new", "--name", "a"],
        vec!["init", "extra"],
        vec!["init", "--name"],
        vec!["init", "--bogus"],
    ] {
        shown.push_str(&failure(dir, &args, 2));
        shown.push('\n');
    }
    assert_eq!(tree(dir), []);
    insta::assert_snapshot!(shown);
}

#[test]
fn help_for_new_and_init() {
    let dir = TempDir::new("help");
    let mut shown = String::new();
    for args in [
        vec!["help", "new"],
        vec!["new", "--help"],
        vec!["help", "init"],
        vec!["init", "-h"],
    ] {
        let (status, stdout, stderr) = hex(dir.path(), &args);
        assert_eq!(status, 0, "{args:?}: {stderr}");
        assert_eq!(stderr, "");
        shown.push_str(&format!("$ hex {}\n{stdout}\n", args.join(" ")));
    }
    // `hex help` lists both.
    let (_, stdout, _) = hex(dir.path(), &["help"]);
    assert!(stdout.contains("hex new [--lib] <name>"), "{stdout}");
    assert!(
        stdout.contains("hex init [--lib] [--name <name>]"),
        "{stdout}"
    );
    insta::assert_snapshot!(shown);
}
