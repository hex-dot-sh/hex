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
