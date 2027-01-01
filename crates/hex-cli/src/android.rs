//! The tools that Google has for Android (D491): the SDK, and in it the NDK,
//! whose compiler links programs for a phone and builds the C of `[native]`
//! crates.

use std::path::{Path, PathBuf};
use std::process::Command;

use hex_codegen::target::{Arch, Target, OLDEST_ANDROID};

use crate::cli::io_text;

/// The folder of the SDK: what `ANDROID_HOME` names, or where Android Studio
/// puts it. It need not be there.
pub(crate) fn sdk() -> PathBuf {
    if let Some(named) = std::env::var_os("ANDROID_HOME") {
        return PathBuf::from(named);
    }
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    home.join(if cfg!(target_os = "macos") {
        "Library/Android/sdk"
    } else {
        "Android/Sdk"
    })
}

/// The folder in `folder` whose name is `prefix` and the highest version, and
/// that version.
pub(crate) fn newest(folder: &Path, prefix: &str) -> Option<(Vec<u64>, PathBuf)> {
    let versions = std::fs::read_dir(folder).ok()?;
    versions
        .filter_map(|entry| {
            let path = entry.ok()?.path();
            let name = path.file_name()?.to_str()?.strip_prefix(prefix)?;
            let parts = name.split('.').map(|part| part.parse().ok());
            let version = parts.collect::<Option<Vec<u64>>>()?;
            path.is_dir().then_some((version, path))
        })
        .max()
}

/// The NDK, whose tools are all there.
pub(crate) struct Ndk {
    folder: PathBuf,
    /// Where its programs are.
    bin: PathBuf,
}

impl Ndk {
    /// The one that `ANDROID_NDK_HOME` names, or the newest in the SDK, or why
    /// `target` cannot be built.
    pub(crate) fn find(target: Target) -> Result<Ndk, String> {
        let name = target.name();
        let named = std::env::var_os("ANDROID_NDK_HOME").map(PathBuf::from);
        let is_named = named.is_some();
        let all = sdk().join("ndk");
        let Some(folder) = named.or_else(|| Some(newest(&all, "")?.1)) else {
            return Err(format!(
                "building for `{name}` needs Android's NDK, and there is none in `{}`; install \
                 `NDK (Side by side)` in Android Studio, in its settings under Android SDK, SDK \
                 Tools, or set ANDROID_HOME to the folder of the SDK",
                all.display()
            ));
        };
        // Its compiler runs on both processors of a Mac.
        let host = match cfg!(target_os = "macos") {
            true => "darwin-x86_64",
            false => "linux-x86_64",
        };
        let bin = folder
            .join("toolchains/llvm/prebuilt")
            .join(host)
            .join("bin");
        let ndk = Ndk { folder, bin };
        if ndk.compiler(target, "").is_file() {
            return Ok(ndk);
        }
        Err(format!(
            "building for `{name}` needs Android's NDK, and {}`{}` has no `{}`; install a newer \
             one",
            if is_named { "ANDROID_NDK_HOME, " } else { "" },
            ndk.folder.display(),
            ndk.compiler(target, "").display(),
        ))
    }

    /// The compiler for C, or with `++` for C++, for the oldest Android that a
    /// program runs on.
    pub(crate) fn compiler(&self, target: Target, plus: &str) -> PathBuf {
        let triple = target.rust_triple();
        (self.bin).join(format!("{triple}{OLDEST_ANDROID}-clang{plus}"))
    }

    /// Sets up `cargo` to build a crate for `target`: with the compiler of the
    /// NDK for C and C++, also where CMake calls it. `toolchain` is a file in
    /// the crate's target directory, which this writes for CMake.
    pub(crate) fn cargo(
        &self,
        cmd: &mut Command,
        target: Target,
        toolchain: &Path,
    ) -> Result<(), String> {
        let key = target.rust_triple().replace('-', "_");
        let abi = abi(target);
        let text = format!(
            "set(ANDROID_ABI {abi})\n\
             set(ANDROID_PLATFORM android-{OLDEST_ANDROID})\n\
             set(ANDROID_STL c++_static)\n\
             include(\"{}/build/cmake/android.toolchain.cmake\")\n",
            self.folder.display()
        );
        std::fs::write(toolchain, text)
            .map_err(|e| format!("cannot write `{}`: {}", toolchain.display(), io_text(&e)))?;
        cmd.env(format!("CMAKE_TOOLCHAIN_FILE_{key}"), toolchain);
        let linker = format!("CARGO_TARGET_{}_LINKER", key.to_uppercase());
        cmd.env(linker, self.compiler(target, ""));
        cmd.env(format!("CC_{key}"), self.compiler(target, ""));
        cmd.env(format!("CXX_{key}"), self.compiler(target, "++"));
        cmd.env(format!("AR_{key}"), self.bin.join("llvm-ar"));
        cmd.env(format!("RANLIB_{key}"), self.bin.join("llvm-ranlib"));
        // The shared one, which `cc` takes otherwise, would have to go along.
        cmd.env(format!("CXXSTDLIB_{key}"), "c++_static");
        cmd.env("ANDROID_NDK_HOME", &self.folder);
        Ok(())
    }
}

/// Android's name for the processor of `target`.
pub(crate) fn abi(target: Target) -> &'static str {
    match target.arch {
        Arch::X86_64 => "x86_64",
        Arch::Aarch64 => "arm64-v8a",
        Arch::Wasm32 => unreachable!("no phone has such a processor"),
    }
}

#[cfg(test)]
mod tests {
    use super::newest;

    #[test]
    fn the_newest_version_is_not_the_last_name() {
        let dir = crate::cli::TempDir::new("hex-ndk").unwrap();
        assert_eq!(newest(dir.path(), ""), None);
        assert_eq!(newest(&dir.path().join("none"), ""), None);
        let folders = ["9.0.1", "30.0.2", "30.0.14", "beta", "31.0.0-rc1"];
        for name in folders.iter().chain(&["android-36", "android-37.1"]) {
            std::fs::create_dir(dir.path().join(name)).unwrap();
        }
        std::fs::write(dir.path().join("99.0"), "").unwrap();
        let found = |prefix| newest(dir.path(), prefix);
        assert_eq!(
            found(""),
            Some((vec![30, 0, 14], dir.path().join("30.0.14")))
        );
        let platform = dir.path().join("android-37.1");
        assert_eq!(found("android-"), Some((vec![37, 1], platform)));
    }
}
