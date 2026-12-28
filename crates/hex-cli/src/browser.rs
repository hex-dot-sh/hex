//! A program for the browser, `hex build --release --target wasm32-browser`
//! (D390, D394): `<name>.wasm`, linked by `zig wasm-ld` or the `rust-lld`
//! of an installed Rust, and `<name>.js`, the module that starts it. The
//! JavaScript that a package brings (WA9) goes beside them, as
//! `<name>.<package>.js`.
//!
//! [`Programs`] are those that `[browser]` of a package names, which are
//! built with it (D396).

use std::path::{Path, PathBuf};
use std::process::Command;

use hex_codegen::target::Target;
use hex_syntax::Diagnostic;

use hex_types::loader::Mounts;
use hex_types::manifest::{self, ManifestFile, Workspace};
use hex_types::suggest::closest;

use crate::cli::{self, io_text, FAILED};
use crate::native::{self, Native};
use crate::script;

/// The module that starts a program; `@PROGRAM@` is its file, and
/// [`PACKAGES`] the modules of its packages.
const MODULE: &str = include_str!("browser.js");

/// The line of the module that names the modules of packages.
const PACKAGES: &str = "const packages = {};\n";

/// How the module starts, which tells it from a file that someone wrote.
const MARK: &str = "// Written by `hex build";

/// How the module of a package starts in its copy, which has no comments and
/// few spaces (D413). On the first line of the original, so that a browser
/// shows the numbers of its lines.
const COPIED: &str = "/* Copied by `hex build";

/// The module beside the program `wasm`.
fn module_path(wasm: &Path) -> PathBuf {
    wasm.with_extension("js")
}

/// The modules of the packages of the program `wasm`: the package, its own
/// file, and the copy.
fn scripts<'a>(
    wasm: &'a Path,
    natives: &'a [Native],
) -> impl Iterator<Item = (&'a str, &'a Path, PathBuf)> {
    (natives.iter().filter_map(|native| native.script.as_ref())).map(|script| {
        let copy = wasm.with_extension(format!("{}.js", script.package));
        (&*script.package, &*script.path, copy)
    })
}

/// Whether the files of the program can be written: a page may well have
/// its own `app.js` beside `app.hex`, which is not to be lost.
pub(crate) fn check_output(wasm: &Path, natives: &[Native]) -> Result<(), String> {
    let mut modules = vec![(
        module_path(wasm),
        MARK,
        "the module that starts the program".to_string(),
    )];
    for (package, _, copy) in scripts(wasm, natives) {
        modules.push((
            copy,
            COPIED,
            format!("the module of the package `{package}`"),
        ));
    }
    let all = std::iter::once(wasm).chain(modules.iter().map(|(path, ..)| path.as_path()));
    if let Some(path) = all.into_iter().find(|path| path.is_dir()) {
        return Err(format!(
            "cannot write `{}`: a directory has that name; rename it",
            path.display()
        ));
    }
    for (path, mark, what) in modules {
        if std::fs::read(&path).is_ok_and(|text| !text.starts_with(mark.as_bytes())) {
            return Err(format!(
                "cannot write `{}`, {what}: a file that `hex build` did not write has that \
                 name; rename that file",
                path.display()
            ));
        }
    }
    Ok(())
}

/// Writes the module that starts the program `wasm`, and those of its
/// packages.
pub(crate) fn write_modules(wasm: &Path, natives: &[Native]) -> Result<(), String> {
    let name = |path: &Path| url(&path.file_name().unwrap_or_default().to_string_lossy());
    let write = |path: &Path, text: String| {
        std::fs::write(path, text)
            .map_err(|e| format!("cannot write `{}`: {}", path.display(), io_text(&e)))
    };
    let (mut imports, mut packages) = (String::new(), Vec::new());
    for (i, (package, path, copy)) in scripts(wasm, natives).enumerate() {
        let text = std::fs::read_to_string(path).map_err(|e| {
            format!(
                "cannot read `{}`, the `js` of the package `{package}`: {}",
                path.display(),
                io_text(&e)
            )
        })?;
        let mark = format!("{COPIED}` from the package `{package}`. */ ");
        write(&copy, mark + &script::smaller(&text))?;
        imports.push_str(&format!("import package{i} from \"./{}\";\n", name(&copy)));
        packages.push(format!("\"{package}\": package{i}"));
    }
    let mut module = MODULE.replace("@PROGRAM@", &name(wasm));
    if !packages.is_empty() {
        let line = format!("const packages = {{ {} }};\n", packages.join(", "));
        module = module.replace(PACKAGES, &(imports + &line));
    }
    // Its first lines say what wrote it, and stay.
    let (head, code) = module.split_once("\n\n").expect("a head and the code");
    write(
        &module_path(wasm),
        format!("{head}\n\n{}", script::smaller(code)),
    )
}

/// `name` as a part of a URL, in a JavaScript string.
fn url(name: &str) -> String {
    let mut out = String::new();
    for byte in name.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// What links WebAssembly: `zig`, as for the other targets (D127), or else
/// the linker of an installed Rust, which a package with a `[native]` crate
/// needs anyway.
pub(crate) fn linker() -> Result<Command, String> {
    if let Some(zig) = crate::native::in_path("zig") {
        let mut command = Command::new(zig);
        command.arg("wasm-ld");
        return Ok(command);
    }
    if let Some(lld) = rust_lld() {
        let mut command = Command::new(lld);
        command.args(["-flavor", "wasm"]);
        return Ok(command);
    }
    Err(format!(
        "building for `{}` links with `zig wasm-ld`, and `zig` is not installed; \
         install it from https://ziglang.org/download/ (on macOS, \
         `brew install zig`), or install Rust from https://rustup.rs, whose \
         linker works too",
        Target::browser().name()
    ))
}

fn rust_lld() -> Option<PathBuf> {
    let rustc = crate::native::in_path("rustc")?;
    let output = (Command::new(rustc).args(["--print", "target-libdir"]))
        .output()
        .ok()?;
    // `lib/rustlib/<host>/lib`, beside `bin`.
    let libs = PathBuf::from(String::from_utf8(output.stdout).ok()?.trim());
    let lld = libs.parent()?.join("bin/rust-lld");
    lld.is_file().then_some(lld)
}

/// Links `objects` with the runtime and the crates of packages into the
/// module `output`.
pub(crate) fn link(
    objects: &[PathBuf],
    runtime: &Path,
    natives: &[Native],
    output: &Path,
) -> Result<(), String> {
    // Built by any Rust, which need not be that of the runtime.
    let crates = (natives.iter().enumerate())
        .map(|(i, native)| crate::link::with_weak_personality(&native.lib, &objects[0], i))
        .collect::<Result<Vec<_>, _>>()?;
    let mut command = linker()?;
    command
        // A warning is a function called with a signature not its own.
        .args(["--no-entry", "--fatal-warnings", "--gc-sections"])
        .args(["--export=hex_start", "--export=hex_finish"])
        // Below the program's data, so that a full stack stops the program
        // rather than overwriting it.
        .args(["--stack-first", "-z", "stack-size=262144"])
        // The debug info of Rust's standard library is most of 1.8 MB.
        .arg("--strip-all")
        // Numbers in as few bytes as they need, not in the five that a
        // linker can write any number into.
        .args(["-O2", "--compress-relocations"])
        // What the packages' JavaScript calls. One that is not there is
        // left out by a `cfg`.
        .args(
            (natives.iter().flat_map(|native| &native.entries))
                .map(|name| format!("--export-if-defined={name}")),
        )
        // The least that a package asks for (D405); 4 GB without one.
        .args(
            (natives.iter().filter_map(|native| native.memory).min())
                .map(|mb| format!("--max-memory={}", u64::from(mb) << 20)),
        )
        .args(objects)
        .args(crates)
        .arg(runtime)
        .arg("-o")
        .arg(output);
    let result = (command.output())
        .map_err(|e| format!("cannot run the linker of WebAssembly: {}", io_text(&e)))?;
    if result.status.success() {
        return Ok(());
    }
    Err(format!(
        "linking for `{}` failed:\n{}",
        Target::browser().name(),
        String::from_utf8_lossy(&result.stderr)
    ))
}

/// What `[browser]` of a package names (D396).
pub(crate) struct Programs {
    /// The root of the workspace, whose compile cache they use.
    root: PathBuf,
    all: Vec<Program>,
}

/// A member of the workspace that is built for the browser.
struct Program {
    name: String,
    /// Its `src/main.hex`.
    main: PathBuf,
    mounts: Mounts,
    /// The folder that its files go to.
    folder: PathBuf,
}

/// The programs that the package in `dir` names in `[browser]`; `None` when
/// it has none. An error is printed.
pub(crate) fn programs(dir: &Path) -> Result<Option<Programs>, u8> {
    let fail = |message: String| {
        eprintln!("hex: {message}");
        FAILED
    };
    let parsed = native::read_manifest(dir).map_err(fail)?;
    let Some(parsed) = parsed.filter(|parsed| !parsed.browser.is_empty()) else {
        return Ok(None);
    };
    let show = |files: &[ManifestFile]| {
        let _ = crate::workspace::show(files);
        FAILED
    };
    let Some(workspace) = manifest::find_workspace(dir).map_err(|files| show(&files))? else {
        return Err(fail(format!(
            "`[browser]` of the package `{}` names members of its workspace, and it is in \
             none\n  = help: add a `hex.toml` in a folder above, with `[workspace]` and \
             `members`, that lists this package and `{}`",
            parsed.name, parsed.browser[0].name
        )));
    };
    let here = dir.canonicalize().unwrap_or_default();
    let mut all = Vec::new();
    for decl in &parsed.browser {
        let found = (workspace.members.iter())
            .find(|member| member.parsed.name == decl.name && member.dir != here);
        let Some(member) = found else {
            return Err(show(&[no_member(&workspace, &here, decl)]));
        };
        // Named from here, as the files of a dependency are in messages.
        let Some(package) = crate::package::load(&dir.join(relative(&here, &member.dir)))? else {
            continue;
        };
        all.push(Program {
            name: package.name,
            main: package.main,
            mounts: package.mounts,
            folder: dir.join(&decl.folder),
        });
    }
    Ok(Some(Programs {
        root: workspace.root,
        all,
    }))
}

/// The error for a line of `[browser]` that names no other member.
fn no_member(workspace: &Workspace, here: &Path, decl: &manifest::BrowserDecl) -> ManifestFile {
    let (mut own, mut others) = (None, Vec::new());
    for member in &workspace.members {
        match member.dir == here {
            true => own = Some(member),
            false => others.push(member.parsed.name.as_str()),
        }
    }
    let own = own.expect("the workspace of `here` lists it");
    let (message, help) = if own.parsed.name == decl.name {
        (
            format!("`{}` is this package itself", decl.name),
            "a program for the browser is a member of its own; name that one".to_string(),
        )
    } else {
        let help = match closest(&decl.name, others.iter().copied()) {
            Some(near) => format!("did you mean `{near}`?"),
            None => "name a member by its `[package].name`, or add its folder to `members` in \
                     the workspace's `hex.toml`"
                .to_string(),
        };
        (format!("the workspace has no member `{}`", decl.name), help)
    };
    ManifestFile {
        file: own.file.clone(),
        diagnostics: vec![Diagnostic::error(message, decl.name_span).with_help(help)],
    }
}

/// The path to `to` from the folder `from`, both whole.
fn relative(from: &Path, to: &Path) -> PathBuf {
    let same = (from.components().zip(to.components()))
        .take_while(|(a, b)| a == b)
        .count();
    let up = from.components().skip(same).map(|_| "..");
    up.map(PathBuf::from)
        .chain(
            to.components()
                .skip(same)
                .map(|part| part.as_os_str().into()),
        )
        .collect()
}

/// The members of `folders` that others among them name in `[browser]`. A
/// `hex.toml` that cannot be read says so when it is built.
pub(crate) fn named_by(folders: &[(String, PathBuf)]) -> Vec<String> {
    (folders.iter())
        .filter_map(|(_, dir)| native::read_manifest(dir).ok()?)
        .flat_map(|parsed| parsed.browser)
        .map(|decl| decl.name)
        .collect()
}

impl Programs {
    /// Builds each and puts its files in its folder. Gives the files that
    /// they read with `Fs.embedText` and `Fs.embedBytes`. With `compress`,
    /// each has a copy in brotli beside it, `<file>.br` (D413), which
    /// `Http.static` sends to a browser that takes it.
    pub(crate) fn build(&self, compress: bool) -> Result<Vec<PathBuf>, u8> {
        // `hex build` has set the shared cache already, `hex dev` has not.
        let own_cache = crate::build::shared_root().is_none();
        if own_cache {
            crate::build::share_cache(self.root.clone());
        }
        let built = self.all.iter().try_fold(Vec::new(), |mut files, program| {
            program.build(compress)?;
            files.extend(crate::embeds::wanted());
            Ok(files)
        });
        if own_cache {
            crate::build::finish_shared();
        }
        built
    }

    /// What `hex dev` watches for them: folders with `.hex` files, folders
    /// of Rust crates, and files of JavaScript.
    pub(crate) fn sources(&self) -> (Vec<PathBuf>, Vec<PathBuf>, Vec<PathBuf>) {
        let (mut roots, mut crates, mut scripts) = (Vec::new(), Vec::new(), Vec::new());
        for program in &self.all {
            let src = program.main.parent().unwrap_or(Path::new("."));
            let package = src.parent().unwrap_or(Path::new("."));
            let deps = &program.mounts.deps;
            roots.push(src.to_path_buf());
            roots.extend(deps.iter().map(|dep| dep.src.clone()));
            crates.extend(native::crate_dirs(package, deps));
            scripts.extend(native::scripts(package, deps));
        }
        (roots, crates, scripts)
    }

    /// Their names, for a message.
    pub(crate) fn names(&self) -> String {
        let names: Vec<_> = (self.all.iter())
            .map(|program| format!("`{}`", program.name))
            .collect();
        names.join(", ")
    }

    /// Whether a build writes the file `path`.
    pub(crate) fn writes(&self, path: &Path) -> bool {
        let folder = |path: &Path| path.canonicalize().ok();
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        self.all.iter().any(|program| {
            let rest = name.strip_prefix(&*program.name);
            rest.is_some_and(|rest| {
                let rest = rest.strip_suffix(".br").unwrap_or(rest);
                rest == ".wasm" || rest.starts_with('.') && rest.ends_with(".js")
            }) && path.parent().and_then(folder) == folder(&program.folder)
        })
    }
}

impl Program {
    fn build(&self, compress: bool) -> Result<(), u8> {
        let fail = |message: String| {
            eprintln!("hex: {message}");
            FAILED
        };
        let temp = cli::TempDir::new("hex-browser").map_err(|e| {
            fail(format!(
                "cannot create a temporary directory: {}",
                io_text(&e)
            ))
        })?;
        crate::build::build_browser(&self.main, temp.path(), &self.name, &self.mounts)?;
        install(temp.path(), &self.folder, compress).map_err(fail)
    }
}

/// Puts the files of the program built in `from` into the folder `to`,
/// which is made when it is not there. A file that is the same already is
/// not touched, and one that someone wrote is kept.
fn install(from: &Path, to: &Path, compress: bool) -> Result<(), String> {
    let cannot = |what: &str, path: &Path, e: std::io::Error| {
        format!("cannot {what} `{}`: {}", path.display(), io_text(&e))
    };
    std::fs::create_dir_all(to).map_err(|e| cannot("make the folder", to, e))?;
    let mut files = Vec::new();
    for entry in std::fs::read_dir(from).map_err(|e| cannot("read", from, e))? {
        let built = entry.map_err(|e| cannot("read", from, e))?.path();
        let text = std::fs::read(&built).map_err(|e| cannot("read", &built, e))?;
        let path = to.join(built.file_name().unwrap_or_default());
        let old = std::fs::read(&path).ok();
        let ours = |old: &[u8]| [MARK, COPIED].iter().any(|m| old.starts_with(m.as_bytes()));
        let module = path.extension().is_some_and(|e| e == "js");
        if module && old.as_deref().is_some_and(|old| !ours(old)) {
            return Err(format!(
                "cannot write `{}`: a file that `hex build` did not write has that name; \
                 rename that file, or name another folder in `[browser]`",
                path.display()
            ));
        }
        let changed = old.as_ref() != Some(&text);
        files.push((path, text, changed));
    }
    let time = |path: &Path| std::fs::metadata(path).and_then(|m| m.modified()).ok();
    // Only once all of them may be written.
    for (path, text, changed) in files {
        if changed {
            std::fs::write(&path, &text).map_err(|e| cannot("write", &path, e))?;
        }
        let mut copy = path.clone().into_os_string();
        copy.push(".br");
        let copy = PathBuf::from(copy);
        // As `Http.static` has it: older than its file, it is of another.
        let fresh = !changed && time(&copy).is_some_and(|copy| Some(copy) >= time(&path));
        if fresh {
            continue;
        }
        if compress {
            let small = brotli(&text).map_err(|e| cannot("compress", &path, e))?;
            std::fs::write(&copy, small).map_err(|e| cannot("write", &copy, e))?;
        } else if copy.exists() {
            std::fs::remove_file(&copy).map_err(|e| cannot("remove", &copy, e))?;
        }
    }
    Ok(())
}

/// `data` in brotli, as small as it gets: a second for a program, once,
/// where a server that does it for each request has only milliseconds.
fn brotli(data: &[u8]) -> std::io::Result<Vec<u8>> {
    let mut out = Vec::new();
    let params = brotli::enc::BrotliEncoderParams {
        quality: 11,
        size_hint: data.len(),
        ..Default::default()
    };
    brotli::BrotliCompress(&mut &*data, &mut out, &params)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_module_names_the_program() {
        assert_eq!(url("app.wasm"), "app.wasm");
        assert_eq!(url("a b#\"é.wasm"), "a%20b%23%22%C3%A9.wasm");
        assert!(MODULE.starts_with(MARK));
        assert_eq!(MODULE.matches("@PROGRAM@").count(), 1);
        assert_eq!(MODULE.matches(PACKAGES).count(), 1);
    }

    #[test]
    fn a_program_has_a_copy_in_brotli() {
        let (from, to) = ("hex-from", "hex-to");
        let from = crate::cli::TempDir::new(from).unwrap();
        let to = crate::cli::TempDir::new(to).unwrap();
        let (built, copy) = (from.path().join("app.wasm"), to.path().join("app.wasm.br"));
        let install = |compress| install(from.path(), to.path(), compress).unwrap();
        let opened = || {
            let mut out = Vec::new();
            let small = std::fs::read(&copy).unwrap();
            brotli::BrotliDecompress(&mut &small[..], &mut out).unwrap();
            out
        };
        std::fs::write(&built, "one ".repeat(500)).unwrap();
        install(true);
        assert_eq!(opened(), "one ".repeat(500).as_bytes());
        assert!(std::fs::metadata(&copy).unwrap().len() < 100);
        // `hex dev` makes none, and leaves none of another program.
        install(false);
        assert!(copy.exists(), "it is of the same program");
        std::fs::write(&built, "two").unwrap();
        install(false);
        assert!(!copy.exists());
        install(true);
        assert_eq!(opened(), b"two");
    }

    #[test]
    fn a_member_is_named_from_here() {
        let from = |from: &str, to: &str| relative(Path::new(from), Path::new(to));
        assert_eq!(from("/a/server", "/a/browser"), Path::new("../browser"));
        assert_eq!(from("/a", "/a/web/app"), Path::new("web/app"));
        assert_eq!(from("/a/b/c", "/a"), Path::new("../.."));
    }

    #[test]
    fn a_file_of_someone_else_is_kept() {
        let dir = crate::cli::TempDir::new("hex-browser").unwrap();
        let wasm = dir.path().join("app.wasm");
        let module = dir.path().join("app.js");
        assert_eq!(check_output(&wasm, &[]), Ok(()));
        write_modules(&wasm, &[]).unwrap();
        assert_eq!(check_output(&wasm, &[]), Ok(()));
        std::fs::write(&module, "let mine = 1;\n").unwrap();
        let why = check_output(&wasm, &[]).unwrap_err();
        assert!(why.contains("app.js`, the module that starts"), "{why}");
        std::fs::remove_file(&module).unwrap();
        std::fs::create_dir(&wasm).unwrap();
        let why = check_output(&wasm, &[]).unwrap_err();
        assert!(why.contains("app.wasm`: a directory"), "{why}");
    }
}
