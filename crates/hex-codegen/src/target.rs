//! The machine a program is built for (overview; D88, D127, T141).
//!
//! `hex build` without `--target` builds for the machine it runs on. With
//! `--target`, it builds for one of [`Target::ALL`], named as `zig` names
//! them (`x86_64-linux`, `aarch64-macos`, with `arm64` for `aarch64`). A
//! Linux target given that way is linked statically with musl, so the
//! binary runs on any distribution; a build for the host itself stays
//! dynamic with the host's C library.
//!
//! `x86_64-windows` is only a target: `hex` does not run on Windows (D398).
//! `aarch64-ios` and `aarch64-ios-simulator` need a Mac with Xcode (D462).
//! `aarch64-ios-catalyst` is for tests alone, and in no list: the frameworks
//! of iOS on the Mac itself, which need no simulator (D418).
//! `aarch64-android` is a phone, and `x86_64-android` its emulator on a
//! computer with that processor; both need Android's NDK (D491).
//!
//! `wasm32-browser` is not a machine but WebAssembly in a page (D390), which
//! only the LLVM backend writes.

use crate::ir::Width;

/// A processor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Arch {
    X86_64,
    Aarch64,
    /// WebAssembly with addresses of 32 bits: only in a browser.
    Wasm32,
}

/// An operating system, or what stands in for one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Os {
    Linux,
    Macos,
    /// A page: no files, no threads, and what it has comes from JavaScript.
    Browser,
    /// With the mingw ABI.
    Windows,
    Ios,
    /// The simulator of iOS, on a Mac with Apple silicon, whose programs are
    /// of another platform than those of a phone.
    IosSimulator,
    /// The frameworks of iOS on a Mac (Mac Catalyst), to test without a
    /// simulator.
    IosCatalyst,
    /// A phone, or its emulator, with the C library of Android.
    Android,
}

impl Os {
    /// Whether programs for it are Mach-O, with the libraries of Apple.
    pub fn is_apple(self) -> bool {
        self == Os::Macos || self.is_ios()
    }

    /// Whether it is iOS, on a phone or simulated.
    pub fn is_ios(self) -> bool {
        matches!(self, Os::Ios | Os::IosSimulator | Os::IosCatalyst)
    }
}

/// The oldest iOS that a program runs on: the newest one for the first
/// iPhone whose GPU has what games need, that of 2015 (D462).
pub const OLDEST_IOS: &str = "15.0";

/// The oldest version of Android's API that a program runs on, that of
/// Android 10: the first whose C library keeps data for each thread without
/// the help of a function, which the allocator needs to be fast, and that
/// asks new phones for Vulkan 1.1 (D491).
pub const OLDEST_ANDROID: &str = "29";

/// A machine to build for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Target {
    pub arch: Arch,
    pub os: Os,
    /// Linked statically with musl: a Linux target given with `--target`.
    pub musl: bool,
    /// The machine `hex` runs on, built for its own processor.
    pub native: bool,
}

impl Target {
    /// The names `--target` takes, in the order they are listed.
    pub const ALL: [&'static str; 10] = [
        "x86_64-linux",
        "aarch64-linux",
        "x86_64-macos",
        "aarch64-macos",
        "x86_64-windows",
        "wasm32-browser",
        "aarch64-ios",
        "aarch64-ios-simulator",
        "aarch64-android",
        "x86_64-android",
    ];

    /// The machine `hex` runs on.
    pub fn host() -> Target {
        Target {
            arch: if cfg!(target_arch = "x86_64") {
                Arch::X86_64
            } else {
                Arch::Aarch64
            },
            os: if cfg!(target_os = "macos") {
                Os::Macos
            } else {
                Os::Linux
            },
            musl: false,
            native: true,
        }
    }

    /// WebAssembly in a browser.
    pub fn browser() -> Target {
        Target {
            arch: Arch::Wasm32,
            os: Os::Browser,
            musl: false,
            native: false,
        }
    }

    /// How wide an address is there, which a program is lowered for.
    pub fn width(&self) -> Width {
        match self.arch {
            Arch::X86_64 | Arch::Aarch64 => Width::W64,
            Arch::Wasm32 => Width::W32,
        }
    }

    /// The target named `name` (`x86_64-linux`, `arm64-macos`, ...).
    pub fn parse(name: &str) -> Option<Target> {
        if name == Target::browser().name() {
            return Some(Target::browser());
        }
        let (arch, os) = name.split_once('-')?;
        let arch = match arch {
            "x86_64" | "amd64" => Arch::X86_64,
            "aarch64" | "arm64" => Arch::Aarch64,
            _ => return None,
        };
        let os = match os {
            "linux" => Os::Linux,
            "macos" => Os::Macos,
            "android" => Os::Android,
            "windows" if arch == Arch::X86_64 => Os::Windows,
            "ios" if arch == Arch::Aarch64 => Os::Ios,
            "ios-simulator" if arch == Arch::Aarch64 => Os::IosSimulator,
            "ios-catalyst" if arch == Arch::Aarch64 => Os::IosCatalyst,
            _ => return None,
        };
        Some(Target {
            arch,
            os,
            musl: os == Os::Linux,
            native: false,
        })
    }

    /// Its name as `--target` takes it.
    pub fn name(&self) -> &'static str {
        match (self.arch, self.os) {
            (Arch::X86_64, Os::Linux) => "x86_64-linux",
            (Arch::Aarch64, Os::Linux) => "aarch64-linux",
            (Arch::X86_64, Os::Macos) => "x86_64-macos",
            (Arch::Aarch64, Os::Macos) => "aarch64-macos",
            (Arch::Wasm32, _) | (_, Os::Browser) => "wasm32-browser",
            (_, Os::Windows) => "x86_64-windows",
            (_, Os::Ios) => "aarch64-ios",
            (_, Os::IosSimulator) => "aarch64-ios-simulator",
            (Arch::Aarch64, Os::Android) => "aarch64-android",
            (Arch::X86_64, Os::Android) => "x86_64-android",
            (_, Os::IosCatalyst) => "aarch64-ios-catalyst",
        }
    }

    /// Rust's name for it, which the runtime is built for.
    pub fn rust_triple(&self) -> &'static str {
        match (self.arch, self.os, self.musl) {
            (Arch::X86_64, Os::Linux, true) => "x86_64-unknown-linux-musl",
            (Arch::X86_64, Os::Linux, false) => "x86_64-unknown-linux-gnu",
            (Arch::Aarch64, Os::Linux, true) => "aarch64-unknown-linux-musl",
            (Arch::Aarch64, Os::Linux, false) => "aarch64-unknown-linux-gnu",
            (Arch::X86_64, Os::Macos, _) => "x86_64-apple-darwin",
            (Arch::Aarch64, Os::Macos, _) => "aarch64-apple-darwin",
            (Arch::Wasm32, _, _) | (_, Os::Browser, _) => "wasm32-unknown-unknown",
            (_, Os::Windows, _) => "x86_64-pc-windows-gnu",
            (_, Os::Ios, _) => "aarch64-apple-ios",
            (_, Os::IosSimulator, _) => "aarch64-apple-ios-sim",
            (Arch::Aarch64, Os::Android, _) => "aarch64-linux-android",
            (Arch::X86_64, Os::Android, _) => "x86_64-linux-android",
            (_, Os::IosCatalyst, _) => "aarch64-apple-ios-macabi",
        }
    }

    /// LLVM's name for it.
    pub fn llvm_triple(&self) -> &'static str {
        match (self.arch, self.os, self.musl) {
            (Arch::X86_64, Os::Linux, true) => "x86_64-unknown-linux-musl",
            (Arch::X86_64, Os::Linux, false) => "x86_64-unknown-linux-gnu",
            (Arch::Aarch64, Os::Linux, true) => "aarch64-unknown-linux-musl",
            (Arch::Aarch64, Os::Linux, false) => "aarch64-unknown-linux-gnu",
            (Arch::X86_64, Os::Macos, _) => "x86_64-apple-macosx11.0.0",
            (Arch::Aarch64, Os::Macos, _) => "arm64-apple-macosx11.0.0",
            (Arch::Wasm32, _, _) | (_, Os::Browser, _) => "wasm32-unknown-unknown",
            (_, Os::Windows, _) => "x86_64-pc-windows-gnu",
            (_, Os::Ios, _) => "arm64-apple-ios15.0.0",
            (_, Os::IosSimulator, _) => "arm64-apple-ios15.0.0-simulator",
            (_, Os::IosCatalyst, _) => "arm64-apple-ios15.0.0-macabi",
            (Arch::Aarch64, Os::Android, _) => "aarch64-unknown-linux-android29",
            (Arch::X86_64, Os::Android, _) => "x86_64-unknown-linux-android29",
        }
    }

    /// `zig cc -target`'s name for it: glibc 2.28 for a Linux target
    /// without musl, so what it builds runs on older distributions too.
    pub fn zig_triple(&self) -> &'static str {
        match (self.arch, self.os, self.musl) {
            (Arch::X86_64, Os::Linux, true) => "x86_64-linux-musl",
            (Arch::Aarch64, Os::Linux, true) => "aarch64-linux-musl",
            (Arch::X86_64, Os::Linux, false) => "x86_64-linux-gnu.2.28",
            (Arch::Aarch64, Os::Linux, false) => "aarch64-linux-gnu.2.28",
            (Arch::X86_64, Os::Macos, _) => "x86_64-macos",
            (Arch::Aarch64, Os::Macos, _) => "aarch64-macos",
            (Arch::Wasm32, _, _) | (_, Os::Browser, _) => "wasm32-freestanding",
            (_, Os::Windows, _) => "x86_64-windows-gnu",
            (_, Os::Ios, _) => "aarch64-ios",
            (_, Os::IosSimulator, _) => "aarch64-ios-simulator",
            (Arch::Aarch64, Os::Android, _) => "aarch64-linux-android.29",
            (Arch::X86_64, Os::Android, _) => "x86_64-linux-android.29",
            (_, Os::IosCatalyst, _) => "aarch64-maccatalyst",
        }
    }

    /// The prebuilt libraries of a native package (D89, D128), one per
    /// target: those of `--target`, and Linux with glibc, which a build
    /// on Linux without `--target` links.
    pub const PREBUILT: [&'static str; 7] = [
        "x86_64-linux",
        "aarch64-linux",
        "x86_64-linux-gnu",
        "aarch64-linux-gnu",
        "x86_64-macos",
        "aarch64-macos",
        "wasm32-browser",
    ];

    /// The name of the prebuilt library this target links.
    pub fn prebuilt_name(&self) -> &'static str {
        match (self.arch, self.os, self.musl) {
            (Arch::X86_64, Os::Linux, false) => "x86_64-linux-gnu",
            (Arch::Aarch64, Os::Linux, false) => "aarch64-linux-gnu",
            _ => self.name(),
        }
    }

    /// The target of the prebuilt library `name`, one of [`Self::PREBUILT`].
    pub fn parse_prebuilt(name: &str) -> Option<Target> {
        match name.strip_suffix("-gnu") {
            Some(linux) => {
                let target = Target::parse(linux)?;
                (target.os == Os::Linux).then_some(Target {
                    musl: false,
                    ..target
                })
            }
            None => Target::parse(name),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_parse_and_print_back() {
        for name in Target::ALL {
            let target = Target::parse(name).unwrap();
            assert_eq!(target.name(), name);
            assert!(!target.native);
        }
        let arm = Target::parse("arm64-linux").unwrap();
        assert_eq!(
            (arm.arch, arm.os, arm.musl),
            (Arch::Aarch64, Os::Linux, true)
        );
        assert_eq!(arm.rust_triple(), "aarch64-unknown-linux-musl");
        assert_eq!(
            Target::parse("arm64-macos").unwrap().zig_triple(),
            "aarch64-macos"
        );
        assert_eq!(
            Target::parse("x86_64-windows").unwrap().rust_triple(),
            "x86_64-pc-windows-gnu"
        );
        let phone = Target::parse("arm64-ios").unwrap();
        let simulator = Target::parse("arm64-ios-simulator").unwrap();
        assert_eq!(phone.rust_triple(), "aarch64-apple-ios");
        assert_eq!(simulator.rust_triple(), "aarch64-apple-ios-sim");
        assert!(phone.os.is_ios() && phone.os.is_apple());
        let catalyst = Target::parse("aarch64-ios-catalyst").unwrap();
        assert_eq!(catalyst.rust_triple(), "aarch64-apple-ios-macabi");
        assert!(catalyst.os.is_ios() && !Target::ALL.contains(&catalyst.name()));
        for name in ["aarch64-android", "x86_64-android"] {
            let phone = Target::parse(name).unwrap();
            assert!(!phone.musl && !phone.os.is_apple(), "{name}");
            let triple = phone.llvm_triple();
            assert!(triple.ends_with(&format!("android{OLDEST_ANDROID}")));
        }
        for name in [
            "aarch64-ios",
            "aarch64-ios-simulator",
            "aarch64-ios-catalyst",
        ] {
            let triple = Target::parse(name).unwrap().llvm_triple();
            assert!(triple.contains(&format!("ios{OLDEST_IOS}.")), "{triple}");
        }
        for bad in [
            "",
            "linux",
            "riscv64-linux",
            "aarch64-windows",
            "x86_64-ios",
            "riscv64-android",
            "x86_64-ios-simulator",
            "x86_64-linux-gnu",
        ] {
            assert_eq!(Target::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn prebuilt_names_cover_glibc_linux() {
        for name in Target::PREBUILT {
            let target = Target::parse_prebuilt(name).unwrap();
            assert_eq!(target.prebuilt_name(), name);
        }
        let gnu = Target::parse_prebuilt("aarch64-linux-gnu").unwrap();
        assert_eq!(gnu.rust_triple(), "aarch64-unknown-linux-gnu");
        assert_eq!(gnu.zig_triple(), "aarch64-linux-gnu.2.28");
        assert_eq!(Target::parse_prebuilt("x86_64-macos-gnu"), None);
        let host = Target::host();
        if host.os == Os::Linux {
            assert!(host.prebuilt_name().ends_with("-gnu"));
        }
    }

    #[test]
    fn the_browser_has_addresses_of_32_bits() {
        let browser = Target::browser();
        assert_eq!(browser.width(), Width::W32);
        assert_eq!(browser.rust_triple(), "wasm32-unknown-unknown");
        assert_eq!(Target::host().width(), Width::W64);
        assert_eq!(Target::parse(browser.name()), Some(browser));
    }

    #[test]
    fn the_host_is_native_and_not_musl() {
        let host = Target::host();
        assert!(host.native && !host.musl);
    }
}
