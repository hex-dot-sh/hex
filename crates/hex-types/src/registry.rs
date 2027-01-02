//! A static package registry (D72, T104).
//!
//! A registry is a directory, or the same files over HTTPS:
//!
//! ```text
//! <registry>/<package-id>/index.toml
//! <registry>/<package-id>/<version>.tar.gz
//! ```
//!
//! `index.toml` is TOML with one `[[release]]` per exact version (D81):
//! its `version`, `checksum` (sha256 of the archive) and `dependencies`,
//! a table of requirements. The archive holds `hex.toml`, `src/` and a
//! `[native]` crate. `hex publish` writes both. A download is stored under
//! the user cache and never replaced; every use checks the archive's
//! sha256 against the index and each extracted file against what was
//! extracted.
//!
//! The scope `hex/` belongs to the compiler (D136): nothing is published
//! under it, and a registry that holds such a name is not read for it.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

use hex_syntax::{Diagnostic, Span};

use crate::git::{GitLocked, RefKind};

/// Where a program downloads versioned packages from.
#[derive(Clone, Debug)]
pub enum Registry {
    /// A directory with the layout above.
    Dir(PathBuf),
    /// `https://...` or `file://...`, the same paths appended.
    Url(String),
}

#[derive(Clone, Debug)]
struct Release {
    checksum: String,
    dependencies: Vec<(String, String)>,
}

/// Publishes the package in `dir` to the local registry `registry`.
/// `id` is the registry name (`acme/greet`); it defaults to the package
/// name when empty. A name in the scope `hex/` is refused. The same
/// version with the same checksum is already published. A different
/// checksum for that version is an error.
///
/// `extra` adds files built for the archive, such as the prebuilt
/// libraries of a `[native]` crate (D89, D128, T145): a directory, and the
/// files under it to add at the same place in the archive. Those replace
/// any the package has under the same directories.
pub fn publish(
    dir: &Path,
    registry: &Path,
    id: Option<&str>,
    extra: Option<(&Path, &[String])>,
) -> Result<String, String> {
    let manifest_path = dir.join("hex.toml");
    let text = std::fs::read_to_string(&manifest_path)
        .map_err(|e| format!("cannot read `{}`: {e}", manifest_path.display()))?;
    let parsed = crate::manifest::parse(&text).map_err(|diagnostics| {
        diagnostics
            .into_iter()
            .map(|d| d.message)
            .collect::<Vec<_>>()
            .join("; ")
    })?;
    let version = parsed.version.clone();
    if version.is_empty() {
        return Err(format!(
            "package `{}` has no version to publish; write `version = \"1.0.0\"`",
            parsed.name
        ));
    }
    if !is_exact_version(&version) {
        return Err(format!(
            "version `{version}` is not `x.y.z`; ranges are chosen when the lockfile is built"
        ));
    }
    let id = match id {
        Some(id) => id.to_string(),
        None => parsed.name.clone(),
    };
    package_rel(&id)?;
    if crate::manifest::hex_scope(&id).is_some() {
        let rest = id.split_once('/').map_or(id.as_str(), |(_, rest)| rest);
        return Err(format!(
            "cannot publish `{id}`: the `hex/` scope belongs to the compiler; publish it in a \
             scope of your own, as in `--name acme/{rest}`"
        ));
    }
    let mut dependencies = Vec::new();
    // `{ workspace = true }` lines, as text to put in the archive's
    // `hex.toml` (T189, D300): the line's key, and what it becomes.
    let mut inherited: Vec<(&crate::manifest::DepDecl, String)> = Vec::new();
    let mut workspace = None;
    for dep in &parsed.dependencies {
        let source = match &dep.source {
            crate::manifest::DepSource::Workspace { .. } => {
                if workspace.is_none() {
                    workspace = Some(crate::manifest::find_workspace(dir).map_err(|files| {
                        files
                            .into_iter()
                            .flat_map(|file| file.diagnostics)
                            .map(|d| d.message)
                            .collect::<Vec<_>>()
                            .join("; ")
                    })?);
                }
                let version = workspace_version(
                    &id,
                    dep,
                    workspace.as_ref().and_then(Option::as_ref),
                    registry,
                )?;
                inherited.push((dep, version.clone()));
                version
            }
            crate::manifest::DepSource::Path { .. } => {
                return Err(format!(
                    "cannot publish `{}`: dependency `{}` is a path; depend on a version instead",
                    id, dep.key
                ));
            }
            crate::manifest::DepSource::Git(_) => {
                return Err(format!(
                    "cannot publish `{}`: dependency `{}` is a git dependency; depend on a \
                     version instead",
                    id, dep.key
                ));
            }
            crate::manifest::DepSource::Version { version, .. } => version.clone(),
        };
        if requirement(&source).is_err() {
            return Err(format!(
                "dependency `{}` version `{source}` must be `2.3` or `2.3.1`",
                dep.key
            ));
        }
        dependencies.push((dep.key.clone(), source));
    }
    if !dir.join("src").is_dir() {
        return Err(format!("package `{id}` has no `src` directory"));
    }
    std::fs::create_dir_all(registry)
        .map_err(|e| format!("cannot create `{}`: {e}", registry.display()))?;
    let rel = package_rel(&id)?;
    let pkg_dir = registry.join(&rel);
    std::fs::create_dir_all(&pkg_dir)
        .map_err(|e| format!("cannot create `{}`: {e}", pkg_dir.display()))?;
    let archive = pkg_dir.join(format!("{version}.tar.gz"));
    let tmp = pkg_dir.join(format!("{version}.tar.gz.partial"));
    let _ = std::fs::remove_file(&tmp);
    let mut files = package_files(dir, parsed.native.as_deref())?;
    // The files the sources read when building (T447, D326).
    for rel in embedded_files(dir, &files) {
        if !files.contains(&rel) {
            files.push(rel);
        }
    }
    files.sort();
    // A package that took lines from its workspace goes into the archive
    // with those lines written out: the archive has no workspace (T189).
    let toml_stage = pkg_dir.join(format!("{version}.stage"));
    let toml_added = vec!["hex.toml".to_string()];
    let mut stages: Vec<(&Path, &[String])> = Vec::new();
    if !inherited.is_empty() {
        let written = write_inherited(&text, &inherited)?;
        let _ = std::fs::remove_dir_all(&toml_stage);
        std::fs::create_dir_all(&toml_stage)
            .and_then(|()| std::fs::write(toml_stage.join("hex.toml"), written))
            .and_then(|()| {
                // The archive holds the time of each file, so one of its
                // own would give the same package another checksum a
                // second later.
                let source = std::fs::metadata(dir.join("hex.toml"))?.modified()?;
                let staged = std::fs::File::options()
                    .write(true)
                    .open(toml_stage.join("hex.toml"))?;
                staged.set_modified(source)
            })
            .map_err(|e| format!("cannot write `{}`: {e}", toml_stage.display()))?;
        files.retain(|rel| rel != "hex.toml");
        stages.push((toml_stage.as_path(), toml_added.as_slice()));
    }
    stages.extend(extra);
    if let Some((_, added)) = extra {
        let dirs: Vec<&str> = added
            .iter()
            .filter_map(|rel| rel.rsplit_once('/').map(|(dir, _)| dir))
            .collect();
        files.retain(|rel| !dirs.iter().any(|dir| rel.starts_with(&format!("{dir}/"))));
    }
    let made = tar_create(dir, &tmp, &files, &stages);
    let _ = std::fs::remove_dir_all(&toml_stage);
    made?;
    let bytes = std::fs::read(&tmp).map_err(|e| format!("cannot read `{}`: {e}", tmp.display()))?;
    let checksum = hex_encode(&sha256(&bytes));
    let index_path = pkg_dir.join("index.toml");
    let mut index = if index_path.is_file() {
        let text = std::fs::read_to_string(&index_path)
            .map_err(|e| format!("cannot read `{}`: {e}", index_path.display()))?;
        parse_index(&text).map_err(|e| format!("`{}` {e}", index_path.display()))?
    } else {
        BTreeMap::new()
    };
    if let Some(existing) = index.get(&version) {
        let _ = std::fs::remove_file(&tmp);
        if existing.checksum == checksum {
            return Ok(format!("`{id}` {version} is already published"));
        }
        return Err(format!(
            "`{id}` {version} is already published with a different checksum; publish a new version"
        ));
    }
    // Write the archive only after the index accepts this version, and
    // never replace an archive that is already there.
    if archive.is_file() {
        let found =
            hex_encode(&sha256(&std::fs::read(&archive).map_err(|e| {
                format!("cannot read `{}`: {e}", archive.display())
            })?));
        let _ = std::fs::remove_file(&tmp);
        if found != checksum {
            return Err(format!(
                "`{}` is already in the registry with a different checksum",
                archive.display()
            ));
        }
    } else if let Err(e) = std::fs::rename(&tmp, &archive) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("cannot store `{}`: {e}", archive.display()));
    }
    index.insert(
        version.clone(),
        Release {
            checksum,
            dependencies,
        },
    );
    let body = write_index(&index);
    std::fs::write(&index_path, body)
        .map_err(|e| format!("cannot write `{}`: {e}", index_path.display()))?;
    Ok(format!("published `{id}` {version}"))
}

/// The version text that replaces `{ workspace = true }` on `dep` in the
/// archive of `id` (T189, D300): for a member, `x.y` of its
/// `[package].version`, and only when the registry holds that version; for
/// a line of `[workspace.dependencies]`, its version as written.
fn workspace_version(
    id: &str,
    dep: &crate::manifest::DepDecl,
    workspace: Option<&crate::manifest::Workspace>,
    registry: &Path,
) -> Result<String, String> {
    let Some(workspace) = workspace else {
        return Err(format!(
            "cannot publish `{id}`: dependency `{}` is `{{ workspace = true }}`, but this \
             package is in no workspace",
            dep.key
        ));
    };
    if let Some(member) = workspace
        .members
        .iter()
        .find(|member| member.parsed.name == dep.key)
    {
        let version = &member.parsed.version;
        let folder = member.dir.strip_prefix(&workspace.root).map_or_else(
            |_| member.dir.display().to_string(),
            |p| p.display().to_string(),
        );
        let folder = if folder.is_empty() {
            ".".to_string()
        } else {
            folder
        };
        if !is_exact_version(version) {
            return Err(format!(
                "cannot publish `{id}`: dependency `{}` is the member `{folder}`, whose version \
                 `{version}` is not `x.y.z`\n  help: give the member a version such as `0.1.0` \
                 and publish it first",
                dep.key
            ));
        }
        let published = package_rel(&member.parsed.name).ok().is_some_and(|rel| {
            std::fs::read_to_string(registry.join(rel).join("index.toml"))
                .ok()
                .and_then(|text| parse_index(&text).ok())
                .is_some_and(|index| index.contains_key(version))
        });
        if !published {
            return Err(format!(
                "cannot publish `{id}`: dependency `{}` is `{{ workspace = true }}`, and the \
                 member `{}` {version} is not in the registry\n  help: publish it first: run \
                 `hex publish --registry {}` in `{folder}/`; a member is found in the registry \
                 under its package name",
                dep.key,
                member.parsed.name,
                registry.display()
            ));
        }
        let mut parts = version.split('.');
        let (major, minor) = (parts.next().unwrap_or("0"), parts.next().unwrap_or("0"));
        return Ok(format!("{major}.{minor}"));
    }
    let line = workspace
        .parsed
        .workspace
        .as_ref()
        .and_then(|decl| decl.dependencies.iter().find(|line| line.key == dep.key));
    match line.map(|line| &line.source) {
        Some(crate::manifest::DepSource::Version { version, .. }) => Ok(version.clone()),
        Some(crate::manifest::DepSource::Git(_)) => Err(format!(
            "cannot publish `{id}`: dependency `{}` is a git dependency in \
             `[workspace.dependencies]`; depend on a version instead",
            dep.key
        )),
        Some(_) => Err(format!(
            "cannot publish `{id}`: dependency `{}` is a path in `[workspace.dependencies]`; \
             depend on a version instead",
            dep.key
        )),
        None => Err(format!(
            "cannot publish `{id}`: dependency `{}` is `{{ workspace = true }}`, but the \
             workspace has no member or line of that name",
            dep.key
        )),
    }
}

/// `text`, the `hex.toml` of a package, with each line of `inherited`
/// (a dependency taken from the workspace, and its version) written out:
/// `key = "0.4"`, or `key = { version = "0.4", as = "Name" }` when it has
/// `as`. What follows the closing brace, a comment, stays.
fn write_inherited(
    text: &str,
    inherited: &[(&crate::manifest::DepDecl, String)],
) -> Result<String, String> {
    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    for (dep, version) in inherited {
        let key_at = dep.key_span.start as usize;
        let start = text[..key_at].rfind('\n').map_or(0, |n| n + 1);
        let end = text[key_at..].find('\n').map_or(text.len(), |n| key_at + n);
        let line = &text[start..end];
        let (Some(open), Some(close)) = (line.find('{'), line.find('}')) else {
            return Err(format!(
                "cannot publish: the line of dependency `{}` is not an inline table",
                dep.key
            ));
        };
        let key = line[..open].trim_end().trim_end_matches('=').trim_end();
        let value = if dep.aliased {
            format!("{{ version = \"{version}\", as = \"{}\" }}", dep.module)
        } else {
            format!("\"{version}\"")
        };
        let rest = &line[close + 1..];
        edits.push((start, end, format!("{key} = {value}{rest}")));
    }
    edits.sort_by_key(|(start, _, _)| std::cmp::Reverse(*start));
    let mut out = text.to_string();
    for (start, end, line) in edits {
        out.replace_range(start..end, &line);
    }
    Ok(out)
}

/// The extracted package directory for `id` at `version`, from `registry`.
/// The archive in the cache is never replaced. Its sha256 is checked
/// against the index on every call.
pub fn fetch(
    registry: &Registry,
    id: &str,
    version: &str,
    span: Span,
) -> Result<PathBuf, Diagnostic> {
    package_rel(id).map_err(|message| {
        Diagnostic::error(message, span).with_help("a package id is names separated by `/`")
    })?;
    if let Some(refused) = compiler_scope(id, span) {
        return Err(refused);
    }
    if version.is_empty() || version.contains('/') || version.contains("..") {
        return Err(Diagnostic::error(
            format!("`{version}` is not a version in the registry"),
            span,
        )
        .with_help("write an exact version such as `\"1.2.3\"`"));
    }
    let index_text = read_index(registry, id).map_err(|message| {
        Diagnostic::error(message, span).with_help(format!(
            "publish `{id}` to the registry, or check `[registry]`"
        ))
    })?;
    let index = parse_index(&index_text).map_err(|message| {
        Diagnostic::error(format!("registry index for `{id}` {message}"), span)
            .with_help("the index is written by `hex publish`")
    })?;
    let Some(release) = index.get(version) else {
        let have: Vec<&str> = index.keys().map(String::as_str).collect();
        let help = if have.is_empty() {
            format!("`{id}` has no published versions")
        } else {
            format!(
                "the registry has {}; write one of those exact versions",
                have.join(", ")
            )
        };
        return Err(Diagnostic::error(
            format!("registry has no version `{version}` of `{id}`"),
            span,
        )
        .with_label("not in the index")
        .with_help(help));
    };
    let cache = cache_dir()?.join(package_rel(id).expect("checked"));
    std::fs::create_dir_all(&cache).map_err(|e| {
        Diagnostic::error(format!("cannot create `{}`: {e}", cache.display()), span)
            .with_help("set `HEX_CACHE` to a directory that can be written")
    })?;
    // `@` is never in a package id, so a version never meets a package
    // whose id goes on from this one (`a` and `a/b`).
    let archive = cache.join(format!("@{version}.tar.gz"));
    let extracted = cache.join(format!("@{version}"));
    let bytes = if archive.is_file() {
        std::fs::read(&archive).map_err(|e| {
            Diagnostic::error(format!("cannot read `{}`: {e}", archive.display()), span)
                .with_help("the cache is left as it is; remove that file to fetch it again")
        })?
    } else {
        read_archive(registry, id, version).map_err(|message| {
            Diagnostic::error(message, span).with_help(format!(
                "the index lists `{version}`, but its archive is missing"
            ))
        })?
    };
    let found = hex_encode(&sha256(&bytes));
    if found != release.checksum {
        let (message, help) = if archive.is_file() {
            (
                format!("cached `{id}` {version} does not match the registry checksum"),
                format!(
                    "the cache is never rewritten; remove `{}` to fetch it again",
                    archive.display()
                ),
            )
        } else {
            (
                format!("checksum of `{id}` {version} does not match the registry"),
                "the index and the archive disagree; publish the package again".to_string(),
            )
        };
        return Err(Diagnostic::error(message, span)
            .with_label(format!("sha256 is `{found}`"))
            .with_help(help));
    }
    let cannot = |e: String| {
        Diagnostic::error(e, span).with_help("set `HEX_CACHE` to a directory that can be written")
    };
    if !archive.is_file() {
        // Written under another name, then renamed: a build that stops
        // halfway leaves no archive.
        let partial = cache.join(format!("@{version}.tar.gz.{}", std::process::id()));
        std::fs::write(&partial, &bytes)
            .map_err(|e| cannot(format!("cannot write `{}`: {e}", partial.display())))?;
        if let Err(e) = std::fs::rename(&partial, &archive) {
            let _ = std::fs::remove_file(&partial);
            return Err(cannot(format!("cannot store `{}`: {e}", archive.display())));
        }
        DOWNLOADS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push((id.to_string(), version.to_string()));
    }
    if !extracted.exists() {
        let partial = cache.join(format!("@{version}.{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&partial);
        let unpacked = std::fs::create_dir_all(&partial)
            .map_err(|e| format!("cannot create `{}`: {e}", partial.display()))
            .and_then(|()| tar_extract(&archive, &partial))
            .and_then(|()| write_tree(&partial));
        if let Err(message) = unpacked {
            let _ = std::fs::remove_dir_all(&partial);
            return Err(Diagnostic::error(message, span)
                .with_help("the archive should hold `hex.toml`, `src/` and files only"));
        }
        if std::fs::rename(&partial, &extracted).is_err() {
            // Another build extracted it first.
            let _ = std::fs::remove_dir_all(&partial);
        }
    }
    // Where its `[native]` crate is: inside the package, whatever the
    // archive says (R14); `hex publish` refuses any other, but an archive
    // need not come from it.
    native_crate(&extracted).map_err(|problem| {
        Diagnostic::error(format!("`{id}` {version} cannot be built: {problem}"), span)
            .with_label("this package's `hex.toml` names a crate outside it")
            .with_help("the package is not safe to build; depend on another version")
    })?;
    // The files the build reads are checked on every use, not only the
    // archive they came from.
    check_tree(&extracted).map_err(|problem| {
        Diagnostic::error(
            format!("cached `{id}` {version} was changed after it was downloaded"),
            span,
        )
        .with_label(problem)
        .with_help(format!(
            "the cache is never rewritten; remove `{}` to extract it again",
            extracted.display()
        ))
    })?;
    Ok(extracted)
}

/// The extracted package for `id` at `version` if the cache has it, as
/// checked as [`fetch`] checks it; for an editor, which never downloads.
pub fn cached(id: &str, version: &str) -> Result<PathBuf, Diagnostic> {
    let missing = || {
        Diagnostic::error(
            format!("`{id}` {version} is not downloaded yet"),
            Span::empty(0),
        )
        .with_help("run `hex fetch` to download it")
    };
    let rel = package_rel(id).map_err(|_| missing())?;
    if let Some(refused) = compiler_scope(id, Span::empty(0)) {
        return Err(refused);
    }
    // As `fetch`: a version from `hex.lock` is never a path (R15).
    if !is_exact_version(version) {
        return Err(missing());
    }
    let extracted = cache_dir()?.join(rel).join(format!("@{version}"));
    if !extracted.is_dir() || native_crate(&extracted).is_err() || check_tree(&extracted).is_err() {
        return Err(missing());
    }
    Ok(extracted)
}

/// Whether the cache holds every package of `packages`, the versions of a
/// `hex.lock`, as the lock says: each archive with the lock's sha256, and
/// its files as they were extracted. A build whose lock is current then
/// needs no registry at all (R15), and works without a network.
pub fn cache_is_complete(packages: &BTreeMap<String, Solved>) -> bool {
    missing_from_cache(packages).is_some_and(|missing| missing.is_empty())
}

/// The packages of `packages` that the cache does not hold as
/// [`cache_is_complete`] asks, as (id, version), in the order of ids;
/// `None` when there is no cache directory to look in (T189, D303).
pub fn missing_from_cache(packages: &BTreeMap<String, Solved>) -> Option<Vec<(String, String)>> {
    let cache = cache_dir().ok()?;
    Some(
        packages
            .iter()
            .filter(|(id, solved)| !is_cached(&cache, id, solved))
            .map(|(id, solved)| (id.clone(), solved.version.clone()))
            .collect(),
    )
}

fn is_cached(cache: &Path, id: &str, solved: &Solved) -> bool {
    let Ok(rel) = package_rel(id) else {
        return false;
    };
    // A lock from before the scope `hex/` was closed: the registry is
    // asked, and refuses the name.
    if !is_exact_version(&solved.version) || crate::manifest::hex_scope(id).is_some() {
        return false;
    }
    let home = cache.join(rel);
    let archive = home.join(format!("@{}.tar.gz", solved.version));
    let extracted = home.join(format!("@{}", solved.version));
    std::fs::read(&archive).is_ok_and(|bytes| hex_encode(&sha256(&bytes)) == solved.checksum)
        && extracted.is_dir()
        && native_crate(&extracted).is_ok()
        && check_tree(&extracted).is_ok()
}

/// The packages [`fetch`] wrote to the cache since the last call, as (id,
/// version): what `hex fetch` reports (T189, D301).
pub fn take_downloads() -> Vec<(String, String)> {
    std::mem::take(&mut *DOWNLOADS.lock().unwrap_or_else(|e| e.into_inner()))
}

static DOWNLOADS: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());

/// What [`clean_cache`] removed.
pub struct Cleaned {
    pub dir: PathBuf,
    /// Package versions, each an extracted `@<version>`.
    pub packages: usize,
    /// Commits of repositories, each an extracted `@<sha>` (T190, D317 (f)).
    pub git_repos: usize,
    pub bytes: u64,
}

/// Removes the whole package cache, `HEX_CACHE` or `~/.hex/cache` (T189,
/// D302), and says how much it held. A path that is not absolute, `/`, or
/// the home directory is refused, whatever `HEX_CACHE` says.
pub fn clean_cache() -> Result<Cleaned, String> {
    let dir = cache_dir().map_err(|d| d.message)?;
    let home = std::env::var_os("HOME").map(PathBuf::from);
    if !dir.is_absolute() || dir.parent().is_none() || home.as_deref() == Some(dir.as_path()) {
        return Err(format!(
            "will not remove `{}`: it is not a cache directory\n  help: `HEX_CACHE` names the \
             directory the cache lives in, as in `~/.hex/cache`; unset it, or point it at one \
             of its own",
            dir.display()
        ));
    }
    let mut cleaned = Cleaned {
        dir: dir.clone(),
        packages: 0,
        git_repos: 0,
        bytes: 0,
    };
    if std::fs::symlink_metadata(&dir).is_err() {
        return Ok(cleaned);
    }
    measure(&dir, &mut cleaned, false);
    std::fs::remove_dir_all(&dir).map_err(|e| format!("cannot remove `{}`: {e}", dir.display()))?;
    Ok(cleaned)
}

fn measure(dir: &Path, into: &mut Cleaned, in_git: bool) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(meta) = std::fs::symlink_metadata(entry.path()) else {
            continue;
        };
        if meta.is_dir() {
            let name = entry.file_name();
            let tag = name.to_str().and_then(|n| n.strip_prefix('@'));
            let mut inside = in_git;
            if !in_git && tag.is_some_and(crate::git::is_sha) {
                into.git_repos += 1;
                inside = true;
            } else if !in_git && tag.is_some_and(is_exact_version) {
                into.packages += 1;
            }
            measure(&entry.path(), into, inside);
        } else {
            into.bytes += meta.len();
        }
    }
}

/// The file in an extracted package that lists its files and their sha256.
const TREE: &str = ".hex-files";

/// The directory of the `[native]` crate that `text`, a `hex.toml`,
/// names, relative to the package and without `./` or a last `/`; `None`
/// without one. A path that leaves the package (`..`, or absolute) is an
/// error.
fn native_dir(text: &str) -> Result<Option<String>, String> {
    let Some(native) = crate::manifest::parse_dependency(text)
        .ok()
        .and_then(|parsed| parsed.native)
    else {
        return Ok(None);
    };
    let dir = native.trim_start_matches("./").trim_end_matches('/');
    if dir.starts_with('/') || dir.split('/').any(|part| part == ".." || part.is_empty()) {
        return Err(format!(
            "`[native] crate = \"{native}\"` is not a directory inside the package"
        ));
    }
    Ok(Some(dir.to_string()))
}

/// [`native_dir`] of the package in `dir`.
fn native_crate(dir: &Path) -> Result<Option<String>, String> {
    match std::fs::read_to_string(dir.join("hex.toml")) {
        Ok(text) => native_dir(&text),
        Err(_) => Ok(None),
    }
}

/// How the `[native]` crate of the package in `dir` is built, when the
/// package came from a registry (D119, R14): `Some(true)` with the
/// `Cargo.lock` its archive brought, which `cargo --locked` keeps to;
/// `Some(false)` when the archive had none, as those published before
/// archives carried it. `None` for a package that is not from a registry,
/// or has no native crate.
pub fn locked_native(dir: &Path) -> Option<bool> {
    let native = native_crate(dir).ok()??;
    // A package from git is a folder of a repository whose list of files
    // is at the repository's root (T190).
    let mut root = dir.to_path_buf();
    let mut below: Vec<String> = Vec::new();
    let in_git = cache_dir().is_ok_and(|cache| {
        let git = cache.join("git");
        let real = |path: &Path| path.canonicalize().unwrap_or(path.to_path_buf());
        real(dir).starts_with(real(&git))
    });
    while !root.join(TREE).is_file() {
        if !in_git || below.len() > 16 {
            return None;
        }
        below.push(root.file_name()?.to_string_lossy().into_owned());
        root = root.parent()?.to_path_buf();
    }
    below.reverse();
    let list = std::fs::read_to_string(root.join(TREE)).ok()?;
    let prefix = if below.is_empty() {
        String::new()
    } else {
        format!("{}/", below.join("/"))
    };
    let lock = format!("{prefix}{native}/Cargo.lock");
    Some(
        list.lines()
            .any(|line| line.split_once(' ').is_some_and(|(_, rel)| rel == lock)),
    )
}

/// What a build may add to or rewrite in an extracted package whose
/// `[native]` crate is in `native` (T108, R14): the output of `cargo`,
/// its lockfile when the archive brought none (`locked` is false), and
/// the bindings, which every build writes again from the checked crate.
fn generated(rel: &str, natives: &[(NativeAt, bool)]) -> bool {
    if rel == TREE {
        return true;
    }
    natives.iter().any(|(native, locked)| {
        let bindings = if native.package.is_empty() {
            "src/native.hex".to_string()
        } else {
            format!("{}/src/native.hex", native.package)
        };
        let in_crate = rel
            .strip_prefix(native.krate.as_str())
            .and_then(|rest| rest.strip_prefix('/'));
        rel == bindings
            || in_crate.is_some_and(|rest| {
                rest.starts_with("target/") || (rest == "Cargo.lock" && !locked)
            })
    })
}

/// A `[native]` crate in a checked tree (T190): `krate` is its directory
/// and `package` the directory of the package that names it, both relative
/// to the tree, with `package` empty when the tree is the package (a
/// registry package; a repository holds many).
#[derive(Clone, Debug)]
struct NativeAt {
    krate: String,
    package: String,
}

/// The regular files under `dir`, relative and sorted. A symbolic link or
/// anything else that is not a file or directory is an error.
pub(crate) fn files_under(dir: &Path) -> Result<Vec<String>, String> {
    files_except(dir, &[])
}

/// [`files_under`], without what is under the directory `skip` (relative):
/// cargo's `target/` in an extracted package, which holds thousands of
/// files that a build may write as it likes (R15).
fn files_except(dir: &Path, skip: &[String]) -> Result<Vec<String>, String> {
    fn walk(root: &Path, dir: &Path, skip: &[String], out: &mut Vec<String>) -> Result<(), String> {
        let entries =
            std::fs::read_dir(dir).map_err(|e| format!("cannot read `{}`: {e}", dir.display()))?;
        for entry in entries {
            let entry = entry.map_err(|e| format!("cannot read `{}`: {e}", dir.display()))?;
            let path = entry.path();
            let kind = std::fs::symlink_metadata(&path)
                .map_err(|e| format!("cannot read `{}`: {e}", path.display()))?
                .file_type();
            let rel = path
                .strip_prefix(root)
                .expect("under the root")
                .to_string_lossy()
                .replace('\\', "/");
            if kind.is_dir() {
                if !skip.contains(&rel) {
                    walk(root, &path, skip, out)?;
                }
            } else if kind.is_file() {
                out.push(rel);
            } else {
                return Err(format!("`{rel}` is not a plain file"));
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    walk(dir, dir, skip, &mut out)?;
    out.sort();
    Ok(out)
}

/// Records the files of a freshly extracted package and their sha256.
fn write_tree(dir: &Path) -> Result<(), String> {
    write_tree_files(dir)?;
    if !dir.join("hex.toml").is_file() {
        return Err("the archive has no `hex.toml`".to_string());
    }
    Ok(())
}

/// [`write_tree`] without asking for a `hex.toml` at the top, which a
/// repository need not have; the list it wrote, whose sha256 is the
/// checksum of a commit (T190, D317 (c)).
pub(crate) fn write_tree_files(dir: &Path) -> Result<String, String> {
    let mut list = String::new();
    for rel in files_under(dir)? {
        let bytes =
            std::fs::read(dir.join(&rel)).map_err(|e| format!("cannot read `{rel}`: {e}"))?;
        list.push_str(&format!("{} {rel}\n", hex_encode(&sha256(&bytes))));
    }
    std::fs::write(dir.join(TREE), &list).map_err(|e| format!("cannot write `{TREE}`: {e}"))?;
    Ok(list)
}

/// Whether the files of an extracted package are those [`write_tree`]
/// recorded: none changed, none missing, and none added except what a
/// build generates. Otherwise what differs.
///
/// A tree found unchanged is remembered by the size and time of each of
/// its files, and not read again until one of those differs (R15): an
/// editor checks every dependency at each keystroke's check.
fn check_tree(dir: &Path) -> Result<(), String> {
    let natives: Vec<NativeAt> = native_crate(dir)?
        .into_iter()
        .map(|krate| NativeAt {
            krate,
            package: String::new(),
        })
        .collect();
    check_tree_with(dir, natives)
}

/// [`check_tree`] for a repository from git (T190): every `hex.toml` in
/// the tree may name a `[native]` crate whose output a build writes.
pub(crate) fn check_repo_tree(root: &Path) -> Result<(), String> {
    let list =
        std::fs::read_to_string(root.join(TREE)).map_err(|_| format!("`{TREE}` is missing"))?;
    let mut natives = Vec::new();
    for (_, rel) in list.lines().filter_map(|line| line.split_once(' ')) {
        let package = match rel.strip_suffix("/hex.toml") {
            Some(package) => package,
            None if rel == "hex.toml" => "",
            None => continue,
        };
        // A file that was changed or removed is found by the check below.
        let Ok(text) = std::fs::read_to_string(root.join(rel)) else {
            continue;
        };
        if let Ok(Some(krate)) = native_dir(&text) {
            let krate = if package.is_empty() {
                krate
            } else {
                format!("{package}/{krate}")
            };
            natives.push(NativeAt {
                krate,
                package: package.to_string(),
            });
        }
    }
    check_tree_with(root, natives)
}

fn check_tree_with(dir: &Path, natives: Vec<NativeAt>) -> Result<(), String> {
    static CHECKED: Mutex<Option<HashMap<PathBuf, Vec<Seen>>>> = Mutex::new(None);
    let targets: Vec<String> = natives
        .iter()
        .map(|native| format!("{}/target", native.krate))
        .collect();
    let files = files_except(dir, &targets)?;
    let seen: Vec<Seen> = files
        .iter()
        .map(|rel| {
            let meta = std::fs::metadata(dir.join(rel)).ok();
            Seen {
                rel: rel.clone(),
                len: meta.as_ref().map_or(0, std::fs::Metadata::len),
                modified: meta.and_then(|m| m.modified().ok()),
            }
        })
        .collect();
    {
        let checked = CHECKED.lock().unwrap_or_else(|e| e.into_inner());
        if checked.as_ref().and_then(|c| c.get(dir)) == Some(&seen) {
            return Ok(());
        }
    }
    check_files(dir, &natives, files)?;
    CHECKED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_or_insert_with(HashMap::new)
        .insert(dir.to_path_buf(), seen);
    Ok(())
}

/// A file of a checked tree, as it was when it was checked.
#[derive(PartialEq)]
struct Seen {
    rel: String,
    len: u64,
    modified: Option<std::time::SystemTime>,
}

/// [`check_tree`], reading every file of `files`, those under `dir` but
/// cargo's output.
fn check_files(dir: &Path, natives: &[NativeAt], files: Vec<String>) -> Result<(), String> {
    let list =
        std::fs::read_to_string(dir.join(TREE)).map_err(|_| format!("`{TREE}` is missing"))?;
    let mut recorded = BTreeMap::new();
    for line in list.lines() {
        let (sum, rel) = line.split_once(' ').ok_or(format!("`{TREE}` is damaged"))?;
        recorded.insert(rel.to_string(), sum.to_string());
    }
    // `hex.toml` is in the list, so what it says of `[native]` is checked.
    let natives: Vec<(NativeAt, bool)> = natives
        .iter()
        .map(|native| {
            let locked = recorded.contains_key(&format!("{}/Cargo.lock", native.krate));
            (native.clone(), locked)
        })
        .collect();
    for rel in files {
        if generated(&rel, &natives) {
            recorded.remove(&rel);
            continue;
        }
        let Some(sum) = recorded.remove(&rel) else {
            return Err(format!("`{rel}` was added"));
        };
        let bytes =
            std::fs::read(dir.join(&rel)).map_err(|e| format!("cannot read `{rel}`: {e}"))?;
        if hex_encode(&sha256(&bytes)) != sum {
            return Err(format!("`{rel}` was changed"));
        }
    }
    match recorded.keys().next() {
        Some(rel) => Err(format!("`{rel}` was removed")),
        None => Ok(()),
    }
}

/// One package at the exact version the solver chose (T105).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Solved {
    pub version: String,
    pub checksum: String,
}

/// A version requirement written in a `hex.toml` of the program: its own,
/// or a path dependency's. `origin` tells the caller which file, and
/// `package` names the package that requires it.
pub struct RootReq<'a> {
    pub id: &'a str,
    pub version: &'a str,
    pub span: Span,
    pub origin: usize,
    pub package: &'a str,
}

/// What `hex.lock` says to [`solve`] (T105).
#[derive(Clone, Copy)]
pub enum Pins<'a> {
    None,
    /// `hex.toml` did not change: exactly these versions.
    Exact(&'a BTreeMap<String, Solved>),
    /// `hex.toml` changed: these versions are kept wherever they still
    /// fit, so adding a dependency does not upgrade the others.
    Prefer(&'a BTreeMap<String, Solved>),
}

/// A problem [`solve`] found, in the file of requirement `origin`.
#[derive(Debug)]
pub struct SolveError {
    pub diagnostic: Box<Diagnostic>,
    pub origin: usize,
}

/// One version per package, each the newest that every requirement
/// allows, trying older versions of a package when a newer one makes
/// another requirement impossible.
pub fn solve(
    registry: &Registry,
    roots: &[RootReq<'_>],
    pins: Pins<'_>,
) -> Result<BTreeMap<String, Solved>, SolveError> {
    let mut needs = Vec::new();
    for root in roots {
        let spec = requirement(root.version).map_err(|()| SolveError {
            diagnostic: Box::new(
                Diagnostic::error(
                    format!("version `{}` must be `2.3` or `2.3.1`", root.version),
                    root.span,
                )
                .with_help("`2.3` means the newest `2.3.0` or later before `3.0.0`"),
            ),
            origin: root.origin,
        })?;
        needs.push(Need {
            id: root.id.to_string(),
            spec,
            text: root.version.to_string(),
            chain: vec![format!("`{}`", root.package)],
            span: root.span,
            origin: root.origin,
        });
    }
    let mut solver = Solver {
        registry,
        catalogs: HashMap::new(),
        pins,
        steps: 0,
        failure: None,
    };
    let mut chosen = BTreeMap::new();
    if solver.search(&mut chosen, &mut needs)? {
        return Ok(chosen);
    }
    Err(solver.failure.unwrap_or_else(|| SolveError {
        diagnostic: Box::new(
            Diagnostic::error("cannot choose the versions", Span::empty(0))
                .with_help("check the requirements in `hex.toml`"),
        ),
        origin: 0,
    }))
}

/// A requirement on `id`, and the packages that lead to it.
#[derive(Clone)]
struct Need {
    id: String,
    spec: Req,
    text: String,
    /// `app`, then `extra 1.1.0` for a requirement of that version.
    chain: Vec<String>,
    /// Where the program's own requirement that led here is written.
    span: Span,
    origin: usize,
}

impl Need {
    fn because(&self) -> String {
        format!("{} requires `{}`", self.chain.join(" → "), self.text)
    }
}

/// How many versions the search may try before it gives up.
const STEPS: usize = 10_000;

struct Solver<'r, 'p> {
    registry: &'r Registry,
    catalogs: HashMap<String, BTreeMap<String, Release>>,
    pins: Pins<'p>,
    steps: usize,
    /// The last dead end, reported when every choice fails.
    failure: Option<SolveError>,
}

impl Solver<'_, '_> {
    fn catalog(&mut self, need: &Need) -> Result<BTreeMap<String, Release>, SolveError> {
        if let Some(refused) = compiler_scope(&need.id, need.span) {
            let through = need.chain.join(" → ");
            return Err(SolveError {
                diagnostic: Box::new(refused.with_label(format!("required by {through}"))),
                origin: need.origin,
            });
        }
        load_catalog(&mut self.catalogs, self.registry, &need.id, need.span).map_err(|diagnostic| {
            SolveError {
                diagnostic: Box::new(diagnostic),
                origin: need.origin,
            }
        })
    }

    /// Chooses a version for every package `needs` names, extending
    /// `chosen`; `false` when no choice satisfies them all.
    fn search(
        &mut self,
        chosen: &mut BTreeMap<String, Solved>,
        needs: &mut Vec<Need>,
    ) -> Result<bool, SolveError> {
        let Some(next) = needs.iter().find(|need| !chosen.contains_key(&need.id)) else {
            return Ok(true);
        };
        let id = next.id.clone();
        let first = next.clone();
        let catalog = self.catalog(&first)?;
        let on_id: Vec<Need> = needs.iter().filter(|need| need.id == id).cloned().collect();
        for version in self.candidates(&id, &catalog, &on_id)? {
            self.steps += 1;
            if self.steps > STEPS {
                return Err(SolveError {
                    diagnostic: Box::new(
                        Diagnostic::error(
                            "the requirements have too many combinations to try",
                            first.span,
                        )
                        .with_help("require narrower versions, such as `2.3.1`"),
                    ),
                    origin: first.origin,
                });
            }
            let release = &catalog[&version];
            let mut added = Vec::new();
            for (dep, text) in &release.dependencies {
                let spec = requirement(text).map_err(|()| SolveError {
                    diagnostic: Box::new(
                        Diagnostic::error(
                            format!(
                            "`{id}` {version} depends on `{dep}` version `{text}`, which is not \
                             `2.3` or `2.3.1`"
                        ),
                            first.span,
                        )
                        .with_help("publish that package again with a version requirement"),
                    ),
                    origin: first.origin,
                })?;
                let mut chain = first.chain.clone();
                chain.push(format!("`{id}` {version}"));
                added.push(Need {
                    id: dep.clone(),
                    spec,
                    text: text.clone(),
                    chain,
                    span: first.span,
                    origin: first.origin,
                });
            }
            // A requirement on a package chosen already must fit it.
            if let Some(clash) = added.iter().find(|need| {
                chosen
                    .get(&need.id)
                    .is_some_and(|solved| !need.spec.matches(&solved.version))
            }) {
                let all: Vec<Need> = needs
                    .iter()
                    .chain(&added)
                    .filter(|need| need.id == clash.id)
                    .cloned()
                    .collect();
                let catalog = self.catalog(clash)?;
                self.failure = Some(conflict(&clash.id, &all, &catalog));
                continue;
            }
            chosen.insert(
                id.clone(),
                Solved {
                    version: version.clone(),
                    checksum: release.checksum.clone(),
                },
            );
            let before = needs.len();
            needs.extend(added);
            if self.search(chosen, needs)? {
                return Ok(true);
            }
            needs.truncate(before);
            chosen.remove(&id);
        }
        Ok(false)
    }

    /// The versions of `id` to try, in order: what `hex.lock` keeps first,
    /// then the newest first.
    fn candidates(
        &mut self,
        id: &str,
        catalog: &BTreeMap<String, Release>,
        needs: &[Need],
    ) -> Result<Vec<String>, SolveError> {
        let first = &needs[0];
        let fits = |version: &str| needs.iter().all(|need| need.spec.matches(version));
        let pin = match self.pins {
            Pins::None => None,
            Pins::Exact(pins) | Pins::Prefer(pins) => pins.get(id),
        };
        if let Some(pin) = pin {
            // A pinned version the registry changed is never accepted, also
            // when `hex.toml` changed.
            if let Some(release) = catalog.get(&pin.version) {
                if release.checksum != pin.checksum {
                    return Err(SolveError {
                        diagnostic: Box::new(Diagnostic::error(
                            format!(
                                "`hex.lock` checksum for `{id}` {} does not match the registry",
                                pin.version
                            ),
                            first.span,
                        )
                        .with_help(
                            "a published version must never change; if the registry was rebuilt \
                             on purpose, delete `hex.lock` to resolve again",
                        )),
                        origin: first.origin,
                    });
                }
            }
        }
        if let Pins::Exact(_) = self.pins {
            let Some(pin) = pin else {
                return Err(SolveError {
                    diagnostic: Box::new(
                        Diagnostic::error(format!("`hex.lock` has no `{id}`"), first.span)
                            .with_help("delete `hex.lock` to resolve versions again"),
                    ),
                    origin: first.origin,
                });
            };
            if !catalog.contains_key(&pin.version) {
                return Err(SolveError {
                    diagnostic: Box::new(
                        Diagnostic::error(
                            format!(
                                "`hex.lock` lists `{id}` {}, which the registry does not have",
                                pin.version
                            ),
                            first.span,
                        )
                        .with_help("delete `hex.lock` if the registry was rebuilt"),
                    ),
                    origin: first.origin,
                });
            }
            if !fits(&pin.version) {
                self.failure = Some(conflict(id, needs, catalog));
                return Ok(Vec::new());
            }
            return Ok(vec![pin.version.clone()]);
        }
        let mut versions: Vec<(Ver, &String)> = catalog
            .keys()
            .filter(|version| fits(version))
            .filter_map(|version| parse_exact(version).ok().map(|v| (v, version)))
            .collect();
        versions.sort_by_key(|(version, _)| std::cmp::Reverse(*version));
        let mut out: Vec<String> = versions.into_iter().map(|(_, v)| v.clone()).collect();
        if let Some(pin) = pin.filter(|pin| out.contains(&pin.version)) {
            out.retain(|v| *v != pin.version);
            out.insert(0, pin.version.clone());
        }
        if out.is_empty() {
            self.failure = Some(conflict(id, needs, catalog));
        }
        Ok(out)
    }
}

/// `hex.lock` beside `hex.toml`: the manifest's checksum and one exact
/// version per package (T105, D81).
#[derive(Clone, Debug)]
pub struct Lock {
    pub manifest: String,
    pub packages: BTreeMap<String, Solved>,
    /// The `[[git]]` entries (T190, D317 (b)).
    pub git: Vec<GitLocked>,
}

pub fn digest(bytes: &[u8]) -> String {
    hex_encode(&sha256(bytes))
}

pub fn read_lock(path: &Path) -> Result<Option<Lock>, String> {
    if !path.is_file() {
        return Ok(None);
    }
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("cannot read `{}`: {e}", path.display()))?;
    parse_lock(&text)
        .map(Some)
        .map_err(|e| format!("`{}` {e}", path.display()))
}

pub fn write_lock(
    path: &Path,
    manifest: &str,
    packages: &BTreeMap<String, Solved>,
    git: &[GitLocked],
) -> Result<(), String> {
    let mut out = format!(
        "# Written by `hex`: the exact version of each package.\n\
         manifest = {}\n",
        toml_string(manifest)
    );
    for (id, solved) in packages {
        out.push_str(&format!(
            "\n[[package]]\nname = {}\nversion = {}\nchecksum = {}\n",
            toml_string(id),
            toml_string(&solved.version),
            toml_string(&solved.checksum)
        ));
    }
    let mut git: Vec<&GitLocked> = git.iter().collect();
    git.sort_by(|a, b| {
        (&a.name, &a.git, &a.dir, a.kind, &a.reference).cmp(&(
            &b.name,
            &b.git,
            &b.dir,
            b.kind,
            &b.reference,
        ))
    });
    for entry in git {
        out.push_str(&format!(
            "\n[[git]]\nname = {}\ngit = {}\n",
            toml_string(&entry.name),
            toml_string(&entry.git)
        ));
        if let Some(dir) = &entry.dir {
            out.push_str(&format!("dir = {}\n", toml_string(dir)));
        }
        out.push_str(&format!(
            "{} = {}\ncommit = {}\nchecksum = {}\n",
            entry.kind.word(),
            toml_string(&entry.reference),
            toml_string(&entry.commit),
            toml_string(&entry.checksum)
        ));
    }
    // Through a rename, so a build that stops halfway leaves the old lock.
    let mut partial = path.as_os_str().to_owned();
    partial.push(format!(".{}", std::process::id()));
    std::fs::write(&partial, out)
        .and_then(|()| std::fs::rename(&partial, path))
        .map_err(|e| {
            let _ = std::fs::remove_file(&partial);
            format!("cannot write `{}`: {e}", path.display())
        })
}

/// No version of `id` fits every one of `needs`: each says where it comes
/// from, and the published versions are listed.
fn conflict(id: &str, needs: &[Need], catalog: &BTreeMap<String, Release>) -> SolveError {
    let first = &needs[0];
    let mut published: Vec<(Ver, &String)> = catalog
        .keys()
        .filter_map(|v| parse_exact(v).ok().map(|p| (p, v)))
        .collect();
    published.sort();
    let published: Vec<&str> = published.iter().map(|(_, v)| v.as_str()).collect();
    let published = if published.is_empty() {
        format!("`{id}` has no published versions")
    } else {
        format!("the registry has {}", published.join(", "))
    };
    let mut reasons: Vec<String> = Vec::new();
    for need in needs {
        let because = need.because();
        if !reasons.contains(&because) {
            reasons.push(because);
        }
    }
    let message = if reasons.len() == 1 {
        format!("no published version of `{id}` matches `{}`", first.text)
    } else {
        format!("no version of `{id}` satisfies every requirement")
    };
    SolveError {
        diagnostic: Box::new(
            Diagnostic::error(message, first.span)
                .with_label(format!("`{id}` is required through this dependency"))
                .with_help(format!("{}; {published}", reasons.join("; "))),
        ),
        origin: first.origin,
    }
}

/// The newest `x.y.z` published for `id`.
pub fn latest_version(registry: &Registry, id: &str) -> Result<String, String> {
    let index = parse_index(&read_index(registry, id)?)?;
    index
        .keys()
        .filter_map(|v| parse_exact(v).ok().map(|p| (p, v.clone())))
        .max()
        .map(|(_, v)| v)
        .ok_or_else(|| format!("`{id}` has no published versions"))
}

/// Whether `text` (`2.3` or `2.3.1`) matches a published version of `id`;
/// otherwise the versions it has.
pub fn has_match(registry: &Registry, id: &str, text: &str) -> Result<Result<(), String>, String> {
    let spec =
        requirement(text).map_err(|()| format!("version `{text}` must be `2.3` or `2.3.1`"))?;
    let index = parse_index(&read_index(registry, id)?)?;
    if index.keys().any(|version| spec.matches(version)) {
        return Ok(Ok(()));
    }
    let mut have: Vec<(Ver, &String)> = index
        .keys()
        .filter_map(|v| parse_exact(v).ok().map(|p| (p, v)))
        .collect();
    have.sort();
    let have: Vec<&str> = have.iter().map(|(_, v)| v.as_str()).collect();
    Ok(Err(have.join(", ")))
}

fn load_catalog(
    cache: &mut HashMap<String, BTreeMap<String, Release>>,
    registry: &Registry,
    id: &str,
    span: Span,
) -> Result<BTreeMap<String, Release>, Diagnostic> {
    if let Some(hit) = cache.get(id) {
        return Ok(hit.clone());
    }
    let text = read_index(registry, id).map_err(|message| {
        Diagnostic::error(message, span).with_help(format!(
            "publish `{id}` to the registry, or check `[registry]`"
        ))
    })?;
    let index = parse_index(&text).map_err(|message| {
        Diagnostic::error(format!("registry index for `{id}` {message}"), span)
            .with_help("the index is written by `hex publish`")
    })?;
    cache.insert(id.to_string(), index.clone());
    Ok(index)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Ver {
    major: u64,
    minor: u64,
    patch: u64,
}

#[derive(Clone, Debug)]
enum Req {
    /// `1.2.3` is that version only.
    Exact(Ver),
    /// `2.3` is `>= 2.3.0, < 3.0.0` (D72). `0.2` is `>= 0.2.0, < 0.3.0`
    /// (D81).
    Range { low: Ver, high: Ver },
}

impl Req {
    fn matches(&self, version: &str) -> bool {
        let Ok(version) = parse_exact(version) else {
            return false;
        };
        match self {
            Req::Exact(exact) => version == *exact,
            Req::Range { low, high } => version >= *low && version < *high,
        }
    }
}

fn requirement(text: &str) -> Result<Req, ()> {
    let ver = parse_numbers(text)?;
    match ver.len() {
        3 => Ok(Req::Exact(Ver {
            major: ver[0],
            minor: ver[1],
            patch: ver[2],
        })),
        2 => {
            let low = Ver {
                major: ver[0],
                minor: ver[1],
                patch: 0,
            };
            let high = if low.major == 0 {
                Ver {
                    major: 0,
                    minor: low.minor.checked_add(1).ok_or(())?,
                    patch: 0,
                }
            } else {
                Ver {
                    major: low.major.checked_add(1).ok_or(())?,
                    minor: 0,
                    patch: 0,
                }
            };
            Ok(Req::Range { low, high })
        }
        _ => Err(()),
    }
}

fn parse_exact(text: &str) -> Result<Ver, ()> {
    let ver = parse_numbers(text)?;
    if ver.len() != 3 {
        return Err(());
    }
    Ok(Ver {
        major: ver[0],
        minor: ver[1],
        patch: ver[2],
    })
}

fn parse_numbers(text: &str) -> Result<Vec<u64>, ()> {
    if text.is_empty() {
        return Err(());
    }
    text.split('.')
        .map(|part| {
            if part.is_empty() || !part.chars().all(|c| c.is_ascii_digit()) {
                return Err(());
            }
            part.parse().map_err(|_| ())
        })
        .collect()
}

/// A value in `hex.lock` or an index: a string, or an inline table of
/// strings (D81).
#[derive(Debug, PartialEq)]
enum TomlValue {
    Str(String),
    Table(Vec<(String, String)>),
}

/// The fields of a small TOML file: those before the first `[[name]]`,
/// then those of each `[[name]]`. Only strings and inline tables of
/// strings, which is all `hex.lock` and an index hold.
type Fields = Vec<(String, TomlValue)>;

fn parse_toml(text: &str, array: &str) -> Result<(Fields, Vec<Fields>), String> {
    let (top, records) = parse_toml_arrays(text, &[array])?;
    Ok((top, records.into_iter().map(|(_, fields)| fields).collect()))
}

/// [`parse_toml`] for a file with more than one kind of `[[name]]`; each
/// record with the index in `arrays` of its name.
fn parse_toml_arrays(
    text: &str,
    arrays: &[&str],
) -> Result<(Fields, Vec<(usize, Fields)>), String> {
    let mut top = Vec::new();
    let mut records: Vec<(usize, Fields)> = Vec::new();
    for (number, raw) in text.lines().enumerate() {
        let at = |message: String| format!("line {}: {message}", number + 1);
        let line = raw.trim_start_matches('\u{feff}').trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') {
            let inner = line
                .strip_prefix("[[")
                .and_then(|rest| rest.split_once("]]"))
                .filter(|(_, rest)| rest.trim().is_empty() || rest.trim().starts_with('#'));
            let index = inner.and_then(|(name, _)| arrays.iter().position(|a| *a == name.trim()));
            match index {
                Some(index) => {
                    records.push((index, Vec::new()));
                    continue;
                }
                None => {
                    let names: Vec<String> = arrays
                        .iter()
                        .map(|array| format!("`[[{array}]]`"))
                        .collect();
                    return Err(at(format!("expected {}", names.join(" or "))));
                }
            }
        }
        let mut cursor = Cursor { text: line, i: 0 };
        let key = cursor.key().map_err(at)?;
        cursor.skip();
        if !cursor.eat('=') {
            return Err(at(format!("expected `=` after `{key}`")));
        }
        cursor.skip();
        let value = if cursor.peek() == Some('{') {
            TomlValue::Table(cursor.table().map_err(at)?)
        } else {
            TomlValue::Str(cursor.string().map_err(at)?)
        };
        cursor.skip();
        if !cursor.done() {
            return Err(at("expected the end of the line".to_string()));
        }
        let fields = records.last_mut().map_or(&mut top, |(_, fields)| fields);
        if fields.iter().any(|(k, _)| *k == key) {
            return Err(at(format!("`{key}` is written twice")));
        }
        fields.push((key, value));
    }
    Ok((top, records))
}

struct Cursor<'a> {
    text: &'a str,
    i: usize,
}

impl Cursor<'_> {
    fn peek(&self) -> Option<char> {
        self.text[self.i..].chars().next()
    }

    fn eat(&mut self, c: char) -> bool {
        if self.peek() == Some(c) {
            self.i += c.len_utf8();
            true
        } else {
            false
        }
    }

    fn skip(&mut self) {
        while self.peek().is_some_and(|c| c == ' ' || c == '\t') {
            self.i += 1;
        }
    }

    fn done(&self) -> bool {
        let rest = self.text[self.i..].trim();
        rest.is_empty() || rest.starts_with('#')
    }

    fn key(&mut self) -> Result<String, String> {
        if self.peek() == Some('"') {
            return self.string();
        }
        let start = self.i;
        while self
            .peek()
            .is_some_and(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            self.i += 1;
        }
        if self.i == start {
            return Err("expected a field name".to_string());
        }
        Ok(self.text[start..self.i].to_string())
    }

    fn string(&mut self) -> Result<String, String> {
        if !self.eat('"') {
            return Err("expected a string in double quotes".to_string());
        }
        let mut out = String::new();
        loop {
            let Some(c) = self.peek() else {
                return Err("the string has no closing `\"`".to_string());
            };
            self.i += c.len_utf8();
            match c {
                '"' => return Ok(out),
                '\\' => {
                    let Some(next) = self.peek() else {
                        return Err("the string has no closing `\"`".to_string());
                    };
                    self.i += next.len_utf8();
                    match next {
                        '"' => out.push('"'),
                        '\\' => out.push('\\'),
                        _ => return Err(format!("unknown escape `\\{next}`")),
                    }
                }
                c => out.push(c),
            }
        }
    }

    fn table(&mut self) -> Result<Vec<(String, String)>, String> {
        self.eat('{');
        let mut out = Vec::new();
        loop {
            self.skip();
            if self.eat('}') {
                return Ok(out);
            }
            if !out.is_empty() {
                if !self.eat(',') {
                    return Err("expected `,` or `}`".to_string());
                }
                self.skip();
            }
            let key = self.key()?;
            self.skip();
            if !self.eat('=') {
                return Err(format!("expected `=` after `{key}`"));
            }
            self.skip();
            out.push((key, self.string()?));
        }
    }
}

/// `text` as a TOML string.
pub(crate) fn toml_string(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

fn field<'f>(fields: &'f Fields, key: &str) -> Option<&'f TomlValue> {
    fields.iter().find(|(k, _)| k == key).map(|(_, v)| v)
}

fn string_field(fields: &Fields, key: &str, what: &str) -> Result<String, String> {
    match field(fields, key) {
        Some(TomlValue::Str(s)) => Ok(s.clone()),
        Some(TomlValue::Table(_)) => Err(format!("{what}: `{key}` must be a string")),
        None => Err(format!("{what} has no `{key}`")),
    }
}

fn check_fields(fields: &Fields, allowed: &[&str], what: &str) -> Result<(), String> {
    match fields.iter().find(|(k, _)| !allowed.contains(&k.as_str())) {
        Some((k, _)) => Err(format!("{what}: unknown field `{k}`")),
        None => Ok(()),
    }
}

fn parse_lock(text: &str) -> Result<Lock, String> {
    let (top, all) = parse_toml_arrays(text, &["package", "git"])?;
    check_fields(&top, &["manifest"], "the top")?;
    let manifest = string_field(&top, "manifest", "`hex.lock`")?;
    let mut packages = BTreeMap::new();
    let mut git: Vec<GitLocked> = Vec::new();
    for (_, record) in all.iter().filter(|(index, _)| *index == 1) {
        let entry = parse_git_record(record, text)?;
        if git.iter().any(|seen| {
            (&seen.git, &seen.dir, seen.kind, &seen.reference)
                == (&entry.git, &entry.dir, entry.kind, &entry.reference)
        }) {
            return Err(format!(
                "lists `{}` ({} `{}`) twice",
                entry.git,
                entry.kind.word(),
                entry.reference
            ));
        }
        git.push(entry);
    }
    let records: Vec<&Fields> = all
        .iter()
        .filter(|(index, _)| *index == 0)
        .map(|(_, fields)| fields)
        .collect();
    for record in records {
        check_fields(record, &["name", "version", "checksum"], "a `[[package]]`")?;
        let name = string_field(record, "name", "a `[[package]]`")?;
        let what = format!("package `{name}`");
        let version = string_field(record, "version", &what)?;
        let checksum = string_field(record, "checksum", &what)?;
        // What a build makes paths of (R15): a package id, and `x.y.z`.
        let line = |value: &str| {
            let quoted = format!("\"{value}\"");
            text.lines()
                .position(|l| l.contains(&quoted))
                .map_or(String::new(), |n| format!("line {}: ", n + 1))
        };
        if package_rel(&name).is_err() {
            return Err(format!(
                "{}`{name}` is not a package id, which is names separated by `/`",
                line(&name)
            ));
        }
        if !is_exact_version(&version) {
            return Err(format!(
                "{}{what} has the version `{version}`, which is not `x.y.z`",
                line(&version)
            ));
        }
        if checksum.len() != 64 || !checksum.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(format!(
                "{}{what} has a checksum that is not a sha256",
                line(&checksum)
            ));
        }
        if packages
            .insert(name.clone(), Solved { version, checksum })
            .is_some()
        {
            return Err(format!("lists `{name}` twice"));
        }
    }
    Ok(Lock {
        manifest,
        packages,
        git,
    })
}

/// A `[[git]]` of `hex.lock`; `text` is the file, for the line of a mistake.
fn parse_git_record(record: &Fields, text: &str) -> Result<GitLocked, String> {
    check_fields(
        record,
        &[
            "name", "git", "dir", "tag", "rev", "branch", "commit", "checksum",
        ],
        "a `[[git]]`",
    )?;
    let name = string_field(record, "name", "a `[[git]]`")?;
    let what = format!("git package `{name}`");
    let line = |value: &str| {
        let quoted = format!("\"{value}\"");
        text.lines()
            .position(|l| l.contains(&quoted))
            .map_or(String::new(), |n| format!("line {}: ", n + 1))
    };
    let git = string_field(record, "git", &what)?;
    let dir = match field(record, "dir") {
        Some(_) => {
            let dir = string_field(record, "dir", &what)?;
            Some(
                crate::git::normalize_dir(&dir)
                    .map_err(|e| format!("{}{what}: {e}", line(&dir)))?,
            )
        }
        None => None,
    };
    let mut refs = ["tag", "rev", "branch"]
        .iter()
        .filter(|key| field(record, key).is_some());
    let (Some(key), None) = (refs.next(), refs.next()) else {
        return Err(format!(
            "{what} has none or more than one of `tag`, `rev` and `branch`"
        ));
    };
    let kind = RefKind::parse(key).expect("one of the three");
    let reference = string_field(record, key, &what)?;
    let commit = string_field(record, "commit", &what)?;
    if !crate::git::is_sha(&commit) {
        return Err(format!(
            "{}{what} has a commit that is not 40 hexadecimal digits",
            line(&commit)
        ));
    }
    let checksum = string_field(record, "checksum", &what)?;
    if checksum.len() != 64 || !checksum.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(format!(
            "{}{what} has a checksum that is not a sha256",
            line(&checksum)
        ));
    }
    Ok(GitLocked {
        name,
        git,
        dir,
        kind,
        reference,
        commit,
        checksum,
    })
}

/// The error for a package `id` in the scope `hex/`, which no registry
/// and no cache is a source for (D136), whatever they hold.
fn compiler_scope(id: &str, span: Span) -> Option<Diagnostic> {
    let scope = crate::manifest::hex_scope(id)?;
    Some(
        Diagnostic::error(scope.message(id), span)
            .with_help(scope.help(id, "the package that lists it has to drop that dependency")),
    )
}

/// As [`compiler_scope`], for a caller that reports a line of text.
fn refuse_compiler_scope(id: &str) -> Result<(), String> {
    match crate::manifest::hex_scope(id) {
        Some(scope) => Err(scope.message(id)),
        None => Ok(()),
    }
}

fn read_index(registry: &Registry, id: &str) -> Result<String, String> {
    let rel = package_rel(id)?;
    refuse_compiler_scope(id)?;
    match registry {
        Registry::Dir(dir) => {
            let path = dir.join(&rel).join("index.toml");
            std::fs::read_to_string(&path)
                .map_err(|_| format!("registry has no package `{id}` (`{}`)", path.display()))
        }
        Registry::Url(base) => {
            let url = format!(
                "{}/{}/index.toml",
                base.trim_end_matches('/'),
                rel.display()
            );
            String::from_utf8(curl(&url)?)
                .map_err(|_| format!("the index at `{url}` is not UTF-8 text"))
        }
    }
}

fn read_archive(registry: &Registry, id: &str, version: &str) -> Result<Vec<u8>, String> {
    let rel = package_rel(id)?;
    refuse_compiler_scope(id)?;
    match registry {
        Registry::Dir(dir) => {
            let path = dir.join(&rel).join(format!("{version}.tar.gz"));
            std::fs::read(&path)
                .map_err(|_| format!("registry has no archive `{}`", path.display()))
        }
        Registry::Url(base) => curl(&format!(
            "{}/{}/{version}.tar.gz",
            base.trim_end_matches('/'),
            rel.display()
        )),
    }
}

/// The body at `url`, from `curl` on its standard output, so no file is
/// written where another user could have put a link. An `https://`
/// registry never follows a redirect to another protocol.
pub(crate) fn curl(url: &str) -> Result<Vec<u8>, String> {
    let protocol = if url.starts_with("file://") {
        "=file"
    } else {
        "=https"
    };
    let output = Command::new("curl")
        .args([
            "--fail",
            "--silent",
            "--show-error",
            "--location",
            "--globoff",
        ])
        .args(["--proto", protocol, "--proto-redir", protocol])
        .args(["--connect-timeout", "30", "--max-time", "600"])
        .arg("--")
        .arg(url)
        .output()
        .map_err(|e| format!("cannot run `curl`: {e}"))?;
    if output.status.success() {
        return Ok(output.stdout);
    }
    let err = String::from_utf8_lossy(&output.stderr);
    let err = err.trim();
    let detail = if err.is_empty() {
        format!("exit status {}", output.status)
    } else {
        err.to_string()
    };
    Err(format!("cannot download `{url}`: {detail}"))
}

/// What a package's archive holds: `hex.toml`, `src/` and, for a package
/// with `[native]`, its crate without `target/` (T108). Dotfiles are left
/// out, and files are listed in order, so the archive does not depend on
/// the order a directory is read in.
fn package_files(package: &Path, native: Option<&str>) -> Result<Vec<String>, String> {
    let mut files = vec!["hex.toml".to_string()];
    let mut dirs = vec!["src".to_string()];
    if let Some(native) = native {
        let native = native.trim_start_matches("./").trim_end_matches('/');
        if native.starts_with('/')
            || native
                .split('/')
                .any(|part| part == ".." || part.is_empty())
        {
            return Err(format!(
                "`[native] crate = \"{native}\"` must be a directory inside the package to publish it"
            ));
        }
        // With its `Cargo.lock`, so everyone builds the versions the
        // author built and tested (D119, R14).
        if !package.join(native).join("Cargo.lock").is_file() {
            let run = match package.join("src/main.hex").is_file() {
                true => "`hex build` once",
                false => "`hex test` once, with at least one test",
            };
            return Err(format!(
                "the native crate `{native}` has no `Cargo.lock`; run {run}, which writes it, \
                 then publish"
            ));
        }
        dirs.push(native.to_string());
    }
    for dir in dirs {
        for rel in files_under(&package.join(&dir))? {
            if is_published(&rel, dir != "src") {
                files.push(format!("{dir}/{rel}"));
            }
        }
    }
    files.sort();
    Ok(files)
}

/// Whether `hex publish` puts the file `rel` of a package's `src`, or of its
/// `native` crate, in the archive.
fn is_published(rel: &str, native: bool) -> bool {
    !rel.split('/').any(|part| part.starts_with('.')) && !(native && rel.starts_with("target/"))
}

/// The digest of all that is published of the native crate in `dir`, but for
/// `prebuilt/`, whose libraries were made of it: of each file its name and
/// its exact bytes. C code, `build.rs` and `Cargo.lock` make the library as
/// much as Rust does.
pub fn crate_digest(dir: &Path) -> Result<String, String> {
    let mut list = String::new();
    for rel in files_except(dir, &["target".to_string(), "prebuilt".to_string()])? {
        // Of a package that is its own crate, `hex build` writes this one.
        if is_published(&rel, true) && rel != "src/native.hex" {
            let bytes = std::fs::read(dir.join(&rel))
                .map_err(|e| format!("cannot read `{}`: {e}", dir.join(&rel).display()))?;
            list.push_str(&format!("{} {rel}\n", hex_encode(&sha256(&bytes))));
        }
    }
    Ok(hex_encode(&sha256(list.as_bytes())))
}

/// The files of the package in `dir` that its sources in `files` read
/// when building, with `Fs.embedText("x")`, `Fs.embedBytes("x")` and
/// `"x"->Fs.embedText`, as `hex publish` puts them in the archive (D326,
/// T447). They are found in the tokens, so a call in a comment is not
/// one; a path that is not a file in the package is left out, as the
/// build reports it.
fn embedded_files(dir: &Path, files: &[String]) -> Vec<String> {
    use hex_syntax::TokenKind as K;
    let Ok(root) = dir.canonicalize() else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for rel in files {
        if !(rel.starts_with("src/") && rel.ends_with(".hex")) {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(dir.join(rel)) else {
            continue;
        };
        let file = hex_syntax::SourceFile::new(rel.as_str(), text);
        let tokens = hex_syntax::lex(&file).tokens;
        let is = |i: usize, kind: K, text: Option<&str>| {
            tokens.get(i).is_some_and(|t| {
                t.kind == kind && text.is_none_or(|text| file.slice(t.span) == text)
            })
        };
        let embed = |i: usize| {
            is(i, K::UpperIdent, Some("Fs"))
                && is(i + 1, K::Dot, None)
                && (is(i + 2, K::LowerIdent, Some("embedText"))
                    || is(i + 2, K::LowerIdent, Some("embedBytes")))
        };
        let literal = |i: usize| is(i, K::String, None) || is(i, K::Template, None);
        for i in 0..tokens.len() {
            let at = if embed(i) && is(i + 3, K::LParen, None) && literal(i + 4) {
                i + 4
            } else if literal(i) && is(i + 1, K::Arrow, None) && embed(i + 2) {
                i
            } else {
                continue;
            };
            let path = hex_syntax::unquote(file.slice(tokens[at].span));
            let mut parts: Vec<&str> = Vec::new();
            let mut above = false;
            for part in path.split('/') {
                match part {
                    "" | "." => {}
                    ".." => above |= parts.pop().is_none(),
                    _ => parts.push(part),
                }
            }
            if path.starts_with('/') || parts.is_empty() || above {
                continue;
            }
            let rel = parts.join("/");
            let inside = (dir.join(&rel).canonicalize())
                .is_ok_and(|real| real.starts_with(&root) && real.is_file());
            if inside && !found.contains(&rel) {
                found.push(rel);
            }
        }
    }
    found
}

fn tar_create(
    package: &Path,
    archive: &Path,
    files: &[String],
    extras: &[(&Path, &[String])],
) -> Result<(), String> {
    let mut tar = Command::new("tar");
    tar.arg("-czf").arg(archive);
    // macOS tar would also store extended attributes, such as
    // `com.apple.provenance`, which GNU tar warns about as it extracts.
    if cfg!(target_os = "macos") {
        tar.arg("--no-xattrs");
        // Nor the time of day in the gzip header, which GNU tar leaves out:
        // the same files are the same archive, whenever it is made.
        tar.args(["--options", "gzip:!timestamp"]);
    }
    tar.arg("-C").arg(package).args(files);
    for (dir, added) in extras {
        tar.arg("-C").arg(dir).args(*added);
    }
    let status = tar
        // macOS tar would add `._` files with extended attributes.
        .env("COPYFILE_DISABLE", "1")
        .status()
        .map_err(|e| format!("cannot run `tar`: {e}"))?;
    if status.success() {
        clear_gzip_time(archive).map_err(|e| format!("cannot write `{}`: {e}", archive.display()))
    } else {
        Err(format!(
            "cannot archive `{}`: tar exited with {status}",
            package.display()
        ))
    }
}

/// Zeroes the time in the header of a gzip file, bytes 4 to 7 (RFC 1952),
/// where 0 says there is none. The `tar` of macOS writes when it ran, so the
/// same files would have another checksum a second later.
fn clear_gzip_time(archive: &Path) -> std::io::Result<()> {
    use std::io::{Seek, SeekFrom, Write};
    let mut file = std::fs::File::options().write(true).open(archive)?;
    file.seek(SeekFrom::Start(4))?;
    file.write_all(&[0; 4])
}

pub(crate) fn tar_extract(archive: &Path, dest: &Path) -> Result<(), String> {
    let status = Command::new("tar")
        .args(["-xzf"])
        .arg(archive)
        .arg("-C")
        .arg(dest)
        .status()
        .map_err(|e| format!("cannot run `tar`: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!(
            "cannot extract `{}`: tar exited with {status}",
            archive.display()
        ))
    }
}

pub(crate) fn cache_dir() -> Result<PathBuf, Diagnostic> {
    if let Some(dir) = std::env::var_os("HEX_CACHE") {
        return Ok(PathBuf::from(dir));
    }
    let home = std::env::var_os("HOME").ok_or_else(|| {
        Diagnostic::error("no home directory for the package cache", Span::empty(0))
            .with_help("set `HOME` or `HEX_CACHE`")
    })?;
    Ok(PathBuf::from(home).join(".hex").join("cache"))
}

pub(crate) fn is_exact_version(version: &str) -> bool {
    let mut parts = version.split('.');
    let ok = |part: Option<&str>| {
        part.is_some_and(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit()))
    };
    ok(parts.next()) && ok(parts.next()) && ok(parts.next()) && parts.next().is_none()
}

fn package_rel(id: &str) -> Result<PathBuf, String> {
    if id.is_empty() || id.starts_with('/') || id.ends_with('/') {
        return Err(format!("`{id}` is not a package id"));
    }
    let mut path = PathBuf::new();
    for segment in id.split('/') {
        // A segment starts with a letter and has no `.`, so it is never a
        // version, `index.toml` or an archive in the registry's layout.
        if !segment.starts_with(|c: char| c.is_ascii_alphabetic())
            || !segment
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return Err(format!(
                "`{id}` is not a package id; each part starts with a letter and has only \
                 letters, digits, `-` and `_`"
            ));
        }
        path.push(segment);
    }
    Ok(path)
}

fn parse_index(text: &str) -> Result<BTreeMap<String, Release>, String> {
    let (top, records) = parse_toml(text, "release")?;
    check_fields(&top, &[], "the top")?;
    let mut out = BTreeMap::new();
    for record in &records {
        check_fields(
            record,
            &["version", "checksum", "dependencies"],
            "a `[[release]]`",
        )?;
        let version = string_field(record, "version", "a `[[release]]`")?;
        if !is_exact_version(&version) {
            return Err(format!("`{version}` is not a version `x.y.z`"));
        }
        let what = format!("version `{version}`");
        let checksum = string_field(record, "checksum", &what)?;
        if checksum.len() != 64 || !checksum.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(format!("checksum of `{version}` is not 64 hex digits"));
        }
        let dependencies = match field(record, "dependencies") {
            None => Vec::new(),
            Some(TomlValue::Table(entries)) => entries.clone(),
            Some(TomlValue::Str(_)) => {
                return Err(format!("{what}: `dependencies` must be a table"));
            }
        };
        let release = Release {
            checksum,
            dependencies,
        };
        if out.insert(version.clone(), release).is_some() {
            return Err(format!("lists `{version}` twice"));
        }
    }
    Ok(out)
}

fn write_index(index: &BTreeMap<String, Release>) -> String {
    let mut versions: Vec<(Ver, &String)> = index
        .keys()
        .filter_map(|v| parse_exact(v).ok().map(|p| (p, v)))
        .collect();
    versions.sort();
    let mut out = String::from("# Written by `hex publish`: the published versions.\n");
    for (_, version) in versions {
        let release = &index[version];
        out.push_str(&format!(
            "\n[[release]]\nversion = {}\nchecksum = {}\n",
            toml_string(version),
            toml_string(&release.checksum)
        ));
        if !release.dependencies.is_empty() {
            let entries: Vec<String> = release
                .dependencies
                .iter()
                .map(|(name, req)| format!("{} = {}", toml_string(name), toml_string(req)))
                .collect();
            out.push_str(&format!("dependencies = {{ {} }}\n", entries.join(", ")));
        }
    }
    out
}

pub fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0xf) as usize] as char);
    }
    out
}

/// SHA-256 of `data` (FIPS 180-4).
pub fn sha256(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut msg = data.to_vec();
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in msg.chunks(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes(chunk[i * 4..i * 4 + 4].try_into().unwrap());
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let mut a = h;
        for i in 0..64 {
            let s1 = a[4].rotate_right(6) ^ a[4].rotate_right(11) ^ a[4].rotate_right(25);
            let ch = (a[4] & a[5]) ^ (!a[4] & a[6]);
            let t1 = a[7]
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a[0].rotate_right(2) ^ a[0].rotate_right(13) ^ a[0].rotate_right(22);
            let maj = (a[0] & a[1]) ^ (a[0] & a[2]) ^ (a[1] & a[2]);
            let t2 = s0.wrapping_add(maj);
            a[7] = a[6];
            a[6] = a[5];
            a[5] = a[4];
            a[4] = a[3].wrapping_add(t1);
            a[3] = a[2];
            a[2] = a[1];
            a[1] = a[0];
            a[0] = t1.wrapping_add(t2);
        }
        for i in 0..8 {
            h[i] = h[i].wrapping_add(a[i]);
        }
    }
    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_of_abc() {
        assert_eq!(
            hex_encode(&sha256(b"abc")),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn sha256_pads_across_blocks() {
        // FIPS 180-2 vectors: empty, 448 bits (padding needs a second
        // block), and a million `a`.
        assert_eq!(
            hex_encode(&sha256(b"")),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            hex_encode(&sha256(
                b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"
            )),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
        assert_eq!(
            hex_encode(&sha256(&vec![b'a'; 1_000_000])),
            "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"
        );
    }

    #[test]
    fn a_registry_is_not_read_for_the_hex_scope() {
        // The index is there, with a release; the name is refused before
        // any file is read, in any case of the scope.
        let dir = std::env::temp_dir().join(format!("hex-registry-scope-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let index = format!(
            "[[release]]\nversion = \"1.0.0\"\nchecksum = \"{}\"\n",
            "0".repeat(64)
        );
        for id in ["hex/mysql", "acme/mysql"] {
            std::fs::create_dir_all(dir.join(id)).unwrap();
            std::fs::write(dir.join(id).join("index.toml"), &index).unwrap();
        }
        let registry = Registry::Dir(dir.clone());
        assert_eq!(
            latest_version(&registry, "acme/mysql"),
            Ok("1.0.0".to_string())
        );
        for id in ["hex/mysql", "Hex/mysql", "hex/postgres"] {
            let refused = latest_version(&registry, id).unwrap_err();
            assert!(!refused.contains("registry has no package"), "{refused}");
            assert!(has_match(&registry, id, "1.0").is_err());
            assert!(read_archive(&registry, id, "1.0.0").is_err());
            let fetched = fetch(&registry, id, "1.0.0", Span::empty(0)).unwrap_err();
            assert_eq!(fetched.message, refused);
        }
        assert_eq!(
            latest_version(&registry, "hex/postgres").unwrap_err(),
            "`hex/postgres` is built into the compiler"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn requirements_match_compatible_versions() {
        let matches = |req: &str, version: &str| requirement(req).unwrap().matches(version);
        assert!(matches("2.3", "2.3.0"));
        assert!(matches("2.3", "2.9.4"));
        assert!(!matches("2.3", "2.2.9"));
        assert!(!matches("2.3", "3.0.0"));
        // `0.y` is compatible up to the next minor version (D81).
        assert!(matches("0.2", "0.2.7"));
        assert!(!matches("0.2", "0.3.0"));
        // Three numbers are that version only.
        assert!(matches("1.2.3", "1.2.3"));
        assert!(!matches("1.2.3", "1.2.4"));
        assert!(!matches("2.3", "2.3"));
        for bad in ["", "2", "2.x", "1.2.3.4", "-1.0", "2..3"] {
            assert!(requirement(bad).is_err(), "{bad}");
        }
        assert!(requirement(&format!("{}.0", u64::MAX)).is_err());
        // Versions compare as numbers, not as text.
        assert!(parse_exact("1.10.0").unwrap() > parse_exact("1.9.0").unwrap());
    }

    #[test]
    fn lock_and_index_are_toml() {
        let mut packages = BTreeMap::new();
        packages.insert(
            "acme/widget".to_string(),
            Solved {
                version: "1.2.3".to_string(),
                checksum: "a".repeat(64),
            },
        );
        let dir = std::env::temp_dir().join(format!("hex-lock-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("hex.lock");
        write_lock(&path, "m", &packages, &[]).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(
            text.contains("[[package]]\nname = \"acme/widget\"\n"),
            "{text}"
        );
        let lock = read_lock(&path).unwrap().unwrap();
        assert_eq!((lock.manifest.as_str(), lock.packages), ("m", packages));
        let _ = std::fs::remove_dir_all(&dir);

        let mut index = BTreeMap::new();
        index.insert(
            "1.10.0".to_string(),
            Release {
                checksum: "b".repeat(64),
                dependencies: vec![("acme/base".to_string(), "1.0".to_string())],
            },
        );
        index.insert(
            "1.9.0".to_string(),
            Release {
                checksum: "c".repeat(64),
                dependencies: Vec::new(),
            },
        );
        let text = write_index(&index);
        assert!(
            text.find("1.9.0").unwrap() < text.find("1.10.0").unwrap(),
            "{text}"
        );
        assert!(
            text.contains("dependencies = { \"acme/base\" = \"1.0\" }"),
            "{text}"
        );
        let parsed = parse_index(&text).unwrap();
        assert_eq!(parsed["1.10.0"].dependencies, index["1.10.0"].dependencies);
        assert!(parse_index("[1.0.0]\nchecksum = \"x\"\n").is_err());
        assert!(
            parse_index(&format!("{text}{text}")).is_err(),
            "a version twice"
        );
    }

    /// One release in a test registry: id, version, requirements.
    type TestRelease<'a> = (&'a str, &'a str, &'a [(&'a str, &'a str)]);

    /// A registry directory with these releases.
    fn registry(name: &str, releases: &[TestRelease<'_>]) -> (Registry, PathBuf) {
        let dir = std::env::temp_dir().join(format!("hex-solve-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut indexes: BTreeMap<&str, BTreeMap<String, Release>> = BTreeMap::new();
        for (id, version, deps) in releases {
            indexes.entry(id).or_default().insert(
                version.to_string(),
                Release {
                    checksum: digest(format!("{id}{version}").as_bytes()),
                    dependencies: deps
                        .iter()
                        .map(|(d, v)| (d.to_string(), v.to_string()))
                        .collect(),
                },
            );
        }
        for (id, index) in indexes {
            let path = dir.join(id);
            std::fs::create_dir_all(&path).unwrap();
            std::fs::write(path.join("index.toml"), write_index(&index)).unwrap();
        }
        (Registry::Dir(dir.clone()), dir)
    }

    fn root<'a>(id: &'a str, version: &'a str) -> RootReq<'a> {
        RootReq {
            id,
            version,
            span: Span::empty(0),
            origin: 0,
            package: "app",
        }
    }

    fn versions(solved: &BTreeMap<String, Solved>) -> Vec<(String, String)> {
        solved
            .iter()
            .map(|(id, s)| (id.clone(), s.version.clone()))
            .collect()
    }

    #[test]
    fn the_solver_tries_older_versions() {
        // The newest `extra` needs `base` 2.x, which the program rules out;
        // `extra` 1.0.0 works.
        let (reg, dir) = registry(
            "backtrack",
            &[
                ("extra", "1.0.0", &[("base", "1.0")]),
                ("extra", "1.1.0", &[("base", "2.0")]),
                ("base", "1.0.0", &[]),
                ("base", "1.4.0", &[]),
                ("base", "2.0.0", &[]),
            ],
        );
        let solved = solve(
            &reg,
            &[root("extra", "1.0"), root("base", "1.0")],
            Pins::None,
        )
        .unwrap();
        assert_eq!(
            versions(&solved),
            [
                ("base".into(), "1.4.0".into()),
                ("extra".into(), "1.0.0".into())
            ]
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_conflict_names_the_chain_and_the_versions() {
        let (reg, dir) = registry(
            "conflict",
            &[
                ("mid", "1.0.0", &[("tool", "1.0")]),
                ("tool", "1.0.0", &[("base", "2.0")]),
                ("base", "1.0.0", &[]),
                ("base", "2.0.0", &[]),
            ],
        );
        let error =
            solve(&reg, &[root("base", "1.0"), root("mid", "1.0")], Pins::None).unwrap_err();
        let d = error.diagnostic;
        assert_eq!(
            d.message,
            "no version of `base` satisfies every requirement"
        );
        let help = d.help.unwrap();
        assert!(help.contains("`app` requires `1.0`"), "{help}");
        assert!(
            help.contains("`app` → `mid` 1.0.0 → `tool` 1.0.0 requires `2.0`"),
            "{help}"
        );
        assert!(help.contains("the registry has 1.0.0, 2.0.0"), "{help}");

        let error = solve(&reg, &[root("base", "5.0")], Pins::None).unwrap_err();
        assert_eq!(
            error.diagnostic.message,
            "no published version of `base` matches `5.0`"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_changed_manifest_keeps_the_locked_versions_that_still_fit() {
        let (reg, dir) = registry(
            "prefer",
            &[
                ("greet", "1.0.0", &[]),
                ("greet", "1.3.0", &[]),
                ("other", "2.0.0", &[]),
            ],
        );
        let mut pins = BTreeMap::new();
        pins.insert(
            "greet".to_string(),
            Solved {
                version: "1.0.0".to_string(),
                checksum: digest(b"greet1.0.0"),
            },
        );
        let solved = solve(
            &reg,
            &[root("greet", "1.0"), root("other", "2.0")],
            Pins::Prefer(&pins),
        )
        .unwrap();
        assert_eq!(solved["greet"].version, "1.0.0", "not upgraded to 1.3.0");
        // A version the registry changed is refused, also then.
        pins.get_mut("greet").unwrap().checksum = "0".repeat(64);
        let error = solve(&reg, &[root("greet", "1.0")], Pins::Prefer(&pins)).unwrap_err();
        assert!(
            error
                .diagnostic
                .message
                .contains("does not match the registry"),
            "{:?}",
            error.diagnostic
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn an_extracted_tree_is_checked_without_cargos_output() {
        // R15: the files of an extracted package are checked against what
        // was extracted, but for cargo's `target/` of its native crate,
        // which is not walked at all; a tree found unchanged is not read
        // again until a file's size or time differs.
        let dir = std::env::temp_dir().join(format!("hex-tree-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::create_dir_all(dir.join("ffi/src")).unwrap();
        std::fs::write(
            dir.join("hex.toml"),
            "[package]\nname = \"p\"\nversion = \"1.0.0\"\nhex = \"0.1\"\n\n[native]\ncrate = \"ffi\"\n",
        )
        .unwrap();
        std::fs::write(dir.join("src/a.hex"), "pub let a = 1\n").unwrap();
        std::fs::write(dir.join("ffi/src/lib.rs"), "// lib\n").unwrap();
        std::fs::write(dir.join("ffi/Cargo.lock"), "# lock\n").unwrap();
        write_tree(&dir).unwrap();
        assert_eq!(check_tree(&dir), Ok(()));
        assert_eq!(locked_native(&dir), Some(true));
        // What a build writes: cargo's output, and the bindings.
        std::fs::create_dir_all(dir.join("ffi/target/debug")).unwrap();
        std::fs::write(dir.join("ffi/target/debug/lib.a"), "built").unwrap();
        std::fs::write(dir.join("src/native.hex"), "// bindings\n").unwrap();
        assert_eq!(check_tree(&dir), Ok(()));
        let files = files_except(&dir, &["ffi/target".to_string()]).unwrap();
        assert!(
            !files.iter().any(|f| f.starts_with("ffi/target")),
            "{files:?}"
        );
        // The lock came with the archive: it may not change.
        std::fs::write(dir.join("ffi/Cargo.lock"), "# another lock\n").unwrap();
        assert_eq!(
            check_tree(&dir),
            Err("`ffi/Cargo.lock` was changed".to_string())
        );
        std::fs::write(dir.join("ffi/Cargo.lock"), "# lock\n").unwrap();
        assert_eq!(check_tree(&dir), Ok(()));
        std::fs::write(dir.join("src/a.hex"), "pub let a = 22\n").unwrap();
        assert_eq!(check_tree(&dir), Err("`src/a.hex` was changed".to_string()));
        std::fs::write(dir.join("src/extra.hex"), "").unwrap();
        std::fs::write(dir.join("src/a.hex"), "pub let a = 1\n").unwrap();
        assert_eq!(
            check_tree(&dir),
            Err("`src/extra.hex` was added".to_string())
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
