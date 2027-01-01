//! Whether `hex build` has anything to do (D395).
//!
//! A build that succeeds without a warning writes down what it was made
//! of, in `target/cache/<binary>.stamp` next to the compile cache: the
//! settings, each file it read with the hash of what it read, and the
//! binary it left. The next build with the same settings, whose files hold
//! the same and whose binary is still that one, stops there: it neither
//! checks nor links the program.
//!
//! What is written down is what the build itself read, or what was seen
//! before it started, never what is on disk when it ends: a file saved
//! while a build runs is a change for the next one. Anything that cannot
//! be read, or does not match, only means that the program is built.

use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use hex_codegen::backend::Opt;
use hex_codegen::target::{Os, Target};
use hex_syntax::SourceFile;
use hex_types::loader::{Modules, Mounts};
use hex_types::registry::{hex_encode, sha256};
use serde_json::{json, Value};

use crate::android::Ndk;
use crate::app::App;
use crate::native::{self, Native};
use crate::{link, migrations};

/// What the linker reads from the environment, besides `PATH`, and what
/// changes the code of a build.
const ENVIRONMENT: [&str; 12] = [
    "HEX_RELEASE_UNIT",
    "SDKROOT",
    "DEVELOPER_DIR",
    "TOOLCHAINS",
    "MACOSX_DEPLOYMENT_TARGET",
    "LIBRARY_PATH",
    "LD_RUN_PATH",
    "COMPILER_PATH",
    "GCC_EXEC_PREFIX",
    "CCC_OVERRIDE_OPTIONS",
    "ZIG_LIB_DIR",
    "ZIG_LIBC",
];

/// One build that can be skipped: its settings, as they were before it.
pub(crate) struct Fresh {
    stamp: PathBuf,
    output: PathBuf,
    settings: String,
}

/// What the build read, for [`Fresh::keep`].
#[derive(Default)]
pub(crate) struct Inputs {
    /// Each source file, and the hash of its text.
    sources: Vec<(String, String)>,
    /// Each file of `Fs.embedText` and `Fs.embedBytes`, where it really is
    /// with symlinks followed, and the hash of its contents.
    embedded: Vec<(PathBuf, PathBuf, String)>,
    /// Each folder of migrations, and the hash of what is in it.
    migrations: Vec<(PathBuf, String)>,
}

impl Inputs {
    pub(crate) fn source(&mut self, file: &SourceFile) {
        let hash = hash(file.text().as_bytes());
        self.sources.push((file.name().to_string(), hash));
    }

    pub(crate) fn embedded(&mut self, path: PathBuf, real: PathBuf, contents: &[u8]) {
        self.embedded.push((path, real, hash(contents)));
    }

    pub(crate) fn migrations(&mut self, folder: PathBuf, files: &[(String, String)]) {
        self.migrations.push((folder, hash_migrations(files)));
    }
}

impl Fresh {
    /// The build of `path` into `output`, whose stamp is `stamp`. `alone`
    /// is whether the file is in no package. `None` when what it depends
    /// on cannot be told, and then it is always built.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        stamp: PathBuf,
        path: &Path,
        alone: bool,
        opt: Opt,
        target: Target,
        output: &Path,
        mounts: &Mounts,
        natives: &[Native],
        app: Option<&App>,
    ) -> Option<Fresh> {
        let root = path.parent()?;
        let root = match root.as_os_str().is_empty() {
            true => Path::new("."),
            false => root,
        };
        // The files a module name can stand for: a new file may give a name
        // to another module, or give one twice.
        let own = match alone {
            true => Modules::beside(root),
            false => Modules::read(root),
        };
        let deps: Vec<_> = (mounts.deps.iter())
            .map(|dep| {
                let name = dep.src.parent().and_then(migrations::package_name);
                (Modules::read(&dep.src), name)
            })
            .collect();
        let host = Target::host().os;
        let is_cc = target.native || target.os == host || target.os.is_ios();
        let tool = match (target.os, is_cc) {
            (Os::Android, _) => Ndk::find(target).ok()?.compiler(target, "++"),
            (_, true) => native::in_path("cc")?,
            (_, false) => native::in_path("zig")?,
        };
        let natives = (natives.iter())
            .map(|native| Some((&native.lib, written(&native.lib)?, &native.flags)))
            .collect::<Option<Vec<_>>>()?;
        let hex = std::env::current_exe().ok()?;
        let runtime = link::runtime_lib(target).ok()?;
        let settings = format!(
            "{:?}",
            (
                (env!("CARGO_PKG_VERSION"), &hex, identity(&hex)?),
                (&runtime, identity(&runtime)?),
                (&tool, identity(&tool)?),
                ENVIRONMENT.map(std::env::var_os),
                (path, std::path::absolute(output).ok()?, opt, target),
                (alone, migrations::package_of(path), mounts),
                (own, deps),
                natives,
                app.map(App::state),
            )
        );
        Some(Fresh {
            stamp,
            output: output.to_path_buf(),
            settings: hash(settings.as_bytes()),
        })
    }

    /// Whether the binary is what a build would write now.
    pub(crate) fn is_built(&self) -> bool {
        self.matches().unwrap_or(false)
    }

    fn matches(&self) -> Option<bool> {
        let stamp: Value = serde_json::from_slice(&std::fs::read(&self.stamp).ok()?).ok()?;
        if stamp["settings"].as_str()? != self.settings
            || stamp["binary"].as_str()? != identity(&self.output)?
        {
            return Some(false);
        }
        for source in stamp["sources"].as_array()? {
            if hash(&std::fs::read(source[0].as_str()?).ok()?) != source[1].as_str()? {
                return Some(false);
            }
        }
        for file in stamp["embedded"].as_array()? {
            let real = Path::new(file[0].as_str()?).canonicalize().ok()?;
            if real != Path::new(file[1].as_str()?)
                || hash(&std::fs::read(&real).ok()?) != file[2].as_str()?
            {
                return Some(false);
            }
        }
        for folder in stamp["migrations"].as_array()? {
            let files = migrations::read(Path::new(folder[0].as_str()?)).ok()?;
            if hash_migrations(&files) != folder[1].as_str()? {
                return Some(false);
            }
        }
        Some(true)
    }

    /// Writes down the build that read `inputs` and has just left its
    /// binary. A stamp that cannot be written is one the next build does
    /// without.
    pub(crate) fn keep(&self, inputs: &Inputs) {
        let Some(binary) = identity(&self.output) else {
            return;
        };
        // A path that is not UTF-8 has no JSON, so it has no stamp.
        let (Ok(embedded), Ok(migrations)) = (
            serde_json::to_value(&inputs.embedded),
            serde_json::to_value(&inputs.migrations),
        ) else {
            return;
        };
        let stamp = json!({
            "settings": self.settings,
            "binary": binary,
            "sources": inputs.sources,
            "embedded": embedded,
            "migrations": migrations,
        });
        let mut partial = self.stamp.as_os_str().to_owned();
        partial.push(format!(".{}", std::process::id()));
        if std::fs::write(&partial, stamp.to_string()).is_err()
            || std::fs::rename(&partial, &self.stamp).is_err()
        {
            let _ = std::fs::remove_file(&partial);
        }
    }
}

pub(crate) fn hash(bytes: &[u8]) -> String {
    hex_encode(&sha256(bytes))
}

fn hash_migrations(files: &[(String, String)]) -> String {
    hash(format!("{files:?}").as_bytes())
}

/// What tells a big file from another one written in its place, without
/// reading it: its size, when it was written, and on Unix its number and
/// its permissions.
pub(crate) fn identity(path: &Path) -> Option<String> {
    let written = written(path)?;
    #[cfg(unix)]
    let file = {
        use std::os::unix::fs::MetadataExt;
        let meta = std::fs::metadata(path).ok()?;
        (meta.dev(), meta.ino(), meta.mode())
    };
    #[cfg(not(unix))]
    let file = ();
    Some(format!("{written} {file:?}"))
}

/// [`identity`] of an archive that cargo built: its size and when it was
/// written. Cargo puts it in its place anew each time, also when it did not
/// build it again, so its number says nothing.
fn written(path: &Path) -> Option<String> {
    let meta = std::fs::metadata(path).ok()?;
    let written = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    Some(format!("{} {}", meta.len(), written.as_nanos()))
}
