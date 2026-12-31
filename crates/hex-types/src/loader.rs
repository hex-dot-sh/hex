//! Finding the file of a module (reference §9).
//!
//! A module is named by its file alone: the file name without `.hex`, with
//! its first letter raised. `http.hex` and `Http.hex` are `Http`, and
//! `http_client.hex` is `Http_client`. The folder is no part of the name:
//! `net/Http.hex` is `Http` too. So the files of a package are listed
//! once ([`Modules`]), and a module is looked up in that list by name.
//! Files ending in `.test.hex` are tests, never modules: `Http.test.hex`
//! holds the tests of `Http`. A file named `http_test.hex`, as test files
//! were named before, is neither, and is an error where tests are looked
//! for. A folder named `testdata` is not read.
//!
//! A file that is in no package, such as the one of `hex build hello.hex`,
//! has no `src/` to list: its modules are the files beside it, and no
//! folder below is read ([`Modules::beside`]). Such a file can be anywhere,
//! in a home folder too, so its folder is never walked.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

/// Reads the files of modules, for [`crate::resolve_program`].
///
/// A path is one name for a module of the program itself (`["Http"]`),
/// and two for a module of a dependency: the name the dependency is
/// loaded under, then the module (`["Postgres", "Pool"]`).
pub trait Loader {
    /// The file name and text of the module at `path`, if it has a file.
    fn file(&mut self, path: &[String]) -> Option<(String, String)>;
    /// Whether `path` is a package of modules: a dependency, under the
    /// name it is loaded under.
    fn dir(&mut self, path: &[String]) -> bool;
    /// The file name and text of the tests of the module at `path`, for
    /// `hex test`: `strings.test.hex` for `strings.hex` (stdlib §7).
    fn test_file(&mut self, _path: &[String]) -> Option<(String, String)> {
        None
    }
    /// The first two files that both give the module at `path` its name,
    /// when more than one does: `admin/Users.hex` and `api/Users.hex`.
    fn twice(&mut self, _path: &[String]) -> Option<(String, String)> {
        None
    }
    /// Whether the module at `path` is the bindings to the package's native
    /// crate, `src/native.hex`, which `hex build` writes. No other file may
    /// say that its functions are in Rust: what they take there is not
    /// known, and Rust would read one value as another.
    fn is_native(&mut self, _path: &[String]) -> bool {
        false
    }
    /// The folders the file of the module at `path` is in, below the
    /// root of its package: `["net"]` for `net/Http.hex`.
    fn folders(&mut self, _path: &[String]) -> Option<Vec<String>> {
        None
    }
    /// The module of the same package whose name is the one at `path`
    /// but for case and `_`: `Http_client` for `HttpClient`, which is how
    /// `http_client.hex` was named before.
    fn similar(&mut self, _path: &[String]) -> Option<String> {
        None
    }
    /// The file named as test files were before that the module at `path`
    /// would be, were it a module: `store_test.hex` for `Store_test`.
    fn old_test(&mut self, _path: &[String]) -> Option<String> {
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
    /// The other way round: the name package `importer` gives the
    /// built-in module `module` in `[modules]`, `HexHttp` for `Http`.
    fn built_in_name(&mut self, _importer: u32, _module: &str) -> Option<String> {
        None
    }
    /// The name the dependency `package` has in the `hex.toml` that
    /// declares it, such as `acme/postgres`, for an editor.
    fn package_name(&mut self, _package: u32) -> Option<String> {
        None
    }
    /// The main module of the dependency loaded under `mounted`: the one
    /// named like the package itself, `Turso` for `acme/turso`, whatever
    /// `as` calls the package (D382). What is in it is the package's own,
    /// as `Turso.connect`. The package may have no file of that name.
    fn main_module(&mut self, mounted: &str) -> Option<String> {
        let package = self.package(&[mounted.to_string()]);
        crate::manifest::module_from_key(&self.package_name(package)?)
    }
    /// The file of the module at `path` as its package names it, from the
    /// package's own folder: `src/web/Http.hex`, for an editor.
    fn shown_file(&mut self, _path: &[String]) -> Option<String> {
        None
    }
    /// The file in a folder below the program's that would be the module
    /// at `path`, when the program is a file in no package, which sees
    /// only the files beside it: `web/Http.hex` for `Http`.
    fn below(&mut self, _path: &[String]) -> Option<String> {
        None
    }
}

/// The module name of a file name: the name without its folders and
/// without `.hex`, with the first letter raised. `net/http.hex` is `Http`,
/// and `http_client.hex` is `Http_client`.
pub fn module_name(file_name: &str) -> String {
    let stem = file_name.rsplit(['/', '\\']).next().unwrap_or(file_name);
    let stem = stem.strip_suffix(".hex").unwrap_or(stem);
    let mut chars = stem.chars();
    match chars.next() {
        Some(first) => first.to_ascii_uppercase().to_string() + chars.as_str(),
        None => String::new(),
    }
}

/// The module whose tests the file `file_name` holds, when it is a test
/// file: `Store` for `store.test.hex` and for `checks/Store.test.hex`.
pub fn tested_module(file_name: &str) -> Option<String> {
    let file = file_name.rsplit(['/', '\\']).next().unwrap_or(file_name);
    let stem = file.strip_suffix(".test.hex")?;
    (!stem.is_empty()).then(|| module_name(stem))
}

/// Whether `file_name` is a test file: one named `x.test.hex`.
pub fn is_test_file(file_name: &str) -> bool {
    tested_module(file_name).is_some()
}

/// The name `file_name` has as a test file, when it is named as test
/// files were before: `src/store.test.hex` for `src/store_test.hex`.
pub fn renamed_test_file(file_name: &str) -> Option<String> {
    let stem = file_name.strip_suffix("_test.hex")?;
    let named = !stem.is_empty() && !stem.ends_with(['/', '\\']);
    named.then(|| format!("{stem}.test.hex"))
}

/// What a file named as test files were before is told: `new` is its
/// name as a test file, as it is shown.
pub fn renamed_test_help(new: &str) -> String {
    format!("test files end in `.test.hex`; rename the file to `{new}`")
}

/// The `src/` of the package that the file at `path` is in: that of the
/// nearest folder above the file with a `hex.toml`, when the file is under
/// it, in whatever folder. `None` for a file in no package, as one beside
/// a `hex.toml` is too. The folders are those `path` is written with, so
/// it is given whole, from the root.
pub fn package_src(path: &Path) -> Option<PathBuf> {
    let mut dir = path.parent()?;
    loop {
        if dir.join("hex.toml").is_file() {
            let src = dir.join("src");
            return path.starts_with(&src).then_some(src);
        }
        dir = dir.parent()?;
    }
}

/// The modules of one package: every `.hex` file under its root (`src/`),
/// by module name. Made once for a build, as a folder does not say where
/// a module is.
#[derive(Clone, Debug, Default)]
pub struct Modules {
    /// The files of each module, relative to the root with `/`, in order.
    /// The first is the module; any other is an error to report.
    files: BTreeMap<String, Vec<String>>,
    /// The `.test.hex` files of each module, in the same way.
    tests: BTreeMap<String, Vec<String>>,
    /// The files named as test files were before, `x_test.hex`, in order.
    /// They are neither modules nor tests.
    old_tests: Vec<String>,
}

impl Modules {
    /// Lists the `.hex` files under `root`, in every folder but those
    /// named `testdata`, hidden ones, `target`, `node_modules`, and one
    /// with a `hex.toml` of its own, which is another package.
    pub fn read(root: &Path) -> Modules {
        let mut names = Vec::new();
        let mut folders = usize::MAX;
        list(root, "", usize::MAX, &mut folders, &mut names);
        Modules::from_names(names.iter().map(String::as_str))
    }

    /// Lists the `.hex` files in `dir` itself and in no folder below it:
    /// the modules of a file that is in no package. Only a package's
    /// `src/` is walked, as such a file may be in any folder, a home
    /// folder too.
    pub fn beside(dir: &Path) -> Modules {
        let mut names = Vec::new();
        let mut folders = 0;
        list(dir, "", 0, &mut folders, &mut names);
        Modules::from_names(names.iter().map(String::as_str))
    }

    /// The modules of the files `names`, each relative to the root.
    pub fn from_names<'a>(names: impl IntoIterator<Item = &'a str>) -> Modules {
        let mut names: Vec<&str> = names.into_iter().collect();
        names.sort_unstable();
        names.dedup();
        let mut modules = Modules::default();
        for name in names {
            modules.insert(name);
        }
        modules
    }

    /// Adds the file `name`, relative to the root, after those there.
    pub fn insert(&mut self, name: &str) {
        let mut parts: Vec<&str> = name.split('/').collect();
        let Some(stem) = parts.pop().and_then(|file| file.strip_suffix(".hex")) else {
            return;
        };
        if parts.contains(&"testdata") {
            return;
        }
        if renamed_test_file(name).is_some() {
            if !self.old_tests.iter().any(|file| file == name) {
                self.old_tests.push(name.to_string());
            }
            return;
        }
        let (stem, list) = match stem.strip_suffix(".test") {
            Some(tested) => (tested, &mut self.tests),
            None => (stem, &mut self.files),
        };
        let module = module_name(stem);
        if module.is_empty() {
            return;
        }
        let files = list.entry(module).or_default();
        if !files.iter().any(|file| file == name) {
            files.push(name.to_string());
        }
    }

    /// The file of the module `name`, relative to the root.
    pub fn file(&self, name: &str) -> Option<&str> {
        self.files.get(name)?.first().map(String::as_str)
    }

    /// The file of the tests of the module `name`, relative to the root.
    pub fn test_file(&self, name: &str) -> Option<&str> {
        self.tests.get(name)?.first().map(String::as_str)
    }

    /// The modules that have a file, in order.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.files.keys().map(String::as_str)
    }

    /// The modules that have tests, in order.
    pub fn tested(&self) -> impl Iterator<Item = &str> {
        self.tests.keys().map(String::as_str)
    }

    /// The first two files that both are the module `name`.
    pub fn twice(&self, name: &str) -> Option<(&str, &str)> {
        match self.files.get(name)?.as_slice() {
            [first, second, ..] => Some((first, second)),
            _ => None,
        }
    }

    /// The file named as test files were before that would be the module
    /// `name`, were it a module: `store_test.hex` for `Store_test`.
    pub fn old_test(&self, name: &str) -> Option<&str> {
        (self.old_tests.iter())
            .find(|file| module_name(file) == name)
            .map(String::as_str)
    }

    /// What to tell the user for every file named as test files were
    /// before, `x_test.hex`. `root` is where the files are, as it is
    /// shown: `src`.
    pub fn old_test_errors(&self, root: &Path) -> Vec<String> {
        let full = |file: &str| root.join(file).display().to_string();
        (self.old_tests.iter())
            .filter_map(|old| {
                let help = renamed_test_help(&full(&renamed_test_file(old)?));
                Some(format!(
                    "`{}` is neither a module nor a test file: {help}",
                    full(old)
                ))
            })
            .collect()
    }

    /// What to tell the user for every module name that two files give,
    /// and every module with two files of tests. `root` is where the
    /// files are, as it is shown: `src`.
    pub fn twice_errors(&self, root: &Path) -> Vec<String> {
        let full = |file: &str| root.join(file).display().to_string();
        let both = |list: &BTreeMap<String, Vec<String>>, what: &str| -> Vec<String> {
            (list.iter())
                .filter_map(|(name, files)| match files.as_slice() {
                    [first, second, ..] => Some(format!(
                        "`{}` and `{}` are both {what} `{name}`; {}",
                        full(first),
                        full(second),
                        twice_help(first, second, name)
                    )),
                    _ => None,
                })
                .collect()
        };
        let mut errors = both(&self.files, "the module");
        errors.extend(both(&self.tests, "the tests of the module"));
        errors
    }

    /// What is wrong with a test file that has no module beside it and whose
    /// name `mounts` gives to another package's module, or to a built-in one:
    /// nothing would run its tests.
    pub fn hidden_test_errors(&self, root: &Path, mounts: &Mounts) -> Vec<String> {
        let named = |name: &str| {
            (mounts.deps.iter())
                .find(|dep| dep.imported.iter().any(|(by, as_)| *by == 0 && as_ == name))
                .map(|dep| format!("the dependency `{}`", dep.key))
                .or_else(|| {
                    (mounts.built_in.iter())
                        .find(|given| given.package == 0 && given.name == name)
                        .map(|_| "a built-in module".to_string())
                })
        };
        (self.tests.iter())
            .filter(|(name, _)| !self.files.contains_key(*name))
            .filter_map(|(name, files)| {
                let (file, other) = (files.first()?, named(name)?);
                let stem = file.strip_suffix(".test.hex").unwrap_or(file);
                Some(format!(
                    "the tests in `{}` do not run: `{name}` is {other}; give the file another \
                     name, such as `{stem}_use.test.hex`",
                    root.join(file).display()
                ))
            })
            .collect()
    }

    /// The module whose name is `name` but for case and `_`.
    fn similar(&self, name: &str) -> Option<String> {
        let plain = |name: &str| name.replace('_', "").to_ascii_lowercase();
        let wanted = plain(name);
        self.names()
            .find(|module| *module != name && plain(module) == wanted)
            .map(str::to_string)
    }

    /// The folders the file of the module `name` is in.
    fn folders(&self, name: &str) -> Option<Vec<String>> {
        let mut parts: Vec<&str> = self.file(name)?.split('/').collect();
        parts.pop();
        Some(parts.into_iter().map(str::to_string).collect())
    }
}

/// The `.hex` files under `dir`, whose name from the root is `prefix`.
/// A link to a folder is not followed, so the walk ends. It goes `levels`
/// folders deep below `dir`, none when that is `0`, and opens at most
/// `folders` more folders, which it counts down.
fn list(dir: &Path, prefix: &str, levels: usize, folders: &mut usize, out: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() {
            if levels == 0 || *folders == 0 {
                continue;
            }
            let skipped = name.starts_with('.')
                || matches!(name, "testdata" | "target" | "node_modules")
                || entry.path().join("hex.toml").is_file();
            if !skipped {
                *folders -= 1;
                let prefix = format!("{prefix}{name}/");
                list(&entry.path(), &prefix, levels - 1, folders, out);
            }
        } else if name.ends_with(".hex") && (kind.is_file() || entry.path().is_file()) {
            out.push(format!("{prefix}{name}"));
        }
    }
}

/// How far below a file that is in no package a module it does not find
/// is looked for, to say why: this many folders deep, in at most this many
/// folders. It is for the message alone, and so it is small.
const BELOW_LEVELS: usize = 2;
const BELOW_FOLDERS: usize = 200;

/// The modules in the folders below `dir` that a file in `dir` and in no
/// package does not see: what [`Modules::beside`] leaves out, as far as
/// [`BELOW_LEVELS`] and [`BELOW_FOLDERS`] go.
fn modules_below(dir: &Path) -> Modules {
    let mut names = Vec::new();
    let mut folders = BELOW_FOLDERS;
    list(dir, "", BELOW_LEVELS, &mut folders, &mut names);
    Modules::from_names(
        (names.iter())
            .map(String::as_str)
            .filter(|name| name.contains('/')),
    )
}

/// What two files with one module name are told: `first` and `second`
/// are both the module `module`.
pub fn twice_help(first: &str, second: &str, module: &str) -> String {
    let folder = |file: &str| {
        let mut parts: Vec<&str> = file.split('/').collect();
        parts.pop();
        parts.pop().map(module_name).unwrap_or_default()
    };
    let (a, b) = (folder(first), folder(second));
    let example = if a != b && !a.is_empty() {
        format!(", as in `{a}{module}.hex`")
    } else if a != b && !b.is_empty() {
        format!(", as in `{b}{module}.hex`")
    } else {
        String::new()
    };
    format!(
        "a module is named by its file alone, whatever folder the file is in; rename one of \
         the two files{example}"
    )
}

/// The file `file` of the modules under `root` as its package names it:
/// with `src/` when that is the root, as in `src/web/Http.hex`.
fn shown_in(root: &Path, file: &str) -> String {
    match root.file_name().and_then(|folder| folder.to_str()) {
        Some("src") => format!("src/{file}"),
        _ => file.to_string(),
    }
}

/// Whether `file` of the modules under `root` is one that `hex build` writes
/// for a `[native]` crate: only the package's `hex.toml` says that there is
/// one.
fn is_native_in(root: &Path, file: &str) -> bool {
    let manifest = || {
        let text = std::fs::read_to_string(root.parent()?.join("hex.toml")).ok()?;
        crate::manifest::parse_dependency(&text).ok()?.native
    };
    file == crate::native::FILE && root.ends_with("src") && manifest().is_some()
}

/// Loads modules from a directory on disk.
pub struct DirLoader {
    pub root: PathBuf,
    /// The program is a file in no package: its modules are the files in
    /// `root` itself, and no folder below is read.
    alone: bool,
    /// The files of `root`, listed when the first module is asked for.
    modules: Option<Modules>,
    /// The modules in the folders below `root`, which a program on its
    /// own does not see, listed when the first module is not found.
    below: Option<Modules>,
}

impl DirLoader {
    /// The modules of the files under `root`, the `src/` of a package, in
    /// whatever folder they are.
    pub fn new(root: PathBuf) -> DirLoader {
        DirLoader {
            root,
            alone: false,
            modules: None,
            below: None,
        }
    }

    /// The modules of a file in `root` that is in no package: the files
    /// beside it, and nothing below.
    pub fn beside(root: PathBuf) -> DirLoader {
        DirLoader {
            alone: true,
            ..DirLoader::new(root)
        }
    }

    fn modules(&mut self) -> &Modules {
        let (root, alone) = (&self.root, self.alone);
        self.modules.get_or_insert_with(|| match alone {
            true => Modules::beside(root),
            false => Modules::read(root),
        })
    }

    fn full(&self, file: &str) -> String {
        self.root.join(file).display().to_string()
    }
}

impl Loader for DirLoader {
    fn file(&mut self, path: &[String]) -> Option<(String, String)> {
        let [name] = path else {
            return None;
        };
        let file = self.modules().file(name)?.to_string();
        let full = self.root.join(file);
        let text = std::fs::read_to_string(&full).ok()?;
        Some((full.display().to_string(), text))
    }

    fn dir(&mut self, _: &[String]) -> bool {
        false
    }

    fn is_native(&mut self, path: &[String]) -> bool {
        let [name] = path else {
            return false;
        };
        let file = self.modules().file(name).map(str::to_string);
        !self.alone && file.is_some_and(|file| is_native_in(&self.root, &file))
    }

    fn shown_file(&mut self, path: &[String]) -> Option<String> {
        let [name] = path else {
            return None;
        };
        let file = self.modules().file(name)?.to_string();
        Some(shown_in(&self.root, &file))
    }

    fn test_file(&mut self, path: &[String]) -> Option<(String, String)> {
        let [name] = path else {
            return None;
        };
        let file = self.modules().test_file(name)?.to_string();
        let full = self.root.join(file);
        let text = std::fs::read_to_string(&full).ok()?;
        Some((full.display().to_string(), text))
    }

    fn twice(&mut self, path: &[String]) -> Option<(String, String)> {
        let [name] = path else {
            return None;
        };
        let (first, second) = self.modules().twice(name)?;
        let (first, second) = (first.to_string(), second.to_string());
        Some((self.full(&first), self.full(&second)))
    }

    fn folders(&mut self, path: &[String]) -> Option<Vec<String>> {
        let [name] = path else {
            return None;
        };
        self.modules().folders(name)
    }

    fn similar(&mut self, path: &[String]) -> Option<String> {
        let [name] = path else {
            return None;
        };
        self.modules().similar(name)
    }

    fn old_test(&mut self, path: &[String]) -> Option<String> {
        let [name] = path else {
            return None;
        };
        let file = self.modules().old_test(name)?.to_string();
        Some(self.full(&file))
    }

    fn below(&mut self, path: &[String]) -> Option<String> {
        let ([name], true) = (path, self.alone) else {
            return None;
        };
        let root = &self.root;
        let below = self.below.get_or_insert_with(|| modules_below(root));
        Some(root.join(below.file(name)?).display().to_string())
    }
}

/// Loads modules from memory, by relative file name such as
/// `net/Http.hex`; for tests and tools.
#[derive(Default)]
pub struct MemoryLoader {
    pub files: HashMap<String, String>,
}

impl MemoryLoader {
    fn modules(&self) -> Modules {
        Modules::from_names(self.files.keys().map(String::as_str))
    }
}

impl Loader for MemoryLoader {
    fn file(&mut self, path: &[String]) -> Option<(String, String)> {
        let [name] = path else {
            return None;
        };
        let file = self.modules().file(name)?.to_string();
        let text = self.files.get(&file)?.clone();
        Some((file, text))
    }

    fn dir(&mut self, _: &[String]) -> bool {
        false
    }

    fn shown_file(&mut self, path: &[String]) -> Option<String> {
        let [name] = path else {
            return None;
        };
        self.modules().file(name).map(str::to_string)
    }

    fn test_file(&mut self, path: &[String]) -> Option<(String, String)> {
        let [name] = path else {
            return None;
        };
        let file = self.modules().test_file(name)?.to_string();
        let text = self.files.get(&file)?.clone();
        Some((file, text))
    }

    fn twice(&mut self, path: &[String]) -> Option<(String, String)> {
        let [name] = path else {
            return None;
        };
        let modules = self.modules();
        let (first, second) = modules.twice(name)?;
        Some((first.to_string(), second.to_string()))
    }

    fn folders(&mut self, path: &[String]) -> Option<Vec<String>> {
        let [name] = path else {
            return None;
        };
        self.modules().folders(name)
    }

    fn similar(&mut self, path: &[String]) -> Option<String> {
        let [name] = path else {
            return None;
        };
        self.modules().similar(name)
    }

    fn old_test(&mut self, path: &[String]) -> Option<String> {
        let [name] = path else {
            return None;
        };
        self.modules().old_test(name).map(str::to_string)
    }
}

/// A dependency package mounted under one module name (D73, T103).
/// `src/Pool.hex` in that package is `Postgres.Pool` when `module` is
/// `Postgres`, and so is `src/db/Pool.hex`.
#[derive(Clone, Debug)]
pub struct DepRoot {
    /// The path its modules are loaded under: the module name a package
    /// gives it, or that name with `~2` when another package already has
    /// it (D80).
    pub module: String,
    /// The name its package has in the `hex.toml` that first declared it:
    /// `acme/postgres`.
    pub key: String,
    /// The dependency's `src/` directory.
    pub src: PathBuf,
    /// Not `0`: that is the program being built.
    pub package: u32,
    /// The packages that declare it, each with the module name its
    /// `hex.toml` gives it. Only those see it (D80).
    pub imported: Vec<(u32, String)>,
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
    /// The program's own `[build] tzdata` (T165, D170): no name, but what
    /// every build of the package puts in its binary, so it goes where
    /// the package's mounts go. A dependency's is not read.
    pub tzdata: bool,
    /// The program's own `[build] windows-console = false` (D403), which
    /// goes the same way.
    pub windowed: bool,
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
    /// The program is a file in no package: its modules are the files in
    /// `root` itself, and no folder below is read.
    alone: bool,
    /// The files of `root`, listed when the first module is asked for.
    own: Option<Modules>,
    /// The files of each dependency that was asked for a module, by its
    /// package id.
    of_deps: HashMap<u32, Modules>,
    /// The modules in the folders below `root`, which a program on its
    /// own does not see, listed when the first module is not found.
    below: Option<Modules>,
}

impl PackageLoader {
    /// The modules under `root`, the `src/` of a package, in whatever
    /// folder they are, with what `mounts` adds to them.
    pub fn new(root: PathBuf, mounts: &Mounts) -> PackageLoader {
        PackageLoader {
            root,
            deps: mounts.deps.clone(),
            built_in: mounts.built_in.clone(),
            alone: false,
            own: None,
            of_deps: HashMap::new(),
            below: None,
        }
    }

    /// The modules of a file in `root` that is in no package: the files
    /// beside it, and nothing below.
    pub fn beside(root: PathBuf) -> PackageLoader {
        PackageLoader {
            alone: true,
            ..PackageLoader::new(root, &Mounts::default())
        }
    }

    fn dep(&self, path: &[String]) -> Option<&DepRoot> {
        let first = path.first()?;
        self.deps.iter().find(|dep| &dep.module == first)
    }

    /// The modules of the program itself.
    pub fn modules(&mut self) -> &mut Modules {
        let (root, alone) = (&self.root, self.alone);
        self.own.get_or_insert_with(|| match alone {
            true => Modules::beside(root),
            false => Modules::read(root),
        })
    }

    /// The package that has the module at `path`: its files, its root,
    /// and the module's name in it. `None` for a path that names no
    /// single module, such as a dependency alone.
    fn place(&mut self, path: &[String]) -> Option<(&Modules, PathBuf, String)> {
        let dep = self.dep(path).map(|dep| (dep.package, dep.src.clone()));
        match (dep, path) {
            (Some((package, src)), [_, name]) => {
                let modules = (self.of_deps.entry(package)).or_insert_with(|| Modules::read(&src));
                Some((modules, src, name.clone()))
            }
            (None, [name]) => {
                let root = self.root.clone();
                Some((self.modules(), root, name.clone()))
            }
            _ => None,
        }
    }

    /// The file `path` is read from, for an editor that has that file
    /// open.
    pub fn module_path(&mut self, path: &[String]) -> Option<PathBuf> {
        let (modules, root, name) = self.place(path)?;
        Some(root.join(modules.file(&name)?))
    }

    /// The file of the module at `path` as its package names it, from the
    /// package's own folder: `src/web/Http.hex`.
    pub fn shown_file(&mut self, path: &[String]) -> Option<String> {
        let (modules, root, name) = self.place(path)?;
        let file = modules.file(&name)?;
        Some(shown_in(&root, file))
    }

    fn read(full: PathBuf) -> Option<(String, String)> {
        let text = std::fs::read_to_string(&full).ok()?;
        Some((full.display().to_string(), text))
    }
}

impl Loader for PackageLoader {
    fn file(&mut self, path: &[String]) -> Option<(String, String)> {
        PackageLoader::read(self.module_path(path)?)
    }

    fn dir(&mut self, path: &[String]) -> bool {
        match self.dep(path) {
            Some(dep) => path.len() == 1 && dep.src.is_dir(),
            None => false,
        }
    }

    fn is_native(&mut self, path: &[String]) -> bool {
        if self.alone {
            return false;
        }
        let Some((modules, root, name)) = self.place(path) else {
            return false;
        };
        (modules.file(&name)).is_some_and(|file| is_native_in(&root, file))
    }

    fn test_file(&mut self, path: &[String]) -> Option<(String, String)> {
        // A dependency's tests belong to that package, not to this run.
        if self.dep(path).is_some() {
            return None;
        }
        let (modules, root, name) = self.place(path)?;
        PackageLoader::read(root.join(modules.test_file(&name)?))
    }

    fn twice(&mut self, path: &[String]) -> Option<(String, String)> {
        let (modules, root, name) = self.place(path)?;
        let (first, second) = modules.twice(&name)?;
        let full = |file: &str| root.join(file).display().to_string();
        Some((full(first), full(second)))
    }

    fn folders(&mut self, path: &[String]) -> Option<Vec<String>> {
        let (modules, _, name) = self.place(path)?;
        modules.folders(&name)
    }

    fn similar(&mut self, path: &[String]) -> Option<String> {
        let (modules, _, name) = self.place(path)?;
        modules.similar(&name)
    }

    fn old_test(&mut self, path: &[String]) -> Option<String> {
        let (modules, root, name) = self.place(path)?;
        let file = modules.old_test(&name)?;
        Some(root.join(file).display().to_string())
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

    fn built_in_name(&mut self, importer: u32, module: &str) -> Option<String> {
        (self.built_in.iter())
            .find(|alias| alias.package == importer && alias.module == module)
            .map(|alias| alias.name.clone())
    }

    fn package_name(&mut self, package: u32) -> Option<String> {
        (self.deps.iter())
            .find(|dep| dep.package == package)
            .map(|dep| dep.key.clone())
    }

    fn shown_file(&mut self, path: &[String]) -> Option<String> {
        PackageLoader::shown_file(self, path)
    }

    fn below(&mut self, path: &[String]) -> Option<String> {
        let ([name], true) = (path, self.alone) else {
            return None;
        };
        let root = &self.root;
        let below = self.below.get_or_insert_with(|| modules_below(root));
        Some(root.join(below.file(name)?).display().to_string())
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
