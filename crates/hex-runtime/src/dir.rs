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

/// What `look` finds at a path. While another link takes the place of one on
/// the way, the kernel fails for a moment though both lead to it: macOS with
/// `EINVAL`, for as long as the rename goes on. Linux on ext4 may read the
/// link that goes as an empty one, which leads to the folder that the link is
/// in (in 1 of 19,000 listings beside a loop of renames, from C too), so a
/// file is not found there: `ENOENT`. It looks again then; for a file that is
/// not there that is twice more on Linux.
pub(crate) fn past_links<T>(look: impl Fn() -> std::io::Result<T>) -> std::io::Result<T> {
    let (moment, mut again) = match std::env::consts::OS {
        "macos" => (libc::EINVAL, 100),
        "linux" => (libc::ENOENT, 2),
        _ => (0, 0),
    };
    loop {
        match look() {
            Err(e) if again > 0 && e.raw_os_error() == Some(moment) => {
                again -= 1;
                if moment == libc::EINVAL {
                    std::thread::yield_now();
                }
            }
            found => return found,
        }
    }
}

/// Makes the folder `path` and its parents, where there are none yet.
fn make_folders(path: &Path) -> std::io::Result<()> {
    past_links(|| match std::fs::create_dir_all(path) {
        // What is there was not seen to be a folder: `past_links`.
        Err(e) if e.kind() == ErrorKind::AlreadyExists => {
            match past_links(|| std::fs::metadata(path)) {
                Ok(meta) if meta.is_dir() => Ok(()),
                _ => Err(e),
            }
        }
        made => made,
    })
}

fn at(path: &Path) -> impl FnOnce(std::io::Error) -> Failed + '_ {
    move |e| (path.to_string_lossy().into_owned(), e)
}

fn done<T>(result: Result<T, Failed>) -> Result<T, Failure> {
    result.map_err(|(path, e)| failure(&path, &e))
}

/// Runs `work` on `path` as a blocking call; interrupted when the task is
/// cancelled before it was its turn, for the stdlib to unwind it.
fn on_disk<T: Send + 'static>(
    path: &str,
    work: impl FnOnce(&Path) -> Result<T, Failed> + Send + 'static,
) -> Result<T, Failure> {
    let owned = PathBuf::from(path);
    let interrupted = || Err((path.to_string(), ErrorKind::Interrupted.into()));
    done(blocking(move || work(&owned)).unwrap_or_else(interrupted))
}

/// Makes the folder `path`; with `recursive`, its parents too, and a folder
/// already there is no error.
#[export]
pub fn fs_mkdir(path: &str, recursive: i64) -> Result<i64, Failure> {
    let recursive = recursive != 0;
    if let Some(memory) = crate::scope::context::<Memory>() {
        return done(mkdir_in(&mut memory.lock(), path, recursive)).map(|()| 0);
    }
    on_disk(path, move |path| {
        let made = if recursive {
            make_folders(path)
        } else {
            past_links(|| std::fs::create_dir(path))
        };
        made.map_err(at(path))
    })
    .map(|()| 0)
}

/// The names in the folder `path`, by name.
#[export]
pub fn fs_read_dir(path: &str) -> Result<Vec<Entry>, Failure> {
    if let Some(memory) = crate::scope::context::<Memory>() {
        return done(read_dir_in(&memory.lock(), path));
    }
    on_disk(path, move |dir| {
        let mut entries = Vec::new();
        for entry in past_links(|| std::fs::read_dir(dir)).map_err(at(dir))? {
            let entry = entry.map_err(at(dir))?;
            let is_dir = match entry.file_type() {
                Ok(kind) => kind.is_dir(),
                // Some systems of files do not say what it is, and it is gone
                // by the time that they are asked.
                Err(e) if e.kind() == ErrorKind::NotFound => continue,
                // `/dev/fd` names descriptors that are closed by now.
                #[cfg(unix)]
                Err(e) if e.raw_os_error() == Some(libc::EBADF) => false,
                Err(e) => return Err(at(&entry.path())(e)),
            };
            entries.push(Entry {
                name: entry.file_name().to_string_lossy().into_owned(),
                dir: i64::from(is_dir),
            });
        }
        entries.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(entries)
    })
}

/// What `Fs.stat` gives (T216, D223): the size in bytes, the time of the
/// last change in milliseconds since the epoch, and whether it is a folder
/// (1), a file (0), or something else, such as a pipe (2).
#[record]
#[derive(Debug, PartialEq)]
pub struct Stat {
    pub size: i64,
    pub modified: i64,
    pub dir: i64,
}

impl Stat {
    pub(crate) fn of(meta: &std::fs::Metadata) -> Stat {
        let modified = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_millis() as i64);
        Stat {
            size: meta.len() as i64,
            modified,
            dir: match (meta.is_file(), meta.is_dir()) {
                (true, _) => 0,
                (_, true) => 1,
                _ => 2,
            },
        }
    }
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
                size: content.lock().len() as i64,
                modified: 0,
                dir: 0,
            }),
            None if tree.is_dir(&k) => Ok(Stat {
                size: 0,
                modified: 0,
                dir: 1,
            }),
            None => Err((path.to_string(), tree.absent(&k))),
        });
    }
    on_disk(path, move |path| {
        let meta = past_links(|| std::fs::metadata(path)).map_err(at(path))?;
        Ok(Stat::of(&meta))
    })
}

/// Whether nothing can be at a path that gives `e`: it goes through a file,
/// round and round through links, or is no path. Not so when the program has
/// too many files open, or the disk fails.
fn leads_nowhere(e: &std::io::Error) -> bool {
    #[cfg(unix)]
    let endless = e.raw_os_error() == Some(libc::ELOOP);
    #[cfg(not(unix))]
    let endless = false;
    let kinds = [
        ErrorKind::NotADirectory,
        ErrorKind::InvalidFilename,
        ErrorKind::InvalidInput,
    ];
    endless || kinds.contains(&e.kind())
}

/// `path` with every symlink and `.` and `..` resolved, which must be
/// there; one that leads nowhere is not found. Under `Fs.withMemory` there are no symlinks: the path as the
/// memory file system names it.
#[export]
pub fn fs_real_path(path: &str) -> Result<String, Failure> {
    if let Some(memory) = crate::scope::context::<Memory>() {
        let tree = memory.lock();
        let k = key(path);
        return done(if tree.files.contains_key(&k) || tree.is_dir(&k) {
            Ok(k)
        } else {
            Err((path.to_string(), tree.absent(&k)))
        });
    }
    on_disk(path, move |path| {
        past_links(|| std::fs::canonicalize(path))
            .map(|p| p.to_string_lossy().into_owned())
            .map_err(|e| match leads_nowhere(&e) {
                true => ErrorKind::NotFound.into(),
                false => e,
            })
            .map_err(at(path))
    })
}

/// Removes the file or symlink at `path`, or the folder with what is in
/// it when `recursive`.
#[export]
pub fn fs_remove(path: &str, recursive: i64) -> Result<i64, Failure> {
    let recursive = recursive != 0;
    if let Some(memory) = crate::scope::context::<Memory>() {
        return done(remove_in(&mut memory.lock(), path, recursive)).map(|()| 0);
    }
    on_disk(path, move |path| {
        let meta = past_links(|| std::fs::symlink_metadata(path)).map_err(at(path))?;
        if !meta.is_dir() {
            return past_links(|| std::fs::remove_file(path)).map_err(at(path));
        }
        if !recursive {
            return Err(at(path)(os(libc::EISDIR)));
        }
        remove_tree(path)
    })
    .map(|()| 0)
}

/// Removes the folder `dir` with what is in it: through open folders, as a
/// symlink that someone puts in the place of a folder meanwhile would lead
/// out of the tree (CVE-2022-21658 in Rust's own).
///
/// What someone else removes first is removed: a cleaner of old files may
/// be at work in the same tree, and macOS takes `._name` away with `name`
/// on a disk that has no place for what it keeps there.
#[cfg(unix)]
fn remove_tree(dir: &Path) -> Result<(), Failed> {
    // From the top again when the way back to it is lost.
    while !remove_below(dir)? {}
    past_links(|| or_gone(std::fs::remove_dir(dir))).map_err(at(dir))
}

/// `done`, or nothing to do as what it is about is not there any more.
fn or_gone<T: Default>(done: std::io::Result<T>) -> std::io::Result<T> {
    match done {
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(T::default()),
        done => done,
    }
}

/// Removes what is in the folder `dir`; `false` when someone else removed
/// the folder it was in, and there may be more elsewhere.
#[cfg(unix)]
fn remove_below(dir: &Path) -> Result<bool, Failed> {
    let mut path = dir.to_path_buf();
    let opened = past_links(|| or_gone(Descent::new(dir).map(Some)));
    let Some(mut tree) = opened.map_err(at(dir))? else {
        return Ok(true);
    };
    // No call for each level either, so that a tree may be as deep as it
    // likes.
    while let Some(name) = tree.next_name() {
        path.push(&name);
        let folder = tree.folder();
        let inside = match or_gone(Folder::open(Some(folder), &name).map(Some)) {
            Ok(Some(inner)) => {
                or_gone(tree.enter(inner, name).map(|()| true)).map_err(at(&path))?
            }
            Ok(None) => false,
            // A file or a symlink; and what may not be opened may be an
            // empty folder that can still be removed.
            Err(error) => {
                match or_gone(folder.remove(&name, false)) {
                    Ok(()) => {}
                    Err(_) if error.kind() == ErrorKind::PermissionDenied => {
                        or_gone(folder.remove(&name, true)).map_err(|_| at(&path)(error))?;
                    }
                    Err(_) if matches!(error.raw_os_error(), Some(libc::EMFILE | libc::ENFILE)) => {
                        return Err(at(&path)(error))
                    }
                    Err(error) => return Err(at(&path)(error)),
                }
                false
            }
        };
        if !inside {
            path.pop();
        }
        // Up from each folder that has nothing left.
        loop {
            match or_gone(tree.leave().map(Some)).map_err(at(&path))? {
                Some(Some(name)) => {
                    or_gone(tree.folder().remove(&name, true)).map_err(at(&path))?;
                    path.pop();
                }
                Some(None) => break,
                None => return Ok(false),
            }
        }
    }
    Ok(true)
}

/// How many of the folders down to where a [`Descent`] is stay open.
#[cfg(unix)]
const OPEN_FOLDERS: usize = 16;

/// A way down through open folders, from a tree's top to one inside it.
///
/// Only the last [`OPEN_FOLDERS`] of them are open, so that a deep tree
/// does not take a descriptor for each level. The way back to one above
/// them is through the `..` of the folder below it, which leads elsewhere
/// if someone has moved that folder: what it leads to must be the folder
/// that was open before, by its device and number.
#[cfg(unix)]
struct Descent(Vec<Level>);

#[cfg(unix)]
struct Level {
    folder: Opened,
    /// What is still to be looked at in it.
    names: std::vec::IntoIter<std::ffi::OsString>,
    /// Its name in the folder above.
    name: std::ffi::OsString,
}

#[cfg(unix)]
enum Opened {
    Now(Folder),
    /// It was, and this is the folder it must be again.
    Before((u64, u64)),
}

#[cfg(unix)]
impl Descent {
    fn new(dir: &Path) -> std::io::Result<Descent> {
        let mut tree = Descent(Vec::new());
        tree.enter(Folder::open(None, dir.as_os_str())?, Default::default())?;
        Ok(tree)
    }

    /// The folder it is in.
    fn folder(&self) -> &Folder {
        match self.0.last() {
            Some(Level {
                folder: Opened::Now(folder),
                ..
            }) => folder,
            _ => unreachable!("the last folder of a descent is open"),
        }
    }

    /// The next name in the folder it is in.
    fn next_name(&mut self) -> Option<std::ffi::OsString> {
        self.0.last_mut()?.names.next()
    }

    /// Goes down into `folder`, which has `name` in the one it is in.
    fn enter(&mut self, folder: Folder, name: std::ffi::OsString) -> std::io::Result<()> {
        let names = folder.names()?.into_iter();
        self.0.push(Level {
            folder: Opened::Now(folder),
            names,
            name,
        });
        if let Some(far) = self.0.len().checked_sub(OPEN_FOLDERS + 1) {
            let far = &mut self.0[far].folder;
            if let Opened::Now(folder) = far {
                *far = Opened::Before(folder.id()?);
            }
        }
        Ok(())
    }

    /// Goes up from the folder it is in when nothing is left in it, and
    /// gives its name in the one above, which can then remove it. `None`
    /// when something is left, or at the top.
    fn leave(&mut self) -> std::io::Result<Option<std::ffi::OsString>> {
        let [.., above, last] = &mut self.0[..] else {
            return Ok(None);
        };
        if last.names.len() > 0 {
            return Ok(None);
        }
        if let (Opened::Before(id), Opened::Now(folder)) = (&above.folder, &last.folder) {
            let up = Folder::open(Some(folder), "..".as_ref())?;
            if up.id()? != *id {
                return Err(std::io::Error::other("Moved while it was being removed"));
            }
            above.folder = Opened::Now(up);
        }
        Ok(self.0.pop().map(|level| level.name))
    }
}

#[cfg(windows)]
fn remove_tree(dir: &Path) -> Result<(), Failed> {
    let Some(entries) = or_gone(std::fs::read_dir(dir).map(Some)).map_err(at(dir))? else {
        return Ok(());
    };
    for entry in entries {
        let entry = entry.map_err(at(dir))?;
        let path = entry.path();
        if entry.file_type().map_err(at(&path))?.is_dir() {
            remove_tree(&path)?;
        } else {
            or_gone(std::fs::remove_file(&path)).map_err(at(&path))?;
        }
    }
    or_gone(std::fs::remove_dir(dir)).map_err(at(dir))
}

/// Copies the file, symlink or folder at `source` to `destination`, as
/// `fs.cp` with `recursive` and `force`: files there are replaced, folders
/// merged, and the parents of `destination` made.
#[export]
pub fn fs_copy(source: &str, destination: &str) -> Result<i64, Failure> {
    if let Some(memory) = crate::scope::context::<Memory>() {
        return done(copy_in(&mut memory.lock(), source, destination)).map(|()| 0);
    }
    let destination = PathBuf::from(destination);
    on_disk(source, move |source| {
        let meta = past_links(|| std::fs::symlink_metadata(source)).map_err(at(source))?;
        if meta.is_dir() {
            if inside(source, &destination) {
                return Err(at(&destination)(os(libc::EINVAL)));
            }
            return copy_tree(source, &destination);
        }
        if let Some(dir) = destination.parent().filter(|d| !d.as_os_str().is_empty()) {
            make_folders(dir).map_err(at(dir))?;
        }
        copy_one(source, &destination, meta.file_type())
    })
    .map(|()| 0)
}

/// Whether `destination` is the folder `source` or inside it, through
/// symlinks, and by whatever name: macOS has a second path to each folder
/// of the user, below `/System/Volumes/Data`. Copying there would never end.
fn inside(source: &Path, destination: &Path) -> bool {
    let (Ok(source), Ok(mut found)) = (real(source), real(Path::new("."))) else {
        return false;
    };
    go_to(&mut found, destination, &mut 40);
    found.starts_with(&source) || found.ancestors().any(|up| same_folder(up, &source))
}

/// The path of what is there, through symlinks.
fn real(path: &Path) -> std::io::Result<PathBuf> {
    past_links(|| path.canonicalize())
}

/// Goes from the folder `found` to `path`, part by part, as the system does
/// once the folders that are missing are made: `..` after one of them leads
/// back to the one it is in. A symlink to something that is not there leads
/// there too, as macOS makes the folder it names (D482); no more than `links`
/// of these.
fn go_to(found: &mut PathBuf, path: &Path, links: &mut u32) {
    use std::path::Component;
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                found.pop();
            }
            Component::Prefix(_) | Component::RootDir | Component::Normal(_) => {
                found.push(part);
                if let Ok(there) = real(found) {
                    *found = there;
                } else if let Ok(to) = std::fs::read_link(&found) {
                    if *links > 0 {
                        *links -= 1;
                        found.pop();
                        go_to(found, &to, links);
                    }
                }
            }
        }
    }
}

/// Whether two paths are one folder.
#[cfg(unix)]
fn same_folder(a: &Path, b: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    match (std::fs::metadata(a), std::fs::metadata(b)) {
        (Ok(a), Ok(b)) => (a.dev(), a.ino()) == (b.dev(), b.ino()),
        _ => false,
    }
}

#[cfg(not(unix))]
fn same_folder(a: &Path, b: &Path) -> bool {
    a == b
}

/// Copies the folder `source` with what is in it to `destination`. Each
/// folder is read to its end before one inside it is opened, so a deep tree
/// takes no more descriptors, and no more stack, than a flat one.
fn copy_tree(source: &Path, destination: &Path) -> Result<(), Failed> {
    let mut left = vec![(source.to_path_buf(), destination.to_path_buf())];
    while let Some((source, destination)) = left.pop() {
        match past_links(|| std::fs::symlink_metadata(&destination)) {
            Ok(meta) if !meta.is_dir() => return Err(at(&destination)(os(libc::ENOTDIR))),
            Ok(_) => {}
            Err(e) if e.kind() == ErrorKind::NotFound => {
                make_folders(&destination).map_err(at(&destination))?
            }
            Err(e) => return Err(at(&destination)(e)),
        }
        for entry in past_links(|| std::fs::read_dir(&source)).map_err(at(&source))? {
            let entry = entry.map_err(at(&source))?;
            let (from, to) = (entry.path(), destination.join(entry.file_name()));
            let kind = entry.file_type().map_err(at(&from))?;
            if kind.is_dir() {
                left.push((from, to));
            } else {
                copy_one(&from, &to, kind)?;
            }
        }
    }
    Ok(())
}

/// Copies a file, or a symlink as a symlink, over what is at `to`, unless
/// that is a folder. A named pipe or a socket is refused, as Node does:
/// reading a pipe that nobody writes to never ends (D479).
fn copy_one(from: &Path, to: &Path, kind: std::fs::FileType) -> Result<(), Failed> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::FileTypeExt;
        for (is, what) in [
            (kind.is_fifo(), "a named pipe"),
            (kind.is_socket(), "a socket"),
        ] {
            if is {
                let refused = format!("cannot copy {what}");
                return Err(at(from)(std::io::Error::other(refused)));
            }
        }
    }
    let there = past_links(|| std::fs::symlink_metadata(to));
    if there.as_ref().is_ok_and(|m| m.is_dir()) {
        return Err(at(to)(os(libc::EISDIR)));
    }
    // What is copied over goes first, and would be the file itself; a
    // symlink over another one loses neither what they lead to.
    let link = kind.is_symlink() && there.as_ref().is_ok_and(|m| m.is_symlink());
    if there.is_ok() && !link && same_file(from, to) {
        return Err(at(to)(os(libc::EINVAL)));
    }
    if kind.is_symlink() {
        let target = past_links(|| std::fs::read_link(from)).map_err(at(from))?;
        if there.is_ok() {
            past_links(|| std::fs::remove_file(to)).map_err(at(to))?;
        }
        #[cfg(unix)]
        let made = past_links(|| std::os::unix::fs::symlink(&target, to));
        // Windows has two kinds, by what the link leads to.
        #[cfg(windows)]
        let made = match std::fs::metadata(from).is_ok_and(|m| m.is_dir()) {
            true => std::os::windows::fs::symlink_dir(target, to),
            false => std::os::windows::fs::symlink_file(target, to),
        };
        return made.map_err(at(to));
    }
    #[cfg(unix)]
    if past_links(|| std::fs::metadata(to)).is_ok_and(|m| !m.is_file()) {
        crate::system::ignore_sigpipe();
    }
    past_links(|| crate::held::copy(from, to)).map_err(at(to))
}

/// Whether two paths lead to one file, also by a symlink or a second name.
fn same_file(a: &Path, b: &Path) -> bool {
    #[cfg(unix)]
    let id = |path: &Path| {
        use std::os::unix::fs::MetadataExt;
        past_links(|| std::fs::metadata(path)).map(|m| (m.dev(), m.ino()))
    };
    #[cfg(windows)]
    let id = |path: &Path| path.canonicalize();
    matches!((id(a), id(b)), (Ok(a), Ok(b)) if a == b)
}

/// The memory file system's side of each call (D162). A failure has the path
/// as it was given, with the way down from it for what is inside a folder.
fn failed(path: &str, code: i32) -> Failed {
    (path.to_string(), os(code))
}

/// The path of what is at `rest` below `path`, as the disk's side names it.
fn beneath(path: &str, rest: &str) -> String {
    Path::new(path).join(rest).to_string_lossy().into_owned()
}

fn mkdir_in(tree: &mut Tree, path: &str, recursive: bool) -> Result<(), Failed> {
    let k = key(path);
    if tree.files.contains_key(&k) || (tree.is_dir(&k) && !recursive) {
        return Err(failed(path, libc::EEXIST));
    }
    if tree.is_dir(&k) {
        return Ok(());
    }
    let up = parent(&k).unwrap_or_default();
    if tree.is_below_file(&k) || (!recursive && !tree.is_dir(&up)) {
        return Err((path.to_string(), tree.absent(&k)));
    }
    make_dirs(tree, &k);
    Ok(())
}

/// Adds the folder `k` and its parents, none of which is a file.
fn make_dirs(tree: &mut Tree, k: &str) {
    let dirs = std::iter::successors(Some(k.to_string()), |dir| parent(dir));
    tree.dirs
        .extend(dirs.take_while(|dir| !dir.is_empty() && dir != "/"));
}

fn read_dir_in(tree: &Tree, path: &str) -> Result<Vec<Entry>, Failed> {
    let k = key(path);
    if tree.files.contains_key(&k) {
        return Err(failed(path, libc::ENOTDIR));
    }
    if !tree.is_dir(&k) {
        return Err((path.to_string(), tree.absent(&k)));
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
        return Err((path.to_string(), tree.absent(&k)));
    }
    if !recursive {
        return Err(failed(path, libc::EISDIR));
    }
    if k.is_empty() || k == "/" {
        return Err(failed(path, libc::EINVAL));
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
    if tree.files.contains_key(&from) {
        return copy_file(tree, &from, &to, destination);
    }
    if !tree.is_dir(&from) {
        return Err((source.to_string(), tree.absent(&from)));
    }
    let root = from.is_empty() || from == "/";
    if root || to == from || to.starts_with(&format!("{from}/")) {
        return Err(failed(destination, libc::EINVAL));
    }
    if tree.files.contains_key(&to) || tree.is_below_file(&to) {
        return Err(failed(destination, libc::ENOTDIR));
    }
    make_dirs(tree, &to);
    let skip = from.len() + 1;
    let below: Vec<(String, bool)> = tree.below(&from).map(|(p, d)| (p.clone(), d)).collect();
    for (p, is_dir) in below {
        let rest = &p[skip..];
        let target = child(&to, rest);
        // The folder of this one, or one around it, may be a file in the
        // destination, also where `below` has only what is in the folder.
        let way = std::iter::successors(Some(target.clone()), |k| parent(k));
        let folders = way.skip(usize::from(!is_dir));
        if let Some(file) = folders.filter(|k| tree.files.contains_key(k)).last() {
            let inside = file.strip_prefix(&to).unwrap_or_default();
            let inside = inside.trim_start_matches('/');
            return Err(failed(&beneath(destination, inside), libc::ENOTDIR));
        }
        if is_dir {
            tree.dirs.insert(target);
        } else {
            copy_file(tree, &p, &target, &beneath(destination, rest))?;
        }
    }
    Ok(())
}

/// Copies the file `from` over what is at `to`, which failures call `path`:
/// into the file there, if one is, so that who has it open sees it.
fn copy_file(tree: &mut Tree, from: &str, to: &str, path: &str) -> Result<(), Failed> {
    if from == to {
        return Err(failed(path, libc::EINVAL));
    }
    if tree.is_dir(to) {
        return Err(failed(path, libc::EISDIR));
    }
    if let Some(up) = parent(to) {
        // The disk makes the folder first, and names it when it cannot.
        let folder = || match Path::new(path).parent() {
            Some(dir) => dir.to_string_lossy().into_owned(),
            None => up.clone(),
        };
        if tree.files.contains_key(&up) {
            return Err(failed(&folder(), libc::EEXIST));
        }
        if tree.is_below_file(&up) {
            return Err(failed(&folder(), libc::ENOTDIR));
        }
        make_dirs(tree, &up);
    }
    let bytes = tree.files[from].lock().clone();
    let content = tree.files.entry(to.to_string()).or_default();
    *content.lock() = bytes;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fs::Content;

    fn names(entries: &[Entry]) -> Vec<(&str, i64)> {
        entries.iter().map(|e| (e.name.as_str(), e.dir)).collect()
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_of_descriptors_is_listed() {
        // Attack round 47: one of them was closed when it was looked at.
        let names = fs_read_dir("/dev/fd").unwrap();
        assert!(names.iter().any(|entry| entry.name == "1"), "{names:?}");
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
        // By way of a folder that is not there, which would be made first
        // (D481): it went on until the path was too long.
        for into in [
            "a/new/../y",
            "none/../a/y",
            "a/new/../../a",
            "a/n/m/../../b/y",
        ] {
            assert_eq!(fs_copy(&p("a"), &p(into)).err().unwrap().code, 3, "{into}");
        }
        let there = |path: &str| Path::new(&p(path)).exists();
        assert!(!there("a/new") && !there("none") && !there("a/n"));
        // By a link to a folder inside it that is not there (D482): macOS
        // makes it where the link has a `/` after it.
        std::os::unix::fs::symlink("a/new", p("out")).unwrap();
        std::os::unix::fs::symlink("round", p("round")).unwrap();
        for into in ["out/", "out", "out/m", "out/../m", "round/m"] {
            assert_eq!(fs_copy(&p("a"), &p(into)).err().unwrap().code, 3, "{into}");
        }
        assert!(!there("a/new") && !there("a/m"));
        assert_eq!(fs_copy(&p("a"), &p("new/../a/../beside")), Ok(0));
        assert!(there("beside/z.txt"));
        let into = fs_copy(&p("a"), &p("a/b/again")).err().unwrap();
        assert_eq!((into.code, into.path), (3, p("a/b/again")));
        // By the second path that macOS has to it (attack round 24).
        #[cfg(target_os = "macos")]
        {
            let real = std::fs::canonicalize(p("a")).unwrap();
            let second = format!("/System/Volumes/Data{}/b/again", real.display());
            assert_eq!(fs_copy(&p("a"), &second).err().unwrap().code, 3);
            assert!(!Path::new(&p("a/b/again")).exists());
        }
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

    /// Makes `levels` folders one in the other below `top`, further down
    /// than a path can name, with an empty one beside each.
    #[cfg(unix)]
    fn deep(top: &Path, levels: usize) {
        std::fs::create_dir_all(top).unwrap();
        let mut folder = Folder::open(None, top.as_os_str()).unwrap();
        for _ in 0..levels {
            folder.make("d").unwrap();
            folder = Folder::open(Some(&folder), "d".as_ref()).unwrap();
            folder.make("e").unwrap();
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_link_that_another_replaces_leads_somewhere() {
        // macOS and Linux fail for a moment, while the rename goes on: the
        // file of a site was not found then, though it is there before and
        // after.
        use std::os::unix::fs::symlink;
        let root = std::env::temp_dir().join(format!("hex-dir-swap-{}", std::process::id()));
        let _ = remove_tree(&root);
        std::fs::create_dir_all(&root).unwrap();
        for name in ["one", "two"] {
            // The same in both: a call may see one, then the other.
            std::fs::create_dir_all(root.join(name).join("deep")).unwrap();
            for file in ["file", "made", "copy"] {
                std::fs::write(root.join(name).join(file), name).unwrap();
            }
        }
        symlink("one", root.join("link")).unwrap();
        let link = root.join("link").to_string_lossy().into_owned();
        let to = |name: &str| format!("{link}/{name}");
        let done = std::sync::atomic::AtomicBool::new(false);
        std::thread::scope(|s| {
            s.spawn(|| {
                for name in ["two", "one"].iter().cycle() {
                    if done.load(std::sync::atomic::Ordering::Relaxed) {
                        break;
                    }
                    symlink(name, root.join("next")).unwrap();
                    std::fs::rename(root.join("next"), root.join("link")).unwrap();
                }
            });
            let until = std::time::Instant::now() + std::time::Duration::from_secs(1);
            let mut failed = None;
            while failed.is_none() && std::time::Instant::now() < until {
                failed = (fs_real_path(&link).err())
                    .or_else(|| fs_stat(&link).err())
                    .or_else(|| crate::file::file_open(&to("file"), 5).err())
                    .or_else(|| crate::fs::fs_write_bytes(&to("made"), b"made").err())
                    .or_else(|| fs_mkdir(&to("deep"), 1).err())
                    .or_else(|| fs_copy(&to("file"), &to("copy")).err());
                // On Linux the folder itself may be the wrong one, whose
                // entries go meanwhile: `past_links`.
                if cfg!(target_os = "macos") {
                    let all = format!("{}/all", root.display());
                    failed = failed.or_else(|| fs_copy(&to(""), &all).err());
                }
            }
            done.store(true, std::sync::atomic::Ordering::Relaxed);
            assert_eq!(failed, None);
        });
        remove_tree(&root).unwrap();
    }

    /// Attack round 43 (D502): `Fs.remove` of a folder failed by a file
    /// that someone else had just removed, and left the rest.
    #[test]
    fn a_tree_that_another_removes_too_is_gone() {
        let root = std::env::temp_dir().join(format!("hex-dir-both-{}", std::process::id()));
        let _ = remove_tree(&root);
        for round in 0..20 {
            for folder in 0..10 {
                let folder = root.join(format!("s{folder}"));
                std::fs::create_dir_all(&folder).unwrap();
                for file in 0..30 {
                    std::fs::write(folder.join(format!("f{file}")), "x").unwrap();
                }
            }
            #[cfg(unix)]
            deep(&root.join("deep"), 2 * OPEN_FOLDERS);
            std::thread::scope(|s| {
                let all = [(); 3].map(|()| s.spawn(|| remove_tree(&root)));
                for done in all {
                    let done = done.join().unwrap();
                    assert!(done.is_ok(), "{round}: {done:?}");
                }
            });
            assert!(!root.exists(), "{round}");
        }
    }

    #[test]
    fn a_deep_tree_is_removed_with_few_folders_open() {
        let root = std::env::temp_dir().join(format!("hex-dir-deep-{}", std::process::id()));
        let _ = remove_tree(&root);
        deep(&root, 400);
        let mut tree = Descent::new(&root).unwrap();
        for _ in 0..400 {
            let inner = Folder::open(Some(tree.folder()), "d".as_ref()).unwrap();
            tree.enter(inner, "d".into()).unwrap();
        }
        let open = |tree: &Descent| {
            let now = |level: &&Level| matches!(level.folder, Opened::Now(_));
            tree.0.iter().filter(now).count()
        };
        assert_eq!(open(&tree), OPEN_FOLDERS);
        drop(tree);
        assert_eq!(fs_remove(&root.to_string_lossy(), 1), Ok(0));
        assert!(!root.exists());
    }

    /// The way back up is through `..`, so a folder that someone moves
    /// meanwhile must not lead the removal to where it is now.
    #[cfg(unix)]
    #[test]
    fn a_folder_moved_out_of_a_tree_does_not_lead_out_of_it() {
        let root = std::env::temp_dir().join(format!("hex-dir-moved-{}", std::process::id()));
        let _ = remove_tree(&root);
        deep(&root.join("tree"), OPEN_FOLDERS + 4);
        std::fs::create_dir_all(root.join("kept/d")).unwrap();
        let mut tree = Descent::new(&root.join("tree")).unwrap();
        for _ in 0..OPEN_FOLDERS + 4 {
            let inner = Folder::open(Some(tree.folder()), "d".as_ref()).unwrap();
            tree.enter(inner, "d".into()).unwrap();
        }
        // The highest folder that is still open, and the one it was in.
        let moved = root.join("tree").join("d/".repeat(5));
        std::fs::rename(moved, root.join("kept/d")).unwrap();
        let left = loop {
            tree.0.last_mut().unwrap().names = Vec::new().into_iter();
            match tree.leave() {
                Ok(Some(_)) => {}
                end => break end,
            }
        };
        assert_eq!(tree.0.len(), 6);
        assert_eq!(
            left.unwrap_err().to_string(),
            "Moved while it was being removed"
        );
        assert_eq!(fs_remove(&root.to_string_lossy(), 1), Ok(0));
    }

    #[test]
    fn folders_in_memory() {
        let mut tree = Tree::default();
        for (path, bytes) in [
            ("logs/a.gz", b"a"),
            ("logs/old/b.txt", b"b"),
            ("top.txt", b"t"),
        ] {
            tree.files.insert(path.into(), Content::new(bytes.to_vec()));
        }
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
        assert_eq!(*tree.files["x/y/logs/old/b.txt"].lock(), b"b");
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

    /// Folders and files in each other's way: the same steps, with the same
    /// answers, on the disk and in memory.
    #[test]
    fn memory_folders_act_as_disk_folders() {
        let root = std::env::temp_dir().join(format!("hex-dir-same-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("top/dir/sub")).unwrap();
        std::fs::create_dir_all(root.join("top/src")).unwrap();
        for path in ["top/file", "top/dir/x", "top/src/a", "top/src/sub"] {
            std::fs::write(root.join(path), path).unwrap();
        }
        let p = |s: &str| root.join(s).to_string_lossy().into_owned();
        let mut tree = Tree::default();
        make_dirs(&mut tree, &p("top/dir/sub"));
        for path in ["top/file", "top/dir/x", "top/src/a", "top/src/sub"] {
            let content = Content::new(path.as_bytes().to_vec());
            tree.files.insert(p(path), content);
        }
        let same = |disk: Result<i64, Failure>, memory: Result<(), Failed>| {
            assert_eq!(disk, done(memory.map(|()| 0)));
        };
        for path in [
            "top/file/x",
            "top/file/x/y",
            "top/file",
            "top/./dir",
            "no/x",
        ] {
            let path = p(path);
            same(fs_mkdir(&path, 0), mkdir_in(&mut tree, &path, false));
        }
        for path in ["top/file/x", "top/./file/x/y", "top/file", "top/./dir"] {
            let path = p(path);
            same(fs_mkdir(&path, 1), mkdir_in(&mut tree, &path, true));
        }
        for path in [
            "top/file/x",
            "top/./file",
            "top/./no",
            "top/dir",
            "top/src/",
        ] {
            let path = p(path);
            assert_eq!(fs_read_dir(&path), done(read_dir_in(&tree, &path)));
        }
        for path in ["top/file/x", "top/./no", "top/./dir"] {
            let path = p(path);
            same(fs_remove(&path, 0), remove_in(&mut tree, &path, false));
        }
        for (from, to) in [
            ("top/file/x", "top/z"),
            ("top/./no", "top/z"),
            // A file onto itself would lose what it holds.
            ("top/file", "top/./file"),
            ("top/file", "top/./dir"),
            ("top/file", "top/file/x"),
            ("top/file", "top/file/x/y"),
            ("top/src", "top/./file"),
            ("top/src", "top/file/x"),
            ("top/src", "top/src/x"),
            // `src/sub` is a file and `dir/sub` a folder; then the other way.
            ("top/src", "top/./dir"),
            ("top/dir", "top/./src"),
        ] {
            let (from, to) = (p(from), p(to));
            same(fs_copy(&from, &to), copy_in(&mut tree, &from, &to));
        }
        assert_eq!(std::fs::read(p("top/file")).unwrap(), b"top/file");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Copying over a file empties it first, which must not be the file that
    /// is copied, by whatever name.
    #[cfg(unix)]
    #[test]
    fn a_file_is_not_copied_onto_itself() {
        let root = std::env::temp_dir().join(format!("hex-dir-self-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let p = |s: &str| root.join(s).to_string_lossy().into_owned();
        std::fs::write(p("a"), "a").unwrap();
        std::fs::hard_link(p("a"), p("second")).unwrap();
        std::os::unix::fs::symlink(p("a"), p("link")).unwrap();
        for (from, to) in [("a", "a"), ("a", "second"), ("a", "link"), ("link", "a")] {
            let failed = fs_copy(&p(from), &p(to)).err().unwrap();
            assert_eq!((failed.code, failed.path), (3, p(to)));
            assert_eq!(std::fs::read(p("a")).unwrap(), b"a");
        }
        assert_eq!(fs_copy(&p("link"), &p("link")), Ok(0));
        let _ = std::fs::remove_dir_all(&root);
    }
}
