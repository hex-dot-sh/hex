//! Files as text (`Fs`, D12, T50).
//!
//! Each function does its work and records how it went, which the stdlib
//! reads right after with [`hex_fs_status`] and [`hex_fs_problem`] to build
//! the `result` (see `lib/hex/Fs.hex`), so the runtime never builds Hex
//! values other than strings.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use crate::blocking::blocking_io;
use std::io::ErrorKind;
use std::ops::Bound;
use std::sync::Arc;

use crate::file::{failure, Failure};
use crate::value::{
    abi, array, holding, or_failed, text, texts, Any, Array, Borrowed, Call, Func, Holding, Items,
    Own, Text,
};

/// Worked.
const OK: i64 = 0;
/// `NotFound`: no such file, or no such directory on its path.
const NOT_FOUND: i64 = 1;
/// `PermissionDenied`.
const PERMISSION_DENIED: i64 = 2;
/// `Other`, described by the problem text.
const OTHER: i64 = 3;

thread_local! {
    /// How the last call went, and the text for `Other`.
    static LAST: RefCell<(i64, String)> = const { RefCell::new((OK, String::new())) };
}

/// Sets the outcome for this thread. Not inlined: a caller that waited
/// may be on another thread than before the wait, and must not keep the
/// address of the old thread's outcome.
#[inline(never)]
fn set_last(last: (i64, String)) {
    LAST.with(|l| *l.borrow_mut() = last);
}

fn record(path: &str, outcome: Result<(), std::io::Error>) {
    let last = match outcome {
        Ok(()) => (OK, String::new()),
        Err(e) => match e.kind() {
            ErrorKind::NotFound => (NOT_FOUND, String::new()),
            ErrorKind::PermissionDenied => (PERMISSION_DENIED, String::new()),
            _ => (OTHER, format!("{path}: {}", describe(&e))),
        },
    };
    set_last(last);
}

/// The problem of reading the file at `path` as text when it is not
/// UTF-8 (D13).
fn not_utf8(path: &str) -> String {
    format!("{path}: the file is not UTF-8 text")
}

/// The system's description of `e`, without Rust's `(os error 21)`.
pub(crate) fn describe(e: &std::io::Error) -> String {
    let text = e.to_string();
    match text.find(" (os error") {
        Some(end) => text[..end].to_string(),
        None => text,
    }
}

/// The text of the file at `path`, or `""` when it cannot be read; the
/// outcome goes to [`hex_fs_status`]. A file that is not UTF-8 is `Other`
/// (D13). The file is read as a blocking call, which holds up no other
/// task (T66).
#[abi]
pub fn hex_fs_read(path: &str) -> Own<Text> {
    let read = match crate::scope::context::<Memory>() {
        Some(memory) => memory.read(path),
        None => {
            let path = path.to_string();
            blocking_io(move || crate::dir::past_links(|| crate::held::read(path.as_ref())))
        }
    };
    // After the wait the task may be on another thread; the outcome is
    // recorded on the one it returns on, where `hex_fs_status` runs.
    match read {
        Ok(content) => match String::from_utf8(content) {
            Ok(content) => {
                record(path, Ok(()));
                text(&content)
            }
            Err(_) => {
                set_last((OTHER, not_utf8(path)));
                text("")
            }
        },
        Err(e) => {
            record(path, Err(e));
            text("")
        }
    }
}

fn write(path: &str, content: &[u8]) -> std::io::Result<()> {
    let mut file = crate::held::File::writing(std::fs::File::create(path)?);
    crate::system::will_write(&file);
    std::io::Write::write_all(&mut *file, content)
}

/// Writes `content` to the file at `path`, created or replaced; the
/// outcome goes to [`hex_fs_status`]. The write is a blocking call.
#[abi]
pub fn hex_fs_write(path: &str, content: &str) {
    let written = match crate::scope::context::<Memory>() {
        Some(memory) => memory.write(path, content.as_bytes()),
        None => {
            let (path, content) = (path.to_string(), content.as_bytes().to_vec());
            blocking_io(move || crate::dir::past_links(|| write(&path, &content)))
        }
    };
    record(path, written);
}

/// The bytes of the file at `path` (`Fs.readBytes`, T204a, D123), read as
/// a blocking call.
#[hex_ffi::export]
pub fn fs_read_bytes(path: &str) -> Result<hex_ffi::Bytes, Failure> {
    let read = match crate::scope::context::<Memory>() {
        Some(memory) => memory.read(path),
        None => {
            let path = path.to_string();
            blocking_io(move || crate::dir::past_links(|| crate::held::read(path.as_ref())))
        }
    };
    read.map(Into::into).map_err(|e| failure(path, &e))
}

/// Writes `content` to the file at `path`, created or replaced
/// (`Fs.writeBytes`), as a blocking call; gives the number of bytes.
#[hex_ffi::export]
pub fn fs_write_bytes(path: &str, content: &[u8]) -> Result<i64, Failure> {
    let len = content.len() as i64;
    let written = match crate::scope::context::<Memory>() {
        Some(memory) => memory.write(path, content),
        None => {
            let (path, content) = (path.to_string(), content.to_vec());
            blocking_io(move || crate::dir::past_links(|| write(&path, &content)))
        }
    };
    written.map(|()| len).map_err(|e| failure(path, &e))
}

/// How the last call went: 0 when it worked, then 1 for `NotFound`, 2 for
/// `PermissionDenied` and 3 for `Other`.
#[abi]
pub fn hex_fs_status() -> i64 {
    LAST.with(|l| l.borrow().0)
}

/// What went wrong in the last call, for `Other`: the path and the
/// system's description.
#[abi]
pub fn hex_fs_problem() -> Own<Text> {
    LAST.with(|l| text(&l.borrow().1))
}

/// The files of `Fs.withMemory` (stdlib §7, D49, T77): bytes by path,
/// since a `File` may write any (T160, D161), and the folders made with
/// `Fs.mkdir` (T204, D162). The scope that runs its function carries it,
/// so the `Fs` and `File` calls on that task, and on tasks it starts, use
/// it instead of the disk; other tasks never see it.
pub struct Memory(std::sync::Mutex<Tree>);

/// The bytes of a memory file. An open file holds them, and not the path, as
/// on the disk: once the file is removed, what it still reads and writes is
/// no longer in the tree.
#[derive(Clone, Default)]
pub struct Content(Arc<std::sync::Mutex<Vec<u8>>>);

impl Content {
    pub(crate) fn new(bytes: Vec<u8>) -> Content {
        Content(Arc::new(std::sync::Mutex::new(bytes)))
    }

    pub(crate) fn lock(&self) -> std::sync::MutexGuard<'_, Vec<u8>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// The memory files and folders, by [`key`]. No file is where a folder is,
/// or below another file.
#[derive(Default)]
pub struct Tree {
    pub files: BTreeMap<String, Content>,
    /// Folders made with `mkdir`. A folder also exists while a file or
    /// folder is below it (see [`Tree::is_dir`]).
    pub dirs: BTreeSet<String>,
}

impl Memory {
    /// Memory files with these paths and bytes.
    pub(crate) fn from_files(files: impl IntoIterator<Item = (String, Vec<u8>)>) -> Memory {
        let files = (files.into_iter())
            .map(|(p, b)| (key(&p), Content::new(b)))
            .collect();
        Memory(std::sync::Mutex::new(Tree {
            files,
            dirs: Default::default(),
        }))
    }

    pub(crate) fn lock(&self) -> std::sync::MutexGuard<'_, Tree> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The bytes of the file at `path`.
    fn read(&self, path: &str) -> std::io::Result<Vec<u8>> {
        let content = self.lock().file(&key(path))?;
        let bytes = content.lock().clone();
        Ok(bytes)
    }

    /// Makes or replaces the file at `path`.
    fn write(&self, path: &str, bytes: &[u8]) -> std::io::Result<()> {
        let content = self.lock().file_to_write(key(path))?;
        *content.lock() = bytes.to_vec();
        Ok(())
    }
}

/// `path` as the memory file system names it, tidied without the disk
/// (D162): no `.` parts, doubled `/` or `/` at the end, and `..` takes the
/// part before it away, whether that is there or not: there are no links here
/// that it could mean (D500). The root is `""`, or `"/"` for absolute paths.
pub(crate) fn key(path: &str) -> String {
    let is_whole = path.starts_with('/');
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." if parts.last().is_some_and(|last| *last != "..") => _ = parts.pop(),
            ".." if is_whole => {}
            part => parts.push(part),
        }
    }
    let joined = parts.join("/");
    if is_whole {
        format!("/{joined}")
    } else {
        joined
    }
}

/// The key of what is in the folder `dir` called `name`.
pub(crate) fn child(dir: &str, name: &str) -> String {
    match dir {
        "" => name.to_string(),
        "/" => format!("/{name}"),
        _ => format!("{dir}/{name}"),
    }
}

/// The folder that holds `key`, or `None` for a root.
pub(crate) fn parent(key: &str) -> Option<String> {
    match key.rsplit_once('/') {
        _ if key.is_empty() || key == "/" => None,
        Some(("", _)) => Some("/".to_string()),
        Some((dir, _)) => Some(dir.to_string()),
        None => Some(String::new()),
    }
}

impl Tree {
    /// What starts the keys of what is inside `dir`.
    fn prefix(dir: &str) -> String {
        match dir {
            "" | "/" => dir.to_string(),
            _ => format!("{dir}/"),
        }
    }

    /// The keys of the files and folders below `dir`, at any depth.
    pub(crate) fn below<'a>(&'a self, dir: &str) -> impl Iterator<Item = (&'a String, bool)> {
        let prefix = Self::prefix(dir);
        // Keys with one start stand together, so no others are looked at.
        let after = (Bound::Excluded(prefix.clone()), Bound::Unbounded);
        let relative = dir.is_empty();
        let known = move |k: &&String| !(relative && k.starts_with('/'));
        let start = prefix.clone();
        let files = (self.files.range(after.clone()).map(|(k, _)| k))
            .take_while(move |k| k.starts_with(&start))
            .filter(known)
            .map(|k| (k, false));
        let dirs = (self.dirs.range(after))
            .take_while(move |k| k.starts_with(&prefix))
            .filter(known)
            .map(|k| (k, true));
        files.chain(dirs)
    }

    /// Whether `key` is a folder: a root, one made with `mkdir`, or one
    /// with something below it.
    pub(crate) fn is_dir(&self, key: &str) -> bool {
        key.is_empty() || key == "/" || self.dirs.contains(key) || self.below(key).next().is_some()
    }

    /// Whether a file is where a folder on the way to `key` would be, which
    /// the disk answers with "Not a directory".
    pub(crate) fn is_below_file(&self, key: &str) -> bool {
        std::iter::successors(parent(key), |dir| parent(dir))
            .any(|dir| self.files.contains_key(&dir))
    }

    /// The error of the disk for `key`, where nothing is.
    pub(crate) fn absent(&self, key: &str) -> std::io::Error {
        crate::dir::os(if self.is_below_file(key) {
            libc::ENOTDIR
        } else {
            libc::ENOENT
        })
    }

    /// The file at `key`, or the error the disk gives for reading it.
    pub(crate) fn file(&self, key: &str) -> std::io::Result<Content> {
        match self.files.get(key) {
            Some(content) => Ok(content.clone()),
            None if self.is_dir(key) => Err(crate::dir::os(libc::EISDIR)),
            None => Err(self.absent(key)),
        }
    }

    /// The file at `key`, made empty when it is not there: with no folder
    /// around it either (D162), but not where a folder is, or below a file.
    pub(crate) fn file_to_write(&mut self, key: String) -> std::io::Result<Content> {
        match self.file(&key) {
            Err(e) if e.kind() == ErrorKind::NotFound => {
                Ok(self.files.entry(key).or_default().clone())
            }
            found => found,
        }
    }

    /// The names in the folder `dir`, with whether each is a folder, in
    /// order.
    pub(crate) fn children(&self, dir: &str) -> BTreeMap<String, bool> {
        let skip = Self::prefix(dir).len();
        let mut names = BTreeMap::new();
        for (k, is_dir) in self.below(dir) {
            let rest = &k[skip..];
            let (name, deeper) = match rest.split_once('/') {
                Some((name, _)) => (name, true),
                None => (rest, is_dir),
            };
            let entry = names.entry(name.to_string()).or_insert(false);
            *entry |= deeper;
        }
        names
    }
}

/// A memory file system holding `texts[i]` at `paths[i]`.
#[abi]
pub fn hex_fs_memory_new(paths: Items<'_, Text>, texts: Items<'_, Text>) -> Own<Holding<Memory>> {
    // Of a path given twice, the last text.
    let files: BTreeMap<String, Vec<u8>> = (paths.iter().zip(texts.iter()))
        .map(|(path, text)| (path.to_string(), text.as_bytes().to_vec()))
        .collect();
    holding(Arc::new(Memory::from_files(files)))
}

/// Runs `closure`, through `call`, with `memory` as the files of the
/// running code; gives what the closure gives, or `Failed` when it
/// unwound, after which the stdlib unwinds on.
#[abi]
pub fn hex_fs_memory_run(
    memory: &Arc<Memory>,
    closure: Borrowed<'_, Func>,
    call: Call,
) -> Own<Any> {
    let scope = crate::scope::Cancel::with_context(memory.clone());
    or_failed(call.run_in(&scope, closure))
}

/// The paths of `memory`, in order.
#[abi]
pub fn hex_fs_memory_paths(memory: &Arc<Memory>) -> Own<Array<Text>> {
    texts(memory.lock().files.keys().map(String::as_str))
}

/// The texts of `memory`, in the order of its paths; bytes that are not
/// UTF-8 become U+FFFD.
#[abi]
pub fn hex_fs_memory_texts(memory: &Arc<Memory>) -> Own<Array<Text>> {
    let memory = memory.lock();
    let texts = memory.files.values();
    array(
        texts
            .map(|t| text(&String::from_utf8_lossy(&t.lock())))
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::object::{live_objects, test_lock};

    #[test]
    fn a_path_in_memory_is_that_of_its_file() {
        for (path, name) in [
            ("a/b", "a/b"),
            ("./a//b/", "a/b"),
            ("bin/../a/b", "a/b"),
            ("bin/x/../../a/./b", "a/b"),
            ("../a/../b", "../b"),
            ("../../a", "../../a"),
            ("a/..", ""),
            ("/a/../b", "/b"),
            ("/../b", "/b"),
            ("/a/..", "/"),
            ("a/...", "a/..."),
        ] {
            assert_eq!(key(path), name, "{path}");
        }
    }

    #[test]
    fn reads_writes_and_reports() {
        let _lock = test_lock();
        let live = live_objects();
        let dir = std::env::temp_dir().join(format!("hex-fs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a.txt");
        let path = file.to_str().unwrap();
        {
            let content = "héllo\n";
            hex_fs_write(path, content);
            assert_eq!(hex_fs_status(), OK);
            assert_eq!(&*hex_fs_read(path), "héllo\n");
            assert_eq!(hex_fs_status(), OK);

            let missing = &dir.join("none.txt");
            let missing = missing.to_str().unwrap();
            assert_eq!(&*hex_fs_read(missing), "");
            assert_eq!(hex_fs_status(), NOT_FOUND);

            let folder = dir.to_str().unwrap();
            drop(hex_fs_read(folder));
            assert_eq!(hex_fs_status(), OTHER);
            let problem = hex_fs_problem();
            assert!(problem.starts_with(dir.to_str().unwrap()), "{problem}");
            assert!(!problem.contains("os error"), "{problem}");

            std::fs::write(&file, [0xff, 0xfe]).unwrap();
            drop(hex_fs_read(path));
            assert_eq!(hex_fs_status(), OTHER);
            assert!(hex_fs_problem().ends_with(": the file is not UTF-8 text"));
        }
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(live_objects(), live);
    }

    #[test]
    fn reads_and_writes_bytes() {
        let dir = std::env::temp_dir().join(format!("hex-fs-bytes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a.bin");
        let path = file.to_str().unwrap();
        assert_eq!(fs_write_bytes(path, &[0, 0xff, 0x89]), Ok(3));
        assert_eq!(fs_read_bytes(path).unwrap().as_slice(), [0, 0xff, 0x89]);
        let missing = dir.join("none.bin");
        let missing = fs_read_bytes(missing.to_str().unwrap()).err().unwrap();
        assert_eq!(missing.code, NOT_FOUND);
        let folder = fs_read_bytes(dir.to_str().unwrap()).err().unwrap();
        assert_eq!(folder.code, OTHER);
        assert!(folder.message.starts_with(dir.to_str().unwrap()));
        let nested = dir.join("no/such.bin");
        let nested = fs_write_bytes(nested.to_str().unwrap(), b"x")
            .err()
            .unwrap();
        assert_eq!(nested.code, NOT_FOUND);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
