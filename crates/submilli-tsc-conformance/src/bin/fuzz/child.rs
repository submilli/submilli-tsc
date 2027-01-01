//! The processes that the fuzzer starts: each ends with the one that started
//! it, and keeps its files in that one's directory.

use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

/// The option of a process that another started: the directory for its files.
pub const UNDER: &str = "--under";

/// A directory of this process for its and its children's files, removed
/// when this is dropped.
pub struct Directory(PathBuf);

impl Directory {
    /// # Errors
    ///
    /// It cannot be made.
    pub fn new() -> Result<Self, String> {
        let path = std::env::temp_dir().join(format!("submilli-tsc-fuzz-{}", std::process::id()));
        std::fs::create_dir_all(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        Ok(Self(path))
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Directory {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Starts this program with `args`, its files in `directory`. Its input stays
/// open as long as this process lives ([`end_with_the_starter`]).
///
/// # Errors
///
/// It cannot start.
pub fn start(directory: &Path, args: &[String], errors: Stdio) -> Result<Child, String> {
    let program = std::env::current_exe().map_err(|error| error.to_string())?;
    Command::new(program)
        .args(args)
        .arg(UNDER)
        .arg(directory)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(errors)
        .spawn()
        .map_err(|error| format!("a worker cannot start: {error}"))
}

/// Ends this process with the one that started it, which holds its input
/// open: one that is killed leaves no input running without its limits.
pub fn end_with_the_starter() {
    std::thread::spawn(|| {
        let _ = std::io::stdin().read_to_end(&mut Vec::new());
        std::process::exit(2);
    });
}
