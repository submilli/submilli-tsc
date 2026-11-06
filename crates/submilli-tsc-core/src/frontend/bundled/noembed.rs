//! Go: internal/bundled/noembed.go (the `noembed` build, cargo feature
//! `noembed`).
//!
//! The lib files are next to the executable, as in Go's release builds and
//! the npm packages (`lib/tsc` and `lib/lib.*.d.ts`). Programs name them by
//! their real path, and they are read like any other file.

use crate::frontend::prelude::*;

// Go: noembed.go:16 embedded
// PORT: renamed; the Go names `Embedded` and `embedded` share a snake name.
pub(super) const EMBEDDED_UNEXPORTED: bool = false;

// Go: noembed.go:18 wrapFS
pub fn wrap_fs(fs: Rc<dyn Fs>) -> Rc<dyn Fs> {
    fs
}

// Go: noembed.go:22 executableDir
// PORT: `None` where Go panics ("bundled: failed to get executable path").
fn executable_dir() -> Option<String> {
    let exe = crate::frontend::osutil::executable().ok()?;
    let exe = normalize_slashes(&exe);
    let exe = osvfs_fs().realpath(&exe);
    Some(get_directory_path(&exe))
}

/// Go `libPath()`: the directory of the executable.
// Go: noembed.go:31 libPath
// PORT: Go computes it once for the process; the port asks at each call (a
// host asks once), so nothing is held for the process. Go panics when the
// executable path is unknown or the directory has no lib.d.ts ("this
// executable may be misplaced"); here the path is "" or the directory, and a
// program that names a lib reports the file it cannot read, as for any other
// missing file (D-079). Go returns TestingLibPath() in a test binary. That
// branch is not ported: the protected tests run on the default (embed)
// build, and a noembed test binary needs the lib files next to it
// (scripts/copy-libs.sh).
pub fn lib_path() -> String {
    executable_dir().unwrap_or_default()
}

/// Always `None`: nothing is embedded, so a lib text is read from its file.
// PORT: not in Go (see embed.rs).
#[must_use]
pub fn bundled_text(_path: &str) -> Option<&'static str> {
    None
}

// Go: noembed.go:45 IsBundled
pub fn is_bundled(_path: &str) -> bool {
    false
}
