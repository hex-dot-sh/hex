//! The cache of compiled functions between Cranelift builds (T95, D69).
//!
//! Every function a build compiles, each generic instantiation among them,
//! is kept under a key that Cranelift computes from the function's body
//! after monomorphization (its CLIF, so its types too), the target ISA and
//! its flags, and Cranelift's version. A rebuild translates every function
//! to CLIF again, but compiles only the ones whose key is new. A key
//! does not depend on where a function or what it calls is numbered, so
//! a change elsewhere in the program leaves it as it was.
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

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::Path;

use cranelift_codegen::incremental_cache::CacheKvStore;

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
    /// What the last build left, for the [`Lookup`]s of one build.
    pub(crate) fn old(&self) -> &HashMap<Key, Vec<u8>> {
        &self.old
    }

    /// Adds what one function's [`Lookup`] took and compiled, as if that
    /// function had used the cache itself: a build that compiles on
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

/// One function's use of a [`Cache`] on a thread of its own (T451): it
/// reads what the last build left, and keeps what it took and what it
/// compiled for [`Cache::record`].
pub(crate) struct Lookup<'a> {
    old: &'a HashMap<Key, Vec<u8>>,
    hit: std::cell::Cell<Option<Key>>,
    new: Option<(Key, Vec<u8>)>,
}

impl<'a> Lookup<'a> {
    pub(crate) fn new(old: &'a HashMap<Key, Vec<u8>>) -> Lookup<'a> {
        Lookup {
            old,
            hit: std::cell::Cell::new(None),
            new: None,
        }
    }

    /// What it took and what it compiled.
    pub(crate) fn taken(self) -> Taken {
        Taken {
            hit: self.hit.get(),
            new: self.new,
        }
    }
}

/// What one function took from a [`Cache`] and added to it, from its
/// [`Lookup`].
pub(crate) struct Taken {
    hit: Option<Key>,
    new: Option<(Key, Vec<u8>)>,
}

impl CacheKvStore for Lookup<'_> {
    fn get(&self, key: &[u8]) -> Option<Cow<'_, [u8]>> {
        let key: &Key = key.try_into().ok()?;
        let blob = self.old.get(key)?;
        self.hit.set(Some(*key));
        Some(Cow::Borrowed(blob))
    }

    fn insert(&mut self, key: &[u8], val: Vec<u8>) {
        if let Ok(key) = <Key>::try_from(key) {
            self.new = Some((key, val));
        }
    }
}

impl CacheKvStore for Cache {
    fn get(&self, key: &[u8]) -> Option<Cow<'_, [u8]>> {
        let key: &Key = key.try_into().ok()?;
        let blob = self.old.get(key)?;
        self.used.borrow_mut().insert(*key);
        Some(Cow::Borrowed(blob))
    }

    fn insert(&mut self, key: &[u8], val: Vec<u8>) {
        if let Ok(key) = <Key>::try_from(key) {
            // A blob Cranelift could not use is replaced.
            self.used.get_mut().remove(&key);
            self.new.insert(key, val);
        }
    }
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
        assert_eq!(loaded.get(&[1; 32]).as_deref(), Some(&[1u8, 2, 3][..]));
        assert_eq!(loaded.get(&[2; 32]).as_deref(), Some(&[][..]));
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
        assert_eq!(third.get(&[1; 32]).as_deref(), Some(&[9u8][..]));
        let _ = std::fs::remove_file(&path);
    }
}
