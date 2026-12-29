//! Files as text (`Fs`, D12, T50).
//!
//! Each function does its work and records how it went, which the stdlib
//! reads right after with [`hex_fs_status`] and [`hex_fs_problem`] to build
//! the `result` (see `lib/hex/Fs.hex`), so the runtime never builds Hex
//! values other than strings.

use std::cell::RefCell;

use crate::blocking::blocking_io;
use std::io::ErrorKind;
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
    if let Some(memory) = crate::scope::context::<Memory>() {
        let found = memory.lock().files.get(&key(path)).cloned();
        let (last, content) = match found.map(String::from_utf8) {
            Some(Ok(content)) => ((OK, String::new()), content),
            Some(Err(_)) => ((OTHER, not_utf8(path)), String::new()),
            None => ((NOT_FOUND, String::new()), String::new()),
        };
        set_last(last);
        return text(&content);
    }
    let read = {
        let path = path.to_string();
        blocking_io(move || std::fs::read(path))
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

/// Writes `content` to the file at `path`, created or replaced; the
/// outcome goes to [`hex_fs_status`]. The write is a blocking call.
#[abi]
pub fn hex_fs_write(path: &str, content: &str) {
    if let Some(memory) = crate::scope::context::<Memory>() {
        memory
            .lock()
            .files
            .insert(key(path), content.as_bytes().to_vec());
        set_last((OK, String::new()));
        return;
    }
    let written = {
        let (path, content) = (path.to_string(), content.as_bytes().to_vec());
        blocking_io(move || std::fs::write(path, content))
    };
    record(path, written);
}

/// The bytes of the file at `path` (`Fs.readBytes`, T204a, D123), read as
/// a blocking call.
#[hex_ffi::export]
pub fn fs_read_bytes(path: &str) -> Result<hex_ffi::Bytes, Failure> {
    if let Some(memory) = crate::scope::context::<Memory>() {
        return match memory.lock().files.get(&key(path)) {
            Some(content) => Ok(content.clone().into()),
            None => Err(failure(path, &ErrorKind::NotFound.into())),
        };
    }
    let read = {
        let path = path.to_string();
        blocking_io(move || std::fs::read(path))
    };
    read.map(Into::into).map_err(|e| failure(path, &e))
}

/// Writes `content` to the file at `path`, created or replaced
/// (`Fs.writeBytes`), as a blocking call; gives the number of bytes.
#[hex_ffi::export]
pub fn fs_write_bytes(path: &str, content: &[u8]) -> Result<i64, Failure> {
    let len = content.len() as i64;
    if let Some(memory) = crate::scope::context::<Memory>() {
        memory.lock().files.insert(key(path), content.to_vec());
        return Ok(len);
    }
    let written = {
        let (path, content) = (path.to_string(), content.to_vec());
        blocking_io(move || std::fs::write(path, content))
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

/// The memory files and folders, by [`key`].
#[derive(Default)]
pub struct Tree {
    pub files: std::collections::BTreeMap<String, Vec<u8>>,
    /// Folders made with `mkdir`. A folder also exists while a file or
    /// folder is below it (see [`Tree::is_dir`]).
    pub dirs: std::collections::BTreeSet<String>,
}

impl Memory {
    /// Memory files with these paths and bytes.
    pub(crate) fn from_files(files: impl IntoIterator<Item = (String, Vec<u8>)>) -> Memory {
        let files = files.into_iter().map(|(p, b)| (key(&p), b)).collect();
        Memory(std::sync::Mutex::new(Tree {
            files,
            dirs: Default::default(),
        }))
    }

    pub(crate) fn lock(&self) -> std::sync::MutexGuard<'_, Tree> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// `path` as the memory file system names it, tidied without the disk
/// (D162): no `.` parts, doubled `/` or `/` at the end. The root is `""`,
/// or `"/"` for absolute paths. `..` is kept as it is.
pub(crate) fn key(path: &str) -> String {
    let parts: Vec<&str> = path
        .split('/')
        .filter(|p| !p.is_empty() && *p != ".")
        .collect();
    let joined = parts.join("/");
    if path.starts_with('/') {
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
        let relative = dir.is_empty();
        let inside = move |k: &&String| {
            k.starts_with(&prefix) && k.len() > prefix.len() && !(relative && k.starts_with('/'))
        };
        let files = self.files.keys().filter(inside.clone()).map(|k| (k, false));
        let dirs = self.dirs.iter().filter(inside).map(|k| (k, true));
        files.chain(dirs)
    }

    /// Whether `key` is a folder: a root, one made with `mkdir`, or one
    /// with something below it.
    pub(crate) fn is_dir(&self, key: &str) -> bool {
        key.is_empty() || key == "/" || self.dirs.contains(key) || self.below(key).next().is_some()
    }

    /// The names in the folder `dir`, with whether each is a folder, in
    /// order.
    pub(crate) fn children(&self, dir: &str) -> std::collections::BTreeMap<String, bool> {
        let skip = Self::prefix(dir).len();
        let mut names = std::collections::BTreeMap::new();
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
    let files: std::collections::BTreeMap<String, Vec<u8>> = (paths.iter().zip(texts.iter()))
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
    array(texts.map(|t| text(&String::from_utf8_lossy(t))).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::object::{live_objects, test_lock};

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
