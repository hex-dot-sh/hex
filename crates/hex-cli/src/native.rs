//! `[native]` (T108, D74): build the Cargo crate and write `src/native.hex`.
//!
//! `hex build` runs `cargo rustc --crate-type staticlib` and links that
//! archive with the program. Strings and arrays are copied by `#[export]`.
//! The bindings file is rewritten only when its text changes, so `hex dev`
//! does not rebuild forever. A dependency package with `[native]` is built
//! from its source the same way.

use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek};
use std::path::{Path, PathBuf};
use std::process::Command;

use hex_syntax::SourceFile;
use hex_types::loader::DepRoot;
use hex_types::manifest;
use hex_types::native::{self, MARKER};

use crate::cli;
use hex_codegen::target::Target;

/// The static library of a native crate, open since it was built: another
/// build may put its own at the same path before this one links (D487), and
/// cargo puts a new file there, so the open one stays as it is.
pub(crate) struct Library {
    path: PathBuf,
    file: File,
    /// The name of its crate in the symbols, and the bindings to it.
    symbol: String,
    bindings: String,
}

impl Library {
    /// The library at `path` of the crate `found`.
    fn open(path: PathBuf, found: &NativeCrate) -> std::io::Result<Library> {
        Ok(Library {
            file: File::open(&path)?,
            path,
            symbol: found.symbol.clone(),
            bindings: found.bindings.clone(),
        })
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    pub(crate) fn metadata(&self) -> std::io::Result<std::fs::Metadata> {
        self.file.metadata()
    }

    pub(crate) fn bytes(&self) -> Result<Vec<u8>, String> {
        let mut file = &self.file;
        let mut bytes = Vec::new();
        (file.rewind().and_then(|()| file.read_to_end(&mut bytes)))
            .map_err(|e| unread(&self.path, &e))?;
        Ok(bytes)
    }

    /// Whether `name` is somewhere in it, looked for from its start, where
    /// an archive has the names of all that it defines.
    fn has(&self, name: &str) -> std::io::Result<bool> {
        let mut file = &self.file;
        file.rewind()?;
        let find = memchr::memmem::Finder::new(name);
        let mut window = vec![0; 1 << 20];
        let mut kept = 0;
        loop {
            let read = file.read(&mut window[kept..])?;
            if read == 0 {
                return Ok(false);
            }
            let end = kept + read;
            if find.find(&window[..end]).is_some() {
                return Ok(true);
            }
            // The name may go on in what is read next.
            kept = end.min(name.len() - 1);
            window.copy_within(end - kept..end, 0);
        }
    }
}

/// Checks that the program whose files are `files` was read with the bindings
/// of the `libraries` it is linked with: another build may have written those
/// of a crate that has changed since (D487).
pub(crate) fn as_read<'a>(
    libraries: &[Library],
    files: impl Iterator<Item = &'a SourceFile>,
) -> Result<(), String> {
    for file in files {
        let Some(symbol) = native::package_of(file.text()) else {
            continue;
        };
        let library = libraries.iter().find(|library| library.symbol == symbol);
        if library.is_some_and(|library| library.bindings != file.text()) {
            return Err(format!(
                "the native crate of `{}` changed while the program was built; build it again",
                file.name()
            ));
        }
    }
    Ok(())
}

fn unread(path: &Path, e: &std::io::Error) -> String {
    format!("cannot read `{}`: {}", path.display(), cli::io_text(e))
}

/// Static libraries to link, one per native crate that built.
pub(crate) fn prepare(
    package_dir: &Path,
    deps: &[DepRoot],
    release: bool,
    target: Target,
) -> Result<Vec<Library>, String> {
    let mut built: Vec<(Library, NativeCrate)> = Vec::new();
    for (found, dir) in crates(package_dir, deps)? {
        let library = build(&found, dir, release, target)?;
        // In a Cargo workspace, or with `CARGO_TARGET_DIR`, they have one
        // folder for what they build, and the second takes the place of the
        // first.
        if let Some((_, other)) = built.iter().find(|(one, _)| one.path == library.path) {
            return Err(format!(
                "`{}` and `{}` both build the library `{}`; give one of them another `name` \
                 under `[lib]` in its `Cargo.toml`",
                other.manifest.display(),
                found.manifest.display(),
                library.path.display()
            ));
        }
        built.push((library, found));
    }
    Ok(built.into_iter().map(|(library, _)| library).collect())
}

/// The native crates of the package and of its dependencies, each with the
/// directory of its package.
///
/// No two have one name: it is part of each symbol, so one crate's functions
/// would be called for the other's, and the linker says nothing.
fn crates<'a>(
    package_dir: &'a Path,
    deps: &'a [DepRoot],
) -> Result<Vec<(NativeCrate, &'a Path)>, String> {
    let mut crates: Vec<(NativeCrate, &Path)> = Vec::new();
    for dir in std::iter::once(package_dir).chain(deps.iter().filter_map(|dep| dep.src.parent())) {
        let Some(found) = NativeCrate::read(dir)? else {
            continue;
        };
        if let Some((other, _)) = crates.iter().find(|(c, _)| c.symbol == found.symbol) {
            return Err(format!(
                "two native crates of this program have the name `{}`: `{}` and `{}`; give one \
                 another `name` in its `Cargo.toml`, such as the name of its package",
                found.symbol,
                other.manifest.display(),
                found.manifest.display()
            ));
        }
        crates.push((found, dir));
    }
    Ok(crates)
}

/// Writes `src/native.hex` of the package and of each dependency that has
/// `[native]`, and builds nothing: for a command that checks a package but
/// makes no program of it, such as `hex db`, which may be the first to run
/// after a package was added.
pub(crate) fn write_bindings(package_dir: &Path, deps: &[DepRoot]) -> Result<(), String> {
    (crates(package_dir, deps)?.iter()).try_for_each(|(found, dir)| found.write(dir))
}

/// The runtime's name in the symbols of its exports.
const RUNTIME: &str = "hex_runtime";

/// The crate `[native]` of a package names, and the bindings to it.
struct NativeCrate {
    dir: PathBuf,
    manifest: PathBuf,
    /// Its name as it is in the symbols of its functions.
    symbol: String,
    bindings: String,
    /// What was read of it, for its macros to hold against what Rust has.
    read: String,
    /// Whether it has a function that Hex calls.
    exports: bool,
}

impl NativeCrate {
    /// The crate of the package in `package_dir`, if it has one; without
    /// one, bindings written before are removed.
    fn read(package_dir: &Path) -> Result<Option<NativeCrate>, String> {
        let Some(spec) = read_spec(package_dir)? else {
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
        let name = cargo_package_name(&manifest)?;
        let symbol = native::package_symbol(&name);
        // Those of the runtime are `hex_export_hex_runtime_...`, and the
        // linker would take the crate's for them without a word.
        if symbol == RUNTIME || symbol == format!("{RUNTIME}_core") {
            return Err(format!(
                "`{}` has the name `{name}`, which is that of Hex's own runtime; give it another \
                 `name`, such as the name of its package",
                manifest.display()
            ));
        }
        let scanned = scan_crate(&dir)?;
        let whole = dir
            .canonicalize()
            .map_err(|e| format!("cannot read `{}`: {}", dir.display(), cli::io_text(&e)))?;
        Ok(Some(NativeCrate {
            dir,
            manifest,
            symbol: symbol.clone(),
            bindings: bindings(&symbol, &scanned),
            read: format!("{}={}", scanned.read.join(","), whole.display()),
            exports: !scanned.exports.is_empty(),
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

fn crate_dir(package_dir: &Path) -> Option<PathBuf> {
    let spec = read_spec(package_dir).ok().flatten()?;
    Some(package_dir.join(spec))
}

/// Builds the crate `found` of the package in `package_dir`, or finds the
/// library that came with it, and writes its bindings.
fn build(
    found: &NativeCrate,
    package_dir: &Path,
    release: bool,
    target: Target,
) -> Result<Library, String> {
    let crate_dir = &found.dir;
    let lib = match prebuilt(found, target) {
        Ok(lib) => Library::open(lib.clone(), found).map_err(|e| unread(&lib, &e))?,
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
            cargo_staticlib(found, release, target, locked)?
        }
    };
    found.write(package_dir)?;
    Ok(lib)
}

/// Where a native crate keeps its prebuilt libraries (D89, D128):
/// `prebuilt/<target>/lib.a`, and `prebuilt/hex.toml`, which names the
/// `hex` that built them and has the digest of the source they are of: of
/// every file of the crate, so that a library is not used after a change of
/// its C code or of `Cargo.lock`.
const PREBUILT: &str = "prebuilt";

/// The prebuilt library of the crate `found` for `target`, when it has one
/// built by this `hex` of the source that is there; otherwise why not. The
/// bindings are of that source: a library of another would take one value
/// for another.
fn prebuilt(found: &NativeCrate, target: Target) -> Result<PathBuf, String> {
    let dir = found.dir.join(PREBUILT);
    let name = target.prebuilt_name();
    let Ok(info) = std::fs::read_to_string(dir.join("hex.toml")) else {
        return Err("has no prebuilt libraries".to_string());
    };
    let said = |name: &str| {
        info.lines().find_map(|line| {
            let (key, value) = line.split_once('=')?;
            (key.trim() == name).then(|| value.trim().trim_matches('"').to_string())
        })
    };
    let built_by = said("hex");
    let ours = env!("CARGO_PKG_VERSION");
    if built_by.as_deref() != Some(ours) {
        return Err(format!(
            "has prebuilt libraries from hex {}, not this hex {ours}",
            built_by.unwrap_or_else(|| "of another version".to_string())
        ));
    }
    if said("source") != Some(hex_types::registry::crate_digest(&found.dir)?) {
        return Err("has prebuilt libraries of other source than it has now".to_string());
    }
    let lib = dir.join(name).join("lib.a");
    if lib.is_file() {
        return Ok(lib);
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

/// Refuses to publish the package in `package_dir` when its `[native]` crate
/// needs a folder outside its own: the archive would not have it, and a
/// program that builds the crate could not (D490, D491).
pub(crate) fn check_crate_is_whole(package_dir: &Path) -> Result<(), String> {
    let (Some(dir), Some(cargo)) = (crate_dir(package_dir), in_path("cargo")) else {
        return Ok(());
    };
    let real = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let dir = real(&dir);
    // The crate, and those in its folder that it depends on.
    let mut folders = vec![dir.clone()];
    let mut next = 0;
    while let Some(folder) = folders.get(next).cloned() {
        next += 1;
        // `--no-deps` looks at no other crate, and at no registry.
        let output = Command::new(&cargo)
            .args(["metadata", "--no-deps", "--format-version=1", "--offline"])
            .arg("--manifest-path")
            .arg(folder.join("Cargo.toml"))
            .output()
            .map_err(|e| format!("cannot run `cargo`: {}", cli::io_text(&e)))?;
        let Ok(metadata) = serde_json::from_slice::<serde_json::Value>(&output.stdout) else {
            // Cargo says what is wrong when the crate is built.
            continue;
        };
        let root = real(Path::new(metadata["workspace_root"].as_str().unwrap_or("")));
        if !root.starts_with(&dir) {
            return Err(format!(
                "the native crate is part of the Cargo workspace in `{}`, which is not in the \
                 package; write an empty `[workspace]` in the crate's own `Cargo.toml`, and \
                 `exclude` the crate in that of the workspace",
                root.display()
            ));
        }
        // Cargo takes the `[patch]` of the crate that it is asked for.
        for (name, path) in if next == 1 {
            patched(&root)
        } else {
            Vec::new()
        } {
            let path = real(&path);
            if !path.starts_with(&dir) {
                return Err(format!(
                    "the `[patch]` of the native crate puts `{}` in the place of `{name}`, and \
                     that is not in the crate's folder and so not in the package; move it into \
                     that folder, or take the line out",
                    path.display()
                ));
            }
            if !folders.contains(&path) {
                folders.push(path);
            }
        }
        let packages = metadata["packages"].as_array().into_iter().flatten();
        for package in packages {
            let path = package["manifest_path"].as_str().unwrap_or("");
            let own = real(Path::new(path)) == folder.join("Cargo.toml");
            for dep in package["dependencies"].as_array().into_iter().flatten() {
                let name = dep["name"].as_str().unwrap_or("");
                let Some(path) = dep["path"].as_str() else {
                    continue;
                };
                let path = real(Path::new(path));
                // What only the tests of a dependency need is not looked at,
                // but for one that is in the crate's own workspace.
                if !own || dep["kind"] == "dev" && folder != dir && root != dir {
                    continue;
                }
                if path.starts_with(&dir) {
                    if !folders.contains(&path) {
                        folders.push(path);
                    }
                    continue;
                }
                let instead = if name == "hex-ffi" {
                    "write `hex-ffi = \"0.0.1\"`, for which `hex build` takes its own"
                } else {
                    "move it into that folder, or depend on a version of it"
                };
                return Err(format!(
                    "the native crate depends on `{name}` in `{}`, which is not in the crate's \
                     folder and so not in the package; {instead}",
                    path.display()
                ));
            }
        }
    }
    Ok(())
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
    let Some(found) = NativeCrate::read(package_dir)? else {
        return Err(format!("`[native] crate = \"{spec}\"` has no crate"));
    };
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
        let lib = cargo_staticlib(&found, true, target, false)?;
        let rel = format!("{root}/{name}/lib.a");
        let dest = stage.join(&rel);
        std::fs::create_dir_all(dest.parent().unwrap_or(stage)).map_err(|e| cli::io_text(&e))?;
        std::fs::write(&dest, lib.bytes()?)
            .map_err(|e| format!("cannot write `{}`: {}", dest.display(), cli::io_text(&e)))?;
        files.push(rel);
    }
    // After the builds: cargo may have written `Cargo.lock`.
    let source = hex_types::registry::crate_digest(&package_dir.join(&spec))?;
    let info = format!(
        "# Written by `hex publish --native-targets`: the libraries in this\n\
         # directory were built by this version of hex, of the source that\n\
         # has this digest.\nhex = \"{}\"\nsource = \"{source}\"\n",
        env!("CARGO_PKG_VERSION"),
    );
    let rel = format!("{root}/hex.toml");
    std::fs::write(stage.join(&rel), info).map_err(|e| cli::io_text(&e))?;
    files.push(rel);
    files.sort();
    Ok(files)
}

fn read_spec(dir: &Path) -> Result<Option<String>, String> {
    let path = dir.join("hex.toml");
    if !path.is_file() {
        return Ok(None);
    }
    let text = std::fs::read_to_string(&path)
        .map_err(|e| format!("cannot read `{}`: {}", path.display(), cli::io_text(&e)))?;
    match manifest::parse_dependency(&text) {
        Ok(parsed) => Ok(parsed.native),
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
    let read = cargo_toml(&text)
        .map_err(|e| format!("cannot read `{}`: {}", manifest.display(), e.message()))?;
    let name = read.get("package").and_then(|package| package.get("name"));
    if let Some(name) = name.and_then(|name| name.as_str()) {
        if !name.is_empty() {
            return Ok(name.to_string());
        }
    }
    Err(format!("`{}` has no `[package] name`", manifest.display()))
}

struct Export {
    rust_name: String,
    hex_name: String,
    params: Vec<String>,
    ret: String,
    at: String,
    /// The function as Rust has it, for [`digest`].
    described: String,
}

struct Scanned {
    types: Vec<String>,
    exports: Vec<Export>,
    /// The digest of each type and function, as the macros of `hex-ffi` find
    /// it from what Rust reads.
    read: Vec<String>,
}

/// A number for `text`, without its spaces and the `r#` of its names: that
/// of `hex-ffi-macros/src/read.rs`.
fn digest(text: &str) -> String {
    let text = text.replace("r#", "");
    let bytes = text.bytes().filter(|b| !b.is_ascii_whitespace());
    let hash = bytes.fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("{hash:x}")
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
        let clean = short_attributes(strip_noise(&text));
        raw_types.extend(parse_types(file, &clean)?);
        texts.push((file.clone(), clean));
    }
    let known = resolve_types(&raw_types)?;
    let mut exports = Vec::new();
    for (file, clean) in &texts {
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
    let read = (raw_types.iter().map(RawType::described))
        .chain(exports.iter().map(|export| export.described.clone()))
        .map(|text| digest(&text))
        .collect();
    Ok(Scanned {
        types: known.lines,
        exports,
        read,
    })
}

/// `text` with `#[hex_ffi::record]` as `#[record]`, and the others so too,
/// each at the place where it ends.
fn short_attributes(mut text: String) -> String {
    for long in ["#[::hex_ffi::", "#[hex_ffi::"] {
        for name in ["export", "record", "variant", "opaque"] {
            let spaces = " ".repeat(long.len() - "#[".len());
            text = text.replace(&format!("{long}{name}"), &format!("{spaces}#[{name}"));
        }
    }
    text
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
        fields: Vec<(String, String)>,
    },
}

impl RawType {
    fn name(&self) -> &String {
        match self {
            RawType::Record { name, .. }
            | RawType::Variant { name, .. }
            | RawType::Opaque { name, .. } => name,
        }
    }

    /// The type as Rust has it, for [`digest`].
    fn described(&self) -> String {
        let named = |fields: &[(String, String)]| -> String {
            (fields.iter())
                .map(|(name, ty)| format!("{name}:{ty};"))
                .collect()
        };
        match self {
            RawType::Record { name, fields } => {
                format!("record struct {name}{{{}}}", named(fields))
            }
            RawType::Opaque { name, fields } => {
                format!("opaque struct {name}{{{}}}", named(fields))
            }
            RawType::Variant { name, cases } => {
                let cases = cases.iter().map(|case| match case {
                    RawCase::Unit(case) => format!("{case};"),
                    RawCase::Tuple(case, types) => {
                        let types = types.iter().map(|ty| format!("{ty};"));
                        format!("{case}({});", types.collect::<String>())
                    }
                    RawCase::Fields(case, fields) => format!("{case}{{{}}};", named(fields)),
                });
                format!("variant enum {name}{{{}}}", cases.collect::<String>())
            }
        }
    }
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
            TypeAttr::Record => parse_struct(clean, header, true),
            TypeAttr::Opaque => parse_struct(clean, header, false),
            TypeAttr::Variant => parse_enum(clean, header),
        }
        .and_then(|ty| check_type_name(ty.name()).map(|()| ty))
        .map_err(|message| format!("`{}`: {message}", display_at(path, clean, at)))?;
        let typed = match kind {
            TypeAttr::Record | TypeAttr::Variant => parsed,
            TypeAttr::Opaque => match parsed {
                RawType::Record { name, fields } => RawType::Opaque { name, fields },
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

/// `named` says whether Hex names its fields.
fn parse_struct(text: &str, mut i: usize, named: bool) -> Result<RawType, String> {
    i = expect_pub(text, i)?;
    if !word_at(text, i, "struct") {
        return Err("put `#[record]` or `#[opaque]` on a `struct`".to_string());
    }
    i = skip_ws(text, i + "struct".len());
    only_ascii(&text[i..])?;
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
    let (fields, _) = parse_named_fields(text, i, named)?;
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
    only_ascii(&text[i..])?;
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

/// `part`, a field or a case, without the attributes before it. One that
/// may leave it out of the crate leaves the bindings wrong.
fn without_attrs<'t>(part: &'t str, what: &str) -> Result<&'t str, String> {
    let start = skip_ws_and_attrs(part, 0);
    let attrs = &part[..start];
    if attrs.contains("cfg") {
        return Err(format!(
            "`#[cfg(...)]` on a {what} is not read here, so Hex would see one that is not \
             there; put it on the whole type or leave it out"
        ));
    }
    Ok(part[start..].trim())
}

fn parse_case(part: &str) -> Result<RawCase, String> {
    let part = without_attrs(part, "case")?;
    only_ascii(part)?;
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
        let mut types = Vec::new();
        for ty in split_top(inner, ',') {
            let ty = without_attrs(ty, "field")?;
            if !ty.is_empty() {
                types.push(ty.to_string());
            }
        }
        if types.is_empty() {
            return Err(format!(
                "`{name}` has an empty payload; leave out the parentheses"
            ));
        }
        return Ok(RawCase::Tuple(name.to_string(), types));
    }
    if rest.starts_with('{') {
        let (fields, _) = parse_named_fields(rest, 0, true)?;
        return Ok(RawCase::Fields(name.to_string(), fields));
    }
    Err(format!("cannot read case `{name}`"))
}

/// The fields between `{` at `open` and its `}`. Those that are not `named`
/// in Hex, of an `#[opaque]` struct, may have any name and be seen by any
/// part of the crate.
fn parse_named_fields(
    text: &str,
    open: usize,
    named: bool,
) -> Result<(Vec<(String, String)>, usize), String> {
    let end = close_at(text, open, '{', '}')?;
    let mut fields = Vec::new();
    for part in split_top(&text[open + 1..end], ',') {
        let mut part = without_attrs(part, "field")?;
        if part.is_empty() {
            continue;
        }
        if word_at(part, 0, "pub") {
            part = part["pub".len()..].trim_start();
            if part.starts_with('(') {
                if named {
                    return Err("mark the field `pub` or leave it private".to_string());
                }
                part = part[close_at(part, 0, '(', ')')? + 1..].trim_start();
            }
        }
        let Some((name, ty)) = split_once_top(part, ':') else {
            return Err(format!("`{part}` needs a type, as in `x: f64`"));
        };
        let name = name.trim();
        if !named {
            fields.push((name.to_string(), ty.trim().to_string()));
            continue;
        }
        only_ascii(name)?;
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
        check_word(name, name, "field")?;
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

/// The types the bindings are written with ([`hex_type_known`]): one of the
/// crate's own under such a name would be meant wherever they are.
const WRITTEN: [&str; 21] = [
    "int", "i8", "i16", "i32", "i64", "i128", "u8", "u16", "u32", "u64", "u128", "float", "f32",
    "bool", "char", "string", "bytes", "unit", "array", "option", "result",
];

/// Refuses the type `rust` when Hex cannot have one of its name.
fn check_type_name(rust: &str) -> Result<(), String> {
    let hex = hex_type_name(rust);
    if WRITTEN.contains(&hex.as_str()) {
        return Err(format!(
            "`{rust}` becomes `{hex}`, a type that Hex has already; rename it, such as `My{rust}`"
        ));
    }
    check_word(&hex, rust, "type")
}

/// Refuses `hex`, what the `what` (`type`, `field`) `rust` becomes, when it
/// is a word of Hex's syntax.
fn check_word(hex: &str, rust: &str, what: &str) -> Result<(), String> {
    if hex_syntax::TokenKind::keyword(hex).is_none() {
        return Ok(());
    }
    let becomes = if hex == rust {
        format!("`{hex}` is")
    } else {
        format!("`{rust}` becomes `{hex}`,")
    };
    Err(format!(
        "{becomes} a word of Hex's syntax, so Hex cannot name it; rename the {what}"
    ))
}

fn resolve_types(raw: &[RawType]) -> Result<Known, String> {
    let mut names = HashMap::new();
    for ty in raw {
        let rust = ty.name();
        let hex = hex_type_name(rust);
        if let Some((other, _)) = names.iter().find(|(_, name)| **name == hex) {
            return Err(if other == rust {
                format!("`{rust}` is declared twice")
            } else {
                format!("`{other}` and `{rust}` both become `{hex}`; rename one of them")
            });
        }
        names.insert(rust.clone(), hex);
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
            return Err(holds_itself(&pending));
        };
        let ty = pending.remove(index);
        let rust = ty.name().clone();
        lines.push(emit_type(ty, &names)?);
        emitted.insert(rust);
    }
    Ok(Known { lines, names })
}

/// That one of `types`, each of which waits for another of them, holds itself.
fn holds_itself(types: &[&RawType]) -> String {
    // From one to the next until one comes again: those since are the circle.
    let mut path = vec![types[0]];
    let circle = loop {
        let used = refs_of(path[path.len() - 1]);
        let next = types.iter().find(|ty| used.contains(ty.name()));
        let next = next.expect("it waits for one of them");
        if let Some(at) = path.iter().position(|ty| ty.name() == next.name()) {
            break path.split_off(at);
        }
        path.push(next);
    };
    let name = circle[0].name();
    let through: Vec<_> = (circle[1..].iter())
        .map(|ty| format!("`{}`", ty.name()))
        .collect();
    let through = match through.is_empty() {
        true => String::new(),
        false => format!(", through {}", through.join(" and ")),
    };
    format!(
        "`{name}` holds itself{through}, and such a type does not cross between Hex and Rust; \
         give Hex an `#[opaque]` type that holds it, or a `Vec` of its parts that name each \
         other by their index"
    )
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

/// What to use for a type that has no Hex one.
const CAN_CROSS: &str = "use `String`, `Vec<T>`, `Option<T>`, `Result<T, E>`, a number, or a \
                         type with `#[record]`, `#[variant]` or `#[opaque]`";

fn emit_type(ty: &RawType, names: &HashMap<String, String>) -> Result<String, String> {
    let owner = ty.name();
    let hex_of = |rust: &str| {
        hex_type_known(rust, names).map_err(|message| {
            format!("a field of `{owner}` cannot cross the bridge ({message}); {CAN_CROSS}")
        })
    };
    match ty {
        RawType::Opaque { name, .. } => {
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
        let after = if clean[abs..].starts_with("#[export(blocking)]") {
            abs + "#[export(blocking)]".len()
        } else {
            abs + "#[export]".len()
        };
        if cfg_test_on_item(clean, abs) {
            offset = after;
            continue;
        }
        let header = skip_ws_and_attrs(clean, after);
        let parsed = parse_fn(clean, header)
            .map_err(|message| format!("`{}`: {message}", display_at(path, clean, abs)))?;
        let ret = hex_type_known(&parsed.ret, known).map_err(|message| {
            format!(
                "`{}` cannot cross the bridge ({message}); {CAN_CROSS}",
                display_at(path, clean, parsed.name_at)
            )
        })?;
        let mut params = Vec::new();
        for ty in &parsed.params {
            params.push(hex_type_known(ty, known).map_err(|message| {
                format!(
                    "`{}` cannot cross the bridge ({message}); {CAN_CROSS}",
                    display_at(path, clean, parsed.name_at)
                )
            })?);
        }
        let hex_name = native::camel(&parsed.name);
        if hex_syntax::TokenKind::keyword(&hex_name).is_some() {
            return Err(format!(
                "`{}`: `{hex_name}` is a word of Hex's syntax, so Hex cannot call it; \
                 rename the function",
                display_at(path, clean, parsed.name_at)
            ));
        }
        if !hex_name.starts_with(|c: char| c.is_ascii_lowercase() || c == '_') {
            return Err(format!(
                "`{}`: `{hex_name}` cannot be the name of a function in Hex, which starts \
                 with a small letter; rename the function",
                display_at(path, clean, parsed.name_at)
            ));
        }
        let types = parsed.params.iter().map(|ty| format!("{ty};"));
        let types: String = types.collect();
        exports.push(Export {
            described: format!("export fn {}({types})->{}", parsed.name, parsed.ret),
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
        if !clean[abs..].starts_with("#[export(blocking)]") {
            return Err(format!(
                "`{}`: write `#[export]` or `#[export(blocking)]`",
                display_at(path, clean, abs)
            ));
        }
        at = abs + "#[export(blocking)]".len();
    }
    Ok(exports)
}

fn find_plain_export(text: &str, from: usize) -> Option<usize> {
    let rest = &text[from..];
    let blocking = rest.find("#[export(blocking)]").map(|at| from + at);
    // `#[export]` includes the bracket, so it is not a prefix of
    // `#[export(blocking)]`.
    let plain = rest.find("#[export]").map(|at| from + at);
    match (blocking, plain) {
        (Some(blocking), Some(plain)) => Some(blocking.min(plain)),
        (Some(at), None) | (None, Some(at)) => Some(at),
        (None, None) => None,
    }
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
    only_ascii(&text[i..])?;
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
        return Err(format!(
            "`{name}` needs a return type, such as `-> String` or `-> i32`"
        ));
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
        let part = without_attrs(part, "parameter")?;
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

fn hex_type_known(ty: &str, known: &HashMap<String, String>) -> Result<String, String> {
    let ty = ty.trim().trim_end_matches(',').trim();
    if ty == "hex_ffi::Bytes" {
        return Ok("bytes".to_string());
    }
    if ty.starts_with('&') {
        return match reference(ty) {
            Some("str") => Ok("string".to_string()),
            Some("[u8]") => Ok("bytes".to_string()),
            Some(inner) if known.contains_key(inner) => Ok(known[inner].clone()),
            _ => Err(format!("`{ty}`")),
        };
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
        "i8" | "i16" | "i32" | "i64" | "i128" | "u8" | "u16" | "u32" | "u64" | "u128" | "f32"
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

/// What `ty` lends, when it is a reference that is not `&mut`.
fn reference(ty: &str) -> Option<&str> {
    let rest = ty.strip_prefix('&')?.trim_start();
    let rest = if let Some(rest) = rest.strip_prefix('\'') {
        rest.trim_start_matches(|c: char| c == '_' || c.is_ascii_alphanumeric())
            .trim_start()
    } else {
        rest
    };
    (!word_at(rest, 0, "mut")).then_some(rest)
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

/// The tables of a `Cargo.toml` that name what the crate itself is built
/// with, in the order cargo has them: `[dependencies]`, and that of each
/// `[target.'cfg(unix)']`. None for a file that cargo cannot read either.
fn dependencies(text: &str) -> Vec<toml::Table> {
    let Ok(mut manifest) = cargo_toml(text) else {
        return Vec::new();
    };
    let mut tables = vec![manifest.remove("dependencies")];
    if let Some(toml::Value::Table(targets)) = manifest.remove("target") {
        tables.extend(targets.into_iter().map(|(_, mut target)| {
            let target = target.as_table_mut()?;
            target.remove("dependencies")
        }));
    }
    let tables = tables.into_iter().flatten();
    (tables.filter_map(|table| match table {
        toml::Value::Table(table) => Some(table),
        _ => None,
    }))
    .collect()
}

fn cargo_toml(text: &str) -> Result<toml::Table, toml::de::Error> {
    // An editor may have put a mark of the byte order at the start.
    text.trim_start_matches('\u{feff}').parse()
}

/// Whether the code finds `hex-ffi` by this name for it, which it has as
/// `hex_ffi` either way.
fn is_hex_ffi(name: &str) -> bool {
    name.replace('-', "_") == "hex_ffi"
}

fn names_hex_ffi_by_version(text: &str) -> bool {
    let all = dependencies(text).into_iter().flatten();
    let named: Vec<_> = all.filter(|(name, _)| is_hex_ffi(name)).collect();
    !named.is_empty() && !named.iter().any(|(_, dep)| dep.get("path").is_some())
}

/// The other name that the crate of `manifest` gives `hex-ffi`, as in
/// `ffi = { package = "hex-ffi", version = "0.0.1" }`, if it does.
fn renamed_hex_ffi(text: &str) -> Option<String> {
    let all = dependencies(text).into_iter().flatten();
    let is_it = |dep: &toml::Value| dep.get("package").and_then(|p| p.as_str()) == Some("hex-ffi");
    let mut named = all.filter(|(name, dep)| !is_hex_ffi(name) && is_it(dep));
    named.next().map(|(name, _)| name)
}

/// What the `[patch]` of the `Cargo.toml` in `root` puts in the place of a
/// crate, each with the folder that it is in.
fn patched(root: &Path) -> Vec<(String, PathBuf)> {
    let text = std::fs::read_to_string(root.join("Cargo.toml")).unwrap_or_default();
    let manifest = cargo_toml(&text).unwrap_or_default();
    let registries = manifest.get("patch").and_then(|patch| patch.as_table());
    (registries.into_iter().flatten())
        .filter_map(|(_, crates)| crates.as_table())
        .flatten()
        .filter_map(|(name, by)| Some((name.clone(), root.join(by.get("path")?.as_str()?))))
        .collect()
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

/// How often a crate is built again because another build's library was in the
/// place of its own.
const AGAIN: usize = 20;

/// Builds the crate `found` as a static library for `target`; with `locked`,
/// only with the versions in its `Cargo.lock`.
///
/// Two packages whose crates have one name, as two checkouts of a project, may
/// have one `CARGO_TARGET_DIR`, and a crate may be saved while it is built and
/// built again beside it. Then cargo puts two libraries at one path, one after
/// the other, and the linker finds in each what it asks for. So the library
/// says what it was built of ([`hex_ffi_macros`' `read::mark`]), and one that
/// says something else is not taken: cargo, which has both, puts the right
/// one there again.
///
/// [`hex_ffi_macros`' `read::mark`]: ../../hex-ffi-macros/src/read.rs
fn cargo_staticlib(
    found: &NativeCrate,
    release: bool,
    target: Target,
    locked: bool,
) -> Result<Library, String> {
    let mark = format!("hex_read_{:0>16}", digest(&found.read));
    let shown = found.dir.display();
    for _ in 0..AGAIN {
        let path = run_cargo(&found.manifest, &found.read, release, target, locked)?;
        let library = match Library::open(path.clone(), found) {
            Ok(library) => library,
            // Another build is about to put its own there.
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(unread(&path, &e)),
        };
        let has = |name: &str| library.has(name).map_err(|e| unread(&library.path, &e));
        if !found.exports || has(&mark)? {
            return Ok(library);
        }
        if !has("hex_read_")? {
            return Err(format!(
                "the native crate `{shown}` was built, but has none of the functions that Hex \
                 calls in it: it uses a `hex-ffi` of another version than this `hex`, or a \
                 `#[cfg]` leaves them out. Name `hex-ffi` by its version in `Cargo.toml`, and \
                 `hex build` gives the crate its own"
            ));
        }
    }
    Err(format!(
        "another build puts its library in the place of that of `{shown}` again and again; give \
         each a `CARGO_TARGET_DIR` of its own, or its crate another `name`"
    ))
}

/// Has cargo build the crate of `manifest`, and gives the path of its static
/// library.
fn run_cargo(
    manifest: &Path,
    read: &str,
    release: bool,
    target: Target,
    locked: bool,
) -> Result<PathBuf, String> {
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
        .arg("--color=never")
        .env("HEX_NATIVE_READ", read)
        // A panic in the crate is a panic of the task that called it, also
        // when the crate's own profile has `panic = "abort"`, as one for a
        // small program does.
        .env("CARGO_PROFILE_DEV_PANIC", "unwind")
        .env("CARGO_PROFILE_RELEASE_PANIC", "unwind");
    let renamed = std::fs::read_to_string(manifest).ok();
    if let Some(name) = renamed.as_deref().and_then(renamed_hex_ffi) {
        return Err(format!(
            "`{}` gives `hex-ffi` the name `{name}`; call it `hex-ffi`, as in `hex-ffi = \
             \"0.0.1\"`: the code that `#[export]` writes goes by that name",
            manifest.display()
        ));
    }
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
        // What a `build.rs` says, such as an error of C, only cargo tells.
        let only_cargo = rendered.is_empty() || stderr.contains("failed to run custom build");
        let detail = match only_cargo {
            true => rendered + &stderr,
            false => rendered,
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
    staticlib_path(&stdout).ok_or_else(|| {
        format!(
            "cargo built `{}` but did not report a static library",
            manifest.display()
        )
    })
}

/// The errors of the compiler in what cargo reported, and what it warned of
/// beside them; nothing when there is no error.
fn rendered_errors(stdout: &str) -> String {
    let mut out = String::new();
    let mut failed = false;
    for line in stdout.lines() {
        let Ok(said) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        if let Some(text) = said["message"]["rendered"].as_str() {
            failed |= (said["message"]["level"].as_str()).is_some_and(|l| l.starts_with("error"));
            out.push_str(text);
        }
    }
    if failed {
        out
    } else {
        String::new()
    }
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
            // Rust's comments hold each other.
            let mut depth = 1;
            while let Some(n) = chars.next() {
                let ends = n == '*' && chars.peek() == Some(&'/');
                if ends || (n == '/' && chars.peek() == Some(&'*')) {
                    chars.next();
                    out.push_str("  ");
                    depth = if ends { depth - 1 } else { depth + 1 };
                    if depth == 0 {
                        break;
                    }
                    continue;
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

/// Whether an `r` after `out` starts a raw string or a raw name: it is no
/// part of a name, but may follow the `b` or `c` of `br"..."` and `cr"..."`.
fn starts_raw(out: &str, next: Option<char>) -> bool {
    let part = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let mut before = out.chars().rev();
    let last = before.next();
    let ident = match last {
        Some('b' | 'c') => before.next().is_some_and(part),
        last => last.is_some_and(part),
    };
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
    // It ends at a quote with as many `#` behind it, and holds others.
    let mut seen = None;
    for c in chars.by_ref() {
        seen = match (c, seen) {
            ('"', _) => Some(0),
            ('#', Some(n)) => Some(n + 1),
            _ => None,
        };
        out.push(if c == '\n' { '\n' } else { ' ' });
        if seen == Some(hashes) {
            return;
        }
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
    Err(format!("a `{left}` is missing its closing `{right}`"))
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

/// Refuses a name with letters that a name of Hex cannot have.
fn only_ascii(text: &str) -> Result<(), String> {
    let text = text.trim_start();
    let end = text.find(|c: char| !c.is_alphanumeric() && c != '_');
    let name = &text[..end.unwrap_or(text.len())];
    match name.is_ascii() {
        true => Ok(()),
        false => Err(format!(
            "`{name}` has letters that a name in Hex cannot have; use `a` to `z`, `A` to `Z`, \
             digits and `_`"
        )),
    }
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
            '<' | '(' | '[' => depth += 1,
            '>' | ')' | ']' => depth = (depth - 1).max(0),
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
            '<' | '(' | '{' | '[' => depth += 1,
            '>' | ')' | '}' | ']' => depth = (depth - 1).max(0),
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
            '<' | '(' | '{' | '[' => depth += 1,
            '>' | ')' | '}' | ']' => depth = (depth - 1).max(0),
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
    fn a_type_that_holds_itself_is_named() {
        let said = |text: &str| {
            let types = parse_types(Path::new("lib.rs"), text).unwrap();
            resolve_types(&types).err().unwrap_or_default()
        };
        assert!(said(
            "#[record] pub struct A { pub b: Vec<B> } #[variant] pub enum B { Leaf(i64) }"
        )
        .is_empty());
        let tree = said("#[variant] pub enum Tree { Leaf(i64), Node(Vec<Tree>) }");
        assert!(tree.starts_with("`Tree` holds itself, and"), "{tree}");
        let through = said(
            "#[record] pub struct Root { pub a: A } #[record] pub struct A { pub b: Vec<B> } \
             #[record] pub struct B { pub c: Option<C> } #[variant] pub enum C { Of(A), None }",
        );
        assert!(
            through.starts_with("`A` holds itself, through `B` and `C`, and"),
            "{through}"
        );
    }

    #[test]
    fn another_name_for_hex_ffi_is_found() {
        let named = |text: &str| renamed_hex_ffi(text);
        for text in [
            "[dependencies]\nffi = { package = \"hex-ffi\", version = \"0.0.1\" }",
            "[dependencies]\nffi={version=\"0.0.1\",package=\"hex-ffi\"}",
            "[dependencies.ffi]\nversion = \"0.0.1\"\npackage = \"hex-ffi\"",
            "[dependencies] # ours\nffi.package = \"hex-ffi\" # the bridge",
        ] {
            assert_eq!(named(text).as_deref(), Some("ffi"), "{text}");
        }
        for text in [
            "[dependencies]\nhex-ffi = \"0.0.1\"\nffi = \"1\"",
            "[dependencies]\nhex-ffi = { package = \"hex-ffi\", path = \"x\" }",
            "[dependencies.hex-ffi]\npackage = \"hex-ffi\"",
            "[dependencies]\nhex_ffi = { package = \"hex-ffi\", version = \"0.0.1\" }",
            "[package.metadata.tool]\npackage = \"hex-ffi\"",
            // Attack round 35 (D491).
            "[dependencies]\n# ffi = { package = \"hex-ffi\" }\nhex-ffi = \"0.0.1\"",
            "[dependencies]\nx = \"1\" # as { package = \"hex-ffi\" }",
        ] {
            assert_eq!(named(text), None, "{text}");
        }
    }

    #[test]
    fn hex_ffi_by_version_is_found() {
        for (text, by_version) in [
            ("[dependencies]\nhex-ffi = \"0.0.1\"", true),
            (
                "[dependencies]\nhex-ffi = \"0.0.1\" # not by its path",
                true,
            ),
            ("[dependencies] # all\nhex-ffi.version = \"0.0.1\"", true),
            (
                "[dependencies]\nhex_ffi = { package = \"hex-ffi\", version = \"0.0.1\" }",
                true,
            ),
            (
                "[dependencies]\nhex_ffi = { package = \"hex-ffi\", path = \"../x\" }",
                false,
            ),
            ("[dependencies]\nhex-ffi.workspace = true", true),
            ("[dependencies]\nhex-ffi = { workspace = true }", true),
            ("[dependencies.hex-ffi]\nversion = \"0.0.1\"", true),
            ("[dependencies]\nhex-ffi = { path = \"x\" }", false),
            ("[dependencies]\nhex-ffi.path = \"x\"", false),
            ("[dependencies.hex-ffi]\npath = \"x\"", false),
            ("[dependencies]\n# hex-ffi = \"0.0.1\"", false),
            // Attack round 36 (D493).
            ("[dependencies]\n\"hex-ffi\" = '0.0.1'", true),
            ("[dependencies.\"hex-ffi\"]\nversion = \"0.0.1\"", true),
            ("[ dependencies ]\nhex-ffi = \"0.0.1\"", true),
            ("dependencies.hex-ffi = \"0.0.1\"\n[package]", true),
            ("dependencies = { hex-ffi = \"0.0.1\" }", true),
            (
                "[target.'cfg(unix)'.dependencies]\nhex-ffi = \"0.0.1\"",
                true,
            ),
            (
                "[target.\"cfg(unix)\".dependencies.hex-ffi]\nversion = \"0.0.1\"",
                true,
            ),
            ("\u{feff}[dependencies]\nhex-ffi = \"0.0.1\"", true),
            (
                "[package]\ndescription = \"\"\"\n[dependencies]\nffi = { package = \"hex-ffi\" }\n\
                 \"\"\"\n[dependencies]\nhex-ffi = \"0.0.1\"",
                true,
            ),
            ("[build-dependencies]\nhex-ffi = \"0.0.1\"", false),
        ] {
            assert_eq!(names_hex_ffi_by_version(text), by_version, "{text}");
        }
    }

    #[test]
    fn what_failed_is_told_and_not_only_what_was_warned_of() {
        let message = |level: &str, text: &str| {
            format!("{{\"message\":{{\"level\":\"{level}\",\"rendered\":\"{text}\\n\"}}}}\n")
        };
        let warned = message("warning", "unused");
        assert_eq!(rendered_errors(&warned), "");
        assert_eq!(
            rendered_errors(&format!(
                "{warned}1\n\"message\"\n{}",
                message("error", "no")
            )),
            "unused\nno\n"
        );
    }

    #[test]
    fn a_program_read_with_other_bindings_is_not_linked() {
        let path = std::env::temp_dir().join(format!("hex-as-read-{}", std::process::id()));
        std::fs::write(&path, "").unwrap();
        let text = |fields: &str| format!("{MARKER} my_crate\npub type user = {{ {fields} }}\n");
        let library = Library {
            file: File::open(&path).unwrap(),
            path: path.clone(),
            symbol: "my_crate".to_string(),
            bindings: text("id: i64, name: string"),
        };
        std::fs::remove_file(&path).unwrap();
        let read = |fields: &str| {
            let own = SourceFile::new("src/main.hex", "let a = 1\n");
            let bindings = SourceFile::new("src/native.hex", text(fields));
            as_read(
                std::slice::from_ref(&library),
                [&own, &bindings].into_iter(),
            )
        };
        assert_eq!(read("id: i64, name: string"), Ok(()));
        assert_eq!(
            read("name: string, id: i64").unwrap_err(),
            "the native crate of `src/native.hex` changed while the program was built; build it \
             again"
        );
    }

    #[test]
    fn a_name_in_a_library_is_found_wherever_it_is() {
        let path = std::env::temp_dir().join(format!("hex-library-{}", std::process::id()));
        let name = "hex_read_0123456789abcdef";
        for at in [0, 7, (1 << 20) - 9, 1 << 20, (2 << 20) + 3] {
            let mut bytes = vec![b'h'; at];
            bytes.extend(name.bytes());
            std::fs::write(&path, &bytes).unwrap();
            let library = Library {
                file: File::open(&path).unwrap(),
                path: path.clone(),
                symbol: "native".to_string(),
                bindings: String::new(),
            };
            assert!(library.has(name).unwrap(), "{at}");
            assert!(!library.has("hex_read_1").unwrap(), "{at}");
            assert_eq!(library.bytes().unwrap(), bytes);
        }
        std::fs::remove_file(&path).unwrap();
    }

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
        assert!(hex_type("bool").is_err());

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

    /// The bindings of a crate whose `src/lib.rs` is `text`, or what is
    /// wrong with it.
    fn scan(text: &str) -> Result<String, String> {
        let clean = strip_noise(text);
        assert_eq!(clean.lines().count(), text.lines().count(), "{clean}");
        let path = Path::new("lib.rs");
        let known = resolve_types(&parse_types(path, &clean)?)?;
        let exports = scan_exports(path, &clean, &known.names)?;
        Ok(bindings(
            "native",
            &Scanned {
                types: known.lines,
                exports,
                read: Vec::new(),
            },
        ))
    }

    #[test]
    fn strings_and_comments_hold_no_exports() {
        let found = scan(
            r###"
/* an older one /* with a note */
#[export]
pub fn old(x: i32) -> i32 { x }
*/
const WORDS: &str = r"[a-z]+\";
const BYTES: &[u8] = br"\";
const COLOR: &str = r##"the color "#fff" #[export] pub fn no(a: i64) -> i64 "##;
#[export]
pub fn words() -> String { WORDS.to_string() }
"###,
        );
        let found = found.unwrap();
        assert!(found.contains("pub let words: () => string\n"), "{found}");
        assert!(!found.contains("old") && !found.contains("no:"), "{found}");
    }

    #[test]
    fn attributes_of_fields_and_cases_are_passed_over() {
        let found = scan(
            r#"
#[variant]
#[derive(Default)]
pub enum State { #[default] Idle, #[allow(unused)] Busy(#[allow(unused)] i32) }
#[record]
pub struct User { pub name: String, #[allow(dead_code)] #[doc = "years"] pub age: u32 }
"#,
        )
        .unwrap();
        assert!(found.contains("  | Idle\n  | Busy(i32)\n"), "{found}");
        assert!(found.contains("{ name: string, age: u32 }"), "{found}");
        // Hex would see a field that the crate may not have.
        let gone = "#[record]\npub struct User { pub id: i64, #[cfg(unix)] pub uid: i64 }\n";
        let error = scan(gone).unwrap_err();
        assert!(error.contains("`#[cfg(...)]` on a field"), "{error}");
    }

    #[test]
    fn a_name_outside_ascii_is_refused_as_such() {
        // Attack round 40: "`gr` needs a parameter list".
        for (text, name) in [
            ("#[export]\npub fn größe() -> i64 { 1 }", "größe"),
            ("#[record]\npub struct Über { pub a: i64 }", "Über"),
            ("#[record]\npub struct A { pub größe: i64 }", "größe"),
            ("#[variant]\npub enum Ä { A }", "Ä"),
            ("#[variant]\npub enum A { Größe(i64) }", "Größe"),
        ] {
            let error = scan(text).unwrap_err();
            assert!(
                error.contains(&format!(
                    "`{name}` has letters that a name in Hex cannot have"
                )),
                "{error}"
            );
        }
    }

    #[test]
    fn a_field_that_hex_does_not_see_has_any_name() {
        // Attack round 41.
        let fields = "länge: i64, pub(crate) to: Vec<(u8, u8)>, pub Groß: String";
        let of = |mark: &str| scan(&format!("#[{mark}]\npub struct Halter {{ {fields} }}"));
        assert!(of("opaque").unwrap().contains("pub opaque type halter"));
        assert!(of("record").unwrap_err().contains("`länge` has letters"));
    }

    #[test]
    fn a_name_with_mut_in_it_is_no_mut() {
        let of = |ty: &str| {
            scan(&format!(
                "#[opaque]\npub struct Permutation {{ of: Vec<u8> }}\n\
                 #[export]\npub fn size(of: {ty}) -> i64 {{ 0 }}"
            ))
        };
        for ty in ["&Permutation", "&'a Permutation", "& Permutation"] {
            let found = of(ty).unwrap();
            assert!(
                found.contains("pub let size: permutation => i64"),
                "{found}"
            );
        }
        for ty in ["&mut Permutation", "&'a mut Permutation", "&mut str"] {
            assert!(of(ty).unwrap_err().contains("cannot cross the bridge"));
        }
    }

    #[test]
    fn an_export_starts_with_a_small_letter() {
        let error = scan("#[export]\npub fn Mixed_case() -> i64 { 0 }").unwrap_err();
        assert!(
            error.contains("`lib.rs:2`: `MixedCase` cannot be the name of a function in Hex"),
            "{error}"
        );
    }

    #[test]
    fn a_type_does_not_take_the_name_of_a_built_in_one() {
        // `f64` was then the crate's own type, and read as an object.
        for (text, says) in [
            (
                "#[opaque]\npub struct Float { digits: String }",
                "`lib.rs:1`: `Float` becomes `float`, a type that Hex has already",
            ),
            (
                "\n#[record]\npub struct Int { value: i64 }",
                "`lib.rs:2`: `Int` becomes `int`, a type that Hex has already",
            ),
            (
                "#[record]\npub struct Type { id: i64 }",
                "`Type` becomes `type`, a word of Hex's syntax",
            ),
            (
                "#[record]\npub struct Candle { pub open: f64 }",
                "`open` is a word of Hex's syntax, so Hex cannot name it; rename the field",
            ),
            (
                "#[record]\npub struct Dot { x: i64 }\n#[record]\npub struct dot { x: i64 }",
                "`Dot` and `dot` both become `dot`",
            ),
        ] {
            let error = scan(text).unwrap_err();
            assert!(error.contains(says), "{error}");
        }
    }
}
