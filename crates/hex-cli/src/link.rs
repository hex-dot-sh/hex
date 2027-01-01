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
//!   - A program for the browser by [`crate::browser`].
//!   - Windows, from any host, by `zig cc` with the mingw ABI (D398).
//!   - iOS and its simulator, on macOS, by the `clang` of Xcode (D462).
//!   - Android, from any host, by the `clang` of the NDK (D491).
//!
//! `[native]` crates built for another target compile their C code with the
//! same compiler, `zig cc` through wrappers this writes ([`cargo_for`]).

use std::path::{Path, PathBuf};
use std::process::Command;

use hex_codegen::target::{Arch, Os, Target, OLDEST_IOS};
use object::{ReadCache, ReadRef};

use crate::android::Ndk;
use crate::native::Native;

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
    /// `zig wasm-ld` or `rust-lld`, for a page ([`crate::browser`]).
    Browser,
    /// `zig cc`, for Windows with the mingw ABI.
    ZigWindows,
    /// The `clang` of Xcode, with the SDK of iOS or of its simulator.
    Xcode,
    /// The `clang` of Android's NDK.
    Ndk,
}

fn linker(target: Target, host: Target) -> Linker {
    match (target.native, target.os, host.os) {
        (true, _, _) => Linker::Host,
        (false, Os::Browser, _) => Linker::Browser,
        (false, Os::Linux, _) => Linker::ZigLinux,
        (false, Os::Windows, _) => Linker::ZigWindows,
        (false, Os::Macos, Os::Macos) => Linker::AppleArch,
        (false, Os::Macos, _) => Linker::ZigMacos,
        (false, Os::Ios | Os::IosSimulator | Os::IosCatalyst, _) => Linker::Xcode,
        (false, Os::Android, _) => Linker::Ndk,
    }
}

/// What the linker is to make.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Shape {
    Program,
    /// A program that opens no console window on Windows (D403).
    Windowed,
    /// What an app for Android loads, which starts where its Java says
    /// (D491).
    Library,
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
        Linker::Browser => crate::browser::linker().map(|_| ()),
        Linker::Xcode => xcode(target, Target::host()),
        Linker::Ndk => Ndk::find(target).map(|_| ()),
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

/// The name of Apple's SDK for iOS or for its simulator, as `xcrun` takes it.
pub(crate) fn ios_sdk(target: Target) -> &'static str {
    match target.os {
        Os::IosSimulator => "iphonesimulator",
        Os::IosCatalyst => "macosx",
        _ => "iphoneos",
    }
}

/// Why `host` cannot link for iOS, if it cannot: only Xcode has what that
/// needs.
fn xcode(target: Target, host: Target) -> Result<(), String> {
    let name = target.name();
    if host.os != Os::Macos {
        return Err(format!(
            "building for `{name}` needs Apple's SDK for iOS, which is only in Xcode; \
             build it on a Mac"
        ));
    }
    let mut xcrun = Command::new("xcrun");
    xcrun.args(["--sdk", ios_sdk(target), "--show-sdk-path"]);
    match xcrun.output() {
        Ok(output) if output.status.success() => Ok(()),
        _ => Err(format!(
            "building for `{name}` needs Apple's SDK for iOS, and Xcode has none here; \
             install Xcode from the App Store, open it once, and add iOS in its \
             settings under Components"
        )),
    }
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
/// `target`. `natives` are what the `[native]` crates built (T108), with the
/// libraries they need.
pub(crate) fn link(
    target: Target,
    shape: Shape,
    objects: &[PathBuf],
    runtime: &Path,
    natives: &[Native],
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
        Linker::Browser => return crate::browser::link(objects, runtime, natives, output),
        Linker::Xcode => {
            let mut clang = Command::new("xcrun");
            clang.args(["--sdk", ios_sdk(target), "clang"]);
            let oldest = oldest_ios(natives)?;
            let triple = target.llvm_triple().replace(OLDEST_IOS, &oldest);
            clang.args(["-target", &triple]);
            if target.os == Os::IosCatalyst {
                // The frameworks of iOS lie beside those of macOS there.
                clang.args([
                    "-iframework",
                    "/System/iOSSupport/System/Library/Frameworks",
                ]);
            }
            clang
        }
        // That for C++, as a crate may have some.
        Linker::Ndk => Command::new(Ndk::find(target)?.compiler(target, "++")),
    };
    if kind == Linker::AppleArch {
        let arch = match target.arch {
            Arch::X86_64 => "x86_64",
            Arch::Aarch64 => "arm64",
            Arch::Wasm32 => unreachable!("Apple has no such processor"),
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
    for (i, native) in natives.iter().enumerate() {
        match target.os {
            Os::Linux | Os::Android => cc.arg(with_weak_personality(&native.lib, &objects[0], i)?),
            _ => cc.arg(&native.lib),
        };
    }
    if target.os == Os::Windows && !natives.is_empty() {
        cc.arg(with_own_std(runtime, &objects[0])?);
    } else {
        cc.arg(runtime);
    }
    if target.os.is_ios() && starter(natives)?.is_some() {
        cc.arg(format!("-Wl,-e,_{START_APP}"));
    }
    if shape == Shape::Library {
        // Java finds what it calls by these names, and nothing else is seen
        // from outside. A crate may have no `JNI_OnLoad`, and a name without
        // `*` must be there.
        let exports = objects[0].with_file_name("exports.txt");
        let names = format!("{{ global: JNI_OnLoad*; Java_*; {START_APP}; local: *; }};\n");
        std::fs::write(&exports, names).map_err(|e| {
            let why = crate::cli::io_text(&e);
            format!("cannot write `{}`: {why}", exports.display())
        })?;
        cc.args(["-shared", "-Wl,-soname,libmain.so", "-Wl,--no-undefined"]);
        cc.arg(format!("-Wl,--version-script={}", exports.display()));
        // Without these the linker leaves out what no Hex code calls.
        cc.args(["-Wl,-u,JNI_OnLoad", &format!("-Wl,-u,{START_APP}")]);
    }
    cc.arg("-o").arg(output);
    // After the archives that need them.
    for native in natives {
        cc.args(&native.flags);
    }
    // The runtime is one object file (T83): without this, all of it is in
    // every program, `Json.parse` (T97) too.
    match target.os {
        Os::Macos | Os::Ios | Os::IosSimulator | Os::IosCatalyst => cc.arg("-Wl,-dead_strip"),
        // Without `--strip-debug` a Linux program carries the debug info of
        // the C library and of Rust's standard library, 6.5 MB of a hello
        // world's 7.6 MB, kept even for code `--gc-sections` drops (D148).
        // Hex writes none of its own. `cc` keeps the symbols, which `hex
        // prof` reads; `zig cc` knows one kind of stripping and drops them
        // too, so a program built with `--target` has no symbol table. On
        // macOS debug info is never copied into the program.
        Os::Linux | Os::Android => cc.args(["-Wl,--gc-sections", "-Wl,--strip-debug"]),
        // Without debug info zig writes no `.pdb` beside the program.
        Os::Windows => cc.args(["-Wl,--gc-sections", "-s"]),
        Os::Browser => unreachable!("linked by `browser::link`"),
    };
    if shape == Shape::Windowed && target.os == Os::Windows {
        cc.arg("-Wl,--subsystem,windows");
    }
    match (target.os, target.musl) {
        // `Tls` reads the system's root certificates from the keychain
        // (T122): programs that do not use it do not load the frameworks.
        (Os::Macos | Os::Ios | Os::IosSimulator | Os::IosCatalyst, _) => {
            cc.args(["-framework", "Security", "-framework", "CoreFoundation"]);
            cc.arg("-Wl,-dead_strip_dylibs");
        }
        // musl holds what the Rust standard library needs, linked in, but
        // for the unwinder, which zig builds from its own sources.
        (Os::Linux, true) => {
            cc.args(["-static", "-lunwind"]);
        }
        // Newer phones have memory in pages of 16 KB, and older NDKs still
        // take 4. The library of C++ goes into the program: Android has none.
        (Os::Android, _) => {
            cc.args(["-Wl,-z,max-page-size=16384", "-static-libstdc++"]);
            cc.args(["-ldl", "-lm", "-llog"]);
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
        (Os::Browser, _) => unreachable!("linked by `browser::link`"),
    }
    let tool = match kind {
        Linker::Host | Linker::AppleArch => "cc",
        Linker::ZigLinux | Linker::ZigMacos | Linker::ZigWindows => "zig cc",
        Linker::Xcode | Linker::Ndk => "clang",
        Linker::Browser => unreachable!("linked by `browser::link`"),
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

/// Where an app begins that a `[native]` crate starts, with `#[start]` of
/// `hex-ffi`. It calls the program's `main`, which is where others begin.
const START_APP: &str = "hex_start_app";

/// The one of `natives` that starts the app itself (D462). Two cannot.
pub(crate) fn starter(natives: &[Native]) -> Result<Option<&Native>, String> {
    let mut found: Vec<&Native> = Vec::new();
    for native in natives {
        let path = &native.lib;
        let archive = std::fs::File::open(path).map_err(|e| {
            format!(
                "cannot read `{}`: {}",
                path.display(),
                crate::cli::io_text(&e)
            )
        })?;
        // Only the list of names is read, which is at its beginning.
        let defines = defines_start(&ReadCache::new(archive))
            .map_err(|e| format!("cannot read `{}`: {e}", path.display()))?;
        if defines {
            found.push(native);
        }
    }
    match found[..] {
        [] => Ok(None),
        [one] => Ok(Some(one)),
        [first, second, ..] => Err(format!(
            "two native crates start the app with `#[start]`, and only one can:\n  `{}`\n  `{}`",
            first.lib.display(),
            second.lib.display()
        )),
    }
}

/// Whether the archive lists [`START_APP`] among what its objects define.
fn defines_start<'a>(archive: impl ReadRef<'a>) -> object::Result<bool> {
    use object::read::archive::ArchiveFile;
    let Some(symbols) = ArchiveFile::parse(archive)?.symbols()? else {
        return Ok(false);
    };
    for symbol in symbols {
        // Apple's names begin with one `_` more than those of C.
        let name = symbol?.name();
        if name.strip_prefix(b"_").unwrap_or(name) == START_APP.as_bytes() {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The oldest iOS that a program with `natives` runs on: [`OLDEST_IOS`], or
/// the one that what they hold was compiled for, if that is newer, as the
/// Swift of a package can be.
pub(crate) fn oldest_ios(natives: &[Native]) -> Result<String, String> {
    let mut oldest = version(OLDEST_IOS);
    for native in natives {
        let path = &native.lib;
        let found = std::fs::File::open(path)
            .map_err(|e| crate::cli::io_text(&e))
            .and_then(|file| compiled_for(&ReadCache::new(file)).map_err(|e| e.to_string()))
            .map_err(|e| format!("cannot read `{}`: {e}", path.display()))?;
        oldest = oldest.max(found);
    }
    Ok(format!("{}.{}", oldest.0, oldest.1))
}

/// `15.0` as two numbers.
fn version(text: &str) -> (u32, u32) {
    let (major, minor) = text.split_once('.').expect("two numbers");
    let number = |text: &str| text.parse().expect("a number");
    (number(major), number(minor))
}

/// The newest of the systems that the Mach-O objects of an archive say they
/// were compiled for.
fn compiled_for<'a>(archive: impl ReadRef<'a>) -> object::Result<(u32, u32)> {
    use object::macho::MachHeader64;
    use object::read::archive::ArchiveFile;
    use object::read::macho::MachHeader;
    use object::Endianness;

    let mut newest = (0, 0);
    for member in ArchiveFile::parse(archive)?.members() {
        let (start, _) = member?.file_range();
        // Not only objects: rustc puts its metadata in an archive too.
        let Ok(header) = MachHeader64::<Endianness>::parse(archive, start) else {
            continue;
        };
        let endian = header.endian()?;
        let mut commands = header.load_commands(endian, archive, start)?;
        while let Some(command) = commands.next()? {
            if let Some((build, _)) = command.build_version(endian)? {
                let oldest = build.minos.get(endian).0;
                newest = newest.max((oldest >> 16, (oldest >> 8) & 0xff));
            }
        }
    }
    Ok(newest)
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

/// The function that finds what to run when a panic unwinds: the one name
/// of Rust's standard library that is the same in every version of it.
const PERSONALITY: &[u8] = b"rust_eh_personality";

/// A copy of the archive `native`, beside `object`, whose definitions of
/// [`PERSONALITY`] are weak (D379). The runtime and the crate each hold the
/// standard library of the Rust that built them. Of one version the linker
/// takes one; of two it takes both, whose names differ but for this one,
/// and `ld` refuses the second. Weak, it gives way to the runtime's, which
/// does the same. Every other name that is defined twice stays an error.
pub(crate) fn with_weak_personality(
    native: &Path,
    object: &Path,
    i: usize,
) -> Result<PathBuf, String> {
    let failed = |what: &str, path: &Path, e: std::io::Error| {
        format!(
            "cannot {what} `{}`: {}",
            path.display(),
            crate::cli::io_text(&e)
        )
    };
    let mut archive = std::fs::read(native).map_err(|e| failed("read", native, e))?;
    let found = personality_bindings(&archive)
        .map_err(|e| format!("cannot read `{}`: {e}", native.display()))?;
    for (at, weak) in found {
        archive[at] = weak;
    }
    let copy = object.with_file_name(format!("native-{i}.a"));
    std::fs::write(&copy, archive).map_err(|e| failed("write", &copy, e))?;
    Ok(copy)
}

/// A copy of the archive `runtime`, beside `object`, that keeps the names of
/// Rust's standard library to itself (D398). For Windows the runtime holds
/// the library in one object with its own code, so the linker cannot leave
/// it out for that of a `[native]` crate, as it does elsewhere.
fn with_own_std(runtime: &Path, object: &Path) -> Result<PathBuf, String> {
    let failed = |what: &str, path: &Path, e: std::io::Error| {
        format!(
            "cannot {what} `{}`: {}",
            path.display(),
            crate::cli::io_text(&e)
        )
    };
    let mut archive = std::fs::read(runtime).map_err(|e| failed("read", runtime, e))?;
    let found =
        std_classes(&archive).map_err(|e| format!("cannot read `{}`: {e}", runtime.display()))?;
    for at in found {
        archive[at] = object::pe::IMAGE_SYM_CLASS_STATIC.0;
    }
    let copy = object.with_file_name("runtime.a");
    std::fs::write(&copy, archive).map_err(|e| failed("write", &copy, e))?;
    Ok(copy)
}

/// Where in `archive`, of objects for Windows, the names of Rust's standard
/// library keep their storage class, in the objects of the runtime itself.
fn std_classes(archive: &[u8]) -> object::Result<Vec<usize>> {
    use object::pe::{AnonObjectHeaderBigobj, ImageFileHeader};
    use object::read::archive::ArchiveFile;
    use object::read::coff::CoffHeader;

    /// The storage classes in the object `data` at `start`, each `class`
    /// bytes into its symbol, or none if the object is not the runtime's.
    fn classes<H: CoffHeader>(
        data: &[u8],
        start: usize,
        class: usize,
    ) -> object::Result<Vec<usize>> {
        use object::read::coff::Symbol;
        let header = H::parse(data, &mut 0)?;
        let symbols = header.symbols(data)?;
        let table = header.pointer_to_symbol_table() as usize;
        let (mut found, mut runtime) = (Vec::new(), false);
        for (i, symbol) in symbols.iter() {
            if symbol.storage_class() != object::pe::IMAGE_SYM_CLASS_EXTERNAL
                || symbol.section_number().0 <= 0
            {
                continue;
            }
            let name = symbol.name(symbols.strings())?;
            runtime |= name.starts_with(b"hex_");
            // A name of the crate `std`, as rustc mangles it.
            let of_std = name.starts_with(b"_R") && name.windows(5).any(|w| w == b"_3std");
            if name == PERSONALITY || of_std {
                found.push(start + table + i.0 * size_of::<H::SymbolBytes>() + class);
            }
        }
        Ok(if runtime { found } else { Vec::new() })
    }

    let mut found = Vec::new();
    for member in ArchiveFile::parse(archive)?.members() {
        let member = member?;
        let data = member.data(archive)?;
        let start = member.file_range().0 as usize;
        // Not only objects: import libraries are in it too.
        match object::FileKind::parse(data) {
            Ok(object::FileKind::Coff) => {
                found.extend(classes::<ImageFileHeader>(data, start, 16)?);
            }
            Ok(object::FileKind::CoffBig) => {
                found.extend(classes::<AnonObjectHeaderBigobj>(data, start, 18)?);
            }
            _ => {}
        }
    }
    Ok(found)
}

/// Where in `archive` the symbols that define [`PERSONALITY`] globally keep
/// their binding, and the byte there that makes them weak.
fn personality_bindings(archive: &[u8]) -> object::Result<Vec<(usize, u8)>> {
    use object::elf::{FileHeader64, Sym64, SHN_UNDEF, SHT_SYMTAB, STB_GLOBAL, STB_WEAK};
    use object::read::archive::ArchiveFile;
    use object::read::elf::{FileHeader, SectionHeader, Sym};
    use object::Endianness;

    let mut found = Vec::new();
    for member in ArchiveFile::parse(archive)?.members() {
        let member = member?;
        let data = member.data(archive)?;
        let start = member.file_range().0 as usize;
        if data.starts_with(WASM) {
            for (at, weak) in wasm_bindings(data).unwrap_or_default() {
                found.push((start + at, weak));
            }
            continue;
        }
        // Not only objects: rustc puts its metadata in an archive too.
        if !data.starts_with(&object::elf::ELFMAG) {
            continue;
        }
        let header = FileHeader64::<Endianness>::parse(data)?;
        let endian = header.endian()?;
        let sections = header.sections(endian, data)?;
        let symbols = sections.symbols(endian, data, SHT_SYMTAB)?;
        let table = match sections.section(symbols.section()) {
            Ok(section) => section.sh_offset(endian) as usize,
            Err(_) => continue,
        };
        for (i, symbol) in symbols.enumerate() {
            if symbol.st_bind() == STB_GLOBAL
                && symbol.st_shndx(endian) != SHN_UNDEF
                && symbol.name(endian, symbols.strings())? == PERSONALITY
            {
                // `st_info` is after the 4 bytes of `st_name`.
                let at = start + table + i.0 * size_of::<Sym64<Endianness>>() + 4;
                found.push((at, (STB_WEAK.0 << 4) | (archive[at] & 0xf)));
            }
        }
    }
    Ok(found)
}

/// How a WebAssembly file starts: its name, and version 1.
const WASM: &[u8] = b"\0asm\x01\0\0\0";

/// [`personality_bindings`] of the WebAssembly object `data`: the flags of
/// the symbols in its section `linking`, which are described in
/// `Linking.md` of WebAssembly's `tool-conventions`. `None` when it does
/// not follow that.
fn wasm_bindings(data: &[u8]) -> Option<Vec<(usize, u8)>> {
    const CUSTOM: u8 = 0;
    const SYMBOL_TABLE: u8 = 8;
    const BINDING: u64 = 0x3;
    const WEAK: u8 = 0x1;
    const UNDEFINED: u64 = 0x10;
    const EXPLICIT_NAME: u64 = 0x40;
    const FUNCTION: u8 = 0;
    const DATA: u8 = 1;
    const SECTION: u8 = 3;

    let mut found = Vec::new();
    let mut file = Wasm {
        data,
        at: WASM.len(),
    };
    while file.at < data.len() {
        let (kind, mut section) = file.section()?;
        if kind != CUSTOM || section.bytes()? != b"linking" {
            continue;
        }
        let _version = section.number()?;
        while section.at < section.data.len() {
            let (kind, mut table) = section.section()?;
            if kind != SYMBOL_TABLE {
                continue;
            }
            for _ in 0..table.number()? {
                let kind = table.byte()?;
                let at = table.at;
                let flags = table.number()?;
                let defined = flags & UNDEFINED == 0;
                let name = match kind {
                    SECTION => {
                        table.number()?;
                        continue;
                    }
                    DATA => {
                        let name = table.bytes()?;
                        if defined {
                            // The segment, the offset in it, and the size.
                            for _ in 0..3 {
                                table.number()?;
                            }
                        }
                        name
                    }
                    _ => {
                        table.number()?;
                        // What is imported may have the name of the import.
                        if !defined && flags & EXPLICIT_NAME == 0 {
                            continue;
                        }
                        table.bytes()?
                    }
                };
                if kind == FUNCTION && defined && flags & BINDING == 0 && name == PERSONALITY {
                    // The binding is in the lowest bits, so in the first
                    // byte of the number.
                    found.push((at, data[at] | WEAK));
                }
            }
        }
    }
    Some(found)
}

/// Reads a WebAssembly file, or a section of it, whose end is that of
/// `data`; `at` counts from the start of the file.
struct Wasm<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Wasm<'a> {
    fn byte(&mut self) -> Option<u8> {
        self.at += 1;
        self.data.get(self.at - 1).copied()
    }

    /// An unsigned number in LEB128.
    fn number(&mut self) -> Option<u64> {
        let mut number = 0;
        for shift in (0..64).step_by(7) {
            let byte = self.byte()?;
            number |= u64::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                return Some(number);
            }
        }
        None
    }

    /// Bytes after their length, as a name is.
    fn bytes(&mut self) -> Option<&'a [u8]> {
        let size = usize::try_from(self.number()?).ok()?;
        let start = self.at;
        self.at = start.checked_add(size)?;
        self.data.get(start..self.at)
    }

    /// The kind of the next section, and what is in it.
    fn section(&mut self) -> Option<(u8, Wasm<'a>)> {
        let kind = self.byte()?;
        let size = usize::try_from(self.number()?).ok()?;
        let at = self.at;
        self.at = at.checked_add(size)?;
        let data = self.data.get(..self.at)?;
        Some((kind, Wasm { data, at }))
    }
}

/// The C compiler that cc-rs calls for another target: `zig cc` without
/// the `--target` cc-rs adds, which zig does not read (as
/// `scripts/zig-cc`).
const ZIG_CC: &str = include_str!("../../../scripts/zig-cc");

/// `zig ar`, the archiver that goes with it: the host's `ar` on macOS
/// writes archives that leave the target's objects out.
const ZIG_AR: &str = include_str!("../../../scripts/zig-ar");

/// `zig ranlib` and `zig rc`, which CMake calls as well.
const ZIG_RANLIB: &str = include_str!("../../../scripts/zig-ranlib");
const ZIG_RC: &str = include_str!("../../../scripts/zig-rc");

/// The `dlltool` that rustc calls for Windows.
const ZIG_DLLTOOL: &str = include_str!("../../../scripts/zig-dlltool");

/// Sets up `cargo` to build a `[native]` crate for `target`: `--target`,
/// and `zig cc` as the C compiler of a Linux target (D127), for C++ too and
/// for a crate that is built with CMake (D490). `dir` is where the wrapper
/// scripts are written, in the target directory of the crate. For iOS both
/// find the compiler of Xcode by themselves, and for Android they get that of
/// the NDK.
pub(crate) fn cargo_for(cmd: &mut Command, target: Target, dir: &Path) -> Result<(), String> {
    if target.native {
        return Ok(());
    }
    cmd.arg("--target").arg(target.rust_triple());
    if target.os == Os::Browser {
        // A panic says where it is in the source, and everyone who has the
        // program can read that: the home folder is not for them.
        if let Some(home) = std::env::var_os("HOME").filter(|home| home.len() > 1) {
            let flag = format!("--remap-path-prefix={}=~", home.to_string_lossy());
            let flag = flag.replace('\\', "\\\\").replace('"', "\\\"");
            cmd.arg("--config").arg(format!(
                "target.{}.rustflags=[\"{flag}\"]",
                target.rust_triple()
            ));
        }
        return Ok(());
    }
    if target.os.is_ios() {
        cmd.env("IPHONEOS_DEPLOYMENT_TARGET", OLDEST_IOS);
        return xcode(target, Target::host());
    }
    if target.os == Os::Macos && Target::host().os == Os::Macos {
        return Ok(());
    }
    if target.os != Os::Android {
        zig(target)?;
    }
    std::fs::create_dir_all(dir).map_err(|e| crate::cli::io_text(&e))?;
    let dir = &dir.canonicalize().map_err(|e| crate::cli::io_text(&e))?;
    if target.os == Os::Android {
        return Ndk::find(target)?.cargo(cmd, target, &dir.join("cmake-android"));
    }
    let key = target.rust_triple().replace('-', "_");
    for (name, text, var) in [
        ("zig-cc", ZIG_CC, "CC"),
        ("zig-cxx", ZIG_CC, "CXX"),
        ("zig-ar", ZIG_AR, "AR"),
    ] {
        let wrapper = script(dir, name, text)?;
        cmd.env(format!("{var}_{key}"), &wrapper);
    }
    if target.os != Os::Macos {
        script(dir, "zig-ranlib", ZIG_RANLIB)?;
        script(dir, "zig-rc", ZIG_RC)?;
        let file = script(dir, "cmake-toolchain", &cmake_toolchain(target, dir))?;
        cmd.env(format!("CMAKE_TOOLCHAIN_FILE_{key}"), &file);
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

/// What CMake is told of `target`, for a crate that builds a library with it,
/// as SDL is. The tools are those in `dir`. Of what is installed on this
/// computer it finds the programs, but no header and no library: those are
/// for another system. What other crates have built it does find, as that is
/// in the target directory.
fn cmake_toolchain(target: Target, dir: &Path) -> String {
    let (system, processor) = match (target.os, target.arch) {
        (Os::Windows, _) => ("Windows", "AMD64"),
        (_, Arch::X86_64) => ("Linux", "x86_64"),
        (_, Arch::Aarch64) => ("Linux", "aarch64"),
        (_, Arch::Wasm32) => unreachable!("a page is built without one"),
    };
    let tools = dir.display();
    let root = dir.parent().unwrap_or(dir).display();
    let mut text = format!(
        "set(CMAKE_SYSTEM_NAME {system})\n\
         set(CMAKE_SYSTEM_PROCESSOR {processor})\n\
         set(CMAKE_FIND_ROOT_PATH \"{root}\")\n\
         set(CMAKE_FIND_ROOT_PATH_MODE_PROGRAM NEVER)\n"
    );
    for kind in ["LIBRARY", "INCLUDE", "PACKAGE"] {
        text += &format!("set(CMAKE_FIND_ROOT_PATH_MODE_{kind} ONLY)\n");
    }
    for (what, tool) in [
        ("C_COMPILER", "zig-cc"),
        ("ASM_COMPILER", "zig-cc"),
        ("CXX_COMPILER", "zig-cxx"),
        ("AR", "zig-ar"),
        ("RANLIB", "zig-ranlib"),
        ("RC_COMPILER", "zig-rc"),
    ] {
        // Into the cache, where CMake looks for some of them only, over what
        // the crate `cmake` has put there.
        text += &format!("set(CMAKE_{what} \"{tools}/{tool}\" CACHE FILEPATH \"\" FORCE)\n");
    }
    text
}

/// Writes the program `text` as `name` in `dir`.
fn script(dir: &Path, name: &str, text: &str) -> Result<PathBuf, String> {
    let path = dir.join(name);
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

    /// An archive with one ELF object, which has a global symbol for each
    /// of `names`: defined, or used when it starts with `?`.
    fn archive_of(names: &[&str]) -> Vec<u8> {
        let mut strings = vec![0u8];
        let mut symbols = vec![0u8; 24];
        for name in names {
            let defined = !name.starts_with('?');
            symbols.extend((strings.len() as u32).to_le_bytes());
            // STB_GLOBAL, STT_FUNC; then the section it is in.
            symbols.extend([0x12, 0]);
            symbols.extend(u16::from(defined).to_le_bytes());
            symbols.extend([0; 16]);
            strings.extend(name.trim_start_matches('?').bytes());
            strings.push(0);
        }
        strings.resize(strings.len().next_multiple_of(8), 0);
        let tables = 64 + symbols.len() + strings.len();
        // The header: ELF64, little endian, a relocatable object.
        let mut elf = b"\x7fELF\x02\x01\x01\0\0\0\0\0\0\0\0\0".to_vec();
        elf.extend([1, 0, 0xb7, 0, 1, 0, 0, 0]);
        elf.extend([0; 16]);
        elf.extend((tables as u64).to_le_bytes());
        elf.extend([0, 0, 0, 0, 64, 0, 0, 0, 0, 0, 64, 0, 3, 0, 2, 0]);
        let names_at = 64 + symbols.len();
        elf.extend(&symbols);
        elf.extend(&strings);
        let mut section = |kind: u32, offset: usize, size: usize, link: u32, entry: u64| {
            elf.extend(0u32.to_le_bytes());
            elf.extend(kind.to_le_bytes());
            elf.extend([0; 16]);
            elf.extend((offset as u64).to_le_bytes());
            elf.extend((size as u64).to_le_bytes());
            elf.extend(link.to_le_bytes());
            elf.extend(1u32.to_le_bytes());
            elf.extend(8u64.to_le_bytes());
            elf.extend(entry.to_le_bytes());
        };
        section(0, 0, 0, 0, 0);
        section(2, 64, symbols.len(), 2, 24);
        section(3, names_at, strings.len(), 0, 0);
        let mut archive = b"!<arch>\n".to_vec();
        archive.extend(format!("{:<48}{:<10}`\n", "a.o/", elf.len()).bytes());
        archive.extend(elf);
        archive
    }

    #[test]
    fn the_personality_of_a_crate_gives_way() {
        // D379: weak where it is defined, and nothing else is changed.
        let dir = crate::cli::TempDir::new("hex-weak").unwrap();
        let native = dir.path().join("lib.a");
        let global = archive_of(&["sqlite3_open", "rust_eh_personality", "after"]);
        std::fs::write(&native, &global).unwrap();
        let copy = with_weak_personality(&native, &dir.path().join("app.o"), 0).unwrap();
        let weak = std::fs::read(copy).unwrap();
        let changed: Vec<usize> = (0..global.len())
            .filter(|&i| global[i] != weak[i])
            .collect();
        // The third symbol of the table, after the archive's two headers
        // and the object's.
        assert_eq!(changed, [8 + 60 + 64 + 2 * 24 + 4]);
        assert_eq!((global[changed[0]], weak[changed[0]]), (0x12, 0x22));
        assert_eq!(std::fs::read(&native).unwrap(), global);
        let used = archive_of(&["?rust_eh_personality", "rust_eh_personality_2"]);
        assert!(personality_bindings(&used).unwrap().is_empty());
        assert!(personality_bindings(b"no archive").is_err());
    }

    #[test]
    fn one_crate_may_start_the_app() {
        // An archive with only its list of symbols, all in no object.
        let archive = |names: &[&str]| {
            let count = names.len() as u32;
            let mut list = count.to_be_bytes().to_vec();
            list.extend(vec![0; names.len() * 4]);
            for name in names {
                list.extend(name.as_bytes());
                list.push(0);
            }
            let mut bytes = b"!<arch>\n".to_vec();
            let size = list.len();
            bytes.extend(
                format!("{:<16}{:<12}{:<6}{:<6}{:<8}{size:<10}`\n", "/", 0, 0, 0, 0).bytes(),
            );
            bytes.extend(list);
            bytes
        };
        let dir = crate::cli::TempDir::new("hex-start").unwrap();
        let native = |file: &str, names: &[&str]| {
            let path = dir.path().join(file);
            std::fs::write(&path, archive(names)).unwrap();
            Native {
                folder: PathBuf::new(),
                lib: path,
                flags: Vec::new(),
                entries: Vec::new(),
                scripts: Vec::new(),
                memory: None,
            }
        };
        let plain = || native("plain.a", &["_main", "_hex_start_app_2", "__hex_start_app"]);
        let one = || native("one.a", &["_other", "_hex_start_app"]);
        let find = |natives: &[Native]| {
            let found = starter(natives)?.map(|native| native.lib.clone());
            Ok::<_, String>(found)
        };
        assert_eq!(find(&[]), Ok(None));
        assert_eq!(find(&[plain()]), Ok(None));
        let path = dir.path().join("one.a");
        assert_eq!(find(&[plain(), one()]), Ok(Some(path)));
        // As on Android, whose names are those of C.
        let two = native("two.a", &["hex_start_app"]);
        let message = find(&[one(), plain(), two]).unwrap_err();
        assert!(message.contains("only one can"), "{message}");
        assert!(message.contains("one.a") && message.contains("two.a"));
        assert!(!message.contains("plain.a"), "{message}");
    }

    #[test]
    fn a_program_for_ios_is_as_new_as_its_crates() {
        // An archive with objects of Mach-O that have one command each:
        // `LC_BUILD_VERSION`, which names a platform and its oldest version.
        let dir = crate::cli::TempDir::new("hex-oldest").unwrap();
        let native = |file: &str, versions: &[(u32, u32)]| {
            let mut bytes = b"!<arch>\n".to_vec();
            for (major, minor) in versions {
                let oldest = (major << 16) | (minor << 8);
                let words = [
                    [0xfeed_facf, 0x0100_000c, 0, 1, 1, 24, 0, 0].as_slice(),
                    &[0x32, 24, 2, oldest, 26 << 16, 0],
                ]
                .concat();
                bytes.extend(format!("{:<48}{:<10}`\n", "a.o/", words.len() * 4).bytes());
                bytes.extend(words.iter().flat_map(|word| word.to_le_bytes()));
            }
            // What is no object says nothing.
            bytes.extend(format!("{:<48}{:<10}`\n", "lib.rmeta/", 4).bytes());
            bytes.extend(b"rust");
            let lib = dir.path().join(file);
            std::fs::write(&lib, bytes).unwrap();
            Native {
                folder: PathBuf::new(),
                lib,
                flags: Vec::new(),
                entries: Vec::new(),
                scripts: Vec::new(),
                memory: None,
            }
        };
        let oldest = |natives: &[Native]| oldest_ios(natives).unwrap();
        assert_eq!(oldest(&[]), OLDEST_IOS);
        let old = || native("old.a", &[(10, 0), (13, 2)]);
        assert_eq!(oldest(&[old()]), OLDEST_IOS);
        let new = native("new.a", &[(10, 0), (17, 4), (15, 0)]);
        assert_eq!(oldest(&[old(), new]), "17.4");
    }

    #[test]
    fn the_personality_of_a_crate_for_the_browser_gives_way() {
        let name = |name: &str| [&[name.len() as u8], name.as_bytes()].concat();
        let section = |kind: u8, inside: &[u8]| {
            // The length in five bytes, as LLVM writes it.
            let size = [inside.len() as u8 | 0x80, 0x80, 0x80, 0x80, 0];
            [&[kind], &size[..], inside].concat()
        };
        // Data, a section, an import with no name of its own, a use and two
        // definitions; hidden, as the flag 4 says.
        let personality = name("rust_eh_personality");
        let symbols = [
            &[6][..],
            &[&[1, 0][..], &name("data"), &[0, 0, 4]].concat(),
            &[3, 2, 1],
            &[0, 0x10, 0],
            &[&[0, 0x50, 1][..], &personality].concat(),
            &[&[0, 4, 2][..], &personality].concat(),
            &[&[0, 4, 3][..], &name("rows_event")].concat(),
        ]
        .concat();
        let linking = [&name("linking")[..], &[2], &section(8, &symbols)].concat();
        let types = section(1, &[0]);
        let wasm = [WASM, &types, &section(0, &linking)].concat();
        let mut archive = b"!<arch>\n".to_vec();
        archive.extend(format!("{:<48}{:<10}`\n", "a.o/", wasm.len()).bytes());
        archive.extend(&wasm);

        let found = personality_bindings(&archive).unwrap();
        let [(at, 5)] = found[..] else {
            panic!("{found:?}");
        };
        // The flags, before the index 2 and the name.
        let expected = [&[0, 4, 2][..], &personality].concat();
        assert_eq!(archive[at - 1..][..expected.len()], expected);
        // One that is cut short is for the linker to refuse.
        for end in WASM.len()..wasm.len() {
            wasm_bindings(&wasm[..end]);
        }
    }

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
            ("wasm32-browser", mac, Linker::Browser),
            ("wasm32-browser", linux, Linker::Browser),
            ("x86_64-windows", mac, Linker::ZigWindows),
            ("x86_64-windows", linux, Linker::ZigWindows),
            ("aarch64-ios", mac, Linker::Xcode),
            ("aarch64-ios-simulator", mac, Linker::Xcode),
            ("aarch64-android", mac, Linker::Ndk),
            ("x86_64-android", linux, Linker::Ndk),
        ];
        for (name, host, want) in cases {
            assert_eq!(linker(Target::parse(name).unwrap(), host), want, "{name}");
        }
        assert_eq!(linker(mac, mac), Linker::Host);
        let phone = Target::parse("aarch64-ios").unwrap();
        let message = xcode(phone, linux).unwrap_err();
        assert!(message.contains("build it on a Mac"), "{message}");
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
