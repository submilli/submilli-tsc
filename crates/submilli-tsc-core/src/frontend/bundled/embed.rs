//! Go: internal/bundled/embed.go and embed_generated.go (the `!noembed`
//! build, the default).
//!
//! PORT: the pinned reference build embeds the libs and names them
//! `bundled:///libs/lib.*.d.ts` (see the oracle `*.files.txt` lists). The
//! lib texts come from `crates/submilli-tsc-core/libs`, a copy of the pinned
//! `internal/bundled/libs` (see its PROVENANCE.md).

use crate::frontend::prelude::*;
use std::time::SystemTime;

// Go: embed.go:14 embedded
// PORT: renamed; the Go names `Embedded` and `embedded` share a snake name.
pub(super) const EMBEDDED_UNEXPORTED: bool = true;

// Go: embed.go:16 scheme
const SCHEME: &str = "bundled:///";

// Go: embed.go:18 splitPath
fn split_path(path: &str) -> Option<&str> {
    path.strip_prefix(SCHEME)
}

// Go: embed.go:22 libPath
pub fn lib_path() -> String {
    format!("{SCHEME}libs")
}

/// The embedded text of bundled path `path` (for example
/// `bundled:///libs/lib.dom.d.ts`), with no copy. `None` for other paths.
// PORT: Go's `ReadFile` returns this string directly; the `Fs` trait copies it.
#[must_use]
pub fn bundled_text(path: &str) -> Option<&'static str> {
    embedded_contents(split_path(path)?)
}

// Go: embed.go:26 IsBundled
pub fn is_bundled(path: &str) -> bool {
    split_path(path).is_some()
}

// wrappedFS is implemented directly rather than going through [io/fs.FS].
// Our vfs.FS works with file contents in terms of strings, and that's
// what go:embed does under the hood, but going through fs.FS will cause
// copying to []byte and back.

// Go: embed.go:36 wrappedFS
struct WrappedFs {
    fs: Rc<dyn Fs>,
}

// Go: embed.go:42 wrapFS
pub fn wrap_fs(fs: Rc<dyn Fs>) -> Rc<dyn Fs> {
    Rc::new(WrappedFs { fs })
}

impl Fs for WrappedFs {
    // Go: embed.go:45 UseCaseSensitiveFileNames (at 673a5f17d713; ts#64159 makes it CaseSensitivity, bundled/embed.go:46)
    fn use_case_sensitive_file_names(&self) -> bool {
        self.fs.use_case_sensitive_file_names()
    }

    // Go: embed.go:50 FileExists
    fn file_exists(&self, path: &str) -> bool {
        if let Some(rest) = split_path(path) {
            return embedded_len(rest).is_some();
        }
        self.fs.file_exists(path)
    }

    // Go: embed.go:58 ReadFile
    // PORT: Go returns the embedded string without a copy. The `Fs` trait
    // returns an owned String, so the text is copied.
    fn read_file(&self, path: &str) -> (String, bool) {
        if let Some(rest) = split_path(path) {
            return match embedded_contents(rest) {
                Some(contents) => (contents.to_string(), true),
                None => (String::new(), false),
            };
        }
        self.fs.read_file(path)
    }

    // PORT: not in Go, whose `ReadFile` copies nothing.
    fn static_text(&self, path: &str) -> Option<&'static str> {
        bundled_text(path)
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
    fn stat(&self, path: &str) -> Option<FileInfo> {
        if let Some(rest) = split_path(path) {
            if rest.is_empty() || rest == "libs" {
                return Some(new_file_info(rest, FileMode::DIR, 0));
            }
            if let Some(len) = embedded_len(rest) {
                let lib_name = rest.strip_prefix("libs/").unwrap_or(rest);
                let size = i64::try_from(len).unwrap_or(i64::MAX);
                return Some(new_file_info(lib_name, FileMode(0), size));
            }
            return None;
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

// Go: embed_generated.go:244 embeddedContents
// PORT: Go builds a map once for the process; the port searches the list of
// about a hundred libs, which holds nothing for the process.
fn embedded_contents(rest: &str) -> Option<&'static str> {
    EMBEDDED_CONTENTS
        .iter()
        .find(|(name, _)| *name == rest)
        .map(|(_, text)| *text)
}

/// The size of lib `rest` (`embedded_contents`) in bytes.
fn embedded_len(rest: &str) -> Option<usize> {
    embedded_contents(rest).map(str::len)
}

/// One `EMBEDDED_CONTENTS` entry (see `bundled_lib!`): the path and the text.
type EmbeddedLib = (&'static str, &'static str);

// PORT: one `EMBEDDED_CONTENTS` entry, from `crates/submilli-tsc-core/libs`: the
// path and the text. The include path is relative to this file.
// `crates/submilli-tsc-core/scripts/copy-libs.sh` copies the same set for a noembed
// build.
macro_rules! bundled_lib {
    ($name:literal) => {
        (
            concat!("libs/", $name),
            include_str!(concat!("../../../libs/", $name)),
        )
    };
}

// Go: embed_generated.go:9 (the go:embed variables)
static EMBEDDED_CONTENTS: &[EmbeddedLib] = &[
    bundled_lib!("lib.d.ts"),
    bundled_lib!("lib.decorators.d.ts"),
    bundled_lib!("lib.decorators.legacy.d.ts"),
    bundled_lib!("lib.dom.asynciterable.d.ts"),
    bundled_lib!("lib.dom.d.ts"),
    bundled_lib!("lib.dom.iterable.d.ts"),
    bundled_lib!("lib.es2015.collection.d.ts"),
    bundled_lib!("lib.es2015.core.d.ts"),
    bundled_lib!("lib.es2015.d.ts"),
    bundled_lib!("lib.es2015.generator.d.ts"),
    bundled_lib!("lib.es2015.iterable.d.ts"),
    bundled_lib!("lib.es2015.promise.d.ts"),
    bundled_lib!("lib.es2015.proxy.d.ts"),
    bundled_lib!("lib.es2015.reflect.d.ts"),
    bundled_lib!("lib.es2015.symbol.d.ts"),
    bundled_lib!("lib.es2015.symbol.wellknown.d.ts"),
    bundled_lib!("lib.es2016.array.include.d.ts"),
    bundled_lib!("lib.es2016.d.ts"),
    bundled_lib!("lib.es2016.full.d.ts"),
    bundled_lib!("lib.es2016.intl.d.ts"),
    bundled_lib!("lib.es2017.arraybuffer.d.ts"),
    bundled_lib!("lib.es2017.d.ts"),
    bundled_lib!("lib.es2017.date.d.ts"),
    bundled_lib!("lib.es2017.full.d.ts"),
    bundled_lib!("lib.es2017.intl.d.ts"),
    bundled_lib!("lib.es2017.object.d.ts"),
    bundled_lib!("lib.es2017.sharedmemory.d.ts"),
    bundled_lib!("lib.es2017.string.d.ts"),
    bundled_lib!("lib.es2017.typedarrays.d.ts"),
    bundled_lib!("lib.es2018.asyncgenerator.d.ts"),
    bundled_lib!("lib.es2018.asynciterable.d.ts"),
    bundled_lib!("lib.es2018.d.ts"),
    bundled_lib!("lib.es2018.full.d.ts"),
    bundled_lib!("lib.es2018.intl.d.ts"),
    bundled_lib!("lib.es2018.promise.d.ts"),
    bundled_lib!("lib.es2018.regexp.d.ts"),
    bundled_lib!("lib.es2019.array.d.ts"),
    bundled_lib!("lib.es2019.d.ts"),
    bundled_lib!("lib.es2019.full.d.ts"),
    bundled_lib!("lib.es2019.intl.d.ts"),
    bundled_lib!("lib.es2019.object.d.ts"),
    bundled_lib!("lib.es2019.string.d.ts"),
    bundled_lib!("lib.es2019.symbol.d.ts"),
    bundled_lib!("lib.es2020.bigint.d.ts"),
    bundled_lib!("lib.es2020.d.ts"),
    bundled_lib!("lib.es2020.date.d.ts"),
    bundled_lib!("lib.es2020.full.d.ts"),
    bundled_lib!("lib.es2020.intl.d.ts"),
    bundled_lib!("lib.es2020.number.d.ts"),
    bundled_lib!("lib.es2020.promise.d.ts"),
    bundled_lib!("lib.es2020.sharedmemory.d.ts"),
    bundled_lib!("lib.es2020.string.d.ts"),
    bundled_lib!("lib.es2020.symbol.wellknown.d.ts"),
    bundled_lib!("lib.es2021.d.ts"),
    bundled_lib!("lib.es2021.full.d.ts"),
    bundled_lib!("lib.es2021.intl.d.ts"),
    bundled_lib!("lib.es2021.promise.d.ts"),
    bundled_lib!("lib.es2021.string.d.ts"),
    bundled_lib!("lib.es2021.weakref.d.ts"),
    bundled_lib!("lib.es2022.array.d.ts"),
    bundled_lib!("lib.es2022.d.ts"),
    bundled_lib!("lib.es2022.error.d.ts"),
    bundled_lib!("lib.es2022.full.d.ts"),
    bundled_lib!("lib.es2022.intl.d.ts"),
    bundled_lib!("lib.es2022.object.d.ts"),
    bundled_lib!("lib.es2022.regexp.d.ts"),
    bundled_lib!("lib.es2022.string.d.ts"),
    bundled_lib!("lib.es2023.array.d.ts"),
    bundled_lib!("lib.es2023.collection.d.ts"),
    bundled_lib!("lib.es2023.d.ts"),
    bundled_lib!("lib.es2023.full.d.ts"),
    bundled_lib!("lib.es2023.intl.d.ts"),
    bundled_lib!("lib.es2024.arraybuffer.d.ts"),
    bundled_lib!("lib.es2024.collection.d.ts"),
    bundled_lib!("lib.es2024.d.ts"),
    bundled_lib!("lib.es2024.full.d.ts"),
    bundled_lib!("lib.es2024.object.d.ts"),
    bundled_lib!("lib.es2024.promise.d.ts"),
    bundled_lib!("lib.es2024.regexp.d.ts"),
    bundled_lib!("lib.es2024.sharedmemory.d.ts"),
    bundled_lib!("lib.es2024.string.d.ts"),
    bundled_lib!("lib.es2025.collection.d.ts"),
    bundled_lib!("lib.es2025.d.ts"),
    bundled_lib!("lib.es2025.float16.d.ts"),
    bundled_lib!("lib.es2025.full.d.ts"),
    bundled_lib!("lib.es2025.intl.d.ts"),
    bundled_lib!("lib.es2025.iterator.d.ts"),
    bundled_lib!("lib.es2025.promise.d.ts"),
    bundled_lib!("lib.es2025.regexp.d.ts"),
    bundled_lib!("lib.es2026.array.d.ts"),
    bundled_lib!("lib.es2026.collection.d.ts"),
    bundled_lib!("lib.es2026.d.ts"),
    bundled_lib!("lib.es2026.error.d.ts"),
    bundled_lib!("lib.es2026.full.d.ts"),
    bundled_lib!("lib.es2026.iterator.d.ts"),
    bundled_lib!("lib.es2026.json.d.ts"),
    bundled_lib!("lib.es2026.math.d.ts"),
    bundled_lib!("lib.es2026.typedarrays.d.ts"),
    bundled_lib!("lib.es5.d.ts"),
    bundled_lib!("lib.es6.d.ts"),
    bundled_lib!("lib.esnext.d.ts"),
    bundled_lib!("lib.esnext.date.d.ts"),
    bundled_lib!("lib.esnext.decorators.d.ts"),
    bundled_lib!("lib.esnext.disposable.d.ts"),
    bundled_lib!("lib.esnext.full.d.ts"),
    bundled_lib!("lib.esnext.intl.d.ts"),
    bundled_lib!("lib.esnext.iterator.d.ts"),
    bundled_lib!("lib.esnext.modulesource.d.ts"),
    bundled_lib!("lib.esnext.promise.d.ts"),
    bundled_lib!("lib.esnext.sharedmemory.d.ts"),
    bundled_lib!("lib.esnext.temporal.d.ts"),
    bundled_lib!("lib.scripthost.d.ts"),
    bundled_lib!("lib.webworker.asynciterable.d.ts"),
    bundled_lib!("lib.webworker.d.ts"),
    bundled_lib!("lib.webworker.importscripts.d.ts"),
    bundled_lib!("lib.webworker.iterable.d.ts"),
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
        assert_eq!(
            embedded_contents("libs/lib.es5.d.ts").map(str::is_empty),
            Some(false)
        );
        assert_eq!(embedded_contents("libs/missing.d.ts"), None);
    }
}
