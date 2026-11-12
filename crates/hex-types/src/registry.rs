//! A static package registry (D72, T104).
//!
//! A registry is a directory, or the same files over HTTPS:
//!
//! ```text
//! <registry>/<package-id>/index.toml
//! <registry>/<package-id>/<version>.tar.gz
//! ```
//!
//! `index.toml` has one section per exact version (`1.2.3`, not a range).
//! The archive is `hex.toml` and `src/` at its root. `hex publish` writes
//! both. A download is stored under the user cache and never replaced;
//! every use checks the archive's sha256 against the index.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::process::Command;

use hex_syntax::{Diagnostic, Span};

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
/// `id` is the registry name (`hex/postgres`); it defaults to the package
/// name when empty. The same version with the same checksum is already
/// published. A different checksum for that version is an error.
pub fn publish(dir: &Path, registry: &Path, id: Option<&str>) -> Result<String, String> {
    let manifest_path = dir.join("hex.toml");
    let text = std::fs::read_to_string(&manifest_path)
        .map_err(|e| format!("cannot read `{}`: {e}", manifest_path.display()))?;
    let parsed = crate::manifest::parse(&text).map_err(|diagnostics| {
        diagnostics
            .into_iter()
            .map(|d| d.primary.message)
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
    let mut dependencies = Vec::new();
    for dep in &parsed.dependencies {
        match &dep.source {
            crate::manifest::DepSource::Path { .. } => {
                return Err(format!(
                    "cannot publish `{}`: dependency `{}` is a path; depend on a version instead",
                    id, dep.key
                ));
            }
            crate::manifest::DepSource::Version { version, .. } => {
                if requirement(version).is_err() {
                    return Err(format!(
                        "dependency `{}` version `{version}` must be `2.3` or `2.3.1`",
                        dep.key
                    ));
                }
                dependencies.push((dep.key.clone(), version.clone()));
            }
        }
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
    tar_create(dir, &tmp)?;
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
    let archive = cache.join(format!("{version}.tar.gz"));
    let extracted = cache.join(version);
    if archive.is_file() {
        let bytes = std::fs::read(&archive).map_err(|e| {
            Diagnostic::error(format!("cannot read `{}`: {e}", archive.display()), span)
                .with_help("the cache is left as it is; remove that file to fetch it again")
        })?;
        let found = hex_encode(&sha256(&bytes));
        if found != release.checksum {
            return Err(Diagnostic::error(
                format!("cached `{id}` {version} does not match the registry checksum"),
                span,
            )
            .with_label(format!("`{}` was not changed", archive.display()))
            .with_help("the cache is never rewritten; remove that file to fetch it again"));
        }
    } else {
        let bytes = read_archive(registry, id, version).map_err(|message| {
            Diagnostic::error(message, span).with_help(format!(
                "the index lists `{version}`, but its archive is missing"
            ))
        })?;
        let found = hex_encode(&sha256(&bytes));
        if found != release.checksum {
            return Err(Diagnostic::error(
                format!("checksum of `{id}` {version} does not match the registry"),
                span,
            )
            .with_label(format!("sha256 is `{found}`"))
            .with_help("the index and the archive disagree; publish the package again"));
        }
        let partial = cache.join(format!("{version}.tar.gz.partial"));
        std::fs::write(&partial, &bytes).map_err(|e| {
            Diagnostic::error(format!("cannot write `{}`: {e}", partial.display()), span)
                .with_help("set `HEX_CACHE` to a directory that can be written")
        })?;
        if archive.is_file() {
            let _ = std::fs::remove_file(&partial);
        } else if let Err(e) = std::fs::rename(&partial, &archive) {
            let _ = std::fs::remove_file(&partial);
            return Err(Diagnostic::error(
                format!("cannot store `{}`: {e}", archive.display()),
                span,
            )
            .with_help("set `HEX_CACHE` to a directory that can be written"));
        }
    }
    if !extracted.join("hex.toml").is_file() {
        if extracted.exists() {
            return Err(Diagnostic::error(
                format!("cached `{id}` {version} has no `hex.toml`"),
                span,
            )
            .with_help(format!(
                "the cache is never rewritten; remove `{}` to extract it again",
                extracted.display()
            )));
        }
        std::fs::create_dir_all(&extracted).map_err(|e| {
            Diagnostic::error(
                format!("cannot create `{}`: {e}", extracted.display()),
                span,
            )
            .with_help("set `HEX_CACHE` to a directory that can be written")
        })?;
        tar_extract(&archive, &extracted).map_err(|message| {
            Diagnostic::error(message, span)
                .with_help("the archive should contain `hex.toml` and `src/`")
        })?;
    }
    Ok(extracted)
}

/// One package at the exact version the solver chose (T105).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Solved {
    pub version: String,
    pub checksum: String,
}

/// A requirement from the root manifest: package id, version text, span.
pub struct RootReq<'a> {
    pub id: &'a str,
    pub version: &'a str,
    pub span: Span,
}

/// The newest version that satisfies every requirement, with one version
/// per package. `pins` forces those exact versions (from `hex.lock`).
pub fn solve(
    registry: &Registry,
    roots: &[RootReq<'_>],
    pins: Option<&BTreeMap<String, Solved>>,
) -> Result<BTreeMap<String, Solved>, Diagnostic> {
    let mut catalogs: HashMap<String, BTreeMap<String, Release>> = HashMap::new();
    let mut chosen: BTreeMap<String, Solved> = BTreeMap::new();
    for _ in 0..32 {
        let mut needs: HashMap<String, Vec<Need>> = HashMap::new();
        for root in roots {
            needs.entry(root.id.to_string()).or_default().push(Need {
                spec: requirement(root.version).map_err(|_| {
                    Diagnostic::error(
                        format!("version `{}` must be `2.3` or `2.3.1`", root.version),
                        root.span,
                    )
                    .with_help("`2.3` means the newest `2.3.0` or later before `3.0.0`")
                })?,
                because: format!("this package requires `{}`", root.version),
                span: root.span,
            });
        }
        for (id, solved) in &chosen {
            let catalog = load_catalog(&mut catalogs, registry, id, Span::empty(0))?;
            let Some(release) = catalog.get(&solved.version) else {
                continue;
            };
            for (dep, req) in &release.dependencies {
                let spec = requirement(req).map_err(|_| {
                    Diagnostic::error(
                        format!("`{id}` {} depends on `{dep}` version `{req}`, which is not `2.3` or `2.3.1`", solved.version),
                        Span::empty(0),
                    )
                    .with_help("publish that package again with a version requirement")
                })?;
                needs.entry(dep.clone()).or_default().push(Need {
                    spec,
                    because: format!("`{id}` {} requires `{req}`", solved.version),
                    span: roots
                        .first()
                        .map(|r| r.span)
                        .unwrap_or_else(|| Span::empty(0)),
                });
            }
        }
        let mut next = BTreeMap::new();
        for (id, needs) in &needs {
            let span = needs
                .first()
                .map(|n| n.span)
                .unwrap_or_else(|| Span::empty(0));
            let catalog = load_catalog(&mut catalogs, registry, id, span)?;
            if let Some(pin) = pins.and_then(|pins| pins.get(id)) {
                let Some(release) = catalog.get(&pin.version) else {
                    return Err(Diagnostic::error(
                        format!(
                            "`hex.lock` lists `{id}` {}, which the registry does not have",
                            pin.version
                        ),
                        span,
                    )
                    .with_help("delete `hex.lock` if the registry was rebuilt"));
                };
                if release.checksum != pin.checksum {
                    return Err(Diagnostic::error(
                        format!("`hex.lock` checksum for `{id}` {} does not match the registry", pin.version),
                        span,
                    )
                    .with_help("the lockfile is not updated when the registry disagrees; delete `hex.lock` to resolve again"));
                }
                if !needs.iter().all(|need| need.spec.matches(&pin.version)) {
                    return Err(conflict(id, &pin.version, needs));
                }
                next.insert(id.clone(), pin.clone());
                continue;
            }
            let Some(version) = newest(&catalog, needs) else {
                return Err(conflict(id, "", needs));
            };
            let release = &catalog[&version];
            next.insert(
                id.clone(),
                Solved {
                    version,
                    checksum: release.checksum.clone(),
                },
            );
        }
        if let Some(pins) = pins {
            for id in needs.keys() {
                if !pins.contains_key(id) {
                    let span = needs[id]
                        .first()
                        .map(|n| n.span)
                        .unwrap_or_else(|| Span::empty(0));
                    return Err(Diagnostic::error(format!("`hex.lock` has no `{id}`"), span)
                        .with_help("delete `hex.lock` to resolve versions again"));
                }
            }
        }
        if next == chosen {
            return Ok(chosen);
        }
        chosen = next;
    }
    Err(Diagnostic::error(
        "cannot decide one version for every package",
        roots
            .first()
            .map(|r| r.span)
            .unwrap_or_else(|| Span::empty(0)),
    )
    .with_help("the requirements keep changing the version of a package they depend on"))
}

/// `hex.lock` beside `hex.toml`: the manifest's checksum and one exact
/// version per package (T105).
#[derive(Clone, Debug)]
pub struct Lock {
    pub manifest: String,
    pub packages: BTreeMap<String, Solved>,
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
) -> Result<(), String> {
    let mut out = format!("manifest = \"{manifest}\"\n\n");
    for (id, solved) in packages {
        out.push('[');
        out.push_str(id);
        out.push_str("]\n");
        out.push_str("version = \"");
        out.push_str(&solved.version);
        out.push_str("\"\nchecksum = \"");
        out.push_str(&solved.checksum);
        out.push_str("\"\n\n");
    }
    std::fs::write(path, out).map_err(|e| format!("cannot write `{}`: {e}", path.display()))
}

struct Need {
    spec: Req,
    because: String,
    span: Span,
}

fn conflict(id: &str, locked: &str, needs: &[Need]) -> Diagnostic {
    let span = needs
        .first()
        .map(|n| n.span)
        .unwrap_or_else(|| Span::empty(0));
    let why: Vec<&str> = needs.iter().map(|n| n.because.as_str()).collect();
    let why = why.join("; ");
    let message = if locked.is_empty() {
        format!("no version of `{id}` satisfies every requirement")
    } else {
        format!("`{id}` is locked at {locked}, which does not satisfy every requirement")
    };
    Diagnostic::error(message, span)
        .with_label("these requirements do not overlap")
        .with_help(why)
}

fn newest(catalog: &BTreeMap<String, Release>, needs: &[Need]) -> Option<String> {
    let mut best: Option<(Ver, String)> = None;
    for version in catalog.keys() {
        if needs.iter().all(|need| need.spec.matches(version)) {
            let Ok(parsed) = parse_exact(version) else {
                continue;
            };
            if best.as_ref().is_none_or(|(have, _)| parsed > *have) {
                best = Some((parsed, version.clone()));
            }
        }
    }
    best.map(|(_, version)| version)
}

/// The newest `x.y.z` published for `id`.
pub fn latest_version(registry: &Registry, id: &str) -> Result<String, String> {
    let index = parse_index(&read_index(registry, id)?)?;
    newest(&index, &[]).ok_or_else(|| format!("`{id}` has no published versions"))
}

/// Whether `text` (`2.3` or `2.3.1`) matches a published version of `id`.
pub fn has_match(registry: &Registry, id: &str, text: &str) -> Result<bool, String> {
    let spec =
        requirement(text).map_err(|_| format!("version `{text}` must be `2.3` or `2.3.1`"))?;
    let index = parse_index(&read_index(registry, id)?)?;
    Ok(index.keys().any(|version| spec.matches(version)))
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

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Ver {
    major: u64,
    minor: u64,
    patch: u64,
}

enum Req {
    /// `1.2.3` is that version only.
    Exact(Ver),
    /// `2.3` is `>= 2.3.0, < 3.0.0` (D72). `0.2` is `>= 0.2.0, < 0.3.0`.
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
                    minor: low.minor + 1,
                    patch: 0,
                }
            } else {
                Ver {
                    major: low.major + 1,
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

fn parse_lock(text: &str) -> Result<Lock, String> {
    let mut manifest = None;
    let mut current: Option<String> = None;
    let mut version = None;
    let mut checksum = None;
    let mut packages = BTreeMap::new();
    let flush = |packages: &mut BTreeMap<String, Solved>,
                 current: &mut Option<String>,
                 version: &mut Option<String>,
                 checksum: &mut Option<String>|
     -> Result<(), String> {
        let Some(id) = current.take() else {
            return Ok(());
        };
        let version = version
            .take()
            .ok_or_else(|| format!("`{id}` has no version"))?;
        let checksum = checksum
            .take()
            .ok_or_else(|| format!("`{id}` has no checksum"))?;
        packages.insert(id, Solved { version, checksum });
        Ok(())
    };
    for (number, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            flush(&mut packages, &mut current, &mut version, &mut checksum)?;
            current = Some(name.trim().to_string());
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            return Err(format!("line {}: expected `field = \"value\"`", number + 1));
        };
        let key = key.trim();
        let value = value.trim().trim_matches('"').to_string();
        if current.is_none() && key == "manifest" {
            manifest = Some(value);
            continue;
        }
        match key {
            "version" => version = Some(value),
            "checksum" => checksum = Some(value),
            _ => return Err(format!("line {}: unknown field `{key}`", number + 1)),
        }
    }
    flush(&mut packages, &mut current, &mut version, &mut checksum)?;
    let manifest = manifest.ok_or("has no `manifest` checksum")?;
    Ok(Lock { manifest, packages })
}

fn read_index(registry: &Registry, id: &str) -> Result<String, String> {
    let rel = package_rel(id)?;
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
            let tmp = std::env::temp_dir().join(format!(
                "hex-index-{}-{}.toml",
                std::process::id(),
                id.replace('/', "_")
            ));
            curl(&url, &tmp)?;
            let text = std::fs::read_to_string(&tmp)
                .map_err(|e| format!("cannot read `{}`: {e}", tmp.display()))?;
            let _ = std::fs::remove_file(&tmp);
            Ok(text)
        }
    }
}

fn read_archive(registry: &Registry, id: &str, version: &str) -> Result<Vec<u8>, String> {
    let rel = package_rel(id)?;
    match registry {
        Registry::Dir(dir) => {
            let path = dir.join(&rel).join(format!("{version}.tar.gz"));
            std::fs::read(&path)
                .map_err(|_| format!("registry has no archive `{}`", path.display()))
        }
        Registry::Url(base) => {
            let url = format!(
                "{}/{}/{version}.tar.gz",
                base.trim_end_matches('/'),
                rel.display()
            );
            let tmp = std::env::temp_dir().join(format!(
                "hex-archive-{}-{}-{version}.tar.gz",
                std::process::id(),
                id.replace('/', "_")
            ));
            curl(&url, &tmp)?;
            let bytes =
                std::fs::read(&tmp).map_err(|e| format!("cannot read `{}`: {e}", tmp.display()))?;
            let _ = std::fs::remove_file(&tmp);
            Ok(bytes)
        }
    }
}

fn curl(url: &str, dest: &Path) -> Result<(), String> {
    let output = Command::new("curl")
        .args(["-fsSL", "--output"])
        .arg(dest)
        .arg(url)
        .output()
        .map_err(|e| format!("cannot run `curl`: {e}"))?;
    if output.status.success() {
        return Ok(());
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

fn tar_create(package: &Path, archive: &Path) -> Result<(), String> {
    let status = Command::new("tar")
        .args(["-czf"])
        .arg(archive)
        .arg("-C")
        .arg(package)
        .args(["hex.toml", "src"])
        .status()
        .map_err(|e| format!("cannot run `tar`: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!(
            "cannot archive `{}`: tar exited with {status}",
            package.display()
        ))
    }
}

fn tar_extract(archive: &Path, dest: &Path) -> Result<(), String> {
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

fn cache_dir() -> Result<PathBuf, Diagnostic> {
    if let Some(dir) = std::env::var_os("HEX_CACHE") {
        return Ok(PathBuf::from(dir));
    }
    let home = std::env::var_os("HOME").ok_or_else(|| {
        Diagnostic::error("no home directory for the package cache", Span::empty(0))
            .with_help("set `HOME` or `HEX_CACHE`")
    })?;
    Ok(PathBuf::from(home).join(".hex").join("cache"))
}

fn is_exact_version(version: &str) -> bool {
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
        if segment.is_empty()
            || segment == "."
            || segment == ".."
            || !segment
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
        {
            return Err(format!("`{id}` is not a package id"));
        }
        path.push(segment);
    }
    Ok(path)
}

fn parse_index(text: &str) -> Result<BTreeMap<String, Release>, String> {
    let mut out = BTreeMap::new();
    let mut version: Option<String> = None;
    let mut checksum = None;
    let mut dependencies = Vec::new();
    let flush = |out: &mut BTreeMap<String, Release>,
                 version: &mut Option<String>,
                 checksum: &mut Option<String>,
                 dependencies: &mut Vec<(String, String)>|
     -> Result<(), String> {
        let Some(version) = version.take() else {
            return Ok(());
        };
        let checksum = checksum
            .take()
            .ok_or_else(|| format!("version `{version}` has no checksum"))?;
        if checksum.len() != 64 || !checksum.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(format!("checksum of `{version}` is not 64 hex digits"));
        }
        out.insert(
            version,
            Release {
                checksum,
                dependencies: std::mem::take(dependencies),
            },
        );
        Ok(())
    };
    for (number, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            flush(&mut out, &mut version, &mut checksum, &mut dependencies)?;
            let name = name.trim();
            if !is_exact_version(name) {
                return Err(format!(
                    "line {}: `{name}` is not a version `x.y.z`",
                    number + 1
                ));
            }
            version = Some(name.to_string());
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            return Err(format!("line {}: expected `field = \"value\"`", number + 1));
        };
        let key = key.trim();
        let value = value.trim().trim_matches('"').to_string();
        match key {
            "checksum" => checksum = Some(value),
            "dependencies" => {
                dependencies =
                    parse_dependencies(&value).map_err(|e| format!("line {}: {e}", number + 1))?;
            }
            _ => {
                return Err(format!("line {}: unknown field `{key}`", number + 1));
            }
        }
    }
    flush(&mut out, &mut version, &mut checksum, &mut dependencies)?;
    Ok(out)
}

fn parse_dependencies(text: &str) -> Result<Vec<(String, String)>, String> {
    if text.is_empty() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for token in text.split_whitespace() {
        let Some((name, version)) = token.rsplit_once('@') else {
            return Err(format!("dependency `{token}` is not `name@version`"));
        };
        if name.is_empty() || version.is_empty() {
            return Err(format!("dependency `{token}` is not `name@version`"));
        }
        out.push((name.to_string(), version.to_string()));
    }
    Ok(out)
}

fn write_index(index: &BTreeMap<String, Release>) -> String {
    let mut out = String::new();
    for (version, release) in index {
        out.push('[');
        out.push_str(version);
        out.push_str("]\n");
        out.push_str("checksum = \"");
        out.push_str(&release.checksum);
        out.push_str("\"\n");
        if !release.dependencies.is_empty() {
            out.push_str("dependencies = \"");
            for (i, (name, version)) in release.dependencies.iter().enumerate() {
                if i > 0 {
                    out.push(' ');
                }
                out.push_str(name);
                out.push('@');
                out.push_str(version);
            }
            out.push_str("\"\n");
        }
        out.push('\n');
    }
    out
}

fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0xf) as usize] as char);
    }
    out
}

/// SHA-256 of `data` (FIPS 180-4).
fn sha256(data: &[u8]) -> [u8; 32] {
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
}
