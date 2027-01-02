//! Linking a program with the runtime, for the host or for another target
//! (T37, T141, D88, D127).
//!
//! - **The host:** `cc`, with `libhex_runtime.a` from `HEX_RUNTIME_LIB` or
//!   next to `hex`.
//! - **Another target:** its runtime is `runtimes/<target>/libhex_runtime.a`
//!   next to `hex`, or under `HEX_RUNTIME_DIR`.
//!   - A macOS target on macOS is linked by `cc -arch`.
//!   - A Linux target, from any host, by `zig cc` with musl, statically.
//!   - A macOS target from Linux by `zig cc` with the macOS SDK that
//!     `SDKROOT` names, which Apple does not let anyone ship.
//!   - Windows, from any host, by `zig cc` with the mingw ABI (D398).
//!
//! `[native]` crates built for another target compile their C code with
//! `zig cc` too, through a wrapper this writes ([`cargo_for`]).

use std::path::{Path, PathBuf};
use std::process::Command;

use hex_codegen::target::{Arch, Os, Target};

use crate::native::Library;

/// The runtime for `target`.
pub(crate) fn runtime_lib(target: Target) -> Result<PathBuf, String> {
    if target.native {
        return host_runtime();
    }
    let name = target.name();
    let dir = match std::env::var_os("HEX_RUNTIME_DIR") {
        Some(dir) => PathBuf::from(dir),
        None => std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(|dir| dir.join("runtimes")))
            .unwrap_or_default(),
    };
    let path = dir.join(name).join("libhex_runtime.a");
    if path.is_file() {
        Ok(path)
    } else {
        Err(format!(
            "cannot find the runtime for `{name}` at `{}`; a release of `hex` comes with \
             the one for `x86_64-windows`, and `scripts/runtimes.sh` in the source of Hex builds \
             the others: set HEX_RUNTIME_DIR to the directory that holds \
             `{name}/libhex_runtime.a`",
            path.display()
        ))
    }
}

/// `libhex_runtime.a` for the host: from `HEX_RUNTIME_LIB`, or next to
/// `hex`.
fn host_runtime() -> Result<PathBuf, String> {
    if let Some(path) = std::env::var_os("HEX_RUNTIME_LIB") {
        let path = PathBuf::from(path);
        return if path.is_file() {
            Ok(path)
        } else {
            Err(format!(
                "HEX_RUNTIME_LIB is `{}`, which is not a file",
                path.display()
            ))
        };
    }
    let beside = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join("libhex_runtime.a")));
    match beside {
        Some(path) if path.is_file() => Ok(path),
        _ => Err(
            "cannot find `libhex_runtime.a`; put it next to the `hex` executable, \
                  or set HEX_RUNTIME_LIB to its path"
                .to_string(),
        ),
    }
}

/// How a program for `target` is linked from this host.
#[derive(Debug, PartialEq, Eq)]
enum Linker {
    /// The host's `cc`, for the host itself.
    Host,
    /// `cc -arch`, for the other macOS processor.
    AppleArch,
    /// `zig cc`, statically with musl.
    ZigLinux,
    /// `zig cc` with the macOS SDK at `SDKROOT`.
    ZigMacos,
    /// `zig cc`, for Windows with the mingw ABI.
    ZigWindows,
}

fn linker(target: Target, host: Target) -> Linker {
    match (target.native, target.os, host.os) {
        (true, _, _) => Linker::Host,
        (false, Os::Linux, _) => Linker::ZigLinux,
        (false, Os::Windows, _) => Linker::ZigWindows,
        (false, Os::Macos, Os::Macos) => Linker::AppleArch,
        (false, Os::Macos, _) => Linker::ZigMacos,
    }
}

/// Whether what links for `target` is there, so a build stops before it
/// compiles anything.
pub(crate) fn check_linker(target: Target) -> Result<(), String> {
    match linker(target, Target::host()) {
        Linker::Host | Linker::AppleArch => Ok(()),
        Linker::ZigLinux | Linker::ZigWindows => zig(target).map(|_| ()),
        Linker::ZigMacos => {
            zig(target)?;
            sdk(target).map(|_| ())
        }
    }
}

/// `zig`, or why it cannot be used.
fn zig(target: Target) -> Result<PathBuf, String> {
    crate::native::in_path("zig").ok_or_else(|| {
        format!(
            "building for `{}` links with `zig cc`, and `zig` is not installed; \
             install it from https://ziglang.org/download/ (on macOS, \
             `brew install zig`)",
            target.name()
        )
    })
}

/// The macOS SDK named by `SDKROOT`, or why there is none.
fn sdk(target: Target) -> Result<PathBuf, String> {
    let help = "point SDKROOT at a MacOSX.sdk copied from a Mac (Xcode's \
                `xcrun --show-sdk-path` shows where it is), or build on macOS";
    match std::env::var_os("SDKROOT") {
        Some(dir) if Path::new(&dir).join("System/Library/Frameworks").is_dir() => {
            Ok(PathBuf::from(dir))
        }
        Some(dir) => Err(format!(
            "SDKROOT is `{}`, which is not a macOS SDK; {help}",
            Path::new(&dir).display()
        )),
        None => Err(format!(
            "building for `{}` on Linux needs Apple's macOS SDK, which `hex` cannot \
             ship; {help}",
            target.name()
        )),
    }
}

/// Links the program's objects with the runtime into `output` for
/// `target`. `natives` are static libraries from `[native]` crates (T108).
/// A `windowed` program for Windows opens no console window (D403).
pub(crate) fn link(
    target: Target,
    windowed: bool,
    objects: &[PathBuf],
    runtime: &Path,
    natives: &[Library],
    output: &Path,
) -> Result<(), String> {
    let kind = linker(target, Target::host());
    let mut cc = match kind {
        Linker::Host | Linker::AppleArch => Command::new("cc"),
        Linker::ZigLinux | Linker::ZigMacos | Linker::ZigWindows => {
            let mut zig = Command::new(zig(target)?);
            zig.args(["cc", "-target", target.zig_triple()]);
            zig
        }
    };
    if kind == Linker::AppleArch {
        let arch = match target.arch {
            Arch::X86_64 => "x86_64",
            Arch::Aarch64 => "arm64",
        };
        cc.args(["-arch", arch, "-mmacosx-version-min=11.0"]);
    }
    if kind == Linker::ZigMacos {
        let sdk = sdk(target)?;
        cc.arg("--sysroot").arg(&sdk);
        cc.arg(format!(
            "-F{}",
            sdk.join("System/Library/Frameworks").display()
        ));
        cc.arg(format!("-L{}", sdk.join("usr/lib").display()));
    }
    cc.args(objects);
    let natives = natives_of(natives, objects, runtime)?;
    cc.args(natives.objects);
    cc.arg(runtime);
    cc.args(natives.imports);
    cc.arg("-o").arg(output);
    // The runtime is one object file (T83): without this, all of it is in
    // every program, `Json.parse` (T97) too.
    match target.os {
        Os::Macos => cc.arg("-Wl,-dead_strip"),
        // Without `--strip-debug` a Linux program carries the debug info of
        // the C library and of Rust's standard library, 6.5 MB of a hello
        // world's 7.6 MB, kept even for code `--gc-sections` drops (D148).
        // Hex writes none of its own. `cc` keeps the symbols, which `hex
        // prof` reads; `zig cc` knows one kind of stripping and drops them
        // too, so a program built with `--target` has no symbol table. On
        // macOS debug info is never copied into the program.
        Os::Linux => cc.args(["-Wl,--gc-sections", "-Wl,--strip-debug"]),
        // Without debug info zig writes no `.pdb` beside the program.
        Os::Windows => cc.args(["-Wl,--gc-sections", "-s"]),
    };
    if windowed && target.os == Os::Windows {
        cc.arg("-Wl,--subsystem,windows");
    }
    match (target.os, target.musl) {
        // `Tls` reads the system's root certificates from the keychain
        // (T122): programs that do not use it do not load the frameworks.
        (Os::Macos, _) => {
            cc.args(["-framework", "Security", "-framework", "CoreFoundation"]);
            cc.arg("-Wl,-dead_strip_dylibs");
        }
        // musl holds what the Rust standard library needs, linked in, but
        // for the unwinder, which zig builds from its own sources.
        (Os::Linux, true) => {
            cc.args(["-static", "-lunwind"]);
        }
        // The libraries of Windows that the runtime calls: the program
        // loads only those it uses. The unwinder is zig's.
        (Os::Windows, _) => {
            cc.arg("-lunwind");
            cc.args(WINDOWS_LIBRARIES.map(|name| format!("-l{name}")));
        }
        // What the Rust standard library in the runtime needs.
        (Os::Linux, false) => {
            cc.args(["-lpthread", "-ldl", "-lm", "-lrt", "-lutil"]);
        }
    }
    let tool = match kind {
        Linker::Host | Linker::AppleArch => "cc",
        Linker::ZigLinux | Linker::ZigMacos | Linker::ZigWindows => "zig cc",
    };
    let result = cc.output().map_err(|e| {
        format!("cannot run `{tool}` to link the program: {e}; install a C compiler")
    })?;
    if result.status.success() {
        Ok(())
    } else {
        Err(format!(
            "linking for `{}` failed:\n{}",
            target.name(),
            String::from_utf8_lossy(&result.stderr)
        ))
    }
}

/// What the Rust standard library, mimalloc and TLS need of Windows; then
/// what a `[native]` crate calls for windows, drawing, sound and input.
const WINDOWS_LIBRARIES: [&str; 32] = [
    "kernel32",
    "ntdll",
    "userenv",
    "ws2_32",
    "dbghelp",
    "api-ms-win-core-synch-l1-2-0",
    "psapi",
    "shell32",
    "user32",
    "advapi32",
    "bcrypt",
    "crypt32",
    "gdi32",
    "opengl32",
    "d3d11",
    "d3d12",
    "d3dcompiler_47",
    "dxgi",
    "dxguid",
    "dwmapi",
    "uxtheme",
    "imm32",
    "winmm",
    "ole32",
    "oleaut32",
    "uuid",
    "shlwapi",
    "comctl32",
    "comdlg32",
    "setupapi",
    "hid",
    "version",
];

/// What a program links of its native crates, written beside its objects.
#[derive(Default)]
struct Natives {
    objects: Vec<PathBuf>,
    /// Libraries of what stands for functions of Windows, which are for
    /// after the runtime: they have no code.
    imports: Vec<PathBuf>,
}

/// The objects that the program in `objects` needs of the libraries
/// `natives`, with names of their own ([`crate::names`]): two crates, or a
/// crate and the runtime, may each have the standard library of the Rust
/// that built them, an allocator, or a C function of one name, and run with
/// their own.
fn natives_of(natives: &[Library], objects: &[PathBuf], runtime: &Path) -> Result<Natives, String> {
    let mut found = Natives::default();
    if natives.is_empty() {
        return Ok(found);
    }
    let failed = |what: &str, path: &Path, e: std::io::Error| {
        format!(
            "cannot {what} `{}`: {}",
            path.display(),
            crate::cli::io_text(&e)
        )
    };
    let read = |path: &Path| std::fs::read(path).map_err(|e| failed("read", path, e));
    let program = (objects.iter())
        .map(|path| read(path))
        .collect::<Result<Vec<_>, _>>()?;
    let called = crate::names::called(&program)?;
    let sqlite = || crate::names::sqlite_functions(&read(runtime)?);
    let mut before: Vec<(&Path, crate::names::Own)> = Vec::new();
    for (i, native) in natives.iter().enumerate() {
        let (path, native) = (native.path(), native.bytes()?);
        let mut own = crate::names::own_objects(&native, &called, i, sqlite)
            .map_err(|e| format!("cannot link `{}`: {e}", path.display()))?;
        for (other, theirs) in &before {
            clash(theirs, &own)
                .map_err(|e| format!("`{}` and `{}` {e}", other.display(), path.display()))?;
        }
        let beside = |name: String, data: Vec<u8>| {
            let path = objects[0].with_file_name(name);
            std::fs::write(&path, data).map_err(|e| failed("write", &path, e))?;
            Ok::<_, String>(path)
        };
        for (n, object) in std::mem::take(&mut own.objects).into_iter().enumerate() {
            (found.objects).push(beside(format!("native{i}-{n}.o"), object)?);
        }
        if let Some(imports) = own.imports.take() {
            (found.imports).push(beside(format!("native{i}-imports.a"), imports)?);
        }
        before.push((path, own));
    }
    if let Some(name) = crate::names::missing(&called, before.iter().map(|(_, own)| own)) {
        return Err(format!(
            "no native crate has the function `{name}`, which the program calls: a `#[cfg]`, as \
             of a feature that is off, leaves it out of its crate; leave it in with a feature \
             that is on by default, or do not call it"
        ));
    }
    Ok(found)
}

/// What two crates cannot both have in one program, as an error.
fn clash(one: &crate::names::Own, other: &crate::names::Own) -> Result<(), String> {
    let both: Vec<&str> = one.shared.intersection(&other.shared).copied().collect();
    if let Some(name) = (both.iter().find(|n| **n == "malloc")).or(both.first()) {
        let without = match *name {
            "malloc" => "it, as without the feature `override` of mimalloc",
            _ => "it",
        };
        return Err(format!(
            "each define `{name}`, of which a program has one; build one of the crates without \
             {without}"
        ));
    }
    let table = one.sections.intersection(&other.sections).next();
    if let Some(table) = table.filter(|_| one.by_name || other.by_name) {
        return Err(format!(
            "each have a section `{table}`, and one of them looks for sections by name while the \
             program runs, as `getsectiondata` does, so it would find what is in both; give one \
             of them another name"
        ));
    }
    Ok(())
}

/// The C compiler that cc-rs calls for another target: `zig cc` without
/// the `--target` cc-rs adds, which zig does not read (as
/// `scripts/zig-cc`).
const ZIG_CC: &str = include_str!("../../../scripts/zig-cc");

/// `zig ar`, the archiver that goes with it: the host's `ar` on macOS
/// writes archives that leave the target's objects out.
const ZIG_AR: &str = include_str!("../../../scripts/zig-ar");

/// The `dlltool` that rustc calls for Windows.
const ZIG_DLLTOOL: &str = include_str!("../../../scripts/zig-dlltool");

/// Sets up `cargo` to build a `[native]` crate for `target`: `--target`,
/// and `zig cc` as the C compiler of a Linux target (D127). `dir` is where
/// the wrapper script is written.
pub(crate) fn cargo_for(cmd: &mut Command, target: Target, dir: &Path) -> Result<(), String> {
    if target.native {
        return Ok(());
    }
    cmd.arg("--target").arg(target.rust_triple());
    if target.os == Os::Macos && Target::host().os == Os::Macos {
        return Ok(());
    }
    zig(target)?;
    std::fs::create_dir_all(dir).map_err(|e| crate::cli::io_text(&e))?;
    let key = target.rust_triple().replace('-', "_");
    for (name, text, var) in [("zig-cc", ZIG_CC, "CC"), ("zig-ar", ZIG_AR, "AR")] {
        let wrapper = script(dir, name, text)?;
        cmd.env(format!("{var}_{key}"), &wrapper);
    }
    if target.os == Os::Windows {
        // rustc makes the import libraries of `raw-dylib` with a `dlltool`.
        // With that `cfg` the crates of Microsoft's API, which draw windows
        // and call Direct3D, use `raw-dylib` too, rather than a library of
        // their own that the program's link would not find.
        let dlltool = script(dir, "zig-dlltool", ZIG_DLLTOOL)?;
        let flags = [
            format!("-Cdlltool={}", dlltool.display()),
            "--cfg=windows_raw_dylib".to_string(),
        ];
        cmd.arg("--config").arg(format!(
            "target.{}.rustflags={flags:?}",
            target.rust_triple()
        ));
    }
    cmd.env("HEX_ZIG_TARGET", target.zig_triple());
    Ok(())
}

/// Writes the program `text` as `name` in `dir`.
fn script(dir: &Path, name: &str, text: &str) -> Result<PathBuf, String> {
    // A build script runs it from the folder of its own crate.
    let path = std::path::absolute(dir)
        .map_err(|e| crate::cli::io_text(&e))?
        .join(name);
    std::fs::write(&path, text).map_err(|e| crate::cli::io_text(&e))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755));
    }
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_target_has_its_linker() {
        let mac = Target {
            native: true,
            ..Target::parse("aarch64-macos").unwrap()
        };
        let linux = Target {
            native: true,
            musl: false,
            ..Target::parse("x86_64-linux").unwrap()
        };
        let cases = [
            ("x86_64-macos", mac, Linker::AppleArch),
            ("x86_64-linux", mac, Linker::ZigLinux),
            ("aarch64-linux", linux, Linker::ZigLinux),
            ("x86_64-linux", linux, Linker::ZigLinux),
            ("aarch64-macos", linux, Linker::ZigMacos),
            ("x86_64-windows", mac, Linker::ZigWindows),
            ("x86_64-windows", linux, Linker::ZigWindows),
        ];
        for (name, host, want) in cases {
            assert_eq!(linker(Target::parse(name).unwrap(), host), want, "{name}");
        }
        assert_eq!(linker(mac, mac), Linker::Host);
    }

    #[test]
    fn a_missing_runtime_says_where_it_looked() {
        let target = Target::parse("x86_64-linux").unwrap();
        // SAFETY: tests that read HEX_RUNTIME_DIR run only here.
        unsafe { std::env::set_var("HEX_RUNTIME_DIR", "/nowhere") };
        let message = runtime_lib(target).unwrap_err();
        unsafe { std::env::remove_var("HEX_RUNTIME_DIR") };
        assert!(
            message.contains("/nowhere/x86_64-linux/libhex_runtime.a"),
            "{message}"
        );
        assert!(message.contains("HEX_RUNTIME_DIR"), "{message}");
    }
}
