//! Folders for `Fs` (stdlib §4, T204, D123, D162): `mkdir`, `readDir`,
//! `copy` and `remove`, as Node's `fs.mkdir`, `fs.readdir` with file
//! types, `fs.cp` and `fs.rm`.
//!
//! Each call is one blocking call (T66) on the disk, or works on the files
//! of `Fs.withMemory` when the task runs inside one. A failure inside a
//! folder that `copy` or `remove` walks names the entry it failed on.
//!
//! The functions are written with `hex-ffi`: `fs_mkdir` is the symbol
//! `hex_export_hex_runtime_fsMkdir`.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use hex_ffi::{export, record};

use crate::blocking::blocking;
use crate::file::{failure, Failure};
use crate::fs::{child, key, parent, Memory, Tree};
#[cfg(unix)]
use crate::system::Folder;

/// A name in a folder, and whether it is a folder (1) or not (0).
#[record]
#[derive(Debug, PartialEq)]
pub struct Entry {
    pub name: String,
    pub dir: i64,
}

/// A failure on a path.
type Failed = (String, std::io::Error);

/// The error of `code` (`libc::EISDIR`).
pub(crate) fn os(code: i32) -> std::io::Error {
    #[cfg(windows)]
    return crate::windows::error(code);
    #[cfg(not(windows))]
    std::io::Error::from_raw_os_error(code)
}

fn at(path: &Path) -> impl FnOnce(std::io::Error) -> Failed + '_ {
    move |e| (path.to_string_lossy().into_owned(), e)
}

fn done<T>(result: Result<T, Failed>) -> Result<T, Failure> {
    result.map_err(|(path, e)| failure(&path, &e))
}

/// Makes the folder `path`; with `recursive`, its parents too, and a folder
/// already there is no error.
#[export]
pub fn fs_mkdir(path: &str, recursive: i64) -> Result<i64, Failure> {
    let recursive = recursive != 0;
    if let Some(memory) = crate::scope::context::<Memory>() {
        return done(mkdir_in(&mut memory.lock(), path, recursive)).map(|()| 0);
    }
    let path = path.to_string();
    done(blocking(move || {
        let made = if recursive {
            std::fs::create_dir_all(&path)
        } else {
            std::fs::create_dir(&path)
        };
        made.map_err(at(Path::new(&path)))
    }))
    .map(|()| 0)
}

/// The names in the folder `path`, by name.
#[export]
pub fn fs_read_dir(path: &str) -> Result<Vec<Entry>, Failure> {
    if let Some(memory) = crate::scope::context::<Memory>() {
        return done(read_dir_in(&memory.lock(), path));
    }
    let path = path.to_string();
    done(blocking(move || {
        let dir = Path::new(&path);
        let mut entries = Vec::new();
        for entry in std::fs::read_dir(dir).map_err(at(dir))? {
            let entry = entry.map_err(at(dir))?;
            let kind = entry.file_type().map_err(at(&entry.path()))?;
            entries.push(Entry {
                name: entry.file_name().to_string_lossy().into_owned(),
                dir: i64::from(kind.is_dir()),
            });
        }
        entries.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(entries)
    }))
}

/// What `Fs.stat` gives (T216, D223): the size in bytes, the time of the
/// last change in milliseconds since the epoch, and whether it is a folder
/// (1) or not (0).
#[record]
#[derive(Debug, PartialEq)]
pub struct Stat {
    pub size: i64,
    pub modified: i64,
    pub dir: i64,
}

/// The size, time of change and kind of `path`, following symlinks. A file
/// of `Fs.withMemory` has a time of 0 (D223).
#[export]
pub fn fs_stat(path: &str) -> Result<Stat, Failure> {
    if let Some(memory) = crate::scope::context::<Memory>() {
        let tree = memory.lock();
        let k = key(path);
        return done(match tree.files.get(&k) {
            Some(content) => Ok(Stat {
                size: content.len() as i64,
                modified: 0,
                dir: 0,
            }),
            None if tree.is_dir(&k) => Ok(Stat {
                size: 0,
                modified: 0,
                dir: 1,
            }),
            None => Err(missing(&k)),
        });
    }
    let path = path.to_string();
    done(blocking(move || {
        let meta = std::fs::metadata(&path).map_err(at(Path::new(&path)))?;
        let modified = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_millis() as i64);
        Ok(Stat {
            size: meta.len() as i64,
            modified,
            dir: i64::from(meta.is_dir()),
        })
    }))
}

/// `path` with every symlink and `.` and `..` resolved, which must be
/// there. Under `Fs.withMemory` there are no symlinks: the path as the
/// memory file system names it.
#[export]
pub fn fs_real_path(path: &str) -> Result<String, Failure> {
    if let Some(memory) = crate::scope::context::<Memory>() {
        let tree = memory.lock();
        let k = key(path);
        return done(if tree.files.contains_key(&k) || tree.is_dir(&k) {
            Ok(k)
        } else {
            Err(missing(&k))
        });
    }
    let path = path.to_string();
    done(blocking(move || {
        std::fs::canonicalize(&path)
            .map(|p| p.to_string_lossy().into_owned())
            .map_err(at(Path::new(&path)))
    }))
}

/// Removes the file or symlink at `path`, or the folder with what is in
/// it when `recursive`.
#[export]
pub fn fs_remove(path: &str, recursive: i64) -> Result<i64, Failure> {
    let recursive = recursive != 0;
    if let Some(memory) = crate::scope::context::<Memory>() {
        return done(remove_in(&mut memory.lock(), path, recursive)).map(|()| 0);
    }
    let path = PathBuf::from(path);
    done(blocking(move || {
        let meta = std::fs::symlink_metadata(&path).map_err(at(&path))?;
        if !meta.is_dir() {
            return std::fs::remove_file(&path).map_err(at(&path));
        }
        if !recursive {
            return Err(at(&path)(os(libc::EISDIR)));
        }
        remove_tree(&path)
    }))
    .map(|()| 0)
}

/// Removes the folder `dir` with what is in it: through open folders, as a
/// symlink that someone puts in the place of a folder meanwhile would lead
/// out of the tree (CVE-2022-21658 in Rust's own).
#[cfg(unix)]
fn remove_tree(dir: &Path) -> Result<(), Failed> {
    let folder = Folder::open(None, dir.as_os_str()).map_err(at(dir))?;
    empty(folder, dir)?;
    std::fs::remove_dir(dir).map_err(at(dir))
}

/// Removes what is in `folder`, whose path is `dir`.
#[cfg(unix)]
fn empty(folder: Folder, dir: &Path) -> Result<(), Failed> {
    for name in folder.names().map_err(at(dir))? {
        let path = dir.join(&name);
        match Folder::open(Some(&folder), &name) {
            Ok(inner) => {
                empty(inner, &path)?;
                folder.remove(&name, true).map_err(at(&path))?;
            }
            // A file or a symlink; and what may not be opened may be an
            // empty folder that can still be removed.
            Err(error) => match folder.remove(&name, false) {
                Ok(()) => {}
                Err(_) if error.kind() == ErrorKind::PermissionDenied => {
                    folder.remove(&name, true).map_err(|_| at(&path)(error))?;
                }
                Err(_) if matches!(error.raw_os_error(), Some(libc::EMFILE | libc::ENFILE)) => {
                    return Err(at(&path)(error))
                }
                Err(error) => return Err(at(&path)(error)),
            },
        }
    }
    Ok(())
}

#[cfg(windows)]
fn remove_tree(dir: &Path) -> Result<(), Failed> {
    for entry in std::fs::read_dir(dir).map_err(at(dir))? {
        let entry = entry.map_err(at(dir))?;
        let path = entry.path();
        if entry.file_type().map_err(at(&path))?.is_dir() {
            remove_tree(&path)?;
        } else {
            std::fs::remove_file(&path).map_err(at(&path))?;
        }
    }
    std::fs::remove_dir(dir).map_err(at(dir))
}

/// Copies the file, symlink or folder at `source` to `destination`, as
/// `fs.cp` with `recursive` and `force`: files there are replaced, folders
/// merged, and the parents of `destination` made.
#[export]
pub fn fs_copy(source: &str, destination: &str) -> Result<i64, Failure> {
    if let Some(memory) = crate::scope::context::<Memory>() {
        return done(copy_in(&mut memory.lock(), source, destination)).map(|()| 0);
    }
    let (source, destination) = (PathBuf::from(source), PathBuf::from(destination));
    done(blocking(move || {
        let meta = std::fs::symlink_metadata(&source).map_err(at(&source))?;
        if meta.is_dir() {
            if inside(&source, &destination) {
                return Err(at(&destination)(os(libc::EINVAL)));
            }
            return copy_tree(&source, &destination);
        }
        if let Some(dir) = destination.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir).map_err(at(dir))?;
        }
        copy_one(&source, &destination, meta.file_type())
    }))
    .map(|()| 0)
}

/// Whether `destination` is the folder `source` or inside it, through
/// symlinks: copying there would never end.
fn inside(source: &Path, destination: &Path) -> bool {
    let Ok(source) = source.canonicalize() else {
        return false;
    };
    // The deepest part of `destination` that is there, then the rest.
    let mut rest = Vec::new();
    let mut there = destination;
    let found = loop {
        if let Ok(found) = there.canonicalize() {
            break found;
        }
        match (there.parent(), there.file_name()) {
            (Some(up), Some(name)) => {
                rest.push(name.to_owned());
                there = if up.as_os_str().is_empty() {
                    Path::new(".")
                } else {
                    up
                };
            }
            _ => return false,
        }
    };
    let full = rest.iter().rev().fold(found, |p, name| p.join(name));
    full.starts_with(&source)
}

fn copy_tree(source: &Path, destination: &Path) -> Result<(), Failed> {
    match std::fs::symlink_metadata(destination) {
        Ok(meta) if !meta.is_dir() => return Err(at(destination)(os(libc::ENOTDIR))),
        Ok(_) => {}
        Err(e) if e.kind() == ErrorKind::NotFound => {
            std::fs::create_dir_all(destination).map_err(at(destination))?
        }
        Err(e) => return Err(at(destination)(e)),
    }
    for entry in std::fs::read_dir(source).map_err(at(source))? {
        let entry = entry.map_err(at(source))?;
        let (from, to) = (entry.path(), destination.join(entry.file_name()));
        let kind = entry.file_type().map_err(at(&from))?;
        if kind.is_dir() {
            copy_tree(&from, &to)?;
        } else {
            copy_one(&from, &to, kind)?;
        }
    }
    Ok(())
}

/// Copies a file, or a symlink as a symlink, over what is at `to`, unless
/// that is a folder.
fn copy_one(from: &Path, to: &Path, kind: std::fs::FileType) -> Result<(), Failed> {
    let there = std::fs::symlink_metadata(to);
    if there.as_ref().is_ok_and(|m| m.is_dir()) {
        return Err(at(to)(os(libc::EISDIR)));
    }
    if kind.is_symlink() {
        let target = std::fs::read_link(from).map_err(at(from))?;
        if there.is_ok() {
            std::fs::remove_file(to).map_err(at(to))?;
        }
        #[cfg(unix)]
        let made = std::os::unix::fs::symlink(target, to);
        // Windows has two kinds, by what the link leads to.
        #[cfg(windows)]
        let made = match std::fs::metadata(from).is_ok_and(|m| m.is_dir()) {
            true => std::os::windows::fs::symlink_dir(target, to),
            false => std::os::windows::fs::symlink_file(target, to),
        };
        return made.map_err(at(to));
    }
    std::fs::copy(from, to).map(|_| ()).map_err(at(to))
}

/// The memory file system's side of each call, on keys (D162).
fn failed(key: &str, code: i32) -> Failed {
    (key.to_string(), os(code))
}

fn missing(key: &str) -> Failed {
    (key.to_string(), ErrorKind::NotFound.into())
}

fn mkdir_in(tree: &mut Tree, path: &str, recursive: bool) -> Result<(), Failed> {
    let k = key(path);
    if tree.files.contains_key(&k) || (tree.is_dir(&k) && !recursive) {
        return Err(failed(&k, libc::EEXIST));
    }
    if tree.is_dir(&k) {
        return Ok(());
    }
    if !recursive {
        let up = parent(&k).unwrap_or_default();
        if tree.files.contains_key(&up) {
            return Err(failed(&up, libc::ENOTDIR));
        }
        if !tree.is_dir(&up) {
            return Err(missing(&k));
        }
    }
    make_dirs(tree, &k)
}

/// Adds the folder `k` and its parents; a file in the way fails on `k`,
/// as `create_dir_all` does on the disk.
fn make_dirs(tree: &mut Tree, k: &str) -> Result<(), Failed> {
    let mut made = Vec::new();
    let mut at = Some(k.to_string());
    while let Some(dir) = at {
        if tree.files.contains_key(&dir) {
            let code = if dir == k {
                libc::EEXIST
            } else {
                libc::ENOTDIR
            };
            return Err(failed(k, code));
        }
        if dir.is_empty() || dir == "/" {
            break;
        }
        at = parent(&dir);
        made.push(dir);
    }
    tree.dirs.extend(made);
    Ok(())
}

fn read_dir_in(tree: &Tree, path: &str) -> Result<Vec<Entry>, Failed> {
    let k = key(path);
    if tree.files.contains_key(&k) {
        return Err(failed(&k, libc::ENOTDIR));
    }
    if !tree.is_dir(&k) {
        return Err(missing(&k));
    }
    Ok(tree
        .children(&k)
        .into_iter()
        .map(|(name, dir)| Entry {
            name,
            dir: i64::from(dir),
        })
        .collect())
}

fn remove_in(tree: &mut Tree, path: &str, recursive: bool) -> Result<(), Failed> {
    let k = key(path);
    if tree.files.remove(&k).is_some() {
        return Ok(());
    }
    if !tree.is_dir(&k) {
        return Err(missing(&k));
    }
    if !recursive {
        return Err(failed(&k, libc::EISDIR));
    }
    if k.is_empty() || k == "/" {
        return Err(failed(&k, libc::EINVAL));
    }
    let below: Vec<(String, bool)> = tree.below(&k).map(|(p, d)| (p.clone(), d)).collect();
    for (p, is_dir) in below {
        if is_dir {
            tree.dirs.remove(&p);
        } else {
            tree.files.remove(&p);
        }
    }
    tree.dirs.remove(&k);
    Ok(())
}

fn copy_in(tree: &mut Tree, source: &str, destination: &str) -> Result<(), Failed> {
    let (from, to) = (key(source), key(destination));
    if let Some(content) = tree.files.get(&from).cloned() {
        if tree.is_dir(&to) {
            return Err(failed(&to, libc::EISDIR));
        }
        if let Some(up) = parent(&to) {
            make_dirs(tree, &up)?;
        }
        tree.files.insert(to, content);
        return Ok(());
    }
    if !tree.is_dir(&from) {
        return Err(missing(&from));
    }
    let root = from.is_empty() || from == "/";
    if root || to == from || to.starts_with(&format!("{from}/")) {
        return Err(failed(&to, libc::EINVAL));
    }
    if tree.files.contains_key(&to) {
        return Err(failed(&to, libc::ENOTDIR));
    }
    make_dirs(tree, &to)?;
    let skip = from.len() + 1;
    let below: Vec<(String, bool)> = tree.below(&from).map(|(p, d)| (p.clone(), d)).collect();
    // Folders first, so a file never lands where a folder is meant to be.
    for (p, _) in below.iter().filter(|(_, d)| *d) {
        let target = child(&to, &p[skip..]);
        if tree.files.contains_key(&target) {
            return Err(failed(&target, libc::ENOTDIR));
        }
        tree.dirs.insert(target);
    }
    for (p, _) in below.iter().filter(|(_, d)| !*d) {
        let target = child(&to, &p[skip..]);
        if tree.is_dir(&target) {
            return Err(failed(&target, libc::EISDIR));
        }
        let content = tree.files[p].clone();
        tree.files.insert(target, content);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(entries: &[Entry]) -> Vec<(&str, i64)> {
        entries.iter().map(|e| (e.name.as_str(), e.dir)).collect()
    }

    #[test]
    fn folders_on_disk() {
        let root = std::env::temp_dir().join(format!("hex-dir-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let p = |s: &str| root.join(s).to_string_lossy().into_owned();

        assert_eq!(fs_mkdir(&p("a/b"), 0).err().unwrap().code, 1);
        assert_eq!(fs_mkdir(&p("a/b"), 1), Ok(0));
        assert_eq!(fs_mkdir(&p("a/b"), 1), Ok(0));
        let exists = fs_mkdir(&p("a/b"), 0).err().unwrap();
        assert_eq!((exists.code, exists.path), (3, p("a/b")));
        assert!(
            exists.message.ends_with(": File exists"),
            "{}",
            exists.message
        );
        std::fs::write(p("a/z.txt"), "z").unwrap();
        std::fs::write(p("a/b/c.txt"), "c").unwrap();
        std::os::unix::fs::symlink(p("a/b"), p("a/link")).unwrap();
        let entries = fs_read_dir(&p("a")).unwrap();
        assert_eq!(names(&entries), [("b", 1), ("link", 0), ("z.txt", 0)]);
        assert_eq!(fs_read_dir(&p("a/z.txt")).err().unwrap().code, 3);

        assert_eq!(fs_copy(&p("a"), &p("copy/of/a")), Ok(0));
        assert_eq!(std::fs::read(p("copy/of/a/b/c.txt")).unwrap(), b"c");
        assert!(std::fs::symlink_metadata(p("copy/of/a/link"))
            .unwrap()
            .is_symlink());
        // Again: files are replaced and folders merged.
        std::fs::write(p("a/b/c.txt"), "c2").unwrap();
        assert_eq!(fs_copy(&p("a"), &p("copy/of/a")), Ok(0));
        assert_eq!(std::fs::read(p("copy/of/a/b/c.txt")).unwrap(), b"c2");
        let into = fs_copy(&p("a"), &p("a/b/again")).err().unwrap();
        assert_eq!((into.code, into.path), (3, p("a/b/again")));
        assert_eq!(fs_copy(&p("a/z.txt"), &p("one/z.txt")), Ok(0));
        assert_eq!(fs_copy(&p("a/z.txt"), &p("a/b")).err().unwrap().code, 3);
        assert_eq!(fs_copy(&p("none"), &p("x")).err().unwrap().path, p("none"));

        let folder = fs_remove(&p("a/b"), 0).err().unwrap();
        assert!(
            folder.message.ends_with(": Is a directory"),
            "{}",
            folder.message
        );
        assert_eq!(fs_remove(&p("a/link"), 0), Ok(0));
        assert!(std::path::Path::new(&p("a/b/c.txt")).exists());
        assert_eq!(fs_remove(&p("a"), 1), Ok(0));
        assert_eq!(fs_remove(&p("a"), 1).err().unwrap().code, 1);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Removing walks through open folders and never by a path, where
    /// someone else may have put a symlink in the place of a folder.
    #[cfg(unix)]
    #[test]
    fn a_tree_is_removed_without_what_its_symlinks_lead_to() {
        use std::os::unix::fs::PermissionsExt;
        let root = std::env::temp_dir().join(format!("hex-dir-links-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let p = |s: &str| root.join(s);
        std::fs::create_dir_all(p("kept/deep")).unwrap();
        std::fs::write(p("kept/a.txt"), "a").unwrap();
        for depth in ["tree", "tree/x", "tree/x/y"] {
            std::fs::create_dir_all(p(depth)).unwrap();
            std::fs::write(p(depth).join("file"), "f").unwrap();
            std::os::unix::fs::symlink(p("kept"), p(depth).join("link")).unwrap();
            std::os::unix::fs::symlink("nowhere", p(depth).join("broken")).unwrap();
        }
        let _socket = std::os::unix::net::UnixListener::bind(p("tree/s")).unwrap();
        // Empty, and may not be read: it can be removed all the same.
        std::fs::create_dir(p("tree/shut")).unwrap();
        std::fs::set_permissions(p("tree/shut"), std::fs::Permissions::from_mode(0o000)).unwrap();

        let folder = Folder::open(None, p("tree").as_os_str()).unwrap();
        assert!(Folder::open(Some(&folder), "link".as_ref()).is_err());
        assert!(Folder::open(Some(&folder), "x".as_ref()).is_ok());
        assert!(Folder::open(None, p("tree/link").as_os_str()).is_err());

        let tree = p("tree").to_string_lossy().into_owned();
        assert_eq!(fs_remove(&tree, 1), Ok(0));
        assert!(!p("tree").exists());
        assert_eq!(std::fs::read(p("kept/a.txt")).unwrap(), b"a");
        assert!(p("kept/deep").is_dir());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn folders_in_memory() {
        let mut tree = Tree::default();
        tree.files.insert("logs/a.gz".into(), b"a".to_vec());
        tree.files.insert("logs/old/b.txt".into(), b"b".to_vec());
        tree.files.insert("top.txt".into(), b"t".to_vec());
        let entries = read_dir_in(&tree, "./logs/").unwrap();
        assert_eq!(names(&entries), [("a.gz", 0), ("old", 1)]);
        assert_eq!(
            names(&read_dir_in(&tree, ".").unwrap()),
            [("logs", 1), ("top.txt", 0)]
        );
        assert_eq!(read_dir_in(&tree, "nope").err().unwrap().0, "nope");
        assert_eq!(
            read_dir_in(&tree, "top.txt")
                .err()
                .unwrap()
                .1
                .raw_os_error(),
            Some(libc::ENOTDIR)
        );

        assert!(mkdir_in(&mut tree, "x/y", false).is_err());
        mkdir_in(&mut tree, "x/y", true).unwrap();
        mkdir_in(&mut tree, "x/y", true).unwrap();
        assert!(mkdir_in(&mut tree, "x/y", false).is_err());
        assert!(mkdir_in(&mut tree, "top.txt/z", true).is_err());
        assert_eq!(names(&read_dir_in(&tree, "x").unwrap()), [("y", 1)]);

        copy_in(&mut tree, "logs", "x/y/logs").unwrap();
        assert_eq!(tree.files["x/y/logs/old/b.txt"], b"b");
        assert!(copy_in(&mut tree, "logs", "logs/inner").is_err());
        copy_in(&mut tree, "top.txt", "deep/er/t.txt").unwrap();
        assert!(tree.is_dir("deep/er"));

        let folder = remove_in(&mut tree, "logs", false).err().unwrap();
        assert_eq!(folder.1.raw_os_error(), Some(libc::EISDIR));
        remove_in(&mut tree, "logs/a.gz", false).unwrap();
        remove_in(&mut tree, "x", true).unwrap();
        assert!(!tree.is_dir("x"));
        assert!(remove_in(&mut tree, "x", true).is_err());
        assert_eq!(
            tree.files.keys().collect::<Vec<_>>(),
            ["deep/er/t.txt", "logs/old/b.txt", "top.txt"]
        );
    }
}
