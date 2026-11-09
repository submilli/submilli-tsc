//! Test data (`test-support`): TypeScript's library files of the pin, read
//! from the pinned checkout and named as the pin's embedded build names them,
//! `bundled:///libs/lib.*.d.ts` (the oracle's `*.files.txt` lists and
//! baselines name them so).
//!
//! The product holds no `lib.*.d.ts` (D-025, D-128): `pin` mode is the
//! harness's, and it supplies these files as test data. This is Go's
//! `internal/bundled/embed.go` file system with each text read from the
//! checkout's `internal/bundled/libs` ([`libs_dir`]) instead of the binary;
//! what exists, what a directory lists and every refused write are Go's.
//! The checkout is `TS_PIN_DIR`, or `$HOME/git/refs/typescript/tsc`
//! (`scripts/fetch-references.sh`, `scripts/check.sh`'s `refs` stage).

use crate::frontend::prelude::*;
use std::path::PathBuf;
use std::time::SystemTime;

/// The environment variable naming the pinned checkout's `tsc/` directory.
pub const PIN_DIR_ENV: &str = "TS_PIN_DIR";

/// The pinned checkout's `tsc/` directory below `$HOME` when
/// [`PIN_DIR_ENV`] is unset or empty.
pub const DEFAULT_PIN_DIR: &str = "git/refs/typescript/tsc";

/// The pinned checkout's `tsc/` directory: [`PIN_DIR_ENV`], or
/// [`DEFAULT_PIN_DIR`] below `$HOME`.
#[must_use]
pub fn pin_dir() -> PathBuf {
    match std::env::var_os(PIN_DIR_ENV) {
        Some(dir) if !dir.is_empty() => PathBuf::from(dir),
        _ => PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(DEFAULT_PIN_DIR),
    }
}

/// The directory of the library files in the pinned checkout.
#[must_use]
pub fn libs_dir() -> PathBuf {
    pin_dir().join("internal").join("bundled").join("libs")
}

// Go: embed.go:16 scheme
const SCHEME: &str = "bundled:///";

// Go: embed.go:18 splitPath
fn split_path(path: &str) -> Option<&str> {
    path.strip_prefix(SCHEME)
}

// Go: embed.go:22 libPath
#[must_use]
pub fn lib_path() -> String {
    format!("{SCHEME}libs")
}

/// The text of the library path `path` (for example
/// `bundled:///libs/lib.dom.d.ts`), read from the pinned checkout. `None`
/// for another path, or a file the checkout lacks.
#[must_use]
pub fn bundled_text(path: &str) -> Option<String> {
    read_lib(&libs_dir(), split_path(path)?)
}

// Go: embed.go:26 IsBundled
#[must_use]
pub fn is_bundled(path: &str) -> bool {
    split_path(path).is_some()
}

/// The file name of the library path `rest` (below [`SCHEME`]): a name of
/// [`LIB_NAMES`] below `libs/`, as Go embeds exactly those files.
fn lib_name(rest: &str) -> Option<&str> {
    let name = rest.strip_prefix("libs/")?;
    LIB_NAMES.contains(&name).then_some(name)
}

/// The text of the library path `rest` in `libs`: the file's bytes, as Go
/// embeds them (no byte order mark or encoding is read into them).
fn read_lib(libs: &std::path::Path, rest: &str) -> Option<String> {
    std::fs::read_to_string(libs.join(lib_name(rest)?)).ok()
}

// Go: embed.go:36 wrappedFS
struct WrappedFs {
    fs: Rc<dyn Fs>,
    /// The checkout's library directory ([`libs_dir`]), read once.
    libs: PathBuf,
}

// Go: embed.go:42 wrapFS
pub fn wrap_fs(fs: Rc<dyn Fs>) -> Rc<dyn Fs> {
    Rc::new(WrappedFs {
        fs,
        libs: libs_dir(),
    })
}

impl Fs for WrappedFs {
    // Go: embed.go:45 UseCaseSensitiveFileNames (at 673a5f17d713; ts#64159 makes it CaseSensitivity, bundled/embed.go:46)
    fn use_case_sensitive_file_names(&self) -> bool {
        self.fs.use_case_sensitive_file_names()
    }

    // Go: embed.go:50 FileExists
    fn file_exists(&self, path: &str) -> bool {
        if let Some(rest) = split_path(path) {
            return lib_name(rest).is_some();
        }
        self.fs.file_exists(path)
    }

    // Go: embed.go:58 ReadFile
    fn read_file(&self, path: &str) -> (String, bool) {
        if let Some(rest) = split_path(path) {
            return match read_lib(&self.libs, rest) {
                Some(contents) => (contents, true),
                None => (String::new(), false),
            };
        }
        self.fs.read_file(path)
    }

    // Go: embed.go:66 DirectoryExists
    fn directory_exists(&self, path: &str) -> bool {
        if let Some(rest) = split_path(path) {
            return rest == "libs";
        }
        self.fs.directory_exists(path)
    }

    // Go: embed.go:73 GetAccessibleEntries
    // PORT: Go leaves `Symlinks` nil here; that is `None`.
    fn get_accessible_entries(&self, path: &str) -> Entries {
        let mut result = Entries::default();
        if let Some(rest) = split_path(path) {
            if rest.is_empty() {
                result.directories = vec!["libs".to_string()];
            } else if rest == "libs" {
                result.files = LIB_NAMES.iter().map(|name| name.to_string()).collect();
            }
            return result;
        }
        self.fs.get_accessible_entries(path)
    }

    // Go: embed.go:85 Stat
    // PORT: the size of a library file is its length in the checkout; a file
    // the checkout lacks has no information.
    fn stat(&self, path: &str) -> Option<FileInfo> {
        if let Some(rest) = split_path(path) {
            if rest.is_empty() || rest == "libs" {
                return Some(new_file_info(rest, FileMode::DIR, 0));
            }
            let name = lib_name(rest)?;
            let len = std::fs::metadata(self.libs.join(name)).ok()?.len();
            let size = i64::try_from(len).unwrap_or(i64::MAX);
            return Some(new_file_info(name, FileMode(0), size));
        }
        self.fs.stat(path)
    }

    // Go: embed.go:99 Realpath
    fn realpath(&self, path: &str) -> String {
        if split_path(path).is_some() {
            return path.to_string();
        }
        self.fs.realpath(path)
    }

    // Go: embed.go:106 WriteFile
    fn write_file(&self, path: &str, data: &str) -> Result<(), FsError> {
        if split_path(path).is_some() {
            return Err(read_only("cannot write to embedded file system"));
        }
        self.fs.write_file(path, data)
    }

    // Go: embed.go:113 AppendFile
    fn append_file(&self, path: &str, data: &str) -> Result<(), FsError> {
        if split_path(path).is_some() {
            return Err(read_only("cannot write to embedded file system"));
        }
        self.fs.append_file(path, data)
    }

    // Go: embed.go:120 Remove
    fn remove(&self, path: &str) -> Result<(), FsError> {
        if split_path(path).is_some() {
            return Err(read_only("cannot remove from embedded file system"));
        }
        self.fs.remove(path)
    }

    // Go: embed.go:127 Chtimes
    fn chtimes(
        &self,
        path: &str,
        a_time: Option<SystemTime>,
        m_time: Option<SystemTime>,
    ) -> Result<(), FsError> {
        if split_path(path).is_some() {
            return Err(read_only("cannot change times on embedded file system"));
        }
        self.fs.chtimes(path, a_time, m_time)
    }
}

/// The error of a write to the embedded file system.
// PORT: Go panics with this message; the write's caller gets it as its
// error instead (D-079).
fn read_only(message: &str) -> FsError {
    FsError::Other(message.to_string())
}

// Go: embed.go:134 fileInfo
// PORT: the Go `fileInfo` type is the shared `FileInfo` value. Its
// `ModTime` is the Go zero time (`None`) and `Info()` returns itself
// (`DirEntryInfo::Known`).
fn new_file_info(name: &str, mode: FileMode, size: i64) -> FileInfo {
    FileInfo {
        name: name.to_string(),
        size,
        mode,
        mod_time: None,
    }
}

// Go: libs_generated.go:7 LibNames
// LibNames is the list of all bundled lib files, sorted by name.
// For the list of libs sorted by load order, use `LIB_MAP`.
pub static LIB_NAMES: &[&str] = &[
    "lib.d.ts",
    "lib.decorators.d.ts",
    "lib.decorators.legacy.d.ts",
    "lib.dom.asynciterable.d.ts",
    "lib.dom.d.ts",
    "lib.dom.iterable.d.ts",
    "lib.es2015.collection.d.ts",
    "lib.es2015.core.d.ts",
    "lib.es2015.d.ts",
    "lib.es2015.generator.d.ts",
    "lib.es2015.iterable.d.ts",
    "lib.es2015.promise.d.ts",
    "lib.es2015.proxy.d.ts",
    "lib.es2015.reflect.d.ts",
    "lib.es2015.symbol.d.ts",
    "lib.es2015.symbol.wellknown.d.ts",
    "lib.es2016.array.include.d.ts",
    "lib.es2016.d.ts",
    "lib.es2016.full.d.ts",
    "lib.es2016.intl.d.ts",
    "lib.es2017.arraybuffer.d.ts",
    "lib.es2017.d.ts",
    "lib.es2017.date.d.ts",
    "lib.es2017.full.d.ts",
    "lib.es2017.intl.d.ts",
    "lib.es2017.object.d.ts",
    "lib.es2017.sharedmemory.d.ts",
    "lib.es2017.string.d.ts",
    "lib.es2017.typedarrays.d.ts",
    "lib.es2018.asyncgenerator.d.ts",
    "lib.es2018.asynciterable.d.ts",
    "lib.es2018.d.ts",
    "lib.es2018.full.d.ts",
    "lib.es2018.intl.d.ts",
    "lib.es2018.promise.d.ts",
    "lib.es2018.regexp.d.ts",
    "lib.es2019.array.d.ts",
    "lib.es2019.d.ts",
    "lib.es2019.full.d.ts",
    "lib.es2019.intl.d.ts",
    "lib.es2019.object.d.ts",
    "lib.es2019.string.d.ts",
    "lib.es2019.symbol.d.ts",
    "lib.es2020.bigint.d.ts",
    "lib.es2020.d.ts",
    "lib.es2020.date.d.ts",
    "lib.es2020.full.d.ts",
    "lib.es2020.intl.d.ts",
    "lib.es2020.number.d.ts",
    "lib.es2020.promise.d.ts",
    "lib.es2020.sharedmemory.d.ts",
    "lib.es2020.string.d.ts",
    "lib.es2020.symbol.wellknown.d.ts",
    "lib.es2021.d.ts",
    "lib.es2021.full.d.ts",
    "lib.es2021.intl.d.ts",
    "lib.es2021.promise.d.ts",
    "lib.es2021.string.d.ts",
    "lib.es2021.weakref.d.ts",
    "lib.es2022.array.d.ts",
    "lib.es2022.d.ts",
    "lib.es2022.error.d.ts",
    "lib.es2022.full.d.ts",
    "lib.es2022.intl.d.ts",
    "lib.es2022.object.d.ts",
    "lib.es2022.regexp.d.ts",
    "lib.es2022.string.d.ts",
    "lib.es2023.array.d.ts",
    "lib.es2023.collection.d.ts",
    "lib.es2023.d.ts",
    "lib.es2023.full.d.ts",
    "lib.es2023.intl.d.ts",
    "lib.es2024.arraybuffer.d.ts",
    "lib.es2024.collection.d.ts",
    "lib.es2024.d.ts",
    "lib.es2024.full.d.ts",
    "lib.es2024.object.d.ts",
    "lib.es2024.promise.d.ts",
    "lib.es2024.regexp.d.ts",
    "lib.es2024.sharedmemory.d.ts",
    "lib.es2024.string.d.ts",
    "lib.es2025.collection.d.ts",
    "lib.es2025.d.ts",
    "lib.es2025.float16.d.ts",
    "lib.es2025.full.d.ts",
    "lib.es2025.intl.d.ts",
    "lib.es2025.iterator.d.ts",
    "lib.es2025.promise.d.ts",
    "lib.es2025.regexp.d.ts",
    "lib.es2026.array.d.ts",
    "lib.es2026.collection.d.ts",
    "lib.es2026.d.ts",
    "lib.es2026.error.d.ts",
    "lib.es2026.full.d.ts",
    "lib.es2026.iterator.d.ts",
    "lib.es2026.json.d.ts",
    "lib.es2026.math.d.ts",
    "lib.es2026.typedarrays.d.ts",
    "lib.es5.d.ts",
    "lib.es6.d.ts",
    "lib.esnext.d.ts",
    "lib.esnext.date.d.ts",
    "lib.esnext.decorators.d.ts",
    "lib.esnext.disposable.d.ts",
    "lib.esnext.full.d.ts",
    "lib.esnext.intl.d.ts",
    "lib.esnext.iterator.d.ts",
    "lib.esnext.modulesource.d.ts",
    "lib.esnext.promise.d.ts",
    "lib.esnext.sharedmemory.d.ts",
    "lib.esnext.temporal.d.ts",
    "lib.scripthost.d.ts",
    "lib.webworker.asynciterable.d.ts",
    "lib.webworker.d.ts",
    "lib.webworker.importscripts.d.ts",
    "lib.webworker.iterable.d.ts",
];

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::panic,
    clippy::arithmetic_side_effects
)]
mod tests {
    use super::*;

    /// Go panics on a write to the embedded file system; here the write
    /// fails with the panic's text (D-079), and other paths go through.
    #[test]
    fn writes_to_the_embedded_file_system_fail() {
        let fs = wrap_fs(crate::frontend::vfs::osvfs_fs());
        let lib = format!("{}/lib.es5.d.ts", lib_path());
        assert!(fs.file_exists(&lib));
        let text = |err: FsError| match err {
            FsError::Other(text) => text,
            other => panic!("{other:?}"),
        };
        assert_eq!(
            text(fs.write_file(&lib, "x").unwrap_err()),
            "cannot write to embedded file system"
        );
        assert_eq!(
            text(fs.append_file(&lib, "x").unwrap_err()),
            "cannot write to embedded file system"
        );
        assert_eq!(
            text(fs.remove(&lib).unwrap_err()),
            "cannot remove from embedded file system"
        );
        assert_eq!(
            text(fs.chtimes(&lib, None, None).unwrap_err()),
            "cannot change times on embedded file system"
        );
        assert_eq!(bundled_text(&lib).map(|text| text.is_empty()), Some(false));
        assert_eq!(bundled_text("bundled:///libs/missing.d.ts"), None);
    }

    /// The list is the checkout's library directory, every file of it and
    /// nothing else (Go generates `LibNames` from the directory): a pin bump
    /// that adds or removes a library file fails here until the list
    /// follows.
    #[test]
    fn the_list_is_the_library_directory_of_the_pinned_checkout() {
        let mut names: Vec<String> = std::fs::read_dir(libs_dir())
            .unwrap_or_else(|err| panic!("{}: {err}", libs_dir().display()))
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .filter(|name| name.starts_with("lib") && name.ends_with(".d.ts"))
            .collect();
        names.sort();
        assert_eq!(names, LIB_NAMES);
    }

    /// A library file is the checkout's bytes, its size their length, and a
    /// name the list lacks exists nowhere, even one that leads to a file of
    /// the checkout.
    #[test]
    fn a_library_file_is_the_checkouts_bytes() {
        let fs = wrap_fs(crate::frontend::vfs::osvfs_fs());
        let lib = format!("{}/lib.es5.d.ts", lib_path());
        let bytes = std::fs::read(libs_dir().join("lib.es5.d.ts")).unwrap();
        let (text, ok) = fs.read_file(&lib);
        assert!(ok);
        assert_eq!(text.as_bytes(), bytes);
        assert_eq!(
            fs.stat(&lib).unwrap().size,
            i64::try_from(bytes.len()).unwrap()
        );
        let unlisted = "bundled:///libs/../bundled.go";
        assert!(libs_dir().join("../bundled.go").is_file());
        assert!(!fs.file_exists(unlisted));
        assert_eq!(fs.read_file(unlisted), (String::new(), false));
        assert!(fs.stat(unlisted).is_none());
        assert!(!fs.file_exists("bundled:///lib.es5.d.ts"));
        assert!(fs.stat("bundled:///").unwrap().is_dir());
        assert!(!fs.directory_exists("bundled:///"));
        assert!(fs.directory_exists("bundled:///libs"));
    }
}
