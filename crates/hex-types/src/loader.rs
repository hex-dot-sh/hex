//! Finding the file of a module (D14).
//!
//! The directory of the file being built is the root: `Geometry` is
//! `geometry.hex`, `HttpClient` is `http_client.hex`, and `Net.Http` is
//! `net/http.hex`. Files ending in `_test.hex` are never modules.

use std::collections::HashMap;
use std::path::PathBuf;

/// Reads the files of modules, for [`crate::resolve_program`].
pub trait Loader {
    /// The file name and text of the module at `path`, if it has a file.
    fn file(&mut self, path: &[String]) -> Option<(String, String)>;
    /// Whether `path` is a directory of modules, such as `Net` for
    /// `net/http.hex`.
    fn dir(&mut self, path: &[String]) -> bool;
    /// The file name and text of the tests of the module at `path`, for
    /// `hex test`: `strings_test.hex` beside `strings.hex` (stdlib §7).
    fn test_file(&mut self, _path: &[String]) -> Option<(String, String)> {
        None
    }
    /// The package that owns the module at `path`. The program being built
    /// is `0`. [`PackageLoader`] gives each dependency its own id, so
    /// `pub(package)` stays inside that package (T103).
    fn package(&mut self, _path: &[String]) -> u32 {
        0
    }
    /// The path a dependency of package `importer` is loaded under, when
    /// `importer` names it `name` in its `hex.toml` (D80).
    fn dependency(&mut self, _importer: u32, _name: &str) -> Option<String> {
        None
    }
    /// Whether `name` is the path some dependency is loaded under, which
    /// a package reaches only through its own `hex.toml` (D80).
    fn is_dependency(&mut self, _name: &str) -> bool {
        false
    }
    /// The built-in module that package `importer` gives the name `name`
    /// in `[modules]` of its `hex.toml`: `Http` for `HexHttp = "hex/http"`
    /// (D138). Like a dependency, only that package sees the name.
    fn built_in(&mut self, _importer: u32, _name: &str) -> Option<String> {
        None
    }
    /// The program's dependencies with `[sql] schemes`: the name the
    /// program gives each, and its schemes (D87, T133).
    fn sql_drivers(&mut self) -> Vec<(String, Vec<String>)> {
        Vec::new()
    }
}

/// The file of the module at `path`, relative to the root, without
/// `.hex`: `["Net", "Http"]` is `net/http`.
pub fn module_file(path: &[String]) -> String {
    path.iter()
        .map(|name| {
            let mut file = String::new();
            for (i, c) in name.chars().enumerate() {
                if c.is_ascii_uppercase() && i > 0 {
                    file.push('_');
                }
                file.push(c.to_ascii_lowercase());
            }
            file
        })
        .collect::<Vec<_>>()
        .join("/")
}

/// The module name of a file name: `http_client.hex` is `HttpClient`.
pub fn module_name(file_name: &str) -> String {
    let stem = file_name.rsplit('/').next().unwrap_or(file_name);
    let stem = stem.strip_suffix(".hex").unwrap_or(stem);
    stem.split('_')
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => first.to_ascii_uppercase().to_string() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect()
}

/// Whether `file` (from [`module_file`]) may hold a module.
fn is_module_file(file: &str) -> bool {
    !file.ends_with("_test")
}

/// Loads modules from a directory on disk.
pub struct DirLoader {
    pub root: PathBuf,
}

impl Loader for DirLoader {
    fn file(&mut self, path: &[String]) -> Option<(String, String)> {
        let file = module_file(path);
        if !is_module_file(&file) {
            return None;
        }
        let full = self.root.join(format!("{file}.hex"));
        let text = std::fs::read_to_string(&full).ok()?;
        Some((full.display().to_string(), text))
    }

    fn dir(&mut self, path: &[String]) -> bool {
        self.root.join(module_file(path)).is_dir()
    }

    fn test_file(&mut self, path: &[String]) -> Option<(String, String)> {
        let full = self.root.join(format!("{}_test.hex", module_file(path)));
        let text = std::fs::read_to_string(&full).ok()?;
        Some((full.display().to_string(), text))
    }
}

/// Loads modules from memory, by relative file name such as
/// `net/http.hex`; for tests and tools.
#[derive(Default)]
pub struct MemoryLoader {
    pub files: HashMap<String, String>,
}

impl Loader for MemoryLoader {
    fn file(&mut self, path: &[String]) -> Option<(String, String)> {
        let file = module_file(path);
        if !is_module_file(&file) {
            return None;
        }
        let name = format!("{file}.hex");
        let text = self.files.get(&name)?.clone();
        Some((name, text))
    }

    fn dir(&mut self, path: &[String]) -> bool {
        let prefix = format!("{}/", module_file(path));
        self.files.keys().any(|name| name.starts_with(&prefix))
    }

    fn test_file(&mut self, path: &[String]) -> Option<(String, String)> {
        let name = format!("{}_test.hex", module_file(path));
        let text = self.files.get(&name)?.clone();
        Some((name, text))
    }
}

/// A dependency package mounted under one module name (D73, T103).
/// `src/pool.hex` in that package is `Postgres.Pool` when `module` is
/// `Postgres`.
#[derive(Clone, Debug)]
pub struct DepRoot {
    /// The path its modules are loaded under: the module name a package
    /// gives it, or that name with `~2` when another package already has
    /// it (D80).
    pub module: String,
    /// The dependency's `src/` directory.
    pub src: PathBuf,
    /// Not `0`: that is the program being built.
    pub package: u32,
    /// The packages that declare it, each with the module name its
    /// `hex.toml` gives it. Only those see it (D80).
    pub imported: Vec<(u32, String)>,
    /// `[sql] schemes` of its `hex.toml`: it is a driver for those URLs of
    /// `Sql.connect` (D87, T133).
    pub sql_schemes: Vec<String>,
}

/// A built-in module under another name (D138): `HexHttp = "hex/http"` in
/// `[modules]` of a `hex.toml`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuiltInName {
    /// The package whose `hex.toml` says so; `0` is the program being
    /// built. Only that package sees the name.
    pub package: u32,
    /// The name it gives: `HexHttp`.
    pub name: String,
    /// The built-in module by its usual name: `Http`.
    pub module: String,
}

/// What the `hex.toml` files of a program add to the names of its
/// modules (reference §9): the dependency packages, and the built-in
/// modules that a package gives another name.
#[derive(Clone, Debug, Default)]
pub struct Mounts {
    pub deps: Vec<DepRoot>,
    pub built_in: Vec<BuiltInName>,
}

impl Mounts {
    /// Nothing but the program's own files and the standard library.
    pub fn is_empty(&self) -> bool {
        self.deps.is_empty() && self.built_in.is_empty()
    }
}

/// Loads the program's modules from `root`, and each dependency's modules
/// under its module name (T103).
#[derive(Clone, Debug)]
pub struct PackageLoader {
    pub root: PathBuf,
    pub deps: Vec<DepRoot>,
    /// The names `[modules]` gives to built-in modules, per package.
    pub built_in: Vec<BuiltInName>,
}

impl PackageLoader {
    /// The modules in `root` with what `mounts` adds to them.
    pub fn new(root: PathBuf, mounts: &Mounts) -> PackageLoader {
        PackageLoader {
            root,
            deps: mounts.deps.clone(),
            built_in: mounts.built_in.clone(),
        }
    }

    fn dep(&self, path: &[String]) -> Option<&DepRoot> {
        let first = path.first()?;
        self.deps.iter().find(|dep| &dep.module == first)
    }

    /// The file `path` would be read from, for an editor that has that
    /// file open.
    pub fn module_path(&self, path: &[String]) -> Option<PathBuf> {
        let relative = module_file(path);
        if !is_module_file(&relative) {
            return None;
        }
        if let Some(dep) = self.dep(path) {
            if path.len() == 1 {
                return None;
            }
            return Some(dep.src.join(format!("{}.hex", module_file(&path[1..]))));
        }
        Some(self.root.join(format!("{relative}.hex")))
    }
}

impl Loader for PackageLoader {
    fn file(&mut self, path: &[String]) -> Option<(String, String)> {
        if let Some(dep) = self.dep(path) {
            if path.len() == 1 {
                return None;
            }
            return DirLoader {
                root: dep.src.clone(),
            }
            .file(&path[1..]);
        }
        DirLoader {
            root: self.root.clone(),
        }
        .file(path)
    }

    fn dir(&mut self, path: &[String]) -> bool {
        if let Some(dep) = self.dep(path) {
            if path.len() == 1 {
                return dep.src.is_dir();
            }
            return DirLoader {
                root: dep.src.clone(),
            }
            .dir(&path[1..]);
        }
        DirLoader {
            root: self.root.clone(),
        }
        .dir(path)
    }

    fn test_file(&mut self, path: &[String]) -> Option<(String, String)> {
        // A dependency's tests belong to that package, not to this run.
        if self.dep(path).is_some() {
            return None;
        }
        DirLoader {
            root: self.root.clone(),
        }
        .test_file(path)
    }

    fn package(&mut self, path: &[String]) -> u32 {
        self.dep(path).map(|dep| dep.package).unwrap_or(0)
    }

    fn dependency(&mut self, importer: u32, name: &str) -> Option<String> {
        (self.deps.iter())
            .find(|dep| {
                dep.imported
                    .iter()
                    .any(|(p, n)| *p == importer && n == name)
            })
            .map(|dep| dep.module.clone())
    }

    fn is_dependency(&mut self, name: &str) -> bool {
        self.deps.iter().any(|dep| dep.module == name)
    }

    fn built_in(&mut self, importer: u32, name: &str) -> Option<String> {
        (self.built_in.iter())
            .find(|alias| alias.package == importer && alias.name == name)
            .map(|alias| alias.module.clone())
    }

    fn sql_drivers(&mut self) -> Vec<(String, Vec<String>)> {
        (self.deps.iter())
            .filter(|dep| !dep.sql_schemes.is_empty())
            .filter_map(|dep| {
                let (_, name) = dep.imported.iter().find(|(p, _)| *p == 0)?;
                Some((name.clone(), dep.sql_schemes.clone()))
            })
            .collect()
    }
}

/// Loads nothing: every module is a nested module or the stdlib.
pub struct NoFiles;

impl Loader for NoFiles {
    fn file(&mut self, _: &[String]) -> Option<(String, String)> {
        None
    }

    fn dir(&mut self, _: &[String]) -> bool {
        false
    }
}
