//! The cache of compiled functions between Cranelift builds (T95, D69).
//!
//! Every function a build compiles, each generic instantiation among them,
//! is kept under a key computed from the function's IR after
//! monomorphization (so its types too), the target ISA and its flags, and
//! the `hex` that compiles it (D406). A rebuild translates and compiles
//! only the ones whose key is new. A key does not depend on where a
//! function or what it calls is numbered, so a change elsewhere in the
//! program leaves it as it was.
//!
//! The cache of one binary is one file, `target/cache/<binary>` at the
//! program's root (D69). Its header names the version of `hex`; a file
//! from another version, or one that cannot be read, counts as empty. The
//! file is rewritten through a rename, so a build that stops halfway
//! leaves the old one. A program's file ([`Cache::save`]) holds the
//! functions of the last build only, so it does not grow past the program.
//! The file of a workspace, which its members take turns in, also keeps the
//! functions the last build did not use, up to [`UNUSED_LIMIT`] bytes of
//! them ([`Cache::save_keeping`], T262, D310). The entries are in the file
//! most recently used first, and what does not fit is dropped from the end.
//!
//! A Cranelift build keeps its functions in the global cache instead
//! ([`Cache::global`], D464): one folder for every program on the machine,
//! one file per key. Builds read the keys they need, and write each new
//! one through a rename of its own, so builds of any project at the same
//! time lose nothing. The folder is kept under [`GLOBAL_LIMIT`] by
//! dropping the files used longest ago ([`trim`]). The files of programs
//! above stay for `--release`, whose cache holds units, not functions.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// The start of a cache file, with the format's version.
const MAGIC: &[u8; 8] = b"HEXCACH1";

/// What a cache file must have been written by.
fn header() -> String {
    format!(
        "hex {} {}-{}",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::ARCH,
        std::env::consts::OS
    )
}

type Key = [u8; 32];

/// How many bytes of functions that a build did not use a workspace's cache
/// keeps (D310); the ones it used are kept however many there are.
pub const UNUSED_LIMIT: usize = 32 << 20;

/// What an entry takes in a file, besides its blob: key and length.
const ENTRY_OVERHEAD: usize = 36;

/// How many bytes the global cache holds before [`trim`] drops the files
/// used longest ago (D464).
pub const GLOBAL_LIMIT: u64 = 1 << 30;

/// The start of a file of the global cache, with the format's version.
const ENTRY_MAGIC: &[u8; 8] = b"HEXFUNC1";

/// Compiled functions, by key, for one binary.
#[derive(Default)]
pub struct Cache {
    /// What the last build left.
    old: HashMap<Key, Vec<u8>>,
    /// The keys of `old` in the order of the file: the most recently used
    /// first.
    order: Vec<Key>,
    /// The keys of `old` this build used.
    used: RefCell<HashSet<Key>>,
    /// What this build compiled.
    new: HashMap<Key, Vec<u8>>,
    /// The folder of the global cache, when this is it: `old` is filled
    /// from it by [`Cache::fetch`], with the keys a build asks for.
    global: Option<PathBuf>,
}

impl Cache {
    /// An empty cache.
    pub fn new() -> Cache {
        Cache::default()
    }

    /// The cache in `path`; empty when there is none, or when it was
    /// written by another `hex` or cannot be read.
    pub fn load(path: &Path) -> Cache {
        let entries = std::fs::read(path)
            .ok()
            .and_then(|bytes| parse(&bytes))
            .unwrap_or_default();
        let mut old = HashMap::with_capacity(entries.len());
        let mut order = Vec::with_capacity(entries.len());
        for (key, blob) in entries {
            // A key twice (not in a file `hex` wrote) counts once.
            if old.insert(key, blob).is_none() {
                order.push(key);
            }
        }
        Cache {
            old,
            order,
            ..Cache::default()
        }
    }

    /// The global cache in `dir` (D464), which holds the functions of
    /// every program; nothing is read until [`Cache::fetch`].
    pub fn global(dir: &Path) -> Cache {
        Cache {
            global: Some(dir.to_path_buf()),
            ..Cache::default()
        }
    }

    /// Reads from the global cache what it has of `keys`, on up to
    /// `threads` threads; nothing for the cache of one program, which
    /// [`Cache::load`] read whole. A file that cannot be read, or is not
    /// whole, is not there.
    pub(crate) fn fetch(&mut self, keys: &[Key], threads: usize) {
        let Some(dir) = &self.global else {
            return;
        };
        let mut found: Vec<(Key, Option<Vec<u8>>)> = keys
            .iter()
            .filter(|key| !self.old.contains_key(*key))
            .map(|key| (*key, None))
            .collect();
        let now = SystemTime::now();
        crate::threads::each_on(threads, &mut found, |_, (key, blob)| {
            *blob = read_entry(&entry_path(dir, key), now);
        });
        for (key, blob) in found {
            if let Some(blob) = blob {
                self.old.insert(key, blob);
                self.order.push(key);
            }
        }
    }

    /// How many functions came from the cache.
    pub fn hits(&self) -> usize {
        self.used.borrow().len()
    }

    /// How many functions were compiled.
    pub fn misses(&self) -> usize {
        self.new.len()
    }

    /// Writes the functions this build used to `path`, unless they are
    /// exactly what the file holds already.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        self.write(path, None)
    }

    /// Writes the functions this build used to `path`, and after them as
    /// many of the others the file held as fit in `limit` bytes, the ones
    /// most recently written first (D310). A build that used what the file
    /// holds and compiled nothing leaves the file as it is.
    pub fn save_keeping(&self, path: &Path, limit: usize) -> std::io::Result<()> {
        self.write(path, Some(limit))
    }

    /// Writes what this build compiled to the global cache, each function
    /// in a file of its own; then, now and then, drops what was used
    /// longest ago ([`trim`]).
    pub fn save_global(&self, threads: usize) -> std::io::Result<()> {
        let Some(dir) = &self.global else {
            return Ok(());
        };
        if self.new.is_empty() {
            return Ok(());
        }
        let mut entries: Vec<(&Key, &Vec<u8>, std::io::Result<()>)> = self
            .new
            .iter()
            .map(|(key, blob)| (key, blob, Ok(())))
            .collect();
        crate::threads::each_on(threads, &mut entries, |_, (key, blob, written)| {
            *written = write_entry(&entry_path(dir, key), blob);
        });
        for (_, _, written) in entries {
            written?;
        }
        trim_now_and_then(dir, GLOBAL_LIMIT);
        Ok(())
    }

    fn write(&self, path: &Path, limit: Option<usize>) -> std::io::Result<()> {
        let used = self.used.borrow();
        // What this build used or compiled, by key: the same functions
        // give the same file.
        let mut front: Vec<(&Key, &Vec<u8>)> = self
            .old
            .iter()
            .filter(|(key, _)| used.contains(*key))
            .chain(self.new.iter())
            .collect();
        front.sort_by_key(|(key, _)| **key);
        // What it did not, in the order of the file, as far as `limit`
        // allows.
        let mut kept: Vec<(&Key, &Vec<u8>)> = Vec::new();
        let mut dropped = 0;
        if let Some(limit) = limit {
            let mut room = limit;
            for key in &self.order {
                if used.contains(key) || self.new.contains_key(key) {
                    continue;
                }
                let blob = &self.old[key];
                let size = ENTRY_OVERHEAD + blob.len();
                if size <= room && dropped == 0 {
                    room -= size;
                    kept.push((key, blob));
                } else {
                    // Once one is dropped, so are all after it.
                    dropped += 1;
                }
            }
        }
        if self.new.is_empty() && dropped == 0 && path.is_file() {
            let unchanged = match limit {
                None => used.len() == self.old.len(),
                Some(_) => front.len() + kept.len() == self.old.len(),
            };
            if unchanged {
                return Ok(());
            }
        }
        let entries: Vec<(&Key, &Vec<u8>)> = front.into_iter().chain(kept).collect();
        let header = header();
        let size: usize = entries
            .iter()
            .map(|(_, blob)| ENTRY_OVERHEAD + blob.len())
            .sum();
        let mut bytes = Vec::with_capacity(16 + header.len() + size);
        bytes.extend_from_slice(MAGIC);
        bytes.extend_from_slice(&(header.len() as u32).to_le_bytes());
        bytes.extend_from_slice(header.as_bytes());
        bytes.extend_from_slice(&(entries.len() as u32).to_le_bytes());
        for (key, blob) in entries {
            bytes.extend_from_slice(key);
            bytes.extend_from_slice(&(blob.len() as u32).to_le_bytes());
            bytes.extend_from_slice(blob);
        }
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let mut partial = path.as_os_str().to_owned();
        partial.push(format!(".{}", std::process::id()));
        std::fs::write(&partial, &bytes)?;
        std::fs::rename(&partial, path).inspect_err(|_| {
            let _ = std::fs::remove_file(&partial);
        })
    }
}

impl Cache {
    /// What the last build left, for the functions of one build.
    pub(crate) fn old(&self) -> &HashMap<Key, Vec<u8>> {
        &self.old
    }

    /// Adds what one function took and compiled, as if that function had
    /// used the cache itself: a build that compiles on
    /// several threads records its functions in their order, so the cache
    /// ends as a build on one thread leaves it (T451).
    pub(crate) fn record(&mut self, taken: Taken) {
        if let Some(key) = taken.hit {
            self.used.get_mut().insert(key);
        }
        if let Some((key, blob)) = taken.new {
            self.insert(&key, blob);
        }
    }
}

/// What one function took from a [`Cache`] and added to it, which the
/// thread that compiled it keeps for [`Cache::record`] (T451).
pub(crate) struct Taken {
    pub hit: Option<Key>,
    pub new: Option<(Key, Vec<u8>)>,
}

impl Cache {
    #[cfg(test)]
    fn get(&self, key: &[u8]) -> Option<&[u8]> {
        let key: &Key = key.try_into().ok()?;
        let blob = self.old.get(key)?;
        self.used.borrow_mut().insert(*key);
        Some(blob)
    }

    fn insert(&mut self, key: &[u8], val: Vec<u8>) {
        if let Ok(key) = <Key>::try_from(key) {
            // A blob Cranelift could not use is replaced.
            self.used.get_mut().remove(&key);
            self.new.insert(key, val);
        }
    }
}

/// The file of `key` in the global cache at `dir`: in a folder named by
/// its first byte, so that no folder holds too many.
fn entry_path(dir: &Path, key: &Key) -> PathBuf {
    let hex: String = key.iter().map(|b| format!("{b:02x}")).collect();
    dir.join(&hex[..2]).join(&hex[2..])
}

/// How long a file of the global cache goes untouched while builds use
/// it: its time is what [`trim`] goes by, and a day is close enough.
const TOUCH_AFTER: Duration = Duration::from_secs(24 * 60 * 60);

/// The function in the file at `path`, when it is one; a file used
/// longer than [`TOUCH_AFTER`] ago is marked used `now`.
fn read_entry(path: &Path, now: SystemTime) -> Option<Vec<u8>> {
    let bytes = std::fs::read(path).ok()?;
    let blob = bytes.strip_prefix(ENTRY_MAGIC)?;
    let (length, blob) = blob.split_first_chunk::<4>()?;
    if u32::from_le_bytes(*length) as usize != blob.len() {
        return None;
    }
    let old = std::fs::metadata(path)
        .and_then(|meta| meta.modified())
        .is_ok_and(|at| now.duration_since(at).unwrap_or_default() > TOUCH_AFTER);
    if old {
        // A file another user owns, or a folder that cannot be written,
        // stays as it is; [`trim`] may drop it sooner, that is all.
        if let Ok(file) = std::fs::File::options().append(true).open(path) {
            let _ = file.set_modified(now);
        }
    }
    Some(blob.to_vec())
}

/// Writes `blob` to `path` through a file of its own and a rename, so a
/// build that reads it at the same time sees all of it or none.
fn write_entry(path: &Path, blob: &[u8]) -> std::io::Result<()> {
    let mut bytes = Vec::with_capacity(ENTRY_MAGIC.len() + 4 + blob.len());
    bytes.extend_from_slice(ENTRY_MAGIC);
    bytes.extend_from_slice(&(blob.len() as u32).to_le_bytes());
    bytes.extend_from_slice(blob);
    let mut partial = path.as_os_str().to_owned();
    partial.push(format!(".{}.partial", unique()));
    let written = std::fs::write(&partial, &bytes).or_else(|e| {
        // The first file in its folder.
        let dir = path.parent().ok_or(e)?;
        std::fs::create_dir_all(dir)?;
        std::fs::write(&partial, &bytes)
    });
    written
        .and_then(|()| std::fs::rename(&partial, path))
        .inspect_err(|_| {
            let _ = std::fs::remove_file(&partial);
        })
}

/// A name no other file being written has: this process, and a count.
fn unique() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNT: AtomicU64 = AtomicU64::new(0);
    format!(
        "{}-{}",
        std::process::id(),
        COUNT.fetch_add(1, Ordering::Relaxed)
    )
}

/// How long after one [`trim`] the next may run: it reads every file of
/// the cache, which a build should not do each time.
const TRIM_EVERY: Duration = Duration::from_secs(60 * 60);

/// Runs [`trim`] when the last one was more than [`TRIM_EVERY`] ago, as a
/// file in `dir` records.
fn trim_now_and_then(dir: &Path, limit: u64) {
    let marker = dir.join("trimmed");
    let due = std::fs::metadata(&marker)
        .and_then(|meta| meta.modified())
        .map_or(true, |at| at.elapsed().unwrap_or_default() > TRIM_EVERY);
    if due && std::fs::write(&marker, b"").is_ok() {
        trim(dir, limit);
    }
}

/// Drops the files of the global cache in `dir` used longest ago until
/// what is left takes no more than three quarters of `limit`, when it
/// takes more than `limit` (D464); and a file left by a build that
/// stopped while it wrote, after a day. Returns how many bytes are left.
/// A file another build reads stays readable to it, and a file it then
/// misses is compiled again.
pub fn trim(dir: &Path, limit: u64) -> u64 {
    let mut files: Vec<(SystemTime, u64, PathBuf)> = Vec::new();
    let now = SystemTime::now();
    let Ok(folders) = std::fs::read_dir(dir) else {
        return 0;
    };
    for folder in folders.flatten() {
        if !folder.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(folder.path()) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            let at = meta.modified().unwrap_or(now);
            let path = entry.path();
            let partial = path.extension().is_some_and(|e| e == "partial");
            if partial && now.duration_since(at).unwrap_or_default() > TOUCH_AFTER {
                let _ = std::fs::remove_file(&path);
                continue;
            }
            files.push((at, meta.len(), path));
        }
    }
    let mut total: u64 = files.iter().map(|(_, size, _)| size).sum();
    if total <= limit {
        return total;
    }
    files.sort_by_key(|(at, _, _)| *at);
    let keep = limit / 4 * 3;
    for (_, size, path) in files {
        if total <= keep {
            break;
        }
        if std::fs::remove_file(&path).is_ok() {
            total -= size;
        }
    }
    total
}

/// The entries of a cache file; `None` unless it is whole and this
/// version's.
fn parse(bytes: &[u8]) -> Option<Vec<(Key, Vec<u8>)>> {
    let mut r = Reader(bytes.strip_prefix(MAGIC)?);
    let length = r.number()?;
    if r.take(length)? != header().as_bytes() {
        return None;
    }
    let count = r.number()?;
    let mut entries = Vec::with_capacity(count.min(1 << 20));
    for _ in 0..count {
        let key: Key = r.take(32)?.try_into().ok()?;
        let length = r.number()?;
        entries.push((key, r.take(length)?.to_vec()));
    }
    r.0.is_empty().then_some(entries)
}

/// The unread rest of a cache file.
struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.0.split_at_checked(n)?;
        self.0 = rest;
        Some(taken)
    }

    fn number(&mut self) -> Option<usize> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?) as usize)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("hex-cache-{}-{name}", std::process::id()))
    }

    #[test]
    fn a_saved_cache_loads_again() {
        let path = temp("roundtrip/target/cache/app");
        let mut cache = Cache::new();
        cache.insert(&[1; 32], vec![1, 2, 3]);
        cache.insert(&[2; 32], Vec::new());
        cache.save(&path).unwrap();

        let loaded = Cache::load(&path);
        assert_eq!(loaded.get(&[1; 32]), Some(&[1u8, 2, 3][..]));
        assert_eq!(loaded.get(&[2; 32]), Some(&[][..]));
        assert_eq!(loaded.get(&[3; 32]), None);
        assert_eq!((loaded.hits(), loaded.misses()), (2, 0));
        let _ = std::fs::remove_dir_all(temp("roundtrip"));
    }

    #[test]
    fn only_what_the_build_used_is_kept() {
        let path = temp("evict");
        let mut first = Cache::new();
        first.insert(&[1; 32], vec![1]);
        first.insert(&[2; 32], vec![2]);
        first.save(&path).unwrap();

        let mut second = Cache::load(&path);
        assert!(second.get(&[2; 32]).is_some());
        second.insert(&[3; 32], vec![3]);
        second.save(&path).unwrap();

        let third = Cache::load(&path);
        assert_eq!(third.get(&[1; 32]), None, "not used by the second build");
        assert!(third.get(&[2; 32]).is_some());
        assert!(third.get(&[3; 32]).is_some());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_damaged_or_foreign_file_counts_as_empty() {
        let path = temp("damaged");
        let mut cache = Cache::new();
        cache.insert(&[1; 32], vec![1, 2, 3]);
        cache.save(&path).unwrap();
        let whole = std::fs::read(&path).unwrap();

        // Cut short.
        std::fs::write(&path, &whole[..whole.len() - 1]).unwrap();
        assert_eq!(Cache::load(&path).get(&[1; 32]), None);
        // Written by another version of `hex`.
        let mut other = whole.clone();
        let at = MAGIC.len() + 4 + "hex ".len();
        other[at] ^= 1;
        std::fs::write(&path, &other).unwrap();
        assert_eq!(Cache::load(&path).get(&[1; 32]), None);
        // Not a cache at all.
        std::fs::write(&path, b"hello").unwrap();
        assert_eq!(Cache::load(&path).get(&[1; 32]), None);
        // No file.
        let _ = std::fs::remove_file(&path);
        assert_eq!(Cache::load(&path).get(&[1; 32]), None);
    }

    /// A key and a blob of `len` bytes.
    fn entry(n: u8, len: usize) -> ([u8; 32], Vec<u8>) {
        ([n; 32], vec![n; len])
    }

    fn keys_in(path: &Path) -> Vec<u8> {
        let bytes = std::fs::read(path).unwrap();
        parse(&bytes)
            .unwrap()
            .into_iter()
            .map(|(k, _)| k[0])
            .collect()
    }

    #[test]
    fn a_keeping_cache_holds_what_the_last_build_did_not_use() {
        // T262: `-p web` and `-p api` take turns in one file.
        let path = temp("keeping");
        let mut api = Cache::new();
        for n in [1, 2] {
            let (k, v) = entry(n, 10);
            api.insert(&k, v);
        }
        api.save_keeping(&path, 1 << 20).unwrap();

        let mut web = Cache::load(&path);
        let (k, v) = entry(3, 10);
        web.insert(&k, v);
        web.save_keeping(&path, 1 << 20).unwrap();
        assert_eq!(keys_in(&path), vec![3, 1, 2], "this build's first");

        let api = Cache::load(&path);
        assert!(api.get(&[1; 32]).is_some() && api.get(&[2; 32]).is_some());
        assert_eq!((api.hits(), api.misses()), (2, 0));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_keeping_cache_drops_the_ones_longest_unused_past_its_limit() {
        let path = temp("limit");
        // Each entry takes 36 + 64 = 100 bytes of the file.
        let mut first = Cache::new();
        for n in [1, 2, 3] {
            let (k, v) = entry(n, 64);
            first.insert(&k, v);
        }
        first.save_keeping(&path, 1000).unwrap();
        let mut second = Cache::load(&path);
        let (k, v) = entry(4, 64);
        second.insert(&k, v);
        second.save_keeping(&path, 1000).unwrap();
        assert_eq!(keys_in(&path), vec![4, 1, 2, 3]);

        // This build uses 3 and compiles 5; room for two of the others.
        let mut third = Cache::load(&path);
        assert!(third.get(&[3; 32]).is_some());
        let (k, v) = entry(5, 64);
        third.insert(&k, v);
        third.save_keeping(&path, 200).unwrap();
        assert_eq!(keys_in(&path), vec![3, 5, 4, 1], "2 was unused the longest");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn what_a_build_used_is_kept_even_past_the_limit() {
        let path = temp("used-past-limit");
        let mut first = Cache::new();
        for n in 1..=4 {
            let (k, v) = entry(n, 64);
            first.insert(&k, v);
        }
        first.save_keeping(&path, 0).unwrap();
        assert_eq!(keys_in(&path), vec![1, 2, 3, 4]);
        let second = Cache::load(&path);
        assert!(second.get(&[2; 32]).is_some());
        second.save_keeping(&path, 0).unwrap();
        assert_eq!(keys_in(&path), vec![2], "the rest does not fit in 0 bytes");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_keeping_cache_stays_within_its_limit_through_many_builds() {
        let path = temp("many");
        let limit = 50 * 100;
        let mut next = 0u32;
        for round in 0..40u32 {
            let mut cache = Cache::load(&path);
            // Use a few of the oldest still there, and compile 7 new.
            let _ = cache.get(&[(round % 5) as u8; 32]);
            for _ in 0..7 {
                next += 1;
                let mut key = [0u8; 32];
                key[..4].copy_from_slice(&(next + 1000).to_le_bytes());
                cache.insert(&key, vec![0; 64]);
            }
            cache.save_keeping(&path, limit).unwrap();
            let bytes = std::fs::read(&path).unwrap();
            let entries = parse(&bytes).unwrap();
            let size: usize = entries.iter().map(|(_, b)| 36 + b.len()).sum();
            // 7 compiled and at most 1 used, plus what fits.
            assert!(size <= limit + 8 * 100, "round {round}: {size} bytes");
        }
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_keeping_cache_that_only_hits_leaves_the_file_alone() {
        let path = temp("hits");
        let mut first = Cache::new();
        for n in [1, 2, 3] {
            let (k, v) = entry(n, 8);
            first.insert(&k, v);
        }
        first.save_keeping(&path, 1 << 20).unwrap();
        let before = std::fs::read(&path).unwrap();
        // Make a rewrite visible: put another file's bytes there with the
        // same length and remember them.
        let second = Cache::load(&path);
        assert!(second.get(&[3; 32]).is_some());
        let marker = std::fs::metadata(&path).unwrap().modified().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        second.save_keeping(&path, 1 << 20).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), before);
        assert_eq!(
            std::fs::metadata(&path).unwrap().modified().unwrap(),
            marker
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_blob_replaced_in_a_keeping_cache_is_in_the_file_once() {
        let path = temp("replaced");
        let mut first = Cache::new();
        first.insert(&[1; 32], vec![1]);
        first.save_keeping(&path, 1 << 20).unwrap();
        let mut second = Cache::load(&path);
        assert!(second.get(&[1; 32]).is_some());
        second.insert(&[1; 32], vec![9]);
        second.save_keeping(&path, 1 << 20).unwrap();
        assert_eq!(keys_in(&path), vec![1]);
        let third = Cache::load(&path);
        assert_eq!(third.get(&[1; 32]), Some(&[9u8][..]));
        let _ = std::fs::remove_file(&path);
    }

    /// What the global cache in `dir` has of `keys`, as a new build sees it.
    fn fetched(dir: &Path, keys: &[u8]) -> Vec<(u8, Vec<u8>)> {
        let mut cache = Cache::global(dir);
        let keys: Vec<Key> = keys.iter().map(|n| [*n; 32]).collect();
        cache.fetch(&keys, 4);
        let mut found: Vec<(u8, Vec<u8>)> = (cache.old().iter())
            .map(|(key, blob)| (key[0], blob.clone()))
            .collect();
        found.sort();
        found
    }

    #[test]
    fn the_global_cache_gives_another_build_what_one_compiled() {
        // D464: two programs, in any folder, share it.
        let dir = temp("global");
        let mut first = Cache::global(&dir);
        first.fetch(&[[1; 32], [2; 32]], 1);
        assert_eq!(first.hits(), 0);
        first.insert(&[1; 32], vec![1, 1]);
        first.insert(&[2; 32], Vec::new());
        first.save_global(4).unwrap();
        assert!(
            dir.join("01").join("01".repeat(31)).is_file(),
            "a file per key"
        );

        let mut second = Cache::global(&dir);
        second.fetch(&[[1; 32], [2; 32], [3; 32]], 4);
        assert!(second.get(&[1; 32]).is_some() && second.get(&[2; 32]).is_some());
        assert_eq!(second.get(&[3; 32]), None);
        assert_eq!((second.hits(), second.misses()), (2, 0));
        // What a build did not ask for is not read.
        assert_eq!(fetched(&dir, &[2]), vec![(2, vec![])]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_damaged_file_of_the_global_cache_is_not_there() {
        let dir = temp("global-damaged");
        let mut cache = Cache::global(&dir);
        for n in [1, 2, 3, 4] {
            cache.insert(&[n; 32], vec![n; 16]);
        }
        cache.save_global(1).unwrap();
        let path = |n: u8| entry_path(&dir, &[n; 32]);
        let whole = std::fs::read(path(1)).unwrap();
        // Cut short, longer than it says, and not an entry at all.
        std::fs::write(path(1), &whole[..whole.len() - 1]).unwrap();
        std::fs::write(path(2), [&whole[..], &[0]].concat()).unwrap();
        std::fs::write(path(3), b"hello").unwrap();
        assert_eq!(fetched(&dir, &[1, 2, 3, 4]), vec![(4, vec![4; 16])]);
        // Compiled again, it is whole again.
        let mut again = Cache::global(&dir);
        again.insert(&[1; 32], vec![1; 16]);
        again.save_global(1).unwrap();
        assert_eq!(fetched(&dir, &[1]), vec![(1, vec![1; 16])]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn builds_at_the_same_time_lose_nothing_in_the_global_cache() {
        let dir = temp("global-together");
        std::thread::scope(|scope| {
            for build in 0..8u8 {
                let dir = &dir;
                scope.spawn(move || {
                    for round in 0..20u8 {
                        // Each build's own keys, and some every build has.
                        let mut cache = Cache::global(dir);
                        let own = 100 + build;
                        let common = round % 4;
                        cache.fetch(&[[own; 32], [common; 32]], 2);
                        cache.insert(&[own; 32], vec![own; 1000]);
                        cache.insert(&[common; 32], vec![common; 3000]);
                        cache.save_global(2).unwrap();
                    }
                });
            }
        });
        let keys: Vec<u8> = (0..4).chain(100..108).collect();
        let found = fetched(&dir, &keys);
        assert_eq!(found.len(), keys.len());
        for (n, blob) in found {
            let len = if n < 100 { 3000 } else { 1000 };
            assert_eq!(blob, vec![n; len], "key {n}");
        }
        // No file is left half written.
        let mut files = 0;
        for folder in std::fs::read_dir(&dir).unwrap().flatten() {
            if folder.path().is_dir() {
                for file in std::fs::read_dir(folder.path()).unwrap().flatten() {
                    assert!(!file.path().to_string_lossy().ends_with(".partial"));
                    files += 1;
                }
            }
        }
        assert_eq!(files, keys.len());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn trimming_the_global_cache_drops_what_was_used_longest_ago() {
        let dir = temp("global-trim");
        let mut cache = Cache::global(&dir);
        for n in 1..=8 {
            cache.insert(&[n; 32], vec![n; 88]);
        }
        cache.save_global(1).unwrap();
        // Each file takes 8 + 4 + 88 = 100 bytes; 1 was used longest ago,
        // 8 last.
        let now = SystemTime::now();
        for n in 1..=8u8 {
            let at = now - Duration::from_secs(3 * 24 * 60 * 60) + Duration::from_secs(n.into());
            let file = std::fs::File::options()
                .append(true)
                .open(entry_path(&dir, &[n; 32]))
                .unwrap();
            file.set_modified(at).unwrap();
        }
        // Without reading them, which marks them used.
        let left = || -> Vec<u8> {
            (1..=8)
                .filter(|n| entry_path(&dir, &[*n; 32]).is_file())
                .collect()
        };
        // Under the limit, nothing goes.
        assert_eq!(trim(&dir, 800), 800);
        assert_eq!(left(), vec![1, 2, 3, 4, 5, 6, 7, 8]);
        // A build uses 2, so it is not among the oldest any more.
        let _ = fetched(&dir, &[2]);
        // Over it, down to three quarters of it: 525 bytes, so 500.
        assert_eq!(trim(&dir, 700), 500);
        assert_eq!(left(), vec![2, 5, 6, 7, 8]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_left_half_written_goes_after_a_day() {
        let dir = temp("global-partial");
        let folder = dir.join("ab");
        std::fs::create_dir_all(&folder).unwrap();
        let old = folder.join("cd.1-0.partial");
        let new = folder.join("cd.1-1.partial");
        std::fs::write(&old, [0; 10]).unwrap();
        std::fs::write(&new, [0; 10]).unwrap();
        let file = std::fs::File::options().append(true).open(&old).unwrap();
        file.set_modified(SystemTime::now() - 2 * TOUCH_AFTER)
            .unwrap();
        assert_eq!(trim(&dir, 1 << 20), 10);
        assert!(!old.exists() && new.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
