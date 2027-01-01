//! `[native]` (T108, D74): build the Cargo crate and write `src/native.hex`.
//!
//! `hex build` runs `cargo rustc --crate-type staticlib` and links that
//! archive with the program. Strings and arrays are copied by `#[export]`.
//! The bindings file is rewritten only when its text changes, so `hex dev`
//! does not rebuild forever. A dependency package with `[native]` is built
//! from its source the same way.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use hex_types::loader::DepRoot;
use hex_types::manifest::{self, module_stem, NativeJs};
use hex_types::native::{self, MARKER};

use crate::cli;
use hex_codegen::target::{Os, Target};

/// What a package with `[native]` gives to the programs that use it.
pub(crate) struct Native {
    /// The folder of the crate.
    pub(crate) folder: PathBuf,
    /// The static library to link.
    pub(crate) lib: PathBuf,
    /// For the linker: the system libraries and frameworks the crate and
    /// what it depends on ask for, and where to look for them.
    pub(crate) flags: Vec<String>,
    /// The functions of the crate that JavaScript calls (WA9): those it
    /// writes with `#[no_mangle]`, named `<crate>_...`.
    pub(crate) entries: Vec<String>,
    /// The package's own JavaScript, for a program in the browser.
    pub(crate) scripts: Vec<Script>,
    /// `[native] memory`, in MB.
    pub(crate) memory: Option<u32>,
}

/// A native crate that is built: [`Native::lib`] and [`Native::flags`].
struct Built {
    lib: PathBuf,
    flags: Vec<String>,
}

/// A file of `[native] js` of a package.
pub(crate) struct Script {
    pub(crate) package: String,
    /// What its functions are imported from: `ui` for the first, and
    /// `ui.lists` for `lists.js` after it (D416).
    pub(crate) module: String,
    pub(crate) path: PathBuf,
    /// It is of a list, of which a program has only what it calls.
    pub(crate) listed: bool,
}

/// The files that `js` of the package `package`, which is in `dir`, names.
fn scripts_of(package: &str, dir: &Path, js: Option<&NativeJs>) -> Vec<Script> {
    let files = js.iter().flat_map(|js| js.files()).enumerate();
    files
        .map(|(i, file)| Script {
            package: package.to_string(),
            module: match i {
                0 => package.to_string(),
                _ => format!("{package}.{}", module_stem(file)),
            },
            path: dir.join(file),
            listed: matches!(js, Some(NativeJs::List(_))),
        })
        .collect()
}

/// What to link and to load, of each native crate that built.
pub(crate) fn prepare(
    package_dir: &Path,
    deps: &[DepRoot],
    release: bool,
    target: Target,
) -> Result<Vec<Native>, String> {
    let mut libs = Vec::new();
    libs.extend(prepare_one(package_dir, release, target)?);
    for dep in deps {
        let Some(dir) = dep.src.parent() else {
            continue;
        };
        libs.extend(prepare_one(dir, release, target)?);
    }
    Ok(libs)
}

/// Writes `src/native.hex` of the package and of each dependency that has
/// `[native]`, and builds nothing: for a command that checks a package but
/// makes no program of it, such as `hex db`, which may be the first to run
/// after a package was added.
pub(crate) fn write_bindings(package_dir: &Path, deps: &[DepRoot]) -> Result<(), String> {
    let dirs = deps.iter().filter_map(|dep| dep.src.parent());
    for dir in std::iter::once(package_dir).chain(dirs) {
        if let Some(found) = NativeCrate::read(dir)? {
            found.write(dir)?;
        }
    }
    Ok(())
}

/// The crate `[native]` of a package names, and the bindings to it.
struct NativeCrate {
    dir: PathBuf,
    manifest: PathBuf,
    bindings: String,
    entries: Vec<String>,
    scripts: Vec<Script>,
    memory: Option<u32>,
}

impl NativeCrate {
    /// The crate of the package in `package_dir`, if it has one; without
    /// one, bindings written before are removed.
    fn read(package_dir: &Path) -> Result<Option<NativeCrate>, String> {
        let parsed = read_manifest(package_dir)?;
        let Some((spec, parsed)) = parsed.and_then(|m| Some((m.native.clone()?, m))) else {
            clear_generated(package_dir);
            return Ok(None);
        };
        let dir = package_dir.join(&spec);
        let manifest = dir.join("Cargo.toml");
        if !manifest.is_file() {
            return Err(format!(
                "`[native] crate = \"{spec}\"` is `{}`, which has no `Cargo.toml`",
                dir.display()
            ));
        }
        let symbol = native::package_symbol(&cargo_package_name(&manifest)?);
        let scanned = scan_crate(&dir)?;
        let mut entries = scanned.entries.clone();
        entries.retain(|name| name.starts_with(&format!("{symbol}_")));
        Ok(Some(NativeCrate {
            dir,
            manifest,
            bindings: bindings(&symbol, &scanned),
            entries,
            scripts: scripts_of(&parsed.name, package_dir, parsed.native_js.as_ref()),
            memory: parsed.native_memory,
        }))
    }

    fn write(&self, package_dir: &Path) -> Result<(), String> {
        write_if_changed(&package_dir.join("src").join("native.hex"), &self.bindings)
    }
}

/// Cargo package directories named by `[native]`, for `hex dev` to watch.
pub(crate) fn crate_dirs(package_dir: &Path, deps: &[DepRoot]) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(dir) = crate_dir(package_dir) {
        dirs.push(dir);
    }
    for dep in deps {
        if let Some(dir) = dep.src.parent().and_then(crate_dir) {
            dirs.push(dir);
        }
    }
    dirs
}

/// The JavaScript that the package and its dependencies bring to a browser,
/// for `hex dev` to watch.
pub(crate) fn scripts(package_dir: &Path, deps: &[DepRoot]) -> Vec<PathBuf> {
    let dirs = deps.iter().filter_map(|dep| dep.src.parent());
    (std::iter::once(package_dir).chain(dirs))
        .filter_map(|dir| Some((dir, read_manifest(dir).ok()??.native_js?)))
        .flat_map(|(dir, js)| {
            js.files()
                .iter()
                .map(|file| dir.join(file))
                .collect::<Vec<_>>()
        })
        .collect()
}

fn crate_dir(package_dir: &Path) -> Option<PathBuf> {
    let spec = read_spec(package_dir).ok().flatten()?;
    Some(package_dir.join(spec))
}

fn prepare_one(
    package_dir: &Path,
    release: bool,
    target: Target,
) -> Result<Option<Native>, String> {
    let Some(found) = NativeCrate::read(package_dir)? else {
        return Ok(None);
    };
    let crate_dir = &found.dir;
    let missing = found.scripts.iter().find(|script| !script.path.is_file());
    if let (Os::Browser, Some(script)) = (target.os, missing) {
        return Err(format!(
            "`js` in `[native]` of the package `{}` names `{}`, which is no file",
            script.package,
            script.path.display()
        ));
    }
    let built = match prebuilt(crate_dir, target) {
        Ok(built) => built,
        Err(why) if in_path("cargo").is_none() => {
            return Err(format!(
                "the native crate `{}` {why}, and `cargo` is not installed to build it \
                 from source; install Rust from https://rustup.rs",
                crate_dir.display()
            ));
        }
        Err(_) => {
            // A package from a registry builds the versions its author
            // built, from the `Cargo.lock` in its archive (D119, R14).
            let locked = match hex_types::registry::locked_native(package_dir) {
                Some(true) => true,
                Some(false) => {
                    eprintln!(
                        "hex: warning: the package in `{}` was published without the \
                         `Cargo.lock` of its native crate, so cargo picks the versions of \
                         what it depends on; a newer version of the package may bring it",
                        package_dir.display()
                    );
                    false
                }
                None => false,
            };
            cargo_staticlib(&found.manifest, release, target, locked)?
        }
    };
    found.write(package_dir)?;
    Ok(Some(Native {
        folder: found.dir,
        lib: built.lib,
        flags: built.flags,
        entries: found.entries,
        scripts: found.scripts,
        memory: found.memory,
    }))
}

/// Where a native crate keeps its prebuilt libraries (D89, D128):
/// `prebuilt/<target>/lib.a`, and `prebuilt/hex.toml`, which names the
/// `hex` that built them.
const PREBUILT: &str = "prebuilt";

/// Beside a prebuilt `lib.a`: the flags to link it with, one to a line.
const PREBUILT_FLAGS: &str = "link.txt";

/// The prebuilt library of the crate in `crate_dir` for `target`, when it
/// has one built by this `hex`; otherwise why not.
fn prebuilt(crate_dir: &Path, target: Target) -> Result<Built, String> {
    let dir = crate_dir.join(PREBUILT);
    let name = target.prebuilt_name();
    let Ok(info) = std::fs::read_to_string(dir.join("hex.toml")) else {
        return Err("has no prebuilt libraries".to_string());
    };
    let built_by = info.lines().find_map(|line| {
        let (key, value) = line.split_once('=')?;
        (key.trim() == "hex").then(|| value.trim().trim_matches('"').to_string())
    });
    let ours = env!("CARGO_PKG_VERSION");
    if built_by.as_deref() != Some(ours) {
        return Err(format!(
            "has prebuilt libraries from hex {}, not this hex {ours}",
            built_by.unwrap_or_else(|| "of another version".to_string())
        ));
    }
    let lib = dir.join(name).join("lib.a");
    if lib.is_file() {
        // Not there when the crate asks for no library.
        let flags = std::fs::read_to_string(dir.join(name).join(PREBUILT_FLAGS));
        return Ok(Built {
            lib,
            flags: flags.map_or_else(|_| Vec::new(), |f| f.lines().map(String::from).collect()),
        });
    }
    let mut have: Vec<String> = Target::PREBUILT
        .iter()
        .filter(|t| dir.join(t).join("lib.a").is_file())
        .map(|t| format!("`{t}`"))
        .collect();
    if have.is_empty() {
        have.push("none".to_string());
    }
    Err(format!(
        "has no prebuilt library for `{name}` (it has {})",
        have.join(", ")
    ))
}

/// Builds the prebuilt libraries of the package in `package_dir` for the
/// targets `names` into `stage`, at the paths the archive keeps them
/// (`<crate>/prebuilt/...`), for `hex publish --native-targets` (T145).
/// Gives those paths, relative to `stage`.
pub(crate) fn build_prebuilt(
    package_dir: &Path,
    names: &[&str],
    stage: &Path,
) -> Result<Vec<String>, String> {
    let Some(spec) = read_spec(package_dir)? else {
        return Err(
            "`--native-targets` is for a package with a `[native]` crate, and `hex.toml` \
             has none"
                .to_string(),
        );
    };
    let spec = spec
        .trim_start_matches("./")
        .trim_end_matches('/')
        .to_string();
    let manifest_path = package_dir.join(&spec).join("Cargo.toml");
    if !manifest_path.is_file() {
        return Err(format!(
            "`[native] crate = \"{spec}\"` has no `Cargo.toml` to build"
        ));
    }
    let root = format!("{spec}/{PREBUILT}");
    let _ = std::fs::remove_dir_all(stage.join(&root));
    let mut files = Vec::new();
    for name in names {
        let Some(target) = Target::parse_prebuilt(name) else {
            return Err(format!(
                "unknown native target `{name}`; the targets are {}, or `all`",
                Target::PREBUILT.map(|t| format!("`{t}`")).join(", ")
            ));
        };
        eprintln!("hex publish: building `{spec}` for {name}");
        // Not with link-time optimization: that merges the crate's copy of
        // Rust's standard library into one object, whose symbols then
        // clash with the runtime's on Linux.
        let built = cargo_staticlib(&manifest_path, true, target, false)?;
        let rel = format!("{root}/{name}/lib.a");
        let dest = stage.join(&rel);
        std::fs::create_dir_all(dest.parent().unwrap_or(stage)).map_err(|e| cli::io_text(&e))?;
        std::fs::copy(&built.lib, &dest).map_err(|e| {
            format!(
                "cannot copy `{}`: {}",
                built.lib.display(),
                cli::io_text(&e)
            )
        })?;
        files.push(rel);
        // Where the libraries are on this machine says nothing about
        // another one.
        let flags: Vec<&str> = built
            .flags
            .iter()
            .map(String::as_str)
            .filter(|flag| !flag.starts_with("-L") && !flag.starts_with("-F"))
            .collect();
        if !flags.is_empty() {
            let rel = format!("{root}/{name}/{PREBUILT_FLAGS}");
            std::fs::write(stage.join(&rel), flags.join("\n") + "\n")
                .map_err(|e| cli::io_text(&e))?;
            files.push(rel);
        }
    }
    let info = format!(
        "# Written by `hex publish --native-targets`: the libraries in this\n\
         # directory were built by this version of hex.\nhex = \"{}\"\n",
        env!("CARGO_PKG_VERSION")
    );
    let rel = format!("{root}/hex.toml");
    std::fs::write(stage.join(&rel), info).map_err(|e| cli::io_text(&e))?;
    files.push(rel);
    files.sort();
    Ok(files)
}

fn read_spec(dir: &Path) -> Result<Option<String>, String> {
    Ok(read_manifest(dir)?.and_then(|parsed| parsed.native))
}

pub(crate) fn read_manifest(dir: &Path) -> Result<Option<manifest::Parsed>, String> {
    let path = dir.join("hex.toml");
    if !path.is_file() {
        return Ok(None);
    }
    let text = std::fs::read_to_string(&path)
        .map_err(|e| format!("cannot read `{}`: {}", path.display(), cli::io_text(&e)))?;
    match manifest::parse_dependency(&text) {
        Ok(parsed) => Ok(Some(parsed)),
        Err(diagnostics) => Err(diagnostics
            .first()
            .map(|d| format!("`{}`: {}", path.display(), d.message))
            .unwrap_or_else(|| format!("cannot read `{}`", path.display()))),
    }
}

fn clear_generated(dir: &Path) {
    let path = dir.join("src").join("native.hex");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return;
    };
    if native::package_of(&text).is_some() {
        let _ = std::fs::remove_file(path);
    }
}

fn cargo_package_name(manifest: &Path) -> Result<String, String> {
    let text = std::fs::read_to_string(manifest)
        .map_err(|e| format!("cannot read `{}`: {}", manifest.display(), cli::io_text(&e)))?;
    let mut in_package = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('#') || line.is_empty() {
            continue;
        }
        if line.starts_with('[') {
            in_package = line == "[package]";
            continue;
        }
        if !in_package {
            continue;
        }
        let Some(rest) = line.strip_prefix("name") else {
            continue;
        };
        let rest = rest.trim_start();
        let Some(rest) = rest.strip_prefix('=') else {
            continue;
        };
        if let Some(name) = unquote(rest.trim()) {
            if !name.is_empty() {
                return Ok(name);
            }
        }
    }
    Err(format!("`{}` has no `[package] name`", manifest.display()))
}

fn unquote(text: &str) -> Option<String> {
    let mut chars = text.chars();
    let quote = chars.next()?;
    if quote != '"' && quote != '\'' {
        return None;
    }
    let mut out = String::new();
    while let Some(c) = chars.next() {
        if c == quote {
            return Some(out);
        }
        if c == '\\' {
            out.push(chars.next().unwrap_or('\\'));
        } else {
            out.push(c);
        }
    }
    None
}

struct Export {
    rust_name: String,
    hex_name: String,
    params: Vec<String>,
    ret: String,
    at: String,
}

struct Scanned {
    types: Vec<String>,
    exports: Vec<Export>,
    /// The functions with `#[no_mangle]`.
    entries: Vec<String>,
}

fn scan_crate(dir: &Path) -> Result<Scanned, String> {
    let src = dir.join("src");
    let root = if src.is_dir() { src } else { dir.to_path_buf() };
    let mut files = Vec::new();
    walk_rs(&root, &mut files);
    files.sort();
    let mut raw_types = Vec::new();
    let mut texts = Vec::new();
    for file in &files {
        let text = std::fs::read_to_string(file)
            .map_err(|e| format!("cannot read `{}`: {}", file.display(), cli::io_text(&e)))?;
        let clean = strip_noise(&text);
        raw_types.extend(parse_types(file, &clean)?);
        texts.push((file.clone(), clean));
    }
    let known = resolve_types(&raw_types)?;
    let mut exports = Vec::new();
    let mut entries = Vec::new();
    for (file, clean) in &texts {
        entries.extend(scan_entries(clean));
        exports.extend(scan_exports(file, clean, &known.names)?);
    }
    let mut seen: Vec<&Export> = Vec::new();
    for export in &exports {
        if let Some(first) = seen.iter().find(|e| e.hex_name == export.hex_name) {
            return Err(format!(
                "`{}` ({}) and `{}` ({}) both become `{}`; rename one of them",
                first.rust_name, first.at, export.rust_name, export.at, export.hex_name
            ));
        }
        seen.push(export);
    }
    exports.sort_by(|a, b| a.hex_name.cmp(&b.hex_name));
    Ok(Scanned {
        types: known.lines,
        exports,
        entries,
    })
}

/// The names of the functions with `#[no_mangle]` in a Rust source.
fn scan_entries(clean: &str) -> Vec<String> {
    let mut names = Vec::new();
    for token in ["#[no_mangle]", "#[unsafe(no_mangle)]"] {
        for (at, _) in clean.match_indices(token) {
            let header = &clean[skip_ws_and_attrs(clean, at + token.len())..];
            let end = header.find(['(', '{', ';']).unwrap_or(header.len());
            let words: Vec<&str> = header[..end].split_whitespace().collect();
            if let [.., "fn", name] = words[..] {
                names.push(name.to_string());
            }
        }
    }
    names
}

fn walk_rs(dir: &Path, files: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if path.is_dir() {
            if name != "target" && !name.starts_with('.') {
                walk_rs(&path, files);
            }
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            files.push(path);
        }
    }
}

enum RawType {
    Record {
        name: String,
        fields: Vec<(String, String)>,
    },
    Variant {
        name: String,
        cases: Vec<RawCase>,
    },
    Opaque {
        name: String,
    },
}

enum RawCase {
    Unit(String),
    Tuple(String, Vec<String>),
    Fields(String, Vec<(String, String)>),
}

struct Known {
    lines: Vec<String>,
    names: HashMap<String, String>,
}

fn parse_types(path: &Path, clean: &str) -> Result<Vec<RawType>, String> {
    let mut types = Vec::new();
    let mut offset = 0usize;
    while let Some((kind, at, token)) = find_type_attr(clean, offset) {
        let after = at + token.len();
        let header = skip_ws_and_attrs(clean, after);
        let parsed = match kind {
            TypeAttr::Record | TypeAttr::Opaque => parse_struct(clean, header),
            TypeAttr::Variant => parse_enum(clean, header),
        }
        .map_err(|message| format!("`{}`: {message}", display_at(path, clean, at)))?;
        let typed = match kind {
            TypeAttr::Record | TypeAttr::Variant => parsed,
            TypeAttr::Opaque => match parsed {
                RawType::Record { name, .. } => RawType::Opaque { name },
                other => other,
            },
        };
        types.push(typed);
        offset = after;
        if let Some(brace) = clean[after..].find('{') {
            let open = after + brace;
            if let Ok(close) = close_at(clean, open, '{', '}') {
                offset = close + 1;
            }
        }
    }
    Ok(types)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TypeAttr {
    Record,
    Variant,
    Opaque,
}

fn find_type_attr(text: &str, from: usize) -> Option<(TypeAttr, usize, &'static str)> {
    let rest = &text[from..];
    let mut best: Option<(usize, TypeAttr, usize, &'static str)> = None;
    for (token, kind) in [
        ("#[hex_ffi::record]", TypeAttr::Record),
        ("#[hex_ffi::variant]", TypeAttr::Variant),
        ("#[hex_ffi::opaque]", TypeAttr::Opaque),
        ("#[record]", TypeAttr::Record),
        ("#[variant]", TypeAttr::Variant),
        ("#[opaque]", TypeAttr::Opaque),
    ] {
        if let Some(at) = rest.find(token) {
            let abs = from + at;
            if best.as_ref().is_none_or(|(pos, ..)| at < *pos) {
                best = Some((at, kind, abs, token));
            }
        }
    }
    best.map(|(_, kind, abs, token)| (kind, abs, token))
}

fn parse_struct(text: &str, mut i: usize) -> Result<RawType, String> {
    i = expect_pub(text, i)?;
    if !word_at(text, i, "struct") {
        return Err("put `#[record]` or `#[opaque]` on a `struct`".to_string());
    }
    i = skip_ws(text, i + "struct".len());
    let name = read_ident(text, i).ok_or_else(|| "give the struct a name".to_string())?;
    i = skip_ws(text, i + name.len());
    if text[i..].starts_with('<') {
        return Err(format!(
            "`{name}` needs concrete fields. A generic type has no single Hex layout"
        ));
    }
    if !text[i..].starts_with('{') {
        return Err(format!(
            "`{name}` needs named fields, as in `struct {name} {{ x: f64 }}`"
        ));
    }
    let (fields, _) = parse_named_fields(text, i)?;
    if fields.is_empty() {
        return Err(format!("`{name}` needs at least one field"));
    }
    Ok(RawType::Record { name, fields })
}

fn parse_enum(text: &str, mut i: usize) -> Result<RawType, String> {
    i = expect_pub(text, i)?;
    if !word_at(text, i, "enum") {
        return Err("put `#[variant]` on an `enum`".to_string());
    }
    i = skip_ws(text, i + "enum".len());
    let name = read_ident(text, i).ok_or_else(|| "give the enum a name".to_string())?;
    i = skip_ws(text, i + name.len());
    if text[i..].starts_with('<') {
        return Err(format!(
            "`{name}` needs concrete cases. A generic type has no single Hex layout"
        ));
    }
    if !text[i..].starts_with('{') {
        return Err(format!("`{name}` needs its cases in `{{ ... }}`"));
    }
    let end = close_at(text, i, '{', '}')?;
    let mut cases = Vec::new();
    for part in split_top(&text[i + 1..end], ',') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        cases.push(parse_case(part)?);
    }
    if cases.is_empty() {
        return Err(format!("`{name}` needs at least one case"));
    }
    Ok(RawType::Variant { name, cases })
}

fn parse_case(part: &str) -> Result<RawCase, String> {
    let name_len = part
        .find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .unwrap_or(part.len());
    let name = part[..name_len].trim();
    if name.is_empty() || !name.chars().next().is_some_and(|c| c.is_uppercase()) {
        return Err("a case name starts with an uppercase letter".to_string());
    }
    let rest = part[name_len..].trim();
    if rest.is_empty() {
        return Ok(RawCase::Unit(name.to_string()));
    }
    if rest.starts_with('(') {
        let end = close_at(rest, 0, '(', ')')?;
        let inner = rest[1..end].trim();
        if inner.starts_with('{') {
            return Err(format!(
                "`{name}` should be written `{{ fields }}`, not `({{ fields }})`"
            ));
        }
        let types = split_top(inner, ',')
            .into_iter()
            .map(str::trim)
            .filter(|ty| !ty.is_empty())
            .map(str::to_string)
            .collect::<Vec<_>>();
        if types.is_empty() {
            return Err(format!(
                "`{name}` has an empty payload; leave out the parentheses"
            ));
        }
        return Ok(RawCase::Tuple(name.to_string(), types));
    }
    if rest.starts_with('{') {
        let (fields, _) = parse_named_fields(rest, 0)?;
        return Ok(RawCase::Fields(name.to_string(), fields));
    }
    Err(format!("cannot read case `{name}`"))
}

fn parse_named_fields(text: &str, open: usize) -> Result<(Vec<(String, String)>, usize), String> {
    let end = close_at(text, open, '{', '}')?;
    let mut fields = Vec::new();
    for part in split_top(&text[open + 1..end], ',') {
        let mut part = part.trim();
        if part.is_empty() {
            continue;
        }
        if let Some(rest) = part.strip_prefix("pub") {
            let rest = rest.trim_start();
            if rest.starts_with('(') {
                return Err("mark the field `pub` or leave it private".to_string());
            }
            part = rest;
        }
        let Some((name, ty)) = split_once_top(part, ':') else {
            return Err(format!("`{part}` needs a type, as in `x: f64`"));
        };
        let name = name.trim();
        if name.is_empty()
            || !name
                .chars()
                .next()
                .is_some_and(|c| c.is_lowercase() || c == '_')
        {
            return Err(format!(
                "`{name}` is not a field name; use a lowercase name such as `x`"
            ));
        }
        fields.push((name.to_string(), ty.trim().to_string()));
    }
    Ok((fields, end + 1))
}

fn expect_pub(text: &str, i: usize) -> Result<usize, String> {
    if !word_at(text, i, "pub") {
        return Err("mark the type `pub` so Hex can name it".to_string());
    }
    let i = skip_ws(text, i + 3);
    if text[i..].starts_with('(') {
        return Err("mark the type `pub`, not `pub(...)`".to_string());
    }
    Ok(i)
}

fn resolve_types(raw: &[RawType]) -> Result<Known, String> {
    let mut names = HashMap::new();
    for ty in raw {
        let rust = match ty {
            RawType::Record { name, .. }
            | RawType::Variant { name, .. }
            | RawType::Opaque { name } => name,
        };
        let hex = hex_type_name(rust);
        if names.insert(rust.clone(), hex.clone()).is_some() {
            return Err(format!("`{rust}` is declared twice"));
        }
    }
    let mut lines = Vec::new();
    let mut pending: Vec<&RawType> = raw.iter().collect();
    let mut emitted = std::collections::HashSet::new();
    while !pending.is_empty() {
        let ready = pending.iter().position(|ty| {
            refs_of(ty)
                .iter()
                .all(|used| !names.contains_key(used) || emitted.contains(used))
        });
        let Some(index) = ready else {
            return Err(
                "these types refer to each other; give each a field the other does not need"
                    .to_string(),
            );
        };
        let ty = pending.remove(index);
        let rust = match ty {
            RawType::Record { name, .. }
            | RawType::Variant { name, .. }
            | RawType::Opaque { name } => name.clone(),
        };
        lines.push(emit_type(ty, &names)?);
        emitted.insert(rust);
    }
    Ok(Known { lines, names })
}

fn refs_of(ty: &RawType) -> Vec<String> {
    let mut out = Vec::new();
    match ty {
        RawType::Record { fields, .. } => {
            for (_, field) in fields {
                idents(field, &mut out);
            }
        }
        RawType::Variant { cases, .. } => {
            for case in cases {
                match case {
                    RawCase::Unit(_) => {}
                    RawCase::Tuple(_, types) => {
                        for ty in types {
                            idents(ty, &mut out);
                        }
                    }
                    RawCase::Fields(_, fields) => {
                        for (_, field) in fields {
                            idents(field, &mut out);
                        }
                    }
                }
            }
        }
        RawType::Opaque { .. } => {}
    }
    out
}

fn idents(ty: &str, out: &mut Vec<String>) {
    let mut current = String::new();
    for c in ty.chars() {
        if c.is_ascii_alphanumeric() || c == '_' {
            current.push(c);
        } else if !current.is_empty() {
            out.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        out.push(current);
    }
}

fn emit_type(ty: &RawType, names: &HashMap<String, String>) -> Result<String, String> {
    let hex_of = |rust: &str| hex_type_known(rust, names);
    match ty {
        RawType::Opaque { name } => {
            let hex = names[name].as_str();
            Ok(format!("pub opaque type {hex} = {{ handle: int }}\n"))
        }
        RawType::Record { name, fields } => {
            let hex = names[name].as_str();
            let mut parts = Vec::new();
            for (field, ty) in fields {
                parts.push(format!("{field}: {}", hex_of(ty)?));
            }
            Ok(format!("pub type {hex} = {{ {} }}\n", parts.join(", ")))
        }
        RawType::Variant { name, cases } => {
            let hex = names[name].as_str();
            let mut parts = Vec::new();
            for case in cases {
                parts.push(match case {
                    RawCase::Unit(case) => format!("| {case}"),
                    RawCase::Tuple(case, types) => {
                        let types = types
                            .iter()
                            .map(|ty| hex_of(ty))
                            .collect::<Result<Vec<_>, _>>()?;
                        format!("| {case}({})", types.join(", "))
                    }
                    RawCase::Fields(case, fields) => {
                        let mut shown = Vec::new();
                        for (field, ty) in fields {
                            shown.push(format!("{field}: {}", hex_of(ty)?));
                        }
                        format!("| {case}({{{}}})", shown.join(", "))
                    }
                });
            }
            Ok(format!("pub type {hex} =\n  {}\n", parts.join("\n  ")))
        }
    }
}

fn hex_type_name(rust: &str) -> String {
    let mut chars = rust.chars();
    let Some(first) = chars.next() else {
        return rust.to_string();
    };
    let mut out: String = first.to_lowercase().collect();
    out.push_str(chars.as_str());
    out
}

fn scan_exports(
    path: &Path,
    clean: &str,
    known: &HashMap<String, String>,
) -> Result<Vec<Export>, String> {
    let mut exports = Vec::new();
    let mut offset = 0usize;
    while let Some(abs) = find_plain_export(clean, offset) {
        let after = abs + export_at(&clean[abs..]).expect("found above").len();
        if cfg_test_on_item(clean, abs) {
            offset = after;
            continue;
        }
        let header = skip_ws_and_attrs(clean, after);
        let parsed = parse_fn(clean, header)
            .map_err(|message| format!("`{}`: {message}", display_at(path, clean, abs)))?;
        let cannot = |message: String| {
            format!(
                "`{}` cannot cross the bridge ({message}); use `String`, `&str`, `Vec<T>`, \
                 `Option<T>`, `Result<T, E>`, `Callback<T>` as a parameter, `bool`, or a number",
                display_at(path, clean, parsed.name_at)
            )
        };
        let ret = match parsed.ret.as_str() {
            "()" => "unit".to_string(),
            ty => hex_type_known(ty, known).map_err(cannot)?,
        };
        let mut params = Vec::new();
        for ty in &parsed.params {
            params.push(hex_param(ty, known).map_err(cannot)?);
        }
        let hex_name = native::camel(&parsed.name);
        if hex_syntax::TokenKind::keyword(&hex_name).is_some() {
            return Err(format!(
                "`{}`: `{hex_name}` is a word of Hex's syntax, so Hex cannot call it; \
                 rename the function",
                display_at(path, clean, parsed.name_at)
            ));
        }
        exports.push(Export {
            rust_name: parsed.name.clone(),
            hex_name,
            params,
            ret,
            at: display_at(path, clean, parsed.name_at),
        });
        offset = parsed.end;
    }
    let mut at = 0;
    while let Some(found) = clean[at..].find("#[export(") {
        let abs = at + found;
        let Some(attr) = export_at(&clean[abs..]) else {
            return Err(format!(
                "`{}`: write `#[export]`, `#[export(blocking)]` or `#[export(main)]`",
                display_at(path, clean, abs)
            ));
        };
        at = abs + attr.len();
    }
    Ok(exports)
}

/// The ways to export a function (reference §13).
const EXPORTS: [&str; 3] = ["#[export]", "#[export(blocking)]", "#[export(main)]"];

/// The attribute `text` starts with, if it exports.
fn export_at(text: &str) -> Option<&'static str> {
    EXPORTS.into_iter().find(|attr| text.starts_with(attr))
}

fn find_plain_export(text: &str, from: usize) -> Option<usize> {
    let rest = &text[from..];
    let first = EXPORTS.iter().filter_map(|attr| rest.find(attr)).min();
    first.map(|at| from + at)
}

fn display_at(path: &Path, text: &str, index: usize) -> String {
    let line = text[..index].bytes().filter(|b| *b == b'\n').count() + 1;
    format!("{}:{line}", path.display())
}

fn cfg_test_on_item(text: &str, export_at: usize) -> bool {
    let before = &text[..export_at];
    let start = before.rfind(['}', ';']).map(|i| i + 1).unwrap_or(0);
    let prelude = &before[start..];
    prelude.contains("#[cfg(test)]") && !prelude.contains("fn ")
}

struct FnHeader {
    name: String,
    name_at: usize,
    params: Vec<String>,
    ret: String,
    end: usize,
}

fn parse_fn(text: &str, mut i: usize) -> Result<FnHeader, String> {
    if word_at(text, i, "pub") {
        i += 3;
        i = skip_ws(text, i);
        if text[i..].starts_with('(') {
            return Err("mark the function `pub`, not `pub(...)`".to_string());
        }
    } else {
        return Err("mark the exported function `pub`".to_string());
    }
    if word_at(text, i, "async") {
        return Err("export a function that returns a value".to_string());
    }
    if word_at(text, i, "unsafe") {
        return Err("export a safe function".to_string());
    }
    if word_at(text, i, "const") {
        i += 5;
        i = skip_ws(text, i);
    }
    if !word_at(text, i, "fn") {
        return Err("put `#[export]` on a function".to_string());
    }
    i += 2;
    i = skip_ws(text, i);
    let name_at = i;
    let name = read_ident(text, i).ok_or_else(|| "give the function a name".to_string())?;
    i += name.len();
    i = skip_ws(text, i);
    if text[i..].starts_with('<') {
        return Err(format!(
            "`{name}` needs concrete types; a generic function has no single entry"
        ));
    }
    if !text[i..].starts_with('(') {
        return Err(format!("`{name}` needs a parameter list"));
    }
    let params_end = close_at(text, i, '(', ')')?;
    let params = split_params(&text[i + 1..params_end])?;
    i = skip_ws(text, params_end + 1);
    if word_at(text, i, "where") {
        return Err(format!(
            "`{name}` needs concrete types; a generic function has no single entry"
        ));
    }
    if !text[i..].starts_with("->") {
        return Ok(FnHeader {
            name,
            name_at,
            params,
            ret: "()".to_string(),
            end: i,
        });
    }
    i = skip_ws(text, i + 2);
    let ret_start = i;
    let ret_end = type_end(text, i);
    let ret = text[ret_start..ret_end].trim().to_string();
    if ret.is_empty() {
        return Err(format!("`{name}` needs a return type"));
    }
    Ok(FnHeader {
        name,
        name_at,
        params,
        ret,
        end: ret_end,
    })
}

fn split_params(list: &str) -> Result<Vec<String>, String> {
    if list.trim().is_empty() {
        return Ok(Vec::new());
    }
    let mut params = Vec::new();
    for part in split_top(list, ',') {
        let part = part.trim();
        // The comma after the last parameter, as rustfmt writes a list
        // that does not fit on one line.
        if part.is_empty() {
            continue;
        }
        if part == "self" || part.starts_with("self:") || part.starts_with("&self") {
            return Err("export a free function. A method has no C entry of its own".to_string());
        }
        let Some((_, ty)) = split_once_top(part, ':') else {
            return Err(format!("`{part}` needs a type, as in `title: String`"));
        };
        params.push(ty.trim().to_string());
    }
    Ok(params)
}

#[cfg(test)]
fn hex_type(ty: &str) -> Result<String, String> {
    hex_type_known(ty, &HashMap::new())
}

/// The Hex type of a parameter: a `Callback<T>` is a function there, and
/// nowhere else.
fn hex_param(ty: &str, known: &HashMap<String, String>) -> Result<String, String> {
    match path_type(ty) {
        ("Callback", argument) if !argument.is_empty() => {
            Ok(format!("({} => unit)", hex_type_known(argument, known)?))
        }
        _ => hex_type_known(ty, known),
    }
}

fn hex_type_known(ty: &str, known: &HashMap<String, String>) -> Result<String, String> {
    let ty = ty.trim().trim_end_matches(',').trim();
    if ty == "hex_ffi::Bytes" {
        return Ok("bytes".to_string());
    }
    if ty.starts_with('&') {
        let inner = reference(ty).unwrap_or("");
        if inner == "str" && !ty.contains("mut") {
            return Ok("string".to_string());
        }
        if inner == "[u8]" && !ty.contains("mut") {
            return Ok("bytes".to_string());
        }
        if !ty.contains("mut") {
            if let Some(hex) = known.get(inner) {
                return Ok(hex.clone());
            }
        }
        return Err(format!("`{ty}`"));
    }
    let (name, args) = path_type(ty);
    let args: Vec<&str> = if args.trim().is_empty() {
        Vec::new()
    } else {
        split_top(args, ',')
    };
    let hex_args = |n: usize| -> Result<Vec<String>, String> {
        if args.len() != n {
            return Err(format!("`{ty}`"));
        }
        args.iter().map(|arg| hex_type_known(arg, known)).collect()
    };
    Ok(match name {
        "String" if args.is_empty() => "string".to_string(),
        // `hex_ffi::Bytes` is handled above. A bare `Bytes` is that type
        // unless this crate declared its own (a record, variant, or opaque).
        "Bytes" if args.is_empty() => {
            if let Some(hex) = known.get(name) {
                return Ok(hex.clone());
            }
            "bytes".to_string()
        }
        "str" => return Err(format!("`{ty}`; use `String` or `&str`")),
        "Vec" => format!("array<{}>", one(&hex_args(1)?, ty)?),
        "Option" => format!("option<{}>", one(&hex_args(1)?, ty)?),
        "Result" => {
            let args = hex_args(2)?;
            format!("result<{}, {}>", args[0], args[1])
        }
        "bool" | "i8" | "i16" | "i32" | "i64" | "i128" | "u8" | "u16" | "u32" | "u64" | "u128"
        | "f32"
            if args.is_empty() =>
        {
            name.to_string()
        }
        "f64" if args.is_empty() => "float".to_string(),
        _ if args.is_empty() => {
            if let Some(hex) = known.get(name) {
                return Ok(hex.clone());
            }
            return Err(format!("`{ty}`"));
        }
        _ => return Err(format!("`{ty}`")),
    })
}

fn one(args: &[String], ty: &str) -> Result<String, String> {
    args.first().cloned().ok_or_else(|| format!("`{ty}`"))
}

fn reference(ty: &str) -> Option<&str> {
    let rest = ty.strip_prefix('&')?.trim_start();
    let rest = if let Some(rest) = rest.strip_prefix('\'') {
        rest.trim_start_matches(|c: char| c == '_' || c.is_ascii_alphanumeric())
            .trim_start()
    } else {
        rest
    };
    if let Some(rest) = rest.strip_prefix("mut") {
        let rest = rest.trim_start();
        if rest.is_empty() {
            return None;
        }
        return Some(rest);
    }
    Some(rest)
}

/// `(name, inner args without the angle brackets)`.
fn path_type(ty: &str) -> (&str, &str) {
    let end = ty.find('<').unwrap_or(ty.len());
    let path = ty[..end].trim();
    let name = path.rsplit("::").next().unwrap_or(path);
    let args = if end < ty.len() {
        ty[end + 1..].trim_end().trim_end_matches('>').trim()
    } else {
        ""
    };
    (name, args)
}

fn bindings(package: &str, scanned: &Scanned) -> String {
    let mut out = format!("{MARKER} {package}\n");
    for ty in &scanned.types {
        out.push_str(ty);
        if !ty.ends_with('\n') {
            out.push('\n');
        }
    }
    for export in &scanned.exports {
        let params = match export.params.as_slice() {
            [] => "()".to_string(),
            [one] => one.clone(),
            many => format!("({})", many.join(", ")),
        };
        out.push_str(&format!(
            "pub let {}: {params} => {}\n",
            export.hex_name, export.ret
        ));
    }
    out
}

fn write_if_changed(path: &Path, text: &str) -> Result<(), String> {
    if std::fs::read_to_string(path).ok().as_deref() == Some(text) {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create `{}`: {}", parent.display(), cli::io_text(&e)))?;
    }
    std::fs::write(path, text)
        .map_err(|e| format!("cannot write `{}`: {}", path.display(), cli::io_text(&e)))
}

/// `name` in a directory of `PATH`, found here rather than by the
/// platform's spawn, which some (emulated Linux) resolve in other ways.
pub(crate) fn in_path(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join(name))
        .find(|candidate| candidate.is_file())
}

/// The `hex-ffi` crate this compiler goes with, for native crates that
/// name it by version (`hex-ffi = "0.0.1"`) rather than by path, as a
/// package from a registry does (D117): `HEX_FFI_DIR`, a `hex-ffi`
/// directory next to `hex`, or the compiler's own source.
fn hex_ffi_dir() -> Result<Option<PathBuf>, String> {
    let has_crate = |dir: &Path| dir.join("Cargo.toml").is_file();
    if let Some(dir) = std::env::var_os("HEX_FFI_DIR") {
        let dir = PathBuf::from(dir);
        if !has_crate(&dir) {
            return Err(format!(
                "HEX_FFI_DIR is `{}`, which has no `Cargo.toml`; \
                 set it to the `hex-ffi` crate's directory",
                dir.display()
            ));
        }
        return Ok(Some(dir));
    }
    let beside = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join("hex-ffi")));
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../hex-ffi");
    Ok([beside, Some(source)]
        .into_iter()
        .flatten()
        .find(|dir| has_crate(dir))
        .map(|dir| dir.canonicalize().unwrap_or(dir)))
}

/// Whether the crate of `manifest` names `hex-ffi` without a `path`, so
/// cargo would look for it in a registry (D117).
fn wants_hex_ffi_by_version(manifest: &Path) -> bool {
    std::fs::read_to_string(manifest).is_ok_and(|text| names_hex_ffi_by_version(&text))
}

fn names_hex_ffi_by_version(text: &str) -> bool {
    let mut section = String::new();
    let (mut named, mut by_path) = (false, false);
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            section = line.to_string();
            continue;
        }
        if section == "[dependencies]" {
            let key = line.split('=').next().unwrap_or("").trim();
            if key == "hex-ffi" {
                named = true;
                by_path |= line.contains("path");
            }
        } else if section == "[dependencies.hex-ffi]" {
            named = true;
            by_path |= line.starts_with("path");
        }
    }
    named && !by_path
}

/// `--config` for cargo: `hex-ffi` from `dir` wherever a crate asks for
/// it by version.
fn hex_ffi_patch(dir: &Path) -> String {
    let path = dir
        .display()
        .to_string()
        .replace('\\', "\\\\")
        .replace('"', "\\\"");
    format!("patch.crates-io.hex-ffi.path=\"{path}\"")
}

/// Builds the crate of `manifest` as a static library for `target`; with
/// `locked`, only with the versions in its `Cargo.lock`.
fn cargo_staticlib(
    manifest: &Path,
    release: bool,
    target: Target,
    locked: bool,
) -> Result<Built, String> {
    let Some(cargo) = in_path("cargo") else {
        return Err(format!(
            "cannot run `cargo` to build `{}`; install the Rust toolchain",
            manifest.display()
        ));
    };
    let mut cmd = Command::new(cargo);
    cmd.arg("rustc")
        .arg("--manifest-path")
        .arg(manifest)
        .arg("--lib")
        .arg("--crate-type")
        .arg("staticlib")
        .arg("--message-format=json")
        .arg("--color=never");
    if wants_hex_ffi_by_version(manifest) {
        if let Some(dir) = hex_ffi_dir()? {
            cmd.arg("--config").arg(hex_ffi_patch(&dir));
        }
    }
    if release {
        cmd.arg("--release");
    }
    if locked {
        cmd.arg("--locked");
    }
    let tools = manifest
        .parent()
        .unwrap_or(Path::new("."))
        .join("target")
        .join("hex-tools");
    crate::link::cargo_for(&mut cmd, target, &tools)?;
    // Last: what follows `--` is for rustc.
    cmd.arg("--").arg("--print=native-static-libs");
    let output = match cmd.output() {
        Ok(output) => output,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(format!(
                "cannot run `cargo` to build `{}`; install the Rust toolchain",
                manifest.display()
            ));
        }
        Err(e) => {
            return Err(format!(
                "cannot run `cargo` to build `{}`: {e}",
                manifest.display()
            ));
        }
    };
    let stdout = String::from_utf8_lossy(&output.stdout);
    if !output.status.success() {
        let rendered = rendered_errors(&stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        let detail = if rendered.is_empty() {
            stderr.to_string()
        } else {
            rendered
        };
        // `hex-ffi` comes from this `hex`, and may need other crates than
        // the one the package was published with.
        let hint = if locked && stderr.contains("--locked") {
            "\nthe package's `Cargo.lock` does not fit this version of `hex`; a version of \
             the package published with it will"
        } else {
            ""
        };
        return Err(format!(
            "the native crate `{}` failed to build\n{detail}{hint}",
            manifest.parent().unwrap_or(manifest).display()
        ));
    }
    let lib = staticlib_path(&stdout).ok_or_else(|| {
        format!(
            "cargo built `{}` but did not report a static library",
            manifest.display()
        )
    })?;
    Ok(Built {
        lib,
        flags: link_flags(&stdout),
    })
}

/// The libraries of the C and Rust standard libraries, which every program
/// is linked with as its target needs ([`crate::link`]). `synchronization`
/// is of Windows: `zig` has no library of that name, only what it holds.
const STANDARD: [&str; 12] = [
    "-lSystem",
    "-lc",
    "-lm",
    "-ldl",
    "-lrt",
    "-lutil",
    "-lpthread",
    "-lgcc",
    "-lgcc_s",
    "-lgcc_eh",
    "-lunwind",
    "-lsynchronization",
];

/// The flags to link a static library with, from what cargo reported while
/// it built it: where its build scripts say to look, then the libraries
/// rustc lists in a note, `native-static-libs: -lSDL3 -framework Metal`. A
/// static library does not hold them, and does not say so itself.
fn link_flags(stdout: &str) -> Vec<String> {
    const NOTE: &str = "native-static-libs: ";
    let mut flags: Vec<String> = Vec::new();
    for line in stdout.lines() {
        let Some(start) = line.find("\"linked_paths\":[") else {
            continue;
        };
        let paths = &line[start + "\"linked_paths\":".len()..];
        for path in json_array(paths) {
            // `native=/opt/lib`, or a path alone.
            let flag = match path.split_once('=') {
                Some(("framework", dir)) => format!("-F{dir}"),
                Some(("native" | "all", dir)) => format!("-L{dir}"),
                Some(("dependency" | "crate", _)) => continue,
                _ => format!("-L{path}"),
            };
            if !flags.contains(&flag) {
                flags.push(flag);
            }
        }
    }
    let Some(note) = stdout.lines().find_map(|line| {
        let rest = &line[line.find(NOTE)? + NOTE.len()..];
        // To the end of the text or of its line, as JSON writes them.
        rest.split(['"', '\\']).next()
    }) else {
        return flags;
    };
    let mut words = note.split_whitespace();
    while let Some(word) = words.next() {
        if word == "-framework" {
            if let Some(name) = words.next() {
                flags.extend([word.to_string(), name.to_string()]);
            }
        } else if !STANDARD.contains(&word) {
            flags.push(word.to_string());
        }
    }
    flags
}

/// The strings of the JSON array that `text` starts with.
fn json_array(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = text.strip_prefix('[').unwrap_or("");
    while let Some(body) = rest.trim_start_matches([',', ' ']).strip_prefix('"') {
        let Some(value) = read_json_string(body) else {
            break;
        };
        out.push(unescape(&value));
        rest = &body[value.len() + 1..];
    }
    out
}

fn rendered_errors(stdout: &str) -> String {
    let mut out = String::new();
    for line in stdout.lines() {
        if let Some(rendered) = json_field(line, "rendered") {
            out.push_str(&rendered);
        }
    }
    out
}

/// The static library in what cargo reported: the last one, since cargo
/// reports the crate it was asked for after the crates it depends on, and
/// those may make a static library too (R28).
fn staticlib_path(stdout: &str) -> Option<PathBuf> {
    let mut found = None;
    for line in stdout.lines() {
        let Some(start) = line.find("\"filenames\"") else {
            continue;
        };
        for path in json_strings(&line[start..]) {
            if path.ends_with(".a") {
                found = Some(PathBuf::from(path));
            }
        }
    }
    found
}

fn json_field(line: &str, field: &str) -> Option<String> {
    let key = format!("\"{field}\":");
    let rest = &line[line.find(&key)? + key.len()..];
    let rest = rest.trim_start();
    let rest = rest.strip_prefix('"')?;
    Some(unescape(&read_json_string(rest)?))
}

fn json_strings(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find('"') {
        let body = &rest[start + 1..];
        let Some(value) = read_json_string(body) else {
            break;
        };
        out.push(unescape(&value));
        let consumed = value.len() + 1;
        if consumed > body.len() {
            break;
        }
        rest = &body[consumed..];
    }
    out
}

fn read_json_string(text: &str) -> Option<String> {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c == '"' {
            return Some(out);
        }
        if c == '\\' {
            out.push('\\');
            out.push(chars.next()?);
        } else {
            out.push(c);
        }
    }
    None
}

fn unescape(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some('r') => out.push('\r'),
                Some(other) => out.push(other),
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn strip_noise(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '/' && chars.peek() == Some(&'/') {
            out.push(' ');
            chars.next();
            out.push(' ');
            while chars.peek().is_some_and(|n| *n != '\n') {
                chars.next();
                out.push(' ');
            }
            continue;
        }
        if c == '/' && chars.peek() == Some(&'*') {
            out.push(' ');
            chars.next();
            out.push(' ');
            while let Some(n) = chars.next() {
                if n == '*' && chars.peek() == Some(&'/') {
                    chars.next();
                    out.push(' ');
                    out.push(' ');
                    break;
                }
                out.push(if n == '\n' { '\n' } else { ' ' });
            }
            continue;
        }
        if c == '\'' {
            // `'"'` starts no string. A lifetime has no closing quote.
            out.push(c);
            let mut ahead = chars.clone();
            let body = match (ahead.next(), ahead.next()) {
                (Some('\\'), Some(_)) => 2 + ahead.take_while(|n| *n != '\'').count(),
                (Some(_), Some('\'')) => 1,
                _ => continue,
            };
            for _ in 0..body {
                chars.next();
                out.push(' ');
            }
            out.extend(chars.next());
            continue;
        }
        if c == '"' || (c == 'r' && starts_raw(&out, chars.peek().copied())) {
            if c == 'r' {
                out.push(' ');
                skip_raw(&mut chars, &mut out);
            } else {
                out.push(' ');
                skip_string(&mut chars, &mut out);
            }
            continue;
        }
        out.push(c);
    }
    out
}

fn starts_raw(out: &str, next: Option<char>) -> bool {
    let ident = out
        .chars()
        .next_back()
        .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
    !ident && matches!(next, Some('"' | '#'))
}

fn skip_string(chars: &mut std::iter::Peekable<std::str::Chars<'_>>, out: &mut String) {
    while let Some(c) = chars.next() {
        if c == '\\' {
            out.push(' ');
            if chars.next().is_some() {
                out.push(' ');
            }
            continue;
        }
        if c == '"' {
            out.push(' ');
            return;
        }
        out.push(if c == '\n' { '\n' } else { ' ' });
    }
}

fn skip_raw(chars: &mut std::iter::Peekable<std::str::Chars<'_>>, out: &mut String) {
    let mut hashes = 0;
    while chars.peek() == Some(&'#') {
        chars.next();
        hashes += 1;
        out.push(' ');
    }
    if chars.peek() != Some(&'"') {
        return;
    }
    chars.next();
    out.push(' ');
    let mut seen = 0;
    for c in chars.by_ref() {
        if c == '"' {
            seen = 0;
            out.push(' ');
            continue;
        }
        if c == '#' {
            seen += 1;
            out.push(' ');
            if seen == hashes {
                return;
            }
            continue;
        }
        seen = 0;
        out.push(if c == '\n' { '\n' } else { ' ' });
    }
}

fn skip_ws(text: &str, mut i: usize) -> usize {
    while text[i..].starts_with(|c: char| c.is_whitespace()) {
        i += text[i..].chars().next().map(char::len_utf8).unwrap_or(1);
    }
    i
}

fn skip_ws_and_attrs(text: &str, mut i: usize) -> usize {
    loop {
        i = skip_ws(text, i);
        if text[i..].starts_with("#[") {
            i = close_at(text, i, '[', ']')
                .map(|end| end + 1)
                .unwrap_or(text.len());
        } else {
            return i;
        }
    }
}

fn close_at(text: &str, open: usize, left: char, right: char) -> Result<usize, String> {
    let mut depth: i32 = 0;
    for (offset, c) in text[open..].char_indices() {
        if c == left {
            depth += 1;
        } else if c == right {
            depth -= 1;
            if depth == 0 {
                return Ok(open + offset);
            }
        }
    }
    Err("this `#[export]` function is missing its closing `)`".to_string())
}

fn word_at(text: &str, i: usize, word: &str) -> bool {
    let rest = &text[i..];
    let Some(rest) = rest.strip_prefix(word) else {
        return false;
    };
    !rest
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn read_ident(text: &str, i: usize) -> Option<String> {
    let mut out = String::new();
    for c in text[i..].chars() {
        if c.is_ascii_alphanumeric() || c == '_' {
            out.push(c);
        } else {
            break;
        }
    }
    if out.is_empty() {
        None
    } else {
        Some(out)
    }
}

fn type_end(text: &str, start: usize) -> usize {
    let mut depth: i32 = 0;
    for (offset, c) in text[start..].char_indices() {
        match c {
            '<' | '(' => depth += 1,
            '>' | ')' => depth = depth.saturating_sub(1),
            '{' | ';' if depth == 0 => return start + offset,
            _ => {}
        }
    }
    text.len()
}

fn split_top(text: &str, sep: char) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start = 0;
    let mut depth: i32 = 0;
    for (offset, c) in text.char_indices() {
        match c {
            '<' | '(' => depth += 1,
            '>' | ')' => depth = depth.saturating_sub(1),
            _ if c == sep && depth == 0 => {
                parts.push(&text[start..offset]);
                start = offset + c.len_utf8();
            }
            _ => {}
        }
    }
    parts.push(&text[start..]);
    parts
}

fn split_once_top(text: &str, sep: char) -> Option<(&str, &str)> {
    let mut depth: i32 = 0;
    for (offset, c) in text.char_indices() {
        match c {
            '<' | '(' => depth += 1,
            '>' | ')' => depth = depth.saturating_sub(1),
            _ if c == sep && depth == 0 => {
                return Some((&text[..offset], &text[offset + c.len_utf8()..]));
            }
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_trailing_comma_ends_the_parameters() {
        assert_eq!(
            split_params("\n    db: &Database,\n    sql: String,\n").unwrap(),
            vec!["&Database".to_string(), "String".to_string()]
        );
    }

    #[test]
    fn hex_ffi_by_version_is_patched() {
        // D117: only a crate that names `hex-ffi` without a path.
        assert!(names_hex_ffi_by_version(
            "[package]\nname = \"x\"\n\n[dependencies]\nhex-ffi = \"0.0.1\"\n"
        ));
        assert!(names_hex_ffi_by_version(
            "[dependencies.hex-ffi]\nversion = \"0.0.1\"\n"
        ));
        assert!(!names_hex_ffi_by_version(
            "[dependencies]\nhex-ffi = { path = \"../hex-ffi\" }\n"
        ));
        assert!(!names_hex_ffi_by_version(
            "[dependencies.hex-ffi]\nversion = \"0.0.1\"\npath = \"../x\"\n"
        ));
        assert!(!names_hex_ffi_by_version(
            "[dependencies]\nhex-ffi-macros = \"0.0.1\"\n"
        ));
        assert!(!names_hex_ffi_by_version(
            "[dev-dependencies]\nhex-ffi = \"0.0.1\"\n"
        ));
        assert_eq!(
            hex_ffi_patch(Path::new("/opt/hex \"x\"/hex-ffi")),
            "patch.crates-io.hex-ffi.path=\"/opt/hex \\\"x\\\"/hex-ffi\""
        );
    }

    #[test]
    fn types_and_bindings_follow_the_table() {
        assert_eq!(hex_type("String").unwrap(), "string");
        assert_eq!(hex_type("&str").unwrap(), "string");
        assert_eq!(hex_type("&'a str").unwrap(), "string");
        assert_eq!(hex_type("Vec<u8>").unwrap(), "array<u8>");
        assert_eq!(hex_type("&[u8]").unwrap(), "bytes");
        assert_eq!(hex_type("&'a [u8]").unwrap(), "bytes");
        assert_eq!(hex_type("hex_ffi::Bytes").unwrap(), "bytes");
        assert_eq!(hex_type("Bytes").unwrap(), "bytes");
        let mut known = HashMap::new();
        known.insert("Bytes".to_string(), "imageBytes".to_string());
        assert_eq!(hex_type_known("Bytes", &known).unwrap(), "imageBytes");
        assert_eq!(hex_type_known("hex_ffi::Bytes", &known).unwrap(), "bytes");
        assert!(hex_type("&mut [u8]").is_err());
        assert_eq!(
            hex_type("Result<Vec<u8>, String>").unwrap(),
            "result<array<u8>, string>"
        );
        assert_eq!(hex_type("Option<i32>").unwrap(), "option<i32>");
        assert_eq!(hex_type("f64").unwrap(), "float");
        assert_eq!(hex_type("std::string::String").unwrap(), "string");
        assert_eq!(hex_type("bool").unwrap(), "bool");
        assert!(hex_type("char").is_err());
        let parameter = |ty| hex_param(ty, &HashMap::new());
        assert_eq!(
            parameter("hex_ffi::Callback<Vec<u8>>").unwrap(),
            "(array<u8> => unit)"
        );
        assert!(parameter("Callback<()>").is_err());
        assert!(hex_type("Callback<bool>").is_err());
        assert_eq!(
            scan_entries(
                "#[no_mangle]\npub extern \"C\" fn ui_event(n: usize) {}\n\
                 #[unsafe(no_mangle)]\n#[inline(never)]\nextern \"C\" fn ui_b() {}\n\
                 fn ui_c() {}\n#[no_mangle]\nstatic UI: u8 = 0;"
            ),
            ["ui_event", "ui_b"]
        );

        let src = r#"
            /// docs
            #[export]
            pub fn slugify(title: String) -> String { title }

            #[export]
            pub fn resize_image(bytes: Vec<u8>, width: u32) -> Result<Vec<u8>, String> {
                Ok(bytes)
            }

            #[cfg(test)]
            #[export]
            pub fn hidden(n: i32) -> i32 { n }
        "#;
        let clean = strip_noise(src);
        let header = parse_fn(
            &clean,
            skip_ws_and_attrs(&clean, clean.find("#[export]").unwrap() + 9),
        )
        .unwrap();
        assert_eq!(header.name, "slugify");
        assert_eq!(header.params, vec!["String"]);
        assert_eq!(header.ret, "String");
    }

    #[test]
    fn a_quote_as_a_character_starts_no_string() {
        // `b'"'` hid each `#[export]` after it, with no error.
        let src = r#"
fn quoted(b: u8, c: char) -> bool { b == b'"' || c == '"' || c == '\'' || c == '\u{22}' }
fn first<'a>(a: &'a str, _b: &'a str) -> &'a str { a }
#[export]
pub fn after(text: String) -> String { text + "\"" }
"#;
        let clean = strip_noise(src);
        assert_eq!(clean.chars().count(), src.chars().count());
        assert_eq!(clean.matches("#[export]").count(), 1, "{clean}");
        assert!(clean.contains("fn first<'a>(a: &'a str"), "{clean}");
        assert!(!clean.contains('"'), "{clean}");
    }

    #[test]
    fn link_flags_are_those_of_the_crate() {
        let lines = concat!(
            r#"{"reason":"build-script-executed","linked_libs":["dylib=SDL3"],"linked_paths":["native=/opt/a b/lib","framework=/Library/F","dependency=/x","/plain"],"env":[["A","b"]]}"#,
            "\n",
            r#"{"reason":"build-script-executed","linked_libs":[],"linked_paths":["native=/opt/a b/lib"]}"#,
            "\n",
            r#"{"reason":"compiler-message","message":{"rendered":"note: native-static-libs: -lSDL3 -framework Metal -framework AppKit -lobjc -lSystem -lc -lm\n\n","message":"native-static-libs: -lSDL3"}}"#,
        );
        assert_eq!(
            link_flags(lines),
            [
                "-L/opt/a b/lib",
                "-F/Library/F",
                "-L/plain",
                "-lSDL3",
                "-framework",
                "Metal",
                "-framework",
                "AppKit",
                "-lobjc",
            ]
        );
        assert!(link_flags(r#"{"reason":"build-finished","success":true}"#).is_empty());
        // Windows: what Rust's standard library asks for by a name that
        // `zig` does not have is left out.
        let windows = r#"{"message":"native-static-libs: -lws2_32 -lsynchronization -lgdi32"}"#;
        assert_eq!(link_flags(windows), ["-lws2_32", "-lgdi32"]);
    }

    #[test]
    fn staticlib_path_is_the_archive() {
        let line = r#"{"reason":"compiler-artifact","filenames":["/tmp/libnative.rlib","/tmp/libnative.a"]}"#;
        assert_eq!(
            staticlib_path(line).unwrap(),
            PathBuf::from("/tmp/libnative.a")
        );
    }

    #[test]
    fn staticlib_path_is_of_the_crate_not_of_a_dependency() {
        let lines = r#"{"reason":"compiler-artifact","filenames":["/tmp/libside.a","/tmp/libside.rlib"]}
{"reason":"compiler-artifact","filenames":["/tmp/libnative.a"]}
{"reason":"build-finished","success":true}"#;
        assert_eq!(
            staticlib_path(lines).unwrap(),
            PathBuf::from("/tmp/libnative.a")
        );
    }
}
