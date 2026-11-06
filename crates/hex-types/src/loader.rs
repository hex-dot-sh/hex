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
