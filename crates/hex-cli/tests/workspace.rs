//! Workspaces: `[workspace]`, `{ workspace = true }`, one `hex.lock` at the
//! root (T187, D110, D139 e).

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::Once;

struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> TempDir {
        let path = std::env::temp_dir().join(format!("hex-ws-{}-{name}", std::process::id()));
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

const MAIN: &str = "pub let main = (_args: array<string>): result<unit, Error.t> => Ok()\n";

fn package(name: &str, version: &str, extra: &str) -> String {
    format!("[package]\nname = \"{name}\"\nversion = \"{version}\"\nhex = \"0.1\"\n{extra}")
}

fn write(path: &Path, text: &str) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(path, text).unwrap();
}

/// A member: its `hex.toml` and `src/main.hex`.
fn member(root: &Path, dir: &str, name: &str, extra: &str) {
    write(
        &root.join(dir).join("hex.toml"),
        &package(name, "0.1.0", extra),
    );
    write(&root.join(dir).join("src/main.hex"), MAIN);
}

fn run(args: &[&str], dir: &Path, cache: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_hex"))
        .args(args)
        .current_dir(dir)
        .env("HEX_CACHE", cache)
        .output()
        .expect("hex runs")
}

/// What `hex <args>` printed to stderr, with the temporary directory
/// written as `<dir>`; the command must have failed with status 1.
fn failure(args: &[&str], dir: &Path, root: &Path) -> String {
    let out = run(args, dir, &root.join("cache"));
    let stderr = String::from_utf8_lossy(&out.stderr).replace(&root.display().to_string(), "<dir>");
    assert_eq!(out.status.code(), Some(1), "{stderr}");
    stderr
}

fn success(args: &[&str], dir: &Path, root: &Path) -> String {
    let out = run(args, dir, &root.join("cache"));
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn publish(lib: &Path, reg: &Path) {
    let out = Command::new(env!("CARGO_BIN_EXE_hex"))
        .args(["publish", "--registry"])
        .arg(reg)
        .current_dir(lib)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// Publishes `base` at each of `versions` to the registry `reg`.
fn publish_base(root: &Path, reg: &Path, versions: &[&str]) {
    let base = root.join("base-src");
    for version in versions {
        write(&base.join("hex.toml"), &package("base", version, ""));
        write(
            &base.join("src/hi.hex"),
            &format!("pub let hi = (): string => \"{version}\"\n"),
        );
        publish(&base, reg);
    }
}

#[test]
fn a_member_that_is_not_there_is_an_error() {
    let root = TempDir::new("no-member");
    write(
        &root.path().join("hex.toml"),
        "[workspace]\nmembers = [\"api\", \"web\", \"missing\"]\n",
    );
    member(root.path(), "api", "api", "");
    // `web` is a folder with no `hex.toml`.
    std::fs::create_dir_all(root.path().join("web")).unwrap();
    let stderr = failure(&["build"], &root.path().join("api"), root.path());
    insta::assert_snapshot!(stderr);
}

#[test]
fn members_that_depend_on_each_other_are_a_cycle() {
    let root = TempDir::new("cycle");
    write(
        &root.path().join("hex.toml"),
        "[workspace]\nmembers = [\"api\", \"web\"]\n",
    );
    member(
        root.path(),
        "api",
        "api",
        "\n[dependencies]\nweb = { workspace = true }\n",
    );
    member(
        root.path(),
        "web",
        "web",
        "\n[dependencies]\napi = { workspace = true }\n",
    );
    let stderr = failure(&["build"], &root.path().join("api"), root.path());
    insta::assert_snapshot!(stderr);
}

#[test]
fn a_name_that_is_nowhere_in_the_workspace_is_an_error() {
    let root = TempDir::new("nowhere");
    write(
        &root.path().join("hex.toml"),
        "[workspace]\nmembers = [\"api\", \"contract\"]\n\n[workspace.dependencies]\nslugify = \"1.2\"\n",
    );
    member(
        root.path(),
        "api",
        "api",
        "\n[dependencies]\ncontrat = { workspace = true }\n",
    );
    member(root.path(), "contract", "contract", "");
    let stderr = failure(&["build"], &root.path().join("api"), root.path());
    insta::assert_snapshot!(stderr);

    // A package that is in no workspace has nowhere to take it from.
    let alone = TempDir::new("alone");
    member(
        alone.path(),
        ".",
        "alone",
        "\n[dependencies]\ncontract = { workspace = true }\n",
    );
    let stderr = failure(&["build"], alone.path(), alone.path());
    insta::assert_snapshot!(stderr);
}

#[test]
fn a_name_in_a_member_and_in_the_workspace_dependencies_is_an_error() {
    let root = TempDir::new("both");
    write(
        &root.path().join("hex.toml"),
        "[workspace]\nmembers = [\"api\", \"contract\"]\n\n[workspace.dependencies]\ncontract = \"1.2\"\n",
    );
    member(
        root.path(),
        "api",
        "api",
        "\n[dependencies]\ncontract = { workspace = true }\n",
    );
    member(root.path(), "contract", "contract", "");
    let stderr = failure(&["build"], &root.path().join("api"), root.path());
    insta::assert_snapshot!(stderr);
}

#[test]
fn members_that_need_versions_that_cannot_both_hold_are_an_error() {
    let root = TempDir::new("clash");
    let reg = root.path().join("reg");
    publish_base(root.path(), &reg, &["1.0.0", "2.0.0"]);
    write(
        &root.path().join("hex.toml"),
        "[workspace]\nmembers = [\"api\", \"web\"]\n\n[registry]\npath = \"reg\"\n",
    );
    member(
        root.path(),
        "api",
        "api",
        "\n[dependencies]\nbase = \"1.0\"\n",
    );
    member(
        root.path(),
        "web",
        "web",
        "\n[dependencies]\nbase = \"2.0\"\n",
    );
    // One resolution: building one member shows the other's requirement.
    let stderr = failure(&["build"], &root.path().join("api"), root.path());
    insta::assert_snapshot!(stderr);
}

/// A workspace of `contract` (a library), `api` and `web`, which both use
/// it, with a registry that has `base` 1.0.0 to 1.2.0.
fn small(root: &Path) {
    publish_base(root, &root.join("reg"), &["1.0.0", "1.2.0"]);
    write(
        &root.join("hex.toml"),
        "[workspace]\nmembers = [\"api\", \"web\", \"contract\"]\n\n\
         [workspace.dependencies]\nbase = \"1.0\"\n\n[registry]\npath = \"reg\"\n",
    );
    write(
        &root.join("contract/hex.toml"),
        &package("contract", "0.1.0", ""),
    );
    write(
        &root.join("contract/src/shape.hex"),
        "pub let sides = (): int => 4\n",
    );
    for name in ["api", "web"] {
        write(
            &root.join(name).join("hex.toml"),
            &package(
                name,
                "0.1.0",
                "\n[dependencies]\ncontract = { workspace = true }\nbase = { workspace = true, as = \"B\" }\n",
            ),
        );
        write(
            &root.join(name).join("src/main.hex"),
            "pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
             Console.log(Contract.Shape.sides())\n  Console.log(B.Hi.hi())\n  Ok()\n}\n",
        );
    }
}

#[test]
fn a_member_uses_a_member_and_a_workspace_line() {
    runtime();
    let root = TempDir::new("small");
    small(root.path());
    let cache = root.path().join("cache");
    for name in ["api", "web"] {
        let dir = root.path().join(name);
        let out = run(&["build"], &dir, &cache);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let ran = Command::new(dir.join(name)).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&ran.stdout), "4\n1.2.0\n");
    }
}

#[test]
fn the_lock_is_the_same_from_any_directory() {
    runtime();
    let lock_after = |first: &str| {
        let root = TempDir::new(&format!("lock-{first}"));
        small(root.path());
        let cache = root.path().join("cache");
        let out = run(&["build"], &root.path().join(first), &cache);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        // Nothing is written in a member: there is one lock, in the root.
        for name in ["api", "web", "contract"] {
            assert!(!root.path().join(name).join("hex.lock").exists(), "{name}");
        }
        let lock = std::fs::read_to_string(root.path().join("hex.lock")).unwrap();
        // The other member, built later, changes nothing.
        for name in ["api", "web"] {
            let out = run(&["build"], &root.path().join(name), &cache);
            assert!(out.status.success());
        }
        assert_eq!(
            std::fs::read_to_string(root.path().join("hex.lock")).unwrap(),
            lock
        );
        // A checksum is that of an archive, made in a folder of its own.
        lock.lines()
            .filter(|line| !line.starts_with("checksum"))
            .collect::<Vec<_>>()
            .join("\n")
    };
    let from_api = lock_after("api");
    assert_eq!(from_api, lock_after("web"));
    assert!(from_api.contains("name = \"base\"") && from_api.contains("version = \"1.2.0\""));
    // One version of a package for every member.
    assert_eq!(from_api.matches("[[package]]").count(), 1);
}

#[test]
fn hex_add_in_a_member_writes_the_member_and_the_root_lock() {
    runtime();
    let root = TempDir::new("add");
    small(root.path());
    success(&["build"], &root.path().join("api"), root.path());
    // A newer `base` appears after the lock was written.
    publish_base(root.path(), &root.path().join("reg"), &["1.3.0"]);
    // `extra` is another package of the registry.
    let extra = root.path().join("extra-src");
    write(&extra.join("hex.toml"), &package("extra", "1.0.0", ""));
    write(&extra.join("src/who.hex"), "pub let who = (): int => 1\n");
    publish(&extra, &root.path().join("reg"));
    let before = std::fs::read_to_string(root.path().join("web/hex.toml")).unwrap();
    let out = success(&["add", "extra"], &root.path().join("web"), root.path());
    assert!(out.is_empty(), "{out}");
    let after = std::fs::read_to_string(root.path().join("web/hex.toml")).unwrap();
    assert_eq!(after, format!("{before}extra = \"1.0\"\n"));
    // The other member and the root's own file are as they were.
    assert!(!std::fs::read_to_string(root.path().join("api/hex.toml"))
        .unwrap()
        .contains("extra"));
    assert!(!std::fs::read_to_string(root.path().join("hex.toml"))
        .unwrap()
        .contains("extra"));
    let lock = std::fs::read_to_string(root.path().join("hex.lock")).unwrap();
    assert!(lock.contains("name = \"extra\""), "{lock}");
    // `base` keeps the version the lock held, not the newer 1.3.0.
    assert!(lock.contains("version = \"1.2.0\""), "{lock}");
    assert!(!root.path().join("web/hex.lock").exists());
}

#[test]
fn the_root_may_be_a_package_too() {
    runtime();
    let root = TempDir::new("root-package");
    write(
        &root.path().join("hex.toml"),
        &package(
            "app",
            "0.1.0",
            "\n[workspace]\nmembers = [\"contract\"]\n\n[dependencies]\ncontract = { workspace = true }\n",
        ),
    );
    write(
        &root.path().join("src/main.hex"),
        "pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
         Console.log(Int.toString(Contract.Shape.sides()))\n  Ok()\n}\n",
    );
    write(
        &root.path().join("contract/hex.toml"),
        &package("contract", "0.1.0", ""),
    );
    write(
        &root.path().join("contract/src/shape.hex"),
        "pub let sides = (): int => 4\n",
    );
    success(&["build"], root.path(), root.path());
    let ran = Command::new(root.path().join("app")).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "4\n");
}

#[test]
fn a_member_with_a_registry_of_its_own_is_an_error() {
    let root = TempDir::new("member-registry");
    write(
        &root.path().join("hex.toml"),
        "[workspace]\nmembers = [\"api\"]\n",
    );
    member(
        root.path(),
        "api",
        "api",
        "\n[registry]\npath = \"../reg\"\n",
    );
    let stderr = failure(&["build"], &root.path().join("api"), root.path());
    insta::assert_snapshot!(stderr);
}

#[test]
fn a_workspace_manifest_that_is_wrong_says_what_to_write() {
    let root = TempDir::new("wrong");
    write(
        &root.path().join("hex.toml"),
        "[workspace]\nmembers = \"api\"\nname = \"x\"\n\n[workspace.dependencies]\n\
         api = { workspace = true }\nslugify = { workspace = false }\n",
    );
    let stderr = failure(&["build"], root.path(), root.path());
    insta::assert_snapshot!(stderr);

    let root = TempDir::new("no-members");
    write(&root.path().join("hex.toml"), "[workspace]\n");
    let stderr = failure(&["build"], root.path(), root.path());
    insta::assert_snapshot!(stderr);

    let root = TempDir::new("duplicate");
    write(
        &root.path().join("hex.toml"),
        "[workspace]\nmembers = [\n  \"api\", # the server\n  \"api\",\n  \"\",\n]\n",
    );
    let stderr = failure(&["build"], root.path(), root.path());
    insta::assert_snapshot!(stderr);
}

/// `small`, with a test in `contract` and in `web`, a function only `web`
/// has, and `contract` a library (no `src/main.hex`).
fn with_tests(root: &Path) {
    small(root);
    write(
        &root.join("contract/src/shape.test.hex"),
        "let testFourSides = () => {\n  Test.equal(Shape.sides(), 4)\n  Ok()\n}\n",
    );
    write(
        &root.join("web/src/page.test.hex"),
        "let testPageRuns = () => {\n  Test.equal(1 + 1, 2)\n  Ok()\n}\n",
    );
}

#[test]
fn commands_from_the_root_run_for_every_member() {
    runtime();
    let root = TempDir::new("root");
    with_tests(root.path());
    let cache = root.path().join("cache");
    // `contract` is a library: it gets no binary, and no error.
    let out = run(&["build"], root.path(), &cache);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(root.path().join("api/api").is_file());
    assert!(root.path().join("web/web").is_file());
    assert!(!root.path().join("contract/contract").exists());
    // One lock, one `target/`, both in the root.
    assert!(root.path().join("hex.lock").is_file());
    assert!(root.path().join("target/cache").is_dir());
    for name in ["api", "web", "contract"] {
        assert!(!root.path().join(name).join("target").exists(), "{name}");
    }

    // `-p` picks one; a name that is no member says which are.
    std::fs::remove_file(root.path().join("api/api")).unwrap();
    std::fs::remove_file(root.path().join("web/web")).unwrap();
    success(&["build", "-p", "web"], root.path(), root.path());
    assert!(root.path().join("web/web").is_file());
    assert!(!root.path().join("api/api").exists());
    let stderr = failure(&["build", "-p", "wib"], root.path(), root.path());
    insta::assert_snapshot!(stderr);
    let stderr = failure(&["build", "-p", "contract"], root.path(), root.path());
    insta::assert_snapshot!(stderr);

    // The tests of every member, or of one.
    let all = success(&["test"], root.path(), root.path());
    assert!(
        all.contains("==> contract") && all.contains("==> web"),
        "{all}"
    );
    let one = success(&["test", "-p", "contract"], root.path(), root.path());
    assert!(!one.contains("==>") && !one.contains("web"), "{one}");

    // `fmt -p` formats that member only.
    write(
        &root.path().join("api/src/odd.hex"),
        "pub let   odd  =  1\n",
    );
    write(
        &root.path().join("web/src/odd.hex"),
        "pub let   odd  =  1\n",
    );
    success(&["fmt", "-p", "api"], root.path(), root.path());
    assert_eq!(
        std::fs::read_to_string(root.path().join("api/src/odd.hex")).unwrap(),
        "pub let odd = 1\n"
    );
    assert_eq!(
        std::fs::read_to_string(root.path().join("web/src/odd.hex")).unwrap(),
        "pub let   odd  =  1\n"
    );
    // From the root with no `-p`, every member.
    success(&["fmt"], root.path(), root.path());
    assert_eq!(
        std::fs::read_to_string(root.path().join("web/src/odd.hex")).unwrap(),
        "pub let odd = 1\n"
    );
}

#[test]
fn a_member_shared_by_two_is_compiled_once() {
    // T188 (D69): `api` and `web` both use `contract`, and print the same
    // things; the functions of the second build are the first's.
    runtime();
    let root = TempDir::new("shared");
    small(root.path());
    write(
        &root.path().join("web/src/extra.hex"),
        "pub let extra = (): int => 7\n",
    );
    let compiled = |stderr: &str, name: &str| -> usize {
        let line = stderr
            .lines()
            .find_map(|line| line.strip_prefix(&format!("hex: {name}: ")))
            .unwrap_or_else(|| panic!("no statistics for {name}:\n{stderr}"));
        line.split_whitespace().next().unwrap().parse().unwrap()
    };
    let out = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("build")
        .current_dir(root.path())
        .env("HEX_CACHE", root.path().join("cache"))
        .env("HEX_BUILD_STATS", "1")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(out.status.success(), "{stderr}");
    let api = compiled(&stderr, "api");
    let web = compiled(&stderr, "web");
    assert!(api > 0, "{stderr}");
    // `web` has only what `api` does not: a few functions, not all.
    assert!(web * 2 < api, "api compiled {api}, web {web}\n{stderr}");
    // A second build compiles nothing. Without the binaries, so that there
    // is something to build (D395).
    for name in ["api", "web"] {
        std::fs::remove_file(root.path().join(name).join(name)).unwrap();
    }
    let again = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("build")
        .current_dir(root.path())
        .env("HEX_CACHE", root.path().join("cache"))
        .env("HEX_BUILD_STATS", "1")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&again.stderr).into_owned();
    assert_eq!(
        compiled(&stderr, "api") + compiled(&stderr, "web"),
        0,
        "{stderr}"
    );
}

#[test]
fn members_built_by_turns_compile_nothing_again() {
    // T262 (D310), and since D464 the global cache: `-p web` leaves what
    // only `api` uses, so `api` after it, and `web` after that, compile
    // nothing.
    runtime();
    let root = TempDir::new("turns");
    small(root.path());
    write(
        &root.path().join("web/src/extra.hex"),
        "pub let extra = (): int => 7\n",
    );
    write(
        &root.path().join("api/src/only.hex"),
        "pub let only = (): int => 11\n",
    );
    // Each member calls what only it has.
    for (name, module, function) in [("api", "Only", "only"), ("web", "Extra", "extra")] {
        write(
            &root.path().join(name).join("src/main.hex"),
            &format!(
                "pub let main = (_args: array<string>): result<unit, Error.t> => {{\n  \
                 Console.log(Contract.Shape.sides())\n  Console.log({module}.{function}())\n  Ok()\n}}\n"
            ),
        );
    }
    let build = |args: &[&str]| -> String {
        // Without the binaries there is something to build (D395).
        for name in ["api", "web"] {
            let _ = std::fs::remove_file(root.path().join(name).join(name));
        }
        let out = Command::new(env!("CARGO_BIN_EXE_hex"))
            .args(args)
            .current_dir(root.path())
            .env("HEX_CACHE", root.path().join("cache"))
            .env("HEX_BUILD_STATS", "1")
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
        assert!(out.status.success(), "{stderr}");
        stderr
    };
    let compiled = |stderr: &str, name: &str| -> usize {
        let line = stderr
            .lines()
            .find_map(|line| line.strip_prefix(&format!("hex: {name}: ")))
            .unwrap_or_else(|| panic!("no statistics for {name}:\n{stderr}"));
        line.split_whitespace().next().unwrap().parse().unwrap()
    };
    // How many files the global cache has (D464).
    let cached = || -> usize {
        let folders = std::fs::read_dir(root.path().join("cache/.build")).unwrap();
        (folders.flatten())
            .filter(|folder| folder.path().is_dir())
            .map(|folder| std::fs::read_dir(folder.path()).unwrap().count())
            .sum()
    };
    assert!(compiled(&build(&["build"]), "api") > 0);
    let size = cached();
    assert!(size > 0);

    for member in ["web", "api", "web", "api"] {
        let stderr = build(&["build", "-p", member]);
        assert_eq!(compiled(&stderr, member), 0, "-p {member}\n{stderr}");
    }
    // The cache did not lose what the other member used, so a plain build
    // compiles nothing either.
    let stderr = build(&["build"]);
    assert_eq!(
        compiled(&stderr, "api") + compiled(&stderr, "web"),
        0,
        "{stderr}"
    );
    assert_eq!(cached(), size);
    assert!(!root.path().join("target/cache/workspace").exists());
}

// T189: `hex publish` in a workspace, `hex fetch`, `hex cache clean` (D300–D303).

fn publish_output(dir: &Path, reg: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_hex"))
        .args(["publish", "--registry"])
        .arg(reg)
        .current_dir(dir)
        .output()
        .unwrap()
}

/// The text a failed command printed, with the temporary directory
/// written as `<dir>`.
fn stderr_of(out: &Output, root: &Path) -> String {
    String::from_utf8_lossy(&out.stderr).replace(&root.display().to_string(), "<dir>")
}

/// A workspace of `contract` 0.4.2 and `web`, which takes `contract` and
/// `base` (a line of the workspace, with `as`) from it, with the registry
/// `reg` as a folder.
fn publishable(root: &Path) {
    publish_base(root, &root.join("reg"), &["1.0.0", "1.2.0"]);
    write(
        &root.join("hex.toml"),
        "[workspace]\nmembers = [\"web\", \"contract\"]\n\n\
         [workspace.dependencies]\nbase = \"1.0\"\n\n[registry]\npath = \"reg\"\n",
    );
    write(
        &root.join("contract/hex.toml"),
        &package("contract", "0.4.2", ""),
    );
    write(
        &root.join("contract/src/shape.hex"),
        "pub let sides = (): int => 4\n",
    );
    write(
        &root.join("web/hex.toml"),
        &package(
            "web",
            "1.3.0",
            "\n[dependencies]\n\
             contract = { workspace = true } # the shapes\n\
             base = { workspace = true, as = \"B\" }\n",
        ),
    );
    write(
        &root.join("web/src/main.hex"),
        "pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
         Console.log(Contract.Shape.sides())\n  Ok()\n}\n",
    );
}

#[test]
fn publish_writes_the_versions_of_members_and_lines() {
    runtime();
    let root = TempDir::new("publish");
    publishable(root.path());
    let reg = root.path().join("reg");
    // The member that `web` uses is not in the registry yet.
    let refused = publish_output(&root.path().join("web"), &reg);
    assert_eq!(refused.status.code(), Some(1));
    insta::assert_snapshot!(stderr_of(&refused, root.path()));
    assert!(!reg.join("web").exists());

    publish(&root.path().join("contract"), &reg);
    publish(&root.path().join("web"), &reg);

    // The archive says versions: no workspace is left in it.
    let out = root.path().join("unpacked");
    std::fs::create_dir_all(&out).unwrap();
    let status = Command::new("tar")
        .arg("-xzf")
        .arg(reg.join("web/1.3.0.tar.gz"))
        .arg("-C")
        .arg(&out)
        .status()
        .unwrap();
    assert!(status.success());
    let toml = std::fs::read_to_string(out.join("hex.toml")).unwrap();
    assert!(!toml.contains("workspace"), "{toml}");
    assert!(toml.contains("contract = \"0.4\" # the shapes\n"), "{toml}");
    assert!(
        toml.contains("base = { version = \"1.0\", as = \"B\" }\n"),
        "{toml}"
    );
    let index = std::fs::read_to_string(reg.join("web/index.toml")).unwrap();
    assert!(index.contains("\"contract\" = \"0.4\""), "{index}");
    assert!(index.contains("\"base\" = \"1.0\""), "{index}");
    // The package in the workspace is as it was.
    let source = std::fs::read_to_string(root.path().join("web/hex.toml")).unwrap();
    assert!(
        source.contains("contract = { workspace = true }"),
        "{source}"
    );
    // The same publish again is the same checksum, also in a later second:
    // the archive holds the times of its files.
    std::thread::sleep(std::time::Duration::from_millis(1100));
    let again = publish_output(&root.path().join("web"), &reg);
    assert!(
        String::from_utf8_lossy(&again.stdout).contains("already published"),
        "{again:?}"
    );
    // A program can use the archive: it builds from the registry.
    let app = root.path().join("app");
    write(
        &app.join("hex.toml"),
        &package(
            "app",
            "0.1.0",
            &format!(
                "\n[dependencies]\nweb = \"1.3\"\n\n[registry]\npath = \"{}\"\n",
                reg.display()
            ),
        ),
    );
    write(&app.join("src/main.hex"), MAIN);
    let built = run(&["build"], &app, &root.path().join("cache"));
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
}

/// A workspace with `base` from a registry by URL: `file://`, read with
/// `curl` as a registry on the network is, so that taking the folder away
/// is a registry that cannot be reached.
fn networked(root: &Path) {
    publish_base(root, &root.join("reg"), &["1.0.0", "1.2.0"]);
    write(
        &root.join("hex.toml"),
        &format!(
            "[workspace]\nmembers = [\"api\", \"web\"]\n\n\
             [workspace.dependencies]\nbase = \"1.0\"\n\n[registry]\nurl = \"file://{}\"\n",
            root.join("reg").display()
        ),
    );
    for name in ["api", "web"] {
        write(
            &root.join(name).join("hex.toml"),
            &package(
                name,
                "0.1.0",
                "\n[dependencies]\nbase = { workspace = true, as = \"B\" }\n",
            ),
        );
        write(
            &root.join(name).join("src/main.hex"),
            "pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
             Console.log(B.Hi.hi())\n  Ok()\n}\n",
        );
    }
}

#[test]
fn a_build_after_fetch_needs_no_network() {
    runtime();
    let root = TempDir::new("fetch");
    networked(root.path());
    let cache = root.path().join("cache");
    // From the root, for every member; nothing is built.
    let first = success(&["fetch"], root.path(), root.path());
    assert_eq!(first, "downloaded base 1.2.0\nfetched 1 package\n");
    assert!(root.path().join("hex.lock").is_file());
    assert!(!root.path().join("api/api").exists());
    assert!(cache.join("base/@1.2.0").is_dir());
    // The registry goes away: a second fetch and a build still work.
    std::fs::rename(root.path().join("reg"), root.path().join("reg-gone")).unwrap();
    let second = success(&["fetch"], &root.path().join("web"), root.path());
    assert_eq!(second, "fetched 1 package (1 was already in the cache)\n");
    for name in ["api", "web"] {
        let dir = root.path().join(name);
        let out = run(&["build"], &dir, &cache);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let ran = Command::new(dir.join(name)).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&ran.stdout), "1.2.0\n");
    }
}

#[test]
fn locked_fails_when_the_lock_would_change() {
    runtime();
    let root = TempDir::new("locked");
    networked(root.path());
    let lock = root.path().join("hex.lock");
    let missing = failure(&["fetch", "--locked"], root.path(), root.path());
    insta::assert_snapshot!("locked_without_a_lock", missing);
    // Nothing was written or downloaded.
    assert!(!lock.exists());
    assert!(!root.path().join("cache").exists());

    success(&["fetch"], root.path(), root.path());
    let written = std::fs::read_to_string(&lock).unwrap();
    let again = success(
        &["fetch", "--locked"],
        &root.path().join("api"),
        root.path(),
    );
    assert_eq!(again, "fetched 1 package (1 was already in the cache)\n");
    assert_eq!(std::fs::read_to_string(&lock).unwrap(), written);

    // `hex.toml` changes, so the lock is out of date: `--locked` fails
    // and leaves the lock; `hex fetch` writes it.
    let toml = std::fs::read_to_string(root.path().join("hex.toml")).unwrap();
    write(
        &root.path().join("hex.toml"),
        &toml.replace("base = \"1.0\"", "base = \"1.2\""),
    );
    let stale = failure(
        &["fetch", "--locked"],
        &root.path().join("web"),
        root.path(),
    );
    insta::assert_snapshot!("locked_with_a_stale_lock", stale);
    assert_eq!(std::fs::read_to_string(&lock).unwrap(), written);
    success(&["fetch"], root.path(), root.path());
    assert_ne!(std::fs::read_to_string(&lock).unwrap(), written);
    success(&["fetch", "--locked"], root.path(), root.path());
}

/// What `hex cache clean` printed, with the temporary directory as `<dir>`
/// and the size as `<size>` (it is the size of a gzip).
fn cleaned(root: &Path) -> String {
    let out = success(&["cache", "clean"], root, root);
    let out = out.replace(&root.display().to_string(), "<dir>");
    match (out.find('('), out.find(')')) {
        (Some(open), Some(close)) if out.starts_with("removed") => {
            format!("{}<size>{}", &out[..=open], &out[close..])
        }
        _ => out,
    }
}

#[test]
fn a_build_after_cache_clean_downloads_again() {
    runtime();
    let root = TempDir::new("clean");
    networked(root.path());
    let cache = root.path().join("cache");
    let build = |name: &str| run(&["build"], &root.path().join(name), &cache);
    let built = build("api");
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    assert!(cache.join("base/@1.2.0").is_dir());
    insta::assert_snapshot!("cache_clean_prints_what_it_removed", cleaned(root.path()));
    assert!(!cache.exists());
    insta::assert_snapshot!("cache_clean_of_an_empty_cache", cleaned(root.path()));
    // `target/` and the lock are not the cache's.
    assert!(root.path().join("hex.lock").is_file());
    assert!(root.path().join("target").is_dir() || root.path().join("api/api").is_file());

    // The registry is there: the build downloads again.
    let again = build("web");
    assert!(
        again.status.success(),
        "{}",
        String::from_utf8_lossy(&again.stderr)
    );
    assert!(cache.join("base/@1.2.0").is_dir());

    // The registry is gone as well: the package that is not in the cache
    // is not downloaded, and the error says what to run.
    success(&["cache", "clean"], root.path(), root.path());
    std::fs::rename(root.path().join("reg"), root.path().join("reg-gone")).unwrap();
    let offline = build("api");
    assert_eq!(offline.status.code(), Some(1));
    let stderr = stderr_of(&offline, root.path());
    // Which words curl uses for a missing file is its own.
    let stderr: String = stderr
        .lines()
        .map(|line| match line.find("the registry said:") {
            Some(at) => format!("{}the registry said: <curl>", &line[..at]),
            None => line.to_string(),
        })
        .collect::<Vec<_>>()
        .join("\n");
    insta::assert_snapshot!("a_package_that_is_not_downloaded", stderr);
}

#[test]
fn cache_clean_will_not_remove_what_is_not_a_cache() {
    let root = TempDir::new("guard");
    let keep = root.path().join("keep");
    write(&keep.join("file"), "x");
    for dir in ["/", "relative"] {
        let out = Command::new(env!("CARGO_BIN_EXE_hex"))
            .args(["cache", "clean"])
            .current_dir(root.path())
            .env("HEX_CACHE", dir)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(1), "{dir}");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(stderr.contains("not a cache directory"), "{stderr}");
    }
    // The home directory itself is no cache either.
    let home = Command::new(env!("CARGO_BIN_EXE_hex"))
        .args(["cache", "clean"])
        .current_dir(root.path())
        .env("HOME", &keep)
        .env("HEX_CACHE", &keep)
        .output()
        .unwrap();
    assert_eq!(home.status.code(), Some(1));
    assert!(keep.join("file").is_file());
    // A wrong command line is a usage error.
    for args in [
        &["cache"][..],
        &["cache", "remove"],
        &["fetch", "--offline"],
    ] {
        let out = run(args, root.path(), &root.path().join("cache"));
        assert_eq!(out.status.code(), Some(2), "{args:?}");
    }
}

#[test]
fn fetch_needs_a_package() {
    let root = TempDir::new("nopackage");
    let stderr = failure(&["fetch"], root.path(), root.path());
    insta::assert_snapshot!("fetch_without_a_package", stderr);
}
