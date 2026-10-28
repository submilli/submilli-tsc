//! Go: execute/tsc/compile.go (the `tsc` system interface, exit status and
//! compile result types), plus the `osSys` system of cmd/tsc/sys.go.
//!
//! PORT: Go `io.Writer` is `Writer` (a shared `std::io::Write`). The
//! frontend file system is `Rc`, so the system and the writers are `Rc`
//! too and stay on one thread. A build compiles every project on the
//! orchestrator thread, so no writer is shared across threads. Go
//! `ErrorWriter()` (`ErrorWriter`) is `Send`: Go's content mapper logger
//! wrote to it from another thread (DEL-001 deleted the content mappers).

use crate::prelude::*;

use std::time::{Duration, SystemTime};

use crate::emitter::program_emit::EmitResult;
use crate::execute::tsc::stdio;
use crate::frontend::tsoptions::ParseConfigHost;
use crate::frontend::vfs::Fs;
use crate::gostd::{Context, GoError};
// PORT: testing (`CommandLineTesting`)
use crate::frontend::compiler::TraceFn;
use crate::frontend::tspath::Path;
use crate::locale::Locale;
use std::sync::{Arc, Mutex};

/// Go `io.Writer`. A caller that wants the text back (Go `bytes.Buffer`)
/// keeps its own `Rc<RefCell<Vec<u8>>>` and passes a clone as a `Writer`.
pub type Writer = Rc<RefCell<dyn std::io::Write>>;

/// Writes `text` to `w`. Go ignores the `fmt.Fprint` error, so this does too.
// PORT: `text` is the port form of a Go string (see
// `scanner_util::GO_STRING_MARKER`), and a writer keeps that form. The
// process output writes the Go bytes (`GoOutput`, `write_go_output`).
pub fn write_str(w: &Writer, text: &str) {
    let _ = w.borrow_mut().write_all(text.as_bytes());
}

/// Writes the Go bytes of the port form output `bytes` to `out` (see
/// `scanner_util::GO_STRING_MARKER`). Bytes that are not UTF-8 are written
/// unchanged.
pub fn write_go_output(out: &mut dyn std::io::Write, bytes: &[u8]) -> std::io::Result<()> {
    match std::str::from_utf8(bytes) {
        Ok(text) => out.write_all(&go_string_bytes(text)),
        Err(_) => out.write_all(bytes),
    }
}

/// Go `os.Stdout` as the system writer: it writes the Go bytes of each port
/// form write (see `write_go_output`) through `stdio::CliStdout`, which
/// waits on a non-blocking pipe and ends the process by SIGPIPE when the
/// reader is gone, as Go does. `write_str` writes whole strings, so a write
/// never splits a unit.
pub struct GoOutput;

impl std::io::Write for GoOutput {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        write_go_output(&mut stdio::CliStdout, buf)?;
        Ok(buf.len())
    }

    // One write also for an empty `buf`, as Go `fmt.Fprint`.
    fn write_all(&mut self, buf: &[u8]) -> std::io::Result<()> {
        write_go_output(&mut stdio::CliStdout, buf)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        stdio::CliStdout.flush()
    }
}

/// Go `os.Stderr` as the system error writer: it writes the Go bytes of
/// each port form write through `stdio::Stderr`, as `GoOutput` does for
/// stdout.
pub struct GoErrorOutput;

impl std::io::Write for GoErrorOutput {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        write_go_output(&mut stdio::Stderr, buf)?;
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        stdio::Stderr.flush()
    }
}

/// Go `io.Writer` of `System.ErrorWriter()`. It is `Send` and has its own
/// lock: Go's content mapper logger wrote to it from a mapper's stderr
/// thread.
pub type ErrorWriter = Arc<Mutex<dyn std::io::Write + Send>>;

// Go: execute/tsc/compile.go:22 System
// PORT: Go `FS()` returns the shared `vfs.FS`. Go `time.Time` is
// `SystemTime` and `time.Duration` is `Duration`. Go `Spawn` (tsgo#4712),
// which starts content mapper processes, went with the content mappers
// (DEL-001). Go `GetEnvironmentVariable` returns `(string, bool)` as `os.LookupEnv` does
// (ts#63941): the bool says the variable is set, also when it is empty.
pub trait System {
    fn writer(&self) -> Writer;
    fn error_writer(&self) -> ErrorWriter;
    fn fs(&self) -> Rc<dyn Fs>;
    fn default_library_path(&self) -> String;
    fn get_current_directory(&self) -> String;
    fn write_output_is_tty(&self) -> bool;
    fn get_width_of_terminal(&self) -> i32;
    fn get_environment_variable(&self, name: &str) -> (String, bool);

    fn now(&self) -> SystemTime;
    fn since_start(&self) -> Duration;

    /// PORT: not in Go. True when a write through the osvfs of any thread
    /// (`osvfs_fs()`) reaches `fs()`, so the emit of `tsc -b` can write from
    /// the checker threads (build/build_task.rs `new_task_write_file`): the
    /// OS system, and a test system, whose tests install their file system
    /// as the osvfs. False when only this thread can reach `fs()`.
    fn emit_writes_through_osvfs(&self) -> bool {
        true
    }

    /// PORT: not in Go. How each emit write reaches the client when it is
    /// a client call (the API build with `--callbacks writeFile`), else
    /// None. `tsc -b` writes after a failed write by it
    /// (`execute::incremental::emit_files::flush_client_writes`).
    fn client_writes(&self) -> Option<crate::execute::incremental::emit_files::ClientWrites> {
        None
    }
}

/// Go `tsc.System` as a `tsoptions.ParseConfigHost` (Go passes `sys`
/// where a `ParseConfigHost` is needed; it has `FS()` and
/// `GetCurrentDirectory()`).
pub struct SystemParseConfigHost<'a>(pub &'a dyn System);

impl ParseConfigHost for SystemParseConfigHost<'_> {
    fn fs(&self) -> Rc<dyn Fs> {
        self.0.fs()
    }

    fn get_current_directory(&self) -> String {
        self.0.get_current_directory()
    }
}

// Go: execute/tsc/compile.go:50 ExitStatus
#[derive(Clone, Copy, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[repr(i32)]
pub enum ExitStatus {
    #[default]
    Success = 0,
    DiagnosticsPresentOutputsSkipped = 1,
    DiagnosticsPresentOutputsGenerated = 2,
    InvalidProjectOutputsSkipped = 3,
    ProjectReferenceCycleOutputsSkipped = 4,
    NotImplemented = 5,
}

impl ExitStatus {
    /// The process exit code (Go `os.Exit(int(status))`).
    pub fn code(self) -> i32 {
        self as i32
    }

    /// The status for an exit code, or `None` for an unknown code. The Go
    /// baseline runner uses it to read a child's status back.
    pub fn from_code(code: i32) -> Option<ExitStatus> {
        Some(match code {
            0 => ExitStatus::Success,
            1 => ExitStatus::DiagnosticsPresentOutputsSkipped,
            2 => ExitStatus::DiagnosticsPresentOutputsGenerated,
            3 => ExitStatus::InvalidProjectOutputsSkipped,
            4 => ExitStatus::ProjectReferenceCycleOutputsSkipped,
            5 => ExitStatus::NotImplemented,
            _ => return None,
        })
    }
}

/// The exit code of a goport bin that hit unported code or another panic,
/// or whose work thread failed. It is outside the Go `ExitStatus` range (0
/// to 5), so it never looks like a tsgo status. 70 is `EX_SOFTWARE`
/// (internal software error).
pub const EXIT_UNPORTED: i32 = 70;

/// PORT: a panic on a Go goroutine without `recover` ends the Go process.
/// A Go panic that the port keeps (`core::go_panic`) ends it as the Go
/// runtime does: `panic: <message>` on stderr and `EXIT_GO_PANIC` (2).
/// Any other panic is a port gap and ends it the way `bin/goport.rs` ends a
/// failed run: the unported report on stderr and `EXIT_UNPORTED` (70). The
/// panic hook already printed such a panic.
pub fn go_crash(payload: Box<dyn std::any::Any + Send>) -> ! {
    use std::io::Write as _;
    if crate::core::print_go_panic(payload.as_ref()) {
        std::process::exit(crate::core::EXIT_GO_PANIC);
    }
    let mut stderr = std::io::stderr().lock();
    for (name, count) in crate::core::unported_report() {
        let _ = writeln!(stderr, "unported: {name} {count}");
    }
    let _ = stderr.flush();
    std::process::exit(EXIT_UNPORTED);
}

// Go: execute/tsc/compile.go:61 Watcher
pub trait Watcher {
    fn do_cycle(&mut self);

    /// PORT: not in Go. Go tests assert the concrete type
    /// (`result.Watcher.(*execute.Watcher)`); a Rust test downcasts this.
    fn as_any(&self) -> &dyn std::any::Any;
}

// Go: execute/tsc/compile.go:65 CommandLineResult
#[derive(Default)]
pub struct CommandLineResult {
    pub status: ExitStatus,
    pub watcher: Option<Box<dyn Watcher>>,
}

// Go: execute/tsc/compile.go:70 CommandLineTesting
// PORT: testing. The Go test harness hook (tsctests/sys.go `TestSys`).
// Every real run passes `None` (Go nil), so it takes the Go nil paths. Go
// `io.Writer` is `Writer`. Go `*collections.SyncMap[tspath.Path,
// time.Time]` is the build host `m_times`, a `Mutex` (`None` is the Go zero
// time).
pub trait CommandLineTesting {
    // Ensure that all emitted files are timestamped in order to ensure they are deterministic for test baseline
    fn on_emitted_files(
        &self,
        result: &EmitResult,
        m_times_cache: Option<&Mutex<FxHashMap<Path, Option<SystemTime>>>>,
    );
    fn on_list_files_start(&self, w: &Writer);
    fn on_list_files_end(&self, w: &Writer);
    fn on_statistics_start(&self, w: &Writer);
    fn on_statistics_end(&self, w: &Writer);
    fn on_build_status_report_start(&self, w: &Writer);
    fn on_build_status_report_end(&self, w: &Writer);
    fn on_watch_status_report_start(&self);
    fn on_watch_status_report_end(&self);
    fn get_trace(&self, w: Writer, locale: Locale) -> TraceFn;
    fn on_program(&self, program: &crate::execute::incremental::program::Program);
}

// Go: execute/tsc/compile.go:99 CompileTimes
// PORT: Go keeps `bindTime`, `checkTime`, `totalTime` and `emitTime`
// unexported; the bins set them, so all fields are public.
#[derive(Clone, Debug, Default)]
pub struct CompileTimes {
    pub config_time: Duration,
    pub parse_time: Duration,
    pub bind_time: Duration,
    pub check_time: Duration,
    pub total_time: Duration,
    pub emit_time: Duration,
    pub build_info_read_time: Duration,
    pub changes_compute_time: Duration,
}

// Go: execute/tsc/compile.go:110 CompileAndEmitResult
// PORT: Go `*compiler.EmitResult` is never nil after `EmitFilesAndReportErrors`,
// so it is a value here (`Default` for the Go zero result). Go `times` is a
// pointer shared with the caller's `CompileTimes`.
#[derive(Clone, Default)]
pub struct CompileAndEmitResult {
    pub diagnostics: Vec<Diagnostic>,
    pub emit_result: EmitResult,
    pub status: ExitStatus,
    pub(crate) times: Rc<RefCell<CompileTimes>>,
}

// Go: cmd/tsc/sys.go:19 osSys
// PORT: added here so the library and the bins share one system.
pub struct OsSystem {
    writer: Writer,
    fs: Rc<dyn Fs>,
    default_library_path: String,
    cwd: String,
    start: std::time::Instant,
}

// Go: cmd/tsc/sys.go:124 newSystem
// PORT: Go exits with `ExitStatusInvalidProject_OutputsSkipped` when the
// current directory cannot be read; this returns that status instead. The
// error goes to Go `os.Stderr` (`stdio::Stderr`): with a stderr pipe that
// has no reader, the write ends the process by SIGPIPE, as Go's
// `epipecheck` does (`tests/tsgo_panic_hook.rs`).
pub fn new_os_system() -> Result<OsSystem, ExitStatus> {
    let cwd = match crate::frontend::vfs::os_current_dir() {
        Ok(cwd) => cwd,
        Err(err) => {
            use std::io::Write as _;
            // Go: fmt.Fprintf ignores the write error.
            let _ = writeln!(
                stdio::Stderr,
                "Error getting current directory: {}",
                crate::frontend::vfs::getwd_error_text(&err)
            );
            return Err(ExitStatus::InvalidProjectOutputsSkipped);
        }
    };
    Ok(OsSystem {
        cwd: crate::frontend::tspath::normalize_path(&cwd),
        fs: crate::frontend::bundled::wrap_fs(crate::frontend::vfs::osvfs_fs()),
        default_library_path: crate::frontend::bundled::lib_path(),
        writer: Rc::new(RefCell::new(GoOutput)),
        start: std::time::Instant::now(),
    })
}

impl OsSystem {
    /// The system with `writer` in place of stdout. A bin that keeps its
    /// output in a buffer, or streams it, uses this.
    pub fn with_writer(mut self, writer: Writer) -> OsSystem {
        self.writer = writer;
        self
    }

    /// The system with `start` as its start time. Go `SinceStart` counts
    /// from the process start, which a bin can read before it makes the
    /// system.
    pub fn with_start(mut self, start: std::time::Instant) -> OsSystem {
        self.start = start;
        self
    }
}

impl System for OsSystem {
    // Go: cmd/tsc/sys.go:47 Writer
    fn writer(&self) -> Writer {
        self.writer.clone()
    }
    // Go: cmd/tsc/sys.go:51 ErrorWriter (tsgo#4712)
    fn error_writer(&self) -> ErrorWriter {
        Arc::new(Mutex::new(GoErrorOutput))
    }
    // Go: cmd/tsc/sys.go:35 FS
    fn fs(&self) -> Rc<dyn Fs> {
        self.fs.clone()
    }
    // Go: cmd/tsc/sys.go:39 DefaultLibraryPath
    fn default_library_path(&self) -> String {
        self.default_library_path.clone()
    }
    // Go: cmd/tsc/sys.go:43 GetCurrentDirectory
    fn get_current_directory(&self) -> String {
        self.cwd.clone()
    }
    // Go: cmd/tsc/sys.go:55 WriteOutputIsTTY
    fn write_output_is_tty(&self) -> bool {
        use std::io::IsTerminal;
        std::io::stdout().is_terminal()
    }
    // Go: cmd/tsc/sys.go:59 GetWidthOfTerminal
    // Go `term.GetSize(int(os.Stdout.Fd()))` is the TIOCGWINSZ ioctl on
    // stdout, and gives width 0 on error (golang.org/x/term v0.44.0
    // term_unix.go:59 getSize).
    // PORT: `rustix::termios::tcgetwinsize` makes the same ioctl, so this
    // crate needs no unsafe code. Off unix (Go: the Windows console call in
    // term_windows.go) the port has no size call and gives 0, as Go does on
    // an error.
    #[cfg(unix)]
    fn get_width_of_terminal(&self) -> i32 {
        match rustix::termios::tcgetwinsize(std::io::stdout()) {
            Ok(ws) => i32::from(ws.ws_col),
            Err(_) => 0,
        }
    }
    #[cfg(not(unix))]
    fn get_width_of_terminal(&self) -> i32 {
        0
    }
    // Go: cmd/tsc/sys.go:64 GetEnvironmentVariable (ts#63941)
    // PORT: Go `os.LookupEnv`. A set variable whose value is not UTF-8 is
    // set here too; its value is the lossy UTF-8 text (Go keeps the bytes).
    fn get_environment_variable(&self, name: &str) -> (String, bool) {
        match std::env::var_os(name) {
            Some(value) => (value.to_string_lossy().into_owned(), true),
            None => (String::new(), false),
        }
    }
    // Go: cmd/tsc/sys.go:31 Now
    fn now(&self) -> SystemTime {
        SystemTime::now()
    }
    // Go: cmd/tsc/sys.go:27 SinceStart
    fn since_start(&self) -> Duration {
        self.start.elapsed()
    }
}
