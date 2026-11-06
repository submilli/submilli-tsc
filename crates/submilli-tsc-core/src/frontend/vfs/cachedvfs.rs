//! Go: internal/vfs/cachedvfs/cachedvfs.go
//!
//! A file system that caches the reads of another.

use crate::frontend::prelude::*;
use crate::hashing::{KeyedHashMap, KeyedState};
use std::cell::Cell;
use std::time::SystemTime;

// Go: cachedvfs.go:12 FS
// PORT: the Go type `cachedvfs.FS` is `CachedFs`. `atomic.Bool` and
// `collections.SyncMap` become `Cell` and `RefCell<KeyedHashMap>` (the port is
// single-threaded). The stat cache stores Go nil results as `None`. The
// caches are keyed by paths that a program's sources name, so they hash
// under the keys of the cache's owner (D-080): a host, which can serve more
// than one program, draws its own.
pub struct CachedFs {
    fs: Rc<dyn Fs>,
    enabled: Cell<bool>,

    directory_exists_cache: RefCell<KeyedHashMap<String, bool>>,
    file_exists_cache: RefCell<KeyedHashMap<String, bool>>,
    get_accessible_entries_cache: RefCell<KeyedHashMap<String, Entries>>,
    realpath_cache: RefCell<KeyedHashMap<String, String>>,
    stat_cache: RefCell<KeyedHashMap<String, Option<FileInfo>>>,
}

// Go: cachedvfs.go:25 From
// PORT: the Go package function `cachedvfs.From` is `cachedvfs_from`. The
// caches hash under `keys` (see `CachedFs`).
pub fn cachedvfs_from(fs: Rc<dyn Fs>, keys: &KeyedState) -> Rc<CachedFs> {
    let fsys = CachedFs {
        fs,
        enabled: Cell::new(false),
        directory_exists_cache: RefCell::new(keys.hash_map()),
        file_exists_cache: RefCell::new(keys.hash_map()),
        get_accessible_entries_cache: RefCell::new(keys.hash_map()),
        realpath_cache: RefCell::new(keys.hash_map()),
        stat_cache: RefCell::new(keys.hash_map()),
    };
    fsys.enabled.set(true);
    Rc::new(fsys)
}

// PORT: the Go `SyncMap.Load`. The value is cloned so no borrow is held
// while the wrapped file system runs. A cache that is lent (which a wrapped
// file system that calls back into this one could cause) reads as a miss:
// the answer is the same, asked again.
fn cache_load<V: Clone>(cache: &RefCell<KeyedHashMap<String, V>>, key: &str) -> Option<V> {
    cache.try_borrow().ok()?.get(key).cloned()
}

// PORT: the Go `SyncMap.Store`. A lent cache keeps nothing (see
// `cache_load`).
fn cache_store<V>(cache: &RefCell<KeyedHashMap<String, V>>, key: &str, value: V) {
    if let Ok(mut cache) = cache.try_borrow_mut() {
        cache.insert(key.to_string(), value);
    }
}

// PORT: Go `SyncMap.Clear`. No borrow of a cache outlives a load or a store,
// so a cache is never lent here.
fn cache_clear<V>(cache: &RefCell<KeyedHashMap<String, V>>) {
    if let Ok(mut cache) = cache.try_borrow_mut() {
        cache.clear();
    }
}

impl CachedFs {
    // Go: cachedvfs.go:31 DisableAndClearCache
    pub fn disable_and_clear_cache(&self) {
        if self.enabled.get() {
            self.enabled.set(false);
            self.clear_cache();
        }
    }

    // Go: cachedvfs.go:37 Enable
    pub fn enable(&self) {
        self.enabled.set(true);
    }

    // Go: cachedvfs.go:41 ClearCache
    pub fn clear_cache(&self) {
        cache_clear(&self.directory_exists_cache);
        cache_clear(&self.file_exists_cache);
        cache_clear(&self.get_accessible_entries_cache);
        cache_clear(&self.realpath_cache);
        cache_clear(&self.stat_cache);
    }
}

impl CachedFs {
    /// The file system that the cache asks.
    pub fn wrapped(&self) -> &Rc<dyn Fs> {
        &self.fs
    }
}

impl Fs for CachedFs {
    // Go: cachedvfs.go:49 DirectoryExists
    fn directory_exists(&self, path: &str) -> bool {
        if self.enabled.get() {
            if let Some(ret) = cache_load(&self.directory_exists_cache, path) {
                return ret;
            }
        }

        let ret = self.fs.directory_exists(path);

        if self.enabled.get() {
            cache_store(&self.directory_exists_cache, path, ret);
        }

        ret
    }

    // Go: cachedvfs.go:65 FileExists
    fn file_exists(&self, path: &str) -> bool {
        if self.enabled.get() {
            if let Some(ret) = cache_load(&self.file_exists_cache, path) {
                return ret;
            }
        }

        let ret = self.fs.file_exists(path);

        if self.enabled.get() {
            cache_store(&self.file_exists_cache, path, ret);
        }

        ret
    }

    // Go: cachedvfs.go:81 GetAccessibleEntries
    fn get_accessible_entries(&self, path: &str) -> Entries {
        if self.enabled.get() {
            if let Some(ret) = cache_load(&self.get_accessible_entries_cache, path) {
                return ret;
            }
        }

        let ret = self.fs.get_accessible_entries(path);

        if self.enabled.get() {
            cache_store(&self.get_accessible_entries_cache, path, ret.clone());
        }

        ret
    }

    // Go: cachedvfs.go:97 ReadFile
    fn read_file(&self, path: &str) -> (String, bool) {
        self.fs.read_file(path)
    }

    // PORT: not in Go (`Fs::static_text`). Like `read_file`, it has no cache.
    fn static_text(&self, path: &str) -> Option<&'static str> {
        self.fs.static_text(path)
    }

    // Go: cachedvfs.go:101 Realpath
    fn realpath(&self, path: &str) -> String {
        if self.enabled.get() {
            if let Some(ret) = cache_load(&self.realpath_cache, path) {
                return ret;
            }
        }

        let ret = self.fs.realpath(path);

        if self.enabled.get() {
            cache_store(&self.realpath_cache, path, ret.clone());
        }

        ret
    }

    // Go: cachedvfs.go:117 Remove
    fn remove(&self, path: &str) -> Result<(), FsError> {
        self.fs.remove(path)
    }

    // Go: cachedvfs.go:121 Chtimes
    fn chtimes(
        &self,
        path: &str,
        a_time: Option<SystemTime>,
        m_time: Option<SystemTime>,
    ) -> Result<(), FsError> {
        self.fs.chtimes(path, a_time, m_time)
    }

    // Go: cachedvfs.go:125 Stat
    fn stat(&self, path: &str) -> Option<FileInfo> {
        if self.enabled.get() {
            if let Some(ret) = cache_load(&self.stat_cache, path) {
                return ret;
            }
        }

        let ret = self.fs.stat(path);

        if self.enabled.get() {
            cache_store(&self.stat_cache, path, ret.clone());
        }

        ret
    }

    // Go: cachedvfs.go:141 CaseSensitivity
    fn use_case_sensitive_file_names(&self) -> bool {
        self.fs.use_case_sensitive_file_names()
    }

    // Go: cachedvfs.go:145 WriteFile
    fn write_file(&self, path: &str, data: &str) -> Result<(), FsError> {
        self.fs.write_file(path, data)
    }

    // Go: cachedvfs.go:149 AppendFile
    fn append_file(&self, path: &str, data: &str) -> Result<(), FsError> {
        self.fs.append_file(path, data)
    }
}
