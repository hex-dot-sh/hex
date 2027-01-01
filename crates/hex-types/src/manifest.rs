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
//! (T165, D107), and with `windows-console = false` a program for Windows
//! opens no console window (D403). `[browser]` names the programs for the
//! browser that are built with this package (D396). `[app]` says what the
//! program is on a phone (D462). The scope `hex/` belongs to the compiler, so
//! no dependency is in it (D136).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use hex_syntax::{Diagnostic, SourceFile, Span};

use crate::git::{GitKey, GitLocked};
use crate::loader::{module_name, BuiltInName, DepRoot, Modules, Mounts};
use crate::stdlib;
use crate::suggest::closest;

mod git_pass;

pub use git_pass::Moved;
use git_pass::{Found, Mode, Pass};

/// The language edition `hex.toml` may pin (reference §13).
pub const LANGUAGE: &str = "0.1";

/// A dependency line that names a package on disk.
#[derive(Clone, Debug)]
pub struct DepDecl {
    pub key: String,
    pub key_span: Span,
    /// The module it is imported as (D73).
    pub module: String,
    /// `as` was written, so the module is not the default of the key.
    pub aliased: bool,
    pub source: DepSource,
}

/// A path on disk, a version in a registry (T104), or `{ workspace = true }`
/// (T187, D110): a member, or a line of `[workspace.dependencies]`. A
/// manifest read through [`mounts`] has no `Workspace` left: [`inherit`]
/// replaced it.
#[derive(Clone, Debug)]
pub enum DepSource {
    Path {
        path: String,
        span: Span,
    },
    Version {
        version: String,
        span: Span,
    },
    Workspace {
        span: Span,
    },
    /// One commit of a repository (T190, D111, D139): `git` as written,
    /// what picks the commit, and the folder of the package in it.
    Git(GitDecl),
}

/// `{ git = "...", tag | rev | branch = "...", dir = "..." }`.
#[derive(Clone, Debug)]
pub struct GitDecl {
    /// The text of `git`: a URL, or a folder relative to the `hex.toml`.
    pub git: String,
    pub git_span: Span,
    pub kind: crate::git::RefKind,
    pub reference: String,
    pub ref_span: Span,
    /// Without `./` and a last `/`.
    pub dir: Option<String>,
    pub dir_span: Span,
    /// The whole `{ ... }`.
    pub span: Span,
}

/// `[workspace]` and `[workspace.dependencies]` of a root `hex.toml`
/// (T187, D110, D139 e).
#[derive(Clone, Debug)]
pub struct WorkspaceDecl {
    /// The `[workspace]` header.
    pub header: Span,
    /// `members`: folders relative to the root, each with its span.
    pub members: Vec<(String, Span)>,
    /// `[workspace.dependencies]`.
    pub dependencies: Vec<DepDecl>,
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
    /// `[package].name`; empty for a root that is only a workspace.
    pub name: String,
    /// The file has `[package]`. A root with only `[workspace]` has none.
    pub has_package: bool,
    /// `[workspace]`, for the root of a workspace (T187).
    pub workspace: Option<WorkspaceDecl>,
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
    /// `[native] js`, the JavaScript of the package for programs in the
    /// browser (WA9).
    pub native_js: Option<NativeJs>,
    /// `[native] memory`: how many MB of memory a program in the browser
    /// can have at most (D405).
    pub native_memory: Option<u32>,
    /// `[build] tzdata = true`: the binary carries a copy of the time zone
    /// database (T165, D107).
    pub tzdata: bool,
    /// `[build] windows-console = false`: a program for Windows opens no
    /// console window (D403).
    pub windowed: bool,
    /// `[browser]`: the programs for the browser built with this one
    /// (D396).
    pub browser: Vec<BrowserDecl>,
    /// `[app]`, if the file has one (D462).
    pub app: Option<AppDecl>,
    /// `[scripts]`: the commands `hex run` runs by name, in the order of
    /// the file (D463). Empty from [`parse_dependency`].
    pub scripts: Vec<(String, String)>,
}

/// `[native] js`: files of the package, relative to its `hex.toml`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NativeJs {
    /// `"native/ui.js"`, which comes with every program.
    One(String),
    /// `["native/ui.js", "native/lists.js"]`: each comes with the programs
    /// that call a function of it (D416). The first is the package's own.
    List(Vec<String>),
}

impl NativeJs {
    pub fn files(&self) -> &[String] {
        match self {
            NativeJs::One(file) => std::slice::from_ref(file),
            NativeJs::List(files) => files,
        }
    }
}

/// The name of a file of `js`: `lists` of `native/lists.js`.
pub fn module_stem(file: &str) -> &str {
    let name = file.rsplit('/').next().unwrap_or(file);
    name.strip_suffix(".js").unwrap_or(name)
}

/// A `[browser]` line, `app = "public"`: the member `app` of the workspace,
/// and the folder of this package that its program goes to (D396).
#[derive(Clone, Debug)]
pub struct BrowserDecl {
    pub name: String,
    pub name_span: Span,
    pub folder: String,
}

/// `[app]`: what the program is on a phone, where a program is an app
/// (D462).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppDecl {
    /// The name the system and the App Store know it by: `sh.hex.hills`.
    pub id: String,
    /// The name under its icon; that of the package when none is given.
    pub name: String,
    /// The picture of the icon, from the package's folder.
    pub icon: Option<String>,
    /// How the phone is held; either way when none is given.
    pub orientation: Option<Orientation>,
    /// The files and folders that go into the app, from the package's
    /// folder.
    pub files: Vec<String>,
    /// `[package].version`.
    pub version: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Orientation {
    Portrait,
    Landscape,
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

/// The fields of a dependency table that make a git dependency.
struct GitFields {
    git: Option<(String, Span)>,
    tag: Option<(String, Span)>,
    rev: Option<(String, Span)>,
    branch: Option<(String, Span)>,
    dir: Option<(String, Span)>,
    table_span: Span,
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

/// A field of an inline table: its name and span, its text and span, and
/// whether the value was a bare word (`true`) and not a string.
type Field = (String, Span, String, Span, bool);

/// One `hex.toml` and the errors in it.
pub struct ManifestFile {
    pub file: SourceFile,
    pub diagnostics: Vec<Diagnostic>,
}

/// Parses `text` of one `hex.toml`. A version dependency is an error: the
/// registry is not built yet (T104).
pub fn parse(text: &str) -> Result<Parsed, Vec<Diagnostic>> {
    parse_with(Parser::new(text))
}

/// [`parse`] for the manifest of a dependency. Its `[scripts]` are skipped
/// unread: they are never run, and a form of them this version does not
/// know must not stop a build that uses the package (D463).
pub fn parse_dependency(text: &str) -> Result<Parsed, Vec<Diagnostic>> {
    let mut parser = Parser::new(text);
    parser.dependency = true;
    parse_with(parser)
}

fn parse_with(mut parser: Parser) -> Result<Parsed, Vec<Diagnostic>> {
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
    mounts_with(dir, file, parsed, editor, false, false).map(|(mounts, _)| mounts)
}

/// [`mounts`] for `hex fetch` (T189, D301): packages are downloaded and
/// `hex.lock` is written as for a build, and with `locked` a `hex.lock`
/// that is missing or does not fit the manifests is an error, with nothing
/// downloaded or written.
pub fn mounts_for_fetch(
    dir: &Path,
    file: &SourceFile,
    parsed: &Parsed,
    locked: bool,
) -> Result<Mounts, Vec<ManifestFile>> {
    mounts_with(dir, file, parsed, false, locked, false).map(|(mounts, _)| mounts)
}

/// [`mounts`] for `hex update` (T190, D139 d, D317 (l)): every `branch`
/// dependency of the program is chosen again, `hex.lock` is written, and
/// the branches that moved are returned.
pub fn mounts_for_update(
    dir: &Path,
    file: &SourceFile,
    parsed: &Parsed,
) -> Result<Vec<Moved>, Vec<ManifestFile>> {
    mounts_with(dir, file, parsed, false, false, true).map(|(_, moved)| moved)
}

fn mounts_with(
    dir: &Path,
    file: &SourceFile,
    parsed: &Parsed,
    editor: bool,
    locked: bool,
    update: bool,
) -> Result<(Mounts, Vec<Moved>), Vec<ManifestFile>> {
    let name = parsed.name.as_str();
    let mut errors = Vec::new();
    // A member of a workspace: one `hex.lock` and one registry for all of
    // them, and `{ workspace = true }` read from the root (T187).
    let workspace = find_workspace(dir)?;
    let own_deps = match inherit_in(workspace.as_ref(), file, &parsed.dependencies) {
        Ok(deps) => deps,
        Err(diagnostics) => {
            return Err(vec![ManifestFile {
                file: file.clone(),
                diagnostics,
            }]);
        }
    };
    let deps = own_deps.as_slice();
    let registry = match &workspace {
        Some(ws) => ws.parsed.registry.as_ref(),
        None => parsed.registry.as_ref(),
    };
    let lock_dir = workspace.as_ref().map_or(dir, |ws| ws.root.as_path());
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
    let registry = match &workspace {
        Some(ws) => resolve_registry(&ws.root, registry, &ws.file, &mut errors),
        None => resolve_registry(dir, registry, file, &mut errors),
    };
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
            git: HashMap::new(),
            moved: Vec::new(),
            editor,
            locked,
            update,
            offline: false,
            aliases: Vec::new(),
            local: local_modules(&root)
                .into_iter()
                .map(|(module, _)| module)
                .collect(),
        };
        {
            let starts = match &workspace {
                Some(ws) => ws.starts(walk.errors),
                None => vec![Start {
                    dir: root.clone(),
                    file: file.clone(),
                    name: name.to_string(),
                    deps: deps.to_vec(),
                }],
            };
            let lock_dir = match &workspace {
                Some(ws) => ws.root.clone(),
                None => root.clone(),
            };
            let registry = walk.registry.clone();
            resolve_versions(&lock_dir, &starts, registry.as_ref(), &mut walk);
        }
        walk_deps(&root, file, deps, (0, Origin::Local), &mut walk);
        (
            walk.lock_write.clone(),
            std::mem::take(&mut walk.aliases),
            std::mem::take(&mut walk.moved),
        )
    };
    let (lock_write, aliases, moved) = lock_write;
    collide_with_local(&aliases, &mut errors);
    collide_with_each_other(&aliases, &mut errors);
    // Only a build that found no problem changes `hex.lock`.
    if let (Some((manifest, solved, git)), true) = (lock_write, errors.is_empty()) {
        let path = lock_dir.join("hex.lock");
        if let Err(message) = crate::registry::write_lock(&path, &manifest, &solved, &git) {
            note(
                &mut errors,
                file,
                Diagnostic::error(message, Span::empty(0))
                    .with_help("the versions were chosen, but `hex.lock` could not be written"),
            );
        }
    }
    if errors.is_empty() {
        Ok((
            Mounts {
                deps: out.into_iter().map(|placed| placed.root).collect(),
                built_in,
                tzdata: parsed.tzdata,
                windowed: parsed.windowed,
                app: parsed.app.clone(),
            },
            moved,
        ))
    } else {
        Err(errors)
    }
}

/// One manifest that asks for versions: its directory and file, its name
/// and its dependencies with `{ workspace = true }` already replaced.
struct Start {
    dir: PathBuf,
    file: SourceFile,
    name: String,
    deps: Vec<DepDecl>,
}

/// A package of a workspace (T187).
pub struct Member {
    pub dir: PathBuf,
    pub file: SourceFile,
    pub parsed: Parsed,
}

/// A workspace, read from its root `hex.toml` (T187, D110): the root, and
/// the members it lists, each read. The root is a member too when it has
/// `[package]`.
pub struct Workspace {
    pub root: PathBuf,
    pub file: SourceFile,
    pub parsed: Parsed,
    /// The root first if it is a package, then the listed members in the
    /// order of `members`.
    pub members: Vec<Member>,
}

/// The workspace that `dir` is a member of, if any: the closest
/// `hex.toml` above `dir` (or in it) with a `[workspace]` that lists it. A
/// folder under a workspace that is not listed is a package of its own.
/// A problem with the root or a member is returned as errors.
pub fn find_workspace(dir: &Path) -> Result<Option<Workspace>, Vec<ManifestFile>> {
    find_workspace_in(dir, None)
}

/// [`find_workspace`] that looks no higher than `bound`: the root of a
/// repository from git, whose workspace is its own (T190, D139 a).
fn find_workspace_in(
    dir: &Path,
    bound: Option<&Path>,
) -> Result<Option<Workspace>, Vec<ManifestFile>> {
    let Ok(start) = dir.canonicalize() else {
        return Ok(None);
    };
    for ancestor in start.ancestors() {
        if bound.is_some_and(|bound| !ancestor.starts_with(bound)) {
            break;
        }
        let path = ancestor.join("hex.toml");
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        if !text.contains("[workspace") {
            continue;
        }
        let file = SourceFile::new(path.display().to_string(), strip_bom(text));
        // A repository from git is a dependency, its workspace too.
        let parse = if bound.is_some() {
            parse_dependency
        } else {
            parse
        };
        let parsed = match parse(file.text()) {
            Ok(parsed) => parsed,
            Err(diagnostics) => return Err(vec![ManifestFile { file, diagnostics }]),
        };
        if parsed.workspace.is_none() {
            continue;
        }
        let workspace = read_workspace(ancestor.to_path_buf(), file, parsed, parse)?;
        // The root is in its workspace, a package or not.
        if ancestor == start || workspace.members.iter().any(|member| member.dir == start) {
            return Ok(Some(workspace));
        }
    }
    Ok(None)
}

/// Reads the members listed by the root `hex.toml` in `root`.
fn read_workspace(
    root: PathBuf,
    file: SourceFile,
    parsed: Parsed,
    parse: fn(&str) -> Result<Parsed, Vec<Diagnostic>>,
) -> Result<Workspace, Vec<ManifestFile>> {
    let mut errors = Vec::new();
    let mut members: Vec<Member> = Vec::new();
    if parsed.has_package {
        members.push(Member {
            dir: root.clone(),
            file: file.clone(),
            parsed: parsed.clone(),
        });
    }
    let decl = parsed.workspace.clone().unwrap_or(WorkspaceDecl {
        header: Span::empty(0),
        members: Vec::new(),
        dependencies: Vec::new(),
    });
    for (name, span) in &decl.members {
        let dir = match root.join(name).canonicalize() {
            Ok(dir) if dir.is_dir() => dir,
            _ => {
                note(
                    &mut errors,
                    &file,
                    Diagnostic::error(format!("cannot find workspace member `{name}`"), *span)
                        .with_label("no such folder")
                        .with_help(
                            "a member is a folder, relative to this `hex.toml`, with a \
                             `hex.toml` of its own",
                        ),
                );
                continue;
            }
        };
        if members.iter().any(|member| member.dir == dir) {
            let help = if dir == root {
                "the root is a member of its own workspace when it has `[package]`; remove \
                 this line"
            } else {
                "remove one of the lines"
            };
            note(
                &mut errors,
                &file,
                Diagnostic::error(format!("member `{name}` is listed twice"), *span)
                    .with_label("this folder is a member already")
                    .with_help(help),
            );
            continue;
        }
        let manifest = dir.join("hex.toml");
        let text = match std::fs::read_to_string(&manifest) {
            Ok(text) => strip_bom(text),
            Err(_) => {
                note(
                    &mut errors,
                    &file,
                    Diagnostic::error(format!("cannot find workspace member `{name}`"), *span)
                        .with_label("no `hex.toml` in this folder")
                        .with_help(
                            "a member is a folder, relative to this `hex.toml`, with a \
                             `hex.toml` of its own",
                        ),
                );
                continue;
            }
        };
        let member_file = SourceFile::new(manifest.display().to_string(), text);
        let member = match parse(member_file.text()) {
            Ok(member) => member,
            Err(diagnostics) => {
                errors.push(ManifestFile {
                    file: member_file,
                    diagnostics,
                });
                continue;
            }
        };
        if !member.has_package || member.workspace.is_some() {
            let (message, help) = if member.workspace.is_some() {
                (
                    format!("member `{name}` is a workspace of its own"),
                    "a workspace is not a member of another; list its members here instead",
                )
            } else {
                (
                    format!("member `{name}` has no `[package]`"),
                    "a member is a package: start its `hex.toml` with `[package]`",
                )
            };
            note(
                &mut errors,
                &file,
                Diagnostic::error(message, *span).with_help(help),
            );
            continue;
        }
        if let Some(registry) = &member.registry {
            let span = registry
                .path
                .as_ref()
                .or(registry.url.as_ref())
                .map_or(Span::empty(0), |(_, span)| *span);
            note(
                &mut errors,
                &member_file,
                Diagnostic::error(
                    "a member of a workspace has no `[registry]` of its own",
                    span,
                )
                .with_label("the workspace has one registry")
                .with_help(
                    "move `[registry]` to the `hex.toml` of the workspace root; it is \
                         one resolution, so one registry, for all members",
                ),
            );
        }
        if let Some(other) = members
            .iter()
            .find(|other| other.parsed.name == member.name)
        {
            note(
                &mut errors,
                &file,
                Diagnostic::error(
                    format!(
                        "two members are named `{}`: `{name}` and `{}`",
                        member.name,
                        other.dir.strip_prefix(&root).map_or_else(
                            |_| other.dir.display().to_string(),
                            |p| p.display().to_string()
                        )
                    ),
                    *span,
                )
                .with_label("same `[package].name`")
                .with_help("a member is found by its package name, so each needs its own"),
            );
            continue;
        }
        members.push(Member {
            dir,
            file: member_file,
            parsed: member,
        });
    }
    for dep in &decl.dependencies {
        if members.iter().any(|member| member.parsed.name == dep.key) {
            note(
                &mut errors,
                &file,
                Diagnostic::error(
                    format!(
                        "`{}` is a member of the workspace and a line of \
                         `[workspace.dependencies]`",
                        dep.key
                    ),
                    dep.key_span,
                )
                .with_label("a member has this name")
                .with_help(
                    "`{ workspace = true }` would take either one; remove this line, or \
                     rename the member or the dependency",
                ),
            );
        }
    }
    if errors.is_empty() {
        Ok(Workspace {
            root,
            file,
            parsed,
            members,
        })
    } else {
        Err(errors)
    }
}

impl Workspace {
    /// The manifests that ask for versions, the root first: every member
    /// has its requirements in the one resolution, whichever is built.
    fn starts(&self, errors: &mut Vec<ManifestFile>) -> Vec<Start> {
        let mut starts = vec![Start {
            dir: self.root.clone(),
            file: self.file.clone(),
            name: self.parsed.name.clone(),
            deps: Vec::new(),
        }];
        for member in &self.members {
            let deps = match inherit_in(Some(self), &member.file, &member.parsed.dependencies) {
                Ok(deps) => deps,
                Err(diagnostics) => {
                    errors.push(ManifestFile {
                        file: member.file.clone(),
                        diagnostics,
                    });
                    continue;
                }
            };
            if member.dir == self.root {
                starts[0].deps = deps;
            } else {
                starts.push(Start {
                    dir: member.dir.clone(),
                    file: member.file.clone(),
                    name: member.parsed.name.clone(),
                    deps,
                });
            }
        }
        starts
    }
}

/// `deps`, the dependencies of the package in `dir` whose manifest is
/// `file`, with every `{ workspace = true }` replaced (T187, D139 e): by
/// the member of that name, as a path, or by the line of that name in
/// `[workspace.dependencies]`. A package that is in no workspace may
/// have none.
pub fn inherit(
    dir: &Path,
    file: &SourceFile,
    deps: &[DepDecl],
) -> Result<Vec<DepDecl>, Vec<Diagnostic>> {
    inherit_bounded(dir, file, deps, None)
}

/// [`inherit`] for a package in a repository from git, whose workspace
/// is looked for no higher than the root of the repository `bound`.
fn inherit_bounded(
    dir: &Path,
    file: &SourceFile,
    deps: &[DepDecl],
    bound: Option<&Path>,
) -> Result<Vec<DepDecl>, Vec<Diagnostic>> {
    if !deps
        .iter()
        .any(|dep| matches!(dep.source, DepSource::Workspace { .. }))
    {
        return Ok(deps.to_vec());
    }
    // The error in the root or a member is shown with the file it is in.
    let workspace = find_workspace_in(dir, bound).unwrap_or(None);
    inherit_in(workspace.as_ref(), file, deps)
}

fn inherit_in(
    workspace: Option<&Workspace>,
    _file: &SourceFile,
    deps: &[DepDecl],
) -> Result<Vec<DepDecl>, Vec<Diagnostic>> {
    let mut out = Vec::with_capacity(deps.len());
    let mut errors = Vec::new();
    for dep in deps {
        let DepSource::Workspace { span } = dep.source else {
            out.push(dep.clone());
            continue;
        };
        let Some(workspace) = workspace else {
            errors.push(
                Diagnostic::error(
                    format!(
                        "`{}` is `{{ workspace = true }}`, but this package is in no workspace",
                        dep.key
                    ),
                    span,
                )
                .with_label("there is no workspace to take it from")
                .with_help(
                    "a workspace is the root `hex.toml` with `[workspace]` and `members`, and \
                     this folder must be one of its members; or write the source here",
                ),
            );
            continue;
        };
        if let Some(member) = workspace
            .members
            .iter()
            .find(|member| member.parsed.name == dep.key)
        {
            out.push(DepDecl {
                source: DepSource::Path {
                    path: member.dir.display().to_string(),
                    span,
                },
                ..dep.clone()
            });
            continue;
        }
        let line = workspace
            .parsed
            .workspace
            .as_ref()
            .and_then(|decl| decl.dependencies.iter().find(|line| line.key == dep.key));
        let Some(line) = line else {
            let names: Vec<&str> =
                workspace
                    .members
                    .iter()
                    .map(|member| member.parsed.name.as_str())
                    .chain(
                        workspace.parsed.workspace.iter().flat_map(|decl| {
                            decl.dependencies.iter().map(|line| line.key.as_str())
                        }),
                    )
                    .collect();
            let help = match closest(&dep.key, names.iter().copied()) {
                Some(near) => format!("did you mean `{near}`?"),
                None => format!(
                    "a member is taken by its package name, and a line by its key in \
                     `[workspace.dependencies]` of `{}`",
                    workspace.file.name()
                ),
            };
            errors.push(
                Diagnostic::error(
                    format!(
                        "`{}` is `{{ workspace = true }}`, but the workspace has no member or \
                         line of that name",
                        dep.key
                    ),
                    span,
                )
                .with_label("not a member, and not in `[workspace.dependencies]`")
                .with_help(help),
            );
            continue;
        };
        let source = match &line.source {
            DepSource::Path { path, .. } => DepSource::Path {
                path: workspace.root.join(path).display().to_string(),
                span,
            },
            DepSource::Version { version, .. } => DepSource::Version {
                version: version.clone(),
                span,
            },
            DepSource::Workspace { .. } => continue,
            DepSource::Git(decl) => {
                let mut decl = decl.clone();
                if crate::git::is_folder(&decl.git) {
                    decl.git = workspace.root.join(&decl.git).display().to_string();
                }
                decl.span = span;
                decl.git_span = span;
                decl.ref_span = span;
                decl.dir_span = span;
                DepSource::Git(decl)
            }
        };
        out.push(DepDecl {
            module: if dep.aliased {
                dep.module.clone()
            } else {
                line.module.clone()
            },
            aliased: dep.aliased || line.aliased,
            source,
            ..dep.clone()
        });
    }
    if errors.is_empty() {
        Ok(out)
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
    /// `hex fetch --locked`: `hex.lock` must be current as it is (D301).
    locked: bool,
    /// `hex update`: every `branch` is chosen again (D139 d).
    update: bool,
    /// The commits of the git dependencies (T190).
    git: HashMap<GitKey, Found>,
    /// The branches `hex update` moved.
    moved: Vec<Moved>,
    /// `hex.lock` is current and the cache holds all it lists: the
    /// packages come from the cache, with no registry (R15).
    offline: bool,
    /// Written when `hex.toml` changed or there is no lock yet (T105).
    lock_write: Option<(
        String,
        std::collections::BTreeMap<String, crate::registry::Solved>,
        Vec<GitLocked>,
    )>,
}

/// Where the package that is being walked came from: what its own
/// dependencies may be (T190, D139 a).
#[derive(Clone)]
enum Origin {
    /// The program, or a folder it reaches by `path`.
    Local,
    /// A registry: nothing on this machine.
    Registry,
    /// A repository from git, which is `root` here: its `path`s stay inside.
    Repo { root: PathBuf },
}

impl Origin {
    fn root(&self) -> Option<&Path> {
        match self {
            Origin::Repo { root } => Some(root),
            _ => None,
        }
    }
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
    lock_dir: &Path,
    starts: &[Start],
    registry: Option<&crate::registry::Registry>,
    walk: &mut Walk<'_>,
) {
    let file = &starts[0].file;
    // The first pass reads only what is on this machine: the manifests of
    // the program and of the folders it reaches by `path`. `hex.lock` is
    // current when their text is what it was.
    let mut files: Vec<(SourceFile, String)> = Vec::new();
    let mut reqs: Vec<(usize, DepDecl)> = Vec::new();
    let mut seen: Vec<PathBuf> = starts.iter().map(|start| start.dir.clone()).collect();
    for start in starts {
        files.push((start.file.clone(), start.name.clone()));
        let origin = files.len() - 1;
        collect_requirements(
            &start.dir,
            &start.deps,
            origin,
            (&mut files, &mut reqs, &mut seen),
            None,
            &mut |_, _, _, _| None,
        );
    }
    if reqs.is_empty() {
        return;
    }
    let has_git = reqs
        .iter()
        .any(|(_, dep)| matches!(dep.source, DepSource::Git(_)));
    if registry.is_none() && !has_git {
        return;
    }
    let texts: Vec<&str> = files.iter().map(|(f, _)| f.text()).collect();
    let manifest = crate::registry::digest(texts.join("\0").as_bytes());
    let lock_path = lock_dir.join("hex.lock");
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
    let lock_git: Vec<GitLocked> = lock.as_ref().map_or(Vec::new(), |lock| lock.git.clone());
    if walk.editor {
        if let Some(lock) = lock {
            walk.resolved = lock.packages;
        }
        if has_git {
            let mut pass = Pass::new(lock_dir, Mode::Editor, &lock_git);
            run_git_pass(starts, &mut pass);
            let had_errors = pass.errors.len();
            for (origin, diagnostic) in pass.errors.drain(..) {
                note(walk.errors, &origin, diagnostic);
            }
            if had_errors == 0 {
                walk.git = std::mem::take(&mut pass.found);
            }
        }
        return;
    }
    let pins = match &lock {
        Some(lock) if lock.manifest == manifest => crate::registry::Pins::Exact(&lock.packages),
        Some(lock) => crate::registry::Pins::Prefer(&lock.packages),
        None => crate::registry::Pins::None,
    };
    let current = matches!(pins, crate::registry::Pins::Exact(_));
    if walk.locked && !current {
        let (what, because) = match &lock {
            None => ("is missing", "there is no `hex.lock`"),
            Some(_) => (
                "is out of date",
                "`hex.toml` changed since `hex.lock` was written",
            ),
        };
        note(
            walk.errors,
            file,
            Diagnostic::error(
                format!("`hex.lock` {what}, and `--locked` does not write it"),
                Span::empty(0),
            )
            .with_help(format!(
                "{because}; run `hex fetch` without `--locked` to write it, and commit it"
            )),
        );
        return;
    }
    // The second pass chooses and downloads the commits of git
    // dependencies, and reads the manifests of those packages for what
    // they need from the registry.
    let mode = if walk.locked {
        Mode::Locked
    } else if walk.update {
        Mode::Update
    } else {
        Mode::Normal
    };
    let mut pass = Pass::new(lock_dir, mode, &lock_git);
    let (files, reqs) = run_git_pass(starts, &mut pass);
    if !pass.errors.is_empty() {
        for (origin, diagnostic) in pass.errors.drain(..) {
            note(walk.errors, &origin, diagnostic);
        }
        return;
    }
    walk.git = std::mem::take(&mut pass.found);
    walk.moved = std::mem::take(&mut pass.moved);
    let entries = std::mem::take(&mut pass.entries);
    let changed = !current || pass.fresh;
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
            _ => None,
        })
        .collect();
    let Some(registry) = registry else {
        // No version to choose; a version that needs a registry is told so
        // when the packages are mounted.
        if changed && !entries.is_empty() {
            walk.lock_write = Some((manifest, std::collections::BTreeMap::new(), entries));
        }
        return;
    };
    if roots.is_empty() {
        if changed {
            walk.lock_write = Some((manifest, std::collections::BTreeMap::new(), entries));
        }
        return;
    }
    // Nothing to choose and nothing to download: no registry is asked, so
    // a build works without a network (R15).
    if let (true, Some(lock)) = (current, &lock) {
        if crate::registry::cache_is_complete(&lock.packages) {
            walk.resolved = lock.packages.clone();
            walk.offline = true;
            if changed {
                walk.lock_write = Some((manifest, lock.packages.clone(), entries));
            }
            return;
        }
    }
    match crate::registry::solve(registry, &roots, pins) {
        Ok(solved) => {
            if changed {
                walk.lock_write = Some((manifest, solved.clone(), entries));
            }
            walk.resolved = solved;
        }
        Err(error) => {
            // A lock that fits `hex.toml` needs no choosing, only the
            // packages: when some are not in the cache and the registry
            // cannot be read, say so, and how to have them (D303).
            if let (true, Some(lock)) = (current, &lock) {
                if let Some(diagnostic) = not_downloaded(lock, &reqs, &error) {
                    let origin = files[diagnostic.1].0.clone();
                    note(walk.errors, &origin, diagnostic.0);
                    return;
                }
            }
            let origin = files[error.origin].0.clone();
            note(walk.errors, &origin, *error.diagnostic);
        }
    }
}

/// The second pass of [`resolve_versions`]: every manifest the program
/// reaches, through `path` and through git, with the version requirements
/// they make, as the files and the requirements with the index of their file.
fn run_git_pass(starts: &[Start], pass: &mut Pass) -> (ManifestFiles, Requirements) {
    let mut files: Vec<(SourceFile, String)> = Vec::new();
    let mut reqs: Vec<(usize, DepDecl)> = Vec::new();
    let mut seen: Vec<PathBuf> = starts.iter().map(|start| start.dir.clone()).collect();
    for start in starts {
        files.push((start.file.clone(), start.name.clone()));
        let origin = files.len() - 1;
        collect_requirements(
            &start.dir,
            &start.deps,
            origin,
            (&mut files, &mut reqs, &mut seen),
            None,
            &mut |dep, decl, from, file| pass.resolve(dep, decl, from, file),
        );
    }
    (files, reqs)
}

/// The error for a build whose lock is current but whose cache lacks some
/// of its packages while the registry gave `cause` (D303), and the index
/// of the file it points into: the line of the first of them that a
/// `hex.toml` names. `None` when the cache is complete, so the registry's
/// own error is the one to show.
fn not_downloaded(
    lock: &crate::registry::Lock,
    reqs: &[(usize, DepDecl)],
    cause: &crate::registry::SolveError,
) -> Option<(Diagnostic, usize)> {
    let missing = crate::registry::missing_from_cache(&lock.packages)?;
    let (first, rest) = missing.split_first()?;
    let named = |id: &str| {
        reqs.iter().find_map(|(origin, dep)| match &dep.source {
            DepSource::Version { span, .. } if dep.key == id => Some((*origin, *span)),
            _ => None,
        })
    };
    let list: Vec<String> = missing
        .iter()
        .map(|(id, version)| format!("`{id}` {version}"))
        .collect();
    let message = if rest.is_empty() {
        format!(
            "{} is not downloaded, and the registry cannot be reached",
            list[0]
        )
    } else {
        format!(
            "{} are not downloaded, and the registry cannot be reached",
            list.join(", ")
        )
    };
    let (origin, span) = named(&first.0)
        .or_else(|| missing.iter().find_map(|(id, _)| named(id)))
        .unwrap_or((0, Span::empty(0)));
    let mut diagnostic = Diagnostic::error(message, span);
    if span != Span::empty(0) {
        diagnostic = diagnostic.with_label("this version is in `hex.lock` but not in the cache");
    }
    Some((
        diagnostic.with_help(format!(
            "run `hex fetch` while the registry can be reached; a build needs no network \
             afterwards\n  the registry said: {}",
            cause.diagnostic.message
        )),
        origin,
    ))
}

/// The manifests a pass reached, each with the package name, and the
/// requirements of a manifest with the index of its file.
type ManifestFiles = Vec<(SourceFile, String)>;
type Requirements = Vec<(usize, DepDecl)>;

/// What picks the folder of a git dependency while requirements are
/// collected: the line, where its `hex.toml` is, and that manifest; the
/// folder of the package and the root of its repository.
type GitResolve<'a> =
    dyn FnMut(&DepDecl, &GitDecl, &Path, &SourceFile) -> Option<(PathBuf, PathBuf)> + 'a;

/// The version requirements in `deps` and in the packages its `path` and
/// `git` dependencies reach, each with the index of its file in `files`.
/// Problems in those files are left to [`walk_deps`], which reports them.
/// `bound` is the root of the repository `dir` is in, when it is in one.
fn collect_requirements(
    dir: &Path,
    deps: &[DepDecl],
    origin: usize,
    (files, reqs, seen): (&mut ManifestFiles, &mut Requirements, &mut Vec<PathBuf>),
    bound: Option<&Path>,
    git: &mut GitResolve<'_>,
) {
    for dep in deps {
        let (child, child_bound) = match &dep.source {
            DepSource::Path { path, .. } => {
                let Ok(child) = dir.join(path).canonicalize() else {
                    continue;
                };
                if bound.is_some_and(|bound| !child.starts_with(bound)) {
                    continue;
                }
                (child, bound.map(Path::to_path_buf))
            }
            DepSource::Git(decl) => {
                reqs.push((origin, dep.clone()));
                if bound.is_some() && crate::git::is_folder(&decl.git) {
                    continue;
                }
                let Some((package, root)) = git(dep, decl, dir, &files[origin].0) else {
                    continue;
                };
                (package, Some(root))
            }
            _ => {
                reqs.push((origin, dep.clone()));
                continue;
            }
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
        let Ok(parsed) = parse_dependency(child_file.text()) else {
            continue;
        };
        let Ok(inherited) = inherit_bounded(
            &child,
            &child_file,
            &parsed.dependencies,
            child_bound.as_deref(),
        ) else {
            continue;
        };
        files.push((child_file, parsed.name.clone()));
        let index = files.len() - 1;
        collect_requirements(
            &child,
            &inherited,
            index,
            (&mut *files, &mut *reqs, &mut *seen),
            child_bound.as_deref(),
            git,
        );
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

/// `origin` says where the package came from: one from the registry may not
/// reach a directory on this machine through a `path` dependency, and one
/// from git reaches only its own repository.
fn walk_deps(
    from: &Path,
    file: &SourceFile,
    deps: &[DepDecl],
    (importer, origin): (u32, Origin),
    walk: &mut Walk<'_>,
) {
    for dep in deps {
        let mut git_root: Option<PathBuf> = None;
        if let (Origin::Registry, DepSource::Path { span, .. }) = (&origin, &dep.source) {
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
            DepSource::Git(decl) => {
                let folder = crate::git::is_folder(&decl.git);
                let refused = match &origin {
                    Origin::Registry => Some((
                        format!(
                            "a package from the registry depends on the git repository `{}`",
                            dep.key
                        ),
                        "not allowed in a published package",
                        "`hex publish` refuses git dependencies; publish a fixed version",
                    )),
                    Origin::Repo { .. } if folder => Some((
                        format!(
                            "a package from git depends on the folder `{}` on this machine",
                            decl.git
                        ),
                        "this folder is not in the repository",
                        "another machine has no such folder; depend on a URL, or on a \
                         `path` inside the repository",
                    )),
                    _ => None,
                };
                if let Some((message, label, help)) = refused {
                    note(
                        walk.errors,
                        file,
                        Diagnostic::error(message, decl.span)
                            .with_label(label)
                            .with_help(help),
                    );
                    continue;
                }
                let Ok(source) = crate::git::Source::new(&decl.git, from) else {
                    // The first pass said why.
                    continue;
                };
                let key = source.key(decl.dir.as_deref(), decl.kind, &decl.reference);
                let Some(found) = walk.git.get(&key) else {
                    if walk.errors.is_empty() && !walk.editor {
                        note(
                            walk.errors,
                            file,
                            Diagnostic::error(
                                format!("no commit of `{}` was chosen", dep.key),
                                decl.span,
                            )
                            .with_help("delete `hex.lock` to choose the commits again"),
                        );
                    }
                    continue;
                };
                let root = found.root.clone();
                let package = git_pass::package_dir(&root, decl);
                if !package.join("hex.toml").is_file() {
                    note(
                        walk.errors,
                        file,
                        no_manifest_in_repo(decl, &source, &root, &package),
                    );
                    continue;
                }
                git_root = Some(root);
                package
            }
            DepSource::Workspace { span } => {
                // `inherit` replaced every one of these; this is a guard.
                note(
                    walk.errors,
                    file,
                    Diagnostic::error(
                        format!("dependency `{}` is `{{ workspace = true }}`", dep.key),
                        *span,
                    )
                    .with_help("this package is not read through its workspace"),
                );
                continue;
            }
            DepSource::Path { path, span } => {
                let joined = from.join(path);
                // A path that goes out of the repository is told so even
                // when nothing is there.
                let outside = origin.root().is_some_and(|root| {
                    !crate::git::clean(&joined).starts_with(root)
                        || joined
                            .canonicalize()
                            .is_ok_and(|real| !real.starts_with(root))
                });
                match joined.canonicalize() {
                    _ if outside => {
                        note(
                            walk.errors,
                            file,
                            Diagnostic::error(
                                format!(
                                    "a package from git depends on the path `{}`, which is \
                                     outside its repository",
                                    dep.key
                                ),
                                *span,
                            )
                            .with_label("not in the repository of this package")
                            .with_help(
                                "a package from git reads only its own repository; the \
                                 repository should hold what the package needs",
                            ),
                        );
                        continue;
                    }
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
        let parsed = match parse_dependency(child_file.text()) {
            Ok(parsed) => parsed,
            Err(diagnostics) => {
                walk.errors.push(ManifestFile {
                    file: child_file,
                    diagnostics,
                });
                continue;
            }
        };
        let child_origin = match &dep.source {
            DepSource::Version { .. } => Origin::Registry,
            DepSource::Git(_) => Origin::Repo {
                root: git_root.clone().expect("a git package has a root"),
            },
            _ => origin.clone(),
        };
        if let (DepSource::Git(decl), false) = (&dep.source, parsed.name == dep.key) {
            note(
                walk.errors,
                file,
                key_is_not_the_name(dep, decl, &parsed.name),
            );
            continue;
        }
        let parsed = match inherit_bounded(
            &canon,
            &child_file,
            &parsed.dependencies,
            child_origin.root(),
        ) {
            Ok(dependencies) => Parsed {
                dependencies,
                ..parsed
            },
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
        walk_deps(
            &canon,
            &child_file,
            &parsed.dependencies,
            (package, child_origin),
            walk,
        );
        walk.stack.pop();
        place(walk, dep, &canon, package, (importer, from, file));
    }
}

/// `dir` of a git dependency, or the repository, has no `hex.toml` (D139 a).
fn no_manifest_in_repo(
    decl: &GitDecl,
    source: &crate::git::Source,
    root: &Path,
    package: &Path,
) -> Diagnostic {
    let _ = package;
    let where_ = match &decl.dir {
        Some(dir) => format!("`{dir}` of `{}`", source.written),
        None => format!("the root of `{}`", source.written),
    };
    let (span, label) = match &decl.dir {
        Some(_) => (
            decl.dir_span,
            "this folder of the repository has no package",
        ),
        None => (
            decl.git_span,
            "this repository has no `hex.toml` at its root",
        ),
    };
    let others = crate::git::packages_in(root);
    let help = if others.is_empty() {
        "this repository has no package: no folder of it has a `hex.toml`".to_string()
    } else {
        let list: Vec<String> = others
            .iter()
            .map(|dir| {
                if dir == "." {
                    "the root".to_string()
                } else {
                    format!("`{dir}`")
                }
            })
            .collect();
        format!(
            "these folders of the repository have a `hex.toml`: {}; name one with `dir = \"...\"`",
            list.join(", ")
        )
    };
    Diagnostic::error(format!("no `hex.toml` in {where_}"), span)
        .with_label(label)
        .with_help(help)
}

/// The key of a git dependency is the name of its package (D139 b).
fn key_is_not_the_name(dep: &DepDecl, decl: &GitDecl, name: &str) -> Diagnostic {
    let help = if name.is_empty() {
        "the `hex.toml` of that folder has no `[package]`; name a folder that is a package with \
         `dir`"
            .to_string()
    } else {
        format!(
            "write `{name} = {{ git = \"{}\", ... }}`, and name the module with `as = \"{}\"` \
             if you want another name in your code",
            decl.git,
            module_from_key(name).unwrap_or_else(|| "Name".to_string())
        )
    };
    Diagnostic::error(
        if name.is_empty() {
            format!("`{}` is the key of a folder that is not a package", dep.key)
        } else {
            format!(
                "`{}` is the key of a package that is called `{name}`",
                dep.key
            )
        },
        dep.key_span,
    )
    .with_label("a key is the name of the package")
    .with_help(help)
}

fn source_span(dep: &DepDecl) -> Span {
    match &dep.source {
        DepSource::Path { span, .. }
        | DepSource::Version { span, .. }
        | DepSource::Workspace { span } => *span,
        DepSource::Git(decl) => decl.span,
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
             move what they share (the types, or the routes) into a package of its own, a \
             contract package, and have each depend on that",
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
    App,
    Scripts,
    Browser,
    Workspace,
    WorkspaceDependencies,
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
    native_js: Option<NativeJs>,
    native_memory: Option<u32>,
    opened_build: bool,
    tzdata: Option<bool>,
    opened_browser: bool,
    /// Every `[browser]` name, including lines that were rejected.
    browser_names: Vec<String>,
    browser: Vec<BrowserDecl>,
    windows_console: Option<bool>,
    app_header: Option<Span>,
    /// The fields of `[app]` that were written, as the error for a second
    /// one needs to know, also of those that were rejected.
    app_keys: Vec<String>,
    app_id: Option<String>,
    app_name: Option<String>,
    app_icon: Option<String>,
    app_orientation: Option<Orientation>,
    app_files: Vec<String>,
    /// The manifest of a dependency: see [`parse_dependency`].
    dependency: bool,
    opened_scripts: bool,
    /// Every `[scripts]` name, including lines that were rejected.
    script_names: Vec<String>,
    scripts: Vec<(String, String)>,
    /// Every dependency key, including lines that were rejected.
    dep_keys: Vec<String>,
    deps: Vec<DepDecl>,
    opened_modules: bool,
    /// Every `[modules]` name, including lines that were rejected.
    module_names: Vec<String>,
    modules: Vec<ModuleDecl>,
    workspace_header: Option<Span>,
    workspace_members: Option<Vec<(String, Span)>>,
    opened_workspace_dependencies: bool,
    /// [`Parser::dep_keys`] and [`Parser::deps`] for
    /// `[workspace.dependencies]`.
    workspace_dep_keys: Vec<String>,
    workspace_deps: Vec<DepDecl>,
}

/// How the field `key` of `[build]` is written, when there is one.
fn build_example(key: &str) -> Option<&'static str> {
    match key {
        "tzdata" => Some("tzdata = true"),
        "windows-console" => Some("windows-console = false"),
        _ => None,
    }
}

/// Whether `text` can be the id of an app, as Apple takes it.
fn is_app_id(text: &str) -> bool {
    let is_part = |part: &str| {
        !part.is_empty() && (part.chars()).all(|c| c.is_ascii_alphanumeric() || c == '-')
    };
    text.contains('.') && text.split('.').all(is_part)
}

/// Whether `text` can be the name of an app, and of its folder.
fn is_app_name(text: &str) -> bool {
    !text.trim().is_empty()
        && !text.starts_with('.')
        && !text.contains(['/', '\\', ':'])
        && !text.chars().any(char::is_control)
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
            native_js: None,
            native_memory: None,
            opened_build: false,
            tzdata: None,
            opened_browser: false,
            browser_names: Vec::new(),
            browser: Vec::new(),
            windows_console: None,
            app_header: None,
            app_keys: Vec::new(),
            app_id: None,
            app_name: None,
            app_icon: None,
            app_orientation: None,
            app_files: Vec::new(),
            dependency: false,
            opened_scripts: false,
            script_names: Vec::new(),
            scripts: Vec::new(),
            dep_keys: Vec::new(),
            deps: Vec::new(),
            opened_modules: false,
            module_names: Vec::new(),
            modules: Vec::new(),
            workspace_header: None,
            workspace_members: None,
            opened_workspace_dependencies: false,
            workspace_dep_keys: Vec::new(),
            workspace_deps: Vec::new(),
        }
    }

    fn finish(mut self) -> Result<Parsed, Vec<Diagnostic>> {
        self.require();
        let registry = self.registry_decl();
        let native = self.native_decl();
        let app = self.app_decl();
        self.modules_and_dependencies();
        self.diagnostics.sort_by_key(|d| d.primary.span.start);
        if self.diagnostics.is_empty() {
            let workspace = self.workspace_header.map(|header| WorkspaceDecl {
                header,
                members: self.workspace_members.take().unwrap_or_default(),
                dependencies: std::mem::take(&mut self.workspace_deps),
            });
            Ok(Parsed {
                has_package: self.package_header.is_some(),
                workspace,
                name: self.name.unwrap_or_default(),
                version: self.version.unwrap_or_default(),
                dependencies: self.deps,
                modules: self.modules,
                registry,
                native_js: self.native_js.take(),
                native_memory: self.native_memory,
                native,
                tzdata: self.tzdata.unwrap_or(false),
                browser: self.browser,
                windowed: self.windows_console == Some(false),
                app,
                scripts: self.scripts,
            })
        } else {
            Err(self.diagnostics)
        }
    }

    fn require(&mut self) {
        let Some(header) = self.package_header else {
            // A root that is only a workspace has no package (T187).
            if self.workspace_header.is_some() {
                if self.workspace_members.is_none() {
                    let header = self.workspace_header.unwrap_or(Span::empty(0));
                    self.error(
                        "`[workspace]` has no `members`",
                        header,
                        "list the member folders: `members = [\"api\", \"web\"]`",
                    );
                }
                return;
            }
            self.error(
                "hex.toml has no `[package]` section",
                Span::empty(0),
                "start the file with `[package]`, then `name`, `version` and `hex`",
            );
            return;
        };
        if self.workspace_header.is_some() && self.workspace_members.is_none() {
            let header = self.workspace_header.unwrap_or(Span::empty(0));
            self.error(
                "`[workspace]` has no `members`",
                header,
                "list the member folders: `members = [\"api\", \"web\"]`",
            );
        }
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
        if name == "workspace" {
            if self.workspace_header.is_some() {
                self.error(
                    "duplicate section `[workspace]`",
                    span,
                    "keep a single `[workspace]` section",
                );
                self.section = Section::Skip;
            } else {
                self.workspace_header = Some(span);
                self.section = Section::Workspace;
            }
            return;
        }
        if name == "workspace.dependencies" {
            if self.opened_workspace_dependencies {
                self.error(
                    "duplicate section `[workspace.dependencies]`",
                    span,
                    "keep a single `[workspace.dependencies]` section",
                );
                self.section = Section::Skip;
            } else {
                self.opened_workspace_dependencies = true;
                self.section = Section::WorkspaceDependencies;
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
        if name == "app" {
            if self.app_header.is_some() {
                self.error(
                    "duplicate section `[app]`",
                    span,
                    "keep a single `[app]` section",
                );
                self.section = Section::Skip;
            } else {
                self.app_header = Some(span);
                self.section = Section::App;
            }
            return;
        }
        if name == "scripts" {
            if self.dependency {
                self.section = Section::Skip;
            } else if self.opened_scripts {
                self.error(
                    "duplicate section `[scripts]`",
                    span,
                    "keep a single `[scripts]` section",
                );
                self.section = Section::Skip;
            } else {
                self.opened_scripts = true;
                self.section = Section::Scripts;
            }
            return;
        }
        if name.starts_with("scripts.") {
            if !self.dependency {
                self.error(
                    format!("`[{name}]` is not how a script is written"),
                    span,
                    "write `[scripts]` and the script under it, as in `bundle = \"./bundle.sh\"`",
                );
            }
            self.section = Section::Skip;
            return;
        }
        if name == "browser" {
            if self.opened_browser {
                self.error(
                    "duplicate section `[browser]`",
                    span,
                    "keep a single `[browser]` section",
                );
                self.section = Section::Skip;
            } else {
                self.opened_browser = true;
                self.section = Section::Browser;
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
                 `[registry]`, `[native]`, `[build]`, `[browser]`, `[app]`, `[scripts]`, \
                 `[workspace]` and `[workspace.dependencies]`",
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
        if matches!(
            self.section,
            Section::Dependencies | Section::WorkspaceDependencies
        ) {
            self.dependency(key, key_span);
            return;
        }
        if self.section == Section::Workspace {
            self.set_workspace(&key, key_span);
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
            if key == "js" && self.peek() == Some('[') {
                self.set_native_modules(key_span);
                return;
            }
            let value = self.string_value();
            self.finish_line();
            self.set_native(&key, key_span, value);
            return;
        }
        if self.section == Section::Browser {
            let value = self.string_value_or(
                "write the folder its program goes to in double quotes, as in `\"public\"`",
            );
            self.finish_line();
            self.set_browser(key, key_span, value);
            return;
        }
        if self.section == Section::Build {
            self.set_build(&key, key_span);
            return;
        }
        if self.section == Section::App {
            self.set_app(&key, key_span);
            return;
        }
        if self.section == Section::Scripts {
            self.set_script(key, key_span);
            return;
        }
        if let (Some(example), Section::None | Section::Package) =
            (build_example(&key), self.section)
        {
            self.skip_line();
            self.error(
                format!("`{key}` is a build setting, not a package field"),
                key_span,
                format!(
                    "write it under its own section: `[build]`, then `{example}` on the next line"
                ),
            );
            return;
        }
        let value = self.string_value();
        self.finish_line();
        self.set_field(&key, key_span, value);
    }

    /// Whether the line being read is in `[workspace.dependencies]`.
    fn in_workspace_dependencies(&self) -> bool {
        self.section == Section::WorkspaceDependencies
    }

    fn push_dependency(&mut self, dep: DepDecl) {
        if self.in_workspace_dependencies() {
            self.workspace_deps.push(dep);
        } else {
            self.deps.push(dep);
        }
    }

    fn dependency(&mut self, key: String, key_span: Span) {
        let keys = if self.in_workspace_dependencies() {
            &mut self.workspace_dep_keys
        } else {
            &mut self.dep_keys
        };
        if keys.iter().any(|seen| seen == &key) {
            self.error(
                format!("dependency `{key}` is set twice"),
                key_span,
                "remove this line",
            );
            self.skip_line();
            return;
        }
        keys.push(key.clone());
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
        let alias_written = alias.is_some();
        let Some((module, _)) = self.module_of(&key, key_span, alias) else {
            return;
        };
        self.push_dependency(DepDecl {
            key,
            key_span,
            module,
            aliased: alias_written,
            source: DepSource::Version {
                version: version.to_string(),
                span,
            },
        });
    }

    fn dependency_table(&mut self, key: String, key_span: Span, fields: Vec<Field>) {
        let mut path = None;
        let mut version = None;
        let mut alias = None;
        let mut workspace = None;
        let mut git = None;
        let mut tag = None;
        let mut rev = None;
        let mut branch = None;
        let mut dir = None;
        let table_span = match (fields.first(), fields.last()) {
            (Some(first), Some(last)) => Span::new(first.1.start, last.3.end.max(first.1.start)),
            _ => key_span,
        };
        for (name, name_span, text, text_span, bare) in fields {
            if name == "workspace" {
                if !bare || text != "true" {
                    self.error(
                        "`workspace` is `true` or absent",
                        text_span,
                        "write `{ workspace = true }`, or write the source of the package here",
                    );
                    continue;
                }
                if workspace.is_some() {
                    self.error(
                        "dependency field `workspace` is set twice",
                        name_span,
                        "remove this field",
                    );
                    continue;
                }
                workspace = Some(text_span);
                continue;
            }
            if bare {
                self.error(
                    format!("`{name}` is written in double quotes"),
                    text_span,
                    format!("write `{name} = \"...\"`"),
                );
                continue;
            }
            let slot = match name.as_str() {
                "path" => &mut path,
                "version" => &mut version,
                "as" => &mut alias,
                "git" => &mut git,
                "tag" => &mut tag,
                "rev" => &mut rev,
                "branch" => &mut branch,
                "dir" => &mut dir,
                _ => {
                    self.error(
                        format!("unknown dependency field `{name}`"),
                        name_span,
                        "a dependency has `path`, `version`, `git`, `workspace` and `as`",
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
        if let Some(span) = workspace {
            let other = path
                .as_ref()
                .or(version.as_ref())
                .or(git.as_ref())
                .map(|(_, span)| *span);
            self.workspace_dependency(key, key_span, span, other, alias);
            return;
        }
        if git.is_some() || tag.is_some() || rev.is_some() || branch.is_some() || dir.is_some() {
            let parts = GitFields {
                git,
                tag,
                rev,
                branch,
                dir,
                table_span,
            };
            self.git_dependency(key, key_span, parts, path.or(version), alias);
            return;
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
                    format!("dependency `{key}` has no `path`, `version` or `git`"),
                    key_span,
                    "write `{ path = \"../pkg\" }`, a version such as `\"2.3\"`, or \
                     `{ git = \"https://...\", tag = \"v1.0.0\" }`",
                );
            }
            (None, Some((text, span))) => {
                self.version_dependency(key, key_span, &text, span, alias);
            }
            (Some((text, span)), None) => self.path_dependency(key, key_span, text, span, alias),
        }
    }

    /// `{ git = "...", tag | rev | branch = "...", dir = "..." }` (T190,
    /// D139): `other` is a `path` or `version` written beside it.
    fn git_dependency(
        &mut self,
        key: String,
        key_span: Span,
        fields: GitFields,
        other: Option<(String, Span)>,
        alias: Option<(String, Span)>,
    ) {
        let GitFields {
            git,
            tag,
            rev,
            branch,
            dir,
            table_span,
        } = fields;
        let Some((url, git_span)) = git else {
            let (name, span) = [
                ("tag", &tag),
                ("rev", &rev),
                ("branch", &branch),
                ("dir", &dir),
            ]
            .into_iter()
            .find_map(|(name, field)| field.as_ref().map(|(_, span)| (name, *span)))
            .expect("a git field is written");
            self.error(
                format!("`{name}` belongs to a git dependency, which has `git`"),
                span,
                format!("write `git = \"https://...\"` as well, or remove `{name}`"),
            );
            return;
        };
        if let Some((_, span)) = other {
            self.error(
                "a dependency is a path, a version, or a git repository, not several",
                span,
                "remove this field, or remove `git`",
            );
            return;
        }
        if let Err(message) = crate::git::check_written(&url) {
            self.error(
                message,
                git_span,
                "`git` is the URL of a repository, or a folder on this machine that is one",
            );
            return;
        }
        let refs: Vec<(crate::git::RefKind, String, Span)> = [
            (crate::git::RefKind::Tag, tag),
            (crate::git::RefKind::Rev, rev),
            (crate::git::RefKind::Branch, branch),
        ]
        .into_iter()
        .filter_map(|(kind, field)| field.map(|(text, span)| (kind, text, span)))
        .collect();
        let folder = crate::git::is_folder(&url);
        let Some((kind, reference, ref_span)) = refs.first().cloned() else {
            let mut help =
                "write `tag = \"v1.0.0\"`, `rev = \"<commit>\"` or `branch = \"main\"`".to_string();
            if folder {
                help.push_str(&format!(
                    "\n  to read the folder as it is, with changes that are not committed, write \
                     `path = \"{}\"` instead of `git`",
                    url.replace('\\', "\\\\").replace('"', "\\\"")
                ));
            }
            self.diagnostics.push(
                Diagnostic::error(
                    format!("dependency `{key}` has `git` but none of `tag`, `rev` or `branch`"),
                    table_span,
                )
                .with_label("a git dependency reads one commit")
                .with_help(help),
            );
            return;
        };
        if let Some((_, _, span)) = refs.get(1) {
            self.error(
                "a git dependency has one of `tag`, `rev` and `branch`",
                *span,
                "remove this field, or the one before it",
            );
            return;
        }
        if kind == crate::git::RefKind::Rev && !crate::git::is_sha(&reference) {
            self.error(
                "`rev` is the full sha of a commit, 40 hexadecimal digits",
                ref_span,
                "`git rev-parse <rev>` prints the full sha; or use `tag` or `branch`",
            );
            return;
        }
        if reference.is_empty() {
            self.error(
                format!("`{}` must not be empty", kind.word()),
                ref_span,
                "write the name of the tag or branch",
            );
            return;
        }
        let (dir, dir_span) = match dir {
            Some((text, span)) => match crate::git::normalize_dir(&text) {
                Ok(dir) => (Some(dir), span),
                Err(message) => {
                    self.error(
                        message,
                        span,
                        "`dir` is the folder of the package in the repository, such as `\"v3\"`",
                    );
                    return;
                }
            },
            None => (None, table_span),
        };
        let alias_written = alias.is_some();
        let Some((module, _)) = self.module_of(&key, key_span, alias) else {
            return;
        };
        self.push_dependency(DepDecl {
            key,
            key_span,
            module,
            aliased: alias_written,
            source: DepSource::Git(GitDecl {
                git: url,
                git_span,
                kind,
                reference,
                ref_span,
                dir,
                dir_span,
                span: table_span,
            }),
        });
    }

    /// `{ workspace = true }` (T187): a member, or a line of
    /// `[workspace.dependencies]`, chosen once the workspace is read.
    fn workspace_dependency(
        &mut self,
        key: String,
        key_span: Span,
        span: Span,
        other: Option<Span>,
        alias: Option<(String, Span)>,
    ) {
        if self.in_workspace_dependencies() {
            self.error(
                "`[workspace.dependencies]` is where a line takes its source; \
                 `{ workspace = true }` is not written there",
                span,
                "write the source of the package: a version, or `{ path = \"...\" }`",
            );
            return;
        }
        if let Some(other) = other {
            self.error(
                "a dependency is `{ workspace = true }`, a path, or a version",
                other,
                "remove this field, or remove `workspace`",
            );
            return;
        }
        let alias_written = alias.is_some();
        let Some((module, _)) = self.module_of(&key, key_span, alias) else {
            return;
        };
        self.push_dependency(DepDecl {
            key,
            key_span,
            module,
            aliased: alias_written,
            source: DepSource::Workspace { span },
        });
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
        let alias_written = alias.is_some();
        let Some((module, _)) = self.module_of(&key, key_span, alias) else {
            return;
        };
        self.push_dependency(DepDecl {
            key,
            key_span,
            module,
            aliased: alias_written,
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
        if !matches!(key, "crate" | "js" | "memory") {
            self.error(
                format!("unknown native field `{key}`"),
                key_span,
                "`[native]` has `crate`, the Cargo package directory, and for the browser `js`, \
                 a module, and `memory`, the most that a program can have",
            );
            return;
        }
        let Some((text, span)) = value else {
            return;
        };
        if key == "js" {
            return self.set_native_js(key_span, text, span);
        }
        if key == "memory" {
            return self.set_native_memory(key_span, &text, span);
        }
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

    /// `js = "native/ui.js"` of `[native]`.
    fn set_native_js(&mut self, key_span: Span, text: String, span: Span) {
        if !self.is_module(&text, span) {
            return;
        }
        self.put_native_js(key_span, NativeJs::One(text));
    }

    /// `js = ["native/ui.js", "native/lists.js"]` of `[native]` (D416).
    fn set_native_modules(&mut self, key_span: Span) {
        let start = self.i;
        let Some(files) = self.string_array(
            "files",
            "js = [\"native/ui.js\", \"native/lists.js\"]",
            "write each file in double quotes, as in `\"native/ui.js\"`",
        ) else {
            return;
        };
        let span = self.span_at(start);
        self.finish_line();
        if files.is_empty() {
            self.error(
                "`js` lists no file",
                span,
                "write the files of the package, as in `js = [\"native/ui.js\"]`, or remove \
                 the line",
            );
            return;
        }
        let mut kept: Vec<String> = Vec::new();
        for (text, span) in files {
            if !self.is_module(&text, span) {
                continue;
            }
            // Its name is that of its functions and of its copy.
            if let Some(same) = kept
                .iter()
                .find(|file| module_stem(file) == module_stem(&text))
            {
                let message = format!("`{same}` and `{text}` have the same name");
                self.error(message, span, "rename one of the files");
                continue;
            }
            kept.push(text);
        }
        self.put_native_js(key_span, NativeJs::List(kept));
    }

    /// Whether `text` can be a file of `js`; if not, the error is reported.
    fn is_module(&mut self, text: &str, span: Span) -> bool {
        let inside = !text.starts_with('/') && text.split('/').all(|part| part != "..");
        let fits = inside && text.ends_with(".js");
        if !fits {
            self.error(
                format!("`js` is a JavaScript file in the package, not `{text}`"),
                span,
                "write its path from `hex.toml`, as in `js = \"native/ui.js\"`",
            );
        }
        fits
    }

    fn put_native_js(&mut self, key_span: Span, js: NativeJs) {
        if self.native_js.is_some() {
            self.error("`js` is set twice", key_span, "keep a single `js` line");
            return;
        }
        self.native_js = Some(js);
    }

    /// `memory = "128 MB"` of `[native]` (D405).
    fn set_native_memory(&mut self, key_span: Span, text: &str, span: Span) {
        let size = (text.strip_suffix(" MB"))
            .filter(|n| n.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|n| n.parse().ok())
            .filter(|n| (1..=4096).contains(n));
        if size.is_none() {
            self.error(
                format!("`memory` is a size from `1 MB` to `4096 MB`, not `{text}`"),
                span,
                "write it as in `memory = \"128 MB\"`",
            );
            return;
        }
        if self.native_memory.is_some() {
            self.error(
                "`memory` is set twice",
                key_span,
                "keep a single `memory` line",
            );
            return;
        }
        self.native_memory = size;
    }

    /// A line of `[build]`, from its value on: `tzdata` (T165) or
    /// `windows-console` (D403), `true` or `false`.
    fn set_build(&mut self, key: &str, key_span: Span) {
        let Some(example) = build_example(key) else {
            self.skip_line();
            self.error(
                format!("unknown build field `{key}`"),
                key_span,
                "`[build]` has `tzdata`, as in `tzdata = true`, which puts the time zone \
                 database in the binary, and `windows-console`, as in \
                 `windows-console = false`, with which a program for Windows opens no console \
                 window",
            );
            return;
        };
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
                    format!("`{key}` is `true` or `false`, not a string"),
                    format!("write `{example}`, without quotes"),
                )
            } else if word.is_empty() {
                (
                    "expected `true` or `false`".to_string(),
                    format!("write `{example}`"),
                )
            } else {
                (
                    format!("`{key}` is `true` or `false`, not `{word}`"),
                    format!("write `{example}`"),
                )
            };
            self.skip_line();
            self.error(message, span, help);
            return;
        };
        self.finish_line();
        let field = match key {
            "tzdata" => &mut self.tzdata,
            _ => &mut self.windows_console,
        };
        if field.is_some() {
            self.error(
                format!("`{key}` is set twice"),
                key_span,
                format!("keep a single `{key}` line"),
            );
            return;
        }
        *field = Some(value);
    }

    /// A line of `[app]`, from its value on (D462).
    fn set_app(&mut self, key: &str, key_span: Span) {
        if !["id", "name", "icon", "orientation", "files"].contains(&key) {
            self.skip_line();
            self.error(
                format!("unknown app field `{key}`"),
                key_span,
                "`[app]` has `id`, `name`, `icon`, `orientation` and `files`; the version is \
                 that of `[package]`",
            );
            return;
        }
        if self.app_keys.iter().any(|seen| seen == key) {
            self.skip_line();
            self.error(
                format!("`{key}` is set twice"),
                key_span,
                format!("keep a single `{key}` line"),
            );
            return;
        }
        self.app_keys.push(key.to_string());
        if key == "files" {
            let Some(files) = self.string_array(
                "files",
                "files = [\"images\", \"sounds\"]",
                "write each file or folder in double quotes, as in `\"images\"`",
            ) else {
                return;
            };
            self.finish_line();
            for (path, span) in files {
                let Some(path) = self.app_path(&path, span) else {
                    continue;
                };
                if self.app_files.contains(&path) {
                    self.error(
                        format!("`{path}` is listed twice"),
                        span,
                        "remove one of them",
                    );
                } else {
                    self.app_files.push(path);
                }
            }
            return;
        }
        let value = self.string_value();
        self.finish_line();
        let Some((text, span)) = value else {
            return;
        };
        match key {
            "id" if is_app_id(&text) => self.app_id = Some(text),
            "id" => self.error(
                format!("`{text}` is not the id of an app"),
                span,
                "write a domain of yours backwards and then a name, as in `\"com.example.hills\"`: \
                 letters, digits and `-`, in two parts or more",
            ),
            "name" if is_app_name(&text) => self.app_name = Some(text),
            "name" => self.error(
                "this cannot be the name of an app",
                span,
                "write a name that is not empty, does not begin with `.`, and has no `/` or `:`",
            ),
            "icon" => self.app_icon = self.app_path(&text, span),
            _ => match text.as_str() {
                "portrait" => self.app_orientation = Some(Orientation::Portrait),
                "landscape" => self.app_orientation = Some(Orientation::Landscape),
                _ => self.error(
                    format!("unknown orientation `{text}`"),
                    span,
                    "write `\"portrait\"` or `\"landscape\"`, or remove the line for an app that \
                     turns with the phone",
                ),
            },
        }
    }

    /// `text`, a path in `[app]`, without a `/` at its end. It is in the
    /// package's folder, since the app has it at the same place.
    fn app_path(&mut self, text: &str, span: Span) -> Option<String> {
        let path = text.trim_end_matches('/');
        let is_inside = !path.starts_with('/')
            && !path.contains(['\\', ':'])
            && !(path.split('/')).any(|part| ["", ".", ".."].contains(&part));
        if !is_inside {
            self.error(
                format!("`{text}` is not a path in this package"),
                span,
                "write it from the folder of `hex.toml`, with `/` between folders, as in \
                 `\"images\"` or `\"images/icon.png\"`",
            );
            return None;
        }
        Some(path.to_string())
    }

    fn app_decl(&mut self) -> Option<AppDecl> {
        let header = self.app_header?;
        if !self.app_keys.iter().any(|key| key == "id") {
            self.error(
                "`[app]` needs `id`",
                header,
                "add the name the system knows the app by, a domain of yours backwards and \
                 then a name: `id = \"com.example.hills\"`",
            );
        }
        Some(AppDecl {
            id: self.app_id.take()?,
            name: (self.app_name.take()).or_else(|| self.name.clone())?,
            icon: self.app_icon.take(),
            orientation: self.app_orientation,
            files: std::mem::take(&mut self.app_files),
            version: self.version.clone()?,
        })
    }

    /// `bundle = "cd bundle && hex build"` in `[scripts]` (D463).
    fn set_script(&mut self, name: String, name_span: Span) {
        let start = self.i;
        let errors = self.diagnostics.len();
        let value = self.string_value_or(
            "a script is one command line in double quotes, as in `\"hex build --release\"`",
        );
        if value.is_none() && self.diagnostics.len() > errors {
            // The rest of a value that is no string is no second mistake.
            self.skip_line();
        } else {
            self.finish_line();
        }
        if !is_binary_name(&name) {
            self.error(
                format!("`{name}` cannot name a script"),
                name_span,
                "a name has letters, digits, `-` and `_`, and starts with a letter or a digit",
            );
            return;
        }
        if self.script_names.contains(&name) {
            self.error(
                format!("script `{name}` is written twice"),
                name_span,
                "keep one of them, or give one another name",
            );
            return;
        }
        self.script_names.push(name.clone());
        let Some((command, span)) = value else {
            return;
        };
        if command.trim().is_empty() {
            self.error(
                format!("script `{name}` is empty"),
                Span::new(start as u32, span.end),
                format!("write the command it runs, or remove `{name}`"),
            );
            return;
        }
        self.scripts.push((name, command));
    }

    /// `app = "public"` of `[browser]` (D396).
    fn set_browser(&mut self, name: String, name_span: Span, value: Option<(String, Span)>) {
        if self.browser_names.contains(&name) {
            self.error(
                format!("`{name}` is listed twice"),
                name_span,
                format!("keep a single `{name}` line in `[browser]`"),
            );
            return;
        }
        self.browser_names.push(name.clone());
        let Some((folder, span)) = value else {
            return;
        };
        let inside = !folder.starts_with('/') && folder.split('/').all(|part| part != "..");
        if folder.is_empty() || !inside {
            self.error(
                format!("`{name}` needs a folder in the package, not `{folder}`"),
                span,
                format!("write its path from `hex.toml`, as in `{name} = \"public\"`"),
            );
            return;
        }
        self.browser.push(BrowserDecl {
            name,
            name_span,
            folder,
        });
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

    fn inline_table(&mut self) -> Option<Vec<Field>> {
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
            if self.peek().is_some_and(|c| c.is_ascii_alphabetic()) {
                let start = self.i;
                while self.peek().is_some_and(|c| c.is_ascii_alphanumeric()) {
                    self.bump();
                }
                let word = self.text[start..self.i].to_string();
                fields.push((key, key_span, word, self.span_at(start), true));
            } else {
                let (text, span) = self.string_value()?;
                fields.push((key, key_span, text, span, false));
            }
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

    /// `members = ["api", "web"]` in `[workspace]` (T187).
    fn set_workspace(&mut self, key: &str, key_span: Span) {
        if key != "members" {
            self.skip_line();
            self.error(
                format!("unknown workspace field `{key}`"),
                key_span,
                "`[workspace]` has `members`; a source for every member goes in \
                 `[workspace.dependencies]`",
            );
            return;
        }
        if self.workspace_members.is_some() {
            self.skip_line();
            self.error(
                "workspace field `members` is set twice",
                key_span,
                "remove this line",
            );
            return;
        }
        let Some(members) = self.string_array(
            "members",
            "members = [\"api\", \"web\"]",
            "write each member's folder in double quotes, as in `\"api\"`",
        ) else {
            // The error is said; `members` is not missing as well.
            self.workspace_members = Some(Vec::new());
            return;
        };
        self.finish_line();
        let mut kept: Vec<(String, Span)> = Vec::new();
        for (name, span) in members {
            if name.is_empty() {
                self.error(
                    "a member must not be empty",
                    span,
                    "write the member's folder, as in `\"api\"`",
                );
            } else if kept.iter().any(|(seen, _)| *seen == name) {
                self.diagnostics.push(
                    Diagnostic::error(format!("member `{name}` is listed twice"), span)
                        .with_label("listed again here")
                        .with_help("remove one of them"),
                );
            } else {
                kept.push((name, span));
            }
        }
        self.workspace_members = Some(kept);
    }

    /// `["a", "b"]`, over one line or many, with comments and a trailing
    /// comma. `None` when it is no array of strings, with the error
    /// reported: `what` they are, an `example` of the line, and how to
    /// write one of them.
    fn string_array(
        &mut self,
        what: &str,
        example: &str,
        one: &str,
    ) -> Option<Vec<(String, Span)>> {
        let start = self.i;
        if !self.eat('[') {
            self.skip_line();
            self.error(
                "expected an array of strings",
                self.span_at(start),
                format!("write the {what} in brackets: `{example}`"),
            );
            return None;
        }
        let mut items = Vec::new();
        loop {
            self.skip_ws_and_comments();
            match self.peek() {
                Some(']') => {
                    self.bump();
                    return Some(items);
                }
                None => {
                    self.error(
                        "unclosed `[`",
                        self.span_at(start),
                        "close the array with `]`",
                    );
                    return None;
                }
                _ => {}
            }
            let Some(item) = self.string_value_or(one) else {
                self.skip_line();
                return None;
            };
            items.push(item);
            self.skip_ws_and_comments();
            if self.eat(',') {
                continue;
            }
            if self.eat(']') {
                return Some(items);
            }
            self.error(
                "expected `,` or `]`",
                Span::empty(self.i as u32),
                format!("separate {what} with `,`"),
            );
            self.skip_line();
            return None;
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
pub(crate) fn module_from_key(key: &str) -> Option<String> {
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
