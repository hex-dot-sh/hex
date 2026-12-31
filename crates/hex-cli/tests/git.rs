//! Dependencies from git (T190, D111, D139, D317). The repositories are
//! local ones made here, so nothing needs a network.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::Once;

struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> TempDir {
        let path = std::env::temp_dir().join(format!("hex-git-{}-{name}", std::process::id()));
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

fn write(path: &Path, text: &str) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(path, text).unwrap();
}

fn package(name: &str, extra: &str) -> String {
    format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n{extra}")
}

/// `git <args>` in `dir`, with an author and a date that never change, so
/// that a commit has the same sha in every run; what it printed.
fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_AUTHOR_NAME", "Test")
        .env("GIT_AUTHOR_EMAIL", "test@example.com")
        .env("GIT_COMMITTER_NAME", "Test")
        .env("GIT_COMMITTER_EMAIL", "test@example.com")
        .env("GIT_AUTHOR_DATE", "2026-01-01T00:00:00Z")
        .env("GIT_COMMITTER_DATE", "2026-01-01T00:00:00Z")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .expect("git runs");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// Commits what is in the working tree of `repo`; the sha.
fn commit(repo: &Path, message: &str) -> String {
    git(repo, &["add", "-A"]);
    git(repo, &["commit", "-q", "-m", message]);
    git(repo, &["rev-parse", "HEAD"])
}

fn init(repo: &Path) {
    std::fs::create_dir_all(repo).unwrap();
    git(repo, &["init", "-q", "-b", "main"]);
}

/// `fn hi` of the module `Hi` in the package `greeter`: it says `word`.
fn greeter(repo: &Path, word: &str) {
    write(&repo.join("hex.toml"), &package("greeter", ""));
    write(
        &repo.join("src/hi.hex"),
        &format!("pub let hi = (): string => \"{word}\"\n"),
    );
}

fn app(dir: &Path, dependencies: &str, call: &str) {
    write(
        &dir.join("hex.toml"),
        &package("app", &format!("\n[dependencies]\n{dependencies}")),
    );
    write(
        &dir.join("src/main.hex"),
        &format!(
            "pub let main = (_args: array<string>): result<unit, Error.t> => {{\n  \
             Console.log({call})\n  Ok()\n}}\n"
        ),
    );
}

fn run(args: &[&str], dir: &Path, root: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_hex"))
        .args(args)
        .current_dir(dir)
        .env("HEX_CACHE", root.join("cache"))
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .output()
        .expect("hex runs")
}

fn success(args: &[&str], dir: &Path, root: &Path) -> String {
    let out = run(args, dir, root);
    assert!(
        out.status.success(),
        "hex {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// What a failed `hex <args>` printed to stderr, with the temporary
/// directory as `<dir>` and each commit of `shas` as its name.
fn failure(args: &[&str], dir: &Path, root: &Path, shas: &[(&str, &str)]) -> String {
    let out = run(args, dir, root);
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    assert_eq!(out.status.code(), Some(1), "{stderr}");
    redact(&stderr, root, shas)
}

fn redact(text: &str, root: &Path, shas: &[(&str, &str)]) -> String {
    let mut text = text.replace(&root.display().to_string(), "<dir>");
    // A commit in the cache has a folder of its own.
    while let Some(at) = text.find('@').filter(|at| {
        text[at + 1..].len() >= 40 && text[at + 1..at + 41].chars().all(|c| c.is_ascii_hexdigit())
    }) {
        text.replace_range(at..at + 41, "@<commit>");
    }
    for (name, sha) in shas {
        text = text.replace(sha, &format!("<{name}:40>"));
        text = text.replace(&sha[..7], &format!("<{name}>"));
    }
    text
}

/// Builds the app in `dir` and runs it; what it printed.
fn built(dir: &Path, root: &Path) -> String {
    success(&["build"], dir, root);
    let ran = Command::new(dir.join("app")).output().unwrap();
    assert!(ran.status.success());
    String::from_utf8_lossy(&ran.stdout).into_owned()
}

#[test]
fn a_tag_of_a_local_repository_is_built_and_locked() {
    runtime();
    let root = TempDir::new("tag");
    let lib = root.path().join("lib");
    init(&lib);
    greeter(&lib, "one");
    let first = commit(&lib, "one");
    git(&lib, &["tag", "v1.0.0"]);
    let dir = root.path().join("app");
    app(
        &dir,
        "greeter = { git = \"../lib\", tag = \"v1.0.0\" }\n",
        "Greeter.Hi.hi()",
    );
    assert_eq!(built(&dir, root.path()), "one\n");

    let lock = std::fs::read_to_string(dir.join("hex.lock")).unwrap();
    assert!(
        lock.contains("[[git]]\nname = \"greeter\"\ngit = \"../lib\"\n"),
        "{lock}"
    );
    assert!(lock.contains("tag = \"v1.0.0\""), "{lock}");
    assert!(lock.contains(&format!("commit = \"{first}\"")), "{lock}");
    assert!(root
        .path()
        .join(format!("cache/git/local/@{first}"))
        .is_dir());

    // The repository goes away: the lock and the cache are enough.
    std::fs::rename(&lib, root.path().join("lib-gone")).unwrap();
    assert_eq!(built(&dir, root.path()), "one\n");
    let fetched = success(&["fetch", "--locked"], &dir, root.path());
    assert_eq!(fetched, "fetched 1 package (1 was already in the cache)\n");
    assert_eq!(std::fs::read_to_string(dir.join("hex.lock")).unwrap(), lock);
}

#[test]
fn a_repository_is_read_at_its_commit_not_in_its_folder() {
    runtime();
    let root = TempDir::new("branch");
    let lib = root.path().join("lib");
    init(&lib);
    greeter(&lib, "main");
    commit(&lib, "main");
    git(&lib, &["checkout", "-q", "-b", "dev"]);
    greeter(&lib, "dev");
    commit(&lib, "dev");
    git(&lib, &["checkout", "-q", "main"]);
    // A change that is not committed is not read.
    greeter(&lib, "dirty");

    let on_dev = root.path().join("on-dev");
    app(
        &on_dev,
        "greeter = { git = \"../lib\", branch = \"dev\" }\n",
        "Greeter.Hi.hi()",
    );
    assert_eq!(built(&on_dev, root.path()), "dev\n");
    let on_main = root.path().join("on-main");
    app(
        &on_main,
        "greeter = { git = \"../lib\", branch = \"main\" }\n",
        "Greeter.Hi.hi()",
    );
    assert_eq!(built(&on_main, root.path()), "main\n");
    // The folder, as it is, is what `path` reads.
    let as_is = root.path().join("as-is");
    app(
        &as_is,
        "greeter = { path = \"../lib\" }\n",
        "Greeter.Hi.hi()",
    );
    assert_eq!(built(&as_is, root.path()), "dirty\n");
}

#[test]
fn a_tag_that_was_moved_is_an_error_when_the_commit_is_downloaded() {
    runtime();
    let root = TempDir::new("moved");
    let lib = root.path().join("lib");
    init(&lib);
    greeter(&lib, "one");
    let first = commit(&lib, "one");
    git(&lib, &["tag", "v1.0.0"]);
    let dir = root.path().join("app");
    app(
        &dir,
        "greeter = { git = \"../lib\", tag = \"v1.0.0\" }\n",
        "Greeter.Hi.hi()",
    );
    assert_eq!(built(&dir, root.path()), "one\n");
    // The tag moves to another commit, which a cache that is full does not
    // notice: the lock decides.
    greeter(&lib, "two");
    let second = commit(&lib, "two");
    git(&lib, &["tag", "-f", "v1.0.0", &second]);
    assert_eq!(built(&dir, root.path()), "one\n");
    // A machine that has to download is told.
    success(&["cache", "clean"], &dir, root.path());
    let stderr = failure(
        &["fetch"],
        &dir,
        root.path(),
        &[("first", &first), ("second", &second)],
    );
    insta::assert_snapshot!("a_tag_that_was_moved", stderr);
    assert!(!root
        .path()
        .join(format!("cache/git/local/@{first}"))
        .exists());
}

#[test]
fn files_that_are_not_what_the_lock_recorded_are_a_checksum_error() {
    runtime();
    let root = TempDir::new("checksum");
    let lib = root.path().join("lib");
    init(&lib);
    greeter(&lib, "one");
    let first = commit(&lib, "one");
    git(&lib, &["tag", "v1.0.0"]);
    let dir = root.path().join("app");
    app(
        &dir,
        "greeter = { git = \"../lib\", tag = \"v1.0.0\" }\n",
        "Greeter.Hi.hi()",
    );
    success(&["fetch"], &dir, root.path());
    let lock = std::fs::read_to_string(dir.join("hex.lock")).unwrap();
    let sum = lock
        .lines()
        .find_map(|line| line.strip_prefix("checksum = \""))
        .unwrap()
        .trim_end_matches('"')
        .to_string();
    success(&["cache", "clean"], &dir, root.path());
    write(&dir.join("hex.lock"), &lock.replace(&sum, &"0".repeat(64)));
    let stderr = failure(&["fetch"], &dir, root.path(), &[("first", &first)]);
    insta::assert_snapshot!(
        "a_checksum_that_is_not_the_lock_s",
        stderr
            .replace(&"0".repeat(64), "<zeros>")
            .replace(&sum, "<sum>")
    );
}

/// A repository that holds the packages `core` and `util` in folders; its
/// root has no `hex.toml`.
fn mono(repo: &Path) -> String {
    init(repo);
    write(&repo.join("packages/util/hex.toml"), &package("util", ""));
    write(
        &repo.join("packages/util/src/fmt.hex"),
        "pub let tag = (s: string): string => `<${s}>`\n",
    );
    write(&repo.join("packages/core/hex.toml"), &package("core", ""));
    write(
        &repo.join("packages/core/src/hi.hex"),
        "pub let hi = (): string => \"core\"\n",
    );
    commit(repo, "mono")
}

#[test]
fn two_packages_of_one_repository_are_one_download() {
    runtime();
    let root = TempDir::new("two");
    let repo = root.path().join("mono");
    let first = mono(&repo);
    git(&repo, &["tag", "v1.0.0"]);
    let dir = root.path().join("app");
    app(
        &dir,
        "core = { git = \"../mono\", tag = \"v1.0.0\", dir = \"packages/core\" }\n\
         util = { git = \"../mono\", tag = \"v1.0.0\", dir = \"packages/util\", as = \"U\" }\n",
        "U.Fmt.tag(Core.Hi.hi())",
    );
    let fetched = success(&["fetch"], &dir, root.path());
    assert_eq!(
        fetched,
        format!("downloaded ../mono {}\nfetched 2 packages\n", &first[..7])
    );
    assert_eq!(built(&dir, root.path()), "<core>\n");
    let lock = std::fs::read_to_string(dir.join("hex.lock")).unwrap();
    assert!(lock.contains("dir = \"packages/core\""), "{lock}");
    assert!(lock.contains("dir = \"packages/util\""), "{lock}");
    // One entry in the cache, for the whole repository.
    let entries: Vec<_> = std::fs::read_dir(root.path().join("cache/git/local"))
        .unwrap()
        .collect();
    assert_eq!(entries.len(), 1);
    assert_eq!(
        success(&["cache", "clean"], &dir, root.path())
            .split(" (")
            .next(),
        Some("removed 1 git repository")
    );
}

#[cfg(unix)]
#[test]
fn a_cache_behind_a_symbolic_link() {
    // The folder of a dependency was compared, without its links, with the
    // folder of the repository as the cache was written: every `path` and
    // `workspace` was outside the repository.
    runtime();
    let root = TempDir::new("cache-link");
    std::fs::create_dir_all(root.path().join("real")).unwrap();
    std::os::unix::fs::symlink("real", root.path().join("cache")).unwrap();
    let repo = root.path().join("mono");
    init(&repo);
    write(
        &repo.join("hex.toml"),
        "[workspace]\nmembers = [\"core\", \"util\"]\n",
    );
    write(&repo.join("util/hex.toml"), &package("util", ""));
    write(
        &repo.join("util/src/fmt.hex"),
        "pub let tag = (s: string): string => `<${s}>`\n",
    );
    write(
        &repo.join("core/src/hi.hex"),
        "pub let hi = (): string => Util.Fmt.tag(\"core\")\n",
    );
    for (tag, source) in [
        ("v1.0.0", "path = \"../util\""),
        ("v2.0.0", "workspace = true"),
    ] {
        write(
            &repo.join("core/hex.toml"),
            &package(
                "core",
                &format!("\n[dependencies]\nutil = {{ {source} }}\n"),
            ),
        );
        commit(&repo, tag);
        git(&repo, &["tag", tag]);
        let dir = root.path().join(tag).join("app");
        app(
            &dir,
            &format!("core = {{ git = \"../../mono\", tag = \"{tag}\", dir = \"core\" }}\n"),
            "Core.Hi.hi()",
        );
        assert_eq!(built(&dir, root.path()), "<core>\n");
    }
}

#[test]
fn a_member_of_a_repository_that_is_a_workspace() {
    runtime();
    let root = TempDir::new("workspace-repo");
    let repo = root.path().join("mono");
    init(&repo);
    write(
        &repo.join("hex.toml"),
        // Scripts in a form this version does not know: those of a
        // dependency are not read (D463).
        "[workspace]\nmembers = [\"core\", \"util\"]\n\n[scripts]\nall = { later = 1 }\n",
    );
    write(&repo.join("util/hex.toml"), &package("util", ""));
    write(
        &repo.join("util/src/fmt.hex"),
        "pub let tag = (s: string): string => `<${s}>`\n",
    );
    write(
        &repo.join("core/hex.toml"),
        &package(
            "core",
            "\n[dependencies]\nutil = { workspace = true }\n\n[scripts]\nlater = [1]\n",
        ),
    );
    write(
        &repo.join("core/src/hi.hex"),
        "pub let hi = (): string => Util.Fmt.tag(\"core\")\n",
    );
    commit(&repo, "workspace");
    git(&repo, &["tag", "v1.0.0"]);
    let dir = root.path().join("app");
    app(
        &dir,
        "core = { git = \"../mono\", tag = \"v1.0.0\", dir = \"core\" }\n",
        "Core.Hi.hi()",
    );
    assert_eq!(built(&dir, root.path()), "<core>\n");
}

#[cfg(unix)]
#[test]
fn a_package_named_by_git_and_by_path_is_one_behind_a_link() {
    // Attack round 21: with the cache behind a symbolic link, as `HOME`
    // under `/tmp` is on macOS, `core` was in the program twice: once in
    // the folder that `git` gave and once in the one that `util` names. Its
    // counter was two, and its types did not fit each other.
    runtime();
    let root = TempDir::new("link");
    let repo = root.path().join("mono");
    init(&repo);
    write(&repo.join("core/hex.toml"), &package("core", ""));
    write(
        &repo.join("core/src/count.hex"),
        "pub type t = {at: int}\n\
         let count = Shared.make(0)\n\
         pub let next = (): t => {at: count->Shared.update(n => n + 1)}\n",
    );
    let by_path = "\n[dependencies]\ncore = { path = \"../core\" }\n";
    write(&repo.join("util/hex.toml"), &package("util", by_path));
    write(
        &repo.join("util/src/get.hex"),
        "pub let get = (): Core.Count.t => Core.Count.next()\n",
    );
    commit(&repo, "one");
    git(&repo, &["tag", "v1.0.0"]);
    std::fs::create_dir_all(root.path().join("real")).unwrap();
    std::os::unix::fs::symlink(root.path().join("real"), root.path().join("cache")).unwrap();
    let dir = root.path().join("app");
    app(
        &dir,
        "core = { git = \"../mono\", tag = \"v1.0.0\", dir = \"core\" }\n\
         util = { git = \"../mono\", tag = \"v1.0.0\", dir = \"util\" }\n",
        "(Util.Get.get() == Core.Count.next(), Core.Count.next())",
    );
    assert_eq!(built(&dir, root.path()), "(false, {at: 3})\n");
}

#[test]
fn a_package_from_git_stays_in_its_repository() {
    runtime();
    let root = TempDir::new("leave");
    let lib = root.path().join("lib");
    init(&lib);
    write(
        &lib.join("hex.toml"),
        &package(
            "greeter",
            "\n[dependencies]\nside = { path = \"../../side\" }\n",
        ),
    );
    write(
        &lib.join("src/hi.hex"),
        "pub let hi = (): string => \"one\"\n",
    );
    commit(&lib, "path");
    git(&lib, &["tag", "v1.0.0"]);
    let side = root.path().join("side");
    write(&side.join("hex.toml"), &package("side", ""));
    write(&side.join("src/s.hex"), "pub let s = 1\n");
    let dir = root.path().join("app");
    app(
        &dir,
        "greeter = { git = \"../lib\", tag = \"v1.0.0\" }\n",
        "Greeter.Hi.hi()",
    );
    let stderr = failure(&["build"], &dir, root.path(), &[]);
    insta::assert_snapshot!("a_path_that_leaves_the_repository", stderr);

    // A folder on this machine is no dependency of a package from git.
    write(
        &lib.join("hex.toml"),
        &package(
            "greeter",
            "\n[dependencies]\nside = { git = \"../side\", branch = \"main\" }\n",
        ),
    );
    commit(&lib, "folder");
    git(&lib, &["tag", "-f", "v2.0.0"]);
    app(
        &dir,
        "greeter = { git = \"../lib\", tag = \"v2.0.0\" }\n",
        "Greeter.Hi.hi()",
    );
    let stderr = failure(&["build"], &dir, root.path(), &[]);
    insta::assert_snapshot!(
        "a_folder_that_is_a_git_dependency_of_a_package_from_git",
        stderr
    );
}

#[test]
fn the_errors_of_a_git_line_point_at_it() {
    runtime();
    let root = TempDir::new("errors");
    let repo = root.path().join("mono");
    let first = mono(&repo);
    git(&repo, &["tag", "v1.0.0"]);
    let dir = root.path().join("app");
    let main = "Core.Hi.hi()";

    // Neither `tag`, `rev` nor `branch`: for a folder, `path` is suggested.
    app(&dir, "core = { git = \"../mono\" }\n", main);
    insta::assert_snapshot!(
        "a_git_dependency_without_a_ref",
        failure(&["build"], &dir, root.path(), &[])
    );
    app(
        &dir,
        "core = { git = \"https://example.com/ana/core\", dir = \"x\" }\n",
        main,
    );
    insta::assert_snapshot!(
        "a_git_url_without_a_ref",
        failure(&["build"], &dir, root.path(), &[])
    );
    app(
        &dir,
        "core = { git = \"../mono\", tag = \"v1.0.0\", branch = \"main\" }\n",
        main,
    );
    insta::assert_snapshot!(
        "a_git_dependency_with_two_refs",
        failure(&["build"], &dir, root.path(), &[])
    );
    app(
        &dir,
        "core = { git = \"../mono\", rev = \"abc123\" }\n",
        main,
    );
    insta::assert_snapshot!(
        "a_rev_that_is_not_a_commit",
        failure(&["build"], &dir, root.path(), &[])
    );
    app(
        &dir,
        "core = { git = \"../mono\", tag = \"v1.0.0\", dir = \"../x\" }\n",
        main,
    );
    insta::assert_snapshot!(
        "a_dir_that_leaves_the_repository",
        failure(&["build"], &dir, root.path(), &[])
    );

    // A folder of the repository that has no package.
    app(
        &dir,
        "core = { git = \"../mono\", tag = \"v1.0.0\", dir = \"packages/nothing\" }\n",
        main,
    );
    insta::assert_snapshot!(
        "a_dir_without_a_manifest",
        failure(&["build"], &dir, root.path(), &[])
    );
    app(
        &dir,
        "core = { git = \"../mono\", tag = \"v1.0.0\" }\n",
        main,
    );
    insta::assert_snapshot!(
        "a_repository_without_a_manifest_at_its_root",
        failure(&["build"], &dir, root.path(), &[])
    );

    // The key is the name of the package.
    app(
        &dir,
        "kore = { git = \"../mono\", tag = \"v1.0.0\", dir = \"packages/core\" }\n",
        main,
    );
    insta::assert_snapshot!(
        "a_key_that_is_not_the_package_name",
        failure(&["build"], &dir, root.path(), &[])
    );

    // A tag, a branch and a folder that are not there.
    app(
        &dir,
        "core = { git = \"../mono\", tag = \"v9.0.0\", dir = \"packages/core\" }\n",
        main,
    );
    insta::assert_snapshot!(
        "a_tag_that_is_not_there",
        failure(&["build"], &dir, root.path(), &[])
    );
    app(
        &dir,
        "core = { git = \"../nowhere\", tag = \"v1.0.0\", dir = \"packages/core\" }\n",
        main,
    );
    insta::assert_snapshot!(
        "a_folder_that_is_not_there",
        failure(&["build"], &dir, root.path(), &[])
    );
    std::fs::create_dir_all(root.path().join("plain")).unwrap();
    app(
        &dir,
        "core = { git = \"../plain\", tag = \"v1.0.0\", dir = \"packages/core\" }\n",
        main,
    );
    insta::assert_snapshot!(
        "a_folder_that_is_not_a_repository",
        failure(&["build"], &dir, root.path(), &[])
    );

    // A commit of `hex.lock` that the repository does not have.
    app(
        &dir,
        "core = { git = \"../mono\", branch = \"main\", dir = \"packages/core\" }\n",
        main,
    );
    success(&["fetch"], &dir, root.path());
    let lock = std::fs::read_to_string(dir.join("hex.lock")).unwrap();
    write(
        &dir.join("hex.lock"),
        &lock.replace(&first, &"1".repeat(40)),
    );
    success(&["cache", "clean"], &dir, root.path());
    insta::assert_snapshot!(
        "a_commit_of_the_lock_that_is_not_in_the_repository",
        failure(&["fetch"], &dir, root.path(), &[])
    );
}

#[test]
fn one_package_at_two_commits_is_an_error() {
    runtime();
    let root = TempDir::new("two-commits");
    let lib = root.path().join("lib");
    init(&lib);
    greeter(&lib, "one");
    let first = commit(&lib, "one");
    git(&lib, &["tag", "v1.0.0"]);
    greeter(&lib, "two");
    let second = commit(&lib, "two");
    git(&lib, &["tag", "v2.0.0"]);
    let side = root.path().join("side");
    write(
        &side.join("hex.toml"),
        &package(
            "side",
            "\n[dependencies]\ngreeter = { git = \"../lib\", tag = \"v2.0.0\" }\n",
        ),
    );
    write(&side.join("src/s.hex"), "pub let s = 1\n");
    let dir = root.path().join("app");
    app(
        &dir,
        "greeter = { git = \"../lib\", tag = \"v1.0.0\" }\nside = { path = \"../side\" }\n",
        "Greeter.Hi.hi()",
    );
    let stderr = failure(
        &["build"],
        &dir,
        root.path(),
        &[("first", &first), ("second", &second)],
    );
    insta::assert_snapshot!("one_package_at_two_commits", stderr);
    // The same commit under two refs is one package.
    git(&lib, &["tag", "v1.0.1", &first]);
    write(
        &side.join("hex.toml"),
        &package(
            "side",
            "\n[dependencies]\ngreeter = { git = \"../lib\", tag = \"v1.0.1\" }\n",
        ),
    );
    assert_eq!(built(&dir, root.path()), "one\n");
}

#[test]
fn a_package_with_a_git_dependency_is_not_published() {
    let root = TempDir::new("publish");
    let dir = root.path().join("app");
    app(
        &dir,
        "greeter = { git = \"../lib\", tag = \"v1.0.0\" }\n",
        "1",
    );
    let out = Command::new(env!("CARGO_BIN_EXE_hex"))
        .args(["publish", "--registry"])
        .arg(root.path().join("reg"))
        .current_dir(&dir)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    insta::assert_snapshot!(
        "publish_refuses_a_git_dependency",
        redact(&String::from_utf8_lossy(&out.stderr), root.path(), &[])
    );
}

fn hex_ffi() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../hex-ffi")
        .canonicalize()
        .unwrap()
}

#[test]
fn a_native_package_from_git_is_built_from_source() {
    runtime();
    let root = TempDir::new("native");
    let lib = root.path().join("lib");
    init(&lib);
    write(
        &lib.join("hex.toml"),
        &package("pinger", "\n[native]\ncrate = \"native\"\n"),
    );
    write(&lib.join("src/keep.hex"), "pub let keep = 1\n");
    write(
        &lib.join("native/Cargo.toml"),
        &format!(
            "[package]\nname = \"pinger\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n\
             [dependencies]\nhex-ffi = {{ path = \"{}\" }}\n",
            hex_ffi().display()
        ),
    );
    write(
        &lib.join("native/src/lib.rs"),
        "use hex_ffi::export;\n\n#[export]\npub fn ping() -> String { String::from(\"pong\") }\n",
    );
    commit(&lib, "native");
    git(&lib, &["tag", "v1.0.0"]);
    let dir = root.path().join("app");
    app(
        &dir,
        "pinger = { git = \"../lib\", tag = \"v1.0.0\" }\n",
        "Pinger.Native.ping()",
    );
    write(
        &dir.join("src/tables.hex"),
        "@deriving(Query.Table)\n@name(\"notes\")\n\
         pub type note = {@primary id: int, text: string}\n\
         pub let schema = Sqlite.schema(\"main\", [notes])\n\
         pub let ping = () => Pinger.Native.ping()\n",
    );
    let hex = |dir: &Path, args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_hex"))
            .args(args)
            .current_dir(dir)
            .env("HEX_CACHE", root.path().join("cache"))
            .env_remove("CARGO_TARGET_DIR")
            .output()
            .unwrap()
    };
    let build = |dir: &Path| hex(dir, &["build"]);
    // `hex db` and `hex doc` before the first build: they write the
    // bindings of the package themselves, and build no crate.
    for args in [&["doc"][..], &["db", "generate"]] {
        let out = hex(&dir, args);
        assert!(
            out.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    assert!(dir.join("migrations/main/0001_init.sql").is_file());
    let out = build(&dir);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let ran = Command::new(dir.join("app")).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "pong\n");
    // What the build wrote in the cache is not a change: a second build
    // passes the check of the files.
    let again = build(&dir);
    assert!(
        again.status.success(),
        "{}",
        String::from_utf8_lossy(&again.stderr)
    );
}

fn manifest_of(dir: &Path) -> String {
    std::fs::read_to_string(dir.join("hex.toml")).unwrap()
}

/// An app with no dependencies yet.
fn empty_app(dir: &Path) {
    write(&dir.join("hex.toml"), &package("app", ""));
    write(
        &dir.join("src/main.hex"),
        "pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
         Console.log(Greeter.Hi.hi())\n  Ok()\n}\n",
    );
}

#[test]
fn hex_add_writes_the_line_of_a_repository() {
    runtime();
    let root = TempDir::new("add");
    let lib = root.path().join("lib");
    init(&lib);
    greeter(&lib, "two");
    let second = commit(&lib, "two");
    git(&lib, &["tag", "v1.2.0"]);
    greeter(&lib, "ten");
    let tenth = commit(&lib, "ten");
    git(&lib, &["tag", "v1.10.0"]);
    git(&lib, &["tag", "v1.11.0-rc1"]);
    git(&lib, &["checkout", "-q", "-b", "dev"]);
    greeter(&lib, "dev");
    commit(&lib, "dev");
    git(&lib, &["checkout", "-q", "main"]);

    // A tag, a branch, and the highest tag like `v1.2.3` when none is given.
    let tag = root.path().join("tag");
    empty_app(&tag);
    success(
        &["add", "--git", "../lib", "--tag", "v1.2.0"],
        &tag,
        root.path(),
    );
    assert!(
        manifest_of(&tag)
            .ends_with("[dependencies]\ngreeter = { git = \"../lib\", tag = \"v1.2.0\" }\n"),
        "{}",
        manifest_of(&tag)
    );
    assert_eq!(built(&tag, root.path()), "two\n");
    let lock = std::fs::read_to_string(tag.join("hex.lock")).unwrap();
    assert!(lock.contains(&format!("commit = \"{second}\"")), "{lock}");

    let highest = root.path().join("highest");
    empty_app(&highest);
    success(&["add", "--git", "../lib"], &highest, root.path());
    assert!(
        manifest_of(&highest).contains("tag = \"v1.10.0\""),
        "{}",
        manifest_of(&highest)
    );
    assert_eq!(built(&highest, root.path()), "ten\n");
    let lock = std::fs::read_to_string(highest.join("hex.lock")).unwrap();
    assert!(lock.contains(&format!("commit = \"{tenth}\"")), "{lock}");

    let branch = root.path().join("branch");
    empty_app(&branch);
    success(
        &[
            "add", "--git", "../lib", "--branch", "dev", "--as", "Greeter",
        ],
        &branch,
        root.path(),
    );
    assert!(
        manifest_of(&branch)
            .ends_with("greeter = { git = \"../lib\", branch = \"dev\", as = \"Greeter\" }\n"),
        "{}",
        manifest_of(&branch)
    );
    assert_eq!(built(&branch, root.path()), "dev\n");

    // `--rev`, and a package in a folder of a repository.
    let rev = root.path().join("rev");
    empty_app(&rev);
    success(
        &["add", "--git", "../lib", "--rev", &second],
        &rev,
        root.path(),
    );
    assert!(manifest_of(&rev).contains(&format!("rev = \"{second}\"")));
    assert_eq!(built(&rev, root.path()), "two\n");
    let repo = root.path().join("mono");
    mono(&repo);
    git(&repo, &["tag", "v1.0.0"]);
    let folder = root.path().join("folder");
    empty_app(&folder);
    success(
        &["add", "--git", "../mono", "--dir", "packages/core"],
        &folder,
        root.path(),
    );
    assert!(
        manifest_of(&folder)
            .ends_with("core = { git = \"../mono\", tag = \"v1.0.0\", dir = \"packages/core\" }\n"),
        "{}",
        manifest_of(&folder)
    );
}

#[test]
fn hex_add_to_a_repository_it_cannot_use_changes_nothing() {
    runtime();
    let root = TempDir::new("add-errors");
    let lib = root.path().join("lib");
    init(&lib);
    greeter(&lib, "one");
    commit(&lib, "one");
    git(&lib, &["tag", "release-one"]);
    let dir = root.path().join("app");
    empty_app(&dir);
    let before = manifest_of(&dir);
    let stderr = failure(&["add", "--git", "../lib"], &dir, root.path(), &[]);
    insta::assert_snapshot!("hex_add_to_a_repository_without_a_semver_tag", stderr);
    let stderr = failure(
        &["add", "--git", "../lib", "--tag", "v2"],
        &dir,
        root.path(),
        &[],
    );
    insta::assert_snapshot!("hex_add_a_tag_that_is_not_there", stderr);
    let stderr = failure(
        &[
            "add", "--git", "../lib", "--branch", "main", "--dir", "nope",
        ],
        &dir,
        root.path(),
        &[],
    );
    insta::assert_snapshot!("hex_add_a_dir_without_a_manifest", stderr);
    assert_eq!(manifest_of(&dir), before);
    assert!(!dir.join("hex.lock").exists());
    // A package that is already a dependency.
    success(
        &["add", "--git", "../lib", "--branch", "main"],
        &dir,
        root.path(),
    );
    let once = manifest_of(&dir);
    let stderr = failure(
        &["add", "--git", "../lib", "--branch", "main"],
        &dir,
        root.path(),
        &[],
    );
    insta::assert_snapshot!("hex_add_a_git_package_twice", stderr);
    assert_eq!(manifest_of(&dir), once);
    // The options.
    for (args, name) in [
        (
            vec!["add", "--git", "../lib", "--tag", "a", "--branch", "b"],
            "two_refs",
        ),
        (vec!["add", "--git", "../lib", "--tag"], "no_value"),
        (
            vec!["add", "github.com/ana/x", "--tag", "v1"],
            "tag_with_the_short_form",
        ),
        (vec!["add", "greet", "--dir", "x"], "dir_without_git"),
    ] {
        let out = run(&args, &dir, root.path());
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        insta::assert_snapshot!(
            format!("hex_add_usage_{name}"),
            redact(&String::from_utf8_lossy(&out.stderr), root.path(), &[])
        );
    }
}

#[test]
fn a_branch_moves_only_with_hex_update() {
    runtime();
    let root = TempDir::new("update");
    let lib = root.path().join("lib");
    init(&lib);
    greeter(&lib, "one");
    let first = commit(&lib, "one");
    git(&lib, &["tag", "v1.0.0"]);
    git(&lib, &["checkout", "-q", "-b", "dev"]);
    let dir = root.path().join("app");
    app(
        &dir,
        "greeter = { git = \"../lib\", branch = \"dev\" }\n",
        "Greeter.Hi.hi()",
    );
    assert_eq!(built(&dir, root.path()), "one\n");
    let lock = std::fs::read_to_string(dir.join("hex.lock")).unwrap();

    // A new commit on the branch is not used by a build, nor by `fetch`.
    greeter(&lib, "two");
    let second = commit(&lib, "two");
    assert_eq!(built(&dir, root.path()), "one\n");
    success(&["fetch", "--locked"], &dir, root.path());
    assert_eq!(std::fs::read_to_string(dir.join("hex.lock")).unwrap(), lock);
    // Not even when the cache is gone: the lock decides.
    success(&["cache", "clean"], &dir, root.path());
    assert_eq!(built(&dir, root.path()), "one\n");

    let said = success(&["update"], &dir, root.path());
    assert_eq!(
        redact(
            &said,
            root.path(),
            &[("first", &first), ("second", &second)]
        ),
        "updated greeter <first> -> <second>\n"
    );
    assert_eq!(built(&dir, root.path()), "two\n");
    let lock = std::fs::read_to_string(dir.join("hex.lock")).unwrap();
    assert!(lock.contains(&format!("commit = \"{second}\"")), "{lock}");
    assert_eq!(
        success(&["update"], &dir, root.path()),
        "all branches are up to date\n"
    );
    assert_eq!(std::fs::read_to_string(dir.join("hex.lock")).unwrap(), lock);

    // A tag does not move, and a package with no branch has nothing to update.
    let tags = root.path().join("tags");
    app(
        &tags,
        "greeter = { git = \"../lib\", tag = \"v1.0.0\" }\n",
        "Greeter.Hi.hi()",
    );
    assert_eq!(built(&tags, root.path()), "one\n");
    assert_eq!(
        success(&["update"], &tags, root.path()),
        "no branch dependencies to update\n"
    );
    let out = run(&["update", "greeter"], &tags, root.path());
    assert_eq!(out.status.code(), Some(2));
}

#[test]
fn hex_update_covers_every_member_of_a_workspace() {
    runtime();
    let root = TempDir::new("update-workspace");
    let lib = root.path().join("lib");
    init(&lib);
    greeter(&lib, "one");
    let first = commit(&lib, "one");
    let ws = root.path().join("ws");
    write(
        &ws.join("hex.toml"),
        "[workspace]\nmembers = [\"a\", \"b\"]\n",
    );
    for name in ["a", "b"] {
        app(
            &ws.join(name),
            "greeter = { git = \"../../lib\", branch = \"main\" }\n",
            "Greeter.Hi.hi()",
        );
        write(
            &ws.join(name).join("hex.toml"),
            &package(
                name,
                "\n[dependencies]\ngreeter = { git = \"../../lib\", branch = \"main\" }\n",
            ),
        );
    }
    success(&["fetch"], &ws, root.path());
    greeter(&lib, "two");
    let second = commit(&lib, "two");
    let said = success(&["update"], &ws.join("b"), root.path());
    assert_eq!(
        redact(
            &said,
            root.path(),
            &[("first", &first), ("second", &second)]
        ),
        "updated greeter <first> -> <second>\n"
    );
    let lock = std::fs::read_to_string(ws.join("hex.lock")).unwrap();
    assert_eq!(lock.matches("[[git]]").count(), 1, "{lock}");
    assert!(lock.contains(&format!("commit = \"{second}\"")), "{lock}");
}

#[test]
fn an_editor_reads_git_packages_from_the_cache_only() {
    runtime();
    let root = TempDir::new("editor");
    let lib = root.path().join("lib");
    init(&lib);
    greeter(&lib, "one");
    commit(&lib, "one");
    git(&lib, &["tag", "v1.0.0"]);
    let dir = root.path().join("app");
    app(
        &dir,
        "greeter = { git = \"../lib\", tag = \"v1.0.0\" }\n",
        "Greeter.Hi.hi()",
    );
    let editor = |dir: &Path| {
        let text = std::fs::read_to_string(dir.join("hex.toml")).unwrap();
        let file = hex_syntax::SourceFile::new("hex.toml", text);
        let parsed = hex_types::manifest::parse(file.text()).unwrap();
        hex_types::manifest::mounts(dir, &file, &parsed, true)
    };
    // The only test that reads the cache from this process.
    std::env::set_var("HEX_CACHE", root.path().join("cache"));
    // Nothing is chosen or downloaded for an editor.
    let Err(files) = editor(&dir) else {
        panic!("a line that is not in hex.lock");
    };
    assert!(files[0].diagnostics[0].message.contains("not downloaded"));
    assert!(!dir.join("hex.lock").exists());
    assert!(!root.path().join("cache").exists());
    success(&["fetch"], &dir, root.path());
    let mounts = editor(&dir).unwrap_or_else(|_| panic!("a package that is in the cache"));
    assert_eq!(mounts.deps.len(), 1);
    assert!(mounts.deps[0].src.ends_with("src"));
    success(&["cache", "clean"], &dir, root.path());
    let Err(files) = editor(&dir) else {
        panic!("a cache that was cleaned");
    };
    assert!(
        files[0].diagnostics[0].message.contains("not downloaded"),
        "{:?}",
        files[0].diagnostics[0].message
    );
}
