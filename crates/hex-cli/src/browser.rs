//! A program for the browser, `hex build --release --target wasm32-browser`
//! (D390, D394): `<name>.wasm`, linked by `zig wasm-ld` or the `rust-lld`
//! of an installed Rust, and `<name>.js`, the module that starts it. The
//! JavaScript that a package brings (WA9) goes beside them, as
//! `<name>.<package>.js`.

use std::path::{Path, PathBuf};
use std::process::Command;

use hex_codegen::target::Target;

use crate::cli::io_text;
use crate::native::Native;

/// The module that starts a program; `@PROGRAM@` is its file, and
/// [`PACKAGES`] the modules of its packages.
const MODULE: &str = include_str!("browser.js");

/// The line of the module that names the modules of packages.
const PACKAGES: &str = "const packages = {};\n";

/// How the module starts, which tells it from a file that someone wrote.
const MARK: &str = "// Written by `hex build";

/// How the module of a package starts in its copy. On the first line of the
/// original, so that a browser shows the numbers of its lines.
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
        write(&copy, mark + &text)?;
        imports.push_str(&format!("import package{i} from \"./{}\";\n", name(&copy)));
        packages.push(format!("\"{package}\": package{i}"));
    }
    let mut module = MODULE.replace("@PROGRAM@", &name(wasm));
    if !packages.is_empty() {
        let line = format!("const packages = {{ {} }};\n", packages.join(", "));
        module = module.replace(PACKAGES, &(imports + &line));
    }
    write(&module_path(wasm), module)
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
