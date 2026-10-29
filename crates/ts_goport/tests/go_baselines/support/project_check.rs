//! The check of one project on a map file system, in a child process of its
//! own, as the deleted tsc runner ran `tsc -p <config> <args> --pretty
//! false` (DEL-004). The port-only tests of checker and parser behavior
//! that ran through `tsc` use it: the same files, options and output text,
//! through the library calls `tsc` made.
//!
//! The child (this test binary again, test `__project_check_child`)
//! installs the osvfs override for the map file system, parses the command
//! line and the config (Go `execute/tsc.go` `tscCompilation`), makes the
//! program (`program::install_new_program`, Go `compiler.NewProgram`),
//! collects its diagnostics as Go `EmitFilesAndReportErrors` does
//! (`GetDiagnosticsOfAnyProgram`, then the emit's, sorted and deduplicated)
//! and writes them as `--pretty false` does (Go
//! `diagnosticwriter.WriteFormatDiagnostic`), then the `--explainFiles`
//! lines when that option is set. It also reads the `--extendedDiagnostics`
//! counts of the program (`Symbols`, `Types`, `Instantiations`).
//!
//! A child process per check: a one-program process installs its program
//! for the process (`core::set_prog`), the OS override is for the process,
//! and symbol ids count on in a process.
//!
//! A check `on_disk` runs in a real directory instead, as `tsgo` ran there:
//! the OS file system with the bundled libs (Go `osSys`), the directory as
//! the child's current directory, and the `--traceResolution` lines first
//! in the output, as `tsc` writes them to stdout while it loads.
//!
//! Requests and responses are files under the system temp directory,
//! encoded as length-prefixed byte strings (little endian `u64` lengths),
//! so file data keeps its Go bytes.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use ts_goport::diagnostics::Category;
use ts_goport::diagnostics_loc::message_localize;
use ts_goport::frontend::bundled;
use ts_goport::frontend::compiler::{ProgramOptions, TraceFn, new_cached_fs_compiler_host};
use ts_goport::frontend::diagnosticwriter::{
    FormattingOptions, Writer, write_format_diagnostics_to,
};
use ts_goport::frontend::tsoptions::{
    CompilerOptionsValue, LIB_FILES_SET, LIB_MAP, ParseConfigHost,
    get_parsed_command_line_of_config_file, parse_command_line, target_to_lib_map,
};
use ts_goport::frontend::tspath::{ComparePathsOptions, combine_paths, normalize_path};
use ts_goport::frontend::vfs::{Fs, OsOverride, install_os_override, os_current_dir, osvfs_fs};
use ts_goport::prelude::*;
use ts_goport::program::emit_result::{EmitOptions, emit};
use ts_goport::program::{self as tsprogram};

use crate::support::stringtestutil::dedent;
use crate::support::vfstest::{MapFile, MapFs};

/// The test that runs one check (see main.rs).
const CHILD_TEST: &str = "__project_check_child";
const REQUEST_ENV: &str = "PROJECT_CHECK_REQUEST";
const RESPONSE_ENV: &str = "PROJECT_CHECK_RESPONSE";
/// The stack of the compile thread in a child: the checker recurses deeply.
const STACK_SIZE: usize = 1 << 30;
const STDERR_TAIL_LINES: usize = 40;

/// Go `tsctests` `tscLibPath`: the default library directory of the test
/// system.
pub const TSC_LIB_PATH: &str = "/home/src/tslibs/TS/Lib";

/// Go `tsctests` `tscDefaultLibContent`: the text of every default library
/// file that a test does not give.
pub fn tsc_default_lib_content() -> String {
    dedent(
        r#"
/// <reference no-default-lib="true"/>
interface Boolean {}
interface Function {}
interface CallableFunction {}
interface NewableFunction {}
interface IArguments {}
interface Number { toExponential: any; }
interface Object {}
interface RegExp {}
interface String { charAt: any; }
interface Array<T> { length: number; [n: number]: T; }
interface ReadonlyArray<T> {}
interface SymbolConstructor {
    (desc?: string | number): symbol;
    for(name: string): symbol;
    readonly toStringTag: symbol;
}
declare var Symbol: SymbolConstructor;
interface Symbol {
    readonly [Symbol.toStringTag]: string;
}
declare const console: { log(msg: any): void; };
"#,
    )
}

// Go: sys.go:63 getTestLibPathFor
pub fn get_test_lib_path_for(lib_name: &str) -> String {
    let lib_file = match LIB_MAP.get(lib_name) {
        Some(CompilerOptionsValue::String(value)) => value.clone(),
        // Go `value.(string)` panics on another type.
        Some(_) => panic!("interface conversion: LibMap value is not a string"),
        None => format!("lib.{lib_name}.d.ts"),
    };
    format!("{TSC_LIB_PATH}/{lib_file}")
}

/// One check: the files of the map file system (absolute paths), the
/// current directory, and the command line (`-p <config>` and options).
/// With `disk`, the files are those on disk and `cwd` is a real directory.
#[derive(Clone, Debug, Default)]
pub struct ProjectCheck {
    pub files: Vec<(String, Vec<u8>)>,
    pub cwd: String,
    pub args: Vec<String>,
    pub disk: bool,
    /// Variables set in the child (the others are inherited).
    pub env: Vec<(String, String)>,
    /// Variables unset in the child.
    pub env_remove: Vec<String>,
}

/// What a check gives.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CheckResult {
    /// The output text (port form): the diagnostics, then the
    /// `--explainFiles` lines.
    pub output: String,
    /// How many diagnostics there are.
    pub diagnostics: u64,
    /// How many of them are errors.
    pub errors: u64,
    /// The exit status `tsc` gave: 0 without diagnostics, else 1 when the
    /// emit was skipped and 2 when not (Go `EmitAndReportStatistics`).
    pub status: u64,
    /// The `--extendedDiagnostics` counts.
    pub symbols: u64,
    pub types: u64,
    pub instantiations: u64,
}

impl ProjectCheck {
    /// A check in `cwd` of `files` (text, port form) with `args`.
    pub fn new(cwd: &str, files: &[(&str, &str)], args: &[&str]) -> ProjectCheck {
        ProjectCheck {
            files: files
                .iter()
                .map(|(path, text)| ((*path).to_string(), MapFile::from(*text).data))
                .collect(),
            cwd: cwd.to_string(),
            args: args.iter().map(|arg| (*arg).to_string()).collect(),
            ..ProjectCheck::default()
        }
    }

    /// A check of the files on disk in the directory `cwd` with `args`.
    pub fn on_disk(cwd: &std::path::Path, args: &[&str]) -> ProjectCheck {
        ProjectCheck {
            cwd: cwd.to_string_lossy().into_owned(),
            args: args.iter().map(|arg| (*arg).to_string()).collect(),
            disk: true,
            ..ProjectCheck::default()
        }
    }

    /// This check with the variable `name` set to `value` in the child.
    pub fn env(mut self, name: &str, value: &str) -> ProjectCheck {
        self.env.push((name.to_string(), value.to_string()));
        self
    }

    /// This check with the variable `name` unset in the child.
    pub fn env_remove(mut self, name: &str) -> ProjectCheck {
        self.env_remove.push(name.to_string());
        self
    }

    /// Runs the check in a child process and gives its result.
    pub fn run(&self) -> CheckResult {
        let (request, response) = new_file_pair();
        std::fs::write(&request, encode_request(self))
            .unwrap_or_else(|err| panic!("cannot write {request:?}: {err}"));
        let exe = std::env::current_exe().expect("current test binary");
        let mut command = std::process::Command::new(exe);
        command
            .args(["--exact", CHILD_TEST, "--nocapture", "--test-threads", "1"])
            .env(REQUEST_ENV, &request)
            .env(RESPONSE_ENV, &response)
            .stdin(std::process::Stdio::null());
        if self.disk {
            // Go `os.Getwd` reads `PWD` when it names the directory, as a
            // shell sets it.
            command.current_dir(&self.cwd).env("PWD", &self.cwd);
        }
        for name in &self.env_remove {
            command.env_remove(name);
        }
        let output = command
            .envs(self.env.iter().map(|(name, value)| (name, value)))
            .output()
            .unwrap_or_else(|err| panic!("cannot run {CHILD_TEST}: {err}"));
        let _ = std::fs::remove_file(&request);
        let bytes = std::fs::read(&response);
        let _ = std::fs::remove_file(&response);
        let stdout = String::from_utf8_lossy(&output.stdout);
        let Ok(bytes) = bytes else {
            panic!(
                "the check failed in its child process ({}); stdout tail:\n{}\nstderr tail:\n{}",
                output.status,
                tail(&stdout),
                tail(&String::from_utf8_lossy(&output.stderr)),
            );
        };
        decode_result(&bytes)
    }
}

/// The child entry (test `__project_check_child`). Returns at once unless
/// `ProjectCheck::run` started this process.
pub fn project_check_child_entry() {
    let (Some(request), Some(response)) = (
        std::env::var_os(REQUEST_ENV),
        std::env::var_os(RESPONSE_ENV),
    ) else {
        return;
    };
    let bytes = std::fs::read(&request).unwrap_or_else(|err| panic!("{request:?}: {err}"));
    let check = decode_request(&bytes);
    let result = std::thread::Builder::new()
        .name("project-check".to_string())
        .stack_size(STACK_SIZE)
        .spawn(move || check_in_process(&check))
        .expect("spawn the compile thread")
        .join()
        .unwrap_or_else(|payload| std::panic::resume_unwind(payload));
    std::fs::write(&response, encode_result(&result))
        .unwrap_or_else(|err| panic!("{response:?}: {err}"));
}

/// The file system and current directory of a `ParseConfigHost`.
struct Host {
    fs: Rc<dyn Fs>,
    current_directory: String,
}

impl ParseConfigHost for Host {
    fn fs(&self) -> Rc<dyn Fs> {
        self.fs.clone()
    }

    fn get_current_directory(&self) -> String {
        self.current_directory.clone()
    }
}

/// The check in this process (a child of its own).
fn check_in_process(check: &ProjectCheck) -> CheckResult {
    let (fs, cwd, lib_path) = if check.disk {
        // Go `osSys`: `bundled.WrapFS(osvfs.FS())` and the bundled libs.
        let cwd = normalize_path(&os_current_dir().expect("current directory"));
        (bundled::wrap_fs(osvfs_fs()), cwd, bundled::lib_path())
    } else {
        (
            map_fs_of(check),
            normalize_path(&check.cwd),
            TSC_LIB_PATH.to_string(),
        )
    };
    run_check(check, fs, cwd, &lib_path)
}

/// The map file system of `check` with the test libraries, installed as
/// the OS override of this process.
fn map_fs_of(check: &ProjectCheck) -> Rc<dyn Fs> {
    let mut files: Vec<(String, MapFile)> = check
        .files
        .iter()
        .map(|(path, data)| (path.clone(), MapFile::from(data.clone())))
        .collect();
    // Go `newTestSys`: every default library file the test does not give
    // has the test library text.
    let lib_names = std::iter::once("lib.d.ts".to_string())
        .chain(target_to_lib_map().values().cloned())
        .chain(LIB_FILES_SET.iter().map(ToString::to_string));
    let lib_text = tsc_default_lib_content();
    for name in lib_names {
        let path = format!("{TSC_LIB_PATH}/{name}");
        if !files.iter().any(|(file, _)| *file == path) {
            files.push((path, MapFile::from(lib_text.as_str())));
        }
    }
    let map_fs = MapFs::from_map(files, true);
    let shared = map_fs.clone();
    install_os_override(OsOverride {
        fs: Arc::new(move || -> Rc<dyn Fs> { shared.fs() }),
        current_directory: check.cwd.clone(),
    });
    map_fs.fs()
}

/// The check of `check` on `fs` in `cwd`, with the default libraries in
/// `lib_path`.
fn run_check(check: &ProjectCheck, fs: Rc<dyn Fs>, cwd: String, lib_path: &str) -> CheckResult {
    let host = Host {
        fs: fs.clone(),
        current_directory: cwd.clone(),
    };

    // Go: execute/tsc.go tscCompilation, for `-p <config>` and options.
    let command_line = parse_command_line(&check.args, &host);
    assert!(
        command_line.errors.is_empty(),
        "command line errors: {:?}",
        command_line.errors
    );
    let project = normalize_path(&command_line.compiler_options().project);
    let mut config_file_name = combine_paths(&cwd, &[project.as_str()]);
    if fs.directory_exists(&config_file_name) {
        config_file_name = combine_paths(&config_file_name, &["tsconfig.json"]);
    }
    let mut raw = IndexMap::new();
    if let CompilerOptionsValue::Map(options) = &command_line.raw {
        raw.insert(
            "compilerOptions".to_string(),
            CompilerOptionsValue::Map(options.clone()),
        );
    }
    let (config, errors) = get_parsed_command_line_of_config_file(
        &config_file_name,
        Some(&**command_line.compiler_options()),
        Some(&raw),
        &host,
        None,
    );
    assert!(errors.is_empty(), "config errors: {errors:?}");
    let config = Rc::new(config.expect("a parsed config"));
    let options = config.compiler_options().clone();

    // Go: execute/tsc.go performCompilation: the host and the program. The
    // trace (Go `getTraceFromSys`) writes to the output, as `tsc` writes it
    // to stdout.
    let buffer = Rc::new(RefCell::new(Vec::<u8>::new()));
    let trace_buffer = buffer.clone();
    let trace: TraceFn = Rc::new(move |message, args: Vec<String>| {
        let text = message_localize(message, &ts_goport::locale::DEFAULT, &args);
        trace_buffer
            .borrow_mut()
            .extend_from_slice(format!("{text}\n").as_bytes());
    });
    let compiler_host = new_cached_fs_compiler_host(&cwd, fs.clone(), lib_path, None, Some(trace));
    tsprogram::install_new_program(ProgramOptions {
        host: compiler_host,
        config,
        use_source_of_project_reference: false,
        single_threaded: Tristate::Unknown,
        typings_location: String::new(),
        project_name: String::new(),
        create_module_resolver: None,
        skip_module_resolution: false,
    })
    .unwrap_or_else(|message| panic!("cannot load the program: {message}"));

    // Go: execute/tsc/emit.go:74 EmitFilesAndReportErrors.
    let mut diagnostics = tsprogram::get_diagnostics_of_any_program(
        None,
        &mut tsprogram::get_bind_diagnostics,
        &mut tsprogram::get_semantic_diagnostics,
        &mut tsprogram::get_global_diagnostics,
        true,
    );
    let mut emit_skipped = true;
    if !options.list_files_only.is_true() {
        let result = emit(EmitOptions::default());
        emit_skipped = result.emit_skipped;
        diagnostics.extend(result.diagnostics);
    }
    let diagnostics = tsprogram::sort_and_deduplicate_diagnostics(diagnostics);

    let writer: Writer = buffer.clone();
    let format_options = FormattingOptions {
        new_line: "\n".to_string(),
        compare_paths_options: ComparePathsOptions {
            current_directory: cwd.clone(),
            use_case_sensitive_file_names: fs.use_case_sensitive_file_names(),
        },
        locale: ts_goport::locale::DEFAULT,
    };
    write_format_diagnostics_to(&writer, &diagnostics, &format_options);
    if options.explain_files.is_true() {
        tsprogram::explain_files_relative_to(
            &mut *writer.borrow_mut(),
            &ts_goport::locale::DEFAULT,
            &cwd,
        );
    }
    drop(writer);
    let output = String::from_utf8(buffer.take()).expect("the writer keeps port form text");
    let count = |value: i32| u64::try_from(value).unwrap_or_default();
    let status = if diagnostics.is_empty() {
        0
    } else if emit_skipped {
        1
    } else {
        2
    };
    CheckResult {
        output,
        status,
        diagnostics: diagnostics.len() as u64,
        errors: diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.category() == Category::Error)
            .count() as u64,
        symbols: count(tsprogram::symbol_count()),
        types: count(tsprogram::type_count()),
        instantiations: count(tsprogram::instantiation_count()),
    }
}

// ---------------------------------------------------------------------------
// Files and encoding
// ---------------------------------------------------------------------------

fn new_file_pair() -> (PathBuf, PathBuf) {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let dir = std::env::temp_dir().join("ts-rust-project-check");
    std::fs::create_dir_all(&dir).unwrap_or_else(|err| panic!("{dir:?}: {err}"));
    let id = format!(
        "{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    );
    (
        dir.join(format!("{id}.request")),
        dir.join(format!("{id}.response")),
    )
}

fn tail(text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(STDERR_TAIL_LINES)..].join("\n")
}

fn put(out: &mut Vec<u8>, bytes: &[u8]) {
    out.extend_from_slice(&(bytes.len() as u64).to_le_bytes());
    out.extend_from_slice(bytes);
}

fn put_u64(out: &mut Vec<u8>, value: u64) {
    out.extend_from_slice(&value.to_le_bytes());
}

struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn u64(&mut self) -> u64 {
        let (head, rest) = self.0.split_at(8);
        self.0 = rest;
        u64::from_le_bytes(head.try_into().expect("8 bytes"))
    }

    fn bytes(&mut self) -> Vec<u8> {
        let len = usize::try_from(self.u64()).expect("a length");
        let (head, rest) = self.0.split_at(len);
        self.0 = rest;
        head.to_vec()
    }

    /// A port form string.
    fn string(&mut self) -> String {
        String::from_utf8(self.bytes()).expect("port form text")
    }
}

fn encode_request(check: &ProjectCheck) -> Vec<u8> {
    let mut out = Vec::new();
    put_u64(&mut out, u64::from(check.disk));
    put(&mut out, check.cwd.as_bytes());
    put_u64(&mut out, check.args.len() as u64);
    for arg in &check.args {
        put(&mut out, arg.as_bytes());
    }
    put_u64(&mut out, check.files.len() as u64);
    for (path, data) in &check.files {
        put(&mut out, path.as_bytes());
        put(&mut out, data);
    }
    out
}

fn decode_request(bytes: &[u8]) -> ProjectCheck {
    let mut reader = Reader(bytes);
    let disk = reader.u64() != 0;
    let cwd = reader.string();
    let args = (0..reader.u64()).map(|_| reader.string()).collect();
    let files = (0..reader.u64())
        .map(|_| (reader.string(), reader.bytes()))
        .collect();
    ProjectCheck {
        files,
        cwd,
        args,
        disk,
        ..ProjectCheck::default()
    }
}

fn encode_result(result: &CheckResult) -> Vec<u8> {
    let mut out = Vec::new();
    put(&mut out, result.output.as_bytes());
    for value in [
        result.status,
        result.diagnostics,
        result.errors,
        result.symbols,
        result.types,
        result.instantiations,
    ] {
        put_u64(&mut out, value);
    }
    out
}

fn decode_result(bytes: &[u8]) -> CheckResult {
    let mut reader = Reader(bytes);
    let output = String::from_utf8(reader.bytes()).expect("port form text");
    CheckResult {
        output,
        status: reader.u64(),
        diagnostics: reader.u64(),
        errors: reader.u64(),
        symbols: reader.u64(),
        types: reader.u64(),
        instantiations: reader.u64(),
    }
}
