//! `hex.toml` (D45, T57, T103).
//!
//! A small subset of TOML: comments, quoted strings, one field per line,
//! and an inline table on a dependency line. `[package]` needs `name`,
//! `version` and `hex`. `[dependencies]` names other packages, either as
//! a version (`"acme/greet" = "2.3"`, which needs a registry) or as a
//! directory (`left = { path = "../left" }`). `as` chooses the module name
//! when the default one collides (D73). `[modules]` gives a built-in
//! module another name (`HexHttp = "hex/http"`, D138). `[build]` says what
//! goes into the binary: `tzdata = true` adds the time zone database
//! (T165, D107). The scope `hex/` belongs to the compiler, so no
//! dependency is in it (D136).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use hex_syntax::{Diagnostic, SourceFile, Span};

use crate::loader::{module_name, BuiltInName, DepRoot, Modules, Mounts};
use crate::stdlib;
use crate::suggest::closest;

/// The language edition `hex.toml` may pin (reference §13).
pub const LANGUAGE: &str = "0.1";

/// A dependency line that names a package on disk.
#[derive(Clone, Debug)]
pub struct DepDecl {
    pub key: String,
    pub key_span: Span,
    /// The module it is imported as (D73).
    pub module: String,
    pub source: DepSource,
}

/// A path on disk, or an exact version in a registry (T104).
#[derive(Clone, Debug)]
pub enum DepSource {
    Path { path: String, span: Span },
    Version { version: String, span: Span },
}

/// A `[modules]` line: a built-in module under another name (D138).
#[derive(Clone, Debug)]
pub struct ModuleDecl {
    /// The name the package uses: `HexHttp`.
    pub name: String,
    pub name_span: Span,
    /// The built-in module by its usual name: `Http` for `"hex/http"`.
    pub module: String,
}

/// What `[package]`, `[dependencies]` and `[modules]` say. Path
/// dependencies are not loaded yet; [`mounts`] does that.
#[derive(Clone, Debug)]
pub struct Parsed {
    pub name: String,
    /// `[package].version`, which may be empty when the field was rejected.
    pub version: String,
    pub dependencies: Vec<DepDecl>,
    /// `[modules]`: the built-in modules this package gives another name.
    pub modules: Vec<ModuleDecl>,
    /// `[registry]`, if the file has one (T104).
    pub registry: Option<RegistryDecl>,
    /// `[native] crate`, the Cargo package directory relative to this
    /// file, if the section is present (T108).
    pub native: Option<String>,
    /// `[build] tzdata = true`: the binary carries a copy of the time zone
    /// database (T165, D107).
    pub tzdata: bool,
}

/// `path` is a directory; `url` is `https://` or `file://`.
#[derive(Clone, Debug)]
pub struct RegistryDecl {
    pub path: Option<(String, Span)>,
    pub url: Option<(String, Span)>,
}

/// Why a name in the scope `hex/` is no package (D136): the scope belongs
/// to the compiler, so the name is a module it ships, or nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HexScope {
    /// `hex/postgres`: the built-in module `Postgres`.
    BuiltIn(&'static str),
    /// `hex/array`: the core module `Array`, which has no path.
    Core(String),
    /// `hex/test`: `Test`, a module of test files, which has no path.
    Tests(&'static str),
    /// `hex/mysql`: no module, with the path of a built-in one close to it.
    Unknown(Option<&'static str>),
}

/// What `id`, the name of a package, is in the scope `hex/`; `None` for a
/// name in another scope or in none. The scope is read without case, as
/// some file systems would read a registry's directories.
pub fn hex_scope(id: &str) -> Option<HexScope> {
    let (scope, rest) = id.split_once('/')?;
    if !scope.eq_ignore_ascii_case("hex") {
        return None;
    }
    if let Some(module) = stdlib::built_in(id) {
        return Some(HexScope::BuiltIn(module));
    }
    if let Some(module) = stdlib::test_only(id) {
        return Some(HexScope::Tests(module));
    }
    let core = module_name(rest);
    if !rest.contains('/') && is_core_name(&core) {
        return Some(HexScope::Core(core));
    }
    Some(HexScope::Unknown(closest(id, stdlib::paths())))
}

impl HexScope {
    /// The error for `id` where a package is named.
    pub fn message(&self, id: &str) -> String {
        match self {
            HexScope::BuiltIn(_) => format!("`{id}` is built into the compiler"),
            HexScope::Core(module) => {
                format!("`{id}` is not a package: `{module}` is a core module")
            }
            HexScope::Tests(module) => {
                format!("`{id}` is not a package: `{module}` is built in, for test files")
            }
            HexScope::Unknown(_) => format!(
                "the `hex/` scope belongs to the compiler, which has no built-in module `{id}`"
            ),
        }
    }

    /// What to do about it. `fix` is the step where the name was written:
    /// `remove this line` in `[dependencies]`.
    pub fn help(&self, id: &str, fix: &str) -> String {
        let by_name = |module: &str| {
            format!("`{module}` is used by its name, and needs no line in `hex.toml`")
        };
        match self {
            HexScope::BuiltIn(module) => format!("{fix}; {}", by_name(module)),
            HexScope::Core(module) => format!("{fix}; {}", by_name(module)),
            HexScope::Tests(module) => format!(
                "{fix}; `{module}` is used by its name in a `.test.hex` file, and needs no \
                 line in `hex.toml`"
            ),
            HexScope::Unknown(Some(near)) => {
                let module = stdlib::built_in(near).unwrap_or_default();
                format!("{fix}; did you mean `{near}`? {}", by_name(module))
            }
            HexScope::Unknown(None) => {
                let rest = id.split_once('/').map_or(id, |(_, rest)| rest);
                format!(
                    "{fix}; a package from a registry has a scope of its own, as in \
                     `acme/{rest}`, and the standard library reference lists the built-in \
                     modules"
                )
            }
        }
    }
}

/// One `hex.toml` and the errors in it.
pub struct ManifestFile {
    pub file: SourceFile,
    pub diagnostics: Vec<Diagnostic>,
}

/// Parses `text` of one `hex.toml`. A version dependency is an error: the
/// registry is not built yet (T104).
pub fn parse(text: &str) -> Result<Parsed, Vec<Diagnostic>> {
    let mut parser = Parser::new(text);
    while parser.i < parser.text.len() {
        parser.skip_ws_and_comments();
        if parser.i >= parser.text.len() {
            break;
        }
        let before = parser.i;
        if parser.peek() == Some('[') {
            parser.parse_section();
        } else if parser.section == Section::Skip {
            parser.skip_line();
        } else {
            parser.assignment();
        }
        if parser.i == before {
            parser.bump();
        }
    }
    parser.finish()
}

/// What the package in `dir` adds to the names of its modules: its
/// manifest is `file`, which says `parsed`. The dependency packages are
/// mounted, each once, the first time it is reached, and every package's
/// `[modules]` names are kept for that package. A cycle, a missing
/// package, or two modules with one name is an error.
///
/// For an editor (`editor`), versions come from `hex.lock` and packages
/// from the cache only: nothing is downloaded or written, as a check runs
/// on every change.
pub fn mounts(
    dir: &Path,
    file: &SourceFile,
    parsed: &Parsed,
    editor: bool,
) -> Result<Mounts, Vec<ManifestFile>> {
    let name = parsed.name.as_str();
    let deps = parsed.dependencies.as_slice();
    let registry = parsed.registry.as_ref();
    let mut errors = Vec::new();
    let mut out = Vec::new();
    let mut seen: HashMap<PathBuf, u32> = HashMap::new();
    let mut next = 1u32;
    let root = match dir.canonicalize() {
        Ok(dir) => dir,
        Err(e) => {
            errors.push(ManifestFile {
                file: file.clone(),
                diagnostics: vec![Diagnostic::error(
                    format!("cannot read `{}`: {e}", dir.display()),
                    Span::empty(0),
                )
                .with_help("build the package from its own directory")],
            });
            return Err(errors);
        }
    };
    let mut stack = vec![Frame {
        dir: root.clone(),
        name: name.to_string(),
    }];
    let registry = resolve_registry(dir, registry, file, &mut errors);
    let mut built_in = Vec::new();
    name_built_in(&root, file, &parsed.modules, 0, &mut built_in, &mut errors);
    let lock_write = {
        let mut walk = Walk {
            stack: &mut stack,
            seen: &mut seen,
            next: &mut next,
            out: &mut out,
            built_in: &mut built_in,
            errors: &mut errors,
            registry,
            resolved: std::collections::BTreeMap::new(),
            lock_write: None,
            editor,
            offline: false,
            aliases: Vec::new(),
            local: local_modules(&root)
                .into_iter()
                .map(|(module, _)| module)
                .collect(),
        };
        if let Some(registry) = walk.registry.clone() {
            resolve_versions(&root, file, name, deps, &registry, &mut walk);
        }
        walk_deps(&root, file, deps, (0, false), &mut walk);
        (walk.lock_write.clone(), std::mem::take(&mut walk.aliases))
    };
    let (lock_write, aliases) = lock_write;
    collide_with_local(&aliases, &mut errors);
    collide_with_each_other(&aliases, &mut errors);
    // Only a build that found no problem changes `hex.lock`.
    if let (Some((manifest, solved)), true) = (lock_write, errors.is_empty()) {
        let path = dir.join("hex.lock");
        if let Err(message) = crate::registry::write_lock(&path, &manifest, &solved) {
            note(
                &mut errors,
                file,
                Diagnostic::error(message, Span::empty(0))
                    .with_help("the versions were chosen, but `hex.lock` could not be written"),
            );
        }
    }
    if errors.is_empty() {
        Ok(Mounts {
            deps: out.into_iter().map(|placed| placed.root).collect(),
            built_in,
            tzdata: parsed.tzdata,
        })
    } else {
        Err(errors)
    }
}

struct Walk<'a> {
    stack: &'a mut Vec<Frame>,
    seen: &'a mut HashMap<PathBuf, u32>,
    next: &'a mut u32,
    out: &'a mut Vec<Placed>,
    /// The `[modules]` names of every package reached.
    built_in: &'a mut Vec<BuiltInName>,
    /// Every dependency line that mounted a package.
    aliases: Vec<Alias>,
    /// The module names of the program's own `src/`, which a dependency's
    /// loading path never takes.
    local: Vec<String>,
    errors: &'a mut Vec<ManifestFile>,
    /// The program's registry. Nested packages use this same one (T104).
    registry: Option<crate::registry::Registry>,
    /// Exact versions already chosen for the whole program (T105).
    resolved: std::collections::BTreeMap<String, crate::registry::Solved>,
    /// For an editor: no download, no `hex.lock` written.
    editor: bool,
    /// `hex.lock` is current and the cache holds all it lists: the
    /// packages come from the cache, with no registry (R15).
    offline: bool,
    /// Written when `hex.toml` changed or there is no lock yet (T105).
    lock_write: Option<(
        String,
        std::collections::BTreeMap<String, crate::registry::Solved>,
    )>,
}

struct Placed {
    root: DepRoot,
}

/// One `[dependencies]` line that mounted a package: the package that has
/// it, and the module name it gives (D80).
struct Alias {
    importer: u32,
    importer_dir: PathBuf,
    name: String,
    key: String,
    span: Span,
    file: SourceFile,
}

struct Frame {
    dir: PathBuf,
    name: String,
}

/// Chooses the exact versions for the whole program (T105): the version
/// requirements of its `hex.toml` and of every package reached through
/// `path` dependencies, which use the program's registry. `hex.lock`
/// keeps them while those files do not change, and is preferred when
/// they do.
fn resolve_versions(
    root: &Path,
    file: &SourceFile,
    name: &str,
    deps: &[DepDecl],
    registry: &crate::registry::Registry,
    walk: &mut Walk<'_>,
) {
    let mut files = vec![(file.clone(), name.to_string())];
    let mut reqs: Vec<(usize, DepDecl)> = Vec::new();
    let mut seen = vec![root.to_path_buf()];
    collect_requirements(root, deps, 0, &mut files, &mut reqs, &mut seen);
    if reqs.is_empty() {
        return;
    }
    let texts: Vec<&str> = files.iter().map(|(f, _)| f.text()).collect();
    let manifest = crate::registry::digest(texts.join("\0").as_bytes());
    let lock_path = root.join("hex.lock");
    let lock = match crate::registry::read_lock(&lock_path) {
        Ok(lock) => lock,
        Err(message) => {
            note(
                walk.errors,
                file,
                Diagnostic::error(message, Span::empty(0))
                    .with_help("fix `hex.lock`, or delete it to resolve versions again"),
            );
            return;
        }
    };
    if walk.editor {
        if let Some(lock) = lock {
            walk.resolved = lock.packages;
        }
        return;
    }
    let roots: Vec<crate::registry::RootReq<'_>> = reqs
        .iter()
        .filter_map(|(origin, dep)| match &dep.source {
            DepSource::Version { version, span } => Some(crate::registry::RootReq {
                id: &dep.key,
                version,
                span: *span,
                origin: *origin,
                package: &files[*origin].1,
            }),
            DepSource::Path { .. } => None,
        })
        .collect();
    let pins = match &lock {
        Some(lock) if lock.manifest == manifest => crate::registry::Pins::Exact(&lock.packages),
        Some(lock) => crate::registry::Pins::Prefer(&lock.packages),
        None => crate::registry::Pins::None,
    };
    let current = matches!(pins, crate::registry::Pins::Exact(_));
    // Nothing to choose and nothing to download: no registry is asked, so
    // a build works without a network (R15).
    if let (true, Some(lock)) = (current, &lock) {
        if crate::registry::cache_is_complete(&lock.packages) {
            walk.resolved = lock.packages.clone();
            walk.offline = true;
            return;
        }
    }
    match crate::registry::solve(registry, &roots, pins) {
        Ok(solved) => {
            if !current {
                walk.lock_write = Some((manifest, solved.clone()));
            }
            walk.resolved = solved;
        }
        Err(error) => {
            let origin = files[error.origin].0.clone();
            note(walk.errors, &origin, *error.diagnostic);
        }
    }
}

/// The version requirements in `deps` and in the packages its `path`
/// dependencies reach, each with the index of its file in `files`.
/// Problems in those files are left to [`walk_deps`], which reports them.
fn collect_requirements(
    dir: &Path,
    deps: &[DepDecl],
    origin: usize,
    files: &mut Vec<(SourceFile, String)>,
    reqs: &mut Vec<(usize, DepDecl)>,
    seen: &mut Vec<PathBuf>,
) {
    for dep in deps {
        let DepSource::Path { path, .. } = &dep.source else {
            reqs.push((origin, dep.clone()));
            continue;
        };
        let Ok(child) = dir.join(path).canonicalize() else {
            continue;
        };
        if seen.contains(&child) {
            continue;
        }
        seen.push(child.clone());
        let manifest = child.join("hex.toml");
        let Ok(text) = std::fs::read_to_string(&manifest) else {
            continue;
        };
        let child_file = SourceFile::new(manifest.display().to_string(), strip_bom(text));
        let Ok(parsed) = parse(child_file.text()) else {
            continue;
        };
        files.push((child_file, parsed.name.clone()));
        let index = files.len() - 1;
        collect_requirements(&child, &parsed.dependencies, index, files, reqs, seen);
    }
}

fn resolve_registry(
    dir: &Path,
    registry: Option<&RegistryDecl>,
    file: &SourceFile,
    errors: &mut Vec<ManifestFile>,
) -> Option<crate::registry::Registry> {
    let registry = registry?;
    if let Some((path, span)) = &registry.path {
        let full = dir.join(path);
        return match full.canonicalize() {
            Ok(full) if full.is_dir() => Some(crate::registry::Registry::Dir(full)),
            _ => {
                note(
                    errors,
                    file,
                    Diagnostic::error(format!("cannot find registry `{path}`"), *span)
                        .with_label("not a directory")
                        .with_help("`path` is the registry directory `hex publish` wrote"),
                );
                None
            }
        };
    }
    if let Some((url, span)) = &registry.url {
        if url.starts_with("https://") || url.starts_with("file://") {
            return Some(crate::registry::Registry::Url(url.clone()));
        }
        note(
            errors,
            file,
            Diagnostic::error(format!("`{url}` is not a registry URL"), *span)
                .with_label("expected `https://` or `file://`")
                .with_help("a remote registry is fetched with `curl`"),
        );
    }
    None
}

/// `fetched` is set for a package from the registry, which may not reach
/// a directory on this machine through a `path` dependency.
fn walk_deps(
    from: &Path,
    file: &SourceFile,
    deps: &[DepDecl],
    (importer, fetched): (u32, bool),
    walk: &mut Walk<'_>,
) {
    for dep in deps {
        if let (true, DepSource::Path { span, .. }) = (fetched, &dep.source) {
            note(
                walk.errors,
                file,
                Diagnostic::error(
                    format!(
                        "a package from the registry depends on the path `{}`",
                        dep.key
                    ),
                    *span,
                )
                .with_label("not allowed in a published package")
                .with_help("`hex publish` refuses path dependencies; publish a fixed version"),
            );
            continue;
        }
        let path = match &dep.source {
            DepSource::Version { version, span } => {
                let Some(registry) = walk.registry.clone() else {
                    note(
                        walk.errors,
                        file,
                        Diagnostic::error(
                            format!(
                                "dependency `{}` version `{version}` needs a registry",
                                dep.key
                            ),
                            *span,
                        )
                        .with_help(
                            "add `[registry]` with `path` or `url`, or depend on a directory \
                             with `{ path = \"../pkg\" }`",
                        ),
                    );
                    continue;
                };
                let Some(solved) = walk.resolved.get(&dep.key) else {
                    // Choosing the versions failed, and said why; an
                    // editor without `hex.lock` waits for a build.
                    if walk.errors.is_empty() && !walk.editor {
                        note(
                            walk.errors,
                            file,
                            Diagnostic::error(
                                format!("no version of `{}` was chosen", dep.key),
                                *span,
                            )
                            .with_help("delete `hex.lock` to resolve versions again"),
                        );
                    }
                    continue;
                };
                let fetched = if walk.editor || walk.offline {
                    crate::registry::cached(&dep.key, &solved.version)
                } else {
                    crate::registry::fetch(&registry, &dep.key, &solved.version, *span)
                };
                match fetched {
                    Ok(dir) => dir,
                    Err(diagnostic) => {
                        note(walk.errors, file, diagnostic);
                        continue;
                    }
                }
            }
            DepSource::Path { path, span } => {
                let joined = from.join(path);
                match joined.canonicalize() {
                    Ok(path) => path,
                    Err(_) => {
                        note(
                            walk.errors,
                            file,
                            Diagnostic::error(
                                format!("cannot find package `{}`", dep.key),
                                *span,
                            )
                            .with_label("no such directory")
                            .with_help(
                                "`path` is the directory of a package, the one that contains `hex.toml`",
                            ),
                        );
                        continue;
                    }
                }
            }
        };
        let canon = path;
        if let Some(start) = walk.stack.iter().position(|frame| frame.dir == canon) {
            note(walk.errors, file, cycle(dep, &walk.stack[start..]));
            continue;
        }
        let manifest = canon.join("hex.toml");
        if !manifest.is_file() {
            note(
                walk.errors,
                file,
                Diagnostic::error(
                    format!("cannot find package `{}`", dep.key),
                    source_span(dep),
                )
                .with_label("no `hex.toml` in this directory")
                .with_help(
                    "`path` is the directory of a package, the one that contains `hex.toml`",
                ),
            );
            continue;
        }
        if let Some(&package) = walk.seen.get(&canon) {
            // Mounted already.
            place(walk, dep, &canon, package, (importer, from, file));
            continue;
        }
        let text = match std::fs::read_to_string(&manifest) {
            Ok(text) => strip_bom(text),
            Err(e) => {
                note(
                    walk.errors,
                    file,
                    Diagnostic::error(
                        format!("cannot read `{}`: {e}", manifest.display()),
                        source_span(dep),
                    )
                    .with_help("check that the file can be read"),
                );
                continue;
            }
        };
        let child_file = SourceFile::new(manifest.display().to_string(), text);
        let parsed = match parse(child_file.text()) {
            Ok(parsed) => parsed,
            Err(diagnostics) => {
                walk.errors.push(ManifestFile {
                    file: child_file,
                    diagnostics,
                });
                continue;
            }
        };
        let src = canon.join("src");
        if !src.is_dir() {
            note(
                walk.errors,
                file,
                Diagnostic::error(
                    format!("package `{}` has no `src` directory", dep.key),
                    source_span(dep),
                )
                .with_label("nothing to import")
                .with_help("add `src/` with the package's modules, such as `src/pool.hex`"),
            );
            continue;
        }
        let package = *walk.next;
        *walk.next += 1;
        walk.seen.insert(canon.clone(), package);
        name_built_in(
            &canon,
            &child_file,
            &parsed.modules,
            package,
            walk.built_in,
            walk.errors,
        );
        walk.stack.push(Frame {
            dir: canon.clone(),
            name: parsed.name.clone(),
        });
        let from_registry = fetched || matches!(dep.source, DepSource::Version { .. });
        walk_deps(
            &canon,
            &child_file,
            &parsed.dependencies,
            (package, from_registry),
            walk,
        );
        walk.stack.pop();
        place(walk, dep, &canon, package, (importer, from, file));
    }
}

fn source_span(dep: &DepDecl) -> Span {
    match &dep.source {
        DepSource::Path { span, .. } | DepSource::Version { span, .. } => *span,
    }
}

/// Mounts the package at `dir` for the package `importer`, whose
/// `hex.toml` is `file`. A package is mounted once, under its module name
/// unless another package or a module of the program has it (then `~2`
/// and so on); each importer sees it under the name it gives (D80).
fn place(
    walk: &mut Walk<'_>,
    dep: &DepDecl,
    dir: &Path,
    package: u32,
    (importer, importer_dir, file): (u32, &Path, &SourceFile),
) {
    walk.aliases.push(Alias {
        importer_dir: importer_dir.to_path_buf(),
        importer,
        name: dep.module.clone(),
        key: dep.key.clone(),
        span: dep.key_span,
        file: file.clone(),
    });
    if let Some(placed) = walk
        .out
        .iter_mut()
        .find(|placed| placed.root.package == package)
    {
        let seen = (importer, dep.module.clone());
        if !placed.root.imported.contains(&seen) {
            placed.root.imported.push(seen);
        }
        return;
    }
    let taken = |name: &str, out: &[Placed]| {
        walk.local.iter().any(|local| local == name) || out.iter().any(|p| p.root.module == name)
    };
    let mut module = dep.module.clone();
    let mut n = 2;
    while taken(&module, walk.out) {
        module = format!("{}~{n}", dep.module);
        n += 1;
    }
    walk.out.push(Placed {
        root: DepRoot {
            module,
            key: dep.key.clone(),
            src: dir.join("src"),
            package,
            imported: vec![(importer, dep.module.clone())],
        },
    });
}

fn cycle(dep: &DepDecl, frames: &[Frame]) -> Diagnostic {
    let names: Vec<String> = frames
        .iter()
        .map(|frame| format!("`{}`", frame.name))
        .collect();
    let (message, label) = if frames.len() == 1 {
        (
            format!("package {} depends on itself", names[0]),
            "this path is the package being built".to_string(),
        )
    } else {
        (
            format!(
                "packages {} depend on each other",
                join(&names.iter().map(String::as_str).collect::<Vec<_>>())
            ),
            format!("this depends on `{}`, which depends back", dep.key),
        )
    };
    Diagnostic::error(message, dep.key_span)
        .with_label(label)
        .with_help(
            "a package is built after the packages it depends on, so they cannot form a cycle; \
             remove one of the dependencies",
        )
}

/// The modules of the package at `dir`: the files under its `src/`, each
/// with its name there.
fn local_modules(dir: &Path) -> Vec<(String, String)> {
    let modules = Modules::read(&dir.join("src"));
    (modules.names())
        .filter_map(|name| Some((name.to_string(), modules.file(name)?.to_string())))
        .collect()
}

/// Keeps the `[modules]` names of the package `package` in `dir`, whose
/// `hex.toml` is `file`. A name that a module of the package has is an
/// error: the package's own module would hide it (D138).
fn name_built_in(
    dir: &Path,
    file: &SourceFile,
    modules: &[ModuleDecl],
    package: u32,
    built_in: &mut Vec<BuiltInName>,
    errors: &mut Vec<ManifestFile>,
) {
    if modules.is_empty() {
        return;
    }
    let local = local_modules(dir);
    for decl in modules {
        let Some((_, file_name)) = local.iter().find(|(module, _)| *module == decl.name) else {
            built_in.push(BuiltInName {
                package,
                name: decl.name.clone(),
                module: decl.module.clone(),
            });
            continue;
        };
        let path = stdlib::path(&decl.module).unwrap_or_default();
        note(
            errors,
            file,
            Diagnostic::error(
                format!(
                    "the built-in module `{path}` and `src/{file_name}` are both the module `{}`",
                    decl.name
                ),
                decl.name_span,
            )
            .with_label("this name is already a module of the package")
            .with_help(format!(
                "give the built-in module a name of its own, as in `{} = \"{path}\"`",
                other_name(&decl.name, &decl.module)
            )),
        );
    }
}

/// A name to suggest for the built-in module `module` in place of `taken`:
/// `HexHttp` for `Http`.
fn other_name(taken: &str, module: &str) -> String {
    let name = format!("Hex{module}");
    if name == taken {
        format!("Std{module}")
    } else {
        name
    }
}

/// Whether `name` is a core module, which no dependency and no `[modules]`
/// line may take (D138): one the compiler has, or `Iter`, kept for one.
fn is_core_name(name: &str) -> bool {
    stdlib::is_core(name) || name == "Iter"
}

/// A dependency whose module name is a module of the package that
/// declares it (D73, D80).
fn collide_with_local(aliases: &[Alias], errors: &mut Vec<ManifestFile>) {
    for alias in aliases {
        let local = local_modules(&alias.importer_dir);
        if let Some((_, file_name)) = local.iter().find(|(module, _)| *module == alias.name) {
            note(
                errors,
                &alias.file,
                Diagnostic::error(
                    format!(
                        "dependency `{}` and `src/{file_name}` are both the module `{}`",
                        alias.key, alias.name
                    ),
                    alias.span,
                )
                .with_label("this name is already a module")
                .with_help(format!(
                    "rename one of them, or name the dependency with `as`, as in `as = \"{}Lib\"`",
                    alias.name
                )),
            );
        }
    }
}

/// Two dependencies of one package with one module name (D73, D80).
fn collide_with_each_other(aliases: &[Alias], errors: &mut Vec<ManifestFile>) {
    for (i, alias) in aliases.iter().enumerate() {
        if let Some(earlier) = aliases.iter().take(i).find(|earlier| {
            earlier.importer == alias.importer
                && earlier.name == alias.name
                && earlier.key != alias.key
        }) {
            note(
                errors,
                &alias.file,
                Diagnostic::error(
                    format!(
                        "dependencies `{}` and `{}` are both the module `{}`",
                        earlier.key, alias.key, alias.name
                    ),
                    alias.span,
                )
                .with_label("another dependency has this name")
                .with_help(format!(
                    "name one of them with `as`, as in `as = \"{}2\"`",
                    alias.name
                )),
            );
        }
    }
}

fn note(errors: &mut Vec<ManifestFile>, file: &SourceFile, diagnostic: Diagnostic) {
    if let Some(found) = errors
        .iter_mut()
        .find(|item| item.file.name() == file.name())
    {
        found.diagnostics.push(diagnostic);
    } else {
        errors.push(ManifestFile {
            file: file.clone(),
            diagnostics: vec![diagnostic],
        });
    }
}

fn strip_bom(text: String) -> String {
    match text.strip_prefix('\u{feff}') {
        Some(rest) => rest.to_string(),
        None => text,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Section {
    None,
    Package,
    Dependencies,
    Registry,
    Modules,
    Native,
    Build,
    /// A section this compiler does not read. Its fields are skipped.
    Skip,
}

struct Parser<'a> {
    text: &'a str,
    i: usize,
    diagnostics: Vec<Diagnostic>,
    section: Section,
    package_header: Option<Span>,
    saw_name: bool,
    saw_version: bool,
    saw_hex: bool,
    name: Option<String>,
    version: Option<String>,
    opened_dependencies: bool,
    opened_registry: bool,
    registry_path: Option<(String, Span)>,
    registry_url: Option<(String, Span)>,
    native_header: Option<Span>,
    native_crate: Option<(String, Span)>,
    opened_build: bool,
    tzdata: Option<bool>,
    /// Every dependency key, including lines that were rejected.
    dep_keys: Vec<String>,
    deps: Vec<DepDecl>,
    opened_modules: bool,
    /// Every `[modules]` name, including lines that were rejected.
    module_names: Vec<String>,
    modules: Vec<ModuleDecl>,
}

impl<'a> Parser<'a> {
    fn new(text: &'a str) -> Parser<'a> {
        Parser {
            text,
            i: 0,
            diagnostics: Vec::new(),
            section: Section::None,
            package_header: None,
            saw_name: false,
            saw_version: false,
            saw_hex: false,
            name: None,
            version: None,
            opened_dependencies: false,
            opened_registry: false,
            registry_path: None,
            registry_url: None,
            native_header: None,
            native_crate: None,
            opened_build: false,
            tzdata: None,
            dep_keys: Vec::new(),
            deps: Vec::new(),
            opened_modules: false,
            module_names: Vec::new(),
            modules: Vec::new(),
        }
    }

    fn finish(mut self) -> Result<Parsed, Vec<Diagnostic>> {
        self.require();
        let registry = self.registry_decl();
        let native = self.native_decl();
        self.modules_and_dependencies();
        self.diagnostics.sort_by_key(|d| d.primary.span.start);
        if self.diagnostics.is_empty() {
            Ok(Parsed {
                name: self
                    .name
                    .expect("package name is set when hex.toml has no errors"),
                version: self.version.unwrap_or_default(),
                dependencies: self.deps,
                modules: self.modules,
                registry,
                native,
                tzdata: self.tzdata.unwrap_or(false),
            })
        } else {
            Err(self.diagnostics)
        }
    }

    fn require(&mut self) {
        let Some(header) = self.package_header else {
            self.error(
                "hex.toml has no `[package]` section",
                Span::empty(0),
                "start the file with `[package]`, then `name`, `version` and `hex`",
            );
            return;
        };
        let mut missing = Vec::new();
        if !self.saw_name {
            missing.push("name");
        }
        if !self.saw_version {
            missing.push("version");
        }
        if !self.saw_hex {
            missing.push("hex");
        }
        if missing.is_empty() {
            return;
        }
        self.error(
            format!("package is missing {}", join_fields(&missing)),
            header,
            format!("add {}", join_examples(&missing)),
        );
    }

    fn parse_section(&mut self) {
        let start = self.i;
        if self.text[self.i..].starts_with("[[") {
            self.skip_line();
            self.error(
                "hex.toml has no arrays of tables",
                self.span_at(start),
                "write `[package]`",
            );
            self.section = Section::Skip;
            return;
        }
        self.bump();
        self.skip_horiz();
        let name_start = self.i;
        while self.peek().is_some_and(|c| c != ']' && c != '\n') {
            self.bump();
        }
        let name = self.text[name_start..self.i].trim().to_string();
        if !self.eat(']') {
            self.error("unclosed section", self.span_at(start), "close it with `]`");
            self.skip_line();
            self.section = Section::Skip;
            return;
        }
        let span = self.span_at(start);
        self.skip_horiz();
        if self.peek().is_some_and(|c| c != '\n' && c != '#') {
            let extra = self.i;
            self.skip_line();
            self.error(
                "unexpected text after the section",
                self.span_at(extra),
                "put the section on its own line",
            );
        }
        self.open_section(&name, span);
    }

    fn open_section(&mut self, name: &str, span: Span) {
        if name == "package" {
            if self.package_header.is_some() {
                self.error(
                    "duplicate section `[package]`",
                    span,
                    "keep a single `[package]` section",
                );
                self.section = Section::Skip;
            } else {
                self.package_header = Some(span);
                self.section = Section::Package;
            }
            return;
        }
        if name == "registry" {
            if self.opened_registry {
                self.error(
                    "duplicate section `[registry]`",
                    span,
                    "keep a single `[registry]` section",
                );
                self.section = Section::Skip;
            } else {
                self.opened_registry = true;
                self.section = Section::Registry;
            }
            return;
        }
        if name == "dependencies" {
            if self.opened_dependencies {
                self.error(
                    "duplicate section `[dependencies]`",
                    span,
                    "keep a single `[dependencies]` section",
                );
                self.section = Section::Skip;
            } else {
                self.opened_dependencies = true;
                self.section = Section::Dependencies;
            }
            return;
        }
        if name == "modules" {
            if self.opened_modules {
                self.error(
                    "duplicate section `[modules]`",
                    span,
                    "keep a single `[modules]` section",
                );
                self.section = Section::Skip;
            } else {
                self.opened_modules = true;
                self.section = Section::Modules;
            }
            return;
        }
        if name.starts_with("dependencies.") {
            self.error(
                format!("`[{name}]` is not how a dependency is written"),
                span,
                "write it in `[dependencies]`, as in `foo = { path = \"../foo\" }`",
            );
            self.section = Section::Skip;
            return;
        }
        if name == "native" {
            if self.native_header.is_some() {
                self.error(
                    "duplicate section `[native]`",
                    span,
                    "keep a single `[native]` section",
                );
                self.section = Section::Skip;
            } else {
                self.native_header = Some(span);
                self.section = Section::Native;
            }
            return;
        }
        if name == "build" {
            if self.opened_build {
                self.error(
                    "duplicate section `[build]`",
                    span,
                    "keep a single `[build]` section",
                );
                self.section = Section::Skip;
            } else {
                self.opened_build = true;
                self.section = Section::Build;
            }
            return;
        }
        if name.starts_with("build.") {
            self.error(
                format!("`[{name}]` is not how a build setting is written"),
                span,
                "write `[build]` and the setting under it, as in `tzdata = true`",
            );
            self.section = Section::Skip;
            return;
        }
        // The database is chosen in code (D140): neither section is read.
        let top = name.split('.').next().unwrap_or(name);
        if top == "sql" || top == "db" {
            self.error(
                format!("`hex.toml` has no `[{name}]` section: the database is chosen in code"),
                span,
                "remove the section and its fields, and connect with the driver's module, as \
                 in `Postgres.connect(url)` or `Sqlite.connect(url)`",
            );
            self.section = Section::Skip;
            return;
        }
        if name.starts_with("native.") {
            self.error(
                format!("`[{name}]` is not how the native crate is written"),
                span,
                "write `[native]` and `crate = \"native\"`",
            );
            self.section = Section::Skip;
            return;
        }
        if name.is_empty() {
            self.error("expected a section name", span, "write `[package]`");
        } else {
            self.error(
                format!("unknown section `[{name}]`"),
                span,
                "remove it; `hex.toml` has `[package]`, `[dependencies]`, `[modules]`, \
                 `[registry]`, `[native]` and `[build]`",
            );
        }
        self.section = Section::Skip;
    }

    fn assignment(&mut self) {
        let start = self.i;
        let Some(key) = self.parse_key() else {
            return;
        };
        let key_span = self.span_at(start);
        self.skip_horiz();
        if !self.eat('=') {
            self.error(
                format!("expected `=` after `{key}`"),
                Span::empty(self.i as u32),
                "write the field as `name = \"myapp\"`",
            );
            self.skip_line();
            return;
        }
        self.skip_horiz();
        if self.section == Section::Dependencies {
            self.dependency(key, key_span);
            return;
        }
        if self.section == Section::Modules {
            let value = self.string_value_or(
                "write the path of a built-in module in double quotes, as in `\"hex/http\"`",
            );
            self.finish_line();
            self.set_module(key, key_span, value);
            return;
        }
        if self.section == Section::Registry {
            let value = self.string_value();
            self.finish_line();
            self.set_registry(&key, key_span, value);
            return;
        }
        if self.section == Section::Native {
            let value = self.string_value();
            self.finish_line();
            self.set_native(&key, key_span, value);
            return;
        }
        if self.section == Section::Build {
            self.set_build(&key, key_span);
            return;
        }
        if key == "tzdata" && matches!(self.section, Section::None | Section::Package) {
            self.skip_line();
            self.error(
                "`tzdata` is a build setting, not a package field",
                key_span,
                "write it under its own section: `[build]`, then `tzdata = true` on the next \
                 line",
            );
            return;
        }
        let value = self.string_value();
        self.finish_line();
        self.set_field(&key, key_span, value);
    }

    fn dependency(&mut self, key: String, key_span: Span) {
        if self.dep_keys.iter().any(|seen| seen == &key) {
            self.error(
                format!("dependency `{key}` is set twice"),
                key_span,
                "remove this line",
            );
            self.skip_line();
            return;
        }
        self.dep_keys.push(key.clone());
        if let Some(scope) = hex_scope(&key) {
            self.error(
                scope.message(&key),
                key_span,
                scope.help(&key, "remove this line"),
            );
            self.skip_line();
            return;
        }
        if self.peek() == Some('{') {
            let Some(fields) = self.inline_table() else {
                return;
            };
            self.finish_line();
            self.dependency_table(key, key_span, fields);
            return;
        }
        let Some((text, span)) = self.string_value() else {
            return;
        };
        self.finish_line();
        self.version_dependency(key, key_span, &text, span, None);
    }

    fn version_dependency(
        &mut self,
        key: String,
        key_span: Span,
        version: &str,
        span: Span,
        alias: Option<(String, Span)>,
    ) {
        if version.is_empty() {
            self.error(
                "version must not be empty",
                span,
                "write a version such as `\"1.2.3\"`, or a path: `{ path = \"../pkg\" }`",
            );
            return;
        }
        let Some((module, _)) = self.module_of(&key, key_span, alias) else {
            return;
        };
        self.deps.push(DepDecl {
            key,
            key_span,
            module,
            source: DepSource::Version {
                version: version.to_string(),
                span,
            },
        });
    }

    fn dependency_table(
        &mut self,
        key: String,
        key_span: Span,
        fields: Vec<(String, Span, String, Span)>,
    ) {
        let mut path = None;
        let mut version = None;
        let mut alias = None;
        for (name, name_span, text, text_span) in fields {
            let slot = match name.as_str() {
                "path" => &mut path,
                "version" => &mut version,
                "as" => &mut alias,
                _ => {
                    self.error(
                        format!("unknown dependency field `{name}`"),
                        name_span,
                        "a dependency has `path`, `version` and `as`",
                    );
                    continue;
                }
            };
            if slot.is_some() {
                self.error(
                    format!("dependency field `{name}` is set twice"),
                    name_span,
                    "remove this field",
                );
                continue;
            }
            *slot = Some((text, text_span));
        }
        match (path, version) {
            (Some(_), Some((_, span))) => {
                self.error(
                    "a dependency is a path or a version, not both",
                    span,
                    "remove `version`, or remove `path`",
                );
            }
            (None, None) => {
                self.error(
                    format!("dependency `{key}` has no `path` or `version`"),
                    key_span,
                    "write `{ path = \"../pkg\" }`, or a version such as `\"2.3\"`",
                );
            }
            (None, Some((text, span))) => {
                self.version_dependency(key, key_span, &text, span, alias);
            }
            (Some((text, span)), None) => self.path_dependency(key, key_span, text, span, alias),
        }
    }

    fn path_dependency(
        &mut self,
        key: String,
        key_span: Span,
        path: String,
        path_span: Span,
        alias: Option<(String, Span)>,
    ) {
        if path.is_empty() {
            self.error(
                "path must not be empty",
                path_span,
                "write the package's directory, as in `../pkg`",
            );
            return;
        }
        let Some((module, _)) = self.module_of(&key, key_span, alias) else {
            return;
        };
        self.deps.push(DepDecl {
            key,
            key_span,
            module,
            source: DepSource::Path {
                path,
                span: path_span,
            },
        });
    }

    /// The module name, or `None` when an error was already reported.
    fn module_of(
        &mut self,
        key: &str,
        key_span: Span,
        alias: Option<(String, Span)>,
    ) -> Option<(String, Span)> {
        let (module, module_span) = match alias {
            Some((name, span)) => {
                if !is_module_name(&name) {
                    self.error(
                        format!("`{name}` is not a module name"),
                        span,
                        "a module name starts with an uppercase letter, as in `Pg`",
                    );
                    return None;
                }
                (name, span)
            }
            None => match module_from_key(key) {
                Some(name) => (name, key_span),
                None => {
                    self.error(
                        format!("`{key}` is not a module name"),
                        key_span,
                        "name it with `as`, as in `as = \"Pg\"`",
                    );
                    return None;
                }
            },
        };
        // A built-in module's name is free: the dependency takes it in
        // this package (D138). A core module's is not.
        if is_core_name(&module) {
            self.error(
                format!("`{module}` is a core module"),
                module_span,
                "name this dependency with `as`, as in `as = \"Pg\"`",
            );
            return None;
        }
        Some((module, module_span))
    }

    /// `HexHttp = "hex/http"` in `[modules]`.
    fn set_module(&mut self, name: String, name_span: Span, value: Option<(String, Span)>) {
        if self.module_names.iter().any(|seen| seen == &name) {
            self.error(
                format!("module name `{name}` is set twice"),
                name_span,
                "remove this line, or give it another name",
            );
            return;
        }
        self.module_names.push(name.clone());
        let mut ok = true;
        if !is_module_name(&name) {
            ok = false;
            self.error(
                format!("`{name}` is not a module name"),
                name_span,
                "a module name starts with an uppercase letter, as in `HexHttp = \"hex/http\"`",
            );
        } else if is_core_name(&name) {
            ok = false;
            self.error(
                format!("`{name}` is a core module"),
                name_span,
                "a core module's name cannot be given to another module; choose another \
                 name, as in `HexHttp = \"hex/http\"`",
            );
        }
        let Some((path, span)) = value else {
            return;
        };
        let Some(module) = self.built_in_at(&path, span) else {
            return;
        };
        if ok {
            self.modules.push(ModuleDecl {
                name,
                name_span,
                module: module.to_string(),
            });
        }
    }

    /// The built-in module at `path`, the value of a `[modules]` line, or
    /// `None` when it is none, with the error reported.
    fn built_in_at(&mut self, path: &str, span: Span) -> Option<&'static str> {
        if let Some(module) = stdlib::built_in(path) {
            return Some(module);
        }
        let Some(rest) = path.strip_prefix("hex/") else {
            // `http` or `Http` for `hex/http`.
            let meant = stdlib::paths().find(|built_in| {
                (built_in.strip_prefix("hex/")).is_some_and(|name| name.eq_ignore_ascii_case(path))
            });
            let help = if let Some(meant) = meant {
                format!("did you mean `{meant}`?")
            } else {
                "only built-in modules have paths, which start with `hex/`, as in \
                 `\"hex/http\"`; a package gets another name with `as` in `[dependencies]`"
                    .to_string()
            };
            self.error(
                format!("`{path}` is not the path of a built-in module"),
                span,
                help,
            );
            return None;
        };
        if let Some(module) = stdlib::test_only(path) {
            self.error(
                format!("`{module}` exists only in test files, and has no path"),
                span,
                format!(
                    "remove this line; `{module}` is used by its own name in a `.test.hex` \
                     file, and cannot be given another name"
                ),
            );
            return None;
        }
        let core = module_name(rest);
        if !rest.contains('/') && is_core_name(&core) {
            self.error(
                format!("`{core}` is a core module, which has no path"),
                span,
                "only built-in modules have paths, as in `\"hex/http\"`; a core module is \
                 used by its own name, so remove this line",
            );
            return None;
        }
        // The modules are not listed: there are many, and more with each
        // compiler.
        let help = match closest(path, stdlib::paths()) {
            Some(near) => format!("did you mean `{near}`?"),
            None => "the path of a built-in module is `hex/` and its name, as in `hex/http` \
                     for `Http`; the standard library reference lists them"
                .to_string(),
        };
        self.error(format!("there is no built-in module `{path}`"), span, help);
        None
    }

    /// A `[modules]` name that a dependency of this file has too (D138).
    fn modules_and_dependencies(&mut self) {
        let mut kept = Vec::new();
        for decl in std::mem::take(&mut self.modules) {
            let Some(dep) = self.deps.iter().find(|dep| dep.module == decl.name) else {
                kept.push(decl);
                continue;
            };
            let path = stdlib::path(&decl.module).unwrap_or_default();
            self.diagnostics.push(
                Diagnostic::error(
                    format!(
                        "the built-in module `{path}` and the dependency `{}` are both the \
                         module `{}`",
                        dep.key, decl.name
                    ),
                    decl.name_span,
                )
                .with_label("a dependency has this name")
                .with_help(format!(
                    "give one of them another name: `{} = \"{path}\"` here, or `as` on the \
                     dependency",
                    other_name(&decl.name, &decl.module)
                )),
            );
        }
        self.modules = kept;
    }

    fn set_registry(&mut self, key: &str, key_span: Span, value: Option<(String, Span)>) {
        if !matches!(key, "path" | "url") {
            self.error(
                format!("unknown registry field `{key}`"),
                key_span,
                "`[registry]` has `path` and `url`",
            );
            return;
        }
        let Some((text, span)) = value else {
            return;
        };
        if text.is_empty() {
            self.error(
                format!("registry `{key}` must not be empty"),
                span,
                "write a directory or an `https://` URL",
            );
            return;
        }
        let slot = if key == "path" {
            &mut self.registry_path
        } else {
            &mut self.registry_url
        };
        if slot.is_some() {
            self.error(
                format!("registry `{key}` is set twice"),
                key_span,
                "remove this line",
            );
            return;
        }
        *slot = Some((text, span));
    }

    fn set_native(&mut self, key: &str, key_span: Span, value: Option<(String, Span)>) {
        if key != "crate" {
            self.error(
                format!("unknown native field `{key}`"),
                key_span,
                "`[native]` has `crate`, the Cargo package directory",
            );
            return;
        }
        let Some((text, span)) = value else {
            return;
        };
        if text.is_empty() {
            self.error(
                "`crate` must not be empty",
                span,
                "write the Cargo package directory, as in `crate = \"native\"`",
            );
            return;
        }
        if self.native_crate.is_some() {
            self.error(
                "`crate` is set twice",
                key_span,
                "keep a single `crate` line",
            );
            return;
        }
        self.native_crate = Some((text, span));
    }

    /// A line of `[build]`, from its value on: `tzdata`, `true` or
    /// `false` (T165).
    fn set_build(&mut self, key: &str, key_span: Span) {
        if key != "tzdata" {
            self.skip_line();
            self.error(
                format!("unknown build field `{key}`"),
                key_span,
                "`[build]` has `tzdata`, as in `tzdata = true`, which puts the time zone \
                 database in the binary",
            );
            return;
        }
        let start = self.i;
        while self.peek().is_some_and(|c| !c.is_whitespace() && c != '#') {
            self.bump();
        }
        let word = &self.text[start..self.i];
        let span = if self.i == start {
            Span::empty(start as u32)
        } else {
            self.span_at(start)
        };
        let value = match word {
            "true" => Some(true),
            "false" => Some(false),
            _ => None,
        };
        let Some(value) = value else {
            let (message, help) = if word.starts_with('"') {
                (
                    "`tzdata` is `true` or `false`, not a string".to_string(),
                    "write `tzdata = true`, without quotes",
                )
            } else if word.is_empty() {
                (
                    "expected `true` or `false`".to_string(),
                    "write `tzdata = true`",
                )
            } else {
                (
                    format!("`tzdata` is `true` or `false`, not `{word}`"),
                    "write `tzdata = true`",
                )
            };
            self.skip_line();
            self.error(message, span, help);
            return;
        };
        self.finish_line();
        if self.tzdata.is_some() {
            self.error(
                "`tzdata` is set twice",
                key_span,
                "keep a single `tzdata` line",
            );
            return;
        }
        self.tzdata = Some(value);
    }

    fn native_decl(&mut self) -> Option<String> {
        let header = self.native_header?;
        let Some((path, _)) = self.native_crate.clone() else {
            self.error(
                "`[native]` needs `crate`",
                header,
                "add `crate = \"native\"`, the Cargo package directory",
            );
            return None;
        };
        Some(path)
    }

    fn registry_decl(&mut self) -> Option<RegistryDecl> {
        if self.registry_path.is_some() && self.registry_url.is_some() {
            let span = self.registry_url.as_ref().expect("checked").1;
            self.error(
                "a registry is a path or a url, not both",
                span,
                "remove `url`, or remove `path`",
            );
            return None;
        }
        if self.registry_path.is_none() && self.registry_url.is_none() {
            return None;
        }
        Some(RegistryDecl {
            path: self.registry_path.clone(),
            url: self.registry_url.clone(),
        })
    }

    fn inline_table(&mut self) -> Option<Vec<(String, Span, String, Span)>> {
        let start = self.i;
        self.bump();
        let mut fields = Vec::new();
        loop {
            self.skip_horiz();
            match self.peek() {
                Some('}') => {
                    self.bump();
                    break;
                }
                Some('\n') | None => {
                    self.error(
                        "unclosed `{`",
                        self.span_at(start),
                        "close the table with `}` on the same line",
                    );
                    return None;
                }
                _ => {}
            }
            let key_start = self.i;
            if !self.peek().is_some_and(is_key_char) {
                self.error(
                    "expected a field name",
                    Span::empty(self.i as u32),
                    "write `path` or `as`",
                );
                self.skip_line();
                return None;
            }
            while self.peek().is_some_and(is_key_char) {
                self.bump();
            }
            let key = self.text[key_start..self.i].to_string();
            let key_span = self.span_at(key_start);
            self.skip_horiz();
            if !self.eat('=') {
                self.error(
                    format!("expected `=` after `{key}`"),
                    Span::empty(self.i as u32),
                    "write `path = \"../pkg\"`",
                );
                self.skip_line();
                return None;
            }
            self.skip_horiz();
            let (text, span) = self.string_value()?;
            fields.push((key, key_span, text, span));
            self.skip_horiz();
            if self.eat(',') {
                continue;
            }
            if self.eat('}') {
                break;
            }
            self.error(
                "expected `,` or `}`",
                Span::empty(self.i as u32),
                "separate fields with `,`, as in `{ path = \"../pkg\", as = \"Pg\" }`",
            );
            self.skip_line();
            return None;
        }
        Some(fields)
    }

    fn finish_line(&mut self) {
        self.skip_horiz();
        if self.peek().is_some_and(|c| c != '\n' && c != '#') {
            let extra = self.i;
            self.skip_line();
            self.error(
                "unexpected text after the value",
                self.span_at(extra),
                "keep one field on the line",
            );
        }
    }

    fn parse_key(&mut self) -> Option<String> {
        if self.peek() == Some('"') {
            return self.string_value().map(|(text, _)| text);
        }
        let start = self.i;
        if !self.peek().is_some_and(is_key_char) {
            self.error(
                "expected a field or a section",
                Span::empty(self.i as u32),
                "write `[package]`, or a field such as `name = \"myapp\"`",
            );
            self.skip_line();
            return None;
        }
        while self.peek().is_some_and(is_key_char) {
            self.bump();
        }
        Some(self.text[start..self.i].to_string())
    }

    /// A double-quoted string. On failure the bad text is consumed and the
    /// error is already recorded.
    fn string_value(&mut self) -> Option<(String, Span)> {
        self.string_value_or("write the value in double quotes, as in `\"0.1.0\"`")
    }

    /// [`Parser::string_value`], with `help` for a value that is no string.
    fn string_value_or(&mut self, help: &str) -> Option<(String, Span)> {
        let start = self.i;
        if !self.eat('"') {
            if self.peek().is_some_and(|c| c != '\n' && c != '#') {
                while self.peek().is_some_and(|c| !c.is_whitespace() && c != '#') {
                    self.bump();
                }
            }
            let span = if self.i == start {
                Span::empty(start as u32)
            } else {
                self.span_at(start)
            };
            self.error("expected a string", span, help);
            return None;
        }
        let mut value = String::new();
        let mut ok = true;
        loop {
            let Some(c) = self.peek() else {
                self.error("unclosed string", self.span_at(start), "close it with `\"`");
                return None;
            };
            if c == '\n' {
                self.error(
                    "unclosed string",
                    self.span_at(start),
                    "strings in hex.toml stay on one line; close it with `\"`",
                );
                return None;
            }
            self.bump();
            match c {
                '"' => {
                    return if ok {
                        Some((value, self.span_at(start)))
                    } else {
                        None
                    };
                }
                '\\' => match self.peek() {
                    Some('\\') => {
                        self.bump();
                        value.push('\\');
                    }
                    Some('"') => {
                        self.bump();
                        value.push('"');
                    }
                    Some('n') => {
                        self.bump();
                        value.push('\n');
                    }
                    Some('t') => {
                        self.bump();
                        value.push('\t');
                    }
                    Some('r') => {
                        self.bump();
                        value.push('\r');
                    }
                    Some(_) => {
                        let esc = self.i - 1;
                        self.bump();
                        ok = false;
                        self.error(
                            "unknown escape in this string",
                            self.span_at(esc),
                            r#"the escapes are `\\`, `\"`, `\n`, `\t` and `\r`"#,
                        );
                    }
                    None => {
                        self.error("unclosed string", self.span_at(start), "close it with `\"`");
                        return None;
                    }
                },
                other => value.push(other),
            }
        }
    }

    fn set_field(&mut self, key: &str, key_span: Span, value: Option<(String, Span)>) {
        if self.section != Section::Package {
            self.error(
                format!("expected `[package]` before `{key}`"),
                key_span,
                "start the file with `[package]`",
            );
            return;
        }
        if !matches!(key, "name" | "version" | "hex") {
            self.error(
                format!("unknown package field `{key}`"),
                key_span,
                "`[package]` has `name`, `version` and `hex`",
            );
            return;
        }
        let seen = match key {
            "name" => self.saw_name,
            "version" => self.saw_version,
            _ => self.saw_hex,
        };
        if seen {
            self.error(
                format!("package field `{key}` is set twice"),
                key_span,
                "remove this line",
            );
            return;
        }
        match key {
            "name" => self.saw_name = true,
            "version" => self.saw_version = true,
            _ => self.saw_hex = true,
        }
        let Some((text, span)) = value else {
            return;
        };
        match key {
            "name" => self.set_name(text, span),
            "version" if text.is_empty() => {
                self.error(
                    "version must not be empty",
                    span,
                    "write `version = \"0.1.0\"`",
                );
            }
            "version" => self.version = Some(text),
            _ if text.is_empty() => {
                self.error(
                    "hex version must not be empty",
                    span,
                    format!("this compiler supports `hex = \"{LANGUAGE}\"`"),
                );
            }
            _ if text != LANGUAGE => {
                self.error(
                    format!("unknown Hex language version `{text}`"),
                    span,
                    format!("this compiler supports `hex = \"{LANGUAGE}\"`"),
                );
            }
            _ => {}
        }
    }

    fn set_name(&mut self, text: String, span: Span) {
        if text.is_empty() {
            self.error(
                "package name must not be empty",
                span,
                "write `name = \"myapp\"`",
            );
            return;
        }
        if !is_binary_name(&text) {
            self.error(
                format!("`{text}` is not a valid package name"),
                span,
                "the name is the binary's file name: letters, digits, '-' and '_', \
                 starting with a letter or digit, as in \"todo-api\"",
            );
            return;
        }
        self.name = Some(text);
    }

    fn error(&mut self, message: impl Into<String>, span: Span, help: impl Into<String>) {
        self.diagnostics
            .push(Diagnostic::error(message, span).with_help(help));
    }

    fn skip_ws_and_comments(&mut self) {
        loop {
            match self.peek() {
                Some(' ' | '\t' | '\r' | '\n') => {
                    self.bump();
                }
                Some('#') => self.skip_line(),
                _ => break,
            }
        }
    }

    fn skip_horiz(&mut self) {
        while matches!(self.peek(), Some(' ' | '\t' | '\r')) {
            self.bump();
        }
    }

    fn skip_line(&mut self) {
        while self.peek().is_some_and(|c| c != '\n') {
            self.bump();
        }
    }

    fn peek(&self) -> Option<char> {
        self.text[self.i..].chars().next()
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.i += c.len_utf8();
        Some(c)
    }

    fn eat(&mut self, want: char) -> bool {
        if self.peek() == Some(want) {
            self.bump();
            true
        } else {
            false
        }
    }

    fn span_at(&self, start: usize) -> Span {
        Span::new(start as u32, self.i as u32)
    }
}

/// `hex/postgres` is `Postgres`, and `todo-api` is `TodoApi` (D73).
fn module_from_key(key: &str) -> Option<String> {
    let segment = key.rsplit('/').next().unwrap_or(key);
    let name: String = segment
        .split(['-', '_'])
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => first.to_ascii_uppercase().to_string() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect();
    is_module_name(&name).then_some(name)
}

fn is_module_name(name: &str) -> bool {
    let mut chars = name.chars();
    match chars.next() {
        Some(c) if c.is_ascii_uppercase() => chars.all(|c| c.is_ascii_alphanumeric()),
        _ => false,
    }
}

fn is_key_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '-'
}

/// A single path component that can be the binary's file name.
fn is_binary_name(name: &str) -> bool {
    let mut chars = name.chars();
    match chars.next() {
        Some(c) if c.is_ascii_alphanumeric() => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn join_fields(fields: &[&str]) -> String {
    join(
        &fields
            .iter()
            .map(|field| format!("`{field}`"))
            .collect::<Vec<_>>(),
    )
}

fn join_examples(fields: &[&str]) -> String {
    join(
        &fields
            .iter()
            .map(|field| match *field {
                "name" => "`name = \"myapp\"`".to_string(),
                "version" => "`version = \"0.1.0\"`".to_string(),
                _ => "`hex = \"0.1\"`".to_string(),
            })
            .collect::<Vec<_>>(),
    )
}

fn join(items: &[impl AsRef<str>]) -> String {
    match items {
        [] => String::new(),
        [one] => one.as_ref().to_string(),
        [init @ .., last] => format!(
            "{} and {}",
            init.iter()
                .map(|item| item.as_ref())
                .collect::<Vec<_>>()
                .join(", "),
            last.as_ref()
        ),
    }
}
