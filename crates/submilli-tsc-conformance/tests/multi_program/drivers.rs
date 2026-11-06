//! The drivers of the multi-program tests, run in a child process of this
//! test binary (test `__driver_child`). Until DEL-004 kept one binary they
//! were the bins `multiprog`, `live_programs`,
//! `typesyms` and `tsc`.
//!
//! `run_driver` starts the child in a directory with the driver's name and
//! arguments; the child runs the driver on a thread with a large stack,
//! writes what the driver printed to a file and exits with the driver's
//! exit code (1 when it panicked).
//!
//! `fresh <tsconfig> [--listFiles]` is the `tsc -p <tsconfig>` run of a
//! process of its own: it loads the project as `tsc -p` did (the config
//! parsed with the fresh options, then `Program::load`) and prints its report (`report::report`) as Go bytes. (The bin also
//! started the default lib parses early, `start_lib_prefetch`, a perf step
//! that this driver leaves out.)

use std::io::Write as _;
use std::path::Path;

use submilli_tsc::frontend::bundled;
use submilli_tsc::frontend::compiler::{ProgramOptions, new_cached_fs_compiler_host};
use submilli_tsc::frontend::tspath::normalize_path;
use submilli_tsc::frontend::vfs::{os_current_dir, osvfs_fs};
use submilli_tsc::program::{CheckerPool, Program};
use submilli_tsc::scanner_util::text_bytes;

const DRIVER_ENV: &str = "MULTI_PROGRAM_DRIVER";
const ARGS_ENV: &str = "MULTI_PROGRAM_ARGS";
const STDOUT_ENV: &str = "MULTI_PROGRAM_STDOUT";
/// Separates the arguments in `ARGS_ENV`.
const ARG_SEPARATOR: char = '\u{1f}';
/// The exit code of a driver that panicked.
const EXIT_FAILED: i32 = 1;

/// What one driver run gave.
pub struct DriverRun {
    pub status: i32,
    pub stdout: Vec<u8>,
    pub stderr: String,
}

impl DriverRun {
    pub fn success(&self) -> bool {
        self.status == 0
    }
}

/// Runs driver `name` with `args` in `cwd`.
pub fn run_driver(cwd: &Path, name: &str, args: &[String]) -> DriverRun {
    // A counter, not the clock: tests run on parallel threads, and two of them
    // can read one time (macOS gives microseconds).
    static NEXT_FILE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let stdout_file = std::env::temp_dir().join(format!(
        "multi-program-driver-{}-{}",
        std::process::id(),
        NEXT_FILE.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    let mut command = std::process::Command::new(std::env::current_exe().expect("test binary"));
    command
        .args([
            "--exact",
            "__driver_child",
            "--nocapture",
            "--test-threads",
            "1",
        ])
        .current_dir(cwd)
        .env(DRIVER_ENV, name)
        .env(ARGS_ENV, args.join(&ARG_SEPARATOR.to_string()))
        .env(STDOUT_ENV, &stdout_file)
        .stdin(std::process::Stdio::null());
    let output = command
        .output()
        .unwrap_or_else(|err| panic!("cannot run driver {name}: {err}"));
    let stdout = std::fs::read(&stdout_file).unwrap_or_default();
    let _ = std::fs::remove_file(&stdout_file);
    DriverRun {
        status: output.status.code().unwrap_or(EXIT_FAILED),
        stdout,
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    }
}

/// The child entry (test `__driver_child`). Returns at once unless
/// `run_driver` started this process; else it ends the process.
pub fn child_entry() {
    let Some(name) = std::env::var_os(DRIVER_ENV) else {
        return;
    };
    let name = name.to_string_lossy().into_owned();
    let args: Vec<String> = std::env::var(ARGS_ENV)
        .unwrap_or_default()
        .split(ARG_SEPARATOR)
        .filter(|arg| !arg.is_empty())
        .map(str::to_string)
        .collect();
    let stdout_file = std::env::var_os(STDOUT_ENV).expect("the stdout file");
    // A program stays on the thread that loaded it, so the whole run stays
    // on one thread.
    let worker = std::thread::Builder::new()
        .name(name.clone())
        .stack_size(submilli_tsc::program::COMPILE_STACK_BYTES)
        .spawn(move || {
            let mut stdout = String::new();
            let code = match name.as_str() {
                "multiprog" => super::multiprog::main(&args, &mut stdout),
                "live_programs" => super::live_programs::main(&args, &mut stdout),
                "typesyms" => super::typesyms::main(&args, &mut stdout),
                "fresh" => fresh(&args, &mut stdout),
                _ => panic!("unknown driver {name}"),
            };
            (code, stdout)
        });
    let (code, stdout) = if let Ok(Ok(result)) = worker.map(std::thread::JoinHandle::join) {
        result
    } else {
        eprintln!("driver: FAIL");
        (EXIT_FAILED, String::new())
    };
    let stdout_file = std::path::PathBuf::from(stdout_file);
    std::fs::write(&stdout_file, text_bytes(&stdout))
        .unwrap_or_else(|err| panic!("write {}: {err}", stdout_file.display()));
    let _ = std::io::stderr().flush();
    std::process::exit(code);
}

/// The `fresh` driver: `tsc -p <tsconfig> [--listFiles]`.
fn fresh(args: &[String], stdout: &mut String) -> i32 {
    let (config, list_files) = match args {
        [config] => (config, false),
        [config, flag] if flag == "--listFiles" => (config, true),
        _ => panic!("usage: fresh <tsconfig> [--listFiles]"),
    };
    // Go: execute/tsc.go tscCompilation and performCompilation on the OS
    // system (`bundled.WrapFS(osvfs.FS())`, the bundled libs).
    let cwd = normalize_path(&os_current_dir().expect("current directory"));
    let fs = bundled::wrap_fs(osvfs_fs());
    let input = super::report::project_input(config);
    let compiler_host = new_cached_fs_compiler_host(
        &cwd,
        fs,
        &bundled::lib_path(),
        None,
        &submilli_tsc::hashing::KeyedState::for_tests(),
    );
    let program = Program::load(ProgramOptions {
        host: compiler_host,
        config: std::rc::Rc::new(input),
        typings_location: String::new(),
        project_name: String::new(),
        create_module_resolver: None,
        skip_module_resolution: false,
    })
    .unwrap_or_else(|e| panic!("load {config}: {e}"));
    let (text, status) = super::report::report_of(&mut CheckerPool::new(&program), list_files);
    stdout.push_str(&String::from_utf8(text).expect("port form text"));
    status
}
