//! The file system of an API compile: the caller's sources, in memory.
//!
//! The product reads no files (D-006): an API compile makes a program over
//! this file system, which holds the sources the caller passed, under the
//! paths the front end gives them (`front_end`). It is read-only and case
//! sensitive; a directory exists when a file is below it, and an index of
//! the directories, built once, answers every directory query without a
//! scan of the files (a package of n modules in n directories asks about
//! each of them). The library files of the global scope, rendered from the
//! runtime's declarations (`global_scope`), are files of it too, under a
//! directory no module name reaches.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable,
    clippy::todo,
    clippy::unimplemented,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::dbg_macro,
    clippy::exit,
    clippy::string_slice,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]

use std::collections::{BTreeMap, BTreeSet};
use std::time::SystemTime;

use crate::frontend::vfs::{Entries, FileInfo, FileMode, Fs, FsError};

/// Files by absolute path (`/lib.ts`), in the port form of their text
/// (`byte_text::UNIT_MARKER`), as a file system gives text to a program.
#[derive(Debug, Default)]
pub struct MemoryFs {
    files: BTreeMap<String, String>,
    /// Every directory a file is below, by its path with a trailing `/`
    /// (`MemoryFs::prefix`), with the names of its own files and
    /// directories.
    directories: BTreeMap<String, Directory>,
}

/// The entries of one directory of a `MemoryFs`.
#[derive(Debug, Default)]
struct Directory {
    files: BTreeSet<String>,
    directories: BTreeSet<String>,
}

impl MemoryFs {
    /// A file system holding `files`: absolute paths and their texts.
    pub fn new(files: impl IntoIterator<Item = (String, String)>) -> Self {
        let files: BTreeMap<String, String> = files
            .into_iter()
            .map(|(path, text)| {
                (
                    path,
                    submilli_tsc_core::byte_text::port_form_from_utf8(text),
                )
            })
            .collect();
        let mut directories = BTreeMap::<String, Directory>::new();
        for path in files.keys() {
            Self::index(&mut directories, path);
        }
        Self { files, directories }
    }

    /// Adds the file at `path` to its directory and each directory to its
    /// parent, up to the first one already indexed: work linear in the
    /// path, once per file.
    fn index(directories: &mut BTreeMap<String, Directory>, path: &str) {
        let Some((parent, name)) = path.rsplit_once('/') else {
            return;
        };
        directories
            .entry(format!("{parent}/"))
            .or_default()
            .files
            .insert(name.to_string());
        let mut path = parent;
        while let Some((parent, name)) = path.rsplit_once('/') {
            let added = directories
                .entry(format!("{parent}/"))
                .or_default()
                .directories
                .insert(name.to_string());
            if !added {
                return;
            }
            path = parent;
        }
    }

    /// The directory part of `path` with a trailing `/`, as the files below
    /// it start: `/` for the root.
    fn prefix(path: &str) -> String {
        let trimmed = path.trim_end_matches('/');
        format!("{trimmed}/")
    }
}

impl Fs for MemoryFs {
    fn use_case_sensitive_file_names(&self) -> bool {
        true
    }

    fn file_exists(&self, path: &str) -> bool {
        self.files.contains_key(path)
    }

    fn read_file(&self, path: &str) -> (String, bool) {
        match self.files.get(path) {
            Some(text) => (text.clone(), true),
            None => (String::new(), false),
        }
    }

    fn write_file(&self, _path: &str, _data: &str) -> Result<(), FsError> {
        Err(FsError::Permission)
    }

    fn append_file(&self, _path: &str, _data: &str) -> Result<(), FsError> {
        Err(FsError::Permission)
    }

    fn remove(&self, _path: &str) -> Result<(), FsError> {
        Err(FsError::Permission)
    }

    fn chtimes(
        &self,
        _path: &str,
        _a_time: Option<SystemTime>,
        _m_time: Option<SystemTime>,
    ) -> Result<(), FsError> {
        Err(FsError::Permission)
    }

    fn directory_exists(&self, path: &str) -> bool {
        self.directories.contains_key(&Self::prefix(path))
    }

    fn get_accessible_entries(&self, path: &str) -> Entries {
        let directory = self.directories.get(&Self::prefix(path));
        Entries {
            files: directory
                .map(|directory| directory.files.iter().cloned().collect())
                .unwrap_or_default(),
            directories: directory
                .map(|directory| directory.directories.iter().cloned().collect())
                .unwrap_or_default(),
            symlinks: Some(BTreeSet::new()),
        }
    }

    fn stat(&self, path: &str) -> Option<FileInfo> {
        let name = path.rsplit('/').next().unwrap_or(path).to_string();
        if let Some(text) = self.files.get(path) {
            return Some(FileInfo {
                name,
                size: i64::try_from(text.len()).unwrap_or(i64::MAX),
                mode: FileMode(0o444),
                mod_time: None,
            });
        }
        self.directory_exists(path).then(|| FileInfo {
            name,
            size: 0,
            mode: FileMode::DIR | FileMode(0o555),
            mod_time: None,
        })
    }

    fn realpath(&self, path: &str) -> String {
        path.to_string()
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    fn fs() -> MemoryFs {
        MemoryFs::new([
            ("/lib.ts".to_string(), "export {};".to_string()),
            ("/internal/math.ts".to_string(), "x\u{FDD0}".to_string()),
        ])
    }

    #[test]
    fn files_and_directories_are_what_the_paths_imply() {
        let fs = fs();
        assert!(fs.file_exists("/lib.ts"));
        assert!(!fs.file_exists("/internal"));
        assert!(fs.directory_exists("/"));
        assert!(fs.directory_exists("/internal"));
        assert!(fs.directory_exists("/internal/"));
        assert!(!fs.directory_exists("/int"));
        let root = fs.get_accessible_entries("/");
        assert_eq!(root.files, ["lib.ts"]);
        assert_eq!(root.directories, ["internal"]);
        assert!(fs.stat("/internal").unwrap().is_dir());
        assert_eq!(fs.stat("/lib.ts").unwrap().size, 10);
        assert!(fs.stat("/missing.ts").is_none());
    }

    #[test]
    fn nested_directories_are_indexed_as_the_paths_imply() {
        let fs = MemoryFs::new([
            ("/a/b/c.ts".to_string(), String::new()),
            ("/a/b/d/e.ts".to_string(), String::new()),
            ("/a/f.ts".to_string(), String::new()),
            ("/g/h.ts".to_string(), String::new()),
        ]);
        for directory in ["/", "/a", "/a/b", "/a/b/d", "/g"] {
            assert!(fs.directory_exists(directory), "{directory}");
            assert!(fs.stat(directory).unwrap().is_dir(), "{directory}");
        }
        for missing in ["/a/b/c.ts", "/b", "/a/b/c", "/a/bb", "/a/b/d/e"] {
            assert!(!fs.directory_exists(missing), "{missing}");
        }
        let a = fs.get_accessible_entries("/a/");
        assert_eq!(a.files, ["f.ts"]);
        assert_eq!(a.directories, ["b"]);
        let b = fs.get_accessible_entries("/a/b");
        assert_eq!(b.files, ["c.ts"]);
        assert_eq!(b.directories, ["d"]);
        assert_eq!(fs.get_accessible_entries("/").directories, ["a", "g"]);
        let missing = fs.get_accessible_entries("/missing");
        assert!(missing.files.is_empty() && missing.directories.is_empty());
    }

    #[test]
    fn directory_queries_do_not_scan_the_files() {
        // One file in each of 200,000 nested directories, and a query about
        // each directory: a scan per query would compare 10^10 paths.
        let count = 200_000;
        let fs = MemoryFs::new(
            (0..count).map(|index| (format!("/d{index}/e{index}/m.ts"), String::new())),
        );
        let started = std::time::Instant::now();
        for index in 0..count {
            assert!(fs.directory_exists(&format!("/d{index}/e{index}")));
            assert!(fs.stat(&format!("/d{index}")).is_some());
            assert_eq!(
                fs.get_accessible_entries(&format!("/d{index}")).directories,
                [format!("e{index}")]
            );
        }
        assert!(
            started.elapsed() < std::time::Duration::from_secs(20),
            "{:?}",
            started.elapsed()
        );
        assert_eq!(fs.get_accessible_entries("/").directories.len(), count);
    }

    #[test]
    fn text_is_in_the_port_form_and_writes_fail() {
        let fs = fs();
        assert_eq!(fs.read_file("/internal/math.ts").0, "x\u{FDD0}\u{FDD0}");
        assert_eq!(fs.read_file("/missing.ts"), (String::new(), false));
        assert!(fs.write_file("/lib.ts", "").is_err());
        assert!(fs.remove("/lib.ts").is_err());
    }
}
