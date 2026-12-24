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
//!
//! `[native]` crates built for another target compile their C code with
//! `zig cc` too, through a wrapper this writes ([`cargo_for`]).

use std::path::{Path, PathBuf};
use std::process::Command;

use hex_codegen::target::{Arch, Os, Target};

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
            "cannot find the runtime for `{name}` at `{}`; it comes with `hex` in \
             `runtimes/{name}/`, or set HEX_RUNTIME_DIR to the directory that holds \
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
}

fn linker(target: Target, host: Target) -> Linker {
    match (target.native, target.os, host.os) {
        (true, _, _) => Linker::Host,
        (false, Os::Linux, _) => Linker::ZigLinux,
        (false, Os::Macos, Os::Macos) => Linker::AppleArch,
        (false, Os::Macos, Os::Linux) => Linker::ZigMacos,
    }
}

/// Whether what links for `target` is there, so a build stops before it
/// compiles anything.
pub(crate) fn check_linker(target: Target) -> Result<(), String> {
    match linker(target, Target::host()) {
        Linker::Host | Linker::AppleArch => Ok(()),
        Linker::ZigLinux => zig(target).map(|_| ()),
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
pub(crate) fn link(
    target: Target,
    objects: &[PathBuf],
    runtime: &Path,
    natives: &[PathBuf],
    output: &Path,
) -> Result<(), String> {
    let kind = linker(target, Target::host());
    let mut cc = match kind {
        Linker::Host | Linker::AppleArch => Command::new("cc"),
        Linker::ZigLinux | Linker::ZigMacos => {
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
    for native in natives {
        cc.arg(native);
    }
    cc.arg(runtime).arg("-o").arg(output);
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
    };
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
        // What the Rust standard library in the runtime needs.
        (Os::Linux, false) => {
            cc.args(["-lpthread", "-ldl", "-lm", "-lrt", "-lutil"]);
        }
    }
    let tool = match kind {
        Linker::Host | Linker::AppleArch => "cc",
        Linker::ZigLinux | Linker::ZigMacos => "zig cc",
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

/// The C compiler that cc-rs calls for another target: `zig cc` without
/// the `--target` cc-rs adds, which zig does not read (as
/// `scripts/zig-cc`).
const ZIG_CC: &str = include_str!("../../../scripts/zig-cc");

/// `zig ar`, the archiver that goes with it: the host's `ar` on macOS
/// writes archives that leave the target's objects out.
const ZIG_AR: &str = include_str!("../../../scripts/zig-ar");

/// Sets up `cargo` to build a `[native]` crate for `target`: `--target`,
/// and `zig cc` as the C compiler of a Linux target (D127). `dir` is where
/// the wrapper script is written.
pub(crate) fn cargo_for(cmd: &mut Command, target: Target, dir: &Path) -> Result<(), String> {
    if target.native {
        return Ok(());
    }
    cmd.arg("--target").arg(target.rust_triple());
    if target.os != Os::Linux && Target::host().os == Os::Macos {
        return Ok(());
    }
    zig(target)?;
    std::fs::create_dir_all(dir).map_err(|e| crate::cli::io_text(&e))?;
    let key = target.rust_triple().replace('-', "_");
    for (name, text, var) in [("zig-cc", ZIG_CC, "CC"), ("zig-ar", ZIG_AR, "AR")] {
        let wrapper = dir.join(name);
        std::fs::write(&wrapper, text).map_err(|e| crate::cli::io_text(&e))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o755));
        }
        cmd.env(format!("{var}_{key}"), &wrapper);
    }
    cmd.env("HEX_ZIG_TARGET", target.zig_triple());
    Ok(())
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
