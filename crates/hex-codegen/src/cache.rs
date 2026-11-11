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
//! file is rewritten with the functions of the last build only, so it
//! does not grow past the program, and through a rename, so a build
//! that stops halfway leaves the old one.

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

/// Compiled functions, by key, for one binary.
#[derive(Default)]
pub struct Cache {
    /// What the last build left.
    old: HashMap<Key, Vec<u8>>,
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
        let old = std::fs::read(path)
            .ok()
            .and_then(|bytes| parse(&bytes))
            .unwrap_or_default();
        Cache {
            old,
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
        let used = self.used.borrow();
        if self.new.is_empty() && used.len() == self.old.len() && path.is_file() {
            return Ok(());
        }
        let mut entries: Vec<(&Key, &Vec<u8>)> = self
            .old
            .iter()
            .filter(|(key, _)| used.contains(*key))
            .chain(self.new.iter())
            .collect();
        // The same functions give the same file.
        entries.sort_by_key(|(key, _)| **key);
        let header = header();
        let size: usize = entries.iter().map(|(_, blob)| 36 + blob.len()).sum();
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
fn parse(bytes: &[u8]) -> Option<HashMap<Key, Vec<u8>>> {
    let mut r = Reader(bytes.strip_prefix(MAGIC)?);
    let length = r.number()?;
    if r.take(length)? != header().as_bytes() {
        return None;
    }
    let count = r.number()?;
    let mut entries = HashMap::with_capacity(count.min(1 << 20));
    for _ in 0..count {
        let key: Key = r.take(32)?.try_into().ok()?;
        let length = r.number()?;
        entries.insert(key, r.take(length)?.to_vec());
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
}
