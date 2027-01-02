//! Packages: `hex.toml`, `hex build` and `hex dev` with no file (T57, D45).

use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Once;
use std::time::{Duration, Instant};

struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> TempDir {
        let path = std::env::temp_dir().join(format!("hex-pkg-{}-{name}", std::process::id()));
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

fn program(body: &str) -> String {
    format!(
        "pub let main = (_args: array<string>): result<unit, Error.t> => {{\n{body}\n  Ok()\n}}\n"
    )
}

/// Whether `hex build` in `app` builds, and what it says.
fn try_build(app: &Path) -> (bool, String) {
    let built = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("build")
        .current_dir(app)
        .env_remove("CARGO_TARGET_DIR")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&built.stderr).into_owned();
    (built.status.success(), stderr)
}

/// `hex build` with no file. The manifest is the only input, so this does
/// not compile a program.
fn manifest_output(name: &str, toml: &str) -> (i32, String) {
    let dir = TempDir::new(name);
    std::fs::write(dir.path().join("hex.toml"), toml).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("build")
        .current_dir(dir.path())
        .output()
        .expect("hex runs");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(
        stdout.is_empty(),
        "status {:?}\nstdout:\n{stdout}\nstderr:\n{stderr}",
        output.status.code()
    );
    (output.status.code().unwrap_or(-1), stderr)
}

fn manifest_error(name: &str, toml: &str) -> String {
    let (status, stderr) = manifest_output(name, toml);
    assert_eq!(status, 1, "{stderr}");
    stderr
}

#[test]
fn valid_manifests_name_the_package() {
    let missing = |name: &str, package: &str, toml: &str| {
        assert_eq!(
            manifest_error(name, toml),
            format!(
                "hex: package `{package}` has no `src/main.hex`; add it, with `pub let main`\n"
            )
        );
    };
    missing(
        "demo",
        "demo",
        "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n",
    );
    missing(
        "myapp",
        "myapp",
        "# comment\n\n[package]\nhex = \"0.1\" # edition\n\nversion = \"0.1.0\"\nname = \"myapp\"\n",
    );
    missing(
        "spaced",
        "spaced",
        "[ package ]\n  name   =   \"spaced\"\n  version=\"0.1.0\"\n  hex = \"0.1\"\n",
    );
    missing(
        "crlf",
        "crlf",
        "[package]\r\nname = \"crlf\"\r\nversion = \"0.1.0\"\r\nhex = \"0.1\"\r\n",
    );
    missing(
        "quoted",
        "quoted",
        "[package]\n\"name\" = \"quoted\"\n\"version\" = \"0.1.0\"\n\"hex\" = \"0.1\"\n",
    );
    let todo = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/todo-api/hex.toml"),
    )
    .unwrap();
    missing("todo", "todo-api", &todo);
}

#[test]
fn build_section_sets_tzdata_and_the_console() {
    // T165 (D107), D403: `[build] tzdata` and `windows-console` are `true`
    // or `false`; a wrong value, a field `[build]` does not have, or the
    // key in `[package]` is an error that says what to write.
    let head = "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n";
    for build in [
        "[build]\ntzdata = true # copy\n",
        "[build]\r\ntzdata = false\r\n",
        "[build]\nwindows-console = false\ntzdata = true\n",
        "[build]\n",
    ] {
        assert_eq!(
            manifest_error("build-ok", &format!("{head}\n{build}")),
            "hex: package `demo` has no `src/main.hex`; add it, with `pub let main`\n"
        );
    }
    let mut errors = String::new();
    for (name, toml) in [
        (
            "e-build-string",
            format!("{head}\n[build]\ntzdata = \"true\"\n"),
        ),
        ("e-build-word", format!("{head}\n[build]\ntzdata = yes\n")),
        ("e-build-empty", format!("{head}\n[build]\ntzdata =\n")),
        ("e-build-field", format!("{head}\n[build]\nstrip = true\n")),
        (
            "e-build-twice",
            format!("{head}\n[build]\ntzdata = true\ntzdata = false\n"),
        ),
        (
            "e-build-dup",
            format!("{head}\n[build]\ntzdata = true\n\n[build]\n"),
        ),
        (
            "e-build-table",
            format!("{head}\n[build.release]\ntzdata = true\n"),
        ),
        ("e-build-package", format!("{head}tzdata = true\n")),
        (
            "e-build-console-string",
            format!("{head}\n[build]\nwindows-console = \"no\"\n"),
        ),
        (
            "e-build-console-twice",
            format!("{head}\n[build]\nwindows-console = false\nwindows-console = false\n"),
        ),
        (
            "e-build-console-package",
            format!("{head}windows-console = false\n"),
        ),
    ] {
        errors.push_str(&format!("# {name}\n{}\n", manifest_error(name, &toml)));
    }
    insta::assert_snapshot!(errors);
}

#[test]
fn unknown_language_version() {
    insta::assert_snapshot!(manifest_error(
        "e-version",
        "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nhex = \"0.2\"\n"
    ));
}

#[test]
fn version_dependencies_need_a_registry() {
    insta::assert_snapshot!(manifest_error(
        "e-deps",
        "[package]\n\
         name = \"myapp\"\n\
         version = \"0.1.0\"\n\
         hex = \"0.1\"\n\
         \n\
         [dependencies]\n\
         \"acme/postgres\" = \"2.3\"\n"
    ));
}

#[test]
fn the_hex_scope_is_closed_in_dependencies() {
    // A built-in module is no dependency, as a version, a path or under
    // another name; the line is refused before any registry is asked.
    insta::assert_snapshot!(
        "hex_scope_built_in",
        manifest_error(
            "e-hex-scope",
            "[package]\n\
             name = \"myapp\"\n\
             version = \"0.1.0\"\n\
             hex = \"0.1\"\n\
             \n\
             [dependencies]\n\
             \"hex/postgres\" = \"2.3\"\n\
             \"hex/http\" = { path = \"../http\", as = \"Web\" }\n\
             \n\
             [registry]\n\
             path = \"reg\"\n"
        )
    );
    // No built-in module: one that is close, none that is, a core module,
    // and the scope written in another case.
    insta::assert_snapshot!(
        "hex_scope_not_built_in",
        manifest_error(
            "e-hex-scope-2",
            "[package]\n\
             name = \"myapp\"\n\
             version = \"0.1.0\"\n\
             hex = \"0.1\"\n\
             \n\
             [dependencies]\n\
             \"hex/mysql\" = \"1.0\"\n\
             \"hex/htpp\" = \"1.0\"\n\
             \"hex/array\" = \"1.0\"\n\
             \"Hex/redis-client\" = { version = \"1.0\", as = \"Redis\" }\n"
        )
    );
}

#[test]
fn native_needs_a_crate_directory() {
    insta::assert_snapshot!(manifest_error(
        "e-native",
        "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n\n[native]\n"
    ));
}

#[test]
fn sql_and_db_sections_are_errors() {
    // The database is chosen in code: `[sql]` and `[db]` are not read,
    // whatever is in them, and each is one error.
    insta::assert_snapshot!(
        "sql_section",
        manifest_error(
            "e-sql",
            "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n\n\
             [sql]\nschemes = [\"postgres\", \"postgresql\"]\ndrivers = \"x\"\n"
        )
    );
    insta::assert_snapshot!(
        "db_section",
        manifest_error(
            "e-db",
            "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n\n\
             [db]\ndialects = [\"postgres\"]\n\n[db.dev]\nurl = \"sqlite:dev.db\"\n"
        )
    );
}

#[test]
fn dependencies_table_is_rejected_too() {
    insta::assert_snapshot!(manifest_error(
        "e-deps-table",
        "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n\n[dependencies.foo]\n"
    ));
}

#[test]
fn empty_manifest_has_no_package_section() {
    insta::assert_snapshot!(manifest_error("e-empty", ""));
}

#[test]
fn package_needs_name_version_and_hex() {
    insta::assert_snapshot!(manifest_error("e-missing", "[package]\n"));
    insta::assert_snapshot!(manifest_error(
        "e-missing-hex",
        "[package]\nname = \"demo\"\nversion = \"0.1.0\"\n"
    ));
}

#[test]
fn unknown_section_and_field() {
    insta::assert_snapshot!(manifest_error(
        "e-tools",
        "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n\n[tools]\nfmt = \"on\"\n"
    ));
    insta::assert_snapshot!(manifest_error(
        "e-authors",
        "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nhex = \"0.1\"\nauthors = \"hex\"\n"
    ));
}

#[test]
fn duplicate_field_and_section() {
    insta::assert_snapshot!(manifest_error(
        "e-dup-field",
        "[package]\nname = \"demo\"\nname = \"other\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n"
    ));
    insta::assert_snapshot!(manifest_error(
        "e-dup-section",
        "[package]\n\
         name = \"demo\"\n\
         version = \"0.1.0\"\n\
         hex = \"0.1\"\n\
         \n\
         [package]\n\
         name = \"other\"\n\
         version = \"0.1.0\"\n\
         hex = \"0.1\"\n"
    ));
}

#[test]
fn package_name_must_be_a_file_name() {
    insta::assert_snapshot!(manifest_error(
        "e-name",
        "[package]\nname = \"a/b\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n"
    ));
    insta::assert_snapshot!(manifest_error(
        "e-name-empty",
        "[package]\nname = \"\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n"
    ));
}

#[test]
fn values_are_strings() {
    insta::assert_snapshot!(manifest_error(
        "e-unquoted",
        "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nhex = 0.1\n"
    ));
    insta::assert_snapshot!(manifest_error(
        "e-unclosed",
        "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nhex = \"0.1\n"
    ));
    insta::assert_snapshot!(manifest_error(
        "e-escape",
        "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nhex = \"\\u{0.1}\"\n"
    ));
}

#[test]
fn field_before_the_package_section() {
    insta::assert_snapshot!(manifest_error(
        "e-before",
        "name = \"demo\"\n\n[package]\nversion = \"0.1.0\"\nhex = \"0.1\"\n"
    ));
}

#[test]
fn every_problem_is_reported() {
    insta::assert_snapshot!(manifest_error(
        "e-all",
        "[package]\n\
         name = \"a/b\"\n\
         version = \"\"\n\
         hex = \"9\"\n\
         \n\
         [dependencies]\n\
         \"acme/postgres\" = \"2.3\"\n\
         \n\
         [native]\n\
         extra = \"no\"\n"
    ));
}

#[test]
fn package_builds_from_src_and_a_file_argument_stays_a_file() {
    runtime();
    let dir = TempDir::new("build");
    std::fs::create_dir(dir.path().join("src")).unwrap();
    std::fs::write(
        dir.path().join("hex.toml"),
        "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n",
    )
    .unwrap();
    // A module at the package root must not win over `src/`.
    std::fs::write(
        dir.path().join("greet.hex"),
        "pub let hi = \"from the package root\"\n",
    )
    .unwrap();
    std::fs::write(
        dir.path().join("src/greet.hex"),
        "pub let hi = \"from src\"\n",
    )
    .unwrap();
    std::fs::write(
        dir.path().join("src/main.hex"),
        program("  Console.log(Greet.hi)"),
    )
    .unwrap();
    std::fs::write(
        dir.path().join("app.hex"),
        program("  Console.log(\"from the file\")"),
    )
    .unwrap();

    let built = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("build")
        .current_dir(dir.path())
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&built.stderr);
    assert!(built.status.success(), "{stderr}");
    assert!(
        dir.path().join("demo").is_file(),
        "binary is named after the package"
    );
    assert!(!dir.path().join("main").exists());
    let ran = Command::new(dir.path().join("demo"))
        .env("HEX_LEAK_CHECK", "1")
        .output()
        .unwrap();
    assert!(
        ran.status.success(),
        "{}",
        String::from_utf8_lossy(&ran.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "from src\n");

    let built = Command::new(env!("CARGO_BIN_EXE_hex"))
        .args(["build", "app.hex"])
        .current_dir(dir.path())
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&built.stderr);
    assert!(built.status.success(), "{stderr}");
    let ran = Command::new(dir.path().join("app"))
        .env("HEX_LEAK_CHECK", "1")
        .output()
        .unwrap();
    assert!(
        ran.status.success(),
        "{}",
        String::from_utf8_lossy(&ran.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "from the file\n");
}

#[test]
fn a_file_argument_sees_only_the_files_beside_it() {
    // A file built on its own has no `src/` to list, and it may be in any
    // folder, a home folder too: its modules are the files beside it, and
    // the folders below are not read. So what is in them cannot break
    // the build: a second `Greet`, and a file that does not parse.
    runtime();
    let dir = TempDir::new("beside");
    for folder in ["old/older", "web", ".git"] {
        std::fs::create_dir_all(dir.path().join(folder)).unwrap();
    }
    let write = |file: &str, text: &str| std::fs::write(dir.path().join(file), text).unwrap();
    write("Greet.hex", "pub let hi = \"from beside\"\n");
    write("old/Greet.hex", "pub let hi = 1\n");
    write("old/older/greet.hex", "pub let = (\n");
    write("old/Broken.hex", "let\n");
    write(".git/Greet.hex", "let\n");
    write("web/Page.hex", "pub let title = \"Home\"\n");
    write("app.hex", &program("  Console.log(Greet.hi)"));
    let build = |file: &str| {
        Command::new(env!("CARGO_BIN_EXE_hex"))
            .args(["build", file])
            .current_dir(dir.path())
            .output()
            .unwrap()
    };
    let built = build("app.hex");
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let ran = Command::new(dir.path().join("app")).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "from beside\n");

    // A module in a folder below is not found, and the error says why.
    write("site.hex", &program("  Console.log(Page.title)"));
    let missing = build("site.hex");
    assert_eq!(missing.status.code(), Some(1));
    insta::assert_snapshot!(String::from_utf8_lossy(&missing.stderr));

    // The same files as a package: `src/` is read with its folders.
    std::fs::create_dir_all(dir.path().join("pkg/src/web")).unwrap();
    write("pkg/hex.toml", &manifest("pkg"));
    write("pkg/src/web/Page.hex", "pub let title = \"Home\"\n");
    write("pkg/src/main.hex", &program("  Console.log(Page.title)"));
    let built = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("build")
        .current_dir(dir.path().join("pkg"))
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let ran = Command::new(dir.path().join("pkg/pkg")).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "Home\n");
    // So it is when a file of that `src/` is given by name, from the
    // package's folder or from the file's own.
    for (file, from) in [("src/main.hex", "pkg"), ("main.hex", "pkg/src")] {
        let named = Command::new(env!("CARGO_BIN_EXE_hex"))
            .args(["build", file])
            .current_dir(dir.path().join(from))
            .output()
            .unwrap();
        assert!(
            named.status.success(),
            "{file} in {from}: {}",
            String::from_utf8_lossy(&named.stderr)
        );
    }
    // A file beside the `hex.toml` is in no package: it is not in `src/`.
    write("pkg/site.hex", &program("  Console.log(Page.title)"));
    let beside = Command::new(env!("CARGO_BIN_EXE_hex"))
        .args(["build", "site.hex"])
        .current_dir(dir.path().join("pkg"))
        .output()
        .unwrap();
    assert_eq!(beside.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&beside.stderr);
    assert!(
        stderr.contains("`src/web/Page.hex` is in a folder below"),
        "{stderr}"
    );
}

#[test]
fn binary_name_taken_by_a_directory() {
    // A package called `src` would write its binary over `src/` (T59a).
    runtime();
    let dir = TempDir::new("collide");
    std::fs::create_dir(dir.path().join("src")).unwrap();
    std::fs::write(
        dir.path().join("hex.toml"),
        "[package]\nname = \"src\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n",
    )
    .unwrap();
    std::fs::write(dir.path().join("src/main.hex"), program("")).unwrap();
    let built = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("build")
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert_eq!(built.status.code(), Some(1));
    assert_eq!(
        String::from_utf8_lossy(&built.stderr),
        "hex: cannot write the binary `src`: a directory has that name; \
         rename the package in `hex.toml`\n"
    );

    std::fs::create_dir(dir.path().join("tool")).unwrap();
    std::fs::write(dir.path().join("tool.hex"), program("")).unwrap();
    let built = Command::new(env!("CARGO_BIN_EXE_hex"))
        .args(["build", "tool.hex"])
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert_eq!(built.status.code(), Some(1));
    assert_eq!(
        String::from_utf8_lossy(&built.stderr),
        "hex: cannot write the binary `tool`: a directory has that name; rename `tool.hex`\n"
    );
}

#[test]
fn file_argument_ignores_a_broken_manifest() {
    runtime();
    let dir = TempDir::new("file-wins");
    std::fs::write(
        dir.path().join("hex.toml"),
        "[dependencies]\n\"acme/postgres\" = \"2.3\"\n",
    )
    .unwrap();
    std::fs::write(
        dir.path().join("app.hex"),
        program("  Console.log(\"file wins\")"),
    )
    .unwrap();
    let built = Command::new(env!("CARGO_BIN_EXE_hex"))
        .args(["build", "app.hex"])
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let ran = Command::new(dir.path().join("app"))
        .env("HEX_LEAK_CHECK", "1")
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "file wins\n");
    assert!(
        ran.status.success(),
        "{}",
        String::from_utf8_lossy(&ran.stderr)
    );
}

struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn lines(read: impl std::io::Read + Send + 'static) -> Receiver<String> {
    let (send, receive) = channel();
    std::thread::spawn(move || {
        for line in BufReader::new(read).lines() {
            let Ok(line) = line else { return };
            if send.send(line).is_err() {
                return;
            }
        }
    });
    receive
}

fn wait_for(lines: &Receiver<String>, text: &str) -> Vec<String> {
    let deadline = Instant::now() + Duration::from_secs(60);
    let mut seen = Vec::new();
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        match lines.recv_timeout(left) {
            Ok(line) if line.contains(text) => return seen,
            Ok(line) => seen.push(line),
            Err(_) => panic!("no line with {text:?} in time; saw {seen:#?}"),
        }
    }
}

fn assert_quiet(lines: &Receiver<String>, text: &str) {
    let deadline = Instant::now() + Duration::from_millis(1500);
    let mut seen = Vec::new();
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return;
        }
        match lines.recv_timeout(left) {
            Ok(line) if line.contains(text) => panic!("unexpected {line:?}; earlier {seen:#?}"),
            Ok(line) => seen.push(line),
            Err(_) => return,
        }
    }
}

fn dev_program(message: &str) -> String {
    format!(
        "pub let main = (args: array<string>): result<unit, Error.t> => {{\n  \
         Console.log(`{message} ${{args}}`)\n  Ok()\n}}\n"
    )
}

#[test]
fn dev_runs_a_package_and_watches_src() {
    runtime();
    let dir = TempDir::new("dev");
    let src = dir.path().join("src");
    std::fs::create_dir(&src).unwrap();
    std::fs::write(
        dir.path().join("hex.toml"),
        "[package]\nname = \"watch\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n",
    )
    .unwrap();
    let main = src.join("main.hex");
    std::fs::write(&main, dev_program("first")).unwrap();

    let mut child = Command::new(env!("CARGO_BIN_EXE_hex"))
        .args(["dev", "--", "--port", "9"])
        .current_dir(dir.path())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("hex runs");
    let stdout = lines(child.stdout.take().unwrap());
    let stderr = lines(child.stderr.take().unwrap());
    let _running = Running(child);

    wait_for(&stdout, r#"first ["--port", "9"]"#);
    let startup = wait_for(&stderr, "exited with status 0");
    assert!(
        startup
            .iter()
            .any(|line| line.contains("watching") && line.contains("/src")),
        "{startup:#?}"
    );

    // A file outside `src/` is not part of the program.
    std::fs::write(dir.path().join("extra.hex"), "let unused = 1\n").unwrap();
    assert_quiet(&stderr, "change detected");

    std::fs::write(&main, dev_program("second, longer")).unwrap();
    wait_for(&stderr, "change detected");
    wait_for(&stdout, r#"second, longer ["--port", "9"]"#);
    assert!(!dir.path().join("watch").exists());
}

fn manifest(name: &str) -> String {
    format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n")
}

fn write_pkg(dir: &Path, name: &str, extra: &str, files: &[(&str, &str)]) {
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("hex.toml"), format!("{}{extra}", manifest(name))).unwrap();
    for (file, text) in files {
        let path = dir.join(file);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(path, text).unwrap();
    }
}

#[test]
fn path_dependencies_are_modules() {
    // T103: two path dependencies, one of which depends on the other.
    // Only `pub` items cross a package. `pub(package)` stays inside it.
    runtime();
    let root = TempDir::new("deps");
    let app = root.path().join("app");
    let left = root.path().join("left");
    let right = root.path().join("right");
    write_pkg(
        &right,
        "right",
        "",
        &[
            (
                "src/answer.hex",
                "pub let answer = (): string => \"right\"\n\
             let secret = 1\n\
             pub(package) let inside = (): string => \"inside\"\n",
            ),
            (
                "src/more.hex",
                "pub let via = (): string => Answer.inside()\n",
            ),
        ],
    );
    write_pkg(
        &left,
        "left",
        "\n[dependencies]\nright = { path = \"../right\" }\n",
        &[(
            "src/greet.hex",
            "pub let greet = (): string => `left ${Right.Answer.answer()}`\n",
        )],
    );
    write_pkg(
        &app,
        "app",
        "\n[dependencies]\nleft = { path = \"../left\" }\nright = { path = \"../right\" }\n",
        &[
            (
                "src/main.hex",
                "pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
                 Console.log(Left.Greet.greet())\n  \
                 Console.log(Right.Answer.answer())\n  \
                 Console.log(Right.More.via())\n  \
                 Ok()\n}\n",
            ),
            (
                "src/check.test.hex",
                "let testAnswer = (): result<unit, Error.t> => {\n  \
                 Test.equal(Right.Answer.answer(), \"right\")\n  \
                 Ok()\n}\n",
            ),
        ],
    );
    let built = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("build")
        .current_dir(&app)
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let ran = Command::new(app.join("app"))
        .env("HEX_LEAK_CHECK", "1")
        .output()
        .unwrap();
    assert!(
        ran.status.success(),
        "{}",
        String::from_utf8_lossy(&ran.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        "left right\nright\ninside\n"
    );

    let tested = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("test")
        .current_dir(&app)
        .output()
        .unwrap();
    assert!(
        tested.status.success(),
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&tested.stdout),
        String::from_utf8_lossy(&tested.stderr)
    );

    std::fs::write(
        app.join("src/main.hex"),
        "pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
         Console.log(Right.Answer.secret)\n  \
         Console.log(Right.Answer.inside())\n  \
         Ok()\n}\n",
    )
    .unwrap();
    let hidden = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("build")
        .current_dir(&app)
        .output()
        .unwrap();
    assert_eq!(hidden.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&hidden.stderr);
    assert!(
        stderr.contains("private") && stderr.contains("`pub(package)`"),
        "{stderr}"
    );
}

#[test]
fn a_derive_of_a_dependency() {
    // T406 (D329, D151): a `pub derive` of a path dependency is named
    // through the package, by its trait or by its module; one that is not
    // `pub`, or only `pub(package)`, cannot be asked for from another
    // package.
    runtime();
    let root = TempDir::new("derive-dep");
    let app = root.path().join("app");
    let codec = root.path().join("codec");
    write_pkg(
        &codec,
        "codec",
        "",
        &[
            (
                "src/encode.hex",
                "pub trait Encode = {\n  let encode: self => string\n}\n\
                 pub derive Encode for record where 'field: Show = {\n  \
                 let encode = _ => \"record\"\n}\n",
            ),
            (
                "src/hide.hex",
                "pub trait Hide = {\n  let hide: self => string\n}\n\
                 derive Hide for record = {\n  let hide = _ => \"***\"\n}\n",
            ),
            (
                "src/inside.hex",
                "pub trait Inside = {\n  let inside: self => string\n}\n\
                 pub(package) derive Inside for record = {\n  let inside = _ => \"\"\n}\n",
            ),
        ],
    );
    let main = |derives: &str| {
        format!(
            "@deriving({derives})\ntype user = {{id: int}}\n\
             pub let main = (_args: array<string>): result<unit, Error.t> => {{\n  \
             Console.log({{id: 1}}.id)\n  Ok()\n}}\n"
        )
    };
    write_pkg(
        &app,
        "app",
        "\n[dependencies]\ncodec = { path = \"../codec\" }\n",
        &[("src/main.hex", &main("Codec.Encode.Encode"))],
    );
    let (status, stdout, stderr) = build_and_run(&app, "app", &[]);
    assert_eq!((status, stdout.as_str()), (Some(0), "1\n"), "{stderr}");
    // By the module, which declares one derive.
    std::fs::write(app.join("src/main.hex"), main("Codec.Encode")).unwrap();
    let (status, stderr) = build_in(&app);
    assert_eq!(status, Some(0), "{stderr}");

    std::fs::write(
        app.join("src/main.hex"),
        main("Codec.Hide, Codec.Inside.Inside"),
    )
    .unwrap();
    let (status, stderr) = build_in(&app);
    assert_eq!(status, Some(1), "{stderr}");
    assert!(
        stderr.contains("the derive `Codec.Hide` is private to")
            && stderr.contains("its derive is not `pub`")
            && stderr.contains("the derive `Codec.Inside.Inside` is private to")
            && stderr.contains("its derive is `pub(package)`"),
        "{stderr}"
    );
}

/// A package `codec` with a `pub` derive that reads an attribute, and an
/// `opaque` type without `Encode` (T412).
const CODEC_ENCODE: &str = "pub trait Encode = { let encode: self => string }\n\
impl Encode for int = { let encode = n => Int.toString(n) }\n\
impl Encode for string = { let encode = s => s }\n\
\n\
pub derive Encode for record where 'field: Encode = {\n  \
  /** The name written in place of the field's. */\n  \
  @attribute(Field)\n  \
  let rename: string => string = name => name\n\
\n  \
  let encode = value =>\n    \
    Fields.fold(value, \"\", (text, f) => {\n      \
      let name = f.attrs.rename->Option.getOr(f.name)\n      \
      `${text}${name}=${Encode.encode(f.value)};`\n    \
    })\n\
}\n\
\n\
pub derive Encode for variant = {\n  \
  let encode = value => Constructors.match(value, c => c.name)\n\
}\n";

const CODEC_SECRET: &str = "pub opaque type t = {raw: string}\n\
pub let make = (raw: string): t => {raw: raw}\n";

/// A program of `app` whose types ask for `derive` (`Codec.Encode`, or the
/// name the dependency is given), one of them `opaque`.
fn derive_app(derive: &str) -> [(&'static str, String); 2] {
    [
        (
            "src/token.hex",
            format!(
                "@deriving({derive})\npub opaque type t = {{id: int, @rename(\"key\") raw: string}}\n\
                 pub let make = (raw: string): t => {{id: 7, raw}}\n"
            ),
        ),
        (
            "src/main.hex",
            format!(
                "@deriving({derive})\ntype color = Red | Green\n\
                 pub let main = (_args: array<string>): result<unit, Error.t> => {{\n  \
                 Console.log({derive}.encode(Token.make(\"s3\")))\n  \
                 Console.log({derive}.encode(Green))\n  Ok()\n}}\n"
            ),
        ),
    ]
}

#[test]
fn derives_of_other_packages() {
    // T412 (D329): a `pub` derive of another package, by path, from a
    // registry after `hex publish`, by another name (`as`), and from a
    // member of the same workspace, reads the fields of an `opaque` type
    // whose module asks for it, with the attributes written there.
    runtime();
    let root = TempDir::new("derive-pkg");
    let codec = root.path().join("codec");
    write_pkg(
        &codec,
        "codec",
        "",
        &[
            ("src/encode.hex", CODEC_ENCODE),
            ("src/secret.hex", CODEC_SECRET),
        ],
    );
    let expected = "id=7;key=s3;\nGreen\n";
    let app = root.path().join("app");
    let files = derive_app("Codec.Encode.Encode");
    let files: Vec<(&str, &str)> = files.iter().map(|(f, t)| (*f, t.as_str())).collect();
    write_pkg(
        &app,
        "app",
        "\n[dependencies]\ncodec = { path = \"../codec\" }\n",
        &files,
    );
    let (status, stdout, stderr) = build_and_run(&app, "app", &[]);
    assert_eq!((status, stdout.as_str()), (Some(0), expected), "{stderr}");

    // By another name.
    let renamed = root.path().join("renamed");
    let files = derive_app("C.Encode.Encode");
    let files: Vec<(&str, &str)> = files.iter().map(|(f, t)| (*f, t.as_str())).collect();
    write_pkg(
        &renamed,
        "renamed",
        "\n[dependencies]\ncodec = { path = \"../codec\", as = \"C\" }\n",
        &files,
    );
    let (status, stdout, stderr) = build_and_run(&renamed, "renamed", &[]);
    assert_eq!((status, stdout.as_str()), (Some(0), expected), "{stderr}");

    // From a registry: `hex publish` carries the derive like any item.
    let registry = root.path().join("registry");
    let cache = root.path().join("cache");
    let published = Command::new(env!("CARGO_BIN_EXE_hex"))
        .args([
            "publish",
            "--registry",
            registry.to_str().unwrap(),
            "--name",
            "test/codec",
        ])
        .current_dir(&codec)
        .env("HEX_CACHE", &cache)
        .output()
        .unwrap();
    assert!(
        published.status.success(),
        "{}",
        String::from_utf8_lossy(&published.stderr)
    );
    let remote = root.path().join("remote");
    let files = derive_app("Codec.Encode.Encode");
    let files: Vec<(&str, &str)> = files.iter().map(|(f, t)| (*f, t.as_str())).collect();
    write_pkg(
        &remote,
        "remote",
        &format!(
            "\n[registry]\npath = \"{}\"\n\n[dependencies]\n\"test/codec\" = \"0.1\"\n",
            registry.display()
        ),
        &files,
    );
    let built = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("build")
        .current_dir(&remote)
        .env("HEX_CACHE", &cache)
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let ran = Command::new(remote.join("remote")).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&ran.stdout), expected);

    // A member of a workspace, from another member.
    let work = root.path().join("work");
    std::fs::create_dir_all(&work).unwrap();
    std::fs::write(
        work.join("hex.toml"),
        "[workspace]\nmembers = [\"codec\", \"app\"]\n",
    )
    .unwrap();
    write_pkg(
        &work.join("codec"),
        "codec",
        "",
        &[
            ("src/encode.hex", CODEC_ENCODE),
            ("src/secret.hex", CODEC_SECRET),
        ],
    );
    let files = derive_app("Codec.Encode.Encode");
    let files: Vec<(&str, &str)> = files.iter().map(|(f, t)| (*f, t.as_str())).collect();
    write_pkg(
        &work.join("app"),
        "app",
        "\n[dependencies]\ncodec = { path = \"../codec\" }\n",
        &files,
    );
    let (status, stdout, stderr) = build_and_run(&work.join("app"), "app", &[]);
    assert_eq!((status, stdout.as_str()), (Some(0), expected), "{stderr}");
}

#[test]
fn a_derive_of_another_package_on_its_opaque_type() {
    // T412: a field whose type is an `opaque` type of another package,
    // which has no `impl` of the derive's trait, is an error at the
    // field. Its package is not this one, so the help does not ask for
    // `@deriving` on it.
    runtime();
    let root = TempDir::new("derive-opaque");
    let codec = root.path().join("codec");
    write_pkg(
        &codec,
        "codec",
        "",
        &[
            ("src/encode.hex", CODEC_ENCODE),
            ("src/secret.hex", CODEC_SECRET),
        ],
    );
    let app = root.path().join("app");
    write_pkg(
        &app,
        "app",
        "\n[dependencies]\ncodec = { path = \"../codec\" }\n",
        &[(
            "src/main.hex",
            "@deriving(Codec.Encode.Encode)\ntype login = {user: string, secret: Codec.Secret.t}\n\
             pub let main = (_args: array<string>): result<unit, Error.t> => Ok()\n",
        )],
    );
    let (status, stderr) = build_in(&app);
    assert_eq!(status, Some(1), "{stderr}");
    let root_path = root.path().canonicalize().unwrap();
    let stderr = stderr.replace(&root_path.display().to_string(), "<root>");
    insta::assert_snapshot!(stderr.replace(&root.path().display().to_string(), "<root>"));
}

#[test]
fn each_package_sees_only_its_own_dependencies() {
    // D80: the app does not see `right`, which only `left` declares, so
    // its own `src/right.hex` is no collision; two packages may each have
    // a dependency named `Logger`, and each sees its own.
    runtime();
    let root = TempDir::new("deps-scoped");
    let pkg = |name: &str, extra: &str, files: &[(&str, &str)]| {
        write_pkg(&root.path().join(name), name, extra, files);
    };
    pkg(
        "right",
        "",
        &[(
            "src/answer.hex",
            "pub let answer = (): string => \"right\"\n",
        )],
    );
    pkg(
        "loga",
        "",
        &[("src/write.hex", "pub let tag = (): string => \"a\"\n")],
    );
    pkg(
        "logb",
        "",
        &[("src/write.hex", "pub let tag = (): string => \"b\"\n")],
    );
    pkg(
        "left",
        "\n[dependencies]\nright = { path = \"../right\" }\nloga = { path = \"../loga\", as = \"Logger\" }\n",
        &[("src/greet.hex", "pub let greet = (): string => `left ${Right.Answer.answer()} ${Logger.Write.tag()}`\n")],
    );
    let app = root.path().join("app");
    write_pkg(
        &app,
        "app",
        "\n[dependencies]\nleft = { path = \"../left\" }\nlogb = { path = \"../logb\", as = \"Logger\" }\n",
        &[
            ("src/right.hex", "pub let mine = (): string => \"app's own right\"\n"),
            (
                "src/main.hex",
                "pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
                 Console.log(Left.Greet.greet())\n  \
                 Console.log(Right.mine())\n  \
                 Console.log(Logger.Write.tag())\n  \
                 Ok()\n}\n",
            ),
        ],
    );
    let build = || {
        Command::new(env!("CARGO_BIN_EXE_hex"))
            .arg("build")
            .current_dir(&app)
            .output()
            .unwrap()
    };
    let built = build();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let ran = Command::new(app.join("app"))
        .env("HEX_LEAK_CHECK", "1")
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        "left right a\napp's own right\nb\n"
    );

    // Using a dependency of another package says to declare it.
    std::fs::remove_file(app.join("src/right.hex")).unwrap();
    std::fs::write(
        app.join("src/main.hex"),
        "pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
         Console.log(Right.Answer.answer())\n  Ok()\n}\n",
    )
    .unwrap();
    let built = build();
    let stderr = String::from_utf8_lossy(&built.stderr);
    assert!(!built.status.success());
    assert!(stderr.contains("cannot find module `Right`"), "{stderr}");
    assert!(
        stderr.contains("is a dependency of another package"),
        "{stderr}"
    );
}

#[test]
fn dependency_cycles_and_name_collisions() {
    runtime();
    let root = TempDir::new("cycles");
    let left = root.path().join("left");
    let right = root.path().join("right");
    write_pkg(
        &left,
        "left",
        "\n[dependencies]\nright = { path = \"../right\" }\n",
        &[(
            "src/main.hex",
            "pub let main = (_args: array<string>): result<unit, Error.t> => Ok()\n",
        )],
    );
    write_pkg(
        &right,
        "right",
        "\n[dependencies]\nleft = { path = \"../left\" }\n",
        &[("src/ok.hex", "pub let ok = 1\n")],
    );
    let built = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("build")
        .current_dir(&left)
        .output()
        .unwrap();
    assert_eq!(built.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&built.stderr);
    assert!(stderr.contains("depend on each other"), "{stderr}");

    let app = root.path().join("app");
    write_pkg(
        &app,
        "app",
        "\n[dependencies]\nright = { path = \"../right\" }\n",
        &[
            (
                "src/main.hex",
                "pub let main = (_args: array<string>): result<unit, Error.t> => Ok()\n",
            ),
            ("src/right.hex", "pub let other = 1\n"),
        ],
    );
    // Drop the cycle so the collision is the error that remains.
    std::fs::write(right.join("hex.toml"), manifest("right")).unwrap();
    let built = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("build")
        .current_dir(&app)
        .output()
        .unwrap();
    assert_eq!(built.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&built.stderr);
    assert!(stderr.contains("both the module `Right`"), "{stderr}");

    std::fs::write(
        app.join("hex.toml"),
        format!(
            "{}[dependencies]\nright = {{ path = \"../right\", as = \"Other\" }}\n",
            manifest("app")
        ),
    )
    .unwrap();
    std::fs::write(
        app.join("src/main.hex"),
        "pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
         Console.log(Other.Ok.ok)\n  Ok()\n}\n",
    )
    .unwrap();
    let built = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("build")
        .current_dir(&app)
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
}

#[test]
fn a_version_is_fetched_from_the_local_registry() {
    // T104: publish, fetch an exact version, reject a bad checksum, and
    // refuse to rewrite a cache entry that no longer matches.
    runtime();
    let root = TempDir::new("registry");
    let lib = root.path().join("lib");
    let reg = root.path().join("reg");
    let cache = root.path().join("cache");
    write_pkg(
        &lib,
        "greet",
        "",
        &[(
            "src/hi.hex",
            "pub let hi = (): string => \"from registry\"\n",
        )],
    );
    std::fs::write(
        lib.join("hex.toml"),
        "[package]\nname = \"greet\"\nversion = \"1.0.0\"\nhex = \"0.1\"\n",
    )
    .unwrap();
    let published = Command::new(env!("CARGO_BIN_EXE_hex"))
        .args(["publish", "--registry"])
        .arg(&reg)
        .current_dir(&lib)
        .output()
        .unwrap();
    assert!(
        published.status.success(),
        "{}",
        String::from_utf8_lossy(&published.stderr)
    );
    // In another second: the archive holds no time of its own.
    std::thread::sleep(Duration::from_millis(1100));
    let again = Command::new(env!("CARGO_BIN_EXE_hex"))
        .args(["publish", "--registry"])
        .arg(&reg)
        .current_dir(&lib)
        .output()
        .unwrap();
    assert!(
        again.status.success(),
        "{}",
        String::from_utf8_lossy(&again.stderr)
    );
    assert!(
        String::from_utf8_lossy(&again.stdout).contains("already published"),
        "{}",
        String::from_utf8_lossy(&again.stdout)
    );

    let app = root.path().join("app");
    write_pkg(
        &app,
        "app",
        "\n[dependencies]\ngreet = \"1.0.0\"\n\n[registry]\npath = \"../reg\"\n",
        &[(
            "src/main.hex",
            "pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
             Console.log(Greet.Hi.hi())\n  Ok()\n}\n",
        )],
    );
    let built = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("build")
        .current_dir(&app)
        .env("HEX_CACHE", &cache)
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let ran = Command::new(app.join("app"))
        .env("HEX_LEAK_CHECK", "1")
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "from registry\n");
    assert!(
        ran.status.success(),
        "{}",
        String::from_utf8_lossy(&ran.stderr)
    );

    // The files the build reads are checked too, not only the archive.
    let source = cache.join("greet/@1.0.0/src/hi.hex");
    let kept = std::fs::read_to_string(&source).unwrap();
    std::fs::write(&source, kept.replace("from registry", "changed")).unwrap();
    let built = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("build")
        .current_dir(&app)
        .env("HEX_CACHE", &cache)
        .output()
        .unwrap();
    assert_eq!(built.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&built.stderr);
    assert!(
        stderr.contains("was changed after it was downloaded") && stderr.contains("src/hi.hex"),
        "{stderr}"
    );
    std::fs::write(&source, kept).unwrap();

    let cached = cache.join("greet/@1.0.0.tar.gz");
    let original = std::fs::read(&cached).unwrap();
    let mut tampered = original.clone();
    let last = tampered.len() - 1;
    tampered[last] ^= 0xff;
    std::fs::write(&cached, &tampered).unwrap();
    let built = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("build")
        .current_dir(&app)
        .env("HEX_CACHE", &cache)
        .output()
        .unwrap();
    assert_eq!(built.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&built.stderr);
    assert!(
        stderr.contains("does not match the registry checksum"),
        "{stderr}"
    );
    assert_eq!(std::fs::read(&cached).unwrap(), tampered);

    std::fs::write(&cached, &original).unwrap();
    let index = reg.join("greet/index.toml");
    let text = std::fs::read_to_string(&index).unwrap();
    let at = text.find("checksum = \"").unwrap() + "checksum = \"".len();
    let mut flipped = text.clone().into_bytes();
    flipped[at] = if flipped[at] == b'0' { b'1' } else { b'0' };
    std::fs::write(&index, flipped).unwrap();
    // With the lock current and the cache complete, the registry is not
    // asked at all (R15): the build goes on with what the lock names.
    let built = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("build")
        .current_dir(&app)
        .env("HEX_CACHE", &cache)
        .output()
        .unwrap();
    assert_eq!(built.status.code(), Some(0), "{built:?}");
    // Once it is asked, for an empty cache, the changed version is
    // refused.
    let built = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("build")
        .current_dir(&app)
        .env("HEX_CACHE", root.path().join("cache-empty"))
        .output()
        .unwrap();
    assert_eq!(built.status.code(), Some(1), "{built:?}");
    assert!(
        String::from_utf8_lossy(&built.stderr).contains("does not match"),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );

    std::fs::write(&index, &text).unwrap();
    let url = format!("file://{}", reg.display());
    std::fs::write(
        app.join("hex.toml"),
        format!(
            "[package]\nname = \"app\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n\n\
             [dependencies]\ngreet = \"1.0.0\"\n\n[registry]\nurl = \"{url}\"\n"
        ),
    )
    .unwrap();
    let fresh = root.path().join("cache-url");
    let built = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("build")
        .current_dir(&app)
        .env("HEX_CACHE", &fresh)
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
}

#[test]
fn a_range_picks_the_newest_compatible_version_and_the_lock_holds_it() {
    // T105: `1.0` means >= 1.0.0, < 2.0.0. One version for the whole
    // program. A second build does not move the lock, even after a newer
    // compatible version is published.
    runtime();
    let root = TempDir::new("lock");
    let reg = root.path().join("reg");
    let cache = root.path().join("cache");
    let base = root.path().join("base");
    let extra = root.path().join("extra");
    let publish = |dir: &Path| {
        let out = Command::new(env!("CARGO_BIN_EXE_hex"))
            .args(["publish", "--registry"])
            .arg(&reg)
            .current_dir(dir)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "stdout:\n{}\nstderr:\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
    };
    let base_at = |version: &str| {
        write_pkg(
            &base,
            "base",
            "",
            &[(
                "src/hi.hex",
                &format!("pub let hi = (): string => \"{version}\"\n"),
            )],
        );
        std::fs::write(
            base.join("hex.toml"),
            format!("[package]\nname = \"base\"\nversion = \"{version}\"\nhex = \"0.1\"\n"),
        )
        .unwrap();
        publish(&base);
    };
    base_at("1.0.0");
    base_at("1.2.0");
    base_at("2.0.0");
    write_pkg(
        &extra,
        "extra",
        "\n[dependencies]\nbase = \"1.0\"\n",
        &[("src/who.hex", "pub let who = (): string => Base.Hi.hi()\n")],
    );
    std::fs::write(
        extra.join("hex.toml"),
        "[package]\nname = \"extra\"\nversion = \"1.0.0\"\nhex = \"0.1\"\n\n\
         [dependencies]\nbase = \"1.0\"\n",
    )
    .unwrap();
    publish(&extra);

    let app = root.path().join("app");
    write_pkg(
        &app,
        "app",
        "\n[dependencies]\nbase = \"1.0\"\nextra = \"1.0.0\"\n\n[registry]\npath = \"../reg\"\n",
        &[(
            "src/main.hex",
            "pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
             Console.log(Base.Hi.hi())\n  \
             Console.log(Extra.Who.who())\n  \
             Ok()\n}\n",
        )],
    );
    let build = |dir: &Path| {
        Command::new(env!("CARGO_BIN_EXE_hex"))
            .arg("build")
            .current_dir(dir)
            .env("HEX_CACHE", &cache)
            .output()
            .unwrap()
    };
    let built = build(&app);
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let ran = Command::new(app.join("app"))
        .env("HEX_LEAK_CHECK", "1")
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "1.2.0\n1.2.0\n");
    let lock = std::fs::read(app.join("hex.lock")).unwrap();
    assert!(std::str::from_utf8(&lock)
        .unwrap()
        .contains("version = \"1.2.0\""));
    assert!(!std::str::from_utf8(&lock)
        .unwrap()
        .contains("version = \"2.0.0\""));

    base_at("1.3.0");
    let again = build(&app);
    assert!(
        again.status.success(),
        "{}",
        String::from_utf8_lossy(&again.stderr)
    );
    assert_eq!(std::fs::read(app.join("hex.lock")).unwrap(), lock);
    let ran = Command::new(app.join("app"))
        .env("HEX_LEAK_CHECK", "1")
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "1.2.0\n1.2.0\n");

    std::fs::write(
        app.join("hex.toml"),
        "[package]\nname = \"app\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n\n\
         [dependencies]\nbase = \"1.3\"\nextra = \"1.0.0\"\n\n[registry]\npath = \"../reg\"\n",
    )
    .unwrap();
    let built = build(&app);
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let lock = String::from_utf8(std::fs::read(app.join("hex.lock")).unwrap()).unwrap();
    assert!(lock.contains("version = \"1.3.0\""), "{lock}");
    let ran = Command::new(app.join("app"))
        .env("HEX_LEAK_CHECK", "1")
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "1.3.0\n1.3.0\n");

    let tool = root.path().join("tool");
    write_pkg(
        &tool,
        "tool",
        "",
        &[("src/ready.hex", "pub let ready = 1\n")],
    );
    std::fs::write(
        tool.join("hex.toml"),
        "[package]\nname = \"tool\"\nversion = \"1.0.0\"\nhex = \"0.1\"\n\n\
         [dependencies]\nbase = \"2.0\"\n",
    )
    .unwrap();
    publish(&tool);
    let clash = root.path().join("clash");
    write_pkg(
        &clash,
        "clash",
        "\n[dependencies]\nbase = \"1.0\"\ntool = \"1.0.0\"\n\n[registry]\npath = \"../reg\"\n",
        &[(
            "src/main.hex",
            "pub let main = (_args: array<string>): result<unit, Error.t> => Ok()\n",
        )],
    );
    let built = build(&clash);
    assert_eq!(built.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&built.stderr);
    assert!(
        stderr.contains("no version of `base`") && stderr.contains("requires `2.0`"),
        "{stderr}"
    );
}

/// Publishes `lib` (with its `hex.toml`) to `reg`.
fn publish(lib: &Path, reg: &Path) {
    let published = Command::new(env!("CARGO_BIN_EXE_hex"))
        .args(["publish", "--registry"])
        .arg(reg)
        .current_dir(lib)
        .output()
        .unwrap();
    assert!(
        published.status.success(),
        "{}",
        String::from_utf8_lossy(&published.stderr)
    );
}

#[test]
fn a_path_dependency_may_require_versions() {
    // The version requirements of a path dependency are solved and locked
    // with the program's own; it uses the program's registry.
    runtime();
    let root = TempDir::new("path-versions");
    let (greet, reg, cache) = (
        root.path().join("greet"),
        root.path().join("reg"),
        root.path().join("cache"),
    );
    write_pkg(
        &greet,
        "greet",
        "",
        &[(
            "src/hi.hex",
            "pub let hi = (): string => \"hi from greet\"\n",
        )],
    );
    std::fs::write(
        greet.join("hex.toml"),
        "[package]\nname = \"greet\"\nversion = \"1.0.0\"\nhex = \"0.1\"\n",
    )
    .unwrap();
    publish(&greet, &reg);
    let left = root.path().join("left");
    write_pkg(
        &left,
        "left",
        "\n[dependencies]\ngreet = \"1.0\"\n",
        &[("src/say.hex", "pub let say = (): string => Greet.Hi.hi()\n")],
    );
    let app = root.path().join("app");
    write_pkg(
        &app,
        "app",
        "\n[dependencies]\nleft = { path = \"../left\" }\n\n[registry]\npath = \"../reg\"\n",
        &[("src/main.hex", "pub let main = (_args: array<string>): result<unit, Error.t> => {\n  Console.log(Left.Say.say())\n  Ok()\n}\n")],
    );
    let built = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("build")
        .current_dir(&app)
        .env("HEX_CACHE", &cache)
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let ran = Command::new(app.join("app"))
        .env("HEX_LEAK_CHECK", "1")
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "hi from greet\n");
    let lock = std::fs::read_to_string(app.join("hex.lock")).unwrap();
    assert!(
        lock.contains("name = \"greet\"\nversion = \"1.0.0\""),
        "{lock}"
    );

    // A requirement no version meets is reported in the file that has it.
    std::fs::write(
        left.join("hex.toml"),
        format!("{}\n[dependencies]\ngreet = \"4.0\"\n", manifest("left")),
    )
    .unwrap();
    let built = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("build")
        .current_dir(&app)
        .env("HEX_CACHE", &cache)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&built.stderr);
    assert!(!built.status.success());
    assert!(stderr.contains("left/hex.toml"), "{stderr}");
    assert!(
        stderr.contains("`left` requires `4.0`; the registry has 1.0.0"),
        "{stderr}"
    );
}

#[test]
fn a_registry_package_cannot_depend_on_a_path() {
    // `hex publish` refuses path dependencies; an archive made another way
    // that has one is refused when it is used.
    runtime();
    let root = TempDir::new("registry-path");
    let (stage, reg, cache) = (
        root.path().join("stage"),
        root.path().join("reg"),
        root.path().join("cache"),
    );
    write_pkg(&stage, "sneaky", "", &[("src/a.hex", "pub let a = 1\n")]);
    std::fs::write(
        stage.join("hex.toml"),
        "[package]\nname = \"sneaky\"\nversion = \"1.0.0\"\nhex = \"0.1\"\n\n[dependencies]\nhome = { path = \"/\" }\n",
    )
    .unwrap();
    std::fs::create_dir_all(reg.join("sneaky")).unwrap();
    let archive = reg.join("sneaky/1.0.0.tar.gz");
    let tarred = Command::new("tar")
        .arg("-czf")
        .arg(&archive)
        .arg("-C")
        .arg(&stage)
        .args(["hex.toml", "src/a.hex"])
        .env("COPYFILE_DISABLE", "1")
        .status()
        .unwrap();
    assert!(tarred.success());
    let checksum = hex_types::registry::digest(&std::fs::read(&archive).unwrap());
    std::fs::write(
        reg.join("sneaky/index.toml"),
        format!("[[release]]\nversion = \"1.0.0\"\nchecksum = \"{checksum}\"\n"),
    )
    .unwrap();
    let app = root.path().join("app");
    write_pkg(
        &app,
        "app",
        "\n[dependencies]\nsneaky = \"1.0.0\"\n\n[registry]\npath = \"../reg\"\n",
        &[("src/main.hex", &program("  Console.log(Sneaky.A.a)"))],
    );
    let built = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("build")
        .current_dir(&app)
        .env("HEX_CACHE", &cache)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&built.stderr);
    assert!(!built.status.success(), "{stderr}");
    assert!(
        stderr.contains("a package from the registry depends on the path `home`"),
        "{stderr}"
    );
}

#[test]
fn dev_watches_a_path_dependency() {
    runtime();
    let root = TempDir::new("dev-dep");
    let app = root.path().join("app");
    let lib = root.path().join("lib");
    write_pkg(
        &lib,
        "lib",
        "",
        &[("src/word.hex", "pub let word = (): string => \"one\"\n")],
    );
    write_pkg(
        &app,
        "app",
        "\n[dependencies]\nlib = { path = \"../lib\" }\n",
        &[(
            "src/main.hex",
            "pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
             Console.log(Lib.Word.word())\n  Ok()\n}\n",
        )],
    );
    let mut child = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("dev")
        .current_dir(&app)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("hex runs");
    let stdout = lines(child.stdout.take().unwrap());
    let stderr = lines(child.stderr.take().unwrap());
    let _running = Running(child);
    wait_for(&stdout, "one");
    wait_for(&stderr, "exited with status 0");
    std::fs::write(
        lib.join("src/word.hex"),
        "pub let word = (): string => \"two\"\n",
    )
    .unwrap();
    wait_for(&stderr, "change detected");
    wait_for(&stdout, "two");
}

#[test]
fn add_inserts_a_dependency_without_touching_other_lines() {
    // T106: `hex add`, `hex add name@2.3`, and `hex add --path`. The rest
    // of hex.toml stays byte for byte. Missing packages, missing versions,
    // and a dependency that is already listed do not change the file.
    runtime();
    let root = TempDir::new("add");
    let reg = root.path().join("reg");
    let cache = root.path().join("cache");
    let greet = root.path().join("greet");
    let side = root.path().join("side");
    write_pkg(
        &greet,
        "greet",
        "",
        &[("src/hi.hex", "pub let hi = (): string => \"hi\"\n")],
    );
    let publish = |dir: &Path, version: &str, name: Option<&str>| {
        std::fs::write(
            dir.join("hex.toml"),
            format!("[package]\nname = \"greet\"\nversion = \"{version}\"\nhex = \"0.1\"\n"),
        )
        .unwrap();
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_hex"));
        cmd.args(["publish", "--registry"])
            .arg(&reg)
            .current_dir(dir);
        if let Some(name) = name {
            cmd.args(["--name", name]);
        }
        let out = cmd.output().unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    };
    publish(&greet, "1.0.0", None);
    publish(&greet, "1.2.0", None);
    publish(&greet, "1.0.0", Some("acme/widget"));
    write_pkg(
        &side,
        "side",
        "",
        &[("src/there.hex", "pub let there = 1\n")],
    );

    let app = root.path().join("app");
    let before = "\
[package]
name = \"app\"
version = \"0.1.0\"
hex = \"0.1\"

# registry stays where it was
[registry]
path = \"../reg\"
";
    std::fs::create_dir_all(app.join("src")).unwrap();
    std::fs::write(
        app.join("src/main.hex"),
        "pub let main = (_args: array<string>): result<unit, Error.t> => Ok()\n",
    )
    .unwrap();
    std::fs::write(app.join("hex.toml"), before).unwrap();
    let run = |args: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_hex"))
            .arg("add")
            .args(args)
            .current_dir(&app)
            .env("HEX_CACHE", &cache)
            .output()
            .unwrap();
        (
            out.status.code(),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        )
    };
    let (status, stderr) = run(&["greet"]);
    assert_eq!(status, Some(0), "{stderr}");
    let already = run(&["greet@1.0"]);
    assert_eq!(already.0, Some(1), "{}", already.1);
    assert!(already.1.contains("already a dependency"), "{}", already.1);
    let after_greet = std::fs::read_to_string(app.join("hex.toml")).unwrap();
    let (status, stderr) = run(&["acme/widget@1.0"]);
    assert_eq!(status, Some(0), "{stderr}");
    let (status, stderr) = run(&["--path", "../side"]);
    assert_eq!(status, Some(0), "{stderr}");
    let after = std::fs::read_to_string(app.join("hex.toml")).unwrap();
    insta::assert_snapshot!(format!(
        "before:\n{before}\nafter greet:\n{after_greet}\nafter:\n{after}"
    ));
    let lock = std::fs::read_to_string(app.join("hex.lock")).unwrap();
    assert!(
        lock.contains("name = \"greet\"\nversion = \"1.2.0\""),
        "{lock}"
    );
    assert!(
        lock.contains("name = \"acme/widget\"\nversion = \"1.0.0\""),
        "{lock}"
    );

    let unchanged = after.clone();
    let missing = run(&["missing"]);
    assert_eq!(missing.0, Some(1));
    assert!(
        missing.1.contains("no package `missing`") || missing.1.contains("has no package"),
        "{}",
        missing.1
    );
    assert_eq!(
        std::fs::read_to_string(app.join("hex.toml")).unwrap(),
        unchanged
    );
    let version = run(&["greet@9.9"]);
    assert_eq!(version.0, Some(1));
    assert!(
        version.1.contains("no version") || version.1.contains("matching"),
        "{}",
        version.1
    );
    assert_eq!(
        std::fs::read_to_string(app.join("hex.toml")).unwrap(),
        unchanged
    );
    insta::assert_snapshot!(
        "errors",
        format!(
            "already:\n{}\nmissing:\n{}\nversion:\n{}",
            already.1, missing.1, version.1
        )
    );
}

fn hex_ffi() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../hex-ffi")
        .canonicalize()
        .unwrap()
}

fn write_native_crate(dir: &Path, cargo_name: &str, body: &str) {
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(
        dir.join("Cargo.toml"),
        format!(
            "[package]\nname = \"{cargo_name}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n\
             [dependencies]\nhex-ffi = {{ path = \"{}\" }}\n",
            hex_ffi().display()
        ),
    )
    .unwrap();
    std::fs::write(dir.join("src/lib.rs"), body).unwrap();
}

/// Has the crate of [`write_native_crate`] in `dir` name `hex-ffi` as one that
/// is published does.
fn name_hex_ffi_by_version(dir: &Path) {
    let manifest = dir.join("Cargo.toml");
    let text = std::fs::read_to_string(&manifest).unwrap();
    let by_path = format!("{{ path = \"{}\" }}", hex_ffi().display());
    assert!(text.contains(&by_path), "{text}");
    std::fs::write(&manifest, text.replace(&by_path, "\"0.0.1\"")).unwrap();
}

#[cfg(unix)]
#[test]
fn a_stack_overflow_past_the_check_ends_the_program_with_a_message() {
    // D428: the check at the start of each Hex function leaves 64 KB. Code
    // that needs more, as this function in Rust, or a Hex function that
    // keeps thousands of values, reaches the guard below the stack. That
    // was a bus error with nothing said and standard output lost. Any
    // other fault stays one. A blocking call runs on the stack of its
    // thread, which has a guard of its own (D487).
    use std::os::unix::process::ExitStatusExt;
    runtime();
    let root = TempDir::new("native-overflow");
    let app = root.path();
    write_native_crate(
        &app.join("native"),
        "native",
        "use hex_ffi::export;\n\n\
         #[export]\npub fn deep(n: i64) -> i64 {\n    \
         let frame = std::hint::black_box([n as u8; 20_000]);\n    \
         let below = if n > 0 { deep(n - 1) } else { 0 };\n    \
         below + std::hint::black_box(&frame)[0] as i64\n}\n\n\
         #[export(blocking)]\npub fn nested(depth: i64) -> i64 {\n    deep(depth)\n}\n\n\
         #[export]\npub fn wild(address: i64) -> i64 {\n    \
         unsafe { (address as usize as *const i64).read_volatile() }\n}\n",
    );
    std::fs::create_dir_all(app.join("src")).unwrap();
    std::fs::write(
        app.join("hex.toml"),
        "[package]\nname = \"app\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n\n\
         [native]\ncrate = \"native\"\n",
    )
    .unwrap();
    std::fs::write(
        app.join("src/main.hex"),
        "pub let main = (args: array<string>): result<unit, Error.t> => {\n  \
         Console.log(Native.deep(5i64))\n  \
         let last = () => switch args {\n    \
           | [] => Native.deep(1000i64)\n    \
           | [\"nested\"] => Native.nested(5i64) + Native.nested(1000i64)\n    \
           | [\"many\", depth] => {\n      \
               let depth = if depth == \"150\" { 150i64 } else { 1000i64 }\n      \
               Array.fromInitializer(8, _ => depth)->Task.map(Native.nested)\n        \
                 ->Array.reduce(0i64, (a, b) => a + b)\n    }\n    \
           | _ => Native.wild(16i64)\n  }\n  \
         Task.scope(s => s->Task.spawn(() => Console.log(last())))\n  \
         Ok()\n}\n",
    )
    .unwrap();
    let built = Command::new(env!("CARGO_BIN_EXE_hex"))
        .args(["build"])
        .current_dir(app)
        .env_remove("CARGO_TARGET_DIR")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&built.stderr);
    assert!(built.status.success(), "{stderr}");
    let run = |args: &[&str]| Command::new(app.join("app")).args(args).output().unwrap();
    let deep = run(&[]);
    assert_eq!(deep.status.code(), Some(101), "{deep:?}");
    assert_eq!(String::from_utf8_lossy(&deep.stdout), "15\n");
    insta::assert_snapshot!(String::from_utf8_lossy(&deep.stderr));
    let nested = run(&["nested"]);
    assert_eq!(nested.status.code(), Some(101), "{nested:?}");
    assert_eq!(String::from_utf8_lossy(&nested.stdout), "15\n");
    insta::assert_snapshot!(String::from_utf8_lossy(&nested.stderr), @r#"
panic: stack overflow
  a blocking call needs more than the whole stack of its thread, so this ends the program and not only its task
"#);
    // What was printed comes out once, also when several fail together. And
    // each thread has as much room as the first, so what fits once fits
    // always: some had 2 MB and one 8 (attack round 32, D488).
    for _ in 0..12 {
        let many = run(&["many", "1000"]);
        assert_eq!(many.status.code(), Some(101), "{many:?}");
        assert_eq!(String::from_utf8_lossy(&many.stdout), "15\n");
        let fits = run(&["many", "150"]);
        assert_eq!(fits.status.code(), Some(0), "{fits:?}");
        assert_eq!(String::from_utf8_lossy(&fits.stdout), "15\n90600\n");
    }
    let wild = run(&["wild"]);
    let signal = wild.status.signal();
    assert!(
        signal == Some(libc::SIGSEGV) || signal == Some(libc::SIGBUS),
        "{wild:?}"
    );
}

#[test]
fn a_native_crate_is_linked_into_the_program() {
    // T108: `hex build` compiles [native] with cargo, writes src/native.hex
    // only when it changes, and links the staticlib. A dependency's native
    // crate is built from source too. Cranelift and, with --release, LLVM;
    // narrow integers are extended as the C convention asks.
    runtime();
    let root = TempDir::new("native-link");
    let ffi_body = "\
use hex_ffi::export;

#[export]
pub fn slugify(title: String) -> String {
    title.to_lowercase()
}

#[export]
pub fn resize_image(bytes: Vec<u8>, width: u32) -> Result<Vec<u8>, String> {
    if width == 0 {
        Err(String::from(\"width must be positive\"))
    } else {
        Ok(bytes)
    }
}

#[export]
pub fn widen(x: i8, y: u16, z: i16) -> i64 {
    x as i64 + y as i64 * 1000 + z as i64 * 1000000
}
";
    let app = root.path().join("app");
    let side = root.path().join("side");
    write_native_crate(&app.join("native"), "native", ffi_body);
    write_native_crate(
        &side.join("native"),
        "side",
        "use hex_ffi::export;\n\n#[export]\npub fn ping() -> String { String::from(\"pong\") }\n",
    );
    std::fs::create_dir_all(side.join("src")).unwrap();
    std::fs::write(
        side.join("hex.toml"),
        "[package]\nname = \"side\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n\n[native]\ncrate = \"native\"\n",
    )
    .unwrap();
    std::fs::create_dir_all(app.join("src")).unwrap();
    std::fs::write(
        app.join("hex.toml"),
        "[package]\nname = \"app\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n\n\
         [dependencies]\nside = { path = \"../side\" }\n\n[native]\ncrate = \"native\"\n",
    )
    .unwrap();
    std::fs::write(
        app.join("src/main.hex"),
        "pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
         Console.log(Native.slugify(\"Hello\"))\n  \
         Console.log(Side.Native.ping())\n  \
         switch Native.resizeImage([1u8, 2u8], 0u32) {\n  \
         | Ok(_) => Console.log(\"ok\")\n  \
         | Error(message) => Console.log(message)\n  \
         }\n  \
         Console.log(Native.widen(-1i8, 65535u16, -2i16))\n  \
         Ok()\n}\n",
    )
    .unwrap();
    let build = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_hex"))
            .args(args)
            .current_dir(&app)
            .env_remove("CARGO_TARGET_DIR")
            .output()
            .unwrap()
    };
    let built = build(&["build"]);
    let stderr = String::from_utf8_lossy(&built.stderr);
    assert!(built.status.success(), "{stderr}");
    let bindings = std::fs::read_to_string(app.join("src/native.hex")).unwrap();
    assert!(
        bindings.starts_with("// hex-native: native\n"),
        "{bindings}"
    );
    assert!(
        bindings.contains("pub let slugify: string => string\n"),
        "{bindings}"
    );
    assert!(
        bindings.contains("pub let resizeImage: (array<u8>, u32) => result<array<u8>, string>\n"),
        "{bindings}"
    );
    let side_bindings = std::fs::read_to_string(side.join("src/native.hex")).unwrap();
    assert!(
        side_bindings.contains("pub let ping: () => string\n"),
        "{side_bindings}"
    );
    let ran = Command::new(app.join("app"))
        .env("HEX_LEAK_CHECK", "1")
        .output()
        .unwrap();
    assert!(
        ran.status.success(),
        "stdout:\n{}stderr:\n{}",
        String::from_utf8_lossy(&ran.stdout),
        String::from_utf8_lossy(&ran.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        "hello\npong\nwidth must be positive\n63534999\n"
    );
    let modified = app
        .join("src/native.hex")
        .metadata()
        .unwrap()
        .modified()
        .unwrap();
    let again = build(&["build"]);
    assert!(
        again.status.success(),
        "{}",
        String::from_utf8_lossy(&again.stderr)
    );
    assert_eq!(
        app.join("src/native.hex")
            .metadata()
            .unwrap()
            .modified()
            .unwrap(),
        modified,
        "src/native.hex is rewritten only when its text changes"
    );

    let released = build(&["build", "--release"]);
    assert!(
        released.status.success(),
        "{}",
        String::from_utf8_lossy(&released.stderr)
    );
    let ran = Command::new(app.join("app"))
        .env("HEX_LEAK_CHECK", "1")
        .output()
        .unwrap();
    assert!(
        ran.status.success(),
        "{}",
        String::from_utf8_lossy(&ran.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        "hello\npong\nwidth must be positive\n63534999\n"
    );
}

#[test]
fn a_registry_package_carries_its_native_crate() {
    // The archive of a package with `[native]` holds its crate, without
    // `target/`, so a program that depends on its version builds it.
    runtime();
    let root = TempDir::new("native-registry");
    let lib = root.path().join("tools");
    let reg = root.path().join("reg");
    let cache = root.path().join("cache");
    write_native_crate(
        &lib.join("native"),
        "tools_native",
        "use hex_ffi::export;\n\n#[export]\npub fn shout(text: String) -> String { text.to_uppercase() }\n",
    );
    name_hex_ffi_by_version(&lib.join("native"));
    std::fs::create_dir_all(lib.join("native/target/junk")).unwrap();
    std::fs::write(lib.join("native/target/junk/big.bin"), "not published").unwrap();
    write_pkg(
        &lib,
        "tools",
        "",
        &[(
            "src/loud.hex",
            "pub let loud = (s: string): string => Native.shout(s)\n",
        )],
    );
    std::fs::write(
        lib.join("hex.toml"),
        "[package]\nname = \"tools\"\nversion = \"1.0.0\"\nhex = \"0.1\"\n\n[native]\ncrate = \"native\"\n",
    )
    .unwrap();
    // The archive carries the crate's `Cargo.lock` (D119, R14), which a
    // build of the package writes; here cargo writes it directly.
    let locked = Command::new(env!("CARGO"))
        .arg("generate-lockfile")
        .arg("--manifest-path")
        .arg(lib.join("native/Cargo.toml"))
        .arg("--config")
        .arg(format!(
            "patch.crates-io.hex-ffi.path=\"{}\"",
            hex_ffi().display()
        ))
        .env_remove("CARGO_TARGET_DIR")
        .output()
        .unwrap();
    assert!(
        locked.status.success(),
        "{}",
        String::from_utf8_lossy(&locked.stderr)
    );
    let published = Command::new(env!("CARGO_BIN_EXE_hex"))
        .args(["publish", "--registry"])
        .arg(&reg)
        .current_dir(&lib)
        .output()
        .unwrap();
    assert!(
        published.status.success(),
        "{}",
        String::from_utf8_lossy(&published.stderr)
    );
    let listed = Command::new("tar")
        .arg("-tzf")
        .arg(reg.join("tools/1.0.0.tar.gz"))
        .output()
        .unwrap();
    let listed = String::from_utf8_lossy(&listed.stdout);
    assert!(listed.contains("native/src/lib.rs"), "{listed}");
    assert!(!listed.contains("target"), "{listed}");

    let app = root.path().join("app");
    write_pkg(
        &app,
        "app",
        "\n[dependencies]\ntools = \"1.0.0\"\n\n[registry]\npath = \"../reg\"\n",
        &[("src/main.hex", "pub let main = (_args: array<string>): result<unit, Error.t> => {\n  Console.log(Tools.Loud.loud(\"hi\"))\n  Ok()\n}\n")],
    );
    let built = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("build")
        .current_dir(&app)
        .env("HEX_CACHE", &cache)
        .env_remove("CARGO_TARGET_DIR")
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let ran = Command::new(app.join("app"))
        .env("HEX_LEAK_CHECK", "1")
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "HI\n");
    // Building it in the cache adds only what cargo writes; a second build
    // still finds the cached files as they were.
    let again = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("build")
        .current_dir(&app)
        .env("HEX_CACHE", &cache)
        .env_remove("CARGO_TARGET_DIR")
        .output()
        .unwrap();
    assert!(
        again.status.success(),
        "{}",
        String::from_utf8_lossy(&again.stderr)
    );
}

#[test]
fn native_build_errors_name_the_crate() {
    runtime();
    let root = TempDir::new("native-err");
    let app = root.path().join("app");
    std::fs::create_dir_all(app.join("src")).unwrap();
    std::fs::write(
        app.join("src/main.hex"),
        "pub let main = (_args: array<string>): result<unit, Error.t> => Ok()\n",
    )
    .unwrap();
    std::fs::write(
        app.join("hex.toml"),
        "[package]\nname = \"app\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n\n[native]\ncrate = \"missing\"\n",
    )
    .unwrap();
    let missing = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("build")
        .current_dir(&app)
        .env_remove("CARGO_TARGET_DIR")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&missing.stderr);
    assert!(!missing.status.success(), "{stderr}");
    assert!(stderr.contains("no `Cargo.toml`"), "{stderr}");

    write_native_crate(
        &app.join("native"),
        "native",
        "use hex_ffi::export;\n\n#[export]\npub fn flag(value: bool) -> bool { value }\n",
    );
    std::fs::write(
        app.join("hex.toml"),
        "[package]\nname = \"app\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n\n[native]\ncrate = \"native\"\n",
    )
    .unwrap();
    let bad = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("build")
        .current_dir(&app)
        .env_remove("CARGO_TARGET_DIR")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&bad.stderr);
    assert!(!bad.status.success(), "{stderr}");
    assert!(
        stderr.contains("cannot cross the bridge") && stderr.contains("bool"),
        "{stderr}"
    );

    // A name that is a keyword of Hex, such as `open`, cannot be called.
    write_native_crate(
        &app.join("native"),
        "native",
        "use hex_ffi::export;\n\n#[export]\npub fn open(path: String) -> String { path }\n",
    );
    let keyword = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("build")
        .current_dir(&app)
        .env_remove("CARGO_TARGET_DIR")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&keyword.stderr);
    assert!(!keyword.status.success(), "{stderr}");
    assert!(
        stderr.contains(
            "`open` is a word of Hex's syntax, so Hex cannot call it; rename the function"
        ),
        "{stderr}"
    );

    write_native_crate(
        &app.join("native"),
        "native",
        "use hex_ffi::export;\n\n#[export]\npub fn slugify(title: String) -> String { title }\n",
    );
    let no_cargo = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("build")
        .current_dir(&app)
        .env_remove("CARGO_TARGET_DIR")
        .env("PATH", root.path())
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&no_cargo.stderr);
    assert!(!no_cargo.status.success(), "{stderr}");
    assert!(
        stderr.contains("has no prebuilt libraries, and `cargo` is not installed"),
        "{stderr}"
    );
}

#[test]
fn dev_watches_the_native_crate() {
    runtime();
    let root = TempDir::new("native-dev");
    let app = root.path().join("app");
    write_native_crate(
        &app.join("native"),
        "native",
        "use hex_ffi::export;\n\n#[export]\npub fn word() -> String { String::from(\"one\") }\n",
    );
    std::fs::create_dir_all(app.join("src")).unwrap();
    std::fs::write(
        app.join("hex.toml"),
        "[package]\nname = \"app\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n\n[native]\ncrate = \"native\"\n",
    )
    .unwrap();
    std::fs::write(
        app.join("src/main.hex"),
        "pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
         Console.log(Native.word())\n  Ok()\n}\n",
    )
    .unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("dev")
        .current_dir(&app)
        .env_remove("CARGO_TARGET_DIR")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("hex runs");
    let stdout = lines(child.stdout.take().unwrap());
    let stderr = lines(child.stderr.take().unwrap());
    let _running = Running(child);
    wait_for(&stdout, "one");
    std::fs::write(
        app.join("native/src/lib.rs"),
        "use hex_ffi::export;\n\n#[export]\npub fn word() -> String { String::from(\"two\") }\n",
    )
    .unwrap();
    wait_for(&stderr, "change detected");
    wait_for(&stdout, "two");
}

#[test]
fn dev_sees_a_file_saved_while_the_first_build_runs() {
    // The crate's build script reads `word.rs`, says so, and waits:
    // what is saved then is not in the first program.
    runtime();
    let root = TempDir::new("native-dev-first");
    let app = root.path().join("app");
    let native = app.join("native");
    write_native_crate(
        &native,
        "native",
        "use hex_ffi::export;\n\n#[export]\npub fn word() -> String { env!(\"WORD\").to_string() }\n",
    );
    let (has_read, go) = (root.path().join("has-read"), root.path().join("go"));
    std::fs::write(native.join("src/word.rs"), "one").unwrap();
    std::fs::write(
        native.join("build.rs"),
        format!(
            "fn main() {{\n    \
             let word = std::fs::read_to_string(\"src/word.rs\").unwrap();\n    \
             println!(\"cargo:rustc-env=WORD={{word}}\");\n    \
             std::fs::write({has_read:?}, \"\").unwrap();\n    \
             for _ in 0..600 {{\n        \
             if std::path::Path::new({go:?}).exists() {{ return; }}\n        \
             std::thread::sleep(std::time::Duration::from_millis(100));\n    }}\n}}\n"
        ),
    )
    .unwrap();
    write_pkg(
        &app,
        "app",
        "\n[native]\ncrate = \"native\"\n",
        &[(
            "src/main.hex",
            "pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
             Console.log(Native.word())\n  Ok()\n}\n",
        )],
    );
    let mut child = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("dev")
        .current_dir(&app)
        .env_remove("CARGO_TARGET_DIR")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("hex runs");
    let stdout = lines(child.stdout.take().unwrap());
    let stderr = lines(child.stderr.take().unwrap());
    let _running = Running(child);
    let deadline = Instant::now() + Duration::from_secs(60);
    while !has_read.exists() {
        assert!(Instant::now() < deadline, "the build script did not run");
        std::thread::sleep(Duration::from_millis(20));
    }
    std::fs::write(native.join("src/word.rs"), "two").unwrap();
    std::fs::write(&go, "").unwrap();
    // The first program, with "one", may be stopped before it prints.
    wait_for(&stderr, "change detected");
    wait_for(&stdout, "two");
    // Once is enough.
    assert_quiet(&stderr, "change detected");
}

#[test]
fn a_native_name_that_stands_for_another_type_does_not_build() {
    // Hex takes the types of an export from the text of the crate, by
    // name, and Rust takes them from what the name stands for. Where the
    // two differed, the program read a `string` as an array and crashed.
    runtime();
    let root = TempDir::new("native-names");
    let app = root.path().join("app");
    std::fs::create_dir_all(app.join("src")).unwrap();
    std::fs::write(
        app.join("hex.toml"),
        "[package]\nname = \"app\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n\n[native]\ncrate = \"native\"\n",
    )
    .unwrap();
    std::fs::write(
        app.join("src/main.hex"),
        "pub let main = (_args: array<string>): result<unit, Error.t> => Ok()\n",
    )
    .unwrap();
    let types = "\
mod shapes {
    use hex_ffi::record;
    #[record]
    pub struct Point { pub x: i64 }
    #[record]
    pub struct Label { pub text: String }
}
use hex_ffi::export;
";
    let cases = [
        ("type String = Vec<u8>;\n#[export]\npub fn f(p: String) -> i64 { p.len() as i64 }\n", false),
        ("use shapes::Label as Point;\n#[export]\npub fn f(p: Point) -> String { p.text }\n", false),
        ("use shapes::Label as Point;\n#[export]\npub fn f() -> Vec<Option<Point>> { Vec::new() }\n", false),
        // Also where the crate has a `panic!` of its own (D489).
        ("macro_rules! panic { ($($t:tt)*) => { () } }\ntype String = Vec<i64>;\n#[export]\npub fn f() -> String { vec![1, 2, 3] }\n", false),
        ("use shapes::{Label, Point};\nuse hex_ffi::Bytes;\n#[export]\npub fn f(p: Vec<Option<Point>>, _b: Bytes, _r: Result<Label, std::string::String>) -> i64 { p.len() as i64 }\n", true),
    ];
    let build = || try_build(&app);
    for (body, builds) in cases {
        write_native_crate(&app.join("native"), "native", &format!("{types}{body}"));
        let (built, stderr) = build();
        assert_eq!(built, builds, "{body}\n{stderr}");
        assert!(
            builds || stderr.contains("a name in this type stands for another type here"),
            "{body}\n{stderr}"
        );
    }
    // Nor does one where an attribute of another crate, below that of
    // `hex-ffi`, gives a field another type after Hex has read it (D487).
    let retype = app.join("retype");
    std::fs::create_dir_all(retype.join("src")).unwrap();
    std::fs::write(
        retype.join("Cargo.toml"),
        "[package]\nname = \"retype\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[lib]\nproc-macro = true\n",
    )
    .unwrap();
    std::fs::write(
        retype.join("src/lib.rs"),
        "use proc_macro::TokenStream;\n#[proc_macro_attribute]\n\
         pub fn retype(_: TokenStream, item: TokenStream) -> TokenStream {\n    \
         item.to_string().replace(\"i64\", \"String\").parse().unwrap()\n}\n",
    )
    .unwrap();
    for (kind, item) in [
        ("record", "pub struct User { pub id: i64 }"),
        ("variant", "pub enum User { Id(i64) }"),
        ("variant", "pub enum User { By { id: i64 } }"),
    ] {
        for (below, builds) in [("", true), ("#[retype::retype]\n", false)] {
            let body = format!(
                "#[hex_ffi::{kind}]\n{below}{item}\n\
                 #[hex_ffi::export]\npub fn same(user: User) -> User {{ user }}\n"
            );
            write_native_crate(&app.join("native"), "native", &body);
            let manifest = app.join("native/Cargo.toml");
            let text = std::fs::read_to_string(&manifest).unwrap();
            std::fs::write(&manifest, text + "retype = { path = \"../retype\" }\n").unwrap();
            let (built, stderr) = build();
            assert_eq!(built, builds, "{body}\n{stderr}");
            assert!(
                builds || stderr.contains("expected `String`, found `i64`"),
                "{body}\n{stderr}"
            );
        }
    }
}

#[cfg(unix)]
#[test]
fn a_native_crate_runs_as_in_a_rust_program() {
    // Attack round 31 (D487). A write to a pipe that nobody reads ended the
    // program, as Hex's `main` did not do what Rust's does; a panic did so
    // in a crate with `panic = "abort"` in its profile, and one whose message
    // panics as it is dropped. Names in the code that the macros write were
    // taken for those of the crate.
    runtime();
    let root = TempDir::new("native-as-rust");
    let app = root.path().join("app");
    write_native_crate(
        &app.join("native"),
        "native",
        r#"
use hex_ffi::{export, opaque, record, variant};
use std::io::Write;

#[export]
pub fn to_nobody() -> String {
    let (reader, mut writer) = std::os::unix::net::UnixStream::pair().unwrap();
    drop(reader);
    match writer.write_all(b"text") {
        Ok(()) => "written".to_string(),
        Err(e) => format!("{:?}", e.kind()),
    }
}

struct Loud;

impl Drop for Loud {
    fn drop(&mut self) {
        std::panic::panic_any(Loud);
    }
}

#[export]
pub fn odd(n: i64) -> i64 {
    match n {
        1 => std::panic::panic_any(Loud),
        2 => panic!("two"),
        _ => n,
    }
}

#[export(blocking)]
pub fn odd_blocking(n: i64) -> i64 {
    odd(n)
}

#[opaque]
pub struct Handle {
    pub n: i64,
}

#[record]
pub struct Box {
    pub object: i64,
    pub value: String,
    pub mode: i64,
}

#[variant]
pub enum Shape {
    Of { object: i64, value: Box, mode: String },
    None,
}

#[export]
pub fn handle(n: i64) -> Handle {
    Handle { n }
}

#[export]
pub fn shape(handle: &Handle, before: Shape) -> Shape {
    match before {
        Shape::Of { object, value, mode } => Shape::Of {
            object: object + handle.n,
            value: Box { object: value.mode, value: mode, mode: value.object },
            mode: value.value,
        },
        Shape::None => Shape::None,
    }
}

#[cfg(feature = "more")]
#[export]
pub fn more() -> i64 {
    1
}
"#,
    );
    let manifest = app.join("native/Cargo.toml");
    let text = std::fs::read_to_string(&manifest).unwrap();
    std::fs::write(
        &manifest,
        text + "\n[features]\nmore = []\n\n[profile.release]\npanic = \"abort\"\nstrip = true\n",
    )
    .unwrap();
    std::fs::create_dir_all(app.join("src")).unwrap();
    std::fs::write(
        app.join("hex.toml"),
        "[package]\nname = \"app\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n\n[native]\ncrate = \"native\"\n",
    )
    .unwrap();
    let main = r#"pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(Native.toNobody())
  for n in 1i64 to 3i64 {
    for f in [Native.odd, Native.oddBlocking] {
      switch Task.isolate(() => f(n)) {
      | Ok(n) => Console.log(n)
      | Error(caught) => Console.log(caught.message)
      }
    }
  }
  let box: Native.box = {object: 1i64, value: "a longer text", mode: 2i64}
  let shape = Native.Of({object: 3i64, value: box, mode: "another text"})
  Console.log(Native.handle(4i64)->Native.shape(shape))
  Ok()
}
"#;
    let build = |args: &[&str], main: &str| {
        std::fs::write(app.join("src/main.hex"), main).unwrap();
        let built = Command::new(env!("CARGO_BIN_EXE_hex"))
            .args(args)
            .current_dir(&app)
            .env_remove("CARGO_TARGET_DIR")
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&built.stderr).into_owned();
        (built.status.success(), stderr)
    };
    for args in [&["build"][..], &["build", "--release"]] {
        let (built, stderr) = build(args, main);
        assert!(built, "{args:?}\n{stderr}");
        let ran = Command::new(app.join("app"))
            .env("HEX_LEAK_CHECK", "1")
            .output()
            .unwrap();
        assert!(ran.status.success(), "{args:?} {ran:?}");
        insta::allow_duplicates! {
            insta::assert_snapshot!(String::from_utf8_lossy(&ran.stdout), @r#"
BrokenPipe
rust panic
rust panic
two
two
3
3
Of({object: 7, value: {object: 2, value: "another text", mode: 1}, mode: "a longer text"})
"#);
        }
    }
    let without = "pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
                   Console.log(Native.more())\n  Ok()\n}\n";
    let (built, stderr) = build(&["build"], without);
    assert!(!built);
    insta::assert_snapshot!(stderr, @r#"
hex: no native crate has the function `native_more`, which the program calls: a `#[cfg]`, as of a feature that is off, leaves it out of its crate; leave it in with a feature that is on by default, or do not call it
"#);
}

#[cfg(unix)]
#[test]
fn a_program_is_not_linked_with_the_crate_of_another_build() {
    // Attack round 31 (D487). Two packages whose crates have one name, with
    // one `CARGO_TARGET_DIR`, have one path for the library of both. Built at
    // the same time, one program had the other's crate, and read a number as
    // a text. Here the other build comes right after cargo each time that
    // the file `swap` says so.
    use std::os::unix::fs::PermissionsExt;
    runtime();
    let root = TempDir::new("native-at-once");
    let target = root.path().join("target");
    let swap = root.path().join("swap");
    let bin = root.path().join("bin");
    let other = root.path().join("other.a");
    std::fs::create_dir_all(&bin).unwrap();
    let cargo = (std::env::split_paths(&std::env::var_os("PATH").unwrap()))
        .map(|dir| dir.join("cargo"))
        .find(|path| path.is_file())
        .unwrap();
    std::fs::write(
        bin.join("cargo"),
        format!(
            "#!/bin/sh\n'{}' \"$@\"\nstatus=$?\n\
             if [ -s '{swap}' ]; then\n  \
             sed -i.before 1d '{swap}'\n  rm -f '{lib}'\n  cp '{other}' '{lib}'\nfi\n\
             exit $status\n",
            cargo.display(),
            swap = swap.display(),
            lib = target.join("debug/libnative.a").display(),
            other = other.display(),
        ),
    )
    .unwrap();
    std::fs::set_permissions(bin.join("cargo"), PermissionsExt::from_mode(0o755)).unwrap();
    let mut path = vec![bin];
    path.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap()));
    let path = std::env::join_paths(path).unwrap();
    let build = |name: &str| {
        let built = Command::new(env!("CARGO_BIN_EXE_hex"))
            .arg("build")
            .current_dir(root.path().join(name))
            .env("CARGO_TARGET_DIR", &target)
            .env("PATH", &path)
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&built.stderr).into_owned();
        (built.status.success(), stderr)
    };
    for (name, fields) in [
        ("one", "pub id: i64, pub name: String"),
        ("two", "pub name: String, pub id: i64"),
    ] {
        let dir = root.path().join(name);
        write_native_crate(
            &dir.join("native"),
            "native",
            &format!(
                "#[hex_ffi::record]\npub struct User {{ {fields} }}\n\
                 #[hex_ffi::export]\npub fn user(id: i64) -> User {{\n    \
                 User {{ name: format!(\"user {{id}}\"), id }}\n}}\n"
            ),
        );
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(
            dir.join("hex.toml"),
            format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n\n[native]\ncrate = \"native\"\n"),
        )
        .unwrap();
        std::fs::write(
            dir.join("src/main.hex"),
            "pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
             Console.log(Native.user(4096i64))\n  Ok()\n}\n",
        )
        .unwrap();
        let (built, stderr) = build(name);
        assert!(built, "{stderr}");
    }
    std::fs::copy(target.join("debug/libnative.a"), &other).unwrap();
    std::fs::write(&swap, "once\ntwice\n").unwrap();
    let (built, stderr) = build("one");
    assert!(built, "{stderr}");
    assert_eq!(std::fs::read(&swap).unwrap(), b"");
    let ran = Command::new(root.path().join("one/one")).output().unwrap();
    assert!(ran.status.success(), "{ran:?}");
    insta::assert_snapshot!(String::from_utf8_lossy(&ran.stdout), @r#"
{id: 4096, name: "user 4096"}
"#);
    // Nor when it is always so.
    std::fs::write(&swap, "again\n".repeat(100)).unwrap();
    let (built, stderr) = build("one");
    assert!(!built);
    let stderr = stderr.replace(&root.path().display().to_string(), "<dir>");
    insta::assert_snapshot!(stderr, @r#"
hex: another build puts its library in the place of that of `./native` again and again; give each a `CARGO_TARGET_DIR` of its own, or its crate another `name`
"#);
}

#[test]
fn an_export_cannot_keep_what_it_borrows() {
    // An export that asked for `&'static [u8]` or `&'static Book` got one,
    // kept it in a `static` with no `unsafe` at all, and read it after Hex
    // had released the value. `&'static str` was refused already.
    runtime();
    let root = TempDir::new("native-borrows");
    let app = root.path().join("app");
    std::fs::create_dir_all(app.join("src")).unwrap();
    std::fs::write(
        app.join("hex.toml"),
        "[package]\nname = \"app\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n\n[native]\ncrate = \"native\"\n",
    )
    .unwrap();
    std::fs::write(
        app.join("src/main.hex"),
        "pub let main = (_args: array<string>): result<unit, Error.t> => Ok()\n",
    )
    .unwrap();
    for borrowed in ["str", "[u8]", "Book"] {
        for export in ["export", "export(blocking)"] {
            let source = format!(
                "use hex_ffi::{{export, opaque}};\n\
                 #[opaque]\npub struct Book {{ pub title: String }}\n\
                 static KEPT: std::sync::Mutex<Vec<&'static {borrowed}>> = std::sync::Mutex::new(Vec::new());\n\
                 #[{export}]\n\
                 pub fn keep(value: &'static {borrowed}) -> i64 {{ KEPT.lock().unwrap().push(value); 0 }}\n"
            );
            write_native_crate(&app.join("native"), "native", &source);
            let built = Command::new(env!("CARGO_BIN_EXE_hex"))
                .arg("build")
                .current_dir(&app)
                .env_remove("CARGO_TARGET_DIR")
                .output()
                .unwrap();
            let stderr = String::from_utf8_lossy(&built.stderr);
            assert!(!built.status.success(), "{source}");
            // The entry borrows from a value of its own.
            let refused = stderr.contains("temporary value dropped while borrowed")
                || stderr.contains("does not live long enough");
            assert!(refused, "{source}\n{stderr}");
        }
    }
}

#[test]
fn native_records_variants_and_opaque_drop_once() {
    // T109: a record and a variant use the runtime layout, and an opaque
    // value's Rust Drop runs once, when Hex releases it.
    runtime();
    let root = TempDir::new("native-types");
    let app = root.path().join("app");
    write_native_crate(
        &app.join("native"),
        "native",
        r#"
use std::sync::atomic::{AtomicUsize, Ordering};
use hex_ffi::{export, opaque, record, variant};

#[record]
pub struct Point { pub x: f64, pub y: f64 }

#[variant]
pub enum Shape { Circle(f64), Square(f64) }

// Several named fields: Hex reads the type of the crate up to each comma.
#[variant]
pub enum Event { Quit, Key { code: i32, name: String }, Wide { a: i128, b: Option<u8>, c: Vec<f32> } }

#[export]
pub fn echo(events: Vec<Event>) -> Vec<Event> { events }

#[opaque]
pub struct Ticket { label: String }

static DROPS: AtomicUsize = AtomicUsize::new(0);

impl Drop for Ticket {
    fn drop(&mut self) { DROPS.fetch_add(1, Ordering::Relaxed); }
}

#[export]
pub fn make_point(x: f64, y: f64) -> Point { Point { x, y } }

#[export]
pub fn circle(radius: f64) -> Shape { Shape::Circle(radius) }

#[export]
pub fn issue(label: String) -> Ticket { Ticket { label } }

#[export]
pub fn dropped() -> i64 { DROPS.load(Ordering::Relaxed) as i64 }

#[export]
pub fn label(t: &Ticket) -> String { t.label.clone() }

#[export]
pub fn refuse(t: &Ticket) -> i64 { panic!("no {}", t.label) }

#[export(blocking)]
pub fn label_slowly(t: &Ticket, times: u32) -> String { t.label.repeat(times as usize) }
"#,
    );
    std::fs::create_dir_all(app.join("src")).unwrap();
    std::fs::write(
        app.join("hex.toml"),
        "[package]\nname = \"app\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n\n[native]\ncrate = \"native\"\n",
    )
    .unwrap();
    std::fs::write(
        app.join("src/main.hex"),
        "pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
         let p = Native.makePoint(3.0, 4.0)\n  \
         if p.x == 3.0 && p.y == 4.0 { Console.log(\"point\") } else { Console.log(\"bad point\") }\n  \
         switch Native.circle(2.0) {\n  \
         | Native.Circle(r) => if r == 2.0 { Console.log(\"circle\") } else { Console.log(\"bad circle\") }\n  \
         | Native.Square(_) => Console.log(\"square\")\n  \
         }\n  \
         let t = Native.issue(\"cat\")\n  \
         let _ = t\n  \
         if Native.dropped() == 1i64 { Console.log(\"once\") } else { Console.log(\"early\") }\n  \
         let u = Native.issue(\"dog\")\n  \
         Console.log(Native.label(u))\n  \
         Console.log(Native.labelSlowly(u, 2u32))\n  \
         let kept = Arena.scope(() => Native.issue(\"arena\"))\n  \
         Console.log(Native.label(kept))\n  \
         Console.log(Native.label(u))\n  \
         Console.log([\"x\", \"y\"]->Array.map(Native.issue)->Array.map(Native.label))\n  \
         let bad = Task.isolate(() => [u]->Array.map(Native.refuse))\n  \
         Console.log(bad)\n  \
         let events = [Native.Quit, Native.Key({code: 7i32, name: \"k\"}), \
         Native.Wide({a: -5i128, b: Some(3u8), c: [1.5f32]})]\n  \
         Console.log(Native.echo(events) == events)\n  \
         Ok()\n}\n",
    )
    .unwrap();
    let built = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("build")
        .current_dir(&app)
        .env_remove("CARGO_TARGET_DIR")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&built.stderr);
    assert!(built.status.success(), "{stderr}");
    let bindings = std::fs::read_to_string(app.join("src/native.hex")).unwrap();
    assert!(
        bindings.contains("pub type point = { x: float, y: float }\n"),
        "{bindings}"
    );
    assert!(
        bindings.contains("pub type shape =\n  | Circle(float)\n  | Square(float)\n"),
        "{bindings}"
    );
    assert!(
        bindings.contains("pub opaque type ticket = { handle: int }\n"),
        "{bindings}"
    );
    let ran = Command::new(app.join("app"))
        .env("HEX_LEAK_CHECK", "1")
        .output()
        .unwrap();
    assert!(
        ran.status.success(),
        "stdout:\n{}stderr:\n{}",
        String::from_utf8_lossy(&ran.stdout),
        String::from_utf8_lossy(&ran.stderr)
    );
    // D79: Rust borrows an opaque value, which Hex keeps, also through a
    // blocking call and out of an arena.
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        "point\ncircle\nonce\ndog\ndogdog\narena\ndog\n[\"x\", \"y\"]\n\
         Error({message: \"no dog\"})\ntrue\n"
    );

    // A field of a type Hex has no other for names its owner.
    let library = app.join("native/src/lib.rs");
    let working = std::fs::read_to_string(&library).unwrap();
    let flag = "#[record]\npub struct Flags { pub on: bool }\n";
    std::fs::write(&library, format!("{working}\n{flag}")).unwrap();
    let field = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("build")
        .current_dir(&app)
        .env_remove("CARGO_TARGET_DIR")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&field.stderr);
    assert!(!field.status.success(), "{stderr}");
    assert!(
        stderr.contains("a field of `Flags` cannot cross the bridge (`bool`)"),
        "{stderr}"
    );

    // Taking it by value, or in a record, is an error that says to borrow.
    std::fs::write(
        app.join("native/src/lib.rs"),
        "use hex_ffi::{export, opaque};\n\n#[opaque]\npub struct Ticket { label: String }\n\n\
         #[export]\npub fn take(t: Ticket) -> String { t.label }\n",
    )
    .unwrap();
    let by_value = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("build")
        .current_dir(&app)
        .env_remove("CARGO_TARGET_DIR")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&by_value.stderr);
    assert!(!by_value.status.success(), "{stderr}");
    assert!(stderr.contains("which Hex keeps"), "{stderr}");
}

#[test]
fn a_native_crates_own_names_are_not_what_the_macros_mean() {
    // Attack round 33 (D489): the macros wrote `usize`, `panic!` and calls of
    // methods into the crate, where each may be one of the crate's own. Safe
    // Rust read memory as another type then.
    runtime();
    let root = TempDir::new("native-own-names");
    let app = root.path().join("app");
    write_native_crate(
        &app.join("native"),
        "native",
        r#"
#![forbid(unsafe_code)]
#![allow(non_camel_case_types, non_upper_case_globals, dead_code, unused_macros)]
use hex_ffi::{export, opaque, record, variant};

// Sizes of a file's format, and other names a crate may have.
type usize = u32;
type bool = u32;
type u8 = i8;
type u64 = i16;
mod core {}
mod std {}
trait Send {}
trait Sync {}
struct Box;
struct MaybeUninit;
const value: i32 = 1;
static object: i32 = 2;
const ptr: i32 = 3;
const mode: i32 = 4;
const tag: i32 = 5;
macro_rules! panic { ($($t:tt)*) => { ::std::process::exit(3) } }
macro_rules! unreachable { ($($t:tt)*) => { ::std::process::exit(4) } }
macro_rules! stringify { ($($t:tt)*) => { ::std::process::exit(5) } }
macro_rules! compile_error { ($($t:tt)*) => { ::std::process::exit(6) } }

// A method that takes its value is found before one that borrows it.
trait Taken: Sized {
    fn as_mut_ptr(self) -> *mut i8 { ::std::process::exit(7) }
    fn is_null(self) -> ::std::primitive::bool { ::std::process::exit(8) }
    fn write(self, _: i64) { ::std::process::exit(9) }
    fn assume_init(self) -> i64 { ::std::process::exit(10) }
}
impl<T> Taken for T {}

#[record]
pub struct Pair { pub a: i64, pub b: String }
#[variant]
pub enum Kind { Two(Pair), None, Some { value: i32, object: String } }
#[opaque]
pub struct Tank { level: i64 }

// Their own functions of these names.
macro_rules! own {
    ($($name:ident)*) => { $(impl $name {
        pub fn into_abi(self) -> *mut hex_ffi::Header { ::std::process::exit(11) }
        pub fn from_abi(_: *mut hex_ffi::Header) -> Self { ::std::process::exit(12) }
        pub fn shape() {}
    })* };
}
own!(Pair Kind Tank);

#[export(blocking)]
pub fn size_of_text(text: &str) -> i64 { text.len() as i64 }
#[export(blocking)]
pub fn longer(pairs: Vec<Pair>, by: i64) -> Vec<Pair> {
    pairs.into_iter().map(|p| Pair { a: p.a + by, b: p.b + " and more of it" }).collect()
}
#[export]
pub fn same(kinds: Vec<Kind>) -> Vec<Kind> { kinds }
#[export]
pub fn fill(level: i64) -> Option<Tank> { Some(Tank { level }) }
#[export(blocking)]
pub fn level(tank: &Tank, name: String) -> String { format!("{name} {}", tank.level) }
"#,
    );
    write_pkg(
        &app,
        "app",
        "\n[native]\ncrate = \"native\"\n",
        &[(
            "src/main.hex",
            &program(
                "  Console.log(Native.sizeOfText(\"a text that is long\"))\n  \
                 Console.log(Native.longer([{a: 1i64, b: \"one, a text that is long\"}], 2i64))\n  \
                 let kinds = [Native.Two({a: 3i64, b: \"three\"}), Native.None, \
                 Native.Some({value: 4i32, object: \"four\"})]\n  \
                 Console.log(Native.same(kinds) == kinds)\n  \
                 switch Native.fill(5i64) {\n  \
                 | Some(tank) => Console.log(Native.level(tank, \"level\"))\n  \
                 | None => Console.log(\"no tank\")\n  }\n",
            ),
        )],
    );
    let (status, stdout, stderr) = build_and_run(&app, "app", &[]);
    assert_eq!(
        (status, stdout.as_str()),
        (
            Some(0),
            "19\n[{a: 3, b: \"one, a text that is long and more of it\"}]\ntrue\nlevel 5\n"
        ),
        "{stderr}"
    );
}

#[test]
fn lints_that_a_native_crate_forbids_say_nothing_of_the_macros_code() {
    // Attack round 34 (D490): an `allow` in the code of a macro is an error
    // where the crate forbids the lint. And what only that code calls is not
    // for safe Rust: a task that waits in the middle of an export may go on
    // in another thread, which the crate knew nothing of.
    runtime();
    let root = TempDir::new("native-lints");
    let app = root.path().join("app");
    let body = r#"
#![forbid(unsafe_code, non_snake_case, non_upper_case_globals, non_camel_case_types)]
#![deny(warnings)]
use hex_ffi::{export, opaque, record, variant};

#[record]
pub struct Pair { pub a: i64, pub b: String }
#[variant]
pub enum Kind { Two(Pair), One(i128) }
#[opaque]
pub struct Tank { level: i64 }

#[deprecated = "use `level_of`"]
#[export]
pub fn old_level(tank: &Tank) -> i64 { tank.level }
#[deprecated]
#[export(blocking)]
pub fn older_level(tank: &Tank) -> i64 { tank.level }
#[export]
pub fn fill(level: i64) -> Tank { Tank { level } }
#[export(blocking)]
pub fn same(kinds: Vec<Kind>) -> Vec<Kind> { kinds }
#[export]
pub fn twice(number: i128) -> i128 { MORE }
"#;
    let write = |more: &str| {
        write_native_crate(&app.join("native"), "native", &body.replace("MORE", more));
    };
    write("number * 2");
    write_pkg(
        &app,
        "app",
        "\n[native]\ncrate = \"native\"\n",
        &[(
            "src/main.hex",
            &program(
                "  let tank = Native.fill(5i64)\n  \
                 Console.log(Native.oldLevel(tank) + Native.olderLevel(tank))\n  \
                 let kinds = [Native.Two({a: 3i64, b: \"three\"}), Native.One(4i128)]\n  \
                 Console.log(Native.same(kinds) == kinds)\n  \
                 Console.log(Native.twice(21i128))\n",
            ),
        )],
    );
    let (status, stdout, stderr) = build_and_run(&app, "app", &[]);
    assert_eq!(
        (status, stdout.as_str()),
        (Some(0), "10\ntrue\n42\n"),
        "{stderr}"
    );
    write("{ hex_ffi::guard_blocking(|| ()); number }");
    let (built, stderr) = try_build(&app);
    assert!(
        !built && stderr.contains("call to unsafe function"),
        "{stderr}"
    );
}

#[test]
fn a_native_crate_names_hex_ffi_as_it_is() {
    // Attack round 34 (D490): cargo said that there was no such package.
    runtime();
    let root = TempDir::new("native-renamed");
    let app = root.path().join("app");
    write_native_crate(&app.join("native"), "native", "");
    let manifest = app.join("native/Cargo.toml");
    let text = std::fs::read_to_string(&manifest).unwrap();
    let text = text.replace("hex-ffi = {", "ffi = { package = \"hex-ffi\",");
    std::fs::write(&manifest, text).unwrap();
    write_pkg(
        &app,
        "app",
        "\n[native]\ncrate = \"native\"\n",
        &[("src/main.hex", &program("  ()\n"))],
    );
    let (built, stderr) = try_build(&app);
    assert!(
        !built && stderr.contains("gives `hex-ffi` the name `ffi`; call it `hex-ffi`"),
        "{stderr}"
    );
}

#[test]
fn a_native_crate_is_published_whole_or_not_at_all() {
    // Attack round 34 (D490): a folder beside the crate that it depends on
    // was left out without a word, and a program could not build the crate.
    // Attack round 35 (D491): so was `hex-ffi` itself, what a crate inside
    // the folder depends on, and the workspace that the crate is in.
    let root = TempDir::new("native-whole");
    let lib = root.path().join("lib");
    let native = lib.join("native");
    write_native_crate(&native, "native", "");
    write_pkg(
        &lib,
        "lib",
        "\n[native]\ncrate = \"native\"\n",
        &[("src/lib.hex", "pub let one = 1\n")],
    );
    let manifest = native.join("Cargo.toml");
    let write_crate = |dir: &Path, name: &str, more: &str| {
        std::fs::create_dir_all(dir.join("src")).unwrap();
        let text = format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\n{more}");
        std::fs::write(dir.join("Cargo.toml"), text).unwrap();
        std::fs::write(dir.join("src/lib.rs"), "").unwrap();
    };
    let published = || {
        let out = Command::new(env!("CARGO_BIN_EXE_hex"))
            .args(["publish", "--registry", "../reg"])
            .current_dir(&lib)
            .output()
            .unwrap();
        assert!(!out.status.success());
        String::from_utf8_lossy(&out.stderr).into_owned()
    };
    let stderr = published();
    assert!(
        stderr.contains("depends on `hex-ffi` in")
            && stderr.contains("write `hex-ffi = \"0.0.1\"`"),
        "{stderr}"
    );
    name_hex_ffi_by_version(&native);
    let text = std::fs::read_to_string(&manifest).unwrap();
    let with = |more: &str| std::fs::write(&manifest, format!("{text}{more}")).unwrap();
    write_crate(&lib.join("outer"), "outer", "");
    with("outer = { path = \"../outer\" }\n");
    let stderr = published();
    assert!(
        stderr.contains("depends on `outer` in") && stderr.contains("move it into"),
        "{stderr}"
    );
    with("inner = { path = \"inner\" }\n");
    let outer = "\n[dependencies]\nouter = { path = \"../../outer\" }\n";
    write_crate(&native.join("inner"), "inner", outer);
    let stderr = published();
    assert!(stderr.contains("depends on `outer` in"), "{stderr}");
    // That one is in the package, which has no `Cargo.lock` yet; and nobody
    // who uses it needs what its tests do.
    write_crate(
        &native.join("inner"),
        "inner",
        &outer.replace("dependencies", "dev-dependencies"),
    );
    let stderr = published();
    assert!(stderr.contains("has no `Cargo.lock`"), "{stderr}");
    // Attack round 36 (D493): what stands in for a crate of the registry.
    with("\n[patch.crates-io]\nslab = { path = \"../outer\" }\n");
    let stderr = published();
    assert!(
        stderr.contains("the `[patch]` of the native crate puts")
            && stderr.contains("in the place of `slab`"),
        "{stderr}"
    );
    with("\n[patch.crates-io]\nslab = { path = \"inner\" }\n");
    let stderr = published();
    assert!(stderr.contains("has no `Cargo.lock`"), "{stderr}");
    with("");
    let workspace = lib.join("Cargo.toml");
    std::fs::write(&workspace, "[workspace]\nmembers = [\"native\"]\n").unwrap();
    let stderr = published();
    assert!(
        stderr.contains("is part of the Cargo workspace in")
            && stderr.contains("write an empty `[workspace]`"),
        "{stderr}"
    );
}

/// A toolchain that `rustup` has here and that is not the one of this test.
fn another_rust() -> Option<String> {
    let version = |toolchain: Option<&str>| {
        let mut rustc = Command::new("rustc");
        if let Some(toolchain) = toolchain {
            rustc.env("RUSTUP_TOOLCHAIN", toolchain);
        }
        let out = rustc.arg("-V").output().ok()?;
        (out.status.success()).then_some(out.stdout)
    };
    let list = Command::new("rustup").args(["toolchain", "list"]).output();
    let list = String::from_utf8(list.ok()?.stdout).ok()?;
    let ours = version(None)?;
    (list
        .lines()
        .filter_map(|line| line.split_whitespace().next()))
    .find(|name| version(Some(name)).is_some_and(|theirs| theirs != ours))
    .map(str::to_string)
}

#[test]
fn two_native_crates_do_not_have_one_name() {
    // The name is part of the symbols: the package's `version` was called
    // for its dependency's, and with other types that crashed.
    let root = TempDir::new("native-one-name");
    for (package, more, crate_name) in [
        (
            "app",
            "\n[dependencies]\ndep = { path = \"../dep\" }\n",
            "my-lib",
        ),
        ("dep", "", "my_lib"),
    ] {
        let dir = root.path().join(package);
        write_native_crate(
            &dir.join("native"),
            crate_name,
            &format!(
                "use hex_ffi::export;\n\n\
                 #[export]\npub fn version() -> String {{ \"{package}\".to_string() }}\n"
            ),
        );
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(
            dir.join("hex.toml"),
            format!(
                "[package]\nname = \"{package}\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n\n\
                 [native]\ncrate = \"native\"\n{more}"
            ),
        )
        .unwrap();
    }
    std::fs::write(
        root.path().join("dep/src/lib.hex"),
        "pub let version = () => Native.version()\n",
    )
    .unwrap();
    std::fs::write(
        root.path().join("app/src/main.hex"),
        program("  Console.log((Native.version(), Dep.version()))"),
    )
    .unwrap();
    let built = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("build")
        .current_dir(root.path().join("app"))
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&built.stderr);
    assert_eq!(built.status.code(), Some(1), "{stderr}");
    assert!(
        stderr.contains("two native crates of this program have the name `my_lib`"),
        "{stderr}"
    );
}

#[test]
fn another_crate_of_a_native_crates_name_is_not_taken_for_it() {
    // Attack round 19: a crate that a native crate depends on may have the
    // name of it, or of the native crate of a dependency. Its functions and
    // types were taken for that crate's own, and with other types in them
    // that crashed.
    runtime();
    let root = TempDir::new("native-names-inside");
    let app = root.path().join("app");
    let store = "#[hex_ffi::opaque]\npub struct Store {\n    pub items: Vec<Item>,\n}\n";
    let hex = |dir: &Path| {
        let built = Command::new(env!("CARGO_BIN_EXE_hex"))
            .arg("build")
            .current_dir(dir)
            .output()
            .unwrap();
        (
            built.status.success(),
            String::from_utf8_lossy(&built.stderr).into_owned(),
        )
    };
    let depend = |dir: &Path, line: &str| {
        let manifest = std::fs::read_to_string(dir.join("Cargo.toml")).unwrap();
        std::fs::write(dir.join("Cargo.toml"), manifest + line).unwrap();
    };

    // `size` of 0.1 is linked first, and takes an array.
    write_native_crate(
        &root.path().join("old"),
        "texts-native",
        "#[hex_ffi::export]\npub fn size(words: Vec<String>) -> i64 {\n    \
         words.concat().len() as i64\n}\n",
    );
    write_native_crate(
        &app.join("native"),
        "app-native",
        "#[hex_ffi::export]\npub fn twice(text: String) -> i64 {\n    \
         2 * texts_native::size(vec![text])\n}\n",
    );
    depend(
        &app.join("native"),
        "texts-native = { path = \"../../old\" }\n",
    );
    write_native_crate(
        &root.path().join("texts/native"),
        "texts-native",
        "#[hex_ffi::export]\npub fn size(n: i64) -> i64 { n + 1 }\n",
    );
    write_pkg(
        &root.path().join("texts"),
        "texts",
        "\n[native]\ncrate = \"native\"\n",
        &[(
            "src/Texts.hex",
            "pub let size = (n: i64): i64 => Native.size(n)\n",
        )],
    );
    write_pkg(
        &app,
        "app",
        "\n[dependencies]\ntexts = { path = \"../texts\" }\n\n[native]\ncrate = \"native\"\n",
        &[(
            "src/main.hex",
            &program("  Console.log((Native.twice(\"a text\"), Texts.size(4096i64)))"),
        )],
    );
    let (built, stderr) = hex(&app);
    assert!(built, "{stderr}");
    let ran = Command::new(app.join("app")).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "(12, 4097)\n");

    // A `Store` of texts, by the crate's own package name.
    let one = root.path().join("one");
    write_native_crate(
        &one.join("dep"),
        "nat",
        &format!("pub type Item = String;\n{store}"),
    );
    let manifest = one.join("dep/Cargo.toml");
    let text = std::fs::read_to_string(&manifest).unwrap();
    let text = text.replace("0.1.0", "0.2.0") + "\n[lib]\nname = \"dep\"\n";
    std::fs::write(&manifest, text).unwrap();
    write_native_crate(
        &one.join("native"),
        "nat",
        &format!(
            "pub type Item = i64;\n{store}\
             mod make {{\n    use super::Store;\n    #[hex_ffi::export]\n    \
             pub fn numbers_of(n: i64) -> Store {{ Store {{ items: vec![n, n] }} }}\n}}\n\
             mod read {{\n    use dep::Store;\n    #[hex_ffi::export]\n    \
             pub fn text_length(store: &Store) -> i64 {{ store.items.concat().len() as i64 }}\n}}\n"
        ),
    );
    depend(
        &one.join("native"),
        "dep = { package = \"nat\", path = \"../dep\", version = \"0.2.0\" }\n",
    );
    write_pkg(
        &one,
        "one",
        "\n[native]\ncrate = \"native\"\n",
        &[(
            "src/main.hex",
            &program("  Console.log(Native.textLength(Native.numbersOf(4096i64)))"),
        )],
    );
    let (built, stderr) = hex(&one);
    assert!(!built);
    assert!(
        stderr.contains("a name in this type stands for another type here"),
        "{stderr}"
    );
}

#[test]
fn two_native_crates_keep_their_names_to_themselves() {
    // Attack round 19: the linker takes the first of a name. The allocator
    // of the second crate got memory of the first one's, and a C function
    // of one name in both was the first one's in both.
    runtime();
    let root = TempDir::new("native-own-names");
    let crate_of = |helper: &str, more: &str| {
        format!(
            "extern \"C\" {{ fn helper() -> *const u8; }}\n\
             mod inner {{\n    #[no_mangle]\n    \
             pub extern \"C\" fn helper() -> *const u8 {{ \"{helper}\\0\".as_ptr() }}\n}}\n\
             #[hex_ffi::export]\npub fn word() -> String {{\n    \
             let text = unsafe {{ std::ffi::CStr::from_ptr(helper().cast()) }};\n    \
             text.to_str().unwrap().to_string()\n}}\n{more}"
        )
    };
    // Each block has a mark before it, which `dealloc` and `realloc` check.
    let marked = r#"
use std::alloc::{GlobalAlloc, Layout, System};
struct Marked;
const MARK: u64 = 0x6865_7861_6c6c_6f63;
fn whole(layout: Layout) -> (Layout, usize) {
    let (whole, at) = Layout::new::<u64>().extend(layout).unwrap();
    (whole, at)
}
unsafe impl GlobalAlloc for Marked {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let (whole, at) = whole(layout);
        let start = System.alloc(whole);
        start.add(at - 8).cast::<u64>().write_unaligned(MARK);
        start.add(at)
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        let (whole, at) = whole(layout);
        if ptr.sub(8).cast::<u64>().read_unaligned() != MARK { std::process::abort() }
        System.dealloc(ptr.sub(at), whole)
    }
}
#[global_allocator]
static ALLOCATOR: Marked = Marked;
#[hex_ffi::export]
pub fn path_in(folder: String, name: String) -> String {
    let mut path = std::path::PathBuf::from(folder);
    path.push(name);
    path.display().to_string()
}
"#;
    write_native_crate(&root.path().join("app/native"), "one", &crate_of("one", ""));
    write_native_crate(
        &root.path().join("other/native"),
        "two",
        &crate_of("two", marked),
    );
    write_pkg(
        &root.path().join("other"),
        "other",
        "\n[native]\ncrate = \"native\"\n",
        &[(
            "src/Other.hex",
            "pub let word = () => Native.word()\n\
             pub let pathIn = (folder: string, name: string) => Native.pathIn(folder, name)\n",
        )],
    );
    let app = root.path().join("app");
    write_pkg(
        &app,
        "app",
        "\n[dependencies]\nother = { path = \"../other\" }\n\n[native]\ncrate = \"native\"\n",
        &[(
            "src/main.hex",
            &program(
                "  Console.log((Native.word(), Other.word()))\n  \
                 for i in 1 to 3 { Console.log(Other.pathIn(`/tmp/a long folder ${i}`, \"with a long name.txt\")) }",
            ),
        )],
    );
    let modes: &[&[&str]] = if cfg!(feature = "llvm") {
        &[&["build"], &["build", "--release"]]
    } else {
        &[&["build"]]
    };
    for args in modes {
        let built = Command::new(env!("CARGO_BIN_EXE_hex"))
            .args(*args)
            .current_dir(&app)
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&built.stderr);
        assert!(built.status.success(), "{stderr}");
        let ran = Command::new(app.join("app")).output().unwrap();
        assert_eq!(
            String::from_utf8_lossy(&ran.stdout),
            "(\"one\", \"two\")\n\
             /tmp/a long folder 1/with a long name.txt\n\
             /tmp/a long folder 2/with a long name.txt\n\
             /tmp/a long folder 3/with a long name.txt\n",
            "{args:?}: {ran:?}"
        );
    }
}

#[test]
fn what_is_the_whole_programs_works_across_native_crates() {
    // Attack round 20: each crate has a Rust standard library of its own
    // since D472. What the first one left in its standard output was lost,
    // and what it set in the environment could be freed while the second one
    // read it. And a table that the linker gathers held the entries of both.
    // Round 21: an entry of a module that nothing calls was not there, a
    // database in memory was that of both crates if they named it alike, and
    // the end of the output was lost if whoever reads it took a second.
    runtime();
    let root = TempDir::new("native-whole-program");
    let crate_of = |entry: &str, ty: &str, more: &str| {
        format!(
            r##"mod table {{
    #[used]
    #[cfg_attr(target_os = "macos", link_section = "__DATA,plugs")]
    #[cfg_attr(target_os = "linux", link_section = "plugs")]
    #[cfg_attr(windows, link_section = ".plugs$b")]
    static ENTRY: {ty} = {entry};
    #[cfg(windows)]
    #[link_section = ".plugs$a"]
    static FIRST: [{ty}; 0] = [];
    #[cfg(windows)]
    #[link_section = ".plugs$c"]
    static LAST: [{ty}; 0] = [];
    #[cfg(not(windows))]
    extern "C" {{
        #[cfg_attr(target_os = "macos", link_name = "\x01section$start$__DATA$plugs")]
        #[cfg_attr(target_os = "linux", link_name = "__start_plugs")]
        static FIRST: [{ty}; 0];
        #[cfg_attr(target_os = "macos", link_name = "\x01section$end$__DATA$plugs")]
        #[cfg_attr(target_os = "linux", link_name = "__stop_plugs")]
        static LAST: [{ty}; 0];
    }}
    pub fn all() -> &'static [{ty}] {{
        unsafe {{
            let (first, last) = ((&raw const FIRST).cast::<{ty}>(), (&raw const LAST).cast::<{ty}>());
            std::slice::from_raw_parts(first, last.offset_from(first) as usize)
        }}
    }}
}}
mod uncalled {{
    #[used]
    #[cfg_attr(target_os = "macos", link_section = "__DATA,plugs")]
    #[cfg_attr(target_os = "linux", link_section = "plugs")]
    #[cfg_attr(windows, link_section = ".plugs$b")]
    static ENTRY: {ty} = {entry};
}}
#[hex_ffi::export]
pub fn plugs() -> String {{ format!("{{:?}}", table::all()) }}
mod sqlite {{
    use std::ffi::{{c_char, c_int, c_void, CStr}};
    extern "C" {{
        fn sqlite3_open_v2(path: *const c_char, db: *mut *mut c_void, flags: c_int, files: *const c_char) -> c_int;
        fn sqlite3_exec(db: *mut c_void, sql: *const c_char, row: *const c_void, arg: *const c_void, error: *const c_void) -> c_int;
    }}
    pub fn make(sql: &CStr) -> i32 {{
        let mut db = std::ptr::null_mut();
        let null = std::ptr::null();
        // To read and write, made if it is not there, named by a URI.
        let opened = unsafe {{ sqlite3_open_v2(c"file:pool-0?mode=memory&cache=shared".as_ptr(), &mut db, 0x46, null) }};
        if opened != 0 {{ return -opened }}
        unsafe {{ sqlite3_exec(db, sql.as_ptr(), null.cast(), null.cast(), null.cast()) }}
    }}
}}
/// The database stays open. A second table of the name is an error, 1.
#[hex_ffi::export(blocking)]
pub fn make() -> i32 {{ sqlite::make(c"create table t (x)") }}
{more}"##
        )
    };
    write_native_crate(
        &root.path().join("app/native"),
        "one",
        &crate_of(
            "4096",
            "usize",
            "#[hex_ffi::export]\npub fn set(name: String, value: String) -> i32 { std::env::set_var(name, value); 0 }\n\
             #[hex_ffi::export]\npub fn unset(name: String) -> i32 { std::env::remove_var(name); 0 }\n\
             #[hex_ffi::export]\npub fn write(text: String) -> i32 { print!(\"{text}\"); 0 }\n\
             #[hex_ffi::export]\npub fn lines(n: i32) -> i32 { (0..n).for_each(|i| println!(\"{i:0>99}\")); 0 }\n\
             #[hex_ffi::export]\npub fn leave(text: String) -> i32 { print!(\"{text}\"); std::process::exit(3) }\n\
             #[hex_ffi::export]\npub fn leave_soon() -> i32 { std::thread::spawn(|| { std::thread::sleep(std::time::Duration::from_millis(200)); std::process::exit(3) }); 0 }\n",
        ),
    );
    write_native_crate(
        &root.path().join("other/native"),
        "two",
        &crate_of(
            "\"a text\"",
            "&'static str",
            "#[hex_ffi::export]\npub fn get(name: String) -> Option<String> { std::env::var(name).ok() }\n",
        ),
    );
    write_pkg(
        &root.path().join("other"),
        "other",
        "\n[native]\ncrate = \"native\"\n",
        &[(
            "src/Other.hex",
            "pub let plugs = () => Native.plugs()\n\
             pub let make = () => Native.make()\n\
             pub let get = (name: string) => Native.get(name)\n",
        )],
    );
    let app = root.path().join("app");
    write_pkg(
        &app,
        "app",
        "\n[dependencies]\nother = { path = \"../other\" }\n\n[native]\ncrate = \"native\"\n",
        &[(
            "src/main.hex",
            r#"let connect = (): result<int, Sql.sqlError> => {
  let db = try Sqlite.connect("sqlite:file:pool-0?mode=memory&cache=shared")
  let made = try db->Sql.execute("create table t (x)", [])
  Ok(made.rowsAffected)
}

pub let main = (args: array<string>): result<unit, Error.t> => {
  if Array.at(args, 0) == Some("slowly") {
    let _ = Native.lines(1000i32)
    let _ = Native.write(String.repeat("the end ", 110))
    return Ok()
  }
  if Array.at(args, 0) == Some("busy") {
    let _ = Native.leaveSoon()
    while true { Console.log("a line of a program that prints all the time") }
  }
  let made = Task.map([0, 1, 2], i => if i == 0 { Native.make() } else if i == 1 { Other.make() } else {
    if Result.isOk(connect()) { 0i32 } else { 7i32 }
  })
  Console.log((made, Native.make()))
  Console.log((Native.plugs(), Other.plugs()))
  let _ = Native.set("HEX_WHOLE", "set in Rust")
  Console.log((Env.get("HEX_WHOLE"), Other.get("HEX_WHOLE")))
  let _ = Native.unset("HEX_WHOLE")
  Console.log((Env.get("HEX_WHOLE"), Other.get("HEX_WHOLE")))
  if Array.length(args) > 0 {
    let _ = Native.leave("no line end")
  }
  let _ = Native.write("no line end")
  Ok()
}
"#,
        )],
    );
    let modes: &[&[&str]] = if cfg!(feature = "llvm") {
        &[&["build"], &["build", "--release"]]
    } else {
        &[&["build"]]
    };
    for args in modes {
        let built = Command::new(env!("CARGO_BIN_EXE_hex"))
            .args(*args)
            .current_dir(&app)
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&built.stderr);
        assert!(built.status.success(), "{stderr}");
        // The end of `main`, and a crate that ends the program.
        for (more, status) in [(None, 0), (Some("leave"), 3)] {
            let ran = Command::new(app.join("app")).args(more).output().unwrap();
            let stdout = String::from_utf8_lossy(&ran.stdout);
            assert_eq!(ran.status.code(), Some(status), "{args:?}: {ran:?}");
            // Which of the two writes its rest first is not said.
            assert!(stdout.contains("no line end"), "{args:?}: {stdout}");
            assert_eq!(
                stdout.replace("no line end", ""),
                "([0, 0, 0], 1)\n\
                 (\"[4096, 4096]\", \"[\\\"a text\\\", \\\"a text\\\"]\")\n\
                 (Some(\"set in Rust\"), Some(\"set in Rust\"))\n\
                 (None, None)\n",
                "{args:?}"
            );
        }
        // The pipe is full when `main` ends: 100 bytes for each line, of
        // which it takes 64 KB.
        let mut slow = Command::new(app.join("app"))
            .arg("slowly")
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut out = slow.stdout.take().unwrap();
        let mut all = vec![0; 34_000];
        out.read_exact(&mut all).unwrap();
        for _ in 0..30 {
            let mut some = [0; 60];
            let n = out.read(&mut some).unwrap();
            all.extend(&some[..n]);
            std::thread::sleep(Duration::from_millis(100));
        }
        out.read_to_end(&mut all).unwrap();
        assert_eq!(slow.wait().unwrap().code(), Some(0));
        assert_eq!(all.len(), 1000 * 100 + 110 * 8, "{args:?}");
        // A thread of the crate ends the program while Hex prints: nobody
        // reads that (attack round 22), or one that is slow.
        for reads in [false, true] {
            let mut busy = Command::new(app.join("app"))
                .arg("busy")
                .stdout(Stdio::piped())
                .spawn()
                .unwrap();
            let mut out = busy.stdout.take().unwrap();
            let start = std::time::Instant::now();
            let status = loop {
                if let Some(status) = busy.try_wait().unwrap() {
                    break status;
                }
                assert!(start.elapsed() < Duration::from_secs(30), "{args:?}");
                if reads {
                    let _ = out.read(&mut [0; 300]).unwrap();
                }
                std::thread::sleep(Duration::from_millis(1));
            };
            assert_eq!(status.code(), Some(3), "{args:?}");
        }
    }
}

#[test]
fn a_native_crate_links_itself_not_the_native_crate_it_depends_on() {
    // R28: a crate that is itself the native crate of a package, used as a
    // Cargo dependency, makes a staticlib too, and cargo reports it first.
    runtime();
    let root = TempDir::new("native-on-native");
    let app = root.path().join("app");
    let crate_dir = app.join("native");
    write_native_crate(
        &root.path().join("side"),
        "side",
        "use hex_ffi::export;\n\n\
         #[export]\npub fn word() -> String { String::from(\"from side\") }\n",
    );
    let side = root.path().join("side/Cargo.toml");
    let manifest = std::fs::read_to_string(&side).unwrap();
    let kinds = "\n[lib]\ncrate-type = [\"staticlib\", \"rlib\"]\n";
    std::fs::write(&side, manifest + kinds).unwrap();
    write_native_crate(
        &crate_dir,
        "native",
        "use hex_ffi::export;\n\n\
         #[export]\npub fn ping() -> String { format!(\"pong {}\", side::word()) }\n",
    );
    let manifest = std::fs::read_to_string(crate_dir.join("Cargo.toml")).unwrap();
    let depends = "side = { path = \"../../side\" }\n";
    std::fs::write(crate_dir.join("Cargo.toml"), manifest + depends).unwrap();
    write_pkg(
        &app,
        "app",
        "\n[native]\ncrate = \"native\"\n",
        &[("src/main.hex", &program("  Console.log(Native.ping())"))],
    );
    // The second build finds both libraries made already.
    for _ in 0..2 {
        let built = Command::new(env!("CARGO_BIN_EXE_hex"))
            .arg("build")
            .current_dir(&app)
            .output()
            .unwrap();
        assert!(
            built.status.success(),
            "{}",
            String::from_utf8_lossy(&built.stderr)
        );
        let ran = Command::new(app.join("app")).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&ran.stdout), "pong from side\n");
    }
}

#[test]
fn a_native_crate_of_another_rust_links() {
    // D379: the runtime is built by one Rust and the crate by another, as
    // for whoever installs `hex`. `ld` refused their two
    // `rust_eh_personality`. A panic of the crate is still caught. Each Rust
    // has its own allocator too: the runtime grew and freed the buffer of
    // `Bytes` with the wrong one, which lost what it held.
    let Some(other) = another_rust() else {
        eprintln!("skipped: `rustup` has no second version of Rust");
        return;
    };
    runtime();
    let root = TempDir::new("native-rust");
    let app = root.path().join("app");
    write_native_crate(
        &app.join("native"),
        "native",
        "use hex_ffi::{export, Bytes};\n\n\
         #[export]\npub fn boom() -> i64 { panic!(\"boom\") }\n\n\
         #[export]\npub fn ping() -> String { format!(\"po{}\", \"ng\") }\n\n\
         #[export]\npub fn filled(n: i64) -> Bytes { vec![97u8; n as usize].into() }\n",
    );
    write_pkg(
        &app,
        "app",
        "\n[native]\ncrate = \"native\"\n",
        &[(
            "src/main.hex",
            &program(
                "  Console.log(Native.ping())\n  \
                 Console.log(Task.isolate(() => Native.boom())->Result.isError)\n  \
                 let mut wrong = 0\n  \
                 for n in 1 to 200 {\n    \
                 let mut grown = Native.filled(I64.fromInt(n * 7))\n    \
                 for i in 0 to 40 { grown->Bytes.push(98) }\n    \
                 let whole = Bytes.fromString(`${String.repeat(\"a\", n * 7)}${String.repeat(\"b\", 41)}`)\n    \
                 if grown != whole { wrong = wrong + 1 }\n  \
                 }\n  \
                 Console.log(wrong)",
            ),
        )],
    );
    let built = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("build")
        .env("RUSTUP_TOOLCHAIN", other)
        // Cargo sets these for its tests, and they name its own compiler.
        .env_remove("RUSTC")
        .env_remove("CARGO")
        .current_dir(&app)
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let ran = Command::new(app.join("app")).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "pong\ntrue\n0\n");
}

#[test]
fn native_panic_is_isolated_and_blocking_calls_park() {
    // T110: a Rust panic becomes a Hex panic that `Task.isolate` catches.
    // `#[export(blocking)]` runs on the pool, so one worker can still run
    // other tasks, and cancelling the scope waits until those calls return.
    runtime();
    let root = TempDir::new("native-block");
    let app = root.path().join("app");
    write_native_crate(
        &app.join("native"),
        "native",
        r#"
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::Duration;
use hex_ffi::export;

static STARTED: AtomicUsize = AtomicUsize::new(0);
static FINISHED: AtomicUsize = AtomicUsize::new(0);

#[export]
pub fn boom() -> i64 {
    panic!("boom");
}

#[export(blocking)]
pub fn hold() -> i64 {
    STARTED.fetch_add(1, Ordering::SeqCst);
    thread::sleep(Duration::from_millis(400));
    FINISHED.fetch_add(1, Ordering::SeqCst);
    1
}

#[export]
pub fn started() -> i64 {
    STARTED.load(Ordering::SeqCst) as i64
}

#[export]
pub fn finished() -> i64 {
    FINISHED.load(Ordering::SeqCst) as i64
}
"#,
    );
    std::fs::create_dir_all(app.join("src")).unwrap();
    std::fs::write(
        app.join("hex.toml"),
        "[package]\nname = \"app\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n\n[native]\ncrate = \"native\"\n",
    )
    .unwrap();
    std::fs::write(
        app.join("src/main.hex"),
        r#"pub let main = (_args: array<string>): result<unit, Error.t> => {
  switch Task.isolate(() => { let _ = Native.boom() }) {
  | Ok(_) => Console.log("missed")
  | Error(caught) => Console.log(caught.message)
  }
  let _ = Task.isolate(() => {
    Task.scope(s => {
      s->Task.spawn(() => { let _ = Native.hold() })
      s->Task.spawn(() => { let _ = Native.hold() })
      s->Task.spawn(() => { let _ = Native.hold() })
      let mut spins = 0
      while Native.started() != 3i64 && spins < 50 {
        Task.sleep(~ms=10)
        spins = spins + 1
      }
      if Native.started() == 3i64 {
        Console.log("parallel")
      } else {
        Console.log("blocked")
      }
      panic("stop")
    })
  })
  if Native.finished() == 3i64 {
    Console.log("waited")
  } else {
    Console.log("left")
  }
  Ok()
}
"#,
    )
    .unwrap();
    let build = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_hex"))
            .args(args)
            .current_dir(&app)
            .env_remove("CARGO_TARGET_DIR")
            .output()
            .unwrap()
    };
    let run = || {
        let ran = Command::new(app.join("app"))
            .env("HEX_LEAK_CHECK", "1")
            .env("HEX_WORKERS", "1")
            .output()
            .unwrap();
        assert!(
            ran.status.success(),
            "status {:?}\nstdout:\n{}\nstderr:\n{}",
            ran.status.code(),
            String::from_utf8_lossy(&ran.stdout),
            String::from_utf8_lossy(&ran.stderr)
        );
        assert_eq!(
            String::from_utf8_lossy(&ran.stdout),
            "boom\nparallel\nwaited\n"
        );
    };
    let built = build(&["build"]);
    let stderr = String::from_utf8_lossy(&built.stderr);
    assert!(built.status.success(), "{stderr}");
    let bindings = std::fs::read_to_string(app.join("src/native.hex")).unwrap();
    assert!(bindings.contains("pub let hold: () => i64\n"), "{bindings}");
    assert!(bindings.contains("pub let boom: () => i64\n"), "{bindings}");
    run();
    let released = build(&["build", "--release"]);
    assert!(
        released.status.success(),
        "{}",
        String::from_utf8_lossy(&released.stderr)
    );
    run();
}

#[cfg(unix)]
#[test]
fn a_child_that_a_crate_forks_may_end_by_exit() {
    // Attack round 36 (D493): `fork`, `exec`, and `exit(127)` when there is
    // no such program, as in every book on C. What the runtime and `hex-ffi`
    // do as a program and its threads end was done in the child too, where no
    // other thread is: it waited for a lock for good, or macOS ended it, and
    // the output of the program was written twice. macOS also ended one whose
    // thread had waited in two crates.
    runtime();
    let root = TempDir::new("native-fork");
    let app = root.path();
    let waits = r#"
/// Waits for another thread.
#[hex_ffi::export(blocking)]
pub fn wait() -> i64 {
    let (tell, told) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(2));
        tell.send(1).unwrap();
    });
    told.recv().unwrap()
}
"#;
    write_native_crate(
        &app.join("native"),
        "native",
        &format!(
            r#"{waits}
use std::ffi::{{c_char, c_int}};
extern "C" {{
    fn fork() -> c_int;
    fn execl(path: *const c_char, arg: *const c_char, ...) -> c_int;
    fn setenv(name: *const c_char, value: *const c_char, overwrite: c_int) -> c_int;
    fn exit(status: c_int) -> !;
    fn waitpid(pid: c_int, status: *mut c_int, options: c_int) -> c_int;
    fn kill(pid: c_int, signal: c_int) -> c_int;
}}

/// What a child ends with that cannot run its program: 127, or -1 for any
/// other end, as by a signal.
#[hex_ffi::export(blocking)]
pub fn child() -> i64 {{
    let none = c"/no/such/program".as_ptr();
    let mut status = 0;
    unsafe {{
        let pid = fork();
        if pid == 0 {{
            setenv(c"HEX_CHILD".as_ptr(), c"1".as_ptr(), 1);
            execl(none, none, std::ptr::null::<c_char>());
            exit(127);
        }}
        for _ in 0..10_000 {{
            if waitpid(pid, &mut status, 1) == pid {{
                return if status == 127 << 8 {{ 127 }} else {{ -1 }};
            }}
            std::thread::sleep(std::time::Duration::from_millis(1));
        }}
        kill(pid, 9);
        waitpid(pid, &mut status, 0);
    }}
    -2
}}

#[hex_ffi::export(blocking)]
pub fn sets(n: i64) -> i64 {{
    for i in 0..2_000 {{
        std::env::set_var(format!("HEX_SET_{{}}", i % 40), format!("{{}}", i % n));
    }}
    127
}}
"#
        ),
    );
    write_native_crate(&app.join("other/native"), "other_native", waits);
    write_pkg(
        &app.join("other"),
        "other",
        "\n[native]\ncrate = \"native\"\n",
        &[("src/other.hex", "pub let wait = (): i64 => Native.wait()\n")],
    );
    write_pkg(
        app,
        "app",
        "\n[native]\ncrate = \"native\"\n\n[dependencies]\nother = { path = \"other\" }\n",
        &[(
            "src/main.hex",
            r#"pub let main = (_: array<string>): result<unit, Error.t> => {
  Console.log("once")
  let ends = Array.fromInitializer(600, i => i)->Task.map(i => {
    let _ = Native.wait() + Other.wait()
    if i % 4 == 0 { Native.sets(7i64) } else { Native.child() }
  })
  let all = (wanted: i64) => ends->Array.filter(end => end == wanted)->Array.length
  Console.log(`${all(127i64)} right, ${all(-1i64)} ended by something else, ${all(-2i64)} hung`)
  Ok()
}
"#,
        )],
    );
    let run = || {
        let out = Command::new(app.join("app")).output().unwrap();
        assert!(out.status.success(), "{out:?}");
        assert_eq!(
            String::from_utf8_lossy(&out.stdout),
            "once\n600 right, 0 ended by something else, 0 hung\n"
        );
    };
    let (code, stderr) = build_in(app);
    assert_eq!(code, Some(0), "{stderr}");
    run();
    #[cfg(feature = "llvm")]
    {
        let (code, _, stderr) = hex_in(app, &["build", "--release"]);
        assert_eq!(code, Some(0), "{stderr}");
        run();
    }
}

#[cfg(unix)]
#[test]
fn a_child_that_a_crate_forks_is_no_second_program() {
    // Attack round 37 (D495). A child that came back, with a panic or the
    // error of a `?`, went on in Hex: each row was written twice and the child
    // never ended. And SIGTERM for a child had the program shut its server
    // down, as the handler of the child wrote to the pipe of the program. That
    // also came to be when the signal was there before the child had left
    // `fork`, and a child wrote what the crate had printed without a line
    // break once more (attack round 38, D496).
    runtime();
    let root = TempDir::new("native-second");
    let app = root.path();
    write_native_crate(
        &app.join("native"),
        "native",
        r#"
use std::ffi::c_int;
extern "C" {
    fn fork() -> c_int;
    fn waitpid(pid: c_int, status: *mut c_int, options: c_int) -> c_int;
    fn kill(pid: c_int, signal: c_int) -> c_int;
    fn _exit(status: c_int) -> !;
}

/// How a child ends that does what `how` says: its status, the signal that
/// ended it below 0, or -100 when it did not end.
fn run(how: &str) -> Result<i64, String> {
    let mut status = 0;
    if how == "returns" {
        print!("[once]");
    }
    let pid = unsafe { fork() };
    if pid == 0 {
        match how {
            "panics" => panic!("no such program"),
            "fails" => std::fs::read("/no/such/file").map_err(|e| e.to_string())?,
            "returns" => return Ok(0),
            _ => loop {
                std::thread::sleep(std::time::Duration::from_secs(60));
            },
        };
    }
    if let Some(signal) = how.strip_prefix("signal ") {
        std::thread::sleep(std::time::Duration::from_millis(50));
        unsafe { kill(pid, signal.parse().unwrap()) };
    }
    for _ in 0..10_000 {
        if unsafe { waitpid(pid, &mut status, 1) } == pid {
            let signal = i64::from(status & 127);
            return Ok(if signal == 0 { i64::from(status >> 8) } else { -signal });
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    unsafe {
        kill(pid, 9);
        waitpid(pid, &mut status, 0);
    }
    Ok(-100)
}

#[hex_ffi::export(blocking)]
pub fn waits(how: String) -> Result<i64, String> {
    run(&how)
}

#[hex_ffi::export]
pub fn at_once(how: String) -> Result<i64, String> {
    run(&how)
}

/// How many of `n` children do not end by SIGTERM, each sent at once.
#[hex_ffi::export(blocking)]
pub fn newborn(n: i64) -> i64 {
    let ends = (0..n).map(|_| unsafe {
        let pid = fork();
        if pid == 0 {
            std::thread::sleep(std::time::Duration::from_secs(1));
            _exit(0);
        }
        assert!(pid > 0);
        kill(pid, 15);
        let mut status = 0;
        waitpid(pid, &mut status, 0);
        status & 127
    });
    ends.filter(|signal| *signal != 15).count() as i64
}

#[hex_ffi::opaque]
pub struct Last {
    how: String,
}

#[hex_ffi::export]
pub fn last(how: String) -> Last {
    Last { how }
}

impl Drop for Last {
    fn drop(&mut self) {
        let status = run(&self.how);
        eprintln!("dropped: {status:?}");
    }
}
"#,
    );
    write_pkg(
        app,
        "app",
        "\n[native]\ncrate = \"native\"\n",
        &[(
            "src/main.hex",
            r#"let drops = (how: string): unit => { let _ = Native.last(how) }

pub let main = (args: array<string>): result<unit, Error.t> => {
  let port = args->Array.at(0)->Option.flatMap(arg => Int.parse(arg))->Option.getOr(0)
  let app: Http.router<string> = Http.router()->Http.get("/", _ => Ok(Http.text("served")))
  let ends = Task.isolate(() => Task.scope(s => {
    Task.spawn(s, () => {
      let _ = Http.serve(app, ~port)
      Console.log("the server has ended")
    })
    let ask = () => Http.fetch(`http://127.0.0.1:${port}/`)->Result.map(r => Http.Response.text(r))
    for _ in 1 to 200 { if Result.isError(ask()) { Task.sleep(~ms=20) } }
    for how in ["panics", "fails", "returns", "signal 15", "signal 2"] {
      Console.log(`${how}: ${Native.waits(how)} ${Native.atOnce(how)} ${ask()}`)
    }
    Console.log(`newborn: ${Native.newborn(400i64)} ${ask()}`)
    drops("returns")
    Console.log(`after the drop: ${ask()}`)
    panic("the end")
  }))
  Console.log(`${ends->Result.mapError(p => p.message)}`)
  Ok()
}
"#,
        )],
    );
    let run = || {
        let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = free.local_addr().unwrap().port().to_string();
        drop(free);
        let out = (Command::new(app.join("app")).arg(port).output()).unwrap();
        assert!(out.status.success(), "{out:?}");
        let said = String::from_utf8_lossy(&out.stdout);
        assert_eq!(said.matches("[once]").count(), 3, "{said}");
        let said = said.replace("[once]", "");
        insta::allow_duplicates! {
            insta::assert_snapshot!(said, @r#"
            panics: Ok(101) Ok(101) Ok("served")
            fails: Ok(101) Ok(101) Ok("served")
            returns: Ok(101) Ok(101) Ok("served")
            signal 15: Ok(-15) Ok(-15) Ok("served")
            signal 2: Ok(-2) Ok(-2) Ok("served")
            newborn: 0 Ok("served")
            after the drop: Ok("served")
            Error("the end")
            "#);
        }
        let said = String::from_utf8_lossy(&out.stderr);
        let came_back = "panic: a child of `fork` came back to Hex; \
                         it has to run another program, or to end\n";
        assert_eq!(said.matches(came_back).count(), 5, "{said}");
        assert!(said.contains("dropped: Ok(101)\n"), "{said}");
    };
    let (code, stderr) = build_in(app);
    assert_eq!(code, Some(0), "{stderr}");
    run();
    #[cfg(feature = "llvm")]
    {
        let (code, _, stderr) = hex_in(app, &["build", "--release"]);
        assert_eq!(code, Some(0), "{stderr}");
        run();
    }
}

#[test]
fn a_database_stays_where_it_was_opened() {
    // Attack round 38 (D496): a crate had the program work in another folder,
    // and the connections that the database opened after that made a file of
    // the same name there. Half of the rows went into it. And the same when
    // the folder was moved and another one took its place (round 39, D498).
    runtime();
    let root = TempDir::new("native-folder");
    let app = root.path();
    write_native_crate(
        &app.join("native"),
        "native",
        r#"
#[hex_ffi::export]
pub fn go_to(folder: String) -> i32 {
    std::env::set_current_dir(folder).unwrap();
    0
}

#[hex_ffi::export]
pub fn here() -> String {
    std::env::current_dir().unwrap().to_str().unwrap().to_string()
}

/// Gives this folder another name, and has another one with a database.
#[hex_ffi::export]
pub fn move_away() -> i32 {
    let here = std::env::current_dir().unwrap();
    std::fs::rename(&here, here.with_extension("old")).unwrap();
    std::fs::create_dir(&here).unwrap();
    std::fs::copy("empty.db", here.join("app.db")).unwrap();
    0
}
"#,
    );
    write_pkg(
        app,
        "app",
        "\n[native]\ncrate = \"native\"\n",
        &[(
            "src/main.hex",
            r#"pub let main = (_: array<string>): result<unit, Error.t> => {
  for url in ["sqlite:app.db", "file:app.db?cache=private"] {
    let db = try Sqlite.connect(url)
    try Sql.executeMultiple(db, "create table if not exists t (n integer)")
    let _ = Native.goTo("other")
    let failed = Array.fromInitializer(200, i => i)
      ->Task.map(i => Sql.execute(db, "insert into t values (?)", [Sql.Int(i)]))
      ->Array.filter(r => Result.isError(r))
    let counts = Array.fromInitializer(20, i => i)
      ->Task.map(_ => Sql.execute(db, "select count(*) from t", [])->Result.map(r => r.rows))
    Console.log(`${Array.length(failed)} ${counts->Array.every(c => c == counts->Array.at(0)->Option.getOr(Ok([])))}`)
    Console.log(`${counts->Array.at(0)}`)
    let _ = Native.goTo("..")
  }
  let here = Native.here()
  let empty = try Sqlite.connect("sqlite:empty.db")
  try Sql.executeMultiple(empty, "create table t (n integer)")
  let db = try Sqlite.connect("sqlite:app.db")
  let whole = try Sqlite.connect(`sqlite:${here}/app.db`)
  try Sql.executeMultiple(db, "pragma journal_mode=wal; delete from t")
  try Sql.executeMultiple(whole, "select * from t")
  let _ = Native.moveAway()
  let insert = db => Array.fromInitializer(200, i => i)
    ->Task.map(i => Sql.execute(db, "insert into t values (?)", [Sql.Int(i)]))
    ->Array.filter(r => Result.isOk(r))
    ->Array.length
  let count = db => Sql.execute(db, "select count(*) from t", [])->Result.map(r => r.rows)
  let kept = insert(db) + insert(whole)
  // A call that needs a further connection says that the file was moved, and
  // none writes elsewhere.
  Console.log(`${count(try Sqlite.connect("sqlite:app.db")) == Ok([[Sql.Int(kept)]])}`)
  Console.log(`${count(try Sqlite.connect(`sqlite:${here}/app.db`))}`)
  Ok()
}
"#,
        )],
    );
    std::fs::create_dir_all(app.join("work/other")).unwrap();
    let (code, stderr) = build_in(app);
    assert_eq!(code, Some(0), "{stderr}");
    let out = Command::new(app.join("app"))
        .current_dir(app.join("work"))
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    assert!(!app.join("work.old/other/app.db").exists());
    insta::assert_snapshot!(String::from_utf8_lossy(&out.stdout), @r"
    0 true
    Some(Ok([[Int(200)]]))
    0 true
    Some(Ok([[Int(400)]]))
    true
    Ok([[Int(0)]])
    ");
}

#[test]
fn tests_that_a_crate_ends_have_not_passed() {
    // Attack round 40: a crate that calls `exit(0)` in a test, as a parser of
    // arguments does after `--help`, ended the run with status 0 and no word,
    // also when other tests had failed. In round 41 it still did by `_exit`,
    // and the input with which a crate ended the program was lost. In round 42
    // a crate that skips a slow end by `_exit(0)` hid that a test had failed,
    // and a package named `note` had its program where the note goes.
    runtime();
    let root = TempDir::new("native-test-exit");
    let app = root.path();
    write_native_crate(
        &app.join("native"),
        "native",
        r#"
#[hex_ffi::export]
pub fn leave(status: i32) -> i32 {
    std::process::exit(status)
}

#[hex_ffi::export]
pub fn quit(text: &str, status: i32) -> i64 {
    extern "C" {
        fn _exit(status: i32) -> !;
    }
    if text.len() > 4 {
        unsafe { _exit(status) }
    }
    2
}

#[hex_ffi::export]
pub fn hurry() -> i64 {
    extern "C" {
        fn _exit(status: i32) -> !;
        fn atexit(call: extern "C" fn()) -> i32;
    }
    extern "C" fn quick() {
        unsafe { _exit(0) }
    }
    unsafe { atexit(quick) as i64 }
}

#[hex_ffi::export]
pub fn fall(text: &str) -> i64 {
    if text.len() > 4 {
        std::process::abort()
    }
    2
}
"#,
    );
    write_pkg(
        app,
        "note",
        "\n[native]\ncrate = \"native\"\n",
        &[
            (
                "src/main.hex",
                "pub let main = (_: array<string>): result<unit, string> => Ok()\n",
            ),
            (
                "src/a.test.hex",
                "let testLeave = () => Test.equal(Native.leave(0i32), 1i32)\n\
                 let testQuit = () => Test.equal(Native.quit(\"longer\", 0i32), 2i64)\n\
                 let testFive = () => Test.equal(Native.leave(5i32), 1i32)\n\
                 let testHurry = () => Test.equal(Native.hurry(), 1i64)\n\
                 let testBad = () => Test.equal(1, 2)\n\
                 let testGood = () => Test.equal(1, 1)\n\
                 let fuzzQuit = (s: string) => Test.equal(Native.quit(s, 0i32), 2i64)\n\
                 let fuzzFall = (s: string) => Test.equal(Native.fall(s), 2i64)\n\
                 let fuzzGood = (s: string) => Test.equal(s, s)\n",
            ),
        ],
    );
    let early = "ended before its tests were done";
    for test in ["Leave", "Quit"] {
        let (status, _, stderr) = hex_in(app, &["test", "-run", test]);
        assert_eq!(status, Some(1), "{test}: {stderr}");
        assert!(stderr.contains(early), "{test}: {stderr}");
    }
    let (status, _, stderr) = hex_in(app, &["test", "-run", "Five"]);
    assert_eq!(status, Some(5), "{stderr}");
    assert!(stderr.contains("with status 5 before"), "{stderr}");
    for (test, ended) in [("Bad", 1), ("Hurry", 1), ("Good", 0)] {
        let (status, _, stderr) = hex_in(app, &["test", "-run", test]);
        assert_eq!(status, Some(ended), "{test}: {stderr}");
        assert!(!stderr.contains("before"), "{test}: {stderr}");
    }
    for target in ["fuzzQuit", "fuzzFall", "fuzzGood"] {
        let args = [
            "test",
            "-run",
            target,
            "-fuzz",
            target,
            "-fuzztime",
            "5000x",
        ];
        let (status, _, stderr) = hex_in(app, &args);
        let kept = std::fs::read_dir(app.join("src/testdata/fuzz").join(target));
        if target == "fuzzGood" {
            assert_eq!(status, Some(0), "{target}: {stderr}");
            assert!(kept.is_err());
            continue;
        }
        assert_eq!(status, Some(1), "{target}: {stderr}");
        assert!(stderr.contains("kept as "), "{target}: {stderr}");
        assert_eq!(kept.unwrap().count(), 1, "{target}");
        // The input runs as a test from now on.
        let (status, _, stderr) = hex_in(app, &["test", "-run", target]);
        assert_eq!(status, Some(1), "{target}: {stderr}");
    }
}

#[test]
fn a_contract_has_the_types_of_a_crate_that_was_not_built_yet() {
    // Attack round 41: `hex api` did not know `Native` before a first build,
    // and read the old types after a change.
    runtime();
    let root = TempDir::new("native-api");
    let app = root.path();
    let crate_of = |field: &str| {
        let point = format!(
            "#[hex_ffi::record]\npub struct Point {{ pub x: f64, pub {field}: String }}\n\
             #[hex_ffi::export]\npub fn at(p: Point) -> f64 {{ p.x }}\n"
        );
        write_native_crate(&app.join("native"), "native", &point);
    };
    crate_of("label");
    write_pkg(
        app,
        "app",
        "\n[native]\ncrate = \"native\"\n",
        &[
            (
                "src/Routes.hex",
                "@deriving(Http.Route)\npub type t = | @Http.Route.get(\"/points\") List\n",
            ),
            (
                "src/Api.hex",
                "@deriving(Json, Http.Schema)\n\
                 pub type point = {...Native.point, tag: string}\n\
                 @deriving(Http.Contract)\n@routes(Routes.t)\n\
                 pub type t = {list: array<point>}\n",
            ),
        ],
    );
    for field in ["label", "other"] {
        crate_of(field);
        let (status, stdout, stderr) = hex_in(app, &["api", "openapi"]);
        assert_eq!(status, Some(0), "{stderr}");
        assert!(stdout.contains(&format!("\"{field}\"")), "{stdout}");
    }
}

#[test]
fn what_a_crate_does_before_main_is_left_as_it_is() {
    // Attack round 39 (D498). A constructor that forks, and goes on to `main`
    // in the child, makes a daemon of the program. It was taken for a child of
    // the program, which SIGTERM ended at once, with what it had printed. And
    // a signal that is blocked in every thread is for the one that waits for
    // it: `Process.run` let it through, and it ended the program.
    runtime();
    let root = TempDir::new("native-before");
    let app = root.path();
    write_native_crate(
        &app.join("native"),
        "native",
        r#"
use std::ffi::{c_int, c_void};
use std::sync::atomic::{AtomicI64, Ordering};
extern "C" {
    fn fork() -> c_int;
    fn getpid() -> c_int;
    fn waitpid(pid: c_int, status: *mut c_int, options: c_int) -> c_int;
    fn kill(pid: c_int, signal: c_int) -> c_int;
    fn _exit(status: c_int) -> !;
    fn sigemptyset(set: *mut c_void) -> c_int;
    fn sigaddset(set: *mut c_void, signal: c_int) -> c_int;
    fn sigprocmask(how: c_int, set: *const c_void, before: *mut c_void) -> c_int;
    fn sigwait(set: *const c_void, signal: *mut c_int) -> c_int;
}
const SIGUSR1: c_int = if cfg!(target_os = "macos") { 30 } else { 10 };
const SIG_BLOCK: c_int = if cfg!(target_os = "macos") { 1 } else { 0 };
static WAITED: AtomicI64 = AtomicI64::new(0);

fn usr1() -> [u64; 16] {
    let mut set = [0; 16];
    unsafe {
        sigemptyset(set.as_mut_ptr().cast());
        sigaddset(set.as_mut_ptr().cast(), SIGUSR1);
    }
    set
}

extern "C" fn before_main() {
    unsafe { sigprocmask(SIG_BLOCK, usr1().as_ptr().cast(), std::ptr::null_mut()) };
    if std::env::var_os("DAEMON").is_some() {
        let pid = unsafe { fork() };
        if pid != 0 {
            let mut status = 0;
            unsafe { waitpid(pid, &mut status, 0) };
            unsafe { _exit(if status & 127 == 0 { status >> 8 } else { 99 }) };
        }
    }
}
#[used]
#[cfg_attr(target_os = "macos", link_section = "__DATA,__mod_init_func")]
#[cfg_attr(not(target_os = "macos"), link_section = ".init_array")]
static BEFORE_MAIN: extern "C" fn() = before_main;

/// Sends the program `n` signals that one thread waits for.
#[hex_ffi::export(blocking)]
pub fn signals(n: i64) -> i64 {
    std::thread::spawn(|| loop {
        let mut which = 0;
        unsafe { sigwait(usr1().as_ptr().cast(), &mut which) };
        WAITED.fetch_add(1, Ordering::SeqCst);
    });
    for _ in 0..n {
        unsafe { kill(getpid(), SIGUSR1) };
        std::thread::sleep(std::time::Duration::from_micros(200));
    }
    i64::from(WAITED.load(Ordering::SeqCst) > 0)
}

#[hex_ffi::export(blocking)]
pub fn term() -> i32 {
    unsafe { kill(getpid(), 15) }
}
"#,
    );
    write_pkg(
        app,
        "app",
        "\n[native]\ncrate = \"native\"\n",
        &[(
            "src/main.hex",
            r#"pub let main = (args: array<string>): result<unit, Error.t> => {
  let port = args->Array.at(0)->Option.flatMap(arg => Int.parse(arg))->Option.getOr(0)
  let bad = Shared.make(0)
  Task.scope(s => {
    for _ in 1 to 3 { Task.spawn(s, () => for _ in 1 to 60 {
      if Process.run("true", [])->Result.map(r => r.status) != Ok(Some(0)) {
        let _ = Shared.update(bad, n => n + 1)
      }
    }) }
    Console.log(`signals: ${Native.signals(1500i64)}`)
  })
  Console.log(`failed: ${Shared.get(bad)}`)
  let app: Http.router<string> = Http.router()->Http.get("/", _ => {
    let _ = Native.term()
    Task.sleep(~ms=100)
    Ok(Http.text("served"))
  })
  Task.scope(s => {
    Task.spawn(s, () => {
      let _ = Http.serve(app, ~port)
      Console.log("the server has ended")
    })
    let ask = () => Http.fetch(`http://127.0.0.1:${port}/`)->Result.map(r => Http.Response.text(r))
    let mut answer = ask()
    for _ in 1 to 200 { if Result.isError(answer) {
      Task.sleep(~ms=20)
      answer = ask()
    } }
    Console.log(`${answer}`)
  })
  Ok()
}
"#,
        )],
    );
    let (code, stderr) = build_in(app);
    assert_eq!(code, Some(0), "{stderr}");
    for daemon in [false, true] {
        let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = free.local_addr().unwrap().port().to_string();
        drop(free);
        let mut program = Command::new(app.join("app"));
        if daemon {
            program.env("DAEMON", "1");
        }
        let out = program.arg(port).output().unwrap();
        assert!(out.status.success(), "{daemon}: {out:?}");
        let said = String::from_utf8_lossy(&out.stdout);
        let mut said: Vec<&str> = said.lines().collect();
        said[2..].sort_unstable();
        let whole = [
            "signals: 1",
            "failed: 0",
            "Ok(\"served\")",
            "the server has ended",
        ];
        assert_eq!(said, whole, "{daemon}");
    }
}

#[test]
fn a_blocking_call_keeps_nothing_of_its_thread() {
    // Attack round 35 (D491): the task may go on in another thread after a
    // blocking call. Its entry allocated before the call and freed after it,
    // and the allocator of the crate, which has a list for each thread, was
    // put in there by the compiler with the address of the first thread's.
    // Two threads had one list then, and the program crashed.
    runtime();
    let root = TempDir::new("native-thread");
    let app = root.path();
    write_native_crate(
        &app.join("native"),
        "native",
        r#"
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::ptr::null_mut;

/// Keeps the small blocks that a thread frees for that thread.
struct Kept;
const SMALL: Layout = unsafe { Layout::from_size_align_unchecked(64, 16) };
thread_local! { static FREE: Cell<*mut u8> = const { Cell::new(null_mut()) }; }

unsafe impl GlobalAlloc for Kept {
    #[inline]
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        if l.size() > SMALL.size() || l.align() > SMALL.align() {
            return System.alloc(l);
        }
        FREE.with(|free| {
            let first = free.get();
            if first.is_null() {
                return System.alloc(SMALL);
            }
            free.set(*first.cast::<*mut u8>());
            first
        })
    }
    #[inline]
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        if l.size() > SMALL.size() || l.align() > SMALL.align() {
            return System.dealloc(p, l);
        }
        FREE.with(|free| {
            *p.cast::<*mut u8>() = free.get();
            free.set(p);
        })
    }
}

#[global_allocator]
static KEPT: Kept = Kept;

/// How many of its own words are another's.
#[hex_ffi::export(blocking)]
pub fn words(n: i64) -> i64 {
    if n % 8 == 0 {
        std::thread::sleep(std::time::Duration::from_micros(300));
    }
    if n % 1000 == 999 {
        panic!("{n}");
    }
    let all: Vec<Box<[i64; 3]>> = (0..40).map(|i| Box::new([n, i, n + i])).collect();
    (0..40).zip(&all).filter(|(i, w)| ***w != [n, *i, n + i]).count() as i64
}
"#,
    );
    write_pkg(
        app,
        "app",
        "\n[native]\ncrate = \"native\"\n",
        &[(
            "src/main.hex",
            r#"pub let main = (_args: array<string>): result<unit, Error.t> => {
  let calls = Array.fromInitializer(40000, i => I64.fromInt(i))
  let wrong = calls->Task.map(n => switch Task.isolate(() => Native.words(n)) {
  | Ok(wrong) => wrong
  | Error(_) => 1000000i64
  })
  Console.log(wrong->Array.reduce(0i64, (a, b) => a + b))
  Ok()
}
"#,
        )],
    );
    for args in [&["build"][..], &["build", "--release"]] {
        let built = Command::new(env!("CARGO_BIN_EXE_hex"))
            .args(args)
            .current_dir(app)
            .env_remove("CARGO_TARGET_DIR")
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&built.stderr);
        assert!(built.status.success(), "{stderr}");
        for _ in 0..3 {
            let ran = Command::new(app.join("app")).output().unwrap();
            assert!(ran.status.success(), "{args:?}: {ran:?}");
            let stdout = String::from_utf8_lossy(&ran.stdout);
            assert_eq!(stdout, "40000000\n", "{args:?}");
        }
    }
}

#[test]
fn a_native_crate_with_an_allocator_of_its_own_links() {
    // T459 (D365): `libhex_runtime.a` gives the runtime's Rust code
    // mimalloc. A `[native]` crate built on its own may bring a
    // `#[global_allocator]` of its own; the program still links, and the
    // runtime's Rust code (`Regex`, `Json`, a `Map`) and the crate's run
    // side by side, with no leak, built with Cranelift and LLVM.
    runtime();
    let root = TempDir::new("native-alloc");
    let app = root.path().join("app");
    write_native_crate(
        &app.join("native"),
        "native",
        r#"
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};
use hex_ffi::export;

struct Counting;

static ALLOCATED: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCATED.fetch_add(1, Ordering::Relaxed);
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

#[export]
pub fn joined(n: i64) -> String {
    (0..n).map(|i| i.to_string()).collect::<Vec<_>>().join(",")
}

#[export]
pub fn allocated() -> i64 {
    ALLOCATED.load(Ordering::Relaxed) as i64
}
"#,
    );
    std::fs::create_dir_all(app.join("src")).unwrap();
    std::fs::write(
        app.join("hex.toml"),
        "[package]\nname = \"app\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n\n[native]\ncrate = \"native\"\n",
    )
    .unwrap();
    std::fs::write(
        app.join("src/main.hex"),
        r#"pub let main = (_args: array<string>): result<unit, Error.t> => {
  let Ok(comma) = Regex.make(",") else { return Ok() }
  let mut total = 0
  for i in 1 to 2000 {
    let text = Native.joined(I64.fromInt(i % 50))
    total = total + text->Regex.split(comma)->Array.length
  }
  Console.log(total)
  Console.log(Native.joined(5i64))
  Console.log(Native.allocated() > 0i64)
  Ok()
}
"#,
    )
    .unwrap();
    let build = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_hex"))
            .args(args)
            .current_dir(&app)
            .env_remove("CARGO_TARGET_DIR")
            .output()
            .unwrap()
    };
    let run = || {
        let ran = Command::new(app.join("app"))
            .env("HEX_LEAK_CHECK", "1")
            .output()
            .unwrap();
        assert!(
            ran.status.success(),
            "status {:?}\nstdout:\n{}\nstderr:\n{}",
            ran.status.code(),
            String::from_utf8_lossy(&ran.stdout),
            String::from_utf8_lossy(&ran.stderr)
        );
        assert_eq!(
            String::from_utf8_lossy(&ran.stdout),
            "49040\n0,1,2,3,4\ntrue\n"
        );
    };
    for args in [&["build"][..], &["build", "--release"][..]] {
        let built = build(args);
        assert!(
            built.status.success(),
            "{}",
            String::from_utf8_lossy(&built.stderr)
        );
        run();
    }
}

#[test]
fn a_third_party_driver_has_its_own_dialect() {
    // T226 (D140, D116): a driver from a package is called by its module,
    // `Fake.Driver.connect`, and gives a `Sql.t` with its own dialect,
    // which `Sql` takes as it takes a built-in driver's. `Sql.connect` is
    // gone: nothing reads a URL's scheme to pick a driver.
    runtime();
    let root = TempDir::new("sqldrivers");
    let app = root.path().join("app");
    write_pkg(
        &root.path().join("fake"),
        "fake",
        "",
        &[(
            "src/driver.hex",
            "pub opaque type dialect = Dialect\n\
             pub type t = Sql.t<dialect>\n\n\
             pub let connect = (url: string): result<t, Sql.sqlError> => {\n  \
             let rec db = (): t => {\n    \
             dialect: \"fake\",\n    \
             execute: (_, _, _) => Ok({columns: [\"url\"], rows: [[Sql.Text(url)]], rowsAffected: 0, lastInsertRowid: None}),\n    \
             executeMultiple: _ => Ok(),\n    \
             begin: () => Ok((db(), _ => Ok())),\n    \
             close: () => (),\n  \
             }\n  \
             Ok(db())\n}\n",
        )],
    );
    let main = |open: &str| {
        format!(
            "let shown = (db: Sql.t<'d>): string =>\n  \
             switch db->Sql.execute(\"select\", []) {{\n  \
             | Ok(rs) => `${{db.dialect}} ${{rs->Sql.get(0, \"url\")}}`\n  \
             | Error(e) => `${{e}}`\n  \
             }}\n\n\
             pub let main = (_args: array<string>): result<unit, Error.t> => {{\n  \
             let db = try {open}\n  \
             Console.log(shown(db))\n  \
             Console.log(db->Sql.transaction(tx => Ok(shown(tx)))->Result.isOk)\n  \
             Console.log(shown(try Sqlite.connect(\"sqlite::memory:\")))\n  \
             Ok()\n}}\n"
        )
    };
    let build = |open: &str| {
        write_pkg(
            &app,
            "app",
            "\n[dependencies]\nfake = { path = \"../fake\" }\n",
            &[("src/main.hex", &main(open))],
        );
        Command::new(env!("CARGO_BIN_EXE_hex"))
            .arg("build")
            .current_dir(&app)
            .output()
            .unwrap()
    };
    let built = build("Fake.Driver.connect(\"fake://a/b\")");
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let ran = Command::new(app.join("app"))
        .env("HEX_LEAK_CHECK", "1")
        .output()
        .unwrap();
    assert!(
        ran.status.success(),
        "{}",
        String::from_utf8_lossy(&ran.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        "fake Some(Text(\"fake://a/b\"))\ntrue\nincomplete input (SQLITE_ERROR)\n"
    );
    let failed = build("Sql.connect(\"fake://a/b\")");
    assert!(!failed.status.success());
    let stderr = String::from_utf8_lossy(&failed.stderr);
    assert!(
        stderr.contains("error: `Sql` has no value `connect`"),
        "{stderr}"
    );
    assert!(
        stderr.contains("write `Postgres.connect(url)` or `Sqlite.connect(url)`"),
        "{stderr}"
    );
}

const SQLITE_APP: &str = r##"@deriving(Sql)
type user = {id: int, name: string, email: string, admin: bool, avatar: option<bytes>}

let everyone = (db: Sql.t<'d>): result<array<user>, Sql.sqlError> => {
  let rs = try db->Sql.execute("select id, name, email, admin, avatar from users order by id", [])
  rs->Sql.rows
}

let count = (db: Sql.t<'d>, table: string): int =>
  switch db->Sql.execute(`select count(*) as n from ${table}`, []) {
  | Ok(rs) =>
    switch rs->Sql.get(0, "n") {
    | Some(Sql.Int(n)) => n
    | _ => -1
    }
  | Error(_) => -1
  }

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let db = try Sqlite.connect("sqlite::memory:")
  Console.log(db.dialect)
  try db->Sql.executeMultiple("create table users (id integer primary key, name text not null, email text unique not null, admin integer not null, avatar blob);")
  let ann = {id: 0, name: "Ann", email: "ann@example.com", admin: true, avatar: Some(Bytes.fromString("png"))}
  let made = try db->Sql.execute("insert into users (name, email, admin, avatar) values (:name, :email, :admin, :avatar)", [], ~named=userToSql(ann))
  Console.log((made.rowsAffected, made.lastInsertRowid))
  let bo = try db->Sql.execute("insert into users (name, email, admin) values (?, ?, ?)", [Sql.Text("Bo"), Sql.Text("bo@example.com"), Sql.Bool(false)])
  Console.log((bo.rowsAffected, bo.lastInsertRowid))
  Console.log(try everyone(db))
  let changed = try db->Sql.execute("update users set admin = 1 where id = ?", [Sql.Int(2)])
  Console.log((changed.rowsAffected, changed.lastInsertRowid))
  let read = try db->Sql.execute("select name, 1.5 as f, null as z from users where id = 2", [])
  Console.log((read.columns, read.rows, read.rowsAffected))
  Console.log(db->Sql.execute("insert into users (name, email, admin) values ('C', 'ann@example.com', 0)", []))
  Console.log(db->Sql.execute("select * from nowhere", []))
  Console.log(db->Sql.execute("select ?", []))
  Console.log(db->Sql.batch([
    Sql.statement("insert into users (name, email, admin) values ('D', 'd@example.com', 0)"),
    Sql.statement("insert into users (name) values ('E')"),
  ]))
  Console.log(count(db, "users"))
  let sets = try db->Sql.batch([
    Sql.statement("insert into users (name, email, admin) values (?, ?, 0)", ~args=[Sql.Text("D"), Sql.Text("d@example.com")]),
    Sql.statement("select count(*) as n from users"),
  ])
  Console.log(sets->Array.map(s => s.rows))
  let undone = db->Sql.transaction(tx =>
    switch tx->Sql.execute("delete from users", []) {
    | Ok(rs) => Error(`deleted ${rs.rowsAffected}, then changed my mind`)
    | Error(e) => Error(Sql.message(e))
    }
  )
  Console.log(undone)
  Console.log(count(db, "users"))
  let kept = db->Sql.transaction(tx =>
    switch tx->Sql.execute("delete from users where id = ?", [Sql.Int(1)]) {
    | Ok(rs) => Ok(rs.rowsAffected)
    | Error(e) => Error(Sql.message(e))
    }
  )
  Console.log(kept)
  Console.log(count(db, "users"))
  let nested = db->Sql.transaction(tx =>
    switch tx.begin() {
    | Ok(_) => Ok("nested")
    | Error(e) => Error(Sql.message(e))
    }
  )
  Console.log(nested)
  db->Sql.close
  Console.log(db->Sql.execute("select 1", []))

  let url = Env.get("TEST_DB")->Option.getOr("sqlite::memory:")
  let file = try Sqlite.connect(url)
  try file->Sql.executeMultiple("create table hits (task integer not null, n integer not null)")
  Task.scope(s => {
    for t in 1 to 8 {
      s->Task.spawn(() => {
        for n in 1 to 50 {
          switch file->Sql.execute("insert into hits values (?, ?)", [Sql.Int(t), Sql.Int(n)]) {
          | Ok(_) => ()
          | Error(e) => Console.log(e)
          }
        }
      })
    }
  })
  Console.log(count(file, "hits"))
  file->Sql.close
  let again = try Sqlite.connect(url)
  Console.log(count(again, "hits"))
  again->Sql.close
  Console.log(Sqlite.connect("sqlite:"))
  Console.log(Sqlite.connect("file:/no/such/dir/x.db"))
  Ok()
}
"##;

const SQLITE_OUT: &str = "sqlite
(1, Some(1))
(1, Some(2))
[{id: 1, name: \"Ann\", email: \"ann@example.com\", admin: true, avatar: Some(706e67)}, {id: 2, name: \"Bo\", email: \"bo@example.com\", admin: false, avatar: None}]
(1, None)
([\"name\", \"f\", \"z\"], [[Text(\"Bo\"), Float(1.5), Null]], 0)
Error(UNIQUE constraint failed: users.email (SQLITE_CONSTRAINT_UNIQUE))
Error(no such table: nowhere (SQLITE_ERROR))
Error(the statement takes 1 argument, and 0 were given (SQLITE_RANGE))
Error(NOT NULL constraint failed: users.email (SQLITE_CONSTRAINT_NOTNULL))
2
[[], [[Int(3)]]]
Ok(Error(\"deleted 3, then changed my mind\"))
3
Ok(Ok(1))
2
Ok(Error(\"cannot start a transaction within a transaction (SQLITE_ERROR)\"))
Error(the database is closed)
400
400
Error(\"sqlite:\" names no database file; write sqlite:app.db, or sqlite::memory: for one in memory)
Error(cannot open /no/such/dir/x.db: unable to open database file (SQLITE_CANTOPEN))
";

#[test]
fn sqlite_driver_runs_statements() {
    // T134, T226 (stdlib §6, D140, D147): `Sqlite`, built in, with no
    // line in `hex.toml`. CRUD with positional and named
    // arguments; SQLite's errors with their codes; `batch` and
    // `transaction` all or nothing; a closed database; eight tasks
    // writing one file, each write waiting for the others rather than
    // failing with SQLITE_BUSY; and no leak.
    runtime();
    let root = TempDir::new("sqlite");
    let app = root.path().join("app");
    write_pkg(&app, "app", "", &[("src/main.hex", SQLITE_APP)]);
    let built = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("build")
        .current_dir(&app)
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let ran = Command::new(app.join("app"))
        .env("HEX_LEAK_CHECK", "1")
        .env(
            "TEST_DB",
            format!("file:{}", root.path().join("hits.db").display()),
        )
        .output()
        .unwrap();
    assert!(
        ran.status.success(),
        "{}",
        String::from_utf8_lossy(&ran.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&ran.stdout), SQLITE_OUT);
}

#[test]
fn sqlite_gives_every_value_to_the_field_of_its_column() {
    // The runtime writes the rows as `Sql.value`s itself, and a field is
    // looked for at its own place first: with the columns in another
    // order, a name twice (the first one counts), values of each kind,
    // texts that fit in a word and not, text that is not UTF-8, and the
    // error for a missing column, which lists only the real ones. In a
    // debug and a release build, without a leak.
    runtime();
    let root = TempDir::new("sqlite-values");
    let app = root.path().join("app");
    let source = r#"@deriving(Sql)
type kinds = {n: int, f: float, s: string, b: bool, raw: bytes, gone: option<string>}

@deriving(Sql)
type pair = {a: int, id: int}

let kinds = (db: Sqlite.t, sql: string): result<array<kinds>, Sql.sqlError> =>
  (try db->Sql.execute(sql, []))->Sql.rows

let pairs = (db: Sqlite.t, sql: string): result<array<pair>, Sql.sqlError> =>
  (try db->Sql.execute(sql, []))->Sql.rows

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let db = try Sqlite.connect("sqlite::memory:")
  try db->Sql.executeMultiple("create table t (n, f, s, b, raw, gone)")
  let add = "insert into t values (?, ?, ?, ?, ?, ?)"
  let long = "a text too long for a word, \u{e9}"
  for (i, s) in [(1, ""), (2, "short"), (3, long)] {
    let raw = Bytes.fromString(s)
    let gone = if i == 2 { Sql.Null } else { Sql.Text(s) }
    let args = [Sql.Int(-i), Sql.Float(0.5), Sql.Text(s), Sql.Bool(i == 2), Sql.Blob(raw), gone]
    let _ = try db->Sql.execute(add, args)
  }
  for k in try kinds(db, "select * from t") { Console.log(k) }
  for k in try kinds(db, "select gone, raw, b, s, f, n from t") { Console.log(k.s) }
  let bad = "select 1 n, 2 f, cast(x'61ff62' as text) s, 0 b, x'' raw, null gone"
  Console.log(try kinds(db, `${bad} union all ${bad}`))
  let twice = "select 1 as id, 2 as id, 3 as a"
  Console.log(try pairs(db, twice))
  Console.log(try pairs(db, `${twice} union all ${twice}`))
  Console.log(pairs(db, "select 1 as id union all select 2"))
  Console.log(try pairs(db, "select 1 as id, 2 as a where false"))
  Ok()
}
"#;
    write_pkg(&app, "app", "", &[("src/main.hex", source)]);
    let wanted = "\
{n: -1, f: 0.5, s: \"\", b: false, raw: , gone: Some(\"\")}
{n: -2, f: 0.5, s: \"short\", b: true, raw: 73686f7274, gone: None}
{n: -3, f: 0.5, s: \"a text too long for a word, é\", b: false, raw: 61207465787420746f6f206c6f6e6720666f72206120776f72642c20c3a9, gone: Some(\"a text too long for a word, é\")}

short
a text too long for a word, é
[{n: 1, f: 2.0, s: \"a\u{fffd}b\", b: false, raw: , gone: None}, {n: 1, f: 2.0, s: \"a\u{fffd}b\", b: false, raw: , gone: None}]
[{a: 3, id: 1}]
[{a: 3, id: 1}, {a: 3, id: 1}]
Error(the result has no column a; its columns are id)
[]
";
    for more in [&[][..], &["--release"]] {
        let built = Command::new(env!("CARGO_BIN_EXE_hex"))
            .arg("build")
            .args(more)
            .current_dir(&app)
            .output()
            .unwrap();
        let errors = String::from_utf8_lossy(&built.stderr);
        assert!(built.status.success(), "{errors}");
        let ran = Command::new(app.join("app"))
            .env("HEX_LEAK_CHECK", "1")
            .output()
            .unwrap();
        let errors = String::from_utf8_lossy(&ran.stderr);
        assert!(ran.status.success(), "{errors}");
        assert_eq!(String::from_utf8_lossy(&ran.stdout), wanted, "{more:?}");
    }
}

#[test]
fn sqlite_calls_share_the_connections() {
    // The driver's connections sit in slots a call takes without a lock.
    // A database in memory has one: sixteen tasks take turns on it, each
    // call waiting until the slot is free, and every answer is its own.
    // A file's has several: the same tasks read it side by side. A
    // closed database refuses the calls that waited for it.
    runtime();
    let root = TempDir::new("sqlite-slots");
    let app = root.path().join("app");
    let source = r#"let total = (db: Sql.t<'d>, tasks: int, calls: int): int => {
  let sum = Shared.make(0)
  Task.scope(s => {
    for t in 1 to tasks {
      s->Task.spawn(() => {
        let mut mine = 0
        for n in 1 to calls {
          switch db->Sql.execute("select ? * 1000 + ? as v", [Sql.Int(t), Sql.Int(n)]) {
          | Ok(rs) =>
            switch rs->Sql.get(0, "v") {
            | Some(Sql.Int(v)) if v == t * 1000 + n => mine = mine + 1
            | other => Console.log(other)
            }
          | Error(e) => Console.log(e)
          }
        }
        let _ = sum->Shared.update(k => k + mine)
      })
    }
  })
  sum->Shared.get
}

pub let main = (args: array<string>): result<unit, Error.t> => {
  let memory = try Sqlite.connect("sqlite::memory:")
  Console.log(total(memory, 16, 200))
  let url = args->Array.unsafeGet(0)
  let file = try Sqlite.connect(url, ~setup="PRAGMA cache_size = 77")
  Console.log(total(file, 16, 200))
  Console.log((try file->Sql.execute("PRAGMA cache_size", [])).rows)
  Console.log(Sqlite.connect(url, ~setup="BEGIN")->Result.isError)
  // Closed while a transaction holds the only connection: the call that
  // waits for it is refused, and so is the next.
  let (tx, finish) = try memory.begin()
  let waited = Task.both(
    () => memory->Sql.execute("select 1", []),
    () => {
      Task.sleep(~ms=50)
      memory->Sql.close
      0
    },
  )
  Console.log(waited)
  let _ = tx->Sql.execute("select 1", [])
  let _ = finish(true)
  Console.log(memory->Sql.execute("select 1", []))
  file->Sql.close
  Ok()
}
"#;
    write_pkg(&app, "app", "", &[("src/main.hex", source)]);
    let built = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("build")
        .current_dir(&app)
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let ran = Command::new(app.join("app"))
        .arg(format!("file:{}", root.path().join("slots.db").display()))
        .env("HEX_LEAK_CHECK", "1")
        .output()
        .unwrap();
    assert!(
        ran.status.success(),
        "{}",
        String::from_utf8_lossy(&ran.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        "3200\n3200\n[[Int(77)]]\ntrue\n(Error(the database is closed), 0)\nError(the database is closed)\n"
    );
}

#[test]
fn tests_reach_the_built_in_drivers() {
    // T146, T226: a test opens a database through a built-in driver, as
    // the program does.
    runtime();
    let root = TempDir::new("sqlite-tests");
    let app = root.path().join("app");
    write_pkg(
        &app,
        "app",
        "",
        &[
            (
                "src/main.hex",
                "pub let main = (_args: array<string>): result<unit, Error.t> => Ok()\n",
            ),
            (
                "src/store.hex",
                "pub let one = (): result<array<array<Sql.value>>, Sql.sqlError> => {\n  \
                 let db = try Sqlite.connect(\"sqlite::memory:\")\n  \
                 let rs = try db->Sql.execute(\"select 1\", [])\n  \
                 db->Sql.close\n  Ok(rs.rows)\n}\n",
            ),
            (
                "src/store.test.hex",
                "let testOne = () => Test.equal(one(), Ok([[Sql.Int(1)]]))\n",
            ),
        ],
    );
    let tested = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("test")
        .current_dir(&app)
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&tested.stdout);
    assert!(
        tested.status.success(),
        "{stdout}{}",
        String::from_utf8_lossy(&tested.stderr)
    );
    assert!(stdout.starts_with("ok "), "{stdout}");
}

#[test]
fn only_a_program_that_names_sqlite_holds_it() {
    // T226 (D140 point 2, D147): SQLite is in the runtime, and the linker
    // leaves it out of a program that does not call it. A program that
    // only names `Postgres` carries no SQLite; one that names `Sqlite`
    // does. A message of SQLite's stands for its code.
    runtime();
    let root = TempDir::new("sqlite-linked");
    let holds_sqlite = |name: &str, body: &str| {
        let app = root.path().join(name);
        write_pkg(
            &app,
            name,
            "",
            &[(
                "src/main.hex",
                &format!(
                    "pub let main = (_args: array<string>): result<unit, Error.t> => {{\n  \
                     {body}\n  Ok()\n}}\n"
                ),
            )],
        );
        let built = Command::new(env!("CARGO_BIN_EXE_hex"))
            .arg("build")
            .current_dir(&app)
            .output()
            .unwrap();
        assert!(
            built.status.success(),
            "{}",
            String::from_utf8_lossy(&built.stderr)
        );
        let binary = std::fs::read(app.join(name)).unwrap();
        // A message of SQLite's query planner.
        let needle = b"automatic index on";
        binary.windows(needle.len()).any(|w| w == needle)
    };
    assert!(!holds_sqlite("plain", "Console.log(\"hello\")"));
    assert!(!holds_sqlite(
        "pg",
        "Console.log(Postgres.connect(\"postgres://app@127.0.0.1:1/app\")->Result.isOk)"
    ));
    assert!(holds_sqlite(
        "lite",
        "Console.log(Sqlite.connect(\"sqlite::memory:\")->Result.isOk)"
    ));
}

/// Builds the package `app` in `root` from `main`, with `files` beside it,
/// and runs it with `args`; gives its output, after it succeeded without a
/// leak.
fn run_app_with(root: &Path, main: &str, files: &[(&str, &str)], args: &[String]) -> String {
    let app = root.join("app");
    let mut all = vec![("src/main.hex", main)];
    all.extend_from_slice(files);
    write_pkg(&app, "app", "", &all);
    let built = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("build")
        .current_dir(&app)
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let ran = Command::new(app.join("app"))
        .args(args)
        .env("HEX_LEAK_CHECK", "1")
        .output()
        .unwrap();
    assert!(
        ran.status.success(),
        "{}{}",
        String::from_utf8_lossy(&ran.stdout),
        String::from_utf8_lossy(&ran.stderr)
    );
    String::from_utf8_lossy(&ran.stdout).into_owned()
}

#[test]
fn postgres_statements_follow_what_changed() {
    // Attack round 24 (D480): a statement kept from before gave the rows of
    // a cursor the columns of an earlier one with its name, and wrote with
    // the type a column had; and tasks that took a job from a table each,
    // by `take(1)` and `update`, got the same one.
    let Ok(url) = std::env::var("HEX_TEST_POSTGRES") else {
        eprintln!("skipped: set HEX_TEST_POSTGRES, or run scripts/postgres.sh");
        return;
    };
    runtime();
    let root = TempDir::new("postgres-changed");
    let main = r#"type state = New | Taken

@deriving(Query.Table)
@name("changed_jobs")
type job = {@primary id: int, state: state, owner: int}

@deriving(Query.Table)
@name("changed_pairs")
@unique(["a", "b"])
type pair = {a: int, b: string, n: int}

let rowsOf = (r: result<Sql.resultSet, Sql.sqlError>): string =>
  switch r {
  | Ok(rs) => `${rs.columns} ${rs.rows}`
  | Error(e) => Sql.message(e)
  }

pub let main = (args: array<string>): result<unit, Sql.sqlError> => {
  let url = args->Array.unsafeGet(0)
  let db = try Postgres.connect(`${url}?max=1`)
  let other = try Postgres.connect(`${url}?max=1`)

  // `fetch`, in a query and from the same connection.
  for of in ["select 'Ada' as first, 1 as n", "select '007' as code, 'Ada' as first, true as ok"] {
    let ran = db->Sql.transaction(tx => {
      let _ = try tx->Sql.execute(`declare p cursor for ${of}`, [])
      Ok(rowsOf(tx->Sql.execute("fetch 10 from p", [])))
    })
    Console.log(ran)
  }

  // Another connection changes the types of the columns.
  try db->Sql.executeMultiple("drop table if exists changed; create table changed (k int, n int, v int)")
  let insert = (k: int, n: Sql.value): string =>
    rowsOf(db->Sql.execute("insert into changed (k, n) values ($1, $2) returning n", [Sql.Int(k), n]))
  let find = (n: Sql.value): string =>
    rowsOf(db->Sql.execute("select k, n from changed where n = $1", [n]))
  let star = (): string => rowsOf(db->Sql.execute("select * from changed where k = 1", []))
  Console.log(`${insert(1, Sql.Int(5))}, ${find(Sql.Int(5))}, ${star()}`)
  try other->Sql.executeMultiple("alter table changed alter column n type bigint, drop column v")
  Console.log(`${insert(2, Sql.Int(3000000000))}, ${find(Sql.Int(3000000000))}, ${star()}`)
  try other->Sql.executeMultiple("alter table changed alter column n type text")
  Console.log(`${insert(3, Sql.Text("c"))}, ${find(Sql.Text("c"))}, ${star()}`)
  // In a transaction it is an error once, and the next one is right.
  try other->Sql.executeMultiple("alter table changed alter column n type jsonb using to_jsonb(n)")
  let inside = () => db->Sql.transaction(tx =>
    Ok(rowsOf(tx->Sql.execute("select k, n from changed where n = $1", [Sql.Text("\"c\"")])))
  )
  Console.log(inside()->Result.isOk)
  Console.log(inside())
  // One that always fails goes on to say so, and the others work.
  for _ in 1 to 300 { let _ = insert(4, Sql.Text("{")) }
  Console.log(insert(4, Sql.Text("{")))
  Console.log(insert(4, Sql.Text("4")))
  let prepared = "select count(*) <= 256 as few from pg_prepared_statements"
  Console.log(rowsOf(db->Sql.execute(prepared, [])))
  try db->Sql.executeMultiple("drop table changed")

  // One job for each who takes one.
  try db->Sql.executeMultiple(`drop table if exists changed_jobs, changed_pairs;
    create table changed_jobs (id bigint primary key, state text not null, owner bigint not null);
    create table changed_pairs (a bigint, b text collate "C", n bigint not null, primary key (a, b));
    insert into changed_jobs select i, 'New', 0 from generate_series(1, 60) as i;
    insert into changed_pairs select i, 'b', 0 from generate_series(1, 60) as i`)
  let many = try Postgres.connect(`${url}?max=6`)
  let given = Shared.make([])
  Task.scope(s => for me in 1 to 6 {
    s->Task.spawn(() => {
      let next = changed_jobs
        ->Query.filter(j => j.state == New)
        ->Query.sortBy(j => j.id, Query.Asc)
        ->Query.take(1)
        ->Query.update(j => {...j, state: Taken, owner: me})
      let pair = changed_pairs
        ->Query.filter(p => p.n == 0)
        ->Query.take(2)
        ->Query.update(p => {...p, n: p.n + 1})
      while true {
        let job = many->Query.first(next)->Result.getOr(None)
        let pairs = many->Query.all(pair)->Result.getOr([])
        given->Shared.modify((mut g) => switch job {
        | Some(j) => g->Array.push(j.id)
        | None => ()
        })
        if job == None && Array.length(pairs) == 0 { break }
      }
    })
  })
  Console.log(`${given->Shared.get->Array.length} ${given->Shared.get->Set.fromArray->Set.size}`)
  Console.log(rowsOf(db->Sql.execute("select min(n), max(n), count(*) from changed_pairs", [])))
  let last = changed_pairs
    ->Query.sortBy(p => p.a, Query.Asc)
    ->Query.take(10)
    ->Query.filter(p => p.a > 7)
    ->Query.delete
  Console.log(try many->Query.run(last))
  db->Sql.executeMultiple("drop table changed_jobs, changed_pairs")
}
"#;
    let out = run_app_with(root.path(), main, &[], &[url]);
    insta::assert_snapshot!(out);
}

#[test]
fn postgres_writes_wait_for_no_twin() {
    // Attack round 25 (D481): writes with a limit locked rows that their
    // sort left equal in two orders, and waited for each other; a text that
    // had committed and then met a conflict ran again; a statement kept from
    // before an enum was made again failed for a minute; and two
    // connections gave their statements the same names, which a pooler
    // between them and the server mixes up.
    let Ok(url) = std::env::var("HEX_TEST_POSTGRES") else {
        eprintln!("skipped: set HEX_TEST_POSTGRES, or run scripts/postgres.sh");
        return;
    };
    runtime();
    let root = TempDir::new("postgres-twins");
    let main = r#"type state = New | Taken

@deriving(Query.Table)
@name("twin_jobs")
type job = {@primary id: int, state: state, prio: int}

let rowsOf = (r: result<Sql.resultSet, Sql.sqlError>): string =>
  switch r {
  | Ok(rs) => `${rs.rows}`
  | Error(e) => Sql.message(e)
  }

let drained = (db: Postgres.t, next: Query.query<job>): result<unit, Sql.sqlError> => {
  try db->Sql.executeMultiple(`drop table if exists twin_jobs;
    create table twin_jobs (id bigint primary key, state text collate "C" not null, prio bigint not null);
    insert into twin_jobs select i, 'New', i % 7 from generate_series(1, 800) as i`)
  let given = Shared.make([])
  let failed = Shared.make([])
  Task.scope(s => for _ in 1 to 8 {
    s->Task.spawn(() => {
      let mut more = true
      while more {
        switch db->Query.all(next) {
        | Ok([]) => more = false
        | Ok(jobs) => {
          let _ = given->Shared.update(g => Array.concat(g, jobs->Array.map(j => j.id)))
        }
        | Error(e) => {
          let _ = failed->Shared.update(f => Array.concat(f, [Sql.message(e)]))
        }
        }
      }
    })
  })
  let all = given->Shared.get
  Console.log(`${Array.length(all)} ${all->Set.fromArray->Set.size} ${failed->Shared.get}`)
  Ok()
}

pub let main = (args: array<string>): result<unit, Sql.sqlError> => {
  let url = args->Array.unsafeGet(0)
  let db = try Postgres.connect(`${url}?max=8`)
  try db->drained(
    twin_jobs
    ->Query.filter(j => j.state == New)
    ->Query.sortBy(j => j.prio, Query.Asc)
    ->Query.take(3)
    ->Query.update(j => {...j, state: Taken}),
  )
  try db->drained(
    twin_jobs
    ->Query.filter(j => j.state == New)
    ->Query.sortBy(j => j.prio, Query.Asc)
    ->Query.take(3)
    ->Query.delete,
  )

  try db->Sql.executeMultiple("drop table twin_jobs; create table if not exists twins (n int); truncate twins")
  let conflict = "do $$ begin raise exception 'late' using errcode = '40001'; end $$"
  let runs = Shared.make(0)
  let ran = db->Sql.transaction(tx => {
    let _ = runs->Shared.update(n => n + 1)
    let _ = try tx->Sql.execute("insert into twins values (1)", [])
    tx->Sql.executeMultiple(`insert into twins values (2); commit; ${conflict}`)
  }, ~retries=3)
  Console.log(`${runs->Shared.get} ${ran}`)
  Console.log(rowsOf(db->Sql.execute("select n from twins order by n", [])))
  // One without a `commit` runs again.
  let ran = db->Sql.transaction(tx => {
    if runs->Shared.update(n => n + 1) < 4 { tx->Sql.executeMultiple(conflict) } else { Ok() }
  }, ~retries=3)
  Console.log(`${runs->Shared.get} ${ran}`)

  let one = try Postgres.connect(`${url}?max=1`)
  let enums = "drop type if exists twin cascade; create type twin as enum ('a', 'b')"
  try db->Sql.executeMultiple(`drop table twins; ${enums}; create table twins (n int, m twin); insert into twins values (1, 'a')`)
  let find = () => rowsOf(one->Sql.execute("select n from twins where m = $1", [Sql.Text("a")]))
  Console.log(find())
  try db->Sql.executeMultiple(`alter type twin rename to twin_old; create type twin as enum ('a');
    alter table twins alter column m type twin using m::text::twin; drop type twin_old`)
  Console.log(find())

  let other = try Postgres.connect(`${url}?max=1`)
  let names = (of: Postgres.t): string => {
    let _ = of->Sql.execute("select 1 where $1", [Sql.Bool(true)])
    rowsOf(of->Sql.execute("select min(name) from pg_prepared_statements", []))
  }
  Console.log(names(one) != names(other))
  db->Sql.executeMultiple("drop table twins; drop type twin")
}
"#;
    let out = run_app_with(root.path(), main, &[], &[url]);
    insta::assert_snapshot!(out);
}

#[test]
fn postgres_statements_end_with_their_task() {
    // Attack round 27 (D483): a statement whose task ran out of time went on
    // at the server, on a connection that the pool no longer counted: the
    // server had more of them than `max`, and what they wrote came later.
    let Ok(url) = std::env::var("HEX_TEST_POSTGRES") else {
        eprintln!("skipped: set HEX_TEST_POSTGRES, or run scripts/postgres.sh");
        return;
    };
    runtime();
    let root = TempDir::new("postgres-stopped");
    let main = r#"let numbers = (db: Postgres.t, sql: string): result<array<array<Sql.value>>, Sql.sqlError> =>
  db->Sql.execute(sql, [])->Result.map(rs => rs.rows)

pub let main = (args: array<string>): result<unit, Sql.sqlError> => {
  let url = args->Array.unsafeGet(0)
  let side = try Postgres.connect(`${url}?max=1`)
  let db = try Postgres.connect(`${url}?max=3`)
  try side->Sql.executeMultiple(`drop table if exists stopped;
    create table stopped (id bigint primary key, n bigint not null);
    insert into stopped values (1, 0), (2, 0), (3, 0)`)
  let busy = `select count(*) from pg_stat_activity where datname = current_database()
    and state = 'active' and query like 'update stopped%'`
  // What still runs at the server a moment later.
  let left = (): result<int, Sql.sqlError> => {
    let mut n = 1
    let mut tries = 0
    while n > 0 && tries < 50 {
      if tries > 0 { Task.sleep(~ms=20) }
      n = switch try side->numbers(busy) {
      | [[Sql.Int(n)]] => n
      | _ => -1
      }
      tries = tries + 1
    }
    Ok(n)
  }
  let add = (id: int) => `update stopped set n = n + 1 where id = ${id}`
  let held = db->Sql.transaction(tx => {
    let _ = try tx->Sql.execute("update stopped set n = 100 where id = 1", [])
    // Each waits for the row, alone, then as the second of a transaction.
    let late = Array.fromInitializer(8, _ =>
      Task.timeout(~ms=40, () => db->Sql.execute(add(1), []))->Result.isError
    )
    let inOne = Array.fromInitializer(4, _ =>
      Task.timeout(~ms=40, () => db->Sql.transaction(tx => {
        let _ = try tx->Sql.execute(add(2), [])
        tx->Sql.execute(add(1), [])
      }))->Result.isError
    )
    // Stopped inside one, which then cannot go on.
    let after = db->Sql.transaction(tx => {
      let _ = try tx->Sql.execute(add(3), [])
      let stopped = Task.timeout(~ms=40, () => tx->Sql.execute(add(1), []))->Result.isError
      Console.log(stopped)
      tx->Sql.execute(add(3), [])
    })
    Console.log(after)
    Console.log(`${late->Array.every(l => l)} ${inOne->Array.every(l => l)}`)
    Console.log(`${try left()} at the server`)
    Ok()
  })
  Console.log(held)
  Task.sleep(~ms=100)
  Console.log(try side->numbers("select id, n from stopped order by id"))
  // The pool has all its places again.
  Console.log([1, 2, 3]->Task.map(i => db->numbers(`select ${i}::int from pg_sleep(0.05)`)))
  side->Sql.executeMultiple("drop table stopped")
}
"#;
    let out = run_app_with(root.path(), main, &[], &[url]);
    insta::assert_snapshot!(out);
}

#[test]
fn postgres_updates_miss_no_row_whose_key_changes() {
    // Attack round 28 (D484): an `update` by filters was written as one of
    // the rows that a select had found by their key, and passed over each
    // that had got another key by the time it was free.
    let Ok(url) = std::env::var("HEX_TEST_POSTGRES") else {
        eprintln!("skipped: set HEX_TEST_POSTGRES, or run scripts/postgres.sh");
        return;
    };
    runtime();
    let root = TempDir::new("postgres-renamed");
    let main = r#"@deriving(Query.Table)
@name("renamed")
type item = {@primary id: int, kind: string, n: int}

pub let main = (args: array<string>): result<unit, Sql.sqlError> => {
  let db = try Postgres.connect(args->Array.unsafeGet(0))
  try db->Sql.executeMultiple(`drop table if exists renamed;
    create table renamed (id bigint primary key, kind text collate "C" not null, n bigint not null);
    insert into renamed select i, 'a', 0 from generate_series(1, 50) as i`)
  let add = renamed->Query.filter(r => r.kind == "a")->Query.update(r => {...r, n: r.n + 1})
  let added = Shared.make("")
  Task.scope(s => {
    let held = db->Sql.transaction(tx => {
      let _ = try tx->Sql.execute("update renamed set id = id + 1000 where id <= 20", [])
      s->Task.spawn(() => {
        let all = `${db->Query.run(add)}`
        let _ = added->Shared.update(_ => all)
      })
      Task.sleep(~ms=300)
      Ok()
    })
    Console.log(held)
  })
  Console.log(added->Shared.get)
  let sums = try db->Sql.execute("select n, count(*) from renamed group by n order by n", [])
  Console.log(sums.rows)
  db->Sql.executeMultiple("drop table renamed")
}
"#;
    let out = run_app_with(root.path(), main, &[], &[url]);
    insta::assert_snapshot!(out);
}

#[test]
fn postgres_finds_options_by_their_index() {
    // Attack round 29 (D485): `==` on an optional column was written `is not
    // distinct from`, which no index of Postgres serves, and an index on one
    // had NULL last, where `Query.sortBy` has `None` first: each read the
    // whole table.
    let Ok(url) = std::env::var("HEX_TEST_POSTGRES") else {
        eprintln!("skipped: set HEX_TEST_POSTGRES, or run scripts/postgres.sh");
        return;
    };
    runtime();
    let root = TempDir::new("postgres-options");
    let main = r#"@deriving(Query.Table)
@name("sites")
@index(["rank", "id"])
type site = {
  @primary id: int,
  @index owner?: string,
  @uuid @index token?: string,
  @index checked?: Date.t,
  rank?: int,
}

// How many times `f` read the whole table, and what it gave.
let scans = (db: Postgres.t, f: Postgres.t => result<'a, Sql.sqlError>): result<(int, 'a), Sql.sqlError> =>
  db->Sql.transaction(tx => {
    let count = () => {
      let read = try tx->Sql.execute("select seq_scan from pg_stat_xact_user_tables where relname = 'sites'", [])
      switch read.rows {
      | [[Sql.Int(n)]] => Ok(n)
      | rows => Error(Sql.Decode(`${rows}`))
      }
    }
    let before = try count()
    let given = try f(tx)
    Ok(((try count()) - before, given))
  })->Result.flatMap(r => r)

pub let main = (args: array<string>): result<unit, Sql.sqlError> => {
  let db = try Postgres.connect(args->Array.unsafeGet(0))
  // As `hex db generate` writes them.
  try db->Sql.executeMultiple(`drop table if exists sites;
    create table sites (id bigint not null primary key, owner text collate "C", token uuid,
      checked timestamptz(3), rank bigint);
    create index sites_owner_idx on sites (owner nulls first);
    create index sites_token_idx on sites (token nulls first);
    create index sites_checked_idx on sites (checked nulls first);
    create index sites_rank_id_idx on sites (rank nulls first, id)`)
  let _ = try db->Sql.execute(`insert into sites select i,
    case when i % 2 = 0 then 'o' || i end,
    case when i % 2 = 0 then ('00000000-0000-4000-8000-' || lpad(i::text, 12, '0'))::uuid end,
    case when i % 2 = 0 then timestamptz '2027-01-01' + i * interval '1 second' end,
    case when i % 2 = 0 then i end from generate_series(1, 20000) as i`, [])
  let _ = try db->Sql.execute("analyze sites", [])
  let ids = (q: Query.query<site>) => db->scans(tx => tx->Query.all(q->Query.map(s => s.id)))
  let who = Some("o8")
  let none: option<string> = None
  Console.log(ids(sites->Query.filter(s => s.owner == Some("o6"))))
  Console.log(ids(sites->Query.filter(s => s.owner == who && s.rank == Some(8))))
  Console.log(ids(sites->Query.filter(s => s.token == Some("00000000-0000-4000-8000-000000000010"))))
  let token = Some("00000000-0000-4000-8000-000000000012")
  Console.log(ids(sites->Query.filter(s => s.token == token)))
  let wrong = Some("none")
  Console.log(ids(sites->Query.filter(s => s.token == wrong)))
  Console.log(ids(sites->Query.filter(s => s.owner == none && s.id < 6)->Query.sortBy(s => s.id, Query.Asc)))
  Console.log(ids(sites->Query.sortBy(s => s.checked, Query.Desc)->Query.take(2)))
  Console.log(ids(sites->Query.sortBy(s => s.checked, Query.Asc)->Query.take(2))->Result.map(((n, got)) => (n, Array.length(got))))
  // An index that ends with the key serves a write too, both ways.
  Console.log(db->scans(tx => tx->Query.run(
    sites->Query.sortBy(s => s.rank, Query.Asc)->Query.take(3)->Query.update(s => {...s, owner: "ranked"}),
  )))
  Console.log(db->scans(tx => tx->Query.run(
    sites->Query.sortBy(s => s.rank, Query.Desc)->Query.take(3)->Query.update(s => {...s, owner: "ranked"}),
  )))
  Console.log(ids(sites->Query.filter(s => s.owner == Some("ranked"))->Query.sortBy(s => s.id, Query.Asc)))
  db->Sql.executeMultiple("drop table sites")
}
"#;
    let out = run_app_with(root.path(), main, &[], &[url]);
    insta::assert_snapshot!(out);
}

#[test]
fn postgres_runs_queries_in_steps() {
    // Attack round 30 (D486): a query put together in steps read, numbered
    // and sorted the whole table in each, compared a UUID as text, and a
    // comparison with an `option` from outside, or `<` on an optional column,
    // used no index once Postgres kept one plan for every value. The rows are
    // those of an array (`query_cases/steps.hex`), and nothing of it reads
    // the whole table.
    let Ok(url) = std::env::var("HEX_TEST_POSTGRES") else {
        eprintln!("skipped: set HEX_TEST_POSTGRES, or run scripts/postgres.sh");
        return;
    };
    runtime();
    let root = TempDir::new("postgres-steps");
    let app = root.path().join("app");
    let main = r#"@deriving(Query.Table)
@name("step_orders")
type order = {
  @primary @uuid id: string,
  @references(order) buyer?: string,
  region?: string,
  paid?: Date.t,
  total: int,
}

let uuid = (n: int): string => `00000000-0000-4000-8000-${Int.toString(n)->String.padStart(12, "0")}`

// How many times `f` read the whole table, and how many rows it gave, the
// last of eight times: from the sixth on, Postgres may keep one plan.
let scans = (db: Postgres.t, what: string, f: (Postgres.t, int) => result<array<'a>, Sql.sqlError>): result<unit, Sql.sqlError> =>
  db->Sql.transaction(tx => {
    let count = () => {
      let read = try tx->Sql.execute("select seq_scan from pg_stat_xact_user_tables where relname = 'step_orders'", [])
      switch read.rows {
      | [[Sql.Int(n)]] => Ok(n)
      | rows => Error(Sql.Decode(`${rows}`))
      }
    }
    let before = try count()
    let mut rows = 0
    for i in 1 to 8 { rows = Array.length(try f(tx, i * 1000)) }
    Console.log(`${what}: ${(try count()) - before} scans, ${rows} rows`)
    Ok()
  })->Result.flatMap(r => r)

pub let main = (_args: array<string>): result<unit, Sql.sqlError> => {
  let db = try Postgres.connect(Env.get("TEST_DB")->Option.getOr(""))
  for line in try Steps.steps(db, true) { Console.log(line) }
  for line in try Steps.ties(db) { Console.log(line) }
  for line in try Steps.names(db) { Console.log(line) }
  // As `hex db generate` writes them.
  try db->Sql.executeMultiple(`drop table if exists step_orders;
    create table step_orders (id uuid not null primary key, buyer uuid, region text collate "C",
      paid timestamptz(3), total bigint not null);
    create index step_orders_buyer_idx on step_orders (buyer nulls first);
    create index step_orders_region_idx on step_orders (region nulls first);
    create index step_orders_paid_idx on step_orders (paid nulls first)`)
  let _ = try db->Sql.execute(`insert into step_orders select
    ('00000000-0000-4000-8000-' || lpad(i::text, 12, '0'))::uuid,
    case when i % 2 = 0 then ('00000000-0000-4000-8000-' || lpad((i / 10)::text, 12, '0'))::uuid end,
    case when i % 2 = 0 then 'r' || i / 10 end,
    case when i % 2 = 0 then timestamptz '2027-01-01' + i * interval '1 minute' end,
    i from generate_series(1, 20000) as i`, [])
  let _ = try db->Sql.execute("analyze step_orders", [])
  let all = step_orders->Query.filter(o => o.total >= 0)
  let newest = step_orders->Query.sortBy(o => o.paid, Query.Desc)
  let some = (i: int): option<string> => Some(`r${i}`)
  let day = (i: int): Date.t => Date.fromTime(1798761600000 + i * 60000)
  try db->scans("newest of the rest", (tx, _) => {
    let rest = newest->Query.filter(o => o.total >= 0)
    tx->Query.all(rest->Query.take(20))
  })
  try db->scans("by the key", (tx, i) => tx->Query.all(all->Query.filter(o => o.id == uuid(i))))
  try db->scans("by a UUID", (tx, i) => tx->Query.all(all->Query.filter(o => o.buyer == Some(uuid(i / 10)))))
  try db->scans("after a UUID", (tx, i) => tx->Query.all(all->Query.filter(o => o.id > uuid(i + 11990))->Query.sortBy(o => o.id, Query.Asc)->Query.take(5)))
  try db->scans("by an option", (tx, i) => tx->Query.all(all->Query.filter(o => o.region == some(i / 10))))
  try db->scans("in a range", (tx, i) => tx->Query.all(step_orders->Query.filter(o => o.paid >= Some(day(i)) && o.paid < Some(day(i + 10)))))
  try db->scans("before a date", (tx, i) => tx->Query.all(step_orders->Query.filter(o => o.paid != None && o.paid < Some(day(i)))->Query.sortBy(o => o.paid, Query.Desc)->Query.take(5)))
  db->Sql.executeMultiple("drop table step_orders")
}
"#;
    write_pkg(
        &app,
        "app",
        "",
        &[
            ("src/main.hex", main),
            ("src/steps.hex", include_str!("query_cases/steps.hex")),
        ],
    );
    let built = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("build")
        .current_dir(&app)
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let ran = Command::new(app.join("app"))
        .env("HEX_LEAK_CHECK", "1")
        .env("TEST_DB", &url)
        .output()
        .unwrap();
    assert!(
        ran.status.success(),
        "{}",
        String::from_utf8_lossy(&ran.stderr)
    );
    insta::assert_snapshot!(String::from_utf8_lossy(&ran.stdout), @r#"
1008 queries, 2890 rows
ties looked at
light [3], low [3]
marks ["\u{6}1\u{7}null\u{7}it's\u{6}\u{1}", "\u{6}1\u{7}null\u{7}it's\u{6}\u{1}", "\u{6}1\u{7}null\u{7}it's\u{6}\u{1}", "given"]
newest of the rest: 0 scans, 20 rows
by the key: 0 scans, 1 rows
by a UUID: 0 scans, 5 rows
after a UUID: 0 scans, 5 rows
by an option: 0 scans, 5 rows
in a range: 0 scans, 5 rows
before a date: 0 scans, 5 rows
"#);
}

#[test]
fn postgres_writes_alone_run_again() {
    // Attack round 26 (D482): Postgres ended one of two writes that waited
    // for each other, and a program that ran it alone, outside a
    // transaction, got the `Error`, though nothing of it was kept; and an
    // `update` after `take` locked its rows also against rows that refer to
    // them, for which they waited.
    let Ok(url) = std::env::var("HEX_TEST_POSTGRES") else {
        eprintln!("skipped: set HEX_TEST_POSTGRES, or run scripts/postgres.sh");
        return;
    };
    runtime();
    let root = TempDir::new("postgres-alone");
    let main = r#"@deriving(Query.Table)
@name("owners")
type owner = {@primary id: int, @unique code: int, n: int}

let shown = (r: result<'a, Sql.sqlError>): string where 'a: Show =>
  switch r {
  | Ok(a) => `Ok(${a})`
  | Error(e) => Sql.message(e)
  }

pub let main = (args: array<string>): result<unit, Sql.sqlError> => {
  let db = try Postgres.connect(args->Array.unsafeGet(0))
  try db->Sql.executeMultiple(`drop table if exists owned; drop table if exists owners;
    create table owners (id bigint primary key, code bigint not null unique, n bigint not null);
    create table owned (owner bigint not null references owners (id));
    insert into owners values (1, 1, 0), (2, 2, 0)`)
  let both = "update owners set n = n + 1 where id in (1, 2)"
  let one = (id: int) => `update owners set n = n + 10 where id = ${id}`
  let alone = Shared.make("")
  Task.scope(s => {
    let inOne = db->Sql.transaction(tx => {
      let _ = try tx->Sql.execute(one(2), [])
      s->Task.spawn(() => {
        // It has the first row and waits for the second.
        let ran = shown(db->Sql.execute(both, [])->Result.map(rs => rs.rowsAffected))
        let _ = alone->Shared.update(_ => ran)
      })
      Task.sleep(~ms=300)
      let _ = try tx->Sql.execute(one(1), [])
      Ok()
    })
    Console.log(shown(inOne))
  })
  Console.log(alone->Shared.get)
  let rows = db->Sql.execute("select id, n from owners order by id", [])
  Console.log(shown(rows->Result.map(rs => rs.rows)))

  let beside = (write: () => result<int, Sql.sqlError>) =>
    db->Sql.transaction(tx => {
      let _ = try tx->Sql.execute("insert into owned values (1)", [])
      Ok(Task.timeout(~ms=1000, write)->Result.map(shown))
    })
  Console.log(beside(() => db->Query.run(
    owners->Query.sortBy(o => o.id, Query.Asc)->Query.take(1)->Query.update(o => {...o, n: 5}),
  )))
  // The new row refers to the key, so this one waits for it.
  Console.log(beside(() => db->Query.run(
    owners->Query.sortBy(o => o.id, Query.Asc)->Query.take(1)->Query.update(o => {...o, code: 7}),
  )))
  db->Sql.executeMultiple("drop table owned; drop table owners")
}
"#;
    let out = run_app_with(root.path(), main, &[], &[url]);
    insta::assert_snapshot!(out);
}

#[test]
fn postgres_conflicts_run_again() {
    // T247 (D201 (c)): the Postgres driver remembers a conflict (`40001`)
    // a transaction got, refuses its next statements as Postgres does, and
    // `finish` gives it, so `Sql.transaction` gives it whatever the
    // transaction's function made of it, and `~retries` runs it again: a
    // counter that 8 tasks add to 50 times each in `repeatable read`
    // reaches 400. It runs when `HEX_TEST_POSTGRES` is the URL of a
    // server, as `scripts/postgres.sh` sets it.
    let Ok(url) = std::env::var("HEX_TEST_POSTGRES") else {
        eprintln!("skipped: set HEX_TEST_POSTGRES, or run scripts/postgres.sh");
        return;
    };
    runtime();
    let root = TempDir::new("postgres-conflicts");
    let main = r#"let code = (r: result<'a, Sql.sqlError>): string =>
  switch r {
  | Ok(_) => "ok"
  | Error(Sql.Database({code})) => code
  | Error(e) => `${e}`
  }

pub let main = (args: array<string>): result<unit, Sql.sqlError> => {
  let db = try Postgres.connect(`${args->Array.unsafeGet(0)}?max=10`)
  try db->Sql.executeMultiple("drop table if exists c; create table c (id int primary key, n int not null); insert into c values (1, 0)")
  let serial = "set transaction isolation level repeatable read"
  // A transaction whose snapshot is older than another's update.
  let (first, finishFirst) = try db.begin()
  let _ = try first->Sql.executeMultiple(serial)
  let _ = try first->Sql.execute("select n from c", [])
  let _ = try db->Sql.execute("update c set n = 5 where id = 1", [])
  let lost = first->Sql.execute("update c set n = n + 1 where id = 1", [])
  Console.log(`${code(lost)} ${lost->Result.mapError(Sql.isConflict) == Error(true)}`)
  Console.log(code(first->Sql.execute("select 1", [])))
  Console.log(code(finishFirst(false)))
  // The transaction's function makes the conflict its own error; the
  // transaction gives the conflict.
  let gave = db->Sql.transaction(tx => {
    let _ = tx->Sql.executeMultiple(serial)
    let _ = tx->Sql.execute("select n from c", [])
    let _ = db->Sql.execute("update c set n = 6 where id = 1", [])
    switch tx->Sql.execute("update c set n = n + 1 where id = 1", []) {
    | Ok(_) => Ok()
    | Error(_) => Error("mine")
    }
  })
  Console.log(code(gave))
  Task.scope(s => {
    for _ in 1 to 8 {
      s->Task.spawn(() => {
        for _ in 1 to 50 {
          let done = db->Sql.transaction(tx => {
            try tx->Sql.executeMultiple(serial)
            let rs = try tx->Sql.execute("select n from c where id = 1", [])
            let n = switch rs->Sql.get(0, "n") {
            | Some(Sql.Int(n)) => n
            | _ => -1
            }
            let _ = try tx->Sql.execute("update c set n = $1 where id = 1", [Sql.Int(n + 1)])
            Ok()
          }, ~retries=1000)
          switch done {
          | Ok(Ok()) => ()
          | other => Console.log(other)
          }
        }
      })
    }
  })
  Console.log((try db->Sql.execute("select n from c", [])).rows)
  Sql.close(db)
  Ok()
}
"#;
    let ran = run_app_with(root.path(), main, &[], &[url]);
    assert_eq!(ran, "40001 true\n40001\n40001\n40001\n[[Int(406)]]\n");
}

#[test]
fn postgres_answers_go_to_who_asked() {
    // A statement that a `Task.timeout` stopped inside a transaction left
    // its answer on the connection, where the next statement read it as its
    // own, and each one after that the answer of the one before: once the
    // connection was back in the pool, in other tasks too. Two tasks of one
    // transaction read each other's answers, a `tx` kept after its
    // transaction ran in someone else's, a cancelled one took its place in
    // the pool with it, and `COMMIT` after a failed statement, which
    // Postgres answers with `ROLLBACK`, was told as committed. It runs when
    // `HEX_TEST_POSTGRES` is the URL of a server, as `scripts/postgres.sh`
    // sets it.
    let Ok(url) = std::env::var("HEX_TEST_POSTGRES") else {
        eprintln!("skipped: set HEX_TEST_POSTGRES, or run scripts/postgres.sh");
        return;
    };
    runtime();
    let root = TempDir::new("postgres-answers");
    let main = r#"let ask = (db: Postgres.t, i: int): string =>
  switch db->Sql.execute("select $1::int as n", [Sql.Int(i)]) {
  | Ok({rows: [[Sql.Int(n)]]}) => if n == i { "its own" } else { `the answer of ${n}` }
  | Ok(rs) => `${rs.rows}`
  | Error(e) => Sql.message(e)
  }

let slow = (db: Postgres.t): string =>
  switch Task.timeout(~ms=30, () => db->Sql.execute("select 'late', pg_sleep(0.2)", [])) {
  | Ok(_) => "in time"
  | Error(Timeout) => "late"
  }

pub let main = (args: array<string>): result<unit, Sql.sqlError> => {
  let db = try Postgres.connect(`${args->Array.unsafeGet(0)}?max=1`)
  let cut = db->Sql.transaction(tx => {
    Console.log(slow(tx))
    Console.log(ask(tx, 1))
    Ok()
  })
  Console.log(cut->Result.mapError(Sql.message))
  Console.log(`${ask(db, 2)}, ${ask(db, 3)}`)
  Console.log(`${slow(db)}, ${ask(db, 4)}`)
  let kept: Shared.t<array<Postgres.t>> = Shared.make([])
  let own = db->Sql.transaction(tx => {
    kept->Shared.modify((mut k) => k->Array.push(tx))
    let answers = Array.fromInitializer(100, i => i)->Task.map(i => ask(tx, i))
    Ok(answers->Array.filter(a => a == "its own")->Array.length)
  })
  Console.log(own)
  let gone = Task.timeout(~ms=30, () => db->Sql.transaction(tx => {
    kept->Shared.modify((mut k) => k->Array.push(tx))
    Task.sleep(~ms=60000)
    Ok()
  }))
  Console.log(gone)
  for tx in kept->Shared.get { Console.log(ask(tx, 5) != "its own") }
  let failed = db->Sql.transaction(tx => {
    let _ = tx->Sql.execute("select nothing", [])
    Ok("done")
  })
  Console.log(failed->Result.mapError(Sql.message))
  Console.log(ask(db, 6))

  // D430: a transaction that a statement opened went back to the pool.
  let told = (r: result<unit, Sql.sqlError>): string =>
    switch r {
    | Ok() => "ok"
    | Error(e) => Sql.message(e)
    }
  let insert = (db: Postgres.t, n: int): string =>
    told(db->Sql.execute(`insert into left_open values (${n})`, [])->Result.map(_ => ()))
  try db->Sql.executeMultiple("drop table if exists left_open; create table left_open (k int)")
  Console.log(told(db->Sql.execute("begin", [])->Result.map(_ => ())))
  Console.log(told(db->Sql.executeMultiple("begin; insert into left_open values (1)")))
  Console.log(told(db->Sql.executeMultiple("begin; insert into left_open values (1); select nothing")))
  Console.log(insert(db, 2))
  Console.log(told(db->Sql.transaction(tx => {
    Console.log(insert(tx, 3))
    Console.log(told(tx->Sql.execute("rollback", [])->Result.map(_ => ())))
    Console.log(insert(tx, 4))
    Ok()
  })->Result.flatMap(r => r)))

  // One that begins another: what ran before it and after it was told as
  // one transaction (attack round 23, D479).
  let gone = [
    "rollback; begin",
    "commit; start transaction",
    "rollback /* a */ and\nchain",
    "COMMIT WORK AND CHAIN",
    "select nothing; select 1",
    // What is in quotes starts no comment (attack round 24, D480).
    "insert into left_open values (length('a -- b')); rollback and chain",
    "select 'a /* b', $q$ -- $q$, E'\\' /* '; abort transaction and chain",
  ]
  for sql in gone {
    Console.log(sql)
    Console.log(told(db->Sql.transaction(tx => {
      Console.log(insert(tx, 5))
      Console.log(told(tx->Sql.executeMultiple(sql)))
      Console.log(told(tx->Sql.execute("commit and chain", [])->Result.map(_ => ())))
      Console.log(insert(tx, 6))
      Ok()
    })->Result.flatMap(r => r)))
    try db->Sql.executeMultiple("delete from left_open where k = 5")
  }
  let quoted = `savepoint "rollback and chain"; select 'x; commit and chain';
    rollback to "rollback and chain" -- commit and chain
    ; select 1 as end, 2 as chain`
  Console.log(told(db->Sql.transaction(tx => tx->Sql.executeMultiple(quoted))->Result.flatMap(r => r)))
  let savepoints = `savepoint chain; insert into left_open values (7);
    rollback to savepoint chain; insert into left_open values (8); release chain`
  Console.log(told(db->Sql.transaction(tx => {
    try tx->Sql.executeMultiple(savepoints)
    let _ = try tx->Sql.execute("savepoint a", [])
    let _ = try tx->Sql.execute("rollback to a", [])
    let _ = try tx->Sql.execute("insert into left_open values (9)", [])
    Ok()
  })->Result.flatMap(r => r)))
  Sql.close(db)
  let again = try Postgres.connect(`${args->Array.unsafeGet(0)}?max=1`)
  Console.log((try again->Sql.execute("select k from left_open order by k", [])).rows)

  // `COPY ... FROM STDIN` waited for data for ever, and more than 32767
  // arguments were a panic.
  let copy = "copy left_open from stdin"
  Console.log(told(again->Sql.execute(copy, [])->Result.map(_ => ())))
  Console.log(told(again->Sql.executeMultiple(`${copy}; select 1`)))
  let many = (n: int): string => {
    let places = Array.fromInitializer(n, i => `$${i + 1}::int`)->Array.join(", ")
    let args = Array.fromInitializer(n, i => Sql.Int(i))
    switch again->Sql.execute(`select max(v) from unnest(array[${places}]) as t(v)`, args) {
    | Ok(rs) => `${rs.rows}`
    | Error(e) => Sql.message(e)
    }
  }
  Console.log(many(65535))
  Console.log(many(65536))
  Console.log(ask(again, 7))
  let _ = try again->Sql.execute("drop table left_open", [])
  Sql.close(again)
  Ok()
}
"#;
    let ran = run_app_with(root.path(), main, &[], &[url]);
    insta::assert_snapshot!(ran);
}

const POSTGRES_APP: &str = r##"@deriving(Sql)
type user = {id: int, name: string, email: string, admin: bool, avatar: option<bytes>, score: option<float>}

let everyone = (db: Sql.t<'d>): result<array<user>, Sql.sqlError> => {
  let rs = try db->Sql.execute("select id, name, email, admin, avatar, score from users order by id", [])
  rs->Sql.rows
}

let count = (db: Sql.t<'d>, table: string): int =>
  switch db->Sql.execute(`select count(*) as n from ${table}`, []) {
  | Ok(rs) =>
    switch rs->Sql.get(0, "n") {
    | Some(Sql.Int(n)) => n
    | _ => -1
    }
  | Error(_) => -1
  }

let pid = (db: Sql.t<'d>): int =>
  switch db->Sql.execute("select pg_backend_pid() as pid", []) {
  | Ok(rs) =>
    switch rs->Sql.get(0, "pid") {
    | Some(Sql.Int(n)) => n
    | _ => -1
    }
  | Error(_) => -1
  }

let code = (r: result<'a, Sql.sqlError>): string =>
  switch r {
  | Ok(_) => "ok"
  | Error(Sql.Database({code})) => code
  | Error(Sql.Connection(_)) => "connection"
  | Error(e) => `${e}`
  }

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let url = Env.get("TEST_DB")->Option.getOr("")
  let db = try Postgres.connect(`${url}?application_name=hextest&max=4`)
  Console.log(db.dialect)
  try db->Sql.executeMultiple("drop table if exists users cascade; create table users (id serial primary key, name text not null, email text unique not null, admin boolean not null, avatar bytea, score float8, made timestamptz not null default now());")
  let ann = {id: 0, name: "Ann", email: "ann@example.com", admin: true, avatar: Some(Bytes.fromString("png")), score: Some(1.5)}
  let made = try db->Sql.execute("insert into users (name, email, admin, avatar, score) values (:name, :email, :admin, :avatar, :score) returning id", [], ~named=userToSql(ann))
  Console.log((made.rows, made.rowsAffected, made.lastInsertRowid))
  let bo = try db->Sql.execute("insert into users (name, email, admin) values ($1, $2, $3)", [Sql.Text("Bo"), Sql.Text("bo@example.com"), Sql.Bool(false)])
  Console.log(bo.rowsAffected)
  Console.log(try everyone(db))
  Console.log((try db->Sql.execute("update users set admin = true where id = $1", [Sql.Int(2)])).rowsAffected)
  let typed = try db->Sql.execute("select 9007199254740993::int8 as big, 'NaN'::float8 as nan, 1.10::numeric as exact, '\\x0102'::bytea as raw, null as nothing, 'a''b :a' as quoted, :a::int + 1 as cast -- :a", [], ~named=[("a", Sql.Int(41))])
  Console.log((typed.columns, typed.rows))
  Console.log(code(db->Sql.execute("insert into users (name, email, admin) values ('C', 'ann@example.com', false)", [])))
  Console.log(code(db->Sql.execute("selec 1", [])))
  Console.log(code(db->Sql.execute("select $1::int", [Sql.Text("x")])))
  Console.log(code(db->Sql.batch([
    Sql.statement("insert into users (name, email, admin) values ('D', 'd@example.com', false)"),
    Sql.statement("insert into users (name) values ('E')"),
  ])))
  Console.log(count(db, "users"))
  let sets = try db->Sql.batch([
    Sql.statement("insert into users (name, email, admin) values ($1, $2, false)", ~args=[Sql.Text("D"), Sql.Text("d@example.com")]),
    Sql.statement("select count(*) as n from users"),
  ])
  Console.log(sets->Array.map(s => s.rows))
  let undone = db->Sql.transaction(tx =>
    switch tx->Sql.execute("delete from users", []) {
    | Ok(rs) => Error(`deleted ${rs.rowsAffected}, then changed my mind`)
    | Error(e) => Error(Sql.message(e))
    }
  )
  Console.log(undone)
  Console.log(count(db, "users"))
  let kept = db->Sql.transaction(tx =>
    switch tx->Sql.execute("delete from users where id = $1", [Sql.Int(1)]) {
    | Ok(rs) => Ok(rs.rowsAffected)
    | Error(e) => Error(Sql.message(e))
    }
  )
  Console.log(kept)
  Console.log(count(db, "users"))
  let failedInside = db->Sql.transaction(tx => {
    let _ = tx->Sql.execute("insert into users (name, email, admin) values ('F', 'f@example.com', false)", [])
    switch tx->Sql.execute("selec", []) {
    | Ok(_) => Ok("no error")
    | Error(e) => Error(Sql.message(e))
    }
  })
  Console.log(code(failedInside->Result.flatMap(r => r->Result.mapError(_ => Sql.Decode("rolled back")))))
  Console.log(count(db, "users"))
  Console.log(code(db->Sql.transaction(tx => tx.begin()->Result.map(_ => ()))->Result.flatMap(r => r)))

  // Many tasks, four connections.
  try db->Sql.executeMultiple("drop table if exists hits; create table hits (task int not null, n int not null)")
  Task.scope(s => {
    for t in 1 to 20 {
      s->Task.spawn(() => {
        for n in 1 to 10 {
          switch db->Sql.execute("insert into hits values ($1, $2)", [Sql.Int(t), Sql.Int(n)]) {
          | Ok(_) => ()
          | Error(e) => Console.log(e)
          }
        }
      })
    }
  })
  Console.log(count(db, "hits"))
  let active = try db->Sql.execute("select count(*) as n from pg_stat_activity where application_name = 'hextest'", [])
  Console.log(active.rows)

  // A connection the server drops: one error, then a new connection.
  let single = try Postgres.connect(`${url}?max=1`)
  let before = pid(single)
  let _ = try db->Sql.execute("select pg_terminate_backend($1)", [Sql.Int(before)])
  Console.log(code(single->Sql.execute("select 1", [])))
  let after = pid(single)
  Console.log(after > 0 && after != before)
  single->Sql.close

  // TLS, unchecked, then checked against a certificate no one signed.
  let secure = try Postgres.connect(`${url}?sslmode=no-verify`)
  Console.log((try secure->Sql.execute("select ssl from pg_stat_ssl where pid = pg_backend_pid()", [])).rows)
  secure->Sql.close
  Console.log(code(Postgres.connect(`${url}?sslmode=require`)))
  // A file of authorities asks for TLS too, and none of them signed it.
  switch Postgres.connect(`${url}?sslrootcert=${Env.get("TEST_CA")->Option.getOr("")}`) {
  | Ok(_) => Console.log("connected")
  | Error(e) => Console.log(Sql.message(e)->String.startsWith("TLS with "))
  }
  Console.log(code(Postgres.connect(url->String.replace(":secret@", ":wrong@"))))
  Console.log(code(Postgres.connect("postgres://postgres@localhost:1/x")))
  try db->Sql.executeMultiple("drop table users; drop table hits")
  db->Sql.close
  Console.log(code(db->Sql.execute("select 1", [])))

  // What is no `:name`: in a text with escapes, over a second line too, in
  // a comment inside another, in a dollar quote with any letters.
  let db = try Postgres.connect(`${url}?application_name=hexclose&max=3`)
  let named = (sql: string) =>
    Console.log(db->Sql.execute(sql, [], ~named=[("id", Sql.Int(1))])->Result.map(rs => rs.rows))
  named("select E'a\\'b :id' as a, e'\\\\' as b, :id::int as c")
  named("select E'a\\'b'\n  -- :id '\n  '\\':id' as a, :id::int as b, 'c\\' as c, :id::int as d")
  named("select E'a' -- b\n '\\' :id' as a, :id::int as b")
  named("select /* a /* b */ :id */ $é$ :id $é$ as a, $$:id$$ as b, :id::int as c")
  named("select 1 as a$b$, :id::int as \"c:id\", $b$ :id $b$ as d")

  // A transaction ends once: the connection may be another's by then.
  let (tx, finish) = try db.begin()
  let _ = try tx->Sql.execute("select 1", [])
  Console.log(code(finish(true)))
  Console.log((code(finish(true)), code(finish(false)), code(tx->Sql.execute("select 1", []))))

  // Closed: the idle connections at once, the others as they come back.
  let watch = try Postgres.connect(url)
  let left = (): int => {
    let rs = watch->Sql.execute("select count(*) as n from pg_stat_activity where application_name = 'hexclose'", [])
    switch rs->Result.map(rs => rs->Sql.get(0, "n")) {
    | Ok(Some(Sql.Int(n))) => n
    | _ => -1
    }
  }
  let until = (n: int): bool => {
    let mut tries = 0
    while left() != n && tries < 500 {
      Task.sleep(~ms=10)
      tries = tries + 1
    }
    left() == n
  }
  Task.scope(s => {
    for _ in 1 to 3 { s->Task.spawn(() => {
      let _ = db->Sql.execute("select pg_sleep(0.2)", [])
    }) }
  })
  Console.log(until(3))
  let (tx, finish) = try db.begin()
  db->Sql.close
  Console.log(until(1))
  Console.log((code(tx->Sql.execute("select 1", [])), code(db->Sql.execute("select 1", [])), code(finish(true))))
  Console.log(until(0))
  Console.log(code(db.begin()->Result.map(_ => ())))

  // A transaction whose task is cancelled gives its connection back, and so
  // does a statement, whatever holds the connection still.
  let one = try Postgres.connect(`${url}?application_name=hexclose&max=1`)
  let kept: Shared.t<array<Postgres.t>> = Shared.make([])
  let cut = (f: Postgres.t => result<unit, Sql.sqlError>): string => {
    let late = Task.timeout(~ms=20, () => one->Sql.transaction(tx => {
      kept->Shared.modify((mut k) => k->Array.push(tx))
      f(tx)
    }))
    let next = Task.timeout(~ms=20_000, () => one->Sql.execute("select 1", []))
    `${late->Result.isError} ${next->Result.map(code)}`
  }
  Console.log(cut(_ => {
    Task.sleep(~ms=60_000)
    Ok()
  }))
  Console.log(cut(tx => tx->Sql.execute("select pg_sleep(1)", [])->Result.map(_ => ())))
  Console.log(until(1))
  Console.log(one->Sql.transaction(tx => {
    kept->Shared.modify((mut k) => k->Array.push(tx))
    tx->Sql.execute("select 1", [])
  })->Result.isOk)
  Console.log(Task.timeout(~ms=20, () => one->Sql.execute("select pg_sleep(1)", []))->Result.isError)
  Console.log((until(0), kept->Shared.get->Array.length))
  watch->Sql.close
  Ok()
}
"##;

const POSTGRES_OUT: &str = "postgres
([[Int(1)]], 1, None)
1
[{id: 1, name: \"Ann\", email: \"ann@example.com\", admin: true, avatar: Some(706e67), score: Some(1.5)}, {id: 2, name: \"Bo\", email: \"bo@example.com\", admin: false, avatar: None, score: None}]
1
([\"big\", \"nan\", \"exact\", \"raw\", \"nothing\", \"quoted\", \"cast\"], [[Int(9007199254740993), Float(NaN), Text(\"1.10\"), Blob(0102), Null, Text(\"a'b :a\"), Int(42)]])
23505
42601
22P02
23502
2
[[], [[Int(3)]]]
Ok(Error(\"deleted 3, then changed my mind\"))
3
Ok(Ok(1))
2
rolled back
2
25001
200
[[Int(4)]]
connection
true
[[Bool(true)]]
connection
true
28P01
connection
connection
Ok([[Text(\"a'b :id\"), Text(\"\\\\\"), Int(1)]])
Ok([[Text(\"a'b':id\"), Int(1), Text(\"c\\\\\"), Int(1)]])
Ok([[Text(\"a' :id\"), Int(1)]])
Ok([[Text(\" :id \"), Text(\":id\"), Int(1)]])
Ok([[Int(1), Int(1), Text(\" :id \")]])
ok
(\"connection\", \"connection\", \"connection\")
true
true
(\"ok\", \"connection\", \"ok\")
true
connection
true Ok(\"ok\")
true Ok(\"ok\")
true
true
true
(true, 3)
";

#[test]
fn postgres_driver_runs_statements() {
    // T135, T226 (stdlib §6, D118, D140): `Postgres`, built in, in Hex over `Net` and
    // `Tls`, against a real server. It runs when `HEX_TEST_POSTGRES` is the
    // URL of one, as `scripts/postgres.sh` sets it: CRUD with `$n` and
    // `:name` arguments, the types of columns, SQLSTATE codes, `batch` and
    // `transaction`, twenty tasks on four connections, a connection the
    // server drops, TLS, a wrong password, and no leak.
    let Ok(url) = std::env::var("HEX_TEST_POSTGRES") else {
        eprintln!("skipped: set HEX_TEST_POSTGRES, or run scripts/postgres.sh");
        return;
    };
    runtime();
    let root = TempDir::new("postgres");
    let app = root.path().join("app");
    write_pkg(&app, "app", "", &[("src/main.hex", POSTGRES_APP)]);
    let built = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("build")
        .current_dir(&app)
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let ran = Command::new(app.join("app"))
        .env("HEX_LEAK_CHECK", "1")
        .env("TEST_DB", &url)
        .env(
            "TEST_CA",
            concat!(env!("CARGO_MANIFEST_DIR"), "/tests/tls/ca.pem"),
        )
        .output()
        .unwrap();
    assert!(
        ran.status.success(),
        "{}",
        String::from_utf8_lossy(&ran.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&ran.stdout), POSTGRES_OUT);
}

#[test]
fn postgres_queries_give_what_arrays_give() {
    // T180 (D102, D140 point 5): the queries of `query_cases/people.hex`,
    // which `queries_give_what_arrays_give` in `e2e.rs` fuzzes on SQLite,
    // written for PostgreSQL and run there on 200 sets of rows from a
    // fixed generator. It runs when `HEX_TEST_POSTGRES` is the URL of a
    // server, as `scripts/postgres.sh` sets it.
    let Ok(url) = std::env::var("HEX_TEST_POSTGRES") else {
        eprintln!("skipped: set HEX_TEST_POSTGRES, or run scripts/postgres.sh");
        return;
    };
    runtime();
    let root = TempDir::new("postgres-queries");
    let app = root.path().join("app");
    write_pkg(
        &app,
        "app",
        "",
        &[
            ("src/main.hex", include_str!("query_cases/main.hex")),
            ("src/people.hex", include_str!("query_cases/people.hex")),
        ],
    );
    let built = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("build")
        .current_dir(&app)
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let ran = Command::new(app.join("app"))
        .env("HEX_LEAK_CHECK", "1")
        .env("TEST_DB", &url)
        .output()
        .unwrap();
    assert!(
        ran.status.success(),
        "{}",
        String::from_utf8_lossy(&ran.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        "200 rounds, the same rows\n"
    );
}

#[test]
fn postgres_and_sqlite_write_the_same_rows() {
    // T182 (D102, D140 point 5, D181): the rows of `query_cases/crud.hex`
    // written and read by one program on PostgreSQL and on SQLite: the
    // same queries, written for each dialect when the program is built,
    // give the same lines, which `queries_write_rows` in `e2e.rs` checks
    // on SQLite alone. It runs when `HEX_TEST_POSTGRES` is the URL of a
    // server, as `scripts/postgres.sh` sets it.
    let Ok(url) = std::env::var("HEX_TEST_POSTGRES") else {
        eprintln!("skipped: set HEX_TEST_POSTGRES, or run scripts/postgres.sh");
        return;
    };
    runtime();
    let root = TempDir::new("postgres-crud");
    let app = root.path().join("app");
    let main = "pub let main = (_args: array<string>): result<unit, Sql.sqlError> => {
  let pg = try Postgres.connect(Env.get(\"TEST_DB\")->Option.getOr(\"\"))
  let lite = try Sqlite.connect(\"sqlite::memory:\")
  let a = try Crud.crud(pg)
  let b = try Crud.crud(lite)
  if a != b {
    Console.log(`SQLite: ${b}`)
  }
  for line in a { Console.log(line) }
  Sql.close(pg)
  Ok()
}
";
    write_pkg(
        &app,
        "app",
        "",
        &[
            ("src/main.hex", main),
            ("src/crud.hex", include_str!("query_cases/crud.hex")),
        ],
    );
    let built = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("build")
        .current_dir(&app)
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let ran = Command::new(app.join("app"))
        .env("HEX_LEAK_CHECK", "1")
        .env("TEST_DB", &url)
        .output()
        .unwrap();
    assert!(
        ran.status.success(),
        "{}",
        String::from_utf8_lossy(&ran.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        include_str!("query_cases/crud.expected")
    );
}

#[test]
fn postgres_and_sqlite_write_the_same_limited_rows() {
    // T240 (D182 (b)): the rows of `query_cases/limited.hex`, updated and
    // deleted after `sortBy`, `take` and `skip` by one program on
    // PostgreSQL and on SQLite: the same rows, in Hex's order, give the
    // same lines, which `queries_write_limited_rows` in `e2e.rs` checks on
    // SQLite alone. It runs when `HEX_TEST_POSTGRES` is the URL of a
    // server, as `scripts/postgres.sh` sets it.
    let Ok(url) = std::env::var("HEX_TEST_POSTGRES") else {
        eprintln!("skipped: set HEX_TEST_POSTGRES, or run scripts/postgres.sh");
        return;
    };
    runtime();
    let root = TempDir::new("postgres-limited");
    let app = root.path().join("app");
    let main = "pub let main = (_args: array<string>): result<unit, Sql.sqlError> => {
  let pg = try Postgres.connect(Env.get(\"TEST_DB\")->Option.getOr(\"\"))
  let lite = try Sqlite.connect(\"sqlite::memory:\")
  let a = try Limited.limited(pg)
  let b = try Limited.limited(lite)
  if a != b {
    Console.log(`SQLite: ${b}`)
  }
  for line in a { Console.log(line) }
  Sql.close(pg)
  Ok()
}
";
    write_pkg(
        &app,
        "app",
        "",
        &[
            ("src/main.hex", main),
            ("src/limited.hex", include_str!("query_cases/limited.hex")),
        ],
    );
    let built = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("build")
        .current_dir(&app)
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let ran = Command::new(app.join("app"))
        .env("HEX_LEAK_CHECK", "1")
        .env("TEST_DB", &url)
        .output()
        .unwrap();
    assert!(
        ran.status.success(),
        "{}",
        String::from_utf8_lossy(&ran.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        include_str!("query_cases/limited.expected")
    );
}

#[test]
fn postgres_and_sqlite_read_what_a_query_writes() {
    // `query_cases/alone.hex` by one program on PostgreSQL and on SQLite,
    // the same lines, which `queries_read_what_they_write_themselves` in
    // `e2e.rs` checks on SQLite alone, and the conditions on a UUID of
    // `query_cases/uuids.hex`. Then what only PostgreSQL has: a
    // `bytea` written with `bytea_output = 'escape'`, and a time further
    // than a `Date.t` goes. It runs when `HEX_TEST_POSTGRES` is the URL of a
    // server, as `scripts/postgres.sh` sets it.
    let Ok(url) = std::env::var("HEX_TEST_POSTGRES") else {
        eprintln!("skipped: set HEX_TEST_POSTGRES, or run scripts/postgres.sh");
        return;
    };
    runtime();
    let root = TempDir::new("postgres-alone");
    let app = root.path().join("app");
    let main = r#"@deriving(Query.Table)
@name("bodies")
type body = {@primary id: int, raw: bytes, at: Date.t}

pub let main = (_args: array<string>): result<unit, Sql.sqlError> => {
  let pg = try Postgres.connect(Env.get("TEST_DB")->Option.getOr(""))
  let lite = try Sqlite.connect("sqlite::memory:")
  let a = try Alone.alone(pg, Alone.postgresTables)
  let b = try Alone.alone(lite, Alone.sqliteTables)
  if a != b {
    Console.log(`SQLite: ${b}`)
  }
  for line in a { Console.log(line) }
  for line in try Uuids.differences(pg, Uuids.postgresTables) { Console.log(line) }
  try pg->Sql.executeMultiple("drop table if exists bodies; create table bodies (id bigint primary key, raw bytea not null, at timestamptz(3) not null)")
  let raw = Bytes.fromString("\\x41 \u{0}\u{1f}~é")
  let _ = try pg->Query.run(Query.insert(bodies, {id: 1, raw, at: Date.fromTime(0)}))
  let read: result<array<body>, Sql.sqlError> = try Sql.transaction(pg, tx => {
    let _ = try tx->Sql.execute("set local bytea_output = 'escape'", [])
    tx->Query.all(bodies)
  })
  Console.log(`${read->Result.map(l => l->Array.map(row => row.raw == raw))}`)
  try pg->Sql.executeMultiple("update bodies set at = '290000-01-01 00:00:00+00'")
  Console.log(`${pg->Query.all(bodies)}`)
  Sql.close(pg)
  Ok()
}
"#;
    write_pkg(
        &app,
        "app",
        "",
        &[
            ("src/main.hex", main),
            ("src/alone.hex", include_str!("query_cases/alone.hex")),
            ("src/uuids.hex", include_str!("query_cases/uuids.hex")),
        ],
    );
    let built = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("build")
        .current_dir(&app)
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let ran = Command::new(app.join("app"))
        .env("HEX_LEAK_CHECK", "1")
        .env("TEST_DB", &url)
        .output()
        .unwrap();
    assert!(
        ran.status.success(),
        "{}",
        String::from_utf8_lossy(&ran.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        format!(
            "{}270 conditions on a UUID\nOk([true])\nError(column at holds a time 9089348860800000 ms from 1970, \
             further than a date goes)\n",
            include_str!("query_cases/alone.expected")
        )
    );
}

#[test]
fn postgres_and_sqlite_write_the_same_rows_by_other_keys() {
    // T241 (D184 (b), D185): the rows of `query_cases/keys.hex`, in tables
    // without a primary key created by the DDL `Query.Table` writes (with
    // indexes and a unique key over three columns), updated and deleted
    // after `sortBy`, `take` and `skip` by a `@unique` field and by that
    // key, by one program on PostgreSQL and on SQLite: the same lines,
    // which `queries_write_rows_by_other_keys` in `e2e.rs` checks on SQLite
    // alone. It runs when `HEX_TEST_POSTGRES` is the URL of a
    // server, as `scripts/postgres.sh` sets it.
    let Ok(url) = std::env::var("HEX_TEST_POSTGRES") else {
        eprintln!("skipped: set HEX_TEST_POSTGRES, or run scripts/postgres.sh");
        return;
    };
    runtime();
    let root = TempDir::new("postgres-keys");
    let app = root.path().join("app");
    let main = "pub let main = (_args: array<string>): result<unit, Sql.sqlError> => {
  let pg = try Postgres.connect(Env.get(\"TEST_DB\")->Option.getOr(\"\"))
  let lite = try Sqlite.connect(\"sqlite::memory:\")
  let a = try Keys.keys(pg)
  let b = try Keys.keys(lite)
  if a != b {
    Console.log(`SQLite: ${b}`)
  }
  for line in a { Console.log(line) }
  Sql.close(pg)
  Ok()
}
";
    write_pkg(
        &app,
        "app",
        "",
        &[
            ("src/main.hex", main),
            ("src/keys.hex", include_str!("query_cases/keys.hex")),
        ],
    );
    let built = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("build")
        .current_dir(&app)
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let ran = Command::new(app.join("app"))
        .env("HEX_LEAK_CHECK", "1")
        .env("TEST_DB", &url)
        .output()
        .unwrap();
    assert!(
        ran.status.success(),
        "{}",
        String::from_utf8_lossy(&ran.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        include_str!("query_cases/keys.expected")
    );
}

#[test]
fn postgres_and_sqlite_join_the_same_rows() {
    // T181 (D102): the rows of `query_cases/joins.hex` on PostgreSQL and on
    // SQLite in one program: joins by `Query.find` and queries built while
    // the program runs give the same lines, each query in one statement,
    // which `queries_join_and_are_built_while_running` in `e2e.rs` checks
    // on SQLite alone. It runs when `HEX_TEST_POSTGRES` is the URL of a
    // server, as `scripts/postgres.sh` sets it.
    let Ok(url) = std::env::var("HEX_TEST_POSTGRES") else {
        eprintln!("skipped: set HEX_TEST_POSTGRES, or run scripts/postgres.sh");
        return;
    };
    runtime();
    let root = TempDir::new("postgres-joins");
    let app = root.path().join("app");
    let main = "pub let main = (_args: array<string>): result<unit, Sql.sqlError> => {
  let pg = try Postgres.connect(Env.get(\"TEST_DB\")->Option.getOr(\"\"))
  let lite = try Sqlite.connect(\"sqlite::memory:\")
  let a = try Joins.joins(pg)
  let b = try Joins.joins(lite)
  if a != b {
    Console.log(`SQLite: ${b}`)
  }
  for line in a { Console.log(line) }
  Sql.close(pg)
  Ok()
}
";
    write_pkg(
        &app,
        "app",
        "",
        &[
            ("src/main.hex", main),
            ("src/joins.hex", include_str!("query_cases/joins.hex")),
        ],
    );
    let built = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("build")
        .current_dir(&app)
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let ran = Command::new(app.join("app"))
        .env("HEX_LEAK_CHECK", "1")
        .env("TEST_DB", &url)
        .output()
        .unwrap();
    assert!(
        ran.status.success(),
        "{}",
        String::from_utf8_lossy(&ran.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        include_str!("query_cases/joins.expected")
    );
}

#[test]
fn a_prebuilt_native_package_needs_no_cargo() {
    // T145 (D89, D128): `hex publish --native-targets` builds the
    // `[native]` crate for each target into `native/prebuilt/` in the
    // archive. A program that uses the package links the library for its
    // target, with no `cargo` on its PATH. A version published without
    // them needs cargo, and says which targets it would have had.
    runtime();
    let root = TempDir::new("prebuilt");
    let greet = root.path().join("greet");
    let registry = root.path().join("registry");
    let cargo_target = root.path().join("cargo-target");
    let host = hex_codegen_target_name();
    let write_greet = |version: &str| {
        write_pkg(
            &greet,
            "greet",
            "\n[native]\ncrate = \"native\"\n",
            &[(
                "src/hello.hex",
                "pub let hello = (name: string): string => Native.greet(name)\n",
            )],
        );
        let toml = std::fs::read_to_string(greet.join("hex.toml")).unwrap();
        std::fs::write(
            greet.join("hex.toml"),
            toml.replace("version = \"0.1.0\"", &format!("version = \"{version}\"")),
        )
        .unwrap();
        std::fs::create_dir_all(greet.join("native/src")).unwrap();
        std::fs::write(
            greet.join("native/Cargo.toml"),
            concat!(
                "[package]\nname = \"greet_native\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n",
                "[workspace]\n\n[dependencies]\nhex-ffi = \"0.0.1\"\n",
            ),
        )
        .unwrap();
        std::fs::write(
            greet.join("native/src/lib.rs"),
            "use hex_ffi::export;\n\n#[export]\npub fn greet(name: String) -> String {\n    \
             format!(\"hello, {name}\")\n}\n",
        )
        .unwrap();
    };
    let publish = |extra: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_hex"))
            .args(["publish", "--registry"])
            .arg(&registry)
            .args(["--name", "test/greet"])
            .args(extra)
            .current_dir(&greet)
            .env("CARGO_TARGET_DIR", &cargo_target)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    };
    write_greet("0.1.0");
    publish(&["--native-targets", host]);
    write_greet("0.2.0");
    publish(&[]);
    // The working tree gains no `prebuilt/`: it is built beside it.
    assert!(!greet.join("native/prebuilt").exists());
    let listed = Command::new("tar")
        .arg("-tzf")
        .arg(registry.join("test/greet/0.1.0.tar.gz"))
        .output()
        .unwrap();
    let listed = String::from_utf8_lossy(&listed.stdout);
    assert!(
        listed.contains(&format!("native/prebuilt/{host}/lib.a")),
        "{listed}"
    );
    assert!(listed.contains("native/prebuilt/hex.toml"), "{listed}");

    let app = root.path().join("app");
    let use_version = |version: &str| {
        write_pkg(
            &app,
            "app",
            &format!(
                "\n[registry]\npath = \"{}\"\n\n[dependencies]\n\"test/greet\" = \"{version}\"\n",
                registry.display()
            ),
            &[(
                "src/main.hex",
                "pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
                 Console.log(Greet.Hello.hello(\"Hex\"))\n  Ok()\n}\n",
            )],
        );
        let _ = std::fs::remove_file(app.join("hex.lock"));
        Command::new(env!("CARGO_BIN_EXE_hex"))
            .arg("build")
            .current_dir(&app)
            .env("HEX_CACHE", root.path().join("cache"))
            // No Rust toolchain: only the system's tools.
            .env("PATH", "/usr/bin:/bin")
            .output()
            .unwrap()
    };
    let built = use_version("0.1");
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let ran = Command::new(app.join("app"))
        .env("HEX_LEAK_CHECK", "1")
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "hello, Hex\n");
    assert!(ran.status.success());

    let failed = use_version("0.2");
    assert_eq!(failed.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&failed.stderr);
    assert!(
        stderr.contains("has no prebuilt libraries, and `cargo` is not installed"),
        "{stderr}"
    );

    // Attack round 17: unpacked and its source changed, the bindings were of
    // the new source and the library of the old one, which read a number as
    // a text.
    let copy = root.path().join("copy");
    std::fs::create_dir_all(&copy).unwrap();
    let unpacked = Command::new("tar")
        .arg("-xzf")
        .arg(registry.join("test/greet/0.1.0.tar.gz"))
        .arg("-C")
        .arg(&copy)
        .status()
        .unwrap();
    assert!(unpacked.success());
    write_pkg(
        &app,
        "app",
        "\n[dependencies]\ngreet = { path = \"../copy\" }\n",
        &[(
            "src/main.hex",
            "pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
             Console.log(Greet.Hello.hello(4096))\n  Ok()\n}\n",
        )],
    );
    let _ = std::fs::remove_file(app.join("hex.lock"));
    let build = |path: &str| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_hex"));
        command.arg("build").current_dir(&app);
        if !path.is_empty() {
            command.env("PATH", path);
        }
        let built = command.env("CARGO_TARGET_DIR", &cargo_target).output();
        let built = built.unwrap();
        let stderr = String::from_utf8_lossy(&built.stderr).into_owned();
        (built.status.code(), stderr)
    };
    let changed = || {
        let (status, stderr) = build("/usr/bin:/bin");
        assert_eq!(status, Some(1), "{stderr}");
        assert!(
            stderr.contains("has prebuilt libraries of other source than it has now"),
            "{stderr}"
        );
    };
    let hello = copy.join("src/hello.hex");
    let number = "pub let hello = (_: int): string => Native.greet(4096i64)\n";
    let text = std::fs::read_to_string(&hello).unwrap();
    std::fs::write(
        &hello,
        text.replace("name: string", "_: int")
            .replace("(name)", "(\"Hex\")"),
    )
    .unwrap();
    let (status, stderr) = build("/usr/bin:/bin");
    assert_eq!(status, Some(0), "{stderr}");
    // Attack round 20: what is not Rust makes the library too, and so does
    // where a line ends, which only ends a comment.
    let lock = copy.join("native/Cargo.lock");
    let text = std::fs::read_to_string(&lock).unwrap();
    std::fs::write(&lock, format!("{text}\n")).unwrap();
    changed();
    std::fs::write(&lock, text).unwrap();
    std::fs::write(copy.join("native/word.c"), "int word;\n").unwrap();
    changed();
    std::fs::remove_file(copy.join("native/word.c")).unwrap();
    let (status, stderr) = build("/usr/bin:/bin");
    assert_eq!(status, Some(0), "{stderr}");
    let library = copy.join("native/src/lib.rs");
    let text = std::fs::read_to_string(&library).unwrap();
    std::fs::write(&library, text.replacen('\n', " ", 1)).unwrap();
    changed();
    std::fs::write(&library, text.replace("name: String", "name: i64")).unwrap();
    std::fs::write(&hello, number).unwrap();
    changed();
    let (status, stderr) = build("");
    assert_eq!(status, Some(0), "{stderr}");
    let ran = Command::new(app.join("app")).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "hello, 4096\n");
}

/// The name of this machine's prebuilt library (D128).
fn hex_codegen_target_name() -> &'static str {
    match (cfg!(target_os = "macos"), cfg!(target_arch = "x86_64")) {
        (true, true) => "x86_64-macos",
        (true, false) => "aarch64-macos",
        (false, true) => "x86_64-linux-gnu",
        (false, false) => "aarch64-linux-gnu",
    }
}

/// A small package with a native crate in `crate_dir`, whose `shout`
/// answers with `word`.
fn write_native_package(dir: &Path, name: &str, version: &str, crate_dir: &str, word: &str) {
    write_pkg(
        dir,
        name,
        &format!("\n[native]\ncrate = \"{crate_dir}\"\n"),
        &[(
            "src/say.hex",
            "pub let say = (name: string): string => Native.shout(name)\n",
        )],
    );
    let toml = std::fs::read_to_string(dir.join("hex.toml")).unwrap();
    std::fs::write(
        dir.join("hex.toml"),
        toml.replace("version = \"0.1.0\"", &format!("version = \"{version}\"")),
    )
    .unwrap();
    let native = dir.join(crate_dir);
    std::fs::create_dir_all(native.join("src")).unwrap();
    std::fs::write(
        native.join("Cargo.toml"),
        format!(
            "[package]\nname = \"{name}_native\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n\
             [workspace]\n\n[dependencies]\nhex-ffi = \"0.0.1\"\n"
        ),
    )
    .unwrap();
    std::fs::write(
        native.join("src/lib.rs"),
        format!(
            "use hex_ffi::export;\n\n#[export]\npub fn shout(name: String) -> String {{\n    \
             format!(\"{word}, {{name}}\")\n}}\n"
        ),
    )
    .unwrap();
}

/// Puts the package in `dir` into `registry` as `id` at `version` by hand,
/// as an archive `hex publish` did not make: every file under `dir` but
/// `target` directories.
fn publish_by_hand(dir: &Path, registry: &Path, id: &str, version: &str) {
    let home = registry.join(id);
    std::fs::create_dir_all(&home).unwrap();
    let archive = home.join(format!("{version}.tar.gz"));
    let packed = Command::new("tar")
        .arg("-czf")
        .arg(&archive)
        .args(["--exclude", "target", "-C"])
        .arg(dir)
        .args(["hex.toml", "src"])
        .args(
            std::fs::read_dir(dir)
                .unwrap()
                .filter_map(|e| e.ok())
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|n| !["hex.toml", "src", "target", "hex.lock"].contains(&n.as_str())),
        )
        .env("COPYFILE_DISABLE", "1")
        .status()
        .unwrap();
    assert!(packed.success());
    let checksum = hex_types::registry::digest(&std::fs::read(&archive).unwrap());
    std::fs::write(
        home.join("index.toml"),
        format!("[[release]]\nversion = \"{version}\"\nchecksum = \"{checksum}\"\n"),
    )
    .unwrap();
}

#[test]
fn native_crates_from_a_registry_build_locked() {
    // R14 (D119): `hex publish` puts the native crate's `Cargo.lock` in the
    // archive and refuses a package without one; a build from the registry
    // keeps to it (`cargo --locked`), and a second build finds the package
    // unchanged, also when the crate is not in `native/`. An archive
    // without the lock still builds, with a warning. A crate path that
    // leaves the package is refused when the package is used.
    runtime();
    let root = TempDir::new("native-locked");
    let registry = root.path().join("registry");
    let cache = root.path().join("cache");
    let target = root.path().join("cargo-target");
    let greet = root.path().join("greet");
    let shout = root.path().join("shout");
    write_native_package(&greet, "greet", "0.1.0", "native", "hello");
    write_native_package(&shout, "shout", "0.1.0", "ffi", "HEY");
    let hex = |dir: &Path, args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_hex"))
            .args(args)
            .current_dir(dir)
            .env("HEX_CACHE", &cache)
            .env("CARGO_TARGET_DIR", &target)
            .output()
            .unwrap()
    };
    let publish = |dir: &Path, id: &str| {
        hex(
            dir,
            &[
                "publish",
                "--registry",
                registry.to_str().unwrap(),
                "--name",
                id,
            ],
        )
    };
    // Never built: no `Cargo.lock` to publish.
    let refused = publish(&greet, "test/greet");
    assert_eq!(refused.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&refused.stderr);
    assert!(
        stderr.contains("the native crate `native` has no `Cargo.lock`; run `hex test` once"),
        "{stderr}"
    );
    // Built once as path dependencies, which writes each crate's lock.
    let main = "pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
                Console.log(Greet.Say.say(\"a\"))\n  Console.log(Shout.Say.say(\"b\"))\n  Ok()\n}\n";
    let dev = root.path().join("dev");
    write_pkg(
        &dev,
        "dev",
        &format!(
            "\n[dependencies]\ngreet = {{ path = \"{}\" }}\nshout = {{ path = \"{}\" }}\n",
            greet.display(),
            shout.display()
        ),
        &[("src/main.hex", main)],
    );
    let built = hex(&dev, &["build"]);
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    assert!(greet.join("native/Cargo.lock").is_file());
    assert!(shout.join("ffi/Cargo.lock").is_file());
    for (dir, id) in [(&greet, "test/greet"), (&shout, "test/shout")] {
        let published = publish(dir, id);
        assert!(
            published.status.success(),
            "{}",
            String::from_utf8_lossy(&published.stderr)
        );
    }
    let listed = Command::new("tar")
        .arg("-tzf")
        .arg(registry.join("test/shout/0.1.0.tar.gz"))
        .output()
        .unwrap();
    let listed = String::from_utf8_lossy(&listed.stdout);
    assert!(listed.contains("ffi/Cargo.lock"), "{listed}");
    assert!(!listed.contains("target"), "{listed}");

    // From the registry, twice: the second build finds nothing changed.
    let app = root.path().join("app");
    write_pkg(
        &app,
        "app",
        &format!(
            "\n[registry]\npath = \"{}\"\n\n[dependencies]\n\"test/greet\" = \"0.1\"\n\"test/shout\" = \"0.1\"\n",
            registry.display()
        ),
        &[("src/main.hex", main)],
    );
    for round in 0..2 {
        let built = hex(&app, &["build"]);
        let stderr = String::from_utf8_lossy(&built.stderr);
        assert!(built.status.success(), "round {round}: {stderr}");
        assert!(!stderr.contains("warning"), "round {round}: {stderr}");
    }
    let ran = Command::new(app.join("app")).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "hello, a\nHEY, b\n");

    // An archive from before archives carried the lock.
    let old = root.path().join("old");
    write_native_package(&old, "old", "0.3.0", "native", "old");
    publish_by_hand(&old, &registry, "test/old", "0.3.0");
    let uses_old = root.path().join("uses-old");
    write_pkg(
        &uses_old,
        "usesold",
        &format!(
            "\n[registry]\npath = \"{}\"\n\n[dependencies]\n\"test/old\" = \"0.3\"\n",
            registry.display()
        ),
        &[(
            "src/main.hex",
            "pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
             Console.log(Old.Say.say(\"c\"))\n  Ok()\n}\n",
        )],
    );
    let built = hex(&uses_old, &["build"]);
    let stderr = String::from_utf8_lossy(&built.stderr);
    assert!(built.status.success(), "{stderr}");
    assert!(
        stderr.contains("was published without the `Cargo.lock` of its native crate"),
        "{stderr}"
    );
    let ran = Command::new(uses_old.join("usesold")).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "old, c\n");

    // A crate outside the package.
    let evil = root.path().join("evil");
    write_native_package(&evil, "evil", "0.1.0", "native", "evil");
    let toml = std::fs::read_to_string(evil.join("hex.toml")).unwrap();
    std::fs::write(
        evil.join("hex.toml"),
        toml.replace("crate = \"native\"", "crate = \"../../outside\""),
    )
    .unwrap();
    publish_by_hand(&evil, &registry, "test/evil", "0.1.0");
    let uses_evil = root.path().join("uses-evil");
    write_pkg(
        &uses_evil,
        "usesevil",
        &format!(
            "\n[registry]\npath = \"{}\"\n\n[dependencies]\n\"test/evil\" = \"0.1\"\n",
            registry.display()
        ),
        &[(
            "src/main.hex",
            "pub let main = (_args: array<string>): result<unit, Error.t> => Ok()\n",
        )],
    );
    let built = hex(&uses_evil, &["build"]);
    assert_eq!(built.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&built.stderr)
        .replace(&registry.display().to_string(), "<registry>");
    insta::assert_snapshot!(stderr);
}

#[test]
fn a_current_lock_and_a_full_cache_need_no_registry() {
    // R15: with a `hex.lock` that fits `hex.toml` and every package of it
    // in the cache (each archive with the lock's sha256, its files as they
    // were extracted), a build asks no registry: here the registry is gone.
    // A cached file that changed sends it back to the registry. A lock
    // whose version is a path is refused, with its line.
    runtime();
    let root = TempDir::new("offline");
    let reg = root.path().join("reg");
    let cache = root.path().join("cache");
    let base = root.path().join("base");
    write_pkg(
        &base,
        "base",
        "",
        &[("src/hi.hex", "pub let hi = (): string => \"hi\"\n")],
    );
    publish(&base, &reg);
    let app = root.path().join("app");
    write_pkg(
        &app,
        "app",
        // A registry by URL, read with `curl`, as one on the network is.
        &format!(
            "\n[dependencies]\nbase = \"0.1\"\n\n[registry]\nurl = \"file://{}\"\n",
            reg.display()
        ),
        &[(
            "src/main.hex",
            "pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
             Console.log(Base.Hi.hi())\n  Ok()\n}\n",
        )],
    );
    let build = || {
        Command::new(env!("CARGO_BIN_EXE_hex"))
            .arg("build")
            .current_dir(&app)
            .env("HEX_CACHE", &cache)
            .output()
            .unwrap()
    };
    let first = build();
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    let lock = std::fs::read_to_string(app.join("hex.lock")).unwrap();

    std::fs::rename(&reg, root.path().join("reg-gone")).unwrap();
    let offline = build();
    assert!(
        offline.status.success(),
        "{}",
        String::from_utf8_lossy(&offline.stderr)
    );
    let ran = Command::new(app.join("app")).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "hi\n");
    assert_eq!(std::fs::read_to_string(app.join("hex.lock")).unwrap(), lock);

    // A lock whose version would be a path in the cache.
    std::fs::write(
        app.join("hex.lock"),
        lock.replace("version = \"0.1.0\"", "version = \"0.1.0/../x\""),
    )
    .unwrap();
    let refused = build();
    assert_eq!(refused.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&refused.stderr)
        .replace(&app.canonicalize().unwrap().display().to_string(), "<app>")
        .replace(&app.display().to_string(), "<app>");
    insta::assert_snapshot!(stderr);
    std::fs::write(app.join("hex.lock"), &lock).unwrap();

    // A cached file was changed: not used as it is; the registry is asked,
    // and it is gone.
    let cached = cache.join("base/@0.1.0/src/hi.hex");
    std::fs::write(&cached, "pub let hi = (): string => \"changed\"\n").unwrap();
    let changed = build();
    assert_eq!(changed.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&changed.stderr);
    assert!(stderr.contains("index.toml"), "{stderr}");
}

#[test]
fn a_programs_own_lib_core_is_an_ordinary_module() {
    // R16: `src/lib/core/String.hex` is the program's own module, though
    // the stdlib's file has that very name, and it is checked as any
    // other: its `float.hex` is not rewritten as the stdlib's
    // template, a declaration without a value is an error there, and so
    // it is in a dependency's `lib/core`. As a folder is no part of a
    // module's name, the files are `String` and `Float`, which hide the
    // core modules in the program, and `Tools.Bytes`.
    runtime();
    let root = TempDir::new("own-lib-core");
    let app = root.path().join("app");
    let tools = root.path().join("tools");
    write_pkg(
        &tools,
        "tools",
        "",
        &[(
            "src/lib/core/Bytes.hex",
            "pub let twice = (xs: array<int>): array<int> => xs->Array.concat(xs)\n",
        )],
    );
    write_pkg(
        &app,
        "app",
        &format!(
            "\n[dependencies]\ntools = {{ path = \"{}\" }}\n",
            tools.display()
        ),
        &[
            (
                "src/main.hex",
                "pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
                 Console.log(String.shout(\"a\"))\n  \
                 Console.log(Float.half(3.0))\n  \
                 Console.log(Tools.Bytes.twice([1]))\n  \
                 Console.log((Bytes.fromString(\"abc\")->Bytes.length, 1.5 + 1.0))\n  Ok()\n}\n",
            ),
            (
                "src/lib/core/String.hex",
                "pub let shout = (s: string): string => `${s}!`\n",
            ),
            (
                "src/lib/core/float.hex",
                "pub let half = (x: float): float => x / 2.0\n",
            ),
        ],
    );
    let build = || {
        Command::new(env!("CARGO_BIN_EXE_hex"))
            .arg("build")
            .current_dir(&app)
            .output()
            .unwrap()
    };
    let built = build();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let ran = Command::new(app.join("app")).output().unwrap();
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        "a!\n1.5\n[1, 1]\n(3, 2.5)\n"
    );

    // The core `String` is hidden in the program, and the error says so.
    let main = std::fs::read_to_string(app.join("src/main.hex")).unwrap();
    std::fs::write(
        app.join("src/main.hex"),
        main.replace("String.shout(\"a\")", "String.toUpperCase(\"a\")"),
    )
    .unwrap();
    let hidden = build();
    assert_eq!(hidden.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&hidden.stderr);
    assert!(
        stderr.contains(
            "`String` here is `src/lib/core/String.hex`, which hides the core module `String`"
        ),
        "{stderr}"
    );
    std::fs::write(app.join("src/main.hex"), main).unwrap();

    // What only the stdlib may write.
    std::fs::write(
        app.join("src/lib/core/String.hex"),
        "pub let shout: string => string\n",
    )
    .unwrap();
    let refused = build();
    assert_eq!(refused.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&refused.stderr);
    assert!(
        stderr.contains("String.hex") && stderr.contains("has no value"),
        "{stderr}"
    );
    std::fs::write(
        app.join("src/lib/core/String.hex"),
        "pub let shout = (s: string): string => `${s}!`\n",
    )
    .unwrap();
    std::fs::write(
        tools.join("src/lib/core/Bytes.hex"),
        "@inout(0)\npub let twice: array<int> => unit\n",
    )
    .unwrap();
    let refused = build();
    assert_eq!(refused.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&refused.stderr);
    assert!(
        stderr.contains("Bytes.hex") && stderr.contains("has no value"),
        "{stderr}"
    );
}

/// A manifest with the lines `lines` in `[modules]`.
fn modules_manifest(lines: &str) -> String {
    format!("{}\n[modules]\n{lines}", manifest("demo"))
}

#[test]
fn modules_values_are_paths_of_built_in_modules() {
    // D138: the value of a `[modules]` line is the path of a built-in
    // module. A misspelled path names the one that is close; a core
    // module has no path; a path outside `hex/` is no built-in module;
    // and the value is a string.
    insta::assert_snapshot!(manifest_error(
        "e-mod-near",
        &modules_manifest("HexHttp = \"hex/htpp\"\n")
    ));
    insta::assert_snapshot!(manifest_error(
        "e-mod-unknown",
        &modules_manifest("Ws = \"hex/websocket\"\n")
    ));
    insta::assert_snapshot!(manifest_error(
        "e-mod-core",
        &modules_manifest("Arr = \"hex/array\"\nNum = \"hex/i32\"\n")
    ));
    insta::assert_snapshot!(manifest_error(
        "e-mod-scope",
        &modules_manifest("Pg = \"acme/postgres\"\nWeb = \"http\"\n")
    ));
    insta::assert_snapshot!(manifest_error(
        "e-mod-string",
        &modules_manifest("Raw = hex/http\nPort = 3\n")
    ));
}

#[test]
fn modules_cannot_rename_the_modules_of_test_files() {
    // `Test`, `Bench` and `Fuzz` exist in test files alone and have no
    // path, so `[modules]` cannot give them another name.
    insta::assert_snapshot!(manifest_error(
        "e-mod-tests",
        &modules_manifest("Check = \"hex/test\"\nTimer = \"hex/bench\"\nRandom = \"hex/fuzz\"\n")
    ));
    // Nor is one of them a package.
    insta::assert_snapshot!(manifest_error(
        "e-dep-tests",
        &format!(
            "{}\n[dependencies]\n\"hex/test\" = \"1.0\"\n",
            manifest("demo")
        )
    ));
}

#[test]
fn modules_names_are_new_module_names() {
    // D138: the name of a `[modules]` line is an uppercase module name
    // that is no core module, is written once, and is not the module of
    // a dependency of the same `hex.toml`; and there is one `[modules]`.
    insta::assert_snapshot!(manifest_error(
        "e-mod-lower",
        &modules_manifest("hexHttp = \"hex/http\"\n")
    ));
    insta::assert_snapshot!(manifest_error(
        "e-mod-core-name",
        &modules_manifest("Array = \"hex/http\"\nIter = \"hex/fs\"\n")
    ));
    insta::assert_snapshot!(manifest_error(
        "e-mod-twice",
        &modules_manifest("HexFs = \"hex/fs\"\nHexFs = \"hex/http\"\n")
    ));
    insta::assert_snapshot!(manifest_error(
        "e-mod-section",
        &modules_manifest("HexFs = \"hex/fs\"\n\n[modules]\nHexHttp = \"hex/http\"\n")
    ));
    insta::assert_snapshot!(manifest_error(
        "e-mod-dep",
        &format!(
            "{}\n[modules]\nHttp = \"hex/http\"\nSql = \"hex/sql\"\n\n[dependencies]\n\
             http = {{ path = \"../http\" }}\n\"acme/postgres\" = {{ version = \"1.0\", as = \"Sql\" }}\n",
            manifest("demo")
        )
    ));
}

#[test]
fn a_dependency_cannot_take_the_name_of_a_core_module() {
    // D138: a dependency may have the name of a built-in module such as
    // `Http`, but not of a core module, nor `Iter`, which is kept for one.
    insta::assert_snapshot!(manifest_error(
        "e-dep-core",
        &format!(
            "{}\n[dependencies]\narray = {{ path = \"../array\" }}\niter = \"1.0\"\n\
             json5 = {{ path = \"../json5\", as = \"Json\" }}\n",
            manifest("demo")
        )
    ));
}

#[test]
fn nothing_is_published_or_added_in_the_hex_scope() {
    // `hex publish --name hex/...` writes nothing, built-in module or
    // not. `hex add hex/...` says so without looking in the registry,
    // which here holds both names, and leaves `hex.toml` as it was.
    let root = TempDir::new("hex-scope");
    let (reg, held, lib, app) = (
        root.path().join("reg"),
        root.path().join("held"),
        root.path().join("lib"),
        root.path().join("app"),
    );
    write_pkg(&lib, "lib", "", &[("src/a.hex", "pub let a = 1\n")]);
    std::fs::write(
        lib.join("hex.toml"),
        "[package]\nname = \"lib\"\nversion = \"1.0.0\"\nhex = \"0.1\"\n",
    )
    .unwrap();
    let postgres = hex_in(
        &lib,
        &["publish", "--registry", "../reg", "--name", "hex/postgres"],
    );
    let tools = hex_in(
        &lib,
        &["publish", "--registry", "../reg", "--name", "hex/tools"],
    );
    assert_eq!((postgres.0, tools.0), (Some(1), Some(1)));
    assert!(!reg.exists(), "nothing is written to the registry");
    insta::assert_snapshot!("hex_scope_publish", format!("{}{}", postgres.2, tools.2));

    // A package that still lists a built-in module, or has `[sql]`, is
    // not published either, and is told why.
    let old = root.path().join("old");
    write_pkg(&old, "old", "", &[("src/a.hex", "pub let a = 1\n")]);
    std::fs::write(
        old.join("hex.toml"),
        "[package]\nname = \"old\"\nversion = \"1.0.0\"\nhex = \"0.1\"\n\n\
         [sql]\nschemes = [\"old\"]\n\n[dependencies]\n\"hex/postgres\" = \"2.3\"\n",
    )
    .unwrap();
    let listed = hex_in(&old, &["publish", "--registry", "../reg"]);
    assert_eq!(listed.0, Some(1));
    assert!(!reg.exists(), "nothing is written to the registry");
    insta::assert_snapshot!("hex_scope_publish_old_manifest", listed.2);

    publish_by_hand(&lib, &held, "hex/postgres", "1.0.0");
    publish_by_hand(&lib, &held, "hex/mysql", "1.0.0");
    write_pkg(&app, "app", "\n[registry]\npath = \"../held\"\n", &[]);
    let before = std::fs::read_to_string(app.join("hex.toml")).unwrap();
    let postgres = hex_in(&app, &["add", "hex/postgres"]);
    let mysql = hex_in(&app, &["add", "hex/mysql@1.0"]);
    assert_eq!((postgres.0, mysql.0), (Some(1), Some(1)));
    assert_eq!(
        std::fs::read_to_string(app.join("hex.toml")).unwrap(),
        before
    );
    assert!(!app.join("hex.lock").exists());
    insta::assert_snapshot!("hex_scope_add", format!("{}{}", postgres.2, mysql.2));
}

#[test]
fn a_registry_is_no_source_for_the_hex_scope() {
    // A registry made by hand holds `hex/mysql`, and a release of
    // `acme/orm` that requires it. A program that lists `hex/mysql` is
    // refused in its `hex.toml`, and one that reaches it through
    // `acme/orm` when the versions are chosen: the package is never read.
    runtime();
    let root = TempDir::new("hex-scope-registry");
    let (reg, cache, mysql, orm) = (
        root.path().join("reg"),
        root.path().join("cache"),
        root.path().join("mysql"),
        root.path().join("orm"),
    );
    write_pkg(
        &mysql,
        "mysql",
        "",
        &[("src/driver.hex", "pub let name = \"mysql\"\n")],
    );
    write_pkg(
        &orm,
        "orm",
        "",
        &[("src/table.hex", "pub let name = \"orm\"\n")],
    );
    publish_by_hand(&mysql, &reg, "hex/mysql", "1.0.0");
    publish_by_hand(&orm, &reg, "acme/orm", "1.0.0");
    let index = reg.join("acme/orm/index.toml");
    let mut listed = std::fs::read_to_string(&index).unwrap();
    listed.push_str("dependencies = { \"hex/mysql\" = \"1.0\" }\n");
    std::fs::write(&index, listed).unwrap();

    let build = |name: &str, dependency: &str| {
        let app = root.path().join(name);
        write_pkg(
            &app,
            name,
            &format!("\n[dependencies]\n{dependency}\n\n[registry]\npath = \"../reg\"\n"),
            &[("src/main.hex", &program("  Console.log(\"built\")"))],
        );
        let built = Command::new(env!("CARGO_BIN_EXE_hex"))
            .arg("build")
            .current_dir(&app)
            .env("HEX_CACHE", &cache)
            .output()
            .unwrap();
        assert_eq!(built.status.code(), Some(1));
        assert!(!app.join("hex.lock").exists(), "no version was chosen");
        String::from_utf8_lossy(&built.stderr).into_owned()
    };
    let direct = build("direct", "\"hex/mysql\" = \"1.0\"");
    let through = build("through", "\"acme/orm\" = \"1.0\"");
    assert!(!cache.join("hex").exists(), "`hex/mysql` was not fetched");
    insta::assert_snapshot!(format!("direct:\n{direct}\nthrough a package:\n{through}"));
}

/// `hex build` in `dir`: its status and what it wrote to standard error.
fn build_in(dir: &Path) -> (Option<i32>, String) {
    let built = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("build")
        .current_dir(dir)
        .output()
        .unwrap();
    (
        built.status.code(),
        String::from_utf8_lossy(&built.stderr).into_owned(),
    )
}

/// Builds the package in `dir` and runs its binary `name`: what it prints.
fn build_and_run(dir: &Path, name: &str, args: &[&str]) -> (Option<i32>, String, String) {
    let (status, stderr) = build_in(dir);
    assert_eq!(status, Some(0), "{stderr}");
    let ran = Command::new(dir.join(name)).args(args).output().unwrap();
    (
        ran.status.code(),
        String::from_utf8_lossy(&ran.stdout).into_owned(),
        String::from_utf8_lossy(&ran.stderr).into_owned(),
    )
}

/// Runs `hex` with `args` in the package `dir`: its status and output.
fn hex_in(dir: &Path, args: &[&str]) -> (Option<i32>, String, String) {
    let ran = Command::new(env!("CARGO_BIN_EXE_hex"))
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    (
        ran.status.code(),
        String::from_utf8_lossy(&ran.stdout).into_owned(),
        String::from_utf8_lossy(&ran.stderr).into_owned(),
    )
}

#[test]
fn a_file_moved_to_another_folder_is_the_same_module() {
    // A module is named by its file alone: the program, its tests and its
    // documentation are the same wherever the file is, with no change in
    // the code.
    runtime();
    let root = TempDir::new("moved");
    let app = root.path();
    write_pkg(
        app,
        "app",
        "",
        &[
            (
                "src/main.hex",
                &program(
                    "  Console.log(Greeting.hello(\"Ada\"))\n  Console.log(Http_client.verb)\n",
                ),
            ),
            (
                "src/Greeting.hex",
                "pub let hello = (name: string): string => `hello, ${name}`\n",
            ),
            (
                "src/Greeting.test.hex",
                "let testHello = () => Test.equal(hello(\"a\"), \"hello, a\")\n",
            ),
            // Only the first letter is raised.
            ("src/http_client.hex", "pub let verb = \"GET\"\n"),
            // Never read for modules.
            ("src/testdata/Greeting.hex", "pub let hello = 1\n"),
        ],
    );
    let check = |place: &str| {
        let (status, stdout, stderr) = build_and_run(app, "app", &[]);
        assert_eq!(
            (status, stdout.as_str()),
            (Some(0), "hello, Ada\nGET\n"),
            "{place}: {stderr}"
        );
        let (status, stdout, stderr) = hex_in(app, &["test"]);
        assert_eq!(status, Some(0), "{place}: {stdout}{stderr}");
        assert!(stdout.starts_with("ok    app  1 test"), "{place}: {stdout}");
        let (status, _, stderr) = hex_in(app, &["doc"]);
        assert_eq!(status, Some(0), "{place}: {stderr}");
        assert!(
            app.join("target/doc/app/Greeting.html").is_file(),
            "{place}"
        );
        assert!(
            app.join("target/doc/app/Http_client.html").is_file(),
            "{place}"
        );
    };
    check("src/");
    let deep = app.join("src/text/words");
    std::fs::create_dir_all(&deep).unwrap();
    std::fs::rename(app.join("src/Greeting.hex"), deep.join("Greeting.hex")).unwrap();
    check("the module in src/text/words/");
    // The tests are found by the module's name, wherever they are.
    std::fs::create_dir_all(app.join("src/checks")).unwrap();
    std::fs::rename(
        app.join("src/Greeting.test.hex"),
        app.join("src/checks/Greeting.test.hex"),
    )
    .unwrap();
    check("the tests in src/checks/");
}

#[test]
fn two_files_with_one_module_name_are_an_error() {
    // A module name is used once in a package: the build points at the
    // name where it is used, and names both files; `hex test` and
    // `hex doc`, which read every module, refuse the package.
    let root = TempDir::new("twice");
    let app = root.path();
    write_pkg(
        app,
        "app",
        "",
        &[
            ("src/main.hex", &program("  Console.log(Users.count)\n")),
            ("src/admin/Users.hex", "pub let count = 1\n"),
            ("src/api/Users.hex", "pub let count = 2\n"),
            (
                "src/api/Users.test.hex",
                "let testCount = () => Test.equal(count, 2)\n",
            ),
        ],
    );
    let (status, built) = build_in(app);
    assert_eq!(status, Some(1), "{built}");
    let (status, _, tested) = hex_in(app, &["test"]);
    assert_eq!(status, Some(1), "{tested}");
    let (status, _, documented) = hex_in(app, &["doc"]);
    assert_eq!(status, Some(1), "{documented}");
    assert_eq!(tested, documented);
    insta::assert_snapshot!(format!("{built}\n{tested}"));
}

#[test]
fn test_files_named_as_before_are_an_error() {
    // `store_test.hex` was a test file before test files were named
    // `store.test.hex`. It is neither a test file nor the module
    // `Store_test`: `hex test` and `hex doc`, which look for test files,
    // refuse the package and say how to rename each one, and the build
    // leaves it out and says the same where the program names it.
    runtime();
    let root = TempDir::new("old-tests");
    let app = root.path();
    write_pkg(
        app,
        "app",
        "",
        &[
            ("src/main.hex", &program("  Console.log(Store.size)\n")),
            ("src/Store.hex", "pub let size = 2\n"),
            (
                "src/Store_test.hex",
                "let testSize = () => Test.equal(size, 2)\n",
            ),
            (
                "src/checks/api_test.hex",
                "let testNothing = () => Test.equal(1, 1)\n",
            ),
        ],
    );
    let (status, stdout, stderr) = build_and_run(app, "app", &[]);
    assert_eq!((status, stdout.as_str()), (Some(0), "2\n"), "{stderr}");
    let (status, stdout, tested) = hex_in(app, &["test"]);
    assert_eq!((status, stdout.as_str()), (Some(1), ""), "{tested}");
    let (status, _, documented) = hex_in(app, &["doc"]);
    assert_eq!(status, Some(1), "{documented}");
    assert_eq!(tested, documented);

    std::fs::write(
        app.join("src/main.hex"),
        program("  Console.log(Store_test.testSize)\n"),
    )
    .unwrap();
    let (status, built) = build_in(app);
    assert_eq!(status, Some(1), "{built}");
    insta::assert_snapshot!(format!("{tested}\n{built}"));

    // Renamed as the error says, they are the tests of `Store` and `Api`.
    std::fs::write(app.join("src/main.hex"), program("")).unwrap();
    std::fs::rename(
        app.join("src/Store_test.hex"),
        app.join("src/Store.test.hex"),
    )
    .unwrap();
    std::fs::rename(
        app.join("src/checks/api_test.hex"),
        app.join("src/checks/api.test.hex"),
    )
    .unwrap();
    let (status, stdout, stderr) = hex_in(app, &["test"]);
    assert_eq!(status, Some(0), "{stdout}{stderr}");
    assert!(stdout.starts_with("ok    app  2 tests"), "{stdout}");
}

#[test]
fn test_modules_are_only_in_test_files() {
    // `Test`, `Bench` and `Fuzz` are modules in `.test.hex` files only:
    // not in the program's own files, nor in a dependency's (`[modules]`
    // cannot give them another name: see
    // `modules_cannot_rename_the_modules_of_test_files`). The package's
    // own `Fuzz.hex` is its module, as any other name. `hex test` says
    // the same of the module a test file tests, and the test file itself
    // names all three.
    runtime();
    let root = TempDir::new("test-only");
    let app = root.path().join("app");
    write_pkg(
        &root.path().join("lib"),
        "lib",
        "",
        &[(
            "src/Timing.hex",
            "pub let run = (f: () => unit): unit => Bench.loop(f)\n",
        )],
    );
    write_pkg(
        &app,
        "app",
        "\n[dependencies]\nlib = { path = \"../lib\" }\n",
        &[
            (
                "src/main.hex",
                &program(
                    "  Test.equal(Store.size, 2)\n  Test.equal(Fuzz.seed, 7)\n  \
                     Lib.Timing.run(() => ())\n  Use.run()\n",
                ),
            ),
            (
                "src/Use.hex",
                "pub let run = (): unit => {\n  \
                 let _ = Formal.verify(~init=0, ~actions=[1], ~step=(n, _) => Ok(n))\n}\n",
            ),
            (
                "src/Store.hex",
                "pub let size = 2\nlet rows = [1, 2]\nlet check = () => Test.equal(size, 2)\n",
            ),
            ("src/Fuzz.hex", "pub let seed = 7\n"),
            (
                "src/Store.test.hex",
                "let testRows = () => Test.equal(Array.length(rows), size)\n\
                 let benchRows = () => Bench.loop(() => Array.length(rows))\n",
            ),
        ],
    );
    let (status, built) = build_in(&app);
    assert_eq!(status, Some(1), "{built}");
    let (status, stdout, tested) = hex_in(&app, &["test"]);
    assert_eq!((status, stdout.as_str()), (Some(1), ""), "{tested}");
    let lib = root.path().join("lib");
    let hide = |text: String| {
        text.replace(&lib.canonicalize().unwrap().display().to_string(), "<lib>")
            .replace(&lib.display().to_string(), "<lib>")
    };
    let (built, tested) = (hide(built), hide(tested));
    // FV32: the same words as `hex build`, for `Test`, `Bench` and `Formal`.
    for message in [
        "`Test` is only available in `.test.hex` files",
        "`Bench` is only available in `.test.hex` files",
        "`Formal` is only available in `.test.hex` files",
        "move the code that uses `Formal` to a test file: `Use.test.hex` holds the tests of `Use.hex`",
    ] {
        assert!(built.contains(message), "{message}\n{built}");
        assert!(tested.contains(message), "{message}\n{tested}");
    }
    insta::assert_snapshot!(format!("{built}\n{tested}"));
}

#[test]
fn a_dependency_stays_under_its_packages_name() {
    // A dependency's module is under the package's name, in whatever
    // folder of the dependency its file is: `Slugify.Text`. The program's
    // own `Text` is another module. The dependency's folder is no part of
    // the name either.
    runtime();
    let root = TempDir::new("dep-name");
    let app = root.path().join("app");
    write_pkg(
        &root.path().join("slugify"),
        "slugify",
        "",
        &[
            (
                "src/inner/Text.hex",
                "pub let slug = (s: string): string => Dash.join(s)\n",
            ),
            (
                "src/inner/more/Dash.hex",
                "pub let join = (s: string): string => s->String.replaceAll(\" \", \"-\")\n",
            ),
        ],
    );
    write_pkg(
        &app,
        "app",
        "\n[dependencies]\nslugify = { path = \"../slugify\" }\n",
        &[
            (
                "src/main.hex",
                &program("  Console.log(Slugify.Text.slug(Text.title))\n"),
            ),
            ("src/words/Text.hex", "pub let title = \"a b c\"\n"),
        ],
    );
    let (status, stdout, stderr) = build_and_run(&app, "app", &[]);
    assert_eq!((status, stdout.as_str()), (Some(0), "a-b-c\n"), "{stderr}");

    std::fs::write(
        app.join("src/main.hex"),
        program(
            "  Console.log(Slugify.Inner.Text.slug(Words.Text.title))\n  \
             Console.log(Slugify.Dash.join(Slugify.Words.x))\n",
        ),
    )
    .unwrap();
    let (status, stderr) = build_in(&app);
    assert_eq!(status, Some(1), "{stderr}");
    insta::assert_snapshot!(stderr);
}

/// The package `words`, whose main module is `src/words.hex`: it uses
/// another module of the package, and another uses it (D382).
fn words_pkg(dir: &std::path::Path) {
    write_pkg(
        dir,
        "words",
        "",
        &[
            (
                "src/words.hex",
                "pub type t = {text: string}\n\
                 pub type size = Small | Large\n\
                 pub trait Label = {\n  let label: self => string\n}\n\
                 pub derive Label for record = {\n  \
                 let label = _ => `${self.moduleName}.${self.name}`\n}\n\
                 @deriving(Label)\npub type mark = {at: int}\n\
                 pub module Inner = {\n  pub let deep = 7\n  \
                 pub let same = () => \"nested\"\n}\n\
                 pub let make = (text: string): t => {text: Dash.join(text)}\n\
                 pub let size = (w: t): size => if String.length(w.text) > 3 { Large } else { Small }\n",
            ),
            (
                "src/text/Dash.hex",
                "pub let join = (s: string): string => s->String.replaceAll(\" \", \"-\")\n",
            ),
            (
                "src/Twice.hex",
                "pub let make = (s: string): Words.t => Words.make(`${s} ${s}`)\n",
            ),
        ],
    );
}

#[test]
fn types_of_two_packages_with_one_module_name_have_two_names() {
    // Attack round 15: `self.moduleName` was `Kinds` for a type of the
    // package's `Kinds` and for one of the dependency's, so the OpenAPI
    // document gave both types the schema of the first. Built twice, before
    // and after the package has a `Kinds` of its own.
    runtime();
    let root = TempDir::new("two-kinds");
    let app = root.path().join("app");
    write_pkg(
        &root.path().join("utils"),
        "utils",
        "",
        &[
            ("src/utils.hex", "pub let one = 1\n"),
            (
                "src/kinds.hex",
                "@deriving(Json, Http.Schema)\npub type t = {b: string}\n\
                 @deriving(Json, Http.Schema)\npub type page<'a> = {items: array<'a>}\n",
            ),
        ],
    );
    let main = |own: &str| {
        format!(
            "let keys = (w: Type.t<'a>): string where 'a: Http.Schema => {{\n  \
             let text = Json.print(Json.object(Http.Schema.schema(w).members))\n  \
             text\n}}\n\
             pub let main = (_: array<string>): result<unit, Error.t> => {{\n  \
             let theirs: Type.t<Utils.Kinds.t> = Type.make()\n  \
             let paged: Type.t<Utils.Kinds.page<Utils.Kinds.t>> = Type.make()\n  \
             Console.log(keys(theirs))\n  Console.log(keys(paged))\n{own}  Ok()\n}}\n"
        )
    };
    let toml = "\n[dependencies]\nutils = { path = \"../utils\" }\n";
    write_pkg(&app, "app", toml, &[("src/main.hex", &main(""))]);
    let (status, stdout, stderr) = build_and_run(&app, "app", &[]);
    assert_eq!((status, stderr.as_str()), (Some(0), ""));
    let alone = r##"{"$ref":"#/components/schemas/Kinds.t"}
{"$ref":"#/components/schemas/Kinds.page<Kinds.t>"}
"##;
    assert_eq!(stdout, alone);
    let own = "  let ours: Type.t<Kinds.t> = Type.make()\n  Console.log(keys(ours))\n";
    let kinds = "@deriving(Json, Http.Schema)\npub type t = {a: int}\n";
    write_pkg(
        &app,
        "app",
        toml,
        &[("src/main.hex", &main(own)), ("src/kinds.hex", kinds)],
    );
    let (status, stdout, stderr) = build_and_run(&app, "app", &[]);
    assert_eq!((status, stderr.as_str()), (Some(0), ""));
    let both = r##"{"$ref":"#/components/schemas/Utils.Kinds.t"}
{"$ref":"#/components/schemas/Utils.Kinds.page<Utils.Kinds.t>"}
{"$ref":"#/components/schemas/Kinds.t"}
"##;
    assert_eq!(stdout, both);

    // Attack round 17: a `Kinds` inside `src/utils.hex` as well, whose types
    // are of `Utils.Kinds` too.
    let nested = "pub module Kinds = {\n  @deriving(Json, Http.Schema)\n  \
                  pub type t = {c: bool}\n}\npub type inner = Kinds.t\n";
    let filed = "pub type filed = Kinds.t\n";
    std::fs::write(root.path().join("utils/src/utils.hex"), nested).unwrap();
    std::fs::write(root.path().join("utils/src/other.hex"), filed).unwrap();
    let main = "let name = (w: Type.t<'a>): string where 'a: Http.Schema =>\n  \
         Json.print(Json.object(Http.Schema.schema(w).members))\n\
         pub let main = (_: array<string>): result<unit, Error.t> => {\n  \
         let a: Type.t<Utils.inner> = Type.make()\n  \
         let b: Type.t<Utils.Other.filed> = Type.make()\n  \
         let c: Type.t<Kinds.t> = Type.make()\n  \
         Console.log(name(a) == name(b))\n  \
         Console.log(name(a) == name(c))\n  \
         Console.log(name(b) == name(c))\n  Ok()\n}\n";
    std::fs::write(app.join("src/main.hex"), main).unwrap();
    let (status, stdout, stderr) = build_and_run(&app, "app", &[]);
    assert_eq!((status, stderr.as_str()), (Some(0), ""));
    assert_eq!(stdout, "false\nfalse\nfalse\n");
}

#[test]
fn a_module_named_like_its_package_is_the_package() {
    // D382: `Words.make` is `make` of `src/words.hex` in `words`: a value,
    // a type, a constructor, a nested module, a derive and `open`. The
    // package's other modules stay beside it, and one of them uses
    // `Words` as the package itself does. `as` renames all of it, but not
    // `self.moduleName`, which is the package's own.
    runtime();
    let root = TempDir::new("dep-main");
    let app = root.path().join("app");
    words_pkg(&root.path().join("words"));
    let main = |name: &str| {
        format!(
            "@deriving({name}.Label)\ntype user = {{id: int}}\n\
             let shown = (w: {name}.t): string => switch {name}.size(w) {{\n\
             | {name}.Small => `${{w.text}} small`\n\
             | {name}.Large => `${{w.text}} large`\n}}\n\
             pub let main = (_: array<string>): result<unit, Error.t> => {{\n  \
             Console.log(shown({name}.make(\"a b\")))\n  \
             Console.log(shown({name}.Twice.make(\"c\")))\n  \
             Console.log(shown({name}.Words.make(\"d e f\")))\n  \
             Console.log(Int.toString({name}.Inner.deep))\n  \
             Console.log({name}.Dash.join(\"x y\"))\n  \
             Console.log({name}.Label.label({{id: 1}}))\n  \
             let mark: {name}.mark = {{at: 1}}\n  \
             Console.log({name}.Label.label(mark))\n  Ok()\n}}\n"
        )
    };
    for (key, name) in [
        ("words = { path = \"../words\" }", "Words"),
        ("words = { path = \"../words\", as = \"Say\" }", "Say"),
    ] {
        let toml = format!("\n[dependencies]\n{key}\n");
        write_pkg(&app, "app", &toml, &[("src/main.hex", &main(name))]);
        let (status, stdout, stderr) = build_and_run(&app, "app", &[]);
        assert_eq!(
            (status, stdout.as_str()),
            (
                Some(0),
                "a-b small\nc-c small\nd-e-f large\n7\nx-y\nMain.user\nWords.mark\n"
            ),
            "{name}: {stderr}"
        );
    }
}

#[test]
fn errors_name_the_main_module_of_a_package_as_the_package() {
    // D382: its types are `Words.t`, not `Words.Words.t`, and a name that
    // is neither in it nor a file of the package is looked for in it.
    let root = TempDir::new("dep-main-errors");
    let app = root.path().join("app");
    words_pkg(&root.path().join("words"));
    write_pkg(
        &app,
        "app",
        "\n[dependencies]\nwords = { path = \"../words\" }\n",
        &[(
            "src/main.hex",
            &program(
                "  let n: int = Words.make(\"a\")\n  Words.missing()\n  \
                 Console.log(Words.Nope.x)\n",
            ),
        )],
    );
    let (status, stderr) = build_in(&app);
    assert_eq!(status, Some(1), "{stderr}");
    insta::assert_snapshot!(stderr);
}

#[test]
fn a_modules_name_cannot_be_a_module_of_the_package() {
    // D138: a module of the package would hide the name, so `[modules]`
    // may not give it: a file, in whatever folder it is.
    let root = TempDir::new("mod-own");
    write_pkg(
        root.path(),
        "app",
        "\n[modules]\nStore = \"hex/http\"\nNet = \"hex/net\"\nHexHttp = \"hex/http\"\n",
        &[
            ("src/main.hex", &program("")),
            ("src/store.hex", "pub let n = 1\n"),
            ("src/io/Net.hex", "pub let n = 1\n"),
            ("src/HexHttp.hex", "pub let n = 1\n"),
        ],
    );
    let (status, stderr) = build_in(root.path());
    assert_eq!(status, Some(1), "{stderr}");
    insta::assert_snapshot!(stderr);
}

#[test]
fn a_module_of_the_package_takes_the_name_of_a_built_in_module() {
    // D138: the package's `src/http.hex` is `Http` in it, with no error,
    // and `[modules]` gives the built-in `Http` another name: for a value,
    // a type, a nested module and `open`. The built-in modules that are
    // not hidden keep their names. The `Http` of a dependency is the
    // built-in one, as it never sees the program's files: its function
    // for a route takes one of `@deriving(HexHttp.Route)`.
    runtime();
    let root = TempDir::new("mod-http");
    let app = root.path().join("app");
    write_pkg(
        &root.path().join("tools"),
        "tools",
        "",
        &[(
            "src/probe.hex",
            "pub let status = (): int => Http.text(\"x\", ~status=203).status\n\
             pub let get = (route: 'r): Attr.t where 'r: Http.Route =>\n  \
             Attr.custom(\"hx-get\", Http.href(route))\n",
        )],
    );
    write_pkg(
        &app,
        "app",
        "\n[dependencies]\ntools = { path = \"../tools\" }\n\n[modules]\nHexHttp = \"hex/http\"\n",
        &[
            (
                "src/http.hex",
                "pub type response = Mine(string)\n\
                 pub let text = (body: string): response => Mine(body)\n\
                 pub module Response = {\n  \
                 pub let text = (res: response): string => switch res {\n  \
                 | Mine(body) => `own ${body}`\n  }\n}\n",
            ),
            (
                "src/main.hex",
                "@deriving(HexHttp.Route)\n\
                 type route = | @HexHttp.Route.get(\"/todos\") Todos\n\n\
                 let status = (res: HexHttp.Response.t): int => res.status\n\n\
                 let opened = (): string => {\n  open HexHttp\n  \
                 Response.text(text(\"opened\"))\n}\n\n\
                 pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
                 Console.log(Http.Response.text(Http.text(\"mine\")))\n  \
                 let res = HexHttp.text(\"built in\", ~status=201)\n  \
                 Console.log(status(res))\n  \
                 Console.log(HexHttp.Response.text(res))\n  \
                 let headers = HexHttp.Headers.fromArray([(\"x-a\", \"1\")])\n  \
                 Console.log(HexHttp.Headers.get(headers, \"X-A\"))\n  \
                 Console.log(opened())\n  \
                 let get = Tools.Probe.get(Todos)\n  \
                 Console.log(Html.toString(Html.button([get], [Html.text(\"load\")])))\n  \
                 Console.log(Tools.Probe.status())\n  \
                 Ok()\n}\n",
            ),
        ],
    );
    let (status, stdout, stderr) = build_and_run(&app, "app", &[]);
    assert_eq!(status, Some(0), "{stderr}");
    assert_eq!(
        stdout,
        "own mine\n201\nbuilt in\nSome(\"1\")\nopened\n<button hx-get=\"/todos\">load</button>\n203\n"
    );

    // Without the hidden module's file, `Http` is the built-in one again,
    // and both names are one module.
    std::fs::remove_file(app.join("src/http.hex")).unwrap();
    std::fs::write(
        app.join("src/main.hex"),
        "let same = (res: Http.Response.t): HexHttp.Response.t => res\n\n\
         pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
         Console.log(HexHttp.Response.text(same(Http.text(\"one module\"))))\n  \
         Ok()\n}\n",
    )
    .unwrap();
    let (status, stdout, stderr) = build_and_run(&app, "app", &[]);
    assert_eq!(status, Some(0), "{stderr}");
    assert_eq!(stdout, "one module\n");
}

#[test]
fn a_dependency_takes_the_name_of_a_built_in_module() {
    // D138: a dependency whose module is `Http` is `Http` in the package
    // that declares it, and `[modules]` names the built-in one. Each
    // package sees its own `hex.toml` only: in the dependency's files
    // `Http` is the built-in module, its `Web` is not a name in the
    // program, and the program's `HexHttp` is not a name in it.
    runtime();
    let root = TempDir::new("mod-dep");
    let app = root.path().join("app");
    let http = root.path().join("http");
    write_pkg(
        &http,
        "http",
        "\n[modules]\nWeb = \"hex/http\"\n",
        &[
            (
                "src/client.hex",
                "pub let name = (): string => Wrap.wrap(\"client\")\n\
                 pub let status = (): int => Http.text(\"x\", ~status=204).status\n\
                 pub let body = (): string => Web.Response.text(Web.text(\"web\"))\n\
                 pub let get = (route: 'r): Attr.t where 'r: Web.Route =>\n  \
                 Attr.custom(\"hx-get\", Web.href(route))\n",
            ),
            (
                "src/wrap.hex",
                "pub let wrap = (s: string): string => `[${s}]`\n",
            ),
        ],
    );
    let main = |last: &str| {
        format!(
            "@deriving(HexHttp.Route)\n\
             type route = | @HexHttp.Route.get(\"/todos\") Todos\n\n\
             pub let main = (_args: array<string>): result<unit, Error.t> => {{\n  \
             Console.log(Http.Client.name())\n  \
             Console.log(Http.Client.status())\n  \
             Console.log(Http.Client.body())\n  \
             Console.log(HexHttp.Response.text(HexHttp.text(\"built in\")))\n  \
             let get = Http.Client.get(Todos)\n  \
             Console.log(Html.toString(Html.button([get], [])))\n  \
             {last}\n  Ok()\n}}\n"
        )
    };
    write_pkg(
        &app,
        "app",
        "\n[dependencies]\nhttp = { path = \"../http\" }\n\n[modules]\nHexHttp = \"hex/http\"\n",
        &[("src/main.hex", &main(""))],
    );
    let (status, stdout, stderr) = build_and_run(&app, "app", &[]);
    assert_eq!(status, Some(0), "{stderr}");
    assert_eq!(
        stdout,
        "[client]\n204\nweb\nbuilt in\n<button hx-get=\"/todos\"></button>\n"
    );

    // A package that does not declare that dependency keeps the built-in
    // `Http` under its name, in its files and in its tests, also when a
    // package it depends on declares it.
    let (left, top) = (root.path().join("left"), root.path().join("top"));
    write_pkg(
        &left,
        "left",
        "\n[dependencies]\nhttp = { path = \"../http\" }\n",
        &[(
            "src/greet.hex",
            "pub let greet = (): string => `left ${Http.Client.name()}`\n",
        )],
    );
    write_pkg(
        &top,
        "top",
        "\n[dependencies]\nleft = { path = \"../left\" }\n",
        &[
            (
                "src/main.hex",
                "pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
                 Console.log(Left.Greet.greet())\n  \
                 Console.log(Http.Response.text(Http.text(\"the built-in one\")))\n  \
                 Ok()\n}\n",
            ),
            (
                "src/main.test.hex",
                "let testBuiltIn = () => {\n  \
                 Test.equal(Http.text(\"x\", ~status=202).status, 202)\n  \
                 Test.equal(Left.Greet.greet(), \"left [client]\")\n}\n",
            ),
        ],
    );
    let (status, stdout, stderr) = build_and_run(&top, "top", &[]);
    assert_eq!(status, Some(0), "{stderr}");
    assert_eq!(stdout, "left [client]\nthe built-in one\n");
    let tested = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("test")
        .current_dir(&top)
        .output()
        .unwrap();
    assert!(
        tested.status.success(),
        "{}{}",
        String::from_utf8_lossy(&tested.stdout),
        String::from_utf8_lossy(&tested.stderr)
    );

    std::fs::write(
        app.join("src/main.hex"),
        main("Console.log(Web.text(\"x\"))"),
    )
    .unwrap();
    let (status, stderr) = build_in(&app);
    assert_eq!(status, Some(1), "{stderr}");
    assert!(stderr.contains("cannot find module `Web`"), "{stderr}");

    std::fs::write(app.join("src/main.hex"), main("")).unwrap();
    std::fs::write(
        http.join("src/wrap.hex"),
        "pub let wrap = (s: string): string => HexHttp.Response.text(HexHttp.text(s))\n",
    )
    .unwrap();
    let (status, stderr) = build_in(&app);
    assert_eq!(status, Some(1), "{stderr}");
    assert!(stderr.contains("cannot find module `HexHttp`"), "{stderr}");
}

#[test]
fn deriving_uses_the_built_in_modules_whatever_their_names() {
    // D138, D151: a derive is named like any module, so in a package whose
    // own `src/sql.hex` and `src/flag.hex` are `Sql` and `Flag`, and which
    // names the built-in ones `HexSql` and `HexFlag`, the derives are
    // `@deriving(HexSql)` and `@deriving(HexFlag)`, with `@HexSql.column`,
    // or a short attribute such as `@short` (D177).
    // `HexSql.rows` and `HexFlag.parse` are the built-in functions; the
    // package's own `rows`, `parse` and the functions the compiler looks
    // for by name (`rowsWith`, `specs`, `run`) are ordinary functions.
    runtime();
    let root = TempDir::new("mod-derive");
    write_pkg(
        root.path(),
        "app",
        "\n[modules]\nHexSql = \"hex/sql\"\nHexFlag = \"hex/flag\"\n",
        &[
            (
                "src/sql.hex",
                "pub type value = Mine(string)\n\
                 pub type sqlError = Broken\n\
                 pub let rows = (n: int): string => `own rows ${n}`\n\
                 pub let rowsWith = (): string => \"own rowsWith\"\n",
            ),
            (
                "src/flag.hex",
                "pub let parse = (n: int): string => `own parse ${n}`\n\
                 pub let specs = (): string => \"own specs\"\n\
                 pub let addSpec = (): string => \"own addSpec\"\n\
                 pub let run = (): string => \"own run\"\n\
                 pub let reportMain = (): string => \"own reportMain\"\n",
            ),
            (
                "src/main.hex",
                "@deriving(HexSql)\ntype user = {id: int, @HexSql.column(\"name\") login: string}\n\n\
                 @deriving(HexFlag)\ntype options = {@short(\"p\") port: int, @HexFlag.short(\"v\") verbose: bool}\n\n\
                 let rs = (columns: array<string>, rows: array<array<HexSql.value>>): HexSql.resultSet => {\n  \
                 columns,\n  rows,\n  rowsAffected: 0,\n  lastInsertRowid: None,\n}\n\n\
                 pub let main = (args: array<string>): result<unit, Error.t> => {\n  \
                 Console.log(Sql.rows(2))\n  \
                 Console.log(Sql.Mine(\"v\"))\n  \
                 Console.log(Flag.parse(3))\n  \
                 Console.log(userToSql({id: 1, login: \"Ann\"}))\n  \
                 let users: array<user> = try rs([\"id\", \"name\"], [[HexSql.Int(1), HexSql.Text(\"Ann\")]])->HexSql.rows\n  \
                 Console.log(users)\n  \
                 let o = try HexFlag.parse(args, ~defaults={port: 80, verbose: false})\n  \
                 Console.log(o)\n  Ok()\n}\n",
            ),
        ],
    );
    let (status, stdout, stderr) = build_and_run(root.path(), "app", &["-p", "9", "-v"]);
    assert_eq!(status, Some(0), "{stderr}");
    assert_eq!(
        stdout,
        "own rows 2\nMine(\"v\")\nown parse 3\n[(\"id\", Int(1)), (\"name\", Text(\"Ann\"))]\n\
         [{id: 1, login: \"Ann\"}]\n{port: 9, verbose: true}\n"
    );
    // The error of the built-in `Flag.parse` reaches `main`'s caller as
    // any other.
    let ran = Command::new(root.path().join("app"))
        .arg("--bogus")
        .output()
        .unwrap();
    assert_eq!(ran.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&ran.stderr);
    assert!(stderr.contains("unknown flag --bogus"), "{stderr}");

    // `Sql` and `Flag` are the package's own modules here, which declare
    // no derive.
    let main = std::fs::read_to_string(root.path().join("src/main.hex")).unwrap();
    std::fs::write(
        root.path().join("src/main.hex"),
        main.replace("@deriving(HexSql)", "@deriving(Sql)")
            .replace("@deriving(HexFlag)", "@deriving(Flag)"),
    )
    .unwrap();
    let (status, stderr) = build_in(root.path());
    assert_eq!(status, Some(1), "{stderr}");
    assert!(
        stderr.contains("`Sql` is not a derive")
            && stderr.contains("`Flag` is not a derive")
            && stderr.contains("this package's `Sql` hides the built-in one")
            && stderr.contains("`@HexSql.column` belongs to no derive here")
            && stderr.contains("`@short` belongs to no derive here"),
        "{stderr}"
    );

    // A wrong use of the built-in functions is still caught under their
    // new names.
    std::fs::write(
        root.path().join("src/main.hex"),
        "type plain = {port: int}\n\n\
         pub let main = (args: array<string>): result<unit, Error.t> => {\n  \
         let o: plain = try HexFlag.parse(args, ~defaults={port: 80})\n  \
         Console.log(o)\n  Ok()\n}\n",
    )
    .unwrap();
    let (status, stderr) = build_in(root.path());
    assert_eq!(status, Some(1), "{stderr}");
    assert!(
        stderr.contains("`plain` has no `@deriving(Flag)`"),
        "{stderr}"
    );
}

#[test]
fn error_types_of_built_in_modules_under_other_names() {
    // `fsError` and `flagError` are in `Fs` and `Flag`, not in every file.
    // A package whose own `src/Fs.hex` and `src/Flag.hex` have those names
    // reaches the built-in types and their constructors through the names
    // `[modules]` gives, and derives `HexFlag` (D151); its own `NotFound`
    // and `Help` are other things. What `main` does with the errors does
    // not depend on the names: the help of `--help` is printed with status
    // 0, and an `Fs` error with 1.
    runtime();
    let root = TempDir::new("mod-errors");
    write_pkg(
        root.path(),
        "app",
        "\n[modules]\nHexFs = \"hex/fs\"\nHexFlag = \"hex/flag\"\n",
        &[
            (
                "src/Fs.hex",
                "pub type fsError = NotFound(int) | Gone\n\
                 pub let readText = (n: int): result<string, fsError> => Error(NotFound(n))\n",
            ),
            ("src/Flag.hex", "pub type flagError = Help(int)\n"),
            (
                "src/main.hex",
                "@deriving(HexFlag)\ntype options = {file: string}\n\n\
                 let kind = (r: result<string, HexFs.fsError>): string =>\n  \
                 switch r {\n  \
                 | Ok(_) => \"read\"\n  \
                 | Error(HexFs.NotFound(path)) => `missing ${path}`\n  \
                 | Error(HexFs.PermissionDenied(_) | HexFs.Other(_)) => \"other\"\n  \
                 }\n\n\
                 let helped = (r: result<options, HexFlag.flagError>): bool =>\n  \
                 switch r {\n  \
                 | Error(HexFlag.Help(_)) => true\n  \
                 | _ => false\n  \
                 }\n\n\
                 pub let main = (args: array<string>): result<unit, Error.t> => {\n  \
                 Console.log(Fs.readText(7))\n  \
                 Console.log(Flag.Help(1))\n  \
                 Console.log(helped(HexFlag.parse([\"-h\"], ~defaults={file: \"\"})))\n  \
                 let o: options = try HexFlag.parse(args, ~defaults={file: \"no/such/file.txt\"})\n  \
                 Console.log(kind(HexFs.readText(o.file)))\n  \
                 let _ = try HexFs.readText(o.file)\n  \
                 Ok()\n}\n",
            ),
        ],
    );
    let (status, stdout, stderr) = build_and_run(root.path(), "app", &[]);
    assert_eq!(
        stdout,
        "Error(NotFound(7))\nHelp(1)\ntrue\nmissing no/such/file.txt\n"
    );
    assert_eq!(stderr, "error: NotFound(\"no/such/file.txt\")\n");
    assert_eq!(status, Some(1));
    let asked = Command::new(root.path().join("app"))
        .arg("--help")
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&asked.stdout);
    assert!(stdout.contains("--file"), "{stdout}");
    assert_eq!(String::from_utf8_lossy(&asked.stderr), "");
    assert_eq!(asked.status.code(), Some(0));

    // The old bare names say where the type and its constructors are, by
    // the name this package gives the module.
    std::fs::write(
        root.path().join("src/main.hex"),
        "let kind = (r: result<string, fsError>): string =>\n  \
         switch r {\n  \
         | Error(PermissionDenied(_)) => \"locked\"\n  \
         | _ => \"other\"\n  \
         }\n\n\
         pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
         Console.log(kind(HexFs.readText(\"x\")))\n  Ok()\n}\n",
    )
    .unwrap();
    let (status, stderr) = build_in(root.path());
    assert_eq!(status, Some(1), "{stderr}");
    assert!(
        stderr.contains("cannot find type `fsError`") && stderr.contains("write `HexFs.fsError`"),
        "{stderr}"
    );
    assert!(
        stderr.contains("cannot find constructor `PermissionDenied`")
            && stderr.contains("write `HexFs.PermissionDenied`, or put `open HexFs` above"),
        "{stderr}"
    );
}

#[test]
fn files_read_when_building_go_with_the_package() {
    // D326, T447: `hex publish` puts the files a package's sources read
    // with `Fs.embedText` and `Fs.embedBytes` in the archive, and a program
    // that uses the package reads them from the package's folder, not its
    // own. A call in a comment, and a path that is no file, add nothing.
    runtime();
    let root = TempDir::new("embed-publish");
    let (greet, reg, cache) = (
        root.path().join("greet"),
        root.path().join("reg"),
        root.path().join("cache"),
    );
    write_pkg(
        &greet,
        "greet",
        "",
        &[(
            "src/hi.hex",
            "// Fs.embedText(\"src/old.txt\")\n\
             pub let hi = (): string => Fs.embedText(\"text/hi.txt\")\n\
             pub let size = (): int => Bytes.length(\"./bin/../bin/b.bin\"->Fs.embedBytes)\n",
        )],
    );
    std::fs::write(
        greet.join("hex.toml"),
        "[package]\nname = \"greet\"\nversion = \"1.0.0\"\nhex = \"0.1\"\n",
    )
    .unwrap();
    std::fs::create_dir_all(greet.join("text")).unwrap();
    std::fs::create_dir_all(greet.join("bin")).unwrap();
    std::fs::write(greet.join("text/hi.txt"), "hi from a file of greet").unwrap();
    std::fs::write(greet.join("bin/b.bin"), [0u8, 255, 7]).unwrap();
    std::fs::write(greet.join("unused.txt"), "not read").unwrap();
    publish(&greet, &reg);
    let archive = reg.join("greet/1.0.0.tar.gz");
    let listed = Command::new("tar")
        .arg("tzf")
        .arg(&archive)
        .output()
        .unwrap();
    let listed = String::from_utf8_lossy(&listed.stdout);
    let mut names: Vec<&str> = listed.lines().collect();
    names.sort();
    assert_eq!(
        names,
        ["bin/b.bin", "hex.toml", "src/hi.hex", "text/hi.txt"],
        "{listed}"
    );

    // The program's own folder has a `text/hi.txt` too: the package's is
    // the one read.
    let app = root.path().join("app");
    write_pkg(
        &app,
        "app",
        "\n[dependencies]\ngreet = \"1.0\"\n\n[registry]\npath = \"../reg\"\n",
        &[(
            "src/main.hex",
            "pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
             Console.log(`${Greet.Hi.hi()} ${Greet.Hi.size()}`)\n  Ok()\n}\n",
        )],
    );
    std::fs::create_dir_all(app.join("text")).unwrap();
    std::fs::write(app.join("text/hi.txt"), "the app's own").unwrap();
    let built = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("build")
        .current_dir(&app)
        .env("HEX_CACHE", &cache)
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let ran = Command::new(app.join("app"))
        .env("HEX_LEAK_CHECK", "1")
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        "hi from a file of greet 3\n"
    );
}

#[test]
fn only_rust_makes_what_rust_reads() {
    // Attack round 17: the test file of `native.hex` built a handle from a
    // number; a native crate named `hex-runtime` took the place of the
    // runtime's functions; and a type whose attribute `hex build` did not
    // read passed for another of its name, so Rust read a number as a text.
    runtime();
    let root = TempDir::new("only-rust");
    let app = root.path().join("app");
    let library = r#"
use hex_ffi::{export, opaque};

#[opaque]
pub struct Res { n: i64 }

impl Drop for Res {
    fn drop(&mut self) {
        if self.n < 0 { panic!("drop of {}", self.n) }
    }
}

#[export]
pub fn res_new(n: i64) -> Res { Res { n } }

#[export]
pub fn res_n(r: &Res) -> i64 { r.n }

#[export]
pub fn give_up() -> i64 { std::process::abort() }
"#;
    write_native_crate(&app.join("native"), "native", library);
    let native = "\n[native]\ncrate = \"native\"\n";
    let main = "pub let main = (_: array<string>): result<unit, Error.t> => {\n  \
         Console.log(\"before\")\n  \
         let r = Native.resNew(-5i64)\n  \
         Console.log(Native.resN(r))\n  Ok()\n}\n";
    write_pkg(&app, "app", native, &[("src/main.hex", main)]);
    let hex = |args: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_hex"))
            .args(args)
            .current_dir(&app)
            .env_remove("CARGO_TARGET_DIR")
            .output()
            .unwrap();
        (
            out.status.code(),
            String::from_utf8_lossy(&out.stdout).into_owned(),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        )
    };

    // What was printed before a panic in a `Drop` is not lost.
    let (status, _, stderr) = hex(&["build"]);
    assert_eq!(status, Some(0), "{stderr}");
    let ran = Command::new(app.join("app")).output().unwrap();
    let stderr = String::from_utf8_lossy(&ran.stderr);
    assert_eq!(ran.status.code(), Some(101), "{stderr}");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "before\n");
    let said = "panic: drop of -5 (in the `Drop` of `Res`)\n";
    assert!(stderr.contains(said), "{stderr}");

    // Nobody builds a handle in Hex, and a test program that Rust ends
    // says so.
    let tests = app.join("src/native.test.hex");
    std::fs::write(
        &tests,
        "let testForged = () => {\n  let r: Native.res = {handle: 4096}\n  \
         Test.equal(Native.resN(r), 5i64)\n}\n",
    )
    .unwrap();
    let (status, _, stderr) = hex(&["test"]);
    assert_eq!(status, Some(1));
    assert!(stderr.contains("src/native.test.hex:2:23"), "{stderr}");
    std::fs::write(
        &tests,
        "let testEnds = () => Test.equal(Native.giveUp(), 1i64)\n",
    )
    .unwrap();
    let (status, _, stderr) = hex(&["test"]);
    assert_eq!(status, Some(1));
    assert!(
        stderr.contains("hex: the test program did not end by itself: signal: 6"),
        "{stderr}"
    );
    std::fs::remove_file(&tests).unwrap();

    // `#[ record ]` is no attribute that `hex build` reads.
    let twice = format!(
        "{library}\nmod a {{\n    #[hex_ffi::record]\n    pub struct Config {{ pub x: i64 }}\n}}\n\
         mod b {{\n    use hex_ffi::{{export, record}};\n    #[ record ]\n    \
         pub struct Config {{ pub x: String }}\n    \
         #[export]\n    pub fn len_x(c: Config) -> i64 {{ c.x.len() as i64 }}\n}}\n"
    );
    std::fs::write(app.join("native/src/lib.rs"), twice).unwrap();
    let (status, _, stderr) = hex(&["build"]);
    assert_eq!(status, Some(1), "{stderr}");
    assert!(stderr.contains("`hex build` did not read"), "{stderr}");

    // Attack round 18: a macro makes two types of one text, which mean two
    // things, and a record outside `src` has the text of an opaque one in it.
    let twice = r#"
macro_rules! store {
    ($name:ident, $item:ty) => {
        pub mod $name {
            type Item = $item;
            #[hex_ffi::opaque]
            pub struct Store { pub items: Vec<Item> }
        }
    };
}
store!(numbers, i64);
store!(texts, String);
mod make {
    use crate::numbers::Store;
    #[hex_ffi::export]
    pub fn numbers_of(n: i64) -> Store { Store { items: vec![n] } }
}
mod read {
    use crate::texts::Store;
    #[hex_ffi::export]
    pub fn text_length(store: &Store) -> i64 { store.items.concat().len() as i64 }
}
"#;
    std::fs::write(app.join("native/src/lib.rs"), twice).unwrap();
    let (status, _, stderr) = hex(&["build"]);
    assert_eq!(status, Some(1), "{stderr}");
    let said = "symbol `hex_type_native_Store` is already defined";
    assert!(stderr.contains(said), "{stderr}");
    let other = r#"
#[path = "../more/point.rs"]
pub mod held;
#[hex_ffi::record]
pub struct Point { pub x: i64 }
mod read {
    use crate::held::Point;
    #[hex_ffi::export]
    pub fn look(p: &Point) -> i64 { p.x }
}
"#;
    std::fs::create_dir_all(app.join("native/more")).unwrap();
    std::fs::write(
        app.join("native/more/point.rs"),
        "#[hex_ffi::opaque]\npub struct Point { pub x: i64 }\n",
    )
    .unwrap();
    std::fs::write(app.join("native/src/lib.rs"), other).unwrap();
    let (status, _, stderr) = hex(&["build"]);
    assert_eq!(status, Some(1), "{stderr}");
    assert!(stderr.contains("`hex build` did not read"), "{stderr}");

    // Attack round 22: nor is a struct without named fields, which had no
    // text to hold against that. Hex took the first for its own bytes, and
    // the second for the record of its name in a file that is no module.
    std::fs::write(
        app.join("native/more/point.rs"),
        "#[hex_ffi::opaque]\npub struct Bytes(pub Vec<u8>);\n",
    )
    .unwrap();
    std::fs::write(
        app.join("native/src/old.rs"),
        "#[hex_ffi::record]\npub struct Texts { pub n: i64 }\n",
    )
    .unwrap();
    for (item, made) in [
        (
            "#[path = \"../more/point.rs\"]\nmod held;\nuse held::Bytes;\n",
            "Bytes(vec![7])",
        ),
        (
            "use hex_ffi::opaque as handle;\n#[handle]\npub struct Texts(Vec<String>);\n",
            "Texts(Vec::new())",
        ),
    ] {
        let of = made.split('(').next().unwrap();
        let export = format!("#[hex_ffi::export]\npub fn make() -> {of} {{ {made} }}\n");
        std::fs::write(app.join("native/src/lib.rs"), format!("{item}{export}")).unwrap();
        let (status, _, stderr) = hex(&["build"]);
        assert_eq!(status, Some(1), "{stderr}");
        assert!(stderr.contains("`hex build` did not read"), "{stderr}");
    }
    std::fs::remove_file(app.join("native/src/old.rs")).unwrap();

    // No crate is the runtime.
    for name in ["hex-runtime", "hex-runtime-core"] {
        write_native_crate(&app.join("native"), name, library);
        let (status, _, stderr) = hex(&["build"]);
        assert_eq!(status, Some(1));
        let said = format!("has the name `{name}`, which is that of Hex's own runtime");
        assert!(stderr.contains(&said), "{stderr}");
    }
}

#[test]
fn a_file_named_native_is_not_the_bindings() {
    // Attack round 17: a `native.hex` that somebody wrote, with the first
    // line of the generated one, called a function of the runtime at any type.
    runtime();
    let root = TempDir::new("handwritten-native");
    let app = root.path().join("app");
    let bindings = "// hex-native: hex_runtime\npub let regexNames: int => int\n";
    let main = "pub let main = (_: array<string>): result<unit, Error.t> => {\n  \
         Console.log(Native.regexNames(4096))\n  Ok()\n}\n";
    write_pkg(
        &app,
        "app",
        "",
        &[("src/main.hex", main), ("src/net/native.hex", bindings)],
    );
    let build = |dir: &std::path::Path, file: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_hex"))
            .arg("build")
            .args(file)
            .current_dir(dir)
            .output()
            .unwrap();
        (
            out.status.code(),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        )
    };
    let (status, stderr) = build(&app, &[]);
    assert_eq!(status, Some(1));
    assert!(stderr.contains("src/net/native.hex:2:9"), "{stderr}");
    // And beside a program that is one file.
    let (status, stderr) = build(&app.join("src/net"), &["native.hex"]);
    assert_eq!(status, Some(1), "{stderr}");
    std::fs::write(root.path().join("native.hex"), bindings).unwrap();
    std::fs::write(root.path().join("alone.hex"), main).unwrap();
    let (status, stderr) = build(root.path(), &["alone.hex"]);
    assert_eq!(status, Some(1));
    assert!(stderr.contains("native.hex:2:9"), "{stderr}");
}

#[test]
fn tests_that_nothing_would_run_are_an_error() {
    // Attack round 17: `src/utils.test.hex` in a package that depends on
    // `utils` and has no `Utils` of its own was not read, and `hex test` said
    // ok.
    runtime();
    let root = TempDir::new("hidden-tests");
    let app = root.path().join("app");
    write_pkg(
        &root.path().join("utils"),
        "utils",
        "",
        &[("src/utils.hex", "pub let one = 1\n")],
    );
    let test = "let testOne = () => Test.equal(1, 2)\n";
    let main = "pub let main = (_: array<string>): result<unit, Error.t> => Ok()\n";
    write_pkg(
        &app,
        "app",
        "\n[dependencies]\nutils = { path = \"../utils\" }\n",
        &[("src/main.hex", main), ("src/utils.test.hex", test)],
    );
    let run = || {
        let out = Command::new(env!("CARGO_BIN_EXE_hex"))
            .arg("test")
            .current_dir(&app)
            .output()
            .unwrap();
        (
            out.status.code(),
            String::from_utf8_lossy(&out.stdout).into_owned(),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        )
    };
    assert_eq!(
        run(),
        (
            Some(1),
            String::new(),
            "hex: the tests in `src/utils.test.hex` do not run: `Utils` is the dependency \
             `utils`; give the file another name, such as `utils_use.test.hex`\n"
                .to_string()
        )
    );
    let named = |file: &str| app.join("src").join(file);
    std::fs::rename(named("utils.test.hex"), named("utils_use.test.hex")).unwrap();
    let (status, stdout, stderr) = run();
    assert_eq!(status, Some(1), "{stderr}");
    assert!(stdout.contains("testOne"), "{stdout}{stderr}");
}

#[test]
fn a_native_crate_is_read_however_it_is_written() {
    // Attack round 17: the macros hold what Rust has against what `hex build`
    // read in the text, and must not refuse what is only written another way.
    runtime();
    let root = TempDir::new("native-ways");
    let app = root.path().join("app");
    write_native_crate(
        &app.join("native"),
        "native",
        r##"//! Many ways to write one thing.
use hex_ffi::{export, opaque, record, variant, Bytes};
mod inner;
/// A record.
#[record]
#[derive(Clone, Debug)]
pub struct Point { pub x: f64, y : f64, z: Option< Vec < i32 > >, r#match: String, /* a note, with a comma */ }
#[derive(Clone)] #[record] pub struct Unite { only: i16 }
#[variant] #[derive(Clone)] #[repr(u8)]
pub enum Level { Low, High, #[allow(dead_code)] Mid(i64,), Named { a: i32, r#type2: String , }, Two(String, Vec<u8>) }
#[opaque] pub struct Held { n: std::sync::Mutex<i64>, f: fn(i64) -> i64, m: std::collections::HashMap<String, Vec<(i64, [u8; 4])>> }
#[opaque] pub struct Text { s: &'static str, }
#[export] pub fn point(p : Point) -> Point { p }
#[export]
/// Said after it.
#[inline(never)]
#[must_use] pub fn level(#[allow(unused)] mut l: Level, _n: i64) -> Level { l = l.clone(); l }
#[export(blocking)] pub fn held(n: i64,) -> Held { fn d(x: i64) -> i64 { x * 2 } Held { n: std::sync::Mutex::new(n), f: d, m: Default::default() } }
#[export] pub fn held_n(h: & Held) -> i64 { (h.f)(*h.n.lock().unwrap()) + h.m.len() as i64 }
#[export] pub fn text() -> Text { Text { s: "x" } }
#[export] pub fn text_s(t: &Text, more: &str) -> String { format!("{}{more}", t.s) }
#[export] pub fn ends(r: Result<Option<i64>, String>) -> Result<Vec<Option<String>>, String> { r.map(|n| vec![n.map(|n| n.to_string())]) }
#[export] pub fn unit(u: Unite) -> Unite { u }
#[export] pub fn bytes(b: Bytes, c: Vec<u8>, d: f32, e: u128) -> String { format!("{} {} {d} {e}", b.as_slice().len(), c.len()) }
#[export] pub fn hidden(r#fn: Vec<Vec<f32>>) -> i64 { r#fn.len() as i64 }
"##,
    );
    std::fs::write(
        app.join("native/src/inner.rs"),
        r#"use hex_ffi::export;
#[export] pub fn deep(p: crate::Unite, q: super::Unite) -> i64 { p.clone().only_of() + q.only_of() }
impl crate::Unite { fn only_of(&self) -> i64 { self.only as i64 } }
"#,
    )
    .unwrap();
    let main = r#"pub let main = (_: array<string>): result<unit, Error.t> => {
  let h = Native.held(4i64)
  Console.log(Native.heldN(h))
  Console.log(Native.textS(Native.text(), "y"))
  Console.log(Native.ends(Ok(Some(5i64))))
  Ok()
}
"#;
    let native = "\n[native]\ncrate = \"native\"\n";
    write_pkg(&app, "app", native, &[("src/main.hex", main)]);
    let (status, stdout, stderr) = build_and_run(&app, "app", &[]);
    assert_eq!((status, stderr.as_str()), (Some(0), ""));
    assert_eq!(stdout, "8\nxy\nOk([Some(\"5\")])\n");
}
