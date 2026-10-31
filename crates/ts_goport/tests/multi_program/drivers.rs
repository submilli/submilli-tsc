//! The drivers of the multi-program tests, run in a child process of this
//! test binary (test `__driver_child`). Until DEL-004 kept one binary they
//! were the bins `goport_multiprog`, `goport_live_programs`,
//! `goport_typesyms` and `goport`.
//!
//! `run_driver` starts the child in a directory with the driver's name and
//! arguments; the child runs the driver on a thread with a large stack,
//! writes what the driver printed to a file and exits with the driver's
//! exit code (1 when it panicked).
//!
//! `fresh <tsconfig> [--listFiles]` is the `goport -p <tsconfig>` run of a
//! process of its own: it loads the project as `tsc -p` did (the config
//! parsed with the `goport` options, then `program::install_new_program`,
//! the installed program of a one-program process, not a program version)
//! and prints its report (`report::report`) as Go bytes. (The bin also
//! started the default lib parses early, `start_lib_prefetch`, a perf step
//! that this driver leaves out.)

use std::io::Write as _;
use std::path::Path;

use ts_goport::ast::Ast;
use ts_goport::frontend::bundled;
use ts_goport::frontend::compiler::{ProgramOptions, new_cached_fs_compiler_host};
use ts_goport::frontend::tspath::normalize_path;
use ts_goport::frontend::vfs::{os_current_dir, osvfs_fs};
use ts_goport::program::install_new_program;
use ts_goport::scanner_util::go_string_bytes;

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
    let stdout_file = std::env::temp_dir().join(format!(
        "multi-program-driver-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock after 1970")
            .as_nanos()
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
pub fn child_entry(ast: &'static Ast) {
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
    // The loading thread keeps the frontends and checkers of every
    // version, so the whole run stays on it.
    let worker = std::thread::Builder::new()
        .name(name.clone())
        .stack_size(ts_goport::program::COMPILE_STACK_BYTES)
        .spawn(move || {
            let mut stdout = String::new();
            let code = match name.as_str() {
                "multiprog" => super::multiprog::main(&args, &mut stdout),
                "live_programs" => super::live_programs::main(&args, &mut stdout),
                "typesyms" => super::typesyms::main(&args, &mut stdout),
                "fresh" => fresh(ast, &args, &mut stdout),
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
    std::fs::write(&stdout_file, go_string_bytes(&stdout))
        .unwrap_or_else(|err| panic!("write {}: {err}", stdout_file.display()));
    let _ = std::io::stderr().flush();
    std::process::exit(code);
}

/// The `fresh` driver: `goport -p <tsconfig> [--listFiles]`.
fn fresh(ast: &'static Ast, args: &[String], stdout: &mut String) -> i32 {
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
    let compiler_host = new_cached_fs_compiler_host(&cwd, fs, &bundled::lib_path(), None);
    let program = install_new_program(
        ast,
        ProgramOptions {
            host: compiler_host,
            config: std::rc::Rc::new(input),
            typings_location: String::new(),
            project_name: String::new(),
            create_module_resolver: None,
            skip_module_resolution: false,
        },
    )
    .unwrap_or_else(|e| panic!("load {config}: {e}"));
    let (text, status) = super::report::report_of(ast, program, list_files);
    stdout.push_str(&String::from_utf8(text).expect("port form text"));
    status
}
