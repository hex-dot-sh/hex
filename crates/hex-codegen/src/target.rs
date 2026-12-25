//! The machine a program is built for (overview; D88, D127, T141).
//!
//! `hex build` without `--target` builds for the machine it runs on. With
//! `--target`, it builds for one of [`Target::ALL`], named as `zig` names
//! them (`x86_64-linux`, `aarch64-macos`, with `arm64` for `aarch64`). A
//! Linux target given that way is linked statically with musl, so the
//! binary runs on any distribution; a build for the host itself stays
//! dynamic with the host's C library.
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
}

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
    pub const ALL: [&'static str; 5] = [
        "x86_64-linux",
        "aarch64-linux",
        "x86_64-macos",
        "aarch64-macos",
        "wasm32-browser",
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
        }
    }

    /// The prebuilt libraries of a native package (D89, D128), one per
    /// target: the machines of `--target`, and Linux with glibc, which a build
    /// on Linux without `--target` links.
    pub const PREBUILT: [&'static str; 6] = [
        "x86_64-linux",
        "aarch64-linux",
        "x86_64-linux-gnu",
        "aarch64-linux-gnu",
        "x86_64-macos",
        "aarch64-macos",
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
            None => Target::parse(name).filter(|target| target.os != Os::Browser),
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
        for bad in [
            "",
            "linux",
            "riscv64-linux",
            "x86_64-windows",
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
        // No prebuilt library is for it yet (WA9).
        assert_eq!(Target::parse_prebuilt(browser.name()), None);
    }

    #[test]
    fn the_host_is_native_and_not_musl() {
        let host = Target::host();
        assert!(host.native && !host.musl);
    }
}
