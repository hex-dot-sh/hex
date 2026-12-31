//! Packages from git (T190, D111, D139, D317).
//!
//! A dependency `{ git, tag | rev | branch, dir }` names one commit of a
//! repository: a URL, or a folder on this machine. The commit is chosen
//! once, when `hex.lock` has no entry for the line, and is recorded with
//! the sha256 of its contents; after that the lock decides, so a `branch`
//! moves only with `hex update`.
//!
//! A commit is downloaded once for the whole repository into
//! `<cache>/git/<host>/<path>/@<sha>` (`git/local/@<sha>` for a folder):
//! with `curl` from the archive of GitHub, GitLab or Codeberg, and with
//! the `git` command from anywhere else, for a private repository, and for
//! a folder. `git` and `curl` run as processes; hex keeps no credentials.
//! The checksum is the sha256 of the list of files and their sha256
//! (`.hex-files`), not of an archive, which a host may compress otherwise
//! from one day to the next.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;

use crate::registry::{cache_dir, check_repo_tree, curl, digest, write_tree_files};

/// What picks the commit of a git dependency.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RefKind {
    Tag,
    Rev,
    Branch,
}

impl RefKind {
    pub fn word(self) -> &'static str {
        match self {
            RefKind::Tag => "tag",
            RefKind::Rev => "rev",
            RefKind::Branch => "branch",
        }
    }

    pub fn parse(word: &str) -> Option<RefKind> {
        match word {
            "tag" => Some(RefKind::Tag),
            "rev" => Some(RefKind::Rev),
            "branch" => Some(RefKind::Branch),
            _ => None,
        }
    }
}

/// What a dependency line is in `hex.lock` and in a program: where it
/// reads from, which folder of it, and how the commit is chosen.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GitKey {
    pub identity: String,
    pub dir: Option<String>,
    pub kind: RefKind,
    pub reference: String,
}

/// One `[[git]]` of `hex.lock` (D317 (b)).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GitLocked {
    /// The package name.
    pub name: String,
    /// The URL as written, or the folder relative to `hex.lock`.
    pub git: String,
    pub dir: Option<String>,
    pub kind: RefKind,
    pub reference: String,
    pub commit: String,
    pub checksum: String,
}

/// Something that went wrong, as the pieces of a diagnostic.
#[derive(Debug)]
pub struct Problem {
    pub message: String,
    pub label: Option<String>,
    pub help: String,
    pub kind: ProblemKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProblemKind {
    /// The commit could not be had: no `git`, no network, no such commit.
    Reach,
    /// The repository does not have the commit.
    Absent,
    /// What was had is not what `hex.lock` recorded, or was changed.
    Content,
    /// A request that cannot be answered: no such tag, not a repository.
    Request,
}

impl Problem {
    fn new(kind: ProblemKind, message: impl Into<String>, help: impl Into<String>) -> Problem {
        Problem {
            message: message.into(),
            label: None,
            help: help.into(),
            kind,
        }
    }

    fn label(mut self, label: impl Into<String>) -> Problem {
        self.label = Some(label.into());
        self
    }
}

/// The remote part of a `git` URL, as far as the cache and the archive
/// of a host need it.
#[derive(Clone, Debug)]
pub struct Remote {
    pub scheme: String,
    /// Lower case, without user and port.
    pub host: String,
    /// Without `.git` and without a `/` at either end.
    pub path: String,
}

/// Where a git dependency reads from.
#[derive(Clone, Debug)]
pub struct Source {
    /// The text of `git = "..."`.
    pub written: String,
    /// Equal for the lines that name the same repository.
    pub identity: String,
    /// A repository on this machine (a folder, or `file://`).
    pub folder: Option<PathBuf>,
    pub remote: Option<Remote>,
}

/// Whether `written`, the text of `git = "..."`, is a folder: it is no
/// URL, and no `user@host:path`.
pub fn is_folder(written: &str) -> bool {
    !written.contains("://") && scp_like(written).is_none()
}

/// `user@host:path` or `host:path`: the host has no `/`.
fn scp_like(written: &str) -> Option<(&str, &str)> {
    if written.contains("://") {
        return None;
    }
    let (left, path) = written.split_once(':')?;
    if left.is_empty() || left.contains('/') || left.len() == 1 || path.is_empty() {
        return None;
    }
    let host = left.rsplit_once('@').map_or(left, |(_, host)| host);
    (!host.is_empty()).then_some((host, path))
}

/// Whether `text` could be the text of `git = "..."`, without looking at
/// the disk; otherwise why not.
pub fn check_written(written: &str) -> Result<(), String> {
    if written.is_empty() {
        return Err("`git` must not be empty".to_string());
    }
    if written.starts_with('-') {
        return Err(format!("`{written}` is not a URL or a folder"));
    }
    if let Some((scheme, _)) = written.split_once("://") {
        if !["https", "http", "ssh", "git", "file"].contains(&scheme) {
            return Err(format!(
                "`{scheme}://` is not a git URL; use `https://`, `ssh://` or `file://`"
            ));
        }
    }
    Ok(())
}

impl Source {
    /// The source `written` names, in the `hex.toml` that is in `base`.
    /// A folder is read from the disk only to make its path whole.
    pub fn new(written: &str, base: &Path) -> Result<Source, String> {
        check_written(written)?;
        if let Some(rest) = written.strip_prefix("file://") {
            if !rest.starts_with('/') {
                return Err(format!(
                    "`{written}` has no absolute path; write `file:///path/to/repo`"
                ));
            }
            return Ok(Source::local(written, Path::new(rest), base));
        }
        if let Some((scheme, rest)) = written.split_once("://") {
            let (authority, path) = rest.split_once('/').unwrap_or((rest, ""));
            let host = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
            let host = match host.rsplit_once(':') {
                Some((name, port)) if port.chars().all(|c| c.is_ascii_digit()) => name,
                _ => host,
            };
            return Source::remote(written, scheme, host, path);
        }
        if let Some((host, path)) = scp_like(written) {
            return Source::remote(written, "ssh", host, path);
        }
        Ok(Source::local(written, Path::new(written), base))
    }

    fn local(written: &str, path: &Path, base: &Path) -> Source {
        let whole = if path.is_absolute() {
            path.to_path_buf()
        } else {
            base.join(path)
        };
        let whole = whole.canonicalize().unwrap_or_else(|_| clean(&whole));
        Source {
            written: written.to_string(),
            identity: format!("dir:{}", whole.display()),
            folder: Some(whole),
            remote: None,
        }
    }

    fn remote(written: &str, scheme: &str, host: &str, path: &str) -> Result<Source, String> {
        let host = host.to_ascii_lowercase();
        let path = path.trim_matches('/');
        let path = path.strip_suffix(".git").unwrap_or(path).trim_matches('/');
        if host.is_empty() || path.is_empty() {
            return Err(format!(
                "`{written}` is not a repository: it needs a host and a path, as in \
                 `https://github.com/ana/hex-slugify`"
            ));
        }
        if path.contains(['?', '#']) {
            return Err(format!(
                "`{written}` has a `?` or `#`, which a repository URL has not"
            ));
        }
        Ok(Source {
            written: written.to_string(),
            identity: format!("url:{host}/{path}"),
            folder: None,
            remote: Some(Remote {
                scheme: scheme.to_string(),
                host,
                path: path.to_string(),
            }),
        })
    }

    /// `git/<host>/<path>` for a URL and `git/local` for a folder, under
    /// the cache; the commits are `@<sha>` inside it (D317 (f)).
    fn cache_rel(&self) -> Result<PathBuf, String> {
        let Some(remote) = &self.remote else {
            return Ok(PathBuf::from("git").join("local"));
        };
        let good = |segment: &str, extra: &[char]| {
            !segment.is_empty()
                && segment != "."
                && segment != ".."
                && segment
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || extra.contains(&c))
        };
        if !good(&remote.host, &['.', '-']) {
            return Err(format!("`{}` is not a host name", remote.host));
        }
        let mut rel = PathBuf::from("git").join(&remote.host);
        for segment in remote.path.split('/') {
            if !good(segment, &['.', '-', '_']) {
                return Err(format!(
                    "`{}` has the part `{segment}`, which the cache cannot store: a part has \
                     only letters, digits, `.`, `-` and `_`",
                    self.written
                ));
            }
            rel.push(segment);
        }
        Ok(rel)
    }

    /// The archive of `sha` that the host serves, for GitHub, GitLab and
    /// Codeberg over `https`.
    pub fn archive_url(&self, sha: &str) -> Option<String> {
        let remote = self.remote.as_ref()?;
        if remote.scheme != "https" {
            return None;
        }
        let path = &remote.path;
        match remote.host.as_str() {
            "github.com" | "codeberg.org" if path.split('/').count() == 2 => Some(format!(
                "https://{}/{path}/archive/{sha}.tar.gz",
                remote.host
            )),
            "gitlab.com" if path.split('/').count() >= 2 => {
                let name = path.rsplit('/').next().unwrap_or(path);
                Some(format!(
                    "https://gitlab.com/{path}/-/archive/{sha}/{name}-{sha}.tar.gz"
                ))
            }
            _ => None,
        }
    }

    /// What names the source in a message: the text as written.
    pub fn display(&self) -> &str {
        &self.written
    }

    pub fn key(&self, dir: Option<&str>, kind: RefKind, reference: &str) -> GitKey {
        GitKey {
            identity: self.identity.clone(),
            dir: dir.map(str::to_string),
            kind,
            reference: reference.to_string(),
        }
    }

    /// What `hex.lock` writes for `git` for this source, in the lock that
    /// is in `lock_dir`: a folder is relative to it.
    pub fn lock_text(&self, lock_dir: &Path) -> String {
        match (&self.folder, self.written.strip_prefix("file://")) {
            (Some(folder), None) => relative_to(lock_dir, folder),
            _ => self.written.clone(),
        }
    }
}

/// `path` without `.` and with `..` taken out where it can be, for a path
/// that is not on the disk.
pub fn clean(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                if !out.pop() {
                    out.push("..");
                }
            }
            other => out.push(other),
        }
    }
    out
}

/// `target` as a path from `from`, both whole and clean: `../fiber`.
pub fn relative_to(from: &Path, target: &Path) -> String {
    let from: Vec<_> = from.components().collect();
    let to: Vec<_> = target.components().collect();
    let common = from.iter().zip(&to).take_while(|(a, b)| a == b).count();
    let mut parts: Vec<String> = Vec::new();
    for _ in common..from.len() {
        parts.push("..".to_string());
    }
    for part in &to[common..] {
        parts.push(part.as_os_str().to_string_lossy().into_owned());
    }
    if parts.is_empty() {
        ".".to_string()
    } else {
        parts.join("/")
    }
}

/// `dir` as a folder inside the repository: relative, without `..`, and
/// without `./` or a last `/`.
pub fn normalize_dir(text: &str) -> Result<String, String> {
    let dir = text.trim_start_matches("./").trim_end_matches('/');
    if dir.is_empty() {
        return Err("`dir` must name a folder of the repository".to_string());
    }
    if dir.starts_with('/') || dir.contains('\\') {
        return Err(format!(
            "`{text}` is not relative to the root of the repository"
        ));
    }
    if dir
        .split('/')
        .any(|part| part == ".." || part == "." || part.is_empty())
    {
        return Err(format!("`{text}` goes out of the repository"));
    }
    Ok(dir.to_string())
}

pub fn is_sha(text: &str) -> bool {
    text.len() == 40 && text.chars().all(|c| c.is_ascii_hexdigit())
}

pub fn short(sha: &str) -> &str {
    &sha[..sha.len().min(7)]
}

fn git_command() -> Command {
    let mut command = Command::new("git");
    command
        .env("GIT_TERMINAL_PROMPT", "0")
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .stdin(Stdio::null());
    command
}

fn run_git(command: &mut Command) -> Result<std::process::Output, Problem> {
    command.output().map_err(|e| {
        Problem::new(
            ProblemKind::Reach,
            format!("cannot run `git`: {e}"),
            "install git: hex reads a commit of a folder, and of a repository that is not on \
             GitHub, GitLab or Codeberg, with it",
        )
    })
}

fn stderr_of(output: &std::process::Output) -> String {
    let text = String::from_utf8_lossy(&output.stderr);
    let text = text.trim();
    if text.is_empty() {
        format!("exit status {}", output.status)
    } else {
        text.to_string()
    }
}

/// Every ref of the repository `source` and the commit it names, tags
/// with their peeled `^{}` line (`git ls-remote`).
pub fn list_refs(source: &Source) -> Result<Vec<(String, String)>, Problem> {
    let target = match &source.folder {
        Some(folder) => {
            if !folder.is_dir() {
                return Err(Problem::new(
                    ProblemKind::Request,
                    format!("cannot find `{}`", source.written),
                    "`git` is a repository on this machine or a URL; a folder is relative to \
                     this `hex.toml`",
                ));
            }
            let probe = run_git(
                git_command()
                    .arg("-C")
                    .arg(folder)
                    .args(["rev-parse", "--git-dir"]),
            )?;
            if !probe.status.success() {
                return Err(Problem::new(
                    ProblemKind::Request,
                    format!("`{}` is not a git repository", source.written),
                    "`git` reads commits; to read the folder as it is, with changes that are \
                     not committed, write `path` instead",
                ));
            }
            folder.display().to_string()
        }
        None => source.written.clone(),
    };
    let output = run_git(
        git_command()
            .args(["ls-remote", "--quiet", "--"])
            .arg(&target),
    )?;
    if !output.status.success() {
        return Err(Problem::new(
            ProblemKind::Reach,
            format!("cannot read the refs of `{}`", source.written),
            format!(
                "git said: {}\n  check the URL, and that `git` can sign in to it when it is private",
                stderr_of(&output)
            ),
        ));
    }
    let text = String::from_utf8_lossy(&output.stdout);
    Ok(text
        .lines()
        .filter_map(|line| line.split_once('\t'))
        .filter(|(sha, _)| is_sha(sha))
        .map(|(sha, name)| (name.to_string(), sha.to_string()))
        .collect())
}

/// The commit that `reference` names now (D317 (d)). `rev` is as written.
pub fn resolve(source: &Source, kind: RefKind, reference: &str) -> Result<String, Problem> {
    if kind == RefKind::Rev {
        return Ok(reference.to_string());
    }
    let refs = list_refs(source)?;
    let prefix = if kind == RefKind::Tag {
        "refs/tags/"
    } else {
        "refs/heads/"
    };
    let wanted = format!("{prefix}{reference}");
    let peeled = format!("{wanted}^{{}}");
    let found = refs
        .iter()
        .find(|(name, _)| *name == peeled)
        .or_else(|| refs.iter().find(|(name, _)| *name == wanted));
    if let Some((_, sha)) = found {
        return Ok(sha.clone());
    }
    let mut have: Vec<&str> = refs
        .iter()
        .filter_map(|(name, _)| name.strip_prefix(prefix))
        .filter(|name| !name.ends_with("^{}"))
        .collect();
    have.sort_unstable();
    have.dedup();
    let help = if have.is_empty() {
        format!("`{}` has no {}s", source.written, kind.word())
    } else {
        let shown: Vec<&str> = have.iter().rev().take(8).copied().collect();
        format!("it has {}", shown.join(", "))
    };
    Err(Problem::new(
        ProblemKind::Request,
        format!("`{}` has no {} `{reference}`", source.written, kind.word()),
        help,
    ))
}

/// What `text` names in the repository: a tag, then a branch, then the full
/// sha of a commit (D139 c); the kind, and the commit.
pub fn lookup(source: &Source, text: &str) -> Result<(RefKind, String), Problem> {
    let refs = list_refs(source)?;
    for (kind, prefix) in [
        (RefKind::Tag, "refs/tags/"),
        (RefKind::Branch, "refs/heads/"),
    ] {
        if refs
            .iter()
            .any(|(name, _)| name.strip_prefix(prefix) == Some(text))
        {
            return Ok((kind, resolve(source, kind, text)?));
        }
    }
    if is_sha(text) {
        return Ok((RefKind::Rev, text.to_string()));
    }
    Err(Problem::new(
        ProblemKind::Request,
        format!(
            "`{}` has no tag or branch `{text}`, and `{text}` is not a commit",
            source.written
        ),
        "write `@<tag>`, `--branch <name>`, or `--rev <sha>` with the full sha of a commit",
    ))
}

/// The name of the package in `dir` (the root when `None`) of the
/// repository extracted in `root`, from its `hex.toml`.
pub fn package_name(root: &Path, dir: Option<&str>, source: &Source) -> Result<String, Problem> {
    let folder = match dir {
        Some(dir) => root.join(dir),
        None => root.to_path_buf(),
    };
    let path = folder.join("hex.toml");
    let Ok(text) = std::fs::read_to_string(&path) else {
        let others = packages_in(root);
        let where_ = match dir {
            Some(dir) => format!("`{dir}` of `{}`", source.written),
            None => format!("the root of `{}`", source.written),
        };
        let help = if others.is_empty() {
            "this repository has no package: no folder of it has a `hex.toml`".to_string()
        } else {
            format!(
                "these folders of the repository have a `hex.toml`: {}; name one with `--dir`",
                others
                    .iter()
                    .map(|d| if d == "." {
                        "the root".to_string()
                    } else {
                        format!("`{d}`")
                    })
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        };
        return Err(Problem::new(
            ProblemKind::Request,
            format!("no `hex.toml` in {where_}"),
            help,
        ));
    };
    let parsed =
        crate::manifest::parse_dependency(text.trim_start_matches('\u{feff}')).map_err(|d| {
            Problem::new(
                ProblemKind::Request,
                format!(
                    "the `hex.toml` of that package has a mistake: {}",
                    d.first().map_or("", |d| d.message.as_str())
                ),
                "the package has to be fixed by its author",
            )
        })?;
    if parsed.name.is_empty() {
        return Err(Problem::new(
            ProblemKind::Request,
            "that `hex.toml` has no `[package]`",
            "name a folder that is a package with `--dir`",
        ));
    }
    Ok(parsed.name)
}

/// The tag of `source` with the highest `x.y.z` or `vx.y.z`, and its
/// commit; `None` when there is none (D139 c). A tag with a pre-release
/// part is not one.
pub fn highest_semver_tag(source: &Source) -> Result<Option<(String, String)>, Problem> {
    let refs = list_refs(source)?;
    let mut best: Option<((u64, u64, u64), String, String)> = None;
    for (name, sha) in &refs {
        let Some(tag) = name.strip_prefix("refs/tags/") else {
            continue;
        };
        let tag = tag.strip_suffix("^{}").unwrap_or(tag);
        let Some(version) = semver(tag) else {
            continue;
        };
        let peeled = refs
            .iter()
            .find(|(n, _)| *n == format!("refs/tags/{tag}^{{}}"))
            .map_or(sha.clone(), |(_, sha)| sha.clone());
        if best.as_ref().is_none_or(|(v, _, _)| version > *v) {
            best = Some((version, tag.to_string(), peeled));
        }
    }
    Ok(best.map(|(_, tag, sha)| (tag, sha)))
}

fn semver(tag: &str) -> Option<(u64, u64, u64)> {
    let tag = tag.strip_prefix('v').unwrap_or(tag);
    let mut parts = tag.split('.');
    let mut next = || {
        let part = parts.next()?;
        (!part.is_empty() && part.chars().all(|c| c.is_ascii_digit()))
            .then(|| part.parse::<u64>().ok())
            .flatten()
    };
    let version = (next()?, next()?, next()?);
    parts.next().is_none().then_some(version)
}

/// What the commit holds, as the cache has it.
#[derive(Debug)]
pub struct Fetched {
    /// The extracted repository, `<cache>/git/.../@<sha>`.
    pub root: PathBuf,
    /// The sha256 that `hex.lock` records.
    pub checksum: String,
}

static DOWNLOADS: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());

/// The commits [`fetch`] wrote to the cache since the last call, as the
/// repository as written and the commit: what `hex fetch` reports (D317 (k)).
pub fn take_downloads() -> Vec<(String, String)> {
    std::mem::take(&mut *DOWNLOADS.lock().unwrap_or_else(|e| e.into_inner()))
}

fn entry_dir(source: &Source, commit: &str) -> Result<PathBuf, Problem> {
    let rel = source.cache_rel().map_err(|message| {
        Problem::new(
            ProblemKind::Request,
            message,
            "write the URL of the repository",
        )
    })?;
    let cache = cache_dir()
        .map_err(|d| Problem::new(ProblemKind::Reach, d.message, d.help.unwrap_or_default()))?;
    Ok(cache.join(rel).join(format!("@{commit}")))
}

/// Checks the extracted commit in `entry` as a package from the registry is
/// checked, and against `expected` when there is one; its checksum.
fn verify(
    entry: &Path,
    source: &Source,
    commit: &str,
    expected: Option<&str>,
) -> Result<String, Problem> {
    check_repo_tree(entry).map_err(|why| {
        Problem::new(
            ProblemKind::Content,
            format!(
                "cached `{}` {} was changed after it was downloaded",
                source.written,
                short(commit)
            ),
            format!(
                "the cache is never rewritten; remove `{}` to extract it again",
                entry.display()
            ),
        )
        .label(why)
    })?;
    let list = std::fs::read_to_string(entry.join(".hex-files")).map_err(|e| {
        Problem::new(
            ProblemKind::Content,
            format!("cannot read `.hex-files` of `{}`: {e}", entry.display()),
            "remove that folder to extract it again",
        )
    })?;
    let found = digest(list.as_bytes());
    if let Some(expected) = expected {
        if found != expected {
            return Err(mismatch(source, commit, &found, expected, true, entry));
        }
    }
    Ok(found)
}

fn mismatch(
    source: &Source,
    commit: &str,
    found: &str,
    expected: &str,
    cached: bool,
    entry: &Path,
) -> Problem {
    let (message, help) = if cached {
        (
            format!(
                "cached `{}` {} does not match the checksum in `hex.lock`",
                source.written,
                short(commit)
            ),
            format!(
                "the cache is never rewritten; remove `{}` to fetch it again",
                entry.display()
            ),
        )
    } else {
        (
            format!(
                "checksum of `{}` {} does not match `hex.lock`",
                source.written,
                short(commit)
            ),
            "the files of that commit are not those that were locked: the host changed the \
             archive, or the repository was rewritten; nothing was stored"
                .to_string(),
        )
    };
    Problem::new(ProblemKind::Content, message, help)
        .label(format!("sha256 is `{found}`, `hex.lock` has `{expected}`"))
}

/// The commit `commit` of `source` in the cache, downloaded if it is not
/// there, and checked against `expected`, the sha256 from `hex.lock`.
pub fn fetch(source: &Source, commit: &str, expected: Option<&str>) -> Result<Fetched, Problem> {
    if !is_sha(commit) {
        return Err(Problem::new(
            ProblemKind::Request,
            format!("`{commit}` is not a commit: it has 40 hexadecimal digits"),
            "`rev` is the full sha of a commit, as `git rev-parse` prints it",
        ));
    }
    let entry = entry_dir(source, commit)?;
    if entry.is_dir() {
        let checksum = verify(&entry, source, commit, expected)?;
        return Ok(Fetched {
            root: entry,
            checksum,
        });
    }
    let home = entry.parent().expect("the entry is in a folder");
    let cannot = |e: String| {
        Problem::new(
            ProblemKind::Reach,
            e,
            "set `HEX_CACHE` to a directory that can be written",
        )
    };
    std::fs::create_dir_all(home)
        .map_err(|e| cannot(format!("cannot create `{}`: {e}", home.display())))?;
    let pid = std::process::id();
    let partial = home.join(format!("@{commit}.{pid}"));
    let _ = std::fs::remove_dir_all(&partial);
    let tarball = home.join(format!("@{commit}.{pid}.tar"));
    let result = download(source, commit, &partial, &tarball).and_then(|()| {
        remove_links(&partial);
        let list = write_tree_files(&partial).map_err(|why| {
            Problem::new(
                ProblemKind::Content,
                format!(
                    "cannot read what `{}` {} holds: {why}",
                    source.written,
                    short(commit)
                ),
                "the commit has files that a build cannot read",
            )
        })?;
        let found = digest(list.as_bytes());
        match expected {
            Some(expected) if found != expected => {
                Err(mismatch(source, commit, &found, expected, false, &entry))
            }
            _ => Ok(found),
        }
    });
    let _ = std::fs::remove_file(&tarball);
    let checksum = match result {
        Ok(checksum) => checksum,
        Err(problem) => {
            let _ = std::fs::remove_dir_all(&partial);
            return Err(problem);
        }
    };
    if std::fs::rename(&partial, &entry).is_err() {
        // Another build stored it first.
        let _ = std::fs::remove_dir_all(&partial);
    } else {
        DOWNLOADS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push((source.written.clone(), commit.to_string()));
    }
    Ok(Fetched {
        root: entry,
        checksum,
    })
}

/// The commit if the cache holds it as `expected` says; for an editor and
/// for a build that must not use a network.
pub fn cached(source: &Source, commit: &str, expected: &str) -> Result<Fetched, Problem> {
    let missing = || {
        Problem::new(
            ProblemKind::Reach,
            format!(
                "`{}` {} is not downloaded yet",
                source.written,
                short(commit)
            ),
            "run `hex fetch` to download it",
        )
    };
    if !is_sha(commit) {
        return Err(missing());
    }
    let entry = entry_dir(source, commit)?;
    if !entry.is_dir() {
        return Err(missing());
    }
    let checksum = verify(&entry, source, commit, Some(expected))?;
    Ok(Fetched {
        root: entry,
        checksum,
    })
}

/// Whether the cache holds the commit with the checksum `hex.lock` says.
pub fn is_cached(source: &Source, commit: &str, checksum: &str) -> bool {
    cached(source, commit, checksum).is_ok()
}

/// Puts the files of `commit` into the folder `partial`.
fn download(source: &Source, commit: &str, partial: &Path, tarball: &Path) -> Result<(), Problem> {
    std::fs::create_dir_all(partial).map_err(|e| {
        Problem::new(
            ProblemKind::Reach,
            format!("cannot create `{}`: {e}", partial.display()),
            "set `HEX_CACHE` to a directory that can be written",
        )
    })?;
    if let Some(url) = source.archive_url(commit) {
        match from_archive(&url, partial, tarball) {
            Ok(()) => return Ok(()),
            Err(why) => {
                // A private repository answers 404 there: ask `git`, which
                // has the user's credentials.
                let _ = std::fs::remove_dir_all(partial);
                let _ = std::fs::create_dir_all(partial);
                return from_git(source, commit, partial, tarball).map_err(|mut problem| {
                    problem.help = format!("{}\n  the archive said: {why}", problem.help);
                    problem
                });
            }
        }
    }
    from_git(source, commit, partial, tarball)
}

fn from_archive(url: &str, partial: &Path, tarball: &Path) -> Result<(), String> {
    let bytes = curl(url)?;
    std::fs::write(tarball, bytes)
        .map_err(|e| format!("cannot write `{}`: {e}", tarball.display()))?;
    let status = Command::new("tar")
        .arg("-xzf")
        .arg(tarball)
        .arg("-C")
        .arg(partial)
        .arg("--strip-components=1")
        .status()
        .map_err(|e| format!("cannot run `tar`: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("tar exited with {status} on `{url}`"))
    }
}

fn from_git(source: &Source, commit: &str, partial: &Path, tarball: &Path) -> Result<(), Problem> {
    let not_there = |source: &Source| {
        let help = if source.folder.is_some() {
            "`hex.lock` was written on a machine that had that commit: fetch or commit it \
             there; or delete the `[[git]]` entry of `hex.lock` to choose a commit again"
        } else {
            "check `rev`, or that `hex.lock` belongs to this repository; delete its `[[git]]` \
             entry to choose a commit again"
        };
        Problem::new(
            ProblemKind::Absent,
            format!(
                "`{}` of `{}` is not in that repository",
                short(commit),
                source.written
            ),
            help,
        )
    };
    let repo: PathBuf = match &source.folder {
        Some(folder) => {
            if !folder.is_dir() {
                return Err(Problem::new(
                    ProblemKind::Reach,
                    format!("cannot find `{}`", source.written),
                    format!(
                        "`hex.lock` has commit {} of it; a folder is relative to `hex.lock` and must \
                         hold that commit",
                        short(commit)
                    ),
                ));
            }
            folder.clone()
        }
        None => {
            // A repository of its own for one fetch, which has no history.
            let bare = tarball.with_extension("git");
            let _ = std::fs::remove_dir_all(&bare);
            let made = run_git(git_command().args(["init", "--quiet", "--bare"]).arg(&bare))?;
            if !made.status.success() {
                return Err(Problem::new(
                    ProblemKind::Reach,
                    format!("cannot run `git init`: {}", stderr_of(&made)),
                    "install git, and check that the cache can be written",
                ));
            }
            let result = fetch_into(&bare, source, commit)
                .and_then(|()| archive(&bare, commit, tarball, partial, &not_there(source)));
            let _ = std::fs::remove_dir_all(&bare);
            return result;
        }
    };
    archive(&repo, commit, tarball, partial, &not_there(source))
}

/// Brings `commit` of the remote into the bare repository `bare`.
fn fetch_into(bare: &Path, source: &Source, commit: &str) -> Result<(), Problem> {
    let first = run_git(
        git_command()
            .arg("-C")
            .arg(bare)
            .args(["fetch", "--quiet", "--depth", "1", "--"])
            .arg(&source.written)
            .arg(commit),
    )?;
    if first.status.success() {
        return Ok(());
    }
    // A server that gives out only what a ref names: every head and tag.
    let second = run_git(
        git_command()
            .arg("-C")
            .arg(bare)
            .args(["fetch", "--quiet", "--"])
            .arg(&source.written)
            .args(["+refs/heads/*:refs/heads/*", "+refs/tags/*:refs/tags/*"]),
    )?;
    if second.status.success() {
        return Ok(());
    }
    Err(Problem::new(
        ProblemKind::Reach,
        format!("cannot download `{}`", source.written),
        format!(
            "git said: {}\n  check the URL, and that `git` can sign in to it when it is private \
             (an ssh key or a credential helper; hex never asks for a password)",
            stderr_of(&second)
        ),
    ))
}

fn archive(
    repo: &Path,
    commit: &str,
    tarball: &Path,
    partial: &Path,
    absent: &Problem,
) -> Result<(), Problem> {
    let made = run_git(
        git_command()
            .arg("-C")
            .arg(repo)
            .args(["archive", "--format=tar", "-o"])
            .arg(tarball)
            .arg(commit),
    )?;
    if !made.status.success() {
        let why = stderr_of(&made);
        return Err(
            if [
                "not a valid object name",
                "unknown revision",
                "not a tree object",
                "bad object",
            ]
            .iter()
            .any(|text| why.contains(text))
            {
                Problem::new(absent.kind, absent.message.clone(), absent.help.clone())
            } else {
                Problem::new(
                    ProblemKind::Reach,
                    format!("cannot read commit {}: {why}", short(commit)),
                    "check that the repository is whole",
                )
            },
        );
    }
    let status = Command::new("tar")
        .arg("-xf")
        .arg(tarball)
        .arg("-C")
        .arg(partial)
        .status()
        .map_err(|e| {
            Problem::new(
                ProblemKind::Reach,
                format!("cannot run `tar`: {e}"),
                "install tar",
            )
        })?;
    if status.success() {
        Ok(())
    } else {
        Err(Problem::new(
            ProblemKind::Reach,
            format!(
                "cannot extract commit {}: tar exited with {status}",
                short(commit)
            ),
            "check that the repository is whole",
        ))
    }
}

/// Removes every symbolic link under `dir`: they are not part of what a
/// commit gives a build, nor of its checksum (D317 (c)).
fn remove_links(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(kind) = std::fs::symlink_metadata(&path).map(|m| m.file_type()) else {
            continue;
        };
        if kind.is_symlink() {
            let _ = std::fs::remove_file(&path);
        } else if kind.is_dir() {
            remove_links(&path);
        }
    }
}

/// The folders of the repository in `root` that hold a `hex.toml`, from
/// the list of its files; the nearest to the top first, ten at most.
pub fn packages_in(root: &Path) -> Vec<String> {
    let Ok(list) = std::fs::read_to_string(root.join(".hex-files")) else {
        return Vec::new();
    };
    let mut dirs: Vec<String> = list
        .lines()
        .filter_map(|line| line.split_once(' ').map(|(_, rel)| rel))
        .filter_map(|rel| {
            if rel == "hex.toml" {
                Some(".".to_string())
            } else {
                rel.strip_suffix("/hex.toml").map(str::to_string)
            }
        })
        .filter(|dir| {
            !dir.split('/')
                .any(|part| part == "target" || part == "node_modules")
        })
        .collect();
    dirs.sort_by_key(|dir| (dir.matches('/').count(), dir.clone()));
    dirs.truncate(10);
    dirs
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source(written: &str) -> Source {
        Source::new(written, Path::new("/work/app")).unwrap()
    }

    #[test]
    fn urls_and_folders_are_told_apart() {
        assert!(is_folder("../fiber"));
        assert!(is_folder("fiber"));
        assert!(is_folder("/srv/git/fiber"));
        assert!(!is_folder("https://github.com/ana/x"));
        assert!(!is_folder("git@github.com:ana/x.git"));
        assert!(!is_folder("file:///srv/x"));
    }

    #[test]
    fn the_same_repository_has_one_identity() {
        let ids: Vec<String> = [
            "https://github.com/ana/x",
            "https://GitHub.com/ana/x.git",
            "https://github.com/ana/x/",
            "git@github.com:ana/x.git",
            "ssh://git@github.com:22/ana/x",
        ]
        .iter()
        .map(|w| source(w).identity)
        .collect();
        assert!(ids.iter().all(|id| id == "url:github.com/ana/x"), "{ids:?}");
        assert_eq!(source("../fiber").identity, source("/work/fiber").identity);
        assert_eq!(
            source("file:///work/fiber").identity,
            source("../fiber").identity
        );
    }

    #[test]
    fn archives_are_the_urls_of_the_three_hosts() {
        let sha = "3a9f2c1d3a9f2c1d3a9f2c1d3a9f2c1d3a9f2c1d";
        assert_eq!(
            source("https://github.com/ana/x.git")
                .archive_url(sha)
                .unwrap(),
            format!("https://github.com/ana/x/archive/{sha}.tar.gz")
        );
        assert_eq!(
            source("https://codeberg.org/ana/x")
                .archive_url(sha)
                .unwrap(),
            format!("https://codeberg.org/ana/x/archive/{sha}.tar.gz")
        );
        assert_eq!(
            source("https://gitlab.com/group/sub/x")
                .archive_url(sha)
                .unwrap(),
            format!("https://gitlab.com/group/sub/x/-/archive/{sha}/x-{sha}.tar.gz")
        );
        for other in [
            "https://git.example.com/ana/x",
            "http://github.com/ana/x",
            "git@github.com:ana/x.git",
            "https://github.com/ana",
            "../x",
        ] {
            assert!(source(other).archive_url(sha).is_none(), "{other}");
        }
    }

    #[test]
    fn the_cache_path_has_the_host_and_the_path() {
        assert_eq!(
            source("https://GitHub.com/ana/x.git").cache_rel().unwrap(),
            PathBuf::from("git/github.com/ana/x")
        );
        assert_eq!(
            source("../x").cache_rel().unwrap(),
            PathBuf::from("git/local")
        );
        assert!(source("https://github.com/ana/../x").cache_rel().is_err());
        assert!(source("https://github.com/ana/x y").cache_rel().is_err());
    }

    #[test]
    fn a_folder_of_the_lock_is_relative_to_it() {
        let lock = Path::new("/work/app");
        assert_eq!(source("../fiber").lock_text(lock), "../fiber");
        assert_eq!(
            source("../mono/pkg").lock_text(Path::new("/work")),
            "mono/pkg"
        );
        assert_eq!(
            source("https://github.com/ana/x").lock_text(lock),
            "https://github.com/ana/x"
        );
    }

    #[test]
    fn dir_stays_inside_the_repository() {
        assert_eq!(normalize_dir("./v3/").unwrap(), "v3");
        assert_eq!(normalize_dir("packages/core").unwrap(), "packages/core");
        for bad in ["", "..", "../x", "a/../b", "/abs", "a//b"] {
            assert!(normalize_dir(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn semver_tags_are_exact() {
        assert_eq!(semver("v1.2.3"), Some((1, 2, 3)));
        assert_eq!(semver("0.10.0"), Some((0, 10, 0)));
        for bad in ["v1.2", "1.2.3-rc1", "release-1", "v1.2.3.4", "v1..3"] {
            assert_eq!(semver(bad), None, "{bad}");
        }
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("hex-git-unit-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir.canonicalize().unwrap()
    }

    fn git_in(dir: &Path, args: &[&str]) -> String {
        let out = Command::new("git")
            .args(args)
            .current_dir(dir)
            .env("GIT_AUTHOR_NAME", "T")
            .env("GIT_AUTHOR_EMAIL", "t@example.com")
            .env("GIT_COMMITTER_NAME", "T")
            .env("GIT_COMMITTER_EMAIL", "t@example.com")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    /// A repository that is reached as a remote one (`git fetch`, no
    /// folder), though the address is a path: no network is needed.
    #[test]
    fn a_remote_repository_is_read_with_git() {
        let root = scratch("remote");
        let repo = root.join("repo");
        std::fs::create_dir_all(repo.join("src")).unwrap();
        git_in(&repo, &["init", "-q", "-b", "main"]);
        std::fs::write(repo.join("hex.toml"), "[package]\nname = \"x\"\n").unwrap();
        std::fs::write(repo.join("src/a.hex"), "pub let a = 1\n").unwrap();
        git_in(&repo, &["add", "-A"]);
        git_in(&repo, &["commit", "-q", "-m", "one"]);
        git_in(&repo, &["tag", "-a", "-m", "v", "v1.2.3"]);
        git_in(&repo, &["tag", "v1.10.0"]);
        git_in(&repo, &["tag", "v1.2.4-rc1"]);
        let commit = git_in(&repo, &["rev-parse", "HEAD"]);
        let source = Source {
            written: repo.display().to_string(),
            identity: "url:git.example.test/x".to_string(),
            folder: None,
            remote: Some(Remote {
                scheme: "ssh".to_string(),
                host: "git.example.test".to_string(),
                path: "x".to_string(),
            }),
        };
        // An annotated tag is read through to its commit.
        assert_eq!(resolve(&source, RefKind::Tag, "v1.2.3").unwrap(), commit);
        assert_eq!(resolve(&source, RefKind::Branch, "main").unwrap(), commit);
        assert!(resolve(&source, RefKind::Tag, "v9").is_err());
        // `@<ref>` of `hex add`: a tag, then a branch, then a commit.
        assert_eq!(
            lookup(&source, "v1.2.3").unwrap(),
            (RefKind::Tag, commit.clone())
        );
        assert_eq!(
            lookup(&source, "main").unwrap(),
            (RefKind::Branch, commit.clone())
        );
        assert_eq!(
            lookup(&source, &commit).unwrap(),
            (RefKind::Rev, commit.clone())
        );
        assert!(lookup(&source, "nothing").is_err());
        let (tag, sha) = highest_semver_tag(&source).unwrap().unwrap();
        assert_eq!((tag.as_str(), sha.as_str()), ("v1.10.0", commit.as_str()));
        let partial = root.join("out");
        std::fs::create_dir_all(&partial).unwrap();
        download(&source, &commit, &partial, &root.join("out.tar")).unwrap();
        assert!(partial.join("src/a.hex").is_file());
        assert!(!partial.join(".git").exists());
        // A commit that the remote does not have.
        let other = root.join("out2");
        std::fs::create_dir_all(&other).unwrap();
        let wrong = "1".repeat(40);
        let err = download(&source, &wrong, &other, &root.join("out2.tar")).unwrap_err();
        assert_eq!(err.kind, ProblemKind::Absent, "{err:?}");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The archive of a host has a folder at its top, which is not part of
    /// the repository.
    #[test]
    fn an_archive_of_a_host_loses_its_top_folder() {
        let root = scratch("archive");
        let top = root.join("repo-abc");
        std::fs::create_dir_all(top.join("src")).unwrap();
        std::fs::write(top.join("hex.toml"), "x").unwrap();
        std::fs::write(top.join("src/a.hex"), "y").unwrap();
        let tarball = root.join("a.tar.gz");
        let status = Command::new("tar")
            .arg("-czf")
            .arg(&tarball)
            .arg("-C")
            .arg(&root)
            .arg("repo-abc")
            .status()
            .unwrap();
        assert!(status.success());
        let partial = root.join("out");
        std::fs::create_dir_all(&partial).unwrap();
        from_archive(
            &format!("file://{}", tarball.display()),
            &partial,
            &root.join("scratch.tar"),
        )
        .unwrap();
        assert!(partial.join("hex.toml").is_file());
        assert!(partial.join("src/a.hex").is_file());
        let _ = std::fs::remove_dir_all(&root);
    }
}
