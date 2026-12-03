//! Choosing and downloading the commits of git dependencies (T190, D317).
//!
//! The pass walks the dependencies of a program and, for each line with
//! `git`, finds its commit (from `hex.lock` when it has the line, otherwise
//! from the repository), has it in the cache, and gives back the folder of
//! the package. The walk that mounts packages then looks the commit up.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use hex_syntax::{Diagnostic, SourceFile, Span};

use super::{DepDecl, GitDecl};
use crate::git::{self, GitKey, GitLocked, Problem, ProblemKind, RefKind, Source};

/// How the pass treats `hex.lock` and the network.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Mode {
    /// A build: `hex.lock` keeps what it has; a line it lacks is chosen.
    Normal,
    /// `hex fetch --locked`: a line `hex.lock` lacks is an error.
    Locked,
    /// `hex update`: every `branch` is chosen again.
    Update,
    /// An editor: no download, and nothing is chosen.
    Editor,
}

/// A commit the pass had.
#[derive(Clone, Debug)]
pub(super) struct Found {
    pub root: PathBuf,
}

/// A `branch` that `hex update` moved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Moved {
    pub name: String,
    pub git: String,
    pub branch: String,
    pub from: String,
    pub to: String,
}

struct Seen {
    commit: String,
    file: SourceFile,
    span: Span,
    reference: String,
    kind: RefKind,
}

pub(super) struct Pass {
    lock_dir: PathBuf,
    mode: Mode,
    old: HashMap<GitKey, GitLocked>,
    pub found: HashMap<GitKey, Found>,
    failed: HashSet<GitKey>,
    /// One per line reached, for `hex.lock`.
    pub entries: Vec<GitLocked>,
    /// A commit was chosen now, so `hex.lock` changes.
    pub fresh: bool,
    pub moved: Vec<Moved>,
    by_package: HashMap<(String, Option<String>), Seen>,
    pub errors: Vec<(SourceFile, Diagnostic)>,
}

impl Pass {
    pub fn new(lock_dir: &Path, mode: Mode, lock: &[GitLocked]) -> Pass {
        let mut old = HashMap::new();
        for entry in lock {
            if let Ok(source) = Source::new(&entry.git, lock_dir) {
                let key = source.key(entry.dir.as_deref(), entry.kind, &entry.reference);
                old.insert(key, entry.clone());
            }
        }
        Pass {
            lock_dir: lock_dir.to_path_buf(),
            mode,
            old,
            found: HashMap::new(),
            failed: HashSet::new(),
            entries: Vec::new(),
            fresh: false,
            moved: Vec::new(),
            by_package: HashMap::new(),
            errors: Vec::new(),
        }
    }

    fn fail(
        &mut self,
        key: GitKey,
        file: &SourceFile,
        diagnostic: Diagnostic,
    ) -> Option<(PathBuf, PathBuf)> {
        self.failed.insert(key);
        self.errors.push((file.clone(), diagnostic));
        None
    }

    /// The commit of the line `decl` of `dep`, written in the manifest
    /// `file` that is in `from`: the folder of the package, and the
    /// repository it is in. `None` when it could not be had; the pass says
    /// why.
    pub fn resolve(
        &mut self,
        dep: &DepDecl,
        decl: &GitDecl,
        from: &Path,
        file: &SourceFile,
    ) -> Option<(PathBuf, PathBuf)> {
        let source = match Source::new(&decl.git, from) {
            Ok(source) => source,
            Err(message) => {
                self.errors.push((
                    file.clone(),
                    Diagnostic::error(message, decl.git_span)
                        .with_help("`git` is the URL of a repository, or a folder that is one"),
                ));
                return None;
            }
        };
        let key = source.key(decl.dir.as_deref(), decl.kind, &decl.reference);
        if let Some(found) = self.found.get(&key) {
            let root = found.root.clone();
            return Some((package_dir(&root, decl), root));
        }
        if self.failed.contains(&key) {
            return None;
        }
        let in_lock = self.old.get(&key).cloned();
        let keep = in_lock
            .clone()
            .filter(|_| !(self.mode == Mode::Update && decl.kind == RefKind::Branch));
        let at = |why: Problem| problem_at(why, decl);
        let (commit, expected) = match &keep {
            Some(entry) => (entry.commit.clone(), Some(entry.checksum.clone())),
            None => {
                match self.mode {
                    Mode::Editor => {
                        let d = Diagnostic::error(
                            format!("`{}` is not downloaded yet", dep.key),
                            decl.span,
                        )
                        .with_label("this line is not in `hex.lock`")
                        .with_help("run `hex fetch` to choose and download its commit");
                        return self.fail(key, file, d);
                    }
                    Mode::Locked => {
                        let d = Diagnostic::error(
                        format!("`hex.lock` has no entry for `{}`, and `--locked` does not write it", dep.key),
                        decl.span,
                    )
                    .with_label("this line is not in `hex.lock`")
                    .with_help(
                        "run `hex fetch` without `--locked` to write it, and commit `hex.lock`",
                    );
                        return self.fail(key, file, d);
                    }
                    Mode::Normal | Mode::Update => {
                        match git::resolve(&source, decl.kind, &decl.reference) {
                            Ok(commit) => (commit, None),
                            Err(why) => return self.fail(key, file, at(why)),
                        }
                    }
                }
            }
        };
        // A tag that was moved is found when the commit has to be
        // downloaded: the lock decides until then (D317 (j)).
        if keep.is_some()
            && decl.kind == RefKind::Tag
            && self.mode != Mode::Editor
            && !git::is_cached(&source, &commit, expected.as_deref().unwrap_or(""))
        {
            if let Ok(now) = git::resolve(&source, RefKind::Tag, &decl.reference) {
                if now != commit {
                    let d = Diagnostic::error(
                        format!("tag `{}` of `{}` was moved", decl.reference, source.written),
                        decl.ref_span,
                    )
                    .with_label(format!(
                        "`hex.lock` has commit {}, the repository now has {}",
                        git::short(&commit),
                        git::short(&now)
                    ))
                    .with_help(
                        "the tag should not change; ask its owner to restore it. To use the \
                         new commit, delete the `[[git]]` entry of `hex.lock` and run \
                         `hex fetch`, or write another tag",
                    );
                    return self.fail(key, file, d);
                }
            }
        }
        let fetched = if self.mode == Mode::Editor {
            git::cached(&source, &commit, expected.as_deref().unwrap_or(""))
        } else {
            git::fetch(&source, &commit, expected.as_deref())
        };
        let fetched = match fetched {
            Ok(fetched) => fetched,
            Err(why) => {
                let d = if keep.is_some()
                    && why.kind == ProblemKind::Reach
                    && source.folder.is_none()
                {
                    not_downloaded(&dep.key, &source, &commit, decl, &why)
                } else {
                    at(why)
                };
                return self.fail(key, file, d);
            }
        };
        // One package at two commits (D139 a).
        let id = (source.identity.clone(), decl.dir.clone());
        if let Some(earlier) = self.by_package.get(&id) {
            if earlier.commit != commit {
                let d = two_commits(dep, decl, &source, &commit, earlier, file);
                return self.fail(key, file, d);
            }
        } else {
            self.by_package.insert(
                id,
                Seen {
                    commit: commit.clone(),
                    file: file.clone(),
                    span: decl.span,
                    reference: decl.reference.clone(),
                    kind: decl.kind,
                },
            );
        }
        let entry = GitLocked {
            name: dep.key.clone(),
            git: in_lock.as_ref().filter(|_| keep.is_some()).map_or_else(
                || source.lock_text(&self.lock_dir),
                |entry| entry.git.clone(),
            ),
            dir: decl.dir.clone(),
            kind: decl.kind,
            reference: decl.reference.clone(),
            commit: commit.clone(),
            checksum: fetched.checksum.clone(),
        };
        if keep.is_none() {
            match &in_lock {
                None => self.fresh = true,
                Some(before) if before.commit != commit => {
                    self.fresh = true;
                    self.moved.push(Moved {
                        name: dep.key.clone(),
                        git: source.written.clone(),
                        branch: decl.reference.clone(),
                        from: before.commit.clone(),
                        to: commit.clone(),
                    });
                }
                Some(_) => {}
            }
        }
        if !self.entries.iter().any(|seen| {
            (&seen.git, &seen.dir, seen.kind, &seen.reference)
                == (&entry.git, &entry.dir, entry.kind, &entry.reference)
        }) {
            self.entries.push(entry);
        }
        let root = fetched.root.clone();
        self.found.insert(key, Found { root: root.clone() });
        Some((package_dir(&root, decl), root))
    }
}

pub(super) fn package_dir(root: &Path, decl: &GitDecl) -> PathBuf {
    match &decl.dir {
        Some(dir) => root.join(dir),
        None => root.to_path_buf(),
    }
}

/// The diagnostic for a problem with the line `decl`.
fn problem_at(why: Problem, decl: &GitDecl) -> Diagnostic {
    let span = match why.kind {
        ProblemKind::Request => {
            if why.message.contains("is not a git repository")
                || why.message.starts_with("cannot find")
            {
                decl.git_span
            } else {
                decl.ref_span
            }
        }
        _ => decl.span,
    };
    let mut d = Diagnostic::error(why.message, span);
    if let Some(label) = why.label {
        d = d.with_label(label);
    }
    d.with_help(why.help)
}

/// D303 for a commit of `hex.lock` that is not in the cache and cannot be
/// downloaded.
fn not_downloaded(
    key: &str,
    source: &Source,
    commit: &str,
    decl: &GitDecl,
    why: &Problem,
) -> Diagnostic {
    Diagnostic::error(
        format!(
            "`{key}` {} of `{}` is not downloaded, and the repository cannot be reached",
            git::short(commit),
            source.written
        ),
        decl.span,
    )
    .with_label("this commit is in `hex.lock` but not in the cache")
    .with_help(format!(
        "run `hex fetch` while the repository can be reached; a build needs no network \
         afterwards\n  {}",
        why.message
    ))
}

fn two_commits(
    dep: &DepDecl,
    decl: &GitDecl,
    source: &Source,
    commit: &str,
    earlier: &Seen,
    file: &SourceFile,
) -> Diagnostic {
    let here = format!(
        "{} `{}` is commit {}",
        decl.kind.word(),
        decl.reference,
        git::short(commit)
    );
    let mut d = Diagnostic::error(
        format!("package `{}` is needed at two commits", dep.key),
        decl.span,
    );
    let there = format!(
        "{} `{}` is commit {}",
        earlier.kind.word(),
        earlier.reference,
        git::short(&earlier.commit)
    );
    if earlier.file.name() == file.name() {
        d = d.with_label(here).with_secondary(earlier.span, there);
        d.with_help(format!(
            "`{}` is one package; use the same `tag`, `rev` or `branch` in both lines",
            source.written
        ))
    } else {
        let line = earlier.file.line_col(earlier.span.start).line;
        d = d.with_label(here);
        d.with_help(format!(
            "`{}` is one package; use the same `tag`, `rev` or `branch` in both lines. The \
             other line is in `{}`, line {line}: {there}",
            source.written,
            earlier.file.name()
        ))
    }
}
